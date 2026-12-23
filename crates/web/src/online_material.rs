// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-05 online material: the allowed sources, the no-write preview and the
//! register command, which is the online branch of the registration form (the
//! form's draft, preview and retained request live in the topic frame, so
//! live refreshes, a reload, a move between screens and the form closing
//! cannot drop them), and importing an unconfirmed online material again.
use crate::command::{failure, use_controller, Command, Controller, Failure};
use crate::controls::{
    ActionControl, ActionKind, FeedbackMessage, InputControl, SelectControl, Tone,
};
use crate::conversation::{
    begin_conversation_preview, fetch_conversation_preview, finish_conversation_preview,
    register_conversation, ConversationDraft, ConversationEdit, ConversationPreviewStart,
};
use crate::form::{
    use_form, FormHandle, FormModel, FormRequest, FormSpec, FormStatus, FormStore, Issue, Issues,
    Landing,
};
use crate::git_material::{
    begin_git_preview, fetch_git_preview, finish_git_preview, register_git_document, GitDraft,
    GitEdit, GitPreviewStart,
};
use crate::i18n::{use_text, Msg, Text};
use crate::refusal::Rejection;
use crate::workbench::utc;
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::connector::*;
use ideapot_wire::MessageCodeWire;

impl Command for ImportOnlineMaterialAgainRequestWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(mut self, command_id: Uuid) -> Self {
        self.command_id = command_id;
        self
    }
}

impl Command for RefreshOnlineMaterialRequestWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(mut self, command_id: Uuid) -> Self {
        self.command_id = command_id;
        self
    }
}

impl Command for AdoptOnlineVersionRequestWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(mut self, command_id: Uuid) -> Self {
        self.command_id = command_id;
        self
    }
}

impl Command for OnlineMaterialRegisterWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(mut self, command_id: Uuid) -> Self {
        self.command_id = command_id;
        self
    }
}

#[cfg(feature = "server")]
pub(crate) fn ports<'a>() -> Result<ideapot_application::ConnectorPorts<'a>, ServerFnError> {
    let state = crate::app_state::app_state();
    let missing = crate::refusal::unavailable;
    Ok(ideapot_application::ConnectorPorts {
        commit: state.topic_commit.as_deref().ok_or_else(missing)?,
        reads: state.workbench_read.as_deref().ok_or_else(missing)?,
        access: state.topic_access.as_deref().ok_or_else(missing)?,
        fetch: state.connector.as_deref().ok_or_else(missing)?,
        ids: state.id_port.as_ref(),
        content: state.topic_content.as_deref().ok_or_else(missing)?,
        ledger: state.ledger_reader.as_ref(),
        admission: ideapot_application::connector_admission(),
        clock: state.clock_port.as_ref(),
    })
}

/// The deployment's allowed sources for a member of the topic.
#[server]
pub async fn online_sources(topic_id: String) -> Result<OnlineSourcesWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| crate::refusal::not_found())?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| crate::refusal::not_found())?;
    ideapot_application::online_sources(&ports()?, &principal, topic)
        .await
        .map_err(crate::refusal::failed)
}

/// Fetches and shows what registering would store; writes nothing.
#[server]
pub async fn preview_online_material(
    request: OnlineMaterialPreviewRequestWire,
) -> Result<OnlineMaterialPreviewWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| crate::refusal::not_found())?;
    ideapot_application::preview_online_material(&ports()?, &principal, request)
        .await
        .map_err(crate::refusal::failed)
}

#[server]
pub async fn register_online_material(
    request: OnlineMaterialRegisterWire,
) -> Result<OnlineMaterialReceiptWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| crate::refusal::not_found())?;
    ideapot_application::register_online_material(&ports()?, &principal, request)
        .await
        .map_err(crate::refusal::failed)
}

/// Imports an unconfirmed online material again; a failed fetch is a normal
/// answer that changed nothing.
#[server]
pub async fn import_online_material_again(
    request: ImportOnlineMaterialAgainRequestWire,
) -> Result<ImportOnlineMaterialAgainWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| crate::refusal::not_found())?;
    ideapot_application::import_online_material_again(&ports()?, &principal, request)
        .await
        .map_err(crate::refusal::failed)
}

/// Refreshes an online material from its source; a refresh that reaches no
/// verdict is a normal answer that changed nothing.
#[server]
pub async fn refresh_online_material(
    request: RefreshOnlineMaterialRequestWire,
) -> Result<RefreshOnlineMaterialWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| crate::refusal::not_found())?;
    ideapot_application::refresh_online_material(&ports()?, &principal, request)
        .await
        .map_err(crate::refusal::failed)
}

/// Adopts the newer version the registrant reviewed; nothing is fetched.
#[server]
pub async fn adopt_online_material_version(
    request: AdoptOnlineVersionRequestWire,
) -> Result<AdoptOnlineVersionWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| crate::refusal::not_found())?;
    ideapot_application::adopt_online_material_version(&ports()?, &principal, request)
        .await
        .map_err(crate::refusal::failed)
}

/// What differs between the version in use and the newer version found at the
/// source, from the stored texts only; nothing is fetched or recorded.
#[server]
pub async fn online_version_diff(
    request: OnlineVersionDiffRequestWire,
) -> Result<OnlineVersionDiffWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| crate::refusal::not_found())?;
    ideapot_application::compare_online_versions(&ports()?, &principal, request)
        .await
        .map_err(crate::refusal::failed)
}

/// Whether a failed request is a definitive refusal of the request itself,
/// after which the next attempt is a new command. A conflict resets on
/// reload. `not found` refuses a first send, but answering a request that was
/// already unconfirmed (`recovering`) it may be a replay after membership
/// ended, and the original request stays unresolved.
fn resets_identity(failure: &Failure, recovering: bool) -> bool {
    matches!(failure, Failure::Rejected(refusal) if !recovering || !refusal.is(MessageCodeWire::NotFound))
}

/// A preview answers the connection and address it was requested for; it is
/// shown only while the fields still hold exactly those.
fn preview_is_current(requested: (&str, &str), current: (&str, &str)) -> bool {
    requested == current
}

/// A preview and what it was made for; a different connection or address
/// discards it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Previewed {
    connection: String,
    address: String,
    result: OnlineMaterialPreviewWire,
}

impl FormRequest for OnlineMaterialRegisterWire {
    type Receipt = Uuid;

    async fn send(self) -> Result<Uuid, ServerFnError> {
        register_online_material(self)
            .await
            .map(|receipt| receipt.material_id)
    }

    fn landing(&self, recorded: &Uuid) -> Option<Landing> {
        Some(Landing::Material {
            id: *recorded,
            past: None,
        })
    }
}

// ── The online branch of the registration form ───────────────────────────

/// The fields of the online branch; the declaration order is the screen order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum OnlineField {
    Source,
    Address,
    Title,
}

impl OnlineField {
    fn slug(self) -> &'static str {
        match self {
            Self::Source => "online-source",
            Self::Address => "online-address",
            Self::Title => "online-title",
        }
    }
}

/// What has been entered, and the preview it earned: a preview belongs to the
/// source and address it was made for.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct OnlineDraft {
    pub(crate) source: String,
    pub(crate) address: String,
    pub(crate) title: String,
    pub(crate) preview: Option<Previewed>,
    /// Whether a preview is being fetched.
    pub(crate) previewing: bool,
    /// Why the preview was refused, in the server's words, shown where the
    /// preview would be.
    pub(crate) preview_problem: Option<Msg>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OnlineEdit {
    Source(String),
    Address(String),
    Title(String),
}

/// The sentence of an address the browser can judge without the connection's
/// origins.
fn address_message(problem: MessageCodeWire) -> Msg {
    match problem {
        MessageCodeWire::Required { .. } => Msg::OnlineAddressEmpty,
        MessageCodeWire::ControlCharacters { .. } => Msg::OnlineAddressControl,
        MessageCodeWire::TooLong { .. } => Msg::OnlineAddressTooLong,
        other => Msg::Refused(Rejection::of(other)),
    }
}

/// The sentence of a title the browser can judge.
pub(crate) fn title_message(problem: MessageCodeWire) -> Msg {
    match problem {
        MessageCodeWire::Required { .. } => Msg::OnlineTitleEmpty,
        MessageCodeWire::ControlCharacters { .. } => Msg::OnlineTitleControl,
        MessageCodeWire::TooLong { .. } => Msg::OnlineTitleTooLong,
        other => Msg::Refused(Rejection::of(other)),
    }
}

/// What a preview needs: a source and an address, both checked at once.
pub(crate) fn preview_problems(draft: &OnlineDraft) -> Issues<OnlineField> {
    let mut issues = Vec::new();
    if draft.source.is_empty() {
        issues.push(Issue {
            field: OnlineField::Source,
            message: Msg::OnlineChooseSource,
        });
    }
    if let Some(problem) = online_address_problem(&draft.address) {
        issues.push(Issue {
            field: OnlineField::Address,
            message: address_message(problem),
        });
    }
    Issues::new(issues)
}

/// The online registration: only a previewed document is registered, under a
/// title the browser can judge.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OnlineSpec;

impl FormSpec for OnlineSpec {
    type Draft = OnlineDraft;
    type Field = OnlineField;
    type Edit = OnlineEdit;
    type Ctx = ();
    type Request = OnlineMaterialRegisterWire;
    const FOLLOWS_READ: bool = false;

    fn initial(_: &()) -> OnlineDraft {
        OnlineDraft::default()
    }

    /// A different source or address discards the preview made for the
    /// earlier ones, and with it the refusal of a preview.
    fn apply(draft: &mut OnlineDraft, edit: OnlineEdit) -> OnlineField {
        let field = match edit {
            OnlineEdit::Source(text) => {
                draft.source = text;
                OnlineField::Source
            }
            OnlineEdit::Address(text) => {
                draft.address = text;
                OnlineField::Address
            }
            OnlineEdit::Title(text) => {
                draft.title = text;
                return OnlineField::Title;
            }
        };
        draft.preview_problem = None;
        let stale = draft.preview.as_ref().is_some_and(|shown| {
            !preview_is_current(
                (&shown.connection, &shown.address),
                (&draft.source, &draft.address),
            )
        });
        if stale {
            draft.preview = None;
        }
        field
    }

    fn validate(draft: &OnlineDraft) -> Issues<OnlineField> {
        let mut issues = Vec::new();
        if draft.preview.is_none() {
            issues.push(Issue {
                field: OnlineField::Source,
                message: Msg::OnlineChooseSource,
            });
        }
        if let Some(problem) = online_title_problem(&draft.title) {
            issues.push(Issue {
                field: OnlineField::Title,
                message: title_message(problem),
            });
        }
        Issues::new(issues)
    }

