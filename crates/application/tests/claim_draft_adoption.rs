// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Explicit adoption of a private AI claim draft (AD-8): the server verifies the
//! owner's exact proposal and every material the model received, never the
//! model's citations or the evidence the human submits.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use ideapot_application::services::workbench::{
    handle_workbench, handle_workbench_with_adoption, WorkbenchCommandPorts, WorkbenchError,
};
use ideapot_application::testkit::{
    blob_memory::MemoryBlobStore, commit_memory::MemoryCommitPort,
    extraction_stub::StubExtractionPort,
};
use ideapot_application::*;
use ideapot_wire::workbench::*;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};

struct Ids(AtomicU64);
impl IdPort for Ids {
    fn next_event_id(&self) -> ideapot_kernel::hashchain::EventId {
        Uuid::from_u128(
            0x018f_1cd1_5f65_7000_8000_0000_0000_0000
                | u128::from(self.0.fetch_add(1, Ordering::SeqCst)),
        )
    }
    fn next_uuid(&self) -> Uuid {
        Uuid::from_u128(u128::from(self.0.fetch_add(1, Ordering::SeqCst)) + 1000)
    }
}
struct Clock;
impl ClockPort for Clock {
    fn now_millis(&self) -> i64 {
        1_700_000_000_000
    }
    fn freeze(&self) {}
    fn unfreeze(&self) {}
    fn is_frozen(&self) -> bool {
        false
    }
    fn has_window_elapsed(&self, _: i64, _: i64) -> bool {
        false
    }
}
fn principal(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

/// A private AI session committed to the real ledger: the session id; the
/// store is the production session reader.
struct Sessions {
    store: Arc<MemoryCommitPort>,
    session_id: Uuid,
}

struct Fixture {
    store: Arc<MemoryCommitPort>,
    ids: Arc<Ids>,
    owner: Uuid,
    member: Uuid,
    topic: Uuid,
    blobs: MemoryBlobStore,
    extraction: StubExtractionPort,
}
impl Fixture {
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        let ids = Arc::new(Ids(AtomicU64::new(1)));
        let owner = Uuid::from_u128(1);
        let member = Uuid::from_u128(2);
        store.set_handle(owner, "junho");
        store.set_handle(member, "jimin");
        let opened = handle_open_topic(
            store.as_ref(),
            ids.as_ref(),
            &Clock,
            &principal(owner),
            OpenTopicRequest {
                command_id: ids.next_uuid(),
                title: "Topic A".into(),
                purpose: "Initial purpose".into(),
            },
        )
        .await
        .unwrap();
        let topic = opened.topic_id;
        handle_membership(
            store.as_ref(),
            store.clone(),
            ids.as_ref(),
            &Clock,
            &principal(owner),
            MembershipRequest {
                command_id: ids.next_uuid(),
                topic_id: topic,
                member_id: member,
                action: MembershipAction::Admit,
            },
        )
        .await
        .unwrap();
        Self {
            store,
            ids,
            owner,
            member,
            topic,
            blobs: MemoryBlobStore::new(),
            extraction: StubExtractionPort::new(),
        }
    }
    fn ports(&self) -> WorkbenchCommandPorts<'_> {
        WorkbenchCommandPorts {
            commit: self.store.as_ref(),
            reads: self.store.clone(),
            access: self.store.clone(),
            blobs: &self.blobs,
            content_store: self.store.as_ref(),
            extraction: &self.extraction,
            ids: self.ids.as_ref(),
            clock: &Clock,
        }
    }
    fn request(&self, action: WorkbenchActionWire) -> WorkbenchCommandWire {
        WorkbenchCommandWire {
            command_id: self.ids.next_uuid(),
            topic_id: self.topic,
            action,
        }
    }
    async fn material(&self, audience: &str, title: &str) -> Uuid {
        handle_workbench(
            self.ports(),
            &principal(self.owner),
            self.request(WorkbenchActionWire::RegisterMaterial {
                filename: "memo.md".into(),
                title: title.into(),
                body: format!("# {title}\nThe pilot reduced archiving cost."),
                audience: audience.into(),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                attachment: None,
                interpretation: None,
                position: None,
                offline: None,
            }),
        )
        .await
        .unwrap()
        .target_id
    }
    async fn snapshot(&self) -> WorkbenchSnapshot {
        self.store
            .workbench_snapshot(self.topic)
            .await
            .unwrap()
            .unwrap()
    }
    /// A private session owned by `owner` holding one proposal that received
    /// exactly `inputs` (id and title; bodies of their current versions), stored
    /// in the shape the generator writes: request and output JSON sorted by id.
    async fn sessions(&self, proposal_id: Uuid, inputs: &[(Uuid, &str)]) -> (Sessions, ContentRef) {
        let snapshot = self.snapshot().await;
        let mut sorted = inputs.to_vec();
        sorted.sort_by_key(|(id, _)| *id);
        let pins: Vec<_> = sorted
            .iter()
            .map(|(id, _)| serde_json::json!({"material_id": id, "version": 1}))
            .collect();
        // Body is "# {title}\nThe pilot reduced archiving cost."
        let (first, title) = sorted[0];
        let start = "# ".len() + title.len() + "\n".len();
        let excerpt = "The pilot reduced archiving cost.";
        let question = serde_json::json!({"materials": pins}).to_string();
        let answer_json = serde_json::json!({
            "body": "Archiving cost fell during the pilot",
            "citations": [{
                "material_id": first,
                "version": 1,
                "start_byte": start,
                "end_byte": start + excerpt.len(),
                "excerpt": excerpt,
            }],
            "inputs": pins,
            "partial_perspective": {"input_budget": 10, "missing": []},
        })
        .to_string();
        let used_content = sorted
            .iter()
            .map(|(id, _)| {
                snapshot
                    .events
                    .iter()
                    .find_map(|recorded| match &recorded.event {
                        DomainEvent::MaterialRegistered(event) if event.material_id == *id => {
                            Some(event.body.clone())
                        }
                        _ => None,
                    })
                    .unwrap()
            })
            .collect();
        let reference = |n: u128| ContentRef {
            content_id: Uuid::from_u128(0xd000 + n),
            version: 1,
        };
        let question_ref = reference(1);
        let answer = reference(2);
        let session_id = Uuid::from_u128(0xc000);
        let topic = self.store.topic_content(self.topic).await.unwrap().unwrap();
        let owner_principal = principal(self.owner);
        use ideapot_domain::ai_session as domain;
        let mut state = domain::initial_state();
        let record = |event: AiSessionEvent, n: u128| {
            let event = DomainEvent::AiSession(event);
            RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: Uuid::from_u128(0xe000 + n),
                    causation_id: proposal_id,
                    correlation_id: proposal_id,
                    actor: owner_principal.actor.clone(),
                    recorded_at: 1,
                    stream_id: session_id,
                    payload: canonicalize(&event),
                },
                event,
            }
        };
        let mut events = domain::decide_open(domain::OpenAiSession {
            session_id,
            topic_id: self.topic,
            owner_id: self.owner,
            title: topic.title,
            purpose: topic.purpose,
            question_limit: 5,
        })
        .unwrap();
        for event in &events {
            domain::evolve(&mut state, event);
        }
        // The ledger's own admission: the debit precedes the recorded output.
        let admission_events = domain::decide_admit_model_call(
            state.as_ref().unwrap(),
            self.owner,
            Uuid::from_u128(0xca11),
            proposal_id,
            domain::ModelCallKind::ClaimDraftProposal,
            None,
        )
        .unwrap();
        for event in &admission_events {
            domain::evolve(&mut state, event);
        }
        let admitted = domain::AdmittedModelCall::from_events(&admission_events).unwrap();
        events.extend(admission_events);
        let asked = domain::decide_claim_draft(
            state.as_ref().unwrap(),
            domain::AskQuestion {
                session_id,
                owner_id: self.owner,
                question: question_ref.clone(),
                answer: answer.clone(),
                used_content,
                used_event_ids: Vec::new(),
                model_id: "fixture-model".into(),
                assembly_version: "claim-draft-test".into(),
                authorization_position: 0,
                excluded_count: 0,
                excluded_reason: String::new(),
                facilitation_mode: None,
            },
            &admitted,
        )
        .unwrap();
        events.extend(asked);
        let recorded = events
            .into_iter()
            .zip(0u128..)
            .map(|(event, n)| record(event, n))
            .collect();
        self.store
            .commit(CommitBatch {
                topic_guard: None,
                expected_versions: vec![ExpectedStreamVersion {
                    stream_id: session_id,
                    version: 0,
                }],
                events: recorded,
                content_writes: vec![
                    ContentWrite {
                        reference: question_ref,
                        body: question,
                    },
                    ContentWrite {
                        reference: answer.clone(),
                        body: answer_json,
                    },
                ],
                attachment_writes: vec![],
                reservation_judged_at_micros: None,
                idempotency: IdempotencyRecord {
                    key: IdempotencyKey {
                        principal_id: self.owner,
                        command_type: "ClaimDraftFixture".into(),
                        scope_marker: session_id.to_string(),
                        key: proposal_id,
                    },
                    request_digest: [7; 32],
                    result_bytes: Vec::new(),
                },
            })
            .await
            .unwrap();
        (
            Sessions {
                store: self.store.clone(),
                session_id,
            },
            answer,
        )
    }
    async fn adopt(
        &self,
        sessions: &Sessions,
        who: Principal,
        request: WorkbenchCommandWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        handle_workbench_with_adoption(self.ports(), Some(sessions.store.as_ref()), &who, request)
            .await
    }
}

