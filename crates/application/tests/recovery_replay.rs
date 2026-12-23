// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Recovery gate and replay (13.18): an old dump plus the record of later
//! restrictions ends up denying what was restricted, replay is idempotent and
//! resumable, and every gate failure class maps to its exit code.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

use async_trait::async_trait;
use ideapot_application::recovery::{EffectKind, RecordHead, RecoveryEffect, Segment};
use ideapot_application::recovery_replay::{
    chain_from_files, count_pending, gate, import_chain, replay, segment_file_name,
    verify_segments, GateError, ImportError, ReplayError, ReplayReport,
};
use ideapot_application::testkit::{
    commit_memory::{MemoryCommitPort, MemoryPersistenceHarness},
    conformance::persistence::PersistenceHarness,
    recovery_memory::MemoryRecoveryRecord,
    recovery_replay_scenario::{
        dump, effects_of_record, full_run, id, memory_ports, recovery_deletion_scenario,
        recovery_replay_scenario, recovery_rerequest_scenario, recovery_unaccepted_scenario, Full,
        Replayer, Script, MEMBER_B, MEMBER_C, OWNER,
    },
};
use ideapot_application::*;

/// A memory store with the old dump in it.
struct Mem {
    script: Script,
    store: Arc<MemoryCommitPort>,
}

async fn dump_mem() -> Mem {
    let store = Arc::new(MemoryCommitPort::default());
    Mem {
        script: dump(memory_ports(store.clone())).await,
        store,
    }
}

async fn full_mem() -> (Full, Arc<MemoryCommitPort>) {
    let store = Arc::new(MemoryCommitPort::default());
    (full_run(memory_ports(store.clone())).await, store)
}

fn count_kind(store: &MemoryCommitPort, f: impl Fn(&DomainEvent) -> bool) -> usize {
    store.events().iter().filter(|e| f(&e.event)).count()
}

#[tokio::test]
async fn the_shared_scenario_holds_on_the_memory_backend() {
    let harness = MemoryPersistenceHarness::default();
    recovery_replay_scenario(|| harness.fresh()).await;
}

#[tokio::test]
async fn the_deletion_scenario_holds_on_the_memory_backend() {
    recovery_deletion_scenario(|| async {
        let store = Arc::new(MemoryCommitPort::default());
        (
            memory_ports(store.clone()),
            store as Arc<dyn ContentEraserPort>,
        )
    })
    .await;
}

#[tokio::test]
async fn the_rerequest_scenario_holds_on_the_memory_backend() {
    recovery_rerequest_scenario(|| async {
        let store = Arc::new(MemoryCommitPort::default());
        (
            memory_ports(store.clone()),
            store as Arc<dyn ContentEraserPort>,
        )
    })
    .await;
}

#[tokio::test]
async fn the_unaccepted_scenario_holds_on_the_memory_backend() {
    recovery_unaccepted_scenario(|| async {
        let store = Arc::new(MemoryCommitPort::default());
        (
            memory_ports(store.clone()),
            store as Arc<dyn ContentEraserPort>,
        )
    })
    .await;
}

#[tokio::test]
async fn old_dump_plus_record_denies_what_was_restricted_after_the_backup() {
    let (full, _) = full_mem().await;
    let old = dump_mem().await;
    let ports = &old.script.ports;
    assert_eq!(old.script.topic, full.script.topic);
    let effects = effects_of_record(&full.record).await;
    assert_eq!(effects.len(), 4);
    let replayer = Replayer::default();

    // Before the replay the restored dump still grants everything.
    assert_eq!(old.script.received_by_b().await, 1);
    assert!(old.script.member_allowed(MEMBER_C).await);
    assert!(!old.script.material_excluded_for_b().await);
    assert_eq!(
        count_pending(replayer.plain(ports), &effects)
            .await
            .unwrap(),
        3
    );

    let records_before = full.record.segments().len();
    let report = replay(replayer.plain(ports), &effects).await.unwrap();
    assert_eq!(
        report,
        ReplayReport {
            applied: 3,
            skipped: 0,
            noop: 1
        }
    );

    // (a) the share is denied by the real service check, (b) the removed
    // member is denied, (c) the withdrawn material is excluded again.
    assert_eq!(old.script.received_by_b().await, 0);
    assert!(!old.script.member_allowed(MEMBER_C).await);
    assert!(old.script.member_allowed(MEMBER_B).await);
    assert!(old.script.material_excluded_for_b().await);

    // Replayed events are not recorded again.
    assert_eq!(full.record.segments().len(), records_before);
    // The replayed reason is the fixed system text, not the original reason.
    let withdrawn = old
        .store
        .events()
        .into_iter()
        .find_map(|e| match e.event {
            DomainEvent::MaterialWithdrawn(w) => Some(w),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        old.store.content(&withdrawn.reason).as_deref(),
        Some(ideapot_application::recovery_replay::REPLAY_REASON)
    );
    // The replayed events carry the original actor and the cause as causation.
    let stopped = old
        .store
        .events()
        .into_iter()
        .find(|e| matches!(e.event, DomainEvent::ShareStopped(_)))
        .unwrap();
    assert_eq!(stopped.header.causation_id, effects[0].cause_event_id);
    assert_eq!(stopped.header.actor.kind, ActorKind::System);
    match &stopped.event {
        DomainEvent::ShareStopped(e) => assert_eq!(e.stopped_by, id(OWNER)),
        _ => unreachable!(),
    }
    // A member removal keeps the person who removed the member as header actor.
    let removed = old
        .store
        .events()
        .into_iter()
        .find(|e| e.header.causation_id == effects[1].cause_event_id)
        .unwrap();
    assert!(matches!(removed.event, DomainEvent::TopicMemberRemoved(_)));
    assert_eq!(effects[1].actor_id, Some(id(OWNER)));
    assert_eq!(removed.header.actor.kind, ActorKind::Human);
    assert_eq!(removed.header.actor.id, id(OWNER).to_string());

    // (d) a second apply applies nothing and nothing is pending.
    let events = old.store.event_count();
    let again = replay(replayer.plain(ports), &effects).await.unwrap();
    assert_eq!(again.applied, 0);
    assert_eq!(again.skipped, 3);
    assert_eq!(again.noop, 1);
    assert_eq!(
        count_pending(replayer.plain(ports), &effects)
            .await
            .unwrap(),
        0
    );
    assert_eq!(old.store.event_count(), events);
}

#[tokio::test]
async fn an_effect_whose_target_was_created_after_the_dump_creates_nothing() {
    let (full, _) = full_mem().await;
    let old = dump_mem().await;
    let effects = effects_of_record(&full.record).await;
    let replayer = Replayer::default();
    let before = old.store.event_count();
    replay(replayer.plain(&old.script.ports), &effects)
        .await
        .unwrap();
    // (e) three events for the three real targets; none for the later topic.
    assert_eq!(old.store.event_count(), before + 3);
    assert!(old
        .store
        .events()
        .iter()
        .all(|e| e.header.stream_id != full.later_topic));
}

#[tokio::test]
async fn effects_whose_cause_is_already_in_the_ledger_are_skipped() {
    let (full, store) = full_mem().await;
    let effects = effects_of_record(&full.record).await;
    let replayer = Replayer::default();
    let before = store.event_count();
    // (f) the dump is as new as the record: every cause is present.
    let report = replay(replayer.plain(&full.script.ports), &effects)
        .await
        .unwrap();
    assert_eq!(
        report,
        ReplayReport {
            applied: 0,
            skipped: 4,
            noop: 0
        }
    );
    assert_eq!(store.event_count(), before);
}

/// Fails the n-th commit (1-based) once, then behaves.
struct FailNth {
    inner: Arc<MemoryCommitPort>,
    commits: AtomicUsize,
    fail_at: usize,
}

#[async_trait]
impl CommitPort for FailNth {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.inner.acquire_command_guard(key).await
    }
    async fn verify_snapshot(
        &self,
        topic_guard: Option<&ideapot_application::TopicSnapshotGuard>,
        expected_versions: &[ideapot_application::ExpectedStreamVersion],
    ) -> Result<Box<dyn CommandExecutionGuard>, ideapot_application::ports::PortError> {
        self.inner
            .verify_snapshot(topic_guard, expected_versions)
            .await
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        request_digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError> {
        self.inner.lookup_idempotent(key, request_digest).await
    }
    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        if self.commits.fetch_add(1, Ordering::SeqCst) + 1 == self.fail_at {
            return Err(PortError::Unavailable("injected".into()));
        }
        self.inner.commit(batch).await
    }
}

