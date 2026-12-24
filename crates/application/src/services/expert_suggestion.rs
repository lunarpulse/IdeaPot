// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The AI expert recipient suggestion: when the author explicitly asks, after
//! writing the question, the model proposes an order and a short reason over
//! ONLY the eligible candidates (current related members, not the author).
//! Nothing is selected; the human chooses.
//!
//! The call is a session command on the existing model admission path: the
//! owner, the processing approval (AD-11) and one question of the session
//! limit (D78) are judged and debited before the provider is entered, and the
//! call is never automatic. It records no event beyond the admission itself:
//! the output goes to the requester only and is never stored, so a retry of
//! the same command is refused as already admitted and never charged twice.
//! Any refusal or failure leaves the deterministic candidate list as it was.

use super::ai_session::{map_commit, AiSessionCommandError, AiSessionModelPorts};
use super::data_processing::{MODEL_PROVIDER, MODEL_PURPOSE};
use super::expert_request::require_human;
use super::expert_request_delivery::{ExpertCandidate, ExpertRequestDelivery};
use super::model_admission::{call_model, charged, ensure_not_admitted, ModelCallSlot};
use crate::{
    ports::{
        AccessReadPort, ExpectedStreamVersion, IdempotencyKey, ModelRequest, TopicSnapshotGuard,
    },
    ModelAnswer, Principal, EXPERT_SUGGESTION_PURPOSE,
};
use ideapot_domain::ai_session::{budget_block, ModelCallKind};
use ideapot_kernel::{
    sha2::{Digest, Sha256},
    Uuid,
};
use std::collections::BTreeSet;

/// Prefix of each candidate line in the provider data:
/// `후보 <member id> (<handle>): <related reason on one line>`.
pub const EXPERT_SUGGESTION_CANDIDATE_PREFIX: &str = "후보 ";

const INSTRUCTIONS: &str = "Suggest an order in which the requester could ask the listed candidates to answer the requester's question. Use only the candidate ids listed in the data, each at most once, the most suitable first, and give each a one-sentence reason grounded in the recorded reason the candidate was added as a related member. Do not choose for the requester, add people, or infer anything about a person beyond the recorded reason. Return the order as expert_suggestion.ranked, each entry with member_id and reason, and leave every other field empty.";

/// Longest question the suggestion reads, in characters.
const MAX_QUESTION_CHARS: usize = 4000;

/// One suggestion request: the requester's session, the command id, the
/// question as written so far, and the model settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuggestExpertRecipientsRequest<'a> {
    pub session_id: Uuid,
    pub command_id: Uuid,
    pub question: String,
    pub model_id: &'a str,
    pub input_budget: Option<u32>,
    /// The screen language, read when the command first runs; never part of
    /// the command's digest.
    pub answer_language: crate::AnswerLanguage,
}

/// One suggested candidate, in the model's order, with the model's reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuggestedExpert {
    pub member_id: Uuid,
    pub handle: String,
    pub reason: String,
}

/// The model's order over eligible candidates, and the questions left in the
/// session after the one this call used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpertRecipientSuggestion {
    pub suggestions: Vec<SuggestedExpert>,
    pub remaining: u32,
}

