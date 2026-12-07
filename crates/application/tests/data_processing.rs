// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Keyed data-processing approvals through the web paths: only a shared
//! administrator who is a topic member may preview, set or withdraw a key, every
//! write carries the version the preview showed, and nothing is recorded on a
//! refusal.
use ideapot_application::{
    approve_data_processing, handle_membership, handle_open_topic, preview_data_processing,
    read_data_processing, revoke_data_processing, revoke_data_processing_approval,
    set_data_processing_approval, AiSessionReadPort, ApproveDataProcessing, MODEL_PROVIDER,
    MODEL_PURPOSE,
};
use ideapot_application::{
    services::sharing_policy::{designate_sharing_admin, SharingPolicyCommandPorts},
    testkit::{
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
    },
    ApprovalCriteria, DataProcessingChange, DataProcessingCommandError as Error,
    DataProcessingCommandPorts, DataProcessingReadPort, IdPort, MembershipAction,
    MembershipRequest, OpenTopicRequest, Principal, RevokeDataProcessingApproval,
    SetDataProcessingApproval, Uuid,
};
use ideapot_kernel::hashchain::{Actor, ActorKind};
use std::sync::Arc;

const OWNER: u128 = 1;
const ADMIN: u128 = 2;
const MEMBER: u128 = 3;
const OUTSIDER: u128 = 4;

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
    other_topic: Uuid,
}

impl Fixture {
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        let ids = FakeId::new(1000, 10000);
        let clock = FakeClock::new(1_700_000_000_000);
        let mut topics = Vec::new();
        for title in ["First", "Second"] {
            topics.push(
                handle_open_topic(
                    store.as_ref(),
                    &ids,
                    &clock,
                    &principal(OWNER),
                    OpenTopicRequest {
                        command_id: ids.next_uuid(),
                        title: title.into(),
                        purpose: "Approvals".into(),
                    },
                )
                .await
                .expect("topic")
                .topic_id,
            );
        }
        let f = Self {
            store,
            ids,
            clock,
            topic: topics[0],
            other_topic: topics[1],
        };
        for topic in [f.topic, f.other_topic] {
            for member in [ADMIN, MEMBER] {
                handle_membership(
                    f.store.as_ref(),
                    f.store.clone(),
                    &f.ids,
                    &f.clock,
                    &principal(OWNER),
                    MembershipRequest {
                        command_id: f.ids.next_uuid(),
                        topic_id: topic,
                        member_id: Uuid::from_u128(member),
                        action: MembershipAction::Admit,
                    },
                )
                .await
                .expect("admit");
            }
        }
        f.designate(ADMIN, true).await;
        f
    }

    async fn designate(&self, account: u128, designated: bool) {
        designate_sharing_admin(
            SharingPolicyCommandPorts {
                commit: self.store.as_ref(),
                ledger: self.store.as_ref(),
                ids: &self.ids,
                clock: &self.clock,
            },
            &principal(OWNER),
            Uuid::from_u128(account),
            designated,
            self.ids.next_uuid(),
        )
        .await
        .expect("designate");
    }

    fn ports(&self) -> DataProcessingCommandPorts<'_> {
        DataProcessingCommandPorts {
            commit: self.store.as_ref(),
            ledger: self.store.as_ref(),
            access: self.store.as_ref(),
            reader: self.store.as_ref(),
            ids: &self.ids,
            clock: &self.clock,
        }
    }

    fn set_command(&self, topic: Uuid, approver: u128, model: &str) -> SetDataProcessingApproval {
        SetDataProcessingApproval {
            topic_id: topic,
            provider: MODEL_PROVIDER.into(),
            model_id: model.into(),
            purpose: MODEL_PURPOSE.into(),
            store_responses: false,
            hosted_tools: vec![],
            approver_id: Uuid::from_u128(approver),
            criteria: ApprovalCriteria {
                training_use_excluded: Some(true),
                abuse_log_retention_accepted: Some(true),
                abuse_log_note: Some("Exceptions accepted.".into()),
                subprocessors_reviewed_on: Some("2026-12-07".into()),
            },
        }
    }

    fn revoke_command(&self, topic: Uuid, revoker: u128) -> RevokeDataProcessingApproval {
        RevokeDataProcessingApproval {
            topic_id: topic,
            provider: MODEL_PROVIDER.into(),
            purpose: MODEL_PURPOSE.into(),
            revoked_by: Uuid::from_u128(revoker),
        }
    }

    async fn set(
        &self,
        who: u128,
        command: SetDataProcessingApproval,
        expected_version: u64,
    ) -> Result<(), Error> {
        set_data_processing_approval(
            self.ports(),
            &principal(who),
            command,
            expected_version,
            self.ids.next_uuid(),
        )
        .await
    }

    async fn revoke(
        &self,
        who: u128,
        command: RevokeDataProcessingApproval,
        expected_version: u64,
    ) -> Result<(), Error> {
        revoke_data_processing_approval(
            self.ports(),
            &principal(who),
            command,
            expected_version,
            self.ids.next_uuid(),
        )
        .await
    }

    async fn current(&self, topic: Uuid) -> Option<String> {
        self.store
            .current_data_processing(topic, MODEL_PROVIDER, MODEL_PURPOSE)
            .await
            .unwrap()
            .map(|(approval, _)| approval.model_id)
    }

    async fn version(&self, topic: Uuid) -> Option<u64> {
        self.store
            .data_processing_keys(topic)
            .await
            .unwrap()
            .keys
            .first()
            .map(|key| key.version)
    }
}

