// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-12's model data-processing panel: each approval of the topic with its
//! approver, settings and criteria, and — only for a shared administrator —
//! the way to approve, replace or withdraw one.
//!
//! A change is never written from the form: the form asks the server for a
//! preview (the approval in force and the one that would replace it, with the
//! key's version), and the confirmation sends that version back. A key that
//! changed meanwhile is refused, nothing is recorded, the panel reads again and
//! the change has to be previewed anew. A request whose outcome is unknown is
//! confirmed only by sending the same request again. The panel draws no
//! control for a member who cannot change approvals; the server refuses such a
//! request all the same.

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::{
    ApprovalCriteriaWire, ApprovalSettingsWire, DataProcessingChangeWire, DataProcessingKeyWire,
    DataProcessingPreviewWire,
};

use crate::command::{retained, Command};
use crate::controls::{
    ActionControl, ActionKind, CheckOption, FeedbackMessage, InputControl, Tone,
};
use crate::data_processing_policy::{
    apply_data_processing_change, approval_rows, key_rows, preview_data_processing_change, who_row,
};
use crate::form::{classify, FormShell, FormStatus, FormStatusLine};
use crate::i18n::{use_text, Msg, Text};
use crate::permission_panel::PermissionPanel;
use crate::topic_frame::{DataProcessingRead, TopicFrameState};

impl Command for DataProcessingChangeWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

// ── The draft ──────────────────────────────────────────────────────────────

/// What the approval form holds. Response storage and hosted tools are not
/// asked: an approval of this deployment allows neither.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ApprovalDraft {
    pub(crate) model_id: String,
    pub(crate) training_use_excluded: bool,
    pub(crate) abuse_log_retention_accepted: bool,
    pub(crate) abuse_log_note: String,
    pub(crate) subprocessors_reviewed_on: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Field {
    Model,
    Training,
    Abuse,
    AbuseNote,
    Subprocessors,
}

