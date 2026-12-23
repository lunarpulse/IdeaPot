// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The forms of the artifacts screen (S-10) on the shared form behaviour: the
//! generation of a draft of one kind (the screen's primary action), and on
//! the newest draft of each kind its update and its official-artifact mark.
//! Every problem the input alone decides is shown at once with the server's
//! sentence, the first one takes the focus and nothing is sent. The drafts,
//! problems, status lines, retained requests and open forms are the topic
//! frame's ([`ArtifactForms`]): they outlive a move between the topic's
//! screens, the frame sends the requests and sees an explicit read again, and
//! a coded refusal of the topic clears them all.
//!
//! The first touch (the submit included) pins what a draft is drafted
//! against: the three versions a generation declares, the newest draft of
//! the kind and the parts the current input asked of it for an update, the
//! version for a mark. A later read never re-bases it, and a draft the server
//! refuses as a conflict is discarded only by an explicit read again. Only
//! sending the same input again confirms an unknown outcome, and a form
//! stays offered while its outcome is unconfirmed, even once the read shows
//! the draft updated or marked, or no longer shows the kind's newest draft
//! (the form then stands in its own place above the drafts).
//!
//! An update and a mark are kept per kind (the same number of two kinds is
//! two drafts), and a confirmed one tells only its own form: the frame keeps
//! the last receipt of each form ([`ArtifactForms::receipts`]).

use std::collections::BTreeMap;
use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::artifact::*;

use crate::artifact_panel::newest_drafts;
use crate::artifacts::{generate_artifact, mark_artifact, update_artifact};
use crate::command::Command;
use crate::controls::{CheckOption, ChoiceGroup, SelectControl};
use crate::form::{
    action_offered, number_key, use_form, use_form_store_with, use_landing, FormDisclosure,
    FormDisclosureView, FormRequest, FormShell, FormSpec, FormStatus, FormStore, Issue, Issues,
    Landing, LandingReads, OnDemand,
};
use crate::i18n::{use_text, Msg};
use crate::refusal::Rejection;
use crate::topic_frame::{ArtifactsSnapshot, PanelRead, TopicFrameState};
use crate::workbench::server_field_name;

/// The id base of the generation form.
const GENERATE_BASE: &str = "artifact-generate";

/// The landing reads of an artifacts form: the artifacts read it lands in.
pub(crate) fn artifact_reads(data: Rc<ArtifactsWire>) -> LandingReads {
    LandingReads {
        workbench: None,
        understanding: None,
        agreement: None,
        session: None,
        sent: None,
        incoming: None,
        concepts: None,
        impact: None,
        executions: None,
        artifacts: Some(data),
        handoff: None,
        client_relay: None,
        sharing_policy: None,
        notifications: None,
    }
}

/// The label of a kind's request text (`prd` is `PRD`); empty for a text no
/// choice names.
fn label_of(kind: &str) -> String {
    artifact_kind_label(kind).unwrap_or_default().to_owned()
}

/// The request text of a kind's label (`PRD` is `prd`); empty (and so
/// refused by the server rather than aimed at another kind) for a label no
/// choice names.
fn value_of(label: &str) -> String {
    artifact_kind_value(label).unwrap_or_default().to_owned()
}

/// The store key of a kind's update or mark form (the kind's request text or
/// its label): its place among the kinds, never drawn or sent.
pub(crate) fn kind_key(kind: &str) -> Uuid {
    let place = ARTIFACT_KINDS
        .iter()
        .position(|(value, label)| *value == kind || *label == kind)
        .unwrap_or(ARTIFACT_KINDS.len());
    number_key(place as u64)
}

/// The label of the kind whose forms `key` keeps (see [`kind_key`]).
fn label_of_key(key: Uuid) -> Option<&'static str> {
    let place = usize::try_from(key.as_u128()).ok()?;
    ARTIFACT_KINDS.get(place).map(|(_, label)| *label)
}

// ── The requests ───────────────────────────────────────────────────────────

/// What the server answered a confirmed draft command with: the kind its
/// request named (by its label) and the number of the draft generated,
/// created or marked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ArtifactReceipt {
    pub(crate) kind: String,
    pub(crate) version: u64,
}

