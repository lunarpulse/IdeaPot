// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-06 relations and links: a directed, typed relation from one meaning at
//! an exact version to another, and a link from a meaning at an exact version
//! to a claim, the decision wording, the official record or a client
//! statement. Both carry an optional condition a member wrote (never a
//! verified fact), chosen sources, versions with reasons and a retraction
//! with a reason. The direction of a relation is always written out in words.
//!
//! Relations are shared topic content: a read that succeeded with none says
//! so. Links are only the ones the viewer may see; a hidden link is absent
//! with no empty-state text, placeholder or count, so nothing renders for an
//! empty link list.
//!
//! Every request carries the selection exactly as it was pinned at the first
//! edit: the meaning ends and the target with the versions shown in their
//! options, the `candidate_snapshot` of the sources, the `target_snapshot` and
//! `link_snapshot` of the read the target and the link number came from, and
//! the version of the row being corrected or retracted. A later read never
//! re-bases any of them: a stale pin goes to the server and comes back as a
//! conflict, and only an explicit reload then forgets the command.
//!
//! The two record commands belong to `RelationRecords`, which stays mounted
//! while the read comes and goes, so a live update, a reload or lost access
//! never drops a request whose outcome is unknown; only sending that exact
//! request again confirms it. The correction and retraction commands belong
//! to the row (keyed by the relation number or the link number) and go with
//! it when access is lost (the server would refuse them anyway).
use super::{
    pin_draft, preselected_sources, selected_of, snapshot_of, source_error, source_text,
    sources_of, text_of, toggled, use_pick_reset, Candidates, Pick, SourceChoices, SourcePick,
    CLAIM_STATE, CONDITION_FACT, PREVIOUS, RECORDED_BY, SOURCES, VERSION,
};
use crate::command::{
    check, check_original, use_controller, Command, Controller, OutcomeLine, Recovery,
    RecoveryWording, Retry, Wording,
};
use crate::workbench::{field_error_id, FieldError, Fields};
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::concept::*;
use std::collections::BTreeSet;
use std::rc::Rc;

// ── Wording ────────────────────────────────────────────────────────────────

const HEADING: &str = "Relations and links";
const HEADING_ID: &str = "relations-links-heading";
const NOTE: &str = "Conditions and if premises are not verified facts.";
const NO_RELATIONS: &str = "No relations recorded yet.";
const CONFLICT_TEXT: &str = "The relation, target or source changed. Reload and choose again.";
const UNAVAILABLE: &str = "The selected target or source is unavailable.";
/// The server's sentences that `UNAVAILABLE` stands for.
const SERVER_UNAVAILABLE: [&str; 2] = [CONCEPT_TARGET_UNAVAILABLE, CONCEPT_SOURCE_UNAVAILABLE];
const PUBLIC_WARNING: &str =
    "This relation, condition and change reason will be visible to all current topic members.";

/// A retraction carries no relation or condition, only the reason.
const RETRACT_WARNING: &str = "This change reason will be visible to all current topic members.";

const RECORD_RELATION: &str = "Record relation";
const CORRECT_RELATION: &str = "Correct relation";
const RETRACT_RELATION: &str = "Retract relation";
const LINK_MEANING: &str = "Link meaning";
const CORRECT_LINK: &str = "Correct link";
const RETRACT_LINK: &str = "Retract link";

const RELATION_RECORDED: &str = "Relation recorded.";
const RELATION_CORRECTED: &str = "Relation corrected.";
const RELATION_RETRACTED: &str = "Relation retracted.";
const LINK_RECORDED: &str = "Link recorded.";
const LINK_CORRECTED: &str = "Link corrected.";
const LINK_RETRACTED: &str = "Link retracted.";

const FROM: &str = "From meaning";
const RELATION_TYPE: &str = "Relation type";
const TO: &str = "To meaning";
const CONDITION: &str = "Condition (optional)";
const LINKED_TARGET: &str = "Linked target";
const TARGET_VERSION: &str = "Target version";
const CHANGE_REASON: &str = "Change reason";
const RECORDED_VERSION: &str = "Recorded version";
const CURRENT_VERSION: &str = "Current version";
const RETRACTED: &str = "Retracted";
const CHANGED: &str = "Changed";
const SUPERSEDED: &str = "Superseded";
const TARGET_TEXT: &str = "Target text";
const UNCERTAINTY: &str = "Uncertainty";
const STANDING: &str = "Standing";

const CHOOSE_MEANING: &str = "Choose a meaning.";
const CHOOSE_TYPE: &str = "Choose a relation type.";
const CHOOSE_TARGET: &str = "Choose a target.";
const SELF_RELATION: &str = "A meaning cannot be related to itself.";
/// The label of a pinned choice a later read no longer offers.
const STALE_CHOICE: &str = "Chosen earlier, no longer offered";

/// The server's wording for an empty, control-character and too long text.
const CONDITION_WORDING: Wording = [
    "Enter the condition.",
    "Remove control characters from the condition.",
    "Keep the condition to 4000 characters or fewer.",
];
const REASON_WORDING: Wording = [
    "Enter why this is changed.",
    "Remove control characters from the reason.",
    "Keep the reason to 1000 characters or fewer.",
];

const RELATION_RECORD_ID: &str = "relation-record";
const LINK_RECORD_ID: &str = "link-record";

const RECORD_RELATION_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Retry recording the relation to confirm sends your earlier request unchanged; it cannot record a second relation.",
    label: "Retry recording the relation to confirm",
    busy: "Confirming the relation…",
};
const CORRECT_RELATION_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Retry correcting the relation to confirm sends your earlier request unchanged; it cannot record a second correction.",
    label: "Retry correcting the relation to confirm",
    busy: "Confirming the correction…",
};
const RETRACT_RELATION_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Retry retracting the relation to confirm sends your earlier request unchanged; it cannot record a second retraction.",
    label: "Retry retracting the relation to confirm",
    busy: "Confirming the retraction…",
};
const RECORD_LINK_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Retry linking the meaning to confirm sends your earlier request unchanged; it cannot record a second link.",
    label: "Retry linking the meaning to confirm",
    busy: "Confirming the link…",
};
const CORRECT_LINK_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Retry correcting the link to confirm sends your earlier request unchanged; it cannot record a second correction.",
    label: "Retry correcting the link to confirm",
    busy: "Confirming the correction…",
};
const RETRACT_LINK_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Retry retracting the link to confirm sends your earlier request unchanged; it cannot record a second retraction.",
    label: "Retry retracting the link to confirm",
    busy: "Confirming the retraction…",
};
const RECORD_RELATION_UNKNOWN: &str =
    "Outcome unknown. Retry recording the relation to confirm it before recording another.";
const CORRECT_RELATION_UNKNOWN: &str =
    "Outcome unknown. Retry correcting the relation to confirm it before correcting again.";
const RETRACT_RELATION_UNKNOWN: &str =
    "Outcome unknown. Retry retracting the relation to confirm it before retracting again.";
const RECORD_LINK_UNKNOWN: &str =
    "Outcome unknown. Retry linking the meaning to confirm it before linking another.";
const CORRECT_LINK_UNKNOWN: &str =
    "Outcome unknown. Retry correcting the link to confirm it before correcting again.";
const RETRACT_LINK_UNKNOWN: &str =
    "Outcome unknown. Retry retracting the link to confirm it before retracting again.";

/// The server's two "unavailable" sentences in the screen's one sentence;
/// every other answer stays as the server wrote it.
fn unavailable_wording<R>(sent: Result<R, ServerFnError>) -> Result<R, ServerFnError> {
    sent.map_err(|error| match error {
        ServerFnError::ServerError { message, .. }
            if SERVER_UNAVAILABLE.contains(&message.as_str()) =>
        {
            ServerFnError::new(UNAVAILABLE)
        }
        other => other,
    })
}

// ── Relation types ─────────────────────────────────────────────────────────

const TYPES: [RelationTypeWire; 3] = [
    RelationTypeWire::DependsOn,
    RelationTypeWire::Disputes,
    RelationTypeWire::RelatedTo,
];

/// The option value of a relation type: the wire enum's own name.
fn type_key(relation_type: RelationTypeWire) -> &'static str {
    match relation_type {
        RelationTypeWire::DependsOn => "depends_on",
        RelationTypeWire::Disputes => "disputes",
        RelationTypeWire::RelatedTo => "related_to",
    }
}

fn type_of(key: &str) -> Option<RelationTypeWire> {
    TYPES
        .into_iter()
        .find(|relation_type| type_key(*relation_type) == key)
}

fn type_label(relation_type: RelationTypeWire) -> &'static str {
    match relation_type {
        RelationTypeWire::DependsOn => "Depends on",
        RelationTypeWire::Disputes => "Disputes",
        RelationTypeWire::RelatedTo => "Related to",
    }
}

