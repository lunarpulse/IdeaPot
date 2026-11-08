// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-10 artifacts: the PRD drafts a topic member generates from the topic's
//! current official content, newest first, each with the lineage of the
//! inputs every template section was built from.
//!
//! A draft is not official content: it is composed from the official
//! content and the inputs every topic member can see, by a fixed template
//! with no AI. Generating one is not agreement and not fact verification.
//! Every current topic member reads the same drafts. A draft whose sources
//! changed since it was generated stays as it was, marked review needed; a
//! draft whose sources or stored text can no longer be read shows no text.
//!
//! The generation, update and official-mark commands' retained requests
//! belong to the records component, which stays mounted while the reflected
//! read comes and goes (a live update, a reload, a lost form or lost access
//! never drops a request whose outcome is unknown); only sending that exact
//! request again confirms it. An update or a mark also keeps the draft
//! version and the affected parts the member reviewed for as long as its
//! request is retained.
//!
//! An official-artifact mark is a member's label on one reviewed version: it
//! is not an S-08 official decision, an agreement or a fact verification.
#[cfg(test)]
use crate::command::{failure, Failure};
use crate::command::{
    use_controller, Command, Controller, OutcomeLine, Recovery, RecoveryWording, Retry,
};
use crate::impact::read_minimum;
use crate::workbench::{utc, Choice, Fields};
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::artifact::*;
use ideapot_wire::ChangeKind;

/// `Topic` renames a removed member, moves the topic version the form
/// declares and carries invariant revisions; `Agreement` changes the
/// official content and its reconsiderations; `Claim` and `Material` change
/// the inputs a draft's sources are judged by; `Share` changes which of them
/// every member can see; `ClientRelay` records the client statement
/// corrections and supersessions a draft's cited statements are judged by;
/// `Artifact` changes the drafts.
const ARTIFACT_KINDS: &[ChangeKind] = &[
    ChangeKind::Topic,
    ChangeKind::Agreement,
    ChangeKind::Claim,
    ChangeKind::Material,
    ChangeKind::Share,
    ChangeKind::ClientRelay,
    ChangeKind::Artifact,
];

#[cfg(feature = "server")]
async fn viewer() -> Result<Uuid, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    Uuid::parse_str(&principal.actor.id).map_err(|_| ServerFnError::new("not found"))
}

#[cfg(feature = "server")]
fn service() -> Result<ideapot_application::ArtifactService, ServerFnError> {
    let state = crate::app_state::app_state();
    Ok(ideapot_application::ArtifactService::new(
        state
            .workbench_read
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state
            .topic_access
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state
            .topic_content
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state.clock_port.clone(),
    ))
}

