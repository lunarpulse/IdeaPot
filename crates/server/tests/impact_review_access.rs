// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request-scoped S-09 impact review: who may read it, that every member
//! reads the same rows apart from their own understanding check, that the
//! read carries no identifier but claim and visible material ids and no
//! private text, that Only-me activity and other topics add nothing, and
//! that one read takes one snapshot, one access re-check and each body once.
#![cfg(feature = "server")]

use async_trait::async_trait;
use ideapot_application::{
    handle_membership, handle_open_topic,
    ports::{
        identity::{with_request_principal, RequestIdentity},
        CursorTokenPort,
    },
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        render_stub::StubContentRenderPort,
    },
    AccessReadPort, AttachmentReservation, BlobKey, ContentRef, ContentStorePort,
    MaterialAttachment, MembershipAction, MembershipRequest, OpenTopicRequest, PortError,
    Principal, TopicAccessSnapshot, WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};
use ideapot_web::{
    agreement::{read_topic_agreement, submit_agreement},
    app_state::{init_app_state, AppState},
    execution::register_execution,
    impact::{read_impact_review, read_impact_review_reflected},
    official::officialize_decision,
    understanding::submit_understanding,
    workbench::submit_workbench,
};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire, OfficializeDecisionWire},
    execution::{
        ExecutionStateWire, JudgmentRequestEffectWire, RegisterExecutionWire, ReversibilityWire,
    },
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    workbench::{MaterialCitationWire, WorkbenchActionWire, WorkbenchCommandWire},
    ImpactAgreementOutcomeWire, ImpactCauseKindWire, ImpactReconsiderationWire, ImpactReviewWire,
    ImpactUnderstandingWire, ReconsiderationStatusWire, ReflectedReadWire,
};
use serde::de::IgnoredAny;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
};

const PRIVATE_TITLE: &str = "SECRET_ONLY_ME_TITLE";

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

/// The sorted top-level keys of one serialized JSON object.
fn keys(json: &str) -> Vec<String> {
    serde_json::from_str::<BTreeMap<String, IgnoredAny>>(json)
        .expect("JSON object")
        .into_keys()
        .collect()
}

fn keys_of<T: serde::Serialize>(value: &T) -> Vec<String> {
    keys(&serde_json::to_string(value).expect("DTO"))
}

/// Every hyphenated UUID in a serialized response.
fn uuids(text: &str) -> BTreeSet<Uuid> {
    (0..text.len().saturating_sub(35))
        .filter_map(|start| text.get(start..start + 36))
        .filter_map(|window| Uuid::parse_str(window).ok())
        .collect()
}

/// The read without its clock and the viewer's own checks and own
/// "no change needed" state: what every member must read alike.
fn shared(mut read: ImpactReviewWire) -> String {
    read.read_at_micros = 0;
    for change in &mut read.changes {
        change.my_understanding = None;
    }
    for reconsideration in &mut read.reconsiderations {
        reconsideration.viewer_may_confirm = false;
        reconsideration.viewer_confirmed = false;
    }
    read.scope.viewer_may_raise = false;
    read.scope.viewer_open_objection = None;
    for objection in &mut read.scope.objections {
        objection.viewer_may_judge = false;
    }
    serde_json::to_string(&read).expect("impact DTO")
}

/// The store behind every read port of the app state, counting what each
/// request reads.
struct Counted {
    store: Arc<MemoryCommitPort>,
    snapshots: AtomicUsize,
    access: AtomicUsize,
    gets: Mutex<Vec<ContentRef>>,
}

impl Counted {
    /// (workbench snapshots, topic access snapshots) so far.
    fn reads(&self) -> (usize, usize) {
        (
            self.snapshots.load(Ordering::SeqCst),
            self.access.load(Ordering::SeqCst),
        )
    }

    fn gets_since(&self, start: usize) -> Vec<ContentRef> {
        self.gets.lock().unwrap()[start..].to_vec()
    }

    fn get_count(&self) -> usize {
        self.gets.lock().unwrap().len()
    }
}

#[async_trait]
impl WorkbenchReadPort for Counted {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        self.snapshots.fetch_add(1, Ordering::SeqCst);
        self.store.workbench_snapshot(topic_id).await
    }
}

#[async_trait]
impl AccessReadPort for Counted {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        self.access.fetch_add(1, Ordering::SeqCst);
        self.store.topic_access_snapshot(topic_id).await
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.store.topic_access_snapshots(principal).await
    }
}

