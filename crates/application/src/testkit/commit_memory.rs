// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Atomic in-memory persistence backend for the shared conformance suite.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::{Arc, Weak},
};

use async_trait::async_trait;
use ideapot_kernel::{blob::BlobKey, LedgerPosition, Uuid};
use parking_lot::Mutex;
use tokio::sync::{
    oneshot, Mutex as AsyncMutex, Notify, OwnedMutexGuard, OwnedRwLockReadGuard, RwLock,
};

use super::conformance::persistence::{
    CommitHold, CommitStage, PersistenceHarness, PersistencePorts,
};
use super::retention_memory::MemoryRetention;
use crate::{
    committed_output, holds_answer_body, into_reference, is_answer_command,
    ports::ai_session::{erased_turn_text, TurnSlot},
    ports::realtime::{EventScope, ReplayBatch, SequencedEvent},
    ports::{
        AttachmentReservation, CommandExecutionGuard, CommitBatch, CommitPort, CommitReceipt,
        ContentEraserPort, ContentStorePort, ErasedContent, IdempotencyKey, LedgerReaderPort,
        PortError, ProjectionSnapshot, ProjectionStorePort, ProjectionVersion, ProjectionWrite,
        ReservationState, RetentionTrackerPort,
    },
    ports::{ExpectedStreamVersion, TopicSnapshotGuard},
    ContentRef, MaterialAttachment, RecordedDomainEvent,
};

/// The stream-version and topic-guard checks a commit makes before it
/// writes; the dispatch recheck makes exactly these.
fn check_snapshot(
    state: &State,
    expected_versions: &[ExpectedStreamVersion],
    topic_guard: Option<&TopicSnapshotGuard>,
) -> Result<(), PortError> {
    for expected in expected_versions {
        if state
            .versions
            .get(&expected.stream_id)
            .copied()
            .unwrap_or(0)
            != expected.version
        {
            return Err(PortError::Conflict);
        }
    }
    if let Some(guard) = topic_guard {
        let tripped = state.events.iter().any(|(position, event)| {
            let scoped = position.0 > guard.snapshot_position.0
                && match &guard.scope {
                    crate::TopicSnapshotGuardScope::All => {
                        event.header.stream_id == guard.topic_id
                            || state
                                .topic_streams
                                .get(&event.header.stream_id)
                                .is_some_and(|topics| topics.contains(&guard.topic_id))
                    }
                    crate::TopicSnapshotGuardScope::MaterialGrants { .. } => {
                        guard.matches_material_grant(&event.event)
                    }
                    crate::TopicSnapshotGuardScope::ApprovalOnly => false,
                };
            scoped
                || guard.approval_position.is_some_and(|approved| {
                    position.0 > approved.0 && guard.matches_approval_key(&event.event)
                })
                || guard.deletion_position.is_some_and(|requested| {
                    position.0 > requested.0 && guard.matches_deletion_request(&event.event)
                })
                || guard.citation_position.is_some_and(|cited| {
                    position.0 > cited.0 && guard.matches_statement_citation(&event.event)
                })
        });
        if tripped {
            return Err(PortError::Conflict);
        }
    }
    Ok(())
}

/// The answer receipts that hold their answer inline, each with the output
/// its commit recorded. A receipt that cannot be read or whose output the
/// events do not name exactly once makes the whole answer unavailable.
fn inline_answers(state: &State) -> Result<Vec<(IdempotencyKey, ContentRef)>, PortError> {
    let mut found = Vec::new();
    for (key, (_, receipt)) in &state.idempotency {
        if !is_answer_command(&key.command_type) {
            continue;
        }
        let inline = holds_answer_body(&receipt.result_bytes).map_err(|_| {
            PortError::Unavailable(format!("unreadable {} receipt", key.command_type))
        })?;
        if !inline {
            continue;
        }
        let output = committed_output(
            state
                .events
                .iter()
                .filter(|(position, _)| receipt.sequence_numbers.contains(position))
                .map(|(_, recorded)| &recorded.event),
        )
        .ok_or_else(|| {
            PortError::Unavailable(format!(
                "{} receipt {}/{} commits no single output",
                key.command_type, key.scope_marker, key.key
            ))
        })?;
        found.push((key.clone(), output));
    }
    Ok(found)
}

/// The reference-only bytes of the inline receipts `wanted` selects by
/// output, computed before anything is written.
fn answer_rewrites(
    state: &State,
    wanted: impl Fn(&ContentRef) -> bool,
) -> Result<Vec<(IdempotencyKey, Vec<u8>)>, PortError> {
    let mut rewrites = Vec::new();
    for (key, output) in inline_answers(state)? {
        if !wanted(&output) {
            continue;
        }
        let bytes = state
            .idempotency
            .get(&key)
            .map(|(_, receipt)| receipt.result_bytes.as_slice())
            .unwrap_or_default();
        let rewritten = into_reference(bytes, &output).map_err(|_| {
            PortError::Unavailable(format!("unreadable {} receipt", key.command_type))
        })?;
        rewrites.push((key, rewritten));
    }
    Ok(rewrites)
}

fn apply_rewrites(state: &mut State, rewrites: Vec<(IdempotencyKey, Vec<u8>)>) {
    for (key, bytes) in rewrites {
        if let Some((_, receipt)) = state.idempotency.get_mut(&key) {
            receipt.result_bytes = bytes;
        }
    }
}

#[derive(Default)]
struct State {
    events: Vec<(LedgerPosition, RecordedDomainEvent)>,
    content: HashMap<(Uuid, u64), String>,
    /// References whose body was erased, with the request that erased it.
    erased: HashMap<(Uuid, u64), Uuid>,
    attachments: HashMap<(Uuid, u64), MaterialAttachment>,
    reservations: HashMap<BlobKey, AttachmentReservation>,
    /// Keys whose put began and was not settled by its writer (8.40).
    unsettled_puts: HashSet<BlobKey>,
    idempotency: HashMap<IdempotencyKey, ([u8; 32], CommitReceipt)>,
    versions: HashMap<Uuid, u64>,
    /// First-topic attribution for ordinary streams; additive topics for
    /// explicitly linked artifacts, matching backend ledger link discovery.
    topic_streams: HashMap<Uuid, HashSet<Uuid>>,
    projections: HashMap<String, ProjectionSnapshot>,
    handles: BTreeMap<Uuid, String>,
}

/// A single mutex is the transaction and global ordering barrier.
#[derive(Default)]
pub struct MemoryCommitPort {
    state: Mutex<State>,
    /// The commit barrier in a form that can be held across an await: a
    /// commit takes it exclusively; the dispatch recheck holds it shared, so
    /// no commit lands between the check and the provider entry.
    commit_barrier: Arc<RwLock<()>>,
    command_guards: Mutex<HashMap<IdempotencyKey, Weak<AsyncMutex<()>>>>,
    failure: Mutex<Option<CommitStage>>,
    hold: Mutex<Option<PendingHold>>,
}

