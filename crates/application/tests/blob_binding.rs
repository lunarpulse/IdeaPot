// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! 8.30: absence is evidence only from the blob store the ledger is bound to.
//!
//! The decorator matrix drives [`BoundBlobEraser`] over every combination of
//! the ledger's binding and the store's marker; the bind matrix drives
//! [`bind_blob_store`] over the same states. Both use the memory store and the
//! memory retention tracker, so the matrices are the contract that the local,
//! S3, PostgreSQL and Turso implementations repeat.
//!
//! 8.37: the live decorator reads the ledger's binding on every verdict, and
//! the daemon's `reclaim_expired` finishes a reservation only after the store
//! it deleted through proves the key absent.
#![allow(clippy::expect_used)]
#![allow(clippy::panic)]

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use async_trait::async_trait;
use ideapot_application::{
    attachment_lifecycle::AttachmentLifecycle,
    bind_blob_store,
    services::attachments::{reclaim_expired, ReclaimReport},
    testkit::{
        blob_memory::MemoryBlobStore, commit_memory::MemoryCommitPort,
        determinism_fakes::FakeClock, retention_memory::MemoryRetention,
    },
    AttachmentReservation, BindError, BindingState, BlobEraserPort, BlobKey, BlobRef,
    BlobStoreError, BlobStoreIdentityPort, BlobStorePort, BoundBlobEraser, ContentStorePort,
    CopyKind, GoneEvidence, PortError, ReservationState, RetainedCopy, RetentionRecords,
    RetentionTrackerPort, Uuid,
};

const LEDGER: Uuid = Uuid::from_u128(0x30_0001);
const OTHER: Uuid = Uuid::from_u128(0x30_0002);
const FRESH: Uuid = Uuid::from_u128(0x30_0003);

/// A memory store whose marker can be made unreadable, to prove the marker is
/// read again by every call and that an unreadable one confirms nothing.
#[derive(Clone, Default)]
struct Probe {
    inner: MemoryBlobStore,
    unreadable: Arc<AtomicBool>,
}

impl Probe {
    async fn with_marker(marker: Option<Uuid>) -> Self {
        let probe = Self::default();
        if let Some(id) = marker {
            probe
                .inner
                .write_identity(id)
                .await
                .expect("write the marker");
        }
        probe
    }

    fn set_unreadable(&self, unreadable: bool) {
        self.unreadable.store(unreadable, Ordering::SeqCst);
    }

    fn as_store(&self) -> Arc<dyn BlobStoreIdentityPort> {
        Arc::new(self.clone())
    }
}

#[async_trait]
impl BlobStorePort for Probe {
    async fn put(&self, key: BlobKey, bytes: Vec<u8>) -> Result<BlobRef, BlobStoreError> {
        self.inner.put(key, bytes).await
    }

    async fn get(&self, reference: &BlobRef) -> Result<Vec<u8>, BlobStoreError> {
        self.inner.get(reference).await
    }

    async fn delete(&self, key: &BlobKey) -> Result<(), BlobStoreError> {
        self.inner.delete(key).await
    }
}

#[async_trait]
impl BlobEraserPort for Probe {
    async fn confirm_unretained(&self) -> Result<(), BlobStoreError> {
        self.inner.confirm_unretained().await
    }

    async fn confirm_key_unretained(&self, key: &BlobKey) -> Result<(), BlobStoreError> {
        self.inner.confirm_key_unretained(key).await
    }
}

#[async_trait]
impl BlobStoreIdentityPort for Probe {
    async fn read_identity(&self) -> Result<Option<Uuid>, BlobStoreError> {
        if self.unreadable.load(Ordering::SeqCst) {
            return Err(BlobStoreError::Storage("the marker is unreadable".into()));
        }
        self.inner.read_identity().await
    }

    async fn write_identity(&self, id: Uuid) -> Result<(), BlobStoreError> {
        if self.unreadable.load(Ordering::SeqCst) {
            return Err(BlobStoreError::Storage("the store is unreadable".into()));
        }
        self.inner.write_identity(id).await
    }

    async fn holds_objects(&self) -> Result<bool, BlobStoreError> {
        if self.unreadable.load(Ordering::SeqCst) {
            return Err(BlobStoreError::Storage("the store is unreadable".into()));
        }
        self.inner.holds_objects().await
    }
}

fn key(n: u128) -> BlobKey {
    BlobKey(Uuid::from_u128(n))
}

