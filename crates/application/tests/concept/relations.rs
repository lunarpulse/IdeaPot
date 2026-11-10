// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-06 relations between meanings and links from meanings to claims, the
//! decision wording, the official record and client statements (epic 7 entry
//! 6) against the in-memory ledger. Every command is one atomic batch (bodies,
//! one event on the topic's concept stream, receipt); the raw text is
//! validated before any port call; replays come only after the current-member
//! check and before any target or source is resolved; stale versions and
//! changed candidate sets conflict; nothing is inferred, reversed or written to
//! a claim, agreement or source stream.
use super::*;
use ideapot_application::agreement::decision_stream_id;
use ideapot_application::{client_relay_stream_id, official_stream_id};
use ideapot_application::{
    correct_link, correct_relation, handle_agreement, handle_understanding, officialize_decision,
    record_link, record_relation, retract_link, retract_relation, CorrectLinkRequest,
    CorrectRelationRequest, ExpectedStreamVersion, LinkReceipt, LinkTarget,
    OfficializeDecisionRequest, RecordLinkRequest, RecordRelationRequest, RelationReceipt,
    RetractLinkRequest, RetractRelationRequest, UnderstandingReads,
};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    LinkTargetCandidateWire, LinkTargetChoiceWire, LinkTargetKindWire, MeaningEndWire,
    MeaningLinkWire, RelationTypeWire, RelationWire, CONCEPT_CONDITION_MAX_CHARS,
    CONCEPT_REASON_MAX_CHARS,
};

const SELF_RELATION: &str = "A meaning cannot be related to itself.";
const DUPLICATE_RELATION: &str =
    "That relation is already recorded. Correct the existing relation instead.";
const DUPLICATE_LINK: &str = "That link is already recorded. Correct the existing link instead.";
const RETRACTED: &str = "A retracted relation or link cannot be changed.";
const NO_RELATION: &str = "That relation or link is not in this topic.";
const TARGET_UNAVAILABLE: &str = "The selected target is unavailable.";
const RELATION_NOT_PERSON: &str = "Only a person can record relations and links.";
const CONDITION: &str = "Only while billing is monthly";
const WORDING: &str = "Pilot with two teams";
const WORDING_2: &str = "Pilot with three teams";

fn end(concept: u64, meaning: u64, version: u64) -> MeaningEndWire {
    MeaningEndWire {
        concept,
        meaning,
        version,
    }
}

fn choice(kind: LinkTargetKindWire, handle: u64, version: u64) -> LinkTargetChoiceWire {
    LinkTargetChoiceWire {
        kind,
        handle,
        version,
    }
}

impl Fixture {
    pub(super) fn relation_request(
        &self,
        from: MeaningEndWire,
        to: MeaningEndWire,
        relation_type: RelationTypeWire,
    ) -> RecordRelationRequest {
        RecordRelationRequest {
            topic_id: self.topic,
            command_id: self.command(),
            from,
            to,
            relation_type,
            condition: String::new(),
            candidate_snapshot: 0,
            sources: Vec::new(),
        }
    }

    pub(super) async fn relate(
        &self,
        who: u128,
        from: MeaningEndWire,
        to: MeaningEndWire,
        relation_type: RelationTypeWire,
    ) -> RelationReceipt {
        record_relation(
            &self.ports(),
            &human(who),
            self.relation_request(from, to, relation_type),
        )
        .await
        .expect("relation recorded")
    }

    pub(super) fn correct_relation_request(
        &self,
        relation: u64,
        version: u64,
        from: MeaningEndWire,
        to: MeaningEndWire,
        relation_type: RelationTypeWire,
        reason: &str,
    ) -> CorrectRelationRequest {
        CorrectRelationRequest {
            topic_id: self.topic,
            command_id: self.command(),
            relation,
            version,
            from,
            to,
            relation_type,
            condition: String::new(),
            reason: reason.into(),
            candidate_snapshot: 0,
            sources: Vec::new(),
        }
    }

    pub(super) fn retract_relation_request(
        &self,
        relation: u64,
        version: u64,
        reason: &str,
    ) -> RetractRelationRequest {
        RetractRelationRequest {
            topic_id: self.topic,
            command_id: self.command(),
            relation,
            version,
            reason: reason.into(),
        }
    }

    pub(super) fn link_request(
        &self,
        read: &ConceptsWire,
        meaning: MeaningEndWire,
        target: LinkTargetChoiceWire,
    ) -> RecordLinkRequest {
        RecordLinkRequest {
            topic_id: self.topic,
            command_id: self.command(),
            meaning,
            target,
            target_snapshot: read.target_snapshot,
            condition: String::new(),
            candidate_snapshot: 0,
            sources: Vec::new(),
        }
    }

    pub(super) fn correct_link_request(
        &self,
        read: &ConceptsWire,
        link: u64,
        version: u64,
        meaning: MeaningEndWire,
        target: LinkTargetChoiceWire,
        reason: &str,
    ) -> CorrectLinkRequest {
        CorrectLinkRequest {
            topic_id: self.topic,
            command_id: self.command(),
            link,
            link_snapshot: read.link_snapshot,
            version,
            meaning,
            target,
            target_snapshot: read.target_snapshot,
            condition: String::new(),
            reason: reason.into(),
            candidate_snapshot: 0,
            sources: Vec::new(),
        }
    }

    pub(super) fn retract_link_request(
        &self,
        read: &ConceptsWire,
        link: u64,
        version: u64,
        reason: &str,
    ) -> RetractLinkRequest {
        RetractLinkRequest {
            topic_id: self.topic,
            command_id: self.command(),
            link,
            link_snapshot: read.link_snapshot,
            version,
            reason: reason.into(),
        }
    }

    /// The target of `kind` the read offers; a claim by its text.
    pub(super) fn offered(
        &self,
        read: &ConceptsWire,
        kind: LinkTargetKindWire,
        text: Option<&str>,
    ) -> LinkTargetChoiceWire {
        let candidate = read
            .target_candidates
            .iter()
            .find(|candidate| {
                candidate.kind == kind && (text.is_none() || candidate.text.as_deref() == text)
            })
            .unwrap_or_else(|| panic!("no {kind:?} candidate {text:?}"));
        choice(kind, candidate.handle, candidate.version)
    }

    pub(super) async fn link(
        &self,
        who: u128,
        meaning: MeaningEndWire,
        kind: LinkTargetKindWire,
        text: Option<&str>,
    ) -> LinkReceipt {
        let read = self.read(who).await;
        let target = self.offered(&read, kind, text);
        record_link(
            &self.ports(),
            &human(who),
            self.link_request(&read, meaning, target),
        )
        .await
        .expect("link recorded")
    }

    pub(super) async fn topic_version(&self) -> u64 {
        self.store
            .workbench_snapshot(self.topic)
            .await
            .unwrap()
            .unwrap()
            .access
            .facts
            .version
    }

    pub(super) async fn claim(
        &self,
        who: u128,
        body: &str,
        state: &str,
        condition: Option<&str>,
    ) -> Uuid {
        self.workbench(
            who,
            WorkbenchActionWire::RecordClaim {
                body: body.into(),
                form: "Claim".into(),
                state: state.into(),
                evidence: Vec::new(),
                condition: condition.map(Into::into),
                scope: None,
                review_result: None,
                interprets: Vec::new(),
            },
        )
        .await
    }

    pub(super) fn events_on(&self, stream: Uuid) -> Vec<RecordedDomainEvent> {
        self.store
            .events()
            .into_iter()
            .filter(|recorded| recorded.header.stream_id == stream)
            .collect()
    }

    pub(super) fn claim_version(&self, claim: Uuid) -> u64 {
        self.events_on(claim)
            .iter()
            .filter(|recorded| {
                matches!(
                    recorded.event,
                    DomainEvent::ClaimRecorded(_) | DomainEvent::ClaimReviewed(_)
                )
            })
            .count() as u64
    }

    pub(super) async fn review(&self, who: u128, claim: Uuid, state: &str) {
        self.workbench(
            who,
            WorkbenchActionWire::ReviewClaim {
                claim_id: claim,
                version: self.claim_version(claim),
                condition: None,
                state: state.into(),
                evidence: Vec::new(),
                result: "Checked again".into(),
                interprets: None,
            },
        )
        .await;
    }

    pub(super) fn wording_version(&self) -> u64 {
        self.events_on(decision_stream_id(self.topic))
            .iter()
            .filter(|recorded| {
                matches!(
                    recorded.event,
                    DomainEvent::DecisionProposed(_) | DomainEvent::DecisionRevised(_)
                )
            })
            .count() as u64
    }

    pub(super) async fn understand(&self, who: u128, action: UnderstandingActionWire) -> Uuid {
        handle_understanding(
            self.store.as_ref(),
            UnderstandingReads {
                reads: self.store.clone(),
                access: self.store.clone(),
                sessions: None,
            },
            &self.ids,
            self.clock.as_ref(),
            &human(who),
            UnderstandingCommandWire {
                command_id: self.command(),
                topic_id: self.topic,
                action,
            },
        )
        .await
        .expect("understanding record")
        .target_id
    }

    pub(super) async fn agreement(&self, who: u128, action: AgreementActionWire) {
        handle_agreement(
            self.store.as_ref(),
            self.store.clone(),
            self.store.clone(),
            &self.ids,
            self.clock.as_ref(),
            &human(who),
            AgreementCommandWire {
                command_id: self.command(),
                topic_id: self.topic,
                action,
            },
        )
        .await
        .expect("agreement command");
    }

    /// The owner and `mina` are related; `mina` proposes the decision wording
    /// v1; both check their understanding and agree; `mina` makes it
    /// official as version 1.
    pub(super) async fn decided_and_official(&self) {
        self.decided_and_official_with(Vec::new()).await;
    }

    /// [`Self::decided_and_official`] with the decision wording's `premises`.
    pub(super) async fn decided_and_official_with(&self, premises: Vec<Uuid>) {
        let question = self.proposed_decision(premises).await;
        self.agree_and_officialize(question).await;
    }

    /// The owner and `mina` are related; `mina` proposes the decision wording
    /// v1 with `premises`; the owner poses the key question.
    pub(super) async fn proposed_decision(&self, premises: Vec<Uuid>) -> Uuid {
        for member in [OWNER, B] {
            self.member(
                member,
                MembershipAction::Relate {
                    reason: format!("{} takes part", handle_of(member)),
                },
            )
            .await;
        }
        let question = self
            .understand(
                OWNER,
                UnderstandingActionWire::PoseKeyQuestion {
                    question: "What does the pilot change?".into(),
                },
            )
            .await;
        let action = AgreementActionWire::ProposeDecision {
            topic_version: self.topic_version().await,
            wording: WORDING.into(),
            conditions: "Only reversible steps".into(),
            uncertainty: "Staffing is unknown".into(),
            premises,
        };
        self.agreement(B, action).await;
        question
    }

    /// Both related members check their understanding and agree to wording
    /// v1; `mina` makes it official as version 1.
    pub(super) async fn agree_and_officialize(&self, question: Uuid) {
        for member in [OWNER, B] {
            self.understand(
                member,
                UnderstandingActionWire::RecordAlignment {
                    topic_version: self.topic_version().await,
                    answers: vec![KeyQuestionAnswerInputWire {
                        question_id: question,
                        answer: "Alignment answer".into(),
                        meaning_unclear: false,
                    }],
                    reason: "Alignment reason".into(),
                    personal: None,
                },
            )
            .await;
        }
        for member in [OWNER, B] {
            let action = AgreementActionWire::RecordDecisionStatement {
                topic_version: self.topic_version().await,
                wording_version: 1,
                position: "Agree".into(),
                reason: "Agreement reason".into(),
                audience: "RelatedMembers".into(),
            };
            self.agreement(member, action).await;
        }
        self.officialize(B).await.expect("official");
    }

    pub(super) async fn officialize(&self, who: u128) -> Result<u64, WorkbenchError> {
        officialize_decision(
            &self.ports(),
            &human(who),
            OfficializeDecisionRequest {
                topic_id: self.topic,
                command_id: self.command(),
                topic_version: self.topic_version().await,
                wording_version: self.wording_version(),
            },
        )
        .await
        .map(|receipt| receipt.official_version)
    }

    pub(super) async fn revise_decision(&self) {
        let action = AgreementActionWire::ReviseDecision {
            topic_version: self.topic_version().await,
            wording_version: self.wording_version(),
            wording: WORDING_2.into(),
            conditions: "Only reversible steps".into(),
            uncertainty: "Staffing is unknown".into(),
            reason: "Two teams signed up".into(),
            premises: Vec::new(),
        };
        self.agreement(B, action).await;
    }

    fn stored_bodies(&self) -> String {
        self.concept_stored()
    }
}

pub(super) fn recording_ports<'a>(
    f: &'a Fixture,
    recording: &'a Recording,
) -> TopicCommandPorts<'a> {
    TopicCommandPorts {
        commit: recording,
        reads: recording,
        ids: &f.ids,
        clock: f.clock.as_ref(),
    }
}

