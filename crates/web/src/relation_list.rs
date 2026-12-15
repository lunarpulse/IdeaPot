// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The concepts screen (S-06), the topic frame's fifth screen, as a
//! relation-list: a summary first (what the read holds, in counts and the
//! corrections that reached the decision or need a claim review), then the
//! concept records (each meaning's current version with what its correction
//! reached; earlier versions on demand), then the relations and links as
//! sentences whose direction is written in words, ending in links to the
//! meanings they join.
//!
//! The read is the frame's ([`use_concepts_read`]): it starts the first time
//! this screen opens and then lives with the frame, so a later confirmation,
//! an explicit read again or a refusal is seen after the screen is left. A
//! refusal is the frame's one refusal screen; nothing here compares the
//! server's words. A read that failed to refresh keeps the last one but shows
//! no material source title and no candidate ([`without_sources`]).
//!
//! Everything comes from the authorized concepts read, which names records by
//! their public numbers only: no record identifier reaches the page. A link
//! or source the viewer may not see is absent (no count, no placeholder), and
//! the summary counts only what the read holds.

use std::future::Future;
use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::concept::*;
use ideapot_wire::{ImpactClaimReviewWire, ImpactReconsiderationWire};

use crate::claim_record::LinkedClaim;
use crate::concept_forms::ChangeRead;
use crate::context_header::TopicContext;
use crate::controls::{
    ActionControl, ActionKind, DetailDisclosure, EmptyState, FeedbackMessage, Tone,
};
use crate::form::LandingReads;
use crate::i18n::{use_text, Msg, Text};
use crate::topic_frame::{
    use_hydrated, use_panel_read_while, ConceptsSnapshot, FrameLatch, FrameRead, PanelRead,
    ReadTriggers, TopicFrameState,
};
use crate::topic_links::{area_path, InAppLink};
use crate::workspace_nav::Area;

// ── The frame's read ───────────────────────────────────────────────────────

/// The frame's concepts read: it starts the first time the concepts screen
/// opens (`active`) and then again with a confirmed S-06 command
/// (`revision`), the header's Read again (`reload`) and every live change of
/// [`crate::concept::WAKE_KINDS`]; a failed refresh keeps the last applied
/// read and a coded refusal (the bare `not found` included) drops it and
/// latches the frame.
pub(crate) fn use_concepts_read(
    topic_id: String,
    revision: Signal<u64>,
    reload: Signal<u64>,
    latch: Signal<FrameLatch>,
    active: Signal<bool>,
) -> PanelRead<ConceptsSnapshot> {
    use_concepts_read_from(
        topic_id,
        revision,
        reload,
        latch,
        active,
        crate::concept::read_concepts_reflected,
    )
}

/// [`use_concepts_read`] with the reflected read it makes (the tests stand in
/// for the server's).
pub(crate) fn use_concepts_read_from<F, Fut>(
    topic_id: String,
    revision: Signal<u64>,
    reload: Signal<u64>,
    latch: Signal<FrameLatch>,
    active: Signal<bool>,
    fetch: F,
) -> PanelRead<ConceptsSnapshot>
where
    F: Fn(String, Option<String>) -> Fut + Copy + 'static,
    Fut: Future<Output = Result<ideapot_wire::ReflectedReadWire<ConceptsWire>, ServerFnError>>
        + 'static,
{
    use_panel_read_while(
        FrameRead::Concepts,
        crate::concept::WAKE_KINDS,
        topic_id,
        ReadTriggers {
            revision,
            reload,
            active: Some(active),
        },
        latch,
        fetch,
    )
}

// ── What the read holds ────────────────────────────────────────────────────

/// The source candidates of one read: the snapshot they were numbered under,
/// the materials by candidate number and the statements by number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Candidates {
    pub(crate) snapshot: u64,
    pub(crate) materials: Rc<[ConceptMaterialCandidateWire]>,
    pub(crate) statements: Rc<[ConceptStatementCandidateWire]>,
}

impl Candidates {
    pub(crate) fn of(data: &ConceptsWire) -> Self {
        Self {
            snapshot: data.candidate_snapshot,
            materials: data.material_candidates.iter().cloned().collect(),
            statements: data.statement_candidates.iter().cloned().collect(),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.materials.is_empty() && self.statements.is_empty()
    }

    pub(crate) fn has_material(&self, handle: u64, version: u64) -> bool {
        self.materials
            .iter()
            .any(|material| material.handle == handle && material.version == version)
    }

    pub(crate) fn has_statement(&self, number: u64, version: u64) -> bool {
        self.statements
            .iter()
            .any(|statement| statement.statement == number && statement.version == version)
    }
}

/// What a read that failed to refresh shows of the sources: no material
/// source title, no candidate, until a read succeeds. Terms, meanings,
/// relations, links, conditions, reasons, the statements' numbers and the
/// shared link target candidates stay; the material sources of every meaning,
/// relation and link version go, and so do the generated draft parts a
/// correction reached (the viewer may have lost those drafts): a correction
/// that listed some says they could not be assessed instead.
pub(crate) fn without_sources(data: &ConceptsWire) -> ConceptsWire {
    let statements_only = |sources: &mut Vec<ConceptSourceWire>| {
        sources.retain(|source| source.kind == ConceptSourceKindWire::Statement)
    };
    let mut shown = data.clone();
    shown.material_candidates.clear();
    shown.statement_candidates.clear();
    for concept in &mut shown.concepts {
        for meaning in &mut concept.meanings {
            for version in std::iter::once(&mut meaning.current).chain(meaning.previous.iter_mut())
            {
                statements_only(&mut version.sources);
                if let Some(impact) = &mut version.correction_impact {
                    if !impact.generated_drafts.is_empty() {
                        impact.generated_drafts.clear();
                        impact.generated_drafts_unavailable = true;
                    }
                }
            }
        }
    }
    for relation in &mut shown.relations {
        for version in std::iter::once(&mut relation.current).chain(relation.previous.iter_mut()) {
            statements_only(&mut version.sources);
        }
    }
    for link in &mut shown.links {
        for version in std::iter::once(&mut link.current).chain(link.previous.iter_mut()) {
            statements_only(&mut version.sources);
        }
    }
    shown
}

// ── The summary ────────────────────────────────────────────────────────────

/// How many relations are in force, how many of those carry a condition and
/// how many were retracted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct RelationCounts {
    pub(crate) active: usize,
    pub(crate) conditional: usize,
    pub(crate) retracted: usize,
}

