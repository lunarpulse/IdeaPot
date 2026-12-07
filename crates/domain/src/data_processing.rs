// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Explicit, ledger-backed approval for model data processing.
//!
//! An approval belongs to one key: `(topic_id, provider, purpose)`. A new
//! approval of the same key replaces the previous model, response-storage,
//! hosted-tool and criteria settings as a whole; other keys are untouched.
//! Every approval and withdrawal raises the key's version by one and the
//! earlier facts stay in the ledger.
//!
//! [`DataProcessingApproved`] is the earlier list-shaped event. It is kept
//! readable (its canonical bytes never change) and is folded once as the
//! starting point of the keyed approvals: only the latest such list counts, the
//! earlier lists are history (see [`ApprovalBook::apply`]).

use std::collections::BTreeMap;

use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::{LedgerPosition, Uuid};
use serde::{Deserialize, Serialize};

/// Earlier operator command: approve one provider setting for a list of
/// topics. It now records one keyed approval per listed topic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApproveDataProcessing {
    pub provider: String,
    pub model_id: String,
    pub purpose: String,
    pub store_responses: bool,
    pub hosted_tools: Vec<String>,
    pub approver_id: Uuid,
    pub approved_topic_ids: Vec<Uuid>,
    #[serde(default)]
    pub criteria: ApprovalCriteria,
}

/// Earlier list-shaped approval event. Read-only: no command produces it any
/// more, and its canonical encoding is frozen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataProcessingApproved {
    pub provider: String,
    pub model_id: String,
    pub purpose: String,
    pub store_responses: bool,
    pub hosted_tools: Vec<String>,
    pub approver_id: Uuid,
    pub approved_topic_ids: Vec<Uuid>,
}

impl CanonicalEncode for DataProcessingApproved {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("approved_topic_ids", &self.approved_topic_ids);
        enc.field("approver_id", &self.approver_id);
        enc.field("hosted_tools", &self.hosted_tools);
        enc.field("model_id", &self.model_id);
        enc.field("provider", &self.provider);
        enc.field("purpose", &self.purpose);
        enc.field("store_responses", &self.store_responses);
        enc.finish_map();
    }
}

/// The minimum approval criteria (DF-3) an operator can record with an
/// approval. Every part is optional: an approval recorded without them stays
/// valid and shows as "no criteria recorded". They never change what an
/// approval permits.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalCriteria {
    /// The provider does not train on the processed data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub training_use_excluded: Option<bool>,
    /// The operator accepts the provider's abuse-log retention (30 days) and
    /// its legal and harm-prevention exceptions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub abuse_log_retention_accepted: Option<bool>,
    /// The operator's own words on that retention and its exceptions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub abuse_log_note: Option<String>,
    /// Date (`YYYY-MM-DD`) the provider's subprocessor list was reviewed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subprocessors_reviewed_on: Option<String>,
}

impl CanonicalEncode for ApprovalCriteria {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("abuse_log_note", &self.abuse_log_note);
        enc.field(
            "abuse_log_retention_accepted",
            &self.abuse_log_retention_accepted,
        );
        enc.field("subprocessors_reviewed_on", &self.subprocessors_reviewed_on);
        enc.field("training_use_excluded", &self.training_use_excluded);
        enc.finish_map();
    }
}

impl ApprovalCriteria {
    /// All three criteria are on record: no training use, the abuse-log
    /// retention accepted with a written note, and a dated subprocessor review.
    pub fn is_recorded(&self) -> bool {
        self.validate_complete().is_ok()
    }

    /// The web form requires all criteria; the trusted operator paths do not.
    pub fn validate_complete(&self) -> Result<(), DataProcessingError> {
        if self.training_use_excluded != Some(true) {
            return Err(DataProcessingError::Criteria("training_use_excluded"));
        }
        if self.abuse_log_retention_accepted != Some(true) {
            return Err(DataProcessingError::Criteria(
                "abuse_log_retention_accepted",
            ));
        }
        if self
            .abuse_log_note
            .as_deref()
            .is_none_or(|note| note.trim().is_empty())
        {
            return Err(DataProcessingError::Criteria("abuse_log_note"));
        }
        if !self
            .subprocessors_reviewed_on
            .as_deref()
            .is_some_and(is_iso_date)
        {
            return Err(DataProcessingError::Criteria("subprocessors_reviewed_on"));
        }
        Ok(())
    }
}

