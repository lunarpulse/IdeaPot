// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The impact screen (S-09), the topic frame's sixth screen, as an
//! impact-review: a summary first (what the member needs to do, then what
//! changed), then the changes with a recorded cause in this topic, newest
//! first, each from its cause to what it affects, the current decision
//! state, the participation scope and the reconsiderations; the executions
//! section follows the review in the same area.
//!
//! The impact and executions reads are the frame's (`TopicFrameState.impact`
//! and `.executions`): they start the first time this screen opens
//! (`impact_active`) and then live with the frame, so a later confirmation,
//! an explicit read again or a refusal is seen after the screen is left. A
//! refusal is the frame's one refusal screen; nothing here compares the
//! server's words.
//!
//! Everything comes from the authorized reads. What the viewer may not open
//! is counted, never named: the sources an affected claim cites that the
//! viewer cannot open (the frame's workbench read) and the causes the viewer
//! cannot verify. The only identifiers on the page are the claims' and the
//! visible materials' in their link addresses.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::execution::{ExecutionStateWire, ExecutionsWire};
use ideapot_wire::impact::*;
use ideapot_wire::workbench::TopicWorkbenchWire;
use ideapot_wire::{JudgmentRequestEffectWire, RoundStatusWire};

use crate::context_header::TopicContext;
use crate::controls::{ActionControl, ActionKind, EmptyState, FeedbackMessage, Tone};
use crate::execution_records::{kind as judgment_kind, reversibility_text, state_attr, state_text};
use crate::i18n::{use_text, Msg, Text};
use crate::reconsideration_records::ReconsiderationRecords;
use crate::topic_frame::{use_hydrated, ImpactSnapshot, TopicFrameState};
use crate::topic_links::{anchor_path, InAppLink};
use crate::workbench::{utc, utc_date};
use crate::workspace_nav::Area;

// ── Wording ────────────────────────────────────────────────────────────────

pub(crate) fn kind_attr(kind: ImpactCauseKindWire) -> &'static str {
    match kind {
        ImpactCauseKindWire::MaterialRevised => "material_revised",
        ImpactCauseKindWire::MaterialWithdrawn => "material_withdrawn",
        ImpactCauseKindWire::MaterialAccessLost => "material_access_lost",
        ImpactCauseKindWire::ClaimCorrected => "claim_corrected",
        ImpactCauseKindWire::InvariantRevised => "invariant_revised",
        ImpactCauseKindWire::PremiseChanged => "premise_changed",
        ImpactCauseKindWire::ParticipationScopeAccepted => "participation_scope_accepted",
        ImpactCauseKindWire::ClientStatementRecorded => "client_statement_recorded",
        ImpactCauseKindWire::ClientReviewRecorded => "client_review_recorded",
        ImpactCauseKindWire::ConceptCorrected => "concept_corrected",
        ImpactCauseKindWire::Unverified => "unverified",
    }
}

fn kinds_attr(kinds: &[ImpactCauseKindWire]) -> String {
    kinds
        .iter()
        .map(|kind| kind_attr(*kind))
        .collect::<Vec<_>>()
        .join(" ")
}

fn heading(change: &ImpactChangeWire) -> Msg {
    match change.topic_versions.last() {
        Some(last) if change.topic_versions.len() >= 2 => Msg::ChangeHeadingRange {
            first: change.topic_version,
            last: *last,
        },
        _ => Msg::ChangeHeading {
            topic_version: change.topic_version,
        },
    }
}

fn agreed_by(agreement: &ImpactAgreementWire) -> Option<Msg> {
    (agreement.outcome == ImpactAgreementOutcomeWire::Agreement).then(|| Msg::ImpactAgreedBy {
        handles: agreement.agreed_by.join(", "),
    })
}

/// The agreement now, at the current topic version.
fn new_agreement_text(agreement: &ImpactAgreementWire) -> Msg {
    let (wording_version, topic_version) = (agreement.wording_version, agreement.topic_version);
    match agreement.outcome {
        ImpactAgreementOutcomeWire::Agreement => Msg::ImpactNewAgreement {
            wording_version,
            topic_version,
        },
        ImpactAgreementOutcomeWire::NoAgreement => Msg::ImpactNoAgreement {
            wording_version,
            topic_version,
            agree: agreement.agree,
            related: agreement.related,
        },
        ImpactAgreementOutcomeWire::TooFewRelatedMembers => {
            Msg::ImpactAgreementTooFew { topic_version }
        }
    }
}

/// The agreement just before a change, at the topic version before it.
fn past_agreement_text(agreement: &ImpactAgreementWire) -> Msg {
    let (wording_version, topic_version) = (agreement.wording_version, agreement.topic_version);
    match agreement.outcome {
        ImpactAgreementOutcomeWire::Agreement => Msg::ImpactPastAgreement {
            wording_version,
            topic_version,
        },
        ImpactAgreementOutcomeWire::NoAgreement => Msg::ImpactPastNoAgreement {
            wording_version,
            topic_version,
            agree: agreement.agree,
            related: agreement.related,
        },
        ImpactAgreementOutcomeWire::TooFewRelatedMembers => Msg::ImpactPastTooFew {
            wording_version,
            topic_version,
        },
    }
}

fn current_official_text(official: Option<&ImpactOfficialRecordWire>) -> Msg {
    match official {
        Some(record) => Msg::ImpactCurrentOfficial {
            official_version: record.official_version,
            wording_version: record.wording_version,
            topic_version: record.topic_version,
        },
        None => Msg::ImpactNoOfficial,
    }
}