/// A reference to a key nothing was ever stored under.
fn absent(n: u128) -> BlobRef {
    BlobRef::of(key(n), b"never stored")
}

async fn store_object(store: &MemoryBlobStore, n: u128) -> (BlobRef, Vec<u8>) {
    let bytes = format!("bytes of {n}").into_bytes();
    let reference = store
        .put(key(n), bytes.clone())
        .await
        .expect("store the object");
    (reference, bytes)
}

enum Marker {
    Missing,
    Holds(Uuid),
    Unreadable,
}

struct Case {
    name: &'static str,
    ledger: Option<Uuid>,
    marker: Marker,
    state: BindingState,
}

fn cases() -> Vec<Case> {
    vec![
        Case {
            name: "bound and matching",
            ledger: Some(LEDGER),
            marker: Marker::Holds(LEDGER),
            state: BindingState::Bound,
        },
        Case {
            name: "unbound ledger, marked store",
            ledger: None,
            marker: Marker::Holds(LEDGER),
            state: BindingState::Unbound,
        },
        Case {
            name: "unbound ledger, unmarked store",
            ledger: None,
            marker: Marker::Missing,
            state: BindingState::Unbound,
        },
        Case {
            name: "bound ledger, unmarked store",
            ledger: Some(LEDGER),
            marker: Marker::Missing,
            state: BindingState::Unbound,
        },
        Case {
            name: "bound ledger, store of another installation",
            ledger: Some(LEDGER),
            marker: Marker::Holds(OTHER),
            state: BindingState::Mismatch,
        },
        Case {
            name: "bound ledger, unreadable marker",
            ledger: Some(LEDGER),
            marker: Marker::Unreadable,
            state: BindingState::Unreadable,
        },
    ]
}

async fn probe_of(marker: &Marker) -> Probe {
    match marker {
        Marker::Missing => Probe::with_marker(None).await,
        Marker::Holds(id) => Probe::with_marker(Some(*id)).await,
        Marker::Unreadable => {
            let probe = Probe::with_marker(Some(LEDGER)).await;
            probe.set_unreadable(true);
            probe
        }
    }
}

#[tokio::test]
async fn an_absence_counts_only_from_the_store_whose_marker_is_the_ledgers() {
    for case in cases() {
        let probe = probe_of(&case.marker).await;
        let marker_before = probe.inner.read_identity().await.expect("read the marker");
        let bound = BoundBlobEraser::new(probe.as_store(), case.ledger);
        let confirmed = case.state == BindingState::Bound;
        let name = case.name;

        assert_eq!(bound.state().await, case.state, "{name}: state");

        let read = bound.get(&absent(1)).await;
        if confirmed {
            assert_eq!(read, Err(BlobStoreError::Missing(key(1))), "{name}: get");
        } else {
            assert!(
                matches!(read, Err(BlobStoreError::Storage(_))),
                "{name}: an absence read is a storage error, never Missing: {read:?}"
            );
        }

        let settings = bound.confirm_unretained().await;
        let history = bound.confirm_key_unretained(&key(1)).await;
        if confirmed {
            assert_eq!(settings, Ok(()), "{name}: confirm_unretained");
            assert_eq!(history, Ok(()), "{name}: confirm_key_unretained");
        } else {
            assert!(
                matches!(settings, Err(BlobStoreError::Storage(_))),
                "{name}: confirm_unretained is {settings:?}"
            );
            assert!(
                matches!(history, Err(BlobStoreError::Storage(_))),
                "{name}: confirm_key_unretained is {history:?}"
            );
        }

        // No read created or changed a marker.
        assert_eq!(
            probe.inner.read_identity().await.expect("read the marker"),
            marker_before,
            "{name}: the marker is untouched"
        );
    }
}

#[tokio::test]
async fn a_present_object_is_truthful_in_any_store() {
    for case in cases() {
        let probe = probe_of(&case.marker).await;
        let (reference, bytes) = store_object(&probe.inner, 2).await;
        let bound = BoundBlobEraser::new(probe.as_store(), case.ledger);
        let name = case.name;

        assert_eq!(bound.get(&reference).await, Ok(bytes), "{name}: present");
        // Bytes that do not match the reference are an integrity error of a
        // stored key, not an absence: the decorator does not turn it into
        // `Storage`.
        let mismatched = BlobRef::of(key(2), b"other bytes");
        assert!(
            matches!(
                bound.get(&mismatched).await,
                Err(BlobStoreError::Integrity(_))
            ),
            "{name}: a stored key with other bytes stays an integrity error"
        );
    }
}

