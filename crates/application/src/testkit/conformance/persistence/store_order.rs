// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Orders only a store can keep (8.32), the same on every backend.
//!
//! S7: an inventory statement is judged by comparing times taken before the
//! stores wrote, so a registration stamped T1 that pauses, a statement at
//! T2 > T1 and a registration that lands afterwards must still leave the
//! statement invalid. S5: an erase and a commit of one content reference
//! overlap and the body is absent whichever finishes first.

use super::*;
use crate::ports::retention::{CopyKind, GoneEvidence, RetainedCopy, RetentionRecords};
use crate::services::deletion_completion::register_copy;
use crate::testkit::determinism_fakes::FakeClock;
use std::fmt::Write as _;
use std::time::Duration;

const REQUEST: Uuid = Uuid::from_u128(0x32a);
const OTHER_REQUEST: Uuid = Uuid::from_u128(0x32b);

/// A tracker that stops a registration after its caller sampled the time and
/// before the store wrote it.
struct PausingTracker {
    inner: Arc<dyn RetentionTrackerPort>,
    reached: Arc<tokio::sync::Notify>,
    release: tokio::sync::Mutex<Option<tokio::sync::oneshot::Receiver<()>>>,
}

#[async_trait]
impl RetentionTrackerPort for PausingTracker {
    async fn register(&self, copy: &RetainedCopy) -> Result<RetainedCopy, PortError> {
        self.reached.notify_one();
        let waiting = self.release.lock().await.take();
        if let Some(waiting) = waiting {
            // A dropped sender also releases the registration.
            let _ = waiting.await;
        }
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
        self.inner.blob_store_binding().await
    }

    async fn bind_blob_store(&self, store_id: Uuid) -> Result<Uuid, PortError> {
        self.inner.bind_blob_store(store_id).await
    }
}

fn retained(request: Uuid, kind: CopyKind, label: &str, registered_at_micros: i64) -> RetainedCopy {
    RetainedCopy {
        request_event_id: request,
        kind,
        label: label.to_owned(),
        registered_at_micros,
        retain_until_micros: None,
        gone: None,
    }
}

async fn attested(tracker: &dyn RetentionTrackerPort, request: Uuid, kind: CopyKind) -> bool {
    tracker
        .load(request)
        .await
        .expect("store_order: load")
        .attested(kind)
}

pub(super) async fn store_order(h: &impl PersistenceHarness, transcript: &mut String) {
    held_commit_against_erase(h, transcript).await;
    late_registration(h, transcript).await;
}

/// S7: the registration's time (T1) is taken before the statement (T2) and
/// the registration lands after it.
async fn late_registration(h: &impl PersistenceHarness, transcript: &mut String) {
    let _fresh = h.fresh().await;
    let real = h.retention_tracker().await;
    let (t1, t2, t3, t4) = (1_000_i64, 2_000_i64, 3_000_i64, 4_000_i64);

    for kind in CopyKind::ALL {
        real.register(&retained(REQUEST, kind, "early", 500))
            .await
            .expect("store_order: early registration");
    }

    let (release, waiting) = tokio::sync::oneshot::channel();
    let reached = Arc::new(tokio::sync::Notify::new());
    let pausing = Arc::new(PausingTracker {
        inner: Arc::clone(&real),
        reached: Arc::clone(&reached),
        release: tokio::sync::Mutex::new(Some(waiting)),
    });
    // The fake clock counts milliseconds: 1 ms is T1.
    let clock = Arc::new(FakeClock::new(t1 / 1_000));
    let late = {
        let pausing = Arc::clone(&pausing);
        let clock = Arc::clone(&clock);
        tokio::spawn(async move {
            register_copy(&*pausing, &*clock, REQUEST, CopyKind::Backup, "late", None).await
        })
    };
    tokio::time::timeout(Duration::from_secs(5), reached.notified())
        .await
        .expect("store_order: the registration must reach the store");

    for kind in CopyKind::ALL {
        real.attest(REQUEST, kind, t2)
            .await
            .expect("store_order: statement during the pause");
        assert!(
            attested(&*real, REQUEST, kind).await,
            "store_order: a statement over the registered copies is valid"
        );
    }

    release
        .send(())
        .expect("store_order: the paused registration is waiting");
    let landed = late
        .await
        .expect("store_order: join registration")
        .expect("store_order: late registration");
    assert_eq!(
        landed.registered_at_micros, t1,
        "store_order: the registration keeps the time sampled before the pause"
    );
    real.mark_gone(
        REQUEST,
        CopyKind::Backup,
        "late",
        t3,
        GoneEvidence::RemovedByOperator,
    )
    .await
    .expect("store_order: mark gone")
    .expect("store_order: registered copy");

    assert!(
        !attested(&*real, REQUEST, CopyKind::Backup).await,
        "store_order: a statement made before a copy landed is not valid after it, even once the copy is gone"
    );
    assert!(
        attested(&*real, REQUEST, CopyKind::Provider).await,
        "store_order: the other kind keeps its statement"
    );
    writeln!(
        transcript,
        "store_order late_registration: backup=unattested provider=attested"
    )
    .expect("write transcript");

    // Controls, with strictly increasing times.
    real.attest(REQUEST, CopyKind::Backup, t4)
        .await
        .expect("store_order: new statement");
    assert!(
        attested(&*real, REQUEST, CopyKind::Backup).await,
        "store_order: a new statement is valid"
    );

    real.register(&retained(REQUEST, CopyKind::Backup, "late", 5_000))
        .await
        .expect("store_order: duplicate registration");
    assert!(
        attested(&*real, REQUEST, CopyKind::Backup).await,
        "store_order: registering the same label again keeps the statement"
    );

    real.register(&retained(REQUEST, CopyKind::Provider, "second", 6_000))
        .await
        .expect("store_order: other kind registration");
    assert!(
        attested(&*real, REQUEST, CopyKind::Backup).await,
        "store_order: a copy of the other kind keeps the statement"
    );

    real.register(&retained(OTHER_REQUEST, CopyKind::Backup, "other", 7_000))
        .await
        .expect("store_order: other request registration");
    assert!(
        attested(&*real, REQUEST, CopyKind::Backup).await,
        "store_order: a copy of another request keeps the statement"
    );
    writeln!(
        transcript,
        "store_order controls: new_statement=attested duplicate=attested other_kind=attested other_request=attested"
    )
    .expect("write transcript");
}