    fn revalidates(_: OnlineField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &OnlineDraft) -> OnlineMaterialRegisterWire {
        let (connection, address, expectation) = match &draft.preview {
            Some(shown) => (
                shown.connection.clone(),
                shown.address.clone(),
                match &shown.result {
                    OnlineMaterialPreviewWire::Fetched { sha256, .. } => {
                        OnlineExpectationWire::Fetched {
                            sha256: sha256.clone(),
                        }
                    }
                    OnlineMaterialPreviewWire::Unconfirmed { .. } => {
                        OnlineExpectationWire::Unconfirmed
                    }
                },
            ),
            None => (
                draft.source.clone(),
                draft.address.clone(),
                OnlineExpectationWire::Unconfirmed,
            ),
        };
        OnlineMaterialRegisterWire {
            topic_id,
            command_id: Uuid::now_v7(),
            connection,
            address,
            title: draft.title.clone(),
            expectation,
        }
    }

    fn field_id(field: OnlineField, base: &str) -> String {
        format!("{base}-{}", field.slug())
    }

    /// A refusal of the registration is the form's status line; the server's
    /// sentences name no field here.
    fn server_field(_: Rejection) -> Option<OnlineField> {
        None
    }

    /// A definitive refusal recorded nothing: the next attempt is a new command.
    fn forgets_refused() -> bool {
        true
    }
}

/// The online branch on the frame's state: the model of the online
/// registration, and what the registration form draws for the branch.
#[derive(Clone)]
pub(crate) struct OnlineForm {
    handle: FormHandle<OnlineSpec>,
    preview: Callback<(Uuid, String)>,
}

/// How a preview is fetched: the server function, or a stand-in in a test.
pub(crate) type PreviewFetch = fn(
    OnlineMaterialPreviewRequestWire,
) -> std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<OnlineMaterialPreviewWire, ServerFnError>>>,
>;

/// The preview as the server function fetches it.
pub(crate) fn fetch_preview(
    request: OnlineMaterialPreviewRequestWire,
) -> std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<OnlineMaterialPreviewWire, ServerFnError>>>,
> {
    Box::pin(preview_online_material(request))
}

/// What asking for a preview does to the draft.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PreviewStart {
    /// One is already being fetched.
    Busy,
    /// The source or address is not fit to preview; the first field with a problem.
    Invalid(OnlineField),
    /// Fetch this connection and address; the answer belongs to `generation`.
    Go {
        connection: String,
        address: String,
        generation: u64,
    },
}

/// Starts a preview: every problem of the source and address at once, or the
/// draft marked as fetching.
pub(crate) fn begin_preview(model: &mut FormModel<OnlineSpec>) -> PreviewStart {
    if model.draft.previewing {
        return PreviewStart::Busy;
    }
    let found = preview_problems(&model.draft);
    if let Some(first) = found.first() {
        let field = first.field;
        model.status = Some(FormStatus::Invalid(found.len()));
        model.issues = found;
        return PreviewStart::Invalid(field);
    }
    model.issues = Issues::none();
    model.status = None;
    model.draft.previewing = true;
    model.draft.preview_problem = None;
    PreviewStart::Go {
        connection: model.draft.source.clone(),
        address: model.draft.address.clone(),
        generation: model.generation,
    }
}

/// Settles a preview. An answer of a request sent before a reset (the topic
/// was refused) settles nothing; any other ends the fetching, and one for
/// fields the member has since changed is dropped.
pub(crate) fn finish_preview(
    model: &mut FormModel<OnlineSpec>,
    generation: u64,
    connection: String,
    address: String,
    answer: Result<OnlineMaterialPreviewWire, ServerFnError>,
) -> bool {
    if model.generation != generation {
        return false;
    }
    model.draft.previewing = false;
    match answer {
        Ok(result) => {
            let current = (model.draft.source.clone(), model.draft.address.clone());
            if preview_is_current((&connection, &address), (&current.0, &current.1)) {
                model.draft.preview = Some(Previewed {
                    connection,
                    address,
                    result,
                });
            }
        }
        Err(error) => {
            model.draft.preview = None;
            model.draft.preview_problem = Some(match failure(&error) {
                Failure::Rejected(refusal) => Msg::Refused(refusal),
                Failure::Conflict => Msg::Refused(Rejection::of(MessageCodeWire::ContextChanged)),
                Failure::Unknown => Msg::OnlinePreviewUnknown,
            });
        }
    }
    true
}

/// The preview task of the online branch, owned by the topic frame (the
/// calling scope's lifetime is not the draft's): leaving the evidence screen
/// while a preview is fetched does not leave the draft fetching for good.
pub(crate) fn use_preview(
    store: FormStore<OnlineSpec>,
    fetch: PreviewFetch,
) -> Callback<(Uuid, String)> {
    use_callback(move |(topic_id, base): (Uuid, String)| {
        let mut model = store.slot(Uuid::nil()).model;
        let start = begin_preview(&mut model.write());
        match start {
            PreviewStart::Busy => {}
            PreviewStart::Invalid(field) => {
                crate::section_scroll::focus_field_when_drawn(&OnlineSpec::field_id(field, &base));
            }
            PreviewStart::Go {
                connection,
                address,
                generation,
            } => {
                spawn(async move {
                    let request = OnlineMaterialPreviewRequestWire {
                        topic_id,
                        connection: connection.clone(),
                        address: address.clone(),
                    };
                    let answer = fetch(request).await;
                    finish_preview(&mut model.write(), generation, connection, address, answer);
                });
            }
        }
    })
}

/// The online branch of the registration of `topic_id`, on the frame's store;
/// `preview` is the frame's preview task.
pub(crate) fn use_online_form(
    store: FormStore<OnlineSpec>,
    preview: Callback<(Uuid, String)>,
    topic_id: Uuid,
    base: String,
    reload_generation: u64,
) -> OnlineForm {
    let handle = use_form(store, Uuid::nil(), topic_id, base, reload_generation);
    OnlineForm { handle, preview }
}

impl OnlineForm {
    /// The status line of the branch: what the last preview or registration said.
    pub(crate) fn status(&self) -> Option<FormStatus> {
        self.handle.slot.model.read().status.clone()
    }

    /// Whether the branch is working: fetching a preview or registering.
    pub(crate) fn busy(&self) -> bool {
        let model = self.handle.slot.model.read();
        model.busy() || model.draft.previewing
    }

    /// Previews what the source and address name (Enter in the branch's
    /// fields does the same).
    pub(crate) fn preview(&self) {
        self.preview
            .call((self.handle.topic_id(), self.handle.base()));
    }

    /// What the registration form draws for the branch.
    pub(crate) fn view(&self) -> Element {
        let (draft, issues, _, busy) = self.handle.shown(&());
        let busy = busy || draft.previewing;
        let (editing, registering) = (self.handle.clone(), self.handle.clone());
        let previewing = self.clone();
        rsx! {
            OnlineFormBody {
                base: self.handle.base(),
                topic_id: self.handle.topic_id(),
                draft,
                issues,
                busy,
                onedit: move |edit| editing.edit(&(), edit),
                onpreview: move |_| previewing.preview(),
                onregister: move |_| registering.submit(&()),
            }
        }
    }
}

/// The online branch with the sources the topic allows: they are read once
/// the branch is drawn and again with every live `Topic` change (a scope
/// granted or revoked), so no other input asks for them.
#[component]
fn OnlineFormBody(
    base: String,
    topic_id: Uuid,
    draft: OnlineDraft,
    issues: Issues<OnlineField>,
    busy: bool,
    onedit: EventHandler<OnlineEdit>,
    onpreview: EventHandler<()>,
    onregister: EventHandler<()>,
) -> Element {
    let t = use_text();
    let topic = topic_id.to_string();
    let live = crate::live_updates::use_minimum(
        Some(topic.clone()),
        crate::topic_frame::CONNECTOR_SCOPE_KINDS,
    );
    // One request of the list on the wire at a time: a burst of live
    // changes and resets makes one trailing read, not a restart per change.
    let flight = crate::live_updates::use_read_flight();
    let sources = use_resource(use_reactive!(|topic| {
        let _live = live();
        let flight = flight.clone();
        async move {
            flight
                .read(0, move || {
                    let topic = topic.clone();
                    async move {
                        online_sources(topic).await.map(|value| {
                            ideapot_wire::ReflectedReadWire::Ready {
                                value,
                                cursor: String::new(),
                            }
                        })
                    }
                })
                .await
                .map(|(value, _)| value)
        }
    }));
    let listed = match &*sources.read_unchecked() {
        None => {
            return rsx! {
                FeedbackMessage {
                    id: "{base}-online-loading",
                    tone: Tone::Info,
                    text: t.get(Msg::OnlineSourcesLoading).into_owned(),
                }
            }
        }
        Some(Err(_)) => {
            return rsx! {
                FeedbackMessage {
                    id: "{base}-online-failed",
                    tone: Tone::Error,
                    text: t.get(Msg::OnlineSourcesFailed).into_owned(),
                }
            }
        }
        Some(Ok(listed)) => listed.sources.clone(),
    };
    rsx! {
        OnlineFormView {
            base,
            draft,
            issues,
            busy,
            sources: listed,
            onedit,
            onpreview,
            onregister,
        }
    }
}

/// Whether the refreshed source list still permits what a preview was made
/// for: its connection is listed and its address starts with one of that
/// connection's allowed prefixes. A preview the list no longer permits is
/// not shown, nor is its register action; the registration's own retained
/// request (an unconfirmed receipt) lives in the form model and is untouched.
fn preview_permitted(sources: &[OnlineSourceWire], shown: &Previewed) -> bool {
    let address = match &shown.result {
        OnlineMaterialPreviewWire::Fetched { address, .. }
        | OnlineMaterialPreviewWire::Unconfirmed { address, .. } => address,
    };
    sources
        .iter()
        .filter(|source| source.connection == shown.connection)
        .flat_map(|source| source.allowed_prefixes.iter())
        .any(|prefix| address.starts_with(prefix.as_str()))
}