fn claim_text(t: Text, claim: &ImpactClaimWire) -> String {
    let (text, state) = (claim.claim.clone(), claim.state.clone());
    let role = match claim.role {
        ImpactClaimRoleWire::CitesSource => Msg::ClaimCitesSource { claim: text, state },
        ImpactClaimRoleWire::Corrected => Msg::ClaimCorrectedFrom {
            claim: text,
            previous: match &claim.previous_state {
                Some(previous) => previous.clone(),
                None => t.get(Msg::ClaimStateRecorded).into_owned(),
            },
            state,
        },
        ImpactClaimRoleWire::DependsOnCorrected => {
            Msg::ClaimDependsOnCorrected { claim: text, state }
        }
        ImpactClaimRoleWire::Premise => Msg::ClaimPremise { claim: text, state },
        ImpactClaimRoleWire::PremiseChain => Msg::ClaimPremiseChain { claim: text, state },
        ImpactClaimRoleWire::ChangedByClientStatement => {
            Msg::ClaimChangedByClientStatement { claim: text, state }
        }
        ImpactClaimRoleWire::InterpretsClientStatement => {
            Msg::ClaimInterpretsClientStatement { claim: text, state }
        }
        ImpactClaimRoleWire::ChangedByClientReview => {
            Msg::ClaimChangedByClientReview { claim: text, state }
        }
        ImpactClaimRoleWire::LinkedToCorrectedMeaning => {
            Msg::ClaimLinkedToCorrectedMeaning { claim: text, state }
        }
    };
    let role = t.get(role).into_owned();
    match claim.review {
        ImpactClaimReviewWire::ReviewNeeded => {
            t.get(Msg::ClaimReviewNeededLine { role }).into_owned()
        }
        ImpactClaimReviewWire::ReviewedSince => {
            t.get(Msg::ClaimReviewedSinceLine { role }).into_owned()
        }
        ImpactClaimReviewWire::NotApplicable => role,
    }
}

pub(crate) fn role_attr(role: ImpactClaimRoleWire) -> &'static str {
    match role {
        ImpactClaimRoleWire::CitesSource => "cites_source",
        ImpactClaimRoleWire::Corrected => "corrected",
        ImpactClaimRoleWire::DependsOnCorrected => "depends_on_corrected",
        ImpactClaimRoleWire::Premise => "premise",
        ImpactClaimRoleWire::PremiseChain => "premise_chain",
        ImpactClaimRoleWire::ChangedByClientStatement => "changed_by_client_statement",
        ImpactClaimRoleWire::InterpretsClientStatement => "interprets_client_statement",
        ImpactClaimRoleWire::ChangedByClientReview => "changed_by_client_review",
        ImpactClaimRoleWire::LinkedToCorrectedMeaning => "linked_to_corrected_meaning",
    }
}

pub(crate) fn status_attr(status: ImpactObjectionStatusWire) -> &'static str {
    match status {
        ImpactObjectionStatusWire::Reviewing => "reviewing",
        ImpactObjectionStatusWire::Accepted => "accepted",
        ImpactObjectionStatusWire::Unresolved => "unresolved",
        ImpactObjectionStatusWire::Rejected => "rejected",
    }
}

fn objection_text(t: Text, objection: &ImpactObjectionWire) -> Msg {
    let status = match objection.status {
        ImpactObjectionStatusWire::Reviewing => Msg::ObjectionUnderReviewWord,
        ImpactObjectionStatusWire::Accepted => Msg::ObjectionAcceptedWord,
        ImpactObjectionStatusWire::Unresolved => Msg::ObjectionUnresolvedWord,
        ImpactObjectionStatusWire::Rejected => Msg::ObjectionRejectedWord,
    };
    Msg::ImpactObjectionLine {
        by: objection.raised_by.clone(),
        claim: objection.claim.clone(),
        reason: objection.reason.clone(),
        status: t.get(status).into_owned(),
    }
}

fn resolution_text(t: Text, resolution: &ImpactResolutionWire) -> Msg {
    let status = match resolution.status {
        ImpactObjectionStatusWire::Reviewing => Msg::ResolutionReviewing,
        ImpactObjectionStatusWire::Accepted => Msg::ResolutionAccepted,
        ImpactObjectionStatusWire::Unresolved => Msg::ResolutionUnresolved,
        ImpactObjectionStatusWire::Rejected => Msg::ResolutionRejected,
    };
    let (status, by) = (t.get(status).into_owned(), resolution.resolved_by.clone());
    match &resolution.reason {
        Some(reason) => Msg::ResolutionWithReason {
            status,
            by,
            reason: reason.clone(),
        },
        None => Msg::ResolutionNoReason { status, by },
    }
}

fn understanding_text(t: Text, understanding: &ImpactUnderstandingWire, topic_version: u64) -> Msg {
    let again = match understanding.checked_again_at_topic_version {
        Some(again) => Msg::CheckedAgainAt {
            topic_version: again,
        },
        None => Msg::ActionRecheck { topic_version },
    };
    Msg::UnderstandingNoLongerCounts {
        checked: understanding.checked_at_topic_version,
        again: t.get(again).into_owned(),
    }
}

fn decision_impact_text(decision: &ImpactDecisionWire, topic_version: u64) -> Msg {
    let wording_version = decision.wording_version;
    if decision.determined {
        Msg::DecisionDetermined { wording_version }
    } else {
        Msg::DecisionUndetermined {
            wording_version,
            topic_version,
        }
    }
}

fn official_lines(official: &ImpactOfficialWire) -> [Msg; 3] {
    let now = match (official.current, official.replaced_by) {
        (true, _) => Msg::OfficialStillCurrent,
        (false, Some(next)) => Msg::OfficialReplacedBy { next },
        (false, None) => Msg::OfficialPastNow,
    };
    let impact = if official.determined {
        Msg::OfficialDetermined
    } else {
        Msg::OfficialUndetermined
    };
    [
        Msg::OfficialWasCurrent {
            official_version: official.official_version,
            wording_version: official.wording_version,
            topic_version: official.topic_version,
        },
        now,
        impact,
    ]
}

/// How this change stands to the reconsideration of the affected official version.
fn reconsideration_text(reconsideration: ImpactReconsiderationWire) -> Msg {
    let r = reconsideration.reconsideration;
    if reconsideration.opened_by_this_change {
        Msg::ChangeOpenedReconsideration { reconsideration: r }
    } else {
        Msg::ChangeJoinedReconsideration { reconsideration: r }
    }
}

/// The holding judgment and whether the current round is pending; "No
/// judgment recorded." only when neither exists (the 5.3 rule).
fn judgment_lines(t: Text, execution: &ImpactExecutionWire) -> Vec<Msg> {
    let mut lines = Vec::new();
    if let Some(judgment) = execution.held {
        lines.push(Msg::ImpactJudgmentHolds {
            kind: t.get(judgment_kind(judgment)).into_owned(),
        });
    }
    if execution.round_status == RoundStatusWire::Pending {
        lines.push(Msg::ImpactJudgmentPending);
    }
    if lines.is_empty() {
        lines.push(Msg::NoJudgmentRecorded);
    }
    lines
}

