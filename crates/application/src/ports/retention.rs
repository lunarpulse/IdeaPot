// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! What a deletion request cannot remove at once, written down by people (8.8).
//!
//! The product removes stored text (8.5) and file bytes (8.6) itself and
//! confirms it by reading. It cannot open a backup set or a provider's log, so
//! it cannot know which copies of a request's material still exist there.
//! This port holds only what an operator states: which copies exist for one
//! request (kind and an opaque label), how long each is known to be retained,
//! when it was confirmed gone, and that the list of copies of one kind is
//! complete (an attestation). Nothing here is a verdict: the completion
//! judgment ([`crate::services::deletion_completion::assess`]) is derived on
//! each read from these facts and the stores, and is never stored.
//!
//! A label names a copy ("nightly-2026-12-17", "provider-log-3"): never a
//! body, a title or a digest. Every store gives the same answers: the first
//! registration of a (request, kind, label) wins and is returned again, the
//! first gone confirmation wins, an attestation keeps its latest time, and one
//! request's rows are never read for another.

use async_trait::async_trait;

use crate::{PortError, Uuid};

/// Longest label, in characters.
pub const MAX_LABEL_CHARS: usize = 80;

/// Whether `label` is a label the tracker accepts: 1 to 80 characters of
/// `[A-Za-z0-9._:-]`.
pub fn validate_label(label: &str) -> bool {
    !label.is_empty()
        && label.chars().count() <= MAX_LABEL_CHARS
        && label
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '-'))
}

/// Where a copy the product cannot reach is kept. Closed on purpose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CopyKind {
    /// A backup set of the installation.
    Backup,
    /// A copy held by a model or other service provider.
    Provider,
}

impl CopyKind {
    pub const ALL: [Self; 2] = [Self::Backup, Self::Provider];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Backup => "backup",
            Self::Provider => "provider",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "backup" => Some(Self::Backup),
            "provider" => Some(Self::Provider),
            _ => None,
        }
    }
}

/// Why a copy is stated to be gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoneEvidence {
    /// The copy's known retention end has passed. Accepted only when the end
    /// is known and now is at or after it.
    RetentionElapsed,
    /// An operator states the copy was removed. The product did not check it.
    RemovedByOperator,
}

impl GoneEvidence {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RetentionElapsed => "retention_elapsed",
            Self::RemovedByOperator => "removed_by_operator",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "retention_elapsed" => Some(Self::RetentionElapsed),
            "removed_by_operator" => Some(Self::RemovedByOperator),
            _ => None,
        }
    }
}

/// When and why a copy was confirmed gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gone {
    pub at_micros: i64,
    pub evidence: GoneEvidence,
}

/// One copy of a request's material that the product cannot remove itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetainedCopy {
    /// The deletion request event the copy belongs to.
    pub request_event_id: Uuid,
    pub kind: CopyKind,
    pub label: String,
    pub registered_at_micros: i64,
    /// When the copy's retention is known to end; `None` when unknown.
    pub retain_until_micros: Option<i64>,
    pub gone: Option<Gone>,
}

/// An operator's statement that every copy of `kind` is registered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Attestation {
    pub request_event_id: Uuid,
    pub kind: CopyKind,
    pub attested_at_micros: i64,
}

/// Everything tracked for one request. `copies` is in `(kind, label)` order;
/// `attestations` has at most one row per kind, in kind order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RetentionRecords {
    pub copies: Vec<RetainedCopy>,
    pub attestations: Vec<Attestation>,
}

impl RetentionRecords {
    /// Whether the operator's statement that every copy of `kind` is
    /// registered still holds: a statement of the kind exists and is newer
    /// than the latest registration of the kind. A store removes the statement
    /// itself when it inserts a new label (see [`RetentionTrackerPort::register`]),
    /// so a registration that lands after the statement never leaves it valid
    /// whatever time the registration was stamped with; the time comparison
    /// still holds for rows written before stores did that.
    pub fn attested(&self, kind: CopyKind) -> bool {
        let latest_registration = self
            .copies
            .iter()
            .filter(|copy| copy.kind == kind)
            .map(|copy| copy.registered_at_micros)
            .max();
        self.attestations
            .iter()
            .filter(|attestation| attestation.kind == kind)
            .any(|attestation| {
                latest_registration.is_none_or(|at| attestation.attested_at_micros > at)
            })
    }
}

#[async_trait]
pub trait RetentionTrackerPort: Send + Sync {
    /// Records `copy` for its request. The same (request, kind, label) again
    /// keeps the first row unchanged and returns it. `copy.gone` is not
    /// stored: a copy is registered as retained and confirmed gone later.
    ///
    /// The first insertion of a (request, kind, label) removes the request's
    /// attestation of that kind, atomically with the insert, whatever
    /// `registered_at_micros` says; a duplicate removes nothing.
    async fn register(&self, copy: &RetainedCopy) -> Result<RetainedCopy, PortError>;

    /// Records that a registered copy is gone. `None` when no such copy is
    /// registered; the first confirmation stays and is returned again.
    async fn mark_gone(
        &self,
        request_event_id: Uuid,
        kind: CopyKind,
        label: &str,
        at_micros: i64,
        evidence: GoneEvidence,
    ) -> Result<Option<RetainedCopy>, PortError>;

    /// Records the statement that every copy of `kind` is registered. Only a
    /// later time than the stored one replaces it. After a registration
    /// removed the statement, this writes a fresh row.
    async fn attest(
        &self,
        request_event_id: Uuid,
        kind: CopyKind,
        at_micros: i64,
    ) -> Result<(), PortError>;

    /// The rows of one request, and no other request's.
    async fn load(&self, request_event_id: Uuid) -> Result<RetentionRecords, PortError>;

    /// The id of the blob store the ledger is bound to (8.30); `None` while
    /// the ledger is unbound. Absence read from a blob store counts only when
    /// that store's marker holds this id.
    async fn blob_store_binding(&self) -> Result<Option<Uuid>, PortError>;

    /// Binds the ledger to the blob store `store_id`. The first binding wins
    /// and is returned again: a different id given later keeps the first and
    /// returns it.
    async fn bind_blob_store(&self, store_id: Uuid) -> Result<Uuid, PortError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_short_opaque_identifiers() {
        assert!(validate_label("nightly-2026-12-17"));
        assert!(validate_label("a.b_c:d-E9"));
        assert!(validate_label(&"x".repeat(MAX_LABEL_CHARS)));
        assert!(!validate_label(""));
        assert!(!validate_label(&"x".repeat(MAX_LABEL_CHARS + 1)));
        assert!(!validate_label("has space"));
        assert!(!validate_label("title/with/slash"));
        assert!(!validate_label("한글"));
    }

    #[test]
    fn kinds_and_evidence_round_trip_their_codes() {
        for kind in CopyKind::ALL {
            assert_eq!(CopyKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(CopyKind::parse("Backup"), None);
        for evidence in [
            GoneEvidence::RetentionElapsed,
            GoneEvidence::RemovedByOperator,
        ] {
            assert_eq!(GoneEvidence::parse(evidence.as_str()), Some(evidence));
        }
        assert_eq!(GoneEvidence::parse("gone"), None);
    }
}