#[tokio::test]
async fn writes_and_removal_attempts_pass_through_unchanged() {
    for case in cases() {
        let probe = probe_of(&case.marker).await;
        let bound = BoundBlobEraser::new(probe.as_store(), case.ledger);
        let name = case.name;
        let bytes = b"a new original".to_vec();

        let stored = bound
            .put(key(3), bytes.clone())
            .await
            .unwrap_or_else(|error| panic!("{name}: put is {error:?}"));
        assert_eq!(
            probe.inner.get(&stored).await,
            Ok(bytes),
            "{name}: the bytes are in the inner store"
        );
        bound
            .delete(&key(3))
            .await
            .unwrap_or_else(|error| panic!("{name}: delete is {error:?}"));
        assert_eq!(
            probe.inner.get(&stored).await,
            Err(BlobStoreError::Missing(key(3))),
            "{name}: the delete reached the inner store"
        );
    }
}

#[tokio::test]
async fn the_marker_is_read_again_by_every_call() {
    let probe = Probe::with_marker(Some(LEDGER)).await;
    let bound = BoundBlobEraser::new(probe.as_store(), Some(LEDGER));

    assert_eq!(
        bound.get(&absent(4)).await,
        Err(BlobStoreError::Missing(key(4)))
    );
    probe.set_unreadable(true);
    assert!(
        matches!(bound.get(&absent(4)).await, Err(BlobStoreError::Storage(_))),
        "a marker that became unreadable is not remembered as good"
    );
    probe.set_unreadable(false);
    assert_eq!(
        bound.get(&absent(4)).await,
        Err(BlobStoreError::Missing(key(4))),
        "and a readable one counts again"
    );
}

/// The ledger and store of one bind scenario.
struct World {
    retention: MemoryRetention,
    store: Probe,
}

impl World {
    async fn new(ledger: Option<Uuid>, marker: Option<Uuid>, objects: bool) -> Self {
        let world = Self {
            retention: MemoryRetention::new(),
            store: Probe::with_marker(marker).await,
        };
        if let Some(id) = ledger {
            world
                .retention
                .bind_blob_store(id)
                .await
                .expect("bind the ledger");
        }
        if objects {
            store_object(&world.store.inner, 9).await;
        }
        world
    }

    async fn bind(&self, confirm: bool) -> Result<Uuid, BindError> {
        bind_blob_store(&self.retention, &self.store, confirm, FRESH).await
    }

    async fn ledger(&self) -> Option<Uuid> {
        self.retention
            .blob_store_binding()
            .await
            .expect("read the binding")
    }

    async fn marker(&self) -> Option<Uuid> {
        self.store
            .inner
            .read_identity()
            .await
            .expect("read the marker")
    }

    /// Both halves as they are now, to compare after a refusal.
    async fn halves(&self) -> (Option<Uuid>, Option<Uuid>) {
        (self.ledger().await, self.marker().await)
    }
}

#[tokio::test]
async fn bind_records_one_fresh_id_on_both_sides_of_an_empty_store_and_is_idempotent() {
    let world = World::new(None, None, false).await;

    assert_eq!(world.bind(false).await, Ok(FRESH));
    assert_eq!(world.halves().await, (Some(FRESH), Some(FRESH)));

    // A second run (with whatever fresh id it was given) changes nothing.
    let again = bind_blob_store(&world.retention, &world.store, false, OTHER).await;
    assert_eq!(again, Ok(FRESH));
    assert_eq!(world.halves().await, (Some(FRESH), Some(FRESH)));
    assert_eq!(world.store.inner.holds_objects().await, Ok(false));
}

#[tokio::test]
async fn a_bound_pair_is_bound_for_the_decorator() {
    let world = World::new(None, None, true).await;
    let id = world.bind(true).await.expect("bind");
    let bound = BoundBlobEraser::new(world.store.as_store(), world.ledger().await);
    assert_eq!(bound.state().await, BindingState::Bound);
    assert_eq!(world.marker().await, Some(id));
}

#[tokio::test]
async fn a_store_that_holds_objects_needs_the_operators_confirmation() {
    let world = World::new(None, None, true).await;

    assert_eq!(world.bind(false).await, Err(BindError::NeedsConfirmation));
    assert_eq!(
        world.halves().await,
        (None, None),
        "a refusal writes nothing"
    );

    assert_eq!(world.bind(true).await, Ok(FRESH));
    assert_eq!(world.halves().await, (Some(FRESH), Some(FRESH)));
}