#[tokio::test]
async fn a_shared_administrator_approves_replaces_and_withdraws_one_key() {
    let f = Fixture::new().await;
    // First approval: the preview shows no earlier approval and version 0.
    let preview = preview_data_processing(
        f.ports(),
        &principal(ADMIN),
        DataProcessingChange::Set(f.set_command(f.topic, ADMIN, "model-1")),
    )
    .await
    .expect("preview");
    assert_eq!(preview.version, 0);
    assert!(preview.before.is_none());
    assert_eq!(
        preview.after.as_ref().map(|after| after.model_id.as_str()),
        Some("model-1")
    );
    assert_eq!(f.current(f.topic).await, None, "a preview records nothing");
    f.set(ADMIN, f.set_command(f.topic, ADMIN, "model-1"), 0)
        .await
        .expect("first approval");
    assert_eq!(f.current(f.topic).await.as_deref(), Some("model-1"));
    assert_eq!(f.version(f.topic).await, Some(1));

    // The view shows the approval, its approver, the recorded criteria and the
    // viewer's capability; a plain member sees it read-only.
    let view = read_data_processing(f.ports(), &principal(ADMIN), f.topic)
        .await
        .expect("admin view");
    assert!(view.can_edit);
    assert_eq!(view.keys.len(), 1);
    assert_eq!(view.keys[0].approval.approver_id, Uuid::from_u128(ADMIN));
    assert!(view.keys[0].approval.criteria.is_recorded());
    let member_view = read_data_processing(f.ports(), &principal(MEMBER), f.topic)
        .await
        .expect("member view");
    assert!(!member_view.can_edit);
    assert_eq!(member_view.keys, view.keys);

    // Another topic's approval is its own key.
    f.set(ADMIN, f.set_command(f.other_topic, ADMIN, "model-b"), 0)
        .await
        .expect("other topic approval");

    // Replacement: the preview shows both sides at version 1.
    let preview = preview_data_processing(
        f.ports(),
        &principal(ADMIN),
        DataProcessingChange::Set(f.set_command(f.topic, ADMIN, "model-2")),
    )
    .await
    .expect("replacement preview");
    assert_eq!(preview.version, 1);
    assert_eq!(
        preview
            .before
            .as_ref()
            .map(|before| before.model_id.as_str()),
        Some("model-1")
    );
    assert_eq!(
        preview.after.as_ref().map(|after| after.model_id.as_str()),
        Some("model-2")
    );
    f.set(ADMIN, f.set_command(f.topic, ADMIN, "model-2"), 1)
        .await
        .expect("replacement");
    assert_eq!(f.current(f.topic).await.as_deref(), Some("model-2"));
    assert_eq!(f.version(f.topic).await, Some(2));
    assert_eq!(f.current(f.other_topic).await.as_deref(), Some("model-b"));
    assert_eq!(f.version(f.other_topic).await, Some(1));

    // Withdrawal: nothing in force afterwards, the other topic is untouched.
    let preview = preview_data_processing(
        f.ports(),
        &principal(ADMIN),
        DataProcessingChange::Revoke(f.revoke_command(f.topic, ADMIN)),
    )
    .await
    .expect("withdrawal preview");
    assert_eq!(preview.version, 2);
    assert!(preview.before.is_some());
    assert!(preview.after.is_none());
    f.revoke(ADMIN, f.revoke_command(f.topic, ADMIN), 2)
        .await
        .expect("withdrawal");
    assert_eq!(f.current(f.topic).await, None);
    assert_eq!(f.version(f.topic).await, Some(3));
    assert_eq!(f.current(f.other_topic).await.as_deref(), Some("model-b"));
    let view = read_data_processing(f.ports(), &principal(MEMBER), f.topic)
        .await
        .expect("view after withdrawal");
    assert_eq!(view.keys[0].revoked_by, Some(Uuid::from_u128(ADMIN)));
    // A second withdrawal has nothing to withdraw.
    assert!(matches!(
        f.revoke(ADMIN, f.revoke_command(f.topic, ADMIN), 3).await,
        Err(Error::Invalid(_))
    ));
    // Approving again raises the version once more.
    f.set(ADMIN, f.set_command(f.topic, ADMIN, "model-3"), 3)
        .await
        .expect("approval after withdrawal");
    assert_eq!(f.version(f.topic).await, Some(4));
    assert_eq!(f.current(f.topic).await.as_deref(), Some("model-3"));

    // The history keeps every change with its actor.
    let history = f
        .store
        .data_processing_history(f.topic, MODEL_PROVIDER, MODEL_PURPOSE)
        .await
        .unwrap();
    assert_eq!(history.len(), 4);
    assert!(history
        .iter()
        .all(|recorded| recorded.header.actor.id == Uuid::from_u128(ADMIN).to_string()));
}