impl Command for GenerateArtifactWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl FormRequest for GenerateArtifactWire {
    type Receipt = ArtifactReceipt;

    async fn send(self) -> Result<ArtifactReceipt, ServerFnError> {
        let kind = label_of(&self.kind);
        // The tests hold the answer back to see who settles it.
        #[cfg(all(test, feature = "server"))]
        {
            if let Some(answer) = tests::held_generation_answer() {
                return answer
                    .await
                    .map(|version| ArtifactReceipt { kind, version });
            }
        }
        generate_artifact(self).await.map(|result| ArtifactReceipt {
            kind,
            version: result.version,
        })
    }

    /// The new draft of the request's kind.
    fn landing(&self, receipt: &ArtifactReceipt) -> Option<Landing> {
        Some(Landing::ArtifactDraft {
            kind: receipt.kind.clone(),
            version: receipt.version,
        })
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

impl FormRequest for UpdateArtifactWire {
    type Receipt = ArtifactReceipt;

    async fn send(self) -> Result<ArtifactReceipt, ServerFnError> {
        let kind = label_of(&self.kind);
        update_artifact(self).await.map(|result| ArtifactReceipt {
            kind,
            version: result.version,
        })
    }

    /// The new draft the update created.
    fn landing(&self, receipt: &ArtifactReceipt) -> Option<Landing> {
        Some(Landing::ArtifactDraft {
            kind: receipt.kind.clone(),
            version: receipt.version,
        })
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

impl FormRequest for MarkArtifactWire {
    type Receipt = ArtifactReceipt;

    async fn send(self) -> Result<ArtifactReceipt, ServerFnError> {
        let kind = label_of(&self.kind);
        mark_artifact(self).await.map(|result| ArtifactReceipt {
            kind,
            version: result.version,
        })
    }

    /// The draft, once the read shows it marked.
    fn landing(&self, receipt: &ArtifactReceipt) -> Option<Landing> {
        Some(Landing::ArtifactMarked {
            kind: receipt.kind.clone(),
            version: receipt.version,
        })
    }
}

// ── A generation ───────────────────────────────────────────────────────────

/// The versions a draft command declares, as read: the topic's, the
/// official content's stream and the drafts'.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Source {
    pub(crate) topic_version: u64,
    pub(crate) official_version: u64,
    pub(crate) generated_version: u64,
}

impl Source {
    pub(crate) fn of(data: &ArtifactsWire) -> Self {
        Self {
            topic_version: data.topic_version,
            official_version: data.official_stream_version,
            generated_version: data.generated_version,
        }
    }
}

/// The one field of a generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum GenerateField {
    Kind,
}

/// A generation as typed: the versions its first touch pinned and the
/// chosen kind's request text (empty: none chosen).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct GenerateDraft {
    pub(crate) source: Source,
    pub(crate) kind: String,
}

/// The generation of one draft of the chosen kind from the current official
/// content, declaring the versions its first touch pins.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GenerateSpec;

impl FormSpec for GenerateSpec {
    type Draft = GenerateDraft;
    type Field = GenerateField;
    /// The chosen kind's request text.
    type Edit = String;
    type Ctx = Source;
    type Request = GenerateArtifactWire;
    const FOLLOWS_READ: bool = true;

    fn initial(source: &Source) -> GenerateDraft {
        GenerateDraft {
            source: *source,
            kind: String::new(),
        }
    }

    fn apply(draft: &mut GenerateDraft, kind: String) -> GenerateField {
        draft.kind = kind;
        GenerateField::Kind
    }

    /// Exactly one of the five kinds, chosen explicitly.
    fn validate(draft: &GenerateDraft) -> Issues<GenerateField> {
        if artifact_kind_label(&draft.kind).is_some() {
            Issues::none()
        } else {
            Issues::new(vec![Issue {
                field: GenerateField::Kind,
                message: Msg::ChooseDraftKind,
            }])
        }
    }