#[cfg(feature = "server")]
fn ports() -> Result<ideapot_application::ArtifactPorts<'static>, ServerFnError> {
    let state = crate::app_state::app_state();
    Ok(ideapot_application::ArtifactPorts {
        commit: state
            .topic_commit
            .as_deref()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        reads: state
            .workbench_read
            .as_deref()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        content: state
            .topic_content
            .as_deref()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        ids: state.id_port.as_ref(),
        clock: state.clock_port.as_ref(),
    })
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording.
#[server]
pub async fn generate_artifact(
    request: GenerateArtifactWire,
) -> Result<GenerateArtifactResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    let receipt = ideapot_application::generate_artifact(
        &ports()?,
        &principal,
        ideapot_application::GenerateArtifactRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            kind: request.kind,
            topic_version: request.topic_version,
            official_version: request.official_version,
            generated_version: request.generated_version,
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(GenerateArtifactResultWire {
        version: receipt.version,
        cursor: receipt.cursor,
    })
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording.
#[server]
pub async fn update_artifact(
    request: UpdateArtifactWire,
) -> Result<UpdateArtifactResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    let receipt = ideapot_application::update_artifact(
        &ports()?,
        &principal,
        ideapot_application::UpdateArtifactRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            base_version: request.base_version,
            topic_version: request.topic_version,
            official_version: request.official_version,
            generated_version: request.generated_version,
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(UpdateArtifactResultWire {
        version: receipt.version,
        cursor: receipt.cursor,
    })
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording.
#[server]
pub async fn mark_artifact(
    request: MarkArtifactWire,
) -> Result<MarkArtifactResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    let receipt = ideapot_application::mark_artifact_official(
        &ports()?,
        &principal,
        ideapot_application::MarkArtifactRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            version: request.version,
            topic_version: request.topic_version,
            official_version: request.official_version,
            generated_version: request.generated_version,
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(MarkArtifactResultWire {
        version: receipt.version,
        cursor: receipt.cursor,
    })
}

/// Unreflected read for server tests.
#[cfg(feature = "server")]
pub async fn read_artifacts(topic_id: String) -> Result<ArtifactsWire, ServerFnError> {
    let viewer = viewer().await?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    service()?
        .read_reflected(viewer, topic)
        .await
        .map(|(value, _)| value)
        .map_err(|error| ServerFnError::new(error.to_string()))
}

/// A non-member topic, an unknown one and an unparseable id are the same "not found".
#[server]
pub async fn read_artifacts_reflected(
    topic_id: String,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<ArtifactsWire>, ServerFnError> {
    let viewer = viewer().await?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    let (value, position) = service()?
        .read_reflected(viewer, topic)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::live_updates::reflected(value, position, minimum)
}

// ── Wording ────────────────────────────────────────────────────────────────

const HEADING: &str = "Artifacts (S-10)";
const SCOPE: &str = "PRD drafts the team generates from this topic's official content. Every topic member sees the same drafts, built only from what every member can see.";
const BOUNDARY: &str = "Generation is not agreement or fact verification.";
const DRAFT_NOT_OFFICIAL: &str = "Draft — not official content";
const BASED_ON: &str = "Based on official decision content";
const LINEAGE: &str = "Lineage";
const NO_OFFICIAL_HEADING: &str = "No official content yet";
const NO_OFFICIAL_REASON: &str = "Official content is required before generating a PRD draft.";
const NO_DRAFTS: &str = "No PRD drafts yet";
const REVIEW_NEEDED: &str = "Review needed — sources changed since generation.";
const NOT_CURRENT: &str =
    "This draft is not the current decision and is not a current input for generating or sharing.";
const UNAVAILABLE: &str = "Source unavailable; draft cannot be displayed.";
const NO_INPUTS: &str = "No recorded inputs.";
const NONE_STATED: &str = "None stated";
const OPEN_OFFICIAL: &str = "Open the official content (S-02)";
const IMPACT_HEADING: &str = "Artifact impact review";
const IMPACT_REVIEW_NEEDED: &str = "Review needed";
const NO_IMPACTS: &str = "No recorded impacts for this draft.";
const OPEN_CHANGE: &str = "Open recorded change (S-09)";
/// Shown instead of "no recorded impacts" when the assessment failed.
pub(crate) const IMPACTS_UNAVAILABLE: &str = "Impact assessment is unavailable for this draft.";

const FORM: &str = "Generate a PRD draft";
const FORM_HELP: &str = "Choose PRD to compose a draft from the current official content with the fixed template. Nothing is changed in the topic, its agreement or its official content, and the draft is not official.";
const KIND: &str = "Draft kind";
const KIND_VALUE: &str = "prd";
const KIND_LABEL: &str = "PRD";
const CHOOSE_KIND: &str = "Choose the draft kind.";
const SCOPE_ID: &str = "artifact-generate";

const CONFLICT_TEXT: &str = "Not generated: the topic, its official content or the drafts changed. Reload the artifacts and try again.";
const UNKNOWN_TEXT: &str =
    "Outcome unknown. Retry PRD generation to confirm it before generating another draft.";
const RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Retry PRD generation to confirm sends your earlier request unchanged; it cannot generate a second draft.",
    label: "Retry PRD generation to confirm",
    busy: "Confirming PRD generation…",
};

// The artifact status of every draft: independent facts, shown together.
const STATUS_DRAFT: &str = "Artifact status: Draft";
const STATUS_MARKED: &str = "Artifact status: Official-marked artifact";
const STATUS_SUPERSEDED: &str = "Artifact status: Superseded";
const REVIEW_BADGE: &str = "Review needed";
const UNDETERMINED_BADGE: &str = "Affected part: undetermined";
const MARK_BOUNDARY: &str = "Official-marked artifact is a member's artifact label, not an S-08 official decision, agreement, or fact verification.";
const GENERATION_FACT: &str = "“Draft — not official content” is part of the text as it was generated; the artifact status above is recorded separately.";
const PENDING_HEADING: &str = "What the current topic input asks of this draft";
const PENDING_UNDETERMINED: &str = "Affected part: undetermined. A recorded change reaches this draft but names no part, so it cannot be updated or marked as an official artifact until the affected part is known.";
const COMPARISON: &str = "Comparison with the base draft";
const COMPARISON_UNAVAILABLE: &str = "Comparison unavailable";
const PART_KEPT: &str = "Not rendered again: copied byte for byte from the base draft.";

const UPDATE_HEADING: &str = "Update the newest PRD draft";
const UPDATE_FORM: &str = "Update affected parts";
const UPDATE_HELP: &str = "Renders again, from the current topic input, only the parts listed under the newest PRD draft and copies every other part byte for byte into a new draft. The earlier draft stays as it was; the new draft is not official and is not marked.";
const SOURCE_UNAVAILABLE: &str = "Source unavailable; draft cannot be displayed.";
const NO_DRAFT: &str = "There is no PRD draft yet.";
const UPDATE_NONE: &str = "No affected parts to update in the newest PRD draft.";
const UPDATE_ID: &str = "artifact-update";
const UPDATE_CONFLICT: &str = "Not updated: the topic, its official content or the drafts changed. Reload the artifacts and review the newest draft again.";
const UPDATE_UNKNOWN: &str =
    "Outcome unknown. Retry artifact update to confirm it before updating again.";
const UPDATE_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Retry artifact update to confirm sends your earlier request unchanged; it cannot create a second draft.",
    label: "Retry artifact update to confirm",
    busy: "Confirming artifact update…",
};

const MARK_HEADING: &str = "Mark the newest PRD draft as an official artifact";
const MARK_FORM: &str = "Mark as official artifact";
const MARK_HELP: &str = "Marking records that you reviewed this exact version and labels it an official artifact. The click confirms your review; it does not prove an independent review. Only related members can mark, and the mark is not an S-08 official decision, an agreement or a fact verification.";
const MARK_NONE: &str =
    "The newest PRD draft cannot be marked: it is already marked or its text cannot be displayed.";
const MARK_CONFIRM: &str = "Confirm review";
const MARK_CONFIRM_MISSING: &str =
    "Confirm that you reviewed this exact version before marking it.";
const MARK_ID: &str = "artifact-mark";
const MARK_CONFLICT: &str = "Not marked: the topic, its official content or the drafts changed. Reload the artifacts and review the newest draft again.";
const MARK_UNKNOWN: &str =
    "Outcome unknown. Retry artifact official mark to confirm it before marking again.";
const MARK_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Retry artifact official mark to confirm sends your earlier request unchanged; it cannot mark twice.",
    label: "Retry artifact official mark to confirm",
    busy: "Confirming artifact official mark…",
};

/// The official content on S-02.
fn official_href(topic_id: impl std::fmt::Display) -> String {
    format!("/topic/{topic_id}#official-content-heading")
}

/// The success line of a generation.
fn generated_text(result: &GenerateArtifactResultWire) -> String {
    format!("PRD draft v{} generated.", result.version)
}

/// The success line of an update.
fn updated_text(result: &UpdateArtifactResultWire) -> String {
    format!("PRD draft v{} created by the update.", result.version)
}

/// The success line of an official-artifact mark.
fn marked_text(result: &MarkArtifactResultWire) -> String {
    format!(
        "PRD draft v{} marked as an official artifact.",
        result.version
    )
}

/// The confirmation a member gives: the exact version they reviewed.
fn confirm_label(version: u64) -> String {
    format!("I reviewed PRD draft v{version} as shown and mark this exact version")
}

/// `Mark PRD draft v{n} as an official artifact`.
fn mark_button(version: u64) -> String {
    format!("Mark PRD draft v{version} as an official artifact")
}

/// `Update PRD draft v{n}`.
fn update_button(version: u64) -> String {
    format!("Update PRD draft v{version}")
}

/// Whether a draft needs review: its sources changed since it was rendered,
/// or the current input still asks something of it.
fn review_needed(draft: &ArtifactDraftWire) -> bool {
    draft.standing == DraftStandingWire::ReviewNeeded
        || draft.pending.is_some()
        || !draft.impacts.is_empty()
}

/// The independent status badges of a draft as (`data-badge`, text): its
/// mark status, then superseded, review needed and an undetermined scope.
fn badges(draft: &ArtifactDraftWire) -> Vec<(&'static str, &'static str)> {
    let mut badges = vec![match draft.status {
        ArtifactStatusWire::Draft => ("draft", STATUS_DRAFT),
        ArtifactStatusWire::OfficialMarked => ("official_marked", STATUS_MARKED),
    }];
    if draft.superseded {
        badges.push(("superseded", STATUS_SUPERSEDED));
    }
    if review_needed(draft) {
        badges.push(("review_needed", REVIEW_BADGE));
    }
    if draft
        .pending
        .as_ref()
        .is_some_and(|pending| pending.undetermined)
    {
        badges.push(("undetermined", UNDETERMINED_BADGE));
    }
    badges
}

/// The recorded mark: who marked the version and on which topic version.
fn mark_text(mark: &ArtifactMarkWire) -> String {
    format!(
        "Marked as an official artifact by {} at Topic v{}.",
        mark.marked_by, mark.marked_topic_version
    )
}

