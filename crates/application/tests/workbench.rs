// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Workbench commands and the authorization-first deterministic read model.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use async_trait::async_trait;
use ideapot_application::testkit::{
    blob_memory::MemoryBlobStore, commit_memory::MemoryCommitPort,
    conformance::persistence::CommitStage, extraction_stub::StubExtractionPort,
};
use ideapot_application::*;
use ideapot_wire::workbench::*;
use ideapot_wire::MessageCodeWire;
use ideapot_wire::OriginalKindWire;
use ideapot_wire::RefusalFieldWire;
use parking_lot::Mutex;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};

struct Ids(AtomicU64);
impl IdPort for Ids {
    fn next_event_id(&self) -> ideapot_kernel::hashchain::EventId {
        // Deterministic v7-shaped fixture id: fixed 48-bit timestamp + counter.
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
                action: MembershipAction::Relate {
                    reason: "Product perspective".into(),
                },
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
    fn service(&self) -> TopicWorkbenchService {
        TopicWorkbenchService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            Arc::new(Clock),
        )
    }
    fn request(&self, action: WorkbenchActionWire) -> WorkbenchCommandWire {
        WorkbenchCommandWire {
            command_id: self.ids.next_uuid(),
            topic_id: self.topic,
            action,
        }
    }
    async fn execute(
        &self,
        who: Uuid,
        action: WorkbenchActionWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        self.retry(who, self.request(action)).await
    }
    async fn retry(
        &self,
        who: Uuid,
        request: WorkbenchCommandWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        handle_workbench(
            ideapot_application::WorkbenchCommandPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                access: self.store.clone(),
                blobs: &self.blobs,
                content_store: self.store.as_ref(),
                extraction: &self.extraction,
                ids: self.ids.as_ref(),
                clock: &Clock,
            },
            &principal(who),
            request,
        )
        .await
    }
    async fn material(&self, audience: &str, title: &str) -> Uuid {
        self.execute(self.owner, material_action(audience, title))
            .await
            .unwrap()
            .target_id
    }
    async fn claim(&self, state: &str, body: &str, evidence: Vec<MaterialCitationWire>) -> Uuid {
        self.execute(self.owner, claim_action(state, body, evidence))
            .await
            .unwrap()
            .target_id
    }
}
fn material_action(audience: &str, title: &str) -> WorkbenchActionWire {
    WorkbenchActionWire::RegisterMaterial {
        filename: "memo.md".into(),
        title: title.into(),
        body: format!("# {title}\nMarkdown body"),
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
fn cite(id: Uuid) -> MaterialCitationWire {
    MaterialCitationWire {
        material_id: id,
        version: 1,
    }
}
fn claim_action(
    state: &str,
    body: &str,
    evidence: Vec<MaterialCitationWire>,
) -> WorkbenchActionWire {
    WorkbenchActionWire::RecordClaim {
        body: body.into(),
        form: "Insight".into(),
        state: state.into(),
        evidence,
        condition: (state == "Conditional assumption").then(|| "Confirm with a pilot".into()),
        scope: Some("This topic".into()),
        review_result: (state == "Verified fact").then(|| "Reviewed source".into()),
        interprets: Vec::new(),
    }
}

#[tokio::test]
async fn shared_material_metadata_and_private_citations_are_filtered_before_content_reads() {
    let f = Fixture::new().await;
    let shared = f.material("Topic members", "Shared memo").await;
    let private = f.material("Only me", "SECRET_PRIVATE_MATERIAL").await;
    let uncited = f.material("Only me", "SECRET_UNCITED").await;
    f.claim(
        "Conditional assumption",
        "Shared assumption",
        vec![cite(private), cite(shared)],
    )
    .await;
    let owner = f.service().read(f.owner, f.topic).await.unwrap();
    let member = f.service().read(f.member, f.topic).await.unwrap();
    assert_eq!(owner.materials.len(), 3);
    assert_eq!(member.materials.len(), 1);
    let material = &member.materials[0];
    assert_eq!(material.contributor, "junho");
    assert_eq!(material.version, 1);
    assert_eq!(material.registered_at_micros, 1_700_000_000_000_000);
    assert_eq!(material.original_location, "Unknown");
    assert_eq!(material.source_revision, "Unknown");
    assert_eq!(material.authored_at_micros, None);
    assert_eq!(member.related_members[0].handle, "jimin");
    assert_eq!(member.related_members[0].reason, "Product perspective");
    assert_eq!(member.claims[0].inaccessible_evidence_count, 1);
    assert_eq!(member.claims[0].evidence, vec![cite(shared)]);
    let serialized = serde_json::to_string(&member).unwrap();
    for forbidden in [
        private.to_string(),
        uncited.to_string(),
        "SECRET_PRIVATE_MATERIAL".into(),
        "SECRET_UNCITED".into(),
    ] {
        assert!(!serialized.contains(&forbidden));
    }
    assert!(serialized.contains("1 cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal"));
    assert!(!serialized.contains("2 cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal"));
    let snapshot = f.store.workbench_snapshot(f.topic).await.unwrap().unwrap();
    let private_refs: Vec<_> = snapshot
        .events
        .iter()
        .filter_map(|recorded| match &recorded.event {
            DomainEvent::MaterialRegistered(e)
                if e.material_id == private || e.material_id == uncited =>
            {
                Some([e.title.content_id, e.body.content_id])
            }
            _ => None,
        })
        .flatten()
        .collect();
    let spy = Arc::new(ContentSpy {
        store: f.store.clone(),
        reads: Mutex::new(Vec::new()),
    });
    TopicWorkbenchService::new(
        f.store.clone(),
        f.store.clone(),
        spy.clone(),
        Arc::new(Clock),
    )
    .read(f.member, f.topic)
    .await
    .unwrap();
    assert!(spy.reads.lock().iter().all(|id| !private_refs.contains(id)));
    assert_eq!(
        f.service().material(f.member, f.topic, private, None).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        f.service()
            .material(f.member, f.topic, Uuid::from_u128(999), None)
            .await,
        Err(WorkbenchError::NotFound)
    );
    let detail = f
        .service()
        .material(f.owner, f.topic, private, None)
        .await
        .unwrap();
    assert!(detail.body.contains("SECRET_PRIVATE_MATERIAL"));
}
struct ContentSpy {
    store: Arc<MemoryCommitPort>,
    reads: Mutex<Vec<Uuid>>,
}
#[async_trait]
impl ContentStorePort for ContentSpy {
    async fn attachment(
        &self,
        material_id: Uuid,
        version: u64,
    ) -> Result<Option<ideapot_application::MaterialAttachment>, PortError> {
        self.store.attachment(material_id, version).await
    }
    async fn reserve_attachment(
        &self,
        reservation: &ideapot_application::AttachmentReservation,
    ) -> Result<(), PortError> {
        self.store.reserve_attachment(reservation).await
    }
    async fn claim_expired_reservations(
        &self,
        now_micros: i64,
        limit: u32,
    ) -> Result<Vec<ideapot_application::AttachmentReservation>, PortError> {
        self.store
            .claim_expired_reservations(now_micros, limit)
            .await
    }
    async fn finish_reclaim(&self, key: &ideapot_application::BlobKey) -> Result<(), PortError> {
        self.store.finish_reclaim(key).await
    }
    async fn reservation(
        &self,
        key: &ideapot_application::BlobKey,
    ) -> Result<Option<ideapot_application::AttachmentReservation>, PortError> {
        self.store.reservation(key).await
    }
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        self.reads.lock().push(reference.content_id);
        self.store.get(reference).await
    }
}

#[tokio::test]
async fn validation_failures_commit_nothing_and_private_missing_or_foreign_targets_are_indistinguishable(
) {
    let f = Fixture::new().await;
    let private = f.material("Only me", "Private").await;
    let mut invalid = vec![material_action("", "No audience")];
    for (filename, body) in [("memo.txt", "text"), ("memo.md", "  ")] {
        invalid.push(WorkbenchActionWire::RegisterMaterial {
            filename: filename.into(),
            title: "Bad input".into(),
            body: body.into(),
            audience: "Topic members".into(),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            attachment: None,
            interpretation: None,
            position: None,
            offline: None,
        });
    }
    invalid.push(claim_action("Verified fact", "No evidence", Vec::new()));
    invalid.push(WorkbenchActionWire::RecordClaim {
        body: "No review".into(),
        form: "Claim".into(),
        state: "Verified fact".into(),
        evidence: vec![cite(private)],
        condition: None,
        scope: None,
        review_result: None,
        interprets: Vec::new(),
    });
    invalid.push(WorkbenchActionWire::RecordClaim {
        body: "No condition".into(),
        form: "Opinion".into(),
        state: "Conditional assumption".into(),
        evidence: Vec::new(),
        condition: None,
        scope: None,
        review_result: None,
        interprets: Vec::new(),
    });
    invalid.push(WorkbenchActionWire::RevisePurpose {
        purpose_version: 1,
        purpose: "New".into(),
        reason: " ".into(),
    });
    for action in invalid {
        let count = f.store.event_count();
        assert!(matches!(
            f.execute(f.owner, action).await,
            Err(WorkbenchError::Invalid(_))
        ));
        assert_eq!(f.store.event_count(), count);
    }
    for evidence in [private, Uuid::from_u128(987)] {
        let count = f.store.event_count();
        assert_eq!(
            f.execute(
                f.member,
                claim_action(
                    "Conditional assumption",
                    "Denied evidence",
                    vec![cite(evidence)]
                )
            )
            .await,
            Err(WorkbenchError::NotFound)
        );
        assert_eq!(f.store.event_count(), count);
    }
    let other = handle_open_topic(
        f.store.as_ref(),
        f.ids.as_ref(),
        &Clock,
        &principal(f.owner),
        OpenTopicRequest {
            command_id: f.ids.next_uuid(),
            title: "Other".into(),
            purpose: "Other purpose".into(),
        },
    )
    .await
    .unwrap();
    let request = WorkbenchCommandWire {
        command_id: f.ids.next_uuid(),
        topic_id: other.topic_id,
        action: claim_action("Uncertainty", "Foreign claim", Vec::new()),
    };
    let foreign = f.retry(f.owner, request).await.unwrap().target_id;
    let own = f.claim("Uncertainty", "Own claim", Vec::new()).await;
    let before = f.store.event_count();
    for related_claim_id in [foreign, Uuid::from_u128(986)] {
        assert_eq!(
            f.execute(
                f.owner,
                WorkbenchActionWire::RelateClaim {
                    claim_id: own,
                    related_claim_id,
                    kind: "Depends on".into()
                }
            )
            .await,
            Err(WorkbenchError::NotFound)
        );
    }
    assert_eq!(f.store.event_count(), before);
}

#[tokio::test]
async fn reviews_preserve_previous_state_actor_time_result_and_reject_if_premise_promotion() {
    let f = Fixture::new().await;
    let evidence = f.material("Topic members", "Evidence").await;
    let conditional = f
        .claim("Conditional assumption", "Pilot succeeds", Vec::new())
        .await;
    f.execute(
        f.member,
        WorkbenchActionWire::ReviewClaim {
            claim_id: conditional,
            version: 1,
            condition: None,
            state: "Verified fact".into(),
            evidence: vec![cite(evidence)],
            result: "Pilot measured and checked".into(),
            interprets: None,
        },
    )
    .await
    .unwrap();
    let premise = f
        .claim("If premise", "If resources were unlimited", Vec::new())
        .await;
    let before = f.store.event_count();
    assert!(matches!(
        f.execute(
            f.owner,
            WorkbenchActionWire::ReviewClaim {
                claim_id: premise,
                version: 1,
                condition: None,
                state: "Verified fact".into(),
                evidence: vec![cite(evidence)],
                result: "Cannot verify a counterfactual".into(),
                interprets: None,
            }
        )
        .await,
        Err(WorkbenchError::Invalid(_))
    ));
    assert_eq!(f.store.event_count(), before);
    let view = f.service().read(f.owner, f.topic).await.unwrap();
    let claim = view
        .claims
        .iter()
        .find(|claim| claim.claim_id == conditional)
        .unwrap();
    assert_eq!(claim.state, "Verified fact");
    assert_eq!(claim.form, "Insight");
    assert_eq!(claim.contributor, "junho");
    let review = claim.review_history.last().unwrap();
    assert_eq!(
        review.previous_state.as_deref(),
        Some("Conditional assumption")
    );
    assert_eq!(review.reviewer, "jimin");
    assert_eq!(review.recorded_at_micros, 1_700_000_000_000_000);
    assert_eq!(review.result.as_deref(), Some("Pilot measured and checked"));
}

#[tokio::test]
async fn deterministic_summary_retains_all_conditions_premise_links_and_unresolved_disputes() {
    let f = Fixture::new().await;
    let shared = f.material("Topic members", "Measured evidence").await;
    f.execute(
        f.owner,
        WorkbenchActionWire::RevisePurpose {
            purpose_version: 1,
            purpose: "Decide safely".into(),
            reason: "Clarified goal".into(),
        },
    )
    .await
    .unwrap();
    f.execute(
        f.owner,
        WorkbenchActionWire::ProposeInvariant {
            statement: "Keep rollback possible".into(),
            source: "Safety policy".into(),
            applicability: "Pilot".into(),
        },
    )
    .await
    .unwrap();
    let fact = f
        .claim("Verified fact", "Observation", vec![cite(shared)])
        .await;
    let conditional = f
        .claim("Conditional assumption", "Pilot scales", Vec::new())
        .await;
    let mut premise_action = claim_action("If premise", "Unlimited budget", Vec::new());
    if let WorkbenchActionWire::RecordClaim { condition, .. } = &mut premise_action {
        *condition = Some("Assume budget for this scenario".into());
    }
    let premise = f.execute(f.owner, premise_action).await.unwrap().target_id;
    let uncertainty = f
        .claim("Uncertainty", "Unknown operating cost", Vec::new())
        .await;
    for target in [conditional, premise] {
        f.execute(
            f.owner,
            WorkbenchActionWire::RelateClaim {
                claim_id: fact,
                related_claim_id: target,
                kind: "Depends on".into(),
            },
        )
        .await
        .unwrap();
    }
    let mut transitive_action =
        claim_action("Conditional assumption", "Load stays bounded", Vec::new());
    if let WorkbenchActionWire::RecordClaim {
        condition, scope, ..
    } = &mut transitive_action
    {
        *condition = Some("Measure peak pilot traffic".into());
        *scope = Some("Pilot traffic only".into());
    }
    let transitive = f
        .execute(f.owner, transitive_action)
        .await
        .unwrap()
        .target_id;
    for (from, to) in [(conditional, transitive), (premise, conditional)] {
        f.execute(
            f.owner,
            WorkbenchActionWire::RelateClaim {
                claim_id: from,
                related_claim_id: to,
                kind: "Depends on".into(),
            },
        )
        .await
        .unwrap();
    }
    let independent_fact = f
        .claim(
            "Verified fact",
            "Independent observation",
            vec![cite(shared)],
        )
        .await;
    for from in [uncertainty, conditional] {
        f.execute(
            f.owner,
            WorkbenchActionWire::RelateClaim {
                claim_id: from,
                related_claim_id: fact,
                kind: "Disputes".into(),
            },
        )
        .await
        .unwrap();
    }
    let before = f.store.event_count();
    for (from, to, kind) in [
        (fact, fact, "Depends on"),
        (fact, conditional, "Depends on"),
    ] {
        assert!(matches!(
            f.execute(
                f.owner,
                WorkbenchActionWire::RelateClaim {
                    claim_id: from,
                    related_claim_id: to,
                    kind: kind.into()
                }
            )
            .await,
            Err(WorkbenchError::Invalid(_))
        ));
    }
    assert_eq!(f.store.event_count(), before);
    let view = f.service().read(f.member, f.topic).await.unwrap();
    assert_eq!(
        view.summary,
        f.service().read(f.member, f.topic).await.unwrap().summary
    );
    assert_eq!(
        view.summary
            .iter()
            .map(|section| section.section)
            .collect::<Vec<_>>(),
        SummarySectionCode::ALL.to_vec()
    );
    let judgment = &view.summary[1].items[0];
    assert!(judgment
        .text
        .contains("depends on an unverified conditional assumption"));
    assert!(judgment
        .text
        .contains("depends on an if-premise (not adopted as true)"));
    assert!(judgment.text.contains("Confirm with a pilot"));
    assert!(judgment.claim_ids.contains(&conditional));
    assert!(judgment.claim_ids.contains(&premise));
    let key_evidence = &view.summary[2].items[0];
    assert_eq!(key_evidence, judgment);
    assert!(key_evidence
        .text
        .contains("depends on an unverified conditional assumption"));
    assert!(key_evidence
        .text
        .contains("depends on an if-premise (not adopted as true)"));
    assert!(key_evidence
        .text
        .contains("condition: Confirm with a pilot"));
    assert!(key_evidence.claim_ids.contains(&conditional));
    assert!(key_evidence.claim_ids.contains(&premise));
    assert_eq!(judgment.text.matches("valid scope: This topic").count(), 3);
    for item in [judgment, key_evidence] {
        assert!(item.text.contains(
            "depends on an unverified conditional assumption: Load stays bounded [Conditional assumption]"
        ));
        assert!(item.text.contains("condition: Measure peak pilot traffic"));
        assert!(item.text.contains("valid scope: Pilot traffic only"));
        assert!(item.claim_ids.contains(&transitive));
    }
    let conditional_judgment = view.summary[1]
        .items
        .iter()
        .find(|item| item.claim_ids.first() == Some(&conditional))
        .unwrap();
    assert!(conditional_judgment.text.starts_with(
        "Pilot scales — Conditional assumption; condition: Confirm with a pilot; valid scope: This topic"
    ));
    let premise_judgment = view.summary[1]
        .items
        .iter()
        .find(|item| item.claim_ids.first() == Some(&premise))
        .unwrap();
    assert!(premise_judgment.text.starts_with(
        "Unlimited budget — If premise (not adopted as true); condition: Assume budget for this scenario"
    ));
    assert!(view.summary[2].items.iter().any(|item| {
        item.claim_ids == vec![independent_fact] && item.text.contains("valid scope: This topic")
    }));
    assert!(view.summary[3]
        .items
        .iter()
        .filter(|item| {
            item.claim_ids.contains(&conditional) || item.claim_ids.contains(&premise)
        })
        .all(|item| item.text.contains("valid scope: This topic")));
    assert!(view.summary[3]
        .items
        .iter()
        .any(|item| item.text.contains("Keep rollback possible — Proposed")));
    assert_eq!(
        view.summary[4]
            .items
            .iter()
            .filter(|item| item.text.contains("— unresolved"))
            .count(),
        2
    );
    assert!(view.summary[4]
        .items
        .iter()
        .any(|item| item.text.contains("Unknown operating cost")));
    assert!(view.summary[4].items.iter().any(|item| {
        item.text == "Unknown operating cost — Uncertainty; valid scope: This topic"
    }));
    assert!(view.summary[4].items.iter().any(|item| {
        item.text == "Unknown operating cost; valid scope: This topic disputes Observation; valid scope: This topic — unresolved"
    }));
}

/// The summary's next actions are only what the topic itself asks for (a
/// conditional assumption to review): no fixed actions, whatever the topic.
/// What to do now is the viewer's attention list (12.25 S2).
#[tokio::test]
async fn the_summary_has_no_fixed_actions() {
    let f = Fixture::new().await;
    let headings = |summary: &[SummarySectionWire]| {
        summary
            .iter()
            .map(|section| section.section)
            .collect::<Vec<_>>()
    };
    let six = SummarySectionCode::ALL;
    // A topic with nothing recorded: the section is there and empty.
    let view = f.service().read(f.member, f.topic).await.unwrap();
    assert_eq!(headings(&view.summary), six);
    assert!(view.summary[5].items.is_empty(), "{:?}", view.summary[5]);
    // Claims that ask for no review add nothing to it.
    f.claim("Uncertainty", "Unknown operating cost", Vec::new())
        .await;
    let view = f.service().read(f.member, f.topic).await.unwrap();
    assert!(view.summary[5].items.is_empty(), "{:?}", view.summary[5]);
    // Positive control: a conditional assumption with its condition is the
    // one item, with its claim link.
    let conditional = f
        .claim("Conditional assumption", "Pilot scales", Vec::new())
        .await;
    let view = f.service().read(f.member, f.topic).await.unwrap();
    assert_eq!(headings(&view.summary), six);
    let texts: Vec<(&str, &[Uuid])> = view.summary[5]
        .items
        .iter()
        .map(|item| (item.text.as_str(), item.claim_ids.as_slice()))
        .collect();
    assert_eq!(
        texts,
        vec![(
            "Review conditional assumption: Pilot scales",
            &[conditional][..]
        )]
    );
    for fixed in ["Register evidence", "Record a claim", "Ask AI privately"] {
        assert!(
            view.summary
                .iter()
                .flat_map(|section| &section.items)
                .all(|item| item.text != fixed),
            "{fixed}"
        );
    }
}

#[tokio::test]
async fn purpose_revisions_preserve_content_identity_and_membership_uses_real_stream_head() {
    let f = Fixture::new().await;
    assert!(f
        .service()
        .read(f.member, f.topic)
        .await
        .unwrap()
        .purpose_change
        .is_none());
    let original = f
        .store
        .events()
        .into_iter()
        .find_map(|recorded| match recorded.event {
            DomainEvent::TopicOpened(event) => Some(event.purpose),
            _ => None,
        })
        .unwrap();
    let request = f.request(WorkbenchActionWire::RevisePurpose {
        purpose_version: 1,
        purpose: "Current purpose v2".into(),
        reason: "New information".into(),
    });
    let first = f.retry(f.owner, request.clone()).await.unwrap();
    let before = f.store.event_count();
    assert_eq!(first, f.retry(f.owner, request.clone()).await.unwrap());
    assert_eq!(before, f.store.event_count());
    let mut changed = request;
    changed.action = WorkbenchActionWire::RevisePurpose {
        purpose_version: 1,
        purpose: "Different".into(),
        reason: "Different".into(),
    };
    assert_eq!(
        f.retry(f.owner, changed).await,
        Err(WorkbenchError::Conflict)
    );
    let revised = f
        .store
        .events()
        .into_iter()
        .find_map(|recorded| match recorded.event {
            DomainEvent::TopicPurposeRevised(event) => Some(event),
            _ => None,
        })
        .unwrap();
    assert_eq!(revised.purpose.content_id, original.content_id);
    assert_eq!(revised.purpose.version, 2);
    assert_eq!(
        f.store.get(&original).await.unwrap().as_deref(),
        Some("Initial purpose")
    );
    assert_eq!(
        f.store.get(&revised.purpose).await.unwrap().as_deref(),
        Some("Current purpose v2")
    );
    let view = f.service().read(f.member, f.topic).await.unwrap();
    let change = view.purpose_change.unwrap();
    assert_eq!(change.reason, "New information");
    assert_eq!(change.changed_by, "junho");
    assert_eq!(change.changed_at_micros, Clock.now_micros());
    handle_membership(
        f.store.as_ref(),
        f.store.clone(),
        f.ids.as_ref(),
        &Clock,
        &principal(f.owner),
        MembershipRequest {
            command_id: f.ids.next_uuid(),
            topic_id: f.topic,
            member_id: Uuid::from_u128(3),
            action: MembershipAction::Admit,
        },
    )
    .await
    .unwrap();
    let snapshot = f
        .store
        .topic_access_snapshot(f.topic)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        snapshot.facts.version,
        f.store
            .events()
            .iter()
            .filter(|recorded| recorded.header.stream_id == f.topic)
            .count() as u64
    );
    let view = f.service().read(f.owner, f.topic).await.unwrap();
    assert_eq!(view.purpose, "Current purpose v2");
    assert_eq!(view.purpose_version, 2);
}

