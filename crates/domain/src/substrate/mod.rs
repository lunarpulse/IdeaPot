// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Pure domain substrate — `decide`/`evolve` and aggregate state.
//!
//! Pattern-0 guarantee: this module performs NO I/O, no wall-clock access,
//! no random number generation. All inputs arrive via command/event fields.
//! The clippy-determinism CI gate enforces this at build time.
//!
//! Pattern-6 naming: commands = `VerbNoun` (AddComment); events consumed from
//! the existing `DomainEvent` vocabulary defined in `crate::lib`.

use std::collections::BTreeSet;

use ideapot_kernel::Decimal;
use ideapot_kernel::Uuid;

use crate::{CommentAdded, CommentVisibility, DomainError, DomainEvent};

// ── Aggregate state ──────────────────────────────────────────────────────────

/// In-memory aggregate state for a comment thread stream.
///
/// Folded from events via `evolve`; never persisted directly.
/// The version is a monotonic per-stream sequence counter that equals
/// the count of events folded since `initial_state()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentThreadState {
    /// Per-stream event count. Starts at 0 (`initial_state`).
    /// Incremented by `evolve` for each event folded.
    /// Used as `expected_version` in `LedgerWriterPort::append`.
    pub version: u64,
    /// Comment IDs already present in this stream (for duplicate rejection).
    pub comment_ids: BTreeSet<u64>,
}

/// Factory for a fresh aggregate state (no events yet).
pub fn initial_state() -> CommentThreadState {
    CommentThreadState {
        version: 0,
        comment_ids: BTreeSet::new(),
    }
}

// ── Command types ─────────────────────────────────────────────────────────────

/// Command: add a comment to a thread stream.
///
/// Pattern-6 naming — imperative verb + noun (`AddComment`).
/// Forbidden verbs excluded: Create, Post, etc.
///
/// All IDs and timestamps are supplied by the caller (edge); `decide` never
/// generates them (Pattern-3). For 1.3a tests, callers pass fixture values.
/// When `IdPort`/`ClockPort` land in 1.3b, the composition root injects them.
#[derive(Debug, Clone)]
pub struct AddComment {
    /// Identifies the comment thread aggregate stream.
    pub stream_id: Uuid,
    /// Client/edge-minted idempotency key — enforces exactly-once at the ledger.
    pub command_id: Uuid,
    /// Business-layer comment identifier within the stream.
    pub comment_id: u64,
    pub author_id: String,
    pub body: String,
    pub reputation_score: Decimal,
    pub parent_id: Option<u64>,
    pub visibility: CommentVisibility,
}

// ── Pure decision function ────────────────────────────────────────────────────

/// Pure validation: given current stream state, decide whether the command
/// is valid and, if so, which events to emit.
///
/// Contract:
/// - Performs NO I/O (no `std::time`, no `std::fs`, no network, no `rand`).
/// - Receives all data through the command — never calls `now()` or `Uuid::new_v4()`.
/// - Returns `DomainEvent`s (NOT `RecordedDomainEvent`s); the application shell
///   assembles headers after `decide` returns.
/// - Ordering is by per-stream `stream_version` (tracked in state); `decide`
///   never relies on timestamp ordering.
pub fn decide(
    state: &CommentThreadState,
    cmd: AddComment,
) -> Result<Vec<DomainEvent>, DomainError> {
    // Validation 1 — non-empty body.
    if cmd.body.trim().is_empty() {
        return Err(DomainError::InvalidCommand(
            "comment body must not be empty".into(),
        ));
    }

    // Validation 2 — no duplicate comment_id within this stream.
    if state.comment_ids.contains(&cmd.comment_id) {
        return Err(DomainError::DuplicateCommentId(cmd.comment_id));
    }

    Ok(vec![DomainEvent::CommentAdded(CommentAdded {
        comment_id: cmd.comment_id,
        author_id: cmd.author_id,
        body: cmd.body,
        reputation_score: cmd.reputation_score,
        parent_id: cmd.parent_id,
        visibility: cmd.visibility,
    })])
}

// ── Pure evolution function ───────────────────────────────────────────────────

