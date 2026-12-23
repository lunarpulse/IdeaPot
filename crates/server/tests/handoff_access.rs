// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Request-scoped S-10 external handoff through the server functions: every
//! current member (related or not) reads the same identifier-free candidates
//! and previews the same bundle bytes, whose SHA-256 this test computes on its
//! own; outsiders, removed members, unknown and unparseable topics and a
//! missing principal all get the same `not found`; every left-out item names
//! its fixed reason; invalid input reaches the browser in its fixed wording;
//! an Only-me meaning source is named to its owner only and leaves no trace
//! for anyone else; and neither read writes anything.
//!
//! Exports and delivery statements (7.9): an export rebuilds exactly the
//! previewed bytes and records them once, a retry of the same command returns
//! the same receipt (with the bytes only while the topic still builds them),
//! the same command with another input is a conflict, a removed member's
//! retry is `not found` rather than a replay, every refusal is its fixed
//! sentence and writes nothing, and every current member reads the same
//! records, which carry handles but no identifier.
//!
//! The server keeps one global application state, so the scenarios run in one
//! test over one store, each in its own named step.
#![cfg(feature = "server")]

mod support {
    pub mod refusal;
}
use ideapot_application::{
    delivery_stream_id, handle_membership, handle_open_topic,
    ports::identity::{with_request_principal, RequestIdentity},
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        inspection::{contains_uuid, json_keys as keys},
        render_stub::StubContentRenderPort,
    },
    DeliveryEvent, DomainEvent, MembershipAction, MembershipRequest, OpenTopicRequest, Principal,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    sha2::{Digest, Sha256},
    Uuid,
};
use ideapot_web::{
    agreement::{read_topic_agreement, submit_agreement},
    app_state::{init_app_state, AppState},
    artifacts::{
        generate_artifact,
        handoff::{confirm_handoff_delivery, export_handoff},
        preview_handoff, read_artifacts, read_handoff_candidates,
        read_handoff_candidates_reflected,
    },
    concept::{correct_meaning, create_concept, read_concepts, record_relation},
    official::officialize_decision,
    understanding::submit_understanding,
    workbench::submit_workbench,
};
use ideapot_wire::MessageCodeWire;
use ideapot_wire::RefusalFieldWire;
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire, OfficializeDecisionWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    workbench::{MaterialCitationWire, WorkbenchActionWire, WorkbenchCommandWire},
    ArtifactsWire, BundleAgreementStateV1, BundleArtifactKindV1, BundleClaimStateV1,
    BundleClientReviewStateV1, BundleEndV1, BundleEvidenceV1, BundleMarkingV1,
    BundleOmissionKindV1, BundleOmissionV1, BundlePointKindV1, BundlePointStateV1,
    BundleRelationKindV1, BundleSourceV1, ConceptSourceChoiceWire, ConceptSourceKindWire,
    ConceptsWire, CorrectMeaningWire, CreateConceptWire, GenerateArtifactWire, HandoffBundleV1,
    HandoffCandidatesWire, HandoffDeliveryReceiptWire, HandoffDeliveryRecordWire,
    HandoffDeliveryRequestWire, HandoffExcludedWire, HandoffExportReceiptWire,
    HandoffExportRequestWire, HandoffItemWire, HandoffMeaningWire, HandoffPreviewRequestWire,
    HandoffPreviewWire, HandoffSelectionWire, MeaningEndWire, RecordRelationWire,
    ReflectedReadWire, RelationTypeWire, HANDOFF_BUNDLE_FORMAT, HANDOFF_BUNDLE_SCHEMA_VERSION,
    HANDOFF_SCOPE_NOTICE, HANDOFF_STATES_NOTICE,
};
use std::sync::Arc;
use support::refusal::refusal;

const TOPIC_TITLE: &str = "Handoff topic";
const TOPIC_PURPOSE: &str = "Hand the pilot to an agent";
const WORDING: &str = "Run a bounded pilot";
const MATERIAL_TITLE: &str = "Pilot log";
const PREMISE: &str = "Two teams keep written decisions";
const PREMISE_CONDITION: &str = "Confirm with the decision log audit";
const INVARIANT: &str = "Keep a rollback path";
const PRIVATE_TITLE: &str = "SECRET_ONLY_ME_TITLE";
const PRIVATE_BODY: &str = "SECRET_ONLY_ME_BODY";
const TARGET: &str = "Implementation agent";
const PURPOSE: &str = "Plan the first slice";
const CORRECTED: &str = "A person or company that pays";

const OFFICIAL_TITLE: &str = "Official record v1";
const PRD_TITLE: &str = "PRD draft v1";
const ACCOUNT_TITLE: &str = "Concept 1: Account";
const CUSTOMER_TITLE: &str = "Concept 2: Customer";
const TENANT_TITLE: &str = "Concept 3: Tenant";
const RELATION_TITLE: &str = "Relation 1: Concept 1 meaning 1 depends on Concept 2 meaning 2";

const NOT_CONFIRMED: &str = "Not included: external sharing was not confirmed for this item.";
const CHANGED: &str = "Not included: it changed after you chose it. Check it and confirm again.";
const NEED_OFFICIAL: &str =
    "Not included: also select and confirm the official record it is based on.";
const NEED_CONCEPTS: &str = "Not included: also select and confirm both related concepts.";
const SELECTION_CHANGED: MessageCodeWire = MessageCodeWire::HandoffSelectionChanged;

const PREVIEW_AGAIN: MessageCodeWire = MessageCodeWire::HandoffPreviewAgain;
const CONFIRM_EVERY_ITEM: MessageCodeWire = MessageCodeWire::HandoffConfirmItems;
const NOT_ALL_INCLUDED: MessageCodeWire = MessageCodeWire::HandoffNotAllIncluded;
const BUNDLE_CHANGED: MessageCodeWire = MessageCodeWire::HandoffBundleChanged;
const ENTER_DELIVERY_DATE: MessageCodeWire = MessageCodeWire::Required {
    field: RefusalFieldWire::DeliveryDate,
};
const DELIVERED_IN_FUTURE: MessageCodeWire = MessageCodeWire::DeliveryInFuture;
const DELIVERED_BEFORE_EXPORT: MessageCodeWire = MessageCodeWire::DeliveryBeforeExport;
const CONFIRM_FILE: MessageCodeWire = MessageCodeWire::ConfirmDelivery;
const ALREADY_DELIVERED: MessageCodeWire = MessageCodeWire::AlreadyDelivered;
const EXPORT_CHANGED: MessageCodeWire = MessageCodeWire::HandoffExportChanged;
const CONFLICT: MessageCodeWire = MessageCodeWire::ContextChanged;

/// One UTC day in microseconds.
const DAY: i64 = 86_400_000_000;
/// The frozen test clock (1_700_000_000_000 ms) in microseconds: every
/// export and delivery is recorded at this time.
const NOW_MICROS: i64 = 1_700_000_000_000_000;
/// The UTC midnight that starts the clock's day (2023-11-14).
const TODAY: i64 = 1_699_920_000_000_000;

/// Every account handle of the fixture; none may reach a candidate or a
/// bundle.
const HANDLES: [&str; 5] = ["junho", "jimin", "seoyeon", "dohyun", "outsider"];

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

/// The lower-case hex SHA-256 of `bytes`, written independently of the
/// service's encoder.
fn sha_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn shared_candidates(mut read: HandoffCandidatesWire) -> String {
    read.read_at_micros = 0;
    serde_json::to_string(&read).expect("candidates DTO")
}

fn shared_preview(mut read: HandoffPreviewWire) -> String {
    read.read_at_micros = 0;
    serde_json::to_string(&read).expect("preview DTO")
}

async fn candidates(who: Option<Uuid>, topic: String) -> Result<HandoffCandidatesWire, String> {
    with_request_principal(who.map(actor), read_handoff_candidates(topic))
        .await
        .map_err(|error| error.to_string())
}

async fn reflected(who: Option<Uuid>, topic: String) -> Result<HandoffCandidatesWire, String> {
    with_request_principal(
        who.map(actor),
        read_handoff_candidates_reflected(topic, None),
    )
    .await
    .map(|read| match read {
        ReflectedReadWire::Ready { value, .. } => value,
        ReflectedReadWire::Pending => panic!("a read without a minimum is ready"),
    })
    .map_err(|error| error.to_string())
}

async fn preview(
    who: Option<Uuid>,
    request: HandoffPreviewRequestWire,
) -> Result<HandoffPreviewWire, String> {
    with_request_principal(who.map(actor), preview_handoff(request))
        .await
        .map_err(|error| error.to_string())
}

fn request(topic: Uuid, items: Vec<HandoffSelectionWire>) -> HandoffPreviewRequestWire {
    HandoffPreviewRequestWire {
        topic_id: topic,
        target: TARGET.into(),
        purpose: PURPOSE.into(),
        items,
        redelivers: None,
    }
}

async fn export(
    who: Option<Uuid>,
    request: HandoffExportRequestWire,
) -> Result<HandoffExportReceiptWire, String> {
    with_request_principal(who.map(actor), export_handoff(request))
        .await
        .map_err(|error| error.to_string())
}

async fn confirm(
    who: Option<Uuid>,
    request: HandoffDeliveryRequestWire,
) -> Result<HandoffDeliveryReceiptWire, String> {
    with_request_principal(who.map(actor), confirm_handoff_delivery(request))
        .await
        .map_err(|error| error.to_string())
}

/// An export of `items` under a new command id, naming the previewed digest.
fn export_request(
    topic: Uuid,
    items: Vec<HandoffSelectionWire>,
    sha: &str,
) -> HandoffExportRequestWire {
    HandoffExportRequestWire {
        topic_id: topic,
        command_id: Uuid::now_v7(),
        target: TARGET.into(),
        purpose: PURPOSE.into(),
        items,
        bundle_sha256: sha.into(),
        redelivers: None,
    }
}

/// A delivery statement under a new command id.
fn delivery_request(topic: Uuid, export: u64, day: i64) -> HandoffDeliveryRequestWire {
    HandoffDeliveryRequestWire {
        topic_id: topic,
        command_id: Uuid::now_v7(),
        export,
        delivered_on_micros: day,
        acknowledged: true,
    }
}

/// A receipt's JSON without its opaque cursor, for identifier scans.
fn receipt_text<T: serde::Serialize>(receipt: &T) -> String {
    let mut value = serde_json::to_value(receipt).expect("receipt DTO");
    value
        .as_object_mut()
        .expect("a receipt object")
        .remove("cursor")
        .expect("a cursor");
    value.to_string()
}

fn yes(item: HandoffItemWire) -> HandoffSelectionWire {
    HandoffSelectionWire {
        item,
        confirmed: true,
    }
}

fn no(item: HandoffItemWire) -> HandoffSelectionWire {
    HandoffSelectionWire {
        item,
        confirmed: false,
    }
}