impl CommandExecutionGuard for OwnedMutexGuard<()> {}
impl CommandExecutionGuard for OwnedRwLockReadGuard<()> {}

struct PendingHold {
    reached: Arc<Notify>,
    released: oneshot::Receiver<()>,
}

struct MemoryCommitHold {
    reached: Arc<Notify>,
    release: Option<oneshot::Sender<()>>,
}

#[async_trait]
impl CommitHold for MemoryCommitHold {
    async fn wait_held(&self) {
        self.reached.notified().await;
    }

    fn release(mut self: Box<Self>) {
        if let Some(release) = self.release.take() {
            let _ = release.send(());
        }
    }
}

impl MemoryCommitPort {
    /// Associates account handles with principals for workbench read-model tests.
    pub fn set_handle(&self, principal: Uuid, handle: impl Into<String>) {
        self.state.lock().handles.insert(principal, handle.into());
    }
    pub fn events(&self) -> Vec<RecordedDomainEvent> {
        self.state
            .lock()
            .events
            .iter()
            .map(|(_, event)| event.clone())
            .collect()
    }

    pub fn content(&self, reference: &ContentRef) -> Option<String> {
        self.state
            .lock()
            .content
            .get(&(reference.content_id, reference.version))
            .cloned()
    }

    pub fn event_count(&self) -> usize {
        self.state.lock().events.len()
    }

    /// The stored receipts of the AI commands that answer in a session
    /// (`AskQuestion`, `ComposeSummary`): command key id, command type and
    /// the receipt's stored bytes.
    pub fn answer_receipts(&self) -> Vec<(Uuid, String, Vec<u8>)> {
        let state = self.state.lock();
        let mut found: Vec<_> = state
            .idempotency
            .iter()
            .filter(|(key, _)| is_answer_command(&key.command_type))
            .map(|(key, (_, receipt))| {
                (
                    key.key,
                    key.command_type.clone(),
                    receipt.result_bytes.clone(),
                )
            })
            .collect();
        found.sort();
        found
    }

    /// The startup conversion of stored data: every receipt that holds its
    /// answer inline becomes its reference-only form. Nothing changes when one
    /// cannot be attributed to its output.
    pub fn convert_answer_receipts(&self) -> Result<(), PortError> {
        let mut state = self.state.lock();
        let rewrites = answer_rewrites(&state, |_| true)?;
        apply_rewrites(&mut state, rewrites);
        Ok(())
    }

    /// Replaces the stored bytes of the answer command receipt keyed `command`.
    pub fn overwrite_receipt(&self, command: Uuid, bytes: Vec<u8>) {
        let mut state = self.state.lock();
        let mut changed = 0;
        for (key, (_, receipt)) in state.idempotency.iter_mut() {
            if key.key == command && is_answer_command(&key.command_type) {
                receipt.result_bytes = bytes.clone();
                changed += 1;
            }
        }
        assert_eq!(changed, 1, "one stored receipt changes");
    }

    /// The stored places that hold `needle`: a content body or a receipt's
    /// bytes. Memory holds nothing else that carries text.
    pub fn holders_of(&self, needle: &str) -> Vec<String> {
        let state = self.state.lock();
        let mut found = Vec::new();
        if state.content.values().any(|body| body.contains(needle)) {
            found.push("topic_content.body".to_owned());
        }
        if state
            .idempotency
            .values()
            .any(|(_, receipt)| String::from_utf8_lossy(&receipt.result_bytes).contains(needle))
        {
            found.push("command_idempotency.result_bytes".to_owned());
        }
        found
    }

    pub fn fail_next_commit_at(&self, stage: CommitStage) {
        *self.failure.lock() = Some(stage);
    }

    /// Memory commits pause before taking the atomic ordering/state mutex; the
    /// `_stage` argument is ignored because memory has no per-stage commit points.
    pub fn hold_next_commit_at(&self, _stage: CommitStage) -> Box<dyn CommitHold> {
        let reached = Arc::new(Notify::new());
        let (release, released) = oneshot::channel();
        let mut hold = self.hold.lock();
        assert!(hold.is_none(), "only one commit hold may be armed");
        *hold = Some(PendingHold {
            reached: reached.clone(),
            released,
        });
        Box::new(MemoryCommitHold {
            reached,
            release: Some(release),
        })
    }

    fn fail_at(&self, stage: CommitStage) -> Result<(), PortError> {
        let mut failure = self.failure.lock();
        if *failure == Some(stage) {
            *failure = None;
            return Err(PortError::Unavailable(format!(
                "injected {stage:?} failure"
            )));
        }
        Ok(())
    }
}

