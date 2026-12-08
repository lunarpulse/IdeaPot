// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The artifacts screen (S-10), the topic frame's seventh address and the
//! first screen of its artifacts area, as an artifact-panel: a summary first
//! (what needs the member's review, then the status of the artifacts, then
//! the external handoff), then the generation (the primary action), the
//! current official content and the drafts, newest first, each with its
//! status, what the current input asks of it, its comparison with its base
//! and its impacts, and the newest draft of each kind with its update and
//! official-artifact mark; a draft's text and lineage are opened on demand.
//! The forms are the frame's ([`crate::artifact_forms`]).
//!
//! The artifacts and handoff reads are the frame's (`TopicFrameState.artifacts`
//! and `.handoff_read`): they start the first time a screen of the area opens
//! (`artifacts_active`) and then live with the frame, so a later
//! confirmation, an explicit read again, a live change or a refusal is seen
//! after the screen is left. A refusal is the frame's one refusal screen;
//! nothing here compares the server's words.
//!
//! A draft is not official content and generating one is not agreement or
//! fact verification; an official-artifact mark is a member's label on one
//! reviewed version, not an official decision. Everything comes from the
//! authorized reads: a draft or an export the viewer may not see is not there
//! and is not counted. The only identifiers on the page are the topic's in
//! its link addresses; drafts are named by their kind and number, exports by
//! their number.

use std::collections::BTreeSet;
use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::artifact::*;
use ideapot_wire::delivery::HandoffCandidatesWire;

use crate::artifact_forms::{DraftForms, DraftLandings, GenerateDisclosure, KeptForms};
use crate::artifacts::handoff::attempt::{read_state, visible};
use crate::artifacts::{draft_id, part_slug};
use crate::context_header::TopicContext;
use crate::controls::{
    ActionControl, ActionKind, DetailDisclosure, EmptyState, FeedbackMessage, Tone,
};
use crate::i18n::{use_text, Msg, Text};
use crate::topic_frame::{use_hydrated, ArtifactsSnapshot, TopicFrameState};
use crate::topic_links::{anchor_path, InAppLink, TopicLink};
use crate::workspace_nav::Area;

/// The overview's anchor of the official content a draft is composed from.
const OFFICIAL_CONTENT: &str = "official-content-heading";

// ── Wording ────────────────────────────────────────────────────────────────

/// Whether a draft needs review: its sources changed since it was rendered,
/// or the current input still asks something of it.
pub(crate) fn review_needed(draft: &ArtifactDraftWire) -> bool {
    draft.standing == DraftStandingWire::ReviewNeeded
        || draft.pending.is_some()
        || !draft.impacts.is_empty()
}

/// The independent status badges of a draft as (`data-badge`, text): its
/// mark status, then superseded, review needed and an undetermined scope.
pub(crate) fn badges(draft: &ArtifactDraftWire) -> Vec<(&'static str, Msg)> {
    let mut badges = vec![match draft.status {
        ArtifactStatusWire::Draft => ("draft", Msg::StatusBadgeDraft),
        ArtifactStatusWire::OfficialMarked => ("official_marked", Msg::StatusBadgeMarked),
    }];
    if draft.superseded {
        badges.push(("superseded", Msg::StatusBadgeSuperseded));
    }
    if review_needed(draft) {
        badges.push(("review_needed", Msg::ReviewBadge));
    }
    if draft
        .pending
        .as_ref()
        .is_some_and(|pending| pending.undetermined)
    {
        badges.push(("undetermined", Msg::AffectedPart { part: None }));
    }
    badges
}

/// The recorded mark: who marked the version and on which topic version.
pub(crate) fn mark_text(mark: &ArtifactMarkWire) -> Msg {
    Msg::MarkFact {
        by: mark.marked_by.clone(),
        topic_version: mark.marked_topic_version,
    }
}

/// What one part was last rendered from.
pub(crate) fn basis_text(basis: &ArtifactPartBasisWire) -> Msg {
    Msg::PartBasis {
        rendered_version: basis.rendered_version,
        topic_version: basis.topic_version,
    }
}

/// `Based on draft {n}`.
pub(crate) fn based_on_draft_text(update: &ArtifactUpdateWire) -> Msg {
    Msg::BasedOnDraft {
        version: update.base_version,
    }
}

/// `Changed` or `Unchanged`: whether the part's text differs from the base.
pub(crate) fn part_change_text(part: &ArtifactPartDiffWire) -> Msg {
    if part.changed {
        Msg::PartChanged
    } else {
        Msg::PartUnchanged
    }
}