#[tokio::test]
async fn an_interrupted_replay_resumes_without_duplicate_events() {
    let (full, _) = full_mem().await;
    let old = dump_mem().await;
    let ports = &old.script.ports;
    let effects = effects_of_record(&full.record).await;
    let replayer = Replayer::default();
    let before = old.store.event_count();
    let flaky = FailNth {
        inner: old.store.clone(),
        commits: AtomicUsize::new(0),
        fail_at: 2,
    };
    // (g) the second commit fails: the first effect is in, the rest is not.
    let error = replay(replayer.ports(ports, &flaky), &effects)
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        ReplayError::Database(PortError::Unavailable(_))
    ));
    assert_eq!(error.exit_code(), 17);
    assert_eq!(old.store.event_count(), before + 1);
    assert!(old.script.received_by_b().await == 0);
    assert!(old.script.member_allowed(MEMBER_C).await);

    let resumed = replay(replayer.plain(ports), &effects).await.unwrap();
    assert_eq!(
        resumed,
        ReplayReport {
            applied: 2,
            skipped: 1,
            noop: 1
        }
    );
    assert_eq!(old.store.event_count(), before + 3);
    assert_eq!(
        count_kind(&old.store, |e| matches!(e, DomainEvent::ShareStopped(_))),
        1
    );
    assert_eq!(
        count_kind(&old.store, |e| matches!(
            e,
            DomainEvent::TopicMemberRemoved(_)
        )),
        1
    );
    assert_eq!(
        count_pending(replayer.plain(ports), &effects)
            .await
            .unwrap(),
        0
    );
}

fn scope_reduced() -> RecoveryEffect {
    RecoveryEffect {
        kind: EffectKind::ScopeReduced,
        topic_id: Some(id(1)),
        share_id: None,
        member_id: Some(id(2)),
        material_id: None,
        account_id: None,
        grant_id: None,
        provider: None,
        purpose: None,
        actor_id: Some(id(3)),
        cause_event_id: id(0xca5e),
        cause_position: None,
        recorded_at: 1,
    }
}

#[tokio::test]
async fn a_reserved_scope_reduction_fails_the_replay_before_anything_is_written() {
    let (full, _) = full_mem().await;
    let old = dump_mem().await;
    let mut effects = effects_of_record(&full.record).await;
    effects.push(scope_reduced());
    let replayer = Replayer::default();
    let before = old.store.event_count();
    let error = replay(replayer.plain(&old.script.ports), &effects)
        .await
        .unwrap_err();
    assert_eq!(error, ReplayError::Unsupported(EffectKind::ScopeReduced));
    assert_eq!(error.exit_code(), 17);
    assert_eq!(old.store.event_count(), before);
    assert!(count_pending(replayer.plain(&old.script.ports), &effects)
        .await
        .is_err());
}

// ── Replaced approvals ───────────────────────────────────────────────────────

const APPROVAL_TOPIC: u128 = 0x70;

fn approval(model: &str) -> DataProcessingApprovalSet {
    DataProcessingApprovalSet {
        topic_id: id(APPROVAL_TOPIC),
        provider: "provider-a".into(),
        model_id: model.into(),
        purpose: "summaries".into(),
        store_responses: false,
        hosted_tools: Vec::new(),
        approver_id: id(OWNER),
        criteria: Default::default(),
    }
}

fn recorded_approval(event_id: u128, stream: u128, model: &str) -> RecordedDomainEvent {
    let event = DomainEvent::DataProcessingApprovalSet(approval(model));
    RecordedDomainEvent {
        header: ideapot_kernel::hashchain::EventHeader {
            schema_version: 1,
            event_id: id(event_id),
            causation_id: id(0xdead),
            correlation_id: id(0xdead),
            actor: Actor {
                kind: ActorKind::Human,
                id: id(OWNER).to_string(),
            },
            recorded_at: 1,
            stream_id: id(stream),
            payload: canonicalize(&event),
        },
        event,
    }
}

async fn put(store: &MemoryCommitPort, recorded: RecordedDomainEvent) {
    let stream = recorded.header.stream_id;
    store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: stream,
                version: 0,
            }],
            events: vec![recorded],
            content_writes: Vec::new(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: id(OWNER),
                    command_type: "Fixture".into(),
                    scope_marker: stream.to_string(),
                    key: stream,
                },
                request_digest: [0; 32],
                result_bytes: vec![],
            },
        })
        .await
        .unwrap();
}

async fn approval_active(store: &MemoryCommitPort) -> bool {
    store
        .data_processing_keys(id(APPROVAL_TOPIC))
        .await
        .unwrap()
        .keys
        .iter()
        .any(|key| key.current().is_some())
}