/// Every candidate of `read`, confirmed.
fn chosen(read: &HandoffCandidatesWire) -> Vec<HandoffSelectionWire> {
    read.items
        .iter()
        .map(|candidate| yes(candidate.item.clone()))
        .collect()
}

/// The item of the candidate titled `title`.
fn item_titled(read: &HandoffCandidatesWire, title: &str) -> HandoffItemWire {
    read.items
        .iter()
        .find(|candidate| candidate.title == title)
        .unwrap_or_else(|| panic!("no candidate {title}"))
        .item
        .clone()
}

fn titles(rows: &[HandoffExcludedWire]) -> Vec<(&str, &str)> {
    rows.iter()
        .map(|row| (row.title.as_str(), row.reason.as_str()))
        .collect()
}

fn included(read: &HandoffPreviewWire) -> Vec<&str> {
    read.included.iter().map(|row| row.title.as_str()).collect()
}

fn concept_item(concept: u64, meanings: &[(u64, u64)]) -> HandoffItemWire {
    HandoffItemWire::Concept {
        concept,
        meanings: meanings
            .iter()
            .map(|&(meaning, version)| HandoffMeaningWire { meaning, version })
            .collect(),
    }
}

/// No account UUID and no account handle in `text`.
fn assert_no_identity(text: &str) {
    assert!(!contains_uuid(text), "no UUID: {text}");
    for handle in HANDLES {
        assert!(!text.contains(handle), "no handle {handle}: {text}");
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

fn material(title: &str, audience: &str, body: &str) -> WorkbenchActionWire {
    WorkbenchActionWire::RegisterMaterial {
        filename: "log.md".into(),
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
    }
}

/// The bundle decoded from the JSON text a read carries.
fn bundle_of(read: &HandoffPreviewWire) -> HandoffBundleV1 {
    serde_json::from_str(read.bundle_json.as_deref().expect("a bundle")).expect("bundle JSON")
}

fn conditional_claim(body: &str, evidence: Uuid) -> WorkbenchActionWire {
    WorkbenchActionWire::RecordClaim {
        body: body.into(),
        form: "Claim".into(),
        state: "Conditional assumption".into(),
        evidence: vec![MaterialCitationWire {
            material_id: evidence,
            version: 1,
        }],
        condition: Some(PREMISE_CONDITION.into()),
        scope: None,
        review_result: None,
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

async fn generate_prd(who: Uuid, topic: Uuid) {
    let read: ArtifactsWire =
        with_request_principal(Some(actor(who)), read_artifacts(topic.to_string()))
            .await
            .expect("artifact read");
    with_request_principal(
        Some(actor(who)),
        generate_artifact(GenerateArtifactWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            kind: "prd".into(),
            topic_version: read.topic_version,
            official_version: read.official_stream_version,
            generated_version: read.generated_version,
        }),
    )
    .await
    .expect("PRD generated");
}

async fn concepts(who: Uuid, topic: Uuid) -> ConceptsWire {
    with_request_principal(Some(actor(who)), read_concepts(topic.to_string()))
        .await
        .expect("concept read")
}

/// The S-06 source choice of the material titled `title` in `read`.
fn material_source(read: &ConceptsWire, title: &str) -> ConceptSourceChoiceWire {
    let found = read
        .material_candidates
        .iter()
        .find(|candidate| candidate.title == title)
        .unwrap_or_else(|| panic!("no material candidate {title}"));
    ConceptSourceChoiceWire {
        kind: ConceptSourceKindWire::Material,
        handle: found.handle,
        version: found.version,
    }
}

/// Creates a concept under `read`'s candidate snapshot with `sources`.
async fn create(
    who: Uuid,
    topic: Uuid,
    (term, text): (&str, &str),
    read: &ConceptsWire,
    sources: Vec<ConceptSourceChoiceWire>,
) {
    with_request_principal(
        Some(actor(who)),
        create_concept(CreateConceptWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            term: term.into(),
            text: text.into(),
            candidate_snapshot: read.candidate_snapshot,
            sources,
        }),
    )
    .await
    .expect("concept created");
}

async fn relate(who: Uuid, topic: Uuid, from: MeaningEndWire, to: MeaningEndWire) {
    let read = concepts(who, topic).await;
    with_request_principal(
        Some(actor(who)),
        record_relation(RecordRelationWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            from,
            to,
            relation_type: RelationTypeWire::DependsOn,
            condition: String::new(),
            candidate_snapshot: read.candidate_snapshot,
            sources: Vec::new(),
        }),
    )
    .await
    .expect("relation recorded");
}

async fn correct(who: Uuid, topic: Uuid, (concept, meaning, version): (u64, u64, u64)) {
    let read = concepts(who, topic).await;
    with_request_principal(
        Some(actor(who)),
        correct_meaning(CorrectMeaningWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            concept,
            meaning,
            version,
            text: CORRECTED.into(),
            reason: "Companies pay too".into(),
            candidate_snapshot: read.candidate_snapshot,
            sources: Vec::new(),
        }),
    )
    .await
    .expect("meaning corrected");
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

/// The topic and its people: `owner` and `a` are related members, `b` and
/// `c` members who are not related (`c` is removed at the end), `outsider`
/// a member of another topic only.
struct World {
    store: Arc<MemoryCommitPort>,
    topic: Uuid,
    owner: Uuid,
    a: Uuid,
    b: Uuid,
    c: Uuid,
    outsider: Uuid,
}

impl World {
    fn members(&self) -> [Uuid; 4] {
        [self.owner, self.a, self.b, self.c]
    }
}

/// A topic members material, a conditional premise citing it, an invariant,
/// official record v1 (the related members align and agree; `a`
/// officializes), a PRD draft a member who is not related generates, two
/// concepts and a relation between them, all through the server functions.
async fn record_the_shared_topic_content(w: &World) {
    let pilot_log = workbench(
        w.owner,
        w.topic,
        material(MATERIAL_TITLE, "Topic members", "Day one notes"),
    )
    .await;
    let premise = workbench(w.owner, w.topic, conditional_claim(PREMISE, pilot_log)).await;
    workbench(
        w.owner,
        w.topic,
        WorkbenchActionWire::ProposeInvariant {
            statement: INVARIANT.into(),
            source: "Safety review".into(),
            applicability: "Every pilot run".into(),
        },
    )
    .await;
    let question = understanding(
        w.owner,
        w.topic,
        UnderstandingActionWire::PoseKeyQuestion {
            question: "Which teams join the pilot?".into(),
        },
    )
    .await;
    let t0 = version(w.owner, w.topic).await;
    for who in [w.owner, w.a] {
        understanding(
            who,
            w.topic,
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
        w.owner,
        w.topic,
        AgreementActionWire::ProposeDecision {
            topic_version: t0,
            wording: WORDING.into(),
            conditions: String::new(),
            uncertainty: String::new(),
            premises: vec![premise],
        },
    )
    .await;
    for (who, audience) in [(w.owner, "Holder"), (w.a, "RelatedMembers")] {
        agreement(
            who,
            w.topic,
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
        Some(actor(w.a)),
        officialize_decision(OfficializeDecisionWire {
            command_id: Uuid::now_v7(),
            topic_id: w.topic,
            topic_version: t0,
            wording_version: 1,
        }),
    )
    .await
    .expect("officialize");
    generate_prd(w.b, w.topic).await;
    let read = concepts(w.owner, w.topic).await;
    create(
        w.owner,
        w.topic,
        ("Account", "A billing entity"),
        &read,
        Vec::new(),
    )
    .await;
    let read = concepts(w.owner, w.topic).await;
    create(
        w.owner,
        w.topic,
        ("Customer", "A person who pays"),
        &read,
        Vec::new(),
    )
    .await;
    relate(
        w.owner,
        w.topic,
        MeaningEndWire {
            concept: 1,
            meaning: 1,
            version: 1,
        },
        MeaningEndWire {
            concept: 2,
            meaning: 2,
            version: 1,
        },
    )
    .await;
}

/// A non-member, an unknown topic, an unparseable id and a missing principal
/// are the same `not found` for both candidate reads and the preview, and
/// refusing writes nothing.
async fn strangers_unknown_and_unparseable_topics_get_the_same_not_found(
    w: &World,
    reference: &HandoffCandidatesWire,
) {
    let not_found = refusal(MessageCodeWire::NotFound);
    let before = w.store.event_count();
    let all = chosen(reference);
    let mut errors = Vec::new();
    for target in [w.topic, Uuid::now_v7()] {
        errors.push(candidates(Some(w.outsider), target.to_string()).await);
        errors.push(reflected(Some(w.outsider), target.to_string()).await);
    }
    let unknown = Uuid::now_v7();
    errors.push(candidates(Some(w.a), unknown.to_string()).await);
    errors.push(reflected(Some(w.a), unknown.to_string()).await);
    errors.push(candidates(None, w.topic.to_string()).await);
    errors.push(reflected(None, w.topic.to_string()).await);
    for invalid in ["not-an-id", "", " ", "1"] {
        errors.push(candidates(Some(w.a), invalid.into()).await);
        errors.push(reflected(Some(w.a), invalid.into()).await);
    }
    for error in errors {
        assert_eq!(error, Err(not_found.clone()));
    }
    let mut previews = Vec::new();
    for target in [w.topic, Uuid::now_v7()] {
        previews.push(preview(Some(w.outsider), request(target, all.clone())).await);
    }
    previews.push(preview(Some(w.a), request(unknown, all.clone())).await);
    previews.push(preview(None, request(w.topic, all.clone())).await);
    for result in previews {
        assert_eq!(result, Err(not_found.clone()));
    }
    assert!(!contains_uuid(&not_found));
    assert_eq!(w.store.event_count(), before, "refusals write nothing");
    // The same requests from a member are answered: the refusals above are
    // about the asker, not the request.
    assert!(candidates(Some(w.a), w.topic.to_string()).await.is_ok());
    assert!(preview(Some(w.a), request(w.topic, all)).await.is_ok());
}

/// Every current member, related or not, reads the same identifier-free
/// candidate DTO, re-read and reflected alike; its key sets are fixed.
async fn every_member_reads_the_same_identifier_free_candidates(
    w: &World,
) -> HandoffCandidatesWire {
    let reference = candidates(Some(w.owner), w.topic.to_string())
        .await
        .expect("owner candidates");
    assert_eq!(
        keys_of(&reference),
        [
            "items",
            "read_at_micros",
            "records",
            "records_total",
            "schema_version",
            "topic_version"
        ]
    );
    assert!(reference.records.is_empty(), "nothing is exported yet");
    assert_eq!(reference.records_total, 0);
    assert!(serde_json::to_string(&reference)
        .unwrap()
        .contains("\"records\":[],\"records_total\":0"));
    assert_eq!(reference.schema_version, 1);
    assert_eq!(
        reference
            .items
            .iter()
            .map(|candidate| candidate.title.as_str())
            .collect::<Vec<_>>(),
        [
            OFFICIAL_TITLE,
            PRD_TITLE,
            ACCOUNT_TITLE,
            CUSTOMER_TITLE,
            RELATION_TITLE
        ]
    );
    for candidate in &reference.items {
        assert_eq!(keys_of(candidate), ["item", "lineage", "note", "title"]);
    }
    let items: Vec<_> = reference
        .items
        .iter()
        .map(|candidate| candidate.item.clone())
        .collect();
    assert_eq!(
        items,
        [
            HandoffItemWire::OfficialRecord {
                official_version: 1
            },
            HandoffItemWire::ArtifactDraft {
                artifact_kind: BundleArtifactKindV1::Prd,
                version: 1
            },
            concept_item(1, &[(1, 1)]),
            concept_item(2, &[(2, 1)]),
            HandoffItemWire::Relation {
                relation: 1,
                version: 1
            },
        ]
    );
    assert_eq!(keys_of(&items[0]), ["kind", "official_version"]);
    assert_eq!(keys_of(&items[1]), ["artifact_kind", "kind", "version"]);
    assert_eq!(keys_of(&items[2]), ["concept", "kind", "meanings"]);
    let HandoffItemWire::Concept { meanings, .. } = &items[2] else {
        panic!("a concept item");
    };
    assert_eq!(keys_of(&meanings[0]), ["meaning", "version"]);
    assert_eq!(keys_of(&items[4]), ["kind", "relation", "version"]);
    // Optional fields serialize as null.
    assert_eq!(reference.items[0].note, None);
    assert!(serde_json::to_string(&reference.items[0])
        .unwrap()
        .contains("\"note\":null"));
    assert_eq!(reference.items[1].note, None, "the draft is current");
    assert!(reference.items[1]
        .lineage
        .starts_with("Lineage: official record v1, "));
    for index in [2, 3] {
        assert_eq!(
            reference.items[index].lineage,
            "Lineage: 0 sources every member can see"
        );
    }
    assert_eq!(reference.items[4].lineage, "Lineage: concepts 1 and 2");

    let wire = shared_candidates(reference.clone());
    for who in w.members() {
        for read in [
            candidates(Some(who), w.topic.to_string()).await,
            candidates(Some(who), w.topic.to_string()).await,
            reflected(Some(who), w.topic.to_string()).await,
        ] {
            let read = read.expect("member candidates");
            let text = serde_json::to_string(&read).unwrap();
            assert_no_identity(&text);
            assert!(!text.contains("SECRET_"), "{text}");
            assert_eq!(shared_candidates(read), wire);
        }
    }
    reference
}

/// Every member previews the same bundle bytes and hash; the hash is the
/// SHA-256 of exactly those bytes; every DTO and bundle level has a fixed key
/// set; and previewing writes nothing.
async fn every_member_previews_the_same_bundle_bytes_with_an_independent_sha(
    w: &World,
    reference: &HandoffCandidatesWire,
) {
    let all = chosen(reference);
    let before = w.store.event_count();
    let first = preview(Some(w.owner), request(w.topic, all.clone()))
        .await
        .expect("owner preview");
    assert_eq!(
        keys_of(&first),
        [
            "bundle_json",
            "bundle_sha256",
            "excluded",
            "exportable",
            "included",
            "read_at_micros",
            "schema_version",
            "topic_version"
        ]
    );
    assert!(first.exportable, "every chosen item is included");
    assert_eq!(first.schema_version, 1);
    assert_eq!(first.topic_version, reference.topic_version);
    assert_eq!(
        included(&first),
        [
            OFFICIAL_TITLE,
            PRD_TITLE,
            ACCOUNT_TITLE,
            CUSTOMER_TITLE,
            RELATION_TITLE
        ]
    );
    assert_eq!(keys_of(&first.included[0]), ["title"]);
    assert!(first.excluded.is_empty(), "{:?}", first.excluded);
    let json = first.bundle_json.clone().expect("bundle bytes");
    let bundle: HandoffBundleV1 = serde_json::from_str(&json).expect("bundle JSON");
    let sha = first.bundle_sha256.clone().expect("bundle hash");
    assert_eq!(sha.len(), 64);
    assert_eq!(sha, sha_hex(json.as_bytes()), "the hash names the bytes");
    assert_eq!(json, serde_json::to_string_pretty(&bundle).unwrap());
    assert_eq!(
        serde_json::from_str::<HandoffBundleV1>(&json).expect("bundle JSON"),
        bundle
    );
    assert_no_identity(&json);
    assert!(!json.contains("SECRET_"), "{json}");

    // The bundle and every nested level, key by key.
    assert_eq!(
        keys_of(&bundle),
        [
            "allowed_scope",
            "artifacts",
            "concepts",
            "format",
            "handoff",
            "official_record",
            "omissions",
            "relations",
            "schema_version",
            "states_notice",
            "topic"
        ]
    );
    assert_eq!(bundle.schema_version, HANDOFF_BUNDLE_SCHEMA_VERSION);
    assert_eq!(bundle.format, HANDOFF_BUNDLE_FORMAT);
    assert_eq!(bundle.states_notice, HANDOFF_STATES_NOTICE);
    assert_eq!(keys_of(&bundle.handoff), ["purpose", "target"]);
    assert_eq!(
        (
            bundle.handoff.target.as_str(),
            bundle.handoff.purpose.as_str()
        ),
        (TARGET, PURPOSE)
    );
    assert_eq!(
        keys_of(&bundle.topic),
        ["context_version", "purpose", "title"]
    );
    assert_eq!(
        (
            bundle.topic.title.as_str(),
            bundle.topic.purpose.as_str(),
            bundle.topic.context_version
        ),
        (TOPIC_TITLE, TOPIC_PURPOSE, reference.topic_version)
    );
    assert_eq!(
        keys_of(&bundle.allowed_scope),
        [
            "grants_execution",
            "grants_write",
            "included",
            "notice",
            "recallable"
        ]
    );
    assert_eq!(
        bundle.allowed_scope.included,
        [
            "official-record-v1",
            "prd-draft-v1",
            "concept-1",
            "concept-2",
            "relation-1"
        ]
    );
    assert!(!bundle.allowed_scope.grants_write);
    assert!(!bundle.allowed_scope.grants_execution);
    assert!(!bundle.allowed_scope.recallable);
    assert_eq!(bundle.allowed_scope.notice, HANDOFF_SCOPE_NOTICE);

    let official = bundle.official_record.as_ref().expect("official record");
    assert_eq!(
        keys_of(official),
        [
            "agreed_topic_version",
            "agreement",
            "client_review",
            "conditions",
            "invariants",
            "official_version",
            "open_points",
            "premises",
            "uncertainty",
            "wording",
            "wording_version"
        ]
    );
    assert_eq!(
        (official.official_version, official.wording_version),
        (1, 1)
    );
    assert_eq!(official.wording, WORDING);
    assert_eq!(
        keys_of(&official.agreement),
        ["agreed_members", "since_topic_version", "state"]
    );
    assert_eq!(official.agreement.state, BundleAgreementStateV1::Current);
    assert_eq!(official.agreement.agreed_members, 2);
    assert_eq!(official.agreement.since_topic_version, None);
    assert!(serde_json::to_string(&official.agreement)
        .unwrap()
        .contains("\"since_topic_version\":null"));
    assert_eq!(
        keys_of(&official.client_review),
        ["official_version", "state"]
    );
    assert_eq!(
        official.client_review.state,
        BundleClientReviewStateV1::NotRelayed
    );
    assert_eq!(official.client_review.official_version, None);
    assert!(serde_json::to_string(&official.client_review)
        .unwrap()
        .contains("\"official_version\":null"));
    assert_eq!(official.invariants.len(), 1);
    assert_eq!(
        keys_of(&official.invariants[0]),
        ["number", "statement", "version"]
    );
    assert_eq!(official.invariants[0].statement, INVARIANT);
    assert_eq!(official.premises.len(), 1);
    let premise = &official.premises[0];
    assert_eq!(
        keys_of(premise),
        ["condition", "depth", "evidence", "number", "state", "text"]
    );
    assert_eq!(premise.text, PREMISE);
    assert_eq!(premise.state, BundleClaimStateV1::ConditionalAssumption);
    assert_eq!(premise.condition.as_deref(), Some(PREMISE_CONDITION));
    assert_eq!(
        premise.evidence,
        [BundleEvidenceV1 {
            title: MATERIAL_TITLE.into(),
            version: 1
        }]
    );
    assert_eq!(keys_of(&premise.evidence[0]), ["title", "version"]);
    let point = official
        .open_points
        .iter()
        .find(|point| point.kind == BundlePointKindV1::ConditionalClaim)
        .expect("the conditional premise is an open point");
    assert_eq!(keys_of(point), ["disputes", "kind", "state", "text"]);
    assert_eq!(point.text, PREMISE);
    assert_eq!(point.state, BundlePointStateV1::ConditionalAssumption);
    assert_eq!(point.disputes, None);
    // The candidate's lineage counts exactly what the bundle carries.
    let evidence: usize = official
        .premises
        .iter()
        .map(|premise| premise.evidence.len())
        .sum();
    assert_eq!(
        reference.items[0].lineage,
        format!(
            "Lineage: {} premise claims, {evidence} evidence materials, {} open points",
            official.premises.len(),
            official.open_points.len()
        )
    );

    assert_eq!(bundle.artifacts.len(), 1);
    let draft = &bundle.artifacts[0];
    assert_eq!(
        keys_of(draft),
        [
            "based_on_official_version",
            "body",
            "generated_topic_version",
            "kind",
            "lineage",
            "marking",
            "version"
        ]
    );
    assert_eq!(
        (draft.kind, draft.version, draft.marking),
        (BundleArtifactKindV1::Prd, 1, BundleMarkingV1::Draft)
    );
    assert_eq!(draft.based_on_official_version, 1);
    assert!(draft.body.contains(WORDING));
    assert!(!draft.lineage.is_empty());
    assert_eq!(
        keys_of(&draft.lineage[0]),
        ["section", "source", "state", "version"]
    );

    assert_eq!(bundle.concepts.len(), 2);
    let account = &bundle.concepts[0];
    assert_eq!(keys_of(account), ["concept", "meanings", "term"]);
    assert_eq!((account.concept, account.term.as_str()), (1, "Account"));
    assert_eq!(
        keys_of(&account.meanings[0]),
        ["meaning", "sources", "text", "version"]
    );
    assert_eq!(account.meanings[0].text, "A billing entity");
    assert!(account.meanings[0].sources.is_empty());
    assert_eq!(bundle.concepts[1].term, "Customer");

    assert_eq!(bundle.relations.len(), 1);
    let relation = &bundle.relations[0];
    assert_eq!(
        keys_of(relation),
        ["condition", "from", "kind", "relation", "to", "version"]
    );
    assert_eq!(
        (relation.relation, relation.version, relation.kind),
        (1, 1, BundleRelationKindV1::DependsOn)
    );
    assert_eq!(relation.condition, None);
    assert!(serde_json::to_string(relation)
        .unwrap()
        .contains("\"condition\":null"));
    assert_eq!(
        (relation.from, relation.to),
        (
            BundleEndV1 {
                concept: 1,
                meaning: 1,
                recorded_meaning_version: 1,
                current_meaning_version: 1
            },
            BundleEndV1 {
                concept: 2,
                meaning: 2,
                recorded_meaning_version: 1,
                current_meaning_version: 1
            }
        )
    );
    assert_eq!(
        keys_of(&relation.from),
        [
            "concept",
            "current_meaning_version",
            "meaning",
            "recorded_meaning_version"
        ]
    );
    assert!(bundle.omissions.is_empty());
    // The two bundle shapes this topic cannot produce keep their keys too.
    assert_eq!(
        keys_of(&BundleOmissionV1 {
            kind: BundleOmissionKindV1::Evidence,
            count: 1
        }),
        ["count", "kind"]
    );
    assert_eq!(
        keys_of(&BundleSourceV1::ClientStatement {
            statement: 1,
            version: 1
        }),
        ["kind", "statement", "version"]
    );

    // Every member, every run and any item order give the same bytes.
    let wire = shared_preview(first.clone());
    for who in w.members() {
        for _ in 0..2 {
            let read = preview(Some(who), request(w.topic, all.clone()))
                .await
                .expect("member preview");
            assert_eq!(read.bundle_json.as_deref(), Some(json.as_str()));
            assert_eq!(read.bundle_sha256.as_deref(), Some(sha.as_str()));
            let text = serde_json::to_string(&read).unwrap();
            assert_no_identity(&text);
            assert_eq!(shared_preview(read), wire);
        }
    }
    let mut reversed = all;
    reversed.reverse();
    let other_order = preview(Some(w.a), request(w.topic, reversed))
        .await
        .expect("reversed preview");
    assert_eq!(shared_preview(other_order), wire);

    // Nothing was written: no ledger event, the same topic version and the
    // same candidates.
    assert_eq!(w.store.event_count(), before, "a preview is a read");
    let after = candidates(Some(w.b), w.topic.to_string())
        .await
        .expect("candidates after previews");
    assert_eq!(after.topic_version, reference.topic_version);
    assert_eq!(
        shared_candidates(after),
        shared_candidates(reference.clone())
    );
}

/// An unconfirmed item, a draft without its official record and a relation
/// without both concepts are left out with their fixed reasons, and nothing
/// included means no bundle at all.
async fn each_left_out_item_carries_its_fixed_reason(w: &World, reference: &HandoffCandidatesWire) {
    let item = |index: usize| reference.items[index].item.clone();
    let before = w.store.event_count();

    let read = preview(
        Some(w.b),
        request(
            w.topic,
            vec![
                yes(item(0)),
                yes(item(1)),
                yes(item(2)),
                no(item(3)),
                yes(item(4)),
            ],
        ),
    )
    .await
    .expect("preview with one unconfirmed item");
    assert_eq!(included(&read), [OFFICIAL_TITLE, PRD_TITLE, ACCOUNT_TITLE]);
    assert!(
        !read.exportable,
        "a bundle exists but not every chosen item is in it"
    );
    assert_eq!(
        titles(&read.excluded),
        [
            (CUSTOMER_TITLE, NOT_CONFIRMED),
            (RELATION_TITLE, NEED_CONCEPTS)
        ]
    );
    assert_eq!(keys_of(&read.excluded[0]), ["reason", "title"]);
    let bundle = bundle_of(&read);
    assert_eq!(
        bundle.allowed_scope.included,
        ["official-record-v1", "prd-draft-v1", "concept-1"]
    );
    assert!(bundle.relations.is_empty());
    assert!(!read.bundle_json.expect("bytes").contains("Customer"));

    // A draft without its official record: nothing is included, and the
    // three bundle fields are null together.
    let read = preview(Some(w.c), request(w.topic, vec![yes(item(1))]))
        .await
        .expect("draft-only preview");
    assert!(read.included.is_empty());
    assert!(!read.exportable);
    assert_eq!(titles(&read.excluded), [(PRD_TITLE, NEED_OFFICIAL)]);
    let text = serde_json::to_string(&read).unwrap();
    assert_eq!(
        (read.bundle_json.clone(), read.bundle_sha256.clone()),
        (None, None)
    );
    for key in ["bundle_json", "bundle_sha256"] {
        assert!(text.contains(&format!("\"{key}\":null")), "{key}: {text}");
    }
    // The official record chosen but not confirmed does not satisfy it.
    let read = preview(
        Some(w.owner),
        request(w.topic, vec![no(item(0)), yes(item(1))]),
    )
    .await
    .expect("unconfirmed official preview");
    assert!(read.included.is_empty());
    assert_eq!(
        titles(&read.excluded),
        [(OFFICIAL_TITLE, NOT_CONFIRMED), (PRD_TITLE, NEED_OFFICIAL)]
    );
    assert!(read.bundle_json.is_none());

    // A relation with one of its concepts, or alone.
    let read = preview(
        Some(w.a),
        request(w.topic, vec![yes(item(2)), yes(item(4))]),
    )
    .await
    .expect("one-concept preview");
    assert_eq!(included(&read), [ACCOUNT_TITLE]);
    assert_eq!(titles(&read.excluded), [(RELATION_TITLE, NEED_CONCEPTS)]);
    let read = preview(Some(w.a), request(w.topic, vec![yes(item(4))]))
        .await
        .expect("relation-only preview");
    assert!(read.included.is_empty());
    assert_eq!(titles(&read.excluded), [(RELATION_TITLE, NEED_CONCEPTS)]);
    assert!(read.bundle_sha256.is_none());
    assert!(!read.exportable);

    // The official record alone is a complete bundle.
    let read = preview(Some(w.b), request(w.topic, vec![yes(item(0))]))
        .await
        .expect("official-only preview");
    assert_eq!(included(&read), [OFFICIAL_TITLE]);
    assert!(read.excluded.is_empty());
    assert!(read.bundle_json.is_some());
    assert!(read.exportable, "the one chosen item is included");
    assert_eq!(w.store.event_count(), before);
}

/// Every refusal of the raw input and of a selection that names nothing the
/// topic holds reaches the browser in its fixed sentence, with no identifier,
/// and writes nothing.
async fn invalid_input_reaches_the_browser_in_its_fixed_wording(
    w: &World,
    reference: &HandoffCandidatesWire,
) {
    let all = chosen(reference);
    let official = reference.items[0].item.clone();
    let before = w.store.event_count();
    let mut cases: Vec<(String, String, Vec<HandoffSelectionWire>, MessageCodeWire)> = vec![
        (
            String::new(),
            PURPOSE.into(),
            all.clone(),
            MessageCodeWire::Required {
                field: RefusalFieldWire::HandoffTarget,
            },
        ),
        (
            "  ".into(),
            PURPOSE.into(),
            all.clone(),
            MessageCodeWire::Required {
                field: RefusalFieldWire::HandoffTarget,
            },
        ),
        (
            "a\nb".into(),
            PURPOSE.into(),
            all.clone(),
            MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::HandoffTarget,
            },
        ),
        (
            "a\u{7}b".into(),
            PURPOSE.into(),
            all.clone(),
            MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::HandoffTarget,
            },
        ),
        (
            "x".repeat(201),
            PURPOSE.into(),
            all.clone(),
            MessageCodeWire::TooLong {
                field: RefusalFieldWire::HandoffTarget,
                limit: 200,
            },
        ),
        (
            TARGET.into(),
            String::new(),
            all.clone(),
            MessageCodeWire::Required {
                field: RefusalFieldWire::HandoffPurpose,
            },
        ),
        (
            TARGET.into(),
            "a\u{b}b".into(),
            all.clone(),
            MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::HandoffPurpose,
            },
        ),
        (
            TARGET.into(),
            "x".repeat(2001),
            all.clone(),
            MessageCodeWire::TooLong {
                field: RefusalFieldWire::HandoffPurpose,
                limit: 2000,
            },
        ),
        (
            TARGET.into(),
            PURPOSE.into(),
            Vec::new(),
            MessageCodeWire::Choose {
                field: RefusalFieldWire::HandoffItems,
            },
        ),
        (
            TARGET.into(),
            PURPOSE.into(),
            (1..=33).map(|n| yes(concept_item(n, &[(n, 1)]))).collect(),
            MessageCodeWire::TooManyHandoffItems,
        ),
        (
            TARGET.into(),
            PURPOSE.into(),
            vec![yes(official.clone()), no(official.clone())],
            MessageCodeWire::DuplicateHandoffItem,
        ),
        (
            TARGET.into(),
            PURPOSE.into(),
            vec![yes(concept_item(1, &[(1, 1), (1, 1)]))],
            MessageCodeWire::DuplicateHandoffItem,
        ),
    ];
    for item in [
        HandoffItemWire::OfficialRecord {
            official_version: 2,
        },
        HandoffItemWire::ArtifactDraft {
            artifact_kind: BundleArtifactKindV1::Prd,
            version: 2,
        },
        concept_item(9, &[(1, 1)]),
        concept_item(1, &[(1, 5)]),
        HandoffItemWire::Relation {
            relation: 9,
            version: 1,
        },
        HandoffItemWire::Relation {
            relation: 1,
            version: 2,
        },
    ] {
        cases.push((
            TARGET.into(),
            PURPOSE.into(),
            vec![yes(item)],
            SELECTION_CHANGED,
        ));
    }
    for (target, purpose, items, message) in cases {
        let mut asked = request(w.topic, items);
        asked.target = target;
        asked.purpose = purpose;
        let refused = preview(Some(w.a), asked).await;
        assert_eq!(refused, Err(refusal(message)));
        assert!(!contains_uuid(&refused.unwrap_err()));
    }
    assert_eq!(w.store.event_count(), before, "refusals write nothing");
    // The accepted edges: 200 characters of target, 2000 of purpose.
    let mut edge = request(w.topic, vec![yes(official)]);
    edge.target = "é".repeat(200);
    edge.purpose = format!("{}\n{}", "a".repeat(999), "b".repeat(1000));
    let bundle = preview(Some(w.a), edge)
        .await
        .expect("the edges are accepted");
    let bundle = bundle_of(&bundle);
    assert_eq!(bundle.handoff.target.chars().count(), 200);
    assert_eq!(bundle.handoff.purpose.chars().count(), 2000);
}

