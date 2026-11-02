// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Server-function boundary for the AI wording clarification: authenticated,
//! owner-only and existence-hiding, refused without a debit for a non-related
//! owner, identifier-free in the owner's session DTO, and never in another
//! member's S-03 or S-08 read, the S-04 sharing preview or answer reuse.
#![cfg(feature = "server")]
use async_trait::async_trait;
use dioxus::prelude::ServerFnError;
use ideapot_application::{
    ports::identity::{with_request_principal, RequestIdentity},
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        render_stub::StubContentRenderPort,
    },
    *,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind, EventHeader},
    Uuid,
};
use ideapot_web::{
    agreement::{read_topic_agreement_reflected, submit_agreement},
    app_state::{init_app_state, AppState},
    routes::{ask_topic_ai, load_topic_ai_reflected, open_topic_ai_session, read_reuse_candidate},
    sharing::preview_sharing,
    wording_clarification::suggest_wording_clarification,
    workbench::submit_workbench,
};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire, TopicAgreementWire},
    workbench::{WorkbenchActionWire, WorkbenchCommandWire},
    AiSessionWire, ClarifiedFieldWire, MeaningChangePointWire, ReflectedReadWire,
    ShareSelectionWire, SharingPreviewRequestWire, WordingClarificationRequestWire,
};
use serde::de::IgnoredAny;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
};

const TITLE: &str = "Clarification topic title";
const PURPOSE: &str = "Clarification topic purpose";
const WORDING: &str = "Adopt a written-decision pilot";
const CONDITIONS: &str = "Only reversible operations";
const UNCERTAINTY: &str = "Pilot duration under review";
const PREMISE: &str = "Most decisions are written down";
const PREMISE_CONDITION: &str = "Confirm with the audit";
const NOT_RELATED: &str = "Only related members can request an AI wording suggestion.";
const NO_WORDING: &str = "There is no decision wording to clarify.";
const CLARIFIED_WORDING: &str = "Clarified wording sentinel";
const CLARIFIED_CONDITIONS: &str = "Clarified conditions sentinel";
const CLARIFIED_UNCERTAINTY: &str = "Clarified uncertainty sentinel";
const CHANGE_POINT: &str = "Change point sentinel";
const CONDITION_POINT: &str = "Condition change point sentinel";
const CLARIFICATION_EVIDENCE: &str = "Clarification evidence sentinel";
/// Every string only the owner's suggestion carries.
const SUGGESTION_STRINGS: [&str; 6] = [
    CLARIFIED_WORDING,
    CLARIFIED_CONDITIONS,
    CLARIFIED_UNCERTAINTY,
    CHANGE_POINT,
    CONDITION_POINT,
    CLARIFICATION_EVIDENCE,
];

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

fn message(text: &str) -> String {
    ServerFnError::new(text).to_string()
}

/// Every hyphenated UUID in `text`, whatever its version.
fn uuids(text: &str) -> BTreeSet<String> {
    text.as_bytes()
        .windows(36)
        .filter(|window| {
            window.iter().enumerate().all(|(index, byte)| {
                if matches!(index, 8 | 13 | 18 | 23) {
                    *byte == b'-'
                } else {
                    byte.is_ascii_hexdigit()
                }
            })
        })
        .map(|window| String::from_utf8_lossy(window).into_owned())
        .collect()
}

/// The sorted top-level keys of one serialized JSON object.
fn keys(json: &str) -> Vec<String> {
    serde_json::from_str::<BTreeMap<String, IgnoredAny>>(json)
        .expect("JSON object")
        .into_keys()
        .collect()
}

fn ready<T>(read: ReflectedReadWire<T>) -> T {
    match read {
        ReflectedReadWire::Ready { value, .. } => value,
        ReflectedReadWire::Pending => panic!("a read without a minimum is ready"),
    }
}

/// Answers questions with a fixed sentinel and a wording clarification with a
/// fixed suggestion; it records every request so the test can count calls and
/// read the clarification prompt.
#[derive(Default)]
struct ClarifyModel {
    requests: Mutex<Vec<ModelRequest>>,
}

