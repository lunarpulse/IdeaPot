// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request-scoped artifact and handoff attention through the server
//! functions: a draft that needs review reaches current related members only,
//! a pending delivery its exporter only, a changed delivery the related
//! members, the exporter and the confirmer, all with the same identifier-free
//! sentences and links, and every refusal is the same `not found`. Reads write
//! nothing.
//!
//! The server keeps one global application state, so the scenarios run in one
//! test over one store.
#![cfg(feature = "server")]

mod support {
    pub mod refusal;
}
use async_trait::async_trait;
use ideapot_application::{
    handle_membership, handle_open_topic,
    ports::identity::{with_request_principal, RequestIdentity},
    ports::realtime::{EventScope, ReplayBatch},
    testkit::{
        acquisition_stub::AcquisitionStub,
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        fakes::make_in_memory_ledger,
        inspection::{contains_uuid, json_keys as keys},
        render_stub::StubContentRenderPort,
    },
    AccessReadPort, ContentStorePort, LedgerReaderPort, MembershipAction, MembershipRequest,
    OpenTopicRequest, PortError, Principal, RecordedDomainEvent, TopicAccessSnapshot,
    TopicListItem, TopicListPort, WorkbenchReadPort,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    LedgerPosition, Uuid,
};
use ideapot_web::{
    agreement::{read_topic_agreement, submit_agreement},
    app_state::{init_app_state, AppState},
    artifacts::{
        generate_artifact,
        handoff::{confirm_handoff_delivery, export_handoff},
        preview_handoff, read_artifacts, read_handoff_candidates,
    },
    attention::read_attention_reflected,
    concept::{correct_meaning, create_concept, read_concepts, record_relation},
    official::officialize_decision,
    understanding::submit_understanding,
    workbench::submit_workbench,
};
use ideapot_wire::MessageCodeWire;
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire, OfficializeDecisionWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    workbench::{MaterialCitationWire, WorkbenchActionWire, WorkbenchCommandWire},
    ArtifactsWire, AttentionCategoryWire, AttentionImportanceWire, AttentionItemWire,
    AttentionListWire, AttentionScreenWire, ConceptsWire, CorrectMeaningWire, CreateConceptWire,
    GenerateArtifactWire, HandoffCandidatesWire, HandoffDeliveryRequestWire,
    HandoffExportRequestWire, HandoffItemWire, HandoffPreviewRequestWire, HandoffSelectionWire,
    MeaningEndWire, RecordRelationWire, ReflectedReadWire, RelationTypeWire,
};
use std::sync::Arc;
use support::refusal::refusal;

const TOPIC_TITLE: &str = "Attention handoff topic";
const WORDING: &str = "Run a bounded pilot";
const MATERIAL_TITLE: &str = "Pilot log";
const PREMISE: &str = "Two teams keep written decisions";
const PREMISE_CONDITION: &str = "Confirm with the decision log audit";
const INVARIANT: &str = "Keep a rollback path";
const REVISED: &str = "Keep a tested rollback path";
const TARGET: &str = "Implementation agent";
const PURPOSE: &str = "Plan the first slice";
const CORRECTED: &str = "A person or company that pays";
/// Every text of the topic (but its title, which every item names) that must
/// never reach an item.
const SECRETS: [&str; 15] = [
    "SECRET_ALIGNMENT_ANSWER",
    "SECRET_ALIGNMENT_REASON",
    "SECRET_STATEMENT_REASON",
    "Day one notes",
    "Companies pay too",
    "Which teams join the pilot?",
    WORDING,
    MATERIAL_TITLE,
    PREMISE,
    PREMISE_CONDITION,
    INVARIANT,
    REVISED,
    TARGET,
    PURPOSE,
    CORRECTED,
];
/// The UTC midnight that starts the clock's day (2023-11-14).
const TODAY: i64 = 1_699_920_000_000_000;
const HANDLES: [&str; 5] = ["junho", "jimin", "seoyeon", "dohyun", "outsider"];

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

fn yes(item: HandoffItemWire) -> HandoffSelectionWire {
    HandoffSelectionWire {
        item,
        confirmed: true,
    }
}