/// `data-draft-standing` of a draft.
pub(crate) fn standing_attr(standing: DraftStandingWire) -> &'static str {
    match standing {
        DraftStandingWire::Current => "current",
        DraftStandingWire::ReviewNeeded => "review_needed",
        DraftStandingWire::SourceUnavailable => "source_unavailable",
    }
}

/// The line a draft's standing adds; a current draft adds none.
pub(crate) fn standing_line(standing: DraftStandingWire) -> Option<Msg> {
    match standing {
        DraftStandingWire::Current => None,
        DraftStandingWire::ReviewNeeded => Some(Msg::ReviewNeededStanding),
        DraftStandingWire::SourceUnavailable => Some(Msg::DraftSourceUnavailable),
    }
}

/// `Affected part: {section}`, or `undetermined` when the recorded change
/// reaches the draft but no recorded identifier names a part.
pub(crate) fn impact_part_text(impact: &ArtifactImpactWire) -> Msg {
    Msg::AffectedPart {
        part: impact.part.clone(),
    }
}

/// `Cause: {safe cause}`.
pub(crate) fn impact_cause_text(impact: &ArtifactImpactWire) -> Msg {
    Msg::ImpactCause {
        cause: impact.cause.clone(),
    }
}

/// The reconsideration a recorded change belongs to, by number and status.
pub(crate) fn impact_reconsideration_text(
    reconsideration: &ArtifactImpactReconsiderationWire,
) -> Msg {
    let number = reconsideration.number;
    match reconsideration.status {
        ArtifactImpactReconsiderationStatusWire::Open => Msg::ImpactReconsiderationOpen {
            reconsideration: number,
        },
        ArtifactImpactReconsiderationStatusWire::NoChangeNeeded => {
            Msg::ImpactReconsiderationNoChange {
                reconsideration: number,
            }
        }
        ArtifactImpactReconsiderationStatusWire::Reofficialized => {
            Msg::ImpactReconsiderationReofficialized {
                reconsideration: number,
            }
        }
    }
}

/// `{kind} draft v{draft} · based on official v{official} · generated at
/// Topic v{generated} · current Topic v{current}`.
pub(crate) fn impact_versions_text(impact: &ArtifactImpactWire) -> Msg {
    Msg::ImpactVersions {
        kind: impact.kind.clone(),
        draft_version: impact.draft_version,
        official_version: impact.official_version,
        generated_topic_version: impact.generated_topic_version,
        current_topic_version: impact.current_topic_version,
    }
}

/// The impact area's anchor of a recorded change, by its topic version.
pub(crate) fn change_anchor(topic_version: u64) -> String {
    format!("impact-change-v{topic_version}")
}

/// The versions of the official record a draft was composed from.
pub(crate) fn source_text(draft: &ArtifactDraftWire) -> Msg {
    Msg::DraftBasis {
        official_version: draft.official_version,
        wording_version: draft.wording_version,
        official_topic_version: draft.official_topic_version,
        generated_topic_version: draft.generated_topic_version,
        by: draft.generated_by.clone(),
    }
}

/// One lineage entry: what it was, its status then, its version (the
/// catalog's short version) and the person it names, as the server wrote it.
pub(crate) fn lineage_text(t: Text, entry: &ArtifactLineageWire) -> String {
    let mut text = entry.source.clone();
    if let Some(state) = &entry.state {
        text.push_str(" · ");
        text.push_str(state);
    }
    if let Some(version) = entry.version {
        text.push_str(" · ");
        text.push_str(&t.get(Msg::VersionShort { version }));
    }
    if let Some(member) = &entry.member {
        text.push_str(" · ");
        text.push_str(member);
    }
    text
}

/// The newest draft of each kind, the ones an update or a mark acts on. A
/// newer draft of another kind supersedes none of them.
pub(crate) fn newest_drafts(data: &ArtifactsWire) -> Vec<ArtifactDraftWire> {
    data.drafts
        .iter()
        .filter(|draft| !draft.superseded && artifact_kind_value(&draft.kind).is_some())
        .cloned()
        .collect()
}

// ── The summary ────────────────────────────────────────────────────────────

/// What the newest draft of a kind needs of the member, by kind and number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ReviewLine {
    /// Its sources can no longer be read: it cannot be displayed.
    Unavailable { kind: String, version: u64 },
    /// A recorded change reaches it but names no part.
    Undetermined { kind: String, version: u64 },
    /// It needs review in these parts (by their headings).
    Parts {
        kind: String,
        version: u64,
        parts: Vec<String>,
    },
    /// It needs review and no part is named.
    Needed { kind: String, version: u64 },
}

