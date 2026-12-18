// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Whether one deletion request is complete, derived by reading (8.8).
//!
//! [`assess`] stores nothing. In one call it reads what 8.5-8.7 made readable
//! and what operators stated, and sums them:
//!
//! 1. every stored text of the request is gone from the store and an erasure
//!    record names it;
//! 2. every file key of the request reads `Missing` in a blob store whose
//!    retention settings are confirmed (no blob store: not confirmed);
//! 3. the trace of AI outputs is complete (an output with no recorded
//!    provenance has unknown dependencies);
//! 4. a verified recovery record holds the request's deletion effect and the
//!    restored ledger reflects it;
//! 5. every tracked backup or provider copy is confirmed gone, and for each
//!    kind an operator's inventory statement is later than every registration
//!    of that kind. The product cannot find those copies itself, so an
//!    inventory nobody attested is never read as an empty one.
//!
//! Anything missing, wrong or unreadable is a [`Blocker`]; the set of
//! blockers is the closed list of what remains, and an empty list is the only
//! `Complete`. Nothing here is text: ids, counts, closed codes and the
//! operator's opaque labels.
//!
//! A bundle that was already exported or handed over is a copy outside the
//! product. [`assess`] names those exports ([`OutsideCopy`]) and nothing more:
//! it never writes to the delivery stream, notifies anyone, or says a bundle
//! was taken back (D82), and an outside copy does not block completion.

use std::collections::BTreeSet;

use crate::ports::retention::{
    validate_label, CopyKind, Gone, GoneEvidence, RetainedCopy, RetentionTrackerPort,
};
use crate::recovery_erasure::{
    blobs_read_removed, removed_by_reading, texts_read_removed, RestoredErasurePorts,
};
use crate::recovery_replay::{confirm_deletions, Reflected, VerifiedRecord};
use crate::services::concept::fold_concepts;
use crate::services::deletion_targets::{RemovalTargets, TraceStatus};
use crate::services::delivery::fold_delivery;
use crate::{
    ClockPort, ConceptSource, ConceptState, DomainEvent, ExportedItem, Uuid, WorkbenchSnapshot,
};

/// How long a tracked copy is still retained.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Remaining {
    /// The known retention end is this many microseconds away.
    Until { micros_left: i64 },
    /// The known retention end has passed; the copy is not yet confirmed gone.
    Elapsed,
    /// The retention end is not known.
    Unknown,
}

impl Remaining {
    fn of(retain_until_micros: Option<i64>, now_micros: i64) -> Self {
        match retain_until_micros {
            None => Self::Unknown,
            Some(end) if end > now_micros => Self::Until {
                micros_left: end.saturating_sub(now_micros),
            },
            Some(_) => Self::Elapsed,
        }
    }
}

/// Why a request is not complete. Closed: a new reason is a new variant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Blocker {
    /// A stored text of the request is still readable, or its erasure record
    /// is missing, or the store could not be read.
    TextsNotRemoved,
    /// A file key of the request is still readable, no blob store is
    /// configured, or its retention settings cannot be confirmed.
    BlobsNotRemoved,
    /// AI outputs with no recorded provenance exist.
    TraceIncomplete { untraced: usize },
    /// No verified recovery record holds the request's deletion effect, or
    /// the restored ledger does not reflect it.
    RecordNotDurable,
    /// A tracked copy is not confirmed gone.
    CopyRetained {
        kind: CopyKind,
        label: String,
        remaining: Remaining,
    },
    /// Nobody stated that every copy of this kind is registered, or a copy
    /// was registered after the statement.
    InventoryUnattested { kind: CopyKind },
}

impl Blocker {
    /// The closed code of the reason.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::TextsNotRemoved => "texts-not-removed",
            Self::BlobsNotRemoved => "blobs-not-removed",
            Self::TraceIncomplete { .. } => "trace-incomplete",
            Self::RecordNotDurable => "record-not-durable",
            Self::CopyRetained { .. } => "copy-retained",
            Self::InventoryUnattested { .. } => "inventory-unattested",
        }
    }
}