#[tokio::test]
async fn a_replaced_approval_is_revoked_and_never_re_granted() {
    let store = Arc::new(MemoryCommitPort::default());
    let ports = memory_ports(store.clone());
    // The dump holds approval A; the record says a later set (B) replaced it.
    put(&store, recorded_approval(0xa1, 0xa1, "model-a")).await;
    let later = recorded_approval(0xb2, 0xb2, "secret-model-b");
    let effects = ideapot_application::recovery::effects_of(&[later]);
    assert_eq!(effects[0].kind, EffectKind::DataProcessingApprovalReplaced);
    assert!(approval_active(&store).await);
    let replayer = Replayer::default();
    assert_eq!(
        count_pending(replayer.plain(&ports), &effects)
            .await
            .unwrap(),
        1
    );

    let report = replay(replayer.plain(&ports), &effects).await.unwrap();
    assert_eq!(
        report,
        ReplayReport {
            applied: 1,
            skipped: 0,
            noop: 0
        }
    );
    assert!(
        !approval_active(&store).await,
        "the old approval is revoked"
    );
    let revoked = store
        .events()
        .into_iter()
        .find_map(|e| match e.event {
            DomainEvent::DataProcessingApprovalRevoked(r) => Some(r),
            _ => None,
        })
        .unwrap();
    assert_eq!(revoked.revoked_by, id(OWNER));
    // Nothing was granted: no approval event was written.
    assert_eq!(
        count_kind(&store, |e| matches!(
            e,
            DomainEvent::DataProcessingApprovalSet(_)
        )),
        1
    );
    let again = replay(replayer.plain(&ports), &effects).await.unwrap();
    assert_eq!(again.applied, 0);
    assert_eq!(
        count_pending(replayer.plain(&ports), &effects)
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn a_replaced_approval_with_nothing_active_is_a_noop() {
    let store = Arc::new(MemoryCommitPort::default());
    let ports = memory_ports(store.clone());
    let effects =
        ideapot_application::recovery::effects_of(&[recorded_approval(0xb2, 0xb2, "model-b")]);
    let replayer = Replayer::default();
    let report = replay(replayer.plain(&ports), &effects).await.unwrap();
    assert_eq!(
        report,
        ReplayReport {
            applied: 0,
            skipped: 0,
            noop: 1
        }
    );
    assert_eq!(store.event_count(), 0);
}

#[tokio::test]
async fn a_replaced_approval_whose_cause_is_in_the_ledger_is_skipped() {
    let store = Arc::new(MemoryCommitPort::default());
    let ports = memory_ports(store.clone());
    let current = recorded_approval(0xb2, 0xb2, "model-b");
    let effects = ideapot_application::recovery::effects_of(std::slice::from_ref(&current));
    put(&store, current).await;
    let replayer = Replayer::default();
    let report = replay(replayer.plain(&ports), &effects).await.unwrap();
    assert_eq!(
        report,
        ReplayReport {
            applied: 0,
            skipped: 1,
            noop: 0
        }
    );
    assert!(approval_active(&store).await, "the current approval stays");
    assert_eq!(store.event_count(), 1);
}

// ── Revoked connector scopes ─────────────────────────────────────────────────

const SCOPE_TOPIC: u128 = 0x80;
const GRANT_G: u128 = 0x91;
const GRANT_G2: u128 = 0x92;

fn scope_granted(grant: u128) -> ConnectorScopeEvent {
    let scope = WebScope::new("http://connector-fake:8090", Some("/docs/")).unwrap();
    ConnectorScopeEvent::ConnectorScopeGranted(ConnectorScopeGranted {
        topic_id: id(SCOPE_TOPIC),
        grant_id: id(grant),
        connection: "fake-docs".into(),
        kind: ideapot_domain::source::ConnectorKind::Web,
        scope: ContentRef {
            content_id: id(grant + 0x1000),
            version: 1,
        },
        scope_sha256: scope.digest(),
        granted_by: id(OWNER),
    })
}

fn scope_revoked(grant: u128) -> ConnectorScopeEvent {
    ConnectorScopeEvent::ConnectorScopeRevoked(ConnectorScopeRevoked {
        topic_id: id(SCOPE_TOPIC),
        grant_id: id(grant),
        revoked_by: id(OWNER),
    })
}

fn recorded_scope(event_id: u128, event: ConnectorScopeEvent) -> RecordedDomainEvent {
    let event = DomainEvent::ConnectorScope(event);
    RecordedDomainEvent {
        header: ideapot_kernel::hashchain::EventHeader {
            schema_version: 1,
            event_id: id(event_id),
            causation_id: id(0xdead),
            correlation_id: id(0xdead),
            actor: Actor {
                kind: ActorKind::Human,
                id: id(OWNER).to_string(),
            },
            recorded_at: 1,
            stream_id: connector_scope_stream_id(id(SCOPE_TOPIC)),
            payload: canonicalize(&event),
        },
        event,
    }
}

/// Appends fixture events to the topic's scope stream, one commit each.
async fn put_scope(store: &MemoryCommitPort, events: Vec<RecordedDomainEvent>) {
    let stream = connector_scope_stream_id(id(SCOPE_TOPIC));
    for (version, recorded) in events.into_iter().enumerate() {
        let key = recorded.header.event_id;
        store
            .commit(CommitBatch {
                topic_guard: None,
                expected_versions: vec![ExpectedStreamVersion {
                    stream_id: stream,
                    version: version as u64,
                }],
                events: vec![recorded],
                content_writes: Vec::new(),
                attachment_writes: Vec::new(),
                reservation_judged_at_micros: None,
                idempotency: IdempotencyRecord {
                    key: IdempotencyKey {
                        principal_id: id(OWNER),
                        command_type: "Fixture".into(),
                        scope_marker: stream.to_string(),
                        key,
                    },
                    request_digest: [0; 32],
                    result_bytes: vec![],
                },
            })
            .await
            .unwrap();
    }
}

async fn scope_state(store: &MemoryCommitPort) -> ConnectorScopeState {
    let mut state = ConnectorScopeState::new(id(SCOPE_TOPIC));
    for recorded in store
        .load_events(connector_scope_stream_id(id(SCOPE_TOPIC)))
        .await
        .unwrap()
    {
        state.apply_domain(&recorded.event).unwrap();
    }
    state
}

/// The effect a recorded revocation of `grant` (cause event `cause`) leaves.
fn revoke_effect(cause: u128, grant: u128) -> RecoveryEffect {
    let effects =
        ideapot_application::recovery::effects_of(&[recorded_scope(cause, scope_revoked(grant))]);
    assert_eq!(effects[0].kind, EffectKind::ConnectorScopeRevoked);
    effects.into_iter().next().unwrap()
}

#[tokio::test]
async fn a_revoked_scope_is_revoked_again_and_a_later_grant_is_untouched() {
    let store = Arc::new(MemoryCommitPort::default());
    let ports = memory_ports(store.clone());
    // The dump still holds G active (and a later, distinct grant G2).
    put_scope(
        &store,
        vec![
            recorded_scope(0xa1, scope_granted(GRANT_G)),
            recorded_scope(0xa2, scope_granted(GRANT_G2)),
        ],
    )
    .await;
    let effects = vec![revoke_effect(0xc1, GRANT_G)];
    let replayer = Replayer::default();
    assert_eq!(
        count_pending(replayer.plain(&ports), &effects)
            .await
            .unwrap(),
        1
    );

    let report = replay(replayer.plain(&ports), &effects).await.unwrap();
    assert_eq!(
        report,
        ReplayReport {
            applied: 1,
            skipped: 0,
            noop: 0
        }
    );
    let state = scope_state(&store).await;
    assert!(state.grant(id(GRANT_G)).is_none(), "G is revoked");
    assert!(state.grant(id(GRANT_G2)).is_some(), "G2 is untouched");
    let revoked: Vec<_> = store
        .load_events(connector_scope_stream_id(id(SCOPE_TOPIC)))
        .await
        .unwrap()
        .into_iter()
        .filter(|e| {
            matches!(
                e.event,
                DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeRevoked(_))
            )
        })
        .collect();
    assert_eq!(revoked.len(), 1);
    let event = &revoked[0];
    assert_eq!(event.header.causation_id, id(0xc1));
    assert_eq!(event.header.actor.kind, ActorKind::System);
    assert!(matches!(
        &event.event,
        DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeRevoked(r))
            if r.revoked_by == id(OWNER) && r.grant_id == id(GRANT_G) && r.topic_id == id(SCOPE_TOPIC)
    ));
    // Never grants: the two original grants are the only grants.
    assert_eq!(
        count_kind(&store, |e| matches!(
            e,
            DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeGranted(_))
        )),
        2
    );

    let before = store.event_count();
    let again = replay(replayer.plain(&ports), &effects).await.unwrap();
    assert_eq!(again.applied, 0);
    assert_eq!(store.event_count(), before);
    assert_eq!(
        count_pending(replayer.plain(&ports), &effects)
            .await
            .unwrap(),
        0
    );
}

