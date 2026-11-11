// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The targets a member may link a meaning to (a claim, the decision wording,
//! the official record, a client statement), numbered for one snapshot, the
//! resolution of a request's choice against them, and the target facts a link
//! shows read back from the target's own history.
//!
//! Every target here is shared topic content any current member reads, so the
//! candidate set does not depend on the viewer; the claim number is still a
//! number of one snapshot (claims in internal id order) and is only valid with
//! the `target_snapshot` it came from. A link whose target cannot be found is
//! never shown.
use super::{WorkbenchError, NO_RELATION};
use crate::services::context_reason::excerpt;
use crate::services::reconsideration::{
    fold_reconsiderations, official_agreement_state, OfficialAgreementState,
};
use crate::services::workbench::{state_label, ClaimRefs, Fold};
use crate::services::{body, optional_body};
use crate::{ContentStorePort, Uuid, WorkbenchSnapshot};
use ideapot_domain::agreement::{
    self, decision_stream_id, official_stream_id, DecisionOfficialized, DecisionState,
    DecisionVersion, OfficialState,
};
use ideapot_domain::client_relay::{client_relay_stream_id, ClientRelayState, StatementRecord};
use ideapot_domain::concept::{ConceptState, LinkRecord, LinkTarget};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::CONCEPT_TARGET_UNAVAILABLE;
use ideapot_wire::{
    LinkTargetCandidateWire, LinkTargetChoiceWire, LinkTargetKindWire, LinkedTargetWire,
};

pub(super) struct ClaimCandidate<'a> {
    /// The number of this claim in this snapshot, from 1, in internal id
    /// order.
    pub handle: u64,
    pub claim_id: Uuid,
    pub refs: &'a ClaimRefs,
}

/// The link target candidates of one snapshot.
pub(super) struct Targets<'a> {
    /// Names this set: a hash of every candidate's identity, version and the
    /// official standing, so it moves when anything a link could point at
    /// changes.
    pub snapshot: u64,
    pub claims: Vec<ClaimCandidate<'a>>,
    decision: DecisionState,
    official: OfficialState,
    standing: &'static str,
    relay: &'a ClientRelayState,
    /// Statement number and current wording version of every statement a new
    /// link may choose (not superseded), in number order.
    pub statements: Vec<(u64, u64)>,
    topic_id: Uuid,
}

const CURRENT_STANDING: &str = "Current";

fn standing_label(state: &OfficialAgreementState) -> &'static str {
    match state {
        OfficialAgreementState::Current => CURRENT_STANDING,
        OfficialAgreementState::UnderReconsideration { .. } => "Under reconsideration",
        OfficialAgreementState::NotCurrent { .. } => "Not current",
    }
}

impl<'a> Targets<'a> {
    pub(super) fn of(
        snapshot: &WorkbenchSnapshot,
        fold: &'a Fold,
        relay: &'a ClientRelayState,
    ) -> Result<Self, WorkbenchError> {
        let facts = &snapshot.access.facts;
        let mut claims = Vec::new();
        for (claim_id, refs) in &fold.claims {
            if refs.current.topic_id != facts.topic_id {
                continue;
            }
            claims.push(ClaimCandidate {
                handle: claims.len() as u64 + 1,
                claim_id: *claim_id,
                refs,
            });
        }
        let mut decision = DecisionState::default();
        for recorded in &snapshot.events {
            agreement::evolve(&mut decision, &recorded.event);
        }
        let (official, reconsideration) = fold_reconsiderations(snapshot)?;
        let standing = standing_label(&official_agreement_state(facts, &reconsideration));
        let statements: Vec<(u64, u64)> = relay
            .statements
            .iter()
            .filter(|statement| statement.superseded_by.is_none())
            .map(|statement| (statement.recorded.statement, statement.version))
            .collect();
        let mut hasher = Sha256::new();
        hasher.update(b"concept-link-targets-v1");
        hasher.update(facts.topic_id.as_bytes());
        hasher.update((claims.len() as u64).to_be_bytes());
        for candidate in &claims {
            hasher.update(candidate.claim_id.as_bytes());
            hasher.update(candidate.refs.version.to_be_bytes());
        }
        match &decision.current {
            Some(current) => {
                hasher.update([1u8]);
                hasher.update(current.wording_version.to_be_bytes());
            }
            None => hasher.update([0u8]),
        }
        match official.records.last() {
            Some(record) => {
                hasher.update([1u8]);
                hasher.update(record.official_version.to_be_bytes());
                hasher.update(record.wording_version.to_be_bytes());
                hasher.update(record.topic_version.to_be_bytes());
                hasher.update(standing.as_bytes());
            }
            None => hasher.update([0u8]),
        }
        hasher.update((statements.len() as u64).to_be_bytes());
        for (statement, version) in &statements {
            hasher.update(statement.to_be_bytes());
            hasher.update(version.to_be_bytes());
        }
        let digest: [u8; 32] = hasher.finalize().into();
        let mut head = [0u8; 8];
        head.copy_from_slice(&digest[..8]);
        Ok(Self {
            // 53 bits: the name travels through JSON numbers.
            snapshot: u64::from_be_bytes(head) & ideapot_wire::CONCEPT_CANDIDATE_SNAPSHOT_MAX,
            claims,
            decision,
            official,
            standing,
            relay,
            statements,
            topic_id: facts.topic_id,
        })
    }

