// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Server-function boundary for the breadth and depth check: owner-only,
//! authenticated, existence-hiding, and private to the owner's S-03 — never in
//! another member's panel, the S-04 sharing preview or answer reuse.
#![cfg(feature = "server")]
mod support {
    pub mod job;
    pub mod refusal;
}
use async_trait::async_trait;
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
    hashchain::{Actor, ActorKind},
    Uuid,
};
use ideapot_web::{
    app_state::{init_app_state, AppState},
    routes::{
        ask_topic_ai, check_topic_breadth_depth, load_topic_ai_reflected, open_topic_ai_session,
        read_reuse_candidate,
    },
    sharing::preview_sharing,
    workbench::submit_workbench,
};
use ideapot_wire::MessageCodeWire;
use ideapot_wire::{
    AiAnswerWire, AiSessionWire, AreaImportanceWire, BreadthDepthCheckRequestWire,
    CheckAreaRequestWire, CheckAreaWire, CoverageLevelWire, JobFailureWire,
    MissingMemberPerspectiveWire, RecordsUsedWire, ReflectedReadWire, ShareSelectionWire,
    SharingPreviewRequestWire, WorkbenchActionWire, WorkbenchCommandWire,
};
use std::sync::{Arc, Mutex};
use support::refusal::refusal;

/// The whole response of `who` (`None`: anonymous) asking for `request`.
async fn check(who: Option<Uuid>, request: BreadthDepthCheckRequestWire) -> Vec<u8> {
    support::job::body(
        with_request_principal(who.map(actor), check_topic_breadth_depth(request))
            .await
            .expect("a stream, refusals included"),
    )
    .await
}

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

/// Answers questions with a fixed sentinel and a breadth and depth check with
/// coverage for two requested areas plus one AI-designated area; it records
/// every request so the test can count calls and read the check prompt.
#[derive(Default)]
struct CheckModel {
    requests: Mutex<Vec<ModelRequest>>,
}

impl CheckModel {
    fn requests(&self) -> Vec<ModelRequest> {
        self.requests.lock().expect("model log").clone()
    }
}

#[async_trait]
impl ModelPort for CheckModel {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        let check = request.purpose == BREADTH_DEPTH_CHECK_PURPOSE;
        self.requests.lock().expect("model log").push(request);
        let coverage = if check {
            vec![
                CoverageFinding {
                    requested_area: Some(1),
                    label: String::new(),
                    level: CoverageLevel::Missing,
                    note: "Depth note for area 1".into(),
                },
                CoverageFinding {
                    requested_area: Some(2),
                    label: String::new(),
                    level: CoverageLevel::Shallow,
                    note: "Depth note for area 2".into(),
                },
                CoverageFinding {
                    requested_area: None,
                    label: "Operating cost".into(),
                    level: CoverageLevel::Missing,
                    note: "No accessible record covers operating cost.".into(),
                },
            ]
        } else {
            Vec::new()
        };
        Ok(ModelAnswer {
            claim_draft: None,
            automatic_question: None,
            automatic_review: None,
            automatic_context_check: None,
            expert_suggestion: None,
            evidence: vec![if check {
                "Check answer sentinel".into()
            } else {
                "Private answer sentinel".into()
            }],
            hypotheses: Vec::new(),
            unknowns: Vec::new(),
            inaccessible_evidence_count: 0,
            follow_up: None,
            partial_perspective: Default::default(),
            stale: Vec::new(),
            coverage,
            key_questions: Vec::new(),
            clarification: None,
        })
    }
}

fn ready<T>(read: ReflectedReadWire<T>) -> T {
    match read {
        ReflectedReadWire::Ready { value, .. } => value,
        ReflectedReadWire::Pending => panic!("a read without a minimum is ready"),
    }
}

fn register(topic: Uuid, title: &str, body: &str, audience: &str) -> WorkbenchCommandWire {
    WorkbenchCommandWire {
        command_id: Uuid::now_v7(),
        topic_id: topic,
        action: WorkbenchActionWire::RegisterMaterial {
            filename: "note.md".into(),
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
        },
    }
}

/// Exactly the keys of one check in the owner's session DTO; every one must be present.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckKeys {
    answer: AiAnswerWire,
    areas: Vec<CheckAreaWire>,
    check_id: String,
    members_changed: bool,
    missing_members: Vec<MissingMemberPerspectiveWire>,
    records_used: RecordsUsedWire,
}

