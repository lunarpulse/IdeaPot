// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request-scoped connector change attention through the server functions: a
//! newer version reaches the registrant only, an access loss the registrant
//! and the members the copy is shared with, each in their own identifier-free
//! sentence, and a member the copy is not shown to reads a list that is the
//! same bytes whatever the registrant's connector materials are. Every
//! refusal is the same `not found`; reads write nothing and a stranger's mark
//! of another member's item is refused without a write.
//!
//! The server keeps one global application state, so the scenarios run in one
//! test over one store.
#![cfg(feature = "server")]

mod support {
    pub mod refusal;
}
use async_trait::async_trait;
use ideapot_application::{
    canonicalize, handle_membership, handle_open_topic, handle_share_items, handle_stop_sharing,
    ports::identity::{with_request_principal, RequestIdentity},
    ports::realtime::{EventScope, ReplayBatch},
    testkit::{
        acquisition_stub::AcquisitionStub,
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        connector_stub::seed_connector_material,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        fakes::make_in_memory_ledger,
        inspection::{contains_uuid, json_keys},
        render_stub::StubContentRenderPort,
    },
    AccessReadPort, CommitBatch, CommitPort, ConnectorSource, ContentDigest, ContentRef,
    ContentStorePort, ContentWrite, DomainEvent, EventHeader, ExpectedStreamVersion,
    IdempotencyKey, IdempotencyRecord, LedgerReaderPort, MaterialAccessLost,
    MaterialAccessRestored, MaterialUpstreamChanged, MembershipAction, MembershipRequest,
    OpenTopicRequest, PortError, Principal, RecordedDomainEvent, ShareItemsPorts, SharingService,
    StopSharingPorts, TopicAccessSnapshot, TopicListItem, TopicListPort, WorkbenchReadPort,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    LedgerPosition, Uuid,
};
use ideapot_web::{
    app_state::{init_app_state, AppState},
    attention::{mark_attention_read, read_attention_reflected},
};
use ideapot_wire::MessageCodeWire;
use ideapot_wire::{
    sharing::{ShareItemsWire, ShareSelectionWire, SharingPreviewRequestWire, StopSharingWire},
    AttentionCategoryWire, AttentionImportanceWire, AttentionItemWire, AttentionListWire,
    MarkAttentionReadWire, ReflectedReadWire,
};
use std::sync::Arc;
use support::refusal::refusal;

const TOPIC_TITLE: &str = "Connector attention topic";
const MATERIAL_TITLE: &str = "SECRET connector title";
const REASON: &str = "SECRET denied reason";
const HANDLES: [&str; 5] = ["olive", "rita", "carl", "gale", "stranger"];
const OBSERVED: &str = "A newer version of a material you imported was found at its source. The topic still uses version 1.";
const LOST_MINE: &str = "The source of a material you imported no longer gives access to it.";
const LOST_SHARED: &str = "The source of a material shared with you no longer gives access to it.";

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

async fn attention(who: Option<Uuid>, topic: String) -> Result<AttentionListWire, String> {
    with_request_principal(who.map(actor), read_attention_reflected(Some(topic), None))
        .await
        .map(|read| match read {
            ReflectedReadWire::Ready { value, .. } => value,
            ReflectedReadWire::Pending => panic!("a read without a minimum is ready"),
        })
        .map_err(|error| error.to_string())
}

/// The items that link to an S-05 material.
fn connector(list: &AttentionListWire) -> Vec<AttentionItemWire> {
    list.items
        .iter()
        .filter(|item| {
            item.links
                .iter()
                .any(|link| link.anchor.starts_with("material-"))
        })
        .cloned()
        .collect()
}

struct StoreLedger(Arc<MemoryCommitPort>);
#[async_trait]
impl LedgerReaderPort for StoreLedger {
    async fn load_events(&self, stream_id: Uuid) -> Result<Vec<RecordedDomainEvent>, PortError> {
        self.0.load_events(stream_id).await
    }
    async fn load_events_from(
        &self,
        stream_id: Uuid,
        after_version: u64,
    ) -> Result<Vec<RecordedDomainEvent>, PortError> {
        self.0.load_events_from(stream_id, after_version).await
    }
    async fn load_events_after_global(
        &self,
        after_cursor: LedgerPosition,
        scope: &EventScope,
    ) -> Result<ReplayBatch, PortError> {
        self.0.load_events_after_global(after_cursor, scope).await
    }
}