/// What one part was last rendered from.
fn basis_text(basis: &ArtifactPartBasisWire) -> String {
    format!(
        "Rendered in draft {}, judged at topic version {}",
        basis.rendered_version, basis.topic_version
    )
}

/// `Based on draft {n}`.
fn based_on_draft_text(update: &ArtifactUpdateWire) -> String {
    format!("Based on draft {}", update.base_version)
}

/// `Changed` or `Unchanged`: whether the part's text differs from the base.
fn part_change_text(part: &ArtifactPartDiffWire) -> &'static str {
    if part.changed {
        "Changed"
    } else {
        "Unchanged"
    }
}

/// The line of a retained request's reviewed draft.
fn reviewed_text(reviewed: &Reviewed) -> String {
    format!(
        "Your retained request is for PRD draft v{} as you reviewed it.",
        reviewed.version
    )
}

/// `data-draft-standing` of a draft.
fn standing_attr(standing: DraftStandingWire) -> &'static str {
    match standing {
        DraftStandingWire::Current => "current",
        DraftStandingWire::ReviewNeeded => "review_needed",
        DraftStandingWire::SourceUnavailable => "source_unavailable",
    }
}

/// The line a draft's standing adds; a current draft adds none.
fn standing_line(standing: DraftStandingWire) -> Option<&'static str> {
    match standing {
        DraftStandingWire::Current => None,
        DraftStandingWire::ReviewNeeded => Some(REVIEW_NEEDED),
        DraftStandingWire::SourceUnavailable => Some(UNAVAILABLE),
    }
}

/// `Affected part: {section}`, or `undetermined` when the recorded change
/// reaches the draft but no recorded identifier names a part.
pub(crate) fn impact_part_text(impact: &ArtifactImpactWire) -> String {
    format!(
        "Affected part: {}",
        impact.part.as_deref().unwrap_or("undetermined")
    )
}

/// A stable id fragment of a part: its heading in lower-case words, or
/// `undetermined`.
pub(crate) fn part_slug(part: Option<&str>) -> String {
    part.map_or_else(
        || "undetermined".to_owned(),
        |heading| {
            heading
                .split(|c: char| !c.is_ascii_alphanumeric())
                .filter(|word| !word.is_empty())
                .map(str::to_ascii_lowercase)
                .collect::<Vec<_>>()
                .join("-")
        },
    )
}

/// `Cause: {safe cause}`.
pub(crate) fn impact_cause_text(impact: &ArtifactImpactWire) -> String {
    format!("Cause: {}", impact.cause)
}

/// The reconsideration a recorded change belongs to, by number and status.
fn impact_reconsideration_text(reconsideration: &ArtifactImpactReconsiderationWire) -> String {
    let status = match reconsideration.status {
        ArtifactImpactReconsiderationStatusWire::Open => "open",
        ArtifactImpactReconsiderationStatusWire::NoChangeNeeded => "closed: no change needed",
        ArtifactImpactReconsiderationStatusWire::Reofficialized => "closed: re-officialized",
    };
    format!("Reconsideration {} ({status})", reconsideration.number)
}

/// `Draft v{draft} · based on official v{official} · generated at Topic
/// v{generated} · current Topic v{current}`.
fn impact_versions_text(impact: &ArtifactImpactWire) -> String {
    format!(
        "Draft v{} · based on official v{} · generated at Topic v{} · current Topic v{}",
        impact.draft_version,
        impact.official_version,
        impact.generated_topic_version,
        impact.current_topic_version
    )
}

/// The S-09 row of a recorded change, by its stable anchor.
fn change_href(topic_id: impl std::fmt::Display, topic_version: u64) -> String {
    format!("/topics/{topic_id}/impact#impact-change-v{topic_version}")
}

/// The versions of the official record a draft was composed from.
fn source_text(draft: &ArtifactDraftWire) -> String {
    format!(
        "Official version {} · Decision wording v{} · Official at topic v{} · Generated at topic v{} by {}",
        draft.official_version,
        draft.wording_version,
        draft.official_topic_version,
        draft.generated_topic_version,
        draft.generated_by
    )
}

/// One lineage entry: what it was, its status then, its version and the
/// person it names, as the server wrote it.
fn lineage_text(entry: &ArtifactLineageWire) -> String {
    let mut text = entry.source.clone();
    if let Some(state) = &entry.state {
        text.push_str(" · ");
        text.push_str(state);
    }
    if let Some(version) = entry.version {
        text.push_str(&format!(" · v{version}"));
    }
    if let Some(member) = &entry.member {
        text.push_str(" · ");
        text.push_str(member);
    }
    text
}

// ── The generation request ─────────────────────────────────────────────────

/// The versions a generation declares, as read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Source {
    topic_version: u64,
    official_version: u64,
    generated_version: u64,
    has_official: bool,
}

impl Source {
    fn of(data: &ArtifactsWire) -> Self {
        Self {
            topic_version: data.topic_version,
            official_version: data.official_stream_version,
            generated_version: data.generated_version,
            has_official: data.official.is_some(),
        }
    }
}

/// A request with a placeholder command id; the retained request supplies
/// the real one.
fn generate_request(topic_id: Uuid, source: Source, kind: String) -> GenerateArtifactWire {
    GenerateArtifactWire {
        command_id: Uuid::nil(),
        topic_id,
        kind,
        topic_version: source.topic_version,
        official_version: source.official_version,
        generated_version: source.generated_version,
    }
}

/// The selected kind, which is only ever `prd`.
fn validate_kind(fields: &Fields) -> Result<String, Fields> {
    match fields.get(KIND).map(String::as_str) {
        Some(KIND_VALUE) => Ok(KIND_VALUE.to_owned()),
        _ => Err(Fields::from([(KIND.to_owned(), CHOOSE_KIND.to_owned())])),
    }
}

impl Command for GenerateArtifactWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

// ── The update and official-mark requests ──────────────────────────────────

/// The newest draft, the one an update or a mark acts on.
fn newest_draft(data: &ArtifactsWire) -> Option<&ArtifactDraftWire> {
    data.drafts.first().filter(|draft| !draft.superseded)
}

/// What the member reviewed when an update or a mark was sent: the draft
/// version and the parts the current input asked of it then. It belongs to
/// one command id and stays with the retained request, whatever later reads
/// show.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Reviewed {
    command_id: Uuid,
    version: u64,
    parts: Vec<ArtifactPendingPartWire>,
    undetermined: bool,
}

impl Reviewed {
    fn of(command_id: Uuid, draft: &ArtifactDraftWire) -> Self {
        let pending = draft.pending.as_ref();
        Self {
            command_id,
            version: draft.version,
            parts: pending.map_or_else(Vec::new, |pending| pending.parts.clone()),
            undetermined: pending.is_some_and(|pending| pending.undetermined),
        }
    }
}

