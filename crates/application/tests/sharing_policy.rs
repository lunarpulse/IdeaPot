// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Sharing defaults affect explicit new registration choices, never historical access.
use ideapot_application::{
    services::{
        sharing_policy::*,
        understanding::{handle_understanding, TopicUnderstandingService, UnderstandingReads},
        workbench::{handle_workbench, TopicWorkbenchService, WorkbenchError},
    },
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        conformance::persistence::CommitStage,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
    },
    *,
};
use ideapot_wire::{understanding::*, workbench::*, SharingPolicyWire};
use std::sync::Arc;

fn principal(id: u128) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: Uuid::from_u128(id).to_string(),
        },
    }
}

struct Fixture {
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    clock: FakeClock,
    topic: Uuid,
}
impl Fixture {
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        let ids = FakeId::new(1000, 10000);
        let clock = FakeClock::new(1_700_000_000_000);
        let topic = handle_open_topic(
            store.as_ref(),
            &ids,
            &clock,
            &principal(1),
            OpenTopicRequest {
                command_id: ids.next_uuid(),
                title: "Sharing policy".into(),
                purpose: "Evaluate options".into(),
            },
        )
        .await
        .unwrap()
        .topic_id;
        let f = Self {
            store,
            ids,
            clock,
            topic,
        };
        f.membership(Uuid::from_u128(2), MembershipAction::Admit)
            .await;
        f
    }
    fn ports(&self) -> SharingPolicyCommandPorts<'_> {
        SharingPolicyCommandPorts {
            commit: self.store.as_ref(),
            ledger: self.store.as_ref(),
            ids: &self.ids,
            clock: &self.clock,
        }
    }
    async fn membership(&self, member_id: Uuid, action: MembershipAction) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            &self.ids,
            &self.clock,
            &principal(1),
            MembershipRequest {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                member_id,
                action,
            },
        )
        .await
        .unwrap();
    }
    async fn designate(&self, id: u128, designated: bool) {
        designate_sharing_admin(
            self.ports(),
            &principal(1),
            Uuid::from_u128(id),
            designated,
            self.ids.next_uuid(),
        )
        .await
        .unwrap();
    }
    async fn set(&self, scope: SharingScope, audience: SharingAudience) {
        set_sharing_default(
            self.ports(),
            self.store.as_ref(),
            &principal(2),
            scope,
            audience,
            self.ids.next_uuid(),
            None,
        )
        .await
        .unwrap();
    }
    async fn policy(&self, who: u128) -> SharingPolicyWire {
        read_sharing_policy(
            self.store.as_ref(),
            self.store.as_ref(),
            &principal(who),
            self.topic,
        )
        .await
        .unwrap()
    }
    fn workbench(&self) -> TopicWorkbenchService {
        TopicWorkbenchService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            Arc::new(FakeClock::new(1)),
        )
    }
    fn understanding(&self) -> TopicUnderstandingService {
        TopicUnderstandingService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            Arc::new(FakeClock::new(1)),
            None,
        )
    }
    async fn material(
        &self,
        audience: &str,
        title: &str,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        handle_workbench(
            ideapot_application::WorkbenchCommandPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                access: self.store.clone(),
                blobs: &MemoryBlobStore::new(),
                content_store: self.store.as_ref(),
                extraction: &StubExtractionPort::new(),
                ids: &self.ids,
                clock: &self.clock,
            },
            &principal(1),
            WorkbenchCommandWire {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                action: WorkbenchActionWire::RegisterMaterial {
                    filename: "memo.md".into(),
                    title: title.into(),
                    body: format!("# {title}\nPrivate research"),
                    audience: audience.into(),
                    original_location: None,
                    source_revision: None,
                    authored_at_micros: None,
                    attachment: None,
                    interpretation: None,
                    position: None,
                    offline: None,
                },
            },
        )
        .await
    }
    async fn stance(&self, audience: &str) -> Result<WorkbenchResultWire, WorkbenchError> {
        let topic_version = self
            .store
            .topic_access_snapshot(self.topic)
            .await
            .unwrap()
            .unwrap()
            .facts
            .version;
        handle_understanding(
            self.store.as_ref(),
            UnderstandingReads {
                reads: self.store.clone(),
                access: self.store.clone(),
                sessions: None,
            },
            &self.ids,
            &self.clock,
            &principal(1),
            UnderstandingCommandWire {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                action: UnderstandingActionWire::RecordStance {
                    topic_version,
                    position: "Support".into(),
                    reason: "Private stance reason".into(),
                    audience: audience.into(),
                },
            },
        )
        .await
    }
}