#[tokio::test]
async fn missing_and_denied_topics_return_the_same_read_and_write_errors() {
    let f = Fixture::new().await;
    let outsider = Uuid::from_u128(99);
    let absent = Uuid::from_u128(999);
    assert_eq!(
        f.service().read(outsider, f.topic).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        f.service().read(outsider, absent).await,
        Err(WorkbenchError::NotFound)
    );
    for topic_id in [f.topic, absent] {
        let request = WorkbenchCommandWire {
            command_id: f.ids.next_uuid(),
            topic_id,
            action: material_action("Topic members", "Hidden target"),
        };
        assert_eq!(
            f.retry(outsider, request).await,
            Err(WorkbenchError::NotFound)
        );
    }
}

#[tokio::test]
async fn topic_or_relation_target_changed_after_snapshot_causes_atomic_conflict() {
    for change_target in [false, true] {
        let f = Arc::new(Fixture::new().await);
        let from = f.claim("Uncertainty", "Judgment", Vec::new()).await;
        let to = f.claim("Uncertainty", "Premise", Vec::new()).await;
        let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
        let writer = f.clone();
        let pending = tokio::spawn(async move {
            writer
                .execute(
                    writer.owner,
                    WorkbenchActionWire::RelateClaim {
                        claim_id: from,
                        related_claim_id: to,
                        kind: "Depends on".into(),
                    },
                )
                .await
        });
        hold.wait_held().await;
        if change_target {
            f.execute(
                f.member,
                WorkbenchActionWire::ReviewClaim {
                    claim_id: to,
                    version: 1,
                    condition: None,
                    state: "Uncertainty".into(),
                    evidence: Vec::new(),
                    result: "Still unknown".into(),
                    interprets: None,
                },
            )
            .await
            .unwrap();
        } else {
            f.execute(
                f.member,
                WorkbenchActionWire::RevisePurpose {
                    purpose_version: 1,
                    purpose: "Concurrent goal".into(),
                    reason: "Concurrent change".into(),
                },
            )
            .await
            .unwrap();
        }
        let before = f.store.event_count();
        hold.release();
        assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
        assert_eq!(f.store.event_count(), before);
    }
}

struct AiReader {
    store: Arc<MemoryCommitPort>,
}
#[async_trait]
impl AccessReadPort for AiReader {
    async fn topic_access_snapshot(
        &self,
        topic: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        self.store.topic_access_snapshot(topic).await
    }
    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.store.topic_access_snapshots(principal).await
    }
}
#[async_trait]
impl AiSessionReadPort for AiReader {
    async fn session_facts(
        &self,
        session: Uuid,
    ) -> Result<Option<(AiSessionState, u64)>, PortError> {
        let mut state = None;
        let mut version = 0;
        for recorded in self
            .store
            .events()
            .iter()
            .filter(|recorded| recorded.header.stream_id == session)
        {
            version += 1;
            if let DomainEvent::AiSession(event) = &recorded.event {
                ideapot_domain::ai_session::evolve(&mut state, event);
            }
        }
        Ok(state.map(|state| (state, version)))
    }
    async fn session_content(&self, session: Uuid) -> Result<Option<AiSessionView>, PortError> {
        self.store.session_content(session).await
    }
    async fn session_facts_for_topic(&self, topic: Uuid) -> Result<Vec<(Uuid, Uuid)>, PortError> {
        Ok(self
            .store
            .events()
            .iter()
            .filter_map(|recorded| match &recorded.event {
                DomainEvent::AiSession(AiSessionEvent::SessionOpened {
                    session_id,
                    topic_id,
                    owner_id,
                    ..
                }) if *topic_id == topic => Some((*session_id, *owner_id)),
                _ => None,
            })
            .collect())
    }
    async fn topic_content(&self, topic: Uuid) -> Result<Option<TopicAiContext>, PortError> {
        let mut title = None;
        let mut purpose = None;
        for recorded in self
            .store
            .events()
            .iter()
            .filter(|recorded| recorded.header.stream_id == topic)
        {
            match &recorded.event {
                DomainEvent::TopicOpened(event) => {
                    title = Some(event.title.clone());
                    purpose = Some(event.purpose.clone());
                }
                DomainEvent::TopicPurposeRevised(event) => purpose = Some(event.purpose.clone()),
                _ => {}
            }
        }
        let (Some(title), Some(purpose)) = (title, purpose) else {
            return Ok(None);
        };
        let title_text = self.store.get(&title).await?.ok_or(PortError::NotFound)?;
        let purpose_text = self.store.get(&purpose).await?.ok_or(PortError::NotFound)?;
        Ok(Some(TopicAiContext {
            topic_id: topic,
            reflected_position: self
                .store
                .topic_access_snapshot(topic)
                .await?
                .ok_or(PortError::NotFound)?
                .authorization_position,
            title,
            purpose,
            title_text,
            purpose_text,
        }))
    }
    async fn current_data_processing(
        &self,
        topic_id: Uuid,
        provider: &str,
        purpose: &str,
    ) -> Result<Option<(DataProcessingApprovalSet, LedgerPosition)>, PortError> {
        let mut book = ideapot_application::ApprovalBook::default();
        for (index, recorded) in self.store.events().into_iter().enumerate() {
            book.apply(&recorded.event, LedgerPosition(index as u64 + 1));
        }
        Ok(book
            .key(topic_id, provider, purpose)
            .and_then(|key| key.current())
            .map(|approval| {
                (
                    approval.clone(),
                    LedgerPosition(self.store.event_count() as u64),
                )
            }))
    }
    async fn expert_request_recipient(
        &self,
        session_id: Uuid,
        request_id: Uuid,
    ) -> Result<Option<Uuid>, PortError> {
        self.store
            .expert_request_recipient(session_id, request_id)
            .await
    }
    async fn expert_exchanges_for(
        &self,
        topic_id: Uuid,
        recipient: Uuid,
    ) -> Result<ideapot_application::ParticipantExpertExchanges, PortError> {
        self.store.expert_exchanges_for(topic_id, recipient).await
    }
}
struct CaptureModel(Mutex<Vec<ModelRequest>>);
#[async_trait]
impl ModelPort for CaptureModel {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        self.0.lock().push(request);
        Ok(ModelAnswer {
            claim_draft: None,
            automatic_question: None,
            automatic_review: None,
            automatic_context_check: None,
            expert_suggestion: None,
            evidence: Vec::new(),
            hypotheses: vec!["A hypothesis".into()],
            unknowns: vec!["Still unknown".into()],
            inaccessible_evidence_count: 0,
            partial_perspective: PartialPerspective {
                input_budget: Some(999999),
                missing: vec![MissingPerspective {
                    kind: PerspectiveKind::Uncertainty,
                    target: PerspectiveTarget::Claim {
                        id: Uuid::from_u128(999999),
                    },
                }],
            },
            follow_up: None,
            stale: Vec::new(),
            coverage: Vec::new(),
            key_questions: Vec::new(),
            clarification: None,
        })
    }
}
#[tokio::test]
async fn ai_question_after_purpose_revision_uses_current_content_and_actual_topic_version() {
    let f = Fixture::new().await;
    let reader = AiReader {
        store: f.store.clone(),
    };
    approve_data_processing(
        f.store.as_ref(),
        f.ids.as_ref(),
        &Clock,
        &principal(f.owner),
        ApproveDataProcessing {
            provider: "openai".into(),
            model_id: "gpt-6-luna".into(),
            purpose: "demo".into(),
            store_responses: false,
            hosted_tools: Vec::new(),
            approver_id: f.owner,
            criteria: Default::default(),
            approved_topic_ids: vec![f.topic],
        },
        f.ids.next_uuid(),
    )
    .await
    .unwrap();
    let session = open_ai_session(
        f.store.as_ref(),
        &reader,
        f.ids.as_ref(),
        &Clock,
        &principal(f.owner),
        f.topic,
        Some(10),
    )
    .await
    .unwrap();
    f.execute(
        f.owner,
        WorkbenchActionWire::RevisePurpose {
            purpose_version: 1,
            purpose: "CURRENT_PURPOSE_V2".into(),
            reason: "Clarification".into(),
        },
    )
    .await
    .unwrap();
    let model = CaptureModel(Mutex::new(Vec::new()));
    ask_question(
        &ideapot_application::AiSessionModelPorts {
            commit: f.store.as_ref(),
            reader: &reader,
            workbench: f.store.as_ref(),
            content: f.store.as_ref(),
            model: &model,
            ids: f.ids.as_ref(),
            clock: &Clock,
        },
        &principal(f.owner),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session.session_id,
            command_id: f.ids.next_uuid(),
            question: "What is our purpose?".into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(12000),
        },
    )
    .await
    .unwrap();
    let requests = model.0.lock();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].data.contains("CURRENT_PURPOSE_V2"));
    assert!(!requests[0].data.contains("Initial purpose"));
}

#[tokio::test]
async fn invariant_revision_requires_reason_and_retains_proposed_status() {
    let f = Fixture::new().await;
    let invariant = f
        .execute(
            f.owner,
            WorkbenchActionWire::ProposeInvariant {
                statement: "Keep provenance".into(),
                source: "Policy".into(),
                applicability: "Pilot".into(),
            },
        )
        .await
        .unwrap()
        .target_id;
    assert!(f
        .service()
        .read(f.member, f.topic)
        .await
        .unwrap()
        .invariants[0]
        .latest_change
        .is_none());
    let before = f.store.event_count();
    assert!(matches!(
        f.execute(
            f.owner,
            WorkbenchActionWire::ReviseInvariant {
                invariant_id: invariant,
                version: 1,
                statement: "Keep exact provenance".into(),
                source: "Policy".into(),
                applicability: "All stages".into(),
                reason: " ".into(),
            }
        )
        .await,
        Err(WorkbenchError::Invalid(_))
    ));
    assert_eq!(f.store.event_count(), before);
    f.execute(
        f.member,
        WorkbenchActionWire::ReviseInvariant {
            invariant_id: invariant,
            version: 1,
            statement: "Keep exact provenance".into(),
            source: "Policy".into(),
            applicability: "All stages".into(),
            reason: "Clarify scope".into(),
        },
    )
    .await
    .unwrap();
    let view = f.service().read(f.owner, f.topic).await.unwrap();
    assert_eq!(view.invariants.len(), 1);
    assert_eq!(view.invariants[0].invariant_id, invariant);
    assert_eq!(view.invariants[0].status, "Proposed");
    assert_eq!(view.invariants[0].statement, "Keep exact provenance");
    assert_eq!(view.invariants[0].applicability, "All stages");
    let change = view.invariants[0].latest_change.as_ref().unwrap();
    assert_eq!(change.reason, "Clarify scope");
    assert_eq!(change.changed_by, "jimin");
    assert_eq!(change.changed_at_micros, Clock.now_micros());
    let events = f.store.events();
    let event = events
        .iter()
        .find_map(|recorded| match &recorded.event {
            DomainEvent::TopicInvariantRevised(event) => Some(event),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        f.store.get(&event.reason).await.unwrap().as_deref(),
        Some("Clarify scope")
    );
}

#[tokio::test]
async fn viewed_versions_reject_stale_replacements_and_preserve_receipts() {
    let f = Fixture::new().await;
    let initial = f.service().read(f.owner, f.topic).await.unwrap();
    let revise_purpose = |purpose_version| WorkbenchActionWire::RevisePurpose {
        purpose_version,
        purpose: "Team's current purpose".into(),
        reason: "New information".into(),
    };
    let request = f.request(revise_purpose(initial.purpose_version));
    let result = f.retry(f.owner, request.clone()).await.unwrap();
    let count = f.store.event_count();
    assert_eq!(f.retry(f.owner, request).await.unwrap(), result);
    assert_eq!(f.store.event_count(), count);
    assert_eq!(
        f.execute(f.member, revise_purpose(initial.purpose_version))
            .await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.store.event_count(), count);

    let invariant = f
        .execute(
            f.owner,
            WorkbenchActionWire::ProposeInvariant {
                statement: "Preserve provenance".into(),
                source: "Team".into(),
                applicability: "Pilot".into(),
            },
        )
        .await
        .unwrap()
        .target_id;
    let revise_invariant = |version| WorkbenchActionWire::ReviseInvariant {
        invariant_id: invariant,
        version,
        statement: "Preserve exact provenance".into(),
        source: "Team".into(),
        applicability: "All stages".into(),
        reason: "Clarification".into(),
    };
    f.execute(f.member, revise_invariant(1)).await.unwrap();
    let count = f.store.event_count();
    assert_eq!(
        f.execute(f.owner, revise_invariant(1)).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.store.event_count(), count);
    let view = f.service().read(f.owner, f.topic).await.unwrap();
    assert_eq!(view.purpose_version, initial.purpose_version + 1);
    assert_eq!(view.invariants[0].version, 2);
    f.execute(f.owner, revise_invariant(view.invariants[0].version))
        .await
        .unwrap();
    assert_eq!(
        f.service().read(f.owner, f.topic).await.unwrap().invariants[0].version,
        3
    );
}

#[tokio::test]
async fn review_conditions_are_versioned_without_counting_relations() {
    let f = Fixture::new().await;
    let claim = f.claim("Uncertainty", "Needs investigation", vec![]).await;
    let other = f.claim("Uncertainty", "Other claim", vec![]).await;
    f.execute(
        f.owner,
        WorkbenchActionWire::RelateClaim {
            claim_id: claim,
            related_claim_id: other,
            kind: "Depends on".into(),
        },
    )
    .await
    .unwrap();
    let review = |version, condition| WorkbenchActionWire::ReviewClaim {
        claim_id: claim,
        version,
        state: "Conditional assumption".into(),
        condition,
        evidence: vec![],
        result: "Review recorded".into(),
        interprets: None,
    };
    let before = f.store.event_count();
    assert!(matches!(
        f.execute(f.owner, review(1, None)).await,
        Err(WorkbenchError::Invalid(_))
    ));
    assert_eq!(f.store.event_count(), before);
    f.execute(f.member, review(1, Some("Run pilot".into())))
        .await
        .unwrap();
    let before = f.store.event_count();
    assert_eq!(
        f.execute(f.owner, review(1, Some("Stale condition".into())))
            .await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.store.event_count(), before);
    f.execute(f.owner, review(2, Some("Run extended pilot".into())))
        .await
        .unwrap();
    f.execute(f.member, review(3, None)).await.unwrap();
    let view = f.service().read(f.owner, f.topic).await.unwrap();
    let current = view.claims.iter().find(|c| c.claim_id == claim).unwrap();
    assert_eq!(current.version, 4);
    assert_eq!(current.condition.as_deref(), Some("Run extended pilot"));
    assert_eq!(current.review_history[0].condition, None);
    assert_eq!(
        current.review_history[1].condition.as_deref(),
        Some("Run pilot")
    );
    assert_eq!(
        current.review_history[2].condition.as_deref(),
        Some("Run extended pilot")
    );
    assert_eq!(
        current.review_history[3].condition.as_deref(),
        Some("Run extended pilot")
    );
}

#[tokio::test]
async fn reviews_preserve_inaccessible_citations_and_only_remove_unchecked_readable_evidence() {
    let f = Fixture::new().await;
    let shared = f.material("Topic members", "Shared source").await;
    let private = f.material("Only me", "PRIVATE_RETAINED_SOURCE").await;
    let claim_id = f
        .claim(
            "Conditional assumption",
            "Needs review",
            vec![cite(shared), cite(private)],
        )
        .await;
    let review = |version, evidence| WorkbenchActionWire::ReviewClaim {
        claim_id,
        version,
        condition: None,
        state: "Conditional assumption".into(),
        evidence,
        result: "Condition remains unconfirmed".into(),
        interprets: None,
    };
    f.execute(f.member, review(1, vec![cite(shared)]))
        .await
        .unwrap();
    let owner_view = f.service().read(f.owner, f.topic).await.unwrap();
    assert_eq!(
        owner_view.claims[0].evidence,
        vec![cite(shared), cite(private)]
    );
    f.execute(f.member, review(2, vec![])).await.unwrap();
    let owner_view = f.service().read(f.owner, f.topic).await.unwrap();
    assert_eq!(owner_view.claims[0].evidence, vec![cite(private)]);
    let member_view = f.service().read(f.member, f.topic).await.unwrap();
    assert!(member_view.claims[0].evidence.is_empty());
    assert_eq!(member_view.claims[0].inaccessible_evidence_count, 1);
    let serialized = serde_json::to_string(&member_view).unwrap();
    assert!(!serialized.contains("PRIVATE_RETAINED_SOURCE"));
    assert!(!serialized.contains(&private.to_string()));
    // A hidden citation cannot satisfy the independent readable-evidence requirement.
    let before = f.store.event_count();
    let mut promote = review(3, vec![]);
    if let WorkbenchActionWire::ReviewClaim { state, .. } = &mut promote {
        *state = "Verified fact".into();
    }
    assert!(matches!(
        f.execute(f.member, promote).await,
        Err(WorkbenchError::Invalid(_))
    ));
    assert_eq!(f.store.event_count(), before);
}

async fn perspective_session(f: &Fixture, reader: &AiReader) -> Uuid {
    approve_data_processing(
        f.store.as_ref(),
        f.ids.as_ref(),
        &Clock,
        &principal(f.owner),
        ApproveDataProcessing {
            provider: "openai".into(),
            model_id: "gpt-6-luna".into(),
            purpose: "demo".into(),
            store_responses: false,
            hosted_tools: Vec::new(),
            approver_id: f.owner,
            criteria: Default::default(),
            approved_topic_ids: vec![f.topic],
        },
        f.ids.next_uuid(),
    )
    .await
    .unwrap();
    open_ai_session(
        f.store.as_ref(),
        reader,
        f.ids.as_ref(),
        &Clock,
        &principal(f.owner),
        f.topic,
        Some(10),
    )
    .await
    .unwrap()
    .session_id
}

fn last_perspective_answer(
    f: &Fixture,
) -> (
    ModelAnswer,
    Vec<ContentRef>,
    Vec<ideapot_kernel::hashchain::EventId>,
    String,
) {
    f.store
        .events()
        .iter()
        .rev()
        .find_map(|recorded| match &recorded.event {
            DomainEvent::AiSession(AiSessionEvent::EvidenceUsed {
                output_id,
                used_content,
                used_event_ids,
                assembly_version,
                ..
            }) => Some((
                serde_json::from_str(&f.store.content(output_id).unwrap()).unwrap(),
                used_content.clone(),
                used_event_ids.clone(),
                assembly_version.clone(),
            )),
            _ => None,
        })
        .unwrap()
}

#[tokio::test]
async fn perspective_budget_first_fit_persists_exact_missing_targets_and_retry_receipt() {
    let f = Fixture::new().await;
    let long_body = "OVERSIZED_UNCERTAINTY".repeat(100);
    let uncertainty = f.claim("Uncertainty", &long_body, vec![]).await;
    let condition = f.claim("If premise", "SHORT_IF_PREMISE", vec![]).await;
    let assumption = f
        .claim(
            "Conditional assumption",
            &"LONG_ASSUMPTION".repeat(100),
            vec![],
        )
        .await;
    f.execute(
        f.owner,
        WorkbenchActionWire::RelateClaim {
            claim_id: assumption,
            related_claim_id: condition,
            kind: "Disputes".into(),
        },
    )
    .await
    .unwrap();
    let reader = AiReader {
        store: f.store.clone(),
    };
    let session = perspective_session(&f, &reader).await;
    let model = CaptureModel(Mutex::new(Vec::new()));
    let command = f.ids.next_uuid();
    let first = ask_question(
        &ideapot_application::AiSessionModelPorts {
            commit: f.store.as_ref(),
            reader: &reader,
            workbench: f.store.as_ref(),
            content: f.store.as_ref(),
            model: &model,
            ids: f.ids.as_ref(),
            clock: &Clock,
        },
        &principal(f.owner),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session,
            command_id: command,
            question: "CURRENT_QUESTION".into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(300),
        },
    )
    .await
    .unwrap();
    let before_retry = f.store.event_count();
    let retry = ask_question(
        &ideapot_application::AiSessionModelPorts {
            commit: f.store.as_ref(),
            reader: &reader,
            workbench: f.store.as_ref(),
            content: f.store.as_ref(),
            model: &model,
            ids: f.ids.as_ref(),
            clock: &Clock,
        },
        &principal(f.owner),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session,
            command_id: command,
            question: "CURRENT_QUESTION".into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(12000),
        },
    )
    .await
    .unwrap();
    assert_eq!(first, retry);
    assert_eq!(f.store.event_count(), before_retry);
    assert_eq!(model.0.lock().len(), 1);
    let (answer, used, events, version) = last_perspective_answer(&f);
    assert_eq!(version, "private-question-v8");
    assert_eq!(answer.partial_perspective.input_budget, Some(300));
    assert_eq!(
        answer.partial_perspective.missing,
        vec![
            MissingPerspective {
                kind: PerspectiveKind::Uncertainty,
                target: PerspectiveTarget::Claim { id: uncertainty },
            },
            MissingPerspective {
                kind: PerspectiveKind::Condition,
                target: PerspectiveTarget::Claim { id: assumption },
            },
            MissingPerspective {
                kind: PerspectiveKind::UnresolvedDissent,
                target: PerspectiveTarget::Disputes {
                    from: assumption,
                    to: condition
                },
            },
        ]
    );
    assert_eq!(answer.inaccessible_evidence_count, 0);
    let request = model.0.lock()[0].clone();
    let prompt = &request.data;
    assert!(prompt.contains("사안 제목: Topic A\n"));
    assert!(prompt.contains("SHORT_IF_PREMISE"));
    assert!(prompt.contains("CURRENT_QUESTION"));
    assert!(!prompt.contains(&long_body));
    assert!(!prompt.contains("LONG_ASSUMPTION"));
    assert!(request.instructions.contains("일부 관점이 빠짐"));
    assert!(!prompt.contains("일부 관점이 빠짐"));
    for recorded in f.store.events() {
        if let DomainEvent::ClaimRecorded(claim) = recorded.event {
            if claim.claim_id == condition {
                assert!(used.contains(&claim.body));
                assert!(events.contains(&recorded.header.event_id));
            } else {
                assert!(!used.contains(&claim.body));
                assert!(!events.contains(&recorded.header.event_id));
            }
        }
    }
}

