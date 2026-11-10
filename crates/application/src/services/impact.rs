// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Read-only cause-to-impact review, authorized from one workbench snapshot.
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
};

use super::{
    concept::impact::{ConceptImpact, DecisionReach},
    context_reason::{self, ClientStatementSource, ContextCause},
    member_name, premise, recheck_topic_access,
    workbench::{objection_models, state_label, WorkbenchError},
};
use crate::{
    AccessReadPort, AccessService, ChangeCause, ChangeCauseKind, ChangeTarget, ClockPort,
    ContentRef, ContentStorePort, DomainEvent, LedgerPosition, RecordedPremiseChange,
    TopicAccessFacts, Uuid, WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_domain::{
    agreement,
    claim::{
        ClaimRecorded, ClientStatementCitation, EpistemicState, MaterialCitation, ObjectionStatus,
        RelationKind,
    },
    client_relay::{ClientContextTarget, ClientStatementKind, ClientWording},
    execution,
};
use ideapot_wire::*;

pub type ImpactCurrent = ImpactCurrentWire;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImpactReview {
    pub topic_id: Uuid,
    pub topic_version: u64,
    pub current: Option<ImpactCurrent>,
    pub changes: Vec<ImpactChange>,
    /// Reconsiderations of the topic's official versions, newest first; rows
    /// join them by cause event id in `ImpactOfficialWire.reconsideration`.
    pub reconsiderations: Vec<super::reconsideration::ReconsiderationView>,
    pub scope: super::scope_objection::ParticipationScopeView,
    /// The generated drafts' impacts could not be assessed.
    pub generated_drafts_unavailable: bool,
}

/// Source identities stay in the application layer for subsequent reconsideration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImpactChange {
    pub source_event_id: Uuid,
    pub causes: Vec<ChangeCause>,
    pub topic_versions: Vec<u64>,
    pub topic_version: u64,
    pub recorded_at_micros: i64,
    pub kinds: Vec<ImpactCauseKindWire>,
    pub descriptions: Vec<String>,
    pub reason: Option<String>,
    pub changed_by: Option<String>,
    pub material_id: Option<Uuid>,
    pub scope_objection: Option<u64>,
    pub client_statement: Option<ImpactClientStatementWire>,
    pub client_review: Option<ImpactClientReviewWire>,
    pub concept_correction: Option<ImpactConceptCorrectionWire>,
    pub claims: Vec<ImpactClaimWire>,
    pub objections: Vec<ImpactObjectionWire>,
    pub my_understanding: Option<ImpactUnderstandingWire>,
    pub decision: Option<ImpactDecisionWire>,
    pub official: Option<ImpactOfficialWire>,
    pub executions: Vec<ImpactExecutionWire>,
    pub artifacts: Vec<ImpactArtifactWire>,
    /// The generated draft parts (of any kind) this change reaches, derived on read
    /// from the drafts' generation-time lineage.
    pub generated_drafts: Vec<ArtifactImpactWire>,
    pub people: Vec<ImpactPersonWire>,
}

impl From<ImpactChange> for ImpactChangeWire {
    fn from(change: ImpactChange) -> Self {
        Self {
            topic_version: change.topic_version,
            topic_versions: change.topic_versions,
            recorded_at_micros: change.recorded_at_micros,
            kinds: change.kinds,
            causes: change.descriptions,
            reason: change.reason,
            changed_by: change.changed_by,
            material_id: change.material_id,
            scope_objection: change.scope_objection,
            client_statement: change.client_statement,
            client_review: change.client_review,
            concept_correction: change.concept_correction,
            claims: change.claims,
            objections: change.objections,
            my_understanding: change.my_understanding,
            decision: change.decision,
            official: change.official,
            executions: change.executions,
            artifacts: change.artifacts,
            generated_drafts: change.generated_drafts,
            people: change.people,
        }
    }
}

pub struct ImpactReviewService {
    reads: Arc<dyn WorkbenchReadPort>,
    access: Arc<dyn AccessReadPort>,
    content: Arc<dyn ContentStorePort>,
    clock: Arc<dyn ClockPort>,
}

impl ImpactReviewService {
    pub fn new(
        reads: Arc<dyn WorkbenchReadPort>,
        access: Arc<dyn AccessReadPort>,
        content: Arc<dyn ContentStorePort>,
        clock: Arc<dyn ClockPort>,
    ) -> Self {
        Self {
            reads,
            access,
            content,
            clock,
        }
    }

    pub async fn impact_review(
        &self,
        viewer: Uuid,
        topic_id: Uuid,
    ) -> Result<(ImpactReview, LedgerPosition), WorkbenchError> {
        let snapshot = self
            .reads
            .workbench_snapshot(topic_id)
            .await?
            .ok_or(WorkbenchError::NotFound)?;
        if !AccessService::<dyn AccessReadPort>::topic_decision(viewer, &snapshot.access).allowed {
            return Err(WorkbenchError::NotFound);
        }
        let concept = ConceptImpact::of(&snapshot)?;
        let facts = collect(viewer, &snapshot, &concept)?;
        let premises = facts.premises.clone();
        let content = CachedContent::new(self.content.as_ref());
        let (_, reconsideration) = super::reconsideration::fold_reconsiderations(&snapshot)?;
        let mut review = resolve(
            viewer,
            &snapshot,
            facts,
            &content,
            &reconsideration,
            &concept,
        )
        .await?;
        review.reconsiderations = super::reconsideration::reconsideration_views(
            viewer,
            &snapshot,
            &content,
            &reconsideration,
        )
        .await?;
        join_reconsiderations(&mut review);
        let drafts = super::artifact_generated::for_review(
            viewer,
            &snapshot,
            &content,
            &premises,
            &reconsideration,
            &concept,
        )
        .await;
        review.generated_drafts_unavailable = drafts.unavailable;
        for change in &mut review.changes {
            change.generated_drafts = drafts
                .rows
                .iter()
                .filter(|(event_id, _)| *event_id == change.source_event_id)
                .map(|(_, wire)| wire.clone())
                .collect();
        }
        recheck_topic_access(
            &self.access,
            viewer,
            topic_id,
            snapshot.access.facts.version,
        )
        .await?;
        Ok((review, snapshot.access.authorization_position))
    }

    pub async fn read_reflected(
        &self,
        viewer: Uuid,
        topic_id: Uuid,
    ) -> Result<(ImpactReviewWire, LedgerPosition), WorkbenchError> {
        let (review, position) = self.impact_review(viewer, topic_id).await?;
        Ok((
            ImpactReviewWire {
                schema_version: 1,
                topic_version: review.topic_version,
                read_at_micros: self.clock.now_micros(),
                current: review.current,
                scope: review.scope,
                generated_drafts_unavailable: review.generated_drafts_unavailable,
                changes: review.changes.into_iter().map(Into::into).collect(),
                reconsiderations: review
                    .reconsiderations
                    .iter()
                    .map(super::official::reconsideration_wire)
                    .collect(),
            },
            position,
        ))
    }
}

/// The reconsideration that has `source_event_id` among its causes, by
/// number, and whether that cause opened it. The join uses event ids that
/// never leave the application; S-09 rows and S-06 corrections share it.
pub(crate) fn reconsideration_join(
    reconsiderations: &[super::reconsideration::ReconsiderationView],
    source_event_id: Uuid,
) -> Option<ImpactReconsiderationWire> {
    reconsiderations.iter().find_map(|view| {
        let mut causes = view
            .causes
            .iter()
            .filter(|cause| cause.event_id == source_event_id)
            .peekable();
        causes.peek()?;
        Some(ImpactReconsiderationWire {
            reconsideration: view.number,
            opened_by_this_change: causes.any(|cause| cause.opened),
        })
    })
}

/// Marks each row whose source is a cause of a reconsideration, by number
/// and whether that cause opened it.
fn join_reconsiderations(review: &mut ImpactReview) {
    for change in &mut review.changes {
        let Some(official) = change.official.as_mut() else {
            continue;
        };
        official.reconsideration =
            reconsideration_join(&review.reconsiderations, change.source_event_id);
    }
}

/// The caller supplies its already-folded premise changes; this adds no read.
pub(crate) fn change_anchor(
    viewer: Uuid,
    snapshot: &WorkbenchSnapshot,
    changes: &[RecordedPremiseChange],
    source_event_id: Uuid,
) -> Option<String> {
    context_reason::causes_since(viewer, snapshot, changes, 0, None)
        .into_iter()
        .filter(|cause| cause.event_id() == source_event_id)
        .map(|cause| cause.topic_version)
        .min()
        .map(change_row_anchor)
}

/// The DOM anchor of the S-09 row whose first topic version is `version`.
pub(crate) fn change_row_anchor(version: u64) -> String {
    format!("impact-change-v{version}")
}