/// The words between the two ends of a relation's sentence; the direction
/// runs from the first end to the second.
fn type_verb(relation_type: RelationTypeWire) -> &'static str {
    match relation_type {
        RelationTypeWire::DependsOn => "depends on",
        RelationTypeWire::Disputes => "disputes",
        RelationTypeWire::RelatedTo => "is related to",
    }
}

fn type_options() -> Vec<(String, String)> {
    TYPES
        .iter()
        .map(|relation_type| {
            (
                type_key(*relation_type).to_owned(),
                type_label(*relation_type).to_owned(),
            )
        })
        .collect()
}

// ── Meaning ends ───────────────────────────────────────────────────────────

/// The option value of a meaning end: the exact `(concept, meaning, version)`
/// the member saw, so a retained request resubmits exactly that.
fn end_key(end: &MeaningEndWire) -> String {
    format!("{}-{}-{}", end.concept, end.meaning, end.version)
}

fn end_of(key: &str) -> Option<MeaningEndWire> {
    let mut parts = key.split('-').map(str::parse::<u64>);
    let end = MeaningEndWire {
        concept: parts.next()?.ok()?,
        meaning: parts.next()?.ok()?,
        version: parts.next()?.ok()?,
    };
    parts.next().is_none().then_some(end)
}

/// A meaning end by its numbers and the term of its concept in the same read
/// (numbers only when the read has no such concept).
fn end_label(end: &MeaningEndWire, concepts: &[ConceptWire]) -> String {
    match concepts
        .iter()
        .find(|concept| concept.concept == end.concept)
    {
        Some(concept) => format!(
            "Concept {} “{}” · meaning {} · version {}",
            end.concept, concept.term, end.meaning, end.version
        ),
        None => format!(
            "Concept {} · meaning {} · version {}",
            end.concept, end.meaning, end.version
        ),
    }
}

/// Every meaning of the read at its current version, the only ends a command
/// may name.
fn current_ends(concepts: &[ConceptWire]) -> Vec<MeaningEndWire> {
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

fn end_options(concepts: &[ConceptWire]) -> Vec<(String, String)> {
    current_ends(concepts)
        .iter()
        .map(|end| (end_key(end), end_label(end, concepts)))
        .collect()
}

fn selectable(end: &MeaningEndWire, concepts: &[ConceptWire]) -> bool {
    current_ends(concepts).contains(end)
}

/// A relation version as one sentence with its direction in words.
fn relation_sentence(version: &RelationVersionWire, concepts: &[ConceptWire]) -> String {
    format!(
        "{} {} {}",
        end_label(&version.from, concepts),
        type_verb(version.relation_type),
        end_label(&version.to, concepts)
    )
}

// ── Link targets ───────────────────────────────────────────────────────────

const KINDS: [LinkTargetKindWire; 4] = [
    LinkTargetKindWire::Claim,
    LinkTargetKindWire::Decision,
    LinkTargetKindWire::Official,
    LinkTargetKindWire::Statement,
];

fn kind_key(kind: LinkTargetKindWire) -> &'static str {
    match kind {
        LinkTargetKindWire::Claim => "claim",
        LinkTargetKindWire::Decision => "decision",
        LinkTargetKindWire::Official => "official",
        LinkTargetKindWire::Statement => "statement",
    }
}

/// The option value of a target: its kind, number and the version shown.
fn target_key(kind: LinkTargetKindWire, handle: u64, version: u64) -> String {
    format!("{}-{handle}-{version}", kind_key(kind))
}

fn target_of(key: &str) -> Option<LinkTargetChoiceWire> {
    let mut parts = key.split('-');
    let named = parts.next()?;
    let kind = KINDS.into_iter().find(|kind| kind_key(*kind) == named)?;
    let handle = parts.next()?.parse().ok()?;
    let version = parts.next()?.parse().ok()?;
    parts.next().is_none().then_some(LinkTargetChoiceWire {
        kind,
        handle,
        version,
    })
}

fn target_name(kind: LinkTargetKindWire, handle: u64) -> String {
    match kind {
        LinkTargetKindWire::Claim => format!("Claim {handle}"),
        LinkTargetKindWire::Decision => "Decision wording".to_owned(),
        LinkTargetKindWire::Official => "Official record".to_owned(),
        LinkTargetKindWire::Statement => format!("Client statement {handle}"),
    }
}

fn target_phrase(kind: LinkTargetKindWire, handle: u64) -> String {
    match kind {
        LinkTargetKindWire::Claim => format!("claim {handle}"),
        LinkTargetKindWire::Decision => "the decision wording".to_owned(),
        LinkTargetKindWire::Official => "the official record".to_owned(),
        LinkTargetKindWire::Statement => format!("client statement {handle}"),
    }
}

/// One line of at most 80 characters of a text, for an option.
fn excerpt(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() > 80 {
        format!("{}…", line.chars().take(80).collect::<String>())
    } else {
        line
    }
}

/// `{Kind}: {text excerpt} · version {v}`, then a claim's state and condition
/// and any uncertainty or standing exactly as the read gives them, labelled,
/// never as a verified fact.
fn candidate_label(candidate: &LinkTargetCandidateWire) -> String {
    let name = target_name(candidate.kind, candidate.handle);
    let mut parts = vec![match &candidate.text {
        Some(text) => format!("{name}: {} · version {}", excerpt(text), candidate.version),
        None => format!("{name} · version {}", candidate.version),
    }];
    for (label, value) in [
        (CLAIM_STATE, &candidate.epistemic_state),
        (CONDITION_FACT, &candidate.condition),
        (UNCERTAINTY, &candidate.uncertainty),
        (STANDING, &candidate.standing),
    ] {
        if let Some(value) = value {
            parts.push(format!("{label}: {}", excerpt(value)));
        }
    }
    parts.join(" · ")
}

fn target_options(candidates: &[LinkTargetCandidateWire]) -> Vec<(String, String)> {
    candidates
        .iter()
        .map(|candidate| {
            (
                target_key(candidate.kind, candidate.handle, candidate.version),
                candidate_label(candidate),
            )
        })
        .collect()
}

/// A link version as one sentence: the meaning and what it links to.
fn link_sentence(version: &LinkVersionWire, concepts: &[ConceptWire]) -> String {
    format!(
        "{} links to {}",
        end_label(&version.meaning, concepts),
        target_phrase(version.target.kind, version.target.handle)
    )
}

/// Where a link's target is read. The topic page and the client relay page
/// have no anchor for one claim, the decision, the official record or one
/// statement, so navigation is to the page (section-level) that holds it;
/// no id anchor is invented and no id is shown.
fn navigation(kind: LinkTargetKindWire, handle: u64, topic_id: Uuid) -> (crate::Route, String) {
    let topic = topic_id.to_string();
    match kind {
        LinkTargetKindWire::Claim => (
            crate::Route::Evidence { topic_id: topic },
            "Open claims in the topic".to_owned(),
        ),
        LinkTargetKindWire::Decision => (
            crate::Route::Decision { topic_id: topic },
            "Open the decision in the topic".to_owned(),
        ),
        LinkTargetKindWire::Official => (
            crate::Route::Topic { id: topic },
            "Open the official record in the topic".to_owned(),
        ),
        LinkTargetKindWire::Statement => (
            crate::Route::ClientRelay { topic_id: topic },
            format!("Open client statement {handle} in client relay"),
        ),
    }
}

// ── Client validation: the server's limits, order and wording ──────────────

/// A relation's checked input; `reason` is empty for a new relation.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RelationInput {
    from: MeaningEndWire,
    to: MeaningEndWire,
    relation_type: RelationTypeWire,
    condition: String,
    reason: String,
}

/// A link's checked input; `reason` is empty for a new link.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LinkInput {
    meaning: MeaningEndWire,
    target: LinkTargetChoiceWire,
    condition: String,
    reason: String,
}

fn chosen<T>(
    errors: &mut Fields,
    fields: &Fields,
    name: &'static str,
    parse: fn(&str) -> Option<T>,
    message: &'static str,
) -> Option<T> {
    let found = parse(&text_of(fields, name));
    if found.is_none() {
        errors.insert(name.into(), message.into());
    }
    found
}

/// An optional condition: control characters are refused in what was typed
/// before trimming, an empty one is no condition (sent as empty), otherwise
/// the trimmed text within the limit.
fn checked_condition(errors: &mut Fields, fields: &Fields) -> Option<String> {
    let raw = text_of(fields, CONDITION);
    if ideapot_wire::client_text_has_controls(&raw, true) {
        errors.insert(CONDITION.into(), CONDITION_WORDING[1].into());
        return None;
    }
    if raw.trim().is_empty() {
        return Some(String::new());
    }
    check(
        errors,
        CONDITION,
        &raw,
        CONCEPT_CONDITION_MAX_CHARS,
        true,
        CONDITION_WORDING,
    )
}

