// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The removal itself, on every backend: after a request, the stored text of
//! every listed copy is taken out of the store (the original's versions, the
//! AI outputs made from it, a connector import's versions and observations),
//! an interrupted pass stays unconfirmed until a retry reaches the same state,
//! what is unrelated and the ledger of ids stay as they were, and no reader or
//! commit brings an erased body back.

use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::ports::ai_session::{erased_turn_text, TurnSlot};
use crate::{
    erase_requested, ContentEraserPort, ErasedContent, ErasureReport, TargetErasure, TargetState,
    Unconfirmed,
};

/// How a store fails the pass.
#[derive(Clone, Copy)]
enum Fault {
    /// Erasing works for this many calls, then every call fails.
    FailEraseAfter(usize),
    /// Erasing reports success and removes nothing.
    KeepBodies,
    /// Bodies are removed but the erasure records cannot be read back.
    HideRecords,
    /// Bodies are removed but the store cannot be read to confirm it.
    FailReads,
    /// Bodies and records read back fine; only the scan for receipts that
    /// still hold an answer fails.
    FailReceiptScan,
}

struct Faulty {
    inner: Arc<dyn ContentEraserPort>,
    fault: Fault,
    erase_calls: AtomicUsize,
}

impl Faulty {
    fn new(inner: Arc<dyn ContentEraserPort>, fault: Fault) -> Self {
        Self {
            inner,
            fault,
            erase_calls: AtomicUsize::new(0),
        }
    }
}

#[async_trait]
impl ContentStorePort for Faulty {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        if matches!(self.fault, Fault::FailReads) {
            return Err(PortError::Unavailable("injected read failure".into()));
        }
        self.inner.get(reference).await
    }
    async fn attachment(
        &self,
        material_id: Uuid,
        version: u64,
    ) -> Result<Option<MaterialAttachment>, PortError> {
        self.inner.attachment(material_id, version).await
    }
    async fn reserve_attachment(
        &self,
        reservation: &AttachmentReservation,
    ) -> Result<(), PortError> {
        self.inner.reserve_attachment(reservation).await
    }
    async fn claim_expired_reservations(
        &self,
        now_micros: i64,
        limit: u32,
    ) -> Result<Vec<AttachmentReservation>, PortError> {
        self.inner
            .claim_expired_reservations(now_micros, limit)
            .await
    }
    async fn finish_reclaim(&self, key: &BlobKey) -> Result<(), PortError> {
        self.inner.finish_reclaim(key).await
    }
    async fn reservation(&self, key: &BlobKey) -> Result<Option<AttachmentReservation>, PortError> {
        self.inner.reservation(key).await
    }
}

#[async_trait]
impl ContentEraserPort for Faulty {
    async fn erase(
        &self,
        cause_event_id: Uuid,
        references: &[ContentRef],
    ) -> Result<(), PortError> {
        let call = self.erase_calls.fetch_add(1, Ordering::SeqCst);
        match self.fault {
            Fault::FailEraseAfter(allowed) if call >= allowed => {
                Err(PortError::Unavailable("injected erase failure".into()))
            }
            Fault::KeepBodies => Ok(()),
            _ => self.inner.erase(cause_event_id, references).await,
        }
    }
    async fn answer_receipt_bodies(
        &self,
        references: &[ContentRef],
    ) -> Result<Vec<ContentRef>, PortError> {
        if matches!(self.fault, Fault::FailReads | Fault::FailReceiptScan) {
            return Err(PortError::Unavailable("injected read failure".into()));
        }
        self.inner.answer_receipt_bodies(references).await
    }
    async fn erased(&self, references: &[ContentRef]) -> Result<Vec<ErasedContent>, PortError> {
        if matches!(self.fault, Fault::HideRecords) {
            return Ok(Vec::new());
        }
        self.inner.erased(references).await
    }
    async fn reserved_uploads(
        &self,
        material_id: Uuid,
    ) -> Result<Vec<AttachmentReservation>, PortError> {
        self.inner.reserved_uploads(material_id).await
    }
}