impl ClarifyModel {
    fn requests(&self) -> Vec<ModelRequest> {
        self.requests.lock().expect("model log").clone()
    }
}

#[async_trait]
impl ModelPort for ClarifyModel {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        let clarify = request.purpose == WORDING_CLARIFICATION_PURPOSE;
        self.requests.lock().expect("model log").push(request);
        Ok(ModelAnswer {
            evidence: vec![if clarify {
                CLARIFICATION_EVIDENCE.into()
            } else {
                "Private answer sentinel".into()
            }],
            hypotheses: Vec::new(),
            unknowns: Vec::new(),
            inaccessible_evidence_count: 0,
            follow_up: None,
            partial_perspective: Default::default(),
            stale: Vec::new(),
            coverage: Vec::new(),
            key_questions: Vec::new(),
            clarification: clarify.then(|| WordingClarificationProposal {
                wording: CLARIFIED_WORDING.into(),
                conditions: CLARIFIED_CONDITIONS.into(),
                uncertainty: CLARIFIED_UNCERTAINTY.into(),
                change_points: vec![
                    MeaningChangePoint {
                        field: ClarifiedField::Wording,
                        point: CHANGE_POINT.into(),
                    },
                    MeaningChangePoint {
                        field: ClarifiedField::Conditions,
                        point: CONDITION_POINT.into(),
                    },
                ],
            }),
        })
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

/// The viewer's S-08 read.
async fn decision_view(who: Uuid, topic: Uuid) -> TopicAgreementWire {
    with_request_principal(
        Some(actor(who)),
        read_topic_agreement_reflected(topic.to_string(), None),
    )
    .await
    .map(ready)
    .expect("agreement view")
}

/// The viewer's S-08 read as JSON, with its read time normalized.
async fn decision_json(who: Uuid, topic: Uuid) -> String {
    let mut read = decision_view(who, topic).await;
    read.read_at_micros = 0;
    serde_json::to_string(&read).expect("agreement DTO")
}

type AiPanel = (String, String, String, Option<AiSessionWire>);

/// The viewer's S-03 read.
async fn panel(who: Uuid, topic: Uuid) -> AiPanel {
    with_request_principal(
        Some(actor(who)),
        load_topic_ai_reflected(topic.to_string(), None),
    )
    .await
    .map(ready)
    .expect("AI panel")
}

async fn suggest(
    who: Option<Uuid>,
    request: WordingClarificationRequestWire,
) -> Result<AiSessionWire, ServerFnError> {
    with_request_principal(who.map(actor), suggest_wording_clarification(request)).await
}

fn request(
    session_id: &str,
    topic_version: u64,
    wording_version: u64,
) -> WordingClarificationRequestWire {
    WordingClarificationRequestWire {
        session_id: session_id.to_owned(),
        command_id: Uuid::now_v7().to_string(),
        topic_version,
        wording_version,
    }
}

/// Relates `member` with a fixture batch, as the S-08 access tests do.
async fn relate(store: &MemoryCommitPort, owner: Uuid, topic: Uuid, member: Uuid) {
    let version = store
        .workbench_snapshot(topic)
        .await
        .expect("snapshot")
        .expect("topic")
        .access
        .facts
        .version;
    let reference = ContentRef {
        content_id: Uuid::now_v7(),
        version: 1,
    };
    let event = DomainEvent::TopicMemberRelated(TopicMemberRelated {
        schema_version: 1,
        topic_id: topic,
        member_id: member,
        reason: reference.clone(),
    });
    store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: topic,
                version,
            }],
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: Uuid::from_u128(9000 + u128::from(version)),
                    causation_id: Uuid::from_u128(0xdead),
                    correlation_id: Uuid::from_u128(0xdead),
                    actor: actor(owner).actor,
                    recorded_at: 1_700_000_000_000,
                    stream_id: topic,
                    payload: canonicalize(&event),
                },
                event,
            }],
            content_writes: vec![ContentWrite {
                reference,
                body: "Decision participant".into(),
            }],
            attachment_writes: vec![],
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: owner,
                    command_type: "FixtureRelation".into(),
                    scope_marker: topic.to_string(),
                    key: Uuid::now_v7(),
                },
                request_digest: [0; 32],
                result_bytes: vec![],
            },
        })
        .await
        .expect("relate fixture member");
}