    pub(super) fn claim(&self, claim_id: Uuid) -> Option<&ClaimCandidate<'a>> {
        self.claims
            .iter()
            .find(|candidate| candidate.claim_id == claim_id)
    }

    /// The decision wording `wording_version`, read from the decision's own
    /// history (the current wording or an earlier one).
    fn wording(&self, wording_version: u64) -> Option<&DecisionVersion> {
        self.decision
            .current
            .iter()
            .chain(self.decision.earlier_versions.iter())
            .find(|version| version.wording_version == wording_version)
    }

    fn official_record(&self, official_version: u64) -> Option<&DecisionOfficialized> {
        self.official
            .records
            .iter()
            .find(|record| record.official_version == official_version)
    }

    fn statement(&self, statement: u64) -> Option<&StatementRecord> {
        self.relay.statement(statement)
    }

    /// The one validity rule of a persisted link target: the exact recorded
    /// version or tuple must exist in the target's own history. Anything else
    /// is a storage fault (`Unavailable`), never a degraded or hidden row.
    pub(super) fn validate(&self, target: &LinkTarget) -> Result<(), WorkbenchError> {
        let valid = match target {
            LinkTarget::Claim { claim_id, version } => self
                .claim(*claim_id)
                .is_some_and(|claim| (1..=claim.refs.version).contains(version)),
            LinkTarget::Decision { wording_version } => self.wording(*wording_version).is_some(),
            LinkTarget::Official {
                official_version,
                wording_version,
                topic_version,
            } => self
                .official_record(*official_version)
                .is_some_and(|record| {
                    record.wording_version == *wording_version
                        && record.topic_version == *topic_version
                }),
            LinkTarget::Statement { statement, version } => self
                .statement(*statement)
                .is_some_and(|record| (1..=record.version).contains(version)),
        };
        if valid {
            Ok(())
        } else {
            Err(WorkbenchError::Unavailable)
        }
    }

    /// Resolves a request's choice against this snapshot's candidates: the
    /// stored target and the stream that owns it with its judged version. A
    /// set that differs from the one the member chose from is a `Conflict`; a
    /// choice that is not a current candidate at the chosen version is the
    /// one `Invalid`.
    pub(super) fn resolve(
        &self,
        fold: &Fold,
        choice: &LinkTargetChoiceWire,
        target_snapshot: u64,
    ) -> Result<(LinkTarget, Uuid, u64), WorkbenchError> {
        if self.snapshot != target_snapshot {
            return Err(WorkbenchError::Conflict);
        }
        let unavailable = || WorkbenchError::Invalid(CONCEPT_TARGET_UNAVAILABLE.into());
        let (target, stream) = match choice.kind {
            LinkTargetKindWire::Claim => {
                let candidate = usize::try_from(choice.handle)
                    .ok()
                    .and_then(|handle| handle.checked_sub(1))
                    .and_then(|index| self.claims.get(index))
                    .filter(|candidate| candidate.refs.version == choice.version)
                    .ok_or_else(unavailable)?;
                (
                    LinkTarget::Claim {
                        claim_id: candidate.claim_id,
                        version: choice.version,
                    },
                    candidate.claim_id,
                )
            }
            LinkTargetKindWire::Decision => {
                self.decision
                    .current
                    .as_ref()
                    .filter(|current| current.wording_version == choice.version)
                    .ok_or_else(unavailable)?;
                (
                    LinkTarget::Decision {
                        wording_version: choice.version,
                    },
                    decision_stream_id(self.topic_id),
                )
            }
            LinkTargetKindWire::Official => {
                let record = self
                    .official
                    .records
                    .last()
                    .filter(|record| record.official_version == choice.version)
                    .filter(|_| self.standing == CURRENT_STANDING)
                    .ok_or_else(unavailable)?;
                (
                    LinkTarget::Official {
                        official_version: record.official_version,
                        wording_version: record.wording_version,
                        topic_version: record.topic_version,
                    },
                    official_stream_id(self.topic_id),
                )
            }
            LinkTargetKindWire::Statement => {
                self.statements
                    .binary_search(&(choice.handle, choice.version))
                    .map_err(|_| unavailable())?;
                (
                    LinkTarget::Statement {
                        statement: choice.handle,
                        version: choice.version,
                    },
                    client_relay_stream_id(self.topic_id),
                )
            }
        };
        // An owning stream with no events cannot have produced a candidate.
        let version = fold
            .versions
            .get(&stream)
            .copied()
            .ok_or(WorkbenchError::Unavailable)?;
        Ok((target, stream, version))
    }

    /// The target as it is now, for a new link to choose.
    pub(super) async fn candidates(
        &self,
        content: &dyn ContentStorePort,
    ) -> Result<Vec<LinkTargetCandidateWire>, WorkbenchError> {
        let mut candidates = Vec::new();
        for candidate in &self.claims {
            let target = LinkTarget::Claim {
                claim_id: candidate.claim_id,
                version: candidate.refs.version,
            };
            candidates.push(candidate_wire(self.linked(content, &target).await?));
        }
        if let Some(current) = &self.decision.current {
            let target = LinkTarget::Decision {
                wording_version: current.wording_version,
            };
            candidates.push(candidate_wire(self.linked(content, &target).await?));
        }
        if let Some(record) = self
            .official
            .records
            .last()
            .filter(|_| self.standing == CURRENT_STANDING)
        {
            let target = LinkTarget::Official {
                official_version: record.official_version,
                wording_version: record.wording_version,
                topic_version: record.topic_version,
            };
            candidates.push(candidate_wire(self.linked(content, &target).await?));
        }
        for (statement, version) in &self.statements {
            let target = LinkTarget::Statement {
                statement: *statement,
                version: *version,
            };
            candidates.push(candidate_wire(self.linked(content, &target).await?));
        }
        Ok(candidates)
    }

    /// The facts of `target` at the recorded version, read back from the
    /// target's own history, with the version it has now. A text, state,
    /// condition or uncertainty that history cannot give for that version is
    /// absent: the current one is never shown as the old one. `None` when the
    /// target cannot be found.
    pub(super) async fn linked(
        &self,
        content: &dyn ContentStorePort,
        target: &LinkTarget,
    ) -> Result<LinkedTargetWire, WorkbenchError> {
        self.validate(target)?;
        let mut wire = match target {
            LinkTarget::Claim { claim_id, version } => {
                let candidate = self.claim(*claim_id).ok_or(WorkbenchError::Unavailable)?;
                let history = candidate.refs.at_version(*version);
                let condition = match history.and_then(|(_, condition)| condition) {
                    Some(reference) => Some(body(content, reference).await?),
                    None => None,
                };
                LinkedTargetWire {
                    kind: LinkTargetKindWire::Claim,
                    handle: candidate.handle,
                    recorded_version: *version,
                    current_version: candidate.refs.version,
                    changed: false,
                    // The claim's own text never changes between reviews.
                    text: Some(body(content, &candidate.refs.current.body).await?),
                    epistemic_state: history.map(|(state, _)| state_label(state).to_owned()),
                    condition,
                    uncertainty: None,
                    standing: None,
                    superseded: false,
                }
            }
            LinkTarget::Decision { wording_version } => {
                let current = self
                    .decision
                    .current
                    .as_ref()
                    .ok_or(WorkbenchError::Unavailable)?;
                let recorded = self
                    .wording(*wording_version)
                    .ok_or(WorkbenchError::Unavailable)?;
                LinkedTargetWire {
                    kind: LinkTargetKindWire::Decision,
                    handle: 0,
                    recorded_version: *wording_version,
                    current_version: current.wording_version,
                    changed: false,
                    text: Some(body(content, &recorded.wording).await?),
                    epistemic_state: None,
                    condition: optional_body(content, recorded.conditions.as_ref()).await?,
                    uncertainty: optional_body(content, recorded.uncertainty.as_ref()).await?,
                    standing: None,
                    superseded: false,
                }
            }
            LinkTarget::Official {
                official_version, ..
            } => {
                let latest = self
                    .official
                    .records
                    .last()
                    .ok_or(WorkbenchError::Unavailable)?;
                let recorded = self
                    .official_record(*official_version)
                    .ok_or(WorkbenchError::Unavailable)?;
                LinkedTargetWire {
                    kind: LinkTargetKindWire::Official,
                    handle: 0,
                    recorded_version: *official_version,
                    current_version: latest.official_version,
                    changed: false,
                    text: Some(body(content, &recorded.wording).await?),
                    epistemic_state: None,
                    condition: optional_body(content, recorded.conditions.as_ref()).await?,
                    uncertainty: optional_body(content, recorded.uncertainty.as_ref()).await?,
                    standing: Some(self.standing.to_owned()),
                    superseded: false,
                }
            }
            LinkTarget::Statement { statement, version } => {
                let record = self
                    .statement(*statement)
                    .ok_or(WorkbenchError::Unavailable)?;
                let quote = if *version == 1 {
                    &record.recorded.quote
                } else {
                    &record
                        .corrections
                        .iter()
                        .find(|entry| entry.corrected.version == *version)
                        .ok_or(WorkbenchError::Unavailable)?
                        .corrected
                        .quote
                };
                LinkedTargetWire {
                    kind: LinkTargetKindWire::Statement,
                    handle: *statement,
                    recorded_version: *version,
                    current_version: record.version,
                    changed: false,
                    // Every wording version is on record (the recording and each
                    // correction): the linked version's own quote is read.
                    text: Some(body(content, quote).await?),
                    epistemic_state: None,
                    condition: None,
                    uncertainty: None,
                    standing: None,
                    superseded: record.superseded_by.is_some(),
                }
            }
        };
        wire.changed = wire.recorded_version != wire.current_version;
        Ok(wire)
    }
}