/// One pass as a retry runs it: a fresh read of the snapshot and the
/// sessions, the trace of the request, then the removal.
async fn pass(
    p: &PersistencePorts,
    store: &dyn ContentEraserPort,
    cause: Uuid,
) -> (ErasureReport, crate::RemovalTargets) {
    let snapshot = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .expect("material_erasure: snapshot")
        .expect("material_erasure: topic");
    let trace = crate::RemovalTargets::trace(&snapshot, p.sessions.as_ref(), cause)
        .await
        .expect("material_erasure: trace read")
        .expect("material_erasure: the request is in the snapshot");
    (erase_requested(store, &trace).await, trace)
}

fn describe(report: &ErasureReport) -> String {
    report
        .targets
        .iter()
        .map(|target: &TargetErasure| {
            format!(
                "{:?}:{}:{}",
                target.kind,
                target.material_version,
                match target.state {
                    TargetState::Removed => "removed".to_owned(),
                    TargetState::Unconfirmed(reason) => format!("{reason:?}"),
                }
            )
        })
        .collect::<Vec<_>>()
        .join(",")
}

async fn present(p: &PersistencePorts, references: &[ContentRef]) -> Vec<bool> {
    let mut present = Vec::new();
    for reference in references {
        present.push(
            p.content
                .get(reference)
                .await
                .expect("material_erasure: read")
                .is_some(),
        );
    }
    present
}

async fn assert_all(p: &PersistencePorts, references: &[ContentRef], stored: bool, what: &str) {
    for (reference, is_stored) in references.iter().zip(present(p, references).await) {
        assert_eq!(is_stored, stored, "material_erasure: {what} {reference:?}");
    }
}

/// Every ledger stream the scenario touched, as recorded.
async fn ledgers(p: &PersistencePorts, streams: &[Uuid]) -> Vec<Vec<crate::RecordedDomainEvent>> {
    let mut all = Vec::new();
    for stream in streams {
        all.push(
            p.reader
                .load_events(*stream)
                .await
                .expect("material_erasure: stream read"),
        );
    }
    all
}

/// A write of an erased reference is refused and leaves the ledger as it was.
async fn refuse_rewrite(p: &PersistencePorts, owner: Uuid, erased: &ContentRef, identity: u128) {
    let stream = Uuid::from_u128(0x84f00 + identity);
    let mut rewrite = batch(owner, identity, &[(stream, 0, 1)]);
    rewrite.content_writes = vec![ContentWrite {
        reference: erased.clone(),
        body: "back again".into(),
    }];
    let before = total(p).await;
    assert_eq!(
        p.commit.commit(rewrite).await.map(|_| ()),
        Err(PortError::Conflict),
        "material_erasure: an erased reference is never written again"
    );
    assert_eq!(total(p).await, before);
    assert!(stream_len(p, stream).await == 0);
    assert!(p
        .content
        .get(erased)
        .await
        .expect("material_erasure: read")
        .is_none());
}

/// What the dependent-copies scenario leaves after its request: the stored
/// text to remove, the text that must stay, and the facts to read it back with.
pub(super) struct DependentCopies<'a> {
    pub rig: &'a Rig,
    pub owner: Uuid,
    pub reader: Uuid,
    pub admin: Uuid,
    pub cause: Uuid,
    /// Original versions and the AI outputs made from them.
    pub removed: Vec<ContentRef>,
    /// Unrelated originals and outputs, members' own questions and claims,
    /// the topic's own text, a revision's reason.
    pub kept: Vec<ContentRef>,
    pub turn_copied: ContentRef,
    pub turn_unrelated: ContentRef,
}