/// The required change reason of a correction or retraction; none for a
/// record command.
fn checked_reason(errors: &mut Fields, fields: &Fields, required: bool) -> Option<String> {
    if !required {
        return Some(String::new());
    }
    check_original(
        errors,
        CHANGE_REASON,
        &text_of(fields, CHANGE_REASON),
        CONCEPT_REASON_MAX_CHARS,
        true,
        REASON_WORDING,
    )
}

/// The choices, then the condition, the reason and the sources in the
/// server's order, then a meaning related to itself.
fn validate_relation(
    fields: &Fields,
    sources: &[ConceptSourceChoiceWire],
    reason: bool,
) -> Result<RelationInput, Fields> {
    let mut errors = Fields::new();
    let from = chosen(&mut errors, fields, FROM, end_of, CHOOSE_MEANING);
    let relation_type = chosen(&mut errors, fields, RELATION_TYPE, type_of, CHOOSE_TYPE);
    let to = chosen(&mut errors, fields, TO, end_of, CHOOSE_MEANING);
    let condition = checked_condition(&mut errors, fields);
    let reason = checked_reason(&mut errors, fields, reason);
    source_error(&mut errors, sources);
    if let (Some(from), Some(to)) = (from, to) {
        if from.meaning == to.meaning {
            errors.insert(TO.into(), SELF_RELATION.into());
        }
    }
    match (from, to, relation_type, condition, reason) {
        (Some(from), Some(to), Some(relation_type), Some(condition), Some(reason))
            if errors.is_empty() =>
        {
            Ok(RelationInput {
                from,
                to,
                relation_type,
                condition,
                reason,
            })
        }
        _ => Err(errors),
    }
}

/// The choices, then the condition, the reason and the sources in the
/// server's order.
fn validate_link(
    fields: &Fields,
    sources: &[ConceptSourceChoiceWire],
    reason: bool,
) -> Result<LinkInput, Fields> {
    let mut errors = Fields::new();
    let meaning = chosen(&mut errors, fields, FROM, end_of, CHOOSE_MEANING);
    let target = chosen(&mut errors, fields, LINKED_TARGET, target_of, CHOOSE_TARGET);
    let condition = checked_condition(&mut errors, fields);
    let reason = checked_reason(&mut errors, fields, reason);
    source_error(&mut errors, sources);
    match (meaning, target, condition, reason) {
        (Some(meaning), Some(target), Some(condition), Some(reason)) if errors.is_empty() => {
            Ok(LinkInput {
                meaning,
                target,
                condition,
                reason,
            })
        }
        _ => Err(errors),
    }
}

fn validate_retract(fields: &Fields) -> Result<String, Fields> {
    let mut errors = Fields::new();
    match checked_reason(&mut errors, fields, true) {
        Some(reason) if errors.is_empty() => Ok(reason),
        _ => Err(errors),
    }
}

// ── Pins ───────────────────────────────────────────────────────────────────

/// The snapshots of the read a link form's target and link number came
/// from, pinned at the first edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ReadPins {
    target: u64,
    link: u64,
}

impl ReadPins {
    fn of(data: &ConceptsWire) -> Self {
        Self {
            target: data.target_snapshot,
            link: data.link_snapshot,
        }
    }
}

/// The pinned snapshots once the draft started, otherwise the read's.
fn pins_of(pinned: Option<ReadPins>, read: ReadPins) -> ReadPins {
    pinned.unwrap_or(read)
}

fn pin_read(pins: Signal<Option<ReadPins>>, read: ReadPins) {
    let mut pins = pins;
    if pins.peek().is_none() {
        pins.set(Some(read));
    }
}

/// What a form shows and sends: what the member set, over the form's starting
/// values.
fn effective(fields: &Fields, initial: &Fields) -> Fields {
    let mut shown = initial.clone();
    shown.extend(
        fields
            .iter()
            .map(|(name, value)| (name.clone(), value.clone())),
    );
    shown
}

/// The first edit pins the starting values into the form, so a later read
/// does not move them.
fn pin_fields(fields: Signal<Fields>, initial: &Fields) {
    let mut fields = fields;
    let missing: Vec<(String, String)> = initial
        .iter()
        .filter(|(name, _)| !fields.peek().contains_key(*name))
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    if !missing.is_empty() {
        fields.write().extend(missing);
    }
}

/// The choices that name an exact version.
const VERSIONED: [&str; 3] = [FROM, TO, LINKED_TARGET];

/// When the retained command forgets its draft (a confirmed command, or an
/// explicit reload that clears a definite conflict) the choices that named a
/// version go with it, so the form starts again from the current read. A
/// pending or unknown request keeps them.
fn use_select_reset<T: Command + 'static>(retry: Signal<Retry<T>>, fields: Signal<Fields>) {
    use_effect(move || {
        let forgotten = retry.read().draft.is_none();
        let mut fields = fields;
        let pinned = VERSIONED
            .iter()
            .any(|name| fields.peek().contains_key(*name));
        if forgotten && pinned {
            let mut shown = fields.write();
            for name in VERSIONED {
                shown.remove(name);
            }
        }
    });
}

/// What a draft pins at its first edit: the version it is drafted for, the
/// source selection and snapshot it started from and its starting values.
#[derive(Debug, Clone, PartialEq)]
struct Draft {
    version: u64,
    candidates: Candidates,
    selected: BTreeSet<Pick>,
    initial: Fields,
}

impl Draft {
    fn pin<T: Command + 'static>(
        &self,
        retry: Signal<Retry<T>>,
        pick: Signal<Option<SourcePick>>,
        fields: Signal<Fields>,
    ) {
        pin_draft(retry, pick, self.version, &self.candidates, &self.selected);
        pin_fields(fields, &self.initial);
    }
}

/// What a relation correction starts with. The ends and the type are the
/// current version's, an end only while that exact meaning version is still
/// selectable; the condition field starts with the current condition as
/// editable text (a correction replaces the whole value, so an untouched
/// condition stays); the change reason always starts empty.
fn relation_initial(version: &RelationVersionWire, concepts: &[ConceptWire]) -> Fields {
    let mut initial = Fields::new();
    if selectable(&version.from, concepts) {
        initial.insert(FROM.into(), end_key(&version.from));
    }
    initial.insert(RELATION_TYPE.into(), type_key(version.relation_type).into());
    if selectable(&version.to, concepts) {
        initial.insert(TO.into(), end_key(&version.to));
    }
    initial.insert(
        CONDITION.into(),
        version.condition.clone().unwrap_or_default(),
    );
    initial
}

/// What a link correction starts with: the meaning while that exact version
/// is selectable, the target while it is a candidate at the recorded version,
/// the current condition as editable text and an empty change reason.
fn link_initial(
    version: &LinkVersionWire,
    concepts: &[ConceptWire],
    targets: &[LinkTargetCandidateWire],
) -> Fields {
    let mut initial = Fields::new();
    if selectable(&version.meaning, concepts) {
        initial.insert(FROM.into(), end_key(&version.meaning));
    }
    let target = &version.target;
    if targets.iter().any(|candidate| {
        candidate.kind == target.kind
            && candidate.handle == target.handle
            && candidate.version == target.recorded_version
    }) {
        initial.insert(
            LINKED_TARGET.into(),
            target_key(target.kind, target.handle, target.recorded_version),
        );
    }
    initial.insert(
        CONDITION.into(),
        version.condition.clone().unwrap_or_default(),
    );
    initial
}

// ── The requests ───────────────────────────────────────────────────────────

macro_rules! commands {
    ($($wire:ty),*) => {
        $(
            impl Command for $wire {
                fn command_id(&self) -> Uuid {
                    self.command_id
                }
                fn with_command_id(self, command_id: Uuid) -> Self {
                    Self { command_id, ..self }
                }
            }
        )*
    };
}

commands!(
    RecordRelationWire,
    CorrectRelationWire,
    RetractRelationWire,
    RecordLinkWire,
    CorrectLinkWire,
    RetractLinkWire
);

/// A row a correction or retraction is of: its number and the version the
/// member read as current.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Row {
    number: u64,
    version: u64,
}

/// A request with a placeholder command id; the retained request supplies the
/// real one.
fn record_relation_request(
    topic_id: Uuid,
    input: RelationInput,
    candidate_snapshot: u64,
    sources: Vec<ConceptSourceChoiceWire>,
) -> RecordRelationWire {
    RecordRelationWire {
        command_id: Uuid::nil(),
        topic_id,
        from: input.from,
        to: input.to,
        relation_type: input.relation_type,
        condition: input.condition,
        candidate_snapshot,
        sources,
    }
}

fn correct_relation_request(
    topic_id: Uuid,
    row: Row,
    input: RelationInput,
    candidate_snapshot: u64,
    sources: Vec<ConceptSourceChoiceWire>,
) -> CorrectRelationWire {
    CorrectRelationWire {
        command_id: Uuid::nil(),
        topic_id,
        relation: row.number,
        version: row.version,
        from: input.from,
        to: input.to,
        relation_type: input.relation_type,
        condition: input.condition,
        reason: input.reason,
        candidate_snapshot,
        sources,
    }
}