#[tokio::test]
async fn no_policy_has_no_default_or_implicit_owner_administrator_and_nonmembers_learn_nothing() {
    let f = Fixture::new().await;
    for who in [1, 2] {
        let view = f.policy(who).await;
        assert_eq!(view.effective_default, None);
        assert_eq!(view.workspace_default, None);
        assert_eq!(view.topic_default, None);
        assert_eq!(view.source, None);
        assert!(!view.can_edit);
        let count = f.store.event_count();
        assert_eq!(
            set_sharing_default(
                f.ports(),
                f.store.as_ref(),
                &principal(who),
                SharingScope::Workspace,
                SharingAudience::TopicMembers,
                f.ids.next_uuid(),
                None
            )
            .await,
            Err(SharingPolicyError::Denied)
        );
        assert_eq!(f.store.event_count(), count);
    }
    assert_eq!(
        read_workspace_sharing_default(f.store.as_ref(), &principal(1)).await,
        Err(SharingPolicyError::Denied)
    );
    let unknown = Uuid::from_u128(999);
    for topic in [f.topic, unknown] {
        assert_eq!(
            read_sharing_policy(f.store.as_ref(), f.store.as_ref(), &principal(3), topic).await,
            Err(SharingPolicyError::NotFound)
        );
    }
}

#[tokio::test]
async fn designation_add_remove_is_durable_idempotent_and_never_grants_nonhuman_authority() {
    let f = Fixture::new().await;
    let command = f.ids.next_uuid();
    let before = f.store.event_count();
    designate_sharing_admin(f.ports(), &principal(1), Uuid::from_u128(2), true, command)
        .await
        .unwrap();
    designate_sharing_admin(f.ports(), &principal(1), Uuid::from_u128(2), true, command)
        .await
        .unwrap();
    f.designate(2, true).await;
    assert_eq!(f.store.event_count(), before + 1);
    assert!(f.policy(2).await.can_edit);
    assert!(!f.policy(1).await.can_edit);
    assert_eq!(
        designate_sharing_admin(f.ports(), &principal(1), Uuid::from_u128(2), false, command).await,
        Err(SharingPolicyError::Conflict)
    );
    let mut ai = principal(2);
    ai.actor.kind = ActorKind::Agent;
    let count = f.store.event_count();
    assert_eq!(
        set_sharing_default(
            f.ports(),
            f.store.as_ref(),
            &ai,
            SharingScope::Workspace,
            SharingAudience::TopicMembers,
            f.ids.next_uuid(),
            None
        )
        .await,
        Err(SharingPolicyError::Denied)
    );
    assert_eq!(
        designate_sharing_admin(f.ports(), &ai, Uuid::from_u128(3), true, f.ids.next_uuid()).await,
        Err(SharingPolicyError::Denied)
    );
    assert_eq!(
        read_sharing_policy(f.store.as_ref(), f.store.as_ref(), &ai, f.topic).await,
        Err(SharingPolicyError::Denied)
    );
    assert_eq!(f.store.event_count(), count);
    f.designate(2, false).await;
    f.designate(2, false).await;
    assert_eq!(f.store.event_count(), count + 1);
    assert!(!f.policy(2).await.can_edit);
    assert_eq!(
        set_sharing_default(
            f.ports(),
            f.store.as_ref(),
            &principal(2),
            SharingScope::Workspace,
            SharingAudience::OnlyMe,
            f.ids.next_uuid(),
            None
        )
        .await,
        Err(SharingPolicyError::Denied)
    );
    assert_eq!(f.policy(1).await.effective_default, None);
}

