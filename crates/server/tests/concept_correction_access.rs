// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request-scoped reach of a meaning correction (S-06, S-09, S-02): every
//! member reads the same derived reach from the one snapshot, the new fields
//! add exactly their own keys, no identifier beyond the claim's own S-02/S-09
//! one leaves the server, a read writes nothing and outsiders, missing topics
//! and removed members get the same `not found`.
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
    agreement::{read_topic_agreement, submit_agreement},
    app_state::{init_app_state, AppState},
    concept::{correct_meaning, create_concept, read_concepts, record_link},
    impact::read_impact_review,
    understanding::submit_understanding,
    workbench::{read_topic_workbench, submit_workbench},
};
use ideapot_wire::MessageCodeWire;
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire},
    understanding::{UnderstandingActionWire, UnderstandingCommandWire},
    workbench::{WorkbenchActionWire, WorkbenchCommandWire},
    ClaimReviewNeedWire, ConceptsWire, CorrectMeaningWire, CorrectionDecisionWire,
    CreateConceptWire, ImpactCauseKindWire, ImpactReviewWire, LinkTargetChoiceWire,
    LinkTargetKindWire, MeaningEndWire, RecordLinkWire, TopicWorkbenchWire,
};
use std::sync::Arc;
use support::refusal::refusal;

const CLAIM: &str = "Accounts are billing entities";
const OTHER_CLAIM: &str = "Invoices are monthly";
const UNLINKED_CLAIM: &str = "Nobody linked this claim";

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

fn json<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).expect("DTO")
}

async fn concepts(who: Uuid, topic: Uuid) -> Result<ConceptsWire, String> {
    with_request_principal(Some(actor(who)), read_concepts(topic.to_string()))
        .await
        .map_err(|error| error.to_string())
}

async fn impact(who: Uuid, topic: Uuid) -> Result<ImpactReviewWire, String> {
    with_request_principal(Some(actor(who)), read_impact_review(topic.to_string()))
        .await
        .map_err(|error| error.to_string())
}

async fn workbench(who: Uuid, topic: Uuid) -> Result<TopicWorkbenchWire, String> {
    with_request_principal(Some(actor(who)), read_topic_workbench(topic.to_string()))
        .await
        .map_err(|error| error.to_string())
}

