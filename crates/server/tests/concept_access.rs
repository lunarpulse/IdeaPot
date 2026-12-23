// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request-scoped S-06 concepts: who may create, add and correct meanings and
//! read them, that every member reads the same shared, identifier-free
//! content, that a private source reads for its owner only, that outsiders
//! and missing topics get the same `not found`, and how the service's
//! refusals map onto server function errors.
#![cfg(feature = "server")]

mod support {
    pub mod refusal;
}
use ideapot_application::{
    handle_membership, handle_open_topic,
    ports::identity::{with_request_principal, RequestIdentity},
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        inspection::{contains_uuid, json_keys as keys},
        render_stub::StubContentRenderPort,
    },
    MembershipAction, MembershipRequest, OpenTopicRequest, Principal,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};
use ideapot_web::{
    app_state::{init_app_state, AppState},
    concept::{
        add_meaning, correct_meaning, create_concept, read_concepts, read_concepts_reflected,
    },
    workbench::submit_workbench,
};
use ideapot_wire::MessageCodeWire;
use ideapot_wire::RefusalFieldWire;
use ideapot_wire::{
    workbench::{WorkbenchActionWire, WorkbenchCommandWire},
    AddMeaningWire, ConceptResultWire, ConceptSourceChoiceWire, ConceptSourceKindWire,
    ConceptsWire, CorrectMeaningWire, CreateConceptWire,
};
use std::sync::Arc;
use support::refusal::refusal;

const PRIVATE_TITLE: &str = "SECRET_ONLY_ME_TITLE";
const CONFLICT: MessageCodeWire = MessageCodeWire::ContextChanged;
const SOURCE_UNAVAILABLE: MessageCodeWire = MessageCodeWire::SourceUnavailable;

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

fn keys_of<T: serde::Serialize>(value: &T) -> Vec<String> {
    keys(&serde_json::to_string(value).expect("DTO"))
}

fn shared(mut read: ConceptsWire) -> String {
    read.read_at_micros = 0;
    serde_json::to_string(&read).expect("concepts DTO")
}

async fn read(who: Option<Uuid>, topic: String) -> Result<ConceptsWire, String> {
    with_request_principal(who.map(actor), read_concepts(topic))
        .await
        .map_err(|error| error.to_string())
}

async fn create(
    who: Option<Uuid>,
    request: CreateConceptWire,
) -> Result<ConceptResultWire, String> {
    with_request_principal(who.map(actor), create_concept(request))
        .await
        .map_err(|error| error.to_string())
}

async fn add(who: Option<Uuid>, request: AddMeaningWire) -> Result<ConceptResultWire, String> {
    with_request_principal(who.map(actor), add_meaning(request))
        .await
        .map_err(|error| error.to_string())
}

async fn correct(
    who: Option<Uuid>,
    request: CorrectMeaningWire,
) -> Result<ConceptResultWire, String> {
    with_request_principal(who.map(actor), correct_meaning(request))
        .await
        .map_err(|error| error.to_string())
}

fn create_request(topic: Uuid, term: &str, text: &str, read: &ConceptsWire) -> CreateConceptWire {
    CreateConceptWire {
        command_id: Uuid::now_v7(),
        topic_id: topic,
        term: term.into(),
        text: text.into(),
        candidate_snapshot: read.candidate_snapshot,
        sources: Vec::new(),
    }
}

fn add_request(topic: Uuid, concept: u64, text: &str, read: &ConceptsWire) -> AddMeaningWire {
    AddMeaningWire {
        command_id: Uuid::now_v7(),
        topic_id: topic,
        concept,
        text: text.into(),
        candidate_snapshot: read.candidate_snapshot,
        sources: Vec::new(),
    }
}