#[async_trait]
impl CommitPort for MemoryCommitPort {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        let lock = {
            let mut locks = self.command_guards.lock();
            locks.retain(|_, lock| lock.strong_count() > 0);
            if let Some(lock) = locks.get(key).and_then(Weak::upgrade) {
                lock
            } else {
                let lock = Arc::new(AsyncMutex::new(()));
                locks.insert(key.clone(), Arc::downgrade(&lock));
                lock
            }
        };
        Ok(Box::new(lock.lock_owned().await))
    }

    async fn verify_snapshot(
        &self,
        topic_guard: Option<&TopicSnapshotGuard>,
        expected_versions: &[ExpectedStreamVersion],
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        let hold = Arc::clone(&self.commit_barrier).read_owned().await;
        check_snapshot(&self.state.lock(), expected_versions, topic_guard)?;
        Ok(Box::new(hold))
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        request_digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError> {
        let state = self.state.lock();
        let Some((digest, receipt)) = state.idempotency.get(key) else {
            return Ok(None);
        };
        if digest != &request_digest {
            return Err(PortError::Conflict);
        }
        Ok(Some(receipt.clone()))
    }

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        let hold = self.hold.lock().take();
        if let Some(hold) = hold {
            hold.reached.notify_one();
            let _ = hold.released.await;
        }
        let _barrier = self.commit_barrier.write().await;
        let mut state = self.state.lock();
        if let Some((digest, receipt)) = state.idempotency.get(&batch.idempotency.key) {
            if digest != &batch.idempotency.request_digest {
                return Err(PortError::Conflict);
            }
            return Ok(receipt.clone());
        }
        let mut declared = HashSet::with_capacity(batch.expected_versions.len());
        for expected in &batch.expected_versions {
            if !declared.insert(expected.stream_id) {
                return Err(PortError::Unavailable("duplicate expected stream".into()));
            }
        }
        if batch
            .events
            .iter()
            .any(|event| !declared.contains(&event.header.stream_id))
        {
            return Err(PortError::Unavailable(
                "event stream has no expected version".into(),
            ));
        }
        let mut references = HashSet::with_capacity(batch.content_writes.len());
        for write in &batch.content_writes {
            if !references.insert((write.reference.content_id, write.reference.version)) {
                return Err(PortError::Unavailable("duplicate content reference".into()));
            }
        }
        let mut materials = HashSet::with_capacity(batch.attachment_writes.len());
        for write in &batch.attachment_writes {
            if !materials.insert((write.material_id, write.version)) {
                return Err(PortError::Unavailable(
                    "duplicate attachment material version".into(),
                ));
            }
        }
        check_snapshot(&state, &batch.expected_versions, batch.topic_guard.as_ref())?;
        for reference in references {
            // An erased reference is never written again.
            if state.content.contains_key(&reference) || state.erased.contains_key(&reference) {
                return Err(PortError::Conflict);
            }
        }
        if materials
            .iter()
            .any(|material_version| state.attachments.contains_key(material_version))
        {
            return Err(PortError::Conflict);
        }
        // AD-12: every attachment's reservation must still be reserved,
        // unexpired at the batch judgment time, and owned by this principal
        // and topic; the transition is staged and applied with the batch.
        let mut committed_reservations = Vec::with_capacity(batch.attachment_writes.len());
        if !batch.attachment_writes.is_empty() {
            let now = batch
                .reservation_judged_at_micros
                .ok_or(PortError::Conflict)?;
            for write in &batch.attachment_writes {
                let key = write.attachment.blob.key;
                let valid = state.reservations.get(&key).is_some_and(|reservation| {
                    reservation.state == ReservationState::Reserved
                        && reservation.expires_at_micros > now
                        && reservation.principal_id == batch.idempotency.key.principal_id
                        && reservation.topic_id == write.topic_id
                        && reservation
                            .target_material_id
                            .is_none_or(|target| target == write.material_id)
                });
                if !valid {
                    return Err(PortError::Conflict);
                }
                committed_reservations.push(key);
            }
        }
        // Stage all writes locally; fault injection never exposes partial state.
        let mut events = Vec::with_capacity(batch.events.len());
        let mut sequence_numbers = Vec::with_capacity(batch.events.len());
        let mut cursor_tokens = Vec::with_capacity(batch.events.len());
        let mut versions = HashMap::new();
        if !batch.content_writes.is_empty() {
            self.fail_at(CommitStage::ContentWrite)?;
        }
        for (index, event) in batch.events.into_iter().enumerate() {
            let position = LedgerPosition((state.events.len() + index + 1) as u64);
            let version = versions.entry(event.header.stream_id).or_insert_with(|| {
                state
                    .versions
                    .get(&event.header.stream_id)
                    .copied()
                    .unwrap_or(0)
            });
            *version += 1;
            sequence_numbers.push(position);
            cursor_tokens.push(format!("memory:{}", position.0));
            if crate::ports::persistence::workbench_topic_of(&event.event).is_some() {
                self.fail_at(CommitStage::ProjectionUpdate)?;
            }
            events.push((position, event));
            if index == 0 {
                self.fail_at(CommitStage::AfterFirstEvent)?;
            }
        }
        self.fail_at(CommitStage::IdempotencyRecord)?;
        self.fail_at(CommitStage::TransactionCommit)?;
        let receipt = CommitReceipt {
            result_bytes: batch.idempotency.result_bytes,
            sequence_numbers,
            cursor_tokens,
        };
        for event in &events {
            // A deletion request refuses every later revision commit of an
            // upload that was reserved for the requested material.
            if let crate::DomainEvent::MaterialDeletionRequested(requested) = &event.1.event {
                for reservation in state.reservations.values_mut() {
                    if reservation.state == ReservationState::Reserved
                        && reservation.target_material_id == Some(requested.material_id)
                        && reservation.topic_id == requested.topic_id
                    {
                        reservation.state = ReservationState::Reclaiming;
                    }
                }
            }
            if let crate::DomainEvent::ArtifactLinkedToTopic(link) = &event.1.event {
                state
                    .topic_streams
                    .entry(event.1.header.stream_id)
                    .or_default()
                    .insert(link.topic_id);
            }
            if matches!(
                &event.1.event,
                crate::DomainEvent::ArtifactLinkedToTopic(_)
                    | crate::DomainEvent::ArtifactImpactRecorded(_)
            ) {
                continue;
            }
            if let Some(topic_id) = crate::ports::workbench_topic_of(&event.1.event) {
                // PostgreSQL keeps the first stream attribution; mirror it.
                state
                    .topic_streams
                    .entry(event.1.header.stream_id)
                    .or_insert_with(|| HashSet::from([topic_id]));
            }
        }
        state.events.extend(events);
        state.versions.extend(versions);
        for write in batch.content_writes {
            state.content.insert(
                (write.reference.content_id, write.reference.version),
                write.body,
            );
        }
        for write in batch.attachment_writes {
            state
                .attachments
                .insert((write.material_id, write.version), write.attachment);
        }
        for key in committed_reservations {
            if let Some(reservation) = state.reservations.get_mut(&key) {
                reservation.state = ReservationState::Committed;
            }
        }
        state.idempotency.insert(
            batch.idempotency.key,
            (batch.idempotency.request_digest, receipt.clone()),
        );
        Ok(receipt)
    }
}

#[async_trait]
impl ContentEraserPort for MemoryCommitPort {
    async fn erase(
        &self,
        cause_event_id: Uuid,
        references: &[ContentRef],
    ) -> Result<(), PortError> {
        let mut state = self.state.lock();
        let rewrites = answer_rewrites(&state, |output| references.contains(output))?;
        for reference in references {
            let key = (reference.content_id, reference.version);
            state.content.remove(&key);
            state.erased.entry(key).or_insert(cause_event_id);
        }
        apply_rewrites(&mut state, rewrites);
        Ok(())
    }

    async fn answer_receipt_bodies(
        &self,
        references: &[ContentRef],
    ) -> Result<Vec<ContentRef>, PortError> {
        let state = self.state.lock();
        let held = inline_answers(&state)?;
        Ok(references
            .iter()
            .filter(|reference| held.iter().any(|(_, output)| output == *reference))
            .cloned()
            .collect())
    }

    async fn erased(&self, references: &[ContentRef]) -> Result<Vec<ErasedContent>, PortError> {
        let state = self.state.lock();
        Ok(references
            .iter()
            .filter_map(|reference| {
                state
                    .erased
                    .get(&(reference.content_id, reference.version))
                    .map(|cause| ErasedContent {
                        reference: reference.clone(),
                        cause_event_id: *cause,
                    })
            })
            .collect())
    }