impl Field {
    fn id(self, base: &str) -> String {
        let suffix = match self {
            Field::Model => "model",
            Field::Training => "training",
            Field::Abuse => "abuse",
            Field::AbuseNote => "abuse-note",
            Field::Subprocessors => "subprocessors",
        };
        format!("{base}-{suffix}")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Edit {
    Model(String),
    Training(bool),
    Abuse(bool),
    AbuseNote(String),
    Subprocessors(String),
}

impl ApprovalDraft {
    pub(crate) fn apply(&mut self, edit: Edit) {
        match edit {
            Edit::Model(value) => self.model_id = value,
            Edit::Training(value) => self.training_use_excluded = value,
            Edit::Abuse(value) => self.abuse_log_retention_accepted = value,
            Edit::AbuseNote(value) => self.abuse_log_note = value,
            Edit::Subprocessors(value) => self.subprocessors_reviewed_on = value,
        }
    }
}

/// `YYYY-MM-DD` with a plausible month and day: the server's own rule.
fn is_iso_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let numeric = |range: core::ops::Range<usize>| bytes[range].iter().all(u8::is_ascii_digit);
    if !numeric(0..4) || !numeric(5..7) || !numeric(8..10) {
        return false;
    }
    let month: u32 = value[5..7].parse().unwrap_or(0);
    let day: u32 = value[8..10].parse().unwrap_or(0);
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

/// Every problem the client can know, in field order: the web form requires
/// the model and all three criteria.
pub(crate) fn problems(draft: &ApprovalDraft) -> Vec<(Field, Msg)> {
    let mut found = Vec::new();
    if draft.model_id.trim().is_empty() {
        found.push((Field::Model, Msg::DataApprovalModelEmpty));
    }
    if !draft.training_use_excluded {
        found.push((Field::Training, Msg::DataApprovalTrainingRequired));
    }
    if !draft.abuse_log_retention_accepted {
        found.push((Field::Abuse, Msg::DataApprovalAbuseRequired));
    }
    if draft.abuse_log_note.trim().is_empty() {
        found.push((Field::AbuseNote, Msg::DataApprovalAbuseNoteEmpty));
    }
    if !is_iso_date(draft.subprocessors_reviewed_on.trim()) {
        found.push((Field::Subprocessors, Msg::DataApprovalSubprocessorsFormat));
    }
    found
}

/// The settings a valid draft asks for.
pub(crate) fn settings_of(draft: &ApprovalDraft) -> ApprovalSettingsWire {
    ApprovalSettingsWire {
        model_id: draft.model_id.trim().to_owned(),
        store_responses: false,
        hosted_tools: Vec::new(),
        criteria: ApprovalCriteriaWire {
            training_use_excluded: Some(true),
            abuse_log_retention_accepted: Some(true),
            abuse_log_note: Some(draft.abuse_log_note.trim().to_owned()),
            subprocessors_reviewed_on: Some(draft.subprocessors_reviewed_on.trim().to_owned()),
        },
    }
}

// ── How a request ended ────────────────────────────────────────────────────

/// How a failed preview or confirmation is told.
#[derive(Debug, Clone, PartialEq)]
enum Failed {
    /// The key changed since the preview: nothing was recorded.
    Conflict,
    /// The server may or may not have recorded it.
    Unknown,
    /// Not recorded, as the form says it.
    Rejected(FormStatus),
}

fn failed(error: &ServerFnError) -> Failed {
    match classify(error) {
        FormStatus::Unknown => Failed::Unknown,
        FormStatus::Conflict => Failed::Conflict,
        FormStatus::Rejected(refusal)
            if refusal.is(ideapot_wire::MessageCodeWire::DataApprovalConflict) =>
        {
            Failed::Conflict
        }
        other => Failed::Rejected(other),
    }
}

// ── The editor's state ─────────────────────────────────────────────────────

/// A change as previewed: the request the confirmation sends (it carries the
/// key version the preview reported) and what the server said it would do.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Staged {
    pub(crate) request: DataProcessingChangeWire,
    pub(crate) preview: DataProcessingPreviewWire,
}

#[derive(Debug, Clone, PartialEq)]
enum Stage {
    Closed,
    Form,
    Preview(Box<Staged>),
}

/// One approval key's editor: the signals of its stages and the frame's read
/// it asks to be read again.
#[derive(Clone, Copy)]
struct Editor {
    topic_id: Uuid,
    stage: Signal<Stage>,
    draft: Signal<ApprovalDraft>,
    issues: Signal<Vec<(Field, Msg)>>,
    status: Signal<Option<FormStatus>>,
    busy: Signal<bool>,
    saved: Signal<Option<Msg>>,
    /// The confirmation sent and not yet settled: its command id is kept
    /// while the outcome is unknown.
    retained: Signal<Option<DataProcessingChangeWire>>,
    read: DataProcessingRead,
}

impl Editor {
    /// Asks the server for the preview of a change.
    fn preview(self, provider: String, purpose: String, settings: Option<ApprovalSettingsWire>) {
        let Editor {
            topic_id,
            mut stage,
            mut status,
            mut busy,
            mut saved,
            ..
        } = self;
        if *busy.peek() {
            return;
        }
        busy.set(true);
        status.set(None);
        saved.set(None);
        spawn(async move {
            let request = DataProcessingChangeWire {
                command_id: Uuid::nil(),
                topic_id,
                provider,
                purpose,
                settings,
                expected_version: 0,
            };
            let answer = preview_data_processing_change(request.clone()).await;
            busy.set(false);
            match answer {
                Ok(preview) => {
                    let request = DataProcessingChangeWire {
                        expected_version: preview.version,
                        ..request
                    };
                    stage.set(Stage::Preview(Box::new(Staged { request, preview })));
                }
                Err(error) => status.set(Some(match failed(&error) {
                    Failed::Conflict => FormStatus::Refused(Msg::DataApprovalConflict),
                    Failed::Unknown => FormStatus::Unknown,
                    Failed::Rejected(refusal) => refusal,
                })),
            }
        });
    }