fn retract_relation_request(topic_id: Uuid, row: Row, reason: String) -> RetractRelationWire {
    RetractRelationWire {
        command_id: Uuid::nil(),
        topic_id,
        relation: row.number,
        version: row.version,
        reason,
    }
}

fn record_link_request(
    topic_id: Uuid,
    input: LinkInput,
    pins: ReadPins,
    candidate_snapshot: u64,
    sources: Vec<ConceptSourceChoiceWire>,
) -> RecordLinkWire {
    RecordLinkWire {
        command_id: Uuid::nil(),
        topic_id,
        meaning: input.meaning,
        target: input.target,
        target_snapshot: pins.target,
        condition: input.condition,
        candidate_snapshot,
        sources,
    }
}

fn correct_link_request(
    topic_id: Uuid,
    row: Row,
    input: LinkInput,
    pins: ReadPins,
    candidate_snapshot: u64,
    sources: Vec<ConceptSourceChoiceWire>,
) -> CorrectLinkWire {
    CorrectLinkWire {
        command_id: Uuid::nil(),
        topic_id,
        link: row.number,
        link_snapshot: pins.link,
        version: row.version,
        meaning: input.meaning,
        target: input.target,
        target_snapshot: pins.target,
        condition: input.condition,
        reason: input.reason,
        candidate_snapshot,
        sources,
    }
}

fn retract_link_request(
    topic_id: Uuid,
    row: Row,
    pins: ReadPins,
    reason: String,
) -> RetractLinkWire {
    RetractLinkWire {
        command_id: Uuid::nil(),
        topic_id,
        link: row.number,
        link_snapshot: pins.link,
        version: row.version,
        reason,
    }
}

// ── Components ─────────────────────────────────────────────────────────────

/// The two record controllers, which stay mounted while the forms come and
/// go, while live reads replace `data` and while access is lost (`data` is
/// then `None`). Each form and its recovery share one send path spawned from
/// this stable scope. `fresh` is false while the last read failed.
#[component]
pub(super) fn RelationRecords(
    topic_id: Uuid,
    data: Option<ConceptsWire>,
    fresh: bool,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
) -> Element {
    let relation = use_controller::<RecordRelationWire>(reload_generation);
    let relation_pick = use_signal(|| None::<SourcePick>);
    use_pick_reset(relation.retry, relation_pick);
    use_select_reset(relation.retry, relation.fields);
    let link = use_controller::<RecordLinkWire>(reload_generation);
    let link_pick = use_signal(|| None::<SourcePick>);
    let link_pins = use_signal(|| None::<ReadPins>);
    use_pick_reset(link.retry, link_pick);
    use_pick_reset(link.retry, link_pins);
    use_select_reset(link.retry, link.fields);
    let send_relation = move |request: RecordRelationWire| {
        relation.sending();
        spawn(async move {
            if let Some(result) = relation.settle::<RelationResultWire>(
                unavailable_wording(super::record_relation(request).await),
                CONFLICT_TEXT,
            ) {
                let mut pick = relation_pick;
                pick.set(None);
                relation.report(true, RELATION_RECORDED.into());
                oncommitted.call(result.cursor);
            }
        });
    };
    let recover_relation = move |_: ()| {
        if let Some(request) = relation.recover() {
            send_relation(request);
        }
    };
    let send_link = move |request: RecordLinkWire| {
        link.sending();
        spawn(async move {
            if let Some(result) = link.settle::<LinkResultWire>(
                unavailable_wording(super::record_link(request).await),
                CONFLICT_TEXT,
            ) {
                let mut pick = link_pick;
                pick.set(None);
                let mut pins = link_pins;
                pins.set(None);
                link.report(true, LINK_RECORDED.into());
                oncommitted.call(result.cursor);
            }
        });
    };
    let recover_link = move |_: ()| {
        if let Some(request) = link.recover() {
            send_link(request);
        }
    };
    rsx! {
        RelationSection { topic_id, data, fresh, reload_generation, oncommitted,
            relation, relation_pick, link, link_pick, link_pins,
            onrelation: send_relation, onrelation_recover: recover_relation,
            onlink: send_link, onlink_recover: recover_link,
        }
    }
}

/// The section: its heading and note, the relations, the closed record forms
/// (or after an unknown outcome, in their place, the action that sends the
/// exact retained request again) and the links. Without data (loading or
/// lost access) only the recoveries and the last results show.
#[component]
fn RelationSection(
    topic_id: Uuid,
    data: Option<ConceptsWire>,
    fresh: bool,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
    relation: Controller<RecordRelationWire>,
    relation_pick: Signal<Option<SourcePick>>,
    link: Controller<RecordLinkWire>,
    link_pick: Signal<Option<SourcePick>>,
    link_pins: Signal<Option<ReadPins>>,
    onrelation: EventHandler<RecordRelationWire>,
    onrelation_recover: EventHandler<()>,
    onlink: EventHandler<RecordLinkWire>,
    onlink_recover: EventHandler<()>,
) -> Element {
    let (relation_pending, relation_unknown) = {
        let retry = relation.retry.read();
        (retry.pending, retry.unknown)
    };
    let (link_pending, link_unknown) = {
        let retry = link.retry.read();
        (retry.pending, retry.unknown)
    };
    rsx! {
        section { id: "relations-links", "aria-labelledby": "{HEADING_ID}", class: "mt-8",
            h2 { id: "{HEADING_ID}", class: "text-doc-h2", "{HEADING}" }
            p { id: "relations-links-note", "{NOTE}" }
            if let Some(data) = &data {
                RelationList { topic_id, data: data.clone(), fresh, reload_generation, oncommitted }
            }
            section { id: "relation-record-section", "aria-label": "{RECORD_RELATION}", class: "mt-5",
                if relation_unknown {
                    Recovery { unknown: RECORD_RELATION_UNKNOWN, id: RELATION_RECORD_ID.to_owned(), wording: RECORD_RELATION_RECOVERY, pending: relation_pending, onretry: move |_| onrelation_recover.call(()) }
                } else if let Some(data) = &data {
                    RelationRecordForm { topic_id, data: data.clone(), controller: relation, pick: relation_pick, onrecord: onrelation }
                }
                OutcomeLine { id: RELATION_RECORD_ID.to_owned(), slot: relation.outcome }
            }
            if let Some(data) = &data {
                LinkList { topic_id, data: data.clone(), reload_generation, oncommitted }
            }
            section { id: "link-record-section", "aria-label": "{LINK_MEANING}", class: "mt-5",
                if link_unknown {
                    Recovery { unknown: RECORD_LINK_UNKNOWN, id: LINK_RECORD_ID.to_owned(), wording: RECORD_LINK_RECOVERY, pending: link_pending, onretry: move |_| onlink_recover.call(()) }
                } else if let Some(data) = &data {
                    LinkRecordForm { topic_id, data: data.clone(), controller: link, pick: link_pick, pins: link_pins, onrecord: onlink }
                }
                OutcomeLine { id: LINK_RECORD_ID.to_owned(), slot: link.outcome }
            }
        }
    }
}

/// The relations in relation-number order, retracted ones included. The
/// empty state shows only for a read that succeeded.
#[component]
fn RelationList(
    topic_id: Uuid,
    data: ConceptsWire,
    fresh: bool,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
) -> Element {
    let rows =
        (!data.relations.is_empty()).then(|| (shared_concepts(&data), Candidates::of(&data)));
    rsx! {
        if data.relations.is_empty() {
            if fresh {
                p { id: "relations-none", class: "mt-4", "{NO_RELATIONS}" }
            }
        } else if let Some((concepts, candidates)) = &rows {
            ol { id: "relation-list", "aria-label": "Relations", class: "mt-4 flex flex-col gap-5",
                for relation in data.relations.iter() {
                    RelationItem { key: "{relation.relation}", topic_id, relation: relation.clone(), concepts: concepts.clone(), candidates: candidates.clone(), reload_generation, oncommitted }
                }
            }
        }
    }
}

/// The links the viewer may see; nothing at all when there is none.
#[component]
fn LinkList(
    topic_id: Uuid,
    data: ConceptsWire,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
) -> Element {
    let read = ReadPins::of(&data);
    let rows = (!data.links.is_empty()).then(|| {
        (
            shared_concepts(&data),
            Candidates::of(&data),
            data.target_candidates.iter().cloned().collect::<Rc<[_]>>(),
        )
    });
    rsx! {
        if let Some((concepts, candidates, targets)) = &rows {
            ol { id: "link-list", "aria-label": "Links", class: "mt-4 flex flex-col gap-5",
                for link in data.links.iter() {
                    LinkItem { key: "{link.link}", topic_id, link: link.clone(), concepts: concepts.clone(), candidates: candidates.clone(), targets: targets.clone(), read, reload_generation, oncommitted }
                }
            }
        }
    }
}