fn item_titled(read: &HandoffCandidatesWire, title: &str) -> HandoffItemWire {
    read.items
        .iter()
        .find(|candidate| candidate.title == title)
        .unwrap_or_else(|| panic!("no candidate {title}"))
        .item
        .clone()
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

/// The items of this entry (an S-10 draft or a handoff record link).
fn mine(list: &AttentionListWire) -> Vec<AttentionItemWire> {
    list.items
        .iter()
        .filter(|item| {
            item.links.iter().any(|link| {
                matches!(
                    link.screen,
                    AttentionScreenWire::Artifacts | AttentionScreenWire::Handoff
                )
            })
        })
        .cloned()
        .collect()
}

// The same ledger and topic list adapters the other attention boundary tests use.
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
                ideapot_application::DomainEvent::TopicOpened(opened) => Some(opened.title.clone()),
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

async fn workbench(who: Uuid, topic: Uuid, action: WorkbenchActionWire) -> Uuid {
    with_request_principal(
        Some(actor(who)),
        submit_workbench(WorkbenchCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            action,
        }),
    )
    .await
    .expect("workbench command")
    .target_id
}

fn material(title: &str, audience: &str, body: &str) -> WorkbenchActionWire {
    WorkbenchActionWire::RegisterMaterial {
        filename: "log.md".into(),
        title: title.into(),
        body: body.into(),
        audience: audience.into(),
        original_location: None,
        source_revision: None,
        authored_at_micros: None,
        attachment: None,
        interpretation: None,
        position: None,
        offline: None,
    }
}

fn conditional_claim(body: &str, evidence: Uuid) -> WorkbenchActionWire {
    WorkbenchActionWire::RecordClaim {
        body: body.into(),
        form: "Claim".into(),
        state: "Conditional assumption".into(),
        evidence: vec![MaterialCitationWire {
            material_id: evidence,
            version: 1,
        }],
        condition: Some(PREMISE_CONDITION.into()),
        scope: None,
        review_result: None,
        interprets: Vec::new(),
    }
}

async fn understanding(who: Uuid, topic: Uuid, action: UnderstandingActionWire) -> Uuid {
    with_request_principal(
        Some(actor(who)),
        submit_understanding(UnderstandingCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            action,
        }),
    )
    .await
    .expect("understanding command")
    .target_id
}

async fn agreement(who: Uuid, topic: Uuid, action: AgreementActionWire) {
    with_request_principal(
        Some(actor(who)),
        submit_agreement(AgreementCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            action,
        }),
    )
    .await
    .expect("agreement command");
}

async fn version(who: Uuid, topic: Uuid) -> u64 {
    with_request_principal(Some(actor(who)), read_topic_agreement(topic.to_string()))
        .await
        .expect("agreement view")
        .topic_version
}

async fn generate_prd(who: Uuid, topic: Uuid) {
    let read: ArtifactsWire =
        with_request_principal(Some(actor(who)), read_artifacts(topic.to_string()))
            .await
            .expect("artifact read");
    with_request_principal(
        Some(actor(who)),
        generate_artifact(GenerateArtifactWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            kind: "prd".into(),
            topic_version: read.topic_version,
            official_version: read.official_stream_version,
            generated_version: read.generated_version,
        }),
    )
    .await
    .expect("PRD generated");
}

async fn concepts(who: Uuid, topic: Uuid) -> ConceptsWire {
    with_request_principal(Some(actor(who)), read_concepts(topic.to_string()))
        .await
        .expect("concept read")
}

/// Creates a concept under `read`'s candidate snapshot with `sources`.
async fn create(
    who: Uuid,
    topic: Uuid,
    (term, text): (&str, &str),
    read: &ConceptsWire,
    sources: Vec<ideapot_wire::ConceptSourceChoiceWire>,
) {
    with_request_principal(
        Some(actor(who)),
        create_concept(CreateConceptWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            term: term.into(),
            text: text.into(),
            candidate_snapshot: read.candidate_snapshot,
            sources,
        }),
    )
    .await
    .expect("concept created");
}

async fn relate(who: Uuid, topic: Uuid, from: MeaningEndWire, to: MeaningEndWire) {
    let read = concepts(who, topic).await;
    with_request_principal(
        Some(actor(who)),
        record_relation(RecordRelationWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            from,
            to,
            relation_type: RelationTypeWire::DependsOn,
            condition: String::new(),
            candidate_snapshot: read.candidate_snapshot,
            sources: Vec::new(),
        }),
    )
    .await
    .expect("relation recorded");
}