    /// Sends the confirmed change. The same request again keeps its command
    /// id, so an unknown outcome is settled by sending it once more.
    fn confirm(self, staged: Staged) {
        let Editor {
            mut stage,
            mut draft,
            mut issues,
            mut status,
            mut busy,
            mut saved,
            retained: mut retained_request,
            read,
            ..
        } = self;
        if *busy.peek() {
            return;
        }
        let withdrawing = staged.request.settings.is_none();
        let request = retained(retained_request.peek().clone(), staged.request);
        retained_request.set(Some(request.clone()));
        busy.set(true);
        status.set(None);
        spawn(async move {
            let answer = apply_data_processing_change(request).await;
            busy.set(false);
            match answer {
                Ok(()) => {
                    retained_request.set(None);
                    stage.set(Stage::Closed);
                    draft.set(ApprovalDraft::default());
                    issues.set(Vec::new());
                    saved.set(Some(if withdrawing {
                        Msg::DataApprovalWithdrawnDone
                    } else {
                        Msg::DataApprovalSaved
                    }));
                    read.read_again();
                }
                Err(error) => match failed(&error) {
                    Failed::Conflict => {
                        retained_request.set(None);
                        stage.set(Stage::Closed);
                        status.set(Some(FormStatus::Refused(Msg::DataApprovalConflict)));
                        read.read_again();
                    }
                    Failed::Unknown => status.set(Some(FormStatus::Unknown)),
                    Failed::Rejected(refusal) => {
                        retained_request.set(None);
                        status.set(Some(refusal));
                    }
                },
            }
        });
    }
}

// ── The views ──────────────────────────────────────────────────────────────

fn error_of(t: Text, issues: &[(Field, Msg)], field: Field) -> Option<String> {
    issues
        .iter()
        .find(|(candidate, _)| *candidate == field)
        .map(|(_, message)| t.get(message.clone()).into_owned())
}

/// The approval form as drawn: the model and the three criteria.
#[component]
pub(crate) fn ApprovalFormView(
    base: String,
    replacing: bool,
    draft: ApprovalDraft,
    issues: Vec<(Field, Msg)>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<Edit>,
    #[props(default)] onsubmit: EventHandler<()>,
    #[props(default)] oncancel: EventHandler<()>,
) -> Element {
    let t = use_text();
    let name = if replacing {
        Msg::DataApprovalFormReplace
    } else {
        Msg::DataApprovalFormNew
    };
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(name).into_owned(),
            submit: t.get(Msg::DataApprovalPreviewAction).into_owned(),
            working: t.get(Msg::DataApprovalPreviewing).into_owned(),
            busy,
            status,
            onsubmit,
            InputControl {
                id: Field::Model.id(&base),
                label: t.get(Msg::DataApprovalModelRow).into_owned(),
                value: Some(draft.model_id.clone()),
                required: true,
                error: error_of(t, &issues, Field::Model),
                oninput: move |event: FormEvent| onedit.call(Edit::Model(event.value())),
            }
            CheckOption {
                id: Field::Training.id(&base),
                label: t.get(Msg::DataApprovalTrainingField).into_owned(),
                checked: draft.training_use_excluded,
                error: error_of(t, &issues, Field::Training),
                onchange: move |event: FormEvent| onedit.call(Edit::Training(event.checked())),
            }
            CheckOption {
                id: Field::Abuse.id(&base),
                label: t.get(Msg::DataApprovalAbuseField).into_owned(),
                checked: draft.abuse_log_retention_accepted,
                error: error_of(t, &issues, Field::Abuse),
                onchange: move |event: FormEvent| onedit.call(Edit::Abuse(event.checked())),
            }
            InputControl {
                id: Field::AbuseNote.id(&base),
                label: t.get(Msg::DataApprovalAbuseNoteField).into_owned(),
                multiline: true,
                value: Some(draft.abuse_log_note.clone()),
                required: true,
                error: error_of(t, &issues, Field::AbuseNote),
                oninput: move |event: FormEvent| onedit.call(Edit::AbuseNote(event.value())),
            }
            InputControl {
                id: Field::Subprocessors.id(&base),
                label: t.get(Msg::DataApprovalSubprocessorsField).into_owned(),
                input_type: "date",
                value: Some(draft.subprocessors_reviewed_on.clone()),
                required: true,
                error: error_of(t, &issues, Field::Subprocessors),
                oninput: move |event: FormEvent| onedit.call(Edit::Subprocessors(event.value())),
            }
        }
        div { class: "action-row",
            ActionControl {
                id: "{base}-cancel",
                label: t.get(Msg::DataApprovalCancel).into_owned(),
                kind: ActionKind::Secondary,
                busy,
                onclick: move |_| oncancel.call(()),
            }
        }
    }
}