#[tokio::test]
async fn topic_override_precedes_workspace_without_leaking_to_another_topic_or_admin_nonmember() {
    let f = Fixture::new().await;
    let other = handle_open_topic(
        f.store.as_ref(),
        &f.ids,
        &f.clock,
        &principal(1),
        OpenTopicRequest {
            command_id: f.ids.next_uuid(),
            title: "Other".into(),
            purpose: "Other policy".into(),
        },
    )
    .await
    .unwrap()
    .topic_id;
    f.designate(2, true).await;
    f.set(SharingScope::Workspace, SharingAudience::TopicMembers)
        .await;
    let workspace = f.policy(1).await;
    assert_eq!(
        workspace.effective_default.as_deref(),
        Some("Topic members")
    );
    assert_eq!(workspace.source.as_deref(), Some("Workspace default"));
    f.set(
        SharingScope::Topic { topic_id: f.topic },
        SharingAudience::OnlyMe,
    )
    .await;
    let topic = f.policy(2).await;
    assert_eq!(topic.effective_default.as_deref(), Some("Only me"));
    assert_eq!(topic.topic_default.as_deref(), Some("Only me"));
    assert_eq!(topic.workspace_default.as_deref(), Some("Topic members"));
    assert_eq!(topic.source.as_deref(), Some("Topic default"));
    assert!(topic.can_edit);
    let other_view = read_sharing_policy(f.store.as_ref(), f.store.as_ref(), &principal(1), other)
        .await
        .unwrap();
    assert_eq!(other_view.topic_default, None);
    assert_eq!(
        other_view.effective_default.as_deref(),
        Some("Topic members")
    );
    let count = f.store.event_count();
    assert_eq!(
        set_sharing_default(
            f.ports(),
            f.store.as_ref(),
            &principal(2),
            SharingScope::Topic { topic_id: other },
            SharingAudience::OnlyMe,
            f.ids.next_uuid(),
            None
        )
        .await,
        Err(SharingPolicyError::NotFound)
    );
    assert_eq!(
        read_sharing_policy(f.store.as_ref(), f.store.as_ref(), &principal(2), other).await,
        Err(SharingPolicyError::NotFound)
    );
    assert_eq!(f.store.event_count(), count);
    f.set(SharingScope::Workspace, SharingAudience::OnlyMe)
        .await;
    assert_eq!(f.policy(1).await.source.as_deref(), Some("Topic default"));
    assert_eq!(
        read_sharing_policy(f.store.as_ref(), f.store.as_ref(), &principal(1), other)
            .await
            .unwrap()
            .effective_default
            .as_deref(),
        Some("Only me")
    );
}

#[tokio::test]
async fn completed_policy_command_replays_after_revocation_but_changed_digest_conflicts() {
    let f = Fixture::new().await;
    f.designate(2, true).await;
    let key = f.ids.next_uuid();
    let scope = SharingScope::Topic { topic_id: f.topic };
    set_sharing_default(
        f.ports(),
        f.store.as_ref(),
        &principal(2),
        scope,
        SharingAudience::OnlyMe,
        key,
        None,
    )
    .await
    .unwrap();
    f.designate(2, false).await;
    let count = f.store.event_count();
    set_sharing_default(
        f.ports(),
        f.store.as_ref(),
        &principal(2),
        scope,
        SharingAudience::OnlyMe,
        key,
        None,
    )
    .await
    .unwrap();
    assert_eq!(f.store.event_count(), count);
    assert_eq!(
        set_sharing_default(
            f.ports(),
            f.store.as_ref(),
            &principal(2),
            scope,
            SharingAudience::TopicMembers,
            key,
            None
        )
        .await,
        Err(SharingPolicyError::Conflict)
    );
    assert_eq!(
        f.policy(1).await.effective_default.as_deref(),
        Some("Only me")
    );
    assert_eq!(
        set_sharing_default(
            f.ports(),
            f.store.as_ref(),
            &principal(2),
            scope,
            SharingAudience::TopicMembers,
            f.ids.next_uuid(),
            None
        )
        .await,
        Err(SharingPolicyError::Denied)
    );
    assert_eq!(f.store.event_count(), count);
}

