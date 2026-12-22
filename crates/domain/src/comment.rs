// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Comment aggregate — the real, production comment system (own stream).
//!
//! Architecture: comments have their OWN stream, separate from the artifact
//! stream (architecture.md line 537: "comment (own stream — hotspot)"). This
//! module does NOT import `crate::artifact` — cross-aggregate references go
//! by ID only (architecture.md line 569). Anchor validation against the
//! artifact's `span_anchors` is the HANDLER's responsibility
//! (`application::services::comment_handler`), not `decide()`'s.
//!
//! Pattern-0 guarantee: this module performs NO I/O, no wall-clock access, no
//! random number generation. All IDs and timestamps arrive via the command
//! (Pattern-3, edge-minted).
//!
//! **The reference `CommentThread` aggregate in `substrate/mod.rs` is NOT the
//! production comment system — this module replaces it.** `substrate::mod`
//! stays unchanged (its golden vectors are frozen scaffolding for the
//! canonical codec, Story 1.2).

use std::collections::BTreeSet;

use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

use crate::value::Span;
use crate::{DomainError, DomainEvent};

// ── Aggregate state ────────────────────────────────────────────────────────────

/// In-memory aggregate state for a comment stream.
///
/// Folded from events via `evolve`; never persisted directly. `version` is
/// the per-stream event count, used as `expected_version` in
/// `LedgerWriterPort::append`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentState {
    pub version: u64,
    /// Cross-aggregate reference to the artifact this comment stream belongs
    /// to (by ID — this module never imports `artifact::ArtifactState`).
    pub artifact_id: Uuid,
    /// Comment IDs already present in this stream (duplicate rejection).
    pub comment_ids: BTreeSet<Uuid>,
}

/// Factory for a fresh aggregate state (no events yet).
pub fn initial_state() -> CommentState {
    CommentState {
        version: 0,
        artifact_id: Uuid::nil(),
        comment_ids: BTreeSet::new(),
    }
}

// ── Commands ─────────────────────────────────────────────────────────────────

/// Command: anchor a rich-markdown comment to a span (Pattern-6: VerbNoun).
///
/// All IDs and timestamps are supplied by the caller (edge-minted,
/// Pattern-3); `decide` never generates them.
#[derive(Debug, Clone)]
pub struct AnchorComment {
    /// The comment stream (NOT the artifact stream).
    pub stream_id: Uuid,
    /// Idempotency key.
    pub command_id: Uuid,
    /// Edge-minted via `IdPort`.
    pub comment_id: Uuid,
    /// Cross-aggregate reference to the artifact (by ID only).
    pub artifact_id: Uuid,
    pub author_id: String,
    /// Markdown source.
    pub body: String,
    pub anchor: Span,
    /// Thread seam — recorded but rendered as a flat list in 1.9.
    pub parent_id: Option<Uuid>,
}

// ── Events ───────────────────────────────────────────────────────────────────

/// Event: a rich-markdown comment was anchored to a span (Pattern-6: NounVerbed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommentAnchored {
    pub comment_id: Uuid,
    pub artifact_id: Uuid,
    pub author_id: String,
    pub body: String,
    pub anchor: Span,
    pub parent_id: Option<Uuid>,
}

// ── Canonical encoding ───────────────────────────────────────────────────────

impl CanonicalEncode for CommentAnchored {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("anchor", &self.anchor);
        enc.field("artifact_id", &self.artifact_id);
        enc.field("author_id", &self.author_id);
        enc.field("body", &self.body);
        enc.field("comment_id", &self.comment_id);
        enc.field("parent_id", &self.parent_id);
        enc.finish_map();
    }
}

// ── Pure decision function ────────────────────────────────────────────────────

/// Pure validation: given current comment-stream state, decide whether the
/// command is valid and, if so, which events to emit.
///
/// Contract:
/// - Performs NO I/O — receives all data through the command.
/// - Does NOT validate `cmd.anchor.anchor_id` against the artifact's
///   `span_anchors` — that cross-aggregate check is the handler's job
///   (this aggregate never imports `artifact::ArtifactState`).
/// - Returns `DomainEvent`s (NOT `RecordedDomainEvent`s); the application
///   shell assembles headers after `decide` returns.
pub fn decide(state: &CommentState, cmd: AnchorComment) -> Result<Vec<DomainEvent>, DomainError> {
    if cmd.body.trim().is_empty() {
        return Err(DomainError::InvalidCommand(
            "comment body must not be empty".into(),
        ));
    }

    if state.comment_ids.contains(&cmd.comment_id) {
        return Err(DomainError::DuplicateComment(cmd.comment_id));
    }

    Ok(vec![DomainEvent::CommentAnchored(CommentAnchored {
        comment_id: cmd.comment_id,
        artifact_id: cmd.artifact_id,
        author_id: cmd.author_id,
        body: cmd.body,
        anchor: cmd.anchor,
        parent_id: cmd.parent_id,
    })])
}

