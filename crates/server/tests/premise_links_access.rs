// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request-scoped decision premises: who gets candidates, what every member
//! reads alike, and that premise DTOs carry no identifier but claim ids.
#![cfg(feature = "server")]

use ideapot_application::{
    canonicalize, handle_membership, handle_open_topic,
    ports::identity::{with_request_principal, RequestIdentity},
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        render_stub::StubContentRenderPort,
    },
    CommitBatch, CommitPort, ContentRef, ContentWrite, DomainEvent, ExpectedStreamVersion,
    IdempotencyKey, IdempotencyRecord, MembershipAction, MembershipRequest, OpenTopicRequest,
    Principal, RecordedDomainEvent, TopicMemberRelated, WorkbenchReadPort,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind, EventHeader},
    Uuid,
};
use ideapot_web::{
    agreement::{read_topic_agreement, submit_agreement},
    app_state::{init_app_state, AppState},
    workbench::{read_topic_workbench, submit_workbench},
};
use ideapot_wire::{
    agreement::*,
    workbench::{WorkbenchActionWire, WorkbenchCommandWire, WorkbenchResultWire},
};
use std::{collections::BTreeSet, sync::Arc};

const P: &str = "Most decisions are written down";
const Q: &str = "Teams keep meeting notes";
const U: &str = "Lunch moved to noon";

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

/// Every hyphenated UUID in a serialized response.
fn uuids(text: &str) -> BTreeSet<Uuid> {
    (0..text.len().saturating_sub(35))
        .filter_map(|start| text.get(start..start + 36))
        .filter_map(|window| Uuid::parse_str(window).ok())
        .collect()
}

async fn view(who: Uuid, topic: Uuid) -> TopicAgreementWire {
    with_request_principal(Some(actor(who)), read_topic_agreement(topic.to_string()))
        .await
        .expect("agreement view")
}

async fn agreement(
    who: Uuid,
    topic: Uuid,
    action: AgreementActionWire,
) -> Result<WorkbenchResultWire, dioxus::prelude::ServerFnError> {
    with_request_principal(
        Some(actor(who)),
        submit_agreement(AgreementCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            action,
        }),
    )
    .await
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

fn claim(body: &str, state: &str, condition: Option<&str>) -> WorkbenchActionWire {
    WorkbenchActionWire::RecordClaim {
        body: body.into(),
        form: "Claim".into(),
        state: state.into(),
        evidence: Vec::new(),
        condition: condition.map(Into::into),
        scope: None,
        review_result: None,
    }
}