#[tokio::test]
async fn policy_changes_leave_old_material_and_stance_views_unchanged_and_requests_stay_concrete() {
    let f = Fixture::new().await;
    let material = f
        .material("Only me", "Old private memo")
        .await
        .unwrap()
        .target_id;
    let stance = f.stance("Holder").await.unwrap().target_id;
    let owner_before = f
        .workbench()
        .read(Uuid::from_u128(1), f.topic)
        .await
        .unwrap();
    let member_before = f
        .workbench()
        .read(Uuid::from_u128(2), f.topic)
        .await
        .unwrap();
    let stances_before = f
        .understanding()
        .read(Uuid::from_u128(2), f.topic)
        .await
        .unwrap();
    let old_events = f.store.events();
    f.designate(2, true).await;
    f.set(SharingScope::Workspace, SharingAudience::TopicMembers)
        .await;
    assert_eq!(
        f.workbench()
            .read(Uuid::from_u128(1), f.topic)
            .await
            .unwrap(),
        owner_before
    );
    assert_eq!(
        f.workbench()
            .read(Uuid::from_u128(2), f.topic)
            .await
            .unwrap(),
        member_before
    );
    assert_eq!(
        f.understanding()
            .read(Uuid::from_u128(2), f.topic)
            .await
            .unwrap(),
        stances_before
    );
    assert_eq!(&f.store.events()[..old_events.len()], old_events.as_slice());
    assert!(f.store.events().iter().any(|r|matches!(&r.event,DomainEvent::MaterialRegistered(e) if e.material_id==material && e.audience==MaterialAudience::Registrant)));
    assert!(f.store.events().iter().any(|r|matches!(&r.event,DomainEvent::StanceRecorded(e) if e.stance_id==stance && e.audience==StanceAudience::Holder)));
    // A preselected broader default can be explicitly narrowed by the contributor.
    let private = f
        .material("Only me", "New explicitly private memo")
        .await
        .unwrap()
        .target_id;
    f.stance("Holder").await.unwrap();
    assert!(!f
        .workbench()
        .read(Uuid::from_u128(2), f.topic)
        .await
        .unwrap()
        .materials
        .iter()
        .any(|m| m.material_id == private));
    // A choice made before the policy changed remains the concrete submitted choice.
    f.set(SharingScope::Workspace, SharingAudience::OnlyMe)
        .await;
    let public = f
        .material("Topic members", "Explicit public choice")
        .await
        .unwrap()
        .target_id;
    f.stance("TopicMembers").await.unwrap();
    assert!(f
        .workbench()
        .read(Uuid::from_u128(2), f.topic)
        .await
        .unwrap()
        .materials
        .iter()
        .any(|m| m.material_id == public));
    assert_eq!(
        f.understanding()
            .read(Uuid::from_u128(2), f.topic)
            .await
            .unwrap()
            .shared_stances
            .len(),
        1
    );
    let count = f.store.event_count();
    for invalid in ["", "Workspace", "Everyone"] {
        assert!(matches!(
            f.material(invalid, "Invalid audience").await,
            Err(WorkbenchError::Invalid(_))
        ));
        assert!(matches!(
            f.stance(invalid).await,
            Err(WorkbenchError::Invalid(_))
        ));
    }
    assert_eq!(f.store.event_count(), count);
    assert!(!f
        .store
        .events()
        .iter()
        .any(|r| matches!(r.event, DomainEvent::ItemShared(_))));
}

#[tokio::test]
async fn member_removed_after_final_policy_snapshot_cannot_commit_topic_override() {
    let f = Arc::new(Fixture::new().await);
    f.designate(2, true).await;
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let task = {
        let f = f.clone();
        tokio::spawn(async move {
            set_sharing_default(
                f.ports(),
                f.store.as_ref(),
                &principal(2),
                SharingScope::Topic { topic_id: f.topic },
                SharingAudience::TopicMembers,
                f.ids.next_uuid(),
                None,
            )
            .await
        })
    };
    hold.wait_held().await;
    f.membership(Uuid::from_u128(2), MembershipAction::Remove)
        .await;
    hold.release();
    assert_eq!(task.await.unwrap(), Err(SharingPolicyError::Conflict));
    assert_eq!(f.policy(1).await.topic_default, None);
}