/// Concept 1 "Account" (meaning 1, zara) with meaning 3 (mina) and concept 2
/// "Order" (meaning 2, mina): meanings 1 and 2 are two independent meanings of
/// different concepts.
async fn two_meanings() -> Fixture {
    let f = Fixture::new().await;
    f.create(A, "Account", "A billing entity").await;
    f.create(B, "Order", "A purchase").await;
    f
}

fn relation_of(read: &ConceptsWire, relation: u64) -> &RelationWire {
    read.relations
        .iter()
        .find(|row| row.relation == relation)
        .expect("relation row")
}

// ── relations ──────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_member_records_a_conditional_directed_relation_and_nothing_else_appears() {
    let f = two_meanings().await;
    let fact = f.statement(OWNER).await;
    let candidates = f.read(A).await;
    let before_events = f.store.event_count();
    let topic_version = f.topic_version().await;
    let mut request = f.relation_request(end(1, 1, 1), end(2, 2, 1), RelationTypeWire::DependsOn);
    request.condition = format!("  {CONDITION}\nwith a second line  ");
    request.candidate_snapshot = candidates.candidate_snapshot;
    request.sources = vec![statement(fact, 1)];
    let receipt = record_relation(&f.ports(), &human(A), request)
        .await
        .unwrap();
    assert_eq!((receipt.relation, receipt.version), (1, 1));
    assert!(!receipt.cursor.is_empty());

    let read = f.read(OWNER).await;
    assert_eq!(read.relations.len(), 1, "no reverse relation, no extra row");
    let row = relation_of(&read, 1);
    assert_eq!(row.recorded_by, "zara");
    assert_eq!(row.current.version, 1);
    assert_eq!(
        (row.current.from, row.current.to),
        (end(1, 1, 1), end(2, 2, 1))
    );
    assert_eq!(row.current.relation_type, RelationTypeWire::DependsOn);
    assert_eq!(
        row.current.condition.as_deref(),
        Some(format!("{CONDITION}\nwith a second line").as_str())
    );
    assert_eq!(row.current.recorded_by, "zara");
    assert_eq!(row.current.reason, None);
    assert!(row.previous.is_empty() && row.retracted.is_none());
    assert_eq!(row.current.sources.len(), 1);
    assert_eq!(row.current.sources[0].handle, fact);
    // The condition is context, never a fact: it changed no meaning, no claim
    // and no agreement, and the topic stream did not move.
    assert!(read.links.is_empty());
    assert_eq!(read.concepts[0].meanings[0].current.version, 1);
    assert_eq!(f.topic_version().await, topic_version);
    assert_eq!(f.store.event_count(), before_events + 1);
    let events = f.concept_events();
    assert!(matches!(
        event_of(events.last().unwrap()),
        ConceptEvent::RelationRecorded(_)
    ));
    assert!(!has_uuid(&json(&read)));
    // Every member reads the same relation (the sources aside).
    assert_eq!(json(&read.relations), json(&f.read(B).await.relations));
    // The stored event has references only; the stored bodies have no
    // private title.
    let event = json(event_of(events.last().unwrap()));
    assert!(!event.contains("billing"));
}

