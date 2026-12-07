// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request-scoped S-10 artifacts: who may generate and read PRD drafts, that
//! every member reads the same identifier-free drafts, that outsiders and
//! missing topics get the same `not found`, and how the service's refusals
//! map onto server function errors.
#![cfg(feature = "server")]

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
    agreement::{read_topic_agreement, submit_agreement},
    app_state::{init_app_state, AppState},
    artifacts::{
        generate_artifact, mark_artifact, read_artifacts, read_artifacts_reflected, update_artifact,
    },
    official::officialize_decision,
    understanding::submit_understanding,
    workbench::submit_workbench,
};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire, OfficializeDecisionWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    workbench::{MaterialCitationWire, WorkbenchActionWire, WorkbenchCommandWire},
    ArtifactsWire, GenerateArtifactResultWire, GenerateArtifactWire, MarkArtifactResultWire,
    MarkArtifactWire, UpdateArtifactResultWire, UpdateArtifactWire,
};
use std::sync::Arc;

const PRIVATE_TITLE: &str = "SECRET_ONLY_ME_TITLE";
const CONFLICT: &str = "Context changed since you loaded it; reload to compare";

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

fn refusal(message: &str) -> String {
    dioxus::prelude::ServerFnError::new(message).to_string()
}

fn keys_of<T: serde::Serialize>(value: &T) -> Vec<String> {
    keys(&serde_json::to_string(value).expect("DTO"))
}

fn shared(mut read: ArtifactsWire) -> String {
    read.read_at_micros = 0;
    serde_json::to_string(&read).expect("artifacts DTO")
}

async fn read(who: Option<Uuid>, topic: String) -> Result<ArtifactsWire, String> {
    with_request_principal(who.map(actor), read_artifacts(topic))
        .await
        .map_err(|error| error.to_string())
}

async fn generate(
    who: Option<Uuid>,
    request: GenerateArtifactWire,
) -> Result<GenerateArtifactResultWire, String> {
    with_request_principal(who.map(actor), generate_artifact(request))
        .await
        .map_err(|error| error.to_string())
}

fn request(topic: Uuid, kind: &str, read: &ArtifactsWire) -> GenerateArtifactWire {
    GenerateArtifactWire {
        command_id: Uuid::now_v7(),
        topic_id: topic,
        kind: kind.into(),
        topic_version: read.topic_version,
        official_version: read.official_stream_version,
        generated_version: read.generated_version,
    }
}

async fn update(
    who: Option<Uuid>,
    request: UpdateArtifactWire,
) -> Result<UpdateArtifactResultWire, String> {
    with_request_principal(who.map(actor), update_artifact(request))
        .await
        .map_err(|error| error.to_string())
}

async fn mark(
    who: Option<Uuid>,
    request: MarkArtifactWire,
) -> Result<MarkArtifactResultWire, String> {
    with_request_principal(who.map(actor), mark_artifact(request))
        .await
        .map_err(|error| error.to_string())
}

/// The request text of the kind of a draft's label.
fn kind_text(label: &str) -> String {
    ideapot_wire::artifact::artifact_kind_value(label)
        .expect("a kind label")
        .into()
}

/// The newest draft of the kind `label` names.
fn newest<'a>(read: &'a ArtifactsWire, label: &str) -> &'a ideapot_wire::ArtifactDraftWire {
    read.drafts
        .iter()
        .find(|draft| draft.kind == label && !draft.superseded)
        .expect("a newest draft of the kind")
}

fn update_request(topic: Uuid, read: &ArtifactsWire) -> UpdateArtifactWire {
    update_request_of(topic, read, "PRD")
}

fn update_request_of(topic: Uuid, read: &ArtifactsWire, label: &str) -> UpdateArtifactWire {
    UpdateArtifactWire {
        command_id: Uuid::now_v7(),
        topic_id: topic,
        kind: kind_text(label),
        base_version: newest(read, label).version,
        topic_version: read.topic_version,
        official_version: read.official_stream_version,
        generated_version: read.generated_version,
    }
}