    fn revalidates(_: GenerateField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &GenerateDraft) -> GenerateArtifactWire {
        GenerateArtifactWire {
            command_id: Uuid::nil(),
            topic_id,
            kind: draft.kind.clone(),
            topic_version: draft.source.topic_version,
            official_version: draft.source.official_version,
            generated_version: draft.source.generated_version,
        }
    }

    fn field_id(_: GenerateField, base: &str) -> String {
        format!("{base}-kind")
    }

    fn server_field(refusal: Rejection) -> Option<GenerateField> {
        server_field_name(refusal, |name| {
            name == crate::machine_text::ARTIFACTS_DRAFT_KIND
        })
        .map(|_| GenerateField::Kind)
    }
}

/// The choices of the kind select: request text and label.
pub(crate) fn kind_options() -> Vec<(String, String)> {
    ARTIFACT_KINDS
        .iter()
        .map(|(value, label)| ((*value).to_owned(), (*label).to_owned()))
        .collect()
}

// ── An update ──────────────────────────────────────────────────────────────

/// An update has no field: the member confirms the draft and parts it is
/// pinned to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum UpdateField {}

/// What an update is drafted against: the newest draft of a kind (its label
/// and number), the parts the current input asked of it then with their
/// causes, whether a recorded change reached it without naming a part, and
/// the versions read. The first touch pins it; later reads never move it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Reviewed {
    pub(crate) source: Source,
    pub(crate) label: String,
    pub(crate) version: u64,
    pub(crate) parts: Vec<ArtifactPendingPartWire>,
    pub(crate) undetermined: bool,
}

impl Reviewed {
    /// The newest draft `draft` of its kind in `data`, as it reads now.
    pub(crate) fn of(data: &ArtifactsWire, draft: &ArtifactDraftWire) -> Self {
        let pending = draft.pending.as_ref();
        Self {
            source: Source::of(data),
            label: draft.kind.clone(),
            version: draft.version,
            parts: pending.map_or_else(Vec::new, |pending| pending.parts.clone()),
            undetermined: pending.is_some_and(|pending| pending.undetermined),
        }
    }
}

/// The update of the newest draft of a kind: the server renders again the
/// parts the topic's current input reaches; the request names only the kind,
/// the reviewed draft and the versions read.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct UpdateSpec;

impl FormSpec for UpdateSpec {
    type Draft = Reviewed;
    type Field = UpdateField;
    type Edit = std::convert::Infallible;
    type Ctx = Reviewed;
    type Request = UpdateArtifactWire;
    const FOLLOWS_READ: bool = true;

    fn initial(ctx: &Reviewed) -> Reviewed {
        ctx.clone()
    }

    fn apply(_: &mut Reviewed, edit: std::convert::Infallible) -> UpdateField {
        match edit {}
    }

    fn validate(_: &Reviewed) -> Issues<UpdateField> {
        Issues::none()
    }

    fn revalidates(field: UpdateField) -> bool {
        match field {}
    }

    fn request(topic_id: Uuid, draft: &Reviewed) -> UpdateArtifactWire {
        UpdateArtifactWire {
            command_id: Uuid::nil(),
            topic_id,
            kind: value_of(&draft.label),
            base_version: draft.version,
            topic_version: draft.source.topic_version,
            official_version: draft.source.official_version,
            generated_version: draft.source.generated_version,
        }
    }

    fn field_id(field: UpdateField, _: &str) -> String {
        match field {}
    }

    /// Every update refusal is the form's status line: none names a field.
    fn server_field(_: Rejection) -> Option<UpdateField> {
        None
    }
}

// ── An official-artifact mark ──────────────────────────────────────────────

/// The one field of a mark: the confirmation of the exact version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum MarkField {
    Confirm,
}

/// A mark as drafted: the draft (its kind's label and number) and the
/// versions its first touch pinned, and whether the member confirmed that
/// they reviewed that exact version.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MarkDraft {
    pub(crate) source: Source,
    pub(crate) label: String,
    pub(crate) version: u64,
    pub(crate) confirmed: bool,
}