#[tokio::test]
async fn another_member_corrects_then_retracts_and_every_version_and_reason_stays() {
    let f = two_meanings().await;
    f.relate(A, end(1, 1, 1), end(2, 2, 1), RelationTypeWire::DependsOn)
        .await;
    let mut request = f.correct_relation_request(
        1,
        1,
        end(1, 1, 1),
        end(2, 2, 1),
        RelationTypeWire::Disputes,
        "They actually disagree",
    );
    request.condition = CONDITION.into();
    let corrected = correct_relation(&f.ports(), &human(B), request)
        .await
        .unwrap();
    assert_eq!((corrected.relation, corrected.version), (1, 2));
    // A stale version is a Conflict and a retracted relation takes no change.
    assert_eq!(
        correct_relation(
            &f.ports(),
            &human(B),
            f.correct_relation_request(
                1,
                1,
                end(1, 1, 1),
                end(2, 2, 1),
                RelationTypeWire::RelatedTo,
                "Again"
            )
        )
        .await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(
        retract_relation(
            &f.ports(),
            &human(OWNER),
            f.retract_relation_request(1, 1, "Stale")
        )
        .await,
        Err(WorkbenchError::Conflict)
    );
    let retracted = retract_relation(
        &f.ports(),
        &human(A),
        f.retract_relation_request(1, 2, "Not a real relation"),
    )
    .await
    .unwrap();
    assert_eq!((retracted.relation, retracted.version), (1, 2));

    let read = f.read(OWNER).await;
    let row = relation_of(&read, 1);
    assert_eq!(row.recorded_by, "zara", "the first author is kept");
    assert_eq!(row.current.version, 2);
    assert_eq!(row.current.recorded_by, "mina");
    assert_eq!(row.current.relation_type, RelationTypeWire::Disputes);
    assert_eq!(
        row.current.reason.as_deref(),
        Some("They actually disagree")
    );
    assert_eq!(row.current.condition.as_deref(), Some(CONDITION));
    assert_eq!(row.previous.len(), 1);
    assert_eq!(row.previous[0].version, 1);
    assert_eq!(row.previous[0].recorded_by, "zara");
    assert_eq!(row.previous[0].relation_type, RelationTypeWire::DependsOn);
    assert_eq!(row.previous[0].condition, None);
    let closed = row.retracted.as_ref().expect("retraction");
    assert_eq!(
        (
            closed.version,
            closed.recorded_by.as_str(),
            closed.reason.as_str()
        ),
        (2, "zara", "Not a real relation")
    );
    // Nothing further can change it.
    for attempt in [
        correct_relation(
            &f.ports(),
            &human(B),
            f.correct_relation_request(
                1,
                2,
                end(1, 1, 1),
                end(2, 2, 1),
                RelationTypeWire::RelatedTo,
                "Again",
            ),
        )
        .await,
        retract_relation(
            &f.ports(),
            &human(B),
            f.retract_relation_request(1, 2, "Again"),
        )
        .await,
    ] {
        assert_eq!(attempt, Err(invalid(RETRACTED)));
    }
    // The retracted key is free again: a new relation with a new number and
    // the retracted one stays as history.
    let again = f
        .relate(B, end(1, 1, 1), end(2, 2, 1), RelationTypeWire::Disputes)
        .await;
    assert_eq!((again.relation, again.version), (2, 1));
    let read = f.read(OWNER).await;
    assert_eq!(read.relations.len(), 2);
    assert!(relation_of(&read, 1).retracted.is_some());
    assert!(relation_of(&read, 2).retracted.is_none());
}

#[tokio::test]
async fn self_relations_and_active_duplicates_are_refused_but_reverse_cycles_and_other_types_are_not(
) {
    let f = two_meanings().await;
    f.add(A, 1, "A login identity").await;
    f.relate(A, end(1, 1, 1), end(2, 2, 1), RelationTypeWire::DependsOn)
        .await;
    let events = f.store.event_count();
    // The same meaning, whatever the versions, is never related to itself.
    for (from, to) in [(end(1, 1, 1), end(1, 1, 1)), (end(1, 1, 1), end(1, 1, 9))] {
        assert_eq!(
            record_relation(
                &f.ports(),
                &human(A),
                f.relation_request(from, to, RelationTypeWire::RelatedTo)
            )
            .await,
            Err(invalid(SELF_RELATION))
        );
    }
    // The same active key is a duplicate whatever the condition or sources.
    let mut duplicate = f.relation_request(end(1, 1, 1), end(2, 2, 1), RelationTypeWire::DependsOn);
    duplicate.condition = "A different condition".into();
    assert_eq!(
        record_relation(&f.ports(), &human(B), duplicate).await,
        Err(invalid(DUPLICATE_RELATION))
    );
    assert_eq!(f.store.event_count(), events, "nothing was written");
    // A correction may not move a relation onto another active relation's
    // key.
    f.relate(B, end(1, 1, 1), end(2, 2, 1), RelationTypeWire::Disputes)
        .await;
    assert_eq!(
        correct_relation(
            &f.ports(),
            &human(A),
            f.correct_relation_request(
                2,
                1,
                end(1, 1, 1),
                end(2, 2, 1),
                RelationTypeWire::DependsOn,
                "Moves onto relation 1"
            )
        )
        .await,
        Err(invalid(DUPLICATE_RELATION))
    );
    // The reverse direction, another type and another meaning pair are
    // different relations: A -> B and B -> A is a cycle, shown as two direct
    // rows and never followed.
    f.relate(B, end(2, 2, 1), end(1, 1, 1), RelationTypeWire::DependsOn)
        .await;
    f.relate(B, end(1, 3, 1), end(2, 2, 1), RelationTypeWire::DependsOn)
        .await;
    let read = f.read(A).await;
    assert_eq!(read.relations.len(), 4);
    assert_eq!(read.relations[2].current.from.meaning, 2);
    assert_eq!(read.relations[2].current.to.meaning, 1);
}

#[tokio::test]
async fn relation_ends_must_be_current_existing_meanings_and_a_stale_end_is_never_rebased() {
    let f = two_meanings().await;
    f.relate(A, end(1, 1, 1), end(2, 2, 1), RelationTypeWire::DependsOn)
        .await;
    let events = f.store.event_count();
    let attempt = |from, to| {
        let request = f.relation_request(from, to, RelationTypeWire::RelatedTo);
        let ports = f.ports();
        async move { record_relation(&ports, &human(B), request).await }
    };
    // A concept or meaning that does not exist, and a meaning under another
    // concept, answer with the one fixed sentence.
    for (from, to) in [
        (end(9, 1, 1), end(2, 2, 1)),
        (end(1, 9, 1), end(2, 2, 1)),
        (end(1, 1, 1), end(2, 1, 1)),
        (end(0, 0, 0), end(2, 2, 1)),
    ] {
        let outcome = attempt(from, to).await;
        assert!(
            matches!(outcome, Err(WorkbenchError::Invalid(_))),
            "{from:?} {to:?}: {outcome:?}"
        );
    }
    assert_eq!(
        attempt(end(9, 1, 1), end(2, 2, 1)).await,
        Err(invalid(NO_TARGET))
    );
    // A version that is not the meaning's current one is a Conflict.
    f.correct(B, (1, 1, 1), "A paying organisation", "Billing")
        .await;
    let events = events + 1;
    assert_eq!(
        attempt(end(1, 1, 1), end(2, 2, 1)).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(
        attempt(end(1, 1, 3), end(2, 2, 1)).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.store.event_count(), events);
    // The relation recorded before the correction keeps the version it
    // recorded; correcting its condition with the old end conflicts, with the
    // chosen current one it records.
    let read = f.read(OWNER).await;
    assert_eq!(relation_of(&read, 1).current.from.version, 1);
    assert_eq!(
        correct_relation(
            &f.ports(),
            &human(B),
            f.correct_relation_request(
                1,
                1,
                end(1, 1, 1),
                end(2, 2, 1),
                RelationTypeWire::DependsOn,
                "Condition only"
            )
        )
        .await,
        Err(WorkbenchError::Conflict)
    );
    let rebased = correct_relation(
        &f.ports(),
        &human(B),
        f.correct_relation_request(
            1,
            1,
            end(1, 1, 2),
            end(2, 2, 1),
            RelationTypeWire::DependsOn,
            "Chosen again explicitly",
        ),
    )
    .await
    .unwrap();
    assert_eq!(rebased.version, 2);
    let read = f.read(OWNER).await;
    assert_eq!(relation_of(&read, 1).current.from.version, 2);
    assert_eq!(relation_of(&read, 1).previous[0].from.version, 1);
}

#[tokio::test]
async fn relation_text_is_validated_before_any_port_call_and_the_boundaries_are_accepted() {
    let f = two_meanings().await;
    f.relate(A, end(1, 1, 1), end(2, 2, 1), RelationTypeWire::DependsOn)
        .await;
    let recording = Recording::new(&f);
    let ports = recording_ports(&f, &recording);
    let bad_condition = |text: String| {
        let mut request =
            f.relation_request(end(2, 2, 1), end(1, 1, 1), RelationTypeWire::RelatedTo);
        request.condition = text;
        request
    };
    for text in [
        "x".repeat(CONCEPT_CONDITION_MAX_CHARS + 1),
        "\u{7}lead".into(),
        "trail\u{7}".into(),
        "mid\u{0}dle".into(),
        "\u{7}".into(),
    ] {
        let outcome = record_relation(&ports, &human(B), bad_condition(text.clone())).await;
        assert!(
            matches!(outcome, Err(WorkbenchError::Invalid(_))),
            "{text:?}: {outcome:?}"
        );
    }
    let reason = |text: String| {
        f.correct_relation_request(
            1,
            1,
            end(1, 1, 1),
            end(2, 2, 1),
            RelationTypeWire::Disputes,
            &text,
        )
    };
    for text in [
        String::new(),
        "   \n ".into(),
        "r".repeat(CONCEPT_REASON_MAX_CHARS + 1),
        "\u{7}lead".into(),
        "trail\u{7}".into(),
    ] {
        let outcome = correct_relation(&ports, &human(B), reason(text.clone())).await;
        assert!(
            matches!(outcome, Err(WorkbenchError::Invalid(_))),
            "{text:?}: {outcome:?}"
        );
        let outcome =
            retract_relation(&ports, &human(B), f.retract_relation_request(1, 1, &text)).await;
        assert!(
            matches!(outcome, Err(WorkbenchError::Invalid(_))),
            "retract {text:?}: {outcome:?}"
        );
    }
    // Too many or duplicate sources, a non-person: all before any port call.
    let mut many = f.relation_request(end(2, 2, 1), end(1, 1, 1), RelationTypeWire::RelatedTo);
    many.sources = (1..=11).map(|handle| material(handle, 1)).collect();
    assert_eq!(
        record_relation(&ports, &human(B), many).await,
        Err(invalid("Choose at most 10 sources."))
    );
    let mut twice = f.relation_request(end(2, 2, 1), end(1, 1, 1), RelationTypeWire::RelatedTo);
    twice.sources = vec![statement(1, 1), statement(1, 1)];
    assert_eq!(
        record_relation(&ports, &human(B), twice).await,
        Err(invalid("Choose each source only once."))
    );
    assert_eq!(
        record_relation(
            &ports,
            &principal(B, ActorKind::Agent),
            f.relation_request(end(2, 2, 1), end(1, 1, 1), RelationTypeWire::RelatedTo)
        )
        .await,
        Err(invalid(RELATION_NOT_PERSON))
    );
    assert_eq!(recording.calls(), 0, "no port was called");

    // The boundaries are accepted: a 4000-character condition and a
    // 1000-character reason (multi-line text keeps its interior lines).
    let mut longest = f.relation_request(end(2, 2, 1), end(1, 1, 1), RelationTypeWire::RelatedTo);
    longest.condition = "c".repeat(CONCEPT_CONDITION_MAX_CHARS);
    record_relation(&f.ports(), &human(B), longest)
        .await
        .unwrap();
    retract_relation(
        &f.ports(),
        &human(B),
        f.retract_relation_request(1, 1, &"r".repeat(CONCEPT_REASON_MAX_CHARS)),
    )
    .await
    .unwrap();
    let read = f.read(A).await;
    assert_eq!(
        relation_of(&read, 2)
            .current
            .condition
            .as_deref()
            .map(str::len),
        Some(CONCEPT_CONDITION_MAX_CHARS)
    );
    // Empty or whitespace-only conditions are no condition at all.
    let mut blank = f.relation_request(end(1, 3, 1), end(2, 2, 1), RelationTypeWire::RelatedTo);
    blank.condition = " \n ".into();
    f.add(A, 1, "Third").await;
    let mut blank = f.relation_request(end(1, 3, 1), end(2, 2, 1), RelationTypeWire::RelatedTo);
    blank.condition = " \n ".into();
    record_relation(&f.ports(), &human(B), blank).await.unwrap();
    assert_eq!(relation_of(&f.read(A).await, 3).current.condition, None);
}

#[tokio::test]
async fn a_non_member_and_a_removed_member_are_not_found_and_a_retry_never_writes_twice() {
    let f = two_meanings().await;
    let request = f.relation_request(end(1, 1, 1), end(2, 2, 1), RelationTypeWire::DependsOn);
    let receipt = record_relation(&f.ports(), &human(A), request.clone())
        .await
        .unwrap();
    let events = f.store.event_count();
    // Whatever changed since, the identical retry is the original receipt.
    f.correct(B, (1, 1, 1), "A paying organisation", "Billing")
        .await;
    let events = events + 1;
    assert_eq!(
        record_relation(&f.ports(), &human(A), request.clone())
            .await
            .unwrap(),
        receipt
    );
    assert_eq!(f.store.event_count(), events);
    // The same key with another input is a Conflict, never a second record.
    for changed in [
        {
            let mut other = request.clone();
            other.condition = "New".into();
            other
        },
        {
            let mut other = request.clone();
            other.relation_type = RelationTypeWire::Disputes;
            other
        },
        {
            let mut other = request.clone();
            other.from = end(1, 3, 1);
            other
        },
        {
            let mut other = request.clone();
            other.to.version = 2;
            other
        },
    ] {
        assert_eq!(
            record_relation(&f.ports(), &human(A), changed).await,
            Err(WorkbenchError::Conflict)
        );
    }
    // Correct and retract replay the same way, whatever has changed since.
    let correct = f.correct_relation_request(
        1,
        1,
        end(1, 1, 2),
        end(2, 2, 1),
        RelationTypeWire::DependsOn,
        "Rebased",
    );
    let corrected = correct_relation(&f.ports(), &human(B), correct.clone())
        .await
        .unwrap();
    let retract = f.retract_relation_request(1, 2, "Closed");
    let closed = retract_relation(&f.ports(), &human(B), retract.clone())
        .await
        .unwrap();
    let events = f.store.event_count();
    assert_eq!(
        correct_relation(&f.ports(), &human(B), correct.clone())
            .await
            .unwrap(),
        corrected
    );
    assert_eq!(
        retract_relation(&f.ports(), &human(B), retract.clone())
            .await
            .unwrap(),
        closed
    );
    let mut changed = retract.clone();
    changed.reason = "Another".into();
    assert_eq!(
        retract_relation(&f.ports(), &human(B), changed).await,
        Err(WorkbenchError::Conflict)
    );
    let mut changed = correct.clone();
    changed.reason = "Another".into();
    assert_eq!(
        correct_relation(&f.ports(), &human(B), changed).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.store.event_count(), events);
    // A non-member and a missing topic are the same `not found`.
    assert_eq!(
        record_relation(&f.ports(), &human(OUTSIDER), request.clone()).await,
        Err(WorkbenchError::NotFound)
    );
    let mut elsewhere = request.clone();
    elsewhere.topic_id = id(0xDEAD);
    assert_eq!(
        record_relation(&f.ports(), &human(A), elsewhere).await,
        Err(WorkbenchError::NotFound)
    );
    // A removed member's retry is `not found`, whatever succeeded before.
    f.member(A, MembershipAction::Remove).await;
    let events = f.store.event_count();
    assert_eq!(
        record_relation(&f.ports(), &human(A), request.clone()).await,
        Err(WorkbenchError::NotFound)
    );
    let mut by_b = request.clone();
    by_b.from = end(1, 1, 2);
    assert_eq!(
        record_relation(&f.ports(), &human(B), by_b)
            .await
            .map(|receipt| receipt.relation),
        Ok(2),
        "another member's identity of the same command is another command"
    );
    assert_eq!(f.store.event_count(), events + 1);
    assert_eq!(f.read(B).await.relations[0].recorded_by, "a former member");
}

#[tokio::test]
async fn relation_commands_declare_only_the_streams_they_need() {
    let f = two_meanings().await;
    f.register(OWNER, "Pilot log", "Topic members").await;
    let fact = f.statement(OWNER).await;
    let concept_stream = concept_stream_id(f.topic);
    let streams = |batch: &CommitBatch| {
        let mut streams: Vec<_> = batch
            .expected_versions
            .iter()
            .map(|expected| expected.stream_id)
            .collect();
        streams.sort();
        streams
    };

    // No source: the topic and concept streams, no topic-wide guard, one
    // event and one body for the condition.
    let recording = Recording::new(&f);
    let mut request = f.relation_request(end(1, 1, 1), end(2, 2, 1), RelationTypeWire::DependsOn);
    request.condition = CONDITION.into();
    record_relation(&recording_ports(&f, &recording), &human(A), request)
        .await
        .unwrap();
    assert_eq!(recording.snapshots(), 1);
    let batch = recording.batch();
    assert_eq!(batch.events.len(), 1);
    assert_eq!(batch.content_writes.len(), 1, "the condition");
    assert!(batch.topic_guard.is_none());
    let mut expected = vec![f.topic, concept_stream];
    expected.sort();
    assert_eq!(streams(&batch), expected);
    assert_eq!(
        batch.events[0].header.stream_id, concept_stream,
        "the event is on the concept stream"
    );
    let DomainEvent::Concept(ConceptEvent::RelationRecorded(event)) = &batch.events[0].event else {
        panic!("a relation event");
    };
    assert_eq!(event.author, id(A));
    assert_eq!(
        f.store
            .content(event.condition.as_ref().unwrap())
            .as_deref(),
        Some(CONDITION)
    );
    assert_eq!(
        (event.relation, event.version, event.topic_version),
        (1, 1, batch_topic_version(&batch, f.topic))
    );

    // No condition: no body at all.
    let recording = Recording::new(&f);
    f.add(B, 2, "Another order meaning").await;
    let request = f.relation_request(end(2, 2, 1), end(1, 1, 1), RelationTypeWire::Disputes);
    record_relation(&recording_ports(&f, &recording), &human(B), request)
        .await
        .unwrap();
    assert!(recording.batch().content_writes.is_empty());

    // With a source: the cited stream (the client relay) and the topic-wide
    // guard too.
    let candidates = f.read(A).await;
    let recording = Recording::new(&f);
    let mut request = f.relation_request(end(1, 1, 1), end(2, 3, 1), RelationTypeWire::RelatedTo);
    request.candidate_snapshot = candidates.candidate_snapshot;
    request.sources = vec![statement(fact, 1), material(1, 1)];
    record_relation(&recording_ports(&f, &recording), &human(A), request)
        .await
        .unwrap();
    let batch = recording.batch();
    assert!(batch.topic_guard.is_some());
    let declared = streams(&batch);
    assert!(declared.contains(&client_relay_stream_id(f.topic)));
    assert!(declared.contains(&f.topic) && declared.contains(&concept_stream));
    assert_eq!(declared.len(), 4, "topic, concept, relay and the material");

    // A correction without sources is like a record without sources; a
    // retraction declares the topic and concept streams only.
    let recording = Recording::new(&f);
    correct_relation(
        &recording_ports(&f, &recording),
        &human(B),
        f.correct_relation_request(
            1,
            1,
            end(1, 1, 1),
            end(2, 2, 1),
            RelationTypeWire::DependsOn,
            "Condition removed",
        ),
    )
    .await
    .unwrap();
    let batch = recording.batch();
    assert!(batch.topic_guard.is_none());
    assert_eq!(batch.content_writes.len(), 1, "the reason");
    let recording = Recording::new(&f);
    retract_relation(
        &recording_ports(&f, &recording),
        &human(B),
        f.retract_relation_request(2, 1, "Closed"),
    )
    .await
    .unwrap();
    let batch = recording.batch();
    assert!(batch.topic_guard.is_none());
    assert_eq!(batch.content_writes.len(), 1);
    let mut expected = vec![f.topic, concept_stream];
    expected.sort();
    assert_eq!(streams(&batch), expected);
    assert_eq!(batch.events.len(), 1);
}

fn batch_topic_version(batch: &CommitBatch, topic: Uuid) -> u64 {
    batch
        .expected_versions
        .iter()
        .find(|expected| expected.stream_id == topic)
        .expect("the topic stream is declared")
        .version
}

#[tokio::test]
async fn relation_sources_follow_the_meaning_source_rules_and_a_private_one_never_shows_to_others()
{
    let f = two_meanings().await;
    f.register(OWNER, "Pilot log", "Topic members").await;
    f.register(A, "A private notes", "Only me").await;
    let read = f.read(A).await;
    let private = handle_titled(&read, "A private notes");
    let mut request = f.relation_request(end(1, 1, 1), end(2, 2, 1), RelationTypeWire::DependsOn);
    request.candidate_snapshot = read.candidate_snapshot;
    request.sources = vec![material(private, 1)];
    let ok = record_relation(&f.ports(), &human(A), request.clone())
        .await
        .unwrap();
    assert_eq!(ok.relation, 1);
    // The owner sees the source, nobody else sees a trace of it.
    let owner_read = f.read(A).await;
    assert_eq!(
        relation_of(&owner_read, 1).current.sources[0]
            .title
            .as_deref(),
        Some("A private notes")
    );
    for viewer in [OWNER, B] {
        let read = f.read(viewer).await;
        assert!(relation_of(&read, 1).current.sources.is_empty());
        let wire = json(&read);
        assert!(!wire.contains("A private notes"), "viewer {viewer}");
        assert!(!wire.contains("Body of A private notes"), "viewer {viewer}");
        assert!(!candidate_titles(&read).contains(&"A private notes"));
    }
    // The shared relation row is identical for everyone but the sources.
    let mut a = relation_of(&owner_read, 1).clone();
    let b = relation_of(&f.read(B).await, 1).clone();
    a.current.sources.clear();
    assert_eq!(json(&a), json(&b));
    assert!(!f.stored_bodies().contains("A private notes"));
    assert!(!f.stored_bodies().contains("Body of A private notes"));
    // Another member cannot reach it by guessing the number.
    let b_read = f.read(B).await;
    let mut guess = f.relation_request(end(2, 2, 1), end(1, 1, 1), RelationTypeWire::DependsOn);
    guess.candidate_snapshot = b_read.candidate_snapshot;
    guess.sources = vec![material(private, 1)];
    assert_eq!(
        record_relation(&f.ports(), &human(B), guess).await,
        Err(invalid(SOURCE_UNAVAILABLE))
    );
    // A changed candidate set is a Conflict, not a silent re-resolution.
    f.register(OWNER, "Late notes", "Topic members").await;
    let mut stale = f.relation_request(end(2, 2, 1), end(1, 1, 1), RelationTypeWire::RelatedTo);
    stale.candidate_snapshot = b_read.candidate_snapshot;
    stale.sources = vec![material(1, 1)];
    assert_eq!(
        record_relation(&f.ports(), &human(B), stale).await,
        Err(WorkbenchError::Conflict)
    );
    // A replay of the original command is served before the sources are
    // resolved: the set changed and the retry is still the receipt.
    assert_eq!(
        record_relation(&f.ports(), &human(A), request)
            .await
            .unwrap(),
        ok
    );
    // Withdrawing the private source hides it from its owner too.
    let material_id = f
        .store
        .events()
        .into_iter()
        .find_map(|recorded| match recorded.event {
            DomainEvent::MaterialRegistered(event)
                if f.store.content(&event.title).as_deref() == Some("A private notes") =>
            {
                Some(event.material_id)
            }
            _ => None,
        })
        .unwrap();
    f.withdraw(A, material_id).await;
    assert!(relation_of(&f.read(A).await, 1).current.sources.is_empty());
}

#[tokio::test]
async fn a_relation_with_sources_conflicts_with_anything_recorded_after_the_judgement() {
    for other in 0..3 {
        let f = Arc::new(two_meanings().await);
        let shared = f.register(OWNER, "Pilot log", "Topic members").await;
        let candidates = f.read(A).await;
        let events = f.store.event_count();
        let mut request =
            f.relation_request(end(1, 1, 1), end(2, 2, 1), RelationTypeWire::DependsOn);
        request.candidate_snapshot = candidates.candidate_snapshot;
        request.sources = vec![material(1, 1)];
        let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
        let writer = f.clone();
        let pending = tokio::spawn({
            let request = request.clone();
            async move { record_relation(&writer.ports(), &human(A), request).await }
        });
        hold.wait_held().await;
        match other {
            0 => f.revise(OWNER, shared, 1).await,
            1 => {
                f.register(OWNER, "Late notes", "Topic members").await;
            }
            _ => {
                f.statement(OWNER).await;
            }
        }
        hold.release();
        assert_eq!(
            pending.await.unwrap().map(|_| ()),
            Err(WorkbenchError::Conflict),
            "other {other}"
        );
        assert!(f.store.event_count() > events);
        assert!(
            f.concept_events()
                .iter()
                .all(|recorded| !matches!(event_of(recorded), ConceptEvent::RelationRecorded(_))),
            "nothing was recorded"
        );
    }
}

#[tokio::test]
async fn relations_without_sources_ignore_unrelated_activity_but_not_the_concept_stream() {
    let f = Arc::new(two_meanings().await);
    f.relate(A, end(1, 1, 1), end(2, 2, 1), RelationTypeWire::DependsOn)
        .await;
    // A retraction and a record without sources have no topic-wide guard:
    // unrelated material, statement and claim writes do not conflict.
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let request = f.retract_relation_request(1, 1, "Closed");
    let pending =
        tokio::spawn(async move { retract_relation(&writer.ports(), &human(B), request).await });
    hold.wait_held().await;
    f.register(OWNER, "Late notes", "Topic members").await;
    f.statement(OWNER).await;
    f.claim(OWNER, "A late claim", "Uncertainty", None).await;
    hold.release();
    assert_eq!(
        pending.await.unwrap().map(|receipt| receipt.relation),
        Ok(1)
    );

    // A concurrent write to the concept stream does conflict.
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let request = f.relation_request(end(2, 2, 1), end(1, 1, 1), RelationTypeWire::DependsOn);
    let pending =
        tokio::spawn(async move { record_relation(&writer.ports(), &human(B), request).await });
    hold.wait_held().await;
    f.create(OWNER, "Other", "Something").await;
    hold.release();
    assert_eq!(
        pending.await.unwrap().map(|_| ()),
        Err(WorkbenchError::Conflict)
    );

    // So does removing the author.
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let request = f.relation_request(end(2, 2, 1), end(1, 1, 1), RelationTypeWire::RelatedTo);
    let pending =
        tokio::spawn(async move { record_relation(&writer.ports(), &human(B), request).await });
    hold.wait_held().await;
    f.member(B, MembershipAction::Remove).await;
    hold.release();
    assert_eq!(
        pending.await.unwrap().map(|_| ()),
        Err(WorkbenchError::Conflict)
    );

    // Two corrections of one version record exactly one.
    let f = two_meanings().await;
    f.relate(A, end(1, 1, 1), end(2, 2, 1), RelationTypeWire::DependsOn)
        .await;
    let first = f.correct_relation_request(
        1,
        1,
        end(1, 1, 1),
        end(2, 2, 1),
        RelationTypeWire::Disputes,
        "One",
    );
    let second = f.correct_relation_request(
        1,
        1,
        end(1, 1, 1),
        end(2, 2, 1),
        RelationTypeWire::RelatedTo,
        "Two",
    );
    correct_relation(&f.ports(), &human(A), first)
        .await
        .unwrap();
    assert_eq!(
        correct_relation(&f.ports(), &human(B), second).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.read(A).await.relations[0].previous.len(), 1);
}

// ── links ──────────────────────────────────────────────────────────────────

/// Meanings 1 (zara, concept 1) and 2 (mina, concept 2), a conditional claim,
/// an uncertain claim, a client statement, the decision wording v1 and its
/// official record v1.
async fn linkable() -> (Fixture, Uuid, Uuid, u64) {
    let f = two_meanings().await;
    let claim_a = f
        .claim(
            OWNER,
            "Accounts are billing entities",
            "Conditional assumption",
            Some("Only for paying customers"),
        )
        .await;
    let claim_b = f
        .claim(B, "Orders are never deleted", "Uncertainty", None)
        .await;
    let fact = f.statement(OWNER).await;
    f.decided_and_official().await;
    (f, claim_a, claim_b, fact)
}

fn link_of(read: &ConceptsWire, link: u64) -> &MeaningLinkWire {
    read.links
        .iter()
        .find(|row| row.link == link)
        .expect("link row")
}

fn candidate_of<'a>(
    read: &'a ConceptsWire,
    kind: LinkTargetKindWire,
    text: Option<&str>,
) -> &'a LinkTargetCandidateWire {
    read.target_candidates
        .iter()
        .find(|candidate| {
            candidate.kind == kind && (text.is_none() || candidate.text.as_deref() == text)
        })
        .expect("a candidate")
}