// ── Pure evolution function ───────────────────────────────────────────────────

/// Pure fold: apply a recorded event to the current comment-stream state.
///
/// Ignores events belonging to other aggregates (cross-aggregate pattern,
/// established in Story 1.8).
pub fn evolve(state: &mut CommentState, event: &DomainEvent) {
    match event {
        DomainEvent::CommentAnchored(ca) => {
            state.version += 1;
            state.artifact_id = ca.artifact_id;
            state.comment_ids.insert(ca.comment_id);
        }
        DomainEvent::AiSession(_)
        | DomainEvent::ExpertExchange(_)
        | DomainEvent::Notification(_)
        | DomainEvent::Execution(_)
        | DomainEvent::AlignmentRecorded(_)
        | DomainEvent::StanceRecorded(_)
        | DomainEvent::DecisionProposed(_)
        | DomainEvent::DecisionRevised(_)
        | DomainEvent::DecisionStatementRecorded(_)
        | DomainEvent::DecisionOfficialized(_)
        | DomainEvent::Reconsideration(_)
        | DomainEvent::ScopeObjection(_)
        | DomainEvent::ClientRelay(_)
        | DomainEvent::GeneratedArtifact(_)
        | DomainEvent::Concept(_)
        | DomainEvent::Delivery(_)
        | DomainEvent::ConnectorScope(_)
        | DomainEvent::TopicKeyQuestionPosed(_)
        | DomainEvent::DataProcessingApproved(_)
        | DomainEvent::DataProcessingApprovalSet(_)
        | DomainEvent::DataProcessingApprovalRevoked(_)
        | DomainEvent::AnchorReceiptRecorded(_)
        | DomainEvent::ArtifactImported(_)
        | DomainEvent::ArtifactVersionCreated(_)
        | DomainEvent::ArtifactLinkedToTopic(_)
        | DomainEvent::ArtifactImpactRecorded(_)
        | DomainEvent::CommentAdded(_)
        | DomainEvent::ConstitutionAmended(_)
        | DomainEvent::ConstitutionGenesis(_)
        | DomainEvent::RoundOpened(_)
        | DomainEvent::TopicMemberAdmitted(_)
        | DomainEvent::TopicMemberRemoved(_)
        | DomainEvent::TopicMemberRelated(_)
        | DomainEvent::TopicPurposeRevised(_)
        | DomainEvent::TopicProfileRevised(_)
        | DomainEvent::TopicInvariantProposed(_)
        | DomainEvent::TopicInvariantRevised(_)
        | DomainEvent::MaterialRegistered(_)
        | DomainEvent::MaterialRevised(_)
        | DomainEvent::MaterialWithdrawn(_)
        | DomainEvent::MaterialDeletionRequested(_)
        | DomainEvent::MaterialAccessLost(_)
        | DomainEvent::MaterialUpstreamChanged(_)
        | DomainEvent::MaterialAccessRestored(_)
        | DomainEvent::TopicContextAdvanced(_)
        | DomainEvent::AlignmentInvalidated(_)
        | DomainEvent::ClaimRecorded(_)
        | DomainEvent::ClaimReviewed(_)
        | DomainEvent::ClaimRelated(_)
        | DomainEvent::ObjectionRaised(_)
        | DomainEvent::ObjectionPositionMaintained(_)
        | DomainEvent::ObjectionResolved(_)
        | DomainEvent::ItemShared(_)
        | DomainEvent::ShareStopped(_)
        | DomainEvent::SharingAdminDesignated(_)
        | DomainEvent::SharingAdminRevoked(_)
        | DomainEvent::SharingDefaultSet(_)
        | DomainEvent::TopicOpened(_) => {
            // Cross-aggregate event: this aggregate ignores non-comment events.
        }
    }
}

// ── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
#[allow(clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn test_span() -> Span {
        Span {
            anchor_id: "a1b2c3d4e5f6".to_owned(),
            text_quote: crate::value::TextQuoteSelector {
                exact: "selected text here".to_owned(),
                prefix: "some prefix context chars ".to_owned(),
                suffix: " some suffix context chars".to_owned(),
            },
            text_position: crate::value::TextPositionSelector { start: 10, end: 28 },
        }
    }

    fn test_command(stream_id: Uuid, comment_id: Uuid) -> AnchorComment {
        AnchorComment {
            stream_id,
            command_id: Uuid::from_u128(0xCCCC_0001),
            comment_id,
            artifact_id: Uuid::from_u128(0xAAAA_0001),
            author_id: "dev-stub-user".to_owned(),
            body: "This paragraph needs clarification.".to_owned(),
            anchor: test_span(),
            parent_id: None,
        }
    }

    #[test]
    fn decide_happy_path_emits_comment_anchored_with_w3c_selectors() {
        let state = initial_state();
        let stream_id = Uuid::from_u128(0x1111_0001);
        let comment_id = Uuid::from_u128(0x2222_0001);
        let cmd = test_command(stream_id, comment_id);

        let events = decide(&state, cmd).expect("decide should succeed for valid comment");
        assert_eq!(events.len(), 1);
        match &events[0] {
            DomainEvent::CommentAnchored(ca) => {
                assert_eq!(ca.comment_id, comment_id);
                assert_eq!(ca.artifact_id, Uuid::from_u128(0xAAAA_0001));
                assert_eq!(ca.author_id, "dev-stub-user");
                assert_eq!(ca.anchor.anchor_id, "a1b2c3d4e5f6");
                assert_eq!(ca.anchor.text_quote.exact, "selected text here");
                assert_eq!(ca.anchor.text_position.start, 10);
                assert_eq!(ca.anchor.text_position.end, 28);
                assert_eq!(ca.parent_id, None);
            }
            other => panic!("expected CommentAnchored, got {other:?}"),
        }
    }

    #[test]
    fn decide_rejects_empty_body() {
        let state = initial_state();
        let mut cmd = test_command(Uuid::from_u128(0x1111_0002), Uuid::from_u128(0x2222_0002));
        cmd.body = "   ".to_owned();

        let result = decide(&state, cmd);
        assert!(matches!(result, Err(DomainError::InvalidCommand(_))));
    }

    #[test]
    fn decide_rejects_duplicate_comment_id() {
        let stream_id = Uuid::from_u128(0x1111_0003);
        let comment_id = Uuid::from_u128(0x2222_0003);

        let mut state = initial_state();
        let events = decide(&state, test_command(stream_id, comment_id))
            .expect("first decide should succeed");
        for event in &events {
            evolve(&mut state, event);
        }

        let result = decide(&state, test_command(stream_id, comment_id));
        assert!(matches!(result, Err(DomainError::DuplicateComment(_))));
    }

    #[test]
    fn decide_at_version_zero_succeeds() {
        let state = initial_state();
        assert_eq!(state.version, 0);
        let cmd = test_command(Uuid::from_u128(0x1111_0004), Uuid::from_u128(0x2222_0004));
        assert!(decide(&state, cmd).is_ok());
    }

    #[test]
    fn evolve_updates_comment_ids_and_version() {
        let mut state = initial_state();
        let comment_id = Uuid::from_u128(0x2222_0006);
        let cmd = test_command(Uuid::from_u128(0x1111_0006), comment_id);
        let events = decide(&state, cmd).expect("decide should succeed");
        for event in &events {
            evolve(&mut state, event);
        }

        assert_eq!(state.version, 1);
        assert!(state.comment_ids.contains(&comment_id));
        assert_eq!(state.artifact_id, Uuid::from_u128(0xAAAA_0001));
    }

    #[test]
    fn decide_evolve_determinism() {
        let stream_id = Uuid::from_u128(0x1111_0007);
        let comment_id = Uuid::from_u128(0x2222_0007);

        let mut state1 = initial_state();
        let events1 = decide(&state1, test_command(stream_id, comment_id)).expect("decide 1");
        for e in &events1 {
            evolve(&mut state1, e);
        }

        let mut state2 = initial_state();
        let events2 = decide(&state2, test_command(stream_id, comment_id)).expect("decide 2");
        for e in &events2 {
            evolve(&mut state2, e);
        }

        assert_eq!(state1, state2);
        assert_eq!(events1, events2);
    }

    #[test]
    fn parent_id_thread_seam_preserved() {
        let state = initial_state();
        let parent_id = Uuid::from_u128(0x3333_000B);
        let mut cmd = test_command(Uuid::from_u128(0x1111_000B), Uuid::from_u128(0x2222_000B));
        cmd.parent_id = Some(parent_id);

        let events = decide(&state, cmd).expect("decide should succeed");
        match &events[0] {
            DomainEvent::CommentAnchored(ca) => assert_eq!(ca.parent_id, Some(parent_id)),
            other => panic!("expected CommentAnchored, got {other:?}"),
        }
    }

    #[test]
    fn canonical_encoding_is_deterministic() {
        let state = initial_state();
        let cmd = test_command(Uuid::from_u128(0x1111_0005), Uuid::from_u128(0x2222_0005));
        let events = decide(&state, cmd).expect("decide should succeed");

        let bytes1 = crate::canonicalize(&events[0]);
        let bytes2 = crate::canonicalize(&events[0]);
        assert_eq!(bytes1.as_bytes(), bytes2.as_bytes());
    }
}