/// The concepts every row of a list reads, copied once for the whole list
/// and shared by the rows and what they render.
fn shared_concepts(data: &ConceptsWire) -> Rc<[ConceptWire]> {
    data.concepts.iter().cloned().collect()
}

/// The correction and retraction controllers of one relation, keyed by the
/// relation number, so a live read never unmounts them.
#[component]
fn RelationItem(
    topic_id: Uuid,
    relation: RelationWire,
    concepts: Rc<[ConceptWire]>,
    candidates: Candidates,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
) -> Element {
    let correct = use_controller::<CorrectRelationWire>(reload_generation);
    let pick = use_signal(|| None::<SourcePick>);
    use_pick_reset(correct.retry, pick);
    use_select_reset(correct.retry, correct.fields);
    let retract = use_controller::<RetractRelationWire>(reload_generation);
    let send_correct = move |request: CorrectRelationWire| {
        correct.sending();
        spawn(async move {
            if let Some(result) = correct.settle::<RelationResultWire>(
                unavailable_wording(super::correct_relation(request).await),
                CONFLICT_TEXT,
            ) {
                let mut pick = pick;
                pick.set(None);
                correct.report(true, RELATION_CORRECTED.into());
                oncommitted.call(result.cursor);
            }
        });
    };
    let recover_correct = move |_: ()| {
        if let Some(request) = correct.recover() {
            send_correct(request);
        }
    };
    let send_retract = move |request: RetractRelationWire| {
        retract.sending();
        spawn(async move {
            if let Some(result) = retract.settle::<RelationResultWire>(
                unavailable_wording(super::retract_relation(request).await),
                CONFLICT_TEXT,
            ) {
                retract.report(true, RELATION_RETRACTED.into());
                oncommitted.call(result.cursor);
            }
        });
    };
    let recover_retract = move |_: ()| {
        if let Some(request) = retract.recover() {
            send_retract(request);
        }
    };
    rsx! {
        RelationBody { topic_id, relation, concepts, candidates, correct, pick, retract,
            oncorrect: send_correct, oncorrect_recover: recover_correct,
            onretract: send_retract, onretract_recover: recover_retract,
        }
    }
}

/// One relation: its sentence and facts, its retraction, its earlier
/// versions newest first and its closed correction and retraction forms
/// (none once retracted), or after an unknown outcome, in a form's place, the
/// action that sends the exact retained request again.
#[component]
fn RelationBody(
    topic_id: Uuid,
    relation: RelationWire,
    concepts: Rc<[ConceptWire]>,
    candidates: Candidates,
    correct: Controller<CorrectRelationWire>,
    pick: Signal<Option<SourcePick>>,
    retract: Controller<RetractRelationWire>,
    oncorrect: EventHandler<CorrectRelationWire>,
    oncorrect_recover: EventHandler<()>,
    onretract: EventHandler<RetractRelationWire>,
    onretract_recover: EventHandler<()>,
) -> Element {
    let number = relation.relation;
    let row = Row {
        number,
        version: relation.current.version,
    };
    let retracted = relation.retracted.is_some();
    let (correct_pending, correct_unknown) = {
        let retry = correct.retry.read();
        (retry.pending, retry.unknown)
    };
    let (retract_pending, retract_unknown) = {
        let retry = retract.retry.read();
        (retry.pending, retry.unknown)
    };
    let correct_scope = format!("relation-{number}-correct");
    let retract_scope = format!("relation-{number}-retract");
    rsx! {
        li { id: "relation-{number}", class: "rounded border border-rule p-5",
            h3 { class: "text-doc-h3", "Relation {number}" }
            p { "{RECORDED_BY} {relation.recorded_by}" }
            RelationFacts { id: format!("relation-{number}-current"), version: relation.current.clone(), concepts: concepts.clone() }
            if let Some(retraction) = relation.retracted.clone() {
                Retraction { id: format!("relation-{number}-retracted"), retraction }
            }
            if !relation.previous.is_empty() {
                details { id: "relation-{number}-previous", class: "mt-3",
                    summary { "{PREVIOUS}" }
                    ol { "aria-label": "{PREVIOUS} of relation {number}", class: "mt-2 flex flex-col gap-3",
                        for earlier in relation.previous.iter() {
                            li { key: "{earlier.version}", id: "relation-{number}-v{earlier.version}", class: "rounded border border-rule p-3",
                                RelationFacts { id: format!("relation-{number}-v{}-record", earlier.version), version: earlier.clone(), concepts: concepts.clone() }
                            }
                        }
                    }
                }
            }
            if correct_unknown {
                Recovery { unknown: CORRECT_RELATION_UNKNOWN, id: correct_scope.clone(), wording: CORRECT_RELATION_RECOVERY, pending: correct_pending, onretry: move |_| oncorrect_recover.call(()) }
            } else if !retracted {
                RelationCorrectForm { topic_id, row, version: relation.current.clone(), concepts: concepts.clone(), candidates, controller: correct, pick, oncorrect }
            }
            OutcomeLine { id: correct_scope, slot: correct.outcome }
            if retract_unknown {
                Recovery { unknown: RETRACT_RELATION_UNKNOWN, id: retract_scope.clone(), wording: RETRACT_RELATION_RECOVERY, pending: retract_pending, onretry: move |_| onretract_recover.call(()) }
            } else if !retracted {
                RelationRetractForm { topic_id, row, controller: retract, onretract }
            }
            OutcomeLine { id: retract_scope, slot: retract.outcome }
        }
    }
}

/// The correction and retraction controllers of one link, keyed by the link
/// number of the read. Each keeps the snapshots and the version its draft
/// started from.
#[component]
fn LinkItem(
    topic_id: Uuid,
    link: MeaningLinkWire,
    concepts: Rc<[ConceptWire]>,
    candidates: Candidates,
    targets: Rc<[LinkTargetCandidateWire]>,
    read: ReadPins,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
) -> Element {
    let correct = use_controller::<CorrectLinkWire>(reload_generation);
    let pick = use_signal(|| None::<SourcePick>);
    let correct_pins = use_signal(|| None::<ReadPins>);
    use_pick_reset(correct.retry, pick);
    use_pick_reset(correct.retry, correct_pins);
    use_select_reset(correct.retry, correct.fields);
    let retract = use_controller::<RetractLinkWire>(reload_generation);
    let retract_pins = use_signal(|| None::<ReadPins>);
    use_pick_reset(retract.retry, retract_pins);
    let send_correct = move |request: CorrectLinkWire| {
        correct.sending();
        spawn(async move {
            if let Some(result) = correct.settle::<LinkResultWire>(
                unavailable_wording(super::correct_link(request).await),
                CONFLICT_TEXT,
            ) {
                let mut pick = pick;
                pick.set(None);
                let mut pins = correct_pins;
                pins.set(None);
                correct.report(true, LINK_CORRECTED.into());
                oncommitted.call(result.cursor);
            }
        });
    };
    let recover_correct = move |_: ()| {
        if let Some(request) = correct.recover() {
            send_correct(request);
        }
    };
    let send_retract = move |request: RetractLinkWire| {
        retract.sending();
        spawn(async move {
            if let Some(result) = retract.settle::<LinkResultWire>(
                unavailable_wording(super::retract_link(request).await),
                CONFLICT_TEXT,
            ) {
                let mut pins = retract_pins;
                pins.set(None);
                retract.report(true, LINK_RETRACTED.into());
                oncommitted.call(result.cursor);
            }
        });
    };
    let recover_retract = move |_: ()| {
        if let Some(request) = retract.recover() {
            send_retract(request);
        }
    };
    rsx! {
        LinkBody { topic_id, link, concepts, candidates, targets, read,
            correct, pick, correct_pins, retract, retract_pins,
            oncorrect: send_correct, oncorrect_recover: recover_correct,
            onretract: send_retract, onretract_recover: recover_retract,
        }
    }
}