/// `a` registers an Only-me material and cites it, with a topic members
/// material, as a source of a new meaning. Provenance-closed: the concept is
/// not a candidate for anyone and a request naming it is the one Invalid;
/// every member's candidates are the same and carry neither the title nor a
/// count of it; the bundle bytes are the same for everyone and only `a`, the
/// owner of the notes, reads one row titled by the source.
async fn an_only_me_source_keeps_its_concept_out_and_is_named_to_its_owner_only(w: &World) {
    workbench(
        w.a,
        w.topic,
        material(PRIVATE_TITLE, "Only me", PRIVATE_BODY),
    )
    .await;
    let read = concepts(w.a, w.topic).await;
    let sources = vec![
        material_source(&read, PRIVATE_TITLE),
        material_source(&read, MATERIAL_TITLE),
    ];
    create(w.a, w.topic, ("Tenant", "An organisation"), &read, sources).await;
    // Fence: the private citation is recorded and `a` reads it.
    let mine = concepts(w.a, w.topic).await;
    assert!(mine.concepts[2].meanings[0]
        .current
        .sources
        .iter()
        .any(|source| source.title.as_deref() == Some(PRIVATE_TITLE)));

    let offered = candidates(Some(w.owner), w.topic.to_string())
        .await
        .expect("owner candidates");
    assert!(
        offered
            .items
            .iter()
            .all(|candidate| candidate.title != TENANT_TITLE),
        "the concept resting on a non-shared source is not offered"
    );
    let wire = shared_candidates(offered.clone());
    for who in [w.a, w.b, w.owner, w.c] {
        let read = candidates(Some(who), w.topic.to_string())
            .await
            .expect("member candidates");
        let text = serde_json::to_string(&read).unwrap();
        assert!(!text.contains(PRIVATE_TITLE), "{text}");
        assert!(!text.contains(PRIVATE_BODY), "{text}");
        assert!(!text.contains("Tenant"), "{text}");
        assert_eq!(shared_candidates(read), wire);
    }
    // Naming it is the same Invalid for every member as naming nothing.
    for who in [w.a, w.b, w.owner] {
        for item in [concept_item(3, &[(3, 1)]), concept_item(9, &[(9, 1)])] {
            assert_eq!(
                preview(
                    Some(who),
                    request(
                        w.topic,
                        vec![yes(item_titled(&offered, OFFICIAL_TITLE)), yes(item)]
                    )
                )
                .await,
                Err(refusal(SELECTION_CHANGED))
            );
        }
    }

    let selection = vec![
        yes(item_titled(&offered, OFFICIAL_TITLE)),
        yes(item_titled(&offered, ACCOUNT_TITLE)),
    ];
    let own = preview(Some(w.a), request(w.topic, selection.clone()))
        .await
        .expect("a's preview");
    let member = preview(Some(w.b), request(w.topic, selection.clone()))
        .await
        .expect("b's preview");
    let holder = preview(Some(w.owner), request(w.topic, selection))
        .await
        .expect("owner's preview");
    let private_row = format!(
        "Not included: {PRIVATE_TITLE} is not shared with every member so it is never shared externally."
    );
    assert_eq!(
        titles(&own.excluded),
        [(PRIVATE_TITLE, private_row.as_str())]
    );
    assert!(serde_json::to_string(&own).unwrap().contains(PRIVATE_TITLE));
    for read in [&own, &member, &holder] {
        assert_eq!(included(read), [OFFICIAL_TITLE, ACCOUNT_TITLE]);
    }
    let bytes = own.bundle_json.clone().expect("bundle bytes");
    assert_eq!(member.bundle_json.as_deref(), Some(bytes.as_str()));
    assert_eq!(holder.bundle_json.as_deref(), Some(bytes.as_str()));
    assert_eq!(own.bundle_sha256, member.bundle_sha256);
    assert_eq!(holder.bundle_sha256, member.bundle_sha256);
    assert_eq!(
        own.bundle_sha256.as_deref(),
        Some(sha_hex(bytes.as_bytes()).as_str())
    );
    assert!(!bytes.contains(PRIVATE_TITLE));
    assert!(!bytes.contains(PRIVATE_BODY));
    assert!(!bytes.contains("Tenant"));
    assert_no_identity(&bytes);
    for read in [&member, &holder] {
        let text = serde_json::to_string(read).unwrap();
        assert!(!text.contains(PRIVATE_TITLE), "{text}");
        assert!(!text.contains(PRIVATE_BODY), "{text}");
        assert!(!text.contains("not shared with every"), "{text}");
        assert!(read.excluded.is_empty());
    }
    // Apart from that one row, the owner's preview is the others' exactly.
    assert_eq!(shared_preview(member.clone()), shared_preview(holder));
    let mut without_row = own;
    without_row.excluded.clear();
    assert_eq!(shared_preview(without_row), shared_preview(member));
}

