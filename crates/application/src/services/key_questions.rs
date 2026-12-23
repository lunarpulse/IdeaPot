// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! A member's private key-question set: adopted by its owner from the
//! proposals of one of their own breadth and depth checks, recorded on the
//! owner's private session stream, and judged again on every read. Neither the
//! proposals nor the set are visible to anyone but the owner, and a set only
//! ever asks questions; it never records anyone's understanding.

use std::collections::BTreeSet;

use ideapot_domain::ai_session::{
    AdoptKeyQuestions, AdoptedKeyQuestion, AiSessionError, MAX_ADOPTED_KEY_QUESTIONS,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{AiStaleReasonWire, MessageCodeWire, RefusalFieldWire};
use serde::{Deserialize, Serialize};

use super::ai_impact::AiImpact;
use super::ai_session::{map_commit, record, AiSessionCommandError};
use super::LineProblem;
use crate::{
    ports::{
        AccessReadPort, AiSessionReadPort, ClockPort, CommitBatch, CommitPort, ContentWrite,
        ExpectedStreamVersion, IdPort, IdempotencyKey, IdempotencyRecord, PortError,
    },
    AiSessionView, BreadthDepthCheckOutput, ContentRef, DomainEvent, KeyQuestionSetRecord,
    Principal, ProposedKeyQuestion, SessionTurn, TopicAccessSnapshot, Uuid, WorkbenchSnapshot,
};

/// Longest adopted question, in characters.
const MAX_QUESTION_CHARS: usize = 300;

/// What the owner chose from one check's proposals: the 1-based proposal
/// number and the (possibly edited) question text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyQuestionSelection {
    pub proposal: u32,
    pub question: String,
}

/// The ports an adoption reads and commits through.
#[derive(Clone, Copy)]
pub struct AdoptKeyQuestionsPorts<'a> {
    pub commit: &'a dyn CommitPort,
    pub reader: &'a dyn AiSessionReadPort,
    pub workbench: &'a dyn crate::WorkbenchReadPort,
    pub ids: &'a dyn IdPort,
    pub clock: &'a dyn ClockPort,
}

/// One adoption command: which check, which command id, what the owner chose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdoptKeyQuestionsRequest {
    pub session_id: Uuid,
    pub command_id: Uuid,
    pub check_id: Uuid,
    pub selections: Vec<KeyQuestionSelection>,
}

/// Receipt of an adoption; the cursor is filled from the commit receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyQuestionAdoption {
    pub session_id: Uuid,
    pub set_id: Uuid,
    pub topic_version: u64,
    pub cursor: String,
}

/// Whether a check's proposals may still be adopted or shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProposalSource {
    Current,
    /// Evidence the check used changed; shown with a reason, not adoptable.
    Stale,
    /// Access to a source the check used was lost; nothing is shown.
    Revoked,
}

/// A private set's standing at the topic version being read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetStatus {
    Current,
    /// Adopted for an earlier topic version.
    Superseded,
    Stale,
    Revoked,
}

/// One proposal as shown to the check's owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposedQuestionView {
    pub proposal: u32,
    pub question: String,
    pub misunderstandings: Vec<String>,
}

/// The proposals of one stored check, judged now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposalsView {
    pub status: ProposalSource,
    /// Empty once the sources were revoked.
    pub questions: Vec<ProposedQuestionView>,
    /// The owner's latest set came from this check and is current.
    pub adopted_for_topic_version: Option<u64>,
    /// Another check's current private set exists, which adopting would replace.
    pub replaces_current: bool,
}

/// Titles of materials the owner can no longer read or that are no longer
/// available, from the facts the owner may see.
pub(crate) struct LostTitles(Vec<ContentRef>);

impl LostTitles {
    pub(crate) fn of(owner: Uuid, snapshot: &WorkbenchSnapshot) -> (Self, super::workbench::Fold) {
        let fold = super::workbench::Fold::from_snapshot(snapshot);
        let allowed = super::workbench::allowed_materials(owner, snapshot, &fold);
        let lost = fold
            .materials
            .iter()
            .filter(|(id, material)| !allowed.contains(id) || material.unavailable())
            .map(|(_, material)| material.registration.title.clone())
            .collect();
        (Self(lost), fold)
    }

    fn used_by(&self, check: &SessionTurn) -> bool {
        check.provenance.as_ref().is_some_and(|provenance| {
            provenance
                .used_content
                .iter()
                .any(|reference| self.0.contains(reference))
        })
    }
}