const CLAIM_A: &str = "Accounts are billing entities";
const CLAIM_B: &str = "Orders are never deleted";
const CLAIM_A_CONDITION: &str = "Only for paying customers";

#[tokio::test]
async fn a_meaning_links_to_all_four_target_kinds_at_the_chosen_versions_with_their_states_kept() {
    let (f, claim_a, _claim_b, fact) = linkable().await;
    let read = f.read(A).await;
    // Two claims, the decision, the official record and the one statement; the
    // claim states and conditions are shown as they are.
    assert_eq!(read.target_candidates.len(), 5);
    let conditional = candidate_of(&read, LinkTargetKindWire::Claim, Some(CLAIM_A));
    assert_eq!(
        conditional.epistemic_state.as_deref(),
        Some("Conditional assumption")
    );
    assert_eq!(conditional.condition.as_deref(), Some(CLAIM_A_CONDITION));
    let uncertain = candidate_of(&read, LinkTargetKindWire::Claim, Some(CLAIM_B));
    assert_eq!(uncertain.epistemic_state.as_deref(), Some("Uncertainty"));
    let decision = candidate_of(&read, LinkTargetKindWire::Decision, None);
    assert_eq!(
        (decision.handle, decision.version, decision.text.as_deref()),
        (0, 1, Some(WORDING))
    );
    assert_eq!(decision.condition.as_deref(), Some("Only reversible steps"));
    assert_eq!(decision.uncertainty.as_deref(), Some("Staffing is unknown"));
    let official = candidate_of(&read, LinkTargetKindWire::Official, None);
    assert_eq!((official.handle, official.version), (0, 1));
    assert_eq!(official.standing.as_deref(), Some("Current"));
    let statement_candidate = candidate_of(&read, LinkTargetKindWire::Statement, None);
    assert_eq!(statement_candidate.handle, fact);
    // Claims are numbered from 1 in the viewer's snapshot, never by id.
    let mut claim_handles: Vec<_> = read
        .target_candidates
        .iter()
        .filter(|candidate| candidate.kind == LinkTargetKindWire::Claim)
        .map(|candidate| candidate.handle)
        .collect();
    claim_handles.sort();
    assert_eq!(claim_handles, vec![1, 2]);

    let streams = [
        claim_a,
        decision_stream_id(f.topic),
        official_stream_id(f.topic),
        client_relay_stream_id(f.topic),
    ];
    let before: Vec<_> = streams.iter().map(|s| f.events_on(*s).len()).collect();
    let mut request = f.link_request(
        &read,
        end(1, 1, 1),
        choice(
            LinkTargetKindWire::Claim,
            conditional.handle,
            conditional.version,
        ),
    );
    request.condition = "While the account is active".into();
    let receipt = record_link(&f.ports(), &human(A), request).await.unwrap();
    assert_eq!(receipt.version, 1);
    for (kind, text) in [
        (LinkTargetKindWire::Decision, None),
        (LinkTargetKindWire::Official, None),
        (LinkTargetKindWire::Statement, None),
    ] {
        f.link(B, end(2, 2, 1), kind, text).await;
    }
    // A link grants nothing: no event on any claim, decision, official or
    // relay stream, no claim state change, no relation.
    let after: Vec<_> = streams.iter().map(|s| f.events_on(*s).len()).collect();
    assert_eq!(before, after);
    assert_eq!(f.claim_version(claim_a), 1);

    let read = f.read(OWNER).await;
    assert!(read.relations.is_empty());
    assert_eq!(read.links.len(), 4);
    assert_eq!(
        read.links.iter().map(|row| row.link).collect::<Vec<_>>(),
        vec![1, 2, 3, 4]
    );
    let claim_link = link_of(&read, 1);
    assert_eq!(claim_link.recorded_by, "zara");
    assert_eq!(claim_link.current.meaning, end(1, 1, 1));
    assert_eq!(
        claim_link.current.condition.as_deref(),
        Some("While the account is active")
    );
    let target = &claim_link.current.target;
    assert_eq!(target.kind, LinkTargetKindWire::Claim);
    assert_eq!((target.recorded_version, target.current_version), (1, 1));
    assert!(!target.changed);
    assert_eq!(target.text.as_deref(), Some(CLAIM_A));
    assert_eq!(
        target.epistemic_state.as_deref(),
        Some("Conditional assumption")
    );
    assert_eq!(target.condition.as_deref(), Some(CLAIM_A_CONDITION));
    let wording = &link_of(&read, 2).current.target;
    assert_eq!(wording.text.as_deref(), Some(WORDING));
    assert_eq!(wording.uncertainty.as_deref(), Some("Staffing is unknown"));
    assert_eq!(wording.condition.as_deref(), Some("Only reversible steps"));
    let official = &link_of(&read, 3).current.target;
    assert_eq!(official.kind, LinkTargetKindWire::Official);
    assert_eq!(official.recorded_version, 1);
    assert_eq!(official.standing.as_deref(), Some("Current"));
    let statement_row = &link_of(&read, 4).current.target;
    assert_eq!(statement_row.handle, fact);
    assert_eq!(
        statement_row.text.as_deref(),
        Some("Accounts are billing entities")
    );

    // The target moves on: the recorded version, its state and its text stay,
    // the current version and `changed` say so.
    f.review(OWNER, claim_a, "If premise").await;
    f.revise_decision().await;
    f.correct_statement(OWNER, fact, 1).await;
    let read = f.read(OWNER).await;
    let target = &link_of(&read, 1).current.target;
    assert_eq!((target.recorded_version, target.current_version), (1, 2));
    assert!(target.changed);
    assert_eq!(
        target.epistemic_state.as_deref(),
        Some("Conditional assumption")
    );
    assert_eq!(target.condition.as_deref(), Some(CLAIM_A_CONDITION));
    let wording = &link_of(&read, 2).current.target;
    assert_eq!((wording.recorded_version, wording.current_version), (1, 2));
    assert!(wording.changed);
    assert_eq!(
        wording.text.as_deref(),
        Some(WORDING),
        "the recorded wording is read back from the decision's history"
    );
    let statement_row = &link_of(&read, 4).current.target;
    assert_eq!(
        (
            statement_row.recorded_version,
            statement_row.current_version
        ),
        (1, 2)
    );
    assert!(statement_row.changed);
    assert_eq!(
        statement_row.text.as_deref(),
        Some("Accounts are billing entities"),
        "the linked wording version's own quote is read from the statement's history"
    );
    let read_now = f.read(OWNER).await;
    assert_eq!(
        candidate_of(&read_now, LinkTargetKindWire::Statement, None)
            .text
            .as_deref(),
        Some("Accounts are billing entities, take 2")
    );
    // The official record kept its version; the revised wording is not it.
    let official = &link_of(&read, 3).current.target;
    assert_eq!(
        (official.recorded_version, official.current_version),
        (1, 1)
    );
    assert!(!official.changed);
    assert_eq!(official.text.as_deref(), Some(WORDING));
    // No ids leave in the read; claims are numbers.
    assert!(!has_uuid(&json(&read)));
    assert!(!json(&read).contains(&claim_a.to_string()));
}