fn writing(
    owner: Uuid,
    identity: u128,
    stream: Uuid,
    reference: ContentRef,
    body: &str,
) -> CommitBatch {
    let mut write = batch(owner, identity, &[(stream, 0, 1)]);
    write.content_writes = vec![ContentWrite {
        reference,
        body: body.into(),
    }];
    write
}

/// S5: a commit held while it writes a reference and an erase of the same
/// reference; the body is absent after both.
async fn held_commit_against_erase(h: &impl PersistenceHarness, transcript: &mut String) {
    let owner = h.fixture_principals()[0];
    let p = h.fresh().await;
    let eraser = h.content_eraser().await;
    let cause = Uuid::from_u128(0x32c);

    // Control: an erased reference cannot be written again.
    let erased = ContentRef {
        content_id: Uuid::from_u128(0x325001),
        version: 1,
    };
    p.commit
        .commit(writing(
            owner,
            3201,
            Uuid::from_u128(0x325101),
            erased.clone(),
            "first",
        ))
        .await
        .expect("store_order: first write");
    eraser
        .erase(cause, std::slice::from_ref(&erased))
        .await
        .expect("store_order: erase written reference");
    let rewrite = p
        .commit
        .commit(writing(
            owner,
            3202,
            Uuid::from_u128(0x325102),
            erased.clone(),
            "second",
        ))
        .await;
    assert!(
        matches!(rewrite, Err(PortError::Conflict)),
        "store_order: a commit writing an erased reference is a conflict, got {rewrite:?}"
    );
    assert_eq!(
        p.content
            .get(&erased)
            .await
            .expect("store_order: read erased"),
        None,
        "store_order: the erased body stays absent"
    );

    // The race: a reference that was never written, held mid-commit.
    let raced = ContentRef {
        content_id: Uuid::from_u128(0x325002),
        version: 1,
    };
    let hold = h.hold_next_commit_at(CommitStage::ContentWrite).await;
    let commit = p.commit.clone();
    let held = tokio::spawn({
        let held_batch = writing(
            owner,
            3203,
            Uuid::from_u128(0x325103),
            raced.clone(),
            "second",
        );
        async move { commit.commit(held_batch).await }
    });
    tokio::time::timeout(Duration::from_secs(5), hold.wait_held())
        .await
        .expect("store_order: the commit must reach its hold");
    let erasing = Arc::clone(&eraser);
    let erase_ref = raced.clone();
    let mut erase = tokio::spawn(async move { erasing.erase(cause, &[erase_ref]).await });
    // Where the hold sits before the ordering lock the erase finishes at once;
    // where the erase must wait for the commit, it stays pending until release.
    let early = tokio::time::timeout(Duration::from_millis(500), &mut erase)
        .await
        .ok();
    hold.release();
    let committed = held.await.expect("store_order: join held commit");
    let erase_result = match early {
        Some(done) => done,
        None => erase.await,
    };
    erase_result
        .expect("store_order: join erase")
        .expect("store_order: erase raced reference");

    assert!(
        matches!(committed, Ok(_) | Err(PortError::Conflict)),
        "store_order: the held commit is committed or a conflict, got {committed:?}"
    );
    assert_eq!(
        p.content
            .get(&raced)
            .await
            .expect("store_order: read raced"),
        None,
        "store_order: the body is absent whichever of the erase and the commit finished first"
    );
    let records = eraser
        .erased(std::slice::from_ref(&raced))
        .await
        .expect("store_order: erased records");
    assert_eq!(
        records.len(),
        1,
        "store_order: the raced reference carries an erasure record"
    );
    assert_eq!(records[0].reference, raced, "store_order: record reference");
    assert_eq!(
        records[0].cause_event_id, cause,
        "store_order: record cause"
    );
    writeln!(
        transcript,
        "store_order held_commit_vs_erase: rewrite=conflict body=absent erased=1"
    )
    .expect("write transcript");
}