/// The open judgment request of an execution that is not completed.
fn request_text(execution: &ImpactExecutionWire) -> Option<Msg> {
    let request = execution
        .judgment_request
        .filter(|_| !execution.completed)?;
    let (reconsideration, official_version) = (request.reconsideration, request.official_version);
    Some(match request.effect {
        JudgmentRequestEffectWire::Halted => Msg::ImpactRequestHalted {
            reconsideration,
            official_version,
        },
        JudgmentRequestEffectWire::JudgmentNeeded => Msg::ImpactRequestNeeded {
            reconsideration,
            official_version,
        },
    })
}

fn person_text(t: Text, person: &ImpactPersonWire, topic_version: u64) -> String {
    let mut roles = Vec::new();
    if person.owner {
        roles.push(t.get(Msg::PersonOwnerRole).into_owned());
    }
    if person.related {
        roles.push(t.get(Msg::PersonRelatedRole { topic_version }).into_owned());
    }
    match person.assignee_of.as_slice() {
        [] => {}
        [number] => roles.push(
            t.get(Msg::PersonAssigneeOf { number: *number })
                .into_owned(),
        ),
        numbers => roles.push(
            t.get(Msg::PersonAssigneeOfMany {
                numbers: numbers
                    .iter()
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(", "),
            })
            .into_owned(),
        ),
    }
    t.get(Msg::PersonLine {
        handle: person.handle.clone(),
        roles: roles.join("; "),
    })
    .into_owned()
}

/// The chain of claims from a decision's premise to the change, as one line.
fn chain_line(path: &[String]) -> Msg {
    Msg::ChainLine {
        claims: path
            .iter()
            .map(|claim| format!("“{claim}”"))
            .collect::<Vec<_>>()
            .join(" → "),
    }
}

// ── The summary ────────────────────────────────────────────────────────────

/// One thing the member needs to do, each the way to where it is done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Action {
    /// The viewer's understanding check no longer counts: check again at the
    /// current topic version.
    RecheckUnderstanding(u64),
    /// An open reconsideration the viewer may still confirm.
    ConfirmNoChange(u64),
    /// An execution waiting for a judgment the viewer may state.
    JudgeExecution(u64),
    /// An open participation objection the viewer is a required party of.
    JudgeObjection { number: u64, objector: String },
}

impl Action {
    fn text(&self) -> Msg {
        match self {
            Action::RecheckUnderstanding(topic_version) => Msg::ActionRecheck {
                topic_version: *topic_version,
            },
            Action::ConfirmNoChange(reconsideration) => Msg::ActionConfirmNoChange {
                reconsideration: *reconsideration,
            },
            Action::JudgeExecution(number) => Msg::ActionJudgeExecution { number: *number },
            Action::JudgeObjection { number, objector } => Msg::ActionJudgeObjection {
                number: *number,
                objector: objector.clone(),
            },
        }
    }

    fn key(&self) -> String {
        match self {
            Action::RecheckUnderstanding(_) => "understanding".to_owned(),
            Action::ConfirmNoChange(r) => format!("reconsideration-{r}"),
            Action::JudgeExecution(n) => format!("execution-{n}"),
            Action::JudgeObjection { number, .. } => format!("objection-{number}"),
        }
    }
}

/// What the member needs to do, from what the reads hold and only what the
/// viewer may do: their understanding check again, then each reconsideration
/// they may confirm, each execution they may judge and each objection they
/// are a required party of, by number.
pub(crate) fn actions_of(
    impact: &ImpactReviewWire,
    executions: Option<&ExecutionsWire>,
) -> Vec<Action> {
    let mut actions = Vec::new();
    let recheck = impact.changes.iter().any(|change| {
        change
            .my_understanding
            .as_ref()
            .is_some_and(|mine| mine.checked_again_at_topic_version.is_none())
    });
    if recheck {
        actions.push(Action::RecheckUnderstanding(impact.topic_version));
    }
    let mut reconsiderations: Vec<u64> = impact
        .reconsiderations
        .iter()
        .filter(|item| {
            crate::reconsideration::is_open(item)
                && item.viewer_may_confirm
                && !item.viewer_confirmed
        })
        .map(|item| item.reconsideration)
        .collect();
    reconsiderations.sort_unstable();
    actions.extend(reconsiderations.into_iter().map(Action::ConfirmNoChange));
    if let Some(executions) = executions {
        let mut numbers: Vec<u64> = executions
            .executions
            .iter()
            .filter(|execution| {
                !execution.completed
                    && execution.judgment_request.is_some()
                    && !execution.allowed_judgments.is_empty()
            })
            .map(|execution| execution.number)
            .collect();
        numbers.sort_unstable();
        actions.extend(numbers.into_iter().map(Action::JudgeExecution));
    }
    let mut objections: Vec<(u64, String)> = impact
        .scope
        .objections
        .iter()
        .filter(|objection| {
            crate::participation_scope::is_open(objection) && objection.viewer_may_judge
        })
        .map(|objection| (objection.objection, objection.objector.clone()))
        .collect();
    objections.sort_unstable();
    actions.extend(
        objections
            .into_iter()
            .map(|(number, objector)| Action::JudgeObjection { number, objector }),
    );
    actions
}

/// One line of what changed, each the way to its part of the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SummaryLine {
    Changes {
        changes: usize,
        newest: u64,
    },
    Unverified(usize),
    Claims {
        affected: usize,
        review: usize,
    },
    /// The sources the affected claims cite that the viewer cannot open.
    HiddenEvidence(usize),
    Decision {
        determined: usize,
        undetermined: usize,
    },
    Reconsideration {
        reconsideration: u64,
        official_version: u64,
    },
    Executions {
        halted: usize,
        needed: usize,
    },
    Artifacts {
        linked: usize,
        drafts: usize,
    },
    People(usize),
    Objections(usize),
}