#[tokio::test]
async fn link_choices_are_validated_and_duplicates_stale_ends_and_stale_targets_are_refused() {
    let (f, claim_a, _claim_b, _fact) = linkable().await;
    let read = f.read(A).await;
    let conditional = candidate_of(&read, LinkTargetKindWire::Claim, Some(CLAIM_A)).clone();
    let claim = choice(
        LinkTargetKindWire::Claim,
        conditional.handle,
        conditional.version,
    );
    let events = f.store.event_count();

    // The shape of a choice is judged before any port call.
    let recording = Recording::new(&f);
    let ports = recording_ports(&f, &recording);
    for bad in [
        choice(LinkTargetKindWire::Claim, 0, 1),
        choice(LinkTargetKindWire::Claim, 1, 0),
        choice(LinkTargetKindWire::Statement, 0, 1),
        choice(LinkTargetKindWire::Decision, 1, 1),
        choice(LinkTargetKindWire::Decision, 0, 0),
        choice(LinkTargetKindWire::Official, 2, 1),
    ] {
        assert_eq!(
            record_link(&ports, &human(A), f.link_request(&read, end(1, 1, 1), bad)).await,
            Err(invalid(TARGET_UNAVAILABLE)),
            "{bad:?}"
        );
    }
    assert_eq!(recording.calls(), 0);
    // A target that is not a current candidate at the chosen version is the
    // one fixed sentence, however it is wrong.
    for bad in [
        choice(LinkTargetKindWire::Claim, 3, 1),
        choice(LinkTargetKindWire::Claim, 50, 1),
        choice(LinkTargetKindWire::Claim, conditional.handle, 9),
        choice(LinkTargetKindWire::Decision, 0, 2),
        choice(LinkTargetKindWire::Official, 0, 2),
        choice(LinkTargetKindWire::Statement, 9, 1),
        choice(LinkTargetKindWire::Statement, 1, 7),
    ] {
        assert_eq!(
            record_link(
                &f.ports(),
                &human(A),
                f.link_request(&read, end(1, 1, 1), bad)
            )
            .await,
            Err(invalid(TARGET_UNAVAILABLE)),
            "{bad:?}"
        );
    }
    // An end that is not the meaning's current version conflicts; a meaning
    // that does not exist is the fixed missing-target sentence.
    assert_eq!(
        record_link(
            &f.ports(),
            &human(A),
            f.link_request(&read, end(1, 1, 5), claim)
        )
        .await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(
        record_link(
            &f.ports(),
            &human(A),
            f.link_request(&read, end(1, 9, 1), claim)
        )
        .await,
        Err(invalid(NO_TARGET))
    );
    assert_eq!(f.store.event_count(), events, "nothing was written");

    // A changed candidate set is a Conflict, not a silent re-resolution; the
    // fresh set records.
    f.review(OWNER, claim_a, "If premise").await;
    assert_eq!(
        record_link(
            &f.ports(),
            &human(A),
            f.link_request(&read, end(1, 1, 1), claim)
        )
        .await,
        Err(WorkbenchError::Conflict)
    );
    let fresh = f.read(A).await;
    let moved = candidate_of(&fresh, LinkTargetKindWire::Claim, Some(CLAIM_A)).clone();
    assert_eq!(moved.version, 2);
    assert_ne!(fresh.target_snapshot, read.target_snapshot);
    let chosen = choice(LinkTargetKindWire::Claim, moved.handle, moved.version);
    record_link(
        &f.ports(),
        &human(A),
        f.link_request(&fresh, end(1, 1, 1), chosen),
    )
    .await
    .unwrap();
    // The same meaning and target is a duplicate whatever version, condition
    // or source; another meaning or another claim is not.
    let fresh = f.read(A).await;
    f.review(OWNER, claim_a, "Uncertainty").await;
    let later = f.read(A).await;
    let newest = candidate_of(&later, LinkTargetKindWire::Claim, Some(CLAIM_A)).clone();
    let mut duplicate = f.link_request(
        &later,
        end(1, 1, 1),
        choice(LinkTargetKindWire::Claim, newest.handle, newest.version),
    );
    duplicate.condition = "Different".into();
    assert_eq!(
        record_link(&f.ports(), &human(B), duplicate).await,
        Err(invalid(DUPLICATE_LINK))
    );
    f.link(B, end(2, 2, 1), LinkTargetKindWire::Claim, Some(CLAIM_A))
        .await;
    f.link(B, end(1, 1, 1), LinkTargetKindWire::Claim, Some(CLAIM_B))
        .await;
    let _ = fresh;
    assert_eq!(f.read(A).await.links.len(), 3);
}

#[tokio::test]
async fn a_superseded_statement_is_not_a_new_target_but_a_recorded_link_keeps_it() {
    let f = two_meanings().await;
    let first = f.statement(OWNER).await;
    f.link(A, end(1, 1, 1), LinkTargetKindWire::Statement, None)
        .await;
    let supersession = ideapot_application::supersede_client_statement(
        &f.ports(),
        &human(OWNER),
        ideapot_application::SupersedeClientStatementRequest {
            topic_id: f.topic,
            command_id: f.command(),
            supersedes: first,
            quote: "Accounts are legal entities".into(),
            speaker: "Ms. Han".into(),
            channel: ClientChannel::Email,
            source_time_micros: YESTERDAY,
            changes: Vec::new(),
        },
    )
    .await
    .expect("supersession");
    let read = f.read(A).await;
    let statements: Vec<_> = read
        .target_candidates
        .iter()
        .filter(|candidate| candidate.kind == LinkTargetKindWire::Statement)
        .map(|candidate| candidate.handle)
        .collect();
    assert_eq!(statements, vec![supersession.statement]);
    // Choosing the superseded one anew is the fixed sentence.
    assert_eq!(
        record_link(
            &f.ports(),
            &human(B),
            f.link_request(
                &read,
                end(2, 2, 1),
                choice(LinkTargetKindWire::Statement, first, 1)
            )
        )
        .await,
        Err(invalid(TARGET_UNAVAILABLE))
    );
    // The recorded link still shows the statement it pointed at.
    assert_eq!(link_of(&read, 1).current.target.handle, first);
}

#[tokio::test]
async fn another_member_corrects_and_retracts_a_link_and_every_version_and_reason_stays() {
    let (f, claim_a, _claim_b, _fact) = linkable().await;
    let mut request = {
        let read = f.read(A).await;
        let target = f.offered(&read, LinkTargetKindWire::Claim, Some(CLAIM_A));
        f.link_request(&read, end(1, 1, 1), target)
    };
    request.condition = "First condition".into();
    record_link(&f.ports(), &human(A), request).await.unwrap();

    let read = f.read(B).await;
    let other = f.offered(&read, LinkTargetKindWire::Claim, Some(CLAIM_B));
    let mut correction = f.correct_link_request(&read, 1, 1, end(1, 1, 1), other, "Wrong claim");
    correction.condition = "Corrected condition".into();
    let corrected = correct_link(&f.ports(), &human(B), correction.clone())
        .await
        .unwrap();
    assert_eq!(corrected.version, 2);
    // Stale version and stale link set conflict; an unknown or unseen link is
    // one fixed sentence.
    let stale_read = f.read(B).await;
    assert_eq!(
        correct_link(
            &f.ports(),
            &human(B),
            f.correct_link_request(&stale_read, 1, 1, end(1, 1, 1), other, "Again")
        )
        .await,
        Err(WorkbenchError::Conflict)
    );
    let mut old_set = f.correct_link_request(&stale_read, 1, 2, end(1, 1, 1), other, "Again");
    old_set.link_snapshot = read.link_snapshot;
    assert_eq!(
        correct_link(&f.ports(), &human(B), old_set).await,
        Err(WorkbenchError::Conflict)
    );
    for ghost in [0, 2, 50] {
        assert_eq!(
            retract_link(
                &f.ports(),
                &human(B),
                f.retract_link_request(&stale_read, ghost, 2, "Ghost")
            )
            .await,
            Err(invalid(NO_RELATION)),
            "{ghost}"
        );
    }
    let retracted = retract_link(
        &f.ports(),
        &human(A),
        f.retract_link_request(&stale_read, 1, 2, "No longer relevant"),
    )
    .await
    .unwrap();
    assert_eq!(retracted.version, 2);

    let read = f.read(OWNER).await;
    let row = link_of(&read, 1);
    assert_eq!(row.recorded_by, "zara", "the first author is kept");
    assert_eq!(row.current.version, 2);
    assert_eq!(row.current.recorded_by, "mina");
    assert_eq!(row.current.reason.as_deref(), Some("Wrong claim"));
    assert_eq!(
        row.current.condition.as_deref(),
        Some("Corrected condition")
    );
    assert_eq!(row.current.target.text.as_deref(), Some(CLAIM_B));
    assert_eq!(row.previous.len(), 1);
    assert_eq!(row.previous[0].version, 1);
    assert_eq!(row.previous[0].recorded_by, "zara");
    assert_eq!(
        row.previous[0].condition.as_deref(),
        Some("First condition")
    );
    assert_eq!(row.previous[0].target.text.as_deref(), Some(CLAIM_A));
    let closed = row.retracted.as_ref().expect("retraction");
    assert_eq!(
        (
            closed.version,
            closed.recorded_by.as_str(),
            closed.reason.as_str()
        ),
        (2, "zara", "No longer relevant")
    );
    // A retracted link takes nothing further.
    for attempt in [
        correct_link(
            &f.ports(),
            &human(B),
            f.correct_link_request(&read, 1, 2, end(1, 1, 1), other, "Again"),
        )
        .await,
        retract_link(
            &f.ports(),
            &human(B),
            f.retract_link_request(&read, 1, 2, "Again"),
        )
        .await,
    ] {
        assert_eq!(attempt, Err(invalid(RETRACTED)));
    }
    // The retracted key is free: the same meaning links to the same claim
    // again as a new link.
    f.link(B, end(1, 1, 1), LinkTargetKindWire::Claim, Some(CLAIM_B))
        .await;
    let read = f.read(OWNER).await;
    assert_eq!(read.links.len(), 2);
    assert!(link_of(&read, 1).retracted.is_some());
    assert!(link_of(&read, 2).retracted.is_none());
    let _ = claim_a;
}

#[tokio::test]
async fn a_link_correction_cannot_take_another_active_links_key_or_change_the_stale_meaning() {
    let (f, _claim_a, _claim_b, _fact) = linkable().await;
    f.link(A, end(1, 1, 1), LinkTargetKindWire::Claim, Some(CLAIM_A))
        .await;
    f.link(A, end(1, 1, 1), LinkTargetKindWire::Claim, Some(CLAIM_B))
        .await;
    let read = f.read(A).await;
    let first = f.offered(&read, LinkTargetKindWire::Claim, Some(CLAIM_A));
    assert_eq!(
        correct_link(
            &f.ports(),
            &human(B),
            f.correct_link_request(&read, 2, 1, end(1, 1, 1), first, "Onto link 1")
        )
        .await,
        Err(invalid(DUPLICATE_LINK))
    );
    // The meaning is corrected later: the link keeps the version it chose, a
    // correction with the old end conflicts and the explicitly chosen current
    // one records.
    f.correct(B, (1, 1, 1), "A paying organisation", "Billing")
        .await;
    let read = f.read(A).await;
    assert_eq!(link_of(&read, 1).current.meaning.version, 1);
    assert_eq!(
        correct_link(
            &f.ports(),
            &human(B),
            f.correct_link_request(&read, 1, 1, end(1, 1, 1), first, "Condition only")
        )
        .await,
        Err(WorkbenchError::Conflict)
    );
    correct_link(
        &f.ports(),
        &human(B),
        f.correct_link_request(&read, 1, 1, end(1, 1, 2), first, "Chosen explicitly"),
    )
    .await
    .unwrap();
    let read = f.read(A).await;
    assert_eq!(link_of(&read, 1).current.meaning.version, 2);
    assert_eq!(link_of(&read, 1).previous[0].meaning.version, 1);
}

#[tokio::test]
async fn link_commands_declare_the_streams_that_own_their_targets_and_retractions_only_two() {
    for kind in [
        LinkTargetKindWire::Claim,
        LinkTargetKindWire::Decision,
        LinkTargetKindWire::Official,
        LinkTargetKindWire::Statement,
    ] {
        let (f, claim_a, _claim_b, _fact) = linkable().await;
        let concept_stream = concept_stream_id(f.topic);
        let (text, stream) = match kind {
            LinkTargetKindWire::Claim => (Some(CLAIM_A), claim_a),
            LinkTargetKindWire::Decision => (None, decision_stream_id(f.topic)),
            LinkTargetKindWire::Official => (None, official_stream_id(f.topic)),
            LinkTargetKindWire::Statement => (None, client_relay_stream_id(f.topic)),
        };
        let judged_version = f.events_on(stream).len() as u64;
        let read = f.read(A).await;
        let target = f.offered(&read, kind, text);
        let recording = Recording::new(&f);
        let mut request = f.link_request(&read, end(1, 1, 1), target);
        request.condition = "Why".into();
        record_link(&recording_ports(&f, &recording), &human(A), request)
            .await
            .unwrap();
        assert_eq!(recording.snapshots(), 1);
        let batch = recording.batch();
        assert!(batch.topic_guard.is_some(), "{kind:?}: the All guard");
        assert_eq!(batch.events.len(), 1);
        assert_eq!(batch.content_writes.len(), 1, "the condition");
        let declared = |stream: Uuid| {
            batch
                .expected_versions
                .iter()
                .find(|expected| expected.stream_id == stream)
                .map(|expected| expected.version)
        };
        assert_eq!(
            declared(stream),
            Some(judged_version),
            "{kind:?}: the owning stream at its judged version"
        );
        assert!(declared(f.topic).is_some() && declared(concept_stream).is_some());
        assert_eq!(batch.events[0].header.stream_id, concept_stream);
        let DomainEvent::Concept(ConceptEvent::MeaningLinkRecorded(event)) = &batch.events[0].event
        else {
            panic!("a link event");
        };
        assert!(!event.link_id.is_nil());
        // The recorded target never exposes an id on the wire.
        assert!(!has_uuid(&json(&f.read(A).await)));

        // A correction chooses a target again: the same declarations.
        let read = f.read(B).await;
        let recording = Recording::new(&f);
        correct_link(
            &recording_ports(&f, &recording),
            &human(B),
            f.correct_link_request(&read, 1, 1, end(1, 1, 1), target, "Same target, new reason"),
        )
        .await
        .unwrap();
        let batch = recording.batch();
        assert!(batch.topic_guard.is_some());
        assert_eq!(batch.content_writes.len(), 1, "the reason");

        // A retraction declares only the topic and concept streams, with no
        // guard.
        let read = f.read(B).await;
        let recording = Recording::new(&f);
        retract_link(
            &recording_ports(&f, &recording),
            &human(B),
            f.retract_link_request(&read, 1, 2, "Closed"),
        )
        .await
        .unwrap();
        let batch = recording.batch();
        assert!(batch.topic_guard.is_none());
        let mut streams: Vec<_> = batch
            .expected_versions
            .iter()
            .map(|expected| expected.stream_id)
            .collect();
        streams.sort();
        let mut expected = vec![f.topic, concept_stream];
        expected.sort();
        assert_eq!(streams, expected);
        assert_eq!(batch.content_writes.len(), 1, "the reason");
    }
}

#[tokio::test]
async fn a_link_conflicts_with_a_target_change_or_a_new_candidate_after_the_judgement_but_a_retraction_does_not(
) {
    for other in 0..4 {
        let (f, claim_a, _claim_b, _fact) = linkable().await;
        let f = Arc::new(f);
        let read = f.read(A).await;
        let target = f.offered(&read, LinkTargetKindWire::Claim, Some(CLAIM_A));
        let request = f.link_request(&read, end(1, 1, 1), target);
        let events = f.store.event_count();
        let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
        let writer = f.clone();
        let pending =
            tokio::spawn(async move { record_link(&writer.ports(), &human(A), request).await });
        hold.wait_held().await;
        match other {
            // The claim itself is reviewed (its own stream moved).
            0 => f.review(OWNER, claim_a, "If premise").await,
            // A new claim: no declared stream moved, only the topic-wide
            // guard sees the candidate set change.
            1 => {
                f.claim(OWNER, "A late claim", "Uncertainty", None).await;
            }
            // The decision is revised.
            2 => f.revise_decision().await,
            // A new statement.
            _ => {
                f.statement(OWNER).await;
            }
        }
        hold.release();
        assert_eq!(
            pending.await.unwrap().map(|_| ()),
            Err(WorkbenchError::Conflict),
            "other {other}"
        );
        assert!(f.store.event_count() > events, "the competitor wrote");
        assert!(
            f.concept_events().iter().all(|recorded| !matches!(
                event_of(recorded),
                ConceptEvent::MeaningLinkRecorded(_)
            )),
            "nothing was recorded"
        );
    }
    // A retraction is unaffected by unrelated activity.
    let (f, _claim_a, _claim_b, _fact) = linkable().await;
    f.link(A, end(1, 1, 1), LinkTargetKindWire::Claim, Some(CLAIM_A))
        .await;
    let f = Arc::new(f);
    let read = f.read(A).await;
    let request = f.retract_link_request(&read, 1, 1, "Closed");
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending =
        tokio::spawn(async move { retract_link(&writer.ports(), &human(A), request).await });
    hold.wait_held().await;
    f.claim(OWNER, "A late claim", "Uncertainty", None).await;
    f.statement(OWNER).await;
    f.register(OWNER, "Late notes", "Topic members").await;
    hold.release();
    assert_eq!(pending.await.unwrap().map(|receipt| receipt.version), Ok(1));
}

#[tokio::test]
async fn link_retries_are_original_receipts_for_current_members_only_and_replay_before_target_resolution(
) {
    let (f, claim_a, _claim_b, _fact) = linkable().await;
    let read = f.read(A).await;
    let target = f.offered(&read, LinkTargetKindWire::Claim, Some(CLAIM_A));
    let request = f.link_request(&read, end(1, 1, 1), target);
    let receipt = record_link(&f.ports(), &human(A), request.clone())
        .await
        .unwrap();
    // The claim moved and the candidate set changed: the identical retry is
    // still the original receipt, served before the target is resolved.
    f.review(OWNER, claim_a, "If premise").await;
    let events = f.store.event_count();
    assert_eq!(
        record_link(&f.ports(), &human(A), request.clone())
            .await
            .unwrap(),
        receipt
    );
    assert_eq!(f.store.event_count(), events);
    // Every part of the input is part of the digest.
    for changed in [
        {
            let mut other = request.clone();
            other.condition = "New".into();
            other
        },
        {
            let mut other = request.clone();
            other.target.version = 9;
            other
        },
        {
            let mut other = request.clone();
            other.target.handle = 2;
            other
        },
        {
            let mut other = request.clone();
            other.target_snapshot += 1;
            other
        },
        {
            let mut other = request.clone();
            other.meaning.version = 2;
            other
        },
        {
            let mut other = request.clone();
            other.candidate_snapshot = 5;
            other.sources = vec![statement(1, 1)];
            other
        },
    ] {
        assert_eq!(
            record_link(&f.ports(), &human(A), changed).await,
            Err(WorkbenchError::Conflict)
        );
    }
    // Correct and retract replay too.
    let read = f.read(A).await;
    let other = f.offered(&read, LinkTargetKindWire::Claim, Some(CLAIM_B));
    let correct = f.correct_link_request(&read, 1, 1, end(1, 1, 1), other, "Other claim");
    let corrected = correct_link(&f.ports(), &human(B), correct.clone())
        .await
        .unwrap();
    let read = f.read(A).await;
    let retract = f.retract_link_request(&read, 1, 2, "Closed");
    let closed = retract_link(&f.ports(), &human(B), retract.clone())
        .await
        .unwrap();
    let events = f.store.event_count();
    assert_eq!(
        correct_link(&f.ports(), &human(B), correct.clone())
            .await
            .unwrap(),
        corrected
    );
    assert_eq!(
        retract_link(&f.ports(), &human(B), retract.clone())
            .await
            .unwrap(),
        closed
    );
    let mut changed = retract.clone();
    changed.link_snapshot += 1;
    assert_eq!(
        retract_link(&f.ports(), &human(B), changed).await,
        Err(WorkbenchError::Conflict)
    );
    let mut changed = correct.clone();
    changed.reason = "Another".into();
    assert_eq!(
        correct_link(&f.ports(), &human(B), changed).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.store.event_count(), events);
    // A non-member and a missing topic are the same `not found`; a removed
    // member's retry of a succeeded command is too.
    assert_eq!(
        record_link(&f.ports(), &human(OUTSIDER), request.clone()).await,
        Err(WorkbenchError::NotFound)
    );
    let mut elsewhere = request.clone();
    elsewhere.topic_id = id(0xDEAD);
    assert_eq!(
        record_link(&f.ports(), &human(A), elsewhere).await,
        Err(WorkbenchError::NotFound)
    );
    f.member(A, MembershipAction::Remove).await;
    let events = f.store.event_count();
    assert_eq!(
        record_link(&f.ports(), &human(A), request).await,
        Err(WorkbenchError::NotFound)
    );
    let removed_read = f.read(B).await;
    let mut by_removed = f.retract_link_request(&removed_read, 1, 2, "Closed");
    by_removed.command_id = f.command();
    assert_eq!(
        retract_link(&f.ports(), &human(A), by_removed).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(f.store.event_count(), events, "nothing was written");
    // The other member's identical retry is still the original receipt.
    assert_eq!(
        correct_link(&f.ports(), &human(B), correct).await.unwrap(),
        corrected
    );
    assert_eq!(f.read(B).await.links[0].recorded_by, "a former member");
}

#[tokio::test]
async fn link_text_is_validated_before_any_port_call_and_only_a_person_links() {
    let (f, _claim_a, _claim_b, _fact) = linkable().await;
    f.link(A, end(1, 1, 1), LinkTargetKindWire::Claim, Some(CLAIM_A))
        .await;
    let read = f.read(A).await;
    let target = f.offered(&read, LinkTargetKindWire::Claim, Some(CLAIM_B));
    let recording = Recording::new(&f);
    let ports = recording_ports(&f, &recording);
    for text in [
        "x".repeat(CONCEPT_CONDITION_MAX_CHARS + 1),
        "\u{7}lead".to_string(),
        "trail\u{7}".to_string(),
    ] {
        let mut request = f.link_request(&read, end(1, 1, 1), target);
        request.condition = text.clone();
        assert!(
            matches!(
                record_link(&ports, &human(B), request).await,
                Err(WorkbenchError::Invalid(_))
            ),
            "{text:?}"
        );
    }
    for text in [
        String::new(),
        "  ".into(),
        "r".repeat(CONCEPT_REASON_MAX_CHARS + 1),
        "\u{7}x".into(),
    ] {
        assert!(
            matches!(
                correct_link(
                    &ports,
                    &human(B),
                    f.correct_link_request(&read, 1, 1, end(1, 1, 1), target, &text)
                )
                .await,
                Err(WorkbenchError::Invalid(_))
            ),
            "correct {text:?}"
        );
        assert!(
            matches!(
                retract_link(
                    &ports,
                    &human(B),
                    f.retract_link_request(&read, 1, 1, &text)
                )
                .await,
                Err(WorkbenchError::Invalid(_))
            ),
            "retract {text:?}"
        );
    }
    assert_eq!(
        record_link(
            &ports,
            &principal(B, ActorKind::Agent),
            f.link_request(&read, end(1, 1, 1), target)
        )
        .await,
        Err(invalid(RELATION_NOT_PERSON))
    );
    assert_eq!(recording.calls(), 0, "no port was called");
    // The boundaries are accepted.
    let mut longest = f.link_request(&read, end(1, 1, 1), target);
    longest.condition = "c".repeat(CONCEPT_CONDITION_MAX_CHARS);
    record_link(&f.ports(), &human(B), longest).await.unwrap();
    let read = f.read(A).await;
    retract_link(
        &f.ports(),
        &human(B),
        f.retract_link_request(&read, 1, 1, &"r".repeat(CONCEPT_REASON_MAX_CHARS)),
    )
    .await
    .unwrap();
}

// ── atomicity ──────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug)]
enum Step {
    RecordRelation,
    CorrectRelation,
    RetractRelation,
    RecordLink,
    CorrectLink,
    RetractLink,
}

async fn step(
    f: &Fixture,
    ports: &TopicCommandPorts<'_>,
    command: Step,
    request_id: Uuid,
    read: &ConceptsWire,
) -> Result<(), WorkbenchError> {
    let claim = f.offered(read, LinkTargetKindWire::Claim, Some(CLAIM_B));
    match command {
        Step::RecordRelation => {
            let mut request =
                f.relation_request(end(2, 2, 1), end(1, 1, 1), RelationTypeWire::DependsOn);
            request.command_id = request_id;
            request.condition = CONDITION.into();
            record_relation(ports, &human(B), request).await.map(|_| ())
        }
        Step::CorrectRelation => {
            let mut request = f.correct_relation_request(
                1,
                1,
                end(1, 1, 1),
                end(2, 2, 1),
                RelationTypeWire::Disputes,
                "Changed",
            );
            request.command_id = request_id;
            request.condition = CONDITION.into();
            correct_relation(ports, &human(B), request)
                .await
                .map(|_| ())
        }
        Step::RetractRelation => {
            let mut request = f.retract_relation_request(1, 1, "Closed");
            request.command_id = request_id;
            retract_relation(ports, &human(B), request)
                .await
                .map(|_| ())
        }
        Step::RecordLink => {
            let mut request = f.link_request(read, end(2, 2, 1), claim);
            request.command_id = request_id;
            request.condition = CONDITION.into();
            record_link(ports, &human(B), request).await.map(|_| ())
        }
        Step::CorrectLink => {
            let mut request =
                f.correct_link_request(read, 1, 1, end(1, 1, 1), claim, "Other claim");
            request.command_id = request_id;
            correct_link(ports, &human(B), request).await.map(|_| ())
        }
        Step::RetractLink => {
            let mut request = f.retract_link_request(read, 1, 1, "Closed");
            request.command_id = request_id;
            retract_link(ports, &human(B), request).await.map(|_| ())
        }
    }
}

#[tokio::test]
async fn a_failed_commit_leaves_no_event_body_or_receipt_and_the_same_retry_succeeds_for_every_command(
) {
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::ProjectionUpdate,
        CommitStage::AfterFirstEvent,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        for command in [
            Step::RecordRelation,
            Step::CorrectRelation,
            Step::RetractRelation,
            Step::RecordLink,
            Step::CorrectLink,
            Step::RetractLink,
        ] {
            let (f, _claim_a, _claim_b, _fact) = linkable().await;
            f.relate(A, end(1, 1, 1), end(2, 2, 1), RelationTypeWire::DependsOn)
                .await;
            f.link(A, end(1, 1, 1), LinkTargetKindWire::Claim, Some(CLAIM_A))
                .await;
            let events = f.store.event_count();
            let request_id = f.command();
            let read = f.read(B).await;
            let recording = Recording::new(&f);
            let ports = recording_ports(&f, &recording);
            f.store.fail_next_commit_at(stage);
            assert_eq!(
                step(&f, &ports, command, request_id, &read).await,
                Err(WorkbenchError::Unavailable),
                "{stage:?}/{command:?}"
            );
            assert_eq!(f.store.event_count(), events, "{stage:?}/{command:?}");
            let failed = recording.batch();
            assert!(!failed.content_writes.is_empty());
            for write in &failed.content_writes {
                assert_eq!(
                    f.store.content(&write.reference),
                    None,
                    "{stage:?}/{command:?}: a body leaked"
                );
            }
            // No receipt was kept: the same request now records exactly once
            // and its retry is the original.
            step(&f, &f.ports(), command, request_id, &read)
                .await
                .unwrap();
            assert_eq!(f.store.event_count(), events + 1, "{stage:?}/{command:?}");
            step(&f, &f.ports(), command, request_id, &read)
                .await
                .unwrap();
            assert_eq!(f.store.event_count(), events + 1);
        }
    }
}

// ── read ───────────────────────────────────────────────────────────────────

#[tokio::test]
async fn the_read_takes_one_snapshot_one_light_recheck_and_no_id_leaves_with_relations_and_links() {
    let (f, claim_a, _claim_b, _fact) = linkable().await;
    f.relate(A, end(1, 1, 1), end(2, 2, 1), RelationTypeWire::DependsOn)
        .await;
    for (kind, text) in [
        (LinkTargetKindWire::Claim, Some(CLAIM_A)),
        (LinkTargetKindWire::Decision, None),
        (LinkTargetKindWire::Official, None),
        (LinkTargetKindWire::Statement, None),
    ] {
        f.link(A, end(1, 1, 1), kind, text).await;
    }
    let reads = Arc::new(Recording::new(&f));
    let access = Arc::new(AccessCounter {
        store: f.store.clone(),
        calls: AtomicUsize::new(0),
    });
    let service = ConceptService::new(
        reads.clone(),
        access.clone(),
        f.store.clone(),
        f.clock.clone(),
    );
    let (wire, _) = service.read_reflected(id(OWNER), f.topic).await.unwrap();
    assert_eq!(reads.snapshots(), 1, "one full snapshot");
    assert_eq!(access.calls.load(Ordering::SeqCst), 1, "one light recheck");
    assert_eq!((wire.relations.len(), wire.links.len()), (1, 4));
    assert!(!has_uuid(&json(&wire)));
    assert!(!json(&wire).contains(&claim_a.to_string()));
    // Numbers and snapshots are JSON-safe integers.
    for number in [wire.link_snapshot, wire.target_snapshot] {
        assert!(number <= ideapot_wire::CONCEPT_CANDIDATE_SNAPSHOT_MAX);
    }
    // A non-member costs the snapshot only.
    let before = access.calls.load(Ordering::SeqCst);
    assert_eq!(
        service
            .read_reflected(id(OUTSIDER), f.topic)
            .await
            .map(|_| ()),
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(access.calls.load(Ordering::SeqCst), before);
}

#[tokio::test]
async fn hidden_activity_never_moves_another_viewers_link_or_target_numbers_or_snapshots() {
    let (f, _claim_a, _claim_b, _fact) = linkable().await;
    f.link(B, end(2, 2, 1), LinkTargetKindWire::Claim, Some(CLAIM_B))
        .await;
    let before = f.read(B).await;
    // A's private material, a private source on a relation and a link with a
    // private source: nothing B can see changes.
    f.register(A, "A private notes", "Only me").await;
    let a_read = f.read(A).await;
    let private = handle_titled(&a_read, "A private notes");
    let mut relation = f.relation_request(end(1, 1, 1), end(2, 2, 1), RelationTypeWire::DependsOn);
    relation.candidate_snapshot = a_read.candidate_snapshot;
    relation.sources = vec![material(private, 1)];
    record_relation(&f.ports(), &human(A), relation)
        .await
        .unwrap();
    let a_read = f.read(A).await;
    let target = f.offered(&a_read, LinkTargetKindWire::Claim, Some(CLAIM_A));
    let mut link = f.link_request(&a_read, end(1, 1, 1), target);
    link.candidate_snapshot = a_read.candidate_snapshot;
    link.sources = vec![material(private, 1)];
    record_link(&f.ports(), &human(A), link).await.unwrap();

    let after = f.read(B).await;
    // The link set changed for B only by the visible link A recorded; the
    // candidate set and the target set did not move.
    assert_eq!(after.candidate_snapshot, before.candidate_snapshot);
    assert_eq!(after.target_snapshot, before.target_snapshot);
    assert_eq!(after.links.len(), 2);
    assert!(after.links.iter().all(|row| row.current.sources.is_empty()));
    assert!(after
        .relations
        .iter()
        .all(|row| row.current.sources.is_empty()));
    let wire = json(&after);
    assert!(!wire.contains("A private notes"));
    assert!(!wire.contains("Body of A private notes"));
    // The owner sees her own source on both.
    let owner = f.read(A).await;
    assert_eq!(
        link_of(&owner, 2).current.sources[0].title.as_deref(),
        Some("A private notes")
    );
    assert_eq!(
        relation_of(&owner, 1).current.sources[0].title.as_deref(),
        Some("A private notes")
    );
    // The shared rows are otherwise identical for every member.
    let mut shared = link_of(&owner, 2).clone();
    shared.current.sources.clear();
    assert_eq!(json(&shared), json(link_of(&after, 2)));
    let stored = f.stored_bodies();
    assert!(!stored.contains("A private notes"));
    assert!(!stored.contains("Body of A private notes"));
    // After the source is withdrawn nobody sees it, the owner included.
    let material_id = f
        .store
        .events()
        .into_iter()
        .find_map(|recorded| match recorded.event {
            DomainEvent::MaterialRegistered(event)
                if f.store.content(&event.title).as_deref() == Some("A private notes") =>
            {
                Some(event.material_id)
            }
            _ => None,
        })
        .unwrap();
    f.withdraw(A, material_id).await;
    let owner = f.read(A).await;
    assert!(owner.links.iter().all(|row| row.current.sources.is_empty()));
    assert!(owner
        .relations
        .iter()
        .all(|row| row.current.sources.is_empty()));
    assert!(!json(&owner).contains("A private notes"));
}

#[tokio::test]
async fn topics_are_isolated_and_a_relation_or_link_of_another_topic_cannot_be_reached() {
    let (f, _claim_a, _claim_b, _fact) = linkable().await;
    f.relate(A, end(1, 1, 1), end(2, 2, 1), RelationTypeWire::DependsOn)
        .await;
    f.link(A, end(1, 1, 1), LinkTargetKindWire::Claim, Some(CLAIM_A))
        .await;
    let other = f.open("Other topic").await;
    for member in [A, B] {
        let _ = member;
    }
    let read = f
        .service()
        .read_reflected(id(OWNER), other)
        .await
        .unwrap()
        .0;
    assert!(read.relations.is_empty() && read.links.is_empty());
    assert!(read.target_candidates.is_empty());
    // The other topic's own concepts do not know the first topic's numbers.
    create_concept(
        &f.ports(),
        &human(OWNER),
        CreateConceptRequest {
            topic_id: other,
            command_id: f.command(),
            term: "Account".into(),
            text: "Something else".into(),
            candidate_snapshot: 0,
            sources: Vec::new(),
        },
    )
    .await
    .unwrap();
    let other_read = f
        .service()
        .read_reflected(id(OWNER), other)
        .await
        .unwrap()
        .0;
    let mut request = f.link_request(
        &other_read,
        end(1, 1, 1),
        choice(LinkTargetKindWire::Claim, 1, 1),
    );
    request.topic_id = other;
    assert_eq!(
        record_link(&f.ports(), &human(OWNER), request).await,
        Err(invalid(TARGET_UNAVAILABLE))
    );
    let mut request = f.retract_relation_request(1, 1, "Nope");
    request.topic_id = other;
    assert_eq!(
        retract_relation(&f.ports(), &human(OWNER), request).await,
        Err(invalid(NO_RELATION))
    );
    assert_eq!(f.read(A).await.relations.len(), 1);
}

#[tokio::test]
async fn a_missing_body_fails_the_whole_read_and_a_misplaced_event_makes_the_topic_unavailable() {
    let (f, _claim_a, _claim_b, _fact) = linkable().await;
    let mut relation = f.relation_request(end(1, 1, 1), end(2, 2, 1), RelationTypeWire::DependsOn);
    relation.condition = CONDITION.into();
    record_relation(&f.ports(), &human(A), relation)
        .await
        .unwrap();
    f.correct_relation_reason().await;
    let mut link = {
        let read = f.read(A).await;
        let target = f.offered(&read, LinkTargetKindWire::Claim, Some(CLAIM_A));
        f.link_request(&read, end(1, 1, 1), target)
    };
    link.condition = "Link condition".into();
    record_link(&f.ports(), &human(A), link).await.unwrap();
    let read = f.read(A).await;
    retract_link(
        &f.ports(),
        &human(A),
        f.retract_link_request(&read, 1, 1, "Link closed"),
    )
    .await
    .unwrap();

    let mut refs = Vec::new();
    for recorded in &f.concept_events() {
        match event_of(recorded) {
            ConceptEvent::RelationRecorded(event) => refs.extend(event.condition.clone()),
            ConceptEvent::RelationCorrected(event) => refs.push(event.reason.clone()),
            ConceptEvent::MeaningLinkRecorded(event) => refs.extend(event.condition.clone()),
            ConceptEvent::MeaningLinkRetracted(event) => refs.push(event.reason.clone()),
            _ => {}
        }
    }
    assert_eq!(refs.len(), 4);
    for hidden in refs {
        let gated = Arc::new(GatedContent {
            store: f.store.clone(),
            hidden: Mutex::new(BTreeSet::from([(hidden.content_id, hidden.version)])),
        });
        let service = ConceptService::new(f.store.clone(), f.store.clone(), gated, f.clock.clone());
        assert_eq!(
            service.read_reflected(id(A), f.topic).await.map(|_| ()),
            Err(WorkbenchError::Unavailable),
            "{hidden:?}"
        );
    }
    // A missing target body is the same failure, never an empty target text.
    let claim_body = f
        .store
        .events()
        .into_iter()
        .find_map(|recorded| match recorded.event {
            DomainEvent::ClaimRecorded(event) if event.contributor == id(OWNER) => Some(event.body),
            _ => None,
        })
        .unwrap();
    let gated = Arc::new(GatedContent {
        store: f.store.clone(),
        hidden: Mutex::new(BTreeSet::from([(
            claim_body.content_id,
            claim_body.version,
        )])),
    });
    let service = ConceptService::new(f.store.clone(), f.store.clone(), gated, f.clock.clone());
    assert_eq!(
        service.read_reflected(id(A), f.topic).await.map(|_| ()),
        Err(WorkbenchError::Unavailable)
    );

    // A relation or link event of another stream is a storage fault, never
    // skipped: the read and every command are Unavailable.
    for index in 0..4 {
        let (f, _claim_a, _claim_b, _fact) = linkable().await;
        f.relate(A, end(1, 1, 1), end(2, 2, 1), RelationTypeWire::DependsOn)
            .await;
        f.link(A, end(1, 1, 1), LinkTargetKindWire::Claim, Some(CLAIM_A))
            .await;
        let recorded = f
            .concept_events()
            .into_iter()
            .rev()
            .nth(index % 2)
            .expect("an event");
        let stray = Uuid::from_u128(0xBAD + index as u128);
        let mut moved = recorded.clone();
        moved.header.stream_id = stray;
        moved.header.event_id = Uuid::from_u128(0xBAD1 + index as u128);
        f.store
            .commit(CommitBatch {
                topic_guard: None,
                expected_versions: vec![ExpectedStreamVersion {
                    stream_id: stray,
                    version: 0,
                }],
                events: vec![moved],
                content_writes: Vec::new(),
                attachment_writes: Vec::new(),
                reservation_judged_at_micros: None,
                idempotency: ideapot_application::IdempotencyRecord {
                    key: IdempotencyKey {
                        principal_id: id(A),
                        command_type: "Stray".into(),
                        scope_marker: f.topic.to_string(),
                        key: Uuid::from_u128(0xBAD2 + index as u128),
                    },
                    request_digest: [7; 32],
                    result_bytes: Vec::new(),
                },
            })
            .await
            .expect("stray commit");
        assert_eq!(f.read_result(A).await, Err(WorkbenchError::Unavailable));
        assert_eq!(
            record_relation(
                &f.ports(),
                &human(B),
                f.relation_request(end(2, 2, 1), end(1, 1, 1), RelationTypeWire::Disputes)
            )
            .await
            .map(|_| ()),
            Err(WorkbenchError::Unavailable)
        );
    }
}

impl Fixture {
    /// Another member corrects relation 1 so a correction reason exists.
    async fn correct_relation_reason(&self) {
        correct_relation(
            &self.ports(),
            &human(B),
            self.correct_relation_request(
                1,
                1,
                end(1, 1, 1),
                end(2, 2, 1),
                RelationTypeWire::Disputes,
                "Reason of the correction",
            ),
        )
        .await
        .expect("correction");
    }
}

#[test]
fn the_domain_and_wire_limits_agree_for_relations_and_links() {
    assert_eq!(CONCEPT_CONDITION_MAX_CHARS, 4000);
    assert_eq!(CONCEPT_REASON_MAX_CHARS, 1000);
    assert_eq!(
        ideapot_application::MAX_SOURCES,
        ideapot_wire::CONCEPT_MAX_SOURCES
    );
}

/// Appends a link event to the concept stream whose target tuple the target's
/// own history does not hold (a persisted fault the fold's domain cannot see).
pub(super) async fn inject_link(f: &Fixture, target: LinkTarget, link: u128) {
    let template = f.concept_events().pop().expect("a concept event");
    let stream = concept_stream_id(f.topic);
    let version = f.concept_events().len() as u64;
    let event = DomainEvent::Concept(ConceptEvent::MeaningLinkRecorded(
        ideapot_application::MeaningLinkRecorded {
            topic_id: f.topic,
            topic_version: 3,
            link_id: id(0xBAD0 + link),
            version: 1,
            meaning: ideapot_application::MeaningEnd {
                concept: 1,
                meaning: 1,
                version: 1,
            },
            target,
            condition: None,
            author: id(A),
            sources: Vec::new(),
        },
    ));
    let mut recorded = template.clone();
    recorded.header.event_id = id(0xBAD1 + link);
    recorded.header.payload = ideapot_application::canonicalize(&event);
    recorded.event = event;
    f.store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: stream,
                version,
            }],
            events: vec![recorded],
            content_writes: Vec::new(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: ideapot_application::IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: id(A),
                    command_type: "Stray".into(),
                    scope_marker: f.topic.to_string(),
                    key: id(0xBAD2 + link),
                },
                request_digest: [9; 32],
                result_bytes: Vec::new(),
            },
        })
        .await
        .expect("the stray link commits");
}