/// The change preview, drawn in place of the form: the approval in force and
/// the one that would replace it (or that nothing would be left), the version
/// the confirmation is tied to and the outcome of a confirmation that failed.
#[component]
pub(crate) fn ApprovalPreviewView(
    base: String,
    staged: Staged,
    busy: bool,
    status: Option<FormStatus>,
    #[props(default)] onconfirm: EventHandler<()>,
    #[props(default)] onback: EventHandler<()>,
    #[props(default)] oncancel: EventHandler<()>,
) -> Element {
    let t = use_text();
    let withdrawing = staged.preview.after.is_none();
    let before = staged.preview.before.as_ref().map(approval_rows);
    let after = staged.preview.after.as_ref().map(approval_rows);
    let (confirm, working, kind) = if withdrawing {
        (
            Msg::DataApprovalConfirmWithdraw,
            Msg::DataApprovalConfirming,
            ActionKind::Danger,
        )
    } else {
        (
            Msg::DataApprovalConfirmSet,
            Msg::DataApprovalConfirming,
            ActionKind::Primary,
        )
    };
    rsx! {
        section {
            id: "{base}-preview",
            class: "stack",
            "aria-labelledby": "{base}-preview-heading",
            h4 { id: "{base}-preview-heading", class: "type-label", "{t.get(Msg::DataApprovalPreviewHeading)}" }
            p { id: "{base}-preview-version", class: "type-meta",
                "{t.get(Msg::DataApprovalPreviewVersion(staged.preview.version))}"
            }
            if let Some(rows) = before {
                PermissionPanel {
                    id: format!("{base}-before"),
                    heading: Msg::DataApprovalBeforeHeading,
                    rows,
                    nested: true,
                }
            } else {
                p { id: "{base}-before", class: "type-body", "{t.get(Msg::DataApprovalBeforeNone)}" }
            }
            if let Some(rows) = after {
                PermissionPanel {
                    id: format!("{base}-after"),
                    heading: Msg::DataApprovalAfterHeading,
                    rows,
                    nested: true,
                }
            } else {
                p { id: "{base}-after", class: "type-body", "{t.get(Msg::DataApprovalAfterWithdrawn)}" }
            }
            div { class: "action-row",
                ActionControl {
                    id: "{base}-confirm",
                    label: t.get(confirm).into_owned(),
                    kind,
                    busy,
                    busy_label: t.get(working).into_owned(),
                    onclick: move |_| onconfirm.call(()),
                }
                ActionControl {
                    id: "{base}-back",
                    label: t.get(Msg::DataApprovalBack).into_owned(),
                    kind: ActionKind::Secondary,
                    busy,
                    onclick: move |_| onback.call(()),
                }
                ActionControl {
                    id: "{base}-cancel",
                    label: t.get(Msg::DataApprovalCancel).into_owned(),
                    kind: ActionKind::Secondary,
                    busy,
                    onclick: move |_| oncancel.call(()),
                }
            }
        }
        FormStatusLine { id: "{base}-status", status }
    }
}

// ── The editor on the frame's state ────────────────────────────────────────