    async fn reserved_uploads(
        &self,
        material_id: Uuid,
    ) -> Result<Vec<AttachmentReservation>, PortError> {
        let state = self.state.lock();
        let mut uploads: Vec<AttachmentReservation> = state
            .reservations
            .values()
            .filter(|reservation| {
                reservation.target_material_id == Some(material_id)
                    && reservation.state != ReservationState::Committed
            })
            .cloned()
            .collect();
        uploads.sort_by_key(|reservation| (reservation.reserved_at_micros, reservation.key.0));
        Ok(uploads)
    }

    async fn unsettled_uploads(&self, material_id: Uuid) -> Result<Vec<BlobKey>, PortError> {
        let state = self.state.lock();
        let mut keys: Vec<BlobKey> = state
            .reservations
            .values()
            .filter(|reservation| {
                reservation.target_material_id == Some(material_id)
                    && reservation.state != ReservationState::Committed
                    && state.unsettled_puts.contains(&reservation.key)
            })
            .map(|reservation| reservation.key)
            .collect();
        keys.sort();
        Ok(keys)
    }
}

#[async_trait]
impl ContentStorePort for MemoryCommitPort {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        Ok(self.content(reference))
    }

    async fn attachment(
        &self,
        material_id: Uuid,
        version: u64,
    ) -> Result<Option<MaterialAttachment>, PortError> {
        Ok(self
            .state
            .lock()
            .attachments
            .get(&(material_id, version))
            .cloned())
    }

    async fn reserve_attachment(
        &self,
        reservation: &AttachmentReservation,
    ) -> Result<(), PortError> {
        if reservation.state != ReservationState::Reserved {
            return Err(PortError::Unavailable(
                "a new reservation must be reserved".into(),
            ));
        }
        let mut state = self.state.lock();
        if state.reservations.contains_key(&reservation.key) {
            return Err(PortError::Conflict);
        }
        state
            .reservations
            .insert(reservation.key, reservation.clone());
        Ok(())
    }

    async fn claim_expired_reservations(
        &self,
        now_micros: i64,
        limit: u32,
    ) -> Result<Vec<AttachmentReservation>, PortError> {
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        let mut state = self.state.lock();
        let mut pending: Vec<AttachmentReservation> = state
            .reservations
            .values()
            .filter(|reservation| reservation.state == ReservationState::Reclaiming)
            .cloned()
            .collect();
        pending.sort_by_key(|reservation| (reservation.expires_at_micros, reservation.key.0));
        pending.truncate(limit);
        let mut expired: Vec<BlobKey> = state
            .reservations
            .values()
            .filter(|reservation| {
                reservation.state == ReservationState::Reserved
                    && reservation.expires_at_micros <= now_micros
            })
            .map(|reservation| reservation.key)
            .collect();
        expired.sort_by_key(|key| (state.reservations[key].expires_at_micros, key.0));
        expired.truncate(limit - pending.len());
        for key in expired {
            if let Some(reservation) = state.reservations.get_mut(&key) {
                reservation.state = ReservationState::Reclaiming;
                pending.push(reservation.clone());
            }
        }
        Ok(pending)
    }

    async fn finish_reclaim(&self, key: &BlobKey) -> Result<(), PortError> {
        let mut state = self.state.lock();
        let reservation = state.reservations.get_mut(key).ok_or(PortError::Conflict)?;
        match reservation.state {
            ReservationState::Reclaiming | ReservationState::Reclaimed => {
                reservation.state = ReservationState::Reclaimed;
                Ok(())
            }
            ReservationState::Reserved | ReservationState::Committed => Err(PortError::Conflict),
        }
    }

    async fn reservation(&self, key: &BlobKey) -> Result<Option<AttachmentReservation>, PortError> {
        Ok(self.state.lock().reservations.get(key).cloned())
    }

    async fn begin_upload_put(&self, key: &BlobKey) -> Result<(), PortError> {
        let mut state = self.state.lock();
        if !state.reservations.contains_key(key) {
            return Err(PortError::Conflict);
        }
        state.unsettled_puts.insert(*key);
        Ok(())
    }

    async fn settle_upload_put(&self, key: &BlobKey) -> Result<(), PortError> {
        self.state.lock().unsettled_puts.remove(key);
        Ok(())
    }
}

#[async_trait]
impl LedgerReaderPort for MemoryCommitPort {
    async fn load_events(&self, stream_id: Uuid) -> Result<Vec<RecordedDomainEvent>, PortError> {
        self.load_events_from(stream_id, 0).await
    }

    async fn load_events_from(
        &self,
        stream_id: Uuid,
        after_version: u64,
    ) -> Result<Vec<RecordedDomainEvent>, PortError> {
        Ok(self
            .state
            .lock()
            .events
            .iter()
            .filter(|(_, e)| e.header.stream_id == stream_id)
            .skip(usize::try_from(after_version).unwrap_or(usize::MAX))
            .map(|(_, e)| e.clone())
            .collect())
    }

    async fn load_events_after_global(
        &self,
        after_cursor: LedgerPosition,
        scope: &EventScope,
    ) -> Result<ReplayBatch, PortError> {
        let state = self.state.lock();
        let head = state
            .events
            .last()
            .map_or(LedgerPosition::ZERO, |(p, _)| *p);
        let after_index = state.events.partition_point(|(p, _)| *p <= after_cursor);
        let watermark = state.events[after_index..]
            .iter()
            .filter(|(_, event)| scope.includes(event.header.stream_id))
            .nth(crate::ports::realtime::REPLAY_PAGE_LIMIT - 1)
            .map_or(head, |(p, _)| *p);
        let changed_streams = matches!(scope, EventScope::All).then(|| {
            state.events[after_index..]
                .iter()
                .take_while(|(p, _)| *p <= watermark)
                .map(|(_, event)| event.header.stream_id)
                .collect::<HashSet<_>>()
        });
        let mut before = BTreeMap::new();
        let mut heads = BTreeMap::new();
        let mut events = Vec::new();
        if changed_streams.as_ref().is_some_and(HashSet::is_empty) {
            return Ok(ReplayBatch {
                after_cursor,
                watermark,
                events,
                stream_versions_before: before,
                stream_versions_at_watermark: heads,
            });
        }
        for (position, event) in &state.events {
            if *position > watermark {
                break;
            }
            if !scope.includes(event.header.stream_id)
                || changed_streams
                    .as_ref()
                    .is_some_and(|streams| !streams.contains(&event.header.stream_id))
            {
                continue;
            }
            let version = heads.entry(event.header.stream_id).or_insert(0);
            *version += 1;
            if *position <= after_cursor {
                before.insert(event.header.stream_id, *version);
            } else {
                events.push(SequencedEvent {
                    cursor: *position,
                    stream_version: *version,
                    recorded: event.clone(),
                });
            }
        }
        Ok(ReplayBatch {
            after_cursor,
            watermark,
            events,
            stream_versions_before: before,
            stream_versions_at_watermark: heads,
        })
    }
}