fn git_scope_granted(grant: u128) -> ConnectorScopeEvent {
    let scope = GitScope::new("team/handbook", Some("/docs/")).unwrap();
    ConnectorScopeEvent::ConnectorScopeGranted(ConnectorScopeGranted {
        topic_id: id(SCOPE_TOPIC),
        grant_id: id(grant),
        connection: "fake-git".into(),
        kind: ideapot_domain::source::ConnectorKind::Git,
        scope: ContentRef {
            content_id: id(grant + 0x1000),
            version: 1,
        },
        scope_sha256: scope.digest(),
        granted_by: id(OWNER),
    })
}

/// A Git grant revokes through the same grant-id effect as a web grant: the
/// effect carries no connection, kind or scope body.
#[tokio::test]
async fn a_revoked_git_scope_is_revoked_again_and_a_web_grant_is_untouched() {
    let store = Arc::new(MemoryCommitPort::default());
    let ports = memory_ports(store.clone());
    put_scope(
        &store,
        vec![
            recorded_scope(0xa1, git_scope_granted(GRANT_G)),
            recorded_scope(0xa2, scope_granted(GRANT_G2)),
        ],
    )
    .await;
    let effects = vec![revoke_effect(0xc1, GRANT_G)];
    let replayer = Replayer::default();
    assert_eq!(
        count_pending(replayer.plain(&ports), &effects)
            .await
            .unwrap(),
        1
    );

    let report = replay(replayer.plain(&ports), &effects).await.unwrap();
    assert_eq!(
        report,
        ReplayReport {
            applied: 1,
            skipped: 0,
            noop: 0
        }
    );
    let state = scope_state(&store).await;
    assert!(
        state.grant(id(GRANT_G)).is_none(),
        "the Git grant is revoked"
    );
    assert!(
        state.grant(id(GRANT_G2)).is_some(),
        "the web grant is untouched"
    );
    let before = store.event_count();
    let again = replay(replayer.plain(&ports), &effects).await.unwrap();
    assert_eq!(again.applied, 0);
    assert_eq!(store.event_count(), before);
    assert_eq!(
        count_pending(replayer.plain(&ports), &effects)
            .await
            .unwrap(),
        0
    );
    // Never grants.
    assert_eq!(
        count_kind(&store, |e| matches!(
            e,
            DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeGranted(_))
        )),
        2
    );
}

fn channel_scope_granted(grant: u128) -> ConnectorScopeEvent {
    let scope = ChannelScope::new("C0ABCDEFGH").unwrap();
    ConnectorScopeEvent::ConnectorScopeGranted(ConnectorScopeGranted {
        topic_id: id(SCOPE_TOPIC),
        grant_id: id(grant),
        connection: "fake-slack".into(),
        kind: ideapot_domain::source::ConnectorKind::Slack,
        scope: ContentRef {
            content_id: id(grant + 0x1000),
            version: 1,
        },
        scope_sha256: scope.digest(),
        granted_by: id(OWNER),
    })
}

/// A channel grant revokes through the same grant-id effect as every other
/// kind: the effect carries no connection, kind or scope body.
#[tokio::test]
async fn a_revoked_channel_scope_is_revoked_again_and_a_web_grant_is_untouched() {
    let store = Arc::new(MemoryCommitPort::default());
    let ports = memory_ports(store.clone());
    put_scope(
        &store,
        vec![
            recorded_scope(0xa1, channel_scope_granted(GRANT_G)),
            recorded_scope(0xa2, scope_granted(GRANT_G2)),
        ],
    )
    .await;
    let effects = vec![revoke_effect(0xc1, GRANT_G)];
    let replayer = Replayer::default();
    assert_eq!(
        count_pending(replayer.plain(&ports), &effects)
            .await
            .unwrap(),
        1
    );

    let report = replay(replayer.plain(&ports), &effects).await.unwrap();
    assert_eq!(
        report,
        ReplayReport {
            applied: 1,
            skipped: 0,
            noop: 0
        }
    );
    let state = scope_state(&store).await;
    assert!(
        state.grant(id(GRANT_G)).is_none(),
        "the channel grant is revoked"
    );
    assert!(
        state.grant(id(GRANT_G2)).is_some(),
        "the web grant is untouched"
    );
    let before = store.event_count();
    let again = replay(replayer.plain(&ports), &effects).await.unwrap();
    assert_eq!(again.applied, 0);
    assert_eq!(store.event_count(), before);
    assert_eq!(
        count_pending(replayer.plain(&ports), &effects)
            .await
            .unwrap(),
        0
    );
    // Never grants.
    assert_eq!(
        count_kind(&store, |e| matches!(
            e,
            DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeGranted(_))
        )),
        2
    );
}