impl ReviewLine {
    fn msg(&self) -> Msg {
        match self {
            ReviewLine::Unavailable { kind, version } => Msg::UnavailableLine {
                kind: kind.clone(),
                version: *version,
            },
            ReviewLine::Undetermined { kind, version } => Msg::UndeterminedLine {
                kind: kind.clone(),
                version: *version,
            },
            ReviewLine::Parts {
                kind,
                version,
                parts,
            } => Msg::ReviewParts {
                kind: kind.clone(),
                version: *version,
                count: parts.len() as u64,
                parts: parts.join(", "),
            },
            ReviewLine::Needed { kind, version } => Msg::ReviewNeededLine {
                kind: kind.clone(),
                version: *version,
            },
        }
    }

    /// The draft the line leads to.
    fn anchor(&self) -> String {
        match self {
            ReviewLine::Unavailable { kind, version }
            | ReviewLine::Undetermined { kind, version }
            | ReviewLine::Parts { kind, version, .. }
            | ReviewLine::Needed { kind, version } => draft_id(kind, *version),
        }
    }
}

/// The status of the artifacts: the official content, then the newest draft
/// of each kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StatusLine {
    Official {
        official_version: u64,
        wording_version: u64,
    },
    NoOfficial,
    Draft {
        kind: String,
        version: u64,
    },
    Marked {
        kind: String,
        version: u64,
        by: String,
        topic_version: u64,
    },
}

impl StatusLine {
    fn msg(&self) -> Msg {
        match self {
            StatusLine::Official {
                official_version,
                wording_version,
            } => Msg::OfficialLine {
                official_version: *official_version,
                wording_version: *wording_version,
            },
            StatusLine::NoOfficial => Msg::NoOfficialHeading,
            StatusLine::Draft { kind, version } => Msg::StatusDraft {
                kind: kind.clone(),
                version: *version,
            },
            StatusLine::Marked {
                kind,
                version,
                by,
                topic_version,
            } => Msg::StatusMarked {
                kind: kind.clone(),
                version: *version,
                by: by.clone(),
                topic_version: *topic_version,
            },
        }
    }
}

/// The external handoff as the handoff read holds it: the summary of the
/// artifacts screen and the head of the handoff screen say the same lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HandoffLine {
    /// The handoff read has not answered yet.
    Pending,
    /// The export records could not be read: nothing is said about them.
    Unreadable,
    NoExports,
    Exports {
        exports: u64,
        delivered: u64,
    },
    /// An export (by its number) whose delivery is not recorded.
    NotDelivered(u64),
    /// A delivered export whose items changed since its delivery.
    ChangedSinceDelivery(u64),
}

impl HandoffLine {
    /// The export record the line leads to, if it names one.
    fn export(&self) -> Option<u64> {
        match self {
            HandoffLine::NotDelivered(export) | HandoffLine::ChangedSinceDelivery(export) => {
                Some(*export)
            }
            _ => None,
        }
    }

    fn msg(&self, failed: bool) -> Msg {
        match self {
            HandoffLine::Pending if failed => Msg::HandoffLoadFailed,
            HandoffLine::Pending => Msg::HandoffLoading,
            HandoffLine::Unreadable => Msg::HandoffRecordsUnreadable,
            HandoffLine::NoExports => Msg::NoExports,
            HandoffLine::Exports { exports, delivered } => Msg::ExportsLine {
                exports: *exports,
                delivered: *delivered,
            },
            HandoffLine::NotDelivered(export) => Msg::NotDeliveredLine { export: *export },
            HandoffLine::ChangedSinceDelivery(export) => {
                Msg::ChangedSinceDeliveryLine { export: *export }
            }
        }
    }
}

/// What the artifacts screen says first, from what the reads hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Summary {
    pub(crate) review: Vec<ReviewLine>,
    pub(crate) status: Vec<StatusLine>,
    pub(crate) handoff: Vec<HandoffLine>,
}

/// The newest draft of each kind, in the order of the kinds.
fn newest_by_kind(data: &ArtifactsWire) -> Vec<&ArtifactDraftWire> {
    ARTIFACT_KINDS
        .iter()
        .filter_map(|(_, label)| {
            data.drafts
                .iter()
                .find(|draft| !draft.superseded && draft.kind == *label)
        })
        .collect()
}