/// One link: its sentence and facts, where its target is read, its
/// retraction, its earlier versions newest first and its closed correction
/// and retraction forms (none once retracted), or after an unknown outcome,
/// in a form's place, the action that sends the exact retained request again.
#[component]
fn LinkBody(
    topic_id: Uuid,
    link: MeaningLinkWire,
    concepts: Rc<[ConceptWire]>,
    candidates: Candidates,
    targets: Rc<[LinkTargetCandidateWire]>,
    read: ReadPins,
    correct: Controller<CorrectLinkWire>,
    pick: Signal<Option<SourcePick>>,
    correct_pins: Signal<Option<ReadPins>>,
    retract: Controller<RetractLinkWire>,
    retract_pins: Signal<Option<ReadPins>>,
    oncorrect: EventHandler<CorrectLinkWire>,
    oncorrect_recover: EventHandler<()>,
    onretract: EventHandler<RetractLinkWire>,
    onretract_recover: EventHandler<()>,
) -> Element {
    let number = link.link;
    let row = Row {
        number,
        version: link.current.version,
    };
    let retracted = link.retracted.is_some();
    let (correct_pending, correct_unknown) = {
        let retry = correct.retry.read();
        (retry.pending, retry.unknown)
    };
    let (retract_pending, retract_unknown) = {
        let retry = retract.retry.read();
        (retry.pending, retry.unknown)
    };
    let correct_scope = format!("link-{number}-correct");
    let retract_scope = format!("link-{number}-retract");
    let (route, open) = navigation(
        link.current.target.kind,
        link.current.target.handle,
        topic_id,
    );
    rsx! {
        li { id: "link-{number}", class: "rounded border border-rule p-5",
            h3 { class: "text-doc-h3", "Link {number}" }
            p { "{RECORDED_BY} {link.recorded_by}" }
            LinkFacts { id: format!("link-{number}-current"), version: link.current.clone(), concepts: concepts.clone() }
            p { class: "mt-2",
                Link { to: route, id: "link-{number}-open", class: "underline", "{open}" }
            }
            if let Some(retraction) = link.retracted.clone() {
                Retraction { id: format!("link-{number}-retracted"), retraction }
            }
            if !link.previous.is_empty() {
                details { id: "link-{number}-previous", class: "mt-3",
                    summary { "{PREVIOUS}" }
                    ol { "aria-label": "{PREVIOUS} of link {number}", class: "mt-2 flex flex-col gap-3",
                        for earlier in link.previous.iter() {
                            li { key: "{earlier.version}", id: "link-{number}-v{earlier.version}", class: "rounded border border-rule p-3",
                                LinkFacts { id: format!("link-{number}-v{}-record", earlier.version), version: earlier.clone(), concepts: concepts.clone() }
                            }
                        }
                    }
                }
            }
            if correct_unknown {
                Recovery { unknown: CORRECT_LINK_UNKNOWN, id: correct_scope.clone(), wording: CORRECT_LINK_RECOVERY, pending: correct_pending, onretry: move |_| oncorrect_recover.call(()) }
            } else if !retracted {
                LinkCorrectForm { topic_id, row, version: link.current.clone(), concepts: concepts.clone(), candidates, targets, read, controller: correct, pick, pins: correct_pins, oncorrect }
            }
            OutcomeLine { id: correct_scope, slot: correct.outcome }
            if retract_unknown {
                Recovery { unknown: RETRACT_LINK_UNKNOWN, id: retract_scope.clone(), wording: RETRACT_LINK_RECOVERY, pending: retract_pending, onretry: move |_| onretract_recover.call(()) }
            } else if !retracted {
                LinkRetractForm { topic_id, row, read, controller: retract, pins: retract_pins, onretract }
            }
            OutcomeLine { id: retract_scope, slot: retract.outcome }
        }
    }
}

// ── Facts ──────────────────────────────────────────────────────────────────

/// The sources block of a version; it renders only with a source the viewer
/// may use.
#[component]
fn SourcesFact(sources: Vec<ConceptSourceWire>) -> Element {
    rsx! {
        if !sources.is_empty() {
            dt { class: "mt-2 font-semibold", "{SOURCES}" }
            dd {
                ul { class: "list-disc pl-5",
                    for source in sources.iter() {
                        li { key: "{source.handle}-{source.version}-{source.title.is_some()}", "{source_text(source)}" }
                    }
                }
            }
        }
    }
}

/// One relation version: its sentence, then its labelled facts. A condition
/// is shown exactly as written, never as a verified fact.
#[component]
fn RelationFacts(id: String, version: RelationVersionWire, concepts: Rc<[ConceptWire]>) -> Element {
    let sentence = relation_sentence(&version, &concepts);
    let kind = type_label(version.relation_type);
    let from = end_label(&version.from, &concepts);
    let to = end_label(&version.to, &concepts);
    rsx! {
        p { id: "{id}-sentence", class: "mt-2", "{sentence}" }
        dl { id: "{id}", class: "mt-2",
            dt { class: "font-semibold", "{RELATION_TYPE}" }
            dd { "{kind}" }
            dt { class: "mt-2 font-semibold", "{FROM}" }
            dd { "{from}" }
            dt { class: "mt-2 font-semibold", "{TO}" }
            dd { "{to}" }
            if let Some(condition) = &version.condition {
                dt { class: "mt-2 font-semibold", "{CONDITION_FACT}" }
                dd { class: "whitespace-pre-wrap", "{condition}" }
            }
            dt { class: "mt-2 font-semibold", "{VERSION}" }
            dd { "{version.version}" }
            dt { class: "mt-2 font-semibold", "{RECORDED_BY}" }
            dd { "{version.recorded_by}" }
            if let Some(reason) = &version.reason {
                dt { class: "mt-2 font-semibold", "{CHANGE_REASON}" }
                dd { class: "whitespace-pre-wrap", "{reason}" }
            }
            SourcesFact { sources: version.sources.clone() }
        }
    }
}

/// One link version: its sentence, then its labelled facts. The target shows
/// the version the member chose, the version it has now and, when it moved
/// on, `Changed`; its text, state, condition, uncertainty and standing only
/// when the read gives them, exactly as given.
#[component]
fn LinkFacts(id: String, version: LinkVersionWire, concepts: Rc<[ConceptWire]>) -> Element {
    let target = version.target.clone();
    let sentence = link_sentence(&version, &concepts);
    let meaning = end_label(&version.meaning, &concepts);
    let name = target_name(target.kind, target.handle);
    rsx! {
        p { id: "{id}-sentence", class: "mt-2", "{sentence}" }
        dl { id: "{id}", class: "mt-2",
            dt { class: "font-semibold", "{FROM}" }
            dd { "{meaning}" }
            dt { class: "mt-2 font-semibold", "{LINKED_TARGET}" }
            dd {
                p { "{name}" }
                dl { id: "{id}-target", class: "mt-1 pl-4",
                    dt { class: "font-semibold", "{RECORDED_VERSION}" }
                    dd { "{target.recorded_version}" }
                    dt { class: "mt-1 font-semibold", "{CURRENT_VERSION}" }
                    dd { "{target.current_version}" }
                    if target.changed {
                        dd { id: "{id}-changed", "{CHANGED}" }
                    }
                    if let Some(text) = &target.text {
                        dt { class: "mt-1 font-semibold", "{TARGET_TEXT}" }
                        dd { class: "whitespace-pre-wrap", "{text}" }
                    }
                    if let Some(state) = &target.epistemic_state {
                        dt { class: "mt-1 font-semibold", "{CLAIM_STATE}" }
                        dd { "{state}" }
                    }
                    if let Some(condition) = &target.condition {
                        dt { class: "mt-1 font-semibold", "{CONDITION_FACT}" }
                        dd { class: "whitespace-pre-wrap", "{condition}" }
                    }
                    if let Some(uncertainty) = &target.uncertainty {
                        dt { class: "mt-1 font-semibold", "{UNCERTAINTY}" }
                        dd { class: "whitespace-pre-wrap", "{uncertainty}" }
                    }
                    if let Some(standing) = &target.standing {
                        dt { class: "mt-1 font-semibold", "{STANDING}" }
                        dd { "{standing}" }
                    }
                    if target.superseded {
                        dd { id: "{id}-superseded", "{SUPERSEDED}" }
                    }
                }
            }
            if let Some(condition) = &version.condition {
                dt { class: "mt-2 font-semibold", "{CONDITION_FACT}" }
                dd { class: "whitespace-pre-wrap", "{condition}" }
            }
            dt { class: "mt-2 font-semibold", "{VERSION}" }
            dd { "{version.version}" }
            dt { class: "mt-2 font-semibold", "{RECORDED_BY}" }
            dd { "{version.recorded_by}" }
            if let Some(reason) = &version.reason {
                dt { class: "mt-2 font-semibold", "{CHANGE_REASON}" }
                dd { class: "whitespace-pre-wrap", "{reason}" }
            }
            SourcesFact { sources: version.sources.clone() }
        }
    }
}

/// Who retracted a relation or link, the version it closed and why.
#[component]
fn Retraction(id: String, retraction: RetractionWire) -> Element {
    rsx! {
        dl { id: "{id}", class: "mt-3",
            dt { class: "font-semibold", "{RETRACTED}" }
            dd { "Version {retraction.version} retracted by {retraction.recorded_by}" }
            dt { class: "mt-2 font-semibold", "{CHANGE_REASON}" }
            dd { class: "whitespace-pre-wrap", "{retraction.reason}" }
        }
    }
}

// ── Forms ──────────────────────────────────────────────────────────────────