pub(crate) fn source_state(
    lost: &LostTitles,
    impact: &AiImpact,
    check: &SessionTurn,
) -> ProposalSource {
    let revoked = impact
        .stale(check.answer_ref.content_id)
        .iter()
        .any(|reason| {
            matches!(
                reason,
                AiStaleReasonWire::SourceWithdrawn
                    | AiStaleReasonWire::OriginalLocationUnavailable
                    | AiStaleReasonWire::SourceDeletionRequested
            )
        })
        || lost.used_by(check);
    if revoked {
        ProposalSource::Revoked
    } else if impact.is_stale(check.answer_ref.content_id) {
        ProposalSource::Stale
    } else {
        ProposalSource::Current
    }
}

/// The owner's latest set only (re-adoption replaces), its standing and the
/// 1-based number of the check it came from.
pub(crate) fn key_question_set_status(
    owner: Uuid,
    snapshot: &WorkbenchSnapshot,
    view: &AiSessionView,
    impact: &AiImpact,
) -> Result<Option<(KeyQuestionSetRecord, SetStatus, u32)>, AiSessionCommandError> {
    let Some(set) = view.key_question_sets.last() else {
        return Ok(None);
    };
    let index = view
        .breadth_depth_checks
        .iter()
        .position(|check| check.answer_ref == set.source)
        .ok_or(AiSessionCommandError::Storage)?;
    let number = u32::try_from(index + 1).map_err(|_| AiSessionCommandError::Storage)?;
    let (lost, _) = LostTitles::of(owner, snapshot);
    let status = match source_state(&lost, impact, &view.breadth_depth_checks[index]) {
        ProposalSource::Revoked => SetStatus::Revoked,
        ProposalSource::Stale => SetStatus::Stale,
        ProposalSource::Current if set.topic_version != snapshot.access.facts.version => {
            SetStatus::Superseded
        }
        ProposalSource::Current => SetStatus::Current,
    };
    Ok(Some((set.clone(), status, number)))
}

/// Proposals of one stored check for its owner, or `None` when it proposed
/// none. `set` is the owner's latest set with its standing, if any.
pub(crate) fn present_proposals(
    status: ProposalSource,
    check: &SessionTurn,
    proposals: &[ProposedKeyQuestion],
    set: Option<&(KeyQuestionSetRecord, SetStatus, u32)>,
) -> Option<ProposalsView> {
    if proposals.is_empty() {
        return None;
    }
    let questions = if status == ProposalSource::Revoked {
        Vec::new()
    } else {
        proposals
            .iter()
            .zip(1u32..)
            .map(|(proposal, number)| ProposedQuestionView {
                proposal: number,
                question: proposal.question.clone(),
                misunderstandings: proposal.misunderstandings.clone(),
            })
            .collect()
    };
    let current = set.filter(|(_, status, _)| *status == SetStatus::Current);
    Some(ProposalsView {
        status,
        questions,
        adopted_for_topic_version: current
            .filter(|(record, _, _)| record.source == check.answer_ref)
            .map(|(record, _, _)| record.topic_version),
        replaces_current: current.is_some_and(|(record, _, _)| record.source != check.answer_ref),
    })
}

/// The proposal-source judge for every check of one view, from one fold.
pub(crate) fn proposal_sources(
    owner: Uuid,
    snapshot: &WorkbenchSnapshot,
    view: &AiSessionView,
    impact: &AiImpact,
) -> Vec<ProposalSource> {
    let (lost, _) = LostTitles::of(owner, snapshot);
    view.breadth_depth_checks
        .iter()
        .map(|check| source_state(&lost, impact, check))
        .collect()
}

/// The viewer's own session of the topic with its content, or `None`. Other
/// members' sessions are never read.
pub(crate) async fn own_session_view(
    owner: Uuid,
    topic_id: Uuid,
    access: &TopicAccessSnapshot,
    reader: &dyn AiSessionReadPort,
) -> Result<Option<AiSessionView>, PortError> {
    for (session_id, session_owner) in reader.session_facts_for_topic(topic_id).await? {
        if session_owner == owner
            && super::access::AccessService::<dyn AccessReadPort>::session_decision(
                owner,
                access,
                session_owner,
            )
            .allowed
        {
            return reader.session_content(session_id).await;
        }
    }
    Ok(None)
}