/// Approve, replace or withdraw one key. Only a shared administrator's panel
/// draws it (the server decides again on every request). `current` is the
/// key as read, none for the first approval of a key.
#[component]
fn ApprovalEditor(
    topic_id: Uuid,
    base: String,
    provider: String,
    purpose: String,
    current: Option<DataProcessingKeyWire>,
    saved: Signal<Option<Msg>>,
) -> Element {
    let t = use_text();
    let read = use_context::<TopicFrameState>().data_processing;
    let stage = use_signal(|| Stage::Closed);
    let draft = use_signal(ApprovalDraft::default);
    let issues = use_signal(Vec::<(Field, Msg)>::new);
    let status = use_signal(|| None::<FormStatus>);
    let busy = use_signal(|| false);
    let retained_request = use_signal(|| None::<DataProcessingChangeWire>);
    let editor = Editor {
        topic_id,
        stage,
        draft,
        issues,
        status,
        busy,
        saved,
        retained: retained_request,
        read,
    };
    let in_force = current.as_ref().is_some_and(|key| !key.withdrawn);
    let model = current
        .as_ref()
        .map(|key| key.approval.model_id.clone())
        .unwrap_or_default();
    let stage_now = stage();
    let staged = match &stage_now {
        Stage::Preview(staged) => Some((**staged).clone()),
        _ => None,
    };
    let (withdraw_provider, withdraw_purpose) = (provider.clone(), purpose.clone());
    let back_to = match &staged {
        Some(staged) if staged.request.settings.is_some() => Stage::Form,
        _ => Stage::Closed,
    };
    rsx! {
        div { id: "{base}-region", class: "stack-tight",
            if let Some(staged) = staged {
                ApprovalPreviewView {
                    base: base.clone(),
                    staged: staged.clone(),
                    busy: busy(),
                    status: status(),
                    onconfirm: move |_| editor.confirm(staged.clone()),
                    onback: move |_| {
                        let mut stage = editor.stage;
                        let mut status = editor.status;
                        let mut retained_request = editor.retained;
                        // An abandoned request whose outcome is unknown may have been
                        // recorded: read the approvals again rather than keep the old value.
                        let unsettled = retained_request.peek().is_some();
                        retained_request.set(None);
                        if unsettled {
                            editor.read.read_again();
                        }
                        status.set(None);
                        stage.set(back_to.clone());
                    },
                    oncancel: move |_| {
                        let mut stage = editor.stage;
                        let mut status = editor.status;
                        let mut retained_request = editor.retained;
                        // An abandoned request whose outcome is unknown may have been
                        // recorded: read the approvals again rather than keep the old value.
                        let unsettled = retained_request.peek().is_some();
                        retained_request.set(None);
                        if unsettled {
                            editor.read.read_again();
                        }
                        status.set(None);
                        stage.set(Stage::Closed);
                    },
                }
            } else if matches!(stage_now, Stage::Form) {
                ApprovalFormView {
                    base: base.clone(),
                    replacing: in_force,
                    draft: draft(),
                    issues: issues(),
                    status: status(),
                    busy: busy(),
                    onedit: move |edit| {
                        let mut draft = editor.draft;
                        draft.write().apply(edit);
                    },
                    onsubmit: move |_| {
                        let found = problems(&editor.draft.peek());
                        let mut issues = editor.issues;
                        let mut status = editor.status;
                        if !found.is_empty() {
                            status.set(Some(FormStatus::Invalid(found.len())));
                            issues.set(found);
                            return;
                        }
                        issues.set(Vec::new());
                        let settings = settings_of(&editor.draft.peek());
                        editor.preview(provider.clone(), purpose.clone(), Some(settings));
                    },
                    oncancel: move |_| {
                        let mut stage = editor.stage;
                        let mut status = editor.status;
                        status.set(None);
                        stage.set(Stage::Closed);
                    },
                }
            } else {
                FormStatusLine { id: "{base}-status", status: status() }
                div { class: "action-row",
                    ActionControl {
                        id: "{base}-open",
                        label: t.get(if in_force { Msg::DataApprovalOpenReplace } else { Msg::DataApprovalOpenNew }).into_owned(),
                        kind: ActionKind::Secondary,
                        onclick: move |_| {
                            let mut draft = editor.draft;
                            let mut status = editor.status;
                            let mut saved = editor.saved;
                            let mut stage = editor.stage;
                            if draft.peek().model_id.is_empty() {
                                draft.write().model_id = model.clone();
                            }
                            saved.set(None);
                            status.set(None);
                            stage.set(Stage::Form);
                        },
                    }
                    if in_force {
                        ActionControl {
                            id: "{base}-withdraw",
                            label: t.get(Msg::DataApprovalOpenWithdraw).into_owned(),
                            kind: ActionKind::Danger,
                            busy: busy(),
                            onclick: move |_| editor.preview(withdraw_provider.clone(), withdraw_purpose.clone(), None),
                        }
                    }
                }
            }
        }
    }
}

// ── The panel ──────────────────────────────────────────────────────────────

/// One key of the panel: its rows and, for a shared administrator, its editor.
#[component]
fn ApprovalKey(
    topic_id: Uuid,
    index: usize,
    approval: DataProcessingKeyWire,
    can_edit: bool,
    saved: Signal<Option<Msg>>,
) -> Element {
    let t = use_text();
    let id = format!("settings-data-processing-{index}");
    let state = if approval.withdrawn {
        crate::machine_text::DATA_APPROVAL_WITHDRAWN
    } else {
        crate::machine_text::DATA_APPROVAL_IN_FORCE
    };
    let rows = key_rows(t, &approval);
    let provider = approval.approval.provider.clone();
    let purpose = approval.approval.purpose.clone();
    let heading = Msg::DataApprovalKeyHeading {
        provider: provider.clone(),
        purpose: purpose.clone(),
    };
    rsx! {
        div { class: "stack-tight", "data-approval-state": state,
            PermissionPanel { id: id.clone(), heading, rows, nested: true,
                if can_edit {
                    ApprovalEditor {
                        topic_id,
                        base: "{id}-edit",
                        provider,
                        purpose,
                        current: Some(approval.clone()),
                        saved,
                    }
                }
            }
        }
    }
}