impl MarkDraft {
    /// The newest draft `draft` of its kind in `data`, unconfirmed.
    pub(crate) fn of(data: &ArtifactsWire, draft: &ArtifactDraftWire) -> Self {
        Self {
            source: Source::of(data),
            label: draft.kind.clone(),
            version: draft.version,
            confirmed: false,
        }
    }
}

/// A related member's mark of the newest draft of a kind as an official
/// artifact, with the explicit confirmation of the version its first touch
/// pins.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MarkSpec;

impl FormSpec for MarkSpec {
    type Draft = MarkDraft;
    type Field = MarkField;
    /// Whether the confirmation is checked.
    type Edit = bool;
    type Ctx = MarkDraft;
    type Request = MarkArtifactWire;
    const FOLLOWS_READ: bool = true;

    fn initial(ctx: &MarkDraft) -> MarkDraft {
        MarkDraft {
            confirmed: false,
            ..ctx.clone()
        }
    }

    fn apply(draft: &mut MarkDraft, confirmed: bool) -> MarkField {
        draft.confirmed = confirmed;
        MarkField::Confirm
    }

    fn validate(draft: &MarkDraft) -> Issues<MarkField> {
        if draft.confirmed {
            Issues::none()
        } else {
            Issues::new(vec![Issue {
                field: MarkField::Confirm,
                message: Msg::MarkConfirmMissing,
            }])
        }
    }

    fn revalidates(_: MarkField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &MarkDraft) -> MarkArtifactWire {
        MarkArtifactWire {
            command_id: Uuid::nil(),
            topic_id,
            kind: value_of(&draft.label),
            version: draft.version,
            topic_version: draft.source.topic_version,
            official_version: draft.source.official_version,
            generated_version: draft.source.generated_version,
        }
    }

    fn field_id(_: MarkField, base: &str) -> String {
        format!("{base}-confirm")
    }

    /// Every mark refusal is the form's status line: none names a field.
    fn server_field(_: Rejection) -> Option<MarkField> {
        None
    }
}

// ── The frame's stores ─────────────────────────────────────────────────────

/// Which artifacts form a receipt confirmed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ArtifactFormKind {
    Generate,
    Update,
    Mark,
}

/// The frame's states of the S-10 draft forms (see
/// [`crate::form::FormStore`]): the generation by the nil key, an update and
/// a mark by their kind's [`kind_key`]. `receipts` holds the last confirmed
/// receipt of each form, so its success sentence says what the server
/// recorded and a late confirmation only ever tells its own form.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct ArtifactForms {
    pub(crate) generate: FormStore<GenerateSpec>,
    pub(crate) update: FormStore<UpdateSpec>,
    pub(crate) mark: FormStore<MarkSpec>,
    pub(crate) receipts: Signal<BTreeMap<(ArtifactFormKind, Uuid), ArtifactReceipt>>,
}

/// What a confirmed command tells the frame: its receipt, for the form
/// (`form`, `key`) it confirmed.
pub(crate) fn record_receipt(
    receipts: Signal<BTreeMap<(ArtifactFormKind, Uuid), ArtifactReceipt>>,
    form: ArtifactFormKind,
    key: Uuid,
    receipt: ArtifactReceipt,
) {
    let mut receipts = receipts;
    receipts.write().insert((form, key), receipt);
}

/// The stores of the S-10 draft forms, created once per topic by the topic
/// frame; a confirmed submission starts the artifacts read again
/// (`revision`).
pub(crate) fn use_artifact_forms(revision: Signal<u64>) -> ArtifactForms {
    let receipts = use_signal(BTreeMap::<(ArtifactFormKind, Uuid), ArtifactReceipt>::new);
    let generated = use_callback(move |(key, receipt): (Uuid, ArtifactReceipt)| {
        record_receipt(receipts, ArtifactFormKind::Generate, key, receipt);
    });
    let updated = use_callback(move |(key, receipt): (Uuid, ArtifactReceipt)| {
        record_receipt(receipts, ArtifactFormKind::Update, key, receipt);
    });
    let marked = use_callback(move |(key, receipt): (Uuid, ArtifactReceipt)| {
        record_receipt(receipts, ArtifactFormKind::Mark, key, receipt);
    });
    ArtifactForms {
        generate: use_form_store_with(revision, Some(generated)),
        update: use_form_store_with(revision, Some(updated)),
        mark: use_form_store_with(revision, Some(marked)),
        receipts,
    }
}