/// A candidate carries an excerpt of each text (a selection list is not the
/// place for a whole claim); a linked target shows the whole text.
fn candidate_wire(linked: LinkedTargetWire) -> LinkTargetCandidateWire {
    let short = |text: Option<String>| text.map(|text| excerpt(&text));
    LinkTargetCandidateWire {
        kind: linked.kind,
        handle: linked.handle,
        version: linked.current_version,
        text: short(linked.text),
        epistemic_state: linked.epistemic_state,
        condition: short(linked.condition),
        uncertainty: short(linked.uncertainty),
        standing: linked.standing,
    }
}

/// The pure checks of a request's target choice, before any port call: the
/// claim and the statement are named by a number, the decision and the
/// official record by their version alone, and a version is never 0.
pub(super) fn check_choice(choice: &LinkTargetChoiceWire) -> Result<(), WorkbenchError> {
    let numbered = matches!(
        choice.kind,
        LinkTargetKindWire::Claim | LinkTargetKindWire::Statement
    );
    if choice.version == 0 || (choice.handle == 0) == numbered {
        return Err(WorkbenchError::Invalid(CONCEPT_TARGET_UNAVAILABLE.into()));
    }
    Ok(())
}

/// The links one viewer may see in one snapshot, numbered after the ones the
/// viewer may not see were left out, so a hidden link changes no number, no
/// count and no order. Every target is member-shared today, so every link is
/// visible; a link whose recorded target tuple is not in the target's history
/// makes the whole read or command `Unavailable` (never a hidden row).
pub(super) struct VisibleLinks<'a> {
    /// Names this set: a hash of every visible link's id, newest version and
    /// retraction, so it never moves because of a link the viewer cannot see.
    pub snapshot: u64,
    /// The link number of this snapshot with its record, in record order.
    pub rows: Vec<(u64, &'a LinkRecord)>,
}