/// One tracked copy as it stands now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyStatus {
    pub kind: CopyKind,
    pub label: String,
    pub registered_at_micros: i64,
    pub retain_until_micros: Option<i64>,
    pub gone: Option<Gone>,
    /// `None` once the copy is confirmed gone.
    pub remaining: Option<Remaining>,
}

/// An export that was already made, and the delivery statement about it when a
/// member made one. The product does not hold the exported file any more and
/// does not take it back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutsideCopy {
    /// The topic's export number.
    pub export: u64,
    /// The topic's delivery number of the statement about it, if any.
    pub delivery: Option<u64>,
}

/// Where the request's deletion effect stands in the recovery record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordState {
    /// The verified record holds the effect in this segment and the ledger
    /// reflects it.
    Durable { sequence: u64 },
    /// The verified record holds no deletion effect for the material.
    NotInRecord,
    /// No verified record was given.
    NotChecked,
    /// The record holds the effect but the ledger does not reflect it.
    NotReflected,
}

/// The derived completion of one deletion request. Ids, flags, counts and
/// closed reasons; never a body, a title or a digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletionStatus {
    pub request_event_id: Uuid,
    pub material_id: Uuid,
    pub topic_id: Uuid,
    pub texts_removed: bool,
    pub blobs_removed: bool,
    pub trace: TraceStatus,
    pub record: RecordState,
    pub copies: Vec<CopyStatus>,
    pub outside_copies: Vec<OutsideCopy>,
    pub blockers: Vec<Blocker>,
}

impl DeletionStatus {
    /// Whether nothing remains: no blocker. Outside copies never count.
    pub fn complete(&self) -> bool {
        self.blockers.is_empty()
    }
}

/// Why a request could not be assessed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssessError {
    /// The topic holds no such deletion request.
    NoSuchRequest,
    /// A store could not be read. Not a verdict: nothing is said.
    Unavailable,
}

impl AssessError {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::NoSuchRequest => "no-such-request",
            Self::Unavailable => "unavailable",
        }
    }
}

impl core::fmt::Display for AssessError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for AssessError {}

/// Why a copy statement was not recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyError {
    /// The label is empty, too long or has a character outside
    /// `[A-Za-z0-9._:-]`.
    BadLabel,
    /// No copy with this kind and label is registered for the request.
    NoSuchCopy,
    /// `RetentionElapsed` was claimed before the known retention end.
    NotElapsed {
        retain_until_micros: i64,
        now_micros: i64,
    },
    /// `RetentionElapsed` was claimed for a copy whose retention end is not
    /// known.
    UnknownRetention,
    /// The inventory statement was refused: a stored text or file key of the
    /// request is not confirmed removed by reading.
    NotRemoved,
    /// The topic holds no such deletion request.
    NoSuchRequest,
    /// A store could not be read or written.
    Unavailable,
}

impl CopyError {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::BadLabel => "bad-label",
            Self::NoSuchCopy => "no-such-copy",
            Self::NotElapsed { .. } => "not-elapsed",
            Self::UnknownRetention => "unknown-retention",
            Self::NotRemoved => "not-removed",
            Self::NoSuchRequest => "no-such-request",
            Self::Unavailable => "unavailable",
        }
    }
}

impl core::fmt::Display for CopyError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for CopyError {}

impl From<AssessError> for CopyError {
    fn from(error: AssessError) -> Self {
        match error {
            AssessError::NoSuchRequest => Self::NoSuchRequest,
            AssessError::Unavailable => Self::Unavailable,
        }
    }
}