impl ArtifactForms {
    /// An explicit read again of the artifacts read, seen by the frame
    /// whether or not the artifacts screen shows the forms.
    pub(crate) fn observe_reload(self, generation: u64) {
        self.generate.observe_reload(generation);
        self.update.observe_reload(generation);
        self.mark.observe_reload(generation);
    }

    /// What a coded refusal of the topic does: nothing protected stays.
    pub(crate) fn reset(self) {
        self.generate.reset();
        self.update.reset();
        self.mark.reset();
        let mut receipts = self.receipts;
        receipts.write().clear();
    }

    /// The success sentence of form (`form`, `key`): what its last confirmed
    /// receipt says the server recorded.
    fn outcome(self, form: ArtifactFormKind, key: Uuid) -> Msg {
        artifact_outcome(form, self.receipts.read().get(&(form, key)))
    }
}

/// The frame's watch on the artifacts read: each explicit read again it
/// applies reaches the draft forms, whichever screen is shown.
pub(crate) fn use_artifact_reload(forms: ArtifactForms, artifacts: PanelRead<ArtifactsSnapshot>) {
    let reload = artifacts.snapshot().map(|snapshot| snapshot.reload);
    use_effect(use_reactive!(|reload| {
        if let Some(generation) = reload {
            forms.observe_reload(generation);
        }
    }));
}

/// The success sentence of a draft form: the kind and number its last
/// confirmed receipt names. Without a receipt the sentence is never shown.
pub(crate) fn artifact_outcome(form: ArtifactFormKind, receipt: Option<&ArtifactReceipt>) -> Msg {
    let (kind, version) = receipt.map_or_else(
        || (String::new(), 0),
        |receipt| (receipt.kind.clone(), receipt.version),
    );
    match form {
        ArtifactFormKind::Generate => Msg::DraftGenerated { kind, version },
        ArtifactFormKind::Update => Msg::DraftUpdated { kind, version },
        ArtifactFormKind::Mark => Msg::DraftMarked { kind, version },
    }
}

/// Whether `data` shows the draft of `label` and `version` with its text
/// (what the member reviewed may be shown again).
fn displayable(data: &ArtifactsWire, label: &str, version: u64) -> bool {
    data.drafts.iter().any(|draft| {
        draft.kind == label
            && draft.version == version
            && draft.standing != DraftStandingWire::SourceUnavailable
    })
}

// ── The forms as drawn ─────────────────────────────────────────────────────

/// A generation as drawn: the kind (none chosen in advance), then what
/// generating does before the submit.
#[component]
pub(crate) fn GenerateView(
    base: String,
    draft: GenerateDraft,
    issues: Issues<GenerateField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<String>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::GenerateFormName).into_owned(),
            submit: t.get(Msg::GenerateSubmit).into_owned(),
            working: t.get(Msg::GenerateWorking).into_owned(),
            busy,
            status,
            onsubmit,
            submit_note: t.get(Msg::GenerateHelp).into_owned(),
            SelectControl {
                id: GenerateSpec::field_id(GenerateField::Kind, &base),
                label: t.get(Msg::DraftKindLabel).into_owned(),
                options: kind_options(),
                value: draft.kind.clone(),
                placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
                error: issues.message_of(GenerateField::Kind).map(|message| t.get(message.clone()).into_owned()),
                onchange: move |event: FormEvent| onedit.call(event.value()),
            }
        }
    }
}