#[tokio::test]
async fn ample_budget_includes_perspectives_and_current_invariant_without_material_bodies() {
    let f = Fixture::new().await;
    let material = f
        .material("Topic members", "MATERIAL_NOT_MODEL_INPUT")
        .await;
    f.claim("Uncertainty", "VISIBLE_UNCERTAINTY", vec![cite(material)])
        .await;
    f.claim("Conditional assumption", "VISIBLE_ASSUMPTION", vec![])
        .await;
    let invariant = f
        .execute(
            f.owner,
            WorkbenchActionWire::ProposeInvariant {
                statement: "OBSOLETE_INVARIANT".into(),
                source: "Policy".into(),
                applicability: "Pilot".into(),
            },
        )
        .await
        .unwrap()
        .target_id;
    f.execute(
        f.owner,
        WorkbenchActionWire::ReviseInvariant {
            invariant_id: invariant,
            version: 1,
            statement: "CURRENT_INVARIANT".into(),
            source: "CURRENT_SOURCE".into(),
            applicability: "CURRENT_SCOPE".into(),
            reason: "Clarification".into(),
        },
    )
    .await
    .unwrap();
    let reader = AiReader {
        store: f.store.clone(),
    };
    let session = perspective_session(&f, &reader).await;
    let model = CaptureModel(Mutex::new(Vec::new()));
    ask_question(
        &ideapot_application::AiSessionModelPorts {
            commit: f.store.as_ref(),
            reader: &reader,
            workbench: f.store.as_ref(),
            content: f.store.as_ref(),
            model: &model,
            ids: f.ids.as_ref(),
            clock: &Clock,
        },
        &principal(f.owner),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session,
            command_id: f.ids.next_uuid(),
            question: "Question".into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(12000),
        },
    )
    .await
    .unwrap();
    let (answer, _, _, version) = last_perspective_answer(&f);
    assert_eq!(answer.partial_perspective.input_budget, Some(12000));
    assert!(answer.partial_perspective.missing.is_empty());
    assert_eq!(version, "private-question-v8");
    let prompt = &model.0.lock()[0].data;
    for text in [
        "VISIBLE_UNCERTAINTY",
        "VISIBLE_ASSUMPTION",
        "CURRENT_INVARIANT",
        "CURRENT_SOURCE",
        "CURRENT_SCOPE",
    ] {
        assert!(prompt.contains(text), "{text}");
    }
    for text in [
        "OBSOLETE_INVARIANT",
        "MATERIAL_NOT_MODEL_INPUT",
        "일부 관점이 빠짐",
    ] {
        assert!(!prompt.contains(text), "{text}");
    }
}

async fn ask_perspectives(f: &Fixture, session: Uuid, model: &CaptureModel, budget: u32) {
    let reader = AiReader {
        store: f.store.clone(),
    };
    ask_question(
        &ideapot_application::AiSessionModelPorts {
            commit: f.store.as_ref(),
            reader: &reader,
            workbench: f.store.as_ref(),
            content: f.store.as_ref(),
            model,
            ids: f.ids.as_ref(),
            clock: &Clock,
        },
        &principal(f.owner),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session,
            command_id: f.ids.next_uuid(),
            question: "Question".into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(budget),
        },
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn reviewed_claims_reach_the_model_with_their_current_state_and_condition() {
    let f = Fixture::new().await;
    let evidence = f.material("Topic members", "Readable evidence").await;
    let assumption = f
        .claim("Conditional assumption", "REVIEWED_ASSUMPTION", vec![])
        .await;
    let promoted = f.claim("Uncertainty", "PROMOTED_TO_FACT", vec![]).await;
    let qualified = f.claim("Uncertainty", "NOW_CONDITIONAL", vec![]).await;
    for (claim_id, state, condition, evidence) in [
        (
            assumption,
            "Conditional assumption",
            Some("LATEST_CONDITION"),
            vec![],
        ),
        (promoted, "Verified fact", None, vec![cite(evidence)]),
        (
            qualified,
            "Conditional assumption",
            Some("NEW_CONDITION"),
            vec![],
        ),
    ] {
        f.execute(
            f.owner,
            WorkbenchActionWire::ReviewClaim {
                claim_id,
                version: 1,
                state: state.into(),
                condition: condition.map(Into::into),
                evidence,
                result: "Reviewed".into(),
                interprets: None,
            },
        )
        .await
        .unwrap();
    }
    let reader = AiReader {
        store: f.store.clone(),
    };
    let session = perspective_session(&f, &reader).await;
    let model = CaptureModel(Mutex::new(Vec::new()));
    ask_perspectives(&f, session, &model, 12000).await;
    let prompt = model.0.lock()[0].data.clone();
    for text in [
        "[조건 · 조건부 가정] REVIEWED_ASSUMPTION / 확인 조건: LATEST_CONDITION / 유효 범위: This topic\n",
        "[조건 · 조건부 가정] NOW_CONDITIONAL / 확인 조건: NEW_CONDITION / 유효 범위: This topic\n",
    ] {
        assert!(prompt.contains(text), "{text}");
    }
    for text in [
        "Confirm with a pilot",
        "[불확실성] NOW_CONDITIONAL",
        "PROMOTED_TO_FACT",
    ] {
        assert!(!prompt.contains(text), "{text}");
    }
    let (_, used, events, _) = last_perspective_answer(&f);
    for recorded in f.store.events() {
        match recorded.event {
            DomainEvent::ClaimRecorded(claim) => {
                assert!(!events.contains(&recorded.header.event_id));
                if claim.claim_id == assumption {
                    assert!(!used.contains(claim.condition.as_ref().unwrap()));
                }
            }
            DomainEvent::ClaimReviewed(review) if review.claim_id == promoted => {
                assert!(!events.contains(&recorded.header.event_id));
            }
            DomainEvent::ClaimReviewed(review) => {
                assert!(events.contains(&recorded.header.event_id));
                assert!(used.contains(review.condition.as_ref().unwrap()));
            }
            _ => {}
        }
    }

    ask_perspectives(&f, session, &model, 1).await;
    let (answer, _, _, _) = last_perspective_answer(&f);
    assert_eq!(
        answer.partial_perspective.missing,
        [assumption, qualified]
            .map(|id| MissingPerspective {
                kind: PerspectiveKind::Condition,
                target: PerspectiveTarget::Claim { id },
            })
            .to_vec()
    );
}

#[tokio::test]
async fn included_dissent_keeps_its_direction_and_endpoint_qualifiers() {
    let f = Fixture::new().await;
    let disputing = f
        .claim("Conditional assumption", "DISPUTING_CLAIM", vec![])
        .await;
    let evidence = f.material("Topic members", "Readable evidence").await;
    let disputed = f.claim("Uncertainty", "DISPUTED_CLAIM", vec![]).await;
    // A verified endpoint has no record of its own; only the dissent conveys its state.
    f.execute(
        f.owner,
        WorkbenchActionWire::ReviewClaim {
            claim_id: disputed,
            version: 1,
            state: "Verified fact".into(),
            condition: None,
            evidence: vec![cite(evidence)],
            result: "Reviewed".into(),
            interprets: None,
        },
    )
    .await
    .unwrap();
    f.execute(
        f.owner,
        WorkbenchActionWire::RelateClaim {
            claim_id: disputing,
            related_claim_id: disputed,
            kind: "Disputes".into(),
        },
    )
    .await
    .unwrap();
    let reader = AiReader {
        store: f.store.clone(),
    };
    let session = perspective_session(&f, &reader).await;
    let model = CaptureModel(Mutex::new(Vec::new()));
    ask_perspectives(&f, session, &model, 12000).await;
    let prompt = model.0.lock()[0].data.clone();
    assert!(prompt.contains(
        "[미해결 이견] \"DISPUTING_CLAIM\" (조건부 가정 / 확인 조건: Confirm with a pilot / 유효 범위: This topic) 이(가) \"DISPUTED_CLAIM\" (검증된 사실 / 유효 범위: This topic) 에 반론한다 (미해결)\n"
    ));
    let (answer, _, events, _) = last_perspective_answer(&f);
    assert!(answer.partial_perspective.missing.is_empty());
    for recorded in f.store.events() {
        let current_state = match &recorded.event {
            DomainEvent::ClaimRelated(_) | DomainEvent::ClaimReviewed(_) => true,
            DomainEvent::ClaimRecorded(claim) => claim.claim_id == disputing,
            _ => continue,
        };
        assert_eq!(
            events.contains(&recorded.header.event_id),
            current_state,
            "{:?}",
            recorded.event
        );
    }
}

#[tokio::test]
async fn missing_and_zero_input_budget_deny_without_provider_commit_or_question_charge() {
    let f = Fixture::new().await;
    let reader = AiReader {
        store: f.store.clone(),
    };
    let session = perspective_session(&f, &reader).await;
    let model = CaptureModel(Mutex::new(Vec::new()));
    let before = f.store.event_count();
    for budget in [None, Some(0)] {
        assert_eq!(
            ask_question(
                &ideapot_application::AiSessionModelPorts {
                    commit: f.store.as_ref(),
                    reader: &reader,
                    workbench: f.store.as_ref(),
                    content: f.store.as_ref(),
                    model: &model,
                    ids: f.ids.as_ref(),
                    clock: &Clock,
                },
                &principal(f.owner),
                ideapot_application::AskQuestionRequest {
                    answer_language: ideapot_application::AnswerLanguage::English,
                    session_id: session,
                    command_id: f.ids.next_uuid(),
                    question: "Preserve this question".into(),
                    objection_id: None,
                    facilitation_mode: None,
                    model_id: "gpt-6-luna",
                    input_budget: budget,
                },
            )
            .await,
            Err(AiSessionCommandError::Denied)
        );
        assert_eq!(f.store.event_count(), before);
        assert_eq!(
            reader
                .session_facts(session)
                .await
                .unwrap()
                .unwrap()
                .0
                .questions_used,
            0
        );
    }
    assert!(model.0.lock().is_empty());
}

#[test]
fn legacy_model_answer_defaults_to_no_partial_perspective() {
    let answer: ModelAnswer =
        serde_json::from_str(r#"{"evidence":[],"hypotheses":[],"unknowns":[]}"#).unwrap();
    assert_eq!(answer.partial_perspective, PartialPerspective::default());
    assert!(answer.follow_up.is_none());
}

#[tokio::test]
async fn history_uses_remaining_budget_and_never_counts_omitted_turns_as_perspectives() {
    let f = Fixture::new().await;
    let reader = AiReader {
        store: f.store.clone(),
    };
    let session = perspective_session(&f, &reader).await;
    let model = CaptureModel(Mutex::new(Vec::new()));
    for (question, budget) in [
        ("OLD_TURN".repeat(200), 12000),
        ("RECENT_TURN".into(), 12000),
        ("CURRENT_TURN".into(), 300),
    ] {
        ask_question(
            &ideapot_application::AiSessionModelPorts {
                commit: f.store.as_ref(),
                reader: &reader,
                workbench: f.store.as_ref(),
                content: f.store.as_ref(),
                model: &model,
                ids: f.ids.as_ref(),
                clock: &Clock,
            },
            &principal(f.owner),
            ideapot_application::AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: session,
                command_id: f.ids.next_uuid(),
                question,
                objection_id: None,
                facilitation_mode: None,
                model_id: "gpt-6-luna",
                input_budget: Some(budget),
            },
        )
        .await
        .unwrap();
    }
    let prompt = model.0.lock()[2].data.clone();
    assert!(prompt.contains("RECENT_TURN"));
    assert!(prompt.contains("CURRENT_TURN"));
    assert!(!prompt.contains("OLD_TURN"));
    assert!(!prompt.contains("partial_perspective"));
    let (answer, used, _, _) = last_perspective_answer(&f);
    assert!(answer.partial_perspective.missing.is_empty());
    let turns = reader
        .session_content(session)
        .await
        .unwrap()
        .unwrap()
        .turns;
    assert!(!used.contains(&turns[0].question_ref));
    assert!(!used.contains(&turns[0].answer_ref));
    assert!(used.contains(&turns[1].question_ref));
    assert!(used.contains(&turns[1].answer_ref));
}

struct StaleWorkbench {
    store: Arc<MemoryCommitPort>,
}
#[async_trait]
impl WorkbenchReadPort for StaleWorkbench {
    async fn workbench_snapshot(
        &self,
        topic: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        let mut snapshot = self.store.workbench_snapshot(topic).await?;
        if let Some(snapshot) = &mut snapshot {
            snapshot.access.facts.version += 1;
        }
        Ok(snapshot)
    }
}

#[tokio::test]
async fn mismatched_workbench_snapshot_version_conflicts_before_provider_or_commit() {
    let f = Fixture::new().await;
    f.claim(
        "Uncertainty",
        "Not safe to send from stale snapshot",
        vec![],
    )
    .await;
    let reader = AiReader {
        store: f.store.clone(),
    };
    let session = perspective_session(&f, &reader).await;
    let workbench = StaleWorkbench {
        store: f.store.clone(),
    };
    let model = CaptureModel(Mutex::new(Vec::new()));
    let before = f.store.event_count();
    assert_eq!(
        ask_question(
            &ideapot_application::AiSessionModelPorts {
                commit: f.store.as_ref(),
                reader: &reader,
                workbench: &workbench,
                content: f.store.as_ref(),
                model: &model,
                ids: f.ids.as_ref(),
                clock: &Clock,
            },
            &principal(f.owner),
            ideapot_application::AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: session,
                command_id: f.ids.next_uuid(),
                question: "Preserved question".into(),
                objection_id: None,
                facilitation_mode: None,
                model_id: "gpt-6-luna",
                input_budget: Some(300),
            },
        )
        .await,
        Err(AiSessionCommandError::Conflict)
    );
    assert!(model.0.lock().is_empty());
    assert_eq!(f.store.event_count(), before);
    assert_eq!(
        reader
            .session_facts(session)
            .await
            .unwrap()
            .unwrap()
            .0
            .questions_used,
        0
    );
}

#[tokio::test]
async fn other_topics_and_other_owners_private_turns_are_not_prompt_or_missing_metadata() {
    let f = Fixture::new().await;
    let reader = AiReader {
        store: f.store.clone(),
    };
    let session = perspective_session(&f, &reader).await;
    let private_material = f
        .execute(
            f.member,
            material_action("Only me", "OTHER_OWNER_PRIVATE_MATERIAL"),
        )
        .await
        .unwrap()
        .target_id;
    let other = handle_open_topic(
        f.store.as_ref(),
        f.ids.as_ref(),
        &Clock,
        &principal(f.member),
        OpenTopicRequest {
            command_id: f.ids.next_uuid(),
            title: "FOREIGN_TOPIC".into(),
            purpose: "FOREIGN_PURPOSE".into(),
        },
    )
    .await
    .unwrap()
    .topic_id;
    let mut request = f.request(claim_action("Uncertainty", "FOREIGN_UNCERTAINTY", vec![]));
    request.topic_id = other;
    f.retry(f.member, request).await.unwrap();
    let member_session = open_ai_session(
        f.store.as_ref(),
        &reader,
        f.ids.as_ref(),
        &Clock,
        &principal(f.member),
        f.topic,
        Some(10),
    )
    .await
    .unwrap();
    let model = CaptureModel(Mutex::new(Vec::new()));
    ask_question(
        &ideapot_application::AiSessionModelPorts {
            commit: f.store.as_ref(),
            reader: &reader,
            workbench: f.store.as_ref(),
            content: f.store.as_ref(),
            model: &model,
            ids: f.ids.as_ref(),
            clock: &Clock,
        },
        &principal(f.member),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: member_session.session_id,
            command_id: f.ids.next_uuid(),
            question: "OTHER_OWNER_PRIVATE_QUESTION".into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(12000),
        },
    )
    .await
    .unwrap();
    ask_question(
        &ideapot_application::AiSessionModelPorts {
            commit: f.store.as_ref(),
            reader: &reader,
            workbench: f.store.as_ref(),
            content: f.store.as_ref(),
            model: &model,
            ids: f.ids.as_ref(),
            clock: &Clock,
        },
        &principal(f.owner),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session,
            command_id: f.ids.next_uuid(),
            question: "Owner question".into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(1),
        },
    )
    .await
    .unwrap();
    let requests = model.0.lock();
    let prompt = &requests[1].data;
    assert!(!prompt.contains("OTHER_OWNER_PRIVATE_MATERIAL"));
    for secret in [
        "FOREIGN_TOPIC",
        "FOREIGN_PURPOSE",
        "FOREIGN_UNCERTAINTY",
        "OTHER_OWNER_PRIVATE_QUESTION",
    ] {
        assert!(!prompt.contains(secret));
    }
    let (answer, _, _, _) = last_perspective_answer(&f);
    assert!(answer.partial_perspective.missing.is_empty());
    assert!(!serde_json::to_string(&answer)
        .unwrap()
        .contains(&private_material.to_string()));
}

/// Injects another topic's claims into the asked topic's snapshot so the
/// assembler receives candidates that AD-8 must deny.
struct ForeignRecordWorkbench {
    store: Arc<MemoryCommitPort>,
    foreign: Uuid,
}
#[async_trait]
impl WorkbenchReadPort for ForeignRecordWorkbench {
    async fn workbench_snapshot(
        &self,
        topic: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        let mut snapshot = self.store.workbench_snapshot(topic).await?;
        if let (Some(snapshot), Some(foreign)) = (
            &mut snapshot,
            self.store.workbench_snapshot(self.foreign).await?,
        ) {
            snapshot.events.extend(
                foreign
                    .events
                    .into_iter()
                    .filter(|recorded| matches!(recorded.event, DomainEvent::ClaimRecorded(_))),
            );
        }
        Ok(snapshot)
    }
}

#[tokio::test]
async fn access_denied_perspective_records_are_skipped_and_only_counted_as_inaccessible_evidence() {
    let f = Fixture::new().await;
    let reader = AiReader {
        store: f.store.clone(),
    };
    let session = perspective_session(&f, &reader).await;
    let foreign = handle_open_topic(
        f.store.as_ref(),
        f.ids.as_ref(),
        &Clock,
        &principal(f.member),
        OpenTopicRequest {
            command_id: f.ids.next_uuid(),
            title: "DENIED_TOPIC".into(),
            purpose: "DENIED_PURPOSE".into(),
        },
    )
    .await
    .unwrap()
    .topic_id;
    let mut request = f.request(claim_action("Uncertainty", "DENIED_UNCERTAINTY", vec![]));
    request.topic_id = foreign;
    f.retry(f.member, request).await.unwrap();
    let workbench = ForeignRecordWorkbench {
        store: f.store.clone(),
        foreign,
    };
    let model = CaptureModel(Mutex::new(Vec::new()));
    // A one-scalar budget would report every allowed record as missing.
    let result = ask_question(
        &ideapot_application::AiSessionModelPorts {
            commit: f.store.as_ref(),
            reader: &reader,
            workbench: &workbench,
            content: f.store.as_ref(),
            model: &model,
            ids: f.ids.as_ref(),
            clock: &Clock,
        },
        &principal(f.owner),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session,
            command_id: f.ids.next_uuid(),
            question: "Owner question".into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(1),
        },
    )
    .await
    .unwrap();
    let prompt = &model.0.lock()[0].data;
    assert!(!prompt.contains("DENIED_UNCERTAINTY"));
    assert!(!prompt.contains("This topic"));
    let answer = result.answer.unwrap();
    assert!(answer.partial_perspective.missing.is_empty());
    // The denied claim's body and scope references are the two inaccessible candidates.
    assert_eq!(answer.inaccessible_evidence_count, 2);
    let (stored, used, _, _) = last_perspective_answer(&f);
    assert_eq!(stored, answer);
    for recorded in f.store.events() {
        if let DomainEvent::ClaimRecorded(claim) = recorded.event {
            assert!(!used.contains(&claim.body));
        }
    }
}

struct StopMaterialShareOnRead {
    store: Arc<MemoryCommitPort>,
    ids: Arc<Ids>,
    owner: Uuid,
    topic: Uuid,
    share: Uuid,
    title: ContentRef,
    stopped: std::sync::atomic::AtomicBool,
}

#[async_trait]
impl ContentStorePort for StopMaterialShareOnRead {
    async fn attachment(
        &self,
        material_id: Uuid,
        version: u64,
    ) -> Result<Option<ideapot_application::MaterialAttachment>, PortError> {
        self.store.attachment(material_id, version).await
    }
    async fn reserve_attachment(
        &self,
        reservation: &ideapot_application::AttachmentReservation,
    ) -> Result<(), PortError> {
        self.store.reserve_attachment(reservation).await
    }
    async fn claim_expired_reservations(
        &self,
        now_micros: i64,
        limit: u32,
    ) -> Result<Vec<ideapot_application::AttachmentReservation>, PortError> {
        self.store
            .claim_expired_reservations(now_micros, limit)
            .await
    }
    async fn finish_reclaim(&self, key: &ideapot_application::BlobKey) -> Result<(), PortError> {
        self.store.finish_reclaim(key).await
    }
    async fn reservation(
        &self,
        key: &ideapot_application::BlobKey,
    ) -> Result<Option<ideapot_application::AttachmentReservation>, PortError> {
        self.store.reservation(key).await
    }
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        if reference == &self.title && !self.stopped.swap(true, Ordering::SeqCst) {
            handle_stop_sharing(
                ideapot_application::StopSharingPorts {
                    commit: self.store.as_ref(),
                    reads: self.store.clone(),
                    ids: self.ids.as_ref(),
                    clock: &Clock,
                },
                &principal(self.owner),
                ideapot_wire::StopSharingWire {
                    command_id: self.ids.next_uuid(),
                    topic_id: self.topic,
                    share_id: self.share,
                },
            )
            .await
            .unwrap();
        }
        self.store.get(reference).await
    }
}

#[tokio::test]
async fn revoked_evidence_during_read_updates_distinct_core_summary_limit() {
    use ideapot_wire::{ShareItemsWire, ShareSelectionWire, SharingPreviewRequestWire};

    let f = Fixture::new().await;
    let material = f.material("Only me", "REVOKED_SOURCE").await;
    f.claim("Uncertainty", "First judgment", vec![cite(material)])
        .await;
    f.claim("Uncertainty", "Second judgment", vec![cite(material)])
        .await;
    let sessions = Arc::new(AiReader {
        store: f.store.clone(),
    });
    let sharing = SharingService::new(f.store.clone(), sessions.clone(), f.store.clone());
    let items = vec![ShareSelectionWire::Material {
        material_id: material,
    }];
    let preview = sharing
        .preview(
            f.owner,
            SharingPreviewRequestWire {
                topic_id: f.topic,
                items: items.clone(),
                recipients: vec![f.member],
            },
        )
        .await
        .unwrap();
    let shares = handle_share_items(
        ideapot_application::ShareItemsPorts {
            commit: f.store.as_ref(),
            reads: f.store.clone(),
            sessions,
            content: f.store.clone(),
            ids: f.ids.as_ref(),
            clock: &Clock,
        },
        &principal(f.owner),
        ShareItemsWire {
            command_id: f.ids.next_uuid(),
            topic_id: f.topic,
            items,
            recipients: vec![f.member],
            expected_versions: preview.expected_versions,
        },
    )
    .await
    .unwrap();
    f.execute(
        f.owner,
        WorkbenchActionWire::WithdrawMaterial {
            material_id: material,
            reason: "The shared original was withdrawn".into(),
        },
    )
    .await
    .unwrap();
    let initial = f.service().read(f.member, f.topic).await.unwrap();
    assert!(initial
        .claims
        .iter()
        .all(|claim| claim.evidence == vec![cite(material)]));
    assert!(initial
        .claims
        .iter()
        .all(|claim| claim.evidence_unavailable_count == 1));
    let title = f
        .store
        .events()
        .iter()
        .find_map(|record| match &record.event {
            DomainEvent::MaterialRegistered(item) if item.material_id == material => {
                Some(item.title.clone())
            }
            _ => None,
        })
        .unwrap();
    let content = Arc::new(StopMaterialShareOnRead {
        store: f.store.clone(),
        ids: f.ids.clone(),
        owner: f.owner,
        topic: f.topic,
        share: shares[0],
        title,
        stopped: std::sync::atomic::AtomicBool::new(false),
    });
    let service = TopicWorkbenchService::new(
        f.store.clone(),
        f.store.clone(),
        content.clone(),
        Arc::new(Clock),
    );
    let view = service.read(f.member, f.topic).await.unwrap();
    assert!(content.stopped.load(Ordering::SeqCst));
    assert!(view.materials.is_empty());
    assert_eq!(view.claims.len(), 2);
    for claim in &view.claims {
        assert!(claim.evidence.is_empty());
        assert_eq!(claim.inaccessible_evidence_count, 1);
        assert_eq!(claim.evidence_unavailable_count, 0);
    }
    let limits = view
        .summary
        .iter()
        .find(|section| section.section == SummarySectionCode::Disagreements)
        .unwrap();
    assert!(limits
        .items
        .iter()
        .any(|item| item.text == "1 cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal"));
    assert!(!serde_json::to_string(&view)
        .unwrap()
        .contains("REVOKED_SOURCE"));
}