impl SummaryLine {
    fn text(&self) -> Msg {
        match *self {
            SummaryLine::Changes { changes, newest } => Msg::ChangesLine { changes, newest },
            SummaryLine::Unverified(changes) => Msg::UnverifiedLine { changes },
            SummaryLine::Claims { affected, review } => Msg::ClaimsLine {
                claims: affected,
                review,
            },
            SummaryLine::HiddenEvidence(sources) => Msg::HiddenEvidenceLine { sources },
            SummaryLine::Decision {
                determined,
                undetermined,
            } => Msg::DecisionLine {
                determined,
                undetermined,
            },
            SummaryLine::Reconsideration {
                reconsideration,
                official_version,
            } => Msg::ReconsiderationLine {
                reconsideration,
                official_version,
            },
            SummaryLine::Executions { halted, needed } => Msg::ExecutionsLine { halted, needed },
            SummaryLine::Artifacts { linked, drafts } => Msg::ArtifactsLine { linked, drafts },
            SummaryLine::People(members) => Msg::PeopleLine { members },
            SummaryLine::Objections(objections) => Msg::ObjectionsLine { objections },
        }
    }

    /// The part of this screen the line leads to: the newest change, the
    /// change rows, the current decision state, the reconsiderations, the
    /// executions or the participation scope.
    fn target(&self) -> String {
        match self {
            SummaryLine::Changes { newest, .. } => format!("#impact-change-v{newest}"),
            SummaryLine::Unverified(_)
            | SummaryLine::Claims { .. }
            | SummaryLine::HiddenEvidence(_)
            | SummaryLine::Artifacts { .. }
            | SummaryLine::People(_) => "#impact-changes".to_owned(),
            SummaryLine::Decision { .. } => "#impact-current".to_owned(),
            SummaryLine::Reconsideration { .. } => "#impact-reconsideration".to_owned(),
            SummaryLine::Executions { .. } => "#impact-executions".to_owned(),
            SummaryLine::Objections(_) => "#impact-scope".to_owned(),
        }
    }

    fn key(&self) -> String {
        match self {
            SummaryLine::Changes { .. } => "changes".to_owned(),
            SummaryLine::Unverified(_) => "unverified".to_owned(),
            SummaryLine::Claims { .. } => "claims".to_owned(),
            SummaryLine::HiddenEvidence(_) => "hidden-evidence".to_owned(),
            SummaryLine::Decision { .. } => "decision".to_owned(),
            SummaryLine::Reconsideration {
                reconsideration, ..
            } => format!("reconsideration-{reconsideration}"),
            SummaryLine::Executions { .. } => "executions".to_owned(),
            SummaryLine::Artifacts { .. } => "artifacts".to_owned(),
            SummaryLine::People(_) => "people".to_owned(),
            SummaryLine::Objections(_) => "objections".to_owned(),
        }
    }
}

/// What changed, in counts of what the reads hold; a count of nothing is
/// no line, and without a recorded change there is no line at all (the empty
/// state says so).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Summary {
    pub(crate) lines: Vec<SummaryLine>,
}