/// A meaning whose current version's correction reached the decision or
/// left linked claims that need a review, with the anchor of its recorded
/// change on the impact screen, if it has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CorrectionLine {
    pub(crate) concept: u64,
    pub(crate) meaning: u64,
    pub(crate) reached: bool,
    pub(crate) claims: usize,
    pub(crate) anchor: Option<String>,
}

/// What the summary says, counted from the read alone (a link or source the
/// viewer may not see is in no count).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Summary {
    pub(crate) concepts: usize,
    pub(crate) meanings: usize,
    /// The concepts with more than one meaning: number, term, meanings.
    pub(crate) several: Vec<(u64, String, usize)>,
    pub(crate) relations: RelationCounts,
    /// The links in force.
    pub(crate) links: usize,
    pub(crate) corrections: Vec<CorrectionLine>,
}

pub(crate) fn summary_of(data: &ConceptsWire) -> Summary {
    let mut relations = RelationCounts::default();
    for relation in &data.relations {
        if relation.retracted.is_some() {
            relations.retracted += 1;
        } else {
            relations.active += 1;
            if relation.current.condition.is_some() {
                relations.conditional += 1;
            }
        }
    }
    let corrections = data
        .concepts
        .iter()
        .flat_map(|concept| {
            concept.meanings.iter().filter_map(move |meaning| {
                let impact = meaning.current.correction_impact.as_ref()?;
                let reached = impact.decision == CorrectionDecisionWire::Reached;
                let claims = impact
                    .claims
                    .iter()
                    .filter(|claim| claim.review == ImpactClaimReviewWire::ReviewNeeded)
                    .count();
                (reached || claims > 0).then(|| CorrectionLine {
                    concept: concept.concept,
                    meaning: meaning.meaning,
                    reached,
                    claims,
                    anchor: impact.change_anchor.clone(),
                })
            })
        })
        .collect();
    Summary {
        concepts: data.concepts.len(),
        meanings: data
            .concepts
            .iter()
            .map(|concept| concept.meanings.len())
            .sum(),
        several: data
            .concepts
            .iter()
            .filter(|concept| concept.meanings.len() > 1)
            .map(|concept| {
                (
                    concept.concept,
                    concept.term.clone(),
                    concept.meanings.len(),
                )
            })
            .collect(),
        relations,
        links: data
            .links
            .iter()
            .filter(|link| link.retracted.is_none())
            .count(),
        corrections,
    }
}

impl CorrectionLine {
    fn text(&self) -> Msg {
        if self.reached {
            Msg::CorrectionReachedLine {
                concept: self.concept,
                meaning: self.meaning,
            }
        } else {
            Msg::CorrectionReviewLine {
                concept: self.concept,
                meaning: self.meaning,
                claims: self.claims,
            }
        }
    }
}

// ── Words ──────────────────────────────────────────────────────────────────

/// One shown source: a statement by its number, a material by its title, both
/// with the version the recorder cited and, when it moved on, the version it
/// has now. A material's candidate number is never shown.
pub(crate) fn source_text(t: Text, source: &ConceptSourceWire) -> String {
    let what = match (source.kind, source.title.as_deref()) {
        (ConceptSourceKindWire::Statement, _) => t.get(Msg::SourceStatement {
            number: source.handle,
        }),
        (ConceptSourceKindWire::Material, Some(title)) => t.get(Msg::SourceMaterial {
            title: title.to_owned(),
        }),
        (ConceptSourceKindWire::Material, None) => t.get(Msg::SourceUnavailable),
    }
    .into_owned();
    let line = if source.current_version == source.version {
        Msg::SourceAtVersion {
            what,
            version: source.version,
        }
    } else {
        Msg::SourceNow {
            what,
            version: source.version,
            current: source.current_version,
        }
    };
    t.get(line).into_owned()
}

/// The status of a confirmed correction: it says that the linked decision
/// context changed only when the read shows the exact version the command
/// recorded (`recorded`) with an impact that reaches the decision and a
/// recorded change on S-09.
pub(crate) fn corrected_text(
    meaning: &MeaningWire,
    concept: u64,
    recorded: &ConceptResultWire,
) -> Msg {
    let reached = recorded.concept == concept
        && recorded.meaning == meaning.meaning
        && std::iter::once(&meaning.current)
            .chain(meaning.previous.iter())
            .filter(|version| version.version == recorded.version)
            .filter_map(|version| version.correction_impact.as_ref())
            .any(|impact| {
                impact.decision == CorrectionDecisionWire::Reached && impact.change_anchor.is_some()
            });
    if reached {
        Msg::OutcomeMeaningCorrectedDecision
    } else {
        Msg::OutcomeMeaningCorrected
    }
}

/// Whether a correction's recorded links reached a claim, the decision
/// wording, the official record or a client statement.
fn impact_has_links(impact: &CorrectionImpactWire) -> bool {
    !(impact.claims.is_empty()
        && impact.wordings.is_empty()
        && impact.officials.is_empty()
        && impact.statements.is_empty())
}

fn decision_attr(decision: CorrectionDecisionWire) -> &'static str {
    match decision {
        CorrectionDecisionWire::Reached => "reached",
        CorrectionDecisionWire::Undetermined => "undetermined",
        CorrectionDecisionWire::NotReached => "not_reached",
    }
}

/// The decision line of a correction whose recorded links reached
/// something; a correction without links says so in its own sentence.
fn decision_text(decision: CorrectionDecisionWire) -> Msg {
    match decision {
        CorrectionDecisionWire::Reached => Msg::DecisionImpactReached,
        CorrectionDecisionWire::Undetermined => Msg::DecisionImpactUndetermined,
        CorrectionDecisionWire::NotReached => Msg::DecisionImpactNotReached,
    }
}