async fn correct(who: Uuid, topic: Uuid, (concept, meaning, version): (u64, u64, u64)) {
    let read = concepts(who, topic).await;
    with_request_principal(
        Some(actor(who)),
        correct_meaning(CorrectMeaningWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            concept,
            meaning,
            version,
            text: CORRECTED.into(),
            reason: "Companies pay too".into(),
            candidate_snapshot: read.candidate_snapshot,
            sources: Vec::new(),
        }),
    )
    .await
    .expect("meaning corrected");
}

async fn record_the_shared_topic_content(w: &World) -> Uuid {
    let pilot_log = workbench(
        w.owner,
        w.topic,
        material(MATERIAL_TITLE, "Topic members", "Day one notes"),
    )
    .await;
    let premise = workbench(w.owner, w.topic, conditional_claim(PREMISE, pilot_log)).await;
    let invariant = workbench(
        w.owner,
        w.topic,
        WorkbenchActionWire::ProposeInvariant {
            statement: INVARIANT.into(),
            source: "Safety review".into(),
            applicability: "Every pilot run".into(),
        },
    )
    .await;
    let question = understanding(
        w.owner,
        w.topic,
        UnderstandingActionWire::PoseKeyQuestion {
            question: "Which teams join the pilot?".into(),
        },
    )
    .await;
    let t0 = version(w.owner, w.topic).await;
    for who in [w.owner, w.a] {
        understanding(
            who,
            w.topic,
            UnderstandingActionWire::RecordAlignment {
                topic_version: t0,
                answers: vec![KeyQuestionAnswerInputWire {
                    question_id: question,
                    answer: "SECRET_ALIGNMENT_ANSWER".into(),
                    meaning_unclear: false,
                }],
                reason: "SECRET_ALIGNMENT_REASON".into(),
                personal: None,
            },
        )
        .await;
    }
    agreement(
        w.owner,
        w.topic,
        AgreementActionWire::ProposeDecision {
            topic_version: t0,
            wording: WORDING.into(),
            conditions: String::new(),
            uncertainty: String::new(),
            premises: vec![premise],
        },
    )
    .await;
    for (who, audience) in [(w.owner, "Holder"), (w.a, "RelatedMembers")] {
        agreement(
            who,
            w.topic,
            AgreementActionWire::RecordDecisionStatement {
                topic_version: t0,
                wording_version: 1,
                position: "Agree".into(),
                reason: "SECRET_STATEMENT_REASON".into(),
                audience: audience.into(),
            },
        )
        .await;
    }
    with_request_principal(
        Some(actor(w.a)),
        officialize_decision(OfficializeDecisionWire {
            command_id: Uuid::now_v7(),
            topic_id: w.topic,
            topic_version: t0,
            wording_version: 1,
        }),
    )
    .await
    .expect("officialize");
    generate_prd(w.b, w.topic).await;
    let read = concepts(w.owner, w.topic).await;
    create(
        w.owner,
        w.topic,
        ("Account", "A billing entity"),
        &read,
        Vec::new(),
    )
    .await;
    let read = concepts(w.owner, w.topic).await;
    create(
        w.owner,
        w.topic,
        ("Customer", "A person who pays"),
        &read,
        Vec::new(),
    )
    .await;
    relate(
        w.owner,
        w.topic,
        MeaningEndWire {
            concept: 1,
            meaning: 1,
            version: 1,
        },
        MeaningEndWire {
            concept: 2,
            meaning: 2,
            version: 1,
        },
    )
    .await;
    invariant
}

struct Membership<'a> {
    store: &'a Arc<MemoryCommitPort>,
    ids: &'a FakeId,
    clock: &'a FakeClock,
    owner: Uuid,
}

impl Membership<'_> {
    async fn apply(&self, topic: Uuid, member: Uuid, action: MembershipAction) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            self.ids,
            self.clock,
            &actor(self.owner),
            MembershipRequest {
                command_id: Uuid::now_v7(),
                topic_id: topic,
                member_id: member,
                action,
            },
        )
        .await
        .expect("membership change");
    }
}

/// The topic and its people: `owner` and `a` are related members, `b` and
/// `c` members who are not related (`c` is removed at the end).
struct World {
    store: Arc<MemoryCommitPort>,
    topic: Uuid,
    owner: Uuid,
    a: Uuid,
    b: Uuid,
    c: Uuid,
}