/// A select of a form: its label, its options and the value it starts with.
#[derive(Debug, Clone, PartialEq)]
struct SelectSpec {
    name: &'static str,
    options: Vec<(String, String)>,
    initial: String,
}

fn select_spec(name: &'static str, options: Vec<(String, String)>, initial: &Fields) -> SelectSpec {
    SelectSpec {
        name,
        options,
        initial: text_of(initial, name),
    }
}

/// A labelled select like the workbench's `Choice`, showing what the member
/// set or, before that, the value the form starts with. A pinned choice a
/// later read no longer offers stays selected (and is sent as pinned, for
/// the server to refuse as a conflict) instead of silently showing another.
#[component]
fn ChoiceSelect(
    name: &'static str,
    options: Vec<(String, String)>,
    initial: String,
    fields: Signal<Fields>,
    errors: Signal<Fields>,
    scope: String,
) -> Element {
    let current = fields.read().get(name).cloned().unwrap_or(initial);
    let stale = !current.is_empty() && !options.iter().any(|(key, _)| *key == current);
    let error = errors.read().get(name).cloned();
    let error_id = field_error_id(&scope, name);
    rsx! {
        label { class: "mt-3 flex flex-col gap-1", "{name}"
            select {
                class: "rounded border border-border-default bg-surface-base p-3", value: "{current}",
                "aria-invalid": error.as_ref().map(|_| "true"),
                "aria-describedby": error.as_ref().map(|_| error_id.clone()),
                onchange: move |event| { fields.write().insert(name.into(), event.value()); errors.write().remove(name); },
                option { value: "", selected: current.is_empty(), "Choose explicitly" }
                if stale {
                    option { value: "{current}", selected: true, "{STALE_CHOICE}" }
                }
                for (key, label) in options {
                    option { key: "{key}", value: "{key}", selected: key == current, "{label}" }
                }
            }
        }
        FieldError { name, errors, scope }
    }
}

/// A labelled multi-line text showing what the member typed or, before that,
/// the text the form starts with.
#[component]
fn TextInput(
    name: &'static str,
    initial: String,
    fields: Signal<Fields>,
    errors: Signal<Fields>,
    scope: String,
) -> Element {
    let current = fields.read().get(name).cloned().unwrap_or(initial);
    let error = errors.read().get(name).cloned();
    let error_id = field_error_id(&scope, name);
    rsx! {
        label { class: "mt-3 flex flex-col gap-1", "{name}"
            textarea {
                class: "rounded border border-border-default bg-surface-base p-3", value: "{current}",
                "aria-invalid": error.as_ref().map(|_| "true"),
                "aria-describedby": error.as_ref().map(|_| error_id.clone()),
                oninput: move |event| { fields.write().insert(name.into(), event.value()); errors.write().remove(name); }
            }
        }
        FieldError { name, errors, scope }
    }
}

/// A closed form: its selects, the target version of the chosen target, the
/// condition, the change reason, the source choices and the public warning
/// immediately before the save action. The caller owns what a submission
/// does.
#[component]
fn ChangeForm(
    name: &'static str,
    scope: String,
    fields: Signal<Fields>,
    errors: Signal<Fields>,
    pending: bool,
    selects: Vec<SelectSpec>,
    target_version: Option<u64>,
    condition: Option<String>,
    reason: bool,
    sources: Option<(Candidates, BTreeSet<Pick>)>,
    #[props(default)] ontoggle: EventHandler<(Pick, bool)>,
    onedit: EventHandler<()>,
    onsubmit: EventHandler<()>,
) -> Element {
    let public = format!("{scope}-public");
    let warning = if condition.is_some() {
        PUBLIC_WARNING
    } else {
        RETRACT_WARNING
    };
    rsx! {
        details { class: "mt-4 rounded border border-rule p-4",
            summary { "{name}" }
            form { "aria-label": "{name}",
                oninput: move |_| onedit.call(()),
                onchange: move |_| onedit.call(()),
                onsubmit: move |event| { event.prevent_default(); onsubmit.call(()); },
                fieldset { disabled: pending,
                    for spec in selects {
                        ChoiceSelect { key: "{spec.name}", name: spec.name, options: spec.options, initial: spec.initial, fields, errors, scope: scope.clone() }
                    }
                    if let Some(version) = target_version {
                        dl { id: "{scope}-target-version", class: "mt-3",
                            dt { class: "font-semibold", "{TARGET_VERSION}" }
                            dd { "{version}" }
                        }
                    }
                    if let Some(initial) = condition {
                        TextInput { name: CONDITION, initial, fields, errors, scope: scope.clone() }
                    }
                    if reason {
                        TextInput { name: CHANGE_REASON, initial: String::new(), fields, errors, scope: scope.clone() }
                    }
                    if let Some((candidates, selected)) = sources {
                        SourceChoices { scope: scope.clone(), errors, candidates, selected, ontoggle }
                    }
                    p { id: "{public}", class: "mt-3", "{warning}" }
                    button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3", "aria-describedby": "{public}",
                        "{name}"
                    }
                }
            }
        }
    }
}

/// The version of the target the form shows or sends, if one is chosen.
fn chosen_target_version(fields: &Fields) -> Option<u64> {
    target_of(&text_of(fields, LINKED_TARGET)).map(|target| target.version)
}

/// The closed form that records a relation between two current meaning
/// versions.
#[component]
fn RelationRecordForm(
    topic_id: Uuid,
    data: ConceptsWire,
    controller: Controller<RecordRelationWire>,
    pick: Signal<Option<SourcePick>>,
    onrecord: EventHandler<RecordRelationWire>,
) -> Element {
    let Controller {
        mut retry,
        fields,
        mut errors,
        ..
    } = controller;
    let pending = retry.read().pending;
    let candidates = Candidates::of(&data);
    let current = pick.read().clone();
    let selected = selected_of(current.as_ref(), &BTreeSet::new());
    let snapshot = snapshot_of(current.as_ref(), &candidates);
    let ends = end_options(&data.concepts);
    let initial = Fields::new();
    let selects = vec![
        select_spec(FROM, ends.clone(), &initial),
        select_spec(RELATION_TYPE, type_options(), &initial),
        select_spec(TO, ends, &initial),
    ];
    let draft = Draft {
        version: 0,
        candidates: candidates.clone(),
        selected: selected.clone(),
        initial,
    };
    let edit = draft.clone();
    let toggle = draft.clone();
    rsx! {
        ChangeForm {
            name: RECORD_RELATION, scope: RELATION_RECORD_ID.to_owned(), fields, errors, pending, selects,
            condition: Some(String::new()), reason: false,
            sources: Some((candidates, selected)),
            onedit: move |_| edit.pin(retry, pick, fields),
            ontoggle: move |(source, on): (Pick, bool)| {
                let mut pick = pick;
                toggle.pin(retry, pick, fields);
                pick.set(Some(toggled(&toggle.selected, source, on, snapshot)));
            },
            onsubmit: move |_| {
                draft.pin(retry, pick, fields);
                let sources = sources_of(&draft.selected);
                let shown = effective(&fields.read(), &draft.initial);
                let input = match validate_relation(&shown, &sources, false) {
                    Ok(input) => input,
                    Err(found) => { errors.set(found); return; }
                };
                errors.write().clear();
                let request = retry.write().submit(0, |_| record_relation_request(topic_id, input, snapshot, sources));
                if let Some(request) = request { onrecord.call(request); }
            },
        }
    }
}

/// The closed form that corrects a relation as a whole, drafted against the
/// version it was first edited at.
#[component]
fn RelationCorrectForm(
    topic_id: Uuid,
    row: Row,
    version: RelationVersionWire,
    concepts: Rc<[ConceptWire]>,
    candidates: Candidates,
    controller: Controller<CorrectRelationWire>,
    pick: Signal<Option<SourcePick>>,
    oncorrect: EventHandler<CorrectRelationWire>,
) -> Element {
    let Controller {
        mut retry,
        fields,
        mut errors,
        ..
    } = controller;
    let pending = retry.read().pending;
    let scope = format!("relation-{}-correct", row.number);
    let initial = relation_initial(&version, &concepts);
    let start = preselected_sources(&version.sources, &candidates);
    let current = pick.read().clone();
    let selected = selected_of(current.as_ref(), &start);
    let snapshot = snapshot_of(current.as_ref(), &candidates);
    let ends = end_options(&concepts);
    let selects = vec![
        select_spec(FROM, ends.clone(), &initial),
        select_spec(RELATION_TYPE, type_options(), &initial),
        select_spec(TO, ends, &initial),
    ];
    let condition = text_of(&initial, CONDITION);
    let draft = Draft {
        version: row.version,
        candidates: candidates.clone(),
        selected: selected.clone(),
        initial,
    };
    let edit = draft.clone();
    let toggle = draft.clone();
    rsx! {
        ChangeForm {
            name: CORRECT_RELATION, scope, fields, errors, pending, selects,
            condition: Some(condition), reason: true,
            sources: Some((candidates, selected)),
            onedit: move |_| edit.pin(retry, pick, fields),
            ontoggle: move |(source, on): (Pick, bool)| {
                let mut pick = pick;
                toggle.pin(retry, pick, fields);
                pick.set(Some(toggled(&toggle.selected, source, on, snapshot)));
            },
            onsubmit: move |_| {
                draft.pin(retry, pick, fields);
                let sources = sources_of(&draft.selected);
                let shown = effective(&fields.read(), &draft.initial);
                let input = match validate_relation(&shown, &sources, true) {
                    Ok(input) => input,
                    Err(found) => { errors.set(found); return; }
                };
                errors.write().clear();
                let request = retry.write().submit(row.version, |version| {
                    correct_relation_request(topic_id, Row { number: row.number, version }, input, snapshot, sources)
                });
                if let Some(request) = request { oncorrect.call(request); }
            },
        }
    }
}