const PILOT_PDF: &[u8] = b"%PDF-1.4\n% Pilot PDF\n%%EOF\n";
/// SHA-256 of `PILOT_PDF`, computed independently of the kernel digest.
const PILOT_PDF_SHA256: &str = "52c4ecac29b8c102b3a5c0f574e960718c5b9246aeff9c290ac643d1e829b708";

fn pdf_action(audience: &str, title: &str, blob: BlobRef) -> WorkbenchActionWire {
    WorkbenchActionWire::RegisterMaterial {
        filename: "pilot.pdf".into(),
        title: title.into(),
        body: String::new(),
        audience: audience.into(),
        original_location: None,
        source_revision: None,
        authored_at_micros: None,
        attachment: Some(MaterialAttachmentWire {
            blob,
            media_type: PDF_MEDIA_TYPE.into(),
        }),
        interpretation: None,
        position: None,
        offline: None,
    }
}

impl Fixture {
    /// Uploads like the server route: an owner reservation in the topic
    /// valid for an hour after `Clock`, then the bytes.
    async fn upload(&self, key: u128, bytes: &[u8]) -> BlobRef {
        self.upload_reserved(key, bytes, self.owner, Clock.now_micros() + 3_600_000_000)
            .await
    }
    async fn upload_reserved(
        &self,
        key: u128,
        bytes: &[u8],
        principal_id: Uuid,
        expires_at_micros: i64,
    ) -> BlobRef {
        let key = BlobKey(Uuid::from_u128(key));
        self.store
            .reserve_attachment(&AttachmentReservation {
                key,
                principal_id,
                topic_id: self.topic,
                state: ReservationState::Reserved,
                reserved_at_micros: expires_at_micros - 3_600_000_000,
                expires_at_micros,
                target_material_id: None,
            })
            .await
            .unwrap();
        self.blobs.put(key, bytes.to_vec()).await.unwrap()
    }
    /// Registering `action` fails with `Invalid(message)` and commits nothing.
    async fn rejected(&self, action: WorkbenchActionWire, message: MessageCodeWire) {
        let before = self.store.event_count();
        let materials = self.material_count().await;
        assert_eq!(
            self.execute(self.owner, action).await,
            Err(WorkbenchError::Invalid(message))
        );
        assert_eq!(self.store.event_count(), before);
        assert_eq!(self.material_count().await, materials);
    }
    async fn material_count(&self) -> usize {
        let view = self.service().read(self.owner, self.topic).await.unwrap();
        view.materials.len()
    }
}

#[tokio::test]
async fn pdf_material_records_verified_original_and_unconfirmed_extraction() {
    let f = Fixture::new().await;
    let blob = f.upload(900, PILOT_PDF).await;
    let pdf = f
        .execute(f.owner, pdf_action("Topic members", "Pilot PDF", blob))
        .await
        .unwrap()
        .target_id;
    let view = f.service().read(f.owner, f.topic).await.unwrap();
    let material = view
        .materials
        .iter()
        .find(|material| material.material_id == pdf)
        .unwrap();
    assert_eq!(material.title, "Pilot PDF");
    assert_eq!(material.channel, "PDF");
    assert_eq!(material.digest.as_deref(), Some(PILOT_PDF_SHA256));
    assert_eq!(material.size_bytes, Some(PILOT_PDF.len() as u64));
    assert_eq!(
        material.extraction.as_deref(),
        Some("Extraction unconfirmed")
    );
    assert_eq!(
        material.extraction_reason.as_deref(),
        Some("The original could not be read")
    );
    assert!(material.has_original);
    assert!(material.can_revise);
    let expected = MaterialAttachment {
        channel: InputChannel::Pdf,
        blob,
        media_type: PDF_MEDIA_TYPE.into(),
        extraction: ExtractionState::Unconfirmed,
        extraction_issue: Some(ExtractionIssue::ReadFailed),
    };
    assert_eq!(
        f.store.attachment(pdf, 1).await.unwrap(),
        Some(expected.clone())
    );
    // An unconfirmed original keeps an empty body.
    assert_eq!(
        f.service()
            .material(f.owner, f.topic, pdf, None)
            .await
            .unwrap()
            .body,
        ""
    );
    assert_eq!(
        f.extraction.calls(),
        vec![(InputChannel::Pdf, PILOT_PDF.to_vec())]
    );
    let (attachment, title, bytes) = f
        .service()
        .original(&f.blobs, f.owner, f.topic, pdf, None)
        .await
        .unwrap();
    assert_eq!(attachment, expected);
    assert_eq!(title, "Pilot PDF");
    assert_eq!(bytes, PILOT_PDF);
    // A topic member sees a Topic members PDF; a non-member never does.
    assert_eq!(
        f.service()
            .original(&f.blobs, f.member, f.topic, pdf, None)
            .await
            .unwrap()
            .2,
        PILOT_PDF
    );
    assert_eq!(
        f.service()
            .original(&f.blobs, Uuid::from_u128(77), f.topic, pdf, None)
            .await,
        Err(WorkbenchError::NotFound)
    );
}

#[tokio::test]
async fn only_me_pdf_original_is_not_found_for_other_members() {
    let f = Fixture::new().await;
    let blob = f.upload(901, PILOT_PDF).await;
    let pdf = f
        .execute(f.owner, pdf_action("Only me", "Private PDF", blob))
        .await
        .unwrap()
        .target_id;
    assert_eq!(
        f.service()
            .original(&f.blobs, f.owner, f.topic, pdf, None)
            .await
            .unwrap()
            .2,
        PILOT_PDF
    );
    assert_eq!(
        f.service()
            .original(&f.blobs, f.member, f.topic, pdf, None)
            .await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        f.service()
            .original(&f.blobs, f.member, f.topic, Uuid::from_u128(999), None)
            .await,
        Err(WorkbenchError::NotFound)
    );
}

#[tokio::test]
async fn markdown_material_keeps_markdown_channel_without_original() {
    let f = Fixture::new().await;
    let markdown = f.material("Topic members", "Markdown memo").await;
    let view = f.service().read(f.owner, f.topic).await.unwrap();
    let material = view
        .materials
        .iter()
        .find(|material| material.material_id == markdown)
        .unwrap();
    assert_eq!(material.channel, "Markdown");
    assert!(!material.has_original);
    assert_eq!(material.digest, None);
    assert_eq!(material.size_bytes, None);
    assert_eq!(material.extraction, None);
    assert_eq!(material.extraction_reason, None);
    assert!(material.can_revise);
    assert_eq!(f.store.attachment(markdown, 1).await.unwrap(), None);
    assert!(f.extraction.calls().is_empty());
    assert_eq!(
        f.service()
            .original(&f.blobs, f.owner, f.topic, markdown, None)
            .await,
        Err(WorkbenchError::NotFound)
    );
}

#[tokio::test]
async fn pdf_registration_rejects_unverified_originals_before_commit() {
    let f = Fixture::new().await;
    // Never uploaded.
    f.rejected(
        pdf_action(
            "Topic members",
            "Missing",
            BlobRef::of(BlobKey(Uuid::from_u128(910)), PILOT_PDF),
        ),
        MessageCodeWire::OriginalMissing,
    )
    .await;
    // Stored bytes do not match the reference digest.
    let stored = f.upload(911, PILOT_PDF).await;
    f.rejected(
        pdf_action(
            "Topic members",
            "Wrong digest",
            BlobRef {
                digest: ContentDigest::of(b"%PDF-1.4\n% other\n%%EOF\n"),
                ..stored
            },
        ),
        MessageCodeWire::OriginalDigestMismatch,
    )
    .await;
    // Declared size over the versioned input budget.
    f.rejected(
        pdf_action(
            "Topic members",
            "Too large",
            BlobRef {
                size_bytes: ideapot_application::input_budget::input_budget()
                    .pdf
                    .max_bytes
                    + 1,
                ..stored
            },
        ),
        MessageCodeWire::OriginalTooLarge {
            kind: OriginalKindWire::Pdf,
        },
    )
    .await;
    // Stored bytes without the PDF signature.
    let text = f.upload(912, b"plain text, not a PDF").await;
    f.rejected(
        pdf_action("Topic members", "Not a PDF", text),
        MessageCodeWire::NotOriginalOf {
            kind: OriginalKindWire::Pdf,
        },
    )
    .await;
    // A non-PDF media type.
    f.rejected(
        WorkbenchActionWire::RegisterMaterial {
            filename: "pilot.pdf".into(),
            title: "Wrong media type".into(),
            body: String::new(),
            audience: "Topic members".into(),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            attachment: Some(MaterialAttachmentWire {
                blob: stored,
                media_type: "text/plain".into(),
            }),
            interpretation: None,
            position: None,
            offline: None,
        },
        MessageCodeWire::NotOriginalOf {
            kind: OriginalKindWire::Pdf,
        },
    )
    .await;
}

#[tokio::test]
async fn register_material_requires_matching_filename_and_attachment() {
    let f = Fixture::new().await;
    let blob = f.upload(920, PILOT_PDF).await;
    let register = |filename: &str, attachment: Option<MaterialAttachmentWire>| {
        WorkbenchActionWire::RegisterMaterial {
            filename: filename.into(),
            title: "Input".into(),
            body: "# Body".into(),
            audience: "Topic members".into(),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            attachment,
            interpretation: None,
            position: None,
            offline: None,
        }
    };
    let attachment = MaterialAttachmentWire {
        blob,
        media_type: PDF_MEDIA_TYPE.into(),
    };
    f.rejected(
        register("pilot.pdf", None),
        MessageCodeWire::UploadOriginalFirst {
            kind: OriginalKindWire::Pdf,
        },
    )
    .await;
    f.rejected(
        register("memo.md", Some(attachment.clone())),
        MessageCodeWire::ChooseUploadedOriginal,
    )
    .await;
    f.rejected(
        register("memo.docx", None),
        MessageCodeWire::UploadOriginalFirst {
            kind: OriginalKindWire::Docx,
        },
    )
    .await;
    f.rejected(
        register("memo.png", None),
        MessageCodeWire::UploadOriginalFirst {
            kind: OriginalKindWire::Image,
        },
    )
    .await;
    for filename in ["memo.txt", "sketch.gif", "logo.svg", "photo.heic"] {
        f.rejected(
            register(filename, None),
            MessageCodeWire::ChooseMaterialFile,
        )
        .await;
    }
    f.rejected(
        register("memo.txt", Some(attachment.clone())),
        MessageCodeWire::ChooseMaterialFile,
    )
    .await;
    // Only an image takes an interpretation and position.
    for (filename, attachment) in [("memo.md", None), ("pilot.pdf", Some(attachment))] {
        let mut action = register(filename, attachment);
        if let WorkbenchActionWire::RegisterMaterial { interpretation, .. } = &mut action {
            *interpretation = Some("A reading".into());
        }
        f.rejected(action, MessageCodeWire::ImageOnlyInterpretation)
            .await;
    }
}

#[tokio::test]
async fn pdf_registration_retry_returns_same_material_without_duplicate() {
    let f = Fixture::new().await;
    let blob = f.upload(930, PILOT_PDF).await;
    let request = f.request(pdf_action("Topic members", "Pilot PDF", blob));
    let first = f.retry(f.owner, request.clone()).await.unwrap();
    let count = f.store.event_count();
    let replay = f.retry(f.owner, request).await.unwrap();
    assert_eq!(replay.target_id, first.target_id);
    assert_eq!(f.store.event_count(), count);
    let view = f.service().read(f.owner, f.topic).await.unwrap();
    assert_eq!(
        view.materials
            .iter()
            .filter(|material| material.channel == "PDF")
            .count(),
        1
    );
}

#[tokio::test]
async fn unconfirmed_pdf_material_cannot_be_cited_as_claim_evidence() {
    let f = Fixture::new().await;
    let blob = f.upload(940, PILOT_PDF).await;
    let pdf = f
        .execute(f.owner, pdf_action("Topic members", "Pilot PDF", blob))
        .await
        .unwrap()
        .target_id;
    let before = f.store.event_count();
    assert_eq!(
        f.execute(
            f.owner,
            claim_action("Uncertainty", "Cites the PDF", vec![cite(pdf)])
        )
        .await,
        Err(WorkbenchError::Invalid(
            MessageCodeWire::EvidenceUnconfirmed
        ))
    );
    assert_eq!(f.store.event_count(), before);
}

#[tokio::test]
async fn pdf_registration_commits_its_reservation() {
    let f = Fixture::new().await;
    let blob = f.upload(945, PILOT_PDF).await;
    f.execute(f.owner, pdf_action("Topic members", "Pilot PDF", blob))
        .await
        .unwrap();
    assert_eq!(
        f.store.reservation(&blob.key).await.unwrap().unwrap().state,
        ReservationState::Committed
    );
}

#[tokio::test]
async fn pdf_registration_retry_with_a_new_upload_key_replays_the_original_blob() {
    let f = Fixture::new().await;
    let original = f.upload(950, PILOT_PDF).await;
    let request = f.request(pdf_action("Topic members", "Pilot PDF", original));
    let first = f.retry(f.owner, request.clone()).await.unwrap();
    let count = f.store.event_count();
    // The client lost the answer and re-uploaded the same file.
    let reupload = f.upload(951, PILOT_PDF).await;
    let mut again = request.clone();
    again.action = pdf_action("Topic members", "Pilot PDF", reupload);
    let replay = f.retry(f.owner, again).await.unwrap();
    assert_eq!(replay.target_id, first.target_id);
    assert_eq!(f.store.event_count(), count);
    assert_eq!(
        f.store
            .attachment(first.target_id, 1)
            .await
            .unwrap()
            .map(|attachment| attachment.blob),
        Some(original)
    );
    assert_eq!(
        f.store
            .reservation(&reupload.key)
            .await
            .unwrap()
            .unwrap()
            .state,
        ReservationState::Reserved,
        "the unused upload stays reserved until cleanup reclaims it"
    );
    // A different file under the same command is still a conflict.
    let other = f.upload(952, b"%PDF-1.4\n% other\n%%EOF\n").await;
    let mut different = request;
    different.action = pdf_action("Topic members", "Pilot PDF", other);
    assert_eq!(
        f.retry(f.owner, different).await,
        Err(WorkbenchError::Conflict)
    );
}

#[tokio::test]
async fn pdf_registration_with_a_stale_upload_asks_for_a_new_upload() {
    const EXPIRED: MessageCodeWire = MessageCodeWire::OriginalExpired;
    let f = Fixture::new().await;
    let now = Clock.now_micros();
    let expired = f.upload_reserved(960, PILOT_PDF, f.owner, now).await;
    let foreign = f
        .upload_reserved(961, PILOT_PDF, f.member, now + 3_600_000_000)
        .await;
    let unreserved = f
        .blobs
        .put(BlobKey(Uuid::from_u128(962)), PILOT_PDF.to_vec())
        .await
        .unwrap();
    for blob in [expired, foreign, unreserved] {
        f.rejected(pdf_action("Topic members", "Pilot PDF", blob), EXPIRED)
            .await;
    }
    for blob in [expired, foreign] {
        assert_eq!(
            f.store.reservation(&blob.key).await.unwrap().unwrap().state,
            ReservationState::Reserved
        );
    }
    // Claimed by cleanup but not yet deleted.
    f.store.claim_expired_reservations(now, 100).await.unwrap();
    assert_eq!(
        f.store
            .reservation(&expired.key)
            .await
            .unwrap()
            .unwrap()
            .state,
        ReservationState::Reclaiming
    );
    f.rejected(pdf_action("Topic members", "Pilot PDF", expired), EXPIRED)
        .await;
}

const PILOT_DOCX: &[u8] = b"PK\x03\x04 pilot docx bytes";
const PAGE_TEXT: &str = "[page 1]\nPilot findings\n\n[page 2]\nNext steps";

fn docx_action(title: &str, blob: BlobRef) -> WorkbenchActionWire {
    WorkbenchActionWire::RegisterMaterial {
        filename: "pilot.docx".into(),
        title: title.into(),
        body: String::new(),
        audience: "Topic members".into(),
        original_location: None,
        source_revision: None,
        authored_at_micros: None,
        attachment: Some(MaterialAttachmentWire {
            blob,
            media_type: DOCX_MEDIA_TYPE.into(),
        }),
        interpretation: None,
        position: None,
        offline: None,
    }
}

fn revise_action(
    material_id: Uuid,
    version: u64,
    filename: &str,
    attachment: Option<MaterialAttachmentWire>,
) -> WorkbenchActionWire {
    WorkbenchActionWire::ReviseMaterial {
        material_id,
        version,
        filename: filename.into(),
        body: String::new(),
        reason: "Updated original".into(),
        attachment,
        interpretation: None,
        position: None,
    }
}

fn pdf_upload(blob: BlobRef) -> Option<MaterialAttachmentWire> {
    Some(MaterialAttachmentWire {
        blob,
        media_type: PDF_MEDIA_TYPE.into(),
    })
}

impl Fixture {
    fn material_wire(view: &TopicWorkbenchWire, id: Uuid) -> MaterialWire {
        view.materials
            .iter()
            .find(|material| material.material_id == id)
            .cloned()
            .unwrap()
    }
    async fn extracted_pdf(&self, key: u128, text: &str) -> Uuid {
        self.extraction
            .set_outcome(ExtractionOutcome::Extracted { text: text.into() });
        let blob = self.upload(key, PILOT_PDF).await;
        self.execute(self.owner, pdf_action("Topic members", "Pilot PDF", blob))
            .await
            .unwrap()
            .target_id
    }
}

#[tokio::test]
async fn extracted_pdf_shows_position_marked_body_and_can_be_cited() {
    let f = Fixture::new().await;
    let pdf = f.extracted_pdf(1100, PAGE_TEXT).await;
    let view = f.service().read(f.owner, f.topic).await.unwrap();
    let material = Fixture::material_wire(&view, pdf);
    assert_eq!(material.extraction.as_deref(), Some("Extracted"));
    assert_eq!(material.extraction_reason, None);
    assert!(material.has_original);
    assert_eq!(
        material.versions[0].extraction.as_deref(),
        Some("Extracted")
    );
    assert!(material.versions[0].has_original);
    let detail = f
        .service()
        .material(f.owner, f.topic, pdf, None)
        .await
        .unwrap();
    assert_eq!(detail.body, PAGE_TEXT);
    assert_eq!(
        f.store
            .attachment(pdf, 1)
            .await
            .unwrap()
            .map(|a| (a.extraction, a.extraction_issue)),
        Some((ExtractionState::Extracted, None))
    );
    let claim = f
        .execute(
            f.owner,
            claim_action("Uncertainty", "Cites the extracted PDF", vec![cite(pdf)]),
        )
        .await;
    assert!(claim.is_ok(), "{claim:?}");
}

#[tokio::test]
async fn extracted_text_that_is_blank_stays_unconfirmed() {
    let f = Fixture::new().await;
    let pdf = f.extracted_pdf(1105, "  \n ").await;
    let view = f.service().read(f.owner, f.topic).await.unwrap();
    let material = Fixture::material_wire(&view, pdf);
    assert_eq!(
        material.extraction.as_deref(),
        Some("Extraction unconfirmed")
    );
    assert_eq!(
        material.extraction_reason.as_deref(),
        Some("The document has no paragraph text")
    );
    assert_eq!(
        f.service()
            .material(f.owner, f.topic, pdf, None)
            .await
            .unwrap()
            .body,
        ""
    );
}

#[tokio::test]
async fn docx_material_registers_with_its_channel_and_extraction() {
    let f = Fixture::new().await;
    f.extraction.set_outcome(ExtractionOutcome::Extracted {
        text: "[paragraph 1]\nPilot memo".into(),
    });
    let blob = f.upload(1110, PILOT_DOCX).await;
    let docx = f
        .execute(f.owner, docx_action("Pilot DOCX", blob))
        .await
        .unwrap()
        .target_id;
    let view = f.service().read(f.owner, f.topic).await.unwrap();
    let material = Fixture::material_wire(&view, docx);
    assert_eq!(material.channel, "DOCX");
    assert_eq!(material.extraction.as_deref(), Some("Extracted"));
    assert_eq!(
        f.extraction.calls(),
        vec![(InputChannel::Docx, PILOT_DOCX.to_vec())]
    );
    assert_eq!(
        f.store
            .attachment(docx, 1)
            .await
            .unwrap()
            .map(|a| a.media_type),
        Some(DOCX_MEDIA_TYPE.to_owned())
    );
    let (attachment, _, bytes) = f
        .service()
        .original(&f.blobs, f.member, f.topic, docx, None)
        .await
        .unwrap();
    assert_eq!(attachment.channel, InputChannel::Docx);
    assert_eq!(bytes, PILOT_DOCX);
    assert_eq!(
        f.service()
            .material(f.owner, f.topic, docx, None)
            .await
            .unwrap()
            .body,
        "[paragraph 1]\nPilot memo"
    );
}

#[tokio::test]
async fn docx_registration_rejects_unverified_originals_before_commit() {
    let f = Fixture::new().await;
    let stored = f.upload(1120, PILOT_DOCX).await;
    f.rejected(
        docx_action(
            "Too large",
            BlobRef {
                size_bytes: ideapot_application::input_budget::input_budget()
                    .docx
                    .max_bytes
                    + 1,
                ..stored
            },
        ),
        MessageCodeWire::OriginalTooLarge {
            kind: OriginalKindWire::Docx,
        },
    )
    .await;
    let not_zip = f.upload(1121, b"plain text named .docx").await;
    f.rejected(
        docx_action("Not a DOCX", not_zip),
        MessageCodeWire::NotOriginalOf {
            kind: OriginalKindWire::Docx,
        },
    )
    .await;
    f.rejected(
        WorkbenchActionWire::RegisterMaterial {
            filename: "pilot.docx".into(),
            title: "PDF media type".into(),
            body: String::new(),
            audience: "Topic members".into(),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            attachment: pdf_upload(stored),
            interpretation: None,
            position: None,
            offline: None,
        },
        MessageCodeWire::NotOriginalOf {
            kind: OriginalKindWire::Docx,
        },
    )
    .await;
    assert!(f.extraction.calls().is_empty());
}