/// The data-processing panel of S-12: who can change approvals, every key of
/// the topic and, for a shared administrator, the first approval of the
/// deployment's provider. It takes the frame's read: still being read, or
/// failed, it says so instead of rows; a read again that failed keeps the
/// last read's rows and says they may be out of date.
#[component]
pub(crate) fn DataProcessingPanel(topic_id: Uuid) -> Element {
    let t = use_text();
    let read = use_context::<TopicFrameState>().data_processing;
    let approvals = read.approvals();
    let status = read.status();
    let saved = use_signal(|| None::<Msg>);
    let can_edit = approvals.as_ref().is_some_and(|data| data.can_edit);
    let rows = approvals
        .as_ref()
        .map(|data| vec![who_row(data.can_edit)])
        .unwrap_or_default();
    let provider = crate::machine_text::DATA_APPROVAL_PROVIDER.to_owned();
    let purpose = crate::machine_text::DATA_APPROVAL_PURPOSE.to_owned();
    let first_approval = approvals.as_ref().is_some_and(|data| {
        !data
            .keys
            .iter()
            .any(|key| key.approval.provider == provider && key.approval.purpose == purpose)
    });
    rsx! {
        PermissionPanel {
            id: "settings-data-processing".to_owned(),
            heading: Msg::DataApprovalHeading,
            rows,
            note: Some(Msg::DataApprovalNote),
            focusable: true,
            if let Some(message) = saved() {
                FeedbackMessage {
                    id: "settings-data-processing-saved",
                    tone: Tone::Success,
                    text: t.get(message).into_owned(),
                }
            }
            if let Some(data) = &approvals {
                if status.failed {
                    FeedbackMessage {
                        id: "settings-data-processing-stale",
                        tone: Tone::Warning,
                        text: t.get(Msg::DataApprovalStale).into_owned(),
                    }
                }
                if data.keys.is_empty() {
                    p { id: "settings-data-processing-none", class: "type-meta",
                        "{t.get(Msg::DataApprovalNone)}"
                    }
                }
                for (index , key) in data.keys.iter().enumerate() {
                    ApprovalKey {
                        key: "{index}",
                        topic_id,
                        index,
                        approval: key.clone(),
                        can_edit,
                        saved,
                    }
                }
                if can_edit && first_approval {
                    ApprovalEditor {
                        topic_id,
                        base: "settings-data-processing-new".to_owned(),
                        provider,
                        purpose,
                        current: None,
                        saved,
                    }
                }
            } else if status.failed {
                FeedbackMessage {
                    id: "settings-data-processing-failed",
                    tone: Tone::Error,
                    text: t.get(Msg::DataApprovalLoadFailed).into_owned(),
                }
            } else if status.updating {
                p { role: "status", class: "type-meta", "{t.get(Msg::DataApprovalLoading)}" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ideapot_wire::{DataProcessingApprovalWire, UiLocale};

    fn render<P: Clone + 'static>(app: fn(P) -> Element, props: P) -> String {
        let mut dom = VirtualDom::new_with_props(app, props);
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    fn approval(model: &str) -> DataProcessingApprovalWire {
        DataProcessingApprovalWire {
            provider: "openai".into(),
            purpose: "demo".into(),
            model_id: model.into(),
            store_responses: false,
            hosted_tools: Vec::new(),
            criteria: ApprovalCriteriaWire {
                training_use_excluded: Some(true),
                abuse_log_retention_accepted: Some(true),
                abuse_log_note: Some("Legal holds only.".into()),
                subprocessors_reviewed_on: Some("2026-12-07".into()),
            },
        }
    }

    fn staged(before: Option<&str>, after: Option<&str>, version: u64) -> Staged {
        Staged {
            request: DataProcessingChangeWire {
                command_id: Uuid::nil(),
                topic_id: Uuid::from_u128(7),
                provider: "openai".into(),
                purpose: "demo".into(),
                settings: after.map(|model| settings_of(&valid_draft(model))),
                expected_version: version,
            },
            preview: DataProcessingPreviewWire {
                version,
                before: before.map(approval),
                after: after.map(approval),
            },
        }
    }

    fn valid_draft(model: &str) -> ApprovalDraft {
        ApprovalDraft {
            model_id: model.into(),
            training_use_excluded: true,
            abuse_log_retention_accepted: true,
            abuse_log_note: "Legal holds only.".into(),
            subprocessors_reviewed_on: "2026-12-07".into(),
        }
    }

    #[derive(Clone, PartialEq, Props)]
    struct PreviewProps {
        staged: Staged,
        status: Option<FormStatus>,
        text: Text,
    }

    #[component]
    fn PreviewHarness(props: PreviewProps) -> Element {
        use_context_provider(|| props.text.locale());
        rsx! {
            ApprovalPreviewView {
                base: "approval".to_owned(),
                staged: props.staged,
                busy: false,
                status: props.status,
            }
        }
    }

    fn preview_html(staged: Staged, status: Option<FormStatus>, text: Text) -> String {
        render(
            PreviewHarness,
            PreviewProps {
                staged,
                status,
                text,
            },
        )
    }

    #[derive(Clone, PartialEq, Props)]
    struct FormProps {
        draft: ApprovalDraft,
        issues: Vec<(Field, Msg)>,
        status: Option<FormStatus>,
    }

    #[component]
    fn FormHarness(props: FormProps) -> Element {
        rsx! {
            ApprovalFormView {
                base: "approval".to_owned(),
                replacing: false,
                draft: props.draft,
                issues: props.issues,
                status: props.status,
                busy: false,
            }
        }
    }

    fn form_html(draft: ApprovalDraft, status: Option<FormStatus>) -> String {
        let issues = problems(&draft);
        render(
            FormHarness,
            FormProps {
                draft,
                issues,
                status,
            },
        )
    }

    #[test]
    fn an_empty_draft_has_every_problem_in_field_order_and_a_full_one_none() {
        let found = problems(&ApprovalDraft::default());
        assert_eq!(
            found.iter().map(|(field, _)| *field).collect::<Vec<_>>(),
            vec![
                Field::Model,
                Field::Training,
                Field::Abuse,
                Field::AbuseNote,
                Field::Subprocessors
            ]
        );
        assert!(problems(&valid_draft("model-1")).is_empty());
        for date in ["2026-12-7", "2026/12/07", "2026-13-01", "2026-12-32", ""] {
            let mut draft = valid_draft("model-1");
            draft.subprocessors_reviewed_on = date.into();
            assert_eq!(
                problems(&draft),
                vec![(Field::Subprocessors, Msg::DataApprovalSubprocessorsFormat)],
                "{date}"
            );
        }
        let mut blank = valid_draft("model-1");
        blank.abuse_log_note = "   ".into();
        assert_eq!(
            problems(&blank),
            vec![(Field::AbuseNote, Msg::DataApprovalAbuseNoteEmpty)]
        );
    }

    #[test]
    fn the_settings_a_draft_asks_for_allow_no_storage_and_no_tools() {
        let mut draft = valid_draft("  model-1 ");
        draft.subprocessors_reviewed_on = " 2026-12-07 ".into();
        let settings = settings_of(&draft);
        assert_eq!(settings.model_id, "model-1");
        assert!(!settings.store_responses);
        assert!(settings.hosted_tools.is_empty());
        assert_eq!(settings.criteria.training_use_excluded, Some(true));
        assert_eq!(settings.criteria.abuse_log_retention_accepted, Some(true));
        assert_eq!(
            settings.criteria.abuse_log_note.as_deref(),
            Some("Legal holds only.")
        );
        assert_eq!(
            settings.criteria.subprocessors_reviewed_on.as_deref(),
            Some("2026-12-07")
        );
    }

    #[test]
    fn the_form_draws_the_model_and_the_three_criteria_with_their_problems() {
        let html = form_html(ApprovalDraft::default(), None);
        for id in [
            "approval-model",
            "approval-training",
            "approval-abuse",
            "approval-abuse-note",
            "approval-subprocessors",
            "approval-submit",
            "approval-cancel",
        ] {
            assert!(html.contains(&format!("id=\"{id}\"")), "{id}: {html}");
        }
        assert!(html.contains("Preview the change"), "{html}");
        assert!(html.contains("Enter the model."), "{html}");
        assert!(
            html.contains("Confirm that the provider does not train on these requests."),
            "{html}"
        );
        assert!(html.contains("Enter the date as YYYY-MM-DD."), "{html}");
        assert!(
            crate::test_support::repeated_ids(&html).is_empty(),
            "{html}"
        );
        // A complete draft has no problem line.
        let clean = form_html(valid_draft("model-1"), None);
        assert!(!clean.contains("input-control__error"), "{clean}");
        assert!(clean.contains("value=\"model-1\""), "{clean}");
        // A conflict is said in the catalog's words.
        let conflict = form_html(
            valid_draft("model-1"),
            Some(FormStatus::Refused(Msg::DataApprovalConflict)),
        );
        assert!(
            conflict.contains("The approval changed after this preview, so nothing was recorded."),
            "{conflict}"
        );
    }

    #[test]
    fn a_replacement_preview_shows_before_and_after_and_the_version() {
        let html = preview_html(
            staged(Some("model-1"), Some("model-2"), 3),
            None,
            Text::new(UiLocale::En),
        );
        assert!(html.contains("Change preview"), "{html}");
        let before = html.find("id=\"approval-before\"").expect("before");
        let after = html.find("id=\"approval-after\"").expect("after");
        assert!(before < after, "{html}");
        assert!(
            html.contains("model-1") && html.contains("model-2"),
            "{html}"
        );
        assert!(html.contains("Shown for approval version 3."), "{html}");
        assert!(html.contains("Confirm approval"), "{html}");
        assert!(html.contains("Back to the form"), "{html}");
        assert!(!html.contains("action-control--danger"), "{html}");
        assert!(
            crate::test_support::repeated_ids(&html).is_empty(),
            "{html}"
        );
    }

    #[test]
    fn a_first_approval_says_nothing_was_in_force() {
        let html = preview_html(
            staged(None, Some("model-1"), 0),
            None,
            Text::new(UiLocale::En),
        );
        assert!(
            html.contains("No approval is in force for this provider and purpose."),
            "{html}"
        );
        assert!(html.contains("Shown for approval version 0."), "{html}");
    }

    #[test]
    fn a_withdrawal_preview_says_nothing_is_sent_after_it() {
        let html = preview_html(
            staged(Some("model-1"), None, 2),
            None,
            Text::new(UiLocale::En),
        );
        assert!(
            html.contains("No approval: nothing is sent for this provider and purpose."),
            "{html}"
        );
        assert!(html.contains("Confirm withdrawal"), "{html}");
        assert!(html.contains("action-control--danger"), "{html}");
        assert!(!html.contains("Confirm approval"), "{html}");
    }

    #[test]
    fn an_unknown_outcome_is_said_under_the_preview() {
        let html = preview_html(
            staged(Some("model-1"), Some("model-2"), 1),
            Some(FormStatus::Unknown),
            Text::new(UiLocale::En),
        );
        assert!(html.contains("Outcome unknown"), "{html}");
        assert!(html.contains("id=\"approval-status\""), "{html}");
    }

    #[test]
    fn the_korean_preview_says_the_same_in_korean() {
        let html = preview_html(
            staged(Some("model-1"), Some("model-2"), 1),
            None,
            Text::new(UiLocale::Ko),
        );
        for text in ["변경 미리보기", "변경 전", "변경 후", "승인 확정"] {
            assert!(html.contains(text), "{text}: {html}");
        }
        assert!(!html.contains("Confirm approval"), "{html}");
    }

    #[test]
    fn an_unchanged_confirmation_keeps_its_command_id_and_a_changed_one_gets_a_new_one() {
        let first = retained(None, staged(None, Some("model-1"), 0).request);
        assert_ne!(first.command_id, Uuid::nil());
        let again = retained(
            Some(first.clone()),
            staged(None, Some("model-1"), 0).request,
        );
        assert_eq!(again, first);
        let changed = retained(
            Some(first.clone()),
            staged(None, Some("model-2"), 0).request,
        );
        assert_ne!(changed.command_id, first.command_id);
        let newer = retained(
            Some(first.clone()),
            staged(None, Some("model-1"), 1).request,
        );
        assert_ne!(newer.command_id, first.command_id);
    }

    #[test]
    fn a_stale_version_answer_is_a_conflict_and_other_answers_are_not() {
        assert_eq!(
            failed(&crate::test_support::coded(
                ideapot_wire::MessageCodeWire::DataApprovalConflict
            )),
            Failed::Conflict
        );
        assert_eq!(
            failed(&crate::test_support::coded(
                ideapot_wire::MessageCodeWire::InvalidRequest
            )),
            Failed::Rejected(FormStatus::Rejected(crate::test_support::refusal(
                ideapot_wire::MessageCodeWire::InvalidRequest
            )))
        );
        assert_eq!(
            failed(&crate::test_support::coded(
                ideapot_wire::MessageCodeWire::Unavailable
            )),
            Failed::Unknown
        );
    }
}