impl World {
    fn members(&self) -> [Uuid; 4] {
        [self.owner, self.a, self.b, self.c]
    }

    /// The items of this entry every member reads, and nothing else about
    /// them: a read writes no event.
    async fn items(&self, who: Uuid) -> Vec<AttentionItemWire> {
        let before = self.store.event_count();
        let list = attention(Some(who), self.topic.to_string())
            .await
            .expect("member attention");
        assert_eq!(self.store.event_count(), before, "a read writes nothing");
        let items = mine(&list);
        for item in &items {
            let json = serde_json::to_string(item)
                .expect("item JSON")
                .replace(&self.topic.to_string(), "TOPIC");
            assert!(!contains_uuid(&json), "{json}");
            for handle in HANDLES {
                assert!(!json.contains(handle), "{handle}: {json}");
            }
            for secret in SECRETS {
                assert!(!json.contains(secret), "{secret}: {json}");
            }
            assert_eq!(item.category, AttentionCategoryWire::ChangesAffectingMe);
            assert_eq!(item.importance, AttentionImportanceWire::Normal);
        }
        items
    }
}

fn reasons(items: &[AttentionItemWire]) -> Vec<&str> {
    let mut reasons: Vec<&str> = items.iter().map(|item| item.reason.as_str()).collect();
    reasons.sort_unstable();
    reasons
}

async fn export_all(w: &World, who: Uuid, items: Vec<HandoffSelectionWire>) -> u64 {
    let previewed = with_request_principal(
        Some(actor(who)),
        preview_handoff(HandoffPreviewRequestWire {
            topic_id: w.topic,
            target: TARGET.into(),
            purpose: PURPOSE.into(),
            items: items.clone(),
            redelivers: None,
        }),
    )
    .await
    .expect("preview");
    assert!(previewed.exportable, "{:?}", previewed.excluded);
    with_request_principal(
        Some(actor(who)),
        export_handoff(HandoffExportRequestWire {
            topic_id: w.topic,
            command_id: Uuid::now_v7(),
            target: TARGET.into(),
            purpose: PURPOSE.into(),
            items,
            bundle_sha256: previewed.bundle_sha256.expect("digest"),
            redelivers: None,
        }),
    )
    .await
    .expect("export")
    .export
}