struct ClaimFact<'a> {
    recorded: &'a ClaimRecorded,
    state: EpistemicState,
    evidence: &'a [MaterialCitation],
    /// The client statements the claim interprets at this point of the fold.
    interprets: &'a [ClientStatementCitation],
    last_review: Option<usize>,
}

struct ChangeFacts<'a> {
    causes: Vec<ContextCause>,
    source: Option<(usize, &'a crate::RecordedDomainEvent)>,
    recorded_at: i64,
    claims: BTreeMap<Uuid, (ImpactClaimRoleWire, Option<EpistemicState>)>,
    before: Option<ImpactAgreementWire>,
    official: Option<agreement::DecisionOfficialized>,
    understanding: Option<&'a crate::AlignmentRecorded>,
    invariant_version: u64,
    /// The statement a correction or supersession revised; the claims that
    /// interpret it at the end of the snapshot join the row.
    interpreted: Option<Uuid>,
}

struct ImpactFacts<'a> {
    groups: Vec<ChangeFacts<'a>>,
    premises: Vec<RecordedPremiseChange>,
    claims: BTreeMap<Uuid, ClaimFact<'a>>,
    claim_order: Vec<Uuid>,
    own_checks: Vec<&'a crate::AlignmentRecorded>,
    own_invalidations: Vec<&'a crate::AlignmentInvalidated>,
    official: agreement::OfficialState,
    executions: crate::ExecutionsState,
    artifacts: BTreeMap<Uuid, u64>,
    impacts: Vec<&'a crate::ArtifactImpactRecorded>,
    current_agreement: Option<ImpactAgreementWire>,
}