#[async_trait]
impl ProjectionStorePort for MemoryCommitPort {
    async fn read(&self, name: &str, keys: &[String]) -> Result<ProjectionSnapshot, PortError> {
        let state = self.state.lock();
        let stored = state.projections.get(name);
        Ok(ProjectionSnapshot {
            version: stored.map_or(
                ProjectionVersion {
                    generation: 0,
                    checkpoint: LedgerPosition::ZERO,
                },
                |s| s.version,
            ),
            states: keys
                .iter()
                .filter_map(|key| {
                    stored
                        .and_then(|s| s.states.get(key))
                        .map(|value| (key.clone(), value.clone()))
                })
                .collect(),
        })
    }

    async fn publish_incremental(
        &self,
        name: &str,
        expected: ProjectionVersion,
        next: ProjectionVersion,
        writes: Vec<ProjectionWrite>,
    ) -> Result<(), PortError> {
        let mut state = self.state.lock();
        let stored =
            state
                .projections
                .entry(name.to_owned())
                .or_insert_with(|| ProjectionSnapshot {
                    version: ProjectionVersion {
                        generation: 0,
                        checkpoint: LedgerPosition::ZERO,
                    },
                    states: BTreeMap::new(),
                });
        if stored.version != expected
            || next.generation != expected.generation
            || next.checkpoint <= expected.checkpoint
        {
            return Err(PortError::Conflict);
        }
        for write in writes {
            match write {
                ProjectionWrite::Put { key, state } => {
                    stored.states.insert(key, state);
                }
                ProjectionWrite::Remove { key } => {
                    stored.states.remove(&key);
                }
            }
        }
        stored.version = next;
        Ok(())
    }

    async fn publish_rebuild(
        &self,
        name: &str,
        expected: ProjectionVersion,
        next: ProjectionVersion,
        states: BTreeMap<String, Vec<u8>>,
    ) -> Result<(), PortError> {
        let mut state = self.state.lock();
        let current = state.projections.get(name).map_or(
            ProjectionVersion {
                generation: 0,
                checkpoint: LedgerPosition::ZERO,
            },
            |s| s.version,
        );
        if current != expected
            || expected.generation.checked_add(1) != Some(next.generation)
            || next.checkpoint < expected.checkpoint
        {
            return Err(PortError::Conflict);
        }
        state.projections.insert(
            name.to_owned(),
            ProjectionSnapshot {
                version: next,
                states,
            },
        );
        Ok(())
    }
}
#[async_trait]
impl crate::AccessReadPort for MemoryCommitPort {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<crate::TopicAccessSnapshot>, PortError> {
        Ok(memory_access_snapshots(&self.state.lock())
            .into_iter()
            .find(|snapshot| snapshot.facts.topic_id == topic_id))
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<crate::TopicAccessSnapshot>, PortError> {
        Ok(memory_access_snapshots(&self.state.lock())
            .into_iter()
            .filter(|snapshot| {
                crate::decide_access(
                    principal,
                    ideapot_domain::access::AccessTarget::Topic(&snapshot.facts),
                ) == ideapot_domain::access::AccessDecision::Allow
            })
            .collect())
    }