fn correct_request(
    topic: Uuid,
    target: (u64, u64, u64),
    texts: (&str, &str),
    read: &ConceptsWire,
) -> CorrectMeaningWire {
    CorrectMeaningWire {
        command_id: Uuid::now_v7(),
        topic_id: topic,
        concept: target.0,
        meaning: target.1,
        version: target.2,
        text: texts.0.into(),
        reason: texts.1.into(),
        candidate_snapshot: read.candidate_snapshot,
        sources: Vec::new(),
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

fn material(title: &str, audience: &str) -> WorkbenchActionWire {
    WorkbenchActionWire::RegisterMaterial {
        filename: "log.md".into(),
        title: title.into(),
        body: "Private day one notes".into(),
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

fn candidate(read: &ConceptsWire, title: &str) -> ConceptSourceChoiceWire {
    let found = read
        .material_candidates
        .iter()
        .find(|candidate| candidate.title == title)
        .unwrap_or_else(|| panic!("no candidate {title}"));
    ConceptSourceChoiceWire {
        kind: ConceptSourceKindWire::Material,
        handle: found.handle,
        version: found.version,
    }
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

#[tokio::test]
async fn concepts_are_member_recorded_shared_identifier_free_and_hidden_from_outsiders() {
    let owner = Uuid::from_u128(90);
    let writer = Uuid::from_u128(91);
    let observer = Uuid::from_u128(92);
    let outsider = Uuid::from_u128(93);
    let store = Arc::new(MemoryCommitPort::default());
    for (id, handle) in [
        (owner, "junho"),
        (writer, "jimin"),
        (observer, "observer"),
        (outsider, "outsider"),
    ] {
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
            title: "Concept topic".into(),
            purpose: "Agree the words".into(),
        },
    )
    .await
    .expect("open topic")
    .topic_id;
    let membership = Membership {
        store: &store,
        ids: &ids,
        clock: clock.as_ref(),
        owner,
    };
    for member in [writer, observer] {
        membership
            .apply(topic, member, MembershipAction::Admit)
            .await;
    }
    let (ledger_writer, ledger_reader) = make_in_memory_ledger();
    init_app_state(AppState {
        ledger_writer: Box::new(ledger_writer),
        ledger_reader: Box::new(ledger_reader),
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
        blob_store: Some(Arc::new(
            ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
        )),
        topic_access: Some(store.clone()),
        topic_list: None,
        workbench_read: Some(store.clone()),
        data_processing_read: None,
        ai_session_read: None,
        ai_model: None,
        ai_model_id: None,
        ai_question_limit: None,
        ai_context_input_budget: None,
        ai_stage_hook: None,
        durable_doorbell: Arc::new(|_| {}),
        extraction: Some(Arc::new(
            ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
        )),
        connector: None,
    });
    let not_found = refusal(MessageCodeWire::NotFound);

    // A non-member, a missing topic, no principal and a malformed id are all
    // the same `not found`, for the read and for every command, and refusing
    // changes nothing.
    let before = store.event_count();
    let start = read(Some(owner), topic.to_string()).await.unwrap();
    assert!(start.concepts.is_empty());
    assert_eq!(read(None, topic.to_string()).await, Err(not_found.clone()));
    assert_eq!(
        with_request_principal(None, read_concepts_reflected(topic.to_string(), None))
            .await
            .map_err(|error| error.to_string()),
        Err(not_found.clone())
    );
    for target in [topic, Uuid::now_v7()] {
        assert_eq!(
            read(Some(outsider), target.to_string()).await,
            Err(not_found.clone())
        );
        let mut forged = create_request(topic, "Account", "A billing entity", &start);
        forged.topic_id = target;
        assert_eq!(create(Some(outsider), forged).await, Err(not_found.clone()));
        let mut forged = add_request(topic, 1, "x", &start);
        forged.topic_id = target;
        assert_eq!(add(Some(outsider), forged).await, Err(not_found.clone()));
        let mut forged = correct_request(topic, (1, 1, 1), ("x", "y"), &start);
        forged.topic_id = target;
        assert_eq!(
            correct(Some(outsider), forged).await,
            Err(not_found.clone())
        );
    }
    let probe = create_request(topic, "Account", "A billing entity", &start);
    assert_eq!(create(None, probe.clone()).await, Err(not_found.clone()));
    for invalid in ["not-an-id", ""] {
        assert_eq!(
            read(Some(owner), invalid.into()).await,
            Err(not_found.clone())
        );
        assert_eq!(
            with_request_principal(
                Some(actor(owner)),
                read_concepts_reflected(invalid.into(), None),
            )
            .await
            .map_err(|error| error.to_string()),
            Err(not_found.clone())
        );
    }
    assert_eq!(store.event_count(), before, "all refusals are read-only");

    // Members record: the owner creates, another member adds an independent
    // meaning and a third corrects it; each result is numbers and a cursor.
    let created = create(Some(owner), probe.clone()).await.unwrap();
    assert_eq!(
        (created.concept, created.meaning, created.version),
        (1, 1, 1)
    );
    assert!(!created.cursor.is_empty());
    let second = read(Some(writer), topic.to_string()).await.unwrap();
    let added = add(
        Some(writer),
        add_request(topic, 1, "A login identity", &second),
    )
    .await
    .unwrap();
    assert_eq!((added.concept, added.meaning, added.version), (1, 2, 1));
    let third = read(Some(observer), topic.to_string()).await.unwrap();
    let corrected = correct(
        Some(observer),
        correct_request(
            topic,
            (1, 1, 1),
            ("A paying organisation", "Billing is per customer"),
            &third,
        ),
    )
    .await
    .unwrap();
    assert_eq!(
        (corrected.concept, corrected.meaning, corrected.version),
        (1, 1, 2)
    );
    assert_eq!(
        keys_of(&corrected),
        ["concept", "cursor", "meaning", "version"]
    );

    // The retry of any of them is the original receipt, the same key with
    // another input a Conflict, and nothing is written twice.
    let events = store.event_count();
    assert_eq!(
        create(Some(owner), probe.clone()).await.unwrap().meaning,
        created.meaning
    );
    let mut changed = probe.clone();
    changed.text = "Something else".into();
    assert_eq!(create(Some(owner), changed).await, Err(refusal(CONFLICT)));
    assert_eq!(store.event_count(), events);

    // Every member reads the same identifier-free shared content.
    let final_read = read(Some(owner), topic.to_string()).await.unwrap();
    let wire = shared(final_read.clone());
    for who in [writer, observer] {
        assert_eq!(
            shared(read(Some(who), topic.to_string()).await.unwrap()),
            wire
        );
    }
    assert!(!contains_uuid(&wire));
    assert_eq!(
        keys_of(&final_read),
        [
            "candidate_snapshot",
            "concepts",
            "link_snapshot",
            "links",
            "material_candidates",
            "read_at_micros",
            "relations",
            "schema_version",
            "statement_candidates",
            "target_candidates",
            "target_snapshot",
            "topic_version"
        ]
    );
    let concept = &final_read.concepts[0];
    assert_eq!(
        keys_of(concept),
        ["concept", "meanings", "recorded_by", "term"]
    );
    assert_eq!(concept.recorded_by, "junho");
    let meaning = &concept.meanings[0];
    assert_eq!(keys_of(meaning), ["current", "meaning", "previous"]);
    // A corrected version also carries what the correction reached.
    assert_eq!(
        keys_of(&meaning.current),
        [
            "correction_impact",
            "reason",
            "recorded_by",
            "sources",
            "text",
            "version"
        ]
    );
    assert_eq!(
        keys_of(&meaning.previous[0]),
        ["reason", "recorded_by", "sources", "text", "version"]
    );
    assert_eq!(meaning.current.recorded_by, "observer");
    assert_eq!(meaning.previous[0].recorded_by, "junho");
    assert_eq!(meaning.previous[0].reason, None);

    // The service's refusals reach the browser in their fixed sentences, and
    // a stale version in the one Conflict wording.
    let stale = correct(
        Some(owner),
        correct_request(topic, (1, 1, 1), ("Late", "Why"), &final_read),
    )
    .await;
    assert_eq!(stale, Err(refusal(CONFLICT)));
    assert_eq!(
        create(
            Some(owner),
            create_request(topic, "Account\u{7}", "x", &final_read)
        )
        .await,
        Err(refusal(MessageCodeWire::ControlCharacters {
            field: RefusalFieldWire::Term
        }))
    );
    assert_eq!(
        add(Some(owner), add_request(topic, 7, "x", &final_read)).await,
        Err(refusal(MessageCodeWire::ConceptNotInTopic))
    );
    let mut forged_source = add_request(topic, 1, "x", &final_read);
    forged_source.sources = vec![ConceptSourceChoiceWire {
        kind: ConceptSourceKindWire::Material,
        handle: 99,
        version: 1,
    }];
    assert_eq!(
        add(Some(owner), forged_source).await,
        Err(refusal(SOURCE_UNAVAILABLE))
    );

    // A private source: the owner cites their own Only-me material and
    // reads it; everybody else reads exactly what they would without it.
    workbench(owner, topic, material(PRIVATE_TITLE, "Only me")).await;
    let owner_read = read(Some(owner), topic.to_string()).await.unwrap();
    assert!(owner_read
        .material_candidates
        .iter()
        .any(|candidate| candidate.title == PRIVATE_TITLE));
    let other_read = read(Some(writer), topic.to_string()).await.unwrap();
    assert!(other_read.material_candidates.is_empty());
    let mut cited = create_request(topic, "Order", "A purchase", &owner_read);
    cited.sources = vec![candidate(&owner_read, PRIVATE_TITLE)];
    create(Some(owner), cited).await.unwrap();
    let after_owner = read(Some(owner), topic.to_string()).await.unwrap();
    let source = &after_owner.concepts[1].meanings[0].current.sources[0];
    assert_eq!(source.title.as_deref(), Some(PRIVATE_TITLE));
    assert!(!contains_uuid(&shared(after_owner.clone())));
    for who in [writer, observer] {
        let theirs = read(Some(who), topic.to_string()).await.unwrap();
        let text = shared(theirs.clone());
        assert!(!text.contains(PRIVATE_TITLE), "{text}");
        assert!(!text.contains("Private day one notes"));
        assert!(theirs.concepts[1].meanings[0].current.sources.is_empty());
        assert!(theirs.material_candidates.is_empty());
        assert_eq!(theirs.concepts[1].meanings[0].current.text, "A purchase");
        assert!(!contains_uuid(&text));
    }

    // A removed member reads and retries `not found`, and a retry writes
    // nothing.
    membership
        .apply(topic, writer, MembershipAction::Remove)
        .await;
    let events = store.event_count();
    assert_eq!(
        read(Some(writer), topic.to_string()).await,
        Err(not_found.clone())
    );
    assert_eq!(
        add(
            Some(writer),
            add_request(topic, 1, "A login identity", &second)
        )
        .await,
        Err(not_found.clone())
    );
    assert_eq!(store.event_count(), events);
    let remaining = read(Some(owner), topic.to_string()).await.unwrap();
    assert_eq!(
        remaining.concepts[0].meanings[1].current.recorded_by,
        "a former member"
    );
}