fn agreement_wire(
    snapshot: &WorkbenchSnapshot,
    related: &BTreeSet<Uuid>,
    wording: u64,
    topic_version: u64,
    statements: &[crate::DecisionStatementRecorded],
) -> ImpactAgreementWire {
    let tally = agreement::consensus(related, Some(wording), topic_version, statements);
    let outcome = match tally.outcome {
        agreement::ConsensusOutcome::Consensus => ImpactAgreementOutcomeWire::Agreement,
        agreement::ConsensusOutcome::NotConsensus(
            agreement::ConsensusBlockReason::TooFewRelatedMembers,
        ) => ImpactAgreementOutcomeWire::TooFewRelatedMembers,
        agreement::ConsensusOutcome::NotConsensus(_) => ImpactAgreementOutcomeWire::NoAgreement,
    };
    let mut agreed_by = if outcome == ImpactAgreementOutcomeWire::Agreement {
        related
            .iter()
            .map(|id| member_name(snapshot, *id))
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    agreed_by.sort();
    ImpactAgreementWire {
        wording_version: wording,
        topic_version,
        outcome,
        related: tally.related as u64,
        agree: tally.agree as u64,
        agreed_by,
    }
}

/// Collects structural facts without reading any body or any other member's check.
fn collect<'a>(
    viewer: Uuid,
    snapshot: &'a WorkbenchSnapshot,
    concept: &ConceptImpact,
) -> Result<ImpactFacts<'a>, WorkbenchError> {
    let topic = snapshot.access.facts.topic_id;
    let premises = premise::recorded_changes(snapshot);
    let mut grouped = BTreeMap::<Uuid, ChangeFacts<'_>>::new();
    for cause in context_reason::causes_since(viewer, snapshot, &premises, 0, None) {
        grouped
            .entry(cause.event_id())
            .or_insert_with(|| ChangeFacts {
                causes: Vec::new(),
                source: None,
                recorded_at: 0,
                claims: BTreeMap::new(),
                before: None,
                official: None,
                understanding: None,
                invariant_version: 0,
                interpreted: None,
            })
            .causes
            .push(cause);
    }
    let first_versions: BTreeMap<_, _> = grouped
        .iter()
        .filter_map(|(id, group)| {
            group
                .causes
                .iter()
                .map(|cause| cause.topic_version)
                .min()
                .map(|version| (version, *id))
        })
        .collect();
    let mut claims = BTreeMap::<Uuid, ClaimFact<'_>>::new();
    let mut claim_order = Vec::new();
    let mut relations = Vec::new();
    let mut access = TopicAccessFacts {
        topic_id: topic,
        members: BTreeSet::new(),
        related: BTreeSet::new(),
        version: 0,
    };
    let mut decision = agreement::DecisionState::default();
    let mut official = agreement::OfficialState::default();
    let mut statements = Vec::new();
    let mut own_checks = Vec::new();
    let mut own_invalidations = Vec::new();
    let mut artifacts = BTreeMap::new();
    let mut impacts = Vec::new();
    let mut invariant_versions = BTreeMap::<Uuid, u64>::new();
    let mut topic_version = 0;
    for (index, record) in snapshot.events.iter().enumerate() {
        if let Some(group) = grouped
            .get_mut(&record.header.event_id)
            .filter(|group| group.causes.iter().any(ContextCause::valid))
        {
            group.source = Some((index, record));
            group.recorded_at = record.header.recorded_at;
            let before_version = group
                .causes
                .iter()
                .map(|cause| cause.topic_version)
                .min()
                .unwrap_or(1)
                .saturating_sub(1);
            group.before = decision.current.as_ref().map(|wording| {
                agreement_wire(
                    snapshot,
                    &access.related,
                    wording.wording_version,
                    before_version,
                    &statements,
                )
            });
            group.official = official
                .records
                .last()
                .filter(|official| official.topic_version <= before_version)
                .cloned();
            group.understanding = own_checks.last().copied();
            for cause in &group.causes {
                if !cause.valid() {
                    continue;
                }
                match cause.cause().kind {
                    ChangeCauseKind::MaterialRevised
                    | ChangeCauseKind::MaterialWithdrawn
                    | ChangeCauseKind::MaterialAccessLost => {
                        if let Some((material, _)) =
                            context_reason::material_source(viewer, snapshot, cause.cause())
                        {
                            for (&id, claim) in &claims {
                                if claim
                                    .evidence
                                    .iter()
                                    .any(|citation| citation.material_id == material.material_id)
                                {
                                    group
                                        .claims
                                        .entry(id)
                                        .or_insert((ImpactClaimRoleWire::CitesSource, None));
                                }
                            }
                        }
                    }
                    ChangeCauseKind::ClaimCorrected => {
                        if let ChangeTarget::Claim { id } = cause.cause().target {
                            if let Some(claim) = claims.get(&id) {
                                group
                                    .claims
                                    .entry(id)
                                    .or_insert((ImpactClaimRoleWire::Corrected, Some(claim.state)));
                            }
                            for relation in &relations {
                                let relation: &ideapot_domain::claim::ClaimRelated = relation;
                                if relation.kind == RelationKind::DependsOn
                                    && relation.related_claim_id == id
                                {
                                    group
                                        .claims
                                        .entry(relation.claim_id)
                                        .or_insert((ImpactClaimRoleWire::DependsOnCorrected, None));
                                }
                            }
                        }
                    }
                    ChangeCauseKind::PremiseChanged => {
                        if let Some(change) = premises
                            .iter()
                            .find(|change| change.cause.event_id == record.header.event_id)
                        {
                            // A hidden material permits the authorized premise sentence, not its chain.
                            let visible = change.hit.material.is_none_or(|id| snapshot.events.iter().any(|record| matches!(&record.event, DomainEvent::MaterialRegistered(material) if material.material_id == id && AccessService::<dyn AccessReadPort>::material_visible(viewer, snapshot, material))));
                            if visible {
                                for (position, id) in change.hit.path.iter().enumerate() {
                                    let role = if position == 0 {
                                        ImpactClaimRoleWire::Premise
                                    } else {
                                        ImpactClaimRoleWire::PremiseChain
                                    };
                                    group.claims.entry(*id).or_insert((role, None));
                                }
                            }
                        }
                    }
                    ChangeCauseKind::InvariantRevised => {
                        if let ChangeTarget::Invariant { id } = cause.cause().target {
                            group.invariant_version =
                                invariant_versions.get(&id).copied().unwrap_or(0) + 1;
                        }
                    }
                    ChangeCauseKind::ParticipationScopeAccepted => {}
                    ChangeCauseKind::ConceptCorrected => {
                        // The claims an active link tied to the earlier
                        // version of the corrected meaning; the correction
                        // changes no claim, invariant or decision itself.
                        if let Some(correction) = concept.correction(cause.cause().event_id) {
                            for (id, _) in &correction.reach.claims {
                                if claims.contains_key(id) {
                                    group.claims.entry(*id).or_insert((
                                        ImpactClaimRoleWire::LinkedToCorrectedMeaning,
                                        None,
                                    ));
                                }
                            }
                        }
                    }
                    ChangeCauseKind::ClientStatementRecorded => {
                        // The claims the recorder marked now; the claims that
                        // interpret a corrected or superseded statement join
                        // after the fold, by their current citations. The
                        // statement changes no claim, invariant or decision
                        // itself.
                        if let Some(source) =
                            context_reason::client_statement_source(viewer, snapshot, cause.cause())
                        {
                            let (marked, interpreted) = match &source {
                                ClientStatementSource::Recorded { recorded, .. } => {
                                    (&recorded.changes, None)
                                }
                                ClientStatementSource::Superseding {
                                    recorded,
                                    superseded,
                                    ..
                                } => (&recorded.changes, Some(superseded.recorded.statement_id)),
                                ClientStatementSource::Corrected {
                                    original,
                                    corrected,
                                    ..
                                } => (&original.changes, Some(corrected.statement_id)),
                            };
                            for target in marked.iter().flatten() {
                                if let ClientContextTarget::Claim { id, .. } = target {
                                    if claims.contains_key(id) {
                                        group.claims.entry(*id).or_insert((
                                            ImpactClaimRoleWire::ChangedByClientStatement,
                                            None,
                                        ));
                                    }
                                }
                            }
                            if interpreted.is_some() {
                                group.interpreted = interpreted;
                            }
                        }
                    }
                    ChangeCauseKind::ClientReviewRecorded => {
                        // The claims the recorder marked; the response
                        // changes no claim, invariant or decision itself.
                        if let Some((recorded, _)) =
                            context_reason::client_review_source(viewer, snapshot, cause.cause())
                        {
                            for target in recorded.changes.iter().flatten() {
                                if let ClientContextTarget::Claim { id, .. } = target {
                                    if claims.contains_key(id) {
                                        group.claims.entry(*id).or_insert((
                                            ImpactClaimRoleWire::ChangedByClientReview,
                                            None,
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if record.header.stream_id == topic {
            if let Some(group) = first_versions
                .get(&(topic_version + 1))
                .and_then(|id| grouped.get_mut(id))
                .filter(|group| {
                    group.source.is_none() || !group.causes.iter().any(ContextCause::valid)
                })
            {
                // A forged/missing source still has a real, public topic carrier.
                group.recorded_at = record.header.recorded_at;
                group.before = decision.current.as_ref().map(|wording| {
                    agreement_wire(
                        snapshot,
                        &access.related,
                        wording.wording_version,
                        topic_version,
                        &statements,
                    )
                });
                group.official = official
                    .records
                    .last()
                    .filter(|official| official.topic_version <= topic_version)
                    .cloned();
                group.understanding = own_checks.last().copied();
            }
            topic_version += 1;
            ideapot_domain::access::evolve_topic_access(&mut access, &record.event, topic_version);
        }
        agreement::evolve(&mut decision, &record.event);
        agreement::evolve_official(&mut official, &record.event);
        match &record.event {
            DomainEvent::ClaimRecorded(claim)
                if claim.topic_id == topic && record.header.stream_id == claim.claim_id =>
            {
                claim_order.push(claim.claim_id);
                claims.insert(
                    claim.claim_id,
                    ClaimFact {
                        recorded: claim,
                        state: claim.state,
                        evidence: &claim.evidence,
                        interprets: claim.interprets.as_deref().unwrap_or_default(),
                        last_review: None,
                    },
                );
            }
            DomainEvent::ClaimReviewed(review)
                if review.topic_id == topic && record.header.stream_id == review.claim_id =>
            {
                if let Some(claim) = claims.get_mut(&review.claim_id) {
                    claim.state = review.state;
                    claim.evidence = &review.evidence;
                    // `None` keeps the citations; `Some` replaces them.
                    if let Some(cited) = &review.interprets {
                        claim.interprets = cited.as_slice();
                    }
                    claim.last_review = Some(index);
                }
            }
            DomainEvent::ClaimRelated(relation) if relation.topic_id == topic => {
                relations.push(relation.clone())
            }
            DomainEvent::DecisionStatementRecorded(statement) if statement.topic_id == topic => {
                statements.push(statement.clone())
            }
            DomainEvent::AlignmentRecorded(check)
                if check.topic_id == topic && check.member == viewer =>
            {
                own_checks.push(check)
            }
            DomainEvent::AlignmentInvalidated(check)
                if check.topic_id == topic && check.member == viewer =>
            {
                own_invalidations.push(check)
            }
            DomainEvent::TopicInvariantProposed(invariant)
                if invariant.topic_id == topic && record.header.stream_id == topic =>
            {
                invariant_versions.insert(invariant.invariant_id, 1);
            }
            DomainEvent::TopicInvariantRevised(invariant)
                if invariant.topic_id == topic && record.header.stream_id == topic =>
            {
                *invariant_versions
                    .entry(invariant.invariant_id)
                    .or_default() += 1;
            }
            DomainEvent::ArtifactLinkedToTopic(link) if link.topic_id == topic => {
                let number = artifacts.len() as u64 + 1;
                artifacts.entry(link.artifact_id).or_insert(number);
            }
            DomainEvent::ArtifactImpactRecorded(impact) if impact.topic_id == topic => {
                impacts.push(impact)
            }
            _ => {}
        }
    }
    // A correction or supersession row lists the claims that interpret the
    // revised statement now, whose review state the row's source orders.
    for group in grouped.values_mut() {
        let Some(statement_id) = group.interpreted else {
            continue;
        };
        for (&id, claim) in &claims {
            if claim
                .interprets
                .iter()
                .any(|cited| cited.statement_id == statement_id)
            {
                group
                    .claims
                    .entry(id)
                    .or_insert((ImpactClaimRoleWire::InterpretsClientStatement, None));
            }
        }
    }
    let current_agreement = decision.current.as_ref().map(|wording| {
        agreement_wire(
            snapshot,
            &snapshot.access.facts.related,
            wording.wording_version,
            snapshot.access.facts.version,
            &statements,
        )
    });
    let mut groups: Vec<_> = grouped.into_values().collect();
    groups.sort_by_key(|group| {
        std::cmp::Reverse(
            group
                .causes
                .iter()
                .map(|cause| cause.topic_version)
                .min()
                .unwrap_or(0),
        )
    });
    Ok(ImpactFacts {
        groups,
        premises,
        claims,
        claim_order,
        own_checks,
        own_invalidations,
        official,
        executions: super::execution::fold_executions(snapshot)?,
        artifacts,
        impacts,
        current_agreement,
    })
}

/// Request-local cache also covers premise descriptions, so a ref shared between
/// causes, claims and objections reaches the content port exactly once. S-11
/// reads share it for the same reason.
pub(crate) struct CachedContent<'a> {
    inner: &'a dyn ContentStorePort,
    bodies: Mutex<BTreeMap<(Uuid, u64), Option<String>>>,
}

impl<'a> CachedContent<'a> {
    pub(crate) fn new(inner: &'a dyn ContentStorePort) -> Self {
        Self {
            inner,
            bodies: Mutex::new(BTreeMap::new()),
        }
    }
}

#[async_trait::async_trait]
impl ContentStorePort for CachedContent<'_> {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, crate::PortError> {
        let key = (reference.content_id, reference.version);
        if let Some(body) = self
            .bodies
            .lock()
            .expect("content cache poisoned")
            .get(&key)
        {
            return Ok(body.clone());
        }
        let body = self.inner.get(reference).await?;
        self.bodies
            .lock()
            .expect("content cache poisoned")
            .insert(key, body.clone());
        Ok(body)
    }
    async fn attachment(
        &self,
        material: Uuid,
        version: u64,
    ) -> Result<Option<crate::MaterialAttachment>, crate::PortError> {
        self.inner.attachment(material, version).await
    }
    async fn reserve_attachment(
        &self,
        reservation: &crate::AttachmentReservation,
    ) -> Result<(), crate::PortError> {
        self.inner.reserve_attachment(reservation).await
    }
    async fn claim_expired_reservations(
        &self,
        now: i64,
        limit: u32,
    ) -> Result<Vec<crate::AttachmentReservation>, crate::PortError> {
        self.inner.claim_expired_reservations(now, limit).await
    }
    async fn finish_reclaim(&self, key: &crate::BlobKey) -> Result<(), crate::PortError> {
        self.inner.finish_reclaim(key).await
    }
    async fn reservation(
        &self,
        key: &crate::BlobKey,
    ) -> Result<Option<crate::AttachmentReservation>, crate::PortError> {
        self.inner.reservation(key).await
    }
}

async fn body(
    content: &dyn ContentStorePort,
    reference: &ContentRef,
) -> Result<String, WorkbenchError> {
    content
        .get(reference)
        .await?
        .ok_or(WorkbenchError::Unavailable)
}

async fn optional_body(
    content: &dyn ContentStorePort,
    reference: Option<&ContentRef>,
) -> Result<Option<String>, WorkbenchError> {
    match reference {
        Some(reference) => Ok(Some(body(content, reference).await?)),
        None => Ok(None),
    }
}

fn objection_status(status: ObjectionStatus) -> ImpactObjectionStatusWire {
    match status {
        ObjectionStatus::Reviewing => ImpactObjectionStatusWire::Reviewing,
        ObjectionStatus::Accepted => ImpactObjectionStatusWire::Accepted,
        ObjectionStatus::Unresolved => ImpactObjectionStatusWire::Unresolved,
        ObjectionStatus::Rejected => ImpactObjectionStatusWire::Rejected,
    }
}

/// A client statement's past or current wording at `version`, read once per
/// ref through the request cache.
async fn wording_wire(
    content: &dyn ContentStorePort,
    version: u64,
    wording: &ClientWording,
) -> Result<ClientWordingWire, WorkbenchError> {
    Ok(ClientWordingWire {
        version,
        quote: body(content, &wording.quote).await?,
        speaker: body(content, &wording.speaker).await?,
        channel: super::client_relay::channel_wire(wording.channel),
        source_time_micros: wording.source_time_micros,
    })
}

/// The S-09 cause sentence and statement block of a verified client-statement
/// source. The block's wording is the one the source event left: a marked or
/// later statement's recorded wording, or a correction's new wording.
/// `revision` keeps the wording a correction replaced, or the earlier
/// statement's wording as it stood when the later one superseded it. `None`
/// when the relay before a correction does not fold.
async fn client_statement_row(
    snapshot: &WorkbenchSnapshot,
    content: &dyn ContentStorePort,
    source: &ClientStatementSource<'_>,
) -> Result<Option<(String, ImpactClientStatementWire)>, WorkbenchError> {
    let source_record = source.record();
    let (recorded, recorded_at, (quote, speaker, channel, source_time_micros), revision) =
        match source {
            ClientStatementSource::Recorded { recorded, .. } => (
                *recorded,
                source_record.header.recorded_at,
                (
                    &recorded.quote,
                    &recorded.speaker,
                    recorded.channel,
                    recorded.source_time_micros,
                ),
                None,
            ),
            ClientStatementSource::Superseding {
                recorded,
                superseded,
                ..
            } => (
                *recorded,
                source_record.header.recorded_at,
                (
                    &recorded.quote,
                    &recorded.speaker,
                    recorded.channel,
                    recorded.source_time_micros,
                ),
                Some(ImpactClientRevisionWire::Supersedes {
                    statement: superseded.recorded.statement,
                    previous: wording_wire(content, superseded.version, &superseded.current)
                        .await?,
                }),
            ),
            ClientStatementSource::Corrected {
                original,
                corrected,
                ..
            } => {
                let Some(index) = snapshot
                    .events
                    .iter()
                    .position(|record| std::ptr::eq(record, source_record))
                else {
                    return Ok(None);
                };
                let Some(state) = context_reason::relay_state_before(snapshot, index) else {
                    return Ok(None);
                };
                let Some(before) = state.statement_by_id(corrected.statement_id) else {
                    return Ok(None);
                };
                // The statement's own recording time, not the correction's.
                let Some(recorded_at) = snapshot.events[..index]
                    .iter()
                    .find(|record| record.header.event_id == before.event_id)
                    .map(|record| record.header.recorded_at)
                else {
                    return Ok(None);
                };
                (
                    *original,
                    recorded_at,
                    (
                        &corrected.quote,
                        &corrected.speaker,
                        corrected.channel,
                        corrected.source_time_micros,
                    ),
                    Some(ImpactClientRevisionWire::Corrected {
                        version: corrected.version,
                        reason: body(content, &corrected.reason).await?,
                        corrected_by: member_name(snapshot, corrected.corrected_by),
                        corrected_at_micros: source_record.header.recorded_at,
                        previous: wording_wire(content, before.version, &before.current).await?,
                    }),
                )
            }
        };
    let (statement_kind, question) = match recorded.kind {
        ClientStatementKind::Answer { question } => {
            (ClientStatementKindWire::Answer, Some(question))
        }
        ClientStatementKind::Opinion => (ClientStatementKindWire::Opinion, None),
    };
    let about = StatementAbout(question);
    let sentence = match source {
        ClientStatementSource::Recorded { .. } => format!(
            "Client statement {} ({about}) changes the existing context.",
            recorded.statement
        ),
        ClientStatementSource::Superseding { superseded, .. } => format!(
            "Client statement {} ({about}) supersedes client statement {}.",
            recorded.statement, superseded.recorded.statement
        ),
        ClientStatementSource::Corrected { corrected, .. } => format!(
            "Client statement {} ({about}) was corrected to wording v{}.",
            corrected.statement, corrected.version
        ),
    };
    Ok(Some((
        sentence,
        ImpactClientStatementWire {
            statement: recorded.statement,
            kind: statement_kind,
            question,
            quote: body(content, quote).await?,
            speaker: body(content, speaker).await?,
            channel: super::client_relay::channel_wire(channel),
            source_time_micros,
            recorder: member_name(snapshot, recorded.recorder),
            topic_version: recorded.topic_version,
            recorded_at_micros: recorded_at,
            targets: super::client_relay::context_targets_wire(
                content,
                snapshot,
                recorded.changes.as_deref().unwrap_or_default(),
            )
            .await?,
            revision,
        },
    )))
}

/// What a statement is, inside an S-09 cause sentence's parentheses.
struct StatementAbout(Option<u64>);

impl std::fmt::Display for StatementAbout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            Some(question) => write!(f, "an answer to question {question}"),
            None => f.write_str("a client opinion"),
        }
    }
}

/// The S-09 cause sentence and client review block of a verified marked
/// client review response: its words, source, recorder and marked targets.
async fn client_review_row(
    snapshot: &WorkbenchSnapshot,
    content: &dyn ContentStorePort,
    recorded: &ideapot_domain::client_relay::ClientReviewRecorded,
    record: &crate::RecordedDomainEvent,
) -> Result<(String, ImpactClientReviewWire), WorkbenchError> {
    let what = match recorded.outcome {
        ideapot_domain::client_relay::ClientReviewOutcome::ChangeRequested => {
            "the client requested changes to"
        }
        // Only a response that did not accept or requested changes marks.
        _ => "the client did not accept",
    };
    Ok((
        format!(
            "Client review response {} ({what} official version {}, relay {}) changes the existing context.",
            recorded.review, recorded.official_version, recorded.result_relay
        ),
        ImpactClientReviewWire {
            review: recorded.review,
            result_relay: recorded.result_relay,
            official_version: recorded.official_version,
            outcome: super::client_relay::outcome_wire(&recorded.outcome),
            quote: body(content, &recorded.quote).await?,
            speaker: body(content, &recorded.speaker).await?,
            channel: super::client_relay::channel_wire(recorded.channel),
            source_time_micros: recorded.source_time_micros,
            recorder: member_name(snapshot, recorded.recorder),
            topic_version: recorded.topic_version,
            recorded_at_micros: record.header.recorded_at,
            targets: super::client_relay::context_targets_wire(
                content,
                snapshot,
                recorded.changes.as_deref().unwrap_or_default(),
            )
            .await?,
        },
    ))
}

async fn resolve(
    viewer: Uuid,
    snapshot: &WorkbenchSnapshot,
    facts: ImpactFacts<'_>,
    content: &dyn ContentStorePort,
    reconsiderations: &agreement::reconsideration::ReconsiderationState,
    concept: &ConceptImpact,
) -> Result<ImpactReview, WorkbenchError> {
    let topic = snapshot.access.facts.topic_id;
    let scope = super::scope_objection::participation_scope_view(viewer, snapshot, content).await?;
    let allowed = snapshot
        .events
        .iter()
        .filter_map(|record| match &record.event {
            DomainEvent::MaterialRegistered(material)
                if AccessService::<dyn AccessReadPort>::material_visible(
                    viewer, snapshot, material,
                ) =>
            {
                Some(material.material_id)
            }
            _ => None,
        })
        .collect();
    // The shared fold is keyed by objection id, not by raising order.
    // Join its authorized models back to their ledger events for S-09.
    let mut objections_by_event: BTreeMap<_, _> = objection_models(snapshot, &allowed)
        .into_iter()
        .map(|objection| (objection.raised_event_id, objection))
        .collect();
    let objections: Vec<_> = snapshot
        .events
        .iter()
        .filter_map(|record| match &record.event {
            DomainEvent::ObjectionRaised(_) => objections_by_event.remove(&record.header.event_id),
            _ => None,
        })
        .collect();
    let current = if facts.groups.is_empty() {
        None
    } else {
        Some(ImpactCurrentWire {
            agreement: facts.current_agreement,
            official: facts
                .official
                .records
                .last()
                .map(|record| ImpactOfficialRecordWire {
                    official_version: record.official_version,
                    wording_version: record.wording_version,
                    topic_version: record.topic_version,
                }),
        })
    };
    let owner = super::execution::topic_owner(snapshot)?;
    let required = execution::required_judges(owner, &snapshot.access.facts);
    let requested_at = snapshot
        .events
        .iter()
        .filter_map(|recorded| {
            matches!(
                recorded.event,
                DomainEvent::Execution(crate::ExecutionEvent::JudgmentRequested(_))
            )
            .then_some((recorded.header.event_id, recorded.header.recorded_at))
        })
        .collect();
    let mut changes = Vec::with_capacity(facts.groups.len());
    for group in facts.groups {
        let mut topic_versions: Vec<_> = group
            .causes
            .iter()
            .map(|cause| cause.topic_version)
            .collect();
        topic_versions.sort_unstable();
        topic_versions.dedup();
        let topic_version = topic_versions[0];
        let source_event_id = group.causes[0].event_id();
        let source_index = group.source.map(|(index, _)| index);
        let mut change = ImpactChange {
            source_event_id,
            causes: group
                .causes
                .iter()
                .map(|cause| cause.cause().clone())
                .collect(),
            topic_versions,
            topic_version,
            recorded_at_micros: group.recorded_at,
            kinds: Vec::new(),
            descriptions: Vec::new(),
            reason: None,
            changed_by: None,
            material_id: None,
            scope_objection: None,
            client_statement: None,
            client_review: None,
            concept_correction: None,
            claims: Vec::new(),
            objections: Vec::new(),
            my_understanding: None,
            decision: None,
            official: None,
            executions: Vec::new(),
            artifacts: Vec::new(),
            generated_drafts: Vec::new(),
            people: Vec::new(),
        };
        for cause in &group.causes {
            let mut description = None;
            let mut kind = ImpactCauseKindWire::Unverified;
            if cause.valid() {
                match cause.cause().kind {
                    ChangeCauseKind::MaterialRevised
                    | ChangeCauseKind::MaterialWithdrawn
                    | ChangeCauseKind::MaterialAccessLost => {
                        if let Some((material, source)) =
                            context_reason::material_source(viewer, snapshot, cause.cause())
                        {
                            let title = body(content, &material.title).await?;
                            let (text, reason, by, source_kind) = match &source.event {
                                DomainEvent::MaterialRevised(event) => (
                                    format!(
                                        "“{title}” changed from v{} to v{}.",
                                        event.version.saturating_sub(1),
                                        event.version
                                    ),
                                    &event.reason,
                                    event.revised_by,
                                    ImpactCauseKindWire::MaterialRevised,
                                ),
                                DomainEvent::MaterialWithdrawn(event) => (
                                    format!("“{title}” was withdrawn."),
                                    &event.reason,
                                    event.withdrawn_by,
                                    ImpactCauseKindWire::MaterialWithdrawn,
                                ),
                                DomainEvent::MaterialAccessLost(event) => (
                                    format!("“{title}” has an unavailable original location."),
                                    &event.reason,
                                    event.reported_by,
                                    ImpactCauseKindWire::MaterialAccessLost,
                                ),
                                _ => return Err(WorkbenchError::Unavailable),
                            };
                            description = Some(text);
                            kind = source_kind;
                            change.reason = Some(body(content, reason).await?);
                            change.changed_by = Some(member_name(snapshot, by));
                            change.material_id = Some(material.material_id);
                        }
                    }
                    ChangeCauseKind::ClaimCorrected => {
                        if let Some((_, source)) = group.source {
                            if let DomainEvent::ClaimReviewed(review) = &source.event {
                                if let Some(claim) = facts.claims.get(&review.claim_id) {
                                    let previous = group
                                        .claims
                                        .get(&review.claim_id)
                                        .and_then(|(_, previous)| *previous)
                                        .unwrap_or(claim.recorded.state);
                                    description = Some(format!(
                                        "“{}” was corrected after an objection: {} → {}.",
                                        context_reason::excerpt(
                                            &body(content, &claim.recorded.body).await?
                                        ),
                                        state_label(previous),
                                        state_label(review.state)
                                    ));
                                    kind = ImpactCauseKindWire::ClaimCorrected;
                                    change.reason = Some(body(content, &review.result).await?);
                                    change.changed_by =
                                        Some(member_name(snapshot, review.reviewer));
                                }
                            }
                        }
                    }
                    ChangeCauseKind::InvariantRevised => {
                        if let Some((_, source)) = group.source {
                            if let DomainEvent::TopicInvariantRevised(invariant) = &source.event {
                                description = Some(format!(
                                    "Invariant “{}” was revised to v{}.",
                                    context_reason::excerpt(
                                        &body(content, &invariant.statement).await?
                                    ),
                                    group.invariant_version
                                ));
                                kind = ImpactCauseKindWire::InvariantRevised;
                                change.reason = Some(body(content, &invariant.reason).await?);
                                change.changed_by =
                                    Some(member_name(snapshot, invariant.revised_by));
                            }
                        }
                    }
                    ChangeCauseKind::ParticipationScopeAccepted => {
                        if let Some((raised, _)) =
                            context_reason::scope_objection_source(snapshot, cause.cause())
                        {
                            description = Some(format!(
                                "{} became a related member after participation objection {} was accepted by every required party.",
                                member_name(snapshot, raised.objector),
                                raised.objection
                            ));
                            kind = ImpactCauseKindWire::ParticipationScopeAccepted;
                            change.reason = Some(body(content, &raised.reason).await?);
                            change.scope_objection = Some(raised.objection);
                        }
                    }
                    ChangeCauseKind::ConceptCorrected => {
                        if let (Some((corrected, _)), Some(correction)) = (
                            context_reason::concept_correction_source(
                                viewer,
                                snapshot,
                                cause.cause(),
                            ),
                            concept.correction(cause.cause().event_id),
                        ) {
                            description = Some(format!(
                                "Concept {}, meaning {} was corrected from v{} to v{}.",
                                corrected.concept,
                                corrected.meaning,
                                corrected.previous_version,
                                corrected.version
                            ));
                            kind = ImpactCauseKindWire::ConceptCorrected;
                            change.reason = Some(body(content, &corrected.reason).await?);
                            change.changed_by = Some(member_name(snapshot, corrected.author));
                            change.concept_correction = Some(ImpactConceptCorrectionWire {
                                concept: corrected.concept,
                                meaning: corrected.meaning,
                                previous_version: corrected.previous_version,
                                version: corrected.version,
                                statements: correction
                                    .reach
                                    .statements
                                    .iter()
                                    .map(|(statement, version)| ImpactCorrectedStatementWire {
                                        statement: *statement,
                                        version: *version,
                                    })
                                    .collect(),
                                dependent_meanings: correction
                                    .reach
                                    .dependents
                                    .iter()
                                    .map(|(concept, meaning)| ImpactDependentMeaningWire {
                                        concept: *concept,
                                        meaning: *meaning,
                                    })
                                    .collect(),
                            });
                        }
                    }
                    ChangeCauseKind::ClientStatementRecorded => {
                        if let Some(source) =
                            context_reason::client_statement_source(viewer, snapshot, cause.cause())
                        {
                            if let Some((sentence, statement)) =
                                client_statement_row(snapshot, content, &source).await?
                            {
                                description = Some(sentence);
                                kind = ImpactCauseKindWire::ClientStatementRecorded;
                                // The row names no changer and no reason: the
                                // words are the client's, quoted in
                                // `client_statement`; a correction's corrector
                                // and reason are in its `revision`.
                                change.client_statement = Some(statement);
                            }
                        }
                    }
                    ChangeCauseKind::ClientReviewRecorded => {
                        if let Some((recorded, record)) =
                            context_reason::client_review_source(viewer, snapshot, cause.cause())
                        {
                            let (sentence, review) =
                                client_review_row(snapshot, content, recorded, record).await?;
                            description = Some(sentence);
                            kind = ImpactCauseKindWire::ClientReviewRecorded;
                            // No changer and no reason: the words are the
                            // client's, quoted in `client_review`.
                            change.client_review = Some(review);
                        }
                    }
                    ChangeCauseKind::PremiseChanged => {
                        if let Some(premise) = facts
                            .premises
                            .iter()
                            .find(|premise| premise.cause.event_id == source_event_id)
                        {
                            description =
                                premise::change_text(viewer, snapshot, content, premise).await?;
                            kind = ImpactCauseKindWire::PremiseChanged;
                            // A direct material cause already supplied this; a claim review may
                            // create only a premise cause, whose actor is equally public.
                            if let Some((_, source)) = group.source {
                                if let DomainEvent::ClaimReviewed(review) = &source.event {
                                    change.changed_by =
                                        Some(member_name(snapshot, review.reviewer));
                                }
                            }
                        }
                    }
                }
            }
            change.kinds.push(kind);
            change.descriptions.push(description.unwrap_or_else(|| {
                format!(
                    "The topic context changed at Topic v{}.",
                    cause.topic_version
                )
            }));
        }
        for id in &facts.claim_order {
            let Some((role, previous)) = group.claims.get(id) else {
                continue;
            };
            let Some(claim) = facts.claims.get(id) else {
                continue;
            };
            let review = if *role == ImpactClaimRoleWire::Corrected {
                ImpactClaimReviewWire::NotApplicable
            } else if source_index
                .zip(claim.last_review)
                .is_some_and(|(source, review)| review > source)
            {
                ImpactClaimReviewWire::ReviewedSince
            } else {
                ImpactClaimReviewWire::ReviewNeeded
            };
            change.claims.push(ImpactClaimWire {
                claim_id: *id,
                claim: context_reason::excerpt(&body(content, &claim.recorded.body).await?),
                state: state_label(claim.state).into(),
                previous_state: previous.map(|state| state_label(state).into()),
                role: *role,
                review,
            });
        }
        for objection in &objections {
            let Some(claim) = change
                .claims
                .iter()
                .find(|claim| claim.claim_id == objection.claim_id)
            else {
                continue;
            };
            let last = objection.resolutions.last();
            let resolution = match last {
                Some(resolution) => Some(ImpactResolutionWire {
                    status: objection_status(resolution.status),
                    resolved_by: member_name(snapshot, resolution.resolved_by),
                    reason: optional_body(content, resolution.known_reason.as_ref()).await?,
                }),
                None => None,
            };
            change.objections.push(ImpactObjectionWire {
                claim_id: objection.claim_id,
                claim: claim.claim.clone(),
                raised_by: member_name(snapshot, objection.raised_by),
                reason: body(content, &objection.reason).await?,
                status: objection_status(objection.status),
                resolution,
                made_this_change: objection.resolutions.iter().any(|resolution| {
                    resolution.status == ObjectionStatus::Accepted
                        && resolution.review_event_id == Some(source_event_id)
                }),
            });
        }
        if let Some(check) = group.understanding {
            let invalidated_by_source = facts.own_invalidations.iter().any(|invalidation| {
                invalidation.alignment_id == check.alignment_id
                    && invalidation
                        .cause
                        .as_ref()
                        .is_some_and(|cause| cause.event_id == source_event_id)
            });
            if check.topic_version == topic_version.saturating_sub(1) || invalidated_by_source {
                change.my_understanding = Some(ImpactUnderstandingWire {
                    checked_at_topic_version: check.topic_version,
                    checked_again_at_topic_version: facts
                        .own_checks
                        .iter()
                        .find(|check| {
                            check.topic_version
                                >= *change.topic_versions.last().unwrap_or(&topic_version)
                        })
                        .map(|check| check.topic_version),
                });
            }
        }
        let valid_premise = group
            .causes
            .iter()
            .any(|cause| cause.valid() && cause.cause().kind == ChangeCauseKind::PremiseChanged);
        let premise = valid_premise
            .then(|| {
                facts
                    .premises
                    .iter()
                    .find(|premise| premise.cause.event_id == source_event_id)
            })
            .flatten();
        // A concept correction reaches the decision through the recorded links
        // that were active just before it, never through a premise change.
        let concept_reach = group
            .causes
            .iter()
            .filter(|cause| {
                cause.valid() && cause.cause().kind == ChangeCauseKind::ConceptCorrected
            })
            .find_map(|cause| concept.correction(cause.event_id()))
            .and_then(|correction| match &correction.reach.decision {
                DecisionReach::Reached {
                    wording_versions,
                    official_versions,
                    ..
                } => Some((wording_versions, official_versions)),
                DecisionReach::Undetermined | DecisionReach::None => None,
            });
        if let Some(before) = group.before {
            let determined = premise.is_some_and(|premise| {
                premise
                    .hit
                    .wording_versions
                    .contains(&before.wording_version)
            }) || concept_reach
                .is_some_and(|(wordings, _)| wordings.contains(&before.wording_version));
            let mut chain = Vec::new();
            let mut premise_changes = Vec::new();
            if determined {
                if let Some(premise) = premise {
                    let wires = premise::changes_wire(
                        viewer,
                        snapshot,
                        content,
                        std::slice::from_ref(premise),
                    )
                    .await?;
                    for wire in wires {
                        premise_changes.push(wire.text);
                        chain.extend(wire.path);
                    }
                }
            }
            change.decision = Some(ImpactDecisionWire {
                wording_version: before.wording_version,
                determined,
                premise_changes,
                chain,
                before,
            });
        }
        if let Some(official) = group.official {
            let replaced_by = facts
                .official
                .records
                .iter()
                .find(|record| record.official_version > official.official_version)
                .map(|record| record.official_version);
            change.official = Some(ImpactOfficialWire {
                official_version: official.official_version,
                wording_version: official.wording_version,
                topic_version: official.topic_version,
                current: replaced_by.is_none(),
                replaced_by,
                determined: premise.is_some_and(|premise| {
                    premise
                        .hit
                        .wording_versions
                        .contains(&official.wording_version)
                }) || concept_reach.is_some_and(|(wordings, officials)| {
                    officials.contains(&official.official_version)
                        || wordings.contains(&official.wording_version)
                }),
                // Joined after resolution, from the same snapshot.
                reconsideration: None,
            });
            for record in &facts.executions.executions {
                if record.registered.official_version != official.official_version {
                    continue;
                }
                change.executions.push(ImpactExecutionWire {
                    number: record.registered.number,
                    name: body(content, &record.registered.name).await?,
                    assignee: member_name(snapshot, record.registered.assignee),
                    state: super::execution::state_wire(execution::operating_state(record)),
                    judgment_request: super::execution::request_view(
                        record,
                        reconsiderations,
                        &requested_at,
                    )?
                    .map(super::execution::request_wire),
                    reversibility: super::execution::reversibility_wire(
                        record.registered.reversibility,
                    ),
                    treated_as_irreversible: execution::treated_as_irreversible(
                        record.registered.reversibility,
                    ),
                    round_status: match execution::round_status(record, &required) {
                        execution::RoundStatus::NotStated => RoundStatusWire::NotStated,
                        execution::RoundStatus::Pending(_) => RoundStatusWire::Pending,
                    },
                    held: record
                        .held
                        .last()
                        .map(|(_, held)| super::execution::judgment_wire(held.judgment)),
                    completed: record.completed.is_some(),
                });
            }
        }
        for impact in &facts.impacts {
            if impact.cause.event_id == source_event_id {
                if let Some(number) = facts.artifacts.get(&impact.artifact_id) {
                    change.artifacts.push(ImpactArtifactWire {
                        number: *number,
                        artifact_version: impact.artifact_version,
                    });
                }
            }
        }
        for member in &snapshot.access.facts.members {
            let assignee_of = facts
                .executions
                .executions
                .iter()
                .filter(|record| {
                    record.registered.assignee == *member
                        && change
                            .executions
                            .iter()
                            .any(|execution| execution.number == record.registered.number)
                })
                .map(|record| record.registered.number)
                .collect::<Vec<_>>();
            let related = snapshot.access.facts.related.contains(member);
            let owner = *member == owner && !change.executions.is_empty();
            if related || owner || !assignee_of.is_empty() {
                change.people.push(ImpactPersonWire {
                    handle: member_name(snapshot, *member),
                    owner,
                    related,
                    assignee_of,
                });
            }
        }
        change.people.sort_by(|a, b| a.handle.cmp(&b.handle));
        changes.push(change);
    }
    Ok(ImpactReview {
        topic_id: topic,
        topic_version: snapshot.access.facts.version,
        current,
        changes,
        reconsiderations: Vec::new(),
        scope,
        generated_drafts_unavailable: false,
    })
}

#[cfg(test)]
mod client_statement_tests {
    use super::*;
    use crate::{canonicalize, Actor, ActorKind, EventHeader, RecordedDomainEvent};
    use ideapot_domain::{
        claim::{ClaimReviewed, ContributionForm},
        client_relay::{
            client_relay_stream_id, context_cause, revision_cause, ClientChannel,
            ClientQuestionPosed, ClientRelayEvent, ClientStatementCorrected,
            ClientStatementRecorded,
        },
        topic::{TopicContextAdvanced, TopicOpened},
    };

    const MARKED: u128 = 20;
    const UNMARKED: u128 = 21;

    fn id(value: u128) -> Uuid {
        Uuid::from_u128(value)
    }

    fn recorded(event_id: Uuid, stream_id: Uuid, event: DomainEvent) -> RecordedDomainEvent {
        RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id,
                causation_id: id(90),
                correlation_id: id(90),
                actor: Actor {
                    kind: ActorKind::Human,
                    id: id(2).to_string(),
                },
                recorded_at: 100,
                stream_id,
                payload: canonicalize(&event),
            },
            event,
        }
    }

    fn claim(claim_id: Uuid) -> RecordedDomainEvent {
        recorded(
            Uuid::from_u128(claim_id.as_u128() + 100),
            claim_id,
            DomainEvent::ClaimRecorded(ClaimRecorded {
                schema_version: 1,
                claim_id,
                topic_id: id(1),
                body: ContentRef {
                    content_id: claim_id,
                    version: 1,
                },
                form: ContributionForm::Claim,
                state: EpistemicState::ConditionalAssumption,
                evidence: Vec::new(),
                interprets: None,
                condition: None,
                scope: None,
                review_result: None,
                contributor: id(2),
            }),
        )
    }

    /// Two claims; the recorder id(2), the only member, marks the first.
    fn snapshot() -> WorkbenchSnapshot {
        let reference = ContentRef {
            content_id: id(5),
            version: 1,
        };
        let statement = ClientStatementRecorded {
            statement: 1,
            statement_id: id(3),
            topic_id: id(1),
            topic_version: 0,
            kind: ClientStatementKind::Answer { question: 1 },
            quote: reference.clone(),
            speaker: reference,
            channel: ClientChannel::Meeting,
            source_time_micros: 0,
            recorder: id(2),
            changes: Some(vec![ClientContextTarget::Claim {
                id: id(MARKED),
                version: 1,
            }]),
            supersedes: None,
        };
        let cause = context_cause(id(7), &statement);
        WorkbenchSnapshot {
            access: crate::TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: id(1),
                    members: BTreeSet::from([id(2)]),
                    related: BTreeSet::new(),
                    version: 1,
                },
                authorization_position: LedgerPosition(10),
            },
            events: vec![
                claim(id(MARKED)),
                claim(id(UNMARKED)),
                recorded(
                    id(7),
                    client_relay_stream_id(id(1)),
                    DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(statement)),
                ),
                recorded(
                    id(11),
                    id(1),
                    DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
                        schema_version: 1,
                        topic_id: id(1),
                        material_id: None,
                        material_version: None,
                        cause,
                        advanced_by: id(2),
                    }),
                ),
            ],
            handles: BTreeMap::from([(id(2), "recorder".into())]),
            artifact_streams: BTreeMap::new(),
        }
    }

    #[test]
    fn only_marked_claims_join_the_row_as_changed_by_the_client_statement() {
        let snapshot = snapshot();
        let facts = collect(id(2), &snapshot, &ConceptImpact::default()).unwrap();
        assert_eq!(facts.groups.len(), 1);
        let group = &facts.groups[0];
        assert_eq!(group.causes[0].topic_version, 1);
        assert!(group.source.is_some());
        assert_eq!(
            group
                .claims
                .iter()
                .map(|(id, (role, previous))| (*id, *role, *previous))
                .collect::<Vec<_>>(),
            vec![(
                id(MARKED),
                ImpactClaimRoleWire::ChangedByClientStatement,
                None
            )]
        );
        // A viewer who is not a current member keeps only the public carrier row.
        let outsider = collect(id(99), &snapshot, &ConceptImpact::default()).unwrap();
        assert_eq!(outsider.groups.len(), 1);
        assert!(outsider.groups[0].source.is_none());
        assert!(outsider.groups[0].claims.is_empty());
    }

    const TOPIC: u128 = 1;
    const EARLIER_ID: u128 = 3;
    const LATER_ID: u128 = 6;
    const INTERPRETING: u128 = 22;
    const LATER_MARKED: u128 = 23;

    fn reference(content: u128) -> ContentRef {
        ContentRef {
            content_id: id(content),
            version: 1,
        }
    }

    fn at(time: i64, mut record: RecordedDomainEvent) -> RecordedDomainEvent {
        record.header.recorded_at = time;
        record
    }

    fn relay(event_id: u128, event: ClientRelayEvent) -> RecordedDomainEvent {
        recorded(
            id(event_id),
            client_relay_stream_id(id(TOPIC)),
            DomainEvent::ClientRelay(event),
        )
    }

    fn carrier(event_id: u128, cause: ChangeCause) -> RecordedDomainEvent {
        recorded(
            id(event_id),
            id(TOPIC),
            DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
                schema_version: 1,
                topic_id: id(TOPIC),
                material_id: None,
                material_version: None,
                cause: Some(cause),
                advanced_by: id(2),
            }),
        )
    }

    /// One citation of statement 1 at wording `version`.
    fn citing(version: u64) -> Vec<ClientStatementCitation> {
        vec![ClientStatementCitation {
            statement_id: id(EARLIER_ID),
            version,
        }]
    }

    /// Topic v1 opened by id(2). Statement 1 (recorder id(2), unmarked) is
    /// interpreted by claim INTERPRETING when `cited`; id(2) corrects it to
    /// wording v2 (Topic v2); the claim's author then re-cites wording v2;
    /// member id(4) records statement 2, which supersedes statement 1 and
    /// marks claim LATER_MARKED (Topic v3).
    fn revisions(cited: bool) -> WorkbenchSnapshot {
        let mut interpreting = claim(id(INTERPRETING));
        if let DomainEvent::ClaimRecorded(event) = &mut interpreting.event {
            event.interprets = cited.then(|| citing(1));
        }
        WorkbenchSnapshot {
            access: crate::TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: id(TOPIC),
                    members: BTreeSet::from([id(2), id(4)]),
                    related: BTreeSet::new(),
                    version: 3,
                },
                authorization_position: LedgerPosition(20),
            },
            events: vec![
                recorded(
                    id(30),
                    id(TOPIC),
                    DomainEvent::TopicOpened(TopicOpened {
                        schema_version: 1,
                        topic_id: id(TOPIC),
                        owner_id: id(2),
                        title: reference(80),
                        purpose: reference(81),
                    }),
                ),
                relay(
                    40,
                    ClientRelayEvent::ClientQuestionPosed(ClientQuestionPosed {
                        question: 1,
                        topic_id: id(TOPIC),
                        topic_version: 1,
                        author: id(2),
                        body: reference(82),
                    }),
                ),
                at(
                    1_000,
                    relay(
                        41,
                        ClientRelayEvent::ClientStatementRecorded(ClientStatementRecorded {
                            statement: 1,
                            statement_id: id(EARLIER_ID),
                            topic_id: id(TOPIC),
                            topic_version: 1,
                            kind: ClientStatementKind::Answer { question: 1 },
                            quote: reference(50),
                            speaker: reference(51),
                            channel: ClientChannel::Meeting,
                            source_time_micros: 0,
                            recorder: id(2),
                            changes: None,
                            supersedes: None,
                        }),
                    ),
                ),
                interpreting,
                claim(id(LATER_MARKED)),
                at(
                    2_000,
                    relay(
                        42,
                        ClientRelayEvent::ClientStatementCorrected(ClientStatementCorrected {
                            statement: 1,
                            statement_id: id(EARLIER_ID),
                            topic_id: id(TOPIC),
                            topic_version: 1,
                            version: 2,
                            quote: reference(52),
                            speaker: reference(53),
                            channel: ClientChannel::Call,
                            source_time_micros: 86_400_000_000,
                            reason: reference(54),
                            corrected_by: id(2),
                        }),
                    ),
                ),
                carrier(43, revision_cause(id(42), id(EARLIER_ID))),
                recorded(
                    id(122),
                    id(INTERPRETING),
                    DomainEvent::ClaimReviewed(ClaimReviewed {
                        schema_version: 1,
                        claim_id: id(INTERPRETING),
                        topic_id: id(TOPIC),
                        state: EpistemicState::ConditionalAssumption,
                        evidence: Vec::new(),
                        condition: None,
                        result: reference(57),
                        reviewer: id(2),
                        interprets: cited.then(|| citing(2)),
                    }),
                ),
                at(
                    3_000,
                    relay(
                        44,
                        ClientRelayEvent::ClientStatementRecorded(ClientStatementRecorded {
                            statement: 2,
                            statement_id: id(LATER_ID),
                            topic_id: id(TOPIC),
                            topic_version: 2,
                            kind: ClientStatementKind::Answer { question: 1 },
                            quote: reference(55),
                            speaker: reference(56),
                            channel: ClientChannel::Meeting,
                            source_time_micros: 0,
                            recorder: id(4),
                            changes: Some(vec![ClientContextTarget::Claim {
                                id: id(LATER_MARKED),
                                version: 1,
                            }]),
                            supersedes: Some(1),
                        }),
                    ),
                ),
                carrier(45, revision_cause(id(44), id(LATER_ID))),
            ],
            handles: BTreeMap::from([(id(2), "recorder".into()), (id(4), "later".into())]),
            artifact_streams: BTreeMap::new(),
        }
    }

    async fn impact_rows(viewer: Uuid, snapshot: &WorkbenchSnapshot) -> ImpactReview {
        let memory = crate::testkit::commit_memory::MemoryCommitPort::default();
        let content = CachedContent::new(&memory);
        {
            let mut bodies = content.bodies.lock().expect("content cache poisoned");
            for (content_id, body) in [
                (50, "W1"),
                (51, "Speaker one"),
                (52, "W2"),
                (53, "Speaker two"),
                (54, "Typo in the quote"),
                (55, "W3"),
                (56, "Speaker three"),
                (INTERPRETING, "Claim P"),
                (LATER_MARKED, "Claim Q"),
            ] {
                bodies.insert((id(content_id), 1), Some(body.to_owned()));
            }
        }
        let concept = ConceptImpact::of(snapshot).unwrap();
        let facts = collect(viewer, snapshot, &concept).unwrap();
        let (_, reconsiderations) =
            super::super::reconsideration::fold_reconsiderations(snapshot).unwrap();
        resolve(
            viewer,
            snapshot,
            facts,
            &content,
            &reconsiderations,
            &concept,
        )
        .await
        .unwrap()
    }

    fn roles(change: &ImpactChange) -> Vec<(Uuid, ImpactClaimRoleWire, ImpactClaimReviewWire)> {
        change
            .claims
            .iter()
            .map(|claim| (claim.claim_id, claim.role, claim.review))
            .collect()
    }

    #[tokio::test]
    async fn correction_and_supersession_rows_carry_the_revision_and_the_interpreting_claims() {
        let snapshot = revisions(true);
        for viewer in [id(2), id(4)] {
            let review = impact_rows(viewer, &snapshot).await;
            assert_eq!(review.changes.len(), 2);
            // Newest first: the supersession at Topic v3, then the correction.
            let (superseding, corrected) = (&review.changes[0], &review.changes[1]);

            assert_eq!(corrected.topic_version, 2);
            assert_eq!(
                corrected.kinds,
                vec![ImpactCauseKindWire::ClientStatementRecorded]
            );
            assert_eq!(
                corrected.descriptions,
                vec!["Client statement 1 (an answer to question 1) was corrected to wording v2."]
            );
            assert_eq!(corrected.reason, None);
            assert_eq!(corrected.changed_by, None);
            assert_eq!(
                corrected.client_statement,
                Some(ImpactClientStatementWire {
                    statement: 1,
                    kind: ClientStatementKindWire::Answer,
                    question: Some(1),
                    quote: "W2".into(),
                    speaker: "Speaker two".into(),
                    channel: ClientChannelWire::Call,
                    source_time_micros: 86_400_000_000,
                    recorder: "recorder".into(),
                    topic_version: 1,
                    recorded_at_micros: 1_000,
                    targets: Vec::new(),
                    revision: Some(ImpactClientRevisionWire::Corrected {
                        version: 2,
                        reason: "Typo in the quote".into(),
                        corrected_by: "recorder".into(),
                        corrected_at_micros: 2_000,
                        previous: ClientWordingWire {
                            version: 1,
                            quote: "W1".into(),
                            speaker: "Speaker one".into(),
                            channel: ClientChannelWire::Meeting,
                            source_time_micros: 0,
                        },
                    }),
                })
            );
            // The author re-cited wording v2 after the correction.
            assert_eq!(
                roles(corrected),
                vec![(
                    id(INTERPRETING),
                    ImpactClaimRoleWire::InterpretsClientStatement,
                    ImpactClaimReviewWire::ReviewedSince
                )]
            );

            assert_eq!(superseding.topic_version, 3);
            assert_eq!(
                superseding.descriptions,
                vec!["Client statement 2 (an answer to question 1) supersedes client statement 1."]
            );
            assert_eq!(
                superseding.client_statement,
                Some(ImpactClientStatementWire {
                    statement: 2,
                    kind: ClientStatementKindWire::Answer,
                    question: Some(1),
                    quote: "W3".into(),
                    speaker: "Speaker three".into(),
                    channel: ClientChannelWire::Meeting,
                    source_time_micros: 0,
                    recorder: "later".into(),
                    topic_version: 2,
                    recorded_at_micros: 3_000,
                    targets: vec![ClientContextTargetWire {
                        kind: ClientContextTargetKindWire::Claim,
                        version: 1,
                        text: "Claim Q".into(),
                    }],
                    // Statement 1 as it stood when it was superseded.
                    revision: Some(ImpactClientRevisionWire::Supersedes {
                        statement: 1,
                        previous: ClientWordingWire {
                            version: 2,
                            quote: "W2".into(),
                            speaker: "Speaker two".into(),
                            channel: ClientChannelWire::Call,
                            source_time_micros: 86_400_000_000,
                        },
                    }),
                })
            );
            assert_eq!(
                roles(superseding),
                vec![
                    (
                        id(INTERPRETING),
                        ImpactClaimRoleWire::InterpretsClientStatement,
                        ImpactClaimReviewWire::ReviewNeeded
                    ),
                    (
                        id(LATER_MARKED),
                        ImpactClaimRoleWire::ChangedByClientStatement,
                        ImpactClaimReviewWire::ReviewNeeded
                    ),
                ]
            );
        }
    }

    #[tokio::test]
    async fn claims_that_do_not_interpret_the_revised_statement_stay_off_the_rows() {
        let review = impact_rows(id(2), &revisions(false)).await;
        assert!(review.changes[1].claims.is_empty());
        assert_eq!(
            roles(&review.changes[0]),
            vec![(
                id(LATER_MARKED),
                ImpactClaimRoleWire::ChangedByClientStatement,
                ImpactClaimReviewWire::ReviewNeeded
            )]
        );
    }

    /// The interpreting claim's author reviews it last, replacing its
    /// citations with `interprets`.
    fn reviewed_last(
        mut snapshot: WorkbenchSnapshot,
        interprets: Vec<ClientStatementCitation>,
    ) -> WorkbenchSnapshot {
        snapshot.events.push(recorded(
            id(123),
            id(INTERPRETING),
            DomainEvent::ClaimReviewed(ClaimReviewed {
                schema_version: 1,
                claim_id: id(INTERPRETING),
                topic_id: id(TOPIC),
                state: EpistemicState::ConditionalAssumption,
                evidence: Vec::new(),
                condition: None,
                result: reference(58),
                reviewer: id(2),
                interprets: Some(interprets),
            }),
        ));
        snapshot
    }

    #[tokio::test]
    async fn a_claim_that_no_longer_interprets_the_statement_leaves_the_earlier_rows() {
        let review = impact_rows(id(2), &reviewed_last(revisions(true), Vec::new())).await;
        assert!(review.changes[1].claims.is_empty());
        assert_eq!(
            roles(&review.changes[0]),
            vec![(
                id(LATER_MARKED),
                ImpactClaimRoleWire::ChangedByClientStatement,
                ImpactClaimReviewWire::ReviewNeeded
            )]
        );
    }

    #[tokio::test]
    async fn a_claim_that_interprets_the_statement_now_joins_the_earlier_rows() {
        let review = impact_rows(id(2), &reviewed_last(revisions(false), citing(2))).await;
        let interprets = (
            id(INTERPRETING),
            ImpactClaimRoleWire::InterpretsClientStatement,
            ImpactClaimReviewWire::ReviewedSince,
        );
        assert_eq!(roles(&review.changes[1]), vec![interprets]);
        assert_eq!(
            roles(&review.changes[0]),
            vec![
                interprets,
                (
                    id(LATER_MARKED),
                    ImpactClaimRoleWire::ChangedByClientStatement,
                    ImpactClaimReviewWire::ReviewNeeded
                ),
            ]
        );
    }

    #[test]
    fn a_viewer_who_is_not_a_current_member_keeps_only_the_public_carrier_rows() {
        let snapshot = revisions(true);
        let outsider = collect(id(99), &snapshot, &ConceptImpact::default()).unwrap();
        assert_eq!(outsider.groups.len(), 2);
        for group in &outsider.groups {
            assert!(group.source.is_none());
            assert!(group.claims.is_empty());
        }
    }
}