fn request_digest(session_id: Uuid, question: &str) -> [u8; 32] {
    let mut digest = Sha256::new();
    digest.update(b"expert-suggestion-v1");
    digest.update(session_id.as_bytes());
    digest.update((question.len() as u64).to_be_bytes());
    digest.update(question.as_bytes());
    digest.finalize().into()
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Keeps, in the model's order, each entry whose id is a candidate that has
/// not been listed yet and whose reason is usable text. Anything else in the
/// output is discarded.
fn rank_candidates(answer: ModelAnswer, candidates: &[ExpertCandidate]) -> Vec<SuggestedExpert> {
    let mut seen = BTreeSet::new();
    let mut ranked = Vec::new();
    for item in answer.expert_suggestion.into_iter().flat_map(|p| p.ranked) {
        let Ok(member_id) = Uuid::parse_str(item.member_id.trim()) else {
            continue;
        };
        let Some(candidate) = candidates.iter().find(|c| c.member_id == member_id) else {
            continue;
        };
        let Some(reason) = super::proposal_text(&item.reason) else {
            continue;
        };
        if seen.insert(member_id) {
            ranked.push(SuggestedExpert {
                member_id,
                handle: candidate.handle.clone(),
                reason,
            });
        }
    }
    ranked
}

/// Runs the owner's explicit expert recipient suggestion. The person check
/// precedes every read; ownership and topic access are judged before the
/// command's admission is looked up; approval, budget and the candidate set
/// are judged again right before the provider call.
pub async fn suggest_expert_recipients(
    ports: &AiSessionModelPorts<'_>,
    principal: &Principal,
    request: SuggestExpertRecipientsRequest<'_>,
) -> Result<ExpertRecipientSuggestion, AiSessionCommandError> {
    let AiSessionModelPorts {
        commit,
        reader,
        workbench,
        content,
        ..
    } = *ports;
    let SuggestExpertRecipientsRequest {
        session_id,
        command_id,
        question,
        model_id,
        input_budget,
        answer_language,
    } = request;
    let owner = require_human(principal)?;
    let question = question.trim().to_owned();
    if question.is_empty() || question.chars().count() > MAX_QUESTION_CHARS {
        return Err(AiSessionCommandError::Invalid(
            ideapot_wire::MessageCodeWire::Required {
                field: ideapot_wire::RefusalFieldWire::Question,
            },
        ));
    }
    let key = IdempotencyKey {
        principal_id: owner,
        command_type: "ExpertSuggestion".into(),
        scope_marker: session_id.to_string(),
        key: command_id,
    };
    let digest = request_digest(session_id, &question);
    let admission_key = IdempotencyKey {
        command_type: "ExpertSuggestionModelCall".into(),
        ..key.clone()
    };
    // Held across lookup, provider I/O and the admission so only one
    // concurrent request can invoke the model.
    let _command_guard = commit
        .acquire_command_guard(&key)
        .await
        .map_err(map_commit)?;
    let (view, topic_snapshot, _) =
        super::expert_request::owned_view(reader, owner, session_id).await?;
    let topic_id = view.state.topic_id;
    ensure_not_admitted(commit, &admission_key, digest).await?;
    let input_budget = input_budget
        .filter(|budget| *budget > 0)
        .ok_or(AiSessionCommandError::Denied)?;
    if budget_block(&view.state).is_some() {
        return Err(AiSessionCommandError::BudgetExhausted);
    }
    let (approval, approval_position) = reader
        .current_data_processing(topic_id, MODEL_PROVIDER, MODEL_PURPOSE)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::Denied)?;
    if !approval.permits(MODEL_PROVIDER, model_id, MODEL_PURPOSE, topic_id) {
        return Err(AiSessionCommandError::Denied);
    }
    let s1 = workbench
        .workbench_snapshot(topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    if s1.access.facts.version != topic_snapshot.facts.version {
        return Err(AiSessionCommandError::Conflict);
    }
    let delivery = ExpertRequestDelivery {
        sessions: reader,
        workbench,
        content,
    };
    let candidates = delivery.candidates_in(owner, &s1).await?;
    if candidates.is_empty() {
        return Err(AiSessionCommandError::Invalid(
            ideapot_wire::MessageCodeWire::NoOtherRelatedMember,
        ));
    }
    // Only what the requester may read: the topic's own title and purpose,
    // the requester's question, and each candidate's handle and the reason
    // every member sees for them. No session content of anyone.
    let topic = reader
        .topic_content(topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let (title, purpose) = (topic.title_text, topic.purpose_text);
    let mut data = format!(
        "사안 제목: {title}\n사안 목적: {purpose}\n\n요청 질문: {question}\n\n후보 구성원:\n"
    );
    for candidate in &candidates {
        data.push_str(&format!(
            "{EXPERT_SUGGESTION_CANDIDATE_PREFIX}{} ({}): {}\n",
            candidate.member_id,
            one_line(&candidate.handle),
            one_line(&candidate.reason),
        ));
    }
    if data.chars().count() > input_budget as usize {
        return Err(AiSessionCommandError::Invalid(
            ideapot_wire::MessageCodeWire::SuggestionTooLong,
        ));
    }
    // Re-check (AD-8, AD-11) right before the provider call.
    let refreshed = reader
        .topic_access_snapshot(topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::Conflict)?;
    if refreshed.facts.version != topic_snapshot.facts.version
        || !super::access::AccessService::<dyn AccessReadPort>::session_decision(
            owner,
            &refreshed,
            view.state.owner_id,
        )
        .allowed
    {
        return Err(AiSessionCommandError::Conflict);
    }
    let (refreshed_approval, refreshed_position) = reader
        .current_data_processing(topic_id, MODEL_PROVIDER, MODEL_PURPOSE)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::Denied)?;
    if !refreshed_approval.permits(MODEL_PROVIDER, model_id, MODEL_PURPOSE, topic_id) {
        return Err(AiSessionCommandError::Denied);
    }
    let approval_position = approval_position.max(refreshed_position);
    // From here on the call is admitted and charged once.
    let (admitted, answer) = call_model(
        ports,
        principal,
        ModelCallSlot {
            key: &admission_key,
            request_digest: digest,
            state: &view.state,
            session_version: view.version,
            kind: ModelCallKind::ExpertSuggestion,
            run_id: None,
            guard: TopicSnapshotGuard::approval_only(
                topic_id,
                MODEL_PROVIDER,
                MODEL_PURPOSE,
                approval_position,
            ),
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: topic_id,
                version: s1.access.facts.version,
            }],
            before_admission: Vec::new(),
        },
        ModelRequest {
            model_id: model_id.to_owned(),
            instructions: super::context_assembler::with_answer_language(
                INSTRUCTIONS.to_owned(),
                answer_language,
            ),
            data,
            purpose: EXPERT_SUGGESTION_PURPOSE.to_owned(),
            topic_id,
        },
    )
    .await?;
    let finish = async {
        // The order shown is limited to people who can still receive a
        // request now; the owner must still own the session.
        let s2 = workbench
            .workbench_snapshot(topic_id)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::Conflict)?;
        if !super::access::AccessService::<dyn AccessReadPort>::session_decision(
            owner,
            &s2.access,
            view.state.owner_id,
        )
        .allowed
        {
            return Err(AiSessionCommandError::NotFound);
        }
        let current = delivery.candidates_in(owner, &s2).await?;
        // Only a candidate exactly as the model saw it (handle and reason
        // included) is kept: one removed and related again for another reason
        // is a different candidate now.
        let sent: Vec<ExpertCandidate> = candidates
            .into_iter()
            .filter(|candidate| current.contains(candidate))
            .collect();
        let suggestions = rank_candidates(answer, &sent);
        if suggestions.is_empty() {
            return Err(AiSessionCommandError::InvalidModelResponse);
        }
        Ok(ExpertRecipientSuggestion {
            suggestions,
            remaining: view.state.question_limit.saturating_sub(admitted.used),
        })
    };
    finish.await.map_err(charged)
}