#[tokio::test]
async fn breadth_depth_check_is_owner_only_and_stays_in_the_owners_panel() {
    let owner = Uuid::from_u128(1);
    let observer = Uuid::from_u128(2);
    let consultant = Uuid::from_u128(3);
    let bystander = Uuid::from_u128(4);
    let outsider = Uuid::from_u128(9);
    let store = Arc::new(MemoryCommitPort::default());
    for (id, handle) in [
        (owner, "junho"),
        (observer, "jimin"),
        (consultant, "minseo"),
        (bystander, "dana"),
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
            title: "Pilot rollout".into(),
            purpose: "Decide the pilot".into(),
        },
    )
    .await
    .expect("topic")
    .topic_id;
    for (member_id, action) in [
        (observer, MembershipAction::Admit),
        (
            observer,
            MembershipAction::Relate {
                reason: "Reviews pilot evidence".into(),
            },
        ),
        (consultant, MembershipAction::Admit),
        (
            consultant,
            MembershipAction::Relate {
                reason: "Reviews pilot costs".into(),
            },
        ),
        (bystander, MembershipAction::Admit),
    ] {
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
                action,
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
            criteria: Default::default(),
            approved_topic_ids: vec![topic],
            approver_id: owner,
        },
        Uuid::now_v7(),
    )
    .await
    .expect("approval");
    let model = Arc::new(CheckModel::default());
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
        data_processing_read: None,
        ai_session_read: Some(store.clone()),
        ai_model: Some(model.clone()),
        ai_model_id: Some("test-model".into()),
        ai_question_limit: Some(5),
        ai_context_input_budget: Some(1500),
        ai_stage_hook: None,
        durable_doorbell: Arc::new(|_| {}),
        extraction: Some(Arc::new(
            ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
        )),
        connector: None,
    });

    // The observer contributes a record the owner can access; the consultant
    // only a record the owner cannot.
    let observer_material = with_request_principal(
        Some(actor(observer)),
        submit_workbench(register(
            topic,
            "Observer evidence title",
            "Observer body text",
            "Topic members",
        )),
    )
    .await
    .expect("observer material")
    .target_id;
    let hidden_material = with_request_principal(
        Some(actor(consultant)),
        submit_workbench(register(
            topic,
            "Hidden consultant note",
            "Hidden consultant body",
            "Only me",
        )),
    )
    .await
    .expect("consultant private material")
    .target_id;

    let session =
        with_request_principal(Some(actor(owner)), open_topic_ai_session(topic.to_string()))
            .await
            .expect("owner session");
    let session_id = Uuid::parse_str(&session.session_id).expect("session id");
    let asked = support::job::answered(
        with_request_principal(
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
        .expect("owner question"),
    )
    .await;
    assert_eq!(asked.turns.len(), 1);
    assert!(
        asked.breadth_depth_checks.is_empty(),
        "a question is not a check"
    );
    let observer_session = with_request_principal(
        Some(actor(observer)),
        open_topic_ai_session(topic.to_string()),
    )
    .await
    .expect("observer's own session");
    assert_ne!(observer_session.session_id, session.session_id);

    let request = |session_id: &str| BreadthDepthCheckRequestWire {
        session_id: session_id.to_owned(),
        command_id: Uuid::now_v7().to_string(),
        areas: vec![
            CheckAreaRequestWire {
                label: "Pilot evidence sentinel".into(),
                importance: AreaImportanceWire::High,
            },
            CheckAreaRequestWire {
                label: "Rollout timeline sentinel".into(),
                importance: AreaImportanceWire::default(),
            },
        ],
    };
    let events = store.event_count();
    let calls = model.requests().len();

    // Anonymous callers are refused before anything else, before any stage.
    let anonymous = check(None, request(&session.session_id)).await;
    assert_eq!(
        support::job::settled(&anonymous),
        Err((Vec::new(), JobFailureWire::Unauthenticated))
    );
    // Another member (related or not), a non-member and an unknown session id
    // are indistinguishable: the same "not found" byte for byte, before any
    // stage, no model call, no write.
    let unknown = check(Some(owner), request(&Uuid::now_v7().to_string())).await;
    assert_eq!(
        support::job::settled(&unknown),
        Err((Vec::new(), JobFailureWire::NotFound))
    );
    for who in [observer, consultant, bystander, outsider] {
        let denied = check(Some(who), request(&session.session_id)).await;
        assert_eq!(denied, unknown, "{who}");
    }
    assert_eq!(store.event_count(), events, "refused checks write nothing");
    assert_eq!(
        model.requests().len(),
        calls,
        "refused checks call no model"
    );

    // The owner's check: one admission, followed by one linked result.
    let checked = support::job::settled(&check(Some(owner), request(&session.session_id)).await)
        .expect("owner check");
    assert_eq!(
        store.event_count(),
        events + 4,
        "admission, answer, evidence, call link"
    );
    let requests = model.requests();
    assert_eq!(requests.len(), calls + 1);
    let prompt = &requests[calls].data;
    let instructions = &requests[calls].instructions;
    assert_eq!(requests[calls].purpose, BREADTH_DEPTH_CHECK_PURPOSE);
    assert!(
        prompt.starts_with(&format!(
            "{BREADTH_DEPTH_PROMPT_PREFIX}2 requested area(s)\n"
        )),
        "{prompt}"
    );
    for expected in [
        "Pilot evidence sentinel",
        "Rollout timeline sentinel",
        "Reviews pilot evidence",
        "Reviews pilot costs",
        "Observer evidence title",
    ] {
        assert!(prompt.contains(expected), "{expected}: {prompt}");
    }
    for forbidden in [
        "Hidden consultant note".to_owned(),
        "Hidden consultant body".into(),
        "Observer body text".into(),
        "Private question sentinel".into(),
        "Private answer sentinel".into(),
        "junho".into(),
        "jimin".into(),
        "minseo".into(),
        "dana".into(),
        owner.to_string(),
        observer.to_string(),
        consultant.to_string(),
        bystander.to_string(),
        hidden_material.to_string(),
        observer_material.to_string(),
    ] {
        assert!(!prompt.contains(&forbidden), "{forbidden}: {prompt}");
        assert!(
            !instructions.contains(&forbidden),
            "{forbidden}: {instructions}"
        );
    }

    // The session keeps its Q&A list; the check is a separate private list.
    assert_eq!(checked.turns, asked.turns);
    assert_eq!(checked.remaining, asked.remaining - 1);
    assert_eq!(checked.breadth_depth_checks.len(), 1);
    let check = &checked.breadth_depth_checks[0];
    let check_json = serde_json::to_string(check).expect("check json");
    let keys: CheckKeys = serde_json::from_str(&check_json).expect("exact check keys");
    assert_eq!(keys.check_id, check.check_id);
    assert_eq!(keys.answer, check.answer);
    assert_eq!(keys.answer.evidence, vec!["Check answer sentinel"]);
    assert_eq!(
        keys.areas,
        vec![
            CheckAreaWire {
                label: "Pilot evidence sentinel".into(),
                importance: AreaImportanceWire::High,
                requested: true,
                level: Some(CoverageLevelWire::Missing),
                note: Some("Depth note for area 1".into()),
            },
            CheckAreaWire {
                label: "Rollout timeline sentinel".into(),
                importance: AreaImportanceWire::Normal,
                requested: true,
                level: Some(CoverageLevelWire::Shallow),
                note: Some("Depth note for area 2".into()),
            },
            CheckAreaWire {
                label: "Operating cost".into(),
                importance: AreaImportanceWire::Normal,
                requested: false,
                level: Some(CoverageLevelWire::Missing),
                note: Some("No accessible record covers operating cost.".into()),
            },
        ]
    );
    // Only the consultant has no contribution the owner can access; the
    // observer is represented, the bystander is not related, the owner is
    // never their own missing perspective.
    assert_eq!(
        keys.missing_members,
        vec![MissingMemberPerspectiveWire {
            handle: "minseo".into(),
        }]
    );
    assert!(!keys.members_changed);
    assert_eq!(
        keys.records_used,
        RecordsUsedWire {
            perspective_records: 0,
            materials: 1,
            related_reasons: 2,
        }
    );

    // No event id or content ref of the check, its lineage or the hidden
    // material crosses the wire; the check id is the stored result's own id.
    let check_id = Uuid::parse_str(&check.check_id).expect("check id");
    let mut private_event_ids = Vec::new();
    let mut private_refs = vec![hidden_material.to_string()];
    let mut evidence_found = false;
    for recorded in store.events() {
        if recorded.header.stream_id == session_id {
            private_event_ids.push(recorded.header.event_id.to_string());
        }
        match &recorded.event {
            DomainEvent::AiSession(AiSessionEvent::QuestionAnswered {
                question, answer, ..
            }) if answer.content_id == check_id => {
                private_refs.push(question.content_id.to_string());
            }
            DomainEvent::AiSession(AiSessionEvent::EvidenceUsed {
                output_id,
                purpose,
                used_content,
                used_event_ids,
                ..
            }) if output_id.content_id == check_id => {
                assert_eq!(purpose, BREADTH_DEPTH_CHECK_PURPOSE);
                assert!(!used_event_ids.is_empty(), "the check has lineage");
                private_refs.extend(
                    used_content
                        .iter()
                        .filter(|reference| reference.content_id != check_id)
                        .map(|reference| reference.content_id.to_string()),
                );
                private_event_ids.extend(used_event_ids.iter().map(ToString::to_string));
                evidence_found = true;
            }
            DomainEvent::TopicMemberRelated(_) => {
                private_event_ids.push(recorded.header.event_id.to_string());
            }
            DomainEvent::MaterialRegistered(material)
                if material.material_id == hidden_material =>
            {
                private_refs.push(material.title.content_id.to_string());
                private_refs.push(material.body.content_id.to_string());
            }
            _ => {}
        }
    }
    assert!(evidence_found, "the check records its evidence use");
    for private in private_event_ids.iter().chain(&private_refs) {
        assert!(
            !check_json.contains(private.as_str()),
            "{private}: {check_json}"
        );
    }
    let session_json = serde_json::to_string(&checked).expect("session json");
    for private in &private_event_ids {
        assert!(!session_json.contains(private.as_str()), "{private}");
    }
    assert!(!session_json.contains("Hidden consultant"));

    // The owner's S-03 read carries the check; another member's carries their
    // own session without any trace of it.
    let load = |who: Uuid| {
        let topic = topic.to_string();
        async move {
            with_request_principal(Some(actor(who)), load_topic_ai_reflected(topic, None))
                .await
                .map(ready)
        }
    };
    let owner_panel = load(owner).await.expect("owner panel");
    let owner_session = owner_panel.3.as_ref().expect("owner session in panel");
    assert_eq!(
        owner_session.breadth_depth_checks,
        checked.breadth_depth_checks
    );
    let owner_panel_json = serde_json::to_string(&owner_panel).expect("owner panel json");
    assert!(owner_panel_json.contains("\"breadth_depth_checks\""));
    let observer_panel = load(observer).await.expect("observer panel");
    let observer_own: &AiSessionWire = observer_panel
        .3
        .as_ref()
        .expect("observer's own session in panel");
    assert_eq!(observer_own.session_id, observer_session.session_id);
    assert!(observer_own.turns.is_empty());
    assert!(observer_own.breadth_depth_checks.is_empty());
    let observer_json = serde_json::to_string(&observer_panel).expect("observer panel json");
    for secret in [
        "breadth_depth_checks",
        "Pilot evidence sentinel",
        "Rollout timeline sentinel",
        "Operating cost",
        "Depth note for area",
        "Check answer sentinel",
        "Private question sentinel",
        check.check_id.as_str(),
        session.session_id.as_str(),
    ] {
        assert!(!observer_json.contains(secret), "{secret}: {observer_json}");
    }

    // S-04: the check is not a selectable Q&A, for its owner or anyone else,
    // while the real turn of the same session previews normally.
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
    let turn_id = Uuid::parse_str(&checked.turns[0].turn_id).expect("turn id");
    let turn_preview = preview(owner, turn_id).await.expect("real turn preview");
    assert_eq!(turn_preview.content.len(), 1);
    assert_eq!(turn_preview.content[0].title, "Q&A 1");
    let turn_preview_json = serde_json::to_string(&turn_preview).expect("preview json");
    for secret in [
        "Check answer sentinel",
        "Pilot evidence sentinel",
        "Operating cost",
    ] {
        assert!(!turn_preview_json.contains(secret), "{secret}");
    }
    let refused = preview(owner, check_id)
        .await
        .expect_err("a check is not a shareable turn")
        .to_string();
    assert!(refused == refusal(MessageCodeWire::NotFound), "{refused}");
    let foreign = preview(observer, check_id)
        .await
        .expect_err("another member cannot select the owner's check")
        .to_string();
    assert_eq!(foreign, refused);

    // 4.3 reuse: the owner's own turn is offered, the check id is not.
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
        Some(checked.turns[0].turn_id.clone())
    );
    assert_eq!(reuse(check_id).await, None);
    assert_eq!(
        store.event_count(),
        events + 4,
        "reads, previews and reuse write nothing"
    );
}