/// An update as drawn: the draft it is pinned to and, while that draft can
/// be shown, the parts asked of it then with their causes; then what the
/// update does before the submit, which names the draft.
#[component]
pub(crate) fn UpdateView(
    base: String,
    draft: Reviewed,
    /// Whether the read still shows the pinned draft's text: a draft whose
    /// source can no longer be shown presents none of what was asked of it.
    displayable: bool,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let (label, version) = (draft.label.clone(), draft.version);
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::UpdateFormName).into_owned(),
            submit: t.get(Msg::UpdateSubmit { kind: label.clone(), version }).into_owned(),
            working: t.get(Msg::UpdateWorking).into_owned(),
            busy,
            status,
            onsubmit,
            submit_note: t.get(Msg::UpdateHelp).into_owned(),
            p { id: "{base}-reviewed", "data-record-kind": "reviewed_version",
                {t.get(Msg::ReviewedRequest { kind: label, version }).into_owned()}
            }
            if !displayable {
                p { "data-record-kind": "reviewed_unavailable", role: "status", "{t.get(Msg::DraftSourceUnavailable)}" }
            } else {
                if draft.undetermined {
                    p { "data-record-kind": "reviewed_undetermined", {t.get(Msg::AffectedPart { part: None }).into_owned()} }
                }
                if !draft.parts.is_empty() {
                    ul { id: "{base}-parts", class: "stack-tight",
                        for (index, part) in draft.parts.iter().enumerate() {
                            li { key: "{index}", "data-part": "{crate::artifacts::part_slug(Some(&part.heading))}",
                                p { "data-record-kind": "reviewed_part", {t.get(Msg::AffectedPart { part: Some(part.heading.clone()) }).into_owned()} }
                                for (position, cause) in part.causes.iter().enumerate() {
                                    p { key: "{position}", "data-record-kind": "reviewed_cause", {t.get(Msg::ImpactCause { cause: cause.clone() }).into_owned()} }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// A mark as drawn: the confirmation that names the exact kind and version,
/// then what marking records before the submit, which names the draft.
#[component]
pub(crate) fn MarkView(
    base: String,
    draft: MarkDraft,
    issues: Issues<MarkField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<bool>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let (label, version) = (draft.label.clone(), draft.version);
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::MarkFormName).into_owned(),
            submit: t.get(Msg::MarkSubmit { kind: label.clone(), version }).into_owned(),
            working: t.get(Msg::MarkWorking).into_owned(),
            busy,
            status,
            onsubmit,
            submit_note: t.get(Msg::MarkHelp).into_owned(),
            ChoiceGroup {
                id: "{base}-confirm-group",
                legend: t.get(Msg::MarkConfirmLegend).into_owned(),
                CheckOption {
                    id: MarkSpec::field_id(MarkField::Confirm, &base),
                    label: t.get(Msg::MarkConfirmLabel { kind: label, version }).into_owned(),
                    checked: draft.confirmed,
                    error: issues.message_of(MarkField::Confirm).map(|message| t.get(message.clone()).into_owned()),
                    onchange: move |event: FormEvent| onedit.call(event.checked()),
                }
            }
        }
    }
}

/// "Generate a draft", the artifacts screen's primary action, on the frame's
/// state: without official content its opening button says why beside it
/// and the form does not open, unless a request of it is in flight or its
/// outcome unknown.
#[component]
pub(crate) fn GenerateDisclosure(
    topic_id: Uuid,
    data: Rc<ArtifactsWire>,
    reload_generation: u64,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let forms = frame.artifact_forms;
    let base = GENERATE_BASE.to_owned();
    let form = use_form(
        forms.generate,
        Uuid::nil(),
        topic_id,
        base.clone(),
        reload_generation,
    );
    let ctx = Source::of(&data);
    let (draft, issues, status, busy) = form.shown(&ctx);
    let unsettled = form.slot.model.read().unsettled();
    let blocked_reason = (data.official.is_none() && !unsettled).then_some(Msg::NoOfficialReason);
    let outcome = forms.outcome(ArtifactFormKind::Generate, Uuid::nil());
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form);
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::GenerateOpen,
            outcome,
            // The primary action is always there: without official content
            // it says why instead of opening.
            offered: true,
            blocked_reason,
            on_demand,
            data: artifact_reads(data.clone()),
            GenerateView {
                base,
                draft,
                issues,
                status,
                busy,
                onedit: move |kind| editing.edit(&ctx, kind),
                onsubmit: move |_| submitting.submit(&ctx),
            }
        }
    }
}