    async fn sharing_administrators(&self) -> Result<crate::SharingAdministrators, PortError> {
        let events = crate::LedgerReaderPort::load_events(
            self,
            crate::sharing_policy::workspace_policy_stream_id(),
        )
        .await?;
        Ok(crate::SharingAdministrators::from_events(&events))
    }
}

fn memory_access_snapshots(state: &State) -> Vec<crate::TopicAccessSnapshot> {
    let mut topics = HashMap::<Uuid, (ideapot_domain::access::TopicAccessFacts, u64)>::new();
    for (_, recorded) in &state.events {
        let topic_id = recorded.header.stream_id;
        let entry = topics.entry(topic_id).or_insert_with(|| {
            (
                ideapot_domain::access::TopicAccessFacts {
                    topic_id,
                    members: Default::default(),
                    related: Default::default(),
                    version: 0,
                },
                0,
            )
        });
        entry.1 += 1;
        crate::evolve_topic_access(&mut entry.0, &recorded.event, entry.1);
    }
    let authorization_position = state
        .events
        .last()
        .map_or(LedgerPosition::ZERO, |(position, _)| *position);
    let mut snapshots = topics
        .into_iter()
        .filter_map(|(topic_id, (mut facts, _))| {
            let version = state.versions.get(&topic_id).copied().unwrap_or_default();
            facts.version = version;
            (version > 0).then_some(crate::TopicAccessSnapshot {
                facts,
                authorization_position,
            })
        })
        .collect::<Vec<_>>();
    snapshots.sort_by_key(|snapshot| snapshot.facts.topic_id);
    snapshots
}

#[async_trait]
impl crate::NotificationPolicyReadPort for MemoryCommitPort {
    async fn notification_policy_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<crate::NotificationPolicySnapshot>, PortError> {
        use crate::WorkbenchReadPort;
        Ok(self
            .workbench_snapshot(topic_id)
            .await?
            .map(|snapshot| crate::NotificationPolicySnapshot::from_workbench(&snapshot)))
    }
}

#[async_trait]
impl crate::WorkbenchReadPort for MemoryCommitPort {
    async fn sharing_policy_administrators(
        &self,
    ) -> Result<crate::SharingAdministrators, PortError> {
        <Self as crate::AccessReadPort>::sharing_administrators(self).await
    }

    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<crate::WorkbenchSnapshot>, PortError> {
        let state = self.state.lock();
        let Some(access) = memory_access_snapshots(&state)
            .into_iter()
            .find(|snapshot| snapshot.facts.topic_id == topic_id)
        else {
            return Ok(None);
        };
        let linked_streams: HashSet<_> = state
            .events
            .iter()
            .filter_map(|(_, recorded)| {
                matches!(&recorded.event, crate::DomainEvent::ArtifactLinkedToTopic(link)
                if link.topic_id == topic_id)
                .then_some(recorded.header.stream_id)
            })
            .collect();
        let mut events = state
            .events
            .iter()
            .filter_map(|(_, recorded)| {
                use crate::DomainEvent;
                if linked_streams.contains(&recorded.header.stream_id) {
                    return Some(recorded.clone());
                }
                let belongs = match &recorded.event {
                    DomainEvent::MaterialRegistered(event) => event.topic_id == topic_id,
                    DomainEvent::MaterialRevised(event) => event.topic_id == topic_id,
                    DomainEvent::MaterialWithdrawn(event) => event.topic_id == topic_id,
                    DomainEvent::MaterialDeletionRequested(event) => event.topic_id == topic_id,
                    DomainEvent::MaterialAccessLost(event) => event.topic_id == topic_id,
                    DomainEvent::MaterialUpstreamChanged(event) => event.topic_id == topic_id,
                    DomainEvent::MaterialAccessRestored(event) => event.topic_id == topic_id,
                    DomainEvent::TopicContextAdvanced(event) => event.topic_id == topic_id,
                    DomainEvent::ItemShared(event) => event.topic_id == topic_id,
                    DomainEvent::ShareStopped(event) => event.topic_id == topic_id,
                    DomainEvent::ClaimRecorded(event) => event.topic_id == topic_id,
                    DomainEvent::ClaimReviewed(event) => event.topic_id == topic_id,
                    DomainEvent::ClaimRelated(event) => event.topic_id == topic_id,
                    DomainEvent::ObjectionRaised(event) => event.topic_id == topic_id,
                    DomainEvent::ObjectionPositionMaintained(event) => event.topic_id == topic_id,
                    DomainEvent::ObjectionResolved(event) => event.topic_id == topic_id,
                    DomainEvent::AlignmentRecorded(event) => event.topic_id == topic_id,
                    DomainEvent::AlignmentInvalidated(event) => event.topic_id == topic_id,
                    DomainEvent::StanceRecorded(event) => event.topic_id == topic_id,
                    DomainEvent::DecisionProposed(event) => event.topic_id == topic_id,
                    DomainEvent::DecisionRevised(event) => event.topic_id == topic_id,
                    DomainEvent::DecisionStatementRecorded(event) => event.topic_id == topic_id,
                    DomainEvent::DecisionOfficialized(event) => event.topic_id == topic_id,
                    DomainEvent::Execution(event) => event.topic_id() == topic_id,
                    DomainEvent::Reconsideration(event) => event.topic_id() == topic_id,
                    DomainEvent::ScopeObjection(event) => event.topic_id() == topic_id,
                    DomainEvent::ClientRelay(event) => event.topic_id() == topic_id,
                    DomainEvent::GeneratedArtifact(event) => event.topic_id() == topic_id,
                    DomainEvent::Concept(event) => event.topic_id() == topic_id,
                    DomainEvent::Delivery(event) => event.topic_id() == topic_id,
                    DomainEvent::ConnectorScope(event) => event.topic_id() == topic_id,
                    DomainEvent::SharingAdminDesignated(_)
                    | DomainEvent::SharingAdminRevoked(_)
                    | DomainEvent::SharingDefaultSet(_) => false,
                    _ => recorded.header.stream_id == topic_id,
                };
                belongs.then(|| recorded.clone())
            })
            .collect();
        let artifact_streams =
            crate::ports::workbench::topic_artifact_snapshot(topic_id, &mut events);
        Ok(Some(crate::WorkbenchSnapshot {
            access,
            events,
            handles: state.handles.clone(),
            artifact_streams,
        }))
    }
}

fn approval_book(state: &State) -> crate::ApprovalBook {
    let mut book = crate::ApprovalBook::default();
    for (position, recorded) in &state.events {
        book.apply(&recorded.event, *position);
    }
    book
}

#[async_trait]
impl crate::DataProcessingReadPort for MemoryCommitPort {
    async fn data_processing_keys(
        &self,
        topic_id: Uuid,
    ) -> Result<crate::DataProcessingKeys, PortError> {
        let state = self.state.lock();
        Ok(crate::DataProcessingKeys {
            keys: approval_book(&state)
                .topic_keys(topic_id)
                .into_iter()
                .cloned()
                .collect(),
            position: state
                .events
                .last()
                .map_or(LedgerPosition::ZERO, |(position, _)| *position),
        })
    }

