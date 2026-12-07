// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The app shell names a topic only from the S-01 list read. That read returns
//! only topics the viewer can open now: a non-member never sees a topic, and a
//! removed member stops seeing it.
#![cfg(feature = "server")]

use std::sync::Arc;

use async_trait::async_trait;
use ideapot_application::{
    ports::identity::{with_request_principal, RequestIdentity},
    testkit::{
        acquisition_stub::AcquisitionStub,
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        fakes::make_in_memory_ledger,
        render_stub::StubContentRenderPort,
    },
    *,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};
use ideapot_web::{
    app_state::{init_app_state, AppState},
    routes::list_topics_reflected,
};
use ideapot_wire::ReflectedReadWire;

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

/// A list port that hands back every known topic with its current access
/// facts whoever asks, so the visibility decision under test is the server
/// read's own filter and not this fake.
struct EveryTopic {
    store: Arc<MemoryCommitPort>,
    topics: Vec<(Uuid, &'static str)>,
}

#[async_trait]
impl TopicListPort for EveryTopic {
    async fn list_topics(
        &self,
        _principal: Uuid,
    ) -> Result<
        (
            Vec<(TopicListItem, TopicAccessSnapshot)>,
            ideapot_kernel::LedgerPosition,
        ),
        PortError,
    > {
        let mut listed = Vec::new();
        let mut position = ideapot_kernel::LedgerPosition::ZERO;
        for (topic_id, title) in &self.topics {
            let Some(snapshot) = self.store.topic_access_snapshot(*topic_id).await? else {
                continue;
            };
            position = position.max(snapshot.authorization_position);
            listed.push((
                TopicListItem {
                    topic_id: *topic_id,
                    title: (*title).to_owned(),
                    cursor: String::new(),
                },
                snapshot,
            ));
        }
        Ok((listed, position))
    }
}

async fn listed(who: Uuid) -> Vec<(String, u64)> {
    match with_request_principal(Some(actor(who)), list_topics_reflected(None))
        .await
        .expect("the list read succeeds for a signed-in person")
    {
        ReflectedReadWire::Ready { value, .. } => value
            .into_iter()
            .map(|topic| (topic.title, topic.version))
            .collect(),
        ReflectedReadWire::Pending => panic!("a read without a minimum is ready"),
    }
}

async fn titles(who: Uuid) -> Vec<String> {
    listed(who)
        .await
        .into_iter()
        .map(|(title, _)| title)
        .collect()
}

#[tokio::test]
async fn the_topic_list_names_only_topics_the_viewer_can_open() {
    let owner = Uuid::from_u128(1);
    let other_owner = Uuid::from_u128(2);
    let member = Uuid::from_u128(3);
    let store = Arc::new(MemoryCommitPort::default());
    for (id, handle) in [(owner, "owner"), (other_owner, "other"), (member, "member")] {
        store.set_handle(id, handle);
    }
    let ids = FakeId::new(100, 1000);
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let mut opened = Vec::new();
    for (who, title) in [(owner, "Shared topic"), (other_owner, "Private topic")] {
        let topic = handle_open_topic(
            store.as_ref(),
            &ids,
            clock.as_ref(),
            &actor(who),
            OpenTopicRequest {
                command_id: Uuid::now_v7(),
                title: title.into(),
                purpose: "Purpose".into(),
            },
        )
        .await
        .expect("topic")
        .topic_id;
        opened.push((topic, title));
    }
    let shared = opened[0].0;
    let membership = |action| MembershipRequest {
        command_id: Uuid::now_v7(),
        topic_id: shared,
        member_id: member,
        action,
    };

    let (writer, ledger) = make_in_memory_ledger();
    init_app_state(AppState {
        ledger_writer: Box::new(writer),
        ledger_reader: Box::new(ledger),
        renderer: Box::new(StubContentRenderPort::new()),
        acquisition: Box::new(AcquisitionStub::with_error(
            ideapot_application::ports::acquisition::AcquisitionError::InvalidFormat(
                "unused".into(),
            ),
        )),
        id_port: Box::new(FakeId::new(10_000, 100_000)),
        clock_port: clock.clone(),
        identity: Box::new(RequestIdentity),
        cursor: Arc::new(ideapot_adapters::cursor::ChaChaCursorToken::new([1; 32])),
        topic_commit: Some(store.clone()),
        topic_content: Some(store.clone()),
        blob_store: Some(Arc::new(MemoryBlobStore::new())),
        topic_access: Some(store.clone()),
        topic_list: Some(Arc::new(EveryTopic {
            store: store.clone(),
            topics: opened.clone(),
        })),
        workbench_read: Some(store.clone()),
        data_processing_read: None,
        ai_session_read: Some(store.clone()),
        ai_model: None,
        ai_model_id: None,
        ai_question_limit: None,
        ai_context_input_budget: None,
        ai_stage_hook: None,
        durable_doorbell: Arc::new(|_| {}),
        extraction: Some(Arc::new(StubExtractionPort::new())),
        connector: None,
    });

    // Each owner sees exactly their own topic; the other owner's is absent.
    assert_eq!(titles(owner).await, vec!["Shared topic"]);
    assert_eq!(titles(other_owner).await, vec!["Private topic"]);
    // A person with no membership sees nothing (positive controls above).
    assert!(titles(member).await.is_empty());

    // Admitted, the member sees the shared topic and still not the private one.
    handle_membership(
        store.as_ref(),
        store.clone(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        membership(MembershipAction::Admit),
    )
    .await
    .expect("admit");
    assert_eq!(titles(member).await, vec!["Shared topic"]);

    // Removed, the topic is gone from the member's list again.
    handle_membership(
        store.as_ref(),
        store.clone(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        membership(MembershipAction::Remove),
    )
    .await
    .expect("remove");
    assert!(titles(member).await.is_empty());
    assert_eq!(titles(owner).await, vec!["Shared topic"]);

    // Each topic is listed at its topic version, the one the access decision
    // read and the context header shows (the title never changed: a title
    // version would still be 1).
    let snapshot = store
        .topic_access_snapshot(shared)
        .await
        .expect("the access read succeeds")
        .expect("the topic exists");
    assert!(snapshot.facts.version > 1, "{}", snapshot.facts.version);
    assert_eq!(
        listed(owner).await,
        vec![("Shared topic".to_owned(), snapshot.facts.version)]
    );
}