#[tokio::test]
async fn wording_clarification_is_owner_only_and_stays_in_the_owners_session() {
    // The owner and the observer are related; the consultant is a non-related
    // member and the outsider belongs to nothing.
    let owner = Uuid::from_u128(1);
    let observer = Uuid::from_u128(2);
    let consultant = Uuid::from_u128(3);
    let outsider = Uuid::from_u128(9);
    let store = Arc::new(MemoryCommitPort::default());
    for (id, handle) in [
        (owner, "junho"),
        (observer, "jimin"),
        (consultant, "minseo"),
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
            title: TITLE.into(),
            purpose: PURPOSE.into(),
        },
    )
    .await
    .expect("topic")
    .topic_id;
    for member_id in [observer, consultant] {
        handle_membership(
            store.as_ref(),
            store.clone(),
            &ids,
            clock.as_ref(),
            &actor(owner),
            MembershipRequest {
                command_id: Uuid::now_v7(),
                topic_id: topic,
                member_id,
                action: MembershipAction::Admit,
            },
        )
        .await
        .expect("membership");
    }
    approve_data_processing(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        ApproveDataProcessing {
            provider: "openai".into(),
            model_id: "test-model".into(),
            purpose: "demo".into(),
            store_responses: false,
            hosted_tools: Vec::new(),
            approved_topic_ids: vec![topic],
            approver_id: owner,
        },
        Uuid::now_v7(),
    )
    .await
    .expect("approval");
    let model = Arc::new(ClarifyModel::default());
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
        blob_store: Some(Arc::new(
            ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
        )),
        topic_access: Some(store.clone()),
        topic_list: None,
        workbench_read: Some(store.clone()),
        ai_session_read: Some(store.clone()),
        ai_model: Some(model.clone()),
        ai_model_id: Some("test-model".into()),
        ai_question_limit: Some(5),
        ai_context_input_budget: Some(1500),
        durable_doorbell: Arc::new(|_| {}),
        extraction: Some(Arc::new(
            ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
        )),
    });
    relate(store.as_ref(), owner, topic, owner).await;
    relate(store.as_ref(), owner, topic, observer).await;

    // A material every member can read, a premise claim and a decision on
    // wording v1 that both related members state on with private reasons.
    let material = workbench(
        observer,
        topic,
        WorkbenchActionWire::RegisterMaterial {
            filename: "note.md".into(),
            title: "Observer material title".into(),
            body: "Observer material body".into(),
            audience: "Topic members".into(),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            attachment: None,
            interpretation: None,
            position: None,
            offline: None,
        },
    )
    .await;
    let premise = workbench(
        owner,
        topic,
        WorkbenchActionWire::RecordClaim {
            body: PREMISE.into(),
            form: "Claim".into(),
            state: "Conditional assumption".into(),
            evidence: Vec::new(),
            condition: Some(PREMISE_CONDITION.into()),
            scope: None,
            review_result: None,
        },
    )
    .await;
    let version = decision_view(owner, topic).await.topic_version;
    agreement(
        owner,
        topic,
        AgreementActionWire::ProposeDecision {
            topic_version: version,
            wording: WORDING.into(),
            conditions: CONDITIONS.into(),
            uncertainty: UNCERTAINTY.into(),
            premises: vec![premise],
        },
    )
    .await;
    for (who, reason, audience) in [
        (owner, "SECRET_OWNER_REASON", "Holder"),
        (observer, "SECRET_OBSERVER_REASON", "RelatedMembers"),
    ] {
        agreement(
            who,
            topic,
            AgreementActionWire::RecordDecisionStatement {
                topic_version: version,
                wording_version: 1,
                position: "Hold".into(),
                reason: reason.into(),
                audience: audience.into(),
            },
        )
        .await;
    }
    let stated = decision_view(owner, topic).await;
    assert!(stated.viewer_related);
    let topic_version = stated.topic_version;
    let wording_version = stated.decision.as_ref().expect("decision").wording_version;
    assert_eq!(wording_version, 1);

    // Every member opens their own private session; the owner asks once.
    let open = |who: Uuid| {
        with_request_principal(Some(actor(who)), open_topic_ai_session(topic.to_string()))
    };
    let session = open(owner).await.expect("owner session");
    let session_id = Uuid::parse_str(&session.session_id).expect("session id");
    let observer_session = open(observer).await.expect("observer session");
    let consultant_session = open(consultant).await.expect("consultant session");
    assert_ne!(observer_session.session_id, session.session_id);
    assert_ne!(consultant_session.session_id, session.session_id);
    let asked = with_request_principal(
        Some(actor(owner)),
        ask_topic_ai(ideapot_wire::AskTopicAiRequestWire {
            session_id: session.session_id.clone(),
            command_id: Uuid::now_v7().to_string(),
            question: "Private question sentinel".into(),
            objection_id: None,
            facilitation_mode: None,
        }),
    )
    .await
    .expect("owner question");
    assert_eq!(asked.turns.len(), 1);
    assert!(asked.wording_clarifications.is_empty());

    // What every viewer reads before any request.
    let mut decisions_before = Vec::new();
    for who in [owner, observer, consultant] {
        decisions_before.push(decision_json(who, topic).await);
    }
    let observer_panel_before = panel(observer, topic).await;
    let consultant_panel_before = panel(consultant, topic).await;
    let events = store.event_count();
    let calls = model.requests().len();

    // Anonymous callers are refused before anything else.
    let anonymous = suggest(
        None,
        request(&session.session_id, topic_version, wording_version),
    )
    .await
    .expect_err("anonymous suggestion")
    .to_string();
    assert!(anonymous.contains("unauthenticated"), "{anonymous}");
    // Another member (related or not), a non-member and an unknown session id
    // are indistinguishable from a random session id: the same "not found".
    let unknown = suggest(
        Some(owner),
        request(&Uuid::now_v7().to_string(), topic_version, wording_version),
    )
    .await
    .expect_err("unknown session")
    .to_string();
    assert_eq!(unknown, message("not found"));
    for who in [observer, consultant, outsider] {
        let denied = suggest(
            Some(who),
            request(&session.session_id, topic_version, wording_version),
        )
        .await
        .expect_err("non-owner suggestion")
        .to_string();
        assert_eq!(denied, unknown, "{who}");
    }
    // The non-related owner of a session is refused on their own session.
    let not_related = suggest(
        Some(consultant),
        request(
            &consultant_session.session_id,
            topic_version,
            wording_version,
        ),
    )
    .await
    .expect_err("non-related suggestion")
    .to_string();
    assert_eq!(not_related, message(NOT_RELATED));
    // No wording version and a version the owner did not see are refused.
    let no_wording = suggest(Some(owner), request(&session.session_id, topic_version, 0))
        .await
        .expect_err("no wording version")
        .to_string();
    assert_eq!(no_wording, message(NO_WORDING));
    for (seen_topic, seen_wording) in [
        (topic_version + 1, wording_version),
        (topic_version, wording_version + 1),
    ] {
        let stale = suggest(
            Some(owner),
            request(&session.session_id, seen_topic, seen_wording),
        )
        .await
        .expect_err("unseen version")
        .to_string();
        assert_eq!(stale, message("request conflicts with current state"));
    }
    assert_eq!(
        store.event_count(),
        events,
        "refused requests write nothing"
    );
    assert_eq!(
        model.requests().len(),
        calls,
        "refused requests call no model"
    );
    assert_eq!(
        panel(consultant, topic).await,
        consultant_panel_before,
        "the non-related owner keeps every question"
    );

    // The owner's request: one model call and one atomic batch of three events.
    let owner_request = request(&session.session_id, topic_version, wording_version);
    let suggested = suggest(Some(owner), owner_request.clone())
        .await
        .expect("owner suggestion");
    assert_eq!(store.event_count(), events + 3, "answer, evidence, debit");
    let requests = model.requests();
    assert_eq!(requests.len(), calls + 1);
    assert_eq!(requests[calls].purpose, WORDING_CLARIFICATION_PURPOSE);
    let prompt = &requests[calls].prompt;
    assert!(
        prompt.starts_with(&format!(
            "{WORDING_CLARIFICATION_PROMPT_PREFIX}1 premise(s), field bytes {} {} {}\n",
            WORDING.len(),
            CONDITIONS.len(),
            UNCERTAINTY.len()
        )),
        "{prompt}"
    );
    for expected in [WORDING, CONDITIONS, UNCERTAINTY, PREMISE, PREMISE_CONDITION] {
        assert!(prompt.contains(expected), "{expected}: {prompt}");
    }
    for forbidden in [
        TITLE.to_owned(),
        PURPOSE.into(),
        "SECRET_OWNER_REASON".into(),
        "SECRET_OBSERVER_REASON".into(),
        "Observer material title".into(),
        "Observer material body".into(),
        "Private question sentinel".into(),
        "Private answer sentinel".into(),
        "junho".into(),
        "jimin".into(),
        "minseo".into(),
        owner.to_string(),
        observer.to_string(),
        consultant.to_string(),
        topic.to_string(),
        premise.to_string(),
        material.to_string(),
        session.session_id.clone(),
    ] {
        assert!(!prompt.contains(&forbidden), "{forbidden}: {prompt}");
    }

    // The session keeps its Q&A list; the suggestion is a separate private list.
    assert_eq!(suggested.turns, asked.turns);
    assert_eq!(suggested.remaining, asked.remaining - 1);
    assert!(suggested.breadth_depth_checks.is_empty());
    assert_eq!(suggested.wording_clarifications.len(), 1);
    let clarification = &suggested.wording_clarifications[0];
    let clarification_json = serde_json::to_string(clarification).expect("clarification json");
    assert_eq!(
        keys(&clarification_json),
        [
            "change_points",
            "conditions",
            "number",
            "premises_omitted",
            "premises_used",
            "topic_version",
            "uncertainty",
            "unchanged",
            "wording",
            "wording_version",
        ]
    );
    assert_eq!(clarification.number, 1);
    assert_eq!(clarification.topic_version, topic_version);
    assert_eq!(clarification.wording_version, wording_version);
    assert!(!clarification.unchanged);
    assert_eq!(clarification.wording, CLARIFIED_WORDING);
    assert_eq!(
        clarification.conditions.as_deref(),
        Some(CLARIFIED_CONDITIONS)
    );
    assert_eq!(
        clarification.uncertainty.as_deref(),
        Some(CLARIFIED_UNCERTAINTY)
    );
    assert_eq!(
        clarification.change_points,
        vec![
            MeaningChangePointWire {
                field: ClarifiedFieldWire::Wording,
                point: CHANGE_POINT.into(),
            },
            MeaningChangePointWire {
                field: ClarifiedFieldWire::Conditions,
                point: CONDITION_POINT.into(),
            },
        ]
    );
    assert_eq!(
        (clarification.premises_used, clarification.premises_omitted),
        (1, 0)
    );
    assert!(clarification.stale.is_empty());
    // The suggestion names no identifier at all; the whole response names only
    // the owner's own session envelope: session, topic and the unchanged Q&A
    // turns the owner already had before the request.
    assert!(
        uuids(&clarification_json).is_empty(),
        "{clarification_json}"
    );
    let session_json = serde_json::to_string(&suggested).expect("session json");
    let turns_json = serde_json::to_string(&asked.turns).expect("turns json");
    let envelope: BTreeSet<String> = [session.session_id.clone(), topic.to_string()]
        .into_iter()
        .chain(uuids(&turns_json))
        .collect();
    assert_eq!(uuids(&session_json), envelope, "{session_json}");
    // The stored answer's evidence is kept, never shown.
    assert!(!session_json.contains(CLARIFICATION_EVIDENCE));

    // The batch records its evidence use under the clarification purpose.
    let mut output = None;
    for recorded in store.events() {
        if let DomainEvent::AiSession(AiSessionEvent::EvidenceUsed {
            output_id,
            purpose,
            assembly_version,
            recipient_id,
            used_event_ids,
            ..
        }) = &recorded.event
        {
            if purpose == WORDING_CLARIFICATION_PURPOSE {
                assert_eq!(assembly_version, "wording-clarification-v1");
                assert_eq!(*recipient_id, owner);
                assert!(!used_event_ids.is_empty(), "the suggestion has lineage");
                assert!(output.replace(output_id.content_id).is_none());
            }
        }
    }
    let output_id = output.expect("the suggestion records its evidence use");

    // A retry of the same command returns the first result: no model call, no debit.
    let replayed = suggest(Some(owner), owner_request)
        .await
        .expect("replayed suggestion");
    assert_eq!(replayed, suggested);
    assert_eq!(store.event_count(), events + 3);
    assert_eq!(model.requests().len(), calls + 1);

    // The owner's S-03 read carries the suggestion; the other members' S-03
    // reads are exactly what they were, without any trace of it.
    let owner_panel = panel(owner, topic).await;
    let owner_session = owner_panel.3.as_ref().expect("owner session in panel");
    assert_eq!(owner_session.turns, asked.turns);
    assert_eq!(
        owner_session.wording_clarifications,
        suggested.wording_clarifications
    );
    for (who, before) in [
        (observer, &observer_panel_before),
        (consultant, &consultant_panel_before),
    ] {
        let after = panel(who, topic).await;
        assert_eq!(&after, before, "{who}");
        let own = after.3.as_ref().expect("own session in panel");
        assert!(own.wording_clarifications.is_empty(), "{who}");
        let json = serde_json::to_string(&after).expect("panel json");
        for secret in SUGGESTION_STRINGS
            .iter()
            .copied()
            .chain(["wording_clarifications", session.session_id.as_str()])
        {
            assert!(!json.contains(secret), "{who} {secret}: {json}");
        }
    }
    // No S-08 read changes, the owner's included, except its read time.
    for (who, before) in [owner, observer, consultant]
        .into_iter()
        .zip(&decisions_before)
    {
        let after = decision_json(who, topic).await;
        assert_eq!(&after, before, "{who}");
        for secret in SUGGESTION_STRINGS {
            assert!(!after.contains(secret), "{who} {secret}");
        }
    }

    // S-04: the suggestion is not a selectable Q&A, for its owner or anyone
    // else, while the real turn of the same session previews normally.
    let preview = |who: Uuid, turn_id: Uuid| {
        with_request_principal(
            Some(actor(who)),
            preview_sharing(SharingPreviewRequestWire {
                topic_id: topic,
                items: vec![ShareSelectionWire::Turn {
                    session_id,
                    turn_id,
                }],
                recipients: vec![observer],
            }),
        )
    };
    let turn_id = Uuid::parse_str(&suggested.turns[0].turn_id).expect("turn id");
    let turn_preview = preview(owner, turn_id).await.expect("real turn preview");
    assert_eq!(turn_preview.content.len(), 1);
    assert_eq!(turn_preview.content[0].title, "Q&A 1");
    let turn_preview_json = serde_json::to_string(&turn_preview).expect("preview json");
    for secret in SUGGESTION_STRINGS {
        assert!(!turn_preview_json.contains(secret), "{secret}");
    }
    let refused = preview(owner, output_id)
        .await
        .expect_err("a suggestion is not a shareable turn")
        .to_string();
    assert!(refused.contains("not found"), "{refused}");
    let foreign = preview(observer, output_id)
        .await
        .expect_err("another member cannot select the owner's suggestion")
        .to_string();
    assert_eq!(foreign, refused);

    // 4.3 reuse: the owner's own turn is offered, the suggestion is not.
    let reuse = |turn_id: Uuid| {
        let (topic, session) = (topic.to_string(), session.session_id.clone());
        async move {
            with_request_principal(
                Some(actor(owner)),
                read_reuse_candidate(topic, session, turn_id.to_string()),
            )
            .await
            .expect("reuse read")
        }
    };
    assert_eq!(
        reuse(turn_id).await.map(|candidate| candidate.turn_id),
        Some(suggested.turns[0].turn_id.clone())
    );
    assert_eq!(reuse(output_id).await, None);
    assert_eq!(
        store.event_count(),
        events + 3,
        "reads, previews and reuse write nothing"
    );
}