/// `YYYY-MM-DD` with a plausible month and day. Calendar exactness is not a
/// domain rule; the date is the operator's statement of when they looked.
fn is_iso_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let numeric = |range: core::ops::Range<usize>| bytes[range].iter().all(u8::is_ascii_digit);
    if !numeric(0..4) || !numeric(5..7) || !numeric(8..10) {
        return false;
    }
    let month: u32 = value[5..7].parse().unwrap_or(0);
    let day: u32 = value[8..10].parse().unwrap_or(0);
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataProcessingError {
    /// A required text part of the approval is empty.
    Empty(&'static str),
    /// A criteria part is missing or not accepted.
    Criteria(&'static str),
}

impl core::fmt::Display for DataProcessingError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Empty(field) => write!(f, "{field} must not be empty"),
            Self::Criteria(field) => write!(f, "approval criteria {field} is required"),
        }
    }
}

impl std::error::Error for DataProcessingError {}

/// Approve (or replace) the processing setting of one key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetDataProcessingApproval {
    pub topic_id: Uuid,
    pub provider: String,
    pub model_id: String,
    pub purpose: String,
    pub store_responses: bool,
    pub hosted_tools: Vec<String>,
    pub approver_id: Uuid,
    #[serde(default)]
    pub criteria: ApprovalCriteria,
}

/// The current approval of one key. A later event of the same key replaces it
/// as a whole, so the latest event is also the read model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataProcessingApprovalSet {
    pub topic_id: Uuid,
    pub provider: String,
    pub model_id: String,
    pub purpose: String,
    pub store_responses: bool,
    pub hosted_tools: Vec<String>,
    pub approver_id: Uuid,
    #[serde(default)]
    pub criteria: ApprovalCriteria,
}

impl CanonicalEncode for DataProcessingApprovalSet {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("approver_id", &self.approver_id);
        enc.field("criteria", &self.criteria);
        enc.field("hosted_tools", &self.hosted_tools);
        enc.field("model_id", &self.model_id);
        enc.field("provider", &self.provider);
        enc.field("purpose", &self.purpose);
        enc.field("store_responses", &self.store_responses);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

impl DataProcessingApprovalSet {
    /// Whether this approval allows sending `topic_id`'s content to
    /// `provider`/`model_id` for `purpose`. The criteria never take part.
    pub fn permits(&self, provider: &str, model_id: &str, purpose: &str, topic_id: Uuid) -> bool {
        self.topic_id == topic_id
            && self.provider == provider
            && self.model_id == model_id
            && self.purpose == purpose
            && !self.store_responses
            && self.hosted_tools.is_empty()
    }
}

/// Withdraw the approval of one key: nothing is sent for it until a new
/// approval is recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevokeDataProcessingApproval {
    pub topic_id: Uuid,
    pub provider: String,
    pub purpose: String,
    pub revoked_by: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataProcessingApprovalRevoked {
    pub topic_id: Uuid,
    pub provider: String,
    pub purpose: String,
    pub revoked_by: Uuid,
}

impl CanonicalEncode for DataProcessingApprovalRevoked {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("provider", &self.provider);
        enc.field("purpose", &self.purpose);
        enc.field("revoked_by", &self.revoked_by);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

/// One keyed approval per listed topic, in list order, duplicates dropped.
pub fn decide(command: ApproveDataProcessing) -> Vec<DataProcessingApprovalSet> {
    let mut seen = Vec::with_capacity(command.approved_topic_ids.len());
    command
        .approved_topic_ids
        .iter()
        .filter(|topic_id| {
            let first = !seen.contains(*topic_id);
            seen.push(**topic_id);
            first
        })
        .map(|topic_id| DataProcessingApprovalSet {
            topic_id: *topic_id,
            provider: command.provider.clone(),
            model_id: command.model_id.clone(),
            purpose: command.purpose.clone(),
            store_responses: command.store_responses,
            hosted_tools: command.hosted_tools.clone(),
            approver_id: command.approver_id,
            criteria: command.criteria.clone(),
        })
        .collect()
}

pub fn decide_set(
    command: SetDataProcessingApproval,
) -> Result<DataProcessingApprovalSet, DataProcessingError> {
    for (name, value) in [
        ("provider", &command.provider),
        ("model_id", &command.model_id),
        ("purpose", &command.purpose),
    ] {
        if value.trim().is_empty() {
            return Err(DataProcessingError::Empty(name));
        }
    }
    Ok(DataProcessingApprovalSet {
        topic_id: command.topic_id,
        provider: command.provider,
        model_id: command.model_id,
        purpose: command.purpose,
        store_responses: command.store_responses,
        hosted_tools: command.hosted_tools,
        approver_id: command.approver_id,
        criteria: command.criteria,
    })
}

pub fn decide_revoke(
    command: RevokeDataProcessingApproval,
) -> Result<DataProcessingApprovalRevoked, DataProcessingError> {
    for (name, value) in [
        ("provider", &command.provider),
        ("purpose", &command.purpose),
    ] {
        if value.trim().is_empty() {
            return Err(DataProcessingError::Empty(name));
        }
    }
    Ok(DataProcessingApprovalRevoked {
        topic_id: command.topic_id,
        provider: command.provider,
        purpose: command.purpose,
        revoked_by: command.revoked_by,
    })
}

/// Current state of one approval key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalKeyState {
    /// Approvals and withdrawals of the key so far; the first approval is 1.
    /// A key seeded from the earlier list-shaped event starts at 1.
    pub version: u64,
    /// The latest approval of the key. After a withdrawal it stays as the
    /// record of what was withdrawn; `revoked_by` says it no longer applies.
    pub approval: DataProcessingApprovalSet,
    pub revoked_by: Option<Uuid>,
    /// Ledger position of the key's latest event.
    pub position: LedgerPosition,
}

impl ApprovalKeyState {
    /// The approval in force, `None` once withdrawn.
    pub fn current(&self) -> Option<&DataProcessingApprovalSet> {
        self.revoked_by.is_none().then_some(&self.approval)
    }
}

type KeyOf = (Uuid, String, String);

/// Fold of the approval events of a whole ledger in ledger order.
///
/// Cutover rule: an earlier list-shaped event restarts the book from its own
/// list (each listed topic becomes version 1 of its key); an earlier list never
/// adds to a later one. Real ledgers hold such events only before the first
/// keyed one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApprovalBook {
    keys: BTreeMap<KeyOf, ApprovalKeyState>,
}