/// The online branch as drawn: the source, the address, the title, the
/// preview of what would be stored and, beside it, the way to register it.
#[component]
pub(crate) fn OnlineFormView(
    base: String,
    draft: OnlineDraft,
    issues: Issues<OnlineField>,
    busy: bool,
    sources: Vec<OnlineSourceWire>,
    #[props(default)] onedit: EventHandler<OnlineEdit>,
    #[props(default)] onpreview: EventHandler<()>,
    #[props(default)] onregister: EventHandler<()>,
) -> Element {
    let t = use_text();
    let error = |field: OnlineField| {
        issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    let id = |field: OnlineField| OnlineSpec::field_id(field, &base);
    if sources.is_empty() {
        return rsx! {
            p { class: "type-meta", "{t.get(Msg::OnlineNotice)}" }
            p { class: "type-meta", "{t.get(Msg::OnlineNoSources)}" }
        };
    }
    let options: Vec<(String, String)> = sources
        .iter()
        .map(|source| {
            (
                source.connection.clone(),
                format!("{} — {}", source.label, source.boundary),
            )
        })
        .collect();
    let allowed = sources
        .iter()
        .find(|source| source.connection == draft.source)
        .map(|source| source.allowed_prefixes.join(", "));
    rsx! {
        p { class: "type-meta", "{t.get(Msg::OnlineNotice)}" }
        SelectControl {
            id: id(OnlineField::Source),
            label: t.get(Msg::OnlineSourceLabel).into_owned(),
            options,
            value: draft.source.clone(),
            placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
            error: error(OnlineField::Source),
            onchange: move |event: FormEvent| onedit.call(OnlineEdit::Source(event.value())),
        }
        if let Some(allowed) = allowed {
            p { class: "type-meta", {t.get(Msg::OnlineAllowedPrefix { prefixes: allowed }).into_owned()} }
        }
        InputControl {
            id: id(OnlineField::Address),
            label: t.get(Msg::OnlineAddressLabel).into_owned(),
            value: Some(draft.address.clone()),
            error: error(OnlineField::Address),
            oninput: move |event: FormEvent| onedit.call(OnlineEdit::Address(event.value())),
        }
        InputControl {
            id: id(OnlineField::Title),
            label: t.get(Msg::MaterialTitleLabel).into_owned(),
            value: Some(draft.title.clone()),
            error: error(OnlineField::Title),
            oninput: move |event: FormEvent| onedit.call(OnlineEdit::Title(event.value())),
        }
        div { class: "action-row",
            ActionControl {
                id: "{base}-online-preview",
                label: t.get(Msg::PreviewOnlineAction).into_owned(),
                kind: ActionKind::Secondary,
                busy,
                busy_label: t.get(Msg::FetchingAction).into_owned(),
                onclick: move |_| onpreview.call(()),
            }
        }
        if let Some(problem) = draft.preview_problem.clone() {
            FeedbackMessage {
                id: "{base}-online-preview-problem",
                tone: Tone::Error,
                text: t.get(problem).into_owned(),
            }
        }
        if let Some(shown) = draft.preview.clone().filter(|shown| preview_permitted(&sources, shown)) {
            section { "data-component": "online-preview", class: "source-record__group",
                h4 { class: "type-label", "{t.get(Msg::PreviewHeading)}" }
                match shown.result.clone() {
                    OnlineMaterialPreviewWire::Fetched { address, final_address, source, boundary, collected_at_micros, version_kind, version, sha256, format, size_bytes, chars, body } => rsx! {
                        p { class: "source-record__row", {t.get(Msg::OnlineSourceLine { source }).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::OnlineBoundaryLine { boundary }).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::OnlineAddressLine { address }).into_owned()} }
                        if let Some(final_address) = final_address {
                            p { class: "source-record__row", {t.get(Msg::OnlineFetchedFromLine { address: final_address }).into_owned()} }
                        }
                        p { class: "source-record__row", {t.get(Msg::OnlineCollectedLine { at: utc(collected_at_micros, &t) }).into_owned()} }
                        if let Some(etag) = version {
                            p { class: "source-record__row", {t.get(Msg::OnlineVersionEtagLine { kind: version_kind.clone(), etag }).into_owned()} }
                        } else {
                            p { class: "source-record__row", {t.get(Msg::OnlineVersionKindOnlyLine { kind: version_kind.clone() }).into_owned()} }
                        }
                        p { class: "source-record__row", title: "{sha256}", {t.get(Msg::OnlineShaLine { sha: sha256.clone() }).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::OnlineFormatLine { format, bytes: size_bytes, chars }).into_owned()} }
                        p { class: "type-meta", "{t.get(Msg::OnlineStoredNote)}" }
                        pre { class: "source-record__body", "{body}" }
                        div { class: "action-row",
                            ActionControl {
                                id: "{base}-online-register",
                                label: t.get(Msg::RegisterOnlineAction).into_owned(),
                                kind: ActionKind::Primary,
                                busy,
                                busy_label: t.get(Msg::FormSubmitting).into_owned(),
                                onclick: move |_| onregister.call(()),
                            }
                        }
                    },
                    OnlineMaterialPreviewWire::Unconfirmed { address, source, boundary, collected_at_micros, reason } => rsx! {
                        p { class: "source-record__row", {t.get(Msg::OnlineSourceLine { source }).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::OnlineBoundaryLine { boundary }).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::OnlineAddressLine { address }).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::OnlineCollectedLine { at: utc(collected_at_micros, &t) }).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::OnlineCouldNotFetch { reason }).into_owned()} }
                        p { class: "type-meta", "{t.get(Msg::OnlineUnconfirmedNote)}" }
                        div { class: "action-row",
                            ActionControl {
                                id: "{base}-online-register",
                                label: t.get(Msg::RegisterUnconfirmedAction).into_owned(),
                                kind: ActionKind::Secondary,
                                busy,
                                busy_label: t.get(Msg::FormSubmitting).into_owned(),
                                onclick: move |_| onregister.call(()),
                            }
                        }
                    },
                }
            }
        }
    }
}

// ── Importing, refreshing and adopting online material ───────────────────

/// The page-owned state of the online commands (import again, refresh,
/// adopt): one retained request each for the page, so live refreshes, a
/// reload and the record coming and going cannot drop them.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct OnlineMaterial {
    pub(crate) topic_id: Uuid,
    /// The import-again controller: one retained request for the page.
    pub(crate) import: Controller<ImportOnlineMaterialAgainRequestWire>,
    pub(crate) send_import: Callback<ImportOnlineMaterialAgainRequestWire>,
    pub(crate) refresh: Controller<RefreshOnlineMaterialRequestWire>,
    pub(crate) send_refresh: Callback<RefreshOnlineMaterialRequestWire>,
    /// The material the refresh result line was told for.
    pub(crate) verdict_of: Signal<Option<Uuid>>,
    /// The newer version's digest whose text the registrant had on the
    /// screen, per material: a later read of the record (or the record
    /// coming and going) does not take it back, a different digest does not
    /// match it.
    pub(crate) reviewed: Signal<std::collections::HashMap<Uuid, String>>,
    pub(crate) adopt: Controller<AdoptOnlineVersionRequestWire>,
    pub(crate) send_adopt: Callback<AdoptOnlineVersionRequestWire>,
    /// Whether the section that draws the results is here (mounted): a
    /// success confirmed while it is away is told no sentence, and leaving it
    /// ends the sentence.
    pub(crate) shown: Signal<bool>,
    /// The Git branch of the registration: what was entered and the preview
    /// it earned. The page's, so the form closing or a redraw keeps them.
    pub(crate) git_draft: Signal<GitDraft>,
    /// The Git registration's controller: one retained request for the page.
    pub(crate) git_register: Controller<GitDocumentRegisterWire>,
    pub(crate) send_git_register: Callback<GitDocumentRegisterWire>,
    /// Fetches the preview of the Git draft for `(topic, form base)`.
    pub(crate) send_git_preview: Callback<(Uuid, String)>,
    /// How many Git registrations were confirmed; the form closes on each.
    pub(crate) git_registered: Signal<u64>,
    /// The conversation branch of the registration: what was entered and the
    /// preview it earned, kept by the page like the Git branch's.
    pub(crate) conversation_draft: Signal<ConversationDraft>,
    /// The conversation registration's controller: one retained request for
    /// the page.
    pub(crate) conversation_register: Controller<ConversationRegisterWire>,
    pub(crate) send_conversation_register: Callback<ConversationRegisterWire>,
    /// Fetches the preview of the conversation draft for `(topic, form base)`.
    pub(crate) send_conversation_preview: Callback<(Uuid, String)>,
    /// How many conversation registrations were confirmed; the form closes on each.
    pub(crate) conversation_registered: Signal<u64>,
    /// The comparison panel each material keeps open. Asked for by the
    /// button only; it holds no command and never touches the adoption.
    pub(crate) diffs: Signal<std::collections::HashMap<Uuid, crate::version_diff::DiffRead>>,
    pub(crate) send_diff: Callback<Uuid>,
}

/// What the simple view would hide of a retained request: one on its way or
/// without a confirmed result is one unconfirmed step.
fn held_by<T>(retry: &crate::command::Retry<T>) -> u32 {
    u32::from(retry.pending || retry.unknown)
}

/// What a connector branch holds, counted once: a request in flight or
/// without a known result is the unconfirmed step and the draft it was made
/// from is not also unsent input.
fn branch_held<T>(holds_input: bool, retry: &crate::command::Retry<T>) -> crate::work_mode::Held {
    if held_by(retry) > 0 {
        crate::work_mode::Held {
            unsent: 0,
            unconfirmed: 1,
        }
    } else {
        crate::work_mode::Held {
            unsent: u32::from(holds_input),
            unconfirmed: 0,
        }
    }
}

fn git_held(
    draft: &GitDraft,
    retry: &crate::command::Retry<GitDocumentRegisterWire>,
) -> crate::work_mode::Held {
    branch_held(draft.holds_input(), retry)
}

/// Whether `command_id` is still the request the page retains.
fn retains<T: Command>(retry: &crate::command::Retry<T>, command_id: Uuid) -> bool {
    retry
        .request
        .as_ref()
        .is_some_and(|retained| retained.command_id() == command_id)
}

/// What a confirmed Git registration does: the draft it was made from is
/// gone, the records read again whatever the screen, and the sentence is
/// told only while the section that draws it is here.
pub(crate) fn told_git_registered(
    register: Controller<GitDocumentRegisterWire>,
    draft: Signal<GitDraft>,
    registered: Signal<u64>,
    shown: Signal<bool>,
    revision: Signal<u64>,
    t: Text,
) {
    let (mut draft, mut registered, mut revision) = (draft, registered, revision);
    draft.write().registered();
    registered += 1;
    revision += 1;
    if *shown.peek() {
        register.report(true, t.get(Msg::OutcomeGitRegistered).into_owned());
    }
}

/// What a confirmed conversation registration does: the draft it was made
/// from is gone, the records read again whatever the screen, and the sentence
/// is told only while the section that draws it is here.
pub(crate) fn told_conversation_registered(
    register: Controller<ConversationRegisterWire>,
    draft: Signal<ConversationDraft>,
    registered: Signal<u64>,
    shown: Signal<bool>,
    revision: Signal<u64>,
    t: Text,
) {
    let (mut draft, mut registered, mut revision) = (draft, registered, revision);
    draft.write().registered();
    registered += 1;
    revision += 1;
    if *shown.peek() {
        register.report(true, t.get(Msg::OutcomeConversationRegistered).into_owned());
    }
}