#[tokio::test]
async fn a_scope_revocation_whose_cause_is_in_the_ledger_is_skipped() {
    let store = Arc::new(MemoryCommitPort::default());
    let ports = memory_ports(store.clone());
    let cause = recorded_scope(0xc1, scope_revoked(GRANT_G));
    let effects = ideapot_application::recovery::effects_of(std::slice::from_ref(&cause));
    put_scope(
        &store,
        vec![recorded_scope(0xa1, scope_granted(GRANT_G)), cause],
    )
    .await;
    let replayer = Replayer::default();
    let report = replay(replayer.plain(&ports), &effects).await.unwrap();
    assert_eq!(
        report,
        ReplayReport {
            applied: 0,
            skipped: 1,
            noop: 0
        }
    );
    assert_eq!(store.event_count(), 2);
}

#[tokio::test]
async fn a_scope_revocation_of_an_absent_or_already_revoked_grant_is_a_noop() {
    let replayer = Replayer::default();
    let noop = ReplayReport {
        applied: 0,
        skipped: 0,
        noop: 1,
    };

    // The grant never reached the restored database.
    let store = Arc::new(MemoryCommitPort::default());
    let ports = memory_ports(store.clone());
    let effects = vec![revoke_effect(0xc1, GRANT_G)];
    assert_eq!(
        replay(replayer.plain(&ports), &effects).await.unwrap(),
        noop
    );
    assert_eq!(store.event_count(), 0);

    // The restored database already holds another revocation of the grant,
    // and a different grant stays active.
    let store = Arc::new(MemoryCommitPort::default());
    let ports = memory_ports(store.clone());
    put_scope(
        &store,
        vec![
            recorded_scope(0xa1, scope_granted(GRANT_G)),
            recorded_scope(0xa2, scope_granted(GRANT_G2)),
            recorded_scope(0xa3, scope_revoked(GRANT_G)),
        ],
    )
    .await;
    assert_eq!(
        count_pending(replayer.plain(&ports), &effects)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        replay(replayer.plain(&ports), &effects).await.unwrap(),
        noop
    );
    assert_eq!(store.event_count(), 3);
    assert!(scope_state(&store).await.grant(id(GRANT_G2)).is_some());
}

#[tokio::test]
async fn an_interrupted_scope_replay_resumes_without_duplicate_revocations() {
    let store = Arc::new(MemoryCommitPort::default());
    let ports = memory_ports(store.clone());
    put_scope(
        &store,
        vec![
            recorded_scope(0xa1, scope_granted(GRANT_G)),
            recorded_scope(0xa2, scope_granted(GRANT_G2)),
        ],
    )
    .await;
    let effects = vec![revoke_effect(0xc1, GRANT_G), revoke_effect(0xc2, GRANT_G2)];
    let replayer = Replayer::default();
    let flaky = FailNth {
        inner: store.clone(),
        commits: AtomicUsize::new(0),
        fail_at: 2,
    };
    let error = replay(replayer.ports(&ports, &flaky), &effects)
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        ReplayError::Database(PortError::Unavailable(_))
    ));
    let state = scope_state(&store).await;
    assert!(state.grant(id(GRANT_G)).is_none());
    assert!(state.grant(id(GRANT_G2)).is_some());

    let resumed = replay(replayer.plain(&ports), &effects).await.unwrap();
    assert_eq!(
        resumed,
        ReplayReport {
            applied: 1,
            skipped: 1,
            noop: 0
        }
    );
    assert_eq!(scope_state(&store).await.active_count(), 0);
    assert_eq!(
        count_kind(&store, |e| matches!(
            e,
            DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeRevoked(_))
        )),
        2
    );
    assert_eq!(
        count_pending(replayer.plain(&ports), &effects)
            .await
            .unwrap(),
        0
    );
}
// ── Gate ─────────────────────────────────────────────────────────────────────

/// A record that serves fixed segments (or a fixed read error).
struct Fixed(Result<Vec<Segment>, RecoveryRecordError>);

#[async_trait]
impl RecoveryRecordPort for Fixed {
    async fn init(&self, _: Uuid) -> Result<RecordHead, RecoveryRecordError> {
        Err(RecoveryRecordError::Rejected("fixed".into()))
    }
    async fn append(&self, _: &[RecoveryEffect]) -> Result<RecordHead, RecoveryRecordError> {
        Err(RecoveryRecordError::Rejected("fixed".into()))
    }
    async fn head(&self) -> Result<Option<RecordHead>, RecoveryRecordError> {
        Ok(None)
    }
    async fn read_all(&self) -> Result<Vec<Segment>, RecoveryRecordError> {
        self.0.clone()
    }
}

async fn gate_code(
    record: &dyn RecoveryRecordPort,
    expected: Option<&RecordHead>,
) -> Result<i32, i32> {
    match gate(record, expected).await {
        Ok(_) => Ok(0),
        Err(error) => Err(error.exit_code()),
    }
}

async fn fixed_code(segments: Vec<Segment>) -> Result<i32, i32> {
    gate_code(&Fixed(Ok(segments)), None).await
}

#[tokio::test]
async fn every_gate_failure_class_maps_to_its_exit_code() {
    let inst = id(0x1318);
    let genesis = Segment::genesis(inst);
    let second = genesis.next(vec![scope_reduced()]);

    // Healthy chain, with and without the expected head.
    assert_eq!(
        fixed_code(vec![genesis.clone(), second.clone()]).await,
        Ok(0)
    );
    assert_eq!(
        gate_code(
            &Fixed(Ok(vec![genesis.clone(), second.clone()])),
            Some(&genesis.head())
        )
        .await,
        Ok(0)
    );

    // 11: missing (empty store), not initialised.
    assert_eq!(
        gate_code(&MemoryRecoveryRecord::default(), None).await,
        Err(11)
    );
    assert_eq!(
        gate_code(
            &Fixed(Err(RecoveryRecordError::Rejected("not initialised".into()))),
            None
        )
        .await,
        Err(11)
    );

    // 12: store reports corrupt, digest broken, unknown codec version.
    let record = MemoryRecoveryRecord::default();
    record.init(inst).await.unwrap();
    record.append(&[scope_reduced()]).await.unwrap();
    record.corrupt_segment(1);
    assert_eq!(gate_code(&record, None).await, Err(12));
    let mut tampered = second.clone();
    tampered.digest[0] ^= 1;
    assert_eq!(fixed_code(vec![genesis.clone(), tampered]).await, Err(12));
    let mut unknown = second.clone();
    unknown.codec_version = 2;
    assert_eq!(fixed_code(vec![genesis.clone(), unknown]).await, Err(12));

    // 13: gap, previous-digest mismatch, installation change, not genesis.
    let gap = Segment::seal(inst, 2, genesis.digest, vec![]);
    assert_eq!(fixed_code(vec![genesis.clone(), gap]).await, Err(13));
    let forged_prev = Segment::seal(inst, 1, [9; 32], vec![]);
    assert_eq!(
        fixed_code(vec![genesis.clone(), forged_prev]).await,
        Err(13)
    );
    let other = Segment::seal(id(0xbad), 1, genesis.digest, vec![]);
    assert_eq!(fixed_code(vec![genesis.clone(), other]).await, Err(13));
    assert_eq!(fixed_code(vec![second.clone()]).await, Err(13));

    // 14: shorter than, or forked from, the expected head.
    let ahead = RecordHead {
        sequence: 5,
        digest: [1; 32],
    };
    assert_eq!(
        gate_code(
            &Fixed(Ok(vec![genesis.clone(), second.clone()])),
            Some(&ahead)
        )
        .await,
        Err(14)
    );
    let fork = RecordHead {
        sequence: 1,
        digest: [2; 32],
    };
    assert_eq!(
        gate_code(
            &Fixed(Ok(vec![genesis.clone(), second.clone()])),
            Some(&fork)
        )
        .await,
        Err(14)
    );

    // 15: store unavailable. 10: not configured.
    let down = MemoryRecoveryRecord::default();
    down.init(inst).await.unwrap();
    down.fail_head();
    assert_eq!(gate_code(&down, None).await, Err(15));
    assert_eq!(GateError::NotConfigured.exit_code(), 10);
}