#[tokio::test]
async fn a_store_marked_by_another_installation_is_adopted_only_on_an_unbound_ledger_with_confirmation(
) {
    let world = World::new(None, Some(OTHER), true).await;

    assert_eq!(world.bind(false).await, Err(BindError::ForeignMarker));
    assert_eq!(world.halves().await, (None, Some(OTHER)));

    // The operator states it is the original store: the ledger takes the
    // store's id and the marker is not rewritten.
    assert_eq!(world.bind(true).await, Ok(OTHER));
    assert_eq!(world.halves().await, (Some(OTHER), Some(OTHER)));
}

#[tokio::test]
async fn a_bound_ledger_never_takes_another_id() {
    let world = World::new(Some(LEDGER), Some(OTHER), true).await;

    for confirm in [false, true] {
        assert_eq!(
            world.bind(confirm).await,
            Err(BindError::LedgerBound),
            "confirm={confirm}"
        );
        assert_eq!(
            world.halves().await,
            (Some(LEDGER), Some(OTHER)),
            "confirm={confirm}: nothing was written"
        );
    }
}

#[tokio::test]
async fn an_empty_store_is_never_bound_to_a_bound_ledger() {
    let world = World::new(Some(LEDGER), None, false).await;

    for confirm in [false, true] {
        assert_eq!(
            world.bind(confirm).await,
            Err(BindError::EmptyStore),
            "confirm={confirm}"
        );
        assert_eq!(
            world.halves().await,
            (Some(LEDGER), None),
            "confirm={confirm}: the empty store gained no marker"
        );
    }
}

#[tokio::test]
async fn an_unmarked_store_of_a_bound_ledger_is_marked_with_the_ledgers_id_only_on_confirmation() {
    let world = World::new(Some(LEDGER), None, true).await;

    assert_eq!(world.bind(false).await, Err(BindError::NeedsConfirmation));
    assert_eq!(world.halves().await, (Some(LEDGER), None));

    assert_eq!(world.bind(true).await, Ok(LEDGER));
    assert_eq!(world.halves().await, (Some(LEDGER), Some(LEDGER)));
}

#[tokio::test]
async fn a_bound_ledger_and_its_marked_store_bind_again_without_confirmation() {
    let world = World::new(Some(LEDGER), Some(LEDGER), true).await;

    assert_eq!(world.bind(false).await, Ok(LEDGER));
    assert_eq!(world.halves().await, (Some(LEDGER), Some(LEDGER)));
}

#[tokio::test]
async fn a_store_that_cannot_be_read_binds_nothing() {
    let world = World::new(None, None, true).await;
    world.store.set_unreadable(true);

    for confirm in [false, true] {
        assert_eq!(
            world.bind(confirm).await,
            Err(BindError::Unavailable),
            "confirm={confirm}"
        );
    }
    assert_eq!(world.ledger().await, None, "the ledger stays unbound");
    assert_eq!(
        world.store.inner.read_identity().await,
        Ok(None),
        "the store gained no marker"
    );
}

#[tokio::test]
async fn the_refusal_classes_are_closed_and_distinct() {
    let classes: Vec<&str> = [
        BindError::NeedsConfirmation,
        BindError::ForeignMarker,
        BindError::LedgerBound,
        BindError::EmptyStore,
        BindError::Unavailable,
    ]
    .into_iter()
    .map(BindError::class)
    .collect();
    assert_eq!(
        classes,
        [
            "needs-confirmation",
            "foreign-marker",
            "ledger-bound",
            "empty-store",
            "unavailable"
        ]
    );
}

/// A ledger that lost a race: it reads as unbound, but when asked to bind it
/// answers with the id another operator's bind already stored.
struct LostRace {
    inner: MemoryRetention,
    winner: Uuid,
}

#[async_trait]
impl RetentionTrackerPort for LostRace {
    async fn register(&self, copy: &RetainedCopy) -> Result<RetainedCopy, PortError> {
        self.inner.register(copy).await
    }

    async fn mark_gone(
        &self,
        request_event_id: Uuid,
        kind: CopyKind,
        label: &str,
        at_micros: i64,
        evidence: GoneEvidence,
    ) -> Result<Option<RetainedCopy>, PortError> {
        self.inner
            .mark_gone(request_event_id, kind, label, at_micros, evidence)
            .await
    }

    async fn attest(
        &self,
        request_event_id: Uuid,
        kind: CopyKind,
        at_micros: i64,
    ) -> Result<(), PortError> {
        self.inner.attest(request_event_id, kind, at_micros).await
    }