/// The baseline of the retained request while it is in flight or its outcome
/// is unknown; none once it is settled or forgotten.
fn retained_reviewed<T: Command>(
    retry: &Retry<T>,
    reviewed: Option<&Reviewed>,
) -> Option<Reviewed> {
    let request = retry.request.as_ref()?;
    reviewed
        .filter(|reviewed| {
            (retry.pending || retry.unknown) && reviewed.command_id == request.command_id()
        })
        .cloned()
}

/// Submits `candidate` as the command's retained request (none while one is
/// in flight or unknown). A new command id pins what the member reviewed in
/// `draft`; the unchanged request keeps its id and its baseline.
fn submit_reviewed<T: Command + 'static>(
    controller: Controller<T>,
    mut reviewed: Signal<Option<Reviewed>>,
    candidate: T,
    draft: &ArtifactDraftWire,
) -> Option<T> {
    let mut retry = controller.retry;
    let request = retry.write().submit(0, |_| candidate)?;
    let id = request.command_id();
    if reviewed.peek().as_ref().map(|reviewed| reviewed.command_id) != Some(id) {
        reviewed.set(Some(Reviewed::of(id, draft)));
    }
    Some(request)
}

/// An update of `base_version` with a placeholder command id; the retained
/// request supplies the real one.
fn update_request(topic_id: Uuid, source: Source, base_version: u64) -> UpdateArtifactWire {
    UpdateArtifactWire {
        command_id: Uuid::nil(),
        topic_id,
        base_version,
        topic_version: source.topic_version,
        official_version: source.official_version,
        generated_version: source.generated_version,
    }
}

/// A mark of `version` with a placeholder command id; the retained request
/// supplies the real one.
fn mark_request(topic_id: Uuid, source: Source, version: u64) -> MarkArtifactWire {
    MarkArtifactWire {
        command_id: Uuid::nil(),
        topic_id,
        version,
        topic_version: source.topic_version,
        official_version: source.official_version,
        generated_version: source.generated_version,
    }
}

/// The confirmation names the exact version on screen: a confirmation given
/// for an earlier newest draft does not carry over.
fn validate_confirm(fields: &Fields, version: u64) -> Result<(), Fields> {
    if fields
        .get(MARK_CONFIRM)
        .is_some_and(|confirmed| confirmed.parse::<u64>() == Ok(version))
    {
        Ok(())
    } else {
        Err(Fields::from([(
            MARK_CONFIRM.to_owned(),
            MARK_CONFIRM_MISSING.to_owned(),
        )]))
    }
}

impl Command for UpdateArtifactWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl Command for MarkArtifactWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

/// The failure line: a conflict in the command's wording, anything else in
/// the server's. An unknown outcome has no line of its own: its recovery
/// says so.
#[cfg(test)]
fn failure_text(failure: &Failure) -> Option<String> {
    match failure {
        Failure::Conflict => Some(CONFLICT_TEXT.into()),
        Failure::Unknown => None,
        Failure::Rejected(text) => Some(text.clone()),
    }
}

// ── Components ─────────────────────────────────────────────────────────────