// ── Export and import ────────────────────────────────────────────────────────

fn files_of(segments: &[Segment]) -> Vec<(String, Vec<u8>)> {
    segments
        .iter()
        .map(|s| (segment_file_name(s.sequence), s.encode()))
        .collect()
}

#[tokio::test]
async fn an_exported_directory_imports_into_an_empty_store_only() {
    let (full, _full_store) = full_mem().await;
    let verified = gate(full.record.as_ref(), None).await.unwrap();
    let files = files_of(&verified.segments);
    assert!(files[0].0.len() == 24 && files[0].0.ends_with(".seg"));

    let chain = chain_from_files(&files).unwrap();
    assert_eq!(chain, verified);
    let target = MemoryRecoveryRecord::default();
    assert_eq!(import_chain(&target, &chain).await, Ok(verified.head));
    assert_eq!(target.segments(), verified.segments);
    assert_eq!(
        import_chain(&target, &chain).await,
        Err(ImportError::NotEmpty)
    );
    assert_eq!(ImportError::NotEmpty.exit_code(), 18);
}

#[tokio::test]
async fn an_import_directory_must_be_one_complete_valid_chain() {
    let (full, _full_store) = full_mem().await;
    let verified = gate(full.record.as_ref(), None).await.unwrap();
    assert!(verified.segments.len() >= 3);
    let files = files_of(&verified.segments);

    let mut missing_middle = files.clone();
    missing_middle.remove(1);
    let mut no_genesis = files.clone();
    no_genesis.remove(0);
    let mut stray = files.clone();
    stray.push(("notes.txt".into(), vec![]));
    let mut corrupt = files.clone();
    corrupt[1].1[40] ^= 1;
    let mut misnamed = files.clone();
    misnamed[1].0 = segment_file_name(7);
    for bad in [missing_middle, no_genesis, stray, corrupt, misnamed, vec![]] {
        let error = chain_from_files(&bad).unwrap_err();
        assert_eq!(error.exit_code(), 18, "{error:?}");
    }
    // Order of the listing does not matter.
    let mut reversed = files;
    reversed.reverse();
    assert_eq!(chain_from_files(&reversed).unwrap(), verified);
    // The same segments verify as a chain on their own.
    assert!(verify_segments(verified.segments.clone(), Some(&verified.head)).is_ok());
}

#[tokio::test]
async fn recovery_evidence_import_refuses_an_outcome_that_carries_a_cause_position() {
    let installation = id(0x1329);
    let genesis = Segment::genesis(installation);
    let outcomes = |cause_position| {
        [
            RecoveryEffect::accepted_for(&scope_reduced()),
            RecoveryEffect::rejected_for(&scope_reduced()),
        ]
        .map(|outcome| RecoveryEffect {
            cause_position,
            ..outcome
        })
    };

    // Control: the same segments without a position import as a chain.
    for outcome in outcomes(None) {
        let segment = Segment::seal(installation, 1, genesis.digest, vec![outcome]);
        let files = files_of(&[genesis.clone(), segment]);
        assert!(chain_from_files(&files).is_ok());
    }
    // A position on tag 11 or 12 is refused, so nothing can be imported.
    for outcome in outcomes(Some(1)) {
        let segment = Segment::seal(installation, 1, genesis.digest, vec![outcome]);
        let files = files_of(&[genesis.clone(), segment]);
        let error = chain_from_files(&files).unwrap_err();
        assert!(matches!(error, ImportError::Invalid(_)), "{error:?}");
        assert_eq!(error.exit_code(), 18);
    }
}

#[tokio::test]
async fn a_missing_middle_segment_is_a_sequence_gap_not_corruption() {
    let record = MemoryRecoveryRecord::default();
    record.init(id(0x1318)).await.unwrap();
    record.append(&[scope_reduced()]).await.unwrap();
    record.append(&[scope_reduced()]).await.unwrap();
    let mut segments = record.segments();
    assert_eq!(segments.len(), 3);
    segments.remove(1);
    let error = verify_segments(segments.clone(), None).unwrap_err();
    assert!(matches!(error, GateError::Discontinuous(_)), "{error:?}");
    assert_eq!(error.exit_code(), 13);
    // End to end through the port: what the store lists is what the gate proves.
    assert_eq!(gate_code(&Fixed(Ok(segments)), None).await, Err(13));
}

const REFRESH_TOPIC: u128 = 0x6100;
const REFRESH_MATERIAL: u128 = 0x6200;

fn refresh_reference(n: u128) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version: 1,
    }
}

fn refresh_source(body: &[u8], marker: Option<u128>) -> ConnectorSource {
    ConnectorSource {
        kind: ideapot_domain::source::ConnectorKind::Web,
        connection: "fake-docs".into(),
        provider: refresh_reference(0x6214),
        boundary: SourceBoundary::ConnectionInternal,
        collected_at_micros: 1_700_000_000_000_000,
        version: Some(ConnectorVersion::ETag),
        format: Some(OnlineFormat::Markdown),
        body_sha256: Some(ContentDigest::of(body)),
        issue: None,
        revision: marker.map(refresh_reference),
        grant: Some(id(0x6299)),
        git: None,
        conversation: None,
    }
}