#[tokio::test]
async fn pdf_revision_re_extracts_and_keeps_the_previous_version_evidence_and_original() {
    let f = Fixture::new().await;
    let pdf = f.extracted_pdf(1130, PAGE_TEXT).await;
    let first_claim = f
        .execute(
            f.owner,
            claim_action("Uncertainty", "Cites v1", vec![cite(pdf)]),
        )
        .await
        .unwrap()
        .target_id;
    let before = f
        .service()
        .read(f.owner, f.topic)
        .await
        .unwrap()
        .topic_version;
    const V2: &[u8] = b"%PDF-1.7\n% scanned v2\n%%EOF\n";
    f.extraction.set_outcome(ExtractionOutcome::Unconfirmed {
        reason: ExtractionIssue::PageWithoutText,
    });
    let blob = f.upload(1131, V2).await;
    let revised = f
        .execute(
            f.owner,
            revise_action(pdf, 1, "pilot-v2.pdf", pdf_upload(blob)),
        )
        .await
        .unwrap();
    assert_eq!(revised.target_id, pdf);
    assert_eq!(
        f.extraction.calls().last(),
        Some(&(InputChannel::Pdf, V2.to_vec()))
    );
    assert_eq!(
        f.store.reservation(&blob.key).await.unwrap().unwrap().state,
        ReservationState::Committed
    );
    let view = f.service().read(f.owner, f.topic).await.unwrap();
    // The revision advances the shared context like a Markdown revision.
    assert_eq!(view.topic_version, before + 1);
    let material = Fixture::material_wire(&view, pdf);
    assert_eq!(material.version, 2);
    assert_eq!(
        material.extraction.as_deref(),
        Some("Extraction unconfirmed")
    );
    assert_eq!(
        material.extraction_reason.as_deref(),
        Some("A page has no extractable text")
    );
    assert_eq!(material.size_bytes, Some(V2.len() as u64));
    assert_eq!(material.versions.len(), 2);
    assert_eq!(
        material.versions[0].extraction.as_deref(),
        Some("Extracted")
    );
    assert_eq!(
        material.versions[1].extraction.as_deref(),
        Some("Extraction unconfirmed")
    );
    assert!(material.versions.iter().all(|version| version.has_original));
    // Version-scoped attachment rows; the first original is untouched.
    assert_eq!(
        f.store
            .attachment(pdf, 1)
            .await
            .unwrap()
            .map(|a| a.extraction),
        Some(ExtractionState::Extracted)
    );
    assert_eq!(
        f.store.attachment(pdf, 2).await.unwrap().map(|a| a.blob),
        Some(blob)
    );
    // Default original is the current version; v1 still opens.
    let service = f.service();
    assert_eq!(
        service
            .original(&f.blobs, f.owner, f.topic, pdf, None)
            .await
            .unwrap()
            .2,
        V2
    );
    assert_eq!(
        service
            .original(&f.blobs, f.member, f.topic, pdf, Some(1))
            .await
            .unwrap()
            .2,
        PILOT_PDF
    );
    assert_eq!(
        service
            .original(&f.blobs, f.owner, f.topic, pdf, Some(3))
            .await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        service
            .material(f.owner, f.topic, pdf, Some(1))
            .await
            .unwrap()
            .body,
        PAGE_TEXT
    );
    assert_eq!(
        service
            .material(f.owner, f.topic, pdf, None)
            .await
            .unwrap()
            .body,
        ""
    );
    // The v1 citation stays valid evidence; citing the unconfirmed v2 is refused.
    let claim = view
        .claims
        .iter()
        .find(|claim| claim.claim_id == first_claim)
        .unwrap();
    assert_eq!(
        claim.evidence,
        vec![MaterialCitationWire {
            material_id: pdf,
            version: 1
        }]
    );
    let before = f.store.event_count();
    assert_eq!(
        f.execute(
            f.owner,
            claim_action(
                "Uncertainty",
                "Cites v2",
                vec![MaterialCitationWire {
                    material_id: pdf,
                    version: 2
                }]
            )
        )
        .await,
        Err(WorkbenchError::Invalid(
            MessageCodeWire::EvidenceUnconfirmed
        ))
    );
    assert_eq!(f.store.event_count(), before);
}

#[tokio::test]
async fn non_markdown_revision_keeps_its_channel() {
    let f = Fixture::new().await;
    let pdf = f.extracted_pdf(1140, PAGE_TEXT).await;
    let docx_blob = f.upload(1141, PILOT_DOCX).await;
    let docx_upload = Some(MaterialAttachmentWire {
        blob: docx_blob,
        media_type: DOCX_MEDIA_TYPE.into(),
    });
    f.rejected(
        revise_action(pdf, 1, "pilot.docx", docx_upload.clone()),
        MessageCodeWire::ChooseOriginalOf {
            kind: OriginalKindWire::Pdf,
        },
    )
    .await;
    f.rejected(
        revise_action(pdf, 1, "pilot.md", None),
        MessageCodeWire::ChooseOriginalOf {
            kind: OriginalKindWire::Pdf,
        },
    )
    .await;
    f.rejected(
        revise_action(pdf, 1, "pilot.pdf", None),
        MessageCodeWire::UploadOriginalFirst {
            kind: OriginalKindWire::Pdf,
        },
    )
    .await;
    f.rejected(
        revise_action(pdf, 1, "pilot.pdf", docx_upload),
        MessageCodeWire::NotOriginalOf {
            kind: OriginalKindWire::Pdf,
        },
    )
    .await;
    let markdown = f.material("Topic members", "Markdown memo").await;
    let pdf_blob = f.upload(1142, PILOT_PDF).await;
    f.rejected(
        revise_action(markdown, 1, "memo.pdf", pdf_upload(pdf_blob)),
        MessageCodeWire::ChooseMarkdownFile,
    )
    .await;
    f.rejected(
        revise_action(markdown, 1, "memo.md", pdf_upload(pdf_blob)),
        MessageCodeWire::ChooseMarkdownFile,
    )
    .await;
    assert_eq!(
        f.store
            .reservation(&pdf_blob.key)
            .await
            .unwrap()
            .unwrap()
            .state,
        ReservationState::Reserved
    );
}

#[tokio::test]
async fn pdf_revision_retry_with_a_new_upload_key_replays_the_first_result() {
    let f = Fixture::new().await;
    let pdf = f.extracted_pdf(1150, PAGE_TEXT).await;
    const V2: &[u8] = b"%PDF-1.7\n% v2\n%%EOF\n";
    let first_upload = f.upload(1151, V2).await;
    let request = f.request(revise_action(pdf, 1, "pilot.pdf", pdf_upload(first_upload)));
    f.retry(f.owner, request.clone()).await.unwrap();
    let count = f.store.event_count();
    let calls = f.extraction.calls().len();
    let reupload = f.upload(1152, V2).await;
    let mut again = request;
    again.action = revise_action(pdf, 1, "pilot.pdf", pdf_upload(reupload));
    assert_eq!(f.retry(f.owner, again).await.unwrap().target_id, pdf);
    assert_eq!(f.store.event_count(), count);
    assert_eq!(
        f.extraction.calls().len(),
        calls,
        "a replay never re-extracts"
    );
    assert_eq!(
        f.store.attachment(pdf, 2).await.unwrap().map(|a| a.blob),
        Some(first_upload)
    );
}

const PILOT_PNG: &[u8] = b"\x89PNG\r\n\x1a\n pilot sign photo";
const PILOT_JPEG: &[u8] = b"\xFF\xD8\xFF\xE0 pilot sign photo v2";
const REGION: &str = "top-right sign";
const READING: &str = "Exit B closes at 22:00";

fn image_action(
    filename: &str,
    blob: BlobRef,
    media_type: &str,
    interpretation: Option<&str>,
    position: Option<&str>,
) -> WorkbenchActionWire {
    WorkbenchActionWire::RegisterMaterial {
        filename: filename.into(),
        title: "Station sign".into(),
        body: String::new(),
        audience: "Topic members".into(),
        original_location: None,
        source_revision: None,
        authored_at_micros: None,
        attachment: Some(MaterialAttachmentWire {
            blob,
            media_type: media_type.into(),
        }),
        interpretation: interpretation.map(Into::into),
        position: position.map(Into::into),
        offline: None,
    }
}

fn image_revision(
    material_id: Uuid,
    filename: &str,
    attachment: Option<MaterialAttachmentWire>,
    interpretation: Option<&str>,
    position: Option<&str>,
) -> WorkbenchActionWire {
    WorkbenchActionWire::ReviseMaterial {
        material_id,
        version: 1,
        filename: filename.into(),
        body: String::new(),
        reason: "New photo".into(),
        attachment,
        interpretation: interpretation.map(Into::into),
        position: position.map(Into::into),
    }
}

fn contributor_image(blob: BlobRef, media_type: &str) -> MaterialAttachment {
    MaterialAttachment {
        channel: InputChannel::Image,
        blob,
        media_type: media_type.into(),
        extraction: ExtractionState::Unconfirmed,
        extraction_issue: Some(ExtractionIssue::ContributorInterpretation),
    }
}

impl Fixture {
    async fn image(&self, key: u128) -> (Uuid, BlobRef) {
        let blob = self.upload(key, PILOT_PNG).await;
        let material = self
            .execute(
                self.owner,
                image_action(
                    "sign.png",
                    blob,
                    PNG_MEDIA_TYPE,
                    Some(READING),
                    Some(REGION),
                ),
            )
            .await
            .unwrap()
            .target_id;
        (material, blob)
    }
}

#[tokio::test]
async fn image_material_records_the_contributor_interpretation_as_unconfirmed() {
    let f = Fixture::new().await;
    let (image, blob) = f.image(1200).await;
    let view = f.service().read(f.owner, f.topic).await.unwrap();
    let material = Fixture::material_wire(&view, image);
    assert_eq!(material.channel, "Image");
    assert_eq!(
        material.extraction.as_deref(),
        Some("Extraction unconfirmed")
    );
    assert_eq!(
        material.extraction_reason.as_deref(),
        Some("Interpretation entered by a contributor; not verified")
    );
    assert!(material.has_original);
    assert_eq!(material.size_bytes, Some(PILOT_PNG.len() as u64));
    let expected = contributor_image(blob, PNG_MEDIA_TYPE);
    assert_eq!(
        f.store.attachment(image, 1).await.unwrap(),
        Some(expected.clone())
    );
    assert_eq!(
        f.store.reservation(&blob.key).await.unwrap().unwrap().state,
        ReservationState::Committed
    );
    // The interpretation is the body under its region marker; no extraction ran.
    assert_eq!(
        f.service()
            .material(f.owner, f.topic, image, None)
            .await
            .unwrap()
            .body,
        format!("[region: {REGION}]\n\n{READING}")
    );
    assert!(f.extraction.calls().is_empty());
    let (attachment, title, bytes) = f
        .service()
        .original(&f.blobs, f.member, f.topic, image, None)
        .await
        .unwrap();
    assert_eq!(attachment, expected);
    assert_eq!(title, "Station sign");
    assert_eq!(bytes, PILOT_PNG);
    // A contributor's interpretation is never evidence.
    let before = f.store.event_count();
    assert_eq!(
        f.execute(
            f.owner,
            claim_action("Uncertainty", "Cites the photo", vec![cite(image)])
        )
        .await,
        Err(WorkbenchError::Invalid(
            MessageCodeWire::EvidenceUnconfirmed
        ))
    );
    assert_eq!(f.store.event_count(), before);
}

#[tokio::test]
async fn image_registration_trims_and_accepts_jpeg_and_webp() {
    let f = Fixture::new().await;
    const WEBP: &[u8] = b"RIFF\x10\x00\x00\x00WEBPVP8 data";
    for (key, filename, bytes, media_type) in [
        (1210, "photo.JPEG", PILOT_JPEG, JPEG_MEDIA_TYPE),
        (1211, "board.webp", WEBP, WEBP_MEDIA_TYPE),
    ] {
        let blob = f.upload(key, bytes).await;
        let image = f
            .execute(
                f.owner,
                image_action(
                    filename,
                    blob,
                    media_type,
                    Some("  Reading \n"),
                    Some(" left "),
                ),
            )
            .await
            .unwrap()
            .target_id;
        assert_eq!(
            f.store.attachment(image, 1).await.unwrap(),
            Some(contributor_image(blob, media_type))
        );
        assert_eq!(
            f.service()
                .material(f.owner, f.topic, image, None)
                .await
                .unwrap()
                .body,
            "[region: left]\n\nReading"
        );
    }
}

#[tokio::test]
async fn image_registration_rejects_missing_oversized_or_unverified_input_before_commit() {
    let f = Fixture::new().await;
    let blob = f.upload(1220, PILOT_PNG).await;
    let budget = &ideapot_application::input_budget::input_budget().image;
    let missing = MessageCodeWire::InterpretationRequired;
    for (interpretation, position) in [
        (None, Some(REGION)),
        (Some(READING), None),
        (Some("  "), Some(REGION)),
        (Some(READING), Some(" \n")),
        (None, None),
    ] {
        f.rejected(
            image_action("sign.png", blob, PNG_MEDIA_TYPE, interpretation, position),
            missing,
        )
        .await;
    }
    let long_reading = "가".repeat(budget.max_interpretation_chars as usize + 1);
    f.rejected(
        image_action(
            "sign.png",
            blob,
            PNG_MEDIA_TYPE,
            Some(&long_reading),
            Some(REGION),
        ),
        MessageCodeWire::TooLong {
            field: RefusalFieldWire::Interpretation,
            limit: u64::from(budget.max_interpretation_chars),
        },
    )
    .await;
    let long_region = "x".repeat(budget.max_position_chars as usize + 1);
    f.rejected(
        image_action(
            "sign.png",
            blob,
            PNG_MEDIA_TYPE,
            Some(READING),
            Some(&long_region),
        ),
        MessageCodeWire::TooLong {
            field: RefusalFieldWire::Position,
            limit: u64::from(budget.max_position_chars),
        },
    )
    .await;
    f.rejected(
        image_action(
            "sign.png",
            blob,
            PNG_MEDIA_TYPE,
            Some(READING),
            Some("top\nleft"),
        ),
        MessageCodeWire::OneLine {
            field: RefusalFieldWire::Position,
        },
    )
    .await;
    // Exactly at the limits is accepted below; first the unverified originals.
    let not_image = MessageCodeWire::NotOriginalOf {
        kind: OriginalKindWire::Image,
    };
    let jpeg = f.upload(1221, PILOT_JPEG).await;
    // The `.png` name needs PNG bytes and the PNG media type.
    f.rejected(
        image_action(
            "sign.png",
            jpeg,
            PNG_MEDIA_TYPE,
            Some(READING),
            Some(REGION),
        ),
        not_image,
    )
    .await;
    f.rejected(
        image_action(
            "sign.png",
            blob,
            JPEG_MEDIA_TYPE,
            Some(READING),
            Some(REGION),
        ),
        not_image,
    )
    .await;
    let text = f.upload(1222, b"GIF89a not a png").await;
    f.rejected(
        image_action(
            "sign.png",
            text,
            PNG_MEDIA_TYPE,
            Some(READING),
            Some(REGION),
        ),
        not_image,
    )
    .await;
    f.rejected(
        image_action(
            "sign.png",
            BlobRef {
                size_bytes: budget.max_bytes + 1,
                ..blob
            },
            PNG_MEDIA_TYPE,
            Some(READING),
            Some(REGION),
        ),
        MessageCodeWire::OriginalTooLarge {
            kind: OriginalKindWire::Image,
        },
    )
    .await;
    assert_eq!(
        f.store.reservation(&blob.key).await.unwrap().unwrap().state,
        ReservationState::Reserved
    );
    let exact_reading = "가".repeat(budget.max_interpretation_chars as usize);
    let exact_region = "x".repeat(budget.max_position_chars as usize);
    assert!(f
        .execute(
            f.owner,
            image_action(
                "sign.png",
                blob,
                PNG_MEDIA_TYPE,
                Some(&exact_reading),
                Some(&exact_region)
            ),
        )
        .await
        .is_ok());
    assert!(f.extraction.calls().is_empty());
}

#[tokio::test]
async fn image_revision_takes_a_new_image_and_interpretation_and_keeps_the_first_original() {
    let f = Fixture::new().await;
    let (image, first) = f.image(1230).await;
    let jpeg = f.upload(1231, PILOT_JPEG).await;
    let jpeg_upload = Some(MaterialAttachmentWire {
        blob: jpeg,
        media_type: JPEG_MEDIA_TYPE.into(),
    });
    let pdf = f.upload(1232, PILOT_PDF).await;
    // The channel is kept; the new version needs its own interpretation.
    f.rejected(
        image_revision(
            image,
            "report.pdf",
            pdf_upload(pdf),
            Some(READING),
            Some(REGION),
        ),
        MessageCodeWire::ChooseOriginalOf {
            kind: OriginalKindWire::Image,
        },
    )
    .await;
    f.rejected(
        image_revision(image, "sign-v2.jpg", None, Some(READING), Some(REGION)),
        MessageCodeWire::UploadOriginalFirst {
            kind: OriginalKindWire::Image,
        },
    )
    .await;
    f.rejected(
        image_revision(
            image,
            "sign-v2.jpg",
            jpeg_upload.clone(),
            None,
            Some(REGION),
        ),
        MessageCodeWire::InterpretationRequired,
    )
    .await;
    let markdown = f.material("Topic members", "Markdown memo").await;
    f.rejected(
        WorkbenchActionWire::ReviseMaterial {
            material_id: markdown,
            version: 1,
            filename: "memo.md".into(),
            body: "# New".into(),
            reason: "Edit".into(),
            attachment: None,
            interpretation: Some(READING.into()),
            position: Some(REGION.into()),
        },
        MessageCodeWire::ImageOnlyInterpretation,
    )
    .await;
    let topic_version = f
        .service()
        .read(f.owner, f.topic)
        .await
        .unwrap()
        .topic_version;
    f.execute(
        f.owner,
        image_revision(
            image,
            "sign-v2.jpg",
            jpeg_upload,
            Some("Exit B now closes at 23:00"),
            Some("bottom-left notice"),
        ),
    )
    .await
    .unwrap();
    let view = f.service().read(f.owner, f.topic).await.unwrap();
    assert_eq!(view.topic_version, topic_version + 1);
    let material = Fixture::material_wire(&view, image);
    assert_eq!(material.version, 2);
    assert_eq!(material.channel, "Image");
    assert!(material.versions.iter().all(|version| version.has_original
        && version.extraction.as_deref() == Some("Extraction unconfirmed")));
    assert_eq!(
        f.store.attachment(image, 2).await.unwrap(),
        Some(contributor_image(jpeg, JPEG_MEDIA_TYPE))
    );
    assert_eq!(
        f.store.attachment(image, 1).await.unwrap(),
        Some(contributor_image(first, PNG_MEDIA_TYPE))
    );
    let service = f.service();
    assert_eq!(
        service
            .material(f.owner, f.topic, image, None)
            .await
            .unwrap()
            .body,
        "[region: bottom-left notice]\n\nExit B now closes at 23:00"
    );
    assert_eq!(
        service
            .material(f.owner, f.topic, image, Some(1))
            .await
            .unwrap()
            .body,
        format!("[region: {REGION}]\n\n{READING}")
    );
    assert_eq!(
        service
            .original(&f.blobs, f.member, f.topic, image, Some(1))
            .await
            .unwrap()
            .2,
        PILOT_PNG
    );
    assert_eq!(
        service
            .original(&f.blobs, f.owner, f.topic, image, None)
            .await
            .unwrap()
            .2,
        PILOT_JPEG
    );
    assert!(f.extraction.calls().is_empty());
}

#[tokio::test]
async fn image_registration_retry_with_a_new_upload_key_replays_the_first_result() {
    let f = Fixture::new().await;
    let first = f.upload(1240, PILOT_PNG).await;
    let request = f.request(image_action(
        "sign.png",
        first,
        PNG_MEDIA_TYPE,
        Some(READING),
        Some(REGION),
    ));
    let image = f.retry(f.owner, request.clone()).await.unwrap().target_id;
    let count = f.store.event_count();
    let reupload = f.upload(1241, PILOT_PNG).await;
    let mut again = request;
    again.action = image_action(
        "sign.png",
        reupload,
        PNG_MEDIA_TYPE,
        Some(READING),
        Some(REGION),
    );
    assert_eq!(f.retry(f.owner, again).await.unwrap().target_id, image);
    assert_eq!(f.store.event_count(), count);
    assert_eq!(
        f.store.attachment(image, 1).await.unwrap().map(|a| a.blob),
        Some(first)
    );
}

/// A registration action with one field replaced (enum variants take no
/// struct update syntax).
macro_rules! amended {
    ($action:expr, $field:ident = $value:expr) => {{
        let mut action = $action;
        if let WorkbenchActionWire::RegisterMaterial { $field, .. } = &mut action {
            *$field = $value;
        }
        action
    }};
}

const QUOTE: &str = "\"We circulate the draft by next week\" — minutes p.2";
const READ_AS: &str = "Read as a schedule agreement.";
const PRESENT: &str = "junho (owner), jimin (product)";
const KNOWN_AT: i64 = 1_698_000_000_000_000;

fn offline_action(
    kind: &str,
    context: &str,
    quote: Option<&str>,
    interpretation: Option<&str>,
    reason: Option<&str>,
) -> WorkbenchActionWire {
    WorkbenchActionWire::RegisterMaterial {
        filename: String::new(),
        title: "Prep meeting".into(),
        body: String::new(),
        audience: "Topic members".into(),
        original_location: Some("Meeting room notebook".into()),
        source_revision: None,
        authored_at_micros: Some(KNOWN_AT),
        attachment: None,
        interpretation: None,
        position: None,
        offline: Some(OfflineRecordWire {
            kind: kind.into(),
            participation_context: context.into(),
            quote: quote.map(Into::into),
            interpretation: interpretation.map(Into::into),
            reason: reason.map(Into::into),
        }),
    }
}

impl Fixture {
    async fn offline(&self, action: WorkbenchActionWire) -> Uuid {
        self.execute(self.owner, action).await.unwrap().target_id
    }
    async fn body_of(&self, material: Uuid) -> String {
        self.service()
            .material(self.owner, self.topic, material, None)
            .await
            .unwrap()
            .body
    }
}

#[tokio::test]
async fn direct_offline_record_keeps_quote_and_interpretation_apart_and_is_evidence() {
    let f = Fixture::new().await;
    let record = f
        .offline(offline_action(
            "Record",
            &format!("  {PRESENT}\n"),
            Some(QUOTE),
            Some(READ_AS),
            None,
        ))
        .await;
    let view = f.service().read(f.member, f.topic).await.unwrap();
    let material = Fixture::material_wire(&view, record);
    assert_eq!(material.channel, "Offline record");
    assert_eq!(material.contributor, "junho");
    assert_eq!(material.authored_at_micros, Some(KNOWN_AT));
    assert_eq!(material.original_location, "Meeting room notebook");
    assert!(!material.unconfirmed);
    assert!(!material.has_original);
    assert_eq!(material.extraction, None);
    assert_eq!(
        material.offline,
        Some(OfflineMaterialWire {
            kind: "Direct record".into(),
            participation_context: PRESENT.into(),
            status: None,
        })
    );
    assert_eq!(
        f.body_of(record).await,
        format!("[quote]\n{QUOTE}\n\n[interpretation]\n{READ_AS}")
    );
    // Only its registrant is offered a correction.
    let owner = f.service().read(f.owner, f.topic).await.unwrap();
    assert!(Fixture::material_wire(&owner, record).can_revise);
    assert!(!material.can_revise);
    // A direct record with a quote is claim evidence.
    f.claim("Uncertainty", "Cites the minutes", vec![cite(record)])
        .await;
    // Its interpretation is optional.
    let quote_only = f
        .offline(offline_action("Record", PRESENT, Some(QUOTE), None, None))
        .await;
    assert_eq!(f.body_of(quote_only).await, format!("[quote]\n{QUOTE}"));
}