#[tokio::test]
async fn a_persisted_link_whose_target_tuple_is_not_in_the_targets_history_makes_everything_unavailable(
) {
    let malformed = |claim: Uuid| {
        [
            LinkTarget::Claim {
                claim_id: claim,
                version: 9,
            },
            LinkTarget::Claim {
                claim_id: id(0xDEAD),
                version: 1,
            },
            LinkTarget::Decision { wording_version: 9 },
            LinkTarget::Official {
                official_version: 1,
                wording_version: 7,
                topic_version: 3,
            },
            LinkTarget::Official {
                official_version: 1,
                wording_version: 1,
                topic_version: 99,
            },
            LinkTarget::Official {
                official_version: 5,
                wording_version: 1,
                topic_version: 3,
            },
            LinkTarget::Statement {
                statement: 1,
                version: 9,
            },
            LinkTarget::Statement {
                statement: 9,
                version: 1,
            },
        ]
    };
    // Control: a tuple the history holds reads fine, so the faults below are the tuples.
    {
        let (f, claim_a, _b, _fact) = linkable().await;
        inject_link(
            &f,
            LinkTarget::Claim {
                claim_id: claim_a,
                version: 1,
            },
            99,
        )
        .await;
        assert_eq!(f.read(A).await.links.len(), 1);
    }
    let count = malformed(Uuid::nil()).len();
    for index in 0..count {
        let (f, claim_a, _claim_b, _fact) = linkable().await;
        let target = malformed(claim_a)[index];
        inject_link(&f, target, index as u128).await;
        assert_eq!(
            f.read_result(A).await,
            Err(WorkbenchError::Unavailable),
            "{target:?}"
        );
        // A link command judges on the same stored history: it is refused the same way.
        let request = RetractLinkRequest {
            topic_id: f.topic,
            command_id: f.command(),
            link: 1,
            link_snapshot: 0,
            version: 1,
            reason: "Closed".into(),
        };
        assert_eq!(
            retract_link(&f.ports(), &human(B), request)
                .await
                .map(|_| ()),
            Err(WorkbenchError::Unavailable),
            "{target:?}"
        );
    }
}