async fn command(who: Uuid, topic: Uuid, action: WorkbenchActionWire) -> Uuid {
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

fn claim(body: &str) -> WorkbenchActionWire {
    WorkbenchActionWire::RecordClaim {
        body: body.into(),
        form: "Claim".into(),
        state: "Uncertainty".into(),
        evidence: Vec::new(),
        condition: None,
        scope: None,
        review_result: None,
        interprets: Vec::new(),
    }
}

#[tokio::test]
async fn the_reach_of_a_correction_is_shared_exact_identifier_free_and_hidden_from_outsiders() {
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
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        OpenTopicRequest {
            command_id: Uuid::now_v7(),
            title: "Correction topic".into(),
            purpose: "Agree the words".into(),
        },
    )
    .await
    .expect("open topic")
    .topic_id;
    let apply = |member: Uuid, action: MembershipAction| {
        let store = store.clone();
        let ids = &ids;
        let clock = clock.clone();
        async move {
            handle_membership(
                store.as_ref(),
                store.clone(),
                ids,
                clock.as_ref(),
                &actor(owner),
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
    };
    for member in [related, observer] {
        apply(member, MembershipAction::Admit).await;
    }
    for member in [owner, related] {
        apply(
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
    let not_found = refusal(MessageCodeWire::NotFound);

    // A premise the current decision wording links, a claim outside it, one
    // concept meaning linked to both, then the correction.
    let premise = command(related, topic, claim(CLAIM)).await;
    command(related, topic, claim(OTHER_CLAIM)).await;
    command(related, topic, claim(UNLINKED_CLAIM)).await;
    with_request_principal(
        Some(actor(owner)),
        submit_understanding(UnderstandingCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            action: UnderstandingActionWire::PoseKeyQuestion {
                question: "What does the pilot change?".into(),
            },
        }),
    )
    .await
    .expect("key question");
    let topic_version =
        with_request_principal(Some(actor(owner)), read_topic_agreement(topic.to_string()))
            .await
            .expect("agreement view")
            .topic_version;
    with_request_principal(
        Some(actor(related)),
        submit_agreement(AgreementCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            action: AgreementActionWire::ProposeDecision {
                topic_version,
                wording: "Pilot with two teams".into(),
                conditions: "Only reversible steps".into(),
                uncertainty: "Staffing is unknown".into(),
                premises: vec![premise],
            },
        }),
    )
    .await
    .expect("decision proposed");
    let start = concepts(owner, topic).await.unwrap();
    with_request_principal(
        Some(actor(owner)),
        create_concept(CreateConceptWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            term: "Account".into(),
            text: "A billing entity".into(),
            candidate_snapshot: start.candidate_snapshot,
            sources: Vec::new(),
        }),
    )
    .await
    .expect("concept created");
    for text in [CLAIM, OTHER_CLAIM] {
        let read = concepts(owner, topic).await.unwrap();
        let target = read
            .target_candidates
            .iter()
            .find(|candidate| {
                candidate.kind == LinkTargetKindWire::Claim
                    && candidate.text.as_deref() == Some(text)
            })
            .expect("a claim candidate");
        with_request_principal(
            Some(actor(owner)),
            record_link(RecordLinkWire {
                command_id: Uuid::now_v7(),
                topic_id: topic,
                meaning: MeaningEndWire {
                    concept: 1,
                    meaning: 1,
                    version: 1,
                },
                target: LinkTargetChoiceWire {
                    kind: target.kind,
                    handle: target.handle,
                    version: target.version,
                },
                target_snapshot: read.target_snapshot,
                condition: String::new(),
                candidate_snapshot: read.candidate_snapshot,
                sources: Vec::new(),
            }),
        )
        .await
        .expect("link recorded");
    }
    let before = concepts(owner, topic).await.unwrap();
    assert_eq!(
        keys_of(&before.concepts[0].meanings[0].current),
        ["reason", "recorded_by", "sources", "text", "version"],
        "a first version has no correction impact key"
    );
    with_request_principal(
        Some(actor(observer)),
        correct_meaning(CorrectMeaningWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            concept: 1,
            meaning: 1,
            version: 1,
            text: "A paying organisation".into(),
            reason: "Billing is per customer".into(),
            candidate_snapshot: before.candidate_snapshot,
            sources: Vec::new(),
        }),
    )
    .await
    .expect("corrected");

    // S-06: every member reads the same reach with exactly its keys.
    let mut shared = Vec::new();
    for viewer in [owner, related, observer] {
        let read = concepts(viewer, topic).await.unwrap();
        let meaning = &read.concepts[0].meanings[0];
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
        let reach = meaning.current.correction_impact.as_ref().unwrap();
        assert_eq!(
            keys_of(reach),
            [
                "change_anchor",
                "claims",
                "decision",
                "dependent_meanings",
                "officials",
                "statements",
                "wordings"
            ]
        );
        assert_eq!(reach.decision, CorrectionDecisionWire::Reached);
        assert_eq!(reach.claims.len(), 2);
        assert_eq!(
            keys_of(&reach.claims[0]),
            [
                "claim",
                "condition",
                "epistemic_state",
                "linked_version",
                "review",
                "text"
            ]
        );
        assert!(reach.change_anchor.is_some());
        assert!(!contains_uuid(&json(reach)), "no identifier in the reach");
        shared.push(json(reach));
    }
    assert!(shared.iter().all(|reach| reach == &shared[0]));

    // S-09: one row of its own kind, the same for every member.
    let mut rows = Vec::new();
    for viewer in [owner, related, observer] {
        let review = impact(viewer, topic).await.unwrap();
        let concept_rows: Vec<_> = review
            .changes
            .iter()
            .filter(|change| change.concept_correction.is_some())
            .collect();
        assert_eq!(concept_rows.len(), 1);
        let row = concept_rows[0];
        assert_eq!(row.kinds, [ImpactCauseKindWire::ConceptCorrected]);
        assert_eq!(
            keys_of(row),
            [
                "artifacts",
                "causes",
                "changed_by",
                "claims",
                "concept_correction",
                "decision",
                "executions",
                "kinds",
                "material_id",
                "my_understanding",
                "objections",
                "official",
                "people",
                "reason",
                "recorded_at_micros",
                "topic_version",
                "topic_versions"
            ]
        );
        assert_eq!(
            keys_of(row.concept_correction.as_ref().unwrap()),
            [
                "concept",
                "dependent_meanings",
                "meaning",
                "previous_version",
                "statements",
                "version"
            ]
        );
        assert_eq!(row.changed_by.as_deref(), Some("observer"));
        assert_eq!(row.claims.len(), 2);
        assert!(!contains_uuid(&json(&row.concept_correction)));
        assert!(!contains_uuid(&json(&row.causes)));
        assert!(!contains_uuid(&json(&row.reason)));
        rows.push(json(&(
            &row.concept_correction,
            &row.causes,
            &row.reason,
            &row.claims,
        )));
    }
    assert!(rows.iter().all(|row| row == &rows[0]));

    // S-02: the review need is each member's to read; only the linked
    // claims carry the key, and its entries are numbers.
    for viewer in [owner, related, observer] {
        let read = workbench(viewer, topic).await.unwrap();
        for claim in read
            .claims
            .iter()
            .filter(|claim| claim.body == UNLINKED_CLAIM)
        {
            assert!(!keys_of(claim).contains(&"meaning_corrections".to_string()));
            assert_eq!(read.claim_review_need(claim), None);
        }
        for claim in read
            .claims
            .iter()
            .filter(|claim| claim.body != UNLINKED_CLAIM)
        {
            assert!(
                keys_of(claim).contains(&"meaning_corrections".to_string()),
                "both claims are linked"
            );
            assert_eq!(
                read.claim_review_need(claim),
                Some(ClaimReviewNeedWire::LinkedMeaningCorrected)
            );
            assert_eq!(
                keys_of(&claim.meaning_corrections[0]),
                ["concept", "current_version", "linked_version", "meaning"]
            );
            assert!(!contains_uuid(&json(&claim.meaning_corrections)));
        }
    }

    // A correction no link reaches omits what only a recorded reaction has.
    let start = concepts(owner, topic).await.unwrap();
    with_request_principal(
        Some(actor(owner)),
        create_concept(CreateConceptWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            term: "Order".into(),
            text: "A purchase".into(),
            candidate_snapshot: start.candidate_snapshot,
            sources: Vec::new(),
        }),
    )
    .await
    .expect("second concept");
    with_request_principal(
        Some(actor(owner)),
        correct_meaning(CorrectMeaningWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            concept: 2,
            meaning: 2,
            version: 1,
            text: "A purchase order".into(),
            reason: "Clearer".into(),
            candidate_snapshot: start.candidate_snapshot,
            sources: Vec::new(),
        }),
    )
    .await
    .expect("second correction");
    let second = concepts(owner, topic).await.unwrap();
    let quiet = second.concepts[1].meanings[0]
        .current
        .correction_impact
        .as_ref()
        .unwrap();
    assert_eq!(
        keys_of(quiet),
        [
            "claims",
            "decision",
            "dependent_meanings",
            "officials",
            "statements",
            "wordings"
        ]
    );
    assert_eq!(quiet.decision, CorrectionDecisionWire::NotReached);
    let events = store.event_count();

    // Reads wrote nothing; outsiders and missing topics get the same `not
    // found` on all three reads; a removed member too.
    assert_eq!(store.event_count(), events);
    for target in [topic, Uuid::now_v7()] {
        assert_eq!(concepts(outsider, target).await.unwrap_err(), not_found);
        assert_eq!(impact(outsider, target).await.unwrap_err(), not_found);
        assert_eq!(workbench(outsider, target).await.unwrap_err(), not_found);
    }
    apply(observer, MembershipAction::Remove).await;
    assert_eq!(concepts(observer, topic).await.unwrap_err(), not_found);
    assert_eq!(impact(observer, topic).await.unwrap_err(), not_found);
    assert_eq!(workbench(observer, topic).await.unwrap_err(), not_found);
}