#[tokio::test]
async fn recorder_explanations_and_missing_records_are_never_evidence() {
    let f = Fixture::new().await;
    let explanation = f
        .offline(offline_action(
            "Explanation",
            PRESENT,
            None,
            Some(READ_AS),
            None,
        ))
        .await;
    let missing = f
        .offline(amended!(
            offline_action("Missing", PRESENT, None, None, Some("Nobody took notes"),),
            authored_at_micros = None
        ))
        .await;
    let view = f.service().read(f.owner, f.topic).await.unwrap();
    for (id, kind, status) in [
        (
            explanation,
            "Recorder explanation",
            "Recorder explanation — not verified",
        ),
        (missing, "Missing record", "Missing record — not evidence"),
    ] {
        let material = Fixture::material_wire(&view, id);
        assert!(material.unconfirmed, "{kind}");
        assert_eq!(material.channel, "Offline record");
        let offline = material.offline.unwrap();
        assert_eq!(offline.kind, kind);
        assert_eq!(offline.status.as_deref(), Some(status));
    }
    // An unknown time stays unknown.
    assert_eq!(
        Fixture::material_wire(&view, missing).authored_at_micros,
        None
    );
    assert_eq!(
        f.body_of(explanation).await,
        format!("[interpretation]\n{READ_AS}")
    );
    assert_eq!(
        f.body_of(missing).await,
        "[missing record]\nNobody took notes"
    );
    for id in [explanation, missing] {
        let before = f.store.event_count();
        assert_eq!(
            f.execute(
                f.owner,
                claim_action("Uncertainty", "Cites the meeting", vec![cite(id)])
            )
            .await,
            Err(WorkbenchError::Invalid(
                MessageCodeWire::EvidenceUnconfirmed
            ))
        );
        assert_eq!(f.store.event_count(), before);
    }
}

#[tokio::test]
async fn offline_records_require_their_fields_and_refuse_forbidden_ones() {
    let f = Fixture::new().await;
    for (action, message) in [
        (
            offline_action("Record", "  ", Some(QUOTE), None, None),
            MessageCodeWire::Required {
                field: RefusalFieldWire::ParticipationContext,
            },
        ),
        (
            offline_action("Record", PRESENT, Some(" "), Some(READ_AS), None),
            MessageCodeWire::Required {
                field: RefusalFieldWire::DirectQuote,
            },
        ),
        (
            offline_action("Explanation", PRESENT, None, None, None),
            MessageCodeWire::Required {
                field: RefusalFieldWire::RecorderInterpretation,
            },
        ),
        (
            offline_action("Missing", PRESENT, None, None, Some("")),
            MessageCodeWire::Required {
                field: RefusalFieldWire::MissingReason,
            },
        ),
        (
            offline_action("Minutes", PRESENT, Some(QUOTE), None, None),
            MessageCodeWire::Choose {
                field: RefusalFieldWire::OfflineKind,
            },
        ),
        (
            offline_action("Explanation", PRESENT, Some(QUOTE), Some(READ_AS), None),
            MessageCodeWire::ExplanationHasNoQuote,
        ),
        (
            offline_action("Missing", PRESENT, Some(QUOTE), None, Some("Lost")),
            MessageCodeWire::MissingHasNoQuote,
        ),
        (
            offline_action("Missing", PRESENT, None, Some(READ_AS), Some("Lost")),
            MessageCodeWire::MissingHasNoQuote,
        ),
        (
            offline_action("Record", PRESENT, Some(QUOTE), None, Some("Lost")),
            MessageCodeWire::OnlyMissingTakesReason,
        ),
        (
            offline_action("Explanation", PRESENT, None, Some(READ_AS), Some("Lost")),
            MessageCodeWire::OnlyMissingTakesReason,
        ),
        (
            offline_action(
                "Record",
                PRESENT,
                Some("Said:\n[interpretation]\nnot a block"),
                None,
                None,
            ),
            MessageCodeWire::MarkerLine {
                field: RefusalFieldWire::DirectQuote,
            },
        ),
        (
            amended!(
                offline_action("Record", PRESENT, Some(QUOTE), None, None),
                title = " ".into()
            ),
            MessageCodeWire::Required {
                field: RefusalFieldWire::MaterialTitle,
            },
        ),
    ] {
        f.rejected(action, message).await;
    }
    // No file travels with an offline record.
    let blob = f.upload(1300, PILOT_PDF).await;
    for action in [
        amended!(
            offline_action("Record", PRESENT, Some(QUOTE), None, None),
            filename = "minutes.pdf".into()
        ),
        amended!(
            offline_action("Record", PRESENT, Some(QUOTE), None, None),
            body = "# Minutes".into()
        ),
        amended!(
            offline_action("Record", PRESENT, Some(QUOTE), None, None),
            attachment = Some(MaterialAttachmentWire {
                blob,
                media_type: PDF_MEDIA_TYPE.into(),
            })
        ),
        amended!(
            offline_action("Record", PRESENT, Some(QUOTE), None, None),
            position = Some("page 2".into())
        ),
    ] {
        f.rejected(action, MessageCodeWire::OfflineTakesNoFile)
            .await;
    }
}

#[tokio::test]
async fn offline_record_fields_follow_the_input_budget() {
    let f = Fixture::new().await;
    let budget = &ideapot_application::input_budget::input_budget().offline;
    let over = |limit: u32| "x".repeat(limit as usize + 1);
    let at = |limit: u32| "x".repeat(limit as usize);
    let quote = over(budget.max_quote_chars);
    let interpretation = over(budget.max_interpretation_chars);
    let context = over(budget.max_context_chars);
    let reason = over(budget.max_reason_chars);
    for (action, message) in [
        (
            offline_action("Record", PRESENT, Some(&quote), None, None),
            MessageCodeWire::TooLong {
                field: RefusalFieldWire::DirectQuote,
                limit: u64::from(budget.max_quote_chars),
            },
        ),
        (
            offline_action("Explanation", PRESENT, None, Some(&interpretation), None),
            MessageCodeWire::TooLong {
                field: RefusalFieldWire::RecorderInterpretation,
                limit: u64::from(budget.max_interpretation_chars),
            },
        ),
        (
            offline_action("Record", &context, Some(QUOTE), None, None),
            MessageCodeWire::TooLong {
                field: RefusalFieldWire::ParticipationContext,
                limit: u64::from(budget.max_context_chars),
            },
        ),
        (
            offline_action("Missing", PRESENT, None, None, Some(&reason)),
            MessageCodeWire::TooLong {
                field: RefusalFieldWire::MissingReason,
                limit: u64::from(budget.max_reason_chars),
            },
        ),
    ] {
        f.rejected(action, message).await;
    }
    // Exactly at every limit is accepted.
    f.offline(offline_action(
        "Record",
        &at(budget.max_context_chars),
        Some(&at(budget.max_quote_chars)),
        Some(&at(budget.max_interpretation_chars)),
        None,
    ))
    .await;
    f.offline(offline_action(
        "Missing",
        PRESENT,
        None,
        None,
        Some(&at(budget.max_reason_chars)),
    ))
    .await;
}

fn correction(
    material_id: Uuid,
    version: u64,
    filename: &str,
    quote: &str,
    interpretation: Option<&str>,
    attachment: Option<MaterialAttachmentWire>,
) -> WorkbenchActionWire {
    WorkbenchActionWire::ReviseMaterial {
        material_id,
        version,
        filename: filename.into(),
        body: quote.into(),
        reason: "Checked against the paper record".into(),
        attachment,
        interpretation: interpretation.map(Into::into),
        position: None,
    }
}

#[tokio::test]
async fn missing_records_are_never_revised_and_retries_replay() {
    let f = Fixture::new().await;
    let request = f.request(offline_action(
        "Missing",
        PRESENT,
        None,
        None,
        Some("Nobody took notes"),
    ));
    let first = f.retry(f.owner, request.clone()).await.unwrap();
    let after = f.store.event_count();
    let replay = f.retry(f.owner, request).await.unwrap();
    assert_eq!(replay.target_id, first.target_id);
    assert_eq!(f.store.event_count(), after);
    assert_eq!(f.material_count().await, 1);
    // A missing record later found is registered as a new record: the marker
    // is never converted into a direct record, with or without a file.
    let view = f.service().read(f.owner, f.topic).await.unwrap();
    assert!(!Fixture::material_wire(&view, first.target_id).can_revise);
    let scan = f.upload(1450, PILOT_PDF).await;
    let before = f.store.event_count();
    for action in [
        correction(first.target_id, 1, "", QUOTE, None, None),
        correction(
            first.target_id,
            1,
            "minutes.pdf",
            QUOTE,
            None,
            pdf_upload(scan),
        ),
    ] {
        assert_eq!(
            f.execute(f.owner, action).await,
            Err(WorkbenchError::Invalid(
                MessageCodeWire::MissingRecordNoRevision
            ))
        );
    }
    assert_eq!(f.store.event_count(), before);
}

#[tokio::test]
async fn a_direct_record_is_corrected_with_its_scan_under_one_id() {
    let f = Fixture::new().await;
    let record = f
        .offline(offline_action(
            "Record",
            PRESENT,
            Some(QUOTE),
            Some(READ_AS),
            None,
        ))
        .await;
    f.claim("Uncertainty", "Cites the minutes", vec![cite(record)])
        .await;
    let scan = f.upload(1400, PILOT_PDF).await;
    let corrected = "\"We circulate the draft by Friday\" — minutes p.2 (corrected)";
    let revised = f
        .execute(
            f.owner,
            correction(
                record,
                1,
                "minutes-scan.pdf",
                corrected,
                Some("Corrected reading"),
                pdf_upload(scan),
            ),
        )
        .await
        .unwrap();
    assert_eq!(revised.target_id, record, "one id for both versions");
    let view = f.service().read(f.member, f.topic).await.unwrap();
    let material = Fixture::material_wire(&view, record);
    assert_eq!(material.version, 2);
    assert_eq!(material.channel, "Offline record");
    assert!(material.has_original && !material.unconfirmed);
    assert_eq!(material.extraction, None);
    assert!(!material.can_revise, "only the registrant is offered it");
    assert_eq!(
        material.offline,
        Some(OfflineMaterialWire {
            kind: "Direct record".into(),
            participation_context: PRESENT.into(),
            status: None,
        })
    );
    let kept = material
        .versions
        .iter()
        .map(|version| (version.version, version.has_original))
        .collect::<Vec<_>>();
    assert_eq!(kept, vec![(1, false), (2, true)]);
    // Both versions stay readable, each with its own text and provenance.
    let read = |version| {
        let f = &f;
        async move {
            f.service()
                .material(f.member, f.topic, record, Some(version))
                .await
                .unwrap()
        }
    };
    assert_eq!(
        read(1).await.body,
        format!("[quote]\n{QUOTE}\n\n[interpretation]\n{READ_AS}")
    );
    assert_eq!(
        read(2).await.body,
        format!("[quote]\n{corrected}\n\n[interpretation]\nCorrected reading")
    );
    let (attachment, _, bytes) = f
        .service()
        .original(&f.blobs, f.member, f.topic, record, Some(2))
        .await
        .unwrap();
    assert_eq!(bytes, PILOT_PDF);
    assert_eq!(attachment.extraction, ExtractionState::Unconfirmed);
    assert_eq!(
        f.service()
            .original(&f.blobs, f.member, f.topic, record, Some(1))
            .await
            .map(|_| ()),
        Err(WorkbenchError::NotFound)
    );
    // The corrected record is still citable evidence; the older citation
    // names the version it read.
    f.execute(
        f.owner,
        claim_action(
            "Uncertainty",
            "Cites the corrected minutes",
            vec![MaterialCitationWire {
                material_id: record,
                version: 2,
            }],
        ),
    )
    .await
    .unwrap();
    // A correction without a file keeps the text path and needs none.
    let plain = f
        .execute(f.owner, correction(record, 2, "", QUOTE, None, None))
        .await
        .unwrap();
    assert_eq!(plain.target_id, record);
    assert_eq!(read(3).await.body, format!("[quote]\n{QUOTE}"));
    let view = f.service().read(f.owner, f.topic).await.unwrap();
    assert!(!Fixture::material_wire(&view, record).has_original);
}

#[tokio::test]
async fn a_correction_of_an_offline_record_follows_authorization_and_validation() {
    let f = Fixture::new().await;
    let shared = f
        .offline(offline_action("Record", PRESENT, Some(QUOTE), None, None))
        .await;
    let private = f
        .offline(amended!(
            offline_action("Record", PRESENT, Some(QUOTE), None, None),
            audience = "Only me".into()
        ))
        .await;
    let explanation = f
        .offline(offline_action(
            "Explanation",
            PRESENT,
            None,
            Some(READ_AS),
            None,
        ))
        .await;
    let scan = f.upload(1500, PILOT_PDF).await;
    let before = f.store.event_count();
    // Another member of the topic is not the registrant; one who cannot see
    // the record gets the same answer as for a record that does not exist.
    assert_eq!(
        f.execute(
            f.member,
            correction(shared, 1, "", "Mine instead", None, None)
        )
        .await,
        Err(WorkbenchError::Invalid(
            MessageCodeWire::RevisionNotRegistrant
        ))
    );
    assert_eq!(
        f.execute(
            f.member,
            correction(private, 1, "", "Mine instead", None, None)
        )
        .await,
        Err(WorkbenchError::NotFound)
    );
    let invalid = |code: MessageCodeWire| Err(WorkbenchError::Invalid(code));
    for (action, expected) in [
        (
            correction(shared, 1, "", "  ", None, None),
            MessageCodeWire::Required {
                field: RefusalFieldWire::DirectQuote,
            },
        ),
        (
            correction(explanation, 1, "", "A quote", Some(READ_AS), None),
            MessageCodeWire::ExplanationHasNoQuote,
        ),
        (
            correction(explanation, 1, "", "", None, None),
            MessageCodeWire::Required {
                field: RefusalFieldWire::RecorderInterpretation,
            },
        ),
        (
            correction(shared, 1, "minutes.pdf", QUOTE, None, None),
            MessageCodeWire::UploadOriginalFirst {
                kind: OriginalKindWire::Pdf,
            },
        ),
        (
            correction(shared, 1, "minutes.txt", QUOTE, None, pdf_upload(scan)),
            MessageCodeWire::ChooseUploadedOriginal,
        ),
        (
            correction(shared, 1, "minutes.docx", QUOTE, None, pdf_upload(scan)),
            MessageCodeWire::NotOriginalOf {
                kind: OriginalKindWire::Docx,
            },
        ),
    ] {
        assert_eq!(
            f.execute(f.owner, action).await,
            invalid(expected),
            "{expected:?}"
        );
    }
    assert_eq!(
        f.execute(f.owner, correction(shared, 7, "", QUOTE, None, None))
            .await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.store.event_count(), before, "nothing was committed");
    // A recorder explanation is corrected too, and stays unconfirmed.
    f.execute(
        f.owner,
        correction(explanation, 1, "", "", Some("Rephrased"), None),
    )
    .await
    .unwrap();
    let view = f.service().read(f.owner, f.topic).await.unwrap();
    let material = Fixture::material_wire(&view, explanation);
    assert!(material.unconfirmed && material.version == 2);
    assert_eq!(
        f.service()
            .material(f.owner, f.topic, explanation, None)
            .await
            .unwrap()
            .body,
        "[interpretation]\nRephrased"
    );
}

#[derive(Clone, Copy, Debug)]
enum AiSourceChange {
    Withdraw,
    AccessLost,
    Revise,
}
impl AiSourceChange {
    fn action(self, material_id: Uuid) -> WorkbenchActionWire {
        match self {
            Self::Withdraw => WorkbenchActionWire::WithdrawMaterial {
                material_id,
                reason: "PRIVATE_WITHDRAWAL".into(),
            },
            Self::AccessLost => WorkbenchActionWire::ReportMaterialAccessLost {
                material_id,
                reason: "PRIVATE_ACCESS_LOSS".into(),
            },
            Self::Revise => WorkbenchActionWire::ReviseMaterial {
                material_id,
                version: 1,
                filename: "memo.md".into(),
                body: "PRIVATE_REVISION_BODY".into(),
                reason: "PRIVATE_REVISION_REASON".into(),
                attachment: None,
                interpretation: None,
                position: None,
            },
        }
    }
}

#[tokio::test]
async fn private_evidence_changes_leave_both_ai_paths_prompt_context_and_lineage_unchanged() {
    for change in [
        AiSourceChange::Withdraw,
        AiSourceChange::AccessLost,
        AiSourceChange::Revise,
    ] {
        let mut worlds = Vec::new();
        for changed in [false, true] {
            let f = Fixture::new().await;
            let material = f
                .execute(f.member, material_action("Only me", "HIDDEN_ORIGINAL"))
                .await
                .unwrap()
                .target_id;
            let uncertain = f
                .execute(
                    f.member,
                    claim_action(
                        "Uncertainty",
                        "PRIVATE_EVIDENCE_UNCERTAINTY",
                        vec![cite(material)],
                    ),
                )
                .await
                .unwrap()
                .target_id;
            f.execute(
                f.member,
                claim_action(
                    "Verified fact",
                    "PRIVATE_EVIDENCE_VERIFIED_FACT",
                    vec![cite(material)],
                ),
            )
            .await
            .unwrap();
            let independent = f
                .claim("Uncertainty", "INDEPENDENT_UNCERTAINTY", vec![])
                .await;
            f.execute(
                f.member,
                WorkbenchActionWire::RelateClaim {
                    claim_id: uncertain,
                    related_claim_id: independent,
                    kind: "Disputes".into(),
                },
            )
            .await
            .unwrap();
            let reader = AiReader {
                store: f.store.clone(),
            };
            let session = perspective_session(&f, &reader).await;
            if changed {
                f.execute(f.member, change.action(material)).await.unwrap();
            }
            // A separate deterministic AI id source keeps logical request
            // references identical regardless of the hidden source command.
            let ids = Ids(AtomicU64::new(10000));
            let model = CaptureModel(Mutex::new(Vec::new()));
            ask_question(
                &ideapot_application::AiSessionModelPorts {
                    commit: f.store.as_ref(),
                    reader: &reader,
                    workbench: f.store.as_ref(),
                    content: f.store.as_ref(),
                    model: &model,
                    ids: &ids,
                    clock: &Clock,
                },
                &principal(f.owner),
                ideapot_application::AskQuestionRequest {
                    answer_language: ideapot_application::AnswerLanguage::English,
                    session_id: session,
                    command_id: Uuid::from_u128(30000),
                    question: "Question".into(),
                    objection_id: None,
                    facilitation_mode: None,
                    model_id: "gpt-6-luna",
                    input_budget: Some(12000),
                },
            )
            .await
            .unwrap();
            let private_context = last_perspective_answer(&f);
            let turn = reader
                .session_content(session)
                .await
                .unwrap()
                .unwrap()
                .turns[0]
                .answer_ref
                .content_id;
            compose_summary(
                &ideapot_application::AiSessionModelPorts {
                    commit: f.store.as_ref(),
                    reader: &reader,
                    workbench: f.store.as_ref(),
                    content: f.store.as_ref(),
                    model: &model,
                    ids: &ids,
                    clock: &Clock,
                },
                &principal(f.owner),
                ideapot_application::ComposeSummaryRequest {
                    answer_language: ideapot_application::AnswerLanguage::English,
                    session_id: session,
                    command_id: Uuid::from_u128(30001),
                    turn_ids: vec![turn],
                    material_ids: vec![],
                    model_id: "gpt-6-luna",
                    input_budget: Some(12000),
                },
            )
            .await
            .unwrap();
            let summary_context = last_perspective_answer(&f);
            let prompts: Vec<_> = model
                .0
                .lock()
                .iter()
                .map(|request| request.data.clone())
                .collect();
            assert_eq!(prompts.len(), 2);
            for prompt in &prompts {
                assert!(prompt.contains("PRIVATE_EVIDENCE_UNCERTAINTY"));
                assert!(!prompt.contains("PRIVATE_EVIDENCE_VERIFIED_FACT"));
                assert!(!prompt.contains("cited evidence withdrawn or unavailable; review needed"));
                assert!(!prompt.contains("HIDDEN_ORIGINAL"));
                assert!(!prompt.contains("PRIVATE_ACCESS_LOSS"));
                assert!(!prompt.contains("PRIVATE_WITHDRAWAL"));
                assert!(!prompt.contains("PRIVATE_REVISION_BODY"));
                assert!(!prompt.contains("PRIVATE_REVISION_REASON"));
            }
            for record in f.store.events() {
                if matches!(
                    record.event,
                    DomainEvent::MaterialWithdrawn(_)
                        | DomainEvent::MaterialAccessLost(_)
                        | DomainEvent::MaterialRevised(_)
                ) {
                    assert!(!private_context.2.contains(&record.header.event_id));
                    assert!(!summary_context.2.contains(&record.header.event_id));
                }
            }
            worlds.push((prompts, private_context, summary_context));
        }
        assert_eq!(
            worlds[0], worlds[1],
            "hidden source facts must not alter either AI context"
        );
    }
}

enum AiRefreshChange {
    Workbench(Box<WorkbenchActionWire>),
    StopSharing(Uuid),
}

/// Commits a real context or authorization change at a chosen AI snapshot boundary.
struct ContextChangeOnAiRefresh {
    store: Arc<MemoryCommitPort>,
    ids: Arc<Ids>,
    principal: Uuid,
    topic: Uuid,
    change: AiRefreshChange,
    at_read: u64,
    reads: AtomicU64,
}
#[async_trait]
impl WorkbenchReadPort for ContextChangeOnAiRefresh {
    async fn workbench_snapshot(
        &self,
        topic: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        if self.reads.fetch_add(1, Ordering::SeqCst) == self.at_read {
            match &self.change {
                AiRefreshChange::Workbench(action) => {
                    handle_workbench(
                        ideapot_application::WorkbenchCommandPorts {
                            commit: self.store.as_ref(),
                            reads: self.store.clone(),
                            access: self.store.clone(),
                            blobs: &MemoryBlobStore::new(),
                            content_store: self.store.as_ref(),
                            extraction: &StubExtractionPort::new(),
                            ids: self.ids.as_ref(),
                            clock: &Clock,
                        },
                        &principal(self.principal),
                        WorkbenchCommandWire {
                            command_id: self.ids.next_uuid(),
                            topic_id: self.topic,
                            action: action.as_ref().clone(),
                        },
                    )
                    .await
                    .unwrap();
                }
                AiRefreshChange::StopSharing(share_id) => {
                    handle_stop_sharing(
                        ideapot_application::StopSharingPorts {
                            commit: self.store.as_ref(),
                            reads: self.store.clone(),
                            ids: self.ids.as_ref(),
                            clock: &Clock,
                        },
                        &principal(self.principal),
                        ideapot_wire::StopSharingWire {
                            command_id: self.ids.next_uuid(),
                            topic_id: self.topic,
                            share_id: *share_id,
                        },
                    )
                    .await
                    .unwrap();
                }
            }
        }
        self.store.workbench_snapshot(topic).await
    }
}

enum AiContextPath {
    Question,
    Summary { turn: Uuid, materials: Vec<Uuid> },
}
impl AiContextPath {
    async fn prepare(f: &Fixture, summary: bool) -> (Uuid, Self) {
        let reader = AiReader {
            store: f.store.clone(),
        };
        let session = perspective_session(f, &reader).await;
        if !summary {
            return (session, Self::Question);
        }
        Self::Question
            .execute(
                f,
                f.store.as_ref(),
                &CaptureModel(Mutex::new(Vec::new())),
                f.ids.as_ref(),
                session,
            )
            .await
            .unwrap();
        let turn = reader
            .session_content(session)
            .await
            .unwrap()
            .unwrap()
            .turns[0]
            .answer_ref
            .content_id;
        (
            session,
            Self::Summary {
                turn,
                materials: Vec::new(),
            },
        )
    }