    async fn load(&self, request_event_id: Uuid) -> Result<RetentionRecords, PortError> {
        self.inner.load(request_event_id).await
    }

    async fn blob_store_binding(&self) -> Result<Option<Uuid>, PortError> {
        Ok(None)
    }

    async fn bind_blob_store(&self, _store_id: Uuid) -> Result<Uuid, PortError> {
        Ok(self.winner)
    }
}

/// A ledger whose binding can be made unreadable, to prove that a live
/// wrapper treats a read error as no binding.
#[derive(Default)]
struct FlakyLedger {
    inner: MemoryRetention,
    unreadable: AtomicBool,
}

#[async_trait]
impl RetentionTrackerPort for FlakyLedger {
    async fn register(&self, copy: &RetainedCopy) -> Result<RetainedCopy, PortError> {
        self.inner.register(copy).await
    }

    async fn mark_gone(
        &self,
        request_event_id: Uuid,
        kind: CopyKind,
        label: &str,
        at_micros: i64,
        evidence: GoneEvidence,
    ) -> Result<Option<RetainedCopy>, PortError> {
        self.inner
            .mark_gone(request_event_id, kind, label, at_micros, evidence)
            .await
    }

    async fn attest(
        &self,
        request_event_id: Uuid,
        kind: CopyKind,
        at_micros: i64,
    ) -> Result<(), PortError> {
        self.inner.attest(request_event_id, kind, at_micros).await
    }

    async fn load(&self, request_event_id: Uuid) -> Result<RetentionRecords, PortError> {
        self.inner.load(request_event_id).await
    }

    async fn blob_store_binding(&self) -> Result<Option<Uuid>, PortError> {
        if self.unreadable.load(Ordering::SeqCst) {
            return Err(PortError::Unavailable("the ledger is unreadable".into()));
        }
        self.inner.blob_store_binding().await
    }

    async fn bind_blob_store(&self, store_id: Uuid) -> Result<Uuid, PortError> {
        self.inner.bind_blob_store(store_id).await
    }
}

#[tokio::test]
async fn a_live_binding_counts_from_the_verdict_after_the_ledger_is_bound() {
    let probe = Probe::with_marker(Some(LEDGER)).await;
    let ledger = Arc::new(FlakyLedger::default());
    let live = BoundBlobEraser::live(probe.as_store(), ledger.clone());

    // Built over an unbound ledger: nothing is confirmed yet.
    assert_eq!(live.state().await, BindingState::Unbound);
    assert!(matches!(
        live.get(&absent(5)).await,
        Err(BlobStoreError::Storage(_))
    ));
    assert!(matches!(
        live.confirm_key_unretained(&key(5)).await,
        Err(BlobStoreError::Storage(_))
    ));

    // The operator binds the running installation: the very next verdict counts.
    assert_eq!(ledger.bind_blob_store(LEDGER).await, Ok(LEDGER));
    assert_eq!(live.state().await, BindingState::Bound);
    assert_eq!(
        live.get(&absent(5)).await,
        Err(BlobStoreError::Missing(key(5)))
    );
    assert_eq!(live.confirm_key_unretained(&key(5)).await, Ok(()));

    // A ledger that cannot be read confirms nothing, and counts again once
    // it can be read.
    ledger.unreadable.store(true, Ordering::SeqCst);
    assert_eq!(live.state().await, BindingState::Unbound);
    assert!(matches!(
        live.confirm_unretained().await,
        Err(BlobStoreError::Storage(_))
    ));
    ledger.unreadable.store(false, Ordering::SeqCst);
    assert_eq!(live.state().await, BindingState::Bound);

    // A store marked with another id is a mismatch against the live binding.
    let foreign = Probe::with_marker(Some(OTHER)).await;
    let wrong = BoundBlobEraser::live(foreign.as_store(), ledger);
    assert_eq!(wrong.state().await, BindingState::Mismatch);
}

/// A reservation of `key(n)` that expired long before the pass below runs.
async fn reserve_expired(content: &MemoryCommitPort, n: u128) -> BlobKey {
    let reserved = key(n);
    content
        .reserve_attachment(&AttachmentReservation {
            key: reserved,
            principal_id: Uuid::from_u128(1),
            topic_id: Uuid::from_u128(2),
            state: ReservationState::Reserved,
            reserved_at_micros: 1,
            expires_at_micros: 5_000_000,
            target_material_id: None,
        })
        .await
        .expect("reserve the upload");
    reserved
}

