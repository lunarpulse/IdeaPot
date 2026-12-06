// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The read-only automation limit policy: the deployment's value passes through
//! for a topic member, and anyone else learns nothing.
use ideapot_application::{
    handle_open_topic, read_automation_limit_policy,
    testkit::{
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
    },
    Actor, ActorKind, AutomationPolicyError, IdPort, OpenTopicRequest, Principal, Uuid,
};
use ideapot_wire::AutomationLimitPolicyWire;

fn principal(kind: ActorKind, id: u128) -> Principal {
    Principal {
        actor: Actor {
            kind,
            id: Uuid::from_u128(id).to_string(),
        },
    }
}

async fn topic(store: &MemoryCommitPort, owner: u128) -> Uuid {
    let ids = FakeId::new(1000, 10000);
    let clock = FakeClock::new(1_700_000_000_000);
    handle_open_topic(
        store,
        &ids,
        &clock,
        &principal(ActorKind::Human, owner),
        OpenTopicRequest {
            command_id: ids.next_uuid(),
            title: "Automation policy".into(),
            purpose: "Read the limit".into(),
        },
    )
    .await
    .unwrap()
    .topic_id
}

#[tokio::test]
async fn a_member_reads_the_deployment_value_and_its_absence() {
    let store = MemoryCommitPort::default();
    let topic = topic(&store, 1).await;
    for limit in [Some(7), None] {
        assert_eq!(
            read_automation_limit_policy(&store, &principal(ActorKind::Human, 1), topic, limit)
                .await,
            Ok(AutomationLimitPolicyWire {
                question_limit: limit
            })
        );
    }
}

#[tokio::test]
async fn a_nonmember_and_a_missing_topic_are_the_same_not_found() {
    let store = MemoryCommitPort::default();
    let topic = topic(&store, 1).await;
    for id in [topic, Uuid::from_u128(999)] {
        assert_eq!(
            read_automation_limit_policy(&store, &principal(ActorKind::Human, 2), id, Some(7))
                .await,
            Err(AutomationPolicyError::NotFound)
        );
    }
}

#[tokio::test]
async fn a_nonhuman_principal_is_denied() {
    let store = MemoryCommitPort::default();
    let topic = topic(&store, 1).await;
    for kind in [ActorKind::Agent, ActorKind::System] {
        assert_eq!(
            read_automation_limit_policy(&store, &principal(kind, 1), topic, Some(7)).await,
            Err(AutomationPolicyError::Denied)
        );
    }
}