#[tokio::test]
async fn a_stale_version_is_a_conflict_and_records_nothing() {
    let f = Fixture::new().await;
    f.set(ADMIN, f.set_command(f.topic, ADMIN, "model-1"), 0)
        .await
        .expect("approval");
    let before = f.store.event_count();
    // Another version than the key's current one: too old and too new.
    for stale in [0, 2] {
        assert_eq!(
            f.set(ADMIN, f.set_command(f.topic, ADMIN, "model-2"), stale)
                .await,
            Err(Error::Conflict),
            "set at version {stale}"
        );
        assert_eq!(
            f.revoke(ADMIN, f.revoke_command(f.topic, ADMIN), stale)
                .await,
            Err(Error::Conflict),
            "withdrawal at version {stale}"
        );
    }
    assert_eq!(f.store.event_count(), before);
    assert_eq!(f.current(f.topic).await.as_deref(), Some("model-1"));
    assert_eq!(f.version(f.topic).await, Some(1));
}

#[tokio::test]
async fn only_a_member_who_is_a_shared_administrator_may_write() {
    let f = Fixture::new().await;
    f.set(ADMIN, f.set_command(f.topic, ADMIN, "model-1"), 0)
        .await
        .expect("approval");
    let before = f.store.event_count();
    // The topic owner is no administrator by that fact; a plain member and an
    // outsider are refused the same way, and none of them writes or previews.
    for who in [OWNER, MEMBER, OUTSIDER] {
        assert_eq!(
            f.set(who, f.set_command(f.topic, who, "model-2"), 1).await,
            Err(Error::NotFound),
            "set by {who}"
        );
        assert_eq!(
            f.revoke(who, f.revoke_command(f.topic, who), 1).await,
            Err(Error::NotFound),
            "withdrawal by {who}"
        );
        assert_eq!(
            preview_data_processing(
                f.ports(),
                &principal(who),
                DataProcessingChange::Set(f.set_command(f.topic, who, "model-2")),
            )
            .await,
            Err(Error::NotFound),
            "preview by {who}"
        );
    }
    // An unknown topic looks the same.
    assert_eq!(
        f.set(
            ADMIN,
            f.set_command(Uuid::from_u128(0xDEAD), ADMIN, "model-2"),
            0
        )
        .await,
        Err(Error::NotFound)
    );
    // Reading is for members only; the owner reads without the change capability.
    assert_eq!(
        read_data_processing(f.ports(), &principal(OUTSIDER), f.topic).await,
        Err(Error::NotFound)
    );
    assert!(
        !read_data_processing(f.ports(), &principal(OWNER), f.topic)
            .await
            .expect("owner view")
            .can_edit
    );
    assert_eq!(f.store.event_count(), before);
    assert_eq!(f.current(f.topic).await.as_deref(), Some("model-1"));
}