/// The sources each claim cites that the viewer cannot open, by claim, from
/// the frame's workbench read.
fn hidden_sources(workbench: Option<&TopicWorkbenchWire>) -> BTreeMap<Uuid, usize> {
    workbench
        .map(|data| {
            data.claims
                .iter()
                .filter(|claim| claim.inaccessible_evidence_count > 0)
                .map(|claim| (claim.claim_id, claim.inaccessible_evidence_count as usize))
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn summary_of(
    impact: &ImpactReviewWire,
    executions: Option<&ExecutionsWire>,
    workbench: Option<&TopicWorkbenchWire>,
) -> Summary {
    let changes = &impact.changes;
    let Some(newest) = changes.first() else {
        return Summary::default();
    };
    let mut lines = vec![SummaryLine::Changes {
        changes: changes.len(),
        newest: newest.topic_version,
    }];
    let unverified = changes
        .iter()
        .filter(|change| change.kinds.contains(&ImpactCauseKindWire::Unverified))
        .count();
    if unverified > 0 {
        lines.push(SummaryLine::Unverified(unverified));
    }
    let mut affected = BTreeSet::new();
    let mut review = BTreeSet::new();
    for claim in changes.iter().flat_map(|change| change.claims.iter()) {
        affected.insert(claim.claim_id);
        if claim.review == ImpactClaimReviewWire::ReviewNeeded {
            review.insert(claim.claim_id);
        }
    }
    if !affected.is_empty() {
        lines.push(SummaryLine::Claims {
            affected: affected.len(),
            review: review.len(),
        });
    }
    let hidden = hidden_sources(workbench);
    let hidden: usize = affected.iter().filter_map(|claim| hidden.get(claim)).sum();
    if hidden > 0 {
        lines.push(SummaryLine::HiddenEvidence(hidden));
    }
    let decisions: Vec<&ImpactDecisionWire> = changes
        .iter()
        .filter_map(|change| change.decision.as_ref())
        .collect();
    if !decisions.is_empty() {
        let determined = decisions
            .iter()
            .filter(|decision| decision.determined)
            .count();
        lines.push(SummaryLine::Decision {
            determined,
            undetermined: decisions.len() - determined,
        });
    }
    for item in impact
        .reconsiderations
        .iter()
        .filter(|item| crate::reconsideration::is_open(item))
    {
        lines.push(SummaryLine::Reconsideration {
            reconsideration: item.reconsideration,
            official_version: item.official_version,
        });
    }
    if let Some(executions) = executions {
        let halted = executions
            .executions
            .iter()
            .filter(|execution| {
                !execution.completed && execution.state == ExecutionStateWire::Halted
            })
            .count();
        let needed = executions
            .executions
            .iter()
            .filter_map(crate::execution_records::open_request)
            .filter(|request| request.effect == JudgmentRequestEffectWire::JudgmentNeeded)
            .count();
        if halted + needed > 0 {
            lines.push(SummaryLine::Executions { halted, needed });
        }
    }
    let linked: usize = changes.iter().map(|change| change.artifacts.len()).sum();
    let drafts: usize = changes
        .iter()
        .map(|change| change.generated_drafts.len())
        .sum();
    if linked + drafts > 0 {
        lines.push(SummaryLine::Artifacts { linked, drafts });
    }
    let people: BTreeSet<&str> = changes
        .iter()
        .flat_map(|change| change.people.iter())
        .map(|person| person.handle.as_str())
        .collect();
    if !people.is_empty() {
        lines.push(SummaryLine::People(people.len()));
    }
    let objections = impact
        .scope
        .objections
        .iter()
        .filter(|objection| crate::participation_scope::is_open(objection))
        .count();
    if objections > 0 {
        lines.push(SummaryLine::Objections(objections));
    }
    Summary { lines }
}

// ── The screen ─────────────────────────────────────────────────────────────

/// `/topics/:topic_id/impact`, inside the topic frame. Its first mount starts
/// the frame's impact and executions reads; until the impact read answers
/// the review says it is loading, and a first read that failed says so with
/// the way to read again (later failures are the header's line, over the
/// last read). The executions section follows the review.
#[component]
pub(crate) fn ImpactArea(topic_id: String) -> Element {
    let t = use_text();
    let state = use_context::<TopicFrameState>();
    let context = use_context::<TopicContext>();
    let hydrated = use_hydrated();
    let mut active = state.impact_active;
    use_effect(move || {
        if !*active.peek() {
            active.set(true);
        }
    });
    // A document load or a router move to an address with a fragment.
    use_effect(crate::section_scroll::scroll_to_location_hash_when_drawn);
    let snapshot = state.impact.snapshot();
    let failed = state.impact.failed();
    let workbench = state.workbench.snapshot().map(|read| read.data.clone());
    let executions = state.executions.snapshot().map(|read| read.data.clone());
    let topic = Uuid::parse_str(&topic_id).unwrap_or_default();
    rsx! {
        section {
            id: "impact",
            class: "section stack",
            "data-area": "impact",
            "aria-label": "{t.get(Msg::AreaImpact)}",
            "data-hydrated": "{hydrated}",
            div {
                id: "impact-review",
                class: "impact-review",
                "data-component": "impact-review",
                "aria-labelledby": "impact-review-heading",
                "data-hydrated": "{hydrated}",
                h2 { id: "impact-review-heading", class: "type-heading", "{t.get(Msg::ImpactReviewHeading)}" }
                p { id: "impact-review-scope", class: "type-body", "{t.get(Msg::ImpactScope)}" }
                if let Some(snapshot) = snapshot {
                    ImpactReviewBody { topic_id: topic, snapshot, workbench, executions }
                } else if failed {
                    div { class: "stack-tight",
                        FeedbackMessage {
                            id: "impact-review-failed",
                            tone: Tone::Error,
                            text: t.get(Msg::ImpactLoadFailed).into_owned(),
                        }
                        ActionControl {
                            id: "impact-read-again-first",
                            label: t.get(Msg::ReadAgain).into_owned(),
                            kind: ActionKind::Secondary,
                            onclick: move |_| {
                                let mut read_again = context.read_again;
                                read_again += 1;
                            },
                        }
                    }
                } else {
                    p { role: "status", class: "type-meta", "{t.get(Msg::ImpactLoading)}" }
                }
            }
            crate::execution_records::ExecutionsSection { topic_id: topic }
        }
    }
}

/// The review of one applied impact read: the summary, the uncaused note, the
/// current decision state, the participation scope, the change rows (or the
/// empty state) and the reconsiderations. The read's cursor and topic version
/// are on its one root (`data-reflected-cursor`, `data-topic-version`).
#[component]
pub(crate) fn ImpactReviewBody(
    topic_id: Uuid,
    snapshot: Rc<ImpactSnapshot>,
    workbench: Option<Rc<TopicWorkbenchWire>>,
    executions: Option<Rc<ExecutionsWire>>,
) -> Element {
    let t = use_text();
    let data = snapshot.data.clone();
    let reads = crate::impact_forms::impact_reads(data.clone(), executions.clone());
    let summary = summary_of(&data, executions.as_deref(), workbench.as_deref());
    let actions = actions_of(&data, executions.as_deref());
    let hidden = Rc::new(hidden_sources(workbench.as_deref()));
    let topic = topic_id.to_string();
    rsx! {
        div { class: "stack", "data-reflected-cursor": "{snapshot.cursor}", "data-topic-version": "{data.topic_version}",
            ImpactSummary { topic_id: topic.clone(), actions, summary }
            p { id: "impact-review-uncaused", "{t.get(Msg::ImpactUncaused)}" }
            if data.generated_drafts_unavailable {
                p { id: "impact-generated-drafts-unavailable", role: "status", "{t.get(Msg::ImpactGeneratedDraftsUnavailable)}" }
            }
            if let Some(current) = data.current.clone() {
                CurrentDecision { topic_id: topic.clone(), current }
            }
            crate::participation_scope::ScopeSection { topic_id, scope: data.scope.clone(), reads, reload_generation: snapshot.reload }
            if data.changes.is_empty() {
                div { id: "impact-review-empty",
                    EmptyState { text: t.get(Msg::ImpactEmpty).into_owned() }
                }
            } else {
                ol { id: "impact-changes", class: "item-list", "aria-label": "{t.get(Msg::ImpactReviewHeading)}",
                    for change in data.changes.iter() {
                        ChangeRow { key: "{change.topic_version}", topic_id, change: change.clone(), topic_version: data.topic_version, hidden: hidden.clone() }
                    }
                }
            }
            if !data.reconsiderations.is_empty() {
                section { id: "impact-reconsideration", "aria-labelledby": "impact-reconsideration-heading", class: "section stack",
                    h2 { id: "impact-reconsideration-heading", class: "type-heading", "{t.get(Msg::ImpactReconsiderationHeading)}" }
                    ReconsiderationRecords { prefix: "impact", items: data.reconsiderations.clone(), topic_version: data.topic_version }
                    InAppLink { class: "link-control".to_owned(), href: anchor_path(&topic, "decision", Area::Impact), "{t.get(Msg::OpenDecisionAndConsensus)}" }
                }
            }
        }
    }
}

/// What the member needs to do (or that nothing does), then what changed;
/// every line leads to where it is done or shown.
#[component]
fn ImpactSummary(topic_id: String, actions: Vec<Action>, summary: Summary) -> Element {
    let t = use_text();
    rsx! {
        section { id: "impact-summary", class: "impact-review__summary", "aria-labelledby": "impact-actions-heading",
            h3 { id: "impact-actions-heading", class: "type-label", "{t.get(Msg::ImpactActionsHeading)}" }
            if actions.is_empty() {
                p { id: "impact-no-actions", "{t.get(Msg::ImpactNoActions)}" }
            } else {
                ul { id: "impact-actions", class: "impact-review__actions",
                    for action in actions.iter() {
                        li { key: "{action.key()}", class: "impact-review__action",
                            ActionLink { topic_id: topic_id.clone(), action: action.clone() }
                        }
                    }
                }
            }
            if !summary.lines.is_empty() {
                h3 { id: "impact-summary-heading", class: "type-label", "{t.get(Msg::ImpactChangedHeading)}" }
                ul { id: "impact-summary-lines", class: "impact-review__actions",
                    for line in summary.lines.iter() {
                        li { key: "{line.key()}",
                            a { class: "link-control", href: "{line.target()}", {t.get(line.text()).into_owned()} }
                        }
                    }
                }
            }
        }
    }
}

/// The way to where an action is done: the understanding and decision areas
/// through the router (the decision panel shows in both content views), a
/// record on this screen by its fragment.
#[component]
fn ActionLink(topic_id: String, action: Action) -> Element {
    let t = use_text();
    let text = t.get(action.text()).into_owned();
    match &action {
        Action::RecheckUnderstanding(_) => rsx! {
            InAppLink { class: "link-control".to_owned(), href: anchor_path(&topic_id, "understanding", Area::Impact), "{text}" }
        },
        Action::ConfirmNoChange(_) => rsx! {
            InAppLink { class: "link-control".to_owned(), href: anchor_path(&topic_id, "decision-reconsideration", Area::Impact), "{text}" }
        },
        Action::JudgeExecution(n) => rsx! {
            a { class: "link-control", href: "#execution-{n}", "{text}" }
        },
        Action::JudgeObjection { number, .. } => rsx! {
            a { class: "link-control", href: "#impact-scope-objection-{number}", "{text}" }
        },
    }
}

/// The current agreement and official version, with the way to the decision.
#[component]
fn CurrentDecision(topic_id: String, current: ImpactCurrentWire) -> Element {
    let t = use_text();
    rsx! {
        section { id: "impact-current", "aria-labelledby": "impact-current-heading", class: "section stack",
            h2 { id: "impact-current-heading", class: "type-heading", "{t.get(Msg::ImpactCurrentHeading)}" }
            match &current.agreement {
                Some(agreement) => rsx! {
                    p { id: "impact-current-agreement", {t.get(new_agreement_text(agreement)).into_owned()} }
                    if let Some(line) = agreed_by(agreement) { p { {t.get(line).into_owned()} } }
                },
                None => rsx! { p { id: "impact-current-agreement", "{t.get(Msg::ImpactNoWording)}" } },
            }
            p { id: "impact-current-official", {t.get(current_official_text(current.official.as_ref())).into_owned()} }
            InAppLink { class: "link-control".to_owned(), href: anchor_path(&topic_id, "decision", Area::Impact), "{t.get(Msg::OpenDecisionAndConsensus)}" }
        }
    }
}

/// One source event: cause, then what it affects. Empty parts render
/// nothing, not even their heading. `hidden` is the count of the sources
/// each claim cites that the viewer cannot open.
#[component]
fn ChangeRow(
    topic_id: Uuid,
    change: ImpactChangeWire,
    topic_version: u64,
    hidden: Rc<BTreeMap<Uuid, usize>>,
) -> Element {
    let t = use_text();
    let id = format!("impact-change-v{}", change.topic_version);
    let v = change.topic_version;
    let topic = topic_id.to_string();
    rsx! {
        li { id: "{id}", "data-change-kinds": "{kinds_attr(&change.kinds)}", class: "impact-review__change", tabindex: "-1",
            h2 { class: "type-heading", {t.get(heading(&change)).into_owned()} }
            ul { id: "{id}-causes", class: "impact-review__causes", for (index, cause) in change.causes.iter().enumerate() { li { key: "{index}", "{cause}" } } }
            if let Some(reason) = &change.reason {
                p { id: "{id}-reason", class: "impact-review__reason", {t.get(Msg::ChangeReasonLine { reason: reason.clone() }).into_owned()} }
            }
            if let Some(by) = &change.changed_by {
                p { id: "{id}-by", {t.get(Msg::ChangedByLine { by: by.clone(), at: utc(change.recorded_at_micros) }).into_owned()} }
            }
            if let Some(n) = change.scope_objection {
                p { a { class: "link-control", href: "#impact-scope-objection-{n}", "{t.get(Msg::OpenParticipationObjection)}" } }
            }
            if let Some(material_id) = change.material_id {
                p {
                    InAppLink { class: "link-control".to_owned(), href: anchor_path(&topic, &format!("material-{material_id}"), Area::Impact), exploration: true, "{t.get(Msg::OpenSourceInWorkbench)}" }
                }
            }
            if let Some(statement) = &change.client_statement {
                ClientStatementPart { topic_id, id: id.clone(), statement: statement.clone() }
            }
            if let Some(review) = &change.client_review {
                ClientReviewPart { topic_id, id: id.clone(), review: review.clone() }
            }
            if let Some(correction) = &change.concept_correction {
                div { id: "{id}-concept-correction",
                    p { "{t.get(Msg::ConceptCorrectionHeading)}" }
                    p { id: "{id}-concept-correction-meaning",
                        {t.get(Msg::ConceptCorrectionMeaning { concept: correction.concept, meaning: correction.meaning, previous: correction.previous_version, version: correction.version }).into_owned()}
                    }
                    if !correction.statements.is_empty() {
                        ul { id: "{id}-concept-correction-statements",
                            for statement in correction.statements.iter() {
                                li { key: "{statement.statement}-{statement.version}",
                                    {t.get(Msg::CorrectedStatementLine { statement: statement.statement, version: statement.version }).into_owned()}
                                }
                            }
                        }
                    }
                    if !correction.dependent_meanings.is_empty() {
                        ul { id: "{id}-concept-correction-dependents",
                            for dependent in correction.dependent_meanings.iter() {
                                li { key: "{dependent.concept}-{dependent.meaning}",
                                    {t.get(Msg::DependentMeaningLine { concept: dependent.concept, meaning: dependent.meaning }).into_owned()}
                                }
                            }
                        }
                    }
                    a { id: "{id}-concept-correction-open", class: "link-control", href: "{crate::concept::meaning_href(topic_id, correction.meaning)}", "{t.get(Msg::OpenConceptLink)}" }
                }
            }
            if !change.claims.is_empty() {
                h3 { class: "impact-review__part", "{t.get(Msg::AffectedClaimsHeading)}" }
                ul { id: "{id}-claims",
                    for claim in change.claims.iter() {
                        AffectedClaim { key: "{claim.claim_id}", topic_id, claim: claim.clone(), hidden: hidden.get(&claim.claim_id).copied().unwrap_or(0) }
                    }
                }
            }
            if !change.objections.is_empty() {
                h3 { class: "impact-review__part", "{t.get(Msg::ObjectionsOnClaimsHeading)}" }
                ul { id: "{id}-objections",
                    for (index, objection) in change.objections.iter().enumerate() {
                        li { key: "{index}", "data-objection-status": status_attr(objection.status),
                            {t.get(objection_text(t, objection)).into_owned()}
                            if let Some(resolution) = &objection.resolution { p { {t.get(resolution_text(t, resolution)).into_owned()} } }
                            if objection.made_this_change { p { "{t.get(Msg::ObjectionMadeThisChange)}" } }
                        }
                    }
                }
            }
            if let Some(understanding) = &change.my_understanding {
                h3 { class: "impact-review__part", "{t.get(Msg::YourUnderstandingHeading)}" }
                p { id: "{id}-my-understanding", {t.get(understanding_text(t, understanding, topic_version)).into_owned()} }
                p {
                    InAppLink { class: "link-control".to_owned(), href: anchor_path(&topic, "understanding", Area::Impact), "{t.get(Msg::OpenUnderstandingAndStance)}" }
                }
            }
            if let Some(decision) = &change.decision {
                h3 { class: "impact-review__part", "{t.get(Msg::ImpactDecisionHeading)}" }
                div { id: "{id}-decision",
                    p { id: "{id}-decision-impact", {t.get(decision_impact_text(decision, v)).into_owned()} }
                    if decision.determined && !decision.premise_changes.is_empty() {
                        ul { for (index, text) in decision.premise_changes.iter().enumerate() { li { key: "{index}", "{text}" } } }
                    }
                    if decision.determined && decision.chain.len() >= 2 {
                        p { {t.get(chain_line(&decision.chain)).into_owned()} }
                    }
                    p { id: "{id}-past-agreement", {t.get(past_agreement_text(&decision.before)).into_owned()} }
                    if let Some(line) = agreed_by(&decision.before) { p { {t.get(line).into_owned()} } }
                }
            }
            if let Some(official) = &change.official {
                h3 { class: "impact-review__part", "{t.get(Msg::OfficialContentHeading)}" }
                ul { id: "{id}-official",
                    li { id: "{id}-official-{official.official_version}", "data-official-state": if official.current { "current" } else { "past" },
                        for (index, line) in official_lines(official).into_iter().enumerate() { p { key: "{index}", {t.get(line).into_owned()} } }
                        if let Some(reconsideration) = official.reconsideration {
                            p { id: "{id}-official-{official.official_version}-reconsideration", {t.get(reconsideration_text(reconsideration)).into_owned()} }
                        }
                    }
                }
            }
            if !change.executions.is_empty() {
                h3 { class: "impact-review__part", "{t.get(Msg::ExecutionsHeading)}" }
                p { "{t.get(Msg::ImpactExecutionsSeparate)}" }
                ul { id: "{id}-executions",
                    for execution in change.executions.iter() {
                        li { key: "{execution.number}", id: "{id}-execution-{execution.number}", "data-execution-state": state_attr(execution.state),
                            p { {t.get(Msg::ExecutionTitle { number: execution.number, name: execution.name.clone() }).into_owned()} }
                            p { "{t.get(state_text(execution.state))}" }
                            if let Some(line) = request_text(execution) {
                                p { id: "{id}-execution-{execution.number}-request", {t.get(line).into_owned()} }
                            }
                            p { "{t.get(reversibility_text(execution.reversibility))}" }
                            for (index, line) in judgment_lines(t, execution).into_iter().enumerate() { p { key: "{index}", {t.get(line).into_owned()} } }
                            if execution.completed { p { "{t.get(Msg::ProgressCompleted)}" } }
                            p { {t.get(Msg::AssigneeLine { assignee: execution.assignee.clone() }).into_owned()} }
                            a { class: "link-control", href: "#execution-{execution.number}", "{t.get(Msg::OpenTheExecution)}" }
                        }
                    }
                }
            }
            if !change.artifacts.is_empty() {
                h3 { class: "impact-review__part", "{t.get(Msg::LinkedArtifactsHeading)}" }
                ul { id: "{id}-artifacts",
                    for artifact in change.artifacts.iter() {
                        li { key: "{artifact.number}",
                            span { "{t.get(Msg::RecordedArtifactImpact)}" }
                            " "
                            span { {t.get(Msg::LinkedArtifactAffected { number: artifact.number, version: u64::from(artifact.artifact_version) }).into_owned()} }
                            " "
                            span { "{t.get(Msg::AffectedPartUndetermined)}" }
                        }
                    }
                }
            }
            if !change.generated_drafts.is_empty() {
                h3 { class: "impact-review__part", "{t.get(Msg::GeneratedDraftsHeading)}" }
                GeneratedDraftList { topic_id, id: id.clone(), drafts: change.generated_drafts.clone() }
            }
            if !change.people.is_empty() {
                h3 { class: "impact-review__part", "{t.get(Msg::AffectedPeopleHeading)}" }
                ul { id: "{id}-people",
                    for person in change.people.iter() { li { key: "{person.handle}", "{person_text(t, person, v)}" } }
                }
            }
        }
    }
}

/// An affected claim as a claim-record row: the claim, its state and role in
/// this change and whether it needs review, the way to it in the evidence
/// area (which shows it only in the exploration view, so the link turns that
/// view on), and the count of the sources it cites that the viewer cannot
/// open — counted, never named.
#[component]
fn AffectedClaim(topic_id: Uuid, claim: ImpactClaimWire, hidden: usize) -> Element {
    let t = use_text();
    let href = anchor_path(
        &topic_id.to_string(),
        &format!("claim-{}", claim.claim_id),
        Area::Impact,
    );
    rsx! {
        li { class: "claim-record", "data-component": "claim-record", "data-claim-role": role_attr(claim.role),
            p { class: "claim-record__row",
                "{claim_text(t, &claim)} "
                InAppLink { class: "link-control".to_owned(), href, exploration: true, "{t.get(Msg::OpenClaim)}" }
            }
            if hidden > 0 {
                p { class: "claim-record__row", {t.get(Msg::CitedSourcesHidden { sources: hidden }).into_owned()} }
            }
        }
    }
}

/// A client statement that is a row's cause, as it was recorded, with its
/// earlier wording or the statement it superseded and what it marked.
#[component]
fn ClientStatementPart(
    topic_id: Uuid,
    id: String,
    statement: ImpactClientStatementWire,
) -> Element {
    let t = use_text();
    rsx! {
        div { id: "{id}-client-statement",
            p { "{crate::client_relay::statement_label(statement.kind)}" }
            blockquote { id: "{id}-client-quote", class: "pre-wrap", "{statement.quote}" }
            p { id: "{id}-client-source",
                {t.get(Msg::ClientSaidBy { speaker: statement.speaker.clone(), channel: crate::client_relay::channel_text(&statement.channel).to_owned(), date: utc_date(statement.source_time_micros) }).into_owned()}
            }
            p { id: "{id}-client-recorder",
                {t.get(Msg::ClientRecordedBy { recorder: statement.recorder.clone(), topic_version: statement.topic_version, at: utc(statement.recorded_at_micros) }).into_owned()}
            }
            match &statement.revision {
                None => rsx! {},
                Some(ImpactClientRevisionWire::Corrected { version: _, reason, corrected_by, corrected_at_micros, previous }) => rsx! {
                    p { id: "{id}-client-correction",
                        {t.get(Msg::ClientCorrectedBy { by: corrected_by.clone(), at: utc(*corrected_at_micros), reason: reason.clone() }).into_owned()}
                    }
                    p { {t.get(Msg::ClientEarlierWording { version: previous.version }).into_owned()} }
                    blockquote { id: "{id}-client-previous-quote", class: "pre-wrap", "{previous.quote}" }
                    p { id: "{id}-client-previous-source",
                        {t.get(Msg::ClientSaidBy { speaker: previous.speaker.clone(), channel: crate::client_relay::channel_text(&previous.channel).to_owned(), date: utc_date(previous.source_time_micros) }).into_owned()}
                    }
                },
                Some(ImpactClientRevisionWire::Supersedes { statement: earlier, previous }) => rsx! {
                    p { id: "{id}-client-supersedes", {t.get(Msg::ClientSupersedes { statement: *earlier }).into_owned()} }
                    blockquote { id: "{id}-client-previous-quote", class: "pre-wrap", "{previous.quote}" }
                    p { id: "{id}-client-previous-source",
                        {t.get(Msg::ClientSaidBy { speaker: previous.speaker.clone(), channel: crate::client_relay::channel_text(&previous.channel).to_owned(), date: utc_date(previous.source_time_micros) }).into_owned()}
                    }
                    p { a { class: "link-control", href: "{crate::client_relay::client_statement_href(topic_id, *earlier)}", {t.get(Msg::OpenStatementN { statement: *earlier }).into_owned()} } }
                },
            }
            if !statement.targets.is_empty() {
                h3 { class: "impact-review__part", "{t.get(Msg::MarkedAsChangedHeading)}" }
                ul { id: "{id}-client-targets",
                    for (index, target) in statement.targets.iter().enumerate() { li { key: "{index}", "{crate::client_relay::target_text(target)}" } }
                }
            }
            p { a { class: "link-control", href: "{crate::client_relay::client_statement_href(topic_id, statement.statement)}", "{t.get(Msg::OpenTheClientStatement)}" } }
        }
    }
}

/// A client's review response that is a row's cause, verbatim, with what it
/// marked.
#[component]
fn ClientReviewPart(topic_id: Uuid, id: String, review: ImpactClientReviewWire) -> Element {
    let t = use_text();
    rsx! {
        div { id: "{id}-client-review",
            p { "{t.get(Msg::ClientReviewResponse)}" }
            p { id: "{id}-client-review-outcome", "{crate::client_relay::outcome_label(review.outcome, review.official_version)}" }
            blockquote { id: "{id}-client-review-quote", class: "pre-wrap", "{review.quote}" }
            p { id: "{id}-client-review-source",
                {t.get(Msg::ClientSaidBy { speaker: review.speaker.clone(), channel: crate::client_relay::channel_text(&review.channel).to_owned(), date: utc_date(review.source_time_micros) }).into_owned()}
            }
            p { id: "{id}-client-review-recorder",
                {t.get(Msg::ClientRecordedBy { recorder: review.recorder.clone(), topic_version: review.topic_version, at: utc(review.recorded_at_micros) }).into_owned()}
            }
            h3 { class: "impact-review__part", "{t.get(Msg::MarkedAsChangedHeading)}" }
            ul { id: "{id}-client-review-targets",
                for (index, target) in review.targets.iter().enumerate() { li { key: "{index}", "{crate::client_relay::target_text(target)}" } }
            }
            p { a { class: "link-control", href: "{crate::client_relay::client_relay_href(topic_id)}#client-review-{review.review}", "{t.get(Msg::OpenTheClientResponse)}" } }
        }
    }
}

/// The generated draft parts a recorded change reaches, each with its draft,
/// its part (or `Affected part: undetermined`), its cause and a link to the
/// draft. Impact rows and concept correction impacts share it; `id` names the
/// list (`{id}-generated-drafts`) and each part.
#[component]
pub(crate) fn GeneratedDraftList(
    topic_id: Uuid,
    id: String,
    drafts: Vec<ideapot_wire::ArtifactImpactWire>,
) -> Element {
    let t = use_text();
    rsx! {
        ul { id: "{id}-generated-drafts",
            for (index, draft) in drafts.iter().enumerate() {
                li { key: "{index}", id: "{id}-generated-draft-{crate::artifacts::draft_slug(&draft.kind, draft.draft_version)}-{crate::artifacts::part_slug(draft.part.as_deref())}", "data-impact-part": if draft.part.is_some() { "determined" } else { "undetermined" },
                    p { {t.get(Msg::GeneratedDraftTitle { kind: draft.kind.clone(), version: draft.draft_version }).into_owned()} }
                    p { "{crate::artifacts::impact_part_text(draft)}" }
                    p { "{crate::artifacts::impact_cause_text(draft)}" }
                    a { class: "link-control", href: "/topics/{topic_id}/artifacts#{crate::artifacts::draft_id(&draft.kind, draft.draft_version)}", "{t.get(Msg::OpenTheArtifactDraft)}" }
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