fn mark_request(topic: Uuid, read: &ArtifactsWire) -> MarkArtifactWire {
    mark_request_of(topic, read, "PRD")
}

fn mark_request_of(topic: Uuid, read: &ArtifactsWire, label: &str) -> MarkArtifactWire {
    MarkArtifactWire {
        command_id: Uuid::now_v7(),
        topic_id: topic,
        kind: kind_text(label),
        version: newest(read, label).version,
        topic_version: read.topic_version,
        official_version: read.official_stream_version,
        generated_version: read.generated_version,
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
        body: "Day one notes".into(),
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

fn claim(body: &str, state: &str, evidence: Vec<MaterialCitationWire>) -> WorkbenchActionWire {
    WorkbenchActionWire::RecordClaim {
        body: body.into(),
        form: "Claim".into(),
        state: state.into(),
        evidence,
        condition: None,
        scope: None,
        review_result: (state == "Verified fact").then(|| "The cited source was checked.".into()),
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
async fn artifacts_are_member_generated_shared_identifier_free_and_hidden_from_outsiders() {
    let owner = Uuid::from_u128(90);
    let related = Uuid::from_u128(91);
    let observer = Uuid::from_u128(92);
    let outsider = Uuid::from_u128(93);
    let store = Arc::new(MemoryCommitPort::default());
    for (id, handle) in [
        (owner, "junho"),
        (related, "jimin"),
        (observer, "observer"),
        (outsider, "outsider"),
    ] {
        store.set_handle(id, handle);
    }
    let ids = FakeId::new(100, 1000);
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let open = |title: &str| OpenTopicRequest {
        command_id: Uuid::now_v7(),
        title: title.into(),
        purpose: "Decide the pilot".into(),
    };
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        open("Artifact topic"),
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
    for member in [related, observer] {
        membership
            .apply(topic, member, MembershipAction::Admit)
            .await;
    }
    membership
        .apply(other, outsider, MembershipAction::Admit)
        .await;
    for member in [owner, related] {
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
    let (writer, reader) = make_in_memory_ledger();
    init_app_state(AppState {
        ledger_writer: Box::new(writer),
        ledger_reader: Box::new(reader),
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
    let not_found = refusal("not found");

    // A non-member, a missing topic, no principal and a malformed id are all
    // the same `not found`, and refusing changes nothing.
    let before = store.event_count();
    let start = read(Some(owner), topic.to_string()).await.unwrap();
    let probe = request(topic, "prd", &start);
    assert_eq!(read(None, topic.to_string()).await, Err(not_found.clone()));
    assert_eq!(
        with_request_principal(None, read_artifacts_reflected(topic.to_string(), None))
            .await
            .map_err(|error| error.to_string()),
        Err(not_found.clone())
    );
    for target in [topic, Uuid::now_v7()] {
        assert_eq!(
            read(Some(outsider), target.to_string()).await,
            Err(not_found.clone())
        );
        let mut forged = probe.clone();
        forged.topic_id = target;
        assert_eq!(
            generate(Some(outsider), forged).await,
            Err(not_found.clone())
        );
    }
    assert_eq!(generate(None, probe.clone()).await, Err(not_found.clone()));
    for invalid in ["not-an-id", ""] {
        assert_eq!(
            read(Some(owner), invalid.into()).await,
            Err(not_found.clone())
        );
        assert_eq!(
            with_request_principal(
                Some(actor(owner)),
                read_artifacts_reflected(invalid.into(), None),
            )
            .await
            .map_err(|error| error.to_string()),
            Err(not_found.clone())
        );
    }
    assert_eq!(store.event_count(), before, "all refusals are read-only");

    // Without official content every member reads the same empty S-10, and a
    // generation is a definite refusal that writes nothing.
    assert!(start.official.is_none() && start.drafts.is_empty());
    assert_eq!(
        (start.official_stream_version, start.generated_version),
        (0, 0)
    );
    for who in [related, observer] {
        assert_eq!(
            shared(read(Some(who), topic.to_string()).await.unwrap()),
            shared(start.clone())
        );
    }
    assert_eq!(
        generate(Some(observer), probe.clone()).await,
        Err(refusal(
            "Official content is required before generating a PRD draft."
        ))
    );
    for (kind, message) in [
        ("", "Choose the kind of artifact to generate."),
        (
            "prd\u{7}",
            "Remove control characters from the artifact kind.",
        ),
        ("design", "Choose PRD, UX, Architecture, Epic or Story."),
        ("Ux", "Choose PRD, UX, Architecture, Epic or Story."),
    ] {
        assert_eq!(
            generate(Some(observer), request(topic, kind, &start)).await,
            Err(refusal(message))
        );
    }
    assert_eq!(store.event_count(), before);

    // A topic members material, a claim citing it, an Only-me material and
    // an official version 1 (all related members agree; B officializes).
    let pilot_log = workbench(owner, topic, material("Pilot log", "Topic members")).await;
    workbench(
        owner,
        topic,
        claim(
            "Pilot covers two teams",
            "Verified fact",
            vec![MaterialCitationWire {
                material_id: pilot_log,
                version: 1,
            }],
        ),
    )
    .await;
    workbench(related, topic, material(PRIVATE_TITLE, "Only me")).await;
    let question = understanding(
        owner,
        topic,
        UnderstandingActionWire::PoseKeyQuestion {
            question: "Which teams join the pilot?".into(),
        },
    )
    .await;
    let t0 = version(owner, topic).await;
    for who in [owner, related] {
        understanding(
            who,
            topic,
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
        owner,
        topic,
        AgreementActionWire::ProposeDecision {
            topic_version: t0,
            wording: "Run a bounded pilot".into(),
            conditions: String::new(),
            uncertainty: String::new(),
            premises: Vec::new(),
        },
    )
    .await;
    for (who, audience) in [(owner, "Holder"), (related, "RelatedMembers")] {
        agreement(
            who,
            topic,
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
        Some(actor(related)),
        officialize_decision(OfficializeDecisionWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            topic_version: t0,
            wording_version: 1,
        }),
    )
    .await
    .expect("officialize");

    // A member who is not related generates; the result carries a number and
    // a cursor only, and a replay returns the same receipt.
    let official = read(Some(observer), topic.to_string()).await.unwrap();
    assert_eq!(official.official_stream_version, 1);
    assert_eq!(official.drafts.len(), 0);
    let ask = request(topic, "prd", &official);
    let made = generate(Some(observer), ask.clone())
        .await
        .expect("a member who is not related generates");
    assert_eq!(keys_of(&made), ["cursor", "version"]);
    assert_eq!(made.version, 1);
    assert!(!contains_uuid(&serde_json::to_string(&made).unwrap()));
    assert_eq!(
        generate(Some(observer), ask.clone()).await,
        Ok(made.clone())
    );
    // The same command id with another request, and a stale expected version,
    // are the conflict wording the web recognises.
    let mut changed = ask.clone();
    changed.kind = "prd ".into();
    changed.generated_version += 1;
    assert_eq!(
        generate(Some(observer), changed).await,
        Err(refusal(CONFLICT))
    );
    assert_eq!(
        generate(Some(owner), request(topic, "prd", &official)).await,
        Err(refusal(CONFLICT))
    );

    // Every member reads the same one draft; no identifier and no private
    // text appears; outsiders and other topics still learn nothing.
    let reference = read(Some(owner), topic.to_string()).await.unwrap();
    assert_eq!(reference.drafts.len(), 1);
    assert_eq!(reference.generated_version, 1);
    assert_eq!(reference.drafts[0].generated_by, "observer");
    for who in [owner, related, observer] {
        let value = read(Some(who), topic.to_string()).await.unwrap();
        assert_eq!(shared(value.clone()), shared(reference.clone()));
        let text = serde_json::to_string(&value).unwrap();
        assert!(!contains_uuid(&text), "no identifier in S-10");
        for secret in [
            PRIVATE_TITLE,
            "SECRET_ALIGNMENT_ANSWER",
            "SECRET_ALIGNMENT_REASON",
            "SECRET_STATEMENT_REASON",
        ] {
            assert!(!text.contains(secret), "{secret}");
        }
    }
    assert_eq!(
        read(Some(outsider), topic.to_string()).await,
        Err(not_found.clone())
    );
    let elsewhere = read(Some(owner), other.to_string()).await.unwrap();
    assert!(elsewhere.drafts.is_empty() && elsewhere.official.is_none());

    // A draft lists the topic's invariant; revising it afterwards reaches that
    // draft's part. Every member reads the same identifier-free impact and the
    // impact never appears on a stranger's read.
    let invariant = workbench(
        owner,
        topic,
        WorkbenchActionWire::ProposeInvariant {
            statement: "Keep a rollback path".into(),
            source: "Safety review".into(),
            applicability: "Every pilot run".into(),
        },
    )
    .await;
    let listing = read(Some(related), topic.to_string()).await.unwrap();
    let second = generate(Some(related), request(topic, "prd", &listing))
        .await
        .expect("a second draft lists the invariant");
    assert_eq!(second.version, 2);
    assert!(read(Some(owner), topic.to_string())
        .await
        .unwrap()
        .drafts
        .iter()
        .all(|draft| draft.impacts.is_empty()));
    workbench(
        owner,
        topic,
        WorkbenchActionWire::ReviseInvariant {
            invariant_id: invariant,
            version: 1,
            statement: "Keep a tested rollback path".into(),
            source: "Safety review".into(),
            applicability: "Every pilot run".into(),
            reason: "Tests were added".into(),
        },
    )
    .await;
    let reached = read(Some(owner), topic.to_string()).await.unwrap();
    let impacts = &reached.drafts[0].impacts;
    assert_eq!(reached.drafts[0].version, 2);
    assert_eq!(impacts.len(), 1);
    assert_eq!(
        impacts[0].part.as_deref(),
        Some("Premises and evidence"),
        "{impacts:?}"
    );
    assert_eq!(impacts[0].cause, "Invariant 1 was revised: version 1 → 2.");
    assert_eq!(
        keys_of(&impacts[0]),
        [
            "cause",
            "change_topic_version",
            "current_topic_version",
            "draft_version",
            "generated_topic_version",
            "kind",
            "official_version",
            "part",
            "reconsideration"
        ]
    );
    for who in [owner, related, observer] {
        let value = read(Some(who), topic.to_string()).await.unwrap();
        assert_eq!(shared(value.clone()), shared(reached.clone()));
        assert!(!contains_uuid(&serde_json::to_string(&value).unwrap()));
    }
    assert_eq!(
        read(Some(outsider), topic.to_string()).await,
        Err(not_found.clone())
    );

    // The revision reaches draft 2's part: any current member updates it,
    // the result is a number and a cursor only, and a replay returns it.
    let wanted = update_request(topic, &reached);
    let before = store.event_count();
    for stranger in [Some(outsider), None] {
        assert_eq!(
            update(stranger, wanted.clone()).await,
            Err(not_found.clone())
        );
        assert_eq!(
            mark(stranger, mark_request(topic, &reached)).await,
            Err(not_found.clone())
        );
    }
    let mut missing = wanted.clone();
    missing.topic_id = Uuid::now_v7();
    assert_eq!(update(Some(owner), missing).await, Err(not_found.clone()));
    assert_eq!(store.event_count(), before, "refusals write nothing");
    // A draft the input changed cannot be marked.
    assert_eq!(
        mark(Some(related), mark_request(topic, &reached)).await,
        Err(refusal(
            "Review needed: update the draft before marking it as an official artifact."
        ))
    );
    let updated = update(Some(observer), wanted.clone())
        .await
        .expect("a member who is not related updates");
    assert_eq!(keys_of(&updated), ["cursor", "version"]);
    assert_eq!(updated.version, 3);
    assert!(!contains_uuid(&serde_json::to_string(&updated).unwrap()));
    assert_eq!(update(Some(observer), wanted.clone()).await, Ok(updated));
    assert_eq!(
        update(
            Some(observer),
            UpdateArtifactWire {
                generated_version: wanted.generated_version + 1,
                ..wanted.clone()
            }
        )
        .await,
        Err(refusal(CONFLICT))
    );
    assert_eq!(
        update(Some(owner), wanted).await,
        Err(refusal(CONFLICT)),
        "the earlier view is stale"
    );
    let current = read(Some(owner), topic.to_string()).await.unwrap();
    assert_eq!(
        update(Some(owner), update_request(topic, &current)).await,
        Err(refusal(
            "The PRD draft already reflects the current topic input; there is nothing to update."
        ))
    );
    // Only a related member marks, once; the label never touches S-08.
    let to_mark = mark_request(topic, &current);
    assert_eq!(
        mark(Some(observer), to_mark.clone()).await,
        Err(refusal(
            "Only related members can mark an artifact version as official."
        ))
    );
    let marked = mark(Some(related), to_mark.clone())
        .await
        .expect("a related member marks the reviewed version");
    assert_eq!(keys_of(&marked), ["cursor", "version"]);
    assert_eq!(marked.version, 3);
    assert_eq!(mark(Some(related), to_mark.clone()).await, Ok(marked));
    let after_mark = read(Some(owner), topic.to_string()).await.unwrap();
    assert_eq!(
        mark(Some(owner), mark_request(topic, &after_mark)).await,
        Err(refusal(
            "This artifact version is already marked as an official artifact."
        ))
    );
    let shown = read(Some(owner), topic.to_string()).await.unwrap();
    assert_eq!(shown.drafts[0].version, 3);
    assert_eq!(shown.drafts[0].mark.as_ref().unwrap().marked_by, "jimin");
    assert_eq!(shown.drafts[0].update.as_ref().unwrap().base_version, 2);
    assert!(shown.drafts[1].superseded && shown.drafts[2].superseded);
    for who in [owner, related, observer] {
        let value = read(Some(who), topic.to_string()).await.unwrap();
        assert_eq!(shared(value.clone()), shared(shown.clone()));
        let text = serde_json::to_string(&value).unwrap();
        assert!(!contains_uuid(&text), "no identifier in S-10");
        assert!(!text.contains(PRIVATE_TITLE));
        assert!(!text.contains("SECRET_"));
    }
    assert_eq!(
        read(Some(outsider), topic.to_string()).await,
        Err(not_found.clone())
    );
    assert!(
        read(Some(owner), other.to_string())
            .await
            .unwrap()
            .drafts
            .is_empty(),
        "another topic stays untouched"
    );

    // The other four kinds coexist with the PRD on the same stream: each
    // selection is its own number 1, a kind a member did not pick is never
    // generated, and updates and marks name their kind.
    let mut current = read(Some(owner), topic.to_string()).await.unwrap();
    let mut numbers = Vec::new();
    for kind in ["ux", "architecture", "epic", "story"] {
        let made = generate(Some(observer), request(topic, kind, &current))
            .await
            .unwrap_or_else(|error| panic!("{kind}: {error}"));
        assert_eq!(keys_of(&made), ["cursor", "version"]);
        numbers.push((kind, made.version));
        current = read(Some(owner), topic.to_string()).await.unwrap();
    }
    assert_eq!(
        numbers,
        [("ux", 1), ("architecture", 1), ("epic", 1), ("story", 1)]
    );
    assert_eq!(current.generated_version, 3 + 4 + 1, "events of the stream");
    assert_eq!(
        current
            .drafts
            .iter()
            .map(|draft| (draft.kind.as_str(), draft.version, draft.superseded))
            .collect::<Vec<_>>(),
        [
            ("Story", 1, false),
            ("Epic", 1, false),
            ("Architecture", 1, false),
            ("UX", 1, false),
            ("PRD", 3, false),
            ("PRD", 2, true),
            ("PRD", 1, true),
        ]
    );
    let kinds_json = serde_json::to_string(&current).unwrap();
    assert!(!contains_uuid(&kinds_json));
    for secret in [
        PRIVATE_TITLE,
        "SECRET_ALIGNMENT_ANSWER",
        "SECRET_STATEMENT_REASON",
    ] {
        assert!(!kinds_json.contains(secret), "{secret}");
    }
    for draft in current.drafts.iter().filter(|draft| !draft.superseded) {
        assert!(
            draft
                .body
                .as_deref()
                .is_some_and(|body| body.starts_with(&format!("# {} draft\n\n", draft.kind))),
            "{}",
            draft.kind
        );
    }
    // Outsiders and strangers learn nothing of any kind and write nothing.
    let before = store.event_count();
    for label in ["UX", "Story"] {
        for stranger in [Some(outsider), None] {
            assert_eq!(
                update(stranger, update_request_of(topic, &current, label)).await,
                Err(not_found.clone())
            );
            assert_eq!(
                mark(stranger, mark_request_of(topic, &current, label)).await,
                Err(not_found.clone())
            );
            assert_eq!(
                generate(stranger, request(topic, "ux", &current)).await,
                Err(not_found.clone())
            );
        }
    }
    assert_eq!(store.event_count(), before);
    // The marked PRD v3 does not mark UX v1; UX v1 is marked on its own by a
    // related member and nobody else, and each kind's refusal names it.
    assert_eq!(
        mark(Some(observer), mark_request_of(topic, &current, "UX")).await,
        Err(refusal(
            "Only related members can mark an artifact version as official."
        ))
    );
    let ux_mark = mark(Some(related), mark_request_of(topic, &current, "UX"))
        .await
        .expect("UX v1 is not marked by the PRD's mark");
    assert_eq!(ux_mark.version, 1);
    assert_eq!(
        mark(
            Some(related),
            mark_request_of(
                topic,
                &read(Some(owner), topic.to_string()).await.unwrap(),
                "UX"
            )
        )
        .await,
        Err(refusal(
            "This artifact version is already marked as an official artifact."
        ))
    );
    assert_eq!(
        update(
            Some(owner),
            update_request_of(
                topic,
                &read(Some(owner), topic.to_string()).await.unwrap(),
                "Story"
            )
        )
        .await,
        Err(refusal(
            "The Story draft already reflects the current topic input; there is nothing to update."
        ))
    );
    let after = read(Some(owner), topic.to_string()).await.unwrap();
    let marked: Vec<_> = after
        .drafts
        .iter()
        .filter(|draft| draft.mark.is_some())
        .map(|draft| (draft.kind.as_str(), draft.version))
        .collect();
    assert_eq!(marked, [("UX", 1), ("PRD", 3)]);
    for who in [owner, related, observer] {
        assert_eq!(
            shared(read(Some(who), topic.to_string()).await.unwrap()),
            shared(after.clone())
        );
    }
    // A request that names a kind with no draft is refused in its words.
    assert_eq!(
        update(
            Some(owner),
            UpdateArtifactWire {
                kind: "story".into(),
                base_version: 5,
                ..update_request_of(topic, &after, "Story")
            }
        )
        .await,
        Err(refusal("No such artifact version."))
    );
    let shown = read(Some(owner), topic.to_string()).await.unwrap();

    // A removed member is refused like a stranger, replay included.
    membership
        .apply(topic, observer, MembershipAction::Remove)
        .await;
    assert_eq!(
        read(Some(observer), topic.to_string()).await,
        Err(not_found.clone())
    );
    assert_eq!(generate(Some(observer), ask).await, Err(not_found.clone()));
    for label in ["PRD", "UX", "Epic"] {
        assert_eq!(
            update(Some(observer), update_request_of(topic, &shown, label)).await,
            Err(not_found.clone())
        );
        assert_eq!(
            mark(Some(observer), mark_request_of(topic, &shown, label)).await,
            Err(not_found.clone())
        );
    }
}