fn refresh_recorded(event_id: u128, event: DomainEvent) -> RecordedDomainEvent {
    RecordedDomainEvent {
        header: ideapot_kernel::hashchain::EventHeader {
            schema_version: 1,
            event_id: id(event_id),
            causation_id: id(0xdead),
            correlation_id: id(0xdead),
            actor: Actor {
                kind: ActorKind::Human,
                id: id(OWNER).to_string(),
            },
            recorded_at: 1,
            stream_id: id(REFRESH_MATERIAL),
            payload: canonicalize(&event),
        },
        event,
    }
}

fn refresh_registered() -> RecordedDomainEvent {
    refresh_recorded(
        0x6a1,
        DomainEvent::MaterialRegistered(MaterialRegistered {
            schema_version: 1,
            material_id: id(REFRESH_MATERIAL),
            topic_id: id(REFRESH_TOPIC),
            title: refresh_reference(0x6210),
            body: refresh_reference(0x6211),
            original_location: Some(refresh_reference(0x6212)),
            source_revision: Some(refresh_reference(0x6213)),
            authored_at_micros: None,
            audience: MaterialAudience::Registrant,
            registered_by: id(OWNER),
            attachment: None,
            offline: None,
            connector: Some(refresh_source(b"# Old\n", None)),
        }),
    )
}

fn refresh_lost(event_id: u128) -> RecordedDomainEvent {
    refresh_recorded(
        event_id,
        DomainEvent::MaterialAccessLost(MaterialAccessLost {
            schema_version: 1,
            material_id: id(REFRESH_MATERIAL),
            topic_id: id(REFRESH_TOPIC),
            reported_by: id(OWNER),
            reason: refresh_reference(0x6220),
        }),
    )
}

fn refresh_restored(event_id: u128) -> RecordedDomainEvent {
    refresh_recorded(
        event_id,
        DomainEvent::MaterialAccessRestored(MaterialAccessRestored {
            schema_version: 1,
            material_id: id(REFRESH_MATERIAL),
            topic_id: id(REFRESH_TOPIC),
            restored_by: id(OWNER),
        }),
    )
}

fn refresh_adopted(event_id: u128) -> RecordedDomainEvent {
    refresh_recorded(
        event_id,
        DomainEvent::MaterialRevised(MaterialRevised {
            schema_version: 1,
            material_id: id(REFRESH_MATERIAL),
            topic_id: id(REFRESH_TOPIC),
            version: 2,
            body: refresh_reference(0x6230),
            reason: refresh_reference(0x6231),
            revised_by: id(OWNER),
            attachment: None,
            connector: Some(refresh_source(b"# Newer\n", Some(0x6232))),
        }),
    )
}

fn refresh_withdrawn(event_id: u128) -> RecordedDomainEvent {
    refresh_recorded(
        event_id,
        DomainEvent::MaterialWithdrawn(MaterialWithdrawn {
            schema_version: 1,
            material_id: id(REFRESH_MATERIAL),
            topic_id: id(REFRESH_TOPIC),
            withdrawn_by: id(OWNER),
            reason: refresh_reference(0x6240),
        }),
    )
}

/// Appends fixture events to the material's stream, one commit each.
async fn put_refresh(store: &MemoryCommitPort, events: Vec<RecordedDomainEvent>) {
    let stream = id(REFRESH_MATERIAL);
    for (version, recorded) in events.into_iter().enumerate() {
        let key = recorded.header.event_id;
        store
            .commit(CommitBatch {
                topic_guard: None,
                expected_versions: vec![ExpectedStreamVersion {
                    stream_id: stream,
                    version: version as u64,
                }],
                events: vec![recorded],
                content_writes: Vec::new(),
                attachment_writes: Vec::new(),
                reservation_judged_at_micros: None,
                idempotency: IdempotencyRecord {
                    key: IdempotencyKey {
                        principal_id: id(OWNER),
                        command_type: "Fixture".into(),
                        scope_marker: stream.to_string(),
                        key,
                    },
                    request_digest: [0; 32],
                    result_bytes: vec![],
                },
            })
            .await
            .unwrap();
    }
}

async fn refresh_state(store: &MemoryCommitPort) -> ideapot_domain::source::MaterialState {
    let mut state = ideapot_domain::source::MaterialState::default();
    for recorded in store.load_events(id(REFRESH_MATERIAL)).await.unwrap() {
        ideapot_domain::source::evolve(&mut state, &recorded.event);
    }
    state
}

#[tokio::test]
async fn a_loss_is_reapplied_to_an_older_backup_and_the_later_restoration_is_not_replayed() {
    // The live history: registered, lost, restored. Only the loss is a
    // restriction, so the record holds exactly one effect.
    let effects =
        ideapot_application::recovery::effects_of(&[refresh_lost(0x6c1), refresh_restored(0x6c2)]);
    assert_eq!(effects.len(), 1);
    assert_eq!(effects[0].kind, EffectKind::MaterialAccessLost);

    // A backup taken before the loss ends with the loss open: replay denies
    // what the record restricted and never re-opens what was restored.
    let store = Arc::new(MemoryCommitPort::default());
    let ports = memory_ports(store.clone());
    put_refresh(&store, vec![refresh_registered()]).await;
    let replayer = Replayer::default();
    let report = replay(replayer.plain(&ports), &effects).await.unwrap();
    assert_eq!(
        report,
        ReplayReport {
            applied: 1,
            skipped: 0,
            noop: 0
        }
    );
    let state = refresh_state(&store).await;
    assert!(state.access_lost_by.contains(&id(OWNER)));
    assert_eq!(
        count_kind(&store, |e| matches!(
            e,
            DomainEvent::MaterialAccessRestored(_)
        )),
        0,
        "replay never writes a restoration"
    );
    let again = replay(replayer.plain(&ports), &effects).await.unwrap();
    assert_eq!(again.applied, 0, "a second replay adds nothing");
}

#[tokio::test]
async fn a_backup_that_holds_the_loss_and_its_restoration_keeps_the_loss_closed() {
    let effects = ideapot_application::recovery::effects_of(&[refresh_lost(0x6c1)]);
    let store = Arc::new(MemoryCommitPort::default());
    let ports = memory_ports(store.clone());
    put_refresh(
        &store,
        vec![
            refresh_registered(),
            refresh_lost(0x6c1),
            refresh_restored(0x6c2),
        ],
    )
    .await;
    assert!(refresh_state(&store).await.access_lost_by.is_empty());
    let before = store.event_count();
    let report = replay(Replayer::default().plain(&ports), &effects)
        .await
        .unwrap();
    assert_eq!(
        report,
        ReplayReport {
            applied: 0,
            skipped: 1,
            noop: 0
        }
    );
    assert_eq!(store.event_count(), before);
    assert!(refresh_state(&store).await.access_lost_by.is_empty());
}