#[tokio::test]
async fn artifact_and_handoff_attention_is_member_only_identical_and_identifier_free() {
    let owner = Uuid::from_u128(190);
    let a = Uuid::from_u128(191);
    let b = Uuid::from_u128(192);
    let c = Uuid::from_u128(193);
    let outsider = Uuid::from_u128(194);
    let store = Arc::new(MemoryCommitPort::default());
    for (id, handle) in [owner, a, b, c, outsider].into_iter().zip(HANDLES) {
        store.set_handle(id, handle);
    }
    let ids = FakeId::new(100, 1000);
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let open = |title: &str| OpenTopicRequest {
        command_id: Uuid::now_v7(),
        title: title.into(),
        purpose: "Hand the pilot to an agent".into(),
    };
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        open(TOPIC_TITLE),
    )
    .await
    .expect("open topic")
    .topic_id;
    let other = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        open("Other topic"),
    )
    .await
    .expect("open other topic")
    .topic_id;
    let membership = Membership {
        store: &store,
        ids: &ids,
        clock: clock.as_ref(),
        owner,
    };
    for member in [a, b, c] {
        membership
            .apply(topic, member, MembershipAction::Admit)
            .await;
    }
    membership
        .apply(other, outsider, MembershipAction::Admit)
        .await;
    for member in [owner, a] {
        membership
            .apply(
                topic,
                member,
                MembershipAction::Relate {
                    reason: "Runs the pilot".into(),
                },
            )
            .await;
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
        topic,
        owner,
        a,
        b,
        c,
    };
    let invariant = record_the_shared_topic_content(&w).await;
    for who in w.members() {
        assert!(w.items(who).await.is_empty(), "nothing needs review yet");
    }

    // `b` exports the official record, both concepts and their relation:
    // only `b` is told that its delivery is not recorded.
    let candidates =
        with_request_principal(Some(actor(b)), read_handoff_candidates(topic.to_string()))
            .await
            .expect("candidates");
    let selection: Vec<_> = [
        "Official record v1",
        "Concept 1: Account",
        "Concept 2: Customer",
        "Relation 1: Concept 1 meaning 1 depends on Concept 2 meaning 2",
    ]
    .into_iter()
    .map(|title| yes(item_titled(&candidates, title)))
    .collect();
    assert_eq!(export_all(&w, b, selection).await, 1);
    let pending = "You exported Export 1 at Topic v";
    for who in [owner, a, c] {
        assert!(w.items(who).await.is_empty(), "only the exporter");
    }
    let items = w.items(b).await;
    let [item] = items.as_slice() else {
        panic!("one pending item: {items:?}")
    };
    assert!(item.reason.starts_with(pending), "{}", item.reason);
    assert!(item.reason.ends_with("; its delivery is not recorded."));
    assert_eq!(item.links.len(), 1);
    assert_eq!(item.links[0].label, "Record the delivery");
    assert_eq!(item.links[0].anchor, "handoff-record-1");
    assert_eq!(item.links[0].screen, AttentionScreenWire::Handoff);
    let link_json = serde_json::to_string(&item.links[0]).expect("link JSON");
    assert_eq!(keys(&link_json), ["anchor", "label", "screen"]);
    assert!(link_json.contains("\"screen\":\"handoff\""));

    // `c` states the delivery: nothing is pending any more.
    with_request_principal(
        Some(actor(c)),
        confirm_handoff_delivery(HandoffDeliveryRequestWire {
            topic_id: topic,
            command_id: Uuid::now_v7(),
            export: 1,
            delivered_on_micros: TODAY,
            acknowledged: true,
        }),
    )
    .await
    .expect("delivery");
    for who in w.members() {
        assert!(w.items(who).await.is_empty(), "delivered, unchanged");
    }

    // A correction after the delivery and a revision after the draft: the
    // delivered version changed for the related members, the exporter and
    // the confirmer, who read one identical item; only the related members
    // are told the draft needs review.
    correct(owner, topic, (1, 1, 1)).await;
    workbench(
        owner,
        topic,
        WorkbenchActionWire::ReviseInvariant {
            invariant_id: invariant,
            version: 1,
            statement: REVISED.into(),
            source: "Safety review".into(),
            applicability: "Every pilot run".into(),
            reason: "The review changed".into(),
        },
    )
    .await;
    let changed = "Export 1, delivered on 2023-11-14, no longer matches the topic: Official record v1, Concept 1 (1 meanings) changed since delivery.";
    let review = "PRD draft v1 needs review. Recorded changes since it was generated reach: Premises and evidence.";
    let shared = w.items(b).await;
    assert_eq!(reasons(&shared), [changed]);
    for who in [c] {
        assert_eq!(w.items(who).await, shared, "the confirmer reads the same");
    }
    assert_eq!(shared[0].links.len(), 1);
    assert_eq!(shared[0].links[0].label, "Open the delivery record");
    assert_eq!(shared[0].links[0].anchor, "handoff-record-1");
    for who in [owner, a] {
        let items = w.items(who).await;
        assert_eq!(reasons(&items), {
            let mut expected = vec![changed, review];
            expected.sort_unstable();
            expected
        });
        let draft = items.iter().find(|item| item.reason == review).unwrap();
        assert_eq!(draft.links[0].label, "Open the draft");
        assert_eq!(draft.links[0].anchor, "artifact-draft-1");
        assert_eq!(draft.links[0].screen, AttentionScreenWire::Artifacts);
        assert!(serde_json::to_string(&draft.links[0])
            .expect("link JSON")
            .contains("\"screen\":\"artifacts\""));
        assert_eq!(draft.links[1].label, "Review the impact");
        assert_eq!(draft.links[1].screen, AttentionScreenWire::Impact);
        let delivered = items.iter().find(|item| item.reason == changed).unwrap();
        assert_eq!(delivered, &shared[0]);
    }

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
    for invalid in ["not-an-id", "", "1"] {
        assert_eq!(
            attention(Some(a), invalid.into())
                .await
                .expect_err("invalid"),
            not_found
        );
    }
    assert_eq!(
        attention(None, topic.to_string())
            .await
            .expect_err("anonymous"),
        refusal(MessageCodeWire::Unauthenticated)
    );
    membership.apply(topic, c, MembershipAction::Remove).await;
    assert_eq!(
        attention(Some(c), topic.to_string())
            .await
            .expect_err("removed"),
        not_found
    );
    assert_eq!(w.items(b).await, shared, "the others are unchanged");
}