/// A meaning corrected after it was chosen makes that choice stale (and the
/// relation needing it), and choosing again from a fresh read includes it.
async fn a_corrected_meaning_makes_the_earlier_choice_stale(
    w: &World,
    reference: &HandoffCandidatesWire,
) {
    let earlier = vec![
        yes(item_titled(reference, OFFICIAL_TITLE)),
        yes(item_titled(reference, ACCOUNT_TITLE)),
        yes(item_titled(reference, CUSTOMER_TITLE)),
        yes(item_titled(reference, RELATION_TITLE)),
    ];
    correct(w.b, w.topic, (2, 2, 1)).await;
    let read = preview(Some(w.owner), request(w.topic, earlier))
        .await
        .expect("stale preview");
    assert_eq!(included(&read), [OFFICIAL_TITLE, ACCOUNT_TITLE]);
    assert_eq!(
        titles(&read.excluded),
        [(CUSTOMER_TITLE, CHANGED), (RELATION_TITLE, NEED_CONCEPTS)]
    );
    let fresh = candidates(Some(w.a), w.topic.to_string())
        .await
        .expect("fresh candidates");
    let customer = item_titled(&fresh, CUSTOMER_TITLE);
    assert_eq!(customer, concept_item(2, &[(2, 2)]));
    let read = preview(
        Some(w.a),
        request(
            w.topic,
            vec![
                yes(item_titled(&fresh, OFFICIAL_TITLE)),
                yes(item_titled(&fresh, ACCOUNT_TITLE)),
                yes(customer),
                yes(item_titled(&fresh, RELATION_TITLE)),
            ],
        ),
    )
    .await
    .expect("chosen again");
    // Only a's own private-source row remains.
    assert_eq!(read.excluded.len(), 1, "{:?}", read.excluded);
    assert!(read.excluded[0].title == PRIVATE_TITLE);
    let bundle = bundle_of(&read);
    assert_eq!(bundle.concepts[1].meanings[0].text, CORRECTED);
    assert_eq!(bundle.relations[0].to.recorded_meaning_version, 1);
    assert_eq!(bundle.relations[0].to.current_meaning_version, 2);
}