#[tokio::test]
async fn an_official_record_that_is_not_current_is_not_offered_or_accepted_and_a_moved_standing_conflicts(
) {
    let (f, _claim_a, _claim_b, _fact) = linkable().await;
    let read = f.read(A).await;
    let official = f.offered(&read, LinkTargetKindWire::Official, None);
    f.link(A, end(1, 1, 1), LinkTargetKindWire::Official, None)
        .await;
    // The client's words mark the decision after the pinned read: official
    // version 1 goes under reconsideration, so its standing moved.
    record_client_opinion(
        &f.ports(),
        &human(OWNER),
        RecordClientOpinionRequest {
            topic_id: f.topic,
            command_id: f.command(),
            quote: "The pilot must be smaller".into(),
            speaker: "Ms. Han".into(),
            channel: ClientChannel::Email,
            source_time_micros: YESTERDAY,
            changes: vec![ideapot_application::ClientContextMark::Decision { version: 1 }],
        },
    )
    .await
    .expect("a marking statement");
    assert_eq!(
        record_link(
            &f.ports(),
            &human(B),
            f.link_request(&read, end(2, 2, 1), official)
        )
        .await,
        Err(WorkbenchError::Conflict),
        "a pinned read from before the standing moved conflicts"
    );
    let fresh = f.read(B).await;
    assert_ne!(fresh.target_snapshot, read.target_snapshot);
    let standing = fresh.links[0].current.target.standing.clone();
    assert!(
        matches!(
            standing.as_deref(),
            Some("Under reconsideration" | "Not current")
        ),
        "{standing:?}"
    );
    // A new link may not choose an official record that is no longer current.
    assert!(fresh
        .target_candidates
        .iter()
        .all(|candidate| candidate.kind != LinkTargetKindWire::Official));
    assert_eq!(
        record_link(
            &f.ports(),
            &human(B),
            f.link_request(&fresh, end(2, 2, 1), official)
        )
        .await,
        Err(invalid(TARGET_UNAVAILABLE))
    );
    // The recorded link keeps pointing at it, with its standing as it reads now.
    assert_eq!(fresh.links[0].current.target.recorded_version, 1);
}