#[tokio::test]
async fn broad_default_never_publishes_old_or_new_private_ai_sessions_and_insights() {
    let f = Fixture::new().await;
    let old = open_ai_session(
        f.store.as_ref(),
        f.store.as_ref(),
        &f.ids,
        &f.clock,
        &principal(1),
        f.topic,
        Some(3),
    )
    .await
    .unwrap();
    record_insight(
        &ideapot_application::AiSessionCommandPorts {
            commit: f.store.as_ref(),
            reader: f.store.as_ref(),
            ids: &f.ids,
            clock: &f.clock,
        },
        &principal(1),
        ideapot_application::RecordInsightRequest {
            session_id: old.session_id,
            command_id: f.ids.next_uuid(),
            body: "Old private insight".into(),
        },
    )
    .await
    .unwrap();
    let before = f
        .store
        .session_content(old.session_id)
        .await
        .unwrap()
        .unwrap();
    f.designate(2, true).await;
    f.set(SharingScope::Workspace, SharingAudience::TopicMembers)
        .await;
    let after = f
        .store
        .session_content(old.session_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(after.state, before.state);
    assert_eq!(after.insights, before.insights);
    assert_eq!(after.turns, before.turns);
    assert_eq!(after.summaries, before.summaries);
    let new = open_ai_session(
        f.store.as_ref(),
        f.store.as_ref(),
        &f.ids,
        &f.clock,
        &principal(2),
        f.topic,
        Some(3),
    )
    .await
    .unwrap();
    record_insight(
        &ideapot_application::AiSessionCommandPorts {
            commit: f.store.as_ref(),
            reader: f.store.as_ref(),
            ids: &f.ids,
            clock: &f.clock,
        },
        &principal(2),
        ideapot_application::RecordInsightRequest {
            session_id: new.session_id,
            command_id: f.ids.next_uuid(),
            body: "New private insight".into(),
        },
    )
    .await
    .unwrap();
    assert_ne!(old.session_id, new.session_id);
    let access = AccessService::new(f.store.clone());
    for (session, owner, other) in [(old.session_id, 1, 2), (new.session_id, 2, 1)] {
        let view = f.store.session_content(session).await.unwrap().unwrap();
        assert_eq!(view.insights.len(), 1);
        assert!(
            access
                .session_access(Uuid::from_u128(owner), f.topic, view.state.owner_id)
                .await
                .unwrap()
                .unwrap()
                .allowed
        );
        assert!(
            !access
                .session_access(Uuid::from_u128(other), f.topic, view.state.owner_id)
                .await
                .unwrap()
                .unwrap()
                .allowed
        );
        assert_eq!(
            record_insight(
                &ideapot_application::AiSessionCommandPorts {
                    commit: f.store.as_ref(),
                    reader: f.store.as_ref(),
                    ids: &f.ids,
                    clock: &f.clock,
                },
                &principal(other),
                ideapot_application::RecordInsightRequest {
                    session_id: session,
                    command_id: f.ids.next_uuid(),
                    body: "Unauthorized insight".into(),
                },
            )
            .await,
            Err(AiSessionCommandError::NotFound)
        );
    }
    let sharing = SharingService::new(f.store.clone(), f.store.clone(), f.store.clone());
    assert!(sharing
        .received(Uuid::from_u128(2), f.topic)
        .await
        .unwrap()
        .is_empty());
    assert!(sharing
        .received(Uuid::from_u128(1), f.topic)
        .await
        .unwrap()
        .is_empty());
    assert!(!f
        .store
        .events()
        .iter()
        .any(|r| matches!(r.event, DomainEvent::ItemShared(_))));
}

#[tokio::test]
async fn web_context_commands_replay_or_conflict_before_membership_revalidation() {
    for scope_is_topic in [false, true] {
        let f = Fixture::new().await;
        f.designate(2, true).await;
        let scope = if scope_is_topic {
            SharingScope::Topic { topic_id: f.topic }
        } else {
            SharingScope::Workspace
        };
        let key = f.ids.next_uuid();
        set_sharing_default(
            f.ports(),
            f.store.as_ref(),
            &principal(2),
            scope,
            SharingAudience::OnlyMe,
            key,
            Some(f.topic),
        )
        .await
        .unwrap();
        f.membership(Uuid::from_u128(2), MembershipAction::Remove)
            .await;
        let count = f.store.event_count();
        set_sharing_default(
            f.ports(),
            f.store.as_ref(),
            &principal(2),
            scope,
            SharingAudience::OnlyMe,
            key,
            Some(f.topic),
        )
        .await
        .unwrap();
        assert_eq!(
            set_sharing_default(
                f.ports(),
                f.store.as_ref(),
                &principal(2),
                scope,
                SharingAudience::TopicMembers,
                key,
                Some(f.topic)
            )
            .await,
            Err(SharingPolicyError::Conflict)
        );
        assert_eq!(
            set_sharing_default(
                f.ports(),
                f.store.as_ref(),
                &principal(2),
                scope,
                SharingAudience::TopicMembers,
                f.ids.next_uuid(),
                Some(f.topic)
            )
            .await,
            Err(SharingPolicyError::NotFound)
        );
        assert_eq!(f.store.event_count(), count);
        assert_eq!(
            f.policy(1).await.effective_default.as_deref(),
            Some("Only me")
        );
    }
}

struct WriteBetweenPolicyReads {
    fixture: Arc<Fixture>,
    writes: std::sync::atomic::AtomicUsize,
    repeat: bool,
}

#[async_trait::async_trait]
impl LedgerReaderPort for WriteBetweenPolicyReads {
    async fn load_events(&self, stream: Uuid) -> Result<Vec<RecordedDomainEvent>, PortError> {
        if stream == sharing_policy::topic_policy_stream_id(self.fixture.topic)
            && (self
                .writes
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
                == 0
                || self.repeat)
        {
            // The new topic override is committed only after the workspace changed:
            // old workspace + new topic values have never coexisted.
            self.fixture
                .set(SharingScope::Workspace, SharingAudience::TopicMembers)
                .await;
            self.fixture
                .set(
                    SharingScope::Topic {
                        topic_id: self.fixture.topic,
                    },
                    SharingAudience::TopicMembers,
                )
                .await;
        }
        self.fixture.store.load_events(stream).await
    }
    async fn load_events_from(
        &self,
        stream: Uuid,
        version: u64,
    ) -> Result<Vec<RecordedDomainEvent>, PortError> {
        self.fixture.store.load_events_from(stream, version).await
    }
    async fn load_events_after_global(
        &self,
        after: LedgerPosition,
        scope: &ports::realtime::EventScope,
    ) -> Result<ports::realtime::ReplayBatch, PortError> {
        self.fixture
            .store
            .load_events_after_global(after, scope)
            .await
    }
}

#[tokio::test]
async fn policy_read_retries_interleaved_workspace_change_before_presenting_topic_override() {
    let f = Arc::new(Fixture::new().await);
    f.designate(2, true).await;
    f.set(SharingScope::Workspace, SharingAudience::OnlyMe)
        .await;
    let ledger = WriteBetweenPolicyReads {
        fixture: f.clone(),
        writes: std::sync::atomic::AtomicUsize::new(0),
        repeat: false,
    };
    let view = read_sharing_policy(&ledger, f.store.as_ref(), &principal(1), f.topic)
        .await
        .unwrap();
    assert_eq!(view.workspace_default.as_deref(), Some("Topic members"));
    assert_eq!(view.topic_default.as_deref(), Some("Topic members"));
    assert_eq!(view.source.as_deref(), Some("Topic default"));
}

#[tokio::test]
async fn policy_read_conflicts_after_bounded_retries_instead_of_returning_mixed_state() {
    let f = Arc::new(Fixture::new().await);
    f.designate(2, true).await;
    f.set(SharingScope::Workspace, SharingAudience::OnlyMe)
        .await;
    let ledger = WriteBetweenPolicyReads {
        fixture: f.clone(),
        writes: std::sync::atomic::AtomicUsize::new(0),
        repeat: true,
    };
    assert_eq!(
        read_sharing_policy(&ledger, f.store.as_ref(), &principal(1), f.topic).await,
        Err(SharingPolicyError::Conflict)
    );
}