/// A new public uncertain claim changes what the draft would be built from:
/// the draft is left out as review needed, and its candidate says so.
async fn a_draft_whose_sources_changed_needs_review(w: &World, reference: &HandoffCandidatesWire) {
    workbench(
        w.b,
        w.topic,
        WorkbenchActionWire::RecordClaim {
            body: "A late uncertain claim".into(),
            form: "Claim".into(),
            state: "Uncertainty".into(),
            evidence: Vec::new(),
            condition: None,
            scope: None,
            review_result: None,
            interprets: Vec::new(),
        },
    )
    .await;
    let read = preview(
        Some(w.b),
        request(
            w.topic,
            vec![
                yes(item_titled(reference, OFFICIAL_TITLE)),
                yes(item_titled(reference, PRD_TITLE)),
            ],
        ),
    )
    .await
    .expect("review-needed preview");
    assert_eq!(included(&read), [OFFICIAL_TITLE]);
    assert_eq!(
        titles(&read.excluded),
        [(
            PRD_TITLE,
            "Not included: review needed — its sources changed since it was generated."
        )]
    );
    let fresh = candidates(Some(w.b), w.topic.to_string())
        .await
        .expect("candidates");
    let note = fresh
        .items
        .iter()
        .find(|candidate| candidate.title == PRD_TITLE)
        .and_then(|candidate| candidate.note.as_deref());
    assert_eq!(note, Some("Review needed"));
}

/// A removed member reads and previews `not found`, like a stranger.
async fn a_removed_member_gets_the_same_not_found(w: &World, reference: &HandoffCandidatesWire) {
    let not_found = refusal(MessageCodeWire::NotFound);
    let before = w.store.event_count();
    assert_eq!(
        candidates(Some(w.c), w.topic.to_string()).await,
        Err(not_found.clone())
    );
    assert_eq!(
        reflected(Some(w.c), w.topic.to_string()).await,
        Err(not_found.clone())
    );
    assert_eq!(
        preview(
            Some(w.c),
            request(w.topic, vec![yes(item_titled(reference, OFFICIAL_TITLE))])
        )
        .await,
        Err(not_found)
    );
    assert_eq!(w.store.event_count(), before);
    // A current member is still answered.
    assert!(candidates(Some(w.b), w.topic.to_string()).await.is_ok());
}

/// What the first export leaves for the later steps.
struct Exported {
    /// `b`'s export request, retried later as a lost response.
    request: HandoffExportRequestWire,
    receipt: HandoffExportReceiptWire,
    /// The header event id of export 1.
    event_id: Uuid,
    /// The topic version export 1 was judged on.
    context_version: u64,
}

/// What every member can export once the PRD needs review: the official
/// record, both concepts (the customer at its corrected version) and their
/// relation.
fn exportable_selection(read: &HandoffCandidatesWire) -> Vec<HandoffSelectionWire> {
    [
        OFFICIAL_TITLE,
        ACCOUNT_TITLE,
        CUSTOMER_TITLE,
        RELATION_TITLE,
    ]
    .into_iter()
    .map(|title| yes(item_titled(read, title)))
    .collect()
}

/// The latest recorded event: a delivery event on the topic's delivery
/// stream, with its header event id.
fn last_delivery_event(w: &World) -> (Uuid, DeliveryEvent) {
    let events = w.store.events();
    let recorded = events.last().expect("an event");
    assert_eq!(recorded.header.stream_id, delivery_stream_id(w.topic));
    assert_eq!(recorded.header.recorded_at, NOW_MICROS);
    let DomainEvent::Delivery(event) = &recorded.event else {
        panic!("the latest event is not a delivery event");
    };
    (recorded.header.event_id, event.clone())
}

/// Every member in `members` reads the same records (candidates, re-read and
/// reflected alike); the read carries handles but no UUID, no bundle text and
/// nothing private.
async fn every_member_reads_the_same_records(w: &World, members: &[Uuid]) -> HandoffCandidatesWire {
    let reference = candidates(Some(members[0]), w.topic.to_string())
        .await
        .expect("member candidates");
    let wire = shared_candidates(reference.clone());
    for &who in members {
        for read in [
            candidates(Some(who), w.topic.to_string()).await,
            reflected(Some(who), w.topic.to_string()).await,
        ] {
            let read = read.expect("member candidates");
            let text = serde_json::to_string(&read).unwrap();
            assert!(!contains_uuid(&text), "no UUID: {text}");
            assert!(!text.contains("SECRET_"), "{text}");
            assert!(!text.contains(PRIVATE_TITLE), "{text}");
            assert!(
                !text.contains(HANDOFF_SCOPE_NOTICE),
                "no bundle text: {text}"
            );
            assert!(!text.contains("bundle_json"), "{text}");
            assert_eq!(shared_candidates(read), wire);
        }
    }
    reference
}