fn propose(topic_version: u64, premises: Vec<Uuid>) -> AgreementActionWire {
    AgreementActionWire::ProposeDecision {
        topic_version,
        wording: "Adopt a written-decision pilot".into(),
        conditions: String::new(),
        uncertainty: String::new(),
        premises,
    }
}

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
async fn premise_links_are_read_alike_with_candidates_only_for_related_members() {
    // A owns the topic and is related, B is related, C is a non-related
    // member and D belongs to nothing.
    let owner = Uuid::from_u128(40);
    let related = Uuid::from_u128(41);
    let observer = Uuid::from_u128(42);
    let outsider = Uuid::from_u128(43);
    let store = Arc::new(MemoryCommitPort::default());
    store.set_handle(owner, "junho");
    store.set_handle(related, "jimin");
    store.set_handle(observer, "observer");
    store.set_handle(outsider, "outsider");
    let ids = FakeId::new(100, 1000);
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let open = |title: &str| OpenTopicRequest {
        command_id: Uuid::now_v7(),
        title: title.into(),
        purpose: "Decide on written decisions".into(),
    };
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        open("Premise topic"),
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
    for member in [related, observer] {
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
        .expect("admit member");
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
        ai_session_read: None,
        ai_model: None,
        ai_model_id: None,
        ai_question_limit: None,
        ai_context_input_budget: None,
        durable_doorbell: Arc::new(|_| {}),
        extraction: Some(Arc::new(
            ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
        )),
    });
    relate(store.as_ref(), owner, topic, owner).await;
    relate(store.as_ref(), owner, topic, related).await;

    let p = workbench(
        owner,
        topic,
        claim(P, "Conditional assumption", Some("Confirm with the audit")),
    )
    .await;
    let q = workbench(
        owner,
        topic,
        claim(
            Q,
            "Conditional assumption",
            Some("Check three team folders"),
        ),
    )
    .await;
    let u = workbench(
        owner,
        topic,
        claim(U, "Conditional assumption", Some("Confirm the noon slot")),
    )
    .await;
    let foreign = workbench(owner, other, claim("Foreign premise", "Uncertainty", None)).await;
    workbench(
        owner,
        topic,
        WorkbenchActionWire::RelateClaim {
            claim_id: p,
            related_claim_id: q,
            kind: "Depends on".into(),
        },
    )
    .await;

    // Only the S-08 reads of related members carry candidates, in recorded order.
    for who in [owner, related] {
        let read = view(who, topic).await;
        assert!(read.viewer_related);
        assert_eq!(
            read.premise_candidates
                .iter()
                .map(|candidate| (
                    candidate.claim_id,
                    candidate.claim.as_str(),
                    candidate.state.as_str()
                ))
                .collect::<Vec<_>>(),
            [
                (p, P, "Conditional assumption"),
                (q, Q, "Conditional assumption"),
                (u, U, "Conditional assumption"),
            ]
        );
    }
    let observed = view(observer, topic).await;
    assert!(!observed.viewer_related);
    assert!(observed.premise_candidates.is_empty());
    let observed_json = serde_json::to_string(&observed).expect("observer DTO");
    assert!(!observed_json.contains("premise_candidates"));
    assert!(!observed_json.contains(P));

    // A non-member reads and proposes exactly like a missing topic, with no write.
    let not_found = dioxus::prelude::ServerFnError::new("not found").to_string();
    let version = view(owner, topic).await.topic_version;
    let before = store.event_count();
    for target in [topic, Uuid::now_v7()] {
        assert_eq!(
            with_request_principal(
                Some(actor(outsider)),
                read_topic_agreement(target.to_string())
            )
            .await
            .expect_err("denied or missing")
            .to_string(),
            not_found
        );
        assert_eq!(
            agreement(outsider, target, propose(version, vec![p]))
                .await
                .expect_err("denied or missing write")
                .to_string(),
            not_found
        );
    }
    assert_eq!(store.event_count(), before);

    // Another topic's claim reads exactly like a claim that does not exist.
    let invalid = dioxus::prelude::ServerFnError::new("Choose premises from this topic's claims.")
        .to_string();
    for premise in [foreign, Uuid::now_v7()] {
        assert_eq!(
            agreement(owner, topic, propose(version, vec![premise]))
                .await
                .expect_err("invalid premise")
                .to_string(),
            invalid
        );
    }
    assert_eq!(store.event_count(), before);

    agreement(owner, topic, propose(version, vec![p]))
        .await
        .expect("propose with a premise");
    for (who, reason, audience) in [
        (owner, "SECRET_HOLDER_REASON", "Holder"),
        (related, "Related members may read this", "RelatedMembers"),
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
        .await
        .expect("statement");
    }

    // An unlinked claim's review leaves the topic where it was.
    let claims =
        with_request_principal(Some(actor(owner)), read_topic_workbench(topic.to_string()))
            .await
            .expect("workbench")
            .claims;
    let claim_version = |id: Uuid| {
        claims
            .iter()
            .find(|claim| claim.claim_id == id)
            .expect("claim")
            .version
    };
    let review = |id: Uuid, condition: &str| WorkbenchActionWire::ReviewClaim {
        claim_id: id,
        version: claim_version(id),
        condition: Some(condition.into()),
        state: "Uncertainty".into(),
        evidence: Vec::new(),
        result: "Reviewed again".into(),
    };
    workbench(owner, topic, review(u, "Confirm the noon slot")).await;
    let unlinked = view(owner, topic).await;
    assert_eq!(unlinked.topic_version, version);
    assert!(unlinked
        .decision
        .as_ref()
        .expect("decision")
        .premise_review
        .is_none());

    // A chain claim's state change advances the topic and is read alike.
    workbench(owner, topic, review(q, "Check three team folders")).await;
    let reads = [
        view(owner, topic).await,
        view(related, topic).await,
        view(observer, topic).await,
    ];
    let decision = reads[0].decision.clone().expect("decision");
    assert_eq!(reads[0].topic_version, version + 1);
    assert_eq!(
        decision
            .premises
            .iter()
            .map(|premise| (
                premise.claim_id,
                premise.claim.as_str(),
                premise.state.as_str()
            ))
            .collect::<Vec<_>>(),
        [(p, P, "Conditional assumption")]
    );
    let review = decision.premise_review.clone().expect("premise review");
    assert!(review.review_needed);
    assert_eq!(review.changes.len(), 1);
    assert_eq!(review.changes[0].topic_version, version + 1);
    assert_eq!(review.changes[0].premise_claim_id, p);
    assert_eq!(review.changes[0].path, [P, Q]);
    assert!(review.changes[0]
        .text
        .starts_with("Premise changed — review needed: "));
    for read in &reads {
        let wording = read.decision.as_ref().expect("decision");
        assert_eq!(wording.premises, decision.premises);
        assert_eq!(wording.premise_review, decision.premise_review);
        assert_eq!(
            wording.premise_chain_truncated,
            decision.premise_chain_truncated
        );
    }
    assert!(reads[2].premise_candidates.is_empty());

    // The premise surfaces name no identifier but the topic and its claims,
    // and carry no statement reason or other private text.
    let allowed: BTreeSet<Uuid> = [topic, p, q, u].into();
    for (index, read) in reads.iter().enumerate() {
        let surfaces = serde_json::to_string(&(
            &read.topic_id,
            &read.premise_candidates,
            read.decision
                .as_ref()
                .map(|wording| (&wording.premises, &wording.premise_review)),
        ))
        .expect("premise surfaces");
        assert!(
            uuids(&surfaces).is_subset(&allowed),
            "reader {index}: {surfaces}"
        );
        assert!(!surfaces.contains("SECRET_HOLDER_REASON"));
        assert!(!surfaces.contains("Related members may read this"));
        let whole = serde_json::to_string(read).expect("agreement DTO");
        for id in [owner, related, observer, outsider, foreign] {
            assert!(!whole.contains(&id.to_string()), "reader {index}");
        }
        if index > 0 {
            assert!(!whole.contains("SECRET_HOLDER_REASON"), "reader {index}");
        }
    }
}