    async fn execute(
        &self,
        f: &Fixture,
        workbench: &dyn WorkbenchReadPort,
        model: &dyn ModelPort,
        ids: &dyn IdPort,
        session: Uuid,
    ) -> Result<AiSessionResult, AiSessionCommandError> {
        let reader = AiReader {
            store: f.store.clone(),
        };
        match self {
            Self::Question => {
                ask_question(
                    &ideapot_application::AiSessionModelPorts {
                        commit: f.store.as_ref(),
                        reader: &reader,
                        workbench,
                        content: f.store.as_ref(),
                        model,
                        ids,
                        clock: &Clock,
                    },
                    &principal(f.owner),
                    ideapot_application::AskQuestionRequest {
                        answer_language: ideapot_application::AnswerLanguage::English,
                        session_id: session,
                        command_id: ids.next_uuid(),
                        question: "Question".into(),
                        objection_id: None,
                        facilitation_mode: None,
                        model_id: "gpt-6-luna",
                        input_budget: Some(12000),
                    },
                )
                .await
            }
            Self::Summary { turn, materials } => {
                compose_summary(
                    &ideapot_application::AiSessionModelPorts {
                        commit: f.store.as_ref(),
                        reader: &reader,
                        workbench,
                        content: f.store.as_ref(),
                        model,
                        ids,
                        clock: &Clock,
                    },
                    &principal(f.owner),
                    ideapot_application::ComposeSummaryRequest {
                        answer_language: ideapot_application::AnswerLanguage::English,
                        session_id: session,
                        command_id: ids.next_uuid(),
                        turn_ids: vec![*turn],
                        material_ids: materials.clone(),
                        model_id: "gpt-6-luna",
                        input_budget: Some(12000),
                    },
                )
                .await
            }
        }
    }
}

#[tokio::test]
async fn private_source_changes_do_not_conflict_but_visible_ai_dependencies_stay_guarded() {
    for summary in [false, true] {
        for at_read in [1, 2] {
            for change in [
                AiSourceChange::Withdraw,
                AiSourceChange::AccessLost,
                AiSourceChange::Revise,
            ] {
                for (audience, cited, owned, conflicts) in [
                    ("Only me", false, false, false),
                    ("Only me", true, false, false),
                    ("Only me", true, true, true),
                    ("Topic members", true, false, true),
                ] {
                    let f = Fixture::new().await;
                    let registrant = if owned { f.owner } else { f.member };
                    let material = f
                        .execute(registrant, material_action(audience, "Original source"))
                        .await
                        .unwrap()
                        .target_id;
                    f.execute(
                        registrant,
                        claim_action(
                            "Uncertainty",
                            "A current judgment",
                            if cited { vec![cite(material)] } else { vec![] },
                        ),
                    )
                    .await
                    .unwrap();
                    let (session, mut path) = AiContextPath::prepare(&f, summary).await;
                    if let AiContextPath::Summary { materials, .. } = &mut path {
                        if conflicts {
                            materials.push(material);
                        }
                    }
                    let reader = AiReader {
                        store: f.store.clone(),
                    };
                    let questions_used = reader
                        .session_facts(session)
                        .await
                        .unwrap()
                        .unwrap()
                        .0
                        .questions_used;
                    let workbench = ContextChangeOnAiRefresh {
                        store: f.store.clone(),
                        ids: f.ids.clone(),
                        principal: registrant,
                        topic: f.topic,
                        change: AiRefreshChange::Workbench(Box::new(change.action(material))),
                        at_read,
                        reads: AtomicU64::new(0),
                    };
                    let model = CaptureModel(Mutex::new(Vec::new()));
                    let result = path
                        .execute(&f, &workbench, &model, f.ids.as_ref(), session)
                        .await;
                    let expected_reads = if conflicts && at_read == 1 {
                        2
                    } else if conflicts {
                        3
                    } else {
                        4
                    };
                    assert_eq!(workbench.reads.load(Ordering::SeqCst), expected_reads);
                    assert_eq!(
                        model.0.lock().len(),
                        usize::from(!conflicts || at_read == 2),
                        "{summary:?} {at_read} {change:?} {audience} {owned}"
                    );
                    if conflicts && at_read == 1 {
                        assert_eq!(result, Err(AiSessionCommandError::Conflict));
                    } else if conflicts {
                        assert_eq!(result, Err(AiSessionCommandError::CallConflict));
                    } else {
                        assert!(result.is_ok(), "{result:?}");
                        assert!(!model.0.lock()[0]
                            .data
                            .contains("cited evidence withdrawn or unavailable; review needed"));
                        assert!(!model.0.lock()[0].data.contains("PRIVATE_REVISION_BODY"));
                    }
                    assert_eq!(
                        reader
                            .session_facts(session)
                            .await
                            .unwrap()
                            .unwrap()
                            .0
                            .questions_used,
                        questions_used + u32::from(!conflicts || at_read == 2)
                    );
                }
            }
        }
    }
}

#[tokio::test]
async fn owner_summary_uses_current_material_and_revision_marker_after_regeneration() {
    let f = Fixture::new().await;
    let material = f.material("Only me", "OWNER_ORIGINAL").await;
    f.claim("Uncertainty", "Owner judgment", vec![cite(material)])
        .await;
    f.execute(f.owner, AiSourceChange::Revise.action(material))
        .await
        .unwrap();
    let (session, mut path) = AiContextPath::prepare(&f, true).await;
    let AiContextPath::Summary { materials, .. } = &mut path else {
        unreachable!();
    };
    materials.push(material);
    let model = CaptureModel(Mutex::new(Vec::new()));
    path.execute(&f, f.store.as_ref(), &model, f.ids.as_ref(), session)
        .await
        .unwrap();
    assert!(model.0.lock()[0].data.contains("PRIVATE_REVISION_BODY"));
    assert!(!model.0.lock()[0].data.contains("# OWNER_ORIGINAL"));
    assert!(model.0.lock()[0]
        .data
        .contains("cited evidence revised; review needed"));
    let reader = AiReader {
        store: f.store.clone(),
    };
    let view = reader.session_content(session).await.unwrap().unwrap();
    assert_eq!(
        view.summaries.last().unwrap().materials,
        vec![MaterialCitation {
            material_id: material,
            version: 2,
        }]
    );
    let (_, used, events, version) = last_perspective_answer(&f);
    assert_eq!(version, "share-summary-v4");
    for record in f.store.events() {
        if let DomainEvent::MaterialRevised(revision) = record.event {
            assert!(used.contains(&revision.body));
            assert!(events.contains(&record.header.event_id));
        }
    }
}

#[tokio::test]
async fn hidden_only_me_revisions_do_not_conflict_at_ai_commit_but_owner_dependencies_do() {
    for summary in [false, true] {
        for hidden in [false, true] {
            let f = Arc::new(Fixture::new().await);
            let registrant = if hidden { f.member } else { f.owner };
            let material = f
                .execute(registrant, material_action("Only me", "Original source"))
                .await
                .unwrap()
                .target_id;
            f.execute(
                registrant,
                claim_action("Uncertainty", "Cited judgment", vec![cite(material)]),
            )
            .await
            .unwrap();
            let (session, mut path) = AiContextPath::prepare(&f, summary).await;
            if let AiContextPath::Summary { materials, .. } = &mut path {
                if !hidden {
                    materials.push(material);
                }
            }
            let reader = AiReader {
                store: f.store.clone(),
            };
            let questions_used = reader
                .session_facts(session)
                .await
                .unwrap()
                .unwrap()
                .0
                .questions_used;
            let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
            let writer = f.clone();
            let model = Arc::new(CaptureModel(Mutex::new(Vec::new())));
            let request_model = model.clone();
            let pending = tokio::spawn(async move {
                path.execute(
                    &writer,
                    writer.store.as_ref(),
                    request_model.as_ref(),
                    writer.ids.as_ref(),
                    session,
                )
                .await
            });
            hold.wait_held().await;
            f.execute(registrant, AiSourceChange::Revise.action(material))
                .await
                .unwrap();
            let before_commit = f.store.event_count();
            hold.release();
            let result = pending.await.unwrap();
            assert_eq!(model.0.lock().len(), usize::from(hidden));
            if hidden {
                assert!(result.is_ok(), "{result:?}");
            } else {
                assert_eq!(result, Err(AiSessionCommandError::Conflict));
                assert_eq!(f.store.event_count(), before_commit);
            }
            assert_eq!(
                reader
                    .session_facts(session)
                    .await
                    .unwrap()
                    .unwrap()
                    .0
                    .questions_used,
                questions_used + u32::from(hidden)
            );
        }
    }
}

#[tokio::test]
async fn material_share_revocation_remains_guarded_before_after_inference_and_at_ai_commit() {
    for summary in [false, true] {
        for at_read in [Some(1), Some(2), None] {
            let f = Arc::new(Fixture::new().await);
            let material = f
                .execute(
                    f.member,
                    material_action("Only me", "DIRECTLY_SHARED_SOURCE"),
                )
                .await
                .unwrap()
                .target_id;
            f.execute(
                f.member,
                claim_action(
                    "Uncertainty",
                    "Shared evidence judgment",
                    vec![cite(material)],
                ),
            )
            .await
            .unwrap();
            let sessions = Arc::new(AiReader {
                store: f.store.clone(),
            });
            let sharing = SharingService::new(f.store.clone(), sessions.clone(), f.store.clone());
            let items = vec![ideapot_wire::ShareSelectionWire::Material {
                material_id: material,
            }];
            let preview = sharing
                .preview(
                    f.member,
                    ideapot_wire::SharingPreviewRequestWire {
                        topic_id: f.topic,
                        items: items.clone(),
                        recipients: vec![f.owner],
                    },
                )
                .await
                .unwrap();
            let shares = handle_share_items(
                ideapot_application::ShareItemsPorts {
                    commit: f.store.as_ref(),
                    reads: f.store.clone(),
                    sessions,
                    content: f.store.clone(),
                    ids: f.ids.as_ref(),
                    clock: &Clock,
                },
                &principal(f.member),
                ideapot_wire::ShareItemsWire {
                    command_id: f.ids.next_uuid(),
                    topic_id: f.topic,
                    items,
                    recipients: vec![f.owner],
                    expected_versions: preview.expected_versions,
                },
            )
            .await
            .unwrap();
            let (session, mut path) = AiContextPath::prepare(&f, summary).await;
            if let AiContextPath::Summary { materials, .. } = &mut path {
                materials.push(material);
            }
            let reader = AiReader {
                store: f.store.clone(),
            };
            let questions_used = reader
                .session_facts(session)
                .await
                .unwrap()
                .unwrap()
                .0
                .questions_used;
            let model = Arc::new(CaptureModel(Mutex::new(Vec::new())));
            if let Some(at_read) = at_read {
                let workbench = ContextChangeOnAiRefresh {
                    store: f.store.clone(),
                    ids: f.ids.clone(),
                    principal: f.member,
                    topic: f.topic,
                    change: AiRefreshChange::StopSharing(shares[0]),
                    at_read,
                    reads: AtomicU64::new(0),
                };
                let expected = if at_read == 1 {
                    AiSessionCommandError::Conflict
                } else {
                    AiSessionCommandError::CallConflict
                };
                assert_eq!(
                    path.execute(&f, &workbench, model.as_ref(), f.ids.as_ref(), session)
                        .await,
                    Err(expected)
                );
                assert_eq!(workbench.reads.load(Ordering::SeqCst), at_read + 1);
                assert_eq!(model.0.lock().len(), usize::from(at_read == 2));
            } else {
                let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
                let writer = f.clone();
                let request_model = model.clone();
                let pending = tokio::spawn(async move {
                    path.execute(
                        &writer,
                        writer.store.as_ref(),
                        request_model.as_ref(),
                        writer.ids.as_ref(),
                        session,
                    )
                    .await
                });
                hold.wait_held().await;
                handle_stop_sharing(
                    ideapot_application::StopSharingPorts {
                        commit: f.store.as_ref(),
                        reads: f.store.clone(),
                        ids: f.ids.as_ref(),
                        clock: &Clock,
                    },
                    &principal(f.member),
                    ideapot_wire::StopSharingWire {
                        command_id: f.ids.next_uuid(),
                        topic_id: f.topic,
                        share_id: shares[0],
                    },
                )
                .await
                .unwrap();
                let after_revocation = f.store.event_count();
                hold.release();
                assert_eq!(pending.await.unwrap(), Err(AiSessionCommandError::Conflict));
                assert_eq!(model.0.lock().len(), 0);
                assert_eq!(f.store.event_count(), after_revocation);
            }
            assert_eq!(
                reader
                    .session_facts(session)
                    .await
                    .unwrap()
                    .unwrap()
                    .0
                    .questions_used,
                questions_used + u32::from(at_read == Some(2))
            );
        }
    }
}

async fn stale_test_question(
    f: &Fixture,
    reader: &AiReader,
    model: &CaptureModel,
    session: Uuid,
    command: Uuid,
    question: &str,
) -> Result<AiSessionResult, AiSessionCommandError> {
    ask_question(
        &ideapot_application::AiSessionModelPorts {
            commit: f.store.as_ref(),
            reader,
            workbench: f.store.as_ref(),
            content: f.store.as_ref(),
            model,
            ids: f.ids.as_ref(),
            clock: &Clock,
        },
        &principal(f.owner),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session,
            command_id: command,
            question: question.into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(12000),
        },
    )
    .await
}

#[tokio::test]
async fn changed_evidence_marks_exact_replays_and_regeneration_excludes_stale_history() {
    use ideapot_application::services::ai_impact::AiImpact;
    use ideapot_wire::AiStaleReasonWire;
    for (change, reason) in [
        (AiSourceChange::Revise, AiStaleReasonWire::EvidenceRevised),
        (AiSourceChange::Withdraw, AiStaleReasonWire::SourceWithdrawn),
        (
            AiSourceChange::AccessLost,
            AiStaleReasonWire::OriginalLocationUnavailable,
        ),
    ] {
        let f = Fixture::new().await;
        let material = f.material("Topic members", "Used source").await;
        let unrelated = f.material("Topic members", "Unused source").await;
        let claim = f
            .claim("Uncertainty", "Cited judgment", vec![cite(material)])
            .await;
        let reader = AiReader {
            store: f.store.clone(),
        };
        let session = perspective_session(&f, &reader).await;
        let model = CaptureModel(Mutex::new(Vec::new()));
        let first_command = f.ids.next_uuid();
        stale_test_question(
            &f,
            &reader,
            &model,
            session,
            first_command,
            "OLD_PRIVATE_QUESTION",
        )
        .await
        .unwrap();
        let first = reader
            .session_content(session)
            .await
            .unwrap()
            .unwrap()
            .turns[0]
            .answer_ref
            .content_id;
        let summary_command = f.ids.next_uuid();
        compose_summary(
            &ideapot_application::AiSessionModelPorts {
                commit: f.store.as_ref(),
                reader: &reader,
                workbench: f.store.as_ref(),
                content: f.store.as_ref(),
                model: &model,
                ids: f.ids.as_ref(),
                clock: &Clock,
            },
            &principal(f.owner),
            ideapot_application::ComposeSummaryRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: session,
                command_id: summary_command,
                turn_ids: vec![first],
                material_ids: vec![material],
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
        )
        .await
        .unwrap();
        let before = reader.session_content(session).await.unwrap().unwrap();
        let summary = before.summaries[0].output.content_id;
        f.execute(f.owner, change.action(material)).await.unwrap();
        let snapshot = f.store.workbench_snapshot(f.topic).await.unwrap().unwrap();
        let view = reader.session_content(session).await.unwrap().unwrap();
        let impact = AiImpact::evaluate(f.owner, &snapshot, &view);
        assert!(impact.stale(first).contains(&reason));
        assert!(impact.stale(summary).contains(&reason));
        assert!(impact
            .stale(summary)
            .contains(&AiStaleReasonWire::DependsOnStaleAnswer));
        // Material changes are not claim corrections, even when the claim cited them.
        assert!(impact
            .impacted_derivatives(&ChangeTarget::Claim { id: claim })
            .is_empty());
        assert!(impact
            .impacted_derivatives(&ChangeTarget::Material { id: unrelated })
            .is_empty());
        let calls = model.0.lock().len();
        let events = f.store.event_count();
        let replay = stale_test_question(
            &f,
            &reader,
            &model,
            session,
            first_command,
            "OLD_PRIVATE_QUESTION",
        )
        .await
        .unwrap();
        assert!(replay.answer.unwrap().stale.contains(&reason));
        let replay_summary = compose_summary(
            &ideapot_application::AiSessionModelPorts {
                commit: f.store.as_ref(),
                reader: &reader,
                workbench: f.store.as_ref(),
                content: f.store.as_ref(),
                model: &model,
                ids: f.ids.as_ref(),
                clock: &Clock,
            },
            &principal(f.owner),
            ideapot_application::ComposeSummaryRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: session,
                command_id: summary_command,
                turn_ids: vec![first],
                material_ids: vec![material],
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
        )
        .await
        .unwrap();
        assert!(replay_summary.answer.unwrap().stale.contains(&reason));
        assert_eq!(model.0.lock().len(), calls);
        assert_eq!(f.store.event_count(), events);
        let rejected = compose_summary(
            &ideapot_application::AiSessionModelPorts {
                commit: f.store.as_ref(),
                reader: &reader,
                workbench: f.store.as_ref(),
                content: f.store.as_ref(),
                model: &model,
                ids: f.ids.as_ref(),
                clock: &Clock,
            },
            &principal(f.owner),
            ideapot_application::ComposeSummaryRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: session,
                command_id: f.ids.next_uuid(),
                turn_ids: vec![first],
                material_ids: Vec::new(),
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
        )
        .await;
        assert!(matches!(
            rejected,
            Err(AiSessionCommandError::Invalid(
                MessageCodeWire::EvidenceChanged
            ))
        ));
        assert_eq!(model.0.lock().len(), calls);
        assert_eq!(f.store.event_count(), events);
        let fresh_command = f.ids.next_uuid();
        let fresh = stale_test_question(
            &f,
            &reader,
            &model,
            session,
            fresh_command,
            "NEW_PRIVATE_QUESTION",
        )
        .await
        .unwrap();
        assert!(fresh.answer.unwrap().stale.is_empty());
        let prompt = model.0.lock().last().unwrap().data.clone();
        assert!(!prompt.contains("OLD_PRIVATE_QUESTION"));
        let marker = if matches!(change, AiSourceChange::Revise) {
            "cited evidence revised; review needed"
        } else {
            "cited evidence withdrawn or unavailable; review needed"
        };
        assert!(prompt.contains(marker));
        let fresh_view = reader.session_content(session).await.unwrap().unwrap();
        let fresh_id = fresh_view.turns.last().unwrap().answer_ref.content_id;
        let fresh_impact = AiImpact::evaluate(f.owner, &snapshot, &fresh_view);
        assert!(fresh_impact.is_stale(first));
        assert!(!fresh_impact.is_stale(fresh_id));
        // Identical model text is not enough to identify a replay: its command
        // envelope must select the fresh output rather than the old one.
        let fresh_replay = stale_test_question(
            &f,
            &reader,
            &model,
            session,
            fresh_command,
            "NEW_PRIVATE_QUESTION",
        )
        .await
        .unwrap();
        assert!(fresh_replay.answer.unwrap().stale.is_empty());
        compose_summary(
            &ideapot_application::AiSessionModelPorts {
                commit: f.store.as_ref(),
                reader: &reader,
                workbench: f.store.as_ref(),
                content: f.store.as_ref(),
                model: &model,
                ids: f.ids.as_ref(),
                clock: &Clock,
            },
            &principal(f.owner),
            ideapot_application::ComposeSummaryRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: session,
                command_id: f.ids.next_uuid(),
                turn_ids: vec![fresh_id],
                material_ids: Vec::new(),
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
        )
        .await
        .unwrap();
        let latest = reader.session_content(session).await.unwrap().unwrap();
        assert_eq!(
            latest.state.questions_used, 4,
            "only new generation commands consume budget"
        );
        assert_eq!(latest.turns.len(), 2, "historical answer remains");
        assert_eq!(latest.summaries.len(), 2, "historical summary remains");
        assert!(!AiImpact::evaluate(f.owner, &snapshot, &latest)
            .is_stale(latest.summaries.last().unwrap().output.content_id));
    }
}

#[tokio::test]
async fn impact_uses_historical_claim_citations_and_propagates_through_prior_answers() {
    use ideapot_application::services::ai_impact::AiImpact;
    let f = Fixture::new().await;
    let material = f.material("Topic members", "Historical citation").await;
    let unrelated = f.material("Topic members", "New citation").await;
    let claim = f
        .claim("Uncertainty", "Judgment", vec![cite(material)])
        .await;
    let reader = AiReader {
        store: f.store.clone(),
    };
    let session = perspective_session(&f, &reader).await;
    let model = CaptureModel(Mutex::new(Vec::new()));
    stale_test_question(&f, &reader, &model, session, f.ids.next_uuid(), "First")
        .await
        .unwrap();
    // The next output uses the prior answer, not the old claim's citation.
    f.execute(
        f.owner,
        WorkbenchActionWire::ReviewClaim {
            claim_id: claim,
            version: 1,
            condition: None,
            state: "Uncertainty".into(),
            evidence: vec![cite(unrelated)],
            result: "Updated citation".into(),
            interprets: None,
        },
    )
    .await
    .unwrap();
    stale_test_question(&f, &reader, &model, session, f.ids.next_uuid(), "Second")
        .await
        .unwrap();
    f.execute(f.owner, AiSourceChange::Revise.action(material))
        .await
        .unwrap();
    let snapshot = f.store.workbench_snapshot(f.topic).await.unwrap().unwrap();
    let view = reader.session_content(session).await.unwrap().unwrap();
    let first = view.turns[0].answer_ref.content_id;
    let second = view.turns[1].answer_ref.content_id;
    let impact = AiImpact::evaluate(f.owner, &snapshot, &view);
    assert!(impact.is_stale(first));
    assert_eq!(
        impact.stale(second),
        vec![ideapot_wire::AiStaleReasonWire::DependsOnStaleAnswer]
    );
    assert_eq!(
        impact.impacted_derivatives(&ChangeTarget::Material { id: material }),
        [first, second].into_iter().collect()
    );
    let mut legacy = view.clone();
    for turn in &mut legacy.turns {
        turn.provenance = None;
    }
    assert!(!AiImpact::evaluate(f.owner, &snapshot, &legacy).is_stale(first));
    let other = Fixture::new().await;
    let other_snapshot = other
        .store
        .workbench_snapshot(other.topic)
        .await
        .unwrap()
        .unwrap();
    // Deterministic fixture ids coincide, so use an explicitly different topic.
    let mut different = other_snapshot;
    different.access.facts.topic_id = Uuid::from_u128(999999);
    assert!(!AiImpact::evaluate(f.owner, &different, &view).is_stale(first));
}