/// `b` previews, exports and gets exactly the previewed bytes; one event on
/// the delivery stream records the digest of those bytes and the three texts
/// are stored; a retry of the same command (a lost response) returns the same
/// receipt and records nothing; the same command with another input is a
/// conflict.
async fn an_export_records_the_previewed_bytes_once_and_a_retry_replays_them(
    w: &World,
) -> Exported {
    let fresh = candidates(Some(w.b), w.topic.to_string())
        .await
        .expect("fresh candidates");
    assert_eq!(fresh.records_total, 0);
    let selection = exportable_selection(&fresh);
    let previewed = preview(Some(w.b), request(w.topic, selection.clone()))
        .await
        .expect("b's preview");
    assert!(previewed.exportable);
    assert!(previewed.excluded.is_empty(), "{:?}", previewed.excluded);
    let json = previewed.bundle_json.clone().expect("bundle bytes");
    let sha = previewed.bundle_sha256.clone().expect("bundle hash");
    assert_eq!(sha, sha_hex(json.as_bytes()));
    // A bundle that leaves a chosen item out exists but is not exportable.
    let with_draft = preview(
        Some(w.b),
        request(
            w.topic,
            vec![
                yes(item_titled(&fresh, OFFICIAL_TITLE)),
                yes(item_titled(&fresh, PRD_TITLE)),
            ],
        ),
    )
    .await
    .expect("preview with the draft");
    assert!(with_draft.bundle_json.is_some());
    assert!(!with_draft.exportable);

    let before = w.store.event_count();
    let asked = export_request(w.topic, selection, &sha);
    let receipt = export(Some(w.b), asked.clone()).await.expect("b exports");
    assert_eq!(
        keys_of(&receipt),
        ["bundle_json", "bundle_sha256", "cursor", "export"]
    );
    assert_eq!(receipt.export, 1);
    assert_eq!(receipt.bundle_sha256, sha);
    let bytes = receipt.bundle_json.clone().expect("the exported bytes");
    assert_eq!(
        bytes, json,
        "the export returns exactly the previewed bytes"
    );
    assert_eq!(
        sha_hex(bytes.as_bytes()),
        receipt.bundle_sha256,
        "the digest names the returned bytes"
    );
    assert!(!receipt.cursor.is_empty());
    assert_no_identity(&receipt_text(&receipt));
    assert_eq!(w.store.event_count(), before + 1, "one event");

    let (event_id, event) = last_delivery_event(w);
    let DeliveryEvent::HandoffExported(exported) = event else {
        panic!("an export event");
    };
    assert_eq!(
        (
            exported.export,
            exported.exported_by,
            exported.schema_version
        ),
        (1, w.b, 1)
    );
    assert_eq!(exported.topic_id, w.topic);
    assert_eq!(exported.topic_version, fresh.topic_version);
    assert_eq!(exported.bundle_sha256, sha);
    assert_eq!(exported.items.len(), 4);
    assert!(!exported.inputs.is_empty());
    let stored = w.store.content(&exported.bundle).expect("the bundle text");
    assert_eq!(stored, json);
    assert_eq!(
        sha_hex(stored.as_bytes()),
        exported.bundle_sha256,
        "the recorded digest names the recorded text"
    );
    assert_eq!(w.store.content(&exported.target).as_deref(), Some(TARGET));
    assert_eq!(w.store.content(&exported.purpose).as_deref(), Some(PURPOSE));

    // The response was lost: the same command returns the same receipt,
    // bytes included, and records nothing.
    for _ in 0..2 {
        assert_eq!(export(Some(w.b), asked.clone()).await, Ok(receipt.clone()));
    }
    assert_eq!(w.store.event_count(), before + 1);
    // The same command with another input is a conflict.
    let mut other_target = asked.clone();
    other_target.target = "Review agent".into();
    let mut fewer = asked.clone();
    fewer.items.truncate(1);
    let mut other_sha = asked.clone();
    other_sha.bundle_sha256 = "0".repeat(64);
    let mut other_purpose = asked.clone();
    other_purpose.purpose = "Review the first slice".into();
    for changed in [other_target, fewer, other_sha, other_purpose] {
        assert_eq!(export(Some(w.b), changed).await, Err(refusal(CONFLICT)));
    }
    assert_eq!(w.store.event_count(), before + 1);
    Exported {
        request: asked,
        receipt,
        event_id,
        context_version: fresh.topic_version,
    }
}

/// Every current member reads the same one record: numbers, the target and
/// purpose, item labels, the digest and the exporter's handle.
async fn the_export_is_listed_the_same_for_every_member(w: &World, exported: &Exported) {
    let read = every_member_reads_the_same_records(w, &w.members()).await;
    assert_eq!(read.records_total, 1);
    assert_eq!(read.records.len(), 1);
    let record = &read.records[0];
    assert_eq!(
        keys_of(record),
        [
            "bundle_sha256",
            "context_version",
            "delivery",
            "export",
            "exported_at_micros",
            "exported_by",
            "item_count",
            "items",
            "purpose",
            "target"
        ]
    );
    assert_eq!(
        (record.export, record.context_version, record.item_count),
        (1, exported.context_version, 4)
    );
    assert_eq!(record.exported_by, "seoyeon");
    assert_eq!(record.exported_at_micros, NOW_MICROS);
    assert_eq!(
        (record.target.as_str(), record.purpose.as_str()),
        (TARGET, PURPOSE)
    );
    assert_eq!(
        record.items,
        [
            "Official record v1",
            "Concept 1 (1 meanings)",
            "Concept 2 (1 meanings)",
            "Relation 1 v1"
        ]
    );
    assert_eq!(record.bundle_sha256, exported.receipt.bundle_sha256);
    assert_eq!(record.delivery, None);
    assert!(serde_json::to_string(record)
        .unwrap()
        .contains("\"delivery\":null"));
}

/// Every refusal of an export is its fixed sentence, carries no identifier
/// and records nothing (asked by `b`, whose choice is otherwise exportable).
async fn export_refusals_are_fixed_sentences_and_write_nothing(w: &World, exported: &Exported) {
    let fresh = candidates(Some(w.b), w.topic.to_string())
        .await
        .expect("fresh candidates");
    let selection = exportable_selection(&fresh);
    let sha = exported.receipt.bundle_sha256.clone();
    assert_ne!(sha.to_uppercase(), sha, "the digest has letters to change");
    let official = item_titled(&fresh, OFFICIAL_TITLE);
    let with = |change: &dyn Fn(&mut HandoffExportRequestWire)| {
        let mut asked = export_request(w.topic, selection.clone(), &sha);
        change(&mut asked);
        asked
    };
    let cases: Vec<(HandoffExportRequestWire, MessageCodeWire)> = vec![
        (
            with(&|r| r.target = String::new()),
            MessageCodeWire::Required {
                field: RefusalFieldWire::HandoffTarget,
            },
        ),
        (
            with(&|r| r.purpose = String::new()),
            MessageCodeWire::Required {
                field: RefusalFieldWire::HandoffPurpose,
            },
        ),
        (
            with(&|r| r.items.clear()),
            MessageCodeWire::Choose {
                field: RefusalFieldWire::HandoffItems,
            },
        ),
        (with(&|r| r.bundle_sha256 = String::new()), PREVIEW_AGAIN),
        (with(&|r| r.bundle_sha256.truncate(63)), PREVIEW_AGAIN),
        (with(&|r| r.bundle_sha256.push('0')), PREVIEW_AGAIN),
        (
            with(&|r| r.bundle_sha256 = r.bundle_sha256.to_uppercase()),
            PREVIEW_AGAIN,
        ),
        (
            with(&|r| {
                r.bundle_sha256.pop();
                r.bundle_sha256.push('g');
            }),
            PREVIEW_AGAIN,
        ),
        (with(&|r| r.items[1].confirmed = false), CONFIRM_EVERY_ITEM),
        // The digest's shape is checked before the confirmations.
        (
            with(&|r| {
                r.items[1].confirmed = false;
                r.bundle_sha256 = String::new();
            }),
            PREVIEW_AGAIN,
        ),
        (with(&|r| r.bundle_sha256 = "0".repeat(64)), BUNDLE_CHANGED),
        (
            with(&|r| r.items = vec![yes(official.clone()), yes(item_titled(&fresh, PRD_TITLE))]),
            NOT_ALL_INCLUDED,
        ),
        (
            with(&|r| r.items = vec![yes(item_titled(&fresh, PRD_TITLE))]),
            NOT_ALL_INCLUDED,
        ),
        (
            with(&|r| r.items = vec![yes(official.clone()), yes(concept_item(2, &[(2, 1)]))]),
            NOT_ALL_INCLUDED,
        ),
        (
            with(&|r| r.items = vec![yes(official.clone()), yes(concept_item(9, &[(9, 1)]))]),
            NOT_ALL_INCLUDED,
        ),
    ];
    let before = w.store.event_count();
    for (asked, message) in cases {
        let refused = export(Some(w.b), asked).await;
        assert_eq!(refused, Err(refusal(message)));
        assert!(!contains_uuid(&refused.unwrap_err()));
    }
    assert_eq!(w.store.event_count(), before, "refusals write nothing");
    let read = candidates(Some(w.b), w.topic.to_string())
        .await
        .expect("candidates");
    assert_eq!(read.records_total, 1, "no refused export is listed");
}