    async fn data_processing_history(
        &self,
        topic_id: Uuid,
        provider: &str,
        purpose: &str,
    ) -> Result<Vec<RecordedDomainEvent>, PortError> {
        let state = self.state.lock();
        Ok(state
            .events
            .iter()
            .filter(|(_, recorded)| match &recorded.event {
                crate::DomainEvent::DataProcessingApprovalSet(set) => {
                    set.topic_id == topic_id && set.provider == provider && set.purpose == purpose
                }
                crate::DomainEvent::DataProcessingApprovalRevoked(revoked) => {
                    revoked.topic_id == topic_id
                        && revoked.provider == provider
                        && revoked.purpose == purpose
                }
                _ => false,
            })
            .map(|(_, recorded)| recorded.clone())
            .collect())
    }
}

fn memory_session_facts(state: &State, session_id: Uuid) -> Option<(crate::AiSessionState, u64)> {
    let mut session = None;
    for (_, recorded) in &state.events {
        if recorded.header.stream_id == session_id {
            if let crate::DomainEvent::AiSession(event) = &recorded.event {
                ideapot_domain::ai_session::evolve(&mut session, event);
            }
        }
    }
    session.map(|session| {
        let version = state.versions.get(&session_id).copied().unwrap_or_default();
        (session, version)
    })
}

fn memory_content(state: &State, reference: &ContentRef) -> Result<String, PortError> {
    state
        .content
        .get(&(reference.content_id, reference.version))
        .cloned()
        .ok_or(PortError::NotFound)
}

/// The text of a turn's question or answer: the stored body, or for a
/// reference that was erased the text a reader gets of an erased output (see
/// [`crate::ports::ai_session::erased_turn_text`]). A body that is missing
/// without an erasure record is still an error.
fn memory_turn_text(
    state: &State,
    reference: &ContentRef,
    slot: TurnSlot,
) -> Result<String, PortError> {
    let key = (reference.content_id, reference.version);
    match state.content.get(&key) {
        Some(body) => Ok(body.clone()),
        None if state.erased.contains_key(&key) => Ok(erased_turn_text(slot)),
        None => Err(PortError::NotFound),
    }
}

#[async_trait]
impl crate::AiSessionReadPort for MemoryCommitPort {
    async fn session_content(
        &self,
        session_id: Uuid,
    ) -> Result<Option<crate::AiSessionView>, PortError> {
        let state = self.state.lock();
        let Some((session, version)) = memory_session_facts(&state, session_id) else {
            return Ok(None);
        };
        let mut turns = Vec::new();
        let mut insights = Vec::new();
        let mut summaries = Vec::new();
        let mut expert_requests = Vec::new();
        let mut key_question_sets = Vec::new();
        let mut automatic_runs = crate::ports::automatic_questions::AutomaticRunsFold::default();
        let mut provenance = BTreeMap::new();
        for (_, recorded) in &state.events {
            if recorded.header.stream_id != session_id {
                continue;
            }
            match &recorded.event {
                crate::DomainEvent::AiSession(event @ crate::AiSessionEvent::AutomaticRun(_)) => {
                    automatic_runs.apply(event)?
                }
                crate::DomainEvent::AiSession(
                    event @ (crate::AiSessionEvent::ExpertRequestRecorded { .. }
                    | crate::AiSessionEvent::ExpertRequestDispatched { .. }),
                ) => crate::fold_expert_request(
                    &mut expert_requests,
                    event,
                    recorded.header.event_id,
                    recorded.header.causation_id,
                    recorded.header.recorded_at,
                )?,
                crate::DomainEvent::AiSession(
                    event @ crate::AiSessionEvent::KeyQuestionsAdopted { .. },
                ) => crate::fold_key_question_set(
                    &mut key_question_sets,
                    event,
                    recorded.header.event_id,
                    recorded.header.recorded_at,
                )?,
                crate::DomainEvent::AiSession(crate::AiSessionEvent::QuestionAnswered {
                    question,
                    answer,
                    ..
                }) => turns.push(crate::SessionTurn {
                    question: memory_turn_text(&state, question, TurnSlot::Question)?,
                    answer: memory_turn_text(&state, answer, TurnSlot::Answer)?,
                    question_ref: question.clone(),
                    answer_ref: answer.clone(),
                    event_id: recorded.header.event_id,
                    provenance: None,
                }),
                crate::DomainEvent::AiSession(crate::AiSessionEvent::InsightRecorded {
                    insight_id,
                    body,
                    ..
                }) => insights.push(crate::SessionInsight {
                    insight_id: *insight_id,
                    body: body.clone(),
                }),
                crate::DomainEvent::AiSession(crate::AiSessionEvent::SummaryComposed {
                    summary_id,
                    turns,
                    materials,
                    output,
                    ..
                }) => summaries.push(crate::SessionSummary {
                    summary_id: *summary_id,
                    turns: turns.clone(),
                    materials: materials.clone(),
                    output: output.clone(),
                    provenance: None,
                }),
                crate::DomainEvent::AiSession(crate::AiSessionEvent::EvidenceUsed {
                    output_id,
                    used_content,
                    used_event_ids,
                    facilitation_mode,
                    purpose,
                    ..
                }) => {
                    provenance.insert(
                        (output_id.content_id, output_id.version),
                        crate::SessionProvenance {
                            command_id: recorded.header.causation_id,
                            output_id: output_id.clone(),
                            used_content: used_content.clone(),
                            used_event_ids: used_event_ids.clone(),
                            facilitation_mode: facilitation_mode.clone(),
                            purpose: purpose.clone(),
                        },
                    );
                }
                _ => {}
            }
        }
        for turn in &mut turns {
            turn.provenance =
                provenance.remove(&(turn.answer_ref.content_id, turn.answer_ref.version));
        }
        for summary in &mut summaries {
            summary.provenance =
                provenance.remove(&(summary.output.content_id, summary.output.version));
        }
        for request in &mut expert_requests {
            request.question = memory_content(&state, &request.question_ref)?;
            request.reason = memory_content(&state, &request.reason_ref)?;
        }
        for set in &mut key_question_sets {
            for question in &mut set.questions {
                question.question = memory_content(&state, &question.question_ref)?;
                for (reference, text) in &mut question.misunderstandings {
                    *text = memory_content(&state, reference)?;
                }
            }
        }
        let breadth_depth_checks = crate::split_breadth_depth_checks(&mut turns);
        let wording_clarifications = crate::split_wording_clarifications(&mut turns);
        let claim_drafts = crate::split_claim_drafts(&mut turns);
        let automatic_question_outputs =
            crate::ports::ai_session::split_automatic_question_outputs(&mut turns);
        let automatic_step_outputs =
            crate::ports::ai_session::split_automatic_step_outputs(&mut turns);
        let mut automatic_answers = BTreeMap::new();
        for reference in automatic_runs.recorded_answer_refs() {
            automatic_answers.insert(
                (reference.content_id, reference.version),
                memory_content(&state, &reference)?,
            );
        }
        let automatic_runs =
            automatic_runs.into_views(&automatic_question_outputs, &automatic_answers);
        Ok(Some(crate::AiSessionView {
            state: session,
            version,
            authorization_position: state
                .events
                .last()
                .map_or(LedgerPosition::ZERO, |(position, _)| *position),
            turns,
            breadth_depth_checks,
            wording_clarifications,
            claim_drafts,
            automatic_runs,
            automatic_question_outputs,
            automatic_step_outputs,
            insights,
            summaries,
            key_question_sets,
            expert_requests,
        }))
    }

    async fn session_facts(
        &self,
        session_id: Uuid,
    ) -> Result<Option<(crate::AiSessionState, u64)>, PortError> {
        Ok(memory_session_facts(&self.state.lock(), session_id))
    }

    async fn session_facts_for_topic(
        &self,
        topic_id: Uuid,
    ) -> Result<Vec<(Uuid, Uuid)>, PortError> {
        let sessions = self
            .state
            .lock()
            .events
            .iter()
            .filter_map(|(_, recorded)| match &recorded.event {
                crate::DomainEvent::AiSession(crate::AiSessionEvent::SessionOpened {
                    session_id,
                    owner_id,
                    topic_id: session_topic,
                    ..
                }) if *session_topic == topic_id => Some((*session_id, *owner_id)),
                _ => None,
            })
            .collect::<BTreeMap<_, _>>();
        Ok(sessions.into_iter().collect())
    }