struct Topics(Arc<MemoryCommitPort>);
#[async_trait]
impl TopicListPort for Topics {
    async fn list_topics(
        &self,
        principal: Uuid,
    ) -> Result<(Vec<(TopicListItem, TopicAccessSnapshot)>, LedgerPosition), PortError> {
        let mut listed = Vec::new();
        let mut position = LedgerPosition::ZERO;
        for snapshot in self.0.topic_access_snapshots(principal).await? {
            position = position.max(snapshot.authorization_position);
            let topic_id = snapshot.facts.topic_id;
            let Some(read) = self.0.workbench_snapshot(topic_id).await? else {
                continue;
            };
            let title = read.events.iter().find_map(|record| match &record.event {
                DomainEvent::TopicOpened(opened) => Some(opened.title.clone()),
                _ => None,
            });
            let Some(title) = title else { continue };
            listed.push((
                TopicListItem {
                    topic_id,
                    title: self.0.get(&title).await?.unwrap_or_default(),
                    cursor: String::new(),
                },
                snapshot,
            ));
        }
        Ok((listed, position))
    }
}

struct World {
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    clock: Arc<FakeClock>,
    topic: Uuid,
    material: Uuid,
    owner: Uuid,
}

impl World {
    /// Commits one fact of the material's stream, returning its event id.
    async fn fact(&self, actor_id: Uuid, event: DomainEvent, writes: Vec<ContentWrite>) -> Uuid {
        let version = self.store.load_events(self.material).await.unwrap().len() as u64;
        let event_id = Uuid::now_v7();
        self.store
            .commit(CommitBatch {
                topic_guard: None,
                expected_versions: vec![ExpectedStreamVersion {
                    stream_id: self.material,
                    version,
                }],
                events: vec![RecordedDomainEvent {
                    header: EventHeader {
                        schema_version: 1,
                        event_id,
                        causation_id: event_id,
                        correlation_id: event_id,
                        actor: actor(actor_id).actor,
                        recorded_at: 1_700_000_000_000_000 + version as i64,
                        stream_id: self.material,
                        payload: canonicalize(&event),
                    },
                    event,
                }],
                content_writes: writes,
                attachment_writes: Vec::new(),
                reservation_judged_at_micros: None,
                idempotency: IdempotencyRecord {
                    key: IdempotencyKey {
                        principal_id: actor_id,
                        command_type: "Fixture".into(),
                        scope_marker: self.material.to_string(),
                        key: event_id,
                    },
                    request_digest: [0; 32],
                    result_bytes: Vec::new(),
                },
            })
            .await
            .expect("fixture commit");
        event_id
    }

    /// The registrant's pass found other text at the source.
    async fn observe(&self, body: &str, marker: u128) {
        let events = self.store.load_events(self.material).await.unwrap();
        let DomainEvent::MaterialRegistered(registered) = &events[0].event else {
            panic!("the registration comes first")
        };
        let mut source: ConnectorSource = registered.connector.clone().expect("online");
        let reference = |n: u128| ContentRef {
            content_id: Uuid::from_u128(0x5e_0000_0000 + marker * 16 + n),
            version: 1,
        };
        source.body_sha256 = Some(ContentDigest::of(body.as_bytes()));
        source.revision = Some(reference(1));
        self.fact(
            self.owner,
            DomainEvent::MaterialUpstreamChanged(MaterialUpstreamChanged {
                schema_version: 1,
                material_id: self.material,
                topic_id: self.topic,
                observed_by: self.owner,
                compared_version: 1,
                body: reference(0),
                connector: source,
                reviewed_at_source: None,
            }),
            vec![
                ContentWrite {
                    reference: reference(0),
                    body: body.into(),
                },
                ContentWrite {
                    reference: reference(1),
                    body: format!("\"m{marker}\""),
                },
            ],
        )
        .await;
    }