fn claim_review_attr(review: ImpactClaimReviewWire) -> &'static str {
    match review {
        ImpactClaimReviewWire::ReviewNeeded => "review_needed",
        ImpactClaimReviewWire::ReviewedSince => "reviewed_since",
        ImpactClaimReviewWire::NotApplicable => "not_applicable",
    }
}

fn claim_review_text(review: ImpactClaimReviewWire) -> Option<Msg> {
    match review {
        ImpactClaimReviewWire::ReviewNeeded => Some(Msg::ClaimReviewNeeded),
        ImpactClaimReviewWire::ReviewedSince => Some(Msg::ClaimReviewedSince),
        ImpactClaimReviewWire::NotApplicable => None,
    }
}

fn reconsideration_text(reconsideration: ImpactReconsiderationWire) -> Msg {
    let number = reconsideration.reconsideration;
    if reconsideration.opened_by_this_change {
        Msg::OpenedReconsideration { number }
    } else {
        Msg::JoinedReconsideration { number }
    }
}

/// The relation types, in the order the forms offer them.
pub(crate) const TYPES: [RelationTypeWire; 3] = [
    RelationTypeWire::DependsOn,
    RelationTypeWire::Disputes,
    RelationTypeWire::RelatedTo,
];

pub(crate) fn type_label(relation_type: RelationTypeWire) -> Msg {
    match relation_type {
        RelationTypeWire::DependsOn => Msg::TypeDependsOn,
        RelationTypeWire::Disputes => Msg::TypeDisputes,
        RelationTypeWire::RelatedTo => Msg::TypeRelatedTo,
    }
}

/// The words between the two ends of a relation's sentence; the direction
/// runs from the first end to the second.
fn type_verb(relation_type: RelationTypeWire) -> Msg {
    match relation_type {
        RelationTypeWire::DependsOn => Msg::RelationVerbDependsOn,
        RelationTypeWire::Disputes => Msg::RelationVerbDisputes,
        RelationTypeWire::RelatedTo => Msg::RelationVerbRelatedTo,
    }
}

/// A meaning end by its numbers and the term of its concept in the same read
/// (numbers only when the read has no such concept).
pub(crate) fn end_label(t: Text, end: &MeaningEndWire, concepts: &[ConceptWire]) -> String {
    let label = match concepts
        .iter()
        .find(|concept| concept.concept == end.concept)
    {
        Some(concept) => Msg::EndLabel {
            concept: end.concept,
            term: concept.term.clone(),
            meaning: end.meaning,
            version: end.version,
        },
        None => Msg::EndLabelBare {
            concept: end.concept,
            meaning: end.meaning,
            version: end.version,
        },
    };
    t.get(label).into_owned()
}

/// Every meaning of the read at its current version, the only ends a command
/// may name.
pub(crate) fn current_ends(concepts: &[ConceptWire]) -> Vec<MeaningEndWire> {
    concepts
        .iter()
        .flat_map(|concept| {
            concept.meanings.iter().map(move |meaning| MeaningEndWire {
                concept: concept.concept,
                meaning: meaning.meaning,
                version: meaning.current.version,
            })
        })
        .collect()
}

pub(crate) fn selectable(end: &MeaningEndWire, concepts: &[ConceptWire]) -> bool {
    current_ends(concepts).contains(end)
}

/// Whether the read draws the meaning an end names (so the end links to it).
fn drawn(end: &MeaningEndWire, concepts: &[ConceptWire]) -> bool {
    concepts.iter().any(|concept| {
        concept.concept == end.concept
            && concept
                .meanings
                .iter()
                .any(|meaning| meaning.meaning == end.meaning)
    })
}

/// The kinds of link target, in the order the forms offer them.
pub(crate) const KINDS: [LinkTargetKindWire; 4] = [
    LinkTargetKindWire::Claim,
    LinkTargetKindWire::Decision,
    LinkTargetKindWire::Official,
    LinkTargetKindWire::Statement,
];

pub(crate) fn target_name(kind: LinkTargetKindWire, handle: u64) -> Msg {
    match kind {
        LinkTargetKindWire::Claim => Msg::TargetNameClaim { number: handle },
        LinkTargetKindWire::Decision => Msg::TargetNameDecision,
        LinkTargetKindWire::Official => Msg::TargetNameOfficial,
        LinkTargetKindWire::Statement => Msg::TargetNameStatement { number: handle },
    }
}

fn target_phrase(kind: LinkTargetKindWire, handle: u64) -> Msg {
    match kind {
        LinkTargetKindWire::Claim => Msg::TargetPhraseClaim { number: handle },
        LinkTargetKindWire::Decision => Msg::TargetPhraseDecision,
        LinkTargetKindWire::Official => Msg::TargetPhraseOfficial,
        LinkTargetKindWire::Statement => Msg::TargetPhraseStatement { number: handle },
    }
}

/// One line of at most 80 characters of a text, for an option.
pub(crate) fn excerpt(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() > 80 {
        format!("{}…", line.chars().take(80).collect::<String>())
    } else {
        line
    }
}

/// A labelled value: the label as the catalog says it, then the value as the
/// read gives it.
fn labelled(t: Text, label: Msg, value: &str) -> String {
    format!("{}: {value}", t.get(label))
}

/// `{Kind}: {text excerpt} · version {v}`, then a claim's state and condition
/// and any uncertainty or standing exactly as the read gives them, labelled,
/// never as a verified fact.
pub(crate) fn candidate_label(t: Text, candidate: &LinkTargetCandidateWire) -> String {
    let name = t
        .get(target_name(candidate.kind, candidate.handle))
        .into_owned();
    let head = match &candidate.text {
        Some(text) => Msg::CandidateLabel {
            name,
            text: excerpt(text),
            version: candidate.version,
        },
        None => Msg::CandidateLabelBare {
            name,
            version: candidate.version,
        },
    };
    let mut parts = vec![t.get(head).into_owned()];
    for (label, value) in [
        (Msg::ConceptClaimStateLabel, &candidate.epistemic_state),
        (Msg::ConditionLabel, &candidate.condition),
        (Msg::UncertaintyLabel, &candidate.uncertainty),
        (Msg::StandingLabel, &candidate.standing),
    ] {
        if let Some(value) = value {
            parts.push(labelled(t, label, &excerpt(value)));
        }
    }
    parts.join(" · ")
}