/// What a confirmed answer of the import says. An import lands either way
/// (the records read again); the sentence of a success is told only while the
/// section that draws it is here (`shown`). A failed fetch is a result line
/// whatever the screen.
pub(crate) fn told_import(
    import: Controller<ImportOnlineMaterialAgainRequestWire>,
    shown: Signal<bool>,
    revision: Signal<u64>,
    t: Text,
    answer: ImportOnlineMaterialAgainWire,
) {
    let mut revision = revision;
    match (answer.outcome, answer.version, answer.reason) {
        (ImportOnlineOutcomeWire::Imported, Some(version), _) => {
            if *shown.peek() {
                import.report(true, t.get(Msg::OnlineImported { version }).into_owned());
            }
            revision += 1;
        }
        (_, _, Some(reason)) => {
            import.report(
                false,
                t.get(Msg::OnlineStillUnconfirmed { reason }).into_owned(),
            );
        }
        _ => import.report(false, t.get(Msg::OnlinePreviewUnknown).into_owned()),
    }
}

/// What a confirmed answer of the refresh says. A refresh that wrote
/// something (a cursor) reads the records again; the sentence of a verdict is
/// told only while the section that draws it is here, and a refresh that
/// reached no verdict is a result line whatever the screen.
pub(crate) fn told_refresh(
    refresh: Controller<RefreshOnlineMaterialRequestWire>,
    shown: Signal<bool>,
    revision: Signal<u64>,
    t: Text,
    answer: RefreshOnlineMaterialWire,
) {
    let mut revision = revision;
    if answer.cursor.is_some() {
        revision += 1;
    }
    let version = answer.version;
    let said = match answer.outcome {
        RefreshOnlineOutcomeWire::UpToDate => Msg::RefreshUpToDate,
        RefreshOnlineOutcomeWire::NewerVersion => Msg::RefreshNewerFound { version },
        RefreshOnlineOutcomeWire::StillNewer => Msg::RefreshStillNewer,
        RefreshOnlineOutcomeWire::AccessLost => Msg::RefreshAccessLost,
        RefreshOnlineOutcomeWire::StillUnavailable => Msg::RefreshStillUnavailable,
        RefreshOnlineOutcomeWire::AccessRestored => Msg::RefreshAccessRestored,
        RefreshOnlineOutcomeWire::ReviewedUnavailable => Msg::RefreshReviewedUnavailable,
        RefreshOnlineOutcomeWire::ReviewedAvailable => Msg::RefreshReviewedAvailable,
        RefreshOnlineOutcomeWire::StillReviewedUnavailable => Msg::RefreshStillReviewedUnavailable,
        RefreshOnlineOutcomeWire::BoundaryChanged => Msg::RefreshBoundaryChanged,
        RefreshOnlineOutcomeWire::Unchanged => {
            let text = match answer.reason {
                Some(reason) => t.get(Msg::RefreshCouldNot { reason }),
                None => t.get(Msg::OnlinePreviewUnknown),
            };
            refresh.report(false, text.into_owned());
            return;
        }
    };
    if !*shown.peek() {
        return;
    }
    let mut text = t.get(said).into_owned();
    // A status that also found a newer version says both.
    if matches!(
        answer.outcome,
        RefreshOnlineOutcomeWire::AccessRestored
            | RefreshOnlineOutcomeWire::ReviewedUnavailable
            | RefreshOnlineOutcomeWire::ReviewedAvailable
    ) && answer.newer
    {
        text.push(' ');
        text.push_str(&t.get(Msg::RefreshNewerFound { version }));
    }
    refresh.report(true, text);
}

/// What a confirmed adoption says: the material is a new version, so the
/// records read again whatever the screen.
pub(crate) fn told_adopt(
    adopt: Controller<AdoptOnlineVersionRequestWire>,
    shown: Signal<bool>,
    revision: Signal<u64>,
    t: Text,
    answer: AdoptOnlineVersionWire,
) {
    let mut revision = revision;
    if *shown.peek() {
        adopt.report(
            true,
            t.get(Msg::OnlineAdopted {
                version: answer.version,
            })
            .into_owned(),
        );
    }
    revision += 1;
}

/// An adopted version supersedes the refresh result told for that material
/// ("a newer version was found"); the line of another material's refresh and
/// a refresh still waiting for its confirmation are not its to clear.
pub(crate) fn supersede_refresh_verdict(
    refresh: Controller<RefreshOnlineMaterialRequestWire>,
    verdict_of: Signal<Option<Uuid>>,
    adopted: Uuid,
) {
    if *verdict_of.peek() == Some(adopted) {
        let mut said = refresh.outcome;
        said.set(None);
        let mut told = verdict_of;
        told.set(None);
    }
}

/// Settles a sent online command: the confirmed answer, or `None` after a
/// definitive failure was reported or an unknown outcome was kept for
/// confirmation. Only a refusal of the request itself frees its identity.
pub(crate) fn settle_online<T: Command + 'static, R>(
    command: Controller<T>,
    sent: Result<R, ServerFnError>,
) -> Option<R> {
    let recovering = command.retry.peek().unknown;
    let refused = sent.as_ref().err().map(failure);
    let resets = refused
        .as_ref()
        .is_some_and(|refusal| resets_identity(refusal, recovering));
    let answer = command.settle(sent);
    if answer.is_none() {
        let mut retained = command.retry;
        if resets {
            let settled = retained.peek().clone();
            if !settled.unknown && !settled.conflicted {
                retained.write().request = None;
            }
        } else if !retained.peek().conflicted {
            retained.write().failed(&Failure::Unknown);
            // One state per request: an unresolved refusal is the unknown
            // outcome and its recovery, not also a refusal line.
            if matches!(refused, Some(Failure::Rejected(_))) {
                let mut said = command.outcome;
                said.set(None);
            }
        }
    }
    answer
}

/// Owns the controllers and the send paths in the calling (page-level)
/// component and offers them to the records below it.
pub(crate) fn use_online_material(
    topic_id: Uuid,
    reload_generation: u64,
    revision: Signal<u64>,
) -> OnlineMaterial {
    let t = use_text();
    let import = use_controller::<ImportOnlineMaterialAgainRequestWire>(reload_generation);
    let refresh = use_controller::<RefreshOnlineMaterialRequestWire>(reload_generation);
    let adopt = use_controller::<AdoptOnlineVersionRequestWire>(reload_generation);
    let shown = use_signal(|| false);
    let verdict_of = use_signal(|| None::<Uuid>);
    let reviewed = use_signal(std::collections::HashMap::new);
    // The answer of each is final either way: a failed fetch changed nothing
    // and is a result line, not a retained request.
    let send_import = use_callback(move |request: ImportOnlineMaterialAgainRequestWire| {
        import.sending();
        spawn(async move {
            let sent = import_online_material_again(request).await;
            if let Some(answer) = settle_online(import, sent) {
                told_import(import, shown, revision, t, answer);
            }
        });
    });
    let send_refresh = use_callback(move |request: RefreshOnlineMaterialRequestWire| {
        refresh.sending();
        spawn(async move {
            let material_id = request.material_id;
            let sent = refresh_online_material(request).await;
            if let Some(answer) = settle_online(refresh, sent) {
                told_refresh(refresh, shown, revision, t, answer);
                let mut told = verdict_of;
                told.set(Some(material_id));
            }
        });
    });
    let send_adopt = use_callback(move |request: AdoptOnlineVersionRequestWire| {
        adopt.sending();
        spawn(async move {
            let material_id = request.material_id;
            let sent = adopt_online_material_version(request).await;
            if let Some(answer) = settle_online(adopt, sent) {
                told_adopt(adopt, shown, revision, t, answer);
                supersede_refresh_verdict(refresh, verdict_of, material_id);
            }
        });
    });
    let diffs = use_signal(std::collections::HashMap::new);
    // Request ids outlive the panels: closing removes the entry, and a
    // reopened panel must not accept an answer of its earlier opening.
    let diff_attempts = use_signal(|| 0_u64);
    let send_diff = use_callback(move |material_id: Uuid| {
        let mut diffs = diffs;
        let mut attempts = diff_attempts;
        let attempt = crate::version_diff::next_attempt(&mut attempts.write());
        crate::version_diff::begin_diff(&mut diffs.write(), material_id, attempt);
        // The focus follows the panel as it opens: an answer that lands
        // later must not take it from wherever the registrant went since.
        crate::version_diff::focus_panel(&material_id);
        spawn(async move {
            let sent = online_version_diff(OnlineVersionDiffRequestWire {
                topic_id,
                material_id,
            })
            .await;
            crate::version_diff::finish_diff(&mut diffs.write(), material_id, attempt, sent.ok());
        });
    });
    let git_draft = use_signal(GitDraft::default);
    let git_register = use_controller::<GitDocumentRegisterWire>(reload_generation);
    let git_registered = use_signal(|| 0_u64);
    // A registration is a command whose answer can be lost: its request is
    // the page's, and a late answer lands whether or not the form is open.
    let send_git_register = use_callback(move |request: GitDocumentRegisterWire| {
        git_register.sending();
        let command_id = request.command_id();
        spawn(async move {
            let sent = register_git_document(request).await;
            // A coded refusal of the topic emptied the retained request while
            // this one was in flight: its answer, lost or not, settles nothing.
            if !retains(&git_register.retry.peek(), command_id) {
                return;
            }
            if settle_online(git_register, sent).is_some() {
                told_git_registered(git_register, git_draft, git_registered, shown, revision, t);
            }
        });
    });
    let send_git_preview = use_callback(move |(topic_id, base): (Uuid, String)| {
        let mut draft = git_draft;
        let start = begin_git_preview(&mut draft.write());
        match start {
            GitPreviewStart::Busy => {}
            GitPreviewStart::Invalid(field) => {
                crate::section_scroll::focus_field_when_drawn(&field.id(&base));
            }
            GitPreviewStart::Go { target, attempt } => {
                spawn(async move {
                    let answer = fetch_git_preview(topic_id, &target).await;
                    finish_git_preview(&mut draft.write(), attempt, target, answer);
                });
            }
        }
    });
    let conversation_draft = use_signal(ConversationDraft::default);
    let conversation_register = use_controller::<ConversationRegisterWire>(reload_generation);
    let conversation_registered = use_signal(|| 0_u64);
    let send_conversation_register = use_callback(move |request: ConversationRegisterWire| {
        conversation_register.sending();
        let command_id = request.command_id();
        spawn(async move {
            let sent = register_conversation(request).await;
            if !retains(&conversation_register.retry.peek(), command_id) {
                return;
            }
            if settle_online(conversation_register, sent).is_some() {
                told_conversation_registered(
                    conversation_register,
                    conversation_draft,
                    conversation_registered,
                    shown,
                    revision,
                    t,
                );
            }
        });
    });
    let send_conversation_preview = use_callback(move |(topic_id, base): (Uuid, String)| {
        let mut draft = conversation_draft;
        let start = begin_conversation_preview(&mut draft.write());
        match start {
            ConversationPreviewStart::Busy => {}
            ConversationPreviewStart::Invalid(field) => {
                crate::section_scroll::focus_field_when_drawn(&field.id(&base));
            }
            ConversationPreviewStart::Go { target, attempt } => {
                spawn(async move {
                    let answer = fetch_conversation_preview(topic_id, &target).await;
                    finish_conversation_preview(&mut draft.write(), attempt, target, answer);
                });
            }
        }
    });
    // A command the page keeps — on its way or without a confirmed result —
    // is a step the simple view would hide.
    crate::work_mode::use_held_input(move || {
        crate::work_mode::Held {
            unsent: 0,
            unconfirmed: held_by(&import.retry.read())
                + held_by(&refresh.retry.read())
                + held_by(&adopt.retry.read()),
        } + git_held(&git_draft.read(), &git_register.retry.read())
            + branch_held(
                conversation_draft.read().holds_input(),
                &conversation_register.retry.read(),
            )
    });
    let state = OnlineMaterial {
        topic_id,
        import,
        send_import,
        refresh,
        send_refresh,
        verdict_of,
        reviewed,
        adopt,
        send_adopt,
        shown,
        git_draft,
        git_register,
        send_git_register,
        send_git_preview,
        git_registered,
        conversation_draft,
        conversation_register,
        send_conversation_register,
        send_conversation_preview,
        conversation_registered,
        diffs,
        send_diff,
    };
    use_context_provider(|| state);
    state
}