fn validate_selections(
    selections: Vec<KeyQuestionSelection>,
) -> Result<Vec<KeyQuestionSelection>, AiSessionCommandError> {
    if selections.is_empty() {
        return Err(AiSessionCommandError::Invalid(MessageCodeWire::Choose {
            field: RefusalFieldWire::KeyQuestion,
        }));
    }
    if selections.len() > MAX_ADOPTED_KEY_QUESTIONS {
        return Err(AiSessionCommandError::Invalid(
            MessageCodeWire::TooManyKeyQuestions,
        ));
    }
    let mut proposals = BTreeSet::new();
    let mut validated = Vec::with_capacity(selections.len());
    for selection in selections {
        let question = match super::one_line(&selection.question, MAX_QUESTION_CHARS) {
            Ok(question) => question,
            Err(LineProblem::Empty) => {
                return Err(AiSessionCommandError::Invalid(
                    MessageCodeWire::KeyQuestionBlank,
                ))
            }
            Err(LineProblem::Control) => {
                return Err(AiSessionCommandError::Invalid(
                    MessageCodeWire::KeyQuestionMultiline,
                ))
            }
            Err(LineProblem::TooLong) => {
                return Err(AiSessionCommandError::Invalid(
                    MessageCodeWire::KeyQuestionTooLong {
                        limit: MAX_QUESTION_CHARS as u64,
                    },
                ))
            }
        };
        if selection.proposal == 0 || !proposals.insert(selection.proposal) {
            return Err(AiSessionCommandError::Invalid(
                MessageCodeWire::InvalidProposalSelection,
            ));
        }
        validated.push(KeyQuestionSelection {
            proposal: selection.proposal,
            question: question.to_owned(),
        });
    }
    Ok(validated)
}

fn adoption_digest(
    session_id: Uuid,
    check_id: Uuid,
    selections: &[KeyQuestionSelection],
) -> [u8; 32] {
    let mut digest = Sha256::new();
    digest.update(b"key-questions-adopt-v1");
    digest.update(session_id.as_bytes());
    digest.update(check_id.as_bytes());
    digest.update(
        u32::try_from(selections.len())
            .unwrap_or(u32::MAX)
            .to_be_bytes(),
    );
    for selection in selections {
        digest.update(selection.proposal.to_be_bytes());
        digest.update((selection.question.len() as u64).to_be_bytes());
        digest.update(selection.question.as_bytes());
    }
    digest.finalize().into()
}

fn new_ref(ids: &dyn IdPort, body: String, writes: &mut Vec<ContentWrite>) -> ContentRef {
    let reference = ContentRef {
        content_id: ids.next_uuid(),
        version: 1,
    };
    writes.push(ContentWrite {
        reference: reference.clone(),
        body,
    });
    reference
}

fn map_decision(error: AiSessionError) -> AiSessionCommandError {
    match error {
        AiSessionError::OwnerMismatch | AiSessionError::SessionMissing => {
            AiSessionCommandError::NotFound
        }
        AiSessionError::InvalidKeyQuestions => {
            AiSessionCommandError::Invalid(MessageCodeWire::InvalidProposalSelection)
        }
        _ => AiSessionCommandError::Denied,
    }
}