    async fn lose(&self) {
        let reason = ContentRef {
            content_id: Uuid::from_u128(0x5e_ff00_0000 + self.store.event_count() as u128),
            version: 1,
        };
        self.fact(
            self.owner,
            DomainEvent::MaterialAccessLost(MaterialAccessLost {
                schema_version: 1,
                material_id: self.material,
                topic_id: self.topic,
                reported_by: self.owner,
                reason: reason.clone(),
            }),
            vec![ContentWrite {
                reference: reason,
                body: REASON.into(),
            }],
        )
        .await;
    }

    async fn restore(&self) {
        self.fact(
            self.owner,
            DomainEvent::MaterialAccessRestored(MaterialAccessRestored {
                schema_version: 1,
                material_id: self.material,
                topic_id: self.topic,
                restored_by: self.owner,
            }),
            Vec::new(),
        )
        .await;
    }

    async fn share(&self, recipients: &[Uuid]) -> Uuid {
        let request = SharingPreviewRequestWire {
            topic_id: self.topic,
            items: vec![ShareSelectionWire::Material {
                material_id: self.material,
            }],
            recipients: recipients.to_vec(),
        };
        let preview =
            SharingService::new(self.store.clone(), self.store.clone(), self.store.clone())
                .preview(self.owner, request.clone())
                .await
                .expect("preview");
        handle_share_items(
            ShareItemsPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                sessions: self.store.clone(),
                content: self.store.clone(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &actor(self.owner),
            ShareItemsWire {
                command_id: Uuid::now_v7(),
                topic_id: self.topic,
                items: request.items,
                recipients: request.recipients,
                expected_versions: preview.expected_versions,
            },
        )
        .await
        .expect("share")[0]
    }

    async fn stop_sharing(&self, share: Uuid) {
        handle_stop_sharing(
            StopSharingPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &actor(self.owner),
            StopSharingWire {
                command_id: Uuid::now_v7(),
                topic_id: self.topic,
                share_id: share,
            },
        )
        .await
        .expect("stop sharing");
    }

    /// The connector items `who` reads: no write, no identifier but the
    /// topic's and the material anchor's, no title, handle or reason, and
    /// exactly the item fields.
    async fn items(&self, who: Uuid) -> Vec<AttentionItemWire> {
        let before = self.store.event_count();
        let list = attention(Some(who), self.topic.to_string())
            .await
            .expect("member attention");
        assert_eq!(self.store.event_count(), before, "a read writes nothing");
        let items = connector(&list);
        for item in &items {
            let json = serde_json::to_string(item).expect("item JSON");
            assert_eq!(
                json_keys(&json),
                [
                    "action",
                    "announce",
                    "category",
                    "impact",
                    "importance",
                    "item_key",
                    "links",
                    "read",
                    "reason",
                    "since_micros",
                    "topic_id",
                    "topic_title"
                ],
                "{json}"
            );
            let link = serde_json::to_string(&item.links[0]).expect("link JSON");
            assert_eq!(json_keys(&link), ["anchor", "label"], "{link}");
            assert_eq!(item.links[0].label, "Open the material");
            assert_eq!(item.links[0].anchor, format!("material-{}", self.material));
            let bare = json
                .replace(&self.topic.to_string(), "TOPIC")
                .replace(&self.material.to_string(), "MATERIAL");
            assert!(!contains_uuid(&bare), "{bare}");
            for secret in [MATERIAL_TITLE, REASON, "connector-fake", "fake-docs"] {
                assert!(!bare.contains(secret), "{secret}: {bare}");
            }
            for handle in HANDLES {
                assert!(!bare.contains(handle), "{handle}: {bare}");
            }
            assert_eq!(item.category, AttentionCategoryWire::ChangesAffectingMe);
            assert_eq!(item.importance, AttentionImportanceWire::Normal);
        }
        items
    }

    /// The bytes of the whole list `who` reads.
    async fn bytes(&self, who: Uuid) -> String {
        serde_json::to_string(
            &attention(Some(who), self.topic.to_string())
                .await
                .expect("member attention"),
        )
        .expect("list JSON")
    }
}

#[tokio::test]
async fn connector_attention_reaches_only_the_members_the_copy_is_shown_to() {
    let owner = Uuid::from_u128(290);
    let r = Uuid::from_u128(291);
    let c = Uuid::from_u128(292);
    let g = Uuid::from_u128(293);
    let outsider = Uuid::from_u128(294);
    let store = Arc::new(MemoryCommitPort::default());
    for (id, handle) in [owner, r, c, g, outsider].into_iter().zip(HANDLES) {
        store.set_handle(id, handle);
    }
    let ids = FakeId::new(100, 1000);
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        OpenTopicRequest {
            command_id: Uuid::now_v7(),
            title: TOPIC_TITLE.into(),
            purpose: "Keep the sources current".into(),
        },
    )
    .await
    .expect("open topic")
    .topic_id;
    for member in [r, c, g] {
        handle_membership(
            store.as_ref(),
            store.clone(),
            &ids,
            clock.as_ref(),
            &actor(owner),
            MembershipRequest {
                command_id: Uuid::now_v7(),
                topic_id: topic,
                member_id: member,
                action: MembershipAction::Admit,
            },
        )
        .await
        .expect("admit");
    }
    let (writer, _) = make_in_memory_ledger();
    init_app_state(AppState {
        ledger_writer: Box::new(writer),
        ledger_reader: Box::new(StoreLedger(store.clone())),
        renderer: Box::new(StubContentRenderPort::new()),
        acquisition: Box::new(AcquisitionStub::with_error(
            ideapot_application::ports::acquisition::AcquisitionError::InvalidFormat(
                "unused".into(),
            ),
        )),
        id_port: Box::new(FakeId::new(500, 5000)),
        clock_port: clock.clone(),
        identity: Box::new(RequestIdentity),
        cursor: Arc::new(ideapot_adapters::cursor::ChaChaCursorToken::new([1; 32])),
        topic_commit: Some(store.clone()),
        topic_content: Some(store.clone()),
        blob_store: Some(Arc::new(MemoryBlobStore::new())),
        topic_access: Some(store.clone()),
        topic_list: Some(Arc::new(Topics(store.clone()))),
        workbench_read: Some(store.clone()),
        data_processing_read: None,
        ai_session_read: None,
        ai_model: None,
        ai_model_id: None,
        ai_question_limit: None,
        ai_context_input_budget: None,
        ai_stage_hook: None,
        durable_doorbell: Arc::new(|_| {}),
        extraction: Some(Arc::new(StubExtractionPort::new())),
        connector: None,
    });