impl<'a> VisibleLinks<'a> {
    pub(super) fn of(
        state: &'a ConceptState,
        targets: &Targets<'_>,
    ) -> Result<Self, WorkbenchError> {
        let mut rows = Vec::new();
        for record in &state.links {
            for version in record.versions() {
                targets.validate(&version.target)?;
            }
            rows.push((rows.len() as u64 + 1, record));
        }
        let mut hasher = Sha256::new();
        hasher.update(b"concept-links-v1");
        hasher.update(targets.topic_id.as_bytes());
        hasher.update((rows.len() as u64).to_be_bytes());
        for (_, record) in &rows {
            hasher.update(record.link_id.as_bytes());
            hasher.update(record.current.version.to_be_bytes());
            hasher.update([u8::from(record.retracted.is_some())]);
        }
        let digest: [u8; 32] = hasher.finalize().into();
        let mut head = [0u8; 8];
        head.copy_from_slice(&digest[..8]);
        Ok(Self {
            snapshot: u64::from_be_bytes(head) & ideapot_wire::CONCEPT_CANDIDATE_SNAPSHOT_MAX,
            rows,
        })
    }

    /// The link a request named: a set that differs from the one the member
    /// read is a `Conflict`; a number that is not a visible link is the one
    /// `Invalid`, the same for a link that does not exist and one the viewer
    /// may not see.
    pub(super) fn resolve(
        &self,
        link: u64,
        link_snapshot: u64,
    ) -> Result<&'a LinkRecord, WorkbenchError> {
        if self.snapshot != link_snapshot {
            return Err(WorkbenchError::Conflict);
        }
        self.rows
            .iter()
            .find(|(handle, _)| *handle == link)
            .map(|(_, record)| *record)
            .ok_or_else(|| WorkbenchError::Invalid(NO_RELATION.into()))
    }
}