/// Adopts the owner's selection of one check's proposals as their private
/// key-question set. A human command: no model call, no question debit, and
/// no data-processing approval, so it works with an exhausted or paused
/// session. The batch declares no topic guard, so another member's hidden
/// activity can neither block it nor reveal itself through a conflict.
pub async fn adopt_key_questions(
    ports: &AdoptKeyQuestionsPorts<'_>,
    principal: &Principal,
    request: AdoptKeyQuestionsRequest,
) -> Result<KeyQuestionAdoption, AiSessionCommandError> {
    let AdoptKeyQuestionsPorts {
        commit,
        reader,
        workbench,
        ids,
        clock,
    } = *ports;
    let AdoptKeyQuestionsRequest {
        session_id,
        command_id,
        check_id,
        selections,
    } = request;
    let owner = super::expert_request::require_human(principal)?;
    let selections = validate_selections(selections)?;
    let key = IdempotencyKey {
        principal_id: owner,
        command_type: "AdoptKeyQuestions".into(),
        scope_marker: session_id.to_string(),
        key: command_id,
    };
    let digest = adoption_digest(session_id, check_id, &selections);
    let _guard = commit
        .acquire_command_guard(&key)
        .await
        .map_err(map_commit)?;
    let (state, _) = reader
        .session_facts(session_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let topic_snapshot = reader
        .topic_access_snapshot(state.topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    if !super::access::AccessService::<dyn AccessReadPort>::session_decision(
        owner,
        &topic_snapshot,
        state.owner_id,
    )
    .allowed
    {
        return Err(AiSessionCommandError::NotFound);
    }
    // Authorized above, so a replay is served only to the session's owner.
    if let Some(receipt) = commit
        .lookup_idempotent(&key, digest)
        .await
        .map_err(map_commit)?
    {
        return decode(
            receipt.result_bytes,
            receipt.cursor_tokens.into_iter().next().unwrap_or_default(),
        );
    }
    let view = reader
        .session_content(session_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let check = view
        .breadth_depth_checks
        .iter()
        .find(|check| check.answer_ref.content_id == check_id)
        .ok_or(AiSessionCommandError::NotFound)?;
    let s1 = workbench
        .workbench_snapshot(state.topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    if s1.access.facts.version != topic_snapshot.facts.version {
        return Err(AiSessionCommandError::Conflict);
    }
    let impact = AiImpact::evaluate(owner, &s1, &view);
    let (lost, fold) = LostTitles::of(owner, &s1);
    match source_state(&lost, &impact, check) {
        ProposalSource::Stale => {
            return Err(AiSessionCommandError::Invalid(
                MessageCodeWire::ProposalsOutOfDate,
            ))
        }
        ProposalSource::Revoked => {
            return Err(AiSessionCommandError::Invalid(
                MessageCodeWire::ProposalsGone,
            ))
        }
        ProposalSource::Current => {}
    }
    let output: BreadthDepthCheckOutput =
        serde_json::from_str(&check.answer).map_err(|_| AiSessionCommandError::Storage)?;
    let proposals = &output.answer.key_questions;
    let mut selections = selections;
    selections.sort_by_key(|selection| selection.proposal);
    let mut writes = Vec::new();
    let mut adopted = Vec::with_capacity(selections.len());
    for selection in selections {
        let proposal = usize::try_from(selection.proposal)
            .ok()
            .and_then(|number| number.checked_sub(1))
            .and_then(|index| proposals.get(index))
            .ok_or(AiSessionCommandError::Invalid(
                MessageCodeWire::InvalidProposalSelection,
            ))?;
        let edited = selection.question != proposal.question;
        let question = new_ref(ids, selection.question, &mut writes);
        let misunderstandings = proposal
            .misunderstandings
            .iter()
            .map(|text| new_ref(ids, text.clone(), &mut writes))
            .collect();
        adopted.push(AdoptedKeyQuestion {
            question_id: ids.next_uuid(),
            proposal: selection.proposal,
            question,
            edited,
            misunderstandings,
        });
    }
    let set_id = ids.next_uuid();
    let events = ideapot_domain::ai_session::decide_adopt_key_questions(
        &view.state,
        AdoptKeyQuestions {
            session_id,
            owner_id: owner,
            set_id,
            source: check.answer_ref.clone(),
            topic_version: s1.access.facts.version,
            questions: adopted,
        },
    )
    .map_err(map_decision)?;
    // Streams the judgement read: the session, every visible stream the check
    // depended on (its used material titles and cited evidence). Never the
    // topic stream.
    let mut guard: BTreeSet<Uuid> = fold
        .materials
        .iter()
        .filter(|(_, material)| {
            check.provenance.as_ref().is_some_and(|provenance| {
                provenance
                    .used_content
                    .contains(&material.registration.title)
            })
        })
        .map(|(id, _)| *id)
        .collect();
    guard.extend(impact.material_dependencies_for(&[check_id]));
    let guard: Vec<Uuid> = guard.into_iter().collect();
    let mut versions =
        super::context_assembler::ContextAssembler::context_stream_versions(&s1, owner, &guard);
    // The topic stream is deliberately not declared: the set is bound to the
    // topic version it was adopted against and superseded at read time, so
    // another member's hidden topic write can neither block nor reveal itself
    // through this commit.
    versions.remove(&state.topic_id);
    versions.insert(session_id, view.version);
    let result = KeyQuestionAdoption {
        session_id,
        set_id,
        topic_version: s1.access.facts.version,
        cursor: String::new(),
    };
    let result_bytes = serde_json::to_vec(&result).map_err(|_| AiSessionCommandError::Storage)?;
    let receipt = commit
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: versions
                .into_iter()
                .map(|(stream_id, version)| ExpectedStreamVersion { stream_id, version })
                .collect(),
            events: events
                .into_iter()
                .map(|event| {
                    record(
                        DomainEvent::AiSession(event),
                        principal,
                        session_id,
                        ids,
                        clock,
                        command_id,
                    )
                })
                .collect(),
            content_writes: writes,
            attachment_writes: vec![],
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes,
            },
        })
        .await
        .map_err(map_commit)?;
    decode(
        receipt.result_bytes,
        receipt.cursor_tokens.into_iter().next().unwrap_or_default(),
    )
}

fn decode(bytes: Vec<u8>, cursor: String) -> Result<KeyQuestionAdoption, AiSessionCommandError> {
    let mut adoption: KeyQuestionAdoption =
        serde_json::from_slice(&bytes).map_err(|_| AiSessionCommandError::Storage)?;
    adoption.cursor = cursor;
    Ok(adoption)
}