/// An outsider, an unknown topic and a missing principal get the same `not
/// found` for both commands, even when they send `b`'s exact command; unknown
/// request fields never reach a server function.
async fn strangers_cannot_export_confirm_or_replay(w: &World, exported: &Exported) {
    let not_found = refusal(MessageCodeWire::NotFound);
    let before = w.store.event_count();
    let unknown = Uuid::now_v7();
    let mut results = Vec::new();
    for (who, topic) in [
        (Some(w.outsider), w.topic),
        (Some(w.outsider), unknown),
        (Some(w.a), unknown),
        (None, w.topic),
    ] {
        let mut asked = exported.request.clone();
        asked.topic_id = topic;
        results.push(export(who, asked).await.map(|_| ()));
        results.push(
            confirm(who, delivery_request(topic, 1, TODAY))
                .await
                .map(|_| ()),
        );
    }
    // `b`'s exact command (same command id) is not `b`'s receipt for anyone
    // else.
    results.push(
        export(Some(w.outsider), exported.request.clone())
            .await
            .map(|_| ()),
    );
    results.push(export(None, exported.request.clone()).await.map(|_| ()));
    for result in results {
        assert_eq!(result, Err(not_found.clone()));
    }
    assert_eq!(w.store.event_count(), before, "refusals write nothing");

    let export_text = serde_json::to_string(&exported.request).unwrap();
    assert!(serde_json::from_str::<HandoffExportRequestWire>(&export_text).is_ok());
    let delivery_text = serde_json::to_string(&delivery_request(w.topic, 1, TODAY)).unwrap();
    assert!(serde_json::from_str::<HandoffDeliveryRequestWire>(&delivery_text).is_ok());
    let smuggled = format!("\"exported_by\":\"{}\",", w.b);
    for field in [smuggled.as_str(), "\"extra\":1,"] {
        let altered = export_text.replacen('{', &format!("{{{field}"), 1);
        assert!(
            serde_json::from_str::<HandoffExportRequestWire>(&altered).is_err(),
            "{altered}"
        );
    }
    let smuggled = format!("\"confirmed_by\":\"{}\",", w.a);
    for field in [
        smuggled.as_str(),
        "\"bundle_sha256\":\"x\",",
        "\"extra\":1,",
    ] {
        let altered = delivery_text.replacen('{', &format!("{{{field}"), 1);
        assert!(
            serde_json::from_str::<HandoffDeliveryRequestWire>(&altered).is_err(),
            "{altered}"
        );
    }
}

/// `a` states that export 1 was delivered today: every refusal (the raw
/// checks first, then the export, the leeway and the export's day) is its
/// fixed sentence; the one event repeats the export's event id and digest; a
/// retry replays, another input is a conflict, a second statement is
/// refused; every member reads the delivery under `a`'s handle.
async fn a_delivery_statement_is_recorded_once_with_its_day_rules(w: &World, exported: &Exported) {
    let before = w.store.event_count();
    let cases = [
        (0, TODAY, true, EXPORT_CHANGED),
        (0, TODAY + 1, false, EXPORT_CHANGED),
        (1, TODAY + 1, true, ENTER_DELIVERY_DATE),
        (1, TODAY - 1, true, ENTER_DELIVERY_DATE),
        (1, 0, true, ENTER_DELIVERY_DATE),
        (1, -DAY, true, ENTER_DELIVERY_DATE),
        (99, TODAY + 1, true, ENTER_DELIVERY_DATE),
        (1, TODAY + 1, false, ENTER_DELIVERY_DATE),
        (1, TODAY, false, CONFIRM_FILE),
        (99, TODAY, false, CONFIRM_FILE),
        (2, TODAY, true, EXPORT_CHANGED),
        (99, TODAY, true, EXPORT_CHANGED),
        (1, TODAY + 2 * DAY, true, DELIVERED_IN_FUTURE),
        (1, TODAY + 30 * DAY, true, DELIVERED_IN_FUTURE),
        (1, TODAY - DAY, true, DELIVERED_BEFORE_EXPORT),
    ];
    for (export, day, acknowledged, message) in cases {
        let mut asked = delivery_request(w.topic, export, day);
        asked.acknowledged = acknowledged;
        let refused = confirm(Some(w.a), asked).await;
        assert_eq!(
            refused,
            Err(refusal(message)),
            "export {export}, day {day}, acknowledged {acknowledged}"
        );
        assert!(!contains_uuid(&refused.unwrap_err()));
    }
    assert_eq!(w.store.event_count(), before, "refusals write nothing");

    let asked = delivery_request(w.topic, 1, TODAY);
    let receipt = confirm(Some(w.a), asked.clone()).await.expect("a confirms");
    assert_eq!(keys_of(&receipt), ["cursor", "delivery"]);
    assert_eq!(receipt.delivery, 1);
    assert!(!receipt.cursor.is_empty());
    assert_no_identity(&receipt_text(&receipt));
    assert_eq!(w.store.event_count(), before + 1, "one event");
    let (_, event) = last_delivery_event(w);
    let DeliveryEvent::HandoffDeliveryConfirmed(confirmed) = event else {
        panic!("a delivery statement");
    };
    assert_eq!(
        (
            confirmed.delivery,
            confirmed.export,
            confirmed.export_event_id,
            confirmed.topic_id,
            confirmed.confirmed_by,
            confirmed.delivered_on_micros,
        ),
        (1, 1, exported.event_id, w.topic, w.a, TODAY)
    );
    assert_eq!(confirmed.bundle_sha256, exported.receipt.bundle_sha256);
    assert_eq!(confirmed.topic_version, exported.context_version);

    // A lost response: the same command returns the same receipt.
    for _ in 0..2 {
        assert_eq!(confirm(Some(w.a), asked.clone()).await, Ok(receipt.clone()));
    }
    // The same command with another export or day is a conflict.
    let mut other_day = asked.clone();
    other_day.delivered_on_micros = TODAY + DAY;
    let mut other_export = asked.clone();
    other_export.export = 2;
    for changed in [other_day, other_export] {
        assert_eq!(confirm(Some(w.a), changed).await, Err(refusal(CONFLICT)));
    }
    // A new statement about the same export, by anyone, is refused.
    for who in [w.a, w.b] {
        assert_eq!(
            confirm(Some(who), delivery_request(w.topic, 1, TODAY)).await,
            Err(refusal(ALREADY_DELIVERED))
        );
    }
    assert_eq!(w.store.event_count(), before + 1);

    let read = every_member_reads_the_same_records(w, &w.members()).await;
    let delivery = read.records[0].delivery.clone().expect("the delivery");
    assert_eq!(
        keys_of(&delivery),
        ["confirmed_by", "delivered_on_micros", "delivery"]
    );
    assert_eq!(
        delivery,
        HandoffDeliveryRecordWire {
            delivery: 1,
            confirmed_by: "jimin".into(),
            delivered_on_micros: TODAY,
        }
    );
}

/// `c`, a member who is not related, exports the same choice (the same bytes,
/// whoever exports) and states a delivery dated tomorrow, which the one-day
/// leeway allows. Returns `c`'s two requests for the retries after the
/// removal.
async fn a_second_member_exports_the_same_bytes_and_may_date_tomorrow(
    w: &World,
    exported: &Exported,
) -> (HandoffExportRequestWire, HandoffDeliveryRequestWire) {
    let fresh = candidates(Some(w.c), w.topic.to_string())
        .await
        .expect("c's candidates");
    let selection = exportable_selection(&fresh);
    let previewed = preview(Some(w.c), request(w.topic, selection.clone()))
        .await
        .expect("c's preview");
    assert_eq!(
        previewed.bundle_sha256.as_deref(),
        Some(exported.receipt.bundle_sha256.as_str()),
        "the bytes do not depend on who asks"
    );
    let asked = export_request(w.topic, selection, &exported.receipt.bundle_sha256);
    let receipt = export(Some(w.c), asked.clone()).await.expect("c exports");
    assert_eq!(receipt.export, 2);
    assert_eq!(receipt.bundle_json, exported.receipt.bundle_json);
    assert_ne!(receipt.cursor, exported.receipt.cursor);
    let stated = delivery_request(w.topic, 2, TODAY + DAY);
    let delivered = confirm(Some(w.c), stated.clone())
        .await
        .expect("tomorrow is within the leeway");
    assert_eq!(delivered.delivery, 2);

    let read = every_member_reads_the_same_records(w, &w.members()).await;
    assert_eq!(read.records_total, 2);
    assert_eq!(
        read.records
            .iter()
            .map(|record| record.export)
            .collect::<Vec<_>>(),
        [2, 1],
        "newest first"
    );
    assert_eq!(read.records[0].exported_by, "dohyun");
    assert_eq!(
        read.records[0].delivery,
        Some(HandoffDeliveryRecordWire {
            delivery: 2,
            confirmed_by: "dohyun".into(),
            delivered_on_micros: TODAY + DAY,
        })
    );
    assert_eq!(
        read.records[1]
            .delivery
            .as_ref()
            .map(|delivery| delivery.confirmed_by.as_str()),
        Some("jimin")
    );
    (asked, stated)
}