/// The S-10 route. Mounted only while the route is open, so its live
/// re-reads cost nothing on the topic screen.
#[component]
pub fn Artifacts(topic_id: String) -> Element {
    let mut live = use_context::<crate::live_updates::LiveState>();
    let minimum = crate::live_updates::use_minimum(Some(topic_id.clone()), ARTIFACT_KINDS);
    let mut reload = use_signal(|| 0_u64);
    let mut hydrated = use_signal(|| false);
    use_effect(move || hydrated.set(true));
    let mut snapshot = use_signal(|| None::<(ArtifactsWire, String)>);
    // The cursor of the viewer's last confirmed generation, with the live
    // minimum it was confirmed under.
    let mut committed = use_signal(|| None::<(Option<String>, String)>);
    let topic = Uuid::parse_str(&topic_id).ok();
    let mut resource = use_resource(use_reactive!(|topic_id| {
        let _ = reload();
        let (minimum, from_live) = read_minimum(minimum(), committed());
        async move {
            // A burst of changes restarts this read; waiting briefly first lets
            // only the last one of the burst reach the server.
            #[cfg(feature = "web")]
            if from_live {
                gloo_timers::future::TimeoutFuture::new(300).await;
            }
            let result = crate::live_updates::read_reflected(|| {
                read_artifacts_reflected(topic_id.clone(), minimum.clone())
            })
            .await;
            if let Ok((_, cursor)) = &result {
                if from_live {
                    live.applied.set(Some(cursor.clone()));
                }
            }
            result
        }
    }));
    let response = resource.read();
    let denied = matches!(
        &*response,
        Some(Err(ServerFnError::ServerError { message, .. })) if message == "not found"
    );
    if denied {
        // Lost access removes the body at once.
        if snapshot.peek().is_some() {
            snapshot.set(None);
        }
    } else if let Some(Ok(value)) = &*response {
        if snapshot.peek().as_ref() != Some(value) {
            snapshot.set(Some(value.clone()));
        }
    }
    let failed = matches!(&*response, Some(Err(_)));
    drop(response);
    // The first successful render consumes a draft fragment once (the S-09
    // deep link); live re-reads never scroll.
    #[cfg(feature = "web")]
    {
        let mut scroll_pending = use_signal(|| true);
        use_effect(move || {
            if snapshot.read().is_none() || !*scroll_pending.peek() {
                return;
            }
            scroll_pending.set(false);
            let Some(document) = web_sys::window().and_then(|window| window.document()) else {
                return;
            };
            let Some(target) = document
                .url()
                .ok()
                .and_then(|url| url.split_once('#').map(|(_, fragment)| fragment.to_owned()))
            else {
                return;
            };
            if !target.starts_with("artifact-draft-") {
                return;
            }
            if let Some(element) = document.get_element_by_id(&target) {
                element.scroll_into_view();
            }
        });
    }
    rsx! {
        main { class: "flex-1 overflow-auto bg-surface-page font-ui text-ink",
            div { class: "mx-auto w-full max-w-4xl px-4 py-8",
                Link { to: crate::Route::Topic { id: topic_id.clone() }, class: "text-ui text-ink-soft underline", "← Topic" }
                section { id: "artifacts", "data-component": "artifacts", "data-hydrated": "{hydrated}", "aria-labelledby": "artifacts-heading", class: "mt-4",
                    h1 { id: "artifacts-heading", class: "text-display", "{HEADING}" }
                    p { id: "artifacts-scope", "{SCOPE}" }
                    p { id: "artifacts-boundary", "{BOUNDARY}" }
                    if denied {
                        p { role: "alert", "Topic unavailable" }
                    } else if let Some((data, cursor)) = snapshot() {
                        div { "data-reflected-cursor": "{cursor}",
                            p { "Topic v{data.topic_version} · Read at {utc(data.read_at_micros)}" }
                            button { r#type: "button", class: "mt-2 rounded border border-rule px-3 py-2", onclick: move |_| reload += 1, "Reload artifacts" }
                        }
                    } else if failed {
                        p { role: "alert", "Artifacts could not be loaded." }
                        button { r#type: "button", onclick: move |_| resource.restart(), "Retry artifacts" }
                    } else {
                        p { role: "status", "Loading artifacts…" }
                    }
                    // Mounted outside the branches above, so neither a live
                    // read, a reload nor lost access drops a retained request.
                    if let Some(topic) = topic {
                        ArtifactRecords { topic_id: topic, data: snapshot().map(|(data, _)| data), reload_generation: reload(),
                            oncommitted: move |cursor: String| committed.set(Some((minimum.peek().clone(), cursor)))
                        }
                    }
                    if failed && !denied && snapshot.read().is_some() {
                        p { role: "alert", "Artifacts could not be loaded." }
                        button { r#type: "button", onclick: move |_| resource.restart(), "Retry artifacts" }
                    }
                }
            }
        }
    }
}

/// The records and the generation, update and mark controllers, which stay
/// mounted while the forms come and go, while live reads replace `data` and
/// while access is lost (`data` is then `None`). Each command's form and its
/// recovery share one send path spawned from this stable scope, and an
/// update or a mark keeps what its member reviewed with its request.
#[component]
fn ArtifactRecords(
    topic_id: Uuid,
    data: Option<ArtifactsWire>,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
) -> Element {
    let generate = use_controller::<GenerateArtifactWire>(reload_generation);
    let update = use_controller::<UpdateArtifactWire>(reload_generation);
    let mark = use_controller::<MarkArtifactWire>(reload_generation);
    let update_reviewed = use_signal(|| None::<Reviewed>);
    let mark_reviewed = use_signal(|| None::<Reviewed>);
    let send = move |request: GenerateArtifactWire| {
        generate.sending();
        spawn(async move {
            if let Some(result) = generate.settle::<GenerateArtifactResultWire>(
                generate_artifact(request).await,
                CONFLICT_TEXT,
            ) {
                generate.report(true, generated_text(&result));
                oncommitted.call(result.cursor);
            }
        });
    };
    let send_update = move |request: UpdateArtifactWire| {
        update.sending();
        spawn(async move {
            if let Some(result) = update
                .settle::<UpdateArtifactResultWire>(update_artifact(request).await, UPDATE_CONFLICT)
            {
                let mut reviewed = update_reviewed;
                reviewed.set(None);
                update.report(true, updated_text(&result));
                oncommitted.call(result.cursor);
            }
        });
    };
    let send_mark = move |request: MarkArtifactWire| {
        mark.sending();
        spawn(async move {
            if let Some(result) =
                mark.settle::<MarkArtifactResultWire>(mark_artifact(request).await, MARK_CONFLICT)
            {
                let mut reviewed = mark_reviewed;
                reviewed.set(None);
                mark.report(true, marked_text(&result));
                oncommitted.call(result.cursor);
            }
        });
    };
    let recover_generate = move |_: ()| {
        if let Some(request) = generate.recover() {
            send(request);
        }
    };
    let recover_update = move |_: ()| {
        if let Some(request) = update.recover() {
            send_update(request);
        }
    };
    let recover_mark = move |_: ()| {
        if let Some(request) = mark.recover() {
            send_mark(request);
        }
    };
    rsx! {
        if let Some(data) = data {
            ArtifactsBody { topic_id, data, generate, ongenerate: send, onrecover: recover_generate,
                update, update_reviewed, onupdate: send_update, onrecoverupdate: recover_update,
                mark, mark_reviewed, onmark: send_mark, onrecovermark: recover_mark
            }
        } else {
            RetainedRecoveries { generate, ongenerate: recover_generate, update, onupdate: recover_update, mark, onmark: recover_mark }
        }
    }
}

/// While access is lost no protected text is shown: only the recovery of a
/// request whose outcome is unknown, which still sends the exact request
/// (and the server refuses it), and each command's last result.
#[component]
fn RetainedRecoveries(
    generate: Controller<GenerateArtifactWire>,
    ongenerate: EventHandler<()>,
    update: Controller<UpdateArtifactWire>,
    onupdate: EventHandler<()>,
    mark: Controller<MarkArtifactWire>,
    onmark: EventHandler<()>,
) -> Element {
    let (generate_pending, generate_unknown) = {
        let retry = generate.retry.read();
        (retry.pending, retry.unknown)
    };
    let (update_pending, update_unknown) = {
        let retry = update.retry.read();
        (retry.pending, retry.unknown)
    };
    let (mark_pending, mark_unknown) = {
        let retry = mark.retry.read();
        (retry.pending, retry.unknown)
    };
    rsx! {
        div { id: "artifact-retained",
            if generate_unknown {
                Recovery { unknown: UNKNOWN_TEXT, id: SCOPE_ID.to_owned(), wording: RECOVERY, pending: generate_pending, onretry: move |_| ongenerate.call(()) }
            }
            OutcomeLine { id: SCOPE_ID.to_owned(), slot: generate.outcome }
            if update_unknown {
                Recovery { unknown: UPDATE_UNKNOWN, id: UPDATE_ID.to_owned(), wording: UPDATE_RECOVERY, pending: update_pending, onretry: move |_| onupdate.call(()) }
            }
            OutcomeLine { id: UPDATE_ID.to_owned(), slot: update.outcome }
            if mark_unknown {
                Recovery { unknown: MARK_UNKNOWN, id: MARK_ID.to_owned(), wording: MARK_RECOVERY, pending: mark_pending, onretry: move |_| onmark.call(()) }
            }
            OutcomeLine { id: MARK_ID.to_owned(), slot: mark.outcome }
        }
    }
}

#[component]
fn ArtifactsBody(
    topic_id: Uuid,
    data: ArtifactsWire,
    generate: Controller<GenerateArtifactWire>,
    ongenerate: EventHandler<GenerateArtifactWire>,
    onrecover: EventHandler<()>,
    update: Controller<UpdateArtifactWire>,
    update_reviewed: Signal<Option<Reviewed>>,
    onupdate: EventHandler<UpdateArtifactWire>,
    onrecoverupdate: EventHandler<()>,
    mark: Controller<MarkArtifactWire>,
    mark_reviewed: Signal<Option<Reviewed>>,
    onmark: EventHandler<MarkArtifactWire>,
    onrecovermark: EventHandler<()>,
) -> Element {
    let source = Source::of(&data);
    let newest = newest_draft(&data).cloned();
    let has_drafts = !data.drafts.is_empty();
    let unavailable: Vec<u64> = data
        .drafts
        .iter()
        .filter(|draft| draft.standing == DraftStandingWire::SourceUnavailable)
        .map(|draft| draft.version)
        .collect();
    rsx! {
        OfficialSource { topic_id, official: data.official.clone() }
        section { id: "artifact-generate-section", "aria-labelledby": "artifact-generate-heading", class: "mt-5 rounded border border-rule p-5",
            h2 { id: "artifact-generate-heading", class: "text-doc-h3", "{FORM}" }
            GenerateCommand { topic_id, source, controller: generate, ongenerate, onrecover }
        }
        section { id: "artifact-update-section", "aria-labelledby": "artifact-update-heading", class: "mt-5 rounded border border-rule p-5",
            h2 { id: "artifact-update-heading", class: "text-doc-h3", "{UPDATE_HEADING}" }
            UpdateCommand { topic_id, source, newest: newest.clone(), unavailable: unavailable.clone(), has_drafts, controller: update, reviewed: update_reviewed, onupdate, onrecover: onrecoverupdate }
        }
        section { id: "artifact-mark-section", "aria-labelledby": "artifact-mark-heading", class: "mt-5 rounded border border-rule p-5",
            h2 { id: "artifact-mark-heading", class: "text-doc-h3", "{MARK_HEADING}" }
            p { id: "artifact-mark-boundary", "{MARK_BOUNDARY}" }
            MarkCommand { topic_id, source, newest, unavailable, has_drafts, controller: mark, reviewed: mark_reviewed, onmark, onrecover: onrecovermark }
        }
        section { id: "artifact-panel", "aria-labelledby": "artifact-panel-heading", class: "mt-5 rounded border border-rule p-5",
            h2 { id: "artifact-panel-heading", class: "text-doc-h3", "PRD drafts" }
            if data.drafts.is_empty() {
                p { id: "artifact-drafts-none", "{NO_DRAFTS}" }
            } else {
                ol { id: "artifact-drafts", class: "mt-4 flex flex-col gap-4",
                    for draft in data.drafts.iter() {
                        DraftItem { key: "{draft.version}", topic_id, draft: draft.clone() }
                    }
                }
            }
        }
    }
}

/// The current official record as the source a draft is composed from, in
/// its own labels apart from every draft's text.
#[component]
fn OfficialSource(topic_id: Uuid, official: Option<ArtifactOfficialWire>) -> Element {
    rsx! {
        section { id: "artifact-official", "aria-labelledby": "artifact-official-heading", class: "mt-5 rounded border border-rule p-5",
            if let Some(official) = official {
                h2 { id: "artifact-official-heading", class: "text-doc-h3", "Official decision content" }
                p { id: "artifact-official-versions", "Official version {official.official_version} · Decision wording v{official.wording_version} · Official at topic v{official.topic_version}" }
                h3 { class: "mt-3 font-semibold", "Official wording" }
                p { id: "artifact-official-wording", class: "whitespace-pre-wrap", "{official.wording}" }
                h3 { class: "mt-3 font-semibold", "Official conditions" }
                p { id: "artifact-official-conditions", class: "whitespace-pre-wrap", "{official.conditions.as_deref().unwrap_or(NONE_STATED)}" }
                h3 { class: "mt-3 font-semibold", "Official uncertainty" }
                p { id: "artifact-official-uncertainty", class: "whitespace-pre-wrap", "{official.uncertainty.as_deref().unwrap_or(NONE_STATED)}" }
            } else {
                h2 { id: "artifact-official-heading", class: "text-doc-h3", "{NO_OFFICIAL_HEADING}" }
                p { id: "artifact-official-none", "{NO_OFFICIAL_REASON}" }
            }
            a { id: "artifact-official-link", class: "mt-3 block underline", href: "{official_href(topic_id)}", "{OPEN_OFFICIAL}" }
        }
    }
}

/// The closed form, or after an unknown outcome, in its place, the action
/// that sends the exact retained request again.
#[component]
fn GenerateCommand(
    topic_id: Uuid,
    source: Source,
    controller: Controller<GenerateArtifactWire>,
    ongenerate: EventHandler<GenerateArtifactWire>,
    onrecover: EventHandler<()>,
) -> Element {
    let Controller {
        mut retry,
        fields,
        mut errors,
        ..
    } = controller;
    let (pending, unknown) = {
        let retry = retry.read();
        (retry.pending, retry.unknown)
    };
    let disabled = pending || !source.has_official;
    rsx! {
        if !unknown {
            details { class: "mt-4 rounded border border-rule p-4",
                summary { "{FORM}" }
                p { id: "artifact-generate-help", "{FORM_HELP}" }
                if !source.has_official {
                    p { id: "artifact-generate-disabled", "{NO_OFFICIAL_REASON}" }
                }
                form { "aria-label": "{FORM}", "aria-describedby": "artifact-generate-help",
                    onsubmit: move |event| {
                        event.prevent_default();
                        if !source.has_official {
                            return;
                        }
                        let kind = match validate_kind(&fields.read()) {
                            Ok(kind) => kind,
                            Err(found) => { errors.set(found); return; }
                        };
                        errors.write().clear();
                        // The request is fixed by what was read: unchanged input
                        // keeps its command, a changed read starts a new one.
                        let request = retry.write().submit(0, |_| generate_request(topic_id, source, kind));
                        if let Some(request) = request { ongenerate.call(request); }
                    },
                    fieldset { disabled: pending,
                        Choice { name: KIND, options: vec![(KIND_VALUE.to_owned(), KIND_LABEL.to_owned())], fields, errors, scope: SCOPE_ID.to_owned() }
                        button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3", disabled,
                            "aria-describedby": (!source.has_official).then_some("artifact-generate-disabled"),
                            if pending { "Generating…" } else { "Generate PRD draft" }
                        }
                    }
                }
            }
        }
        if unknown {
            Recovery { unknown: UNKNOWN_TEXT, id: SCOPE_ID.to_owned(), wording: RECOVERY, pending, onretry: move |_| onrecover.call(()) }
        }
        OutcomeLine { id: SCOPE_ID.to_owned(), slot: controller.outcome }
    }
}

/// The closed update form of the newest draft while the current input asks
/// something of it, or after an unknown outcome, in its place, the parts the
/// member reviewed and the action that sends the exact retained request
/// again. The server judges the parts on its own snapshot; the request names
/// only the reviewed draft and the versions read.
#[component]
fn UpdateCommand(
    topic_id: Uuid,
    source: Source,
    newest: Option<ArtifactDraftWire>,
    unavailable: Vec<u64>,
    has_drafts: bool,
    controller: Controller<UpdateArtifactWire>,
    reviewed: Signal<Option<Reviewed>>,
    onupdate: EventHandler<UpdateArtifactWire>,
    onrecover: EventHandler<()>,
) -> Element {
    let (pending, unknown) = {
        let retry = controller.retry.read();
        (retry.pending, retry.unknown)
    };
    let retained = retained_reviewed(&controller.retry.read(), reviewed.read().as_ref());
    let target = newest.filter(|draft| draft.pending.is_some());
    rsx! {
        if !unknown {
            if let Some(draft) = &target {
                details { class: "mt-4 rounded border border-rule p-4",
                    summary { "{UPDATE_FORM}" }
                    p { id: "artifact-update-help", "{UPDATE_HELP}" }
                    form { "aria-label": "{UPDATE_FORM}", "aria-describedby": "artifact-update-help",
                        onsubmit: {
                            let draft = draft.clone();
                            move |event: Event<FormData>| {
                                event.prevent_default();
                                // Unchanged input keeps its command and its
                                // baseline; a changed read starts a new one.
                                let candidate = update_request(topic_id, source, draft.version);
                                if let Some(request) = submit_reviewed(controller, reviewed, candidate, &draft) {
                                    onupdate.call(request);
                                }
                            }
                        },
                        fieldset { disabled: pending,
                            button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3", disabled: pending,
                                if pending { "Updating…" } else { "{update_button(draft.version)}" }
                            }
                        }
                    }
                }
            } else {
                if has_drafts {
                    p { id: "artifact-update-none", "{UPDATE_NONE}" }
                } else {
                    p { id: "artifact-update-no-draft", "{NO_DRAFT}" }
                }
            }
        }
        if let Some(reviewed) = retained {
            ReviewedBaseline { unavailable: unavailable.contains(&reviewed.version), id: "artifact-update-reviewed".to_owned(), reviewed }
        }
        if unknown {
            Recovery { unknown: UPDATE_UNKNOWN, id: UPDATE_ID.to_owned(), wording: UPDATE_RECOVERY, pending, onretry: move |_| onrecover.call(()) }
        }
        OutcomeLine { id: UPDATE_ID.to_owned(), slot: controller.outcome }
    }
}

/// The closed mark form of the newest unmarked draft, with its explicit
/// confirmation that the member reviewed that exact version, or after an
/// unknown outcome, in its place, the version the member reviewed and the
/// action that sends the exact retained request again.
#[component]
fn MarkCommand(
    topic_id: Uuid,
    source: Source,
    newest: Option<ArtifactDraftWire>,
    unavailable: Vec<u64>,
    has_drafts: bool,
    controller: Controller<MarkArtifactWire>,
    reviewed: Signal<Option<Reviewed>>,
    onmark: EventHandler<MarkArtifactWire>,
    onrecover: EventHandler<()>,
) -> Element {
    let Controller {
        fields, mut errors, ..
    } = controller;
    let (pending, unknown) = {
        let retry = controller.retry.read();
        (retry.pending, retry.unknown)
    };
    let retained = retained_reviewed(&controller.retry.read(), reviewed.read().as_ref());
    let target = newest.filter(|draft| {
        draft.status == ArtifactStatusWire::Draft
            && draft.standing != DraftStandingWire::SourceUnavailable
    });
    let confirmed = target
        .as_ref()
        .is_some_and(|draft| validate_confirm(&fields.read(), draft.version).is_ok());
    let confirm_error = errors.read().get(MARK_CONFIRM).cloned();
    rsx! {
        if !unknown {
            if let Some(draft) = &target {
                details { class: "mt-4 rounded border border-rule p-4",
                    summary { "{MARK_FORM}" }
                    p { id: "artifact-mark-help", "{MARK_HELP}" }
                    form { "aria-label": "{MARK_FORM}", "aria-describedby": "artifact-mark-help",
                        onsubmit: {
                            let draft = draft.clone();
                            move |event: Event<FormData>| {
                                event.prevent_default();
                                if let Err(found) = validate_confirm(&fields.read(), draft.version) {
                                    errors.set(found);
                                    return;
                                }
                                errors.write().clear();
                                let candidate = mark_request(topic_id, source, draft.version);
                                if let Some(request) = submit_reviewed(controller, reviewed, candidate, &draft) {
                                    onmark.call(request);
                                }
                            }
                        },
                        fieldset { disabled: pending,
                            label { class: "block",
                                input { r#type: "checkbox", name: "{MARK_CONFIRM}", checked: confirmed,
                                    "aria-describedby": confirm_error.is_some().then_some("artifact-mark-confirm-error"),
                                    onchange: {
                                        let version = draft.version;
                                        move |event: Event<FormData>| {
                                            let mut fields = fields;
                                            if event.checked() {
                                                fields.write().insert(MARK_CONFIRM.to_owned(), version.to_string());
                                            } else {
                                                fields.write().remove(MARK_CONFIRM);
                                            }
                                            errors.write().remove(MARK_CONFIRM);
                                        }
                                    }
                                }
                                "{confirm_label(draft.version)}"
                            }
                            if let Some(error) = &confirm_error {
                                p { id: "artifact-mark-confirm-error", role: "alert", "{error}" }
                            }
                            button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3", disabled: pending,
                                if pending { "Marking…" } else { "{mark_button(draft.version)}" }
                            }
                        }
                    }
                }
            } else {
                if has_drafts {
                    p { id: "artifact-mark-none", "{MARK_NONE}" }
                } else {
                    p { id: "artifact-mark-no-draft", "{NO_DRAFT}" }
                }
            }
        }
        if let Some(reviewed) = retained {
            ReviewedBaseline { unavailable: unavailable.contains(&reviewed.version), id: "artifact-mark-reviewed".to_owned(), reviewed }
        }
        if unknown {
            Recovery { unknown: MARK_UNKNOWN, id: MARK_ID.to_owned(), wording: MARK_RECOVERY, pending, onretry: move |_| onrecover.call(()) }
        }
        OutcomeLine { id: MARK_ID.to_owned(), slot: controller.outcome }
    }
}