pub(super) async fn erase_dependent_copies(
    h: &impl PersistenceHarness,
    p: &PersistencePorts,
    ctx: &DependentCopies<'_>,
    transcript: &mut String,
) {
    use ideapot_wire::sharing::{ShareSelectionWire, SharingPreviewRequestWire};

    let DependentCopies {
        rig,
        owner,
        reader,
        admin,
        cause,
        ..
    } = *ctx;
    let eraser = h.content_eraser().await;
    assert_all(p, &ctx.removed, true, "stored before the pass").await;
    assert_all(p, &ctx.kept, true, "kept before the pass").await;
    let streams = [COPIED, UNRELATED, CLAIM, OWNER_SESSION, READER_SESSION];
    let ledger_before = ledgers(p, &streams).await;
    let total_before = total(p).await;
    let reading_before = read_dependents(p, owner, reader, admin, cause).await;
    let sharing =
        crate::SharingService::new(p.workbench.clone(), p.sessions.clone(), p.content.clone());
    let received = || async {
        serde_json::to_string(
            &sharing
                .received(reader, TOPIC)
                .await
                .expect("material_erasure: received"),
        )
        .expect("material_erasure: encode")
    };
    let received_before = received().await;
    let answers = |view: crate::AiSessionView| {
        view.turns
            .into_iter()
            .map(|turn| (turn.answer_ref.content_id, turn.answer))
            .collect::<BTreeMap<_, _>>()
    };
    let mut answers_before = answers(
        p.sessions
            .session_content(OWNER_SESSION)
            .await
            .expect("material_erasure: session read")
            .expect("material_erasure: session"),
    );
    answers_before.extend(answers(
        p.sessions
            .session_content(READER_SESSION)
            .await
            .expect("material_erasure: session read")
            .expect("material_erasure: session"),
    ));

    // Interrupted: two targets are out, the rest could not be removed. The
    // store still holds those, and the report does not call them removed.
    let (first, trace) = pass(
        p,
        &Faulty::new(eraser.clone(), Fault::FailEraseAfter(2)),
        cause,
    )
    .await;
    assert_eq!(first.targets.len(), 5);
    assert!(!first.texts_removed());
    assert_eq!(first.unconfirmed().count(), 3);
    assert!(first
        .unconfirmed()
        .all(|target| target.kind == crate::RemovalKind::AiOutput
            && target.state == TargetState::Unconfirmed(Unconfirmed::EraseFailed)));
    assert_all(p, &ctx.removed[..3], false, "removed before the failure").await;
    let held: Vec<ContentRef> = trace
        .targets()
        .iter()
        .filter(|target| target.kind == crate::RemovalKind::AiOutput)
        .flat_map(|target| target.content.clone())
        .collect();
    assert_all(p, &held, true, "held by the failed pass").await;
    transcript.push_str(&format!(
        "material_erasure_interrupted: {}\n",
        describe(&first)
    ));

    // A store that answers but removes nothing, then one whose records or
    // reads cannot be confirmed: none of them reports a removal.
    let (kept_bodies, _) = pass(p, &Faulty::new(eraser.clone(), Fault::KeepBodies), cause).await;
    assert_eq!(kept_bodies.unconfirmed().count(), 3);
    assert!(kept_bodies
        .unconfirmed()
        .all(|target| target.state == TargetState::Unconfirmed(Unconfirmed::StillStored)));
    transcript.push_str(&format!(
        "material_erasure_unremoved: {}\n",
        describe(&kept_bodies)
    ));
    assert_all(p, &held, true, "still held after a no-op erase").await;
    let (hidden, _) = pass(p, &Faulty::new(eraser.clone(), Fault::HideRecords), cause).await;
    assert!(hidden
        .targets
        .iter()
        .all(|target| target.state == TargetState::Unconfirmed(Unconfirmed::NoErasureRecord)));
    let (unreadable, _) = pass(p, &Faulty::new(eraser.clone(), Fault::FailReads), cause).await;
    assert!(unreadable
        .targets
        .iter()
        .all(|target| target.state == TargetState::Unconfirmed(Unconfirmed::Unreadable)));
    // Only the scan of the receipts fails: the bodies and records read back
    // fine, yet nothing can be said about a receipt that may hold the text.
    let (scan_failed, _) = pass(
        p,
        &Faulty::new(eraser.clone(), Fault::FailReceiptScan),
        cause,
    )
    .await;
    assert!(scan_failed
        .targets
        .iter()
        .all(|target| target.state == TargetState::Unconfirmed(Unconfirmed::Unreadable)));
    transcript.push_str(&format!(
        "material_erasure_unconfirmed: records={} reads={}\n",
        describe(&hidden),
        describe(&unreadable)
    ));

    // The retry on the real store: the same targets, all removed, each one
    // confirmed by reading the store, and a further pass changes nothing.
    let (done, _) = pass(p, eraser.as_ref(), cause).await;
    assert!(done.texts_removed());
    assert_eq!(done.blobs_held().count(), 0);
    assert_eq!(done.trace, crate::TraceStatus::Complete);
    assert_eq!(
        done.targets
            .iter()
            .map(|target| (target.kind, target.material_version))
            .collect::<Vec<_>>(),
        first
            .targets
            .iter()
            .map(|target| (target.kind, target.material_version))
            .collect::<Vec<_>>(),
        "material_erasure: the retry lists what the failed pass listed"
    );
    let (again, _) = pass(p, eraser.as_ref(), cause).await;
    assert_eq!(again, done, "material_erasure: a repeated pass is the same");
    transcript.push_str(&format!("material_erasure_retried: {}\n", describe(&done)));

    // In the store itself: the listed text is gone and recorded as erased by
    // this request; everything else is as it was.
    assert_all(p, &ctx.removed, false, "removed").await;
    assert_all(p, &ctx.kept, true, "kept").await;
    let erased = eraser
        .erased(&ctx.removed)
        .await
        .expect("material_erasure: erasure records");
    assert_eq!(erased.len(), ctx.removed.len());
    assert!(erased.iter().all(|record| record.cause_event_id == cause));
    assert!(eraser
        .erased(&ctx.kept)
        .await
        .expect("material_erasure: erasure records")
        .is_empty());
    transcript.push_str(&format!(
        "material_erasure_store: removed={} recorded={} kept={}\n",
        ctx.removed.len(),
        erased.len(),
        ctx.kept.len()
    ));

    // The ledger of ids is untouched: the same events, the same request.
    assert_eq!(ledgers(p, &streams).await, ledger_before);
    assert_eq!(total(p).await, total_before);
    assert_eq!(
        request_event(p, COPIED).await.map(|(event, _)| event),
        Some(cause)
    );
    transcript.push_str("material_erasure_audit: ledger events unchanged cause kept\n");

    // Every read goes on: the same withholding and the same list, a session
    // that still opens with the unrelated answers as they were, the shares
    // the reader receives, and the workbench.
    let reading_after = read_dependents(p, owner, reader, admin, cause).await;
    assert_eq!(reading_after.line(), reading_before.line());
    let mut answers_after = answers(
        p.sessions
            .session_content(OWNER_SESSION)
            .await
            .expect("material_erasure: session read after")
            .expect("material_erasure: session"),
    );
    answers_after.extend(answers(
        p.sessions
            .session_content(READER_SESSION)
            .await
            .expect("material_erasure: session read after")
            .expect("material_erasure: session"),
    ));
    assert_eq!(answers_after.len(), answers_before.len());
    let erased_answer = erased_turn_text(TurnSlot::Answer);
    for (output, text) in &answers_after {
        if ctx
            .removed
            .iter()
            .any(|removed| removed.content_id == *output)
        {
            assert_eq!(text, &erased_answer, "material_erasure: an erased answer");
        } else {
            assert_eq!(
                Some(text),
                answers_before.get(output),
                "material_erasure: an unrelated answer"
            );
        }
    }
    assert_eq!(received().await, received_before);
    let service = rig.service(p.content.clone());
    assert_eq!(
        service.material_read(owner, TOPIC, COPIED, None).await,
        Ok(MaterialReadWire::Pending {
            material_id: COPIED
        })
    );
    assert!(matches!(
        service.material_read(owner, TOPIC, UNRELATED, None).await,
        Ok(MaterialReadWire::Available(_))
    ));
    for member in [owner, reader, admin] {
        let workbench = service
            .read(member, TOPIC)
            .await
            .expect("material_erasure: the workbench still reads");
        assert!(workbench
            .materials
            .iter()
            .any(|row| row.material_id == UNRELATED));
        assert!(workbench.claims.iter().any(|row| row.claim_id == CLAIM));
    }
    let selected = |turn: &ContentRef| {
        vec![ShareSelectionWire::Turn {
            session_id: OWNER_SESSION,
            turn_id: turn.content_id,
        }]
    };
    let preview_of = |items| SharingPreviewRequestWire {
        topic_id: TOPIC,
        items,
        recipients: vec![reader],
    };
    assert!(sharing
        .preview(owner, preview_of(selected(&ctx.turn_copied)))
        .await
        .is_err());
    assert!(sharing
        .preview(owner, preview_of(selected(&ctx.turn_unrelated)))
        .await
        .is_ok());
    transcript.push_str("material_erasure_reads: withholding list sessions shares unchanged\n");

    // Nothing writes an erased reference again.
    refuse_rewrite(p, owner, &ctx.removed[1], 0x84a1).await;
    refuse_rewrite(p, owner, &ctx.removed[ctx.removed.len() - 1], 0x84a2).await;
    transcript.push_str("material_erasure_rewrite: refused ledger unchanged\n");
}