#[tokio::test]
async fn private_evidence_impact_is_viewer_scoped_without_hidden_status_bytes() {
    use ideapot_application::services::ai_impact::AiImpact;
    for change in [
        AiSourceChange::Revise,
        AiSourceChange::Withdraw,
        AiSourceChange::AccessLost,
    ] {
        let f = Fixture::new().await;
        let material = f.material("Only me", "Owner-only source").await;
        f.claim("Uncertainty", "Shared judgment", vec![cite(material)])
            .await;
        let reader = AiReader {
            store: f.store.clone(),
        };
        let session = perspective_session(&f, &reader).await;
        let model = CaptureModel(Mutex::new(Vec::new()));
        stale_test_question(
            &f,
            &reader,
            &model,
            session,
            f.ids.next_uuid(),
            "Private question",
        )
        .await
        .unwrap();
        let view = reader.session_content(session).await.unwrap().unwrap();
        let output = view.turns[0].answer_ref.content_id;
        let before = f.store.workbench_snapshot(f.topic).await.unwrap().unwrap();
        let member_before =
            serde_json::to_vec(&AiImpact::evaluate(f.member, &before, &view).stale(output))
                .unwrap();
        f.execute(f.owner, change.action(material)).await.unwrap();
        let after = f.store.workbench_snapshot(f.topic).await.unwrap().unwrap();
        assert!(AiImpact::evaluate(f.owner, &after, &view).is_stale(output));
        let member = AiImpact::evaluate(f.member, &after, &view);
        assert_eq!(
            serde_json::to_vec(&member.stale(output)).unwrap(),
            member_before
        );
        assert!(member
            .impacted_derivatives(&ChangeTarget::Material { id: material })
            .is_empty());
    }
}

#[tokio::test]
async fn historical_answer_dependencies_are_guarded_even_after_claim_citations_change() {
    let f = Fixture::new().await;
    let material = f.material("Topic members", "Previously cited").await;
    let claim = f
        .claim("Uncertainty", "Judgment", vec![cite(material)])
        .await;
    let (session, path) = AiContextPath::prepare(&f, true).await;
    f.execute(
        f.owner,
        WorkbenchActionWire::ReviewClaim {
            claim_id: claim,
            version: 1,
            condition: None,
            state: "Uncertainty".into(),
            evidence: Vec::new(),
            result: "No longer cites source".into(),
            interprets: None,
        },
    )
    .await
    .unwrap();
    let workbench = ContextChangeOnAiRefresh {
        store: f.store.clone(),
        ids: f.ids.clone(),
        principal: f.owner,
        topic: f.topic,
        change: AiRefreshChange::Workbench(Box::new(AiSourceChange::Revise.action(material))),
        at_read: 1,
        reads: AtomicU64::new(0),
    };
    let model = CaptureModel(Mutex::new(Vec::new()));
    assert_eq!(
        path.execute(&f, &workbench, &model, f.ids.as_ref(), session)
            .await,
        Err(AiSessionCommandError::Conflict)
    );
    assert!(model.0.lock().is_empty());
}

// ---------------------------------------------------------------------------
// SM-C2 (12.32, retrospective A7): one server-read test per record kind the
// requirement "the summary keeps disagreement, uncertainty and access limits"
// lists, each through the real workbench read service and per role. The roles
// are the owner, the related observer (`Fixture::member`), a consultant (an
// admitted member who is not related) and an outsider (not a member, refused
// exactly like a missing topic).
// ---------------------------------------------------------------------------

/// Admits a member who is deliberately not related to the topic.
async fn sm_c2_consultant(f: &Fixture) -> Uuid {
    let consultant = Uuid::from_u128(3);
    f.store.set_handle(consultant, "mara");
    handle_membership(
        f.store.as_ref(),
        f.store.clone(),
        f.ids.as_ref(),
        &Clock,
        &principal(f.owner),
        MembershipRequest {
            command_id: f.ids.next_uuid(),
            topic_id: f.topic,
            member_id: consultant,
            action: MembershipAction::Admit,
        },
    )
    .await
    .unwrap();
    consultant
}

/// The three roles that may read the topic, in a fixed order.
async fn sm_c2_roles(f: &Fixture) -> [(&'static str, Uuid); 3] {
    let consultant = sm_c2_consultant(f).await;
    [
        ("owner", f.owner),
        ("observer", f.member),
        ("consultant", consultant),
    ]
}

/// An outsider is refused the read exactly like a missing topic.
async fn sm_c2_outsider_is_refused(f: &Fixture) {
    let outsider = Uuid::from_u128(99);
    assert_eq!(
        f.service().read(outsider, f.topic).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        f.service().read(outsider, Uuid::from_u128(999)).await,
        Err(WorkbenchError::NotFound)
    );
}

fn sm_c2_claim(view: &TopicWorkbenchWire, id: Uuid) -> &ClaimWire {
    view.claims
        .iter()
        .find(|claim| claim.claim_id == id)
        .unwrap()
}

fn sm_c2_section(view: &TopicWorkbenchWire, code: SummarySectionCode) -> &SummarySectionWire {
    view.summary
        .iter()
        .find(|section| section.section == code)
        .unwrap()
}

#[tokio::test]
async fn sm_c2_open_objection_is_in_the_read_per_role() {
    // The objection is asserted in the read's claim objections. It is NOT a
    // generated `summary` entry (the summary lists disputes, conditions,
    // uncertainty and limits, never objections), so the summary is not used.
    let f = Fixture::new().await;
    let roles = sm_c2_roles(&f).await;
    let private = f.material("Only me", "SECRET_OBJECTION_SOURCE").await;
    let plain_claim = f
        .claim("Uncertainty", "Plain objected claim", Vec::new())
        .await;
    let cited_claim = f
        .claim(
            "Uncertainty",
            "Objected with private source",
            vec![cite(private)],
        )
        .await;
    let raise = |claim_id: Uuid, cited_evidence: Option<MaterialCitationWire>| {
        f.execute(
            f.owner,
            WorkbenchActionWire::RaiseObjection {
                claim_id,
                version: 1,
                cited_evidence,
                reason: "Check this assertion".into(),
            },
        )
    };
    let plain_objection = raise(plain_claim, None).await.unwrap().target_id;
    let cited_objection = raise(cited_claim, Some(cite(private)))
        .await
        .unwrap()
        .target_id;
    for (role, viewer) in roles {
        let view = f.service().read(viewer, f.topic).await.unwrap();
        let plain = &sm_c2_claim(&view, plain_claim).objections;
        assert_eq!(plain.len(), 1, "{role}");
        assert_eq!(plain[0].objection_id, plain_objection, "{role}");
        assert_eq!(plain[0].status, "Reviewing", "{role}");
        assert_eq!(plain[0].raised_by, "junho", "{role}");
        assert_eq!(plain[0].reason, "Check this assertion", "{role}");
        assert_eq!(plain[0].cited_evidence, None, "{role}");
        assert_eq!(plain[0].inaccessible_evidence_count, 0, "{role}");
        let cited = &sm_c2_claim(&view, cited_claim).objections;
        assert_eq!(cited.len(), 1, "{role}");
        assert_eq!(cited[0].objection_id, cited_objection, "{role}");
        assert_eq!(cited[0].status, "Reviewing", "{role}");
        if viewer == f.owner {
            // The registrant of the Only-me source may see what it cites.
            assert_eq!(cited[0].cited_evidence, Some(cite(private)), "{role}");
            assert_eq!(cited[0].inaccessible_evidence_count, 0, "{role}");
        } else {
            // The objection stays; only the cited source is filtered to a count.
            assert_eq!(cited[0].cited_evidence, None, "{role}");
            assert_eq!(cited[0].inaccessible_evidence_count, 1, "{role}");
            let serialized = serde_json::to_string(&view).unwrap();
            assert!(!serialized.contains(&private.to_string()), "{role}");
            assert!(!serialized.contains("SECRET_OBJECTION_SOURCE"), "{role}");
        }
    }
    sm_c2_outsider_is_refused(&f).await;
}

#[tokio::test]
async fn sm_c2_disputes_relation_is_in_the_read_and_summary_per_role() {
    let f = Fixture::new().await;
    let roles = sm_c2_roles(&f).await;
    let shared = f.material("Topic members", "Measured evidence").await;
    let fact = f
        .claim("Verified fact", "Observation", vec![cite(shared)])
        .await;
    let doubt = f
        .claim("Uncertainty", "Unknown operating cost", Vec::new())
        .await;
    f.execute(
        f.owner,
        WorkbenchActionWire::RelateClaim {
            claim_id: doubt,
            related_claim_id: fact,
            kind: "Disputes".into(),
        },
    )
    .await
    .unwrap();
    for (role, viewer) in roles {
        let view = f.service().read(viewer, f.topic).await.unwrap();
        assert_eq!(
            view.relations,
            vec![ClaimRelationWire {
                claim_id: doubt,
                related_claim_id: fact,
                kind: "Disputes".into(),
                status: "unresolved".into(),
            }],
            "{role}"
        );
        let limits = sm_c2_section(&view, SummarySectionCode::Disagreements);
        let dispute = limits
            .items
            .iter()
            .find(|item| item.text.ends_with("— unresolved"))
            .unwrap_or_else(|| panic!("{role}: no unresolved dispute in the summary"));
        assert_eq!(
            dispute.text,
            "Unknown operating cost; valid scope: This topic disputes Observation; valid scope: This topic — unresolved",
            "{role}"
        );
        assert_eq!(dispute.claim_ids, vec![doubt, fact], "{role}");
    }
    sm_c2_outsider_is_refused(&f).await;
}

#[tokio::test]
async fn sm_c2_condition_is_in_the_read_and_summary_per_role() {
    let f = Fixture::new().await;
    let roles = sm_c2_roles(&f).await;
    let assumption = f
        .claim("Conditional assumption", "Pilot scales", Vec::new())
        .await;
    let mut premise_action = claim_action("If premise", "Unlimited budget", Vec::new());
    if let WorkbenchActionWire::RecordClaim { condition, .. } = &mut premise_action {
        *condition = Some("Assume budget for this scenario".into());
    }
    let premise = f.execute(f.owner, premise_action).await.unwrap().target_id;
    for (role, viewer) in roles {
        let view = f.service().read(viewer, f.topic).await.unwrap();
        let claim = sm_c2_claim(&view, assumption);
        assert_eq!(claim.state, "Conditional assumption", "{role}");
        assert_eq!(
            claim.condition.as_deref(),
            Some("Confirm with a pilot"),
            "{role}"
        );
        assert_eq!(claim.scope.as_deref(), Some("This topic"), "{role}");
        let premise_claim = sm_c2_claim(&view, premise);
        assert_eq!(premise_claim.state, "If premise", "{role}");
        assert_eq!(
            premise_claim.condition.as_deref(),
            Some("Assume budget for this scenario"),
            "{role}"
        );
        let conditions = sm_c2_section(&view, SummarySectionCode::Conditions);
        assert!(
            conditions.items.iter().any(|item| {
                item.claim_ids == vec![assumption]
                    && item.text
                        == "Pilot scales — Conditional assumption (unverified); condition: Confirm with a pilot; valid scope: This topic"
            }),
            "{role}"
        );
        assert!(
            conditions.items.iter().any(|item| {
                item.claim_ids == vec![premise]
                    && item.text
                        == "Unlimited budget — If premise (not adopted as true); condition: Assume budget for this scenario; valid scope: This topic"
            }),
            "{role}"
        );
        // The unverified assumption also asks for its own review.
        assert!(
            sm_c2_section(&view, SummarySectionCode::NextActions)
                .items
                .iter()
                .any(|item| {
                    item.claim_ids == vec![assumption]
                        && item.text == "Review conditional assumption: Pilot scales"
                }),
            "{role}"
        );
    }
    sm_c2_outsider_is_refused(&f).await;
}

#[tokio::test]
async fn sm_c2_uncertainty_is_in_the_read_and_summary_per_role() {
    let f = Fixture::new().await;
    let roles = sm_c2_roles(&f).await;
    let uncertainty = f
        .claim("Uncertainty", "Unknown operating cost", Vec::new())
        .await;
    for (role, viewer) in roles {
        let view = f.service().read(viewer, f.topic).await.unwrap();
        let claim = sm_c2_claim(&view, uncertainty);
        assert_eq!(claim.state, "Uncertainty", "{role}");
        assert_eq!(claim.body, "Unknown operating cost", "{role}");
        let limits = sm_c2_section(&view, SummarySectionCode::Disagreements);
        assert!(
            limits.items.iter().any(|item| {
                item.claim_ids == vec![uncertainty]
                    && item.text == "Unknown operating cost — Uncertainty; valid scope: This topic"
            }),
            "{role}"
        );
    }
    sm_c2_outsider_is_refused(&f).await;
}

#[tokio::test]
async fn sm_c2_access_limit_is_only_a_count_per_role() {
    let f = Fixture::new().await;
    let roles = sm_c2_roles(&f).await;
    let shared = f.material("Topic members", "Shared memo").await;
    let hidden = f.material("Only me", "SECRET_HIDDEN_SOURCE_TITLE").await;
    let claim_id = f
        .claim(
            "Conditional assumption",
            "Assumption with a hidden source",
            vec![cite(hidden), cite(shared)],
        )
        .await;
    for (role, viewer) in roles {
        let view = f.service().read(viewer, f.topic).await.unwrap();
        let claim = sm_c2_claim(&view, claim_id);
        let serialized = serde_json::to_string(&view).unwrap();
        if viewer == f.owner {
            // The registrant of the Only-me source sees everything it cites.
            assert_eq!(claim.inaccessible_evidence_count, 0, "{role}");
            assert_eq!(claim.evidence.len(), 2, "{role}");
            assert!(!serialized.contains("you cannot access"), "{role}");
            continue;
        }
        assert_eq!(claim.inaccessible_evidence_count, 1, "{role}");
        assert_eq!(claim.evidence, vec![cite(shared)], "{role}");
        assert!(
            sm_c2_section(&view, SummarySectionCode::Disagreements)
                .items
                .iter()
                .any(|item| item.text
                    == "1 cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal"),
            "{role}"
        );
        // Only the count may survive: no id, title or body of the hidden
        // source (its registrant is also the visible claim's contributor, so
        // the handle itself is by design not asserted absent).
        assert_eq!(view.materials.len(), 1, "{role}");
        assert!(!serialized.contains(&hidden.to_string()), "{role}");
        assert!(!serialized.contains("SECRET_HIDDEN_SOURCE_TITLE"), "{role}");
    }
    sm_c2_outsider_is_refused(&f).await;
}

#[tokio::test]
async fn sm_c2_state_and_history_after_a_material_revision_per_role() {
    let f = Fixture::new().await;
    let roles = sm_c2_roles(&f).await;
    let shared = f.material("Topic members", "Measured evidence").await;
    let claim_id = f
        .claim("Uncertainty", "Rests on v1", vec![cite(shared)])
        .await;
    let before = f.service().read(f.owner, f.topic).await.unwrap();
    f.execute(
        f.owner,
        WorkbenchActionWire::ReviseMaterial {
            material_id: shared,
            version: 1,
            filename: "memo.md".into(),
            body: "# Measured evidence\nPilot numbers changed".into(),
            reason: "Pilot numbers changed".into(),
            attachment: None,
            interpretation: None,
            position: None,
        },
    )
    .await
    .unwrap();
    for (role, viewer) in roles {
        let view = f.service().read(viewer, f.topic).await.unwrap();
        assert!(view.topic_version > before.topic_version, "{role}");
        let material = Fixture::material_wire(&view, shared);
        assert_eq!(material.version, 2, "{role}");
        // The earlier state is still in history, with the reason of the change.
        assert_eq!(material.versions.len(), 2, "{role}");
        assert_eq!(material.versions[0].version, 1, "{role}");
        assert_eq!(material.versions[1].version, 2, "{role}");
        assert_eq!(
            material.versions[1].reason.as_deref(),
            Some("Pilot numbers changed"),
            "{role}"
        );
        // Only the registrant may revise it again.
        assert_eq!(material.can_revise, viewer == f.owner, "{role}");
        // The claim still cites the earlier version and is now stale.
        let claim = sm_c2_claim(&view, claim_id);
        assert_eq!(claim.evidence, vec![cite(shared)], "{role}");
        assert!(view.claim_cited_evidence_changed(claim), "{role}");
        assert_eq!(
            view.claim_review_need(claim),
            Some(ClaimReviewNeedWire::CitedEvidenceChanged),
            "{role}"
        );
    }
    // A review against the new version clears the staleness and keeps the
    // earlier state in the claim's review history.
    f.execute(
        f.owner,
        WorkbenchActionWire::ReviewClaim {
            claim_id,
            version: 1,
            condition: None,
            state: "Uncertainty".into(),
            evidence: vec![MaterialCitationWire {
                material_id: shared,
                version: 2,
            }],
            result: "Re-read the revised memo".into(),
            interprets: None,
        },
    )
    .await
    .unwrap();
    for (role, viewer) in roles {
        let view = f.service().read(viewer, f.topic).await.unwrap();
        let claim = sm_c2_claim(&view, claim_id);
        assert!(!view.claim_cited_evidence_changed(claim), "{role}");
        assert_eq!(view.claim_review_need(claim), None, "{role}");
        let review = claim.review_history.last().unwrap();
        assert_eq!(
            review.previous_state.as_deref(),
            Some("Uncertainty"),
            "{role}"
        );
        assert_eq!(
            review.result.as_deref(),
            Some("Re-read the revised memo"),
            "{role}"
        );
        assert_eq!(
            Fixture::material_wire(&view, shared).versions.len(),
            2,
            "{role}"
        );
    }
    sm_c2_outsider_is_refused(&f).await;
}

fn profile_action(
    version: u64,
    requirements: &str,
    owner: &str,
    reason: &str,
) -> WorkbenchActionWire {
    WorkbenchActionWire::ReviseProfile {
        profile_version: version,
        requirements: requirements.into(),
        constraints: format!("Constraints after {requirements}"),
        desired_outputs: format!("Outputs after {requirements}"),
        product_owner: owner.into(),
        reason: reason.into(),
    }
}

#[tokio::test]
async fn profile_revisions_are_versioned_shared_and_visible_to_every_member() {
    let f = Fixture::new().await;
    // Before any revision the profile is empty and the creator is the product owner.
    let view = f.service().read(f.member, f.topic).await.unwrap();
    assert_eq!(view.profile.version, 0);
    assert_eq!(view.profile.product_owner, "junho");
    assert!(view.profile.requirements.is_empty() && view.profile.history.is_empty());
    let before = view.topic_version;

    // Any authorized member may update the three texts; the owner stays.
    f.execute(
        f.member,
        profile_action(0, "Ship in Q1", "junho", "Scope call"),
    )
    .await
    .unwrap();
    let view = f.service().read(f.owner, f.topic).await.unwrap();
    assert_eq!(view.profile.version, 1);
    assert_eq!(view.profile.requirements, "Ship in Q1");
    assert_eq!(view.profile.constraints, "Constraints after Ship in Q1");
    assert_eq!(view.profile.desired_outputs, "Outputs after Ship in Q1");
    assert_eq!(view.profile.product_owner, "junho");
    let change = view.profile.change.as_ref().unwrap();
    assert_eq!(
        (change.reason.as_str(), change.changed_by.as_str()),
        ("Scope call", "jimin")
    );
    // The revision is shared context: it advances the topic version like a purpose revision.
    assert_eq!(view.topic_version, before + 1);

    // A revision drafted against an older read is a conflict and records nothing.
    let events = f.store.event_count();
    assert_eq!(
        f.execute(f.owner, profile_action(0, "Stale", "junho", "Stale"))
            .await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.store.event_count(), events);

    // The same command retried replays; the content identity is kept across versions.
    let request = f.request(profile_action(1, "Ship in Q2", "junho", "Moved"));
    let first = f.retry(f.owner, request.clone()).await.unwrap();
    assert_eq!(first, f.retry(f.owner, request).await.unwrap());
    let profile_events: Vec<_> = f
        .store
        .events()
        .into_iter()
        .filter_map(|recorded| match recorded.event {
            DomainEvent::TopicProfileRevised(event) => Some(event),
            _ => None,
        })
        .collect();
    assert_eq!(profile_events.len(), 2);
    assert_eq!(
        profile_events[1].requirements.content_id,
        profile_events[0].requirements.content_id
    );
    assert_eq!(profile_events[1].requirements.version, 2);

    // Every member reads the new values and the whole history.
    let view = f.service().read(f.member, f.topic).await.unwrap();
    assert_eq!(view.profile.version, 2);
    assert_eq!(view.profile.requirements, "Ship in Q2");
    let history: Vec<_> = view
        .profile
        .history
        .iter()
        .map(|entry| {
            (
                entry.version,
                entry.requirements.as_str(),
                entry.reason.as_str(),
            )
        })
        .collect();
    assert_eq!(
        history,
        [(1, "Ship in Q1", "Scope call"), (2, "Ship in Q2", "Moved")]
    );

    // A person outside the topic reads nothing and cannot write.
    let outsider = Uuid::from_u128(9);
    assert!(f.service().read(outsider, f.topic).await.is_err());
    assert_eq!(
        f.execute(outsider, profile_action(2, "No", "junho", "No"))
            .await,
        Err(WorkbenchError::NotFound)
    );
    // Texts may be cleared, a reason may not be missing.
    f.execute(f.owner, profile_action(2, "", "junho", "Dropped"))
        .await
        .unwrap();
    assert!(matches!(
        f.execute(f.owner, profile_action(3, "x", "junho", " "))
            .await,
        Err(WorkbenchError::Invalid(_))
    ));
}

#[tokio::test]
async fn only_the_current_owner_reassigns_the_product_owner_to_a_current_member() {
    let f = Fixture::new().await;
    let outsider = Uuid::from_u128(3);
    f.store.set_handle(outsider, "outsider");
    let events = f.store.event_count();
    // A member who is not the owner cannot take or hand over the ownership.
    for target in ["jimin", "outsider"] {
        let refused = f
            .execute(f.member, profile_action(0, "Q", target, "Take over"))
            .await;
        assert!(
            matches!(refused, Err(WorkbenchError::Invalid(_))),
            "{target}: {refused:?}"
        );
    }
    // The owner cannot name a person who is not a member, or an unknown handle.
    for target in ["outsider", "nobody"] {
        let refused = f
            .execute(f.owner, profile_action(0, "Q", target, "Hand over"))
            .await;
        assert_eq!(
            refused,
            Err(WorkbenchError::Invalid(MessageCodeWire::OwnerNotMember)),
            "{target}"
        );
    }
    assert_eq!(f.store.event_count(), events);
    let view = f.service().read(f.owner, f.topic).await.unwrap();
    assert_eq!(
        (view.profile.version, view.profile.product_owner.as_str()),
        (0, "junho")
    );

    // The owner hands the ownership to a member; access does not change.
    let members_before = f
        .store
        .topic_access_snapshot(f.topic)
        .await
        .unwrap()
        .unwrap()
        .facts
        .members;
    f.execute(f.owner, profile_action(0, "Q", "jimin", "Jimin leads"))
        .await
        .unwrap();
    let snapshot = f
        .store
        .topic_access_snapshot(f.topic)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(snapshot.facts.members, members_before);
    let view = f.service().read(f.owner, f.topic).await.unwrap();
    assert_eq!(view.profile.product_owner, "jimin");
    assert_eq!(view.profile.history[0].product_owner, "jimin");

    // The former owner is an ordinary member now: they may edit the texts but not the owner.
    f.execute(f.owner, profile_action(1, "Q2", "jimin", "Wording"))
        .await
        .unwrap();
    assert!(matches!(
        f.execute(f.owner, profile_action(2, "Q3", "junho", "Take back"))
            .await,
        Err(WorkbenchError::Invalid(_))
    ));
    f.execute(f.member, profile_action(2, "Q3", "junho", "Back to junho"))
        .await
        .unwrap();
    let view = f.service().read(f.member, f.topic).await.unwrap();
    assert_eq!(view.profile.product_owner, "junho");
}