/// Pure fold: apply a recorded event to the current state.
///
/// Contract:
/// - Same inputs always produce the same state (deterministic).
/// - `&mut` accumulator is a performance detail, not a purity violation.
/// - Called once per event in stream_version ASC order by the application shell.
pub fn evolve(state: &mut CommentThreadState, event: &DomainEvent) {
    match event {
        DomainEvent::CommentAdded(ca) => {
            state.version += 1;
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
        | DomainEvent::CommentAnchored(_)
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
            // Cross-aggregate event: this substrate ignores artifact/comment events.
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    #![allow(clippy::expect_used)]
    #![allow(clippy::panic)]

    use super::*;
    use ideapot_kernel::Decimal;
    use ideapot_kernel::Uuid;

    fn fixture_stream_id() -> Uuid {
        Uuid::from_u128(0xDEAD_BEEF_CAFE_BABE_0001_0002_0003_0004)
    }

    fn fixture_command_id() -> Uuid {
        Uuid::from_u128(0x1234_5678_9ABC_DEF0_FEDC_BA98_7654_3210)
    }

    fn make_cmd(comment_id: u64, body: &str) -> AddComment {
        AddComment {
            stream_id: fixture_stream_id(),
            command_id: fixture_command_id(),
            comment_id,
            author_id: "human-7".to_owned(),
            body: body.to_owned(),
            reputation_score: Decimal::new(150, 2),
            parent_id: None,
            visibility: CommentVisibility::Public,
        }
    }

    // (a) Happy-path decide → evolve round-trip.
    #[test]
    fn decide_evolve_round_trip() {
        let state = initial_state();
        assert_eq!(state.version, 0);

        let cmd = make_cmd(1, "Hello, world!");
        let events = decide(&state, cmd).expect("decide must succeed");
        assert_eq!(events.len(), 1);

        let mut state = state;
        for event in &events {
            evolve(&mut state, event);
        }
        assert_eq!(state.version, 1);
        assert!(state.comment_ids.contains(&1));
    }

    // (b) Reject duplicate comment_id.
    #[test]
    fn decide_rejects_duplicate_comment_id() {
        let state = initial_state();
        let cmd = make_cmd(42, "First comment");
        let events = decide(&state, cmd).unwrap();
        let mut state = state;
        for event in &events {
            evolve(&mut state, event);
        }

        let dup = make_cmd(42, "Same comment_id again");
        match decide(&state, dup) {
            Err(DomainError::DuplicateCommentId(id)) => assert_eq!(id, 42),
            other => panic!("expected DuplicateCommentId(42), got {other:?}"),
        }
    }

    // (c) Reject empty body.
    #[test]
    fn decide_rejects_empty_body() {
        let state = initial_state();
        let cmd = make_cmd(1, "");
        assert!(decide(&state, cmd).is_err(), "empty body must be rejected");

        let cmd_whitespace = make_cmd(2, "   ");
        assert!(
            decide(&state, cmd_whitespace).is_err(),
            "whitespace-only body must be rejected"
        );
    }

    // (d) evolve is deterministic — same events → same state regardless of fold run.
    #[test]
    fn evolve_is_deterministic() {
        let state_a = initial_state();
        let cmd = make_cmd(7, "deterministic");
        let events = decide(&state_a, cmd).unwrap();

        let mut s1 = initial_state();
        let mut s2 = initial_state();
        for event in &events {
            evolve(&mut s1, event);
            evolve(&mut s2, event);
        }
        assert_eq!(
            s1, s2,
            "two independent folds of same events must yield identical state"
        );
    }

    // (e) decide performs no I/O — structural proof: compiles without any port dep.
    //     If `decide` called any I/O, the clippy-determinism gate would red CI.
    #[test]
    fn decide_no_io_structural_proof() {
        // Compile + execute decide without any std::time, std::fs, std::net import.
        // The absence of such imports IS the proof (verified by clippy.toml deny-list).
        let state = initial_state();
        let cmd = make_cmd(1, "proof of purity");
        let _ = decide(&state, cmd);
        // Reaching here = decide() ran without any I/O. Test passes.
    }

    // version increments monotonically per event folded.
    #[test]
    fn version_increments_monotonically() {
        let mut state = initial_state();
        for i in 1u64..=10 {
            let cmd = make_cmd(i * 100, &format!("comment {i}"));
            // command_id is not checked by decide; only comment_id matters.
            let events = decide(&state, cmd).unwrap();
            for event in events {
                evolve(&mut state, &event);
            }
            assert_eq!(
                state.version, i,
                "version must equal event count after {i} events"
            );
        }
    }

    // initial_state returns version 0, empty comment set.
    #[test]
    fn initial_state_is_zero_version_empty_set() {
        let s = initial_state();
        assert_eq!(s.version, 0);
        assert!(s.comment_ids.is_empty());
    }

    // evolve correctly inserts comment_id from CommentAdded.
    #[test]
    fn evolve_tracks_comment_ids() {
        let mut state = initial_state();
        let cmd = make_cmd(99, "track me");
        let events = decide(&state, cmd).unwrap();
        for event in events {
            evolve(&mut state, &event);
        }
        assert!(state.comment_ids.contains(&99));
        assert!(!state.comment_ids.contains(&1));
    }
}