/// What the connector scenario leaves after its request.
pub(super) struct OnlineCopies<'a> {
    pub rig: &'a Rig,
    pub owner: Uuid,
    pub cause: Uuid,
    pub kept: Vec<ContentRef>,
}

pub(super) async fn erase_online_copies(
    h: &impl PersistenceHarness,
    p: &PersistencePorts,
    ctx: &OnlineCopies<'_>,
    transcript: &mut String,
) {
    let OnlineCopies {
        rig,
        owner,
        cause,
        ref kept,
        ..
    } = *ctx;
    let eraser = h.content_eraser().await;
    let streams = [ONLINE, ONLINE_OTHER, ONLINE_CLAIM];
    let ledger_before = ledgers(p, &streams).await;
    let total_before = total(p).await;

    let (interrupted, trace) = pass(
        p,
        &Faulty::new(eraser.clone(), Fault::FailEraseAfter(1)),
        cause,
    )
    .await;
    let listed: Vec<ContentRef> = trace
        .targets()
        .iter()
        .flat_map(|target| target.content.clone())
        .collect();
    assert_eq!(trace.targets().len(), 4);
    assert!(!interrupted.texts_removed());
    assert_eq!(interrupted.unconfirmed().count(), 3);
    transcript.push_str(&format!(
        "material_erasure_online_interrupted: {}\n",
        describe(&interrupted)
    ));

    let (done, _) = pass(p, eraser.as_ref(), cause).await;
    assert!(done.texts_removed());
    assert_eq!(done.trace, crate::TraceStatus::Complete);
    assert_eq!(
        done.targets
            .iter()
            .map(|target| (target.kind, target.material_version))
            .collect::<Vec<_>>(),
        vec![
            (crate::RemovalKind::OnlineNormalizedText, 1),
            (crate::RemovalKind::OnlineNormalizedText, 2),
            (crate::RemovalKind::ObservedUpstreamText, 2),
            (crate::RemovalKind::ObservedUpstreamText, 2),
        ]
    );
    assert_all(p, &listed, false, "an import copy").await;
    assert_all(p, kept, true, "kept").await;
    let erased = eraser
        .erased(&listed)
        .await
        .expect("material_erasure: erasure records");
    assert_eq!(erased.len(), listed.len());
    assert!(erased.iter().all(|record| record.cause_event_id == cause));
    assert!(eraser
        .erased(kept)
        .await
        .expect("material_erasure: erasure records")
        .is_empty());
    let (again, _) = pass(p, eraser.as_ref(), cause).await;
    assert_eq!(again, done);
    transcript.push_str(&format!(
        "material_erasure_online: {} copies={} recorded={} kept={}\n",
        describe(&done),
        listed.len(),
        erased.len(),
        kept.len()
    ));

    assert_eq!(ledgers(p, &streams).await, ledger_before);
    assert_eq!(total(p).await, total_before);
    let service = rig.service(p.content.clone());
    assert_eq!(
        service.material_read(owner, TOPIC, ONLINE, None).await,
        Ok(MaterialReadWire::Pending {
            material_id: ONLINE
        })
    );
    assert!(matches!(
        service
            .material_read(owner, TOPIC, ONLINE_OTHER, None)
            .await,
        Ok(MaterialReadWire::Available(_))
    ));
    service
        .read(owner, TOPIC)
        .await
        .expect("material_erasure: the workbench still reads");
    // The records that cite the import are members' own writing: still listed
    // by id for those who can read it, with their text in place.
    let snapshot = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .expect("material_erasure: snapshot")
        .expect("material_erasure: topic");
    let retrace = crate::RemovalTargets::trace(&snapshot, p.sessions.as_ref(), cause)
        .await
        .expect("material_erasure: trace read")
        .expect("material_erasure: the request is in the snapshot");
    assert_eq!(
        retrace.derivatives_visible_to(owner).claims,
        BTreeSet::from([ONLINE_CLAIM])
    );
    assert_eq!(retrace.targets().len(), 4);
    refuse_rewrite(p, owner, &listed[0], 0x84b1).await;
    transcript.push_str("material_erasure_online_reads: ledger unchanged list same pending read unrelated import reads rewrite refused\n");
}