/// What the member reviewed when the retained request was sent: the draft
/// version and its affected parts with their causes. It stays beside the
/// request while it is in flight or unknown, whatever later reads show.
#[component]
fn ReviewedBaseline(id: String, reviewed: Reviewed, unavailable: bool) -> Element {
    // The retained request keeps its baseline for a byte-identical retry, but
    // a version whose source can no longer be shown presents none of it.
    if unavailable {
        return rsx! {
            section { id: "{id}", class: "mt-4 rounded border border-rule p-4",
                p { "data-record-kind": "reviewed_version", "{reviewed_text(&reviewed)}" }
                p { "data-record-kind": "reviewed_unavailable", role: "status", "{SOURCE_UNAVAILABLE}" }
            }
        };
    }
    rsx! {
        section { id: "{id}", class: "mt-4 rounded border border-rule p-4",
            p { "data-record-kind": "reviewed_version", "{reviewed_text(&reviewed)}" }
            if reviewed.undetermined {
                p { "data-record-kind": "reviewed_undetermined", "{UNDETERMINED_BADGE}" }
            }
            if !reviewed.parts.is_empty() {
                ul { id: "{id}-parts", class: "flex flex-col gap-2",
                    for (index, part) in reviewed.parts.iter().enumerate() {
                        li { key: "{index}", "data-part": "{part_slug(Some(&part.heading))}",
                            p { "data-record-kind": "reviewed_part", "Affected part: {part.heading}" }
                            for (position, cause) in part.causes.iter().enumerate() {
                                p { key: "{position}", "data-record-kind": "reviewed_cause", "Cause: {cause}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One listed draft: its independent status badges beside the mark
/// boundary, its labels, what the current input asks of it, its text under
/// its own label, the comparison with its base for an updated draft, then the
/// lineage and basis of each template section.
#[component]
fn DraftItem(topic_id: Uuid, draft: ArtifactDraftWire) -> Element {
    let standing = standing_attr(draft.standing);
    let line = standing_line(draft.standing);
    let status = badges(&draft);
    rsx! {
        li { id: "artifact-draft-{draft.version}", "data-draft-version": "{draft.version}", "data-draft-standing": "{standing}", class: "rounded border border-rule p-4",
            h3 { class: "font-semibold", "{draft.kind} draft v{draft.version}" }
            ul { id: "artifact-draft-{draft.version}-status", "aria-label": "Artifact status of {draft.kind} draft v{draft.version}", class: "flex flex-wrap gap-2",
                for (badge, text) in status {
                    li { key: "{badge}", "data-badge": "{badge}", class: "rounded border border-rule px-2", "{text}" }
                }
            }
            p { id: "artifact-draft-{draft.version}-mark-boundary", "data-record-kind": "mark_boundary", "{MARK_BOUNDARY}" }
            if let Some(mark) = &draft.mark {
                p { id: "artifact-draft-{draft.version}-mark", "data-record-kind": "draft_mark", "{mark_text(mark)}" }
            }
            p { "data-record-kind": "draft_label", "{DRAFT_NOT_OFFICIAL}" }
            p { "data-record-kind": "draft_label_fact", "{GENERATION_FACT}" }
            p { "data-record-kind": "draft_basis", "{BASED_ON}: {source_text(&draft)}" }
            if let Some(line) = line {
                p { "data-record-kind": "draft_standing", role: "status", "{line}" }
            }
            if draft.standing == DraftStandingWire::ReviewNeeded {
                p { "data-record-kind": "draft_not_current", "{NOT_CURRENT}" }
            }
            if let Some(pending) = &draft.pending {
                section { id: "artifact-draft-{draft.version}-pending", class: "mt-3",
                    h4 { class: "font-semibold", "{PENDING_HEADING}" }
                    if pending.undetermined {
                        p { "data-record-kind": "pending_undetermined", "{PENDING_UNDETERMINED}" }
                    }
                    if !pending.parts.is_empty() {
                        ul { id: "artifact-draft-{draft.version}-pending-parts", class: "flex flex-col gap-2",
                            for (index, part) in pending.parts.iter().enumerate() {
                                li { key: "{index}", "data-part": "{part_slug(Some(&part.heading))}",
                                    p { "data-record-kind": "pending_part", "Affected part: {part.heading}" }
                                    for (position, cause) in part.causes.iter().enumerate() {
                                        p { key: "{position}", "data-record-kind": "pending_cause", "Cause: {cause}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if let Some(body) = draft.body.as_deref() {
                h4 { class: "mt-3 font-semibold", "Draft text (generated, not the official wording)" }
                pre { id: "artifact-draft-{draft.version}-body", class: "whitespace-pre-wrap", "{body}" }
            }
            if let Some(update) = &draft.update {
                section { id: "artifact-draft-{draft.version}-update", class: "mt-3",
                    h4 { class: "font-semibold", "{COMPARISON}" }
                    p { id: "artifact-draft-{draft.version}-update-base", "data-record-kind": "update_base", "{based_on_draft_text(update)}" }
                    if update.diff_hidden {
                        p { id: "artifact-draft-{draft.version}-update-hidden", role: "status", "{COMPARISON_UNAVAILABLE}" }
                    } else {
                        ol { id: "artifact-draft-{draft.version}-parts", class: "flex flex-col gap-2",
                            for (index, part) in update.parts.iter().enumerate() {
                                li { key: "{index}", "data-part": "{part_slug(Some(&part.heading))}", "data-part-change": if part.changed { "changed" } else { "unchanged" }, "data-part-regenerated": "{part.regenerated}",
                                    h5 { class: "font-semibold", "{part.heading}" }
                                    p { "data-record-kind": "part_change", "{part_change_text(part)}" }
                                    if !part.regenerated {
                                        p { "data-record-kind": "part_kept", "{PART_KEPT}" }
                                    }
                                    for (position, cause) in part.causes.iter().enumerate() {
                                        p { key: "{position}", "data-record-kind": "part_cause", "Cause: {cause}" }
                                    }
                                    if let Some(before) = &part.before {
                                        h6 { class: "font-semibold", "Before" }
                                        pre { "data-side": "before", class: "whitespace-pre-wrap", "{before}" }
                                    }
                                    if let Some(after) = &part.after {
                                        h6 { class: "font-semibold", "After" }
                                        pre { "data-side": "after", class: "whitespace-pre-wrap", "{after}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if draft.standing != DraftStandingWire::SourceUnavailable {
                h4 { class: "mt-3 font-semibold", "{LINEAGE}" }
                ul { id: "artifact-draft-{draft.version}-lineage", class: "flex flex-col gap-2",
                    for (index, section) in draft.sections.iter().enumerate() {
                        li { key: "{index}", "data-section": "{section.heading}",
                            h5 { class: "font-semibold", "{section.heading}" }
                            p { "data-record-kind": "section_basis", "{basis_text(&section.basis)}" }
                            if section.lineage.is_empty() {
                                p { "{NO_INPUTS}" }
                            } else {
                                ul {
                                    for (position, entry) in section.lineage.iter().enumerate() {
                                        li { key: "{position}", "{lineage_text(entry)}" }
                                    }
                                }
                            }
                        }
                    }
                }
                h4 { class: "mt-3 font-semibold", "{IMPACT_HEADING}" }
                if draft.impacts_unavailable {
                    p { id: "artifact-draft-{draft.version}-impacts-unavailable", role: "status", "{IMPACTS_UNAVAILABLE}" }
                } else if draft.impacts.is_empty() {
                    p { id: "artifact-draft-{draft.version}-no-impacts", "{NO_IMPACTS}" }
                } else {
                    ul { id: "artifact-draft-{draft.version}-impacts", class: "flex flex-col gap-2",
                        for (index, impact) in draft.impacts.iter().enumerate() {
                            li { key: "{index}", "data-impact-part": if impact.part.is_some() { "determined" } else { "undetermined" },
                                p { "data-record-kind": "impact_status", "{IMPACT_REVIEW_NEEDED}" }
                                p { "data-record-kind": "impact_part", "{impact_part_text(impact)}" }
                                p { "data-record-kind": "impact_cause", "{impact_cause_text(impact)}" }
                                if let Some(reconsideration) = &impact.reconsideration {
                                    p { "data-record-kind": "impact_reconsideration", "{impact_reconsideration_text(reconsideration)}" }
                                }
                                p { "data-record-kind": "impact_versions", "{impact_versions_text(impact)}" }
                                if let Some(version) = impact.change_topic_version {
                                    a { class: "underline", href: "{change_href(topic_id, version)}", "{OPEN_CHANGE}" }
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
mod tests;