/// The newest draft of kind `kind` (a label) in `data`, if the read shows one.
fn newest_of(data: &ArtifactsWire, kind: &str) -> Option<ArtifactDraftWire> {
    newest_drafts(data)
        .into_iter()
        .find(|draft| draft.kind == kind)
}

/// Opening a form with no field puts the focus on its submit button (the
/// shared opening focus looks for a field and finds none).
fn use_submit_focus_on_open(on_demand: Signal<crate::form::OnDemand>, base: &str) {
    let open = on_demand().open;
    let mut was_open = use_signal(|| open);
    let submit = format!("{base}-submit");
    use_effect(use_reactive!(|open| {
        if open && !*was_open.peek() {
            crate::section_scroll::focus_element_when_settled(&submit);
        }
        if *was_open.peek() != open {
            was_open.set(open);
        }
    }));
}

/// "Update the affected parts" of kind `kind` (a label) on the frame's
/// state, at the end of the kind's newest draft: offered while the current
/// input asks something of that draft, and while a request of it is in
/// flight or its outcome unknown, even once the read shows a newer draft with
/// nothing to update or no newest draft of the kind at all.
#[component]
pub(crate) fn UpdateDisclosure(
    topic_id: Uuid,
    data: Rc<ArtifactsWire>,
    kind: String,
    reload_generation: u64,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let forms = frame.artifact_forms;
    let key = kind_key(&kind);
    let base = format!("artifact-update-{}", value_of(&kind));
    let form = use_form(forms.update, key, topic_id, base.clone(), reload_generation);
    let newest = newest_of(&data, &kind);
    // Without the kind's newest draft only a pinned request is drawn: what it
    // was drafted against is the draft itself.
    let ctx = newest.as_ref().map_or_else(
        || form.slot.model.peek().draft.clone(),
        |draft| Reviewed::of(&data, draft),
    );
    let (draft, _, status, busy) = form.shown(&ctx);
    let allowed = newest.as_ref().is_some_and(|draft| draft.pending.is_some());
    let offered = action_offered(allowed, &form.slot.model.read());
    let shown = displayable(&data, &draft.label, draft.version);
    let outcome = forms.outcome(ArtifactFormKind::Update, key);
    let on_demand = form.slot.on_demand;
    use_submit_focus_on_open(on_demand, &base);
    let submitting = form;
    rsx! {
        FormDisclosureView {
            base: base.clone(),
            label: Msg::UpdateOpen,
            outcome,
            offered,
            on_demand,
            UpdateView {
                base,
                draft,
                displayable: shown,
                status,
                busy,
                onsubmit: move |_| submitting.submit(&ctx),
            }
        }
    }
}

/// "Mark this version as an official artifact" of kind `kind` (a label) on
/// the frame's state, at the end of the kind's newest draft: offered while
/// that draft is an unmarked draft whose text can be shown, and while a
/// request of it is in flight or its outcome unknown, even once the read
/// shows it marked. A member the frame's agreement read says is not related
/// sees why beside the opening button and cannot open it (without that read
/// the server judges).
#[component]
pub(crate) fn MarkDisclosure(
    topic_id: Uuid,
    data: Rc<ArtifactsWire>,
    kind: String,
    reload_generation: u64,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let forms = frame.artifact_forms;
    let key = kind_key(&kind);
    let base = format!("artifact-mark-{}", value_of(&kind));
    let form = use_form(forms.mark, key, topic_id, base.clone(), reload_generation);
    let newest = newest_of(&data, &kind);
    let ctx = newest.as_ref().map_or_else(
        || form.slot.model.peek().draft.clone(),
        |draft| MarkDraft::of(&data, draft),
    );
    let (draft, issues, status, busy) = form.shown(&ctx);
    let allowed = newest.as_ref().is_some_and(|draft| {
        draft.status == ArtifactStatusWire::Draft
            && draft.standing != DraftStandingWire::SourceUnavailable
    });
    let unsettled = form.slot.model.read().unsettled();
    let offered = action_offered(allowed, &form.slot.model.read());
    let related = frame
        .agreement
        .snapshot()
        .map(|snapshot| snapshot.data.viewer_related);
    let blocked_reason = (related == Some(false) && !unsettled).then_some(Msg::MarkNotRelated);
    let outcome = forms.outcome(ArtifactFormKind::Mark, key);
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form);
    let (editing_ctx, submitting_ctx) = (ctx.clone(), ctx);
    rsx! {
        FormDisclosureView {
            base: base.clone(),
            label: Msg::MarkOpen,
            outcome,
            offered,
            blocked_reason,
            on_demand,
            MarkView {
                base,
                draft,
                issues,
                status,
                busy,
                onedit: move |confirmed| editing.edit(&editing_ctx, confirmed),
                onsubmit: move |_| submitting.submit(&submitting_ctx),
            }
        }
    }
}

