// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request-scoped participation-scope objections: who may object and judge,
//! that a non-member cannot tell a topic from a missing one, that results
//! and the S-09 read carry no identifier, and that every member reads the
//! same participation scope apart from their own permissions.
#![cfg(feature = "server")]

use ideapot_application::{
    handle_membership, handle_open_topic,
    ports::identity::{with_request_principal, RequestIdentity},
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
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
    impact::read_impact_review,
    scope_objection::{judge_scope_objection, raise_scope_objection},
};
use ideapot_wire::{
    ImpactCauseKindWire, ImpactReviewWire, JudgeScopeObjectionWire, RaiseScopeObjectionWire,
    ScopeJudgmentWire, ScopeObjectionResultWire, ScopeObjectionStatusWire, ScopeOutcomeWire,
    ScopePendingWire,
};
use serde::de::IgnoredAny;
use std::{collections::BTreeMap, sync::Arc};

const IMPACT: &str = "My team runs the pilot rollout";
const REASON: &str = "I operate the rollout scripts";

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

/// Any hyphenated UUID, whatever its version.
fn contains_uuid(text: &str) -> bool {
    text.as_bytes().windows(36).any(|window| {
        window.iter().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                *byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
    })
}

/// The server function's error text for `message`.
fn refusal(message: &str) -> String {
    dioxus::prelude::ServerFnError::new(message).to_string()
}

/// The read without its clock and the viewer's own check and permissions:
/// what every member must read alike.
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

fn raise_request(topic_id: Uuid) -> RaiseScopeObjectionWire {
    RaiseScopeObjectionWire {
        command_id: Uuid::now_v7(),
        topic_id,
        impact: IMPACT.into(),
        reason: REASON.into(),
    }
}

fn judge_request(
    topic_id: Uuid,
    objection: u64,
    version: u64,
    judgment: ScopeJudgmentWire,
) -> JudgeScopeObjectionWire {
    JudgeScopeObjectionWire {
        command_id: Uuid::now_v7(),
        topic_id,
        objection,
        version,
        judgment,
        reason: format!("{judgment:?} for the pilot"),
    }
}

async fn raise(
    who: Option<Uuid>,
    request: RaiseScopeObjectionWire,
) -> Result<ScopeObjectionResultWire, String> {
    with_request_principal(who.map(actor), raise_scope_objection(request))
        .await
        .map_err(|error| error.to_string())
}

async fn judge(
    who: Option<Uuid>,
    request: JudgeScopeObjectionWire,
) -> Result<ScopeObjectionResultWire, String> {
    with_request_principal(who.map(actor), judge_scope_objection(request))
        .await
        .map_err(|error| error.to_string())
}

async fn read(who: Uuid, topic: Uuid) -> Result<ImpactReviewWire, String> {
    with_request_principal(Some(actor(who)), read_impact_review(topic.to_string()))
        .await
        .map_err(|error| error.to_string())
}