/// Where a link's target is read: the frame's area that holds a claim, the
/// decision wording or the official record (a router move), or the client
/// relay page for a statement (a document move).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Destination {
    Area(Area),
    ClientRelay,
}

/// Where a link's target is read and what the way there says. The areas and
/// the client relay page have no anchor for one claim, the decision, the
/// official record or one statement the read can name (it carries no
/// identifier), so the way goes to the area that holds it.
fn navigation(kind: LinkTargetKindWire, handle: u64) -> (Destination, Msg) {
    match kind {
        LinkTargetKindWire::Claim => (Destination::Area(Area::Evidence), Msg::OpenClaimsInTopic),
        LinkTargetKindWire::Decision => {
            (Destination::Area(Area::Decision), Msg::OpenDecisionInTopic)
        }
        LinkTargetKindWire::Official => {
            (Destination::Area(Area::Overview), Msg::OpenOfficialInTopic)
        }
        LinkTargetKindWire::Statement => (
            Destination::ClientRelay,
            Msg::OpenClientStatement { number: handle },
        ),
    }
}

/// Whether the way to a link's target has to show the exploration view: the
/// claims are drawn only there (the official view of the evidence screen
/// shows the official content instead). The decision wording (its panel is
/// the same in both views) and the official record (what the official view
/// shows) are seen in either, and a client statement is outside the frame.
fn shown_only_in_exploration(kind: LinkTargetKindWire) -> bool {
    match kind {
        LinkTargetKindWire::Claim => true,
        LinkTargetKindWire::Decision
        | LinkTargetKindWire::Official
        | LinkTargetKindWire::Statement => false,
    }
}

// ── The screen ─────────────────────────────────────────────────────────────

/// `/topics/:topic_id/concepts`, inside the topic frame. Its first mount
/// starts the frame's concepts read; until that read answers the screen says
/// it is loading, and a first read that failed says so with the way to read
/// again (later failures are the header's line, over the last read).
#[component]
pub(crate) fn ConceptsArea(topic_id: String) -> Element {
    let t = use_text();
    let state = use_context::<TopicFrameState>();
    let context = use_context::<TopicContext>();
    let hydrated = use_hydrated();
    let mut active = state.concepts_active;
    use_effect(move || {
        if !*active.peek() {
            active.set(true);
        }
    });
    // A document load or a router move to an address with a fragment.
    use_effect(crate::section_scroll::scroll_to_location_hash_when_drawn);
    let snapshot = state.concepts.snapshot();
    let failed = state.concepts.failed();
    let cursor = snapshot.as_ref().map(|snapshot| snapshot.cursor.clone());
    let topic = Uuid::parse_str(&topic_id).unwrap_or_default();
    rsx! {
        section {
            id: "concepts",
            class: "section stack",
            "data-area": "concepts",
            "aria-labelledby": "concepts-heading",
            "data-hydrated": "{hydrated}",
            "data-reflected-cursor": cursor,
            h2 { id: "concepts-heading", class: "type-heading", "{t.get(Msg::ConceptsHeading)}" }
            p { id: "concepts-description", class: "type-body", "{t.get(Msg::ConceptsDescription)}" }
            if let Some(snapshot) = snapshot {
                RelationList { topic_id: topic, snapshot, failed }
            } else if failed {
                div { class: "stack-tight",
                    FeedbackMessage {
                        id: "concepts-failed",
                        tone: Tone::Error,
                        text: t.get(Msg::TopicContentFailed).into_owned(),
                    }
                    ActionControl {
                        id: "concepts-read-again-first",
                        stays_in_simple: true,
                        label: t.get(Msg::ReadAgain).into_owned(),
                        kind: ActionKind::Secondary,
                        onclick: move |_| {
                            let mut read_again = context.read_again;
                            read_again += 1;
                        },
                    }
                }
            } else {
                p { role: "status", class: "type-meta", "{t.get(Msg::ConceptsLoading)}" }
            }
        }
    }
}

/// The relation-list of one applied read: the summary (or, for a topic
/// without concepts, the empty state), the note on conditions, the creation,
/// the concept records and the relations and links. The nine forms are the
/// frame's: a confirmation reads again there.
#[component]
fn RelationList(topic_id: Uuid, snapshot: Rc<ConceptsSnapshot>, failed: bool) -> Element {
    let t = use_text();
    let data = if failed {
        Rc::new(without_sources(&snapshot.data))
    } else {
        snapshot.data.clone()
    };
    let reload = snapshot.reload;
    let candidates = Candidates::of(&data);
    let reads = crate::concept_forms::concept_reads(data.clone());
    // <12.29> Whether any correction on this screen names a decision wording
    // version; the screen then carries one wording gloss ahead of them all.
    let names_a_wording = data.concepts.iter().any(|concept| {
        concept.meanings.iter().any(|meaning| {
            std::iter::once(&meaning.current)
                .chain(meaning.previous.iter())
                .any(|version| {
                    version
                        .correction_impact
                        .as_ref()
                        .is_some_and(|impact| !impact.wordings.is_empty())
                })
        })
    });
    rsx! {
        div { class: "relation-list", "data-component": "relation-list",
            if data.concepts.is_empty() {
                EmptyState { text: t.get(Msg::NoConcepts).into_owned() }
            } else {
                ConceptsSummary { topic_id: topic_id.to_string(), summary: summary_of(&data) }
            }
            p { id: "relations-links-note", class: "type-meta", "{t.get(Msg::RelationsNote)}" }
            crate::concept_forms::CreateConceptForm {
                topic_id,
                candidates: candidates.clone(),
                reads: reads.clone(),
                reload_generation: reload,
            }
            if names_a_wording {
                p { class: "type-meta", "data-gloss": "wording", "{t.get(Msg::WordingVersionGloss)}" }
            }
            if !data.concepts.is_empty() {
                ol { id: "concept-list", class: "item-list", "aria-label": "{t.get(Msg::AreaConcepts)}",
                    for concept in data.concepts.iter() {
                        ConceptRecord {
                            key: "{concept.concept}",
                            topic_id,
                            concept: concept.clone(),
                            candidates: candidates.clone(),
                            reads: reads.clone(),
                            reload,
                        }
                    }
                }
            }
            RelationsSection { topic_id, data: data.clone(), fresh: !failed, reads, reload }
        }
    }
}