/// The removal list of one request, read from one snapshot.
async fn targets_of(
    erasure: &RestoredErasurePorts<'_>,
    topic_id: Uuid,
    request_event_id: Uuid,
) -> Result<(WorkbenchSnapshot, RemovalTargets), AssessError> {
    let snapshot = erasure
        .workbench
        .workbench_snapshot(topic_id)
        .await
        .map_err(|_| AssessError::Unavailable)?
        .ok_or(AssessError::NoSuchRequest)?;
    let targets = RemovalTargets::trace(&snapshot, erasure.sessions, request_event_id)
        .await
        .map_err(|_| AssessError::Unavailable)?
        .ok_or(AssessError::NoSuchRequest)?;
    // The uploads reserved for the material and never committed are removable
    // too; a read failure is "unavailable", never "no uploads".
    let targets = targets
        .with_reserved_uploads(erasure.text, erasure.replay.clock.now_micros())
        .await
        .map_err(|_| AssessError::Unavailable)?;
    Ok((snapshot, targets))
}

/// Derives the completion of the deletion request `request_event_id` of
/// `topic_id`. Read only: nothing is written, notified or stored, and a
/// second call on unchanged stores gives the same answer.
///
/// `record` is the recovery record the caller verified (`gate`); without one
/// the request cannot be complete.
pub async fn assess(
    erasure: RestoredErasurePorts<'_>,
    tracker: &dyn RetentionTrackerPort,
    record: Option<&VerifiedRecord>,
    topic_id: Uuid,
    request_event_id: Uuid,
) -> Result<DeletionStatus, AssessError> {
    let (snapshot, targets) = targets_of(&erasure, topic_id, request_event_id).await?;
    let material_id = targets.material_id();

    let texts_removed = texts_read_removed(&erasure, &targets).await;
    let blobs_removed = blobs_read_removed(&erasure, &targets).await;
    let trace = targets.trace_status();
    let record_status = record_state(&erasure, record, material_id, request_event_id).await?;

    let now = erasure.replay.clock.now_micros();
    let records = tracker
        .load(request_event_id)
        .await
        .map_err(|_| AssessError::Unavailable)?;
    let copies: Vec<CopyStatus> = records
        .copies
        .iter()
        .map(|copy| CopyStatus {
            kind: copy.kind,
            label: copy.label.clone(),
            registered_at_micros: copy.registered_at_micros,
            retain_until_micros: copy.retain_until_micros,
            gone: copy.gone,
            remaining: copy
                .gone
                .is_none()
                .then(|| Remaining::of(copy.retain_until_micros, now)),
        })
        .collect();

    let outside = outside_copies(&snapshot, &targets)?;

    let mut blockers = Vec::new();
    if !texts_removed {
        blockers.push(Blocker::TextsNotRemoved);
    }
    if !blobs_removed {
        blockers.push(Blocker::BlobsNotRemoved);
    }
    if let TraceStatus::Incomplete { untraced } = trace {
        blockers.push(Blocker::TraceIncomplete { untraced });
    }
    if !matches!(record_status, RecordState::Durable { .. }) {
        blockers.push(Blocker::RecordNotDurable);
    }
    for copy in &copies {
        if let Some(remaining) = copy.remaining {
            blockers.push(Blocker::CopyRetained {
                kind: copy.kind,
                label: copy.label.clone(),
                remaining,
            });
        }
    }
    for kind in CopyKind::ALL {
        let latest_registration = records
            .copies
            .iter()
            .filter(|copy| copy.kind == kind)
            .map(|copy| copy.registered_at_micros)
            .max();
        let attested = records
            .attestations
            .iter()
            .filter(|attestation| attestation.kind == kind)
            .any(|attestation| {
                latest_registration.is_none_or(|at| attestation.attested_at_micros > at)
            });
        if !attested {
            blockers.push(Blocker::InventoryUnattested { kind });
        }
    }

    Ok(DeletionStatus {
        request_event_id,
        material_id,
        topic_id,
        texts_removed,
        blobs_removed,
        trace,
        record: record_status,
        copies,
        outside_copies: outside,
        blockers,
    })
}