    async fn topic_content(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<crate::TopicAiContext>, PortError> {
        let state = self.state.lock();
        let opened = state
            .events
            .iter()
            .find_map(|(_, recorded)| match &recorded.event {
                crate::DomainEvent::TopicOpened(event) if event.topic_id == topic_id => Some(event),
                _ => None,
            });
        let Some(opened) = opened else {
            return Ok(None);
        };
        Ok(Some(crate::TopicAiContext {
            topic_id,
            reflected_position: state
                .events
                .last()
                .map_or(LedgerPosition::ZERO, |(position, _)| *position),
            title: opened.title.clone(),
            purpose: opened.purpose.clone(),
            title_text: memory_content(&state, &opened.title)?,
            purpose_text: memory_content(&state, &opened.purpose)?,
        }))
    }

    async fn current_data_processing(
        &self,
        topic_id: Uuid,
        provider: &str,
        purpose: &str,
    ) -> Result<Option<(crate::DataProcessingApprovalSet, LedgerPosition)>, PortError> {
        let state = self.state.lock();
        let position = state
            .events
            .last()
            .map_or(LedgerPosition::ZERO, |(position, _)| *position);
        Ok(approval_book(&state)
            .key(topic_id, provider, purpose)
            .and_then(|key| key.current())
            .map(|approval| (approval.clone(), position)))
    }

    async fn expert_request_recipient(
        &self,
        session_id: Uuid,
        request_id: Uuid,
    ) -> Result<Option<Uuid>, PortError> {
        Ok(self
            .state
            .lock()
            .events
            .iter()
            .filter(|(_, recorded)| recorded.header.stream_id == session_id)
            .find_map(|(_, recorded)| match &recorded.event {
                crate::DomainEvent::AiSession(crate::AiSessionEvent::ExpertRequestRecorded {
                    request_id: recorded_request,
                    recipient_id,
                    ..
                }) if *recorded_request == request_id => Some(*recipient_id),
                _ => None,
            }))
    }

    async fn expert_exchanges_for(
        &self,
        topic_id: Uuid,
        participant: Uuid,
    ) -> Result<crate::ParticipantExpertExchanges, PortError> {
        let state = self.state.lock();
        let sessions: BTreeMap<Uuid, Uuid> = state
            .events
            .iter()
            .filter_map(|(_, recorded)| match &recorded.event {
                crate::DomainEvent::AiSession(crate::AiSessionEvent::SessionOpened {
                    session_id,
                    owner_id,
                    topic_id: session_topic,
                    ..
                }) if *session_topic == topic_id => Some((*session_id, *owner_id)),
                _ => None,
            })
            .collect();
        let mut folded: BTreeMap<Uuid, Vec<crate::ExpertRequestRecord>> = BTreeMap::new();
        let mut exchanges: BTreeMap<Uuid, crate::ExpertExchangeRecord> = BTreeMap::new();
        for (_, recorded) in &state.events {
            match &recorded.event {
                crate::DomainEvent::AiSession(
                    event @ (crate::AiSessionEvent::ExpertRequestRecorded { .. }
                    | crate::AiSessionEvent::ExpertRequestDispatched { .. }),
                ) if sessions.contains_key(&recorded.header.stream_id) => {
                    crate::fold_expert_request(
                        folded.entry(recorded.header.stream_id).or_default(),
                        event,
                        recorded.header.event_id,
                        recorded.header.causation_id,
                        recorded.header.recorded_at,
                    )?;
                }
                crate::DomainEvent::ExpertExchange(event) => {
                    crate::fold_expert_exchange(
                        exchanges
                            .entry(recorded.header.stream_id)
                            .or_insert_with(|| {
                                crate::ExpertExchangeRecord::open(recorded.header.stream_id)
                            }),
                        event,
                        recorded.header.event_id,
                        recorded.header.recorded_at,
                    )?;
                }
                _ => {}
            }
        }
        let mut entries = Vec::new();
        for (session_id, records) in folded {
            let requester_id = sessions[&session_id];
            for mut request in records {
                if request.status != ideapot_domain::ai_session::ExpertRequestStatus::Pending
                    || (requester_id != participant && request.recipient_id != participant)
                {
                    continue;
                }
                request.question = memory_content(&state, &request.question_ref)?;
                request.reason = memory_content(&state, &request.reason_ref)?;
                let mut exchange = exchanges
                    .get(&request.request_id)
                    .cloned()
                    .unwrap_or_else(|| crate::ExpertExchangeRecord::open(request.request_id));
                let (answer_ref, note_ref) = exchange.body_refs();
                let (answer_ref, note_ref) = (answer_ref.cloned(), note_ref.cloned());
                if let Some(reference) = answer_ref {
                    exchange.answer = Some(memory_content(&state, &reference)?);
                }
                if let Some(reference) = note_ref {
                    exchange.note = Some(memory_content(&state, &reference)?);
                }
                entries.push(crate::ExpertExchangeEntry {
                    session_id,
                    requester_id,
                    topic_id,
                    request,
                    exchange,
                });
            }
        }
        entries.sort_by(|a, b| {
            (b.request.dispatched_at_micros, b.request.request_id)
                .cmp(&(a.request.dispatched_at_micros, a.request.request_id))
        });
        Ok(crate::ParticipantExpertExchanges {
            entries,
            position: state
                .events
                .last()
                .map_or(LedgerPosition::ZERO, |(position, _)| *position),
        })
    }
}

/// The memory backend as a [`PersistenceHarness`]: the reference
/// implementation for the persistence and attachment lifecycle suites.
#[derive(Default)]
pub struct MemoryPersistenceHarness {
    store: Mutex<Option<Arc<MemoryCommitPort>>>,
    retention: Mutex<Option<Arc<MemoryRetention>>>,
}

impl MemoryPersistenceHarness {
    fn active(&self) -> Arc<MemoryCommitPort> {
        #[allow(clippy::expect_used)]
        self.store.lock().clone().expect("fresh store")
    }
}

#[async_trait]
impl PersistenceHarness for MemoryPersistenceHarness {
    async fn fresh(&self) -> PersistencePorts {
        let store = Arc::new(MemoryCommitPort::default());
        // The same handles every backend's fixture accounts carry (the second
        // principal of the scenarios is 999_999 where the harness has one).
        store.set_handle(Uuid::from_u128(1), "conformance-0");
        store.set_handle(Uuid::from_u128(999_999), "conformance-1");
        *self.store.lock() = Some(store.clone());
        *self.retention.lock() = Some(Arc::new(MemoryRetention::new()));
        PersistencePorts {
            commit: store.clone(),
            content: store.clone(),
            reader: store.clone(),
            sessions: store.clone(),
            workbench: store.clone(),
            notification_policy: store.clone(),
            access: store.clone(),
            data_processing: store.clone(),
            projections: store,
        }
    }
    async fn content_eraser(&self) -> Arc<dyn ContentEraserPort> {
        self.active()
    }
    async fn retention_tracker(&self) -> Arc<dyn RetentionTrackerPort> {
        #[allow(clippy::expect_used)]
        self.retention.lock().clone().expect("fresh store")
    }
    async fn fail_next_commit_at(&self, stage: CommitStage) {
        self.active().fail_next_commit_at(stage);
    }
    async fn hold_next_commit_at(&self, stage: CommitStage) -> Box<dyn CommitHold> {
        self.active().hold_next_commit_at(stage)
    }
    fn attributes_streams_to_first_topic(&self) -> bool {
        false
    }
    fn fixture_principals(&self) -> Vec<Uuid> {
        vec![Uuid::from_u128(1)]
    }
    async fn answer_receipts(&self) -> Vec<(Uuid, String, Vec<u8>)> {
        self.active().answer_receipts()
    }
    async fn overwrite_receipt(&self, command: Uuid, bytes: Vec<u8>) {
        self.active().overwrite_receipt(command, bytes);
    }
    async fn holders_of(&self, needle: &str) -> Vec<String> {
        self.active().holders_of(needle)
    }
    /// The conversion a database performs when it opens.
    async fn upgrade_stored_receipts(&self) {
        self.active()
            .convert_answer_receipts()
            .expect("startup conversion of the stored receipts");
    }
}