/// What the read holds, first: the counts, each concept with several
/// meanings (to its record), the relations in force (to the relations) and
/// the links, then each meaning whose correction reached the decision or left
/// claims to review, with the way to its recorded change.
#[component]
fn ConceptsSummary(topic_id: String, summary: Summary) -> Element {
    let t = use_text();
    let relations = summary.relations;
    let has_relations = relations.active + relations.retracted > 0;
    let impact = crate::impact::impact_href(&topic_id);
    rsx! {
        section { id: "concepts-summary", class: "relation-list__summary", "aria-labelledby": "concepts-summary-heading",
            h3 { id: "concepts-summary-heading", class: "type-label", "{t.get(Msg::ConceptsSummaryHeading)}" }
            p { id: "concepts-summary-count",
                {t.get(Msg::ConceptsCount { concepts: summary.concepts, meanings: summary.meanings }).into_owned()}
            }
            for (concept , term , count) in summary.several.iter().cloned() {
                p { key: "{concept}",
                    a { class: "link-control", href: "#concept-{concept}",
                        {t.get(Msg::ConceptSeveralMeanings { term, count }).into_owned()}
                    }
                }
            }
            if has_relations {
                p {
                    id: "concepts-summary-relations",
                    class: (relations.conditional > 0).then_some("relation-list__condition"),
                    a { class: "link-control", href: "#relations-links-heading",
                        {t.get(Msg::RelationsCount { active: relations.active, conditional: relations.conditional, retracted: relations.retracted }).into_owned()}
                    }
                }
            }
            if summary.links > 0 {
                p { id: "concepts-summary-links",
                    {t.get(Msg::LinksCount { links: summary.links }).into_owned()}
                }
            }
            for line in summary.corrections.iter().cloned() {
                p {
                    key: "{line.meaning}",
                    id: "concepts-summary-meaning-{line.meaning}",
                    class: line.reached.then_some("relation-list__impact"),
                    {t.get(line.text()).into_owned()}
                    if let Some(anchor) = &line.anchor {
                        " "
                        InAppLink { class: "link-control".to_owned(), href: "{impact}#{anchor}", "{t.get(Msg::ReviewImpact)}" }
                    }
                }
            }
        }
    }
}

/// One concept: its term and recorder, each of its meanings and the form that
/// adds a new independent meaning.
#[component]
fn ConceptRecord(
    topic_id: Uuid,
    concept: ConceptWire,
    candidates: Candidates,
    reads: LandingReads,
    reload: u64,
) -> Element {
    let t = use_text();
    let number = concept.concept;
    let meanings = t.get(Msg::MeaningsOf { number }).into_owned();
    rsx! {
        li { id: "concept-{number}", class: "concept-record", tabindex: "-1",
            h3 { class: "type-heading",
                {t.get(Msg::ConceptHeading { number, term: concept.term.clone() }).into_owned()}
            }
            p { class: "type-meta",
                {t.get(Msg::RecordedBy { handle: concept.recorded_by.clone() }).into_owned()}
            }
            ol { id: "concept-{number}-meanings", class: "item-list", "aria-label": "{meanings}",
                for meaning in concept.meanings.iter() {
                    MeaningRecord {
                        key: "{meaning.meaning}",
                        topic_id,
                        concept: number,
                        meaning: meaning.clone(),
                        candidates: candidates.clone(),
                        reads: reads.clone(),
                        reload,
                    }
                }
            }
            crate::concept_forms::AddMeaningForm {
                topic_id,
                concept: number,
                candidates,
                reads,
                reload_generation: reload,
            }
        }
    }
}

/// One meaning: its current version with what its correction reached, its
/// earlier versions newest first on demand, and the form that corrects it.
#[component]
fn MeaningRecord(
    topic_id: Uuid,
    concept: u64,
    meaning: MeaningWire,
    candidates: Candidates,
    reads: LandingReads,
    reload: u64,
) -> Element {
    let t = use_text();
    let number = meaning.meaning;
    let version = meaning.current.version;
    let previous = t.get(Msg::PreviousVersions).into_owned();
    rsx! {
        li { id: "meaning-{number}", class: "concept-record__meaning", tabindex: "-1",
            h4 { class: "type-label", {t.get(Msg::MeaningHeading { number }).into_owned()} }
            VersionFacts { id: format!("meaning-{number}-current"), version: meaning.current.clone() }
            if let Some(impact) = meaning.current.correction_impact.clone() {
                CorrectionImpact { topic_id, id: format!("meaning-{number}-v{version}-impact"), impact }
            }
            if !meaning.previous.is_empty() {
                DetailDisclosure { id: format!("meaning-{number}-previous"), summary: previous.clone(),
                    ol { class: "item-list", "aria-label": "{previous}",
                        for earlier in meaning.previous.iter() {
                            li { key: "{earlier.version}", id: "meaning-{number}-v{earlier.version}", class: "item stack-tight",
                                VersionFacts { id: format!("meaning-{number}-v{}-record", earlier.version), version: earlier.clone() }
                                if let Some(impact) = earlier.correction_impact.clone() {
                                    CorrectionImpact { topic_id, id: format!("meaning-{number}-v{}-impact", earlier.version), impact }
                                }
                            }
                        }
                    }
                }
            }
            crate::concept_forms::CorrectMeaningForm {
                topic_id,
                concept,
                meaning: meaning.clone(),
                candidates,
                reads,
                reload_generation: reload,
            }
        }
    }
}