/// The closed form that retracts a relation at the version it was first
/// edited at.
#[component]
fn RelationRetractForm(
    topic_id: Uuid,
    row: Row,
    controller: Controller<RetractRelationWire>,
    onretract: EventHandler<RetractRelationWire>,
) -> Element {
    let Controller {
        mut retry,
        fields,
        mut errors,
        ..
    } = controller;
    let pending = retry.read().pending;
    let scope = format!("relation-{}-retract", row.number);
    rsx! {
        ChangeForm {
            name: RETRACT_RELATION, scope, fields, errors, pending, selects: Vec::new(),
            reason: true,
            onedit: move |_| {
                if retry.peek().draft.is_none() {
                    retry.write().drafting(row.version);
                }
            },
            onsubmit: move |_| {
                let reason = match validate_retract(&fields.read()) {
                    Ok(reason) => reason,
                    Err(found) => { errors.set(found); return; }
                };
                errors.write().clear();
                let request = retry.write().submit(row.version, |version| {
                    retract_relation_request(topic_id, Row { number: row.number, version }, reason)
                });
                if let Some(request) = request { onretract.call(request); }
            },
        }
    }
}

/// The closed form that links a current meaning version to a target of the
/// read, pinned to the read's target snapshot at the first edit.
#[component]
fn LinkRecordForm(
    topic_id: Uuid,
    data: ConceptsWire,
    controller: Controller<RecordLinkWire>,
    pick: Signal<Option<SourcePick>>,
    pins: Signal<Option<ReadPins>>,
    onrecord: EventHandler<RecordLinkWire>,
) -> Element {
    let Controller {
        mut retry,
        fields,
        mut errors,
        ..
    } = controller;
    let pending = retry.read().pending;
    let candidates = Candidates::of(&data);
    let read = ReadPins::of(&data);
    let pinned = pins_of(*pins.read(), read);
    let current = pick.read().clone();
    let selected = selected_of(current.as_ref(), &BTreeSet::new());
    let snapshot = snapshot_of(current.as_ref(), &candidates);
    let initial = Fields::new();
    let target_version = chosen_target_version(&effective(&fields.read(), &initial));
    let selects = vec![
        select_spec(FROM, end_options(&data.concepts), &initial),
        select_spec(
            LINKED_TARGET,
            target_options(&data.target_candidates),
            &initial,
        ),
    ];
    let draft = Draft {
        version: 0,
        candidates: candidates.clone(),
        selected: selected.clone(),
        initial,
    };
    let edit = draft.clone();
    let toggle = draft.clone();
    rsx! {
        ChangeForm {
            name: LINK_MEANING, scope: LINK_RECORD_ID.to_owned(), fields, errors, pending, selects,
            target_version, condition: Some(String::new()), reason: false,
            sources: Some((candidates, selected)),
            onedit: move |_| {
                edit.pin(retry, pick, fields);
                pin_read(pins, read);
            },
            ontoggle: move |(source, on): (Pick, bool)| {
                let mut pick = pick;
                toggle.pin(retry, pick, fields);
                pin_read(pins, read);
                pick.set(Some(toggled(&toggle.selected, source, on, snapshot)));
            },
            onsubmit: move |_| {
                draft.pin(retry, pick, fields);
                pin_read(pins, read);
                let sources = sources_of(&draft.selected);
                let shown = effective(&fields.read(), &draft.initial);
                let input = match validate_link(&shown, &sources, false) {
                    Ok(input) => input,
                    Err(found) => { errors.set(found); return; }
                };
                errors.write().clear();
                let request = retry.write().submit(0, |_| record_link_request(topic_id, input, pinned, snapshot, sources));
                if let Some(request) = request { onrecord.call(request); }
            },
        }
    }
}

/// The closed form that corrects a link as a whole, pinned at the first edit
/// to the link's version, the link and target snapshots and the sources.
#[component]
fn LinkCorrectForm(
    topic_id: Uuid,
    row: Row,
    version: LinkVersionWire,
    concepts: Rc<[ConceptWire]>,
    candidates: Candidates,
    targets: Rc<[LinkTargetCandidateWire]>,
    read: ReadPins,
    controller: Controller<CorrectLinkWire>,
    pick: Signal<Option<SourcePick>>,
    pins: Signal<Option<ReadPins>>,
    oncorrect: EventHandler<CorrectLinkWire>,
) -> Element {
    let Controller {
        mut retry,
        fields,
        mut errors,
        ..
    } = controller;
    let pending = retry.read().pending;
    let scope = format!("link-{}-correct", row.number);
    let pinned = pins_of(*pins.read(), read);
    let initial = link_initial(&version, &concepts, &targets);
    let start = preselected_sources(&version.sources, &candidates);
    let current = pick.read().clone();
    let selected = selected_of(current.as_ref(), &start);
    let snapshot = snapshot_of(current.as_ref(), &candidates);
    let target_version = chosen_target_version(&effective(&fields.read(), &initial));
    let selects = vec![
        select_spec(FROM, end_options(&concepts), &initial),
        select_spec(LINKED_TARGET, target_options(&targets), &initial),
    ];
    let condition = text_of(&initial, CONDITION);
    let draft = Draft {
        version: row.version,
        candidates: candidates.clone(),
        selected: selected.clone(),
        initial,
    };
    let edit = draft.clone();
    let toggle = draft.clone();
    rsx! {
        ChangeForm {
            name: CORRECT_LINK, scope, fields, errors, pending, selects,
            target_version, condition: Some(condition), reason: true,
            sources: Some((candidates, selected)),
            onedit: move |_| {
                edit.pin(retry, pick, fields);
                pin_read(pins, read);
            },
            ontoggle: move |(source, on): (Pick, bool)| {
                let mut pick = pick;
                toggle.pin(retry, pick, fields);
                pin_read(pins, read);
                pick.set(Some(toggled(&toggle.selected, source, on, snapshot)));
            },
            onsubmit: move |_| {
                draft.pin(retry, pick, fields);
                pin_read(pins, read);
                let sources = sources_of(&draft.selected);
                let shown = effective(&fields.read(), &draft.initial);
                let input = match validate_link(&shown, &sources, true) {
                    Ok(input) => input,
                    Err(found) => { errors.set(found); return; }
                };
                errors.write().clear();
                let request = retry.write().submit(row.version, |version| {
                    correct_link_request(topic_id, Row { number: row.number, version }, input, pinned, snapshot, sources)
                });
                if let Some(request) = request { oncorrect.call(request); }
            },
        }
    }
}

/// The closed form that retracts a link, pinned at the first edit to the
/// link's version and the link snapshot its number came from.
#[component]
fn LinkRetractForm(
    topic_id: Uuid,
    row: Row,
    read: ReadPins,
    controller: Controller<RetractLinkWire>,
    pins: Signal<Option<ReadPins>>,
    onretract: EventHandler<RetractLinkWire>,
) -> Element {
    let Controller {
        mut retry,
        fields,
        mut errors,
        ..
    } = controller;
    let pending = retry.read().pending;
    let scope = format!("link-{}-retract", row.number);
    let pinned = pins_of(*pins.read(), read);
    rsx! {
        ChangeForm {
            name: RETRACT_LINK, scope, fields, errors, pending, selects: Vec::new(),
            reason: true,
            onedit: move |_| {
                if retry.peek().draft.is_none() {
                    retry.write().drafting(row.version);
                }
                pin_read(pins, read);
            },
            onsubmit: move |_| {
                pin_read(pins, read);
                let reason = match validate_retract(&fields.read()) {
                    Ok(reason) => reason,
                    Err(found) => { errors.set(found); return; }
                };
                errors.write().clear();
                let request = retry.write().submit(row.version, |version| {
                    retract_link_request(topic_id, Row { number: row.number, version }, pinned, reason)
                });
                if let Some(request) = request { onretract.call(request); }
            },
        }
    }
}

#[cfg(test)]
mod tests;