/// The headings of the parts a draft needs review in: the parts the current
/// input asks of it, else the determined parts its recorded impacts reach,
/// each once.
fn review_parts(draft: &ArtifactDraftWire) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let asked: Vec<&str> = draft
        .pending
        .iter()
        .flat_map(|pending| pending.parts.iter().map(|part| part.heading.as_str()))
        .collect();
    let named: Vec<&str> = if asked.is_empty() {
        draft
            .impacts
            .iter()
            .filter_map(|impact| impact.part.as_deref())
            .collect()
    } else {
        asked
    };
    named
        .into_iter()
        .filter(|part| seen.insert(*part))
        .map(str::to_owned)
        .collect()
}

/// The review line of the newest draft of a kind, if it needs any.
fn review_line(draft: &ArtifactDraftWire) -> Option<ReviewLine> {
    let (kind, version) = (draft.kind.clone(), draft.version);
    if draft.standing == DraftStandingWire::SourceUnavailable {
        return Some(ReviewLine::Unavailable { kind, version });
    }
    if draft
        .pending
        .as_ref()
        .is_some_and(|pending| pending.undetermined)
    {
        return Some(ReviewLine::Undetermined { kind, version });
    }
    if !review_needed(draft) {
        return None;
    }
    let parts = review_parts(draft);
    Some(if parts.is_empty() {
        ReviewLine::Needed { kind, version }
    } else {
        ReviewLine::Parts {
            kind,
            version,
            parts,
        }
    })
}

/// The handoff lines of the handoff read: only what it holds is counted
/// (the records it could not read are not "none").
pub(crate) fn handoff_lines(handoff: Option<&HandoffCandidatesWire>) -> Vec<HandoffLine> {
    let Some(handoff) = handoff else {
        return vec![HandoffLine::Pending];
    };
    if handoff.records_unavailable {
        return vec![HandoffLine::Unreadable];
    }
    if handoff.records_total == 0 {
        return vec![HandoffLine::NoExports];
    }
    let delivered = handoff
        .records
        .iter()
        .filter(|record| record.delivery.is_some())
        .count() as u64;
    let mut lines = vec![HandoffLine::Exports {
        exports: handoff.records_total,
        delivered,
    }];
    for record in &handoff.records {
        if record.delivery.is_none() {
            lines.push(HandoffLine::NotDelivered(record.export));
        } else if record.comparison.as_ref().is_some_and(|comparison| {
            !comparison.changes.is_empty() || comparison.withdrawn_sources
        }) {
            lines.push(HandoffLine::ChangedSinceDelivery(record.export));
        }
    }
    lines
}

/// The summary of the artifacts read and, once it has answered, the handoff
/// read.
pub(crate) fn summary_of(
    artifacts: &ArtifactsWire,
    handoff: Option<&HandoffCandidatesWire>,
) -> Summary {
    let newest = newest_by_kind(artifacts);
    let review = newest
        .iter()
        .filter_map(|draft| review_line(draft))
        .collect();
    let mut status = vec![match &artifacts.official {
        Some(official) => StatusLine::Official {
            official_version: official.official_version,
            wording_version: official.wording_version,
        },
        None => StatusLine::NoOfficial,
    }];
    status.extend(
        newest
            .iter()
            .map(|draft| match (&draft.status, &draft.mark) {
                (ArtifactStatusWire::OfficialMarked, Some(mark)) => StatusLine::Marked {
                    kind: draft.kind.clone(),
                    version: draft.version,
                    by: mark.marked_by.clone(),
                    topic_version: mark.marked_topic_version,
                },
                _ => StatusLine::Draft {
                    kind: draft.kind.clone(),
                    version: draft.version,
                },
            }),
    );
    Summary {
        review,
        status,
        handoff: handoff_lines(handoff),
    }
}

// ── The screen ─────────────────────────────────────────────────────────────