/// The version of objection `n` in `who`'s read.
async fn objection_version(who: Uuid, topic: Uuid, n: u64) -> u64 {
    read(who, topic)
        .await
        .expect("impact review")
        .scope
        .objections
        .iter()
        .find(|objection| objection.objection == n)
        .expect("listed objection")
        .version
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
async fn participation_objections_are_raised_and_judged_only_by_their_parties_and_read_alike() {
    // A owns the topic and is related, B is related, C and D are members who
    // are not related, and E is a member of another topic only.
    let owner = Uuid::from_u128(80);
    let related = Uuid::from_u128(81);
    let objector = Uuid::from_u128(82);
    let bystander = Uuid::from_u128(83);
    let outsider = Uuid::from_u128(84);
    let store = Arc::new(MemoryCommitPort::default());
    store.set_handle(owner, "junho");
    store.set_handle(related, "jimin");
    store.set_handle(objector, "consultant");
    store.set_handle(bystander, "bystander");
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
        open("Scope topic"),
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
    for member in [related, objector, bystander] {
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
                    reason: "Owns the pilot scope".into(),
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
    let not_found = refusal("not found");
    let start = read(owner, topic).await.expect("impact review");
    let t = start.topic_version;
    assert!(start.scope.objections.is_empty());

    // Unauthenticated callers get `not found` from both commands.
    let before = store.event_count();
    assert_eq!(
        raise(None, raise_request(topic)).await,
        Err(not_found.clone())
    );
    assert_eq!(
        judge(None, judge_request(topic, 1, 2, ScopeJudgmentWire::Accept)).await,
        Err(not_found.clone())
    );

    // A non-member cannot tell this topic from a random one, by command or read.
    let random = Uuid::now_v7();
    for target in [topic, random] {
        assert_eq!(
            raise(Some(outsider), raise_request(target)).await,
            Err(not_found.clone())
        );
        for objection in [1, 9] {
            assert_eq!(
                judge(
                    Some(outsider),
                    judge_request(target, objection, 2, ScopeJudgmentWire::Reject)
                )
                .await,
                Err(not_found.clone())
            );
        }
        assert_eq!(read(outsider, target).await, Err(not_found.clone()));
    }
    assert_eq!(store.event_count(), before, "refusals write nothing");

    // A related member cannot object; a member cannot judge what does not exist.
    assert_eq!(
        raise(Some(related), raise_request(topic)).await,
        Err(refusal("You are already a related member of this topic."))
    );
    assert_eq!(
        judge(
            Some(bystander),
            judge_request(topic, 9, 1, ScopeJudgmentWire::Accept)
        )
        .await,
        Err(refusal("There is no such participation objection."))
    );
    assert_eq!(store.event_count(), before);

    // C objects: the objection and C's own Accept, the topic version unchanged.
    let raised = raise(Some(objector), raise_request(topic))
        .await
        .expect("objection");
    let json = serde_json::to_string(&raised).unwrap();
    assert_eq!(keys(&json), ["cursor", "objection", "outcome", "version"]);
    assert!(!contains_uuid(&json), "{json}");
    assert_eq!((raised.objection, raised.outcome), (1, None));
    assert_eq!(store.event_count(), before + 2);
    assert_eq!(
        raise(Some(objector), raise_request(topic)).await,
        Err(refusal(
            "You already have an open participation objection on this topic."
        ))
    );

    // D is not a party.
    let version = objection_version(objector, topic, 1).await;
    assert_eq!(version, raised.version);
    let counted = store.event_count();
    assert_eq!(
        judge(
            Some(bystander),
            judge_request(topic, 1, version, ScopeJudgmentWire::Accept)
        )
        .await,
        Err(refusal(
            "Only the topic owner, the objector and the related members judge a participation objection."
        ))
    );
    assert_eq!(store.event_count(), counted, "a refusal writes nothing");

    // Every member reads the same participation scope; only their own
    // permissions differ, and nothing carries an identifier.
    let scope_keys = [
        "objections",
        "related",
        "viewer_may_raise",
        "viewer_open_objection",
    ];
    let objection_keys = [
        "impact",
        "objection",
        "objector",
        "parties",
        "pending",
        "raised_at_micros",
        "raised_topic_version",
        "reason",
        "required",
        "resolution",
        "stated",
        "status",
        "version",
        "viewer_may_judge",
    ];
    let mut reads = Vec::new();
    for (who, may_raise, open, may_judge) in [
        (owner, false, None, true),
        (related, false, None, true),
        (objector, false, Some(1), true),
        (bystander, true, None, false),
    ] {
        let review = read(who, topic).await.expect("impact review");
        let json = serde_json::to_string(&review).unwrap();
        assert!(!contains_uuid(&json), "reader {who}: {json}");
        assert!(!json.contains("outsider"), "reader {who}: {json}");
        assert_eq!(review.topic_version, t, "reader {who}");
        assert!(keys(&json).contains(&"scope".to_string()));
        let scope = &review.scope;
        assert_eq!(keys_of(scope), scope_keys, "reader {who}");
        assert_eq!(scope.viewer_may_raise, may_raise, "reader {who}");
        assert_eq!(scope.viewer_open_objection, open, "reader {who}");
        assert_eq!(scope.objections.len(), 1, "reader {who}");
        let objection = &scope.objections[0];
        assert_eq!(keys_of(objection), objection_keys, "reader {who}");
        assert_eq!(objection.viewer_may_judge, may_judge, "reader {who}");
        assert_eq!(objection.objector, "consultant");
        assert_eq!(
            (objection.impact.as_str(), objection.reason.as_str()),
            (IMPACT, REASON)
        );
        assert_eq!(objection.status, ScopeObjectionStatusWire::Reviewing);
        assert_eq!(objection.raised_topic_version, t);
        assert_eq!((objection.stated, objection.required), (1, 3));
        assert_eq!(
            objection
                .parties
                .iter()
                .map(|party| (
                    party.handle.as_str(),
                    party.owner,
                    party.objector,
                    party.related,
                    party.judgment.as_ref().map(|statement| statement.judgment)
                ))
                .collect::<Vec<_>>(),
            [
                ("junho", true, false, true, None),
                (
                    "consultant",
                    false,
                    true,
                    false,
                    Some(ScopeJudgmentWire::Accept)
                ),
                ("jimin", false, false, true, None),
            ]
        );
        assert_eq!(
            keys_of(&objection.parties[0]),
            ["handle", "judgment", "objector", "owner", "related"]
        );
        assert_eq!(
            keys_of(objection.parties[1].judgment.as_ref().unwrap()),
            [
                "judgment",
                "party",
                "reason",
                "stated_at_micros",
                "topic_version"
            ]
        );
        // No list of the other members who are not related exists.
        assert!(!json.contains("bystander"), "reader {who}: {json}");
        reads.push(shared(review));
    }
    for normalized in &reads[1..] {
        assert_eq!(normalized, &reads[0]);
    }

    // A accepts and B rejects: unresolved, the scope unchanged.
    let accepted = judge(
        Some(owner),
        judge_request(topic, 1, version, ScopeJudgmentWire::Accept),
    )
    .await
    .expect("owner judgment");
    assert_eq!(
        keys(&serde_json::to_string(&accepted).unwrap()),
        ["cursor", "objection", "outcome", "version"]
    );
    assert_eq!(accepted.outcome, None);
    let rejected = judge(
        Some(related),
        judge_request(topic, 1, accepted.version, ScopeJudgmentWire::Reject),
    )
    .await
    .expect("related judgment");
    assert_eq!(rejected.outcome, None);
    let review = read(bystander, topic).await.expect("impact review");
    assert_eq!(review.topic_version, t);
    assert_eq!(review.scope.related.len(), 2);
    let objection = &review.scope.objections[0];
    assert_eq!(objection.status, ScopeObjectionStatusWire::Unresolved);
    assert_eq!(objection.pending, Some(ScopePendingWire::Differ));

    // A judgment on a stale version is a conflict and writes nothing.
    let counted = store.event_count();
    assert_eq!(
        judge(
            Some(related),
            judge_request(topic, 1, version, ScopeJudgmentWire::Accept)
        )
        .await,
        Err(refusal(
            "Context changed since you loaded it; reload to compare"
        ))
    );
    assert_eq!(store.event_count(), counted);

    // B accepts too: every party now accepts, and C is a related member in
    // the same commit, two topic versions on.
    let decided = judge(
        Some(related),
        judge_request(topic, 1, rejected.version, ScopeJudgmentWire::Accept),
    )
    .await
    .expect("deciding judgment");
    assert_eq!(decided.outcome, Some(ScopeOutcomeWire::Accepted));
    assert_eq!(
        serde_json::to_string(&decided.outcome).unwrap(),
        "\"accepted\""
    );
    assert_eq!(
        judge(
            Some(owner),
            judge_request(topic, 1, decided.version, ScopeJudgmentWire::Reject)
        )
        .await,
        Err(refusal("This participation objection is already decided."))
    );
    let mut reads = Vec::new();
    for who in [owner, related, objector, bystander] {
        let review = read(who, topic).await.expect("impact review");
        let json = serde_json::to_string(&review).unwrap();
        assert!(!contains_uuid(&json), "reader {who}: {json}");
        assert_eq!(review.topic_version, t + 2, "reader {who}");
        assert_eq!(
            review
                .scope
                .related
                .iter()
                .map(|member| (member.handle.as_str(), member.reason.as_str()))
                .collect::<Vec<_>>(),
            [
                ("consultant", REASON),
                ("jimin", "Owns the pilot scope"),
                ("junho", "Owns the pilot scope"),
            ],
            "reader {who}"
        );
        assert_eq!(review.scope.viewer_may_raise, who == bystander);
        assert_eq!(review.scope.viewer_open_objection, None);
        let objection = &review.scope.objections[0];
        assert_eq!(objection.status, ScopeObjectionStatusWire::Accepted);
        assert!(!objection.viewer_may_judge);
        let resolution = objection.resolution.as_ref().expect("resolution");
        assert_eq!(resolution.outcome, ScopeOutcomeWire::Accepted);
        assert_eq!(resolution.topic_version, t);
        assert_eq!(resolution.related_from_topic_version, Some(t + 2));
        let mut deciders: Vec<&str> = resolution
            .judgments
            .iter()
            .map(|statement| statement.party.as_str())
            .collect();
        deciders.sort_unstable();
        assert_eq!(deciders, ["consultant", "jimin", "junho"]);
        // The acceptance is a change with a recorded cause on S-09.
        let change = review.changes.first().expect("acceptance row");
        assert_eq!(
            change.kinds,
            [ImpactCauseKindWire::ParticipationScopeAccepted]
        );
        assert_eq!(change.scope_objection, Some(1));
        assert_eq!(change.reason.as_deref(), Some(REASON));
        assert_eq!(change.changed_by, None);
        assert_eq!(change.material_id, None);
        reads.push(shared(review));
    }
    for normalized in &reads[1..] {
        assert_eq!(normalized, &reads[0]);
    }

    // The other topic is untouched.
    let foreign = read(outsider, other).await.expect("other impact review");
    assert!(foreign.scope.objections.is_empty());
    assert!(foreign.changes.is_empty());
}