/// The sources block of a version; it renders only with a source the viewer
/// may use.
#[component]
fn SourcesFact(sources: Vec<ConceptSourceWire>) -> Element {
    let t = use_text();
    rsx! {
        if !sources.is_empty() {
            dt { "{t.get(Msg::SourcesLabel)}" }
            dd {
                ul {
                    for source in sources.iter() {
                        li { key: "{source.handle}-{source.version}-{source.title.is_some()}",
                            "{source_text(t, source)}"
                            // Only a viewer who can use the online material is told
                            // what citing it means; the flag is absent for anyone else.
                            if source.connector {
                                span { "data-component": "concept-online-source", " {t.get(Msg::CitesOnlineMaterialNote)}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One meaning version as labelled facts.
#[component]
fn VersionFacts(id: String, version: MeaningVersionWire) -> Element {
    let t = use_text();
    rsx! {
        dl { id: "{id}", class: "facts",
            dt { "{t.get(Msg::MeaningLabel)}" }
            dd { "{version.text}" }
            dt { "{t.get(Msg::VersionLabel)}" }
            dd { "{version.version}" }
            dt { "{t.get(Msg::RecordedByLabel)}" }
            dd { "{version.recorded_by}" }
            if let Some(reason) = &version.reason {
                dt { "{t.get(Msg::CorrectionReasonLabel)}" }
                dd { "{reason}" }
            }
            SourcesFact { sources: version.sources.clone() }
        }
    }
}

/// What the correction that recorded one version reached: the targets of the
/// links that were active just before it (claims as claim-records by the
/// claim numbers of this read), or the sentence that none did, the meanings
/// that depend on it, whether it reaches the decision, its reconsideration,
/// its recorded change on S-09 and the generated draft parts it reaches.
/// Nothing is named by an identifier.
#[component]
fn CorrectionImpact(topic_id: Uuid, id: String, impact: CorrectionImpactWire) -> Element {
    let t = use_text();
    let linked = impact_has_links(&impact);
    rsx! {
        section {
            id: "{id}",
            class: "item stack-tight",
            "data-correction-decision": decision_attr(impact.decision),
            "aria-labelledby": "{id}-heading",
            p { id: "{id}-heading", class: "type-label", "{t.get(Msg::CorrectionImpactHeading)}" }
            if linked {
                p { id: "{id}-links-label", "{t.get(Msg::ImpactLinksLabel)}" }
                ul { id: "{id}-links",
                    for claim in impact.claims.iter() {
                        li {
                            key: "claim-{claim.claim}",
                            id: "{id}-claim-{claim.claim}",
                            class: "claim-record",
                            "data-component": "claim-record",
                            "data-claim-review": claim_review_attr(claim.review),
                            p { class: "claim-record__row",
                                {t.get(Msg::LinkedClaim { number: claim.claim, version: claim.linked_version }).into_owned()}
                            }
                            p { class: "claim-record__row pre-wrap", "{claim.text}" }
                            if let Some(state) = &claim.epistemic_state {
                                p { class: "claim-record__row", "{labelled(t, Msg::ConceptClaimStateLabel, state)}" }
                            }
                            if let Some(condition) = &claim.condition {
                                p { class: "claim-record__row pre-wrap", "{labelled(t, Msg::ConditionLabel, condition)}" }
                            }
                            if let Some(review) = claim_review_text(claim.review) {
                                p { class: "claim-record__row", {t.get(review).into_owned()} }
                            }
                        }
                    }
                    for wording in impact.wordings.iter() {
                        li { key: "wording-{wording}",
                            {t.get(Msg::DecisionWordingV { version: *wording }).into_owned()}
                        }
                    }
                    for official in impact.officials.iter() {
                        li { key: "official-{official}",
                            {t.get(Msg::OfficialRecordV { version: *official }).into_owned()}
                        }
                    }
                    for statement in impact.statements.iter() {
                        li { key: "statement-{statement.statement}-{statement.version}",
                            {t.get(Msg::ClientStatementV { statement: statement.statement, version: statement.version }).into_owned()}
                        }
                    }
                }
            } else {
                p { id: "{id}-none", "{t.get(Msg::ImpactNoLinks)}" }
            }
            if !impact.dependent_meanings.is_empty() {
                ul { id: "{id}-dependents",
                    for dependent in impact.dependent_meanings.iter() {
                        li { key: "{dependent.concept}-{dependent.meaning}",
                            {t.get(Msg::DependentMeaning { concept: dependent.concept, meaning: dependent.meaning }).into_owned()}
                        }
                    }
                }
            }
            if linked {
                p { id: "{id}-decision", "{t.get(decision_text(impact.decision))}" }
            }
            if let Some(reconsideration) = impact.reconsideration {
                p { id: "{id}-reconsideration", "{t.get(reconsideration_text(reconsideration))}" }
            }
            if let Some(anchor) = &impact.change_anchor {
                InAppLink {
                    id: "{id}-change",
                    class: "link-control".to_owned(),
                    href: "{crate::impact::impact_href(topic_id)}#{anchor}",
                    "{t.get(Msg::OpenRecordedChange)}"
                }
            }
            if !impact.generated_drafts.is_empty() {
                p { class: "type-label", "{t.get(Msg::GeneratedDraftsHeading)}" }
                crate::impact_review::GeneratedDraftList { topic_id, id: id.clone(), drafts: impact.generated_drafts.clone() }
            }
            if impact.generated_drafts_unavailable {
                p { id: "{id}-generated-drafts-unavailable", role: "status", "{t.get(Msg::GeneratedDraftsUnavailable)}" }
            }
        }
    }
}

/// The relations and links: the relations in relation-number order (retracted
/// ones included) or, after a read that succeeded, the sentence that there is
/// none; the form that records a relation; the links the viewer may see
/// (nothing at all when there is none); the form that links a meaning.
#[component]
fn RelationsSection(
    topic_id: Uuid,
    data: Rc<ConceptsWire>,
    fresh: bool,
    reads: LandingReads,
    reload: u64,
) -> Element {
    let t = use_text();
    let read = ChangeRead::of(&data);
    rsx! {
        section { id: "relations-links", class: "stack", "aria-labelledby": "relations-links-heading",
            h2 { id: "relations-links-heading", class: "type-heading", "{t.get(Msg::RelationsLinksHeading)}" }
            if data.relations.is_empty() {
                if fresh {
                    p { id: "relations-none", class: "type-body", "{t.get(Msg::NoRelations)}" }
                }
            } else {
                ol { id: "relation-list", class: "item-list", "aria-labelledby": "relations-links-heading",
                    for relation in data.relations.iter() {
                        RelationRow {
                            key: "{relation.relation}",
                            topic_id,
                            relation: relation.clone(),
                            read: read.clone(),
                            reads: reads.clone(),
                            reload,
                        }
                    }
                }
            }
            crate::concept_forms::RecordRelationForm {
                topic_id,
                read: read.clone(),
                reads: reads.clone(),
                reload_generation: reload,
            }
            // The list takes the focus of a recorded link the read cannot
            // tell from another new one (see `Landing::resolve`).
            if !data.links.is_empty() {
                ol { id: "link-list", class: "item-list focus-target", tabindex: "-1", "aria-labelledby": "relations-links-heading",
                    for link in data.links.iter() {
                        LinkRow {
                            key: "{link.link}",
                            topic_id,
                            link: link.clone(),
                            read: read.clone(),
                            reads: reads.clone(),
                            reload,
                        }
                    }
                }
            }
            crate::concept_forms::RecordLinkForm {
                topic_id,
                read: read.clone(),
                reads: reads.clone(),
                reload_generation: reload,
            }
        }
    }
}

/// One end of a relation or link sentence: the meaning's label, a link to it
/// on this screen when the read draws it.
#[component]
fn EndLink(end: MeaningEndWire, concepts: Rc<[ConceptWire]>) -> Element {
    let t = use_text();
    let label = end_label(t, &end, &concepts);
    rsx! {
        if drawn(&end, &concepts) {
            a { class: "link-control", href: "#meaning-{end.meaning}", "{label}" }
        } else {
            "{label}"
        }
    }
}

/// A relation version as one sentence with its direction in words, its two
/// ends linking to the meanings they name.
#[component]
fn RelationSentence(
    id: String,
    version: RelationVersionWire,
    concepts: Rc<[ConceptWire]>,
) -> Element {
    let t = use_text();
    let verb = t.get(type_verb(version.relation_type)).into_owned();
    rsx! {
        p { id: "{id}", class: "relation-list__sentence",
            EndLink { end: version.from, concepts: concepts.clone() }
            " {verb} "
            EndLink { end: version.to, concepts }
        }
    }
}

/// A condition as written, marked by a symbol and named in words; never a
/// verified fact.
#[component]
fn ConditionLine(condition: String) -> Element {
    let t = use_text();
    rsx! {
        p { class: "relation-list__condition pre-wrap", "{labelled(t, Msg::ConditionLabel, &condition)}" }
    }
}

/// One relation version: its sentence, its condition, then its labelled
/// facts.
#[component]
fn RelationVersion(
    id: String,
    version: RelationVersionWire,
    concepts: Rc<[ConceptWire]>,
) -> Element {
    let t = use_text();
    let kind = t.get(type_label(version.relation_type)).into_owned();
    let from = end_label(t, &version.from, &concepts);
    let to = end_label(t, &version.to, &concepts);
    rsx! {
        RelationSentence { id: format!("{id}-sentence"), version: version.clone(), concepts: concepts.clone() }
        if let Some(condition) = version.condition.clone() {
            ConditionLine { condition }
        }
        dl { id: "{id}", class: "facts",
            dt { "{t.get(Msg::RelationTypeLabel)}" }
            dd { "{kind}" }
            dt { "{t.get(Msg::FromMeaningLabel)}" }
            dd { "{from}" }
            dt { "{t.get(Msg::ToMeaningLabel)}" }
            dd { "{to}" }
            if let Some(condition) = &version.condition {
                dt { "{t.get(Msg::ConditionLabel)}" }
                dd { "{condition}" }
            }
            dt { "{t.get(Msg::VersionLabel)}" }
            dd { "{version.version}" }
            dt { "{t.get(Msg::RecordedByLabel)}" }
            dd { "{version.recorded_by}" }
            if let Some(reason) = &version.reason {
                dt { "{t.get(Msg::ChangeReasonLabel)}" }
                dd { "{reason}" }
            }
            SourcesFact { sources: version.sources.clone() }
        }
    }
}

/// Who retracted a relation or link, the version it closed and why: a named
/// state with its symbol, then the facts.
#[component]
fn Retraction(id: String, retraction: RetractionWire) -> Element {
    let t = use_text();
    rsx! {
        p { class: "relation-list__state--retracted", "{t.get(Msg::RetractedState)}" }
        dl { id: "{id}", class: "facts",
            dt { "{t.get(Msg::RetractedState)}" }
            dd {
                {t.get(Msg::RetractedBy { version: retraction.version, handle: retraction.recorded_by.clone() }).into_owned()}
            }
            dt { "{t.get(Msg::ChangeReasonLabel)}" }
            dd { "{retraction.reason}" }
        }
    }
}

/// One relation: its sentence and facts, its retraction, its earlier
/// versions newest first on demand and its correction and retraction forms.
#[component]
fn RelationRow(
    topic_id: Uuid,
    relation: RelationWire,
    read: ChangeRead,
    reads: LandingReads,
    reload: u64,
) -> Element {
    let t = use_text();
    let number = relation.relation;
    let previous = t.get(Msg::PreviousVersions).into_owned();
    let concepts = read.concepts.clone();
    rsx! {
        li { id: "relation-{number}", class: "relation-list__item", tabindex: "-1",
            h3 { class: "type-label", {t.get(Msg::RelationHeading { number }).into_owned()} }
            p { class: "type-meta",
                {t.get(Msg::RecordedBy { handle: relation.recorded_by.clone() }).into_owned()}
            }
            RelationVersion { id: format!("relation-{number}-current"), version: relation.current.clone(), concepts: concepts.clone() }
            if let Some(retraction) = relation.retracted.clone() {
                Retraction { id: format!("relation-{number}-retracted"), retraction }
            }
            if !relation.previous.is_empty() {
                DetailDisclosure { id: format!("relation-{number}-previous"), summary: previous.clone(),
                    ol { class: "item-list", "aria-label": "{previous}",
                        for earlier in relation.previous.iter() {
                            li { key: "{earlier.version}", id: "relation-{number}-v{earlier.version}", class: "item stack-tight",
                                RelationVersion { id: format!("relation-{number}-v{}-record", earlier.version), version: earlier.clone(), concepts: concepts.clone() }
                            }
                        }
                    }
                }
            }
            crate::concept_forms::RelationForms {
                topic_id,
                relation: relation.clone(),
                read,
                reads,
                reload_generation: reload,
            }
        }
    }
}

/// The recorded and current versions of a link's target and, as the read
/// gives them, its text, state, condition, uncertainty and standing; whether
/// it moved on (`Changed`) or was superseded.
#[component]
fn TargetFacts(id: String, target: LinkedTargetWire) -> Element {
    let t = use_text();
    rsx! {
        dl { id: "{id}-target", class: "facts",
            dt { "{t.get(Msg::RecordedVersionLabel)}" }
            dd { "{target.recorded_version}" }
            dt { "{t.get(Msg::CurrentVersionLabel)}" }
            dd { "{target.current_version}" }
            if target.changed {
                dd { id: "{id}-changed", "{t.get(Msg::ChangedState)}" }
            }
            if let Some(text) = &target.text {
                dt { "{t.get(Msg::TargetTextLabel)}" }
                dd { "{text}" }
            }
            if let Some(state) = &target.epistemic_state {
                dt { "{t.get(Msg::ConceptClaimStateLabel)}" }
                dd { "{state}" }
            }
            if let Some(condition) = &target.condition {
                dt { "{t.get(Msg::ConditionLabel)}" }
                dd { "{condition}" }
            }
            if let Some(uncertainty) = &target.uncertainty {
                dt { "{t.get(Msg::UncertaintyLabel)}" }
                dd { "{uncertainty}" }
            }
            if let Some(standing) = &target.standing {
                dt { "{t.get(Msg::StandingLabel)}" }
                dd { "{standing}" }
            }
            if target.superseded {
                dd { id: "{id}-superseded", "{t.get(Msg::SupersededState)}" }
            }
        }
    }
}

/// One link version: its sentence (the meaning end links to the meaning),
/// its condition, then its labelled facts. A linked claim is a claim-record
/// in short, drawn from this read only.
#[component]
fn LinkVersion(id: String, version: LinkVersionWire, concepts: Rc<[ConceptWire]>) -> Element {
    let t = use_text();
    let target = version.target.clone();
    let phrase = t
        .get(target_phrase(target.kind, target.handle))
        .into_owned();
    let meaning = end_label(t, &version.meaning, &concepts);
    rsx! {
        p { id: "{id}-sentence", class: "relation-list__sentence",
            EndLink { end: version.meaning, concepts: concepts.clone() }
            " {t.get(Msg::LinksTo)} {phrase}"
        }
        if let Some(condition) = version.condition.clone() {
            ConditionLine { condition }
        }
        dl { id: "{id}", class: "facts",
            dt { "{t.get(Msg::FromMeaningLabel)}" }
            dd { "{meaning}" }
            dt { "{t.get(Msg::LinkedTargetLabel)}" }
            dd {
                if target.kind == LinkTargetKindWire::Claim {
                    LinkedClaim { number: target.handle,
                        TargetFacts { id: id.clone(), target: target.clone() }
                    }
                } else {
                    p { {t.get(target_name(target.kind, target.handle)).into_owned()} }
                    TargetFacts { id: id.clone(), target: target.clone() }
                }
            }
            if let Some(condition) = &version.condition {
                dt { "{t.get(Msg::ConditionLabel)}" }
                dd { "{condition}" }
            }
            dt { "{t.get(Msg::VersionLabel)}" }
            dd { "{version.version}" }
            dt { "{t.get(Msg::RecordedByLabel)}" }
            dd { "{version.recorded_by}" }
            if let Some(reason) = &version.reason {
                dt { "{t.get(Msg::ChangeReasonLabel)}" }
                dd { "{reason}" }
            }
            SourcesFact { sources: version.sources.clone() }
        }
    }
}

/// One link: its sentence and facts, the way to where its target is read,
/// its retraction, its earlier versions newest first on demand and its
/// correction and retraction forms.
#[component]
fn LinkRow(
    topic_id: Uuid,
    link: MeaningLinkWire,
    read: ChangeRead,
    reads: LandingReads,
    reload: u64,
) -> Element {
    let t = use_text();
    let number = link.link;
    let previous = t.get(Msg::PreviousVersions).into_owned();
    let (destination, open) = navigation(link.current.target.kind, link.current.target.handle);
    let open = t.get(open).into_owned();
    let concepts = read.concepts.clone();
    rsx! {
        li { id: "link-{number}", class: "relation-list__item", tabindex: "-1",
            h3 { class: "type-label", {t.get(Msg::LinkHeading { number }).into_owned()} }
            p { class: "type-meta",
                {t.get(Msg::RecordedBy { handle: link.recorded_by.clone() }).into_owned()}
            }
            LinkVersion { id: format!("link-{number}-current"), version: link.current.clone(), concepts: concepts.clone() }
            p {
                if let Destination::Area(area) = destination {
                    InAppLink {
                        id: format!("link-{number}-open"),
                        class: "link-control".to_owned(),
                        href: area_path(&topic_id.to_string(), area),
                        exploration: shown_only_in_exploration(link.current.target.kind),
                        "{open}"
                    }
                } else {
                    a {
                        id: "link-{number}-open",
                        class: "link-control",
                        href: "{crate::client_relay::client_relay_href(topic_id)}",
                        "{open}"
                    }
                }
            }
            if let Some(retraction) = link.retracted.clone() {
                Retraction { id: format!("link-{number}-retracted"), retraction }
            }
            if !link.previous.is_empty() {
                DetailDisclosure { id: format!("link-{number}-previous"), summary: previous.clone(),
                    ol { class: "item-list", "aria-label": "{previous}",
                        for earlier in link.previous.iter() {
                            li { key: "{earlier.version}", id: "link-{number}-v{earlier.version}", class: "item stack-tight",
                                LinkVersion { id: format!("link-{number}-v{}-record", earlier.version), version: earlier.clone(), concepts: concepts.clone() }
                            }
                        }
                    }
                }
            }
            crate::concept_forms::LinkForms {
                topic_id,
                link: link.clone(),
                read,
                reads,
                reload_generation: reload,
            }
        }
    }
}

#[cfg(all(test, feature = "server"))]
pub(crate) mod tests;