/// `c` re-delivers export 2 (delivered by `c`) to the same target: a
/// preview that compares, one export with its link in one batch, every refusal
/// in its fixed sentence, and the chain and the comparison read the same by
/// every current member with numbers and handles only. Returns `c`'s request.
async fn a_redelivery_links_two_exports_and_every_member_reads_the_same_chain(
    w: &World,
    exported: &Exported,
) -> HandoffExportRequestWire {
    let fresh = candidates(Some(w.c), w.topic.to_string())
        .await
        .expect("c's candidates");
    let selection = exportable_selection(&fresh);
    let plain = preview(Some(w.c), request(w.topic, selection.clone()))
        .await
        .expect("a plain preview");
    assert_eq!(plain.redelivery, None);
    assert!(!serde_json::to_string(&plain)
        .unwrap()
        .contains("redelivery"));
    let mut redelivering = request(w.topic, selection.clone());
    redelivering.redelivers = Some(2);
    let before = w.store.event_count();
    let compared = preview(Some(w.c), redelivering.clone())
        .await
        .expect("a re-delivery preview");
    assert_eq!(w.store.event_count(), before, "a preview records nothing");
    assert_eq!(compared.bundle_json, plain.bundle_json);
    assert_eq!(
        keys_of(&compared),
        [
            "bundle_json",
            "bundle_sha256",
            "excluded",
            "exportable",
            "included",
            "read_at_micros",
            "redelivery",
            "schema_version",
            "topic_version"
        ]
    );
    let redelivery = compared.redelivery.clone().expect("a comparison");
    assert_eq!(
        keys_of(&redelivery),
        ["identical", "previous_export", "rows"]
    );
    assert_eq!(redelivery.previous_export, 2);
    assert_eq!(redelivery.rows.len(), 4);
    assert!(redelivery
        .rows
        .iter()
        .all(|row| row.starts_with("Unchanged: ")));
    assert!(
        redelivery.identical,
        "the delivery stream does not move the topic"
    );
    assert!(!contains_uuid(&serde_json::to_string(&compared).unwrap()));
    // The same bytes and the same comparison for every member (only the rows
    // naming a viewer's own non-shared source can differ).
    for who in [w.owner, w.a, w.b] {
        let theirs = preview(Some(who), redelivering.clone()).await.unwrap();
        assert_eq!(theirs.bundle_json, compared.bundle_json, "viewer {who}");
        assert_eq!(theirs.bundle_sha256, compared.bundle_sha256, "viewer {who}");
        assert_eq!(theirs.redelivery, compared.redelivery, "viewer {who}");
    }

    // The refusals, each in its own fixed sentence, record nothing.
    let sha = compared.bundle_sha256.clone().expect("a digest");
    let asked = |previous: u64| {
        let mut asked = export_request(w.topic, selection.clone(), &sha);
        asked.redelivers = Some(previous);
        asked
    };
    let missing = MessageCodeWire::HandoffSelectionChanged;
    let before = w.store.event_count();
    // Export 0 and exports that do not exist (3 is not recorded yet).
    for previous in [0, 3, 99] {
        assert_eq!(
            export(Some(w.c), asked(previous)).await,
            Err(refusal(missing)),
            "export {previous}"
        );
    }
    let mut other_target = redelivering.clone();
    other_target.target = "Another agent".into();
    assert_eq!(
        preview(Some(w.c), other_target).await,
        Err(refusal(MessageCodeWire::RedeliveryTargetDiffers {
            export: 2
        }))
    );
    assert_eq!(
        preview(Some(w.outsider), redelivering.clone()).await,
        Err(refusal(MessageCodeWire::NotFound))
    );
    assert_eq!(
        export(Some(w.outsider), asked(2)).await,
        Err(refusal(MessageCodeWire::NotFound))
    );
    assert_eq!(
        export(None, asked(2)).await,
        Err(refusal(MessageCodeWire::NotFound))
    );
    assert_eq!(w.store.event_count(), before);

    // The export: one batch of the export and its link.
    let request = asked(2);
    let receipt = export(Some(w.c), request.clone())
        .await
        .expect("c re-delivers");
    assert_eq!(receipt.export, 3);
    assert_eq!(receipt.bundle_sha256, sha);
    assert_eq!(
        keys_of(&receipt),
        ["bundle_json", "bundle_sha256", "cursor", "export"]
    );
    assert_eq!(w.store.event_count(), before + 2, "the export and its link");
    let events = w.store.events();
    let batch = &events[events.len() - 2..];
    let delivery = delivery_stream_id(w.topic);
    for recorded in batch {
        assert_eq!(recorded.header.stream_id, delivery);
        assert_eq!(recorded.header.recorded_at, NOW_MICROS);
    }
    let (
        DomainEvent::Delivery(DeliveryEvent::HandoffExported(exported_event)),
        DomainEvent::Delivery(DeliveryEvent::HandoffRedeliveryLinked(linked)),
    ) = (&batch[0].event, &batch[1].event)
    else {
        panic!("an export and then its link");
    };
    assert_eq!(exported_event.export, 3);
    assert_eq!(
        (
            linked.topic_id,
            linked.export,
            linked.previous_export,
            linked.linked_by
        ),
        (w.topic, 3, 2, w.c)
    );
    assert_eq!(
        linked.previous_bundle_sha256, exported.receipt.bundle_sha256,
        "the link names the exact digest of the export it follows"
    );
    // Export 3 exists now but has no recorded delivery: it cannot be
    // re-delivered yet.
    let mut third_preview = redelivering.clone();
    third_preview.redelivers = Some(3);
    assert_eq!(
        preview(Some(w.c), third_preview).await,
        Err(refusal(MessageCodeWire::RedeliveryNotDelivered {
            export: 3
        }))
    );
    // A lost response: the same request returns the same receipt and adds
    // nothing; the same command naming no earlier export is a conflict.
    assert_eq!(
        export(Some(w.c), request.clone()).await,
        Ok(receipt.clone())
    );
    let mut plain_again = request.clone();
    plain_again.redelivers = None;
    assert_eq!(export(Some(w.c), plain_again).await, Err(refusal(CONFLICT)));
    assert_eq!(w.store.event_count(), before + 2);

    // The chain: export 2 is linked to export 3 (not delivered yet), export 1
    // is untouched; every member reads the same records.
    let read = every_member_reads_the_same_records(w, &w.members()).await;
    assert_eq!(read.records_total, 3);
    let numbers: Vec<_> = read.records.iter().map(|record| record.export).collect();
    assert_eq!(numbers, [3, 2, 1]);
    let (third, second, first) = (&read.records[0], &read.records[1], &read.records[2]);
    assert_eq!(third.redelivers, Some(2));
    assert_eq!(third.comparison, None, "export 3 has no recorded delivery");
    assert_eq!(
        keys_of(third),
        [
            "bundle_sha256",
            "context_version",
            "delivery",
            "export",
            "exported_at_micros",
            "exported_by",
            "item_count",
            "items",
            "purpose",
            "redelivers",
            "target"
        ]
    );
    assert_eq!(
        second.redelivered_as,
        vec![ideapot_wire::HandoffSuccessorWire {
            export: 3,
            delivered: false
        }]
    );
    let delivered_keys = [
        "bundle_sha256",
        "comparison",
        "context_version",
        "delivery",
        "export",
        "exported_at_micros",
        "exported_by",
        "item_count",
        "item_refs",
        "items",
        "purpose",
        "redelivered_as",
        "target",
    ];
    assert_eq!(keys_of(second), delivered_keys);
    assert_eq!(
        first.redelivered_as,
        Vec::new(),
        "export 1 was not re-delivered"
    );
    let mut first_keys = delivered_keys.to_vec();
    first_keys.retain(|key| *key != "redelivered_as");
    assert_eq!(keys_of(first), first_keys);
    assert_eq!(first.bundle_sha256, exported.receipt.bundle_sha256);
    let comparison = first.comparison.as_ref().expect("export 1 was delivered");
    assert_eq!(
        keys_of(comparison),
        ["changes", "withdrawn_sources"],
        "unavailable is omitted when false"
    );
    assert!(comparison.changes.is_empty());
    // No UUID, no member id, no bundle text anywhere in the chain.
    let text = serde_json::to_string(&read).unwrap();
    assert!(!contains_uuid(&text), "{text}");
    request
}

/// After `c` is removed, retrying `c`'s own commands (a lost response) is
/// `not found`, never a replay of the stored receipts, and a new statement is
/// refused the same way; what `c` recorded stays listed for the current
/// members.
async fn a_removed_member_cannot_replay_or_record(
    w: &World,
    c_export: HandoffExportRequestWire,
    c_delivery: HandoffDeliveryRequestWire,
    c_redelivery: HandoffExportRequestWire,
) {
    let not_found = refusal(MessageCodeWire::NotFound);
    let before = w.store.event_count();
    assert_eq!(export(Some(w.c), c_export).await, Err(not_found.clone()));
    assert_eq!(
        export(Some(w.c), c_redelivery.clone()).await,
        Err(not_found.clone()),
        "a removed member cannot replay a re-delivery either"
    );
    let mut fresh_redelivery = c_redelivery;
    fresh_redelivery.command_id = Uuid::now_v7();
    assert_eq!(
        export(Some(w.c), fresh_redelivery).await,
        Err(not_found.clone())
    );
    assert_eq!(confirm(Some(w.c), c_delivery).await, Err(not_found.clone()));
    assert_eq!(
        confirm(Some(w.c), delivery_request(w.topic, 1, TODAY)).await,
        Err(not_found)
    );
    assert_eq!(w.store.event_count(), before);
    let read = every_member_reads_the_same_records(w, &[w.owner, w.a, w.b]).await;
    assert_eq!(read.records_total, 3);
    assert_eq!(read.records[0].exported_by, "a former member");
}

/// Once the topic no longer builds the exported bytes, a retry of the export
/// still returns its number and digest but no bytes, and a new export of the
/// same choice is refused.
async fn a_retry_after_the_topic_changed_returns_no_bytes(w: &World, exported: &Exported) {
    correct(w.owner, w.topic, (1, 1, 1)).await;
    let before = w.store.event_count();
    let again = export(Some(w.b), exported.request.clone())
        .await
        .expect("the replay");
    assert_eq!(
        (
            again.export,
            again.bundle_sha256.as_str(),
            again.cursor.as_str()
        ),
        (
            exported.receipt.export,
            exported.receipt.bundle_sha256.as_str(),
            exported.receipt.cursor.as_str()
        )
    );
    assert_eq!(again.bundle_json, None);
    assert!(serde_json::to_string(&again)
        .unwrap()
        .contains("\"bundle_json\":null"));
    let mut fresh = exported.request.clone();
    fresh.command_id = Uuid::now_v7();
    assert_eq!(
        export(Some(w.b), fresh).await,
        Err(refusal(NOT_ALL_INCLUDED))
    );
    assert_eq!(w.store.event_count(), before);
}

#[tokio::test]
async fn handoff_reads_previews_exports_and_deliveries_are_member_only_identical_and_private_safe()
{
    let owner = Uuid::from_u128(90);
    let a = Uuid::from_u128(91);
    let b = Uuid::from_u128(92);
    let c = Uuid::from_u128(93);
    let outsider = Uuid::from_u128(94);
    let store = Arc::new(MemoryCommitPort::default());
    for (id, handle) in [owner, a, b, c, outsider].into_iter().zip(HANDLES) {
        store.set_handle(id, handle);
    }
    let ids = FakeId::new(100, 1000);
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let open = |title: &str| OpenTopicRequest {
        command_id: Uuid::now_v7(),
        title: title.into(),
        purpose: TOPIC_PURPOSE.into(),
    };
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        open(TOPIC_TITLE),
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
    for member in [a, b, c] {
        membership
            .apply(topic, member, MembershipAction::Admit)
            .await;
    }
    membership
        .apply(other, outsider, MembershipAction::Admit)
        .await;
    for member in [owner, a] {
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
    let world = World {
        store: store.clone(),
        topic,
        owner,
        a,
        b,
        c,
        outsider,
    };

    record_the_shared_topic_content(&world).await;
    let reference = every_member_reads_the_same_identifier_free_candidates(&world).await;
    strangers_unknown_and_unparseable_topics_get_the_same_not_found(&world, &reference).await;
    every_member_previews_the_same_bundle_bytes_with_an_independent_sha(&world, &reference).await;
    each_left_out_item_carries_its_fixed_reason(&world, &reference).await;
    invalid_input_reaches_the_browser_in_its_fixed_wording(&world, &reference).await;
    an_only_me_source_keeps_its_concept_out_and_is_named_to_its_owner_only(&world).await;
    a_corrected_meaning_makes_the_earlier_choice_stale(&world, &reference).await;
    a_draft_whose_sources_changed_needs_review(&world, &reference).await;
    let exported =
        an_export_records_the_previewed_bytes_once_and_a_retry_replays_them(&world).await;
    the_export_is_listed_the_same_for_every_member(&world, &exported).await;
    export_refusals_are_fixed_sentences_and_write_nothing(&world, &exported).await;
    strangers_cannot_export_confirm_or_replay(&world, &exported).await;
    a_delivery_statement_is_recorded_once_with_its_day_rules(&world, &exported).await;
    let (c_export, c_delivery) =
        a_second_member_exports_the_same_bytes_and_may_date_tomorrow(&world, &exported).await;
    let c_redelivery =
        a_redelivery_links_two_exports_and_every_member_reads_the_same_chain(&world, &exported)
            .await;
    membership.apply(topic, c, MembershipAction::Remove).await;
    a_removed_member_gets_the_same_not_found(&world, &reference).await;
    a_removed_member_cannot_replay_or_record(&world, c_export, c_delivery, c_redelivery).await;
    a_retry_after_the_topic_changed_returns_no_bytes(&world, &exported).await;
}