/// Whether a command is in flight or its outcome is unknown, so no other
/// starts.
fn in_progress<T: 'static>(retry: Signal<crate::command::Retry<T>>) -> bool {
    let retry = retry.read();
    retry.pending || retry.unknown
}

impl OnlineMaterial {
    /// Whether an import is in flight or its outcome is unknown, so no
    /// other import starts.
    pub(crate) fn importing(self) -> bool {
        in_progress(self.import.retry)
    }

    /// Whether an import request is in flight right now (an unknown
    /// outcome keeps the button disabled but is not a fetch in progress).
    pub(crate) fn fetching(self) -> bool {
        self.import.retry.read().pending
    }

    /// Starts importing `material_id` again, as seen at `version`; unchanged
    /// input reuses the retained command.
    pub(crate) fn import_again(self, material_id: Uuid, version: u64) {
        let mut retained = self.import.retry;
        let candidate = ImportOnlineMaterialAgainRequestWire {
            topic_id: self.topic_id,
            command_id: Uuid::nil(),
            material_id,
            expected_version: version,
        };
        let request = retained.write().submit(0, |_| candidate);
        if let Some(request) = request {
            self.send_import.call(request);
        }
    }

    /// Whether a refresh is in flight or its outcome is unknown.
    pub(crate) fn refreshing(self) -> bool {
        in_progress(self.refresh.retry)
    }

    /// Whether a refresh request is in flight right now.
    pub(crate) fn checking(self) -> bool {
        self.refresh.retry.read().pending
    }

    /// Whether the refresh in flight or unconfirmed is `material_id`'s.
    pub(crate) fn refreshing_of(self, material_id: Uuid) -> bool {
        let retry = self.refresh.retry.read();
        (retry.pending || retry.unknown)
            && retry
                .request
                .as_ref()
                .is_some_and(|request| request.material_id == material_id)
    }

    /// Starts refreshing `material_id` from its source, as seen at
    /// `version`; unchanged input reuses the retained command.
    pub(crate) fn refresh_from_source(self, material_id: Uuid, version: u64) {
        let mut retained = self.refresh.retry;
        let candidate = RefreshOnlineMaterialRequestWire {
            topic_id: self.topic_id,
            command_id: Uuid::nil(),
            material_id,
            expected_version: version,
        };
        let request = retained.write().submit(0, |_| candidate);
        if let Some(request) = request {
            self.send_refresh.call(request);
        }
    }

    /// Whether an adoption is in flight or its outcome is unknown.
    pub(crate) fn adopting(self) -> bool {
        in_progress(self.adopt.retry)
    }

    /// Whether the adoption in flight or unconfirmed is `material_id`'s.
    pub(crate) fn adopting_of(self, material_id: Uuid) -> bool {
        let retry = self.adopt.retry.read();
        (retry.pending || retry.unknown)
            && retry
                .request
                .as_ref()
                .is_some_and(|request| request.material_id == material_id)
    }

    /// Whether an adoption request is in flight right now.
    pub(crate) fn adoption_in_flight(self) -> bool {
        self.adopt.retry.read().pending
    }

    /// Starts adopting the newer version of `material_id` whose text has
    /// `sha256`, as seen at `version`. Both are the click's own values: the
    /// retained request keeps them, so a live update or a reload cannot make
    /// an unconfirmed adoption adopt something else.
    pub(crate) fn adopt_newer(self, material_id: Uuid, version: u64, sha256: String) {
        let mut retained = self.adopt.retry;
        let candidate = AdoptOnlineVersionRequestWire {
            topic_id: self.topic_id,
            command_id: Uuid::nil(),
            material_id,
            expected_version: version,
            sha256,
        };
        let request = retained.write().submit(0, |_| candidate);
        if let Some(request) = request {
            self.send_adopt.call(request);
        }
    }

    /// Whether the comparison of `material_id` is being read.
    pub(crate) fn comparing(self, material_id: Uuid) -> bool {
        self.diffs
            .read()
            .get(&material_id)
            .is_some_and(|read| read.panel == crate::version_diff::DiffPanel::Loading)
    }

    /// Opens the comparison of `material_id`, or reads it again.
    pub(crate) fn compare_versions(self, material_id: Uuid) {
        self.send_diff.call(material_id);
    }

    /// Closes the comparison of `material_id`; an answer still on its way is
    /// dropped. The focus goes back to the button that opened it, or to the
    /// record when that is gone.
    pub(crate) fn close_diff(self, material_id: Uuid) {
        let mut diffs = self.diffs;
        diffs.write().remove(&material_id);
        let button = crate::version_diff::compare_id(&material_id);
        let record = crate::form::record_anchor("material", &material_id);
        crate::section_scroll::focus_first_present_when_settled(&[
            button.as_str(),
            record.as_str(),
        ]);
    }

    /// Whether a Git registration is in flight or its outcome is unknown, so
    /// no other starts.
    pub(crate) fn git_registering(self) -> bool {
        in_progress(self.git_register.retry)
    }

    /// Whether the Git branch is working: fetching a preview or registering.
    pub(crate) fn git_busy(self) -> bool {
        self.git_draft.read().previewing || self.git_registering()
    }

    /// The status line of the Git branch: how many problems the last
    /// attempt found, until they are corrected.
    pub(crate) fn git_status(self) -> Option<FormStatus> {
        let draft = self.git_draft.read();
        (!draft.issues.is_empty()).then(|| FormStatus::Invalid(draft.issues.len()))
    }

    pub(crate) fn edit_git(self, edit: GitEdit) {
        let mut draft = self.git_draft;
        draft.write().apply(edit);
    }

    /// Previews the Git draft (Enter in the branch's fields does the same).
    pub(crate) fn preview_git(self, base: String) {
        self.send_git_preview.call((self.topic_id, base));
    }

    /// Registers the previewed Git document; unchanged input reuses the
    /// retained command, so the same preview and title are the same request.
    pub(crate) fn register_git(self, base: String) {
        let mut draft = self.git_draft;
        let candidate = draft.peek().register_candidate(self.topic_id);
        match candidate {
            Err(issues) => {
                let first = issues.first().map(|issue| issue.field);
                draft.write().issues = issues;
                if let Some(field) = first {
                    crate::section_scroll::focus_field_when_drawn(&field.id(&base));
                }
            }
            Ok(candidate) => {
                let mut retained = self.git_register.retry;
                let request = retained.write().submit(0, |_| candidate);
                if let Some(request) = request {
                    self.send_git_register.call(request);
                }
            }
        }
    }

    /// What a coded refusal of the topic does: nothing protected stays, not
    /// the preview's text nor the retained request. An answer still in
    /// flight belongs to the attempt before and settles nothing.
    pub(crate) fn reset_git(self) {
        let mut draft = self.git_draft;
        let mut retry = self.git_register.retry;
        let mut outcome = self.git_register.outcome;
        draft.write().registered();
        retry.set(crate::command::Retry::new());
        outcome.set(None);
    }

    /// Whether a conversation registration is in flight or its outcome is
    /// unknown, so no other starts.
    pub(crate) fn conversation_registering(self) -> bool {
        in_progress(self.conversation_register.retry)
    }

    /// Whether the conversation branch is working: fetching a preview or registering.
    pub(crate) fn conversation_busy(self) -> bool {
        self.conversation_draft.read().previewing || self.conversation_registering()
    }

    /// The status line of the conversation branch: how many problems the last
    /// attempt found, until they are corrected.
    pub(crate) fn conversation_status(self) -> Option<FormStatus> {
        let draft = self.conversation_draft.read();
        (!draft.issues.is_empty()).then(|| FormStatus::Invalid(draft.issues.len()))
    }

    pub(crate) fn edit_conversation(self, edit: ConversationEdit) {
        let mut draft = self.conversation_draft;
        draft.write().apply(edit);
    }

    /// Previews the conversation draft (Enter in the branch's fields does the same).
    pub(crate) fn preview_conversation(self, base: String) {
        self.send_conversation_preview.call((self.topic_id, base));
    }

    /// Registers the previewed conversation; unchanged input reuses the
    /// retained command, so the same preview and title are the same request.
    pub(crate) fn register_conversation(self, base: String) {
        let mut draft = self.conversation_draft;
        let candidate = draft.peek().register_candidate(self.topic_id);
        match candidate {
            Err(issues) => {
                let first = issues.first().map(|issue| issue.field);
                draft.write().issues = issues;
                if let Some(field) = first {
                    crate::section_scroll::focus_field_when_drawn(&field.id(&base));
                }
            }
            Ok(candidate) => {
                let mut retained = self.conversation_register.retry;
                let request = retained.write().submit(0, |_| candidate);
                if let Some(request) = request {
                    self.send_conversation_register.call(request);
                }
            }
        }
    }