fn adoption(
    session_id: Uuid,
    proposal_id: Uuid,
    body: &str,
    evidence: Vec<MaterialCitationWire>,
) -> WorkbenchActionWire {
    WorkbenchActionWire::AdoptClaimDraft {
        session_id,
        proposal_id,
        claim: ClaimDraftReviewWire {
            body: body.into(),
            form: "Insight".into(),
            state: "Uncertainty".into(),
            evidence,
            condition: None,
            scope: Some("This topic".into()),
            review_result: None,
            interprets: Vec::new(),
        },
    }
}
fn cite(id: Uuid) -> MaterialCitationWire {
    MaterialCitationWire {
        material_id: id,
        version: 1,
    }
}
fn recorded_claims(snapshot: &WorkbenchSnapshot) -> Vec<ClaimRecorded> {
    snapshot
        .events
        .iter()
        .filter_map(|recorded| match &recorded.event {
            DomainEvent::ClaimRecorded(claim) => Some(claim.clone()),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn authorized_adoption_records_the_human_body_with_the_private_origin_once() {
    let f = Fixture::new().await;
    let shared = f.material("Topic members", "Shared memo").await;
    let proposal = Uuid::from_u128(0xa001);
    let (sessions, answer) = f.sessions(proposal, &[(shared, "Shared memo")]).await;
    let session_id = sessions.session_id;
    let request = f.request(adoption(
        session_id,
        proposal,
        "Human reworded claim",
        vec![cite(shared)],
    ));
    let first = f
        .adopt(&sessions, principal(f.owner), request.clone())
        .await
        .unwrap();
    let replay = f
        .adopt(&sessions, principal(f.owner), request)
        .await
        .unwrap();
    assert_eq!(first.target_id, replay.target_id);

    let snapshot = f.snapshot().await;
    let claims = recorded_claims(&snapshot);
    assert_eq!(claims.len(), 1);
    assert_eq!(claims[0].contributor, f.owner);
    assert_eq!(claims[0].proposal_origin, Some(answer));

    let service = TopicWorkbenchService::new(
        f.store.clone(),
        f.store.clone(),
        f.store.clone(),
        Arc::new(Clock),
    );
    let member_view = service.read(f.member, f.topic).await.unwrap();
    assert_eq!(member_view.claims.len(), 1);
    assert_eq!(member_view.claims[0].body, "Human reworded claim");
    assert_eq!(member_view.claims[0].contributor, "junho");
    assert!(member_view.claims[0].ai_proposed);
    let serialized = serde_json::to_string(&member_view).unwrap();
    assert!(!serialized.contains(&session_id.to_string()));
    assert!(!serialized.contains(&proposal.to_string()));
}

#[tokio::test]
async fn a_draft_with_a_private_input_cannot_be_adopted_whatever_the_citations() {
    let f = Fixture::new().await;
    let shared = f.material("Topic members", "Shared memo").await;
    let private = f.material("Only me", "Private memo").await;
    let proposal = Uuid::from_u128(0xa002);
    // The model saw both; the human edits the citations down to the shared one,
    // or to none, and still cannot publish it topic-wide.
    let (sessions, _) = f
        .sessions(
            proposal,
            &[(shared, "Shared memo"), (private, "Private memo")],
        )
        .await;
    let session_id = sessions.session_id;
    for evidence in [vec![cite(shared)], Vec::new()] {
        let refused = f
            .adopt(
                &sessions,
                principal(f.owner),
                f.request(adoption(session_id, proposal, "Edited", evidence)),
            )
            .await;
        assert!(
            matches!(refused, Err(WorkbenchError::Invalid(_))),
            "{refused:?}"
        );
    }
    assert!(recorded_claims(&f.snapshot().await).is_empty());
}

#[tokio::test]
async fn forged_or_unverifiable_adoptions_never_become_a_claim() {
    let f = Fixture::new().await;
    let shared = f.material("Topic members", "Shared memo").await;
    let proposal = Uuid::from_u128(0xa003);
    let (sessions, _) = f.sessions(proposal, &[(shared, "Shared memo")]).await;
    let session_id = sessions.session_id;
    let action = || adoption(session_id, proposal, "Forged", vec![cite(shared)]);

    // Another topic member is not the session owner.
    let other = f
        .adopt(&sessions, principal(f.member), f.request(action()))
        .await;
    assert_eq!(other, Err(WorkbenchError::NotFound));
    // An unknown proposal in the owner's own session.
    let unknown = f
        .adopt(
            &sessions,
            principal(f.owner),
            f.request(adoption(
                session_id,
                Uuid::from_u128(0xa0ff),
                "Forged",
                vec![cite(shared)],
            )),
        )
        .await;
    assert_eq!(unknown, Err(WorkbenchError::NotFound));
    // An unknown session.
    let missing = f
        .adopt(
            &sessions,
            principal(f.owner),
            f.request(adoption(
                Uuid::from_u128(0xc0ff),
                proposal,
                "Forged",
                vec![cite(shared)],
            )),
        )
        .await;
    assert_eq!(missing, Err(WorkbenchError::NotFound));
    // A nonhuman principal.
    let agent = Principal {
        actor: Actor {
            kind: ActorKind::Agent,
            id: f.owner.to_string(),
        },
    };
    let agent = f.adopt(&sessions, agent, f.request(action())).await;
    assert!(matches!(agent, Err(WorkbenchError::Invalid(_))));
    // No private reader: not recovered as a plain claim, by either entry point.
    let without =
        handle_workbench_with_adoption(f.ports(), None, &principal(f.owner), f.request(action()))
            .await;
    assert_eq!(without, Err(WorkbenchError::Unavailable));
    let ordinary = handle_workbench(f.ports(), &principal(f.owner), f.request(action())).await;
    assert_eq!(ordinary, Err(WorkbenchError::Unavailable));

    assert!(recorded_claims(&f.snapshot().await).is_empty());
}