#[tokio::test]
async fn a_withdrawn_administrator_can_no_longer_write() {
    let f = Fixture::new().await;
    f.designate(ADMIN, false).await;
    let before = f.store.event_count();
    assert_eq!(
        f.set(ADMIN, f.set_command(f.topic, ADMIN, "model-1"), 0)
            .await,
        Err(Error::NotFound)
    );
    assert_eq!(f.store.event_count(), before);
    assert_eq!(f.current(f.topic).await, None);
}

#[tokio::test]
async fn the_recorded_approver_is_the_actor_and_the_criteria_are_complete() {
    let f = Fixture::new().await;
    let before = f.store.event_count();
    // A request naming someone else as approver is refused, never recorded.
    assert!(matches!(
        f.set(ADMIN, f.set_command(f.topic, MEMBER, "model-1"), 0)
            .await,
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        f.revoke(ADMIN, f.revoke_command(f.topic, MEMBER), 0).await,
        Err(Error::Invalid(_))
    ));
    // Every criterion is required on the web path.
    for criteria in [
        ApprovalCriteria::default(),
        ApprovalCriteria {
            training_use_excluded: Some(false),
            ..f.set_command(f.topic, ADMIN, "m").criteria
        },
        ApprovalCriteria {
            abuse_log_note: None,
            ..f.set_command(f.topic, ADMIN, "m").criteria
        },
        ApprovalCriteria {
            subprocessors_reviewed_on: Some("yesterday".into()),
            ..f.set_command(f.topic, ADMIN, "m").criteria
        },
    ] {
        let command = SetDataProcessingApproval {
            criteria,
            ..f.set_command(f.topic, ADMIN, "model-1")
        };
        assert!(matches!(
            f.set(ADMIN, command, 0).await,
            Err(Error::Invalid(_))
        ));
    }
    assert_eq!(f.store.event_count(), before);
    assert_eq!(f.current(f.topic).await, None);
}

#[tokio::test]
async fn a_repeated_command_replays_and_records_once() {
    let f = Fixture::new().await;
    let command_id = f.ids.next_uuid();
    for _ in 0..2 {
        set_data_processing_approval(
            f.ports(),
            &principal(ADMIN),
            f.set_command(f.topic, ADMIN, "model-1"),
            0,
            command_id,
        )
        .await
        .expect("approval or its replay");
    }
    assert_eq!(f.version(f.topic).await, Some(1));
}

#[tokio::test]
async fn operator_commands_replace_and_withdraw_only_the_named_keys() {
    let f = Fixture::new().await;
    for (topics, model) in [
        (vec![f.topic, f.other_topic], "model-1"),
        (vec![f.topic], "model-2"),
    ] {
        approve_data_processing(
            f.store.as_ref(),
            &f.ids,
            &f.clock,
            &principal(OWNER),
            ApproveDataProcessing {
                provider: MODEL_PROVIDER.into(),
                model_id: model.into(),
                purpose: MODEL_PURPOSE.into(),
                store_responses: false,
                hosted_tools: vec![],
                approver_id: Uuid::from_u128(OWNER),
                approved_topic_ids: topics,
                criteria: Default::default(),
            },
            f.ids.next_uuid(),
        )
        .await
        .expect("operator approval");
    }
    assert_eq!(f.current(f.topic).await.as_deref(), Some("model-2"));
    assert_eq!(f.current(f.other_topic).await.as_deref(), Some("model-1"));
    assert_eq!(f.version(f.topic).await, Some(2));
    assert_eq!(f.version(f.other_topic).await, Some(1));

    let owner = principal(OWNER);
    let revoke = |topic: Uuid| {
        revoke_data_processing(
            f.store.as_ref(),
            f.store.as_ref(),
            &f.ids,
            &f.clock,
            &owner,
            f.revoke_command(topic, OWNER),
            f.ids.next_uuid(),
        )
    };
    assert_eq!(revoke(f.topic).await, Ok(true));
    assert_eq!(f.current(f.topic).await, None);
    assert_eq!(f.current(f.other_topic).await.as_deref(), Some("model-1"));
    let before = f.store.event_count();
    assert_eq!(revoke(f.topic).await, Ok(false), "nothing left to withdraw");
    assert_eq!(f.store.event_count(), before);
}