    /// What a coded refusal of the topic does to the conversation branch, as
    /// for the Git one.
    pub(crate) fn reset_conversation(self) {
        let mut draft = self.conversation_draft;
        let mut retry = self.conversation_register.retry;
        let mut outcome = self.conversation_register.outcome;
        draft.write().registered();
        retry.set(crate::command::Retry::new());
        outcome.set(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_retained_request_keeps_its_command_id_until_the_input_changes() {
        let request = |title: &str| OnlineMaterialRegisterWire {
            topic_id: Uuid::from_u128(1),
            command_id: Uuid::nil(),
            connection: "fake-docs".into(),
            address: "http://a.test/x.md".into(),
            title: title.into(),
            expectation: OnlineExpectationWire::Fetched {
                sha256: "0".repeat(64),
            },
        };
        let mut retry = crate::command::Retry::<OnlineMaterialRegisterWire>::new();
        let first = retry.submit(0, |_| request("Doc")).unwrap();
        retry.failed(&Failure::Unknown);
        // Unknown outcome: only the recovery sends, with the exact request.
        assert_eq!(retry.submit(0, |_| request("Doc")), None);
        assert_eq!(retry.recover(), Some(first.clone()));
        // A confirmed refusal frees the identity for a changed request.
        retry.failed(&rejected(MessageCodeWire::Denied));
        retry.request = None;
        let second = retry.submit(0, |_| request("Doc")).unwrap();
        assert_ne!(second.command_id, first.command_id);
        retry.failed(&rejected(MessageCodeWire::Denied));
        // Unchanged input reuses the retained command; a change starts a new one.
        let same = retry.submit(0, |_| request("Doc")).unwrap();
        assert_eq!(same.command_id, second.command_id);
        retry.failed(&rejected(MessageCodeWire::Denied));
        assert_ne!(
            retry.submit(0, |_| request("Other")).unwrap().command_id,
            second.command_id
        );
    }

    #[test]
    fn an_answer_after_the_retained_request_was_emptied_or_replaced_is_not_the_pages() {
        let request = |address: &str| OnlineMaterialRegisterWire {
            topic_id: Uuid::from_u128(1),
            command_id: Uuid::nil(),
            connection: "c".into(),
            address: address.into(),
            title: "T".into(),
            expectation: OnlineExpectationWire::Unconfirmed,
        };
        let mut retry = crate::command::Retry::<OnlineMaterialRegisterWire>::new();
        let sent = retry.submit(0, |_| request("http://a.test/")).unwrap();
        assert!(retains(&retry, sent.command_id));
        // A topic-access reset empties the retry: the lost answer of the
        // request sent before it has nothing to settle.
        retry = crate::command::Retry::new();
        assert!(!retains(&retry, sent.command_id));
        let next = retry.submit(0, |_| request("http://b.test/")).unwrap();
        assert!(!retains(&retry, sent.command_id));
        assert!(retains(&retry, next.command_id));
    }

    #[test]
    fn the_git_branch_counts_once_and_a_pending_request_comes_first() {
        use crate::work_mode::Held;
        let draft = GitDraft {
            path: "docs/a.md".into(),
            ..GitDraft::default()
        };
        let mut retry = crate::command::Retry::<GitDocumentRegisterWire>::new();
        assert_eq!(git_held(&GitDraft::default(), &retry), Held::default());
        assert_eq!(
            git_held(&draft, &retry),
            Held {
                unsent: 1,
                unconfirmed: 0
            }
        );
        for (pending, unknown) in [(true, false), (false, true)] {
            retry.pending = pending;
            retry.unknown = unknown;
            assert_eq!(
                git_held(&draft, &retry),
                Held {
                    unsent: 0,
                    unconfirmed: 1
                }
            );
        }
    }

    #[test]
    fn a_late_preview_for_changed_fields_is_not_published() {
        assert!(preview_is_current(
            ("c", "http://a.test/x"),
            ("c", "http://a.test/x")
        ));
        assert!(!preview_is_current(
            ("c", "http://a.test/x"),
            ("c", "http://a.test/y")
        ));
        assert!(!preview_is_current(
            ("c", "http://a.test/x"),
            ("d", "http://a.test/x")
        ));
        assert!(!preview_is_current(("c", "http://a.test/x"), ("", "")));
    }

    #[test]
    fn only_a_definitive_refusal_of_the_request_resets_its_identity() {
        assert!(resets_identity(
            &rejected(MessageCodeWire::OnlineChanged),
            true
        ));
        assert!(resets_identity(
            &rejected(MessageCodeWire::OnlineAddressNotAllowed),
            false
        ));
        let not_found = rejected(MessageCodeWire::NotFound);
        // `not found` answering a first send refuses it; answering a request
        // already unconfirmed (a replay after membership ended) it is unresolved.
        assert!(resets_identity(&not_found, false));
        assert!(!resets_identity(&not_found, true));
        assert!(!resets_identity(&Failure::Unknown, false));
        assert!(!resets_identity(&Failure::Conflict, false));
        // The server's `NotFound` is what maps to the unavailable sentence.
        let error = crate::test_support::coded(ideapot_wire::MessageCodeWire::NotFound);
        assert_eq!(failure(&error), rejected(MessageCodeWire::NotFound));
    }

    #[test]
    fn only_a_conflict_resets_the_identity_on_reload() {
        let request = OnlineMaterialRegisterWire {
            topic_id: Uuid::from_u128(1),
            command_id: Uuid::nil(),
            connection: "c".into(),
            address: "http://a.test/".into(),
            title: "T".into(),
            expectation: OnlineExpectationWire::Unconfirmed,
        };
        let mut retry = crate::command::Retry::<OnlineMaterialRegisterWire>::new();
        let sent = retry.submit(0, |_| request.clone()).unwrap();
        retry.failed(&Failure::Unknown);
        retry.reloaded();
        assert_eq!(
            retry.recover(),
            Some(sent.clone()),
            "a reload keeps an unknown request"
        );
        retry.failed(&Failure::Conflict);
        retry.reloaded();
        assert!(retry.request.is_none());
    }

    // ── The online branch ──

    use crate::form::{FormModel, Submission};
    use ideapot_wire::UiLocale;

    const TOPIC: Uuid = Uuid::from_u128(9);

    /// The catalog's English of the browser's own pre-checks.
    const ONLINE_CHOOSE_SOURCE: &str = "Choose an online source.";
    const ONLINE_ADDRESS_EMPTY: &str = "Enter the address of the document.";
    const ONLINE_ADDRESS_CONTROL: &str = "Remove control characters from the address.";
    const ONLINE_ADDRESS_TOO_LONG: &str = "The address is too long (2048 characters at most).";
    const ONLINE_TITLE_EMPTY: &str = "Enter a material title.";
    const ONLINE_TITLE_CONTROL: &str = "Remove control characters from the material title.";
    const ONLINE_TITLE_TOO_LONG: &str = "The material title is too long (200 characters at most).";

    fn rejected(code: MessageCodeWire) -> Failure {
        Failure::Rejected(Rejection::of(code))
    }

    fn fetched(sha: &str) -> OnlineMaterialPreviewWire {
        OnlineMaterialPreviewWire::Fetched {
            address: "http://a.test/x.md".into(),
            final_address: None,
            source: "Team docs".into(),
            boundary: "Connection-internal document".into(),
            collected_at_micros: 0,
            version_kind: "ETag".into(),
            version: Some("v1".into()),
            sha256: sha.into(),
            format: "text/markdown".into(),
            size_bytes: 12,
            chars: 12,
            body: "Hello, team".into(),
        }
    }

    fn previewed(result: OnlineMaterialPreviewWire) -> Previewed {
        Previewed {
            connection: "fake-docs".into(),
            address: "http://a.test/x.md".into(),
            result,
        }
    }

    /// A model with a source, an address, a title and the preview they earned.
    fn ready() -> FormModel<OnlineSpec> {
        let mut model = FormModel::<OnlineSpec>::default();
        model.edit(OnlineEdit::Source("fake-docs".into()));
        model.edit(OnlineEdit::Address("http://a.test/x.md".into()));
        model.edit(OnlineEdit::Title("Team doc".into()));
        model.draft.preview = Some(previewed(fetched(&"0".repeat(64))));
        model
    }

    fn sentence(msg: Msg) -> String {
        crate::i18n::Text::new(UiLocale::En).get(msg).into_owned()
    }

    #[test]
    fn online_preview_reports_source_and_address_at_once() {
        // Nothing chosen and a blank address: both are named, in screen order.
        let issues = preview_problems(&OnlineDraft::default());
        assert_eq!(issues.len(), 2);
        assert_eq!(
            issues.first().map(|issue| issue.field),
            Some(OnlineField::Source),
            "the focus goes to the source"
        );
        assert_eq!(
            sentence(issues.message_of(OnlineField::Source).cloned().unwrap()),
            ONLINE_CHOOSE_SOURCE
        );
        assert_eq!(
            sentence(issues.message_of(OnlineField::Address).cloned().unwrap()),
            ONLINE_ADDRESS_EMPTY
        );
        // Each alone, and neither: the positive controls.
        let source_only = OnlineDraft {
            address: "http://a.test/x.md".into(),
            ..OnlineDraft::default()
        };
        assert_eq!(preview_problems(&source_only).len(), 1);
        let address_only = OnlineDraft {
            source: "fake-docs".into(),
            ..OnlineDraft::default()
        };
        assert_eq!(
            preview_problems(&address_only)
                .first()
                .map(|issue| issue.field),
            Some(OnlineField::Address)
        );
        let both = OnlineDraft {
            source: "fake-docs".into(),
            address: "http://a.test/x.md".into(),
            ..OnlineDraft::default()
        };
        assert!(preview_problems(&both).is_empty());
        // The address rules are the wire's: control characters, then too long.
        for (address, wire) in [
            (" a\n", ONLINE_ADDRESS_CONTROL),
            (
                &"a".repeat(ONLINE_ADDRESS_MAX_CHARS + 1)[..],
                ONLINE_ADDRESS_TOO_LONG,
            ),
        ] {
            let draft = OnlineDraft {
                source: "c".into(),
                address: address.into(),
                ..OnlineDraft::default()
            };
            assert_eq!(
                sentence(
                    preview_problems(&draft)
                        .message_of(OnlineField::Address)
                        .cloned()
                        .unwrap()
                ),
                wire
            );
        }
    }

    #[test]
    fn registering_needs_a_title_the_browser_can_judge_and_a_preview() {
        let mut model = ready();
        model.edit(OnlineEdit::Title("  ".into()));
        assert_eq!(model.submit(TOPIC), Submission::Invalid(OnlineField::Title));
        assert_eq!(
            sentence(
                model
                    .issues
                    .message_of(OnlineField::Title)
                    .cloned()
                    .unwrap()
            ),
            ONLINE_TITLE_EMPTY
        );
        assert_eq!(model.status, Some(FormStatus::Invalid(1)));
        // Without a preview there is nothing to register.
        let mut empty = FormModel::<OnlineSpec>::default();
        empty.edit(OnlineEdit::Title("Doc".into()));
        assert_eq!(
            empty.submit(TOPIC),
            Submission::Invalid(OnlineField::Source)
        );
        // The request carries the previewed document's own connection, address and digest.
        let mut model = ready();
        let Submission::Send(request) = model.submit(TOPIC) else {
            panic!("a request");
        };
        assert_eq!(request.connection, "fake-docs");
        assert_eq!(request.address, "http://a.test/x.md");
        assert_eq!(request.title, "Team doc");
        assert_eq!(
            request.expectation,
            OnlineExpectationWire::Fetched {
                sha256: "0".repeat(64)
            }
        );
        // A document that could not be fetched is registered as unconfirmed.
        let mut unconfirmed = ready();
        unconfirmed.draft.preview = Some(previewed(OnlineMaterialPreviewWire::Unconfirmed {
            address: "http://a.test/x.md".into(),
            source: "Team docs".into(),
            boundary: "Connection-internal document".into(),
            collected_at_micros: 0,
            reason: "The source denied access".into(),
        }));
        let Submission::Send(request) = unconfirmed.submit(TOPIC) else {
            panic!("a request");
        };
        assert_eq!(request.expectation, OnlineExpectationWire::Unconfirmed);
    }

    #[test]
    fn a_different_source_or_address_discards_the_preview_and_a_title_does_not() {
        let mut model = ready();
        model.draft.preview_problem = Some(Msg::OnlinePreviewUnknown);
        model.edit(OnlineEdit::Title("Other title".into()));
        assert!(
            model.draft.preview.is_some(),
            "a title is not what was previewed"
        );
        assert!(model.draft.preview_problem.is_some());
        model.edit(OnlineEdit::Address("http://a.test/other.md".into()));
        assert!(model.draft.preview.is_none());
        assert!(model.draft.preview_problem.is_none());
        let mut model = ready();
        model.edit(OnlineEdit::Source("other".into()));
        assert!(model.draft.preview.is_none());
        // The same value typed again is still the preview's.
        let mut model = ready();
        model.edit(OnlineEdit::Address("http://a.test/x.md".into()));
        assert!(model.draft.preview.is_some());
    }

    #[test]
    fn the_online_form_stays_open_with_its_preview_on_an_unknown_outcome() {
        let mut model = ready();
        let Submission::Send(first) = model.submit(TOPIC) else {
            panic!("a request");
        };
        let generation = model.generation;
        let lost =
            ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()));
        let _ = model.settle(generation, Err(lost));
        // The status says so, the preview and the inputs stay, and the form is
        // still the one that registers.
        assert_eq!(model.status, Some(FormStatus::Unknown));
        assert!(model.draft.preview.is_some());
        assert_eq!(model.draft.title, "Team doc");
        assert!(
            model.unsettled(),
            "the form is not left until it is confirmed"
        );
        // The same input confirms it: the exact request again.
        let Submission::Send(again) = model.submit(TOPIC) else {
            panic!("the same request");
        };
        assert_eq!(*again, *first);
        // A changed title is not sent and not an error: the earlier one has to be confirmed first.
        let generation = model.generation;
        let lost =
            ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()));
        let _ = model.settle(generation, Err(lost));
        model.edit(OnlineEdit::Title("Another title".into()));
        assert_eq!(model.submit(TOPIC), Submission::Edited);
        assert_eq!(model.status, Some(FormStatus::UnconfirmedEdited));
        assert!(model.issues.is_empty());
        // Drawn: the preview and its register button are still there with the status.
        let html = render_view(model.draft.clone(), vec![], false);
        assert!(html.contains("data-component=\"online-preview\""), "{html}");
        assert!(
            html.contains("id=\"register-material-online-register\""),
            "{html}"
        );
        assert!(html.contains("Register online material"), "{html}");
    }

    #[test]
    fn a_final_refusal_frees_the_identity_and_the_rest_keep_it() {
        // The document changed: nothing was recorded, so the next attempt is new.
        let mut model = ready();
        let Submission::Send(first) = model.submit(TOPIC) else {
            panic!("a request");
        };
        let generation = model.generation;
        let _ = model.settle(
            generation,
            Err(crate::test_support::coded(MessageCodeWire::OnlineChanged)),
        );
        assert_eq!(
            model.status,
            Some(FormStatus::Rejected(Rejection::of(
                MessageCodeWire::OnlineChanged
            )))
        );
        assert_eq!(
            model
                .status
                .as_ref()
                .map(|status| sentence(status.message())),
            Some(format!(
                "Not committed: {} Your inputs are retained.",
                crate::test_support::said(MessageCodeWire::OnlineChanged)
            )),
            "one period"
        );
        let Submission::Send(second) = model.submit(TOPIC) else {
            panic!("a request");
        };
        assert_ne!(second.command_id, first.command_id);
        // An unreachable topic, an unknown outcome and a conflict keep it.
        for error in [
            crate::test_support::coded(ideapot_wire::MessageCodeWire::NotFound),
            ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into())),
            crate::test_support::coded(ideapot_wire::MessageCodeWire::ContextChanged),
        ] {
            let mut model = ready();
            let Submission::Send(first) = model.submit(TOPIC) else {
                panic!("a request");
            };
            let generation = model.generation;
            let _ = model.settle(generation, Err(error));
            assert_eq!(model.retry.request, Some(*first));
        }
        // And the success is the new material's.
        let mut model = ready();
        let Submission::Send(request) = model.submit(TOPIC) else {
            panic!("a request");
        };
        let recorded = Uuid::from_u128(77);
        assert_eq!(
            request.landing(&recorded),
            Some(Landing::Material {
                id: recorded,
                past: None
            })
        );
        let generation = model.generation;
        let _ = model.settle(generation, Ok(recorded));
        assert_eq!(
            model.draft,
            OnlineDraft::default(),
            "the next one starts empty"
        );
    }

    fn sources() -> Vec<OnlineSourceWire> {
        vec![OnlineSourceWire {
            connection: "fake-docs".into(),
            label: "Team docs".into(),
            boundary: "Connection-internal document".into(),
            allowed_prefixes: vec!["http://a.test/".into()],
        }]
    }

    #[derive(Clone, PartialEq)]
    struct ViewShown {
        draft: OnlineDraft,
        issues: Vec<Issue<OnlineField>>,
        sources: Vec<OnlineSourceWire>,
        locale: UiLocale,
    }

    #[component]
    fn ViewHarness(shown: ViewShown) -> Element {
        use_context_provider(|| shown.locale);
        rsx! {
            OnlineFormView {
                base: "register-material",
                draft: shown.draft.clone(),
                issues: Issues::new(shown.issues.clone()),
                busy: false,
                sources: shown.sources.clone(),
            }
        }
    }

    pub(crate) fn render_view_in(
        draft: OnlineDraft,
        issues: Vec<Issue<OnlineField>>,
        sources: Vec<OnlineSourceWire>,
        locale: UiLocale,
    ) -> String {
        let mut vdom = VirtualDom::new_with_props(
            ViewHarness,
            ViewHarnessProps {
                shown: ViewShown {
                    draft,
                    issues,
                    sources,
                    locale,
                },
            },
        );
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn render_view(draft: OnlineDraft, issues: Vec<Issue<OnlineField>>, empty: bool) -> String {
        render_view_in(
            draft,
            issues,
            if empty { vec![] } else { sources() },
            UiLocale::En,
        )
    }

    #[test]
    fn the_online_branch_draws_its_errors_linked_and_only_a_previewed_document_registers() {
        let draft = OnlineDraft::default();
        let html = render_view(
            draft.clone(),
            vec![
                Issue {
                    field: OnlineField::Source,
                    message: Msg::OnlineChooseSource,
                },
                Issue {
                    field: OnlineField::Address,
                    message: Msg::OnlineAddressEmpty,
                },
            ],
            false,
        );
        for (id, text) in [
            ("register-material-online-source", ONLINE_CHOOSE_SOURCE),
            ("register-material-online-address", ONLINE_ADDRESS_EMPTY),
        ] {
            assert!(
                html.contains(&format!("aria-describedby=\"{id}-error\"")),
                "{id}: {html}"
            );
            assert!(
                html.contains(&format!(
                    "<p id=\"{id}-error\" class=\"input-control__error\">{text}</p>"
                )),
                "{id}: {html}"
            );
        }
        assert!(html.contains("Preview online material"), "{html}");
        // No preview, no register button.
        assert!(!html.contains("Register online material"), "{html}");
        assert!(!html.contains("Register as unconfirmed"), "{html}");
        // The allowed addresses follow the chosen source.
        let chosen = OnlineDraft {
            source: "fake-docs".into(),
            ..draft
        };
        let html = render_view(chosen, vec![], false);
        assert!(
            html.contains("Allowed addresses start with: http://a.test/"),
            "{html}"
        );
        // A preview that was refused says so in the catalog's words, in an alert.
        let refused = OnlineDraft {
            preview_problem: Some(Msg::Refused(Rejection::of(
                MessageCodeWire::OnlineAddressNotAllowed,
            ))),
            ..OnlineDraft::default()
        };
        let html = render_view(refused, vec![], false);
        assert!(html.contains("role=\"alert\""), "{html}");
        assert!(
            html.contains(&crate::test_support::said(
                MessageCodeWire::OnlineAddressNotAllowed
            )),
            "{html}"
        );
        // A fetched preview offers the plain register; a failed fetch offers
        // the unconfirmed one, with the reason.
        let html = render_view(ready().draft, vec![], false);
        assert!(html.contains("Register online material"), "{html}");
        assert!(!html.contains("Register as unconfirmed"), "{html}");
        assert!(html.contains("What will be stored: the address, the source, the collection time, the version and the text copy below."), "{html}");
        let mut unconfirmed = ready().draft;
        unconfirmed.preview = Some(previewed(OnlineMaterialPreviewWire::Unconfirmed {
            address: "http://a.test/x.md".into(),
            source: "Team docs".into(),
            boundary: "Connection-internal document".into(),
            collected_at_micros: 0,
            reason: "The source denied access".into(),
        }));
        let html = render_view(unconfirmed, vec![], false);
        assert!(html.contains("Register as unconfirmed"), "{html}");
        assert!(
            html.contains("Could not fetch: The source denied access."),
            "{html}"
        );
        // No source is configured: the notice and the way it is.
        let html = render_view(OnlineDraft::default(), vec![], true);
        assert!(
            html.contains("No online sources are allowed for this topic. A sharing administrator can allow them."),
            "{html}"
        );
        assert!(!html.contains("Preview online material"), "{html}");
    }

    #[test]
    fn a_preview_the_refreshed_source_list_no_longer_permits_is_not_shown_or_registerable() {
        let with = |allowed: Vec<String>, connection: &str| {
            vec![OnlineSourceWire {
                connection: connection.into(),
                label: "Team docs".into(),
                boundary: "Connection-internal document".into(),
                allowed_prefixes: allowed,
            }]
        };
        let draft = ready().draft;
        // Positive control: the address is under an allowed prefix.
        let html = render_view_in(
            draft.clone(),
            vec![],
            with(vec!["http://a.test/".into()], "fake-docs"),
            UiLocale::En,
        );
        assert!(html.contains("Register online material"), "{html}");
        // The prefix was narrowed away, or the connection is gone: the
        // preview and its action are not drawn; the fields keep their values.
        for sources in [
            with(vec!["http://a.test/other/".into()], "fake-docs"),
            with(vec!["http://a.test/".into()], "fake-public"),
        ] {
            let html = render_view_in(draft.clone(), vec![], sources, UiLocale::En);
            assert!(!html.contains("Register online material"), "{html}");
            assert!(
                !html.contains("data-component=\"online-preview\""),
                "{html}"
            );
            assert!(html.contains("http://a.test/x.md"), "{html}");
        }
    }

    #[test]
    fn the_online_prechecks_say_their_catalog_sentences() {
        // Where the browser judges what the server also judges, the catalog
        // words it.
        for (msg, wire) in [
            (Msg::OnlineChooseSource, ONLINE_CHOOSE_SOURCE),
            (Msg::OnlineAddressEmpty, ONLINE_ADDRESS_EMPTY),
            (Msg::OnlineAddressControl, ONLINE_ADDRESS_CONTROL),
            (Msg::OnlineAddressTooLong, ONLINE_ADDRESS_TOO_LONG),
            (Msg::OnlineTitleEmpty, ONLINE_TITLE_EMPTY),
            (Msg::OnlineTitleControl, ONLINE_TITLE_CONTROL),
            (Msg::OnlineTitleTooLong, ONLINE_TITLE_TOO_LONG),
        ] {
            assert_eq!(sentence(msg), wire);
        }
        use ideapot_wire::RefusalFieldWire as F;
        // The browser's pre-checks are the wire's codes, in these words.
        for (msg, expected) in [
            (
                address_message(MessageCodeWire::Required {
                    field: F::OnlineAddress,
                }),
                ONLINE_ADDRESS_EMPTY,
            ),
            (
                address_message(MessageCodeWire::ControlCharacters {
                    field: F::OnlineAddress,
                }),
                ONLINE_ADDRESS_CONTROL,
            ),
            (
                address_message(MessageCodeWire::TooLong {
                    field: F::OnlineAddress,
                    limit: 2048,
                }),
                ONLINE_ADDRESS_TOO_LONG,
            ),
            (
                title_message(MessageCodeWire::Required {
                    field: F::MaterialTitle,
                }),
                ONLINE_TITLE_EMPTY,
            ),
            (
                title_message(MessageCodeWire::ControlCharacters {
                    field: F::MaterialTitle,
                }),
                ONLINE_TITLE_CONTROL,
            ),
            (
                title_message(MessageCodeWire::TooLong {
                    field: F::MaterialTitle,
                    limit: 200,
                }),
                ONLINE_TITLE_TOO_LONG,
            ),
        ] {
            assert_eq!(sentence(msg), expected);
        }
        // A code the browser does not judge is worded from the catalog.
        assert_eq!(
            address_message(MessageCodeWire::OnlineAddressQuery),
            Msg::Refused(Rejection::of(MessageCodeWire::OnlineAddressQuery))
        );
        assert_eq!(
            sentence(Msg::OnlineImported { version: 3 }),
            online_imported(3)
        );
        assert_eq!(
            sentence(Msg::OnlineStillUnconfirmed {
                reason: "The source denied access".into()
            }),
            online_still_unconfirmed("The source denied access")
        );
        assert_eq!(
            sentence(Msg::OnlineSourceLabel),
            "Online source",
            "the field's server name"
        );
    }

    #[test]
    fn a_preview_that_never_answers_to_a_reset_leaves_nothing_fetching() {
        let mut model = FormModel::<OnlineSpec>::default();
        model.edit(OnlineEdit::Source("fake-docs".into()));
        model.edit(OnlineEdit::Address("http://a.test/x.md".into()));
        let PreviewStart::Go {
            connection,
            address,
            generation,
        } = begin_preview(&mut model)
        else {
            panic!("a preview starts");
        };
        assert!(model.draft.previewing);
        assert_eq!(
            begin_preview(&mut model),
            PreviewStart::Busy,
            "one at a time"
        );
        // The answer settles the draft whenever it comes, with no screen needed.
        assert!(finish_preview(
            &mut model,
            generation,
            connection.clone(),
            address.clone(),
            Ok(fetched(&"0".repeat(64)))
        ));
        assert!(!model.draft.previewing && model.draft.preview.is_some());
        // A refusal ends it too, in the server's words.
        let mut refused = FormModel::<OnlineSpec>::default();
        refused.edit(OnlineEdit::Source("c".into()));
        refused.edit(OnlineEdit::Address("http://a.test/x.md".into()));
        let PreviewStart::Go {
            connection,
            address,
            generation,
        } = begin_preview(&mut refused)
        else {
            panic!("a preview starts");
        };
        assert!(finish_preview(
            &mut refused,
            generation,
            connection,
            address,
            Err(crate::test_support::coded(
                MessageCodeWire::OnlineAddressNotAllowed
            ))
        ));
        assert!(!refused.draft.previewing);
        assert_eq!(
            refused.draft.preview_problem,
            Some(Msg::Refused(Rejection::of(
                MessageCodeWire::OnlineAddressNotAllowed
            )))
        );
        // A reset (the topic was refused) clears the draft, and the answer that
        // was on its way settles nothing of the new one.
        let mut stale = FormModel::<OnlineSpec>::default();
        stale.edit(OnlineEdit::Source("c".into()));
        stale.edit(OnlineEdit::Address("http://a.test/x.md".into()));
        let PreviewStart::Go {
            connection,
            address,
            generation,
        } = begin_preview(&mut stale)
        else {
            panic!("a preview starts");
        };
        stale.reset();
        assert!(!stale.draft.previewing);
        stale.edit(OnlineEdit::Source("c".into()));
        stale.edit(OnlineEdit::Address("http://a.test/x.md".into()));
        assert!(!finish_preview(
            &mut stale,
            generation,
            connection,
            address,
            Ok(fetched(&"1".repeat(64)))
        ));
        assert!(stale.draft.preview.is_none());
        // Invalid input starts nothing and names the first field.
        let mut empty = FormModel::<OnlineSpec>::default();
        assert_eq!(
            begin_preview(&mut empty),
            PreviewStart::Invalid(OnlineField::Source)
        );
        assert!(!empty.draft.previewing);
    }

    #[test]
    fn an_online_command_without_a_confirmed_result_is_one_unconfirmed_step() {
        use crate::command::Failure;
        let mut retry = crate::command::Retry::<ImportOnlineMaterialAgainRequestWire>::new();
        assert_eq!(held_by(&retry), 0);
        let first = retry.submit(0, |_| ImportOnlineMaterialAgainRequestWire {
            topic_id: Uuid::from_u128(1),
            material_id: Uuid::from_u128(2),
            expected_version: 1,
            command_id: Uuid::nil(),
        });
        assert!(first.is_some(), "sent");
        assert_eq!(held_by(&retry), 1);
        // An unknown outcome keeps the step; a definite refusal ends it.
        retry.failed(&Failure::Unknown);
        assert_eq!(held_by(&retry), 1);
        retry.failed(&rejected(MessageCodeWire::Denied));
        retry.request = None;
        assert_eq!(held_by(&retry), 0);
    }

    fn adopt_request(version: u64, sha256: &str) -> AdoptOnlineVersionRequestWire {
        AdoptOnlineVersionRequestWire {
            topic_id: Uuid::from_u128(1),
            command_id: Uuid::nil(),
            material_id: Uuid::from_u128(2),
            expected_version: version,
            sha256: sha256.into(),
        }
    }

    #[test]
    fn an_unconfirmed_adoption_resends_the_digest_and_version_of_its_click() {
        use crate::command::Failure;
        let (old, newer) = ("a".repeat(64), "b".repeat(64));
        let mut retry = crate::command::Retry::<AdoptOnlineVersionRequestWire>::new();
        let first = retry
            .submit(0, |_| adopt_request(1, &old))
            .expect("the click sends");
        retry.failed(&Failure::Unknown);
        // The records changed meanwhile (another newer text, another version):
        // a second click sends nothing, and the confirmation is the exact
        // request of the first click.
        assert_eq!(retry.submit(0, |_| adopt_request(2, &newer)), None);
        assert_eq!(retry.recover(), Some(first.clone()));
        retry.failed(&Failure::Unknown);
        // A reload keeps it; only a confirmed conflict is forgotten by one.
        retry.reloaded();
        assert_eq!(retry.recover(), Some(first.clone()));
        retry.failed(&Failure::Conflict);
        retry.reloaded();
        assert_eq!(retry.request, None);
        // The next click is a new command for what the page shows then.
        let next = retry
            .submit(0, |_| adopt_request(2, &newer))
            .expect("a new click sends");
        assert_ne!(next.command_id, first.command_id);
        assert_eq!((next.expected_version, next.sha256), (2, newer));
    }

    #[test]
    fn the_refresh_and_adopt_english_equals_the_wire_sentences() {
        for (msg, wire) in [
            (Msg::RefreshUpToDate, ONLINE_REFRESH_UP_TO_DATE.to_owned()),
            (
                Msg::RefreshStillNewer,
                ONLINE_REFRESH_STILL_NEWER.to_owned(),
            ),
            (
                Msg::RefreshAccessLost,
                ONLINE_REFRESH_ACCESS_LOST.to_owned(),
            ),
            (
                Msg::RefreshStillUnavailable,
                ONLINE_REFRESH_STILL_UNAVAILABLE.to_owned(),
            ),
            (
                Msg::RefreshAccessRestored,
                ONLINE_REFRESH_ACCESS_RESTORED.to_owned(),
            ),
            (Msg::RefreshNewerFound { version: 3 }, online_newer_found(3)),
            (
                Msg::RefreshCouldNot {
                    reason: "The source denied access".into(),
                },
                online_could_not_refresh("The source denied access"),
            ),
            (Msg::OnlineAdopted { version: 2 }, online_adopted(2)),
        ] {
            assert_eq!(sentence(msg), wire);
        }
    }
}