#[tokio::test]
async fn a_linked_statement_that_was_superseded_says_so_apart_from_its_wording_version() {
    let f = two_meanings().await;
    let first = f.statement(OWNER).await;
    f.link(A, end(1, 1, 1), LinkTargetKindWire::Statement, None)
        .await;
    assert!(!link_of(&f.read(A).await, 1).current.target.superseded);
    ideapot_application::supersede_client_statement(
        &f.ports(),
        &human(OWNER),
        ideapot_application::SupersedeClientStatementRequest {
            topic_id: f.topic,
            command_id: f.command(),
            supersedes: first,
            quote: "Accounts are legal entities".into(),
            speaker: "Ms. Han".into(),
            channel: ClientChannel::Email,
            source_time_micros: YESTERDAY,
            changes: Vec::new(),
        },
    )
    .await
    .expect("supersession");
    let after = f.read(A).await;
    let target = &link_of(&after, 1).current.target;
    assert!(target.superseded);
    assert_eq!(
        (
            target.recorded_version,
            target.current_version,
            target.changed
        ),
        (1, 1, false)
    );
}

#[tokio::test]
async fn previous_versions_read_newest_first_after_a_second_correction() {
    let f = two_meanings().await;
    f.relate(A, end(1, 1, 1), end(2, 2, 1), RelationTypeWire::DependsOn)
        .await;
    for (version, kind) in [
        (1, RelationTypeWire::Disputes),
        (2, RelationTypeWire::RelatedTo),
    ] {
        correct_relation(
            &f.ports(),
            &human(B),
            f.correct_relation_request(1, version, end(1, 1, 1), end(2, 2, 1), kind, "Again"),
        )
        .await
        .unwrap();
    }
    let read = f.read(A).await;
    let row = relation_of(&read, 1);
    assert_eq!(row.current.version, 3);
    assert_eq!(
        row.previous.iter().map(|v| v.version).collect::<Vec<_>>(),
        [2, 1]
    );

    let (f, _a, _b, _fact) = linkable().await;
    f.link(A, end(1, 1, 1), LinkTargetKindWire::Claim, Some(CLAIM_A))
        .await;
    for (version, kind, text) in [
        (1, LinkTargetKindWire::Claim, Some(CLAIM_B)),
        (2, LinkTargetKindWire::Decision, None),
    ] {
        let read = f.read(B).await;
        let target = f.offered(&read, kind, text);
        correct_link(
            &f.ports(),
            &human(B),
            f.correct_link_request(&read, 1, version, end(1, 1, 1), target, "Again"),
        )
        .await
        .unwrap();
    }
    let read = f.read(A).await;
    let row = link_of(&read, 1);
    assert_eq!(row.current.version, 3);
    assert_eq!(
        row.previous.iter().map(|v| v.version).collect::<Vec<_>>(),
        [2, 1]
    );
}

#[tokio::test]
async fn a_correct_link_retry_with_any_changed_key_part_is_a_conflict() {
    let (f, _a, _b, _fact) = linkable().await;
    f.link(A, end(1, 1, 1), LinkTargetKindWire::Claim, Some(CLAIM_A))
        .await;
    f.link(A, end(2, 2, 1), LinkTargetKindWire::Statement, None)
        .await;
    let read = f.read(B).await;
    let other = f.offered(&read, LinkTargetKindWire::Claim, Some(CLAIM_B));
    let request = f.correct_link_request(&read, 1, 1, end(1, 1, 1), other, "Other claim");
    let receipt = correct_link(&f.ports(), &human(B), request.clone())
        .await
        .unwrap();
    assert_eq!(
        correct_link(&f.ports(), &human(B), request.clone())
            .await
            .unwrap(),
        receipt
    );
    for change in 0..3 {
        let mut changed = request.clone();
        match change {
            0 => changed.link = 2,
            1 => changed.link_snapshot += 1,
            _ => changed.version = 2,
        }
        assert_eq!(
            correct_link(&f.ports(), &human(B), changed).await,
            Err(WorkbenchError::Conflict),
            "change {change}"
        );
    }
}

#[tokio::test]
async fn a_long_claim_is_offered_as_an_excerpt_and_linked_in_full() {
    let f = two_meanings().await;
    let long = format!("{} end", "word ".repeat(80));
    f.claim(OWNER, &long, "Uncertainty", None).await;
    let read = f.read(A).await;
    let candidate = candidate_of(&read, LinkTargetKindWire::Claim, None);
    let shown = candidate.text.as_deref().unwrap();
    assert!(
        shown.chars().count() <= 161 && shown.ends_with('…'),
        "{shown}"
    );
    f.link(A, end(1, 1, 1), LinkTargetKindWire::Claim, None)
        .await;
    assert_eq!(
        f.read(A).await.links[0].current.target.text.as_deref(),
        Some(long.as_str())
    );
}