impl ApprovalBook {
    pub fn apply(&mut self, event: &crate::DomainEvent, position: LedgerPosition) {
        match event {
            crate::DomainEvent::DataProcessingApproved(list) => {
                self.keys.clear();
                for topic_id in &list.approved_topic_ids {
                    self.keys.insert(
                        (*topic_id, list.provider.clone(), list.purpose.clone()),
                        ApprovalKeyState {
                            version: 1,
                            approval: DataProcessingApprovalSet {
                                topic_id: *topic_id,
                                provider: list.provider.clone(),
                                model_id: list.model_id.clone(),
                                purpose: list.purpose.clone(),
                                store_responses: list.store_responses,
                                hosted_tools: list.hosted_tools.clone(),
                                approver_id: list.approver_id,
                                criteria: ApprovalCriteria::default(),
                            },
                            revoked_by: None,
                            position,
                        },
                    );
                }
            }
            crate::DomainEvent::DataProcessingApprovalSet(set) => {
                let key = (set.topic_id, set.provider.clone(), set.purpose.clone());
                let version = self.keys.get(&key).map_or(0, |state| state.version) + 1;
                self.keys.insert(
                    key,
                    ApprovalKeyState {
                        version,
                        approval: set.clone(),
                        revoked_by: None,
                        position,
                    },
                );
            }
            crate::DomainEvent::DataProcessingApprovalRevoked(revoked) => {
                let key = (
                    revoked.topic_id,
                    revoked.provider.clone(),
                    revoked.purpose.clone(),
                );
                if let Some(state) = self.keys.get_mut(&key) {
                    state.version += 1;
                    state.revoked_by = Some(revoked.revoked_by);
                    state.position = position;
                }
            }
            _ => {}
        }
    }

    pub fn key(&self, topic_id: Uuid, provider: &str, purpose: &str) -> Option<&ApprovalKeyState> {
        self.keys
            .get(&(topic_id, provider.to_owned(), purpose.to_owned()))
    }

    /// Every key of one topic, ordered by `(provider, purpose)`.
    pub fn topic_keys(&self, topic_id: Uuid) -> Vec<&ApprovalKeyState> {
        self.keys
            .iter()
            .filter(|((topic, _, _), _)| *topic == topic_id)
            .map(|(_, state)| state)
            .collect()
    }
}