/// `/topics/:topic_id/artifacts`, inside the topic frame. Its first mount
/// starts the frame's artifacts and handoff reads; until the artifacts read
/// answers the panel says it is loading, and a first read that failed says
/// so with the way to read again (later failures are the header's line, over
/// the last read).
#[component]
pub(crate) fn ArtifactsArea(topic_id: String) -> Element {
    let t = use_text();
    let state = use_context::<TopicFrameState>();
    let context = use_context::<TopicContext>();
    let hydrated = use_hydrated();
    let mut active = state.artifacts_active;
    use_effect(move || {
        if !*active.peek() {
            active.set(true);
        }
    });
    // A document load or a router move to an address with a fragment (an
    // attention link, an impact row's draft link).
    use_effect(crate::section_scroll::scroll_to_location_hash_when_drawn);
    let snapshot = state.artifacts.snapshot();
    let failed = state.artifacts.failed();
    // The handoff screen's rule: a failed or refused read shows none of the
    // records it held as current, only the failure sentence.
    let handoff_failed = state.handoff_read.failed();
    let handoff = visible(
        read_state(
            state.handoff_read.refusal().is_some(),
            handoff_failed,
            state.handoff_read.snapshot().is_some(),
        ),
        state.handoff_read.snapshot(),
    )
    .map(|read| read.data.clone());
    let topic = Uuid::parse_str(&topic_id).unwrap_or_default();
    rsx! {
        section {
            id: "artifacts",
            class: "section stack",
            "data-area": "artifacts",
            "aria-label": "{t.get(Msg::AreaArtifacts)}",
            "data-hydrated": "{hydrated}",
            div {
                id: "artifact-panel",
                class: "artifact-panel",
                "data-component": "artifact-panel",
                "aria-labelledby": "artifacts-heading",
                "data-hydrated": "{hydrated}",
                h2 { id: "artifacts-heading", class: "type-heading", "{t.get(Msg::ArtifactsHeading)}" }
                p { id: "artifacts-scope", class: "type-body", "{t.get(Msg::ArtifactsScope)}" }
                p { id: "artifacts-boundary", class: "type-body", "{t.get(Msg::ArtifactsBoundary)}" }
                if let Some(snapshot) = snapshot {
                    ArtifactPanelBody { topic_id: topic, snapshot, handoff, handoff_failed }
                } else if failed {
                    div { class: "stack-tight",
                        FeedbackMessage {
                            id: "artifacts-failed",
                            tone: Tone::Error,
                            text: t.get(Msg::ArtifactsLoadFailed).into_owned(),
                        }
                        ActionControl {
                            id: "artifacts-read-again-first",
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
                    p { role: "status", class: "type-meta", "{t.get(Msg::ArtifactsLoading)}" }
                }
            }
        }
    }
}

/// The panel of one applied artifacts read: the summary, the generation (the
/// screen's primary action, on the frame's state), the official content,
/// then the drafts (or the empty state), led by the updates and marks kept
/// for kinds the read no longer shows a newest draft of. The read's cursor
/// and topic version are on its one root (`data-reflected-cursor`,
/// `data-topic-version`); the handoff read's are not on this screen.
#[component]
pub(crate) fn ArtifactPanelBody(
    topic_id: Uuid,
    snapshot: Rc<ArtifactsSnapshot>,
    handoff: Option<Rc<HandoffCandidatesWire>>,
    #[props(default)] handoff_failed: bool,
) -> Element {
    let t = use_text();
    let data = snapshot.data.clone();
    let reload_generation = snapshot.reload;
    let summary = summary_of(&data, handoff.as_deref());
    rsx! {
        div { class: "stack", "data-reflected-cursor": "{snapshot.cursor}", "data-topic-version": "{data.topic_version}",
            ArtifactSummary { topic_id, summary, handoff_failed }
            GenerateDisclosure { topic_id, data: data.clone(), reload_generation }
            OfficialContent { topic_id, official: data.official.clone() }
            section { id: "artifact-drafts-section", class: "stack", "aria-labelledby": "artifact-drafts-heading",
                h3 { id: "artifact-drafts-heading", class: "type-label", "{t.get(Msg::DraftsHeading)}" }
                KeptForms { topic_id, data: data.clone(), reload_generation }
                if data.drafts.is_empty() {
                    div { id: "artifact-drafts-none",
                        EmptyState { text: t.get(Msg::NoDrafts).into_owned() }
                    }
                } else {
                    ol { id: "artifact-drafts", class: "item-list",
                        for draft in data.drafts.iter() {
                            DraftRecord { key: "{draft.kind}-{draft.version}", topic_id, draft: draft.clone(), data: data.clone(), reload_generation }
                        }
                    }
                }
            }
            DraftLandings { data: data.clone() }
        }
    }
}

/// What needs the member's review (each line leads to its draft on this
/// screen), the status of the artifacts, then the external handoff.
#[component]
fn ArtifactSummary(topic_id: Uuid, summary: Summary, handoff_failed: bool) -> Element {
    let t = use_text();
    let topic = topic_id.to_string();
    rsx! {
        section { id: "artifacts-summary", class: "artifact-panel__summary", "aria-labelledby": "artifacts-review-heading",
            h3 { id: "artifacts-review-heading", class: "type-label", "{t.get(Msg::ReviewHeading)}" }
            if summary.review.is_empty() {
                p { id: "artifacts-review-none", "{t.get(Msg::NothingToReview)}" }
            } else {
                ul { id: "artifacts-review",
                    for line in summary.review.iter() {
                        li { key: "{line.anchor()}", class: "artifact-panel__review",
                            TopicLink { topic_id: topic.clone(), anchor: line.anchor(), current: Area::Artifacts,
                                "{t.get(line.msg())}"
                            }
                        }
                    }
                }
            }
            h3 { id: "artifacts-status-heading", class: "type-label", "{t.get(Msg::StatusHeading)}" }
            ul { id: "artifacts-status", class: "artifact-panel__status",
                for (index, line) in summary.status.iter().enumerate() {
                    li { key: "{index}", "{t.get(line.msg())}" }
                }
            }
            h3 { id: "artifacts-handoff-heading", class: "type-label", "{t.get(Msg::HandoffSummaryHeading)}" }
            HandoffLines { id: "artifacts-handoff".to_owned(), topic_id, lines: summary.handoff.clone(), failed: handoff_failed, prepare: true }
        }
    }
}

/// The external handoff's lines, shared by the artifacts screen's summary and
/// the head of the handoff screen: each line about one export leads to its
/// record on the handoff screen; `prepare` ends the list with the way to the
/// handoff screen.
#[component]
pub(crate) fn HandoffLines(
    id: String,
    topic_id: Uuid,
    lines: Vec<HandoffLine>,
    failed: bool,
    prepare: bool,
) -> Element {
    let t = use_text();
    let topic = topic_id.to_string();
    rsx! {
        ul { id: "{id}",
            for (index, line) in lines.iter().enumerate() {
                li { key: "{index}",
                    if let Some(export) = line.export() {
                        InAppLink { class: "link-control".to_owned(), href: anchor_path(&topic, &format!("handoff-record-{export}"), Area::Artifacts),
                            "{t.get(line.msg(failed))}"
                        }
                    } else {
                        "{t.get(line.msg(failed))}"
                    }
                }
            }
            if prepare {
                li {
                    InAppLink { id: "handoff-link".to_owned(), class: "link-control".to_owned(), href: crate::artifacts::handoff::handoff_href(topic_id),
                        "{t.get(Msg::PrepareHandoff)}"
                    }
                }
            }
        }
    }
}

/// The current official record as the source a draft is composed from, in
/// its own labels apart from every draft's text.
#[component]
pub(crate) fn OfficialContent(topic_id: Uuid, official: Option<ArtifactOfficialWire>) -> Element {
    let t = use_text();
    let none = t.get(Msg::NoneStated).into_owned();
    rsx! {
        section { id: "artifact-official", class: "stack", "aria-labelledby": "artifact-official-heading",
            if let Some(official) = official {
                h3 { id: "artifact-official-heading", class: "type-label", "{t.get(Msg::OfficialDecisionHeading)}" }
                // <12.29> One wording gloss for the screen, above its first wording version.
                p { class: "type-meta", "data-gloss": "wording", "{t.get(Msg::WordingVersionGloss)}" }
                p { id: "artifact-official-versions",
                    {t.get(Msg::OfficialVersionsLine { official_version: official.official_version, wording_version: official.wording_version, topic_version: official.topic_version }).into_owned()}
                }
                h4 { class: "type-label", "{t.get(Msg::OfficialWordingHeading)}" }
                p { id: "artifact-official-wording", class: "pre-wrap", "{official.wording}" }
                h4 { class: "type-label", "{t.get(Msg::OfficialConditionsHeading)}" }
                p { id: "artifact-official-conditions", class: "pre-wrap", "{official.conditions.as_deref().unwrap_or(&none)}" }
                h4 { class: "type-label", "{t.get(Msg::OfficialUncertaintyHeading)}" }
                p { id: "artifact-official-uncertainty", class: "pre-wrap", "{official.uncertainty.as_deref().unwrap_or(&none)}" }
            } else {
                h3 { id: "artifact-official-heading", class: "type-label", "{t.get(Msg::NoOfficialHeading)}" }
                p { id: "artifact-official-none", "{t.get(Msg::NoOfficialReason)}" }
            }
            p {
                TopicLink { id: "artifact-official-link".to_owned(), topic_id: topic_id.to_string(), anchor: OFFICIAL_CONTENT.to_owned(), current: Area::Artifacts,
                    "{t.get(Msg::OpenOfficialContent)}"
                }
            }
        }
    }
}

/// One listed draft (a kind and a number): its independent status badges
/// beside the mark boundary, its labels, what the current input asks of it
/// and the comparison with its base for an updated draft (the default
/// view), its text and the lineage of each template section on demand, then
/// its impacts; the newest draft of its kind ends with its update and mark
/// (on the frame's state, drafted against `data`).
#[component]
pub(crate) fn DraftRecord(
    topic_id: Uuid,
    draft: ArtifactDraftWire,
    data: Rc<ArtifactsWire>,
    reload_generation: u64,
) -> Element {
    let t = use_text();
    let newest = !draft.superseded && artifact_kind_value(&draft.kind).is_some();
    let standing = standing_attr(draft.standing);
    let line = standing_line(draft.standing).map(|line| t.get(line).into_owned());
    let status: Vec<(&'static str, String)> = badges(&draft)
        .into_iter()
        .map(|(badge, text)| (badge, t.get(text).into_owned()))
        .collect();
    let id = draft_id(&draft.kind, draft.version);
    let title = t
        .get(Msg::GeneratedDraftTitle {
            kind: draft.kind.clone(),
            version: draft.version,
        })
        .into_owned();
    let status_label = t
        .get(Msg::DraftStatusLabel {
            kind: draft.kind.clone(),
            version: draft.version,
        })
        .into_owned();
    rsx! {
        li { id: "{id}", class: "draft-record", tabindex: "-1", "data-draft-kind": "{draft.kind}", "data-draft-version": "{draft.version}", "data-draft-standing": "{standing}",
            h3 { class: "type-label", "{title}" }
            ul { id: "{id}-status", class: "draft-record__badges", "aria-label": "{status_label}",
                for (badge, text) in status {
                    li { key: "{badge}", "data-badge": "{badge}", "{text}" }
                }
            }
            p { id: "{id}-mark-boundary", "data-record-kind": "mark_boundary", "{t.get(Msg::MarkBoundary)}" }
            if let Some(mark) = &draft.mark {
                p { id: "{id}-mark", "data-record-kind": "draft_mark", "{t.get(mark_text(mark))}" }
            }
            p { "data-record-kind": "draft_label", "{t.get(Msg::DraftNotOfficial)}" }
            p { "data-record-kind": "draft_label_fact", "{t.get(Msg::GenerationFact)}" }
            p { "data-record-kind": "draft_basis", "{t.get(source_text(&draft))}" }
            if let Some(line) = line {
                p { "data-record-kind": "draft_standing", role: "status", "{line}" }
            }
            if draft.standing == DraftStandingWire::ReviewNeeded {
                p { "data-record-kind": "draft_not_current", "{t.get(Msg::NotCurrentDraft)}" }
            }
            if let Some(pending) = &draft.pending {
                DraftPending { id: id.clone(), pending: pending.clone() }
            }
            if let Some(body) = draft.body.clone() {
                DetailDisclosure { id: "{id}-text", summary: t.get(Msg::DraftTextHeading).into_owned(),
                    pre { id: "{id}-body", class: "pre-wrap", "{body}" }
                }
            }
            if let Some(update) = &draft.update {
                DraftComparison { id: id.clone(), update: update.clone() }
            }
            if draft.standing != DraftStandingWire::SourceUnavailable {
                DetailDisclosure { id: "{id}-sources", summary: t.get(Msg::LineageHeading).into_owned(),
                    ul { id: "{id}-lineage", class: "stack-tight",
                        for (index, section) in draft.sections.iter().enumerate() {
                            li { key: "{index}", "data-section": "{section.heading}",
                                h4 { class: "type-label", "{section.heading}" }
                                p { "data-record-kind": "section_basis", "{t.get(basis_text(&section.basis))}" }
                                if section.lineage.is_empty() {
                                    p { "{t.get(Msg::NoInputs)}" }
                                } else {
                                    ul {
                                        for (position, entry) in section.lineage.iter().enumerate() {
                                            li { key: "{position}", "{lineage_text(t, entry)}" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                DraftImpacts { topic_id, id: id.clone(), draft: draft.clone() }
            }
            if newest {
                DraftForms { topic_id, data, kind: draft.kind.clone(), reload_generation }
            }
        }
    }
}

/// What the current topic input asks of the newest draft of a kind: its
/// affected parts with their causes, or an undetermined scope.
#[component]
fn DraftPending(id: String, pending: ArtifactPendingWire) -> Element {
    let t = use_text();
    rsx! {
        section { id: "{id}-pending", class: "stack-tight",
            h4 { class: "type-label", "{t.get(Msg::PendingHeading)}" }
            if pending.undetermined {
                p { "data-record-kind": "pending_undetermined", "{t.get(Msg::PendingUndetermined)}" }
            }
            if !pending.parts.is_empty() {
                ul { id: "{id}-pending-parts", class: "stack-tight",
                    for (index, part) in pending.parts.iter().enumerate() {
                        li { key: "{index}", "data-part": "{part_slug(Some(&part.heading))}",
                            p { "data-record-kind": "pending_part", {t.get(Msg::AffectedPart { part: Some(part.heading.clone()) }).into_owned()} }
                            for (position, cause) in part.causes.iter().enumerate() {
                                p { key: "{position}", "data-record-kind": "pending_cause", {t.get(Msg::ImpactCause { cause: cause.clone() }).into_owned()} }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// An updated draft's comparison with its base: every part, changed or
/// not, with the text before and after side by side for each part rendered
/// again.
#[component]
fn DraftComparison(id: String, update: ArtifactUpdateWire) -> Element {
    let t = use_text();
    rsx! {
        section { id: "{id}-update", class: "stack-tight",
            h4 { class: "type-label", "{t.get(Msg::ComparisonHeading)}" }
            p { id: "{id}-update-base", "data-record-kind": "update_base", "{t.get(based_on_draft_text(&update))}" }
            if update.diff_hidden {
                p { id: "{id}-update-hidden", role: "status", "{t.get(Msg::ComparisonUnavailable)}" }
            } else {
                ol { id: "{id}-parts", class: "stack-tight",
                    for (index, part) in update.parts.iter().enumerate() {
                        li { key: "{index}", "data-part": "{part_slug(Some(&part.heading))}", "data-part-change": if part.changed { "changed" } else { "unchanged" }, "data-part-regenerated": "{part.regenerated}",
                            h5 { class: "type-label", "{part.heading}" }
                            p { "data-record-kind": "part_change", "{t.get(part_change_text(part))}" }
                            if !part.regenerated {
                                p { "data-record-kind": "part_kept", "{t.get(Msg::PartKept)}" }
                            }
                            for (position, cause) in part.causes.iter().enumerate() {
                                p { key: "{position}", "data-record-kind": "part_cause", {t.get(Msg::ImpactCause { cause: cause.clone() }).into_owned()} }
                            }
                            if part.before.is_some() || part.after.is_some() {
                                div { class: "draft-record__compare",
                                    if let Some(before) = &part.before {
                                        div {
                                            h6 { class: "type-label", "{t.get(Msg::ComparisonBefore)}" }
                                            pre { "data-side": "before", class: "pre-wrap", "{before}" }
                                        }
                                    }
                                    if let Some(after) = &part.after {
                                        div {
                                            h6 { class: "type-label", "{t.get(Msg::ComparisonAfter)}" }
                                            pre { "data-side": "after", class: "pre-wrap", "{after}" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// A draft's recorded impacts: each with its part, cause, reconsideration
/// and versions, and the way to its row in the impact area; a failed
/// assessment is never shown as no impacts.
#[component]
fn DraftImpacts(topic_id: Uuid, id: String, draft: ArtifactDraftWire) -> Element {
    let t = use_text();
    let topic = topic_id.to_string();
    rsx! {
        section { id: "{id}-impact-review", class: "stack-tight",
            h4 { class: "type-label", "{t.get(Msg::ImpactHeading)}" }
            if draft.impacts_unavailable {
                p { id: "{id}-impacts-unavailable", role: "status", "{t.get(Msg::ArtifactImpactsUnavailable)}" }
            } else if draft.impacts.is_empty() {
                p { id: "{id}-no-impacts", "{t.get(Msg::NoImpacts)}" }
            } else {
                ul { id: "{id}-impacts", class: "stack-tight",
                    for (index, impact) in draft.impacts.iter().enumerate() {
                        li { key: "{index}", "data-impact-part": if impact.part.is_some() { "determined" } else { "undetermined" },
                            p { "data-record-kind": "impact_status", "{t.get(Msg::ReviewBadge)}" }
                            p { "data-record-kind": "impact_part", "{t.get(impact_part_text(impact))}" }
                            p { "data-record-kind": "impact_cause", "{t.get(impact_cause_text(impact))}" }
                            if let Some(reconsideration) = &impact.reconsideration {
                                p { "data-record-kind": "impact_reconsideration", "{t.get(impact_reconsideration_text(reconsideration))}" }
                            }
                            p { "data-record-kind": "impact_versions", "{t.get(impact_versions_text(impact))}" }
                            if let Some(version) = impact.change_topic_version {
                                p {
                                    TopicLink { topic_id: topic.clone(), anchor: change_anchor(version), current: Area::Artifacts,
                                        "{t.get(Msg::OpenRecordedChange)}"
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