/// One cleanup pass at a time after every reservation above has expired.
async fn reclaim(content: &MemoryCommitPort, blobs: &dyn BlobEraserPort) -> ReclaimReport {
    reclaim_expired(
        content,
        blobs,
        &FakeClock::new(10_000),
        &AttachmentLifecycle::committed(),
    )
    .await
    .expect("a cleanup pass")
}

async fn reservation_state(content: &MemoryCommitPort, reserved: BlobKey) -> ReservationState {
    content
        .reservation(&reserved)
        .await
        .expect("read the reservation")
        .expect("the reservation stands")
        .state
}

#[tokio::test]
async fn reclaim_through_a_store_the_ledger_is_not_bound_to_leaves_the_row_reclaiming() {
    let cases = [
        ("empty store without a marker", Some(LEDGER), None),
        ("another installation's marker", Some(LEDGER), Some(OTHER)),
        ("unbound ledger", None, Some(LEDGER)),
    ];
    for (name, ledger, marker) in cases {
        let content = MemoryCommitPort::default();
        let original = Probe::with_marker(Some(LEDGER)).await;
        let reserved = reserve_expired(&content, 6).await;
        let (reference, bytes) = store_object(&original.inner, 6).await;
        let retention = Arc::new(MemoryRetention::new());
        if let Some(id) = ledger {
            retention
                .bind_blob_store(id)
                .await
                .expect("bind the ledger");
        }
        let wrong = Probe::with_marker(marker).await;
        let blobs = BoundBlobEraser::live(wrong.as_store(), retention);

        let report = reclaim(&content, &blobs).await;

        assert!(report.reclaimed.is_empty(), "{name}: nothing is reclaimed");
        assert_eq!(report.failed.len(), 1, "{name}: the pass reports the row");
        assert_eq!(report.failed[0].0, reserved, "{name}: the failed key");
        assert_eq!(
            reservation_state(&content, reserved).await,
            ReservationState::Reclaiming,
            "{name}: the row stays reclaiming for the next pass"
        );
        assert_eq!(
            original.inner.get(&reference).await,
            Ok(bytes),
            "{name}: the ledger's own store keeps the object"
        );
        assert_eq!(
            wrong.inner.read_identity().await.expect("read the marker"),
            marker,
            "{name}: the pass created or changed no marker"
        );
    }
}

#[tokio::test]
async fn reclaim_through_the_bound_store_finishes_the_row_also_after_a_later_bind() {
    let content = MemoryCommitPort::default();
    let store = Probe::with_marker(Some(LEDGER)).await;
    let reserved = reserve_expired(&content, 7).await;
    let (reference, _) = store_object(&store.inner, 7).await;
    let retention = Arc::new(MemoryRetention::new());
    let blobs = BoundBlobEraser::live(store.as_store(), retention.clone());

    // The ledger is not bound yet: the delete passes through, but the absence
    // is not proven, so the row is not finished.
    let first = reclaim(&content, &blobs).await;
    assert!(first.reclaimed.is_empty());
    assert_eq!(first.failed.len(), 1);
    assert_eq!(
        reservation_state(&content, reserved).await,
        ReservationState::Reclaiming
    );

    // The operator binds the running installation: the next pass finishes it.
    assert_eq!(retention.bind_blob_store(LEDGER).await, Ok(LEDGER));
    let second = reclaim(&content, &blobs).await;
    assert_eq!(second.reclaimed, vec![reserved]);
    assert!(second.failed.is_empty());
    assert_eq!(
        reservation_state(&content, reserved).await,
        ReservationState::Reclaimed
    );
    assert_eq!(
        store.inner.get(&reference).await,
        Err(BlobStoreError::Missing(reserved))
    );
}

#[tokio::test]
async fn a_bind_that_loses_the_race_for_the_ledger_is_refused_not_reported_as_bound() {
    // Fresh id: the marker is written first, then the ledger answers with the winner's id.
    let store = Probe::with_marker(None).await;
    let ledger = LostRace {
        inner: MemoryRetention::new(),
        winner: OTHER,
    };
    assert_eq!(
        bind_blob_store(&ledger, &store, false, FRESH).await,
        Err(BindError::LedgerBound)
    );
    // Adopting a foreign marker goes through the same ledger write.
    let marked = Probe::with_marker(Some(LEDGER)).await;
    assert_eq!(
        bind_blob_store(&ledger, &marked, true, FRESH).await,
        Err(BindError::LedgerBound)
    );
}