#[tokio::test]
async fn an_adoption_after_a_loss_is_not_replayed_and_the_loss_is() {
    let effects =
        ideapot_application::recovery::effects_of(&[refresh_lost(0x6c1), refresh_adopted(0x6c2)]);
    assert_eq!(effects.len(), 1);
    assert_eq!(effects[0].kind, EffectKind::MaterialAccessLost);

    let store = Arc::new(MemoryCommitPort::default());
    let ports = memory_ports(store.clone());
    put_refresh(&store, vec![refresh_registered()]).await;
    let report = replay(Replayer::default().plain(&ports), &effects)
        .await
        .unwrap();
    assert_eq!(report.applied, 1);
    let state = refresh_state(&store).await;
    assert!(state.access_lost_by.contains(&id(OWNER)));
    assert_eq!(state.version, 1, "an adoption is never replayed");
    assert_eq!(
        count_kind(&store, |e| matches!(e, DomainEvent::MaterialRevised(_))),
        0
    );
}

#[tokio::test]
async fn a_withdrawal_is_replayed_the_same_with_or_without_a_restoration_after_it() {
    let effects = ideapot_application::recovery::effects_of(&[
        refresh_lost(0x6c1),
        refresh_restored(0x6c2),
        refresh_withdrawn(0x6c3),
    ]);
    let kinds: Vec<_> = effects.iter().map(|effect| effect.kind).collect();
    assert_eq!(
        kinds,
        [
            EffectKind::MaterialAccessLost,
            EffectKind::MaterialWithdrawn
        ]
    );

    let store = Arc::new(MemoryCommitPort::default());
    let ports = memory_ports(store.clone());
    put_refresh(&store, vec![refresh_registered()]).await;
    let report = replay(Replayer::default().plain(&ports), &effects)
        .await
        .unwrap();
    assert_eq!(report.applied, 2);
    let state = refresh_state(&store).await;
    assert!(state.withdrawn);
    assert!(state.access_lost_by.contains(&id(OWNER)));
}

fn git_registered() -> RecordedDomainEvent {
    use ideapot_domain::source::{GitObjectId, GitPin, GitReference, GitSource};
    let mut source = refresh_source(b"# Old\n", None);
    source.kind = ideapot_domain::source::ConnectorKind::Git;
    source.connection = "fake-git".into();
    source.version = Some(ConnectorVersion::GitCommit);
    let object = |digit: &str| GitObjectId::parse(&digit.repeat(40)).unwrap();
    source.git = Some(GitSource {
        reference: GitReference::Branch(refresh_reference(0x6215)),
        pin: Some(GitPin {
            commit: object("a"),
            blob: object("9"),
            committed_at_micros: 1_699_999_000_000_000,
        }),
    });
    refresh_recorded(
        0x6a1,
        DomainEvent::MaterialRegistered(MaterialRegistered {
            schema_version: 1,
            material_id: id(REFRESH_MATERIAL),
            topic_id: id(REFRESH_TOPIC),
            title: refresh_reference(0x6210),
            body: refresh_reference(0x6211),
            original_location: Some(refresh_reference(0x6212)),
            source_revision: Some(refresh_reference(0x6213)),
            authored_at_micros: None,
            audience: MaterialAudience::Registrant,
            registered_by: id(OWNER),
            attachment: None,
            offline: None,
            connector: Some(source),
        }),
    )
}

/// The branch was rewritten: the text in use is found again while the
/// reviewed commit is gone from the source.
fn git_status_only() -> RecordedDomainEvent {
    use ideapot_domain::source::{GitObjectId, ReviewedAtSource};
    let mut connector = match git_registered().event {
        DomainEvent::MaterialRegistered(registered) => registered.connector.unwrap(),
        _ => unreachable!("the fixture registers the material"),
    };
    connector.revision = Some(refresh_reference(0x6251));
    connector.git.as_mut().unwrap().pin.as_mut().unwrap().commit =
        GitObjectId::parse(&"c".repeat(40)).unwrap();
    refresh_recorded(
        0x6c5,
        DomainEvent::MaterialUpstreamChanged(ideapot_domain::source::MaterialUpstreamChanged {
            schema_version: 1,
            material_id: id(REFRESH_MATERIAL),
            topic_id: id(REFRESH_TOPIC),
            observed_by: id(OWNER),
            compared_version: 1,
            body: refresh_reference(0x6250),
            connector,
            reviewed_at_source: Some(ReviewedAtSource::Unavailable),
        }),
    )
}

#[tokio::test]
async fn a_backup_around_a_loss_from_a_deleted_path_replays_the_restriction_only() {
    // Live: the branch was rewritten (observed), then the path was deleted
    // (lost) and restored. Observations and restorations are not
    // permission-reducing: the record holds the loss and nothing else.
    let effects = ideapot_application::recovery::effects_of(&[
        git_status_only(),
        refresh_lost(0x6c1),
        refresh_restored(0x6c2),
    ]);
    assert_eq!(effects.len(), 1);
    assert_eq!(effects[0].kind, EffectKind::MaterialAccessLost);

    // A backup from before any of it: replay re-applies the loss and writes
    // neither the observation nor a restoration.
    let store = Arc::new(MemoryCommitPort::default());
    let ports = memory_ports(store.clone());
    put_refresh(&store, vec![git_registered()]).await;
    let report = replay(Replayer::default().plain(&ports), &effects)
        .await
        .unwrap();
    assert_eq!(
        report,
        ReplayReport {
            applied: 1,
            skipped: 0,
            noop: 0
        }
    );
    let state = refresh_state(&store).await;
    assert!(state.access_lost_by.contains(&id(OWNER)));
    assert_eq!(
        state.known_reviewed,
        ideapot_domain::source::ReviewedAtSource::Reachable,
        "an observation is never replayed"
    );
    assert_eq!(
        count_kind(&store, |e| matches!(
            e,
            DomainEvent::MaterialUpstreamChanged(_) | DomainEvent::MaterialAccessRestored(_)
        )),
        0
    );

    // A backup that already holds the observation, the loss and its
    // restoration keeps the loss closed and the status recorded.
    let store = Arc::new(MemoryCommitPort::default());
    let ports = memory_ports(store.clone());
    put_refresh(
        &store,
        vec![
            git_registered(),
            git_status_only(),
            refresh_lost(0x6c1),
            refresh_restored(0x6c2),
        ],
    )
    .await;
    let before = store.event_count();
    let report = replay(Replayer::default().plain(&ports), &effects)
        .await
        .unwrap();
    assert_eq!(
        report,
        ReplayReport {
            applied: 0,
            skipped: 1,
            noop: 0
        }
    );
    assert_eq!(store.event_count(), before);
    let state = refresh_state(&store).await;
    assert!(state.access_lost_by.is_empty());
    assert_eq!(
        state.known_reviewed,
        ideapot_domain::source::ReviewedAtSource::Unavailable
    );
}