    let w = World {
        store: store.clone(),
        ids,
        clock: clock.clone(),
        topic,
        material: Uuid::from_u128(300),
        owner,
    };
    // The topic as it reads before the registrant imports anything.
    let nothing_for_c = w.bytes(c).await;
    seed_connector_material(
        store.as_ref(),
        store.as_ref(),
        topic,
        w.material,
        owner,
        MATERIAL_TITLE,
        "Version one",
    )
    .await;
    for who in [owner, r, c, g] {
        assert!(w.items(who).await.is_empty(), "nothing is wrong yet");
    }
    assert_eq!(
        w.bytes(c).await,
        nothing_for_c,
        "an imported document changes no byte of another member's list"
    );

    // A newer version: the registrant's alone, in a list nobody else can
    // tell from one without the material.
    w.observe("Version two", 1).await;
    let items = w.items(owner).await;
    let [observed] = items.as_slice() else {
        panic!("one item: {items:?}")
    };
    assert_eq!(observed.reason, OBSERVED);
    assert!(!observed.read && observed.announce);
    for who in [r, c, g] {
        assert!(w.items(who).await.is_empty());
    }
    assert_eq!(w.bytes(c).await, nothing_for_c);

    // Reading is marking nothing; the registrant marks and reads it again.
    let before = store.event_count();
    with_request_principal(
        Some(actor(owner)),
        mark_attention_read(MarkAttentionReadWire {
            command_id: Uuid::now_v7(),
            topic_id: Some(topic),
            item_keys: vec![observed.item_key.clone()],
        }),
    )
    .await
    .expect("marked");
    assert_eq!(store.event_count(), before + 1, "one personal fact");
    assert!(w.items(owner).await[0].read);