/// The update and mark of the newest draft of kind `kind` (a label), at the
/// end of that draft's record.
#[component]
pub(crate) fn DraftForms(
    topic_id: Uuid,
    data: Rc<ArtifactsWire>,
    kind: String,
    reload_generation: u64,
) -> Element {
    rsx! {
        UpdateDisclosure { topic_id, data: data.clone(), kind: kind.clone(), reload_generation }
        MarkDisclosure { topic_id, data, kind, reload_generation }
    }
}

/// The focus that follows a confirmed update or mark, one per kind and form,
/// waited for by the artifacts screen itself: the forms are drawn on their
/// kind's newest draft (or above the drafts), and the read that holds an
/// update's new draft replaces that record, so the form is redrawn on the
/// new one while the screen stays. The wait ends when the record is shown
/// and focused, or when the screen is left.
#[component]
pub(crate) fn DraftLandings(data: Rc<ArtifactsWire>) -> Element {
    let forms = use_context::<TopicFrameState>().artifact_forms;
    rsx! {
        for (_, label) in ARTIFACT_KINDS.iter() {
            KindLandings {
                key: "{label}",
                update: forms.update.slot(kind_key(label)).on_demand,
                mark: forms.mark.slot(kind_key(label)).on_demand,
                data: data.clone(),
            }
        }
    }
}

/// The waits of one kind's update and mark landings (see
/// [`DraftLandings`]); it draws nothing.
#[component]
fn KindLandings(
    update: Signal<OnDemand>,
    mark: Signal<OnDemand>,
    data: Rc<ArtifactsWire>,
) -> Element {
    let _update = use_landing(update, artifact_reads(data.clone()));
    let _mark = use_landing(mark, artifact_reads(data));
    rsx! {}
}

/// The updates and marks whose request is in flight or whose outcome is
/// unknown while the read shows no newest draft of their kind
/// (`div#artifact-kept-forms`, above the drafts): absence is no
/// confirmation, so each stays there to be confirmed by sending it again
/// until the server answers definitely.
#[component]
pub(crate) fn KeptForms(
    topic_id: Uuid,
    data: Rc<ArtifactsWire>,
    reload_generation: u64,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let forms = frame.artifact_forms;
    let drawn: Vec<String> = newest_drafts(&data)
        .into_iter()
        .map(|draft| draft.kind)
        .collect();
    let kept = |keys: Vec<Uuid>| -> Vec<&'static str> {
        keys.into_iter()
            .filter_map(label_of_key)
            .filter(|label| !drawn.iter().any(|drawn| drawn == label))
            .collect()
    };
    let updates = kept(
        forms
            .update
            .unsettled()
            .into_iter()
            .map(|(key, _)| key)
            .collect(),
    );
    let marks = kept(
        forms
            .mark
            .unsettled()
            .into_iter()
            .map(|(key, _)| key)
            .collect(),
    );
    if updates.is_empty() && marks.is_empty() {
        return rsx! {};
    }
    rsx! {
        div { id: "artifact-kept-forms", class: "stack",
            for label in updates {
                UpdateDisclosure { key: "update-{label}", topic_id, data: data.clone(), kind: label.to_owned(), reload_generation }
            }
            for label in marks {
                MarkDisclosure { key: "mark-{label}", topic_id, data: data.clone(), kind: label.to_owned(), reload_generation }
            }
        }
    }
}

#[cfg(all(test, feature = "server"))]
pub(crate) mod tests;