/// Where the request's deletion effect stands in `record` and in the ledger.
async fn record_state(
    erasure: &RestoredErasurePorts<'_>,
    record: Option<&VerifiedRecord>,
    material_id: Uuid,
    request_event_id: Uuid,
) -> Result<RecordState, AssessError> {
    let Some(record) = record else {
        return Ok(RecordState::NotChecked);
    };
    let positions = record.deletion_positions();
    if !positions
        .iter()
        .any(|position| position.material_id == material_id)
    {
        return Ok(RecordState::NotInRecord);
    }
    let effects: Vec<_> = record
        .effects()
        .into_iter()
        .filter(|effect| effect.material_id == Some(material_id))
        .collect();
    let confirmations = confirm_deletions(erasure.replay, &effects)
        .await
        .map_err(|_| AssessError::Unavailable)?;
    let reflected = confirmations.iter().find(|confirmation| {
        confirmation.request_event_id == Some(request_event_id)
            && confirmation.reflected.is_durable()
            && confirmation.reflected != Reflected::TargetAbsent
    });
    let Some(reflected) = reflected else {
        return Ok(RecordState::NotReflected);
    };
    Ok(positions
        .iter()
        .find(|position| position.cause_event_id == reflected.cause_event_id)
        .map_or(RecordState::NotInRecord, |position| RecordState::Durable {
            sequence: position.sequence,
        }))
}

/// The exports whose recorded inputs come from the material (its registration
/// or revision events, or a text on the removal list) or whose concept or
/// relation items cite it. Read only.
fn outside_copies(
    snapshot: &WorkbenchSnapshot,
    targets: &RemovalTargets,
) -> Result<Vec<OutsideCopy>, AssessError> {
    let material_id = targets.material_id();
    let events: BTreeSet<Uuid> = snapshot
        .events
        .iter()
        .filter(|recorded| match &recorded.event {
            DomainEvent::MaterialRegistered(event) => event.material_id == material_id,
            DomainEvent::MaterialRevised(event) => event.material_id == material_id,
            _ => false,
        })
        .map(|recorded| recorded.header.event_id)
        .collect();
    let listed: BTreeSet<(Uuid, u64)> = targets
        .targets()
        .iter()
        .flat_map(|target| target.content.iter())
        .map(|reference| (reference.content_id, reference.version))
        .collect();
    let delivery = fold_delivery(snapshot).map_err(|_| AssessError::Unavailable)?;
    if delivery.exports.is_empty() {
        return Ok(Vec::new());
    }
    let concepts = fold_concepts(snapshot).map_err(|_| AssessError::Unavailable)?;
    Ok(delivery
        .exports
        .iter()
        .filter(|record| {
            record.exported.inputs.iter().any(|input| {
                events.contains(&input.event_id)
                    || input.content.as_ref().is_some_and(|content| {
                        listed.contains(&(content.content_id, content.version))
                    })
            }) || record
                .exported
                .items
                .iter()
                .any(|item| cites_material(&concepts, item, material_id))
        })
        .map(|record| OutsideCopy {
            export: record.exported.export,
            delivery: record
                .delivery
                .as_ref()
                .map(|delivery| delivery.confirmed.delivery),
        })
        .collect())
}

/// Whether an exported concept or relation, at the version the bundle
/// carried, names the material among its sources.
fn cites_material(concepts: &ConceptState, item: &ExportedItem, material_id: Uuid) -> bool {
    let from_material = |sources: &[ConceptSource]| {
        sources.iter().any(|source| {
            matches!(source, ConceptSource::Material { material_id: cited, .. } if *cited == material_id)
        })
    };
    match item {
        ExportedItem::OfficialRecord { .. } | ExportedItem::ArtifactDraft { .. } => false,
        ExportedItem::Concept { concept, meanings } => meanings.iter().any(|carried| {
            concepts
                .meaning(*concept, carried.meaning)
                .is_some_and(|record| {
                    record
                        .versions()
                        .any(|v| v.version == carried.version && from_material(&v.sources))
                })
        }),
        ExportedItem::Relation { relation, version } => {
            concepts.relation(*relation).is_some_and(|record| {
                record
                    .versions()
                    .any(|v| v.version == *version && from_material(&v.sources))
            })
        }
    }
}

