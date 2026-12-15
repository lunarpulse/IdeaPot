// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Every attention item kind tag, hashed into the item key. One registry: a
//! new kind is added here and nowhere else, and the test below keeps every tag
//! distinct (two kinds sharing a tag could share a key).

pub(in crate::services::attention) const CLAIM_DISPUTE: &str = "claim_dispute";
pub(in crate::services::attention) const CLAIM_REVIEW_NEEDED: &str = "claim_review_needed";
pub(in crate::services::attention) const CLIENT_ANSWER_TO_YOUR_QUESTION: &str =
    "client_answer_to_your_question";
pub(in crate::services::attention) const CLIENT_REVIEW_RECORDED: &str = "client_review_recorded";
pub(in crate::services::attention) const CLIENT_STATEMENT_CHANGED_CONTEXT: &str =
    "client_statement_changed_context";
pub(in crate::services::attention) const DECISION_CONDITIONS_CHANGED: &str =
    "decision_conditions_changed";
pub(in crate::services::attention) const DECISION_DISSENT: &str = "decision_dissent";
pub(in crate::services::attention) const DECISION_PREMISE_CHANGED: &str =
    "decision_premise_changed";
pub(in crate::services::attention) const EXECUTION_JUDGMENT_REQUESTED: &str =
    "execution_judgment_requested";
pub(in crate::services::attention) const EXPERT_ANSWER_RECEIVED: &str = "expert_answer_received";
pub(in crate::services::attention) const EXPERT_DECLINE_RECEIVED: &str = "expert_decline_received";
pub(in crate::services::attention) const INCOMING_REQUEST: &str = "incoming_request";
pub(in crate::services::attention) const OBJECTION_ON_YOUR_CLAIM: &str = "objection_on_your_claim";
pub(in crate::services::attention) const PREMISE_CHANGED: &str = "premise_changed";
pub(in crate::services::attention) const RECONSIDERATION_OPEN: &str = "reconsideration_open";
pub(in crate::services::attention) const SCOPE_OBJECTION_JUDGMENT: &str =
    "scope_objection_judgment";
pub(in crate::services::attention) const SCOPE_OBJECTION_RESULT: &str = "scope_objection_result";
pub(in crate::services::attention) const SCOPE_OBJECTION_UNRESOLVED: &str =
    "scope_objection_unresolved";
pub(in crate::services::attention) const STATEMENT_NOT_CURRENT: &str = "statement_not_current";
pub(in crate::services::attention) const UNDERSTANDING_OUTDATED: &str = "understanding_outdated";
pub(in crate::services::attention) const UNRESOLVED_OBJECTION: &str = "unresolved_objection";
pub(in crate::services::attention) const UNSENT_REQUEST: &str = "unsent_request";
pub(in crate::services::attention) const ARTIFACT_DRAFT_REVIEW_NEEDED: &str =
    "artifact_draft_review_needed";
pub(in crate::services::attention) const DELIVERED_VERSION_CHANGED: &str =
    "delivered_version_changed";
pub(in crate::services::attention) const DELIVERY_CONFIRMATION_PENDING: &str =
    "delivery_confirmation_pending";
pub(in crate::services::attention) const CONNECTOR_SCOPE_REVOKED: &str = "connector_scope_revoked";
pub(in crate::services::attention) const CONNECTOR_ACCESS_LOST: &str = "connector_access_lost";
pub(in crate::services::attention) const CONNECTOR_UNCONFIRMED: &str = "connector_unconfirmed";
pub(in crate::services::attention) const CONNECTOR_NEWER_VERSION: &str = "connector_newer_version";
pub(in crate::services::attention) const CONNECTOR_REVIEWED_VERSION_UNAVAILABLE: &str =
    "connector_reviewed_version_unavailable";

/// Every tag, for the collision test.
#[cfg(test)]
pub(in crate::services::attention) const ALL: &[&str] = &[
    CLAIM_DISPUTE,
    CLAIM_REVIEW_NEEDED,
    CLIENT_ANSWER_TO_YOUR_QUESTION,
    CLIENT_REVIEW_RECORDED,
    CLIENT_STATEMENT_CHANGED_CONTEXT,
    DECISION_CONDITIONS_CHANGED,
    DECISION_DISSENT,
    DECISION_PREMISE_CHANGED,
    EXECUTION_JUDGMENT_REQUESTED,
    EXPERT_ANSWER_RECEIVED,
    EXPERT_DECLINE_RECEIVED,
    INCOMING_REQUEST,
    OBJECTION_ON_YOUR_CLAIM,
    PREMISE_CHANGED,
    RECONSIDERATION_OPEN,
    SCOPE_OBJECTION_JUDGMENT,
    SCOPE_OBJECTION_RESULT,
    SCOPE_OBJECTION_UNRESOLVED,
    STATEMENT_NOT_CURRENT,
    UNDERSTANDING_OUTDATED,
    UNRESOLVED_OBJECTION,
    UNSENT_REQUEST,
    ARTIFACT_DRAFT_REVIEW_NEEDED,
    DELIVERED_VERSION_CHANGED,
    DELIVERY_CONFIRMATION_PENDING,
    CONNECTOR_SCOPE_REVOKED,
    CONNECTOR_ACCESS_LOST,
    CONNECTOR_UNCONFIRMED,
    CONNECTOR_NEWER_VERSION,
    CONNECTOR_REVIEWED_VERSION_UNAVAILABLE,
];

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    #[test]
    fn every_kind_tag_is_distinct() {
        let distinct: BTreeSet<&str> = super::ALL.iter().copied().collect();
        assert_eq!(distinct.len(), super::ALL.len());
    }
}