    // Shared with two members, the loss reaches the registrant and both,
    // each in their own words, and nobody else.
    let share = w.share(&[r, g]).await;
    w.lose().await;
    let mine = w.items(owner).await;
    let [lost] = mine.as_slice() else {
        panic!("one item: {mine:?}")
    };
    assert_eq!(lost.reason, LOST_MINE);
    for who in [r, g] {
        let theirs = w.items(who).await;
        let [item] = theirs.as_slice() else {
            panic!("one item for the recipient: {theirs:?}")
        };
        assert_eq!(item.reason, LOST_SHARED);
        assert_eq!(item.item_key, lost.item_key, "one fact, one key");
    }
    assert!(w.items(c).await.is_empty());
    assert_eq!(
        w.bytes(c).await,
        nothing_for_c,
        "the others read the same bytes"
    );

    // A key of the registrant's list is nothing to a member it was not shown
    // to: refused as an unknown key, writing nothing.
    let before = store.event_count();
    let refused = with_request_principal(
        Some(actor(c)),
        mark_attention_read(MarkAttentionReadWire {
            command_id: Uuid::now_v7(),
            topic_id: Some(topic),
            item_keys: vec![lost.item_key.clone()],
        }),
    )
    .await
    .expect_err("a key outside the viewer's list")
    .to_string();
    assert!(refused == refusal(MessageCodeWire::NotFound), "{refused}");
    assert_eq!(store.event_count(), before);
    // A recipient marks its own item and reads it back.
    with_request_principal(
        Some(actor(r)),
        mark_attention_read(MarkAttentionReadWire {
            command_id: Uuid::now_v7(),
            topic_id: Some(topic),
            item_keys: vec![lost.item_key.clone()],
        }),
    )
    .await
    .expect("marked by the recipient");
    assert!(w.items(r).await[0].read);
    assert!(!w.items(g).await[0].read, "read state is personal");

    // The restoration closes the loss for everyone; the registrant's newer
    // version is the item it was, already read.
    w.restore().await;
    let back = w.items(owner).await;
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].item_key, observed.item_key);
    assert!(back[0].read);
    for who in [r, g, c] {
        assert!(w.items(who).await.is_empty());
    }

    // Lost again, then stopping the share takes the recipients' items away.
    w.lose().await;
    assert_eq!(w.items(r).await.len(), 1);
    assert_eq!(w.items(g).await.len(), 1);
    w.stop_sharing(share).await;
    for who in [r, g, c] {
        assert!(w.items(who).await.is_empty());
    }
    assert_eq!(w.items(owner).await.len(), 1);

    // Refusals are one `not found`; a removed member reads nothing.
    let not_found = refusal(MessageCodeWire::NotFound);
    for target in [topic.to_string(), Uuid::now_v7().to_string()] {
        assert_eq!(
            attention(Some(outsider), target)
                .await
                .expect_err("outsider"),
            not_found
        );
    }
    assert_eq!(
        attention(None, topic.to_string())
            .await
            .expect_err("anonymous"),
        refusal(MessageCodeWire::Unauthenticated)
    );
    handle_membership(
        store.as_ref(),
        store.clone(),
        &w.ids,
        clock.as_ref(),
        &actor(owner),
        MembershipRequest {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            member_id: g,
            action: MembershipAction::Remove,
        },
    )
    .await
    .expect("remove");
    assert_eq!(
        attention(Some(g), topic.to_string())
            .await
            .expect_err("removed"),
        not_found
    );
    assert_eq!(w.bytes(c).await, nothing_for_c);
}