/// Whether the topic holds the deletion request. Read only. The copy
/// statements call it first so a mistyped request id never creates a row.
pub async fn ensure_request(
    erasure: &RestoredErasurePorts<'_>,
    topic_id: Uuid,
    request_event_id: Uuid,
) -> Result<(), CopyError> {
    targets_of(erasure, topic_id, request_event_id)
        .await
        .map(|_| ())
        .map_err(CopyError::from)
}

/// Registers a backup or provider copy of the request's material. The first
/// registration of the same (request, kind, label) stays and is returned
/// again. Registering a copy ends the validity of an earlier inventory
/// statement of its kind. The request is not looked up here: callers that
/// take an id from an operator call [`ensure_request`] first.
pub async fn register_copy(
    tracker: &dyn RetentionTrackerPort,
    clock: &dyn ClockPort,
    request_event_id: Uuid,
    kind: CopyKind,
    label: &str,
    retain_until_micros: Option<i64>,
) -> Result<RetainedCopy, CopyError> {
    if !validate_label(label) {
        return Err(CopyError::BadLabel);
    }
    tracker
        .register(&RetainedCopy {
            request_event_id,
            kind,
            label: label.to_owned(),
            registered_at_micros: clock.now_micros(),
            retain_until_micros,
            gone: None,
        })
        .await
        .map_err(|_| CopyError::Unavailable)
}

/// Records that a registered copy is gone. `RetentionElapsed` is accepted
/// only when the retention end is known and now is at or after it; otherwise
/// the row is left as it was. `RemovedByOperator` is the operator's
/// statement and the product does not check it. The first confirmation
/// stays: confirming a copy that is already gone returns it unchanged, for
/// either evidence, and checks nothing again.
pub async fn confirm_copy_gone(
    tracker: &dyn RetentionTrackerPort,
    clock: &dyn ClockPort,
    request_event_id: Uuid,
    kind: CopyKind,
    label: &str,
    evidence: GoneEvidence,
) -> Result<RetainedCopy, CopyError> {
    if !validate_label(label) {
        return Err(CopyError::BadLabel);
    }
    let now = clock.now_micros();
    if evidence == GoneEvidence::RetentionElapsed {
        let records = tracker
            .load(request_event_id)
            .await
            .map_err(|_| CopyError::Unavailable)?;
        let copy = records
            .copies
            .iter()
            .find(|copy| copy.kind == kind && copy.label == label)
            .ok_or(CopyError::NoSuchCopy)?;
        if copy.gone.is_some() {
            return Ok(copy.clone());
        }
        match copy.retain_until_micros {
            None => return Err(CopyError::UnknownRetention),
            Some(end) if end > now => {
                return Err(CopyError::NotElapsed {
                    retain_until_micros: end,
                    now_micros: now,
                })
            }
            Some(_) => {}
        }
    }
    tracker
        .mark_gone(request_event_id, kind, label, now, evidence)
        .await
        .map_err(|_| CopyError::Unavailable)?
        .ok_or(CopyError::NoSuchCopy)
}

/// Records the operator's statement that every copy of `kind` is registered
/// for the request. Accepted only when reading shows the request's stored
/// texts and file keys removed: a backup made after that holds no body. The
/// statement is the operator's and the product does not check it; it is valid
/// only while no later copy of the kind is registered.
pub async fn attest_inventory(
    erasure: RestoredErasurePorts<'_>,
    tracker: &dyn RetentionTrackerPort,
    topic_id: Uuid,
    request_event_id: Uuid,
    kind: CopyKind,
) -> Result<(), CopyError> {
    let (_, targets) = targets_of(&erasure, topic_id, request_event_id).await?;
    if !removed_by_reading(&erasure, &targets).await {
        return Err(CopyError::NotRemoved);
    }
    tracker
        .attest(request_event_id, kind, erasure.replay.clock.now_micros())
        .await
        .map_err(|_| CopyError::Unavailable)
}