#[async_trait]
impl ContentStorePort for Counted {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        self.gets.lock().unwrap().push(reference.clone());
        self.store.get(reference).await
    }

    async fn attachment(
        &self,
        material_id: Uuid,
        version: u64,
    ) -> Result<Option<MaterialAttachment>, PortError> {
        self.store.attachment(material_id, version).await
    }

    async fn reserve_attachment(
        &self,
        reservation: &AttachmentReservation,
    ) -> Result<(), PortError> {
        self.store.reserve_attachment(reservation).await
    }

    async fn claim_expired_reservations(
        &self,
        now_micros: i64,
        limit: u32,
    ) -> Result<Vec<AttachmentReservation>, PortError> {
        self.store
            .claim_expired_reservations(now_micros, limit)
            .await
    }

    async fn finish_reclaim(&self, key: &BlobKey) -> Result<(), PortError> {
        self.store.finish_reclaim(key).await
    }

    async fn reservation(&self, key: &BlobKey) -> Result<Option<AttachmentReservation>, PortError> {
        self.store.reservation(key).await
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

fn revision(material_id: Uuid, version: u64, reason: &str) -> WorkbenchActionWire {
    WorkbenchActionWire::ReviseMaterial {
        material_id,
        version,
        filename: "log.md".into(),
        body: format!("Revision {}", version + 1),
        reason: reason.into(),
        attachment: None,
        interpretation: None,
        position: None,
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

async fn read(who: Uuid, topic: Uuid) -> ImpactReviewWire {
    with_request_principal(Some(actor(who)), read_impact_review(topic.to_string()))
        .await
        .expect("impact review")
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
async fn impact_review_is_read_alike_by_members_and_not_at_all_by_anyone_else() {
    // A owns the topic and is related, B is related, C is a member who is not
    // related and D belongs to nothing.
    let owner = Uuid::from_u128(70);
    let related = Uuid::from_u128(71);
    let observer = Uuid::from_u128(72);
    let outsider = Uuid::from_u128(73);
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
        purpose: "Decide the pilot".into(),
    };
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        open("Impact topic"),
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
        .apply(other, observer, MembershipAction::Admit)
        .await;
    for member in [owner, related] {
        membership
            .apply(
                topic,
                member,
                MembershipAction::Relate {
                    // Every member reads participation reasons (S-02 and S-09).
                    reason: "Runs the pilot".into(),
                },
            )
            .await;
    }
    let counted = Arc::new(Counted {
        store: store.clone(),
        snapshots: AtomicUsize::new(0),
        access: AtomicUsize::new(0),
        gets: Mutex::new(Vec::new()),
    });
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
        topic_content: Some(counted.clone()),
        blob_store: Some(Arc::new(
            ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
        )),
        topic_access: Some(counted.clone()),
        topic_list: None,
        workbench_read: Some(counted.clone()),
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
    let codec = ideapot_adapters::cursor::ChaChaCursorToken::new([1; 32]);
    let not_found = dioxus::prelude::ServerFnError::new("not found").to_string();

    // A Topic members material, a claim citing it and one that does not, the
    // observer's objection, and B's Only-me material.
    let pilot_log = workbench(owner, topic, material("Pilot log", "Topic members")).await;
    let cited = workbench(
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
    let uncited = workbench(
        owner,
        topic,
        claim("Lunch moved to noon", "Uncertainty", vec![]),
    )
    .await;
    workbench(
        observer,
        topic,
        WorkbenchActionWire::RaiseObjection {
            claim_id: cited,
            version: 1,
            cited_evidence: None,
            reason: "Only one team signed up".into(),
        },
    )
    .await;
    let private = workbench(related, topic, material(PRIVATE_TITLE, "Only me")).await;

    // Both related members check their understanding and agree privately; B
    // officializes version 1 and registers an irreversible execution.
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
    with_request_principal(
        Some(actor(related)),
        register_execution(RegisterExecutionWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            official_version: 1,
            name: "Pilot rollout".into(),
            description: "Roll the pilot out to two teams".into(),
            assignee: "jimin".into(),
            reversibility: ReversibilityWire::Irreversible,
        }),
    )
    .await
    .expect("register execution");
    assert_eq!(version(owner, topic).await, t0);

    // Nothing with a recorded cause yet: the empty review, keys fixed.
    let empty = read(observer, topic).await;
    assert!(empty.changes.is_empty());
    assert!(empty.current.is_none());
    let empty_json = serde_json::to_string(&empty).unwrap();
    let top_keys = [
        "changes",
        "current",
        "read_at_micros",
        "schema_version",
        "scope",
        "topic_version",
    ];
    assert_eq!(keys(&empty_json), top_keys);
    assert!(empty_json.contains("\"current\":null"));
    // The participation scope is always present: the related members with
    // their reasons and no objections; only the non-related member may object.
    assert_eq!(
        keys_of(&empty.scope),
        [
            "objections",
            "related",
            "viewer_may_raise",
            "viewer_open_objection"
        ]
    );
    assert_eq!(
        empty
            .scope
            .related
            .iter()
            .map(|member| (member.handle.as_str(), member.reason.as_str()))
            .collect::<Vec<_>>(),
        [("jimin", "Runs the pilot"), ("junho", "Runs the pilot")]
    );
    assert!(empty.scope.objections.is_empty());
    assert!(empty.scope.viewer_may_raise);
    assert_eq!(empty.scope.viewer_open_objection, None);
    assert!(!read(owner, topic).await.scope.viewer_may_raise);

    // The owner revises the Topic members material.
    workbench(owner, topic, revision(pilot_log, 1, "Second team dropped")).await;
    let t = t0 + 1;
    assert_eq!(version(owner, topic).await, t);

    // Unauthenticated callers get the same `not found` from both functions.
    assert_eq!(
        with_request_principal(None, read_impact_review(topic.to_string()))
            .await
            .expect_err("anonymous read")
            .to_string(),
        not_found
    );
    assert_eq!(
        with_request_principal(None, read_impact_review_reflected(topic.to_string(), None))
            .await
            .expect_err("anonymous reflected read")
            .to_string(),
        not_found
    );

    // The outsider cannot tell this topic from a random or malformed one, and
    // denial precedes a pending reflected read.
    let position = store
        .workbench_snapshot(topic)
        .await
        .expect("snapshot")
        .expect("topic")
        .access
        .authorization_position;
    let future = codec
        .encode(ideapot_kernel::LedgerPosition(position.0 + 10))
        .expect("future cursor");
    let before = store.event_count();
    let mut outsider_answers = Vec::new();
    for target in [topic.to_string(), Uuid::now_v7().to_string()] {
        let plain =
            with_request_principal(Some(actor(outsider)), read_impact_review(target.clone()))
                .await
                .expect_err("outsider read")
                .to_string();
        let reflected = with_request_principal(
            Some(actor(outsider)),
            read_impact_review_reflected(target, Some(future.clone())),
        )
        .await
        .expect_err("outsider reflected read")
        .to_string();
        outsider_answers.push((plain, reflected));
    }
    assert_eq!(outsider_answers[0], outsider_answers[1]);
    assert_eq!(outsider_answers[0], (not_found.clone(), not_found.clone()));
    for malformed in ["malformed-topic-id", ""] {
        for who in [outsider, owner] {
            assert_eq!(
                with_request_principal(
                    Some(actor(who)),
                    read_impact_review_reflected(malformed.into(), None)
                )
                .await
                .expect_err("malformed id")
                .to_string(),
                not_found
            );
            assert_eq!(
                with_request_principal(Some(actor(who)), read_impact_review(malformed.into()))
                    .await
                    .expect_err("malformed id")
                    .to_string(),
                not_found
            );
        }
    }
    assert_eq!(store.event_count(), before, "reads write nothing");

    // Every member reads the same rows apart from the read time and their own
    // check; each read takes one snapshot, one access re-check and each body once.
    // The change after official version 1 opened reconsideration 1.
    let mut opened_keys = top_keys.to_vec();
    opened_keys.push("reconsiderations");
    opened_keys.sort_unstable();
    let change_keys = [
        "artifacts",
        "causes",
        "changed_by",
        "claims",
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
        "topic_versions",
    ];
    let allowed: BTreeSet<Uuid> = [cited, uncited, pilot_log].into();
    let mut reads = Vec::new();
    for who in [owner, related, observer] {
        let (snapshots, access) = counted.reads();
        let gets = counted.get_count();
        let review = read(who, topic).await;
        assert_eq!(
            counted.reads(),
            (snapshots + 1, access + 1),
            "reader {who}: one snapshot and one access re-check"
        );
        let bodies = counted.gets_since(gets);
        for (index, reference) in bodies.iter().enumerate() {
            assert!(
                !bodies[..index].contains(reference),
                "reader {who}: {reference:?} read twice"
            );
        }
        let json = serde_json::to_string(&review).expect("impact DTO");
        assert_eq!(keys(&json), opened_keys, "reader {who}");
        assert_eq!(review.schema_version, 1);
        assert_eq!(review.topic_version, t);
        assert_eq!(review.changes.len(), 1, "reader {who}");
        let change = &review.changes[0];
        assert_eq!(keys_of(change), change_keys, "reader {who}");
        assert_eq!(
            keys_of(review.current.as_ref().expect("current state")),
            ["agreement", "official"]
        );
        assert_eq!(
            keys_of(change.decision.as_ref().expect("decision")),
            [
                "before",
                "chain",
                "determined",
                "premise_changes",
                "wording_version"
            ]
        );
        assert_eq!(
            keys_of(&change.decision.as_ref().unwrap().before),
            [
                "agree",
                "agreed_by",
                "outcome",
                "related",
                "topic_version",
                "wording_version"
            ]
        );
        assert_eq!(
            keys_of(change.official.as_ref().expect("official")),
            [
                "current",
                "determined",
                "official_version",
                "reconsideration",
                "replaced_by",
                "topic_version",
                "wording_version"
            ]
        );
        assert_eq!(
            change.official.unwrap().reconsideration,
            Some(ImpactReconsiderationWire {
                reconsideration: 1,
                opened_by_this_change: true,
            }),
            "reader {who}"
        );
        let [reconsideration] = review.reconsiderations.as_slice() else {
            panic!("reader {who}: one reconsideration");
        };
        assert_eq!(reconsideration.status, ReconsiderationStatusWire::Open);
        assert_eq!(reconsideration.official_version, 1);
        assert_eq!(reconsideration.opened_topic_version, t);
        assert_eq!(reconsideration.viewer_may_confirm, who != observer);
        assert_eq!(
            keys_of(&change.claims[0]),
            [
                "claim",
                "claim_id",
                "previous_state",
                "review",
                "role",
                "state"
            ]
        );
        assert_eq!(
            keys_of(&change.objections[0]),
            [
                "claim",
                "claim_id",
                "made_this_change",
                "raised_by",
                "reason",
                "resolution",
                "status"
            ]
        );
        assert_eq!(
            keys_of(&change.executions[0]),
            [
                "assignee",
                "completed",
                "held",
                "judgment_request",
                "name",
                "number",
                "reversibility",
                "round_status",
                "state",
                "treated_as_irreversible"
            ]
        );
        let request = change.executions[0]
            .judgment_request
            .expect("the opening requests a judgment");
        assert_eq!(
            keys_of(&request),
            [
                "effect",
                "official_version",
                "reconsideration",
                "reconsideration_open",
                "requested_at_micros",
                "topic_version",
            ]
        );
        assert_eq!(change.executions[0].state, ExecutionStateWire::Halted);
        assert_eq!(request.effect, JudgmentRequestEffectWire::Halted);
        assert_eq!(request.reconsideration, 1);
        assert_eq!(request.official_version, 1);
        assert_eq!(request.topic_version, t);
        assert!(request.reconsideration_open);
        assert_eq!(
            keys_of(&change.people[0]),
            ["assignee_of", "handle", "owner", "related"]
        );
        // Existing optional fields remain null; absent judgment requests alone are omitted.
        for null in [
            "\"previous_state\":null",
            "\"resolution\":null",
            "\"held\":null",
            "\"replaced_by\":null",
        ] {
            assert!(json.contains(null), "reader {who}: {null}");
        }
        // The only identifiers are this topic's claims and the visible material.
        let found = uuids(&json);
        assert!(found.is_subset(&allowed), "reader {who}: {json}");
        assert!(found.contains(&cited) && found.contains(&pilot_log));
        for id in [owner, related, observer, outsider, topic, private, other] {
            assert!(!json.contains(&id.to_string()), "reader {who}");
        }
        assert!(!json.contains("SECRET_"), "reader {who}: {json}");
        assert_eq!(
            review.scope.viewer_may_raise,
            who == observer,
            "reader {who}"
        );
        assert!(!json.contains("outsider"), "reader {who}");
        reads.push(review);
    }

    let change = &reads[0].changes[0];
    assert_eq!(change.topic_version, t);
    assert_eq!(change.kinds, [ImpactCauseKindWire::MaterialRevised]);
    assert_eq!(change.causes, ["“Pilot log” changed from v1 to v2."]);
    assert_eq!(change.reason.as_deref(), Some("Second team dropped"));
    assert_eq!(change.changed_by.as_deref(), Some("junho"));
    assert_eq!(change.material_id, Some(pilot_log));
    assert_eq!(
        change
            .claims
            .iter()
            .map(|claim| claim.claim_id)
            .collect::<Vec<_>>(),
        [cited]
    );
    assert_eq!(change.objections[0].raised_by, "observer");
    let decision = change.decision.as_ref().unwrap();
    assert!(!decision.determined);
    assert_eq!(
        decision.before.outcome,
        ImpactAgreementOutcomeWire::Agreement
    );
    assert_eq!(decision.before.topic_version, t0);
    assert_eq!(decision.before.agreed_by, ["jimin", "junho"]);
    let official = change.official.unwrap();
    assert_eq!(official.official_version, 1);
    assert!(official.current);
    assert_eq!(change.executions[0].assignee, "jimin");
    assert_eq!(
        change
            .people
            .iter()
            .map(|person| (
                person.handle.as_str(),
                person.owner,
                person.related,
                person.assignee_of.clone()
            ))
            .collect::<Vec<_>>(),
        [
            ("jimin", false, true, vec![1]),
            ("junho", true, true, vec![]),
        ]
    );
    assert_eq!(
        reads[2]
            .current
            .as_ref()
            .unwrap()
            .agreement
            .as_ref()
            .unwrap()
            .outcome,
        ImpactAgreementOutcomeWire::NoAgreement
    );
    // Only the viewer's own check differs.
    let own = Some(ImpactUnderstandingWire {
        checked_at_topic_version: t0,
        checked_again_at_topic_version: None,
    });
    assert_eq!(reads[0].changes[0].my_understanding, own);
    assert_eq!(reads[1].changes[0].my_understanding, own);
    assert_eq!(reads[2].changes[0].my_understanding, None);
    assert!(serde_json::to_string(&reads[2])
        .unwrap()
        .contains("\"my_understanding\":null"));
    let normalized: Vec<String> = reads.into_iter().map(shared).collect();
    assert_eq!(normalized[0], normalized[1]);
    assert_eq!(normalized[0], normalized[2]);

    // The reflected read at the authorization position is the same content.
    let position = store
        .workbench_snapshot(topic)
        .await
        .expect("snapshot")
        .expect("topic")
        .access
        .authorization_position;
    let ready = with_request_principal(
        Some(actor(observer)),
        read_impact_review_reflected(
            topic.to_string(),
            Some(codec.encode(position).expect("cursor")),
        ),
    )
    .await
    .expect("reflected read");
    let ReflectedReadWire::Ready { value, cursor } = ready else {
        panic!("reflected read must be ready at its own position")
    };
    assert_eq!(codec.decode(&cursor).expect("opaque cursor"), position);
    assert_eq!(shared(value), normalized[2]);

    // B's Only-me revision and another topic's change add nothing here.
    workbench(
        related,
        topic,
        revision(private, 1, "SECRET_PRIVATE_REASON"),
    )
    .await;
    assert_eq!(version(owner, topic).await, t);
    let foreign = workbench(owner, other, material("Foreign log", "Topic members")).await;
    workbench(owner, other, revision(foreign, 1, "Foreign reason")).await;
    for (index, who) in [owner, related, observer].into_iter().enumerate() {
        let review = read(who, topic).await;
        assert_eq!(review.changes.len(), 1, "reader {who}");
        let json = serde_json::to_string(&review).unwrap();
        assert!(!json.contains(PRIVATE_TITLE), "reader {who}");
        assert!(!json.contains("SECRET_"), "reader {who}");
        assert!(!json.contains("Foreign"), "reader {who}");
        assert!(!json.contains(&foreign.to_string()), "reader {who}");
        assert_eq!(shared(review), normalized[index], "reader {who}");
    }

    // The outsider still reads nothing.
    assert_eq!(
        with_request_principal(Some(actor(outsider)), read_impact_review(topic.to_string()))
            .await
            .expect_err("outsider read")
            .to_string(),
        not_found
    );
}
