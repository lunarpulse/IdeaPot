// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-05 conversations: the allowed sources, the no-write preview and the
//! register command, which is the conversation branch of the registration
//! form. As for a Git document, the draft, the preview and the retained
//! registration request belong to the page's online commands
//! ([`crate::online_material::OnlineMaterial`]), not to the form, so the form
//! closing, a live refresh or a reload cannot drop them and the recovery of a
//! lost answer is offered outside the form.
use crate::command::{failure, Command, Failure};
use crate::controls::{
    ActionControl, ActionKind, ChoiceGroup, FeedbackMessage, InputControl, RadioOption,
    SelectControl, Tone,
};
use crate::form::{Issue, Issues};
use crate::i18n::{use_text, Msg};
use crate::online_material::OnlineMaterial;
use crate::refusal::Rejection;
use crate::workbench::utc;
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::connector::*;
use ideapot_wire::MessageCodeWire;

impl Command for ConversationRegisterWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(mut self, command_id: Uuid) -> Self {
        self.command_id = command_id;
        self
    }
}

/// The deployment's conversation sources for a member of the topic: only the
/// channels an active grant of the topic names.
#[server]
pub async fn conversation_sources(
    topic_id: String,
) -> Result<ConversationSourcesWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| crate::refusal::not_found())?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| crate::refusal::not_found())?;
    ideapot_application::conversation_sources(&crate::online_material::ports()?, &principal, topic)
        .await
        .map_err(crate::refusal::failed)
}

/// Reads and shows what registering would store; writes nothing.
#[server]
pub async fn preview_conversation(
    request: ConversationPreviewRequestWire,
) -> Result<ConversationPreviewWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| crate::refusal::not_found())?;
    ideapot_application::preview_conversation(
        &crate::online_material::ports()?,
        &principal,
        request,
    )
    .await
    .map_err(crate::refusal::failed)
}

#[server]
pub async fn register_conversation(
    request: ConversationRegisterWire,
) -> Result<OnlineMaterialReceiptWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| crate::refusal::not_found())?;
    ideapot_application::register_conversation(
        &crate::online_material::ports()?,
        &principal,
        request,
    )
    .await
    .map_err(crate::refusal::failed)
}

// ── The conversation branch of the registration form ──────────────────────

/// The fields of the branch; the declaration order is the screen order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ConversationField {
    Source,
    Channel,
    Unit,
    Link,
    From,
    To,
    Title,
}

impl ConversationField {
    fn slug(self) -> &'static str {
        match self {
            Self::Source => "conversation-source",
            Self::Channel => "conversation-channel",
            Self::Unit => "conversation-unit",
            Self::Link => "conversation-link",
            Self::From => "conversation-from",
            Self::To => "conversation-to",
            Self::Title => "conversation-title",
        }
    }

    pub(crate) fn id(self, base: &str) -> String {
        format!("{base}-{}", self.slug())
    }
}

/// What to import: the closed choice the member makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnitChoice {
    Thread,
    Window,
}

impl UnitChoice {
    const ALL: [Self; 2] = [Self::Thread, Self::Window];

    fn token(self) -> &'static str {
        match self {
            Self::Thread => "thread",
            Self::Window => "window",
        }
    }

    fn label(self) -> Msg {
        match self {
            Self::Thread => Msg::ConversationUnitThread,
            Self::Window => Msg::ConversationUnitWindow,
        }
    }

    fn parse(token: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|unit| unit.token() == token)
    }
}

/// The range a request names, as the member typed it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum UnitInput {
    Thread { link: String },
    Window { from: String, to: String },
}

impl UnitInput {
    fn wire(&self) -> ConversationUnitWire {
        match self {
            Self::Thread { link } => ConversationUnitWire::Thread { link: link.clone() },
            Self::Window { from, to } => ConversationUnitWire::Window {
                from_utc: from.clone(),
                to_utc: to.clone(),
            },
        }
    }
}

/// What a preview is made for: the fields that decide which conversation it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConversationTarget {
    connection: String,
    channel: String,
    unit: UnitInput,
}

/// A preview and what it was made for; a different target discards it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ConversationPreviewed {
    target: ConversationTarget,
    result: ConversationPreviewWire,
}

/// What has been entered and the preview it earned.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ConversationDraft {
    pub(crate) source: String,
    pub(crate) channel: String,
    pub(crate) unit: Option<UnitChoice>,
    pub(crate) link: String,
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) title: String,
    pub(crate) preview: Option<ConversationPreviewed>,
    /// Whether a preview is being fetched.
    pub(crate) previewing: bool,
    /// Why the preview was refused, in the server's words, shown where the
    /// preview would be.
    pub(crate) preview_problem: Option<Msg>,
    /// The problems the browser found at the last attempt, until corrected.
    pub(crate) issues: Issues<ConversationField>,
    /// Bumped by every preview and every reset: an answer of an earlier one
    /// settles nothing.
    pub(crate) attempt: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ConversationEdit {
    Source(String),
    Channel(String),
    /// The chosen unit's token, empty for no choice.
    Unit(String),
    Link(String),
    From(String),
    To(String),
    Title(String),
}

/// What asking for a preview does to the draft.
#[derive(Debug, PartialEq)]
pub(crate) enum ConversationPreviewStart {
    /// One is already being fetched.
    Busy,
    /// The target is not fit to preview; the first field with a problem.
    Invalid(ConversationField),
    /// Fetch this target; the answer belongs to `attempt`.
    Go {
        target: ConversationTarget,
        attempt: u64,
    },
}

/// `YYYY-MM-DD HH:MM` that names a real UTC minute; the same shape the server
/// parses, so the two agree on what is a time.
fn minute_is_valid(text: &str) -> bool {
    let bytes = text.as_bytes();
    if !text.is_ascii()
        || bytes.len() != 16
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b' '
        || bytes[13] != b':'
    {
        return false;
    }
    let number = |range: std::ops::Range<usize>| -> Option<u32> {
        let digits = &text[range];
        digits
            .bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| digits.parse().ok())?
    };
    let (Some(year), Some(month), Some(day), Some(hour), Some(minute)) = (
        number(0..4),
        number(5..7),
        number(8..10),
        number(11..13),
        number(14..16),
    ) else {
        return false;
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let month_days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => 28 + u32::from(leap),
        _ => return false,
    };
    year >= 1970 && (1..=month_days).contains(&day) && hour <= 23 && minute <= 59
}

/// The trimmed minute of a window bound, when the browser can read it.
fn window_minute(raw: &str) -> Option<&str> {
    (!ideapot_wire::client_text_has_controls(raw, false))
        .then(|| raw.trim())
        .filter(|text| minute_is_valid(text))
}

/// Whether a link's workspace part is an http(s) origin with a domain host
/// and nothing else: the syntax the server accepts before it compares the
/// origin with the connection's.
fn origin_syntax_is_valid(origin: &str) -> bool {
    if origin.chars().any(char::is_control) || origin.contains(['?', '#', '@']) {
        return false;
    }
    let Some(rest) = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"))
    else {
        return false;
    };
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    let (host, port) = match rest.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (rest, None),
    };
    !host.is_empty()
        && !host.ends_with('.')
        && !host.contains("..")
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'.')
        && port.is_none_or(|port| {
            !port.is_empty() && port.len() <= 5 && port.bytes().all(|byte| byte.is_ascii_digit())
        })
}

/// The sentence of a thread link the browser can judge. A link names the
/// thread's first message by its channel and 16 digits; whether it belongs to
/// this connection's workspace is the server's to judge.
fn link_problem(raw: &str, channel: &str) -> Option<Msg> {
    let invalid = || Some(Msg::ConversationLinkInvalid);
    if ideapot_wire::client_text_has_controls(raw, false) {
        return invalid();
    }
    let text = raw.trim();
    let is_ts = text.split_once('.').is_some_and(|(seconds, micros)| {
        seconds.len() == 10
            && micros.len() == 6
            && seconds
                .bytes()
                .chain(micros.bytes())
                .all(|byte| byte.is_ascii_digit())
    });
    if is_ts {
        return None;
    }
    let Some((origin, after)) = text.split_once("/archives/") else {
        return invalid();
    };
    // The server judges the workspace origin's syntax before anything of the
    // path, so a link with a broken origin is never diagnosed by its channel.
    if !origin_syntax_is_valid(origin) {
        return invalid();
    }
    let end = after.find(['?', '#']).unwrap_or(after.len());
    let (path, tail) = after.split_at(end);
    let Some((link_channel, message)) = path.split_once('/') else {
        return invalid();
    };
    let Some(digits) = message.strip_prefix('p') else {
        return invalid();
    };
    if digits.len() != 16 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return invalid();
    }
    if link_channel != channel {
        return Some(Msg::ConversationLinkOtherChannel);
    }
    let root = format!("{}.{}", &digits[..10], &digits[10..]);
    let query = tail
        .strip_prefix('?')
        .map_or("", |query| query.split('#').next().unwrap_or(""));
    query
        .split('&')
        .filter_map(|pair| pair.strip_prefix("thread_ts="))
        .any(|thread| thread != root)
        .then_some(Msg::ConversationLinkIsReply)
}

/// Whether the preview says the conversation is a direct message: the one
/// failure that is refused, never registered as unconfirmed.
fn is_direct(result: &ConversationPreviewWire) -> bool {
    matches!(
        result,
        ConversationPreviewWire::Unconfirmed { reason, .. }
            if reason == crate::machine_text::CONVERSATION_DIRECT_REASON
    )
}

impl ConversationDraft {
    fn target(&self) -> Option<ConversationTarget> {
        let unit = match self.unit? {
            UnitChoice::Thread => UnitInput::Thread {
                link: self.link.clone(),
            },
            UnitChoice::Window => UnitInput::Window {
                from: self.from.clone(),
                to: self.to.clone(),
            },
        };
        Some(ConversationTarget {
            connection: self.source.clone(),
            channel: self.channel.clone(),
            unit,
        })
    }

    /// A different connection, channel or range discards the preview made for
    /// the earlier ones, and with it the refusal of a preview; the title is
    /// not part of what was previewed.
    pub(crate) fn apply(&mut self, edit: ConversationEdit) -> ConversationField {
        let field = match edit {
            ConversationEdit::Source(text) => {
                if self.source != text {
                    self.channel.clear();
                    self.issues.clear(ConversationField::Channel);
                }
                self.source = text;
                ConversationField::Source
            }
            ConversationEdit::Channel(text) => {
                self.channel = text;
                ConversationField::Channel
            }
            ConversationEdit::Unit(token) => {
                self.unit = UnitChoice::parse(&token);
                for field in [
                    ConversationField::Link,
                    ConversationField::From,
                    ConversationField::To,
                ] {
                    self.issues.clear(field);
                }
                ConversationField::Unit
            }
            ConversationEdit::Link(text) => {
                self.link = text;
                ConversationField::Link
            }
            ConversationEdit::From(text) => {
                self.from = text;
                ConversationField::From
            }
            ConversationEdit::To(text) => {
                self.to = text;
                ConversationField::To
            }
            ConversationEdit::Title(text) => {
                self.title = text;
                self.issues.clear(ConversationField::Title);
                return ConversationField::Title;
            }
        };
        self.issues.clear(field);
        self.preview_problem = None;
        let current = self.target();
        if self
            .preview
            .as_ref()
            .is_some_and(|shown| current.as_ref() != Some(&shown.target))
        {
            self.preview = None;
        }
        field
    }

    /// What a preview needs: a source, a channel and a range, every problem
    /// at once.
    fn checked(&self) -> Result<ConversationTarget, Issues<ConversationField>> {
        let mut issues = Vec::new();
        let mut issue = |field, message| issues.push(Issue { field, message });
        if self.source.is_empty() {
            issue(ConversationField::Source, Msg::ConversationChooseSource);
        }
        if self.channel.is_empty() {
            issue(ConversationField::Channel, Msg::ConversationChooseChannel);
        }
        match self.unit {
            None => issue(ConversationField::Unit, Msg::ConversationChooseUnit),
            Some(UnitChoice::Thread) => {
                if let Some(message) = link_problem(&self.link, &self.channel) {
                    issue(ConversationField::Link, message);
                }
            }
            Some(UnitChoice::Window) => {
                let (from, to) = (window_minute(&self.from), window_minute(&self.to));
                if from.is_none() {
                    issue(ConversationField::From, Msg::ConversationWindowFormat);
                }
                if to.is_none() {
                    issue(ConversationField::To, Msg::ConversationWindowFormat);
                }
                // Fixed-width, zero-padded UTC minutes order as text.
                if from.zip(to).is_some_and(|(from, to)| to <= from) {
                    issue(ConversationField::To, Msg::ConversationWindowOrder);
                }
            }
        }
        match self.target() {
            Some(target) if issues.is_empty() => Ok(target),
            _ => Err(Issues::new(issues)),
        }
    }

    /// The request that registers what was previewed, as it was previewed
    /// (the member's own range text), so the same preview and title are the
    /// same request. Without a title the browser can judge, or for a direct
    /// message, there is no request.
    pub(crate) fn register_candidate(
        &self,
        topic_id: Uuid,
    ) -> Result<ConversationRegisterWire, Issues<ConversationField>> {
        let none = |field, message| Err(Issues::new(vec![Issue { field, message }]));
        let Some(shown) = &self.preview else {
            return none(ConversationField::Source, Msg::ConversationChooseSource);
        };
        if is_direct(&shown.result) {
            return none(ConversationField::Source, Msg::ConversationDirectRefused);
        }
        if let Some(problem) = online_title_problem(&self.title) {
            return none(
                ConversationField::Title,
                crate::online_material::title_message(problem),
            );
        }
        let expectation = match &shown.result {
            ConversationPreviewWire::Fetched { sha256, .. } => OnlineExpectationWire::Fetched {
                sha256: sha256.clone(),
            },
            ConversationPreviewWire::Unconfirmed { .. } => OnlineExpectationWire::Unconfirmed,
        };
        Ok(ConversationRegisterWire {
            topic_id,
            command_id: Uuid::nil(),
            connection: shown.target.connection.clone(),
            channel: shown.target.channel.clone(),
            unit: shown.target.unit.wire(),
            title: self.title.clone(),
            expectation,
        })
    }

    /// A confirmed registration leaves nothing of what it was made from: the
    /// next one starts empty.
    pub(crate) fn registered(&mut self) {
        *self = Self {
            attempt: self.attempt + 1,
            ..Self::default()
        };
    }

    /// Whether the member has entered anything that has not been registered:
    /// what the simple view must not hide silently.
    pub(crate) fn holds_input(&self) -> bool {
        self.preview.is_some()
            || self.unit.is_some()
            || [
                &self.source,
                &self.channel,
                &self.link,
                &self.from,
                &self.to,
                &self.title,
            ]
            .into_iter()
            .any(|text| !text.is_empty())
    }
}

/// Starts a preview: every problem of the target at once, or the draft marked
/// as fetching.
pub(crate) fn begin_conversation_preview(
    draft: &mut ConversationDraft,
) -> ConversationPreviewStart {
    if draft.previewing {
        return ConversationPreviewStart::Busy;
    }
    let target = match draft.checked() {
        Ok(target) => target,
        Err(found) => {
            let first = found
                .first()
                .map_or(ConversationField::Source, |issue| issue.field);
            draft.issues = found;
            return ConversationPreviewStart::Invalid(first);
        }
    };
    draft.issues = Issues::none();
    draft.previewing = true;
    draft.preview_problem = None;
    draft.attempt += 1;
    ConversationPreviewStart::Go {
        target,
        attempt: draft.attempt,
    }
}

/// Settles a preview. An answer of an earlier attempt (the draft was reset
/// since) settles nothing; any other ends the fetching, and one for fields
/// the member has since changed is dropped.
pub(crate) fn finish_conversation_preview(
    draft: &mut ConversationDraft,
    attempt: u64,
    target: ConversationTarget,
    answer: Result<ConversationPreviewWire, ServerFnError>,
) -> bool {
    if draft.attempt != attempt {
        return false;
    }
    draft.previewing = false;
    match answer {
        Ok(result) => {
            if draft.target().as_ref() == Some(&target) {
                draft.preview = Some(ConversationPreviewed { target, result });
            }
        }
        Err(error) => {
            draft.preview = None;
            draft.preview_problem = Some(match failure(&error) {
                Failure::Rejected(refusal) => Msg::Refused(refusal),
                Failure::Conflict => Msg::Refused(Rejection::of(MessageCodeWire::ContextChanged)),
                Failure::Unknown => Msg::OnlinePreviewUnknown,
            });
        }
    }
    true
}

/// Fetches the preview of `target`.
pub(crate) async fn fetch_conversation_preview(
    topic_id: Uuid,
    target: &ConversationTarget,
) -> Result<ConversationPreviewWire, ServerFnError> {
    preview_conversation(ConversationPreviewRequestWire {
        topic_id,
        connection: target.connection.clone(),
        channel: target.channel.clone(),
        unit: target.unit.wire(),
    })
    .await
}

/// Whether the refreshed source list still permits what a preview was made
/// for. A preview the list no longer permits is not shown, nor is its
/// register action; the registration's retained request is untouched.
fn preview_permitted(sources: &[ConversationSourceWire], shown: &ConversationPreviewed) -> bool {
    sources.iter().any(|source| {
        source.connection == shown.target.connection
            && source.channels.contains(&shown.target.channel)
    })
}

/// The conversation branch of the registration, on the page's state: the
/// sources the topic allows are read once the branch is drawn and again with
/// every live `Topic` change (a scope granted or revoked), so nothing is read
/// while another input is chosen.
#[component]
pub(crate) fn ConversationBranch(base: String, topic_id: Uuid) -> Element {
    let t = use_text();
    let Some(online) = try_use_context::<OnlineMaterial>() else {
        return rsx! {};
    };
    let topic = topic_id.to_string();
    let live = crate::live_updates::use_minimum(
        Some(topic.clone()),
        crate::topic_frame::CONNECTOR_SCOPE_KINDS,
    );
    // One request of the list on the wire at a time: a burst of live
    // changes makes one trailing read, not a restart per change.
    let flight = crate::live_updates::use_read_flight();
    let sources = use_resource(use_reactive!(|topic| {
        let _live = live();
        let flight = flight.clone();
        async move {
            flight
                .read(0, move || {
                    let topic = topic.clone();
                    async move {
                        conversation_sources(topic).await.map(|value| {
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
                    id: "{base}-conversation-loading",
                    tone: Tone::Info,
                    text: t.get(Msg::ConversationSourcesLoading).into_owned(),
                }
            }
        }
        Some(Err(_)) => {
            return rsx! {
                FeedbackMessage {
                    id: "{base}-conversation-failed",
                    tone: Tone::Error,
                    text: t.get(Msg::ConversationSourcesFailed).into_owned(),
                }
            }
        }
        Some(Ok(listed)) => listed.sources.clone(),
    };
    let draft = (online.conversation_draft)();
    let busy = draft.previewing || online.conversation_registering();
    let registering = base.clone();
    rsx! {
        ConversationFormView {
            base,
            draft,
            sources: listed,
            busy,
            onedit: move |edit| online.edit_conversation(edit),
            onregister: move |_| online.register_conversation(registering.clone()),
        }
    }
}

/// The conversation branch as drawn: the source, the channel, what to import,
/// the title, the preview of what would be stored and, beside it, the way to
/// register it.
#[component]
pub(crate) fn ConversationFormView(
    base: String,
    draft: ConversationDraft,
    sources: Vec<ConversationSourceWire>,
    busy: bool,
    #[props(default)] onedit: EventHandler<ConversationEdit>,
    #[props(default)] onregister: EventHandler<()>,
) -> Element {
    let t = use_text();
    let machine_direct_reason = crate::machine_text::CONVERSATION_DIRECT_REASON;
    let machine_assumed_boundary = crate::machine_text::CONVERSATION_ASSUMED_BOUNDARY;
    if sources.is_empty() {
        return rsx! {
            p { class: "type-meta", "{t.get(Msg::ConversationNotice)}" }
            p { class: "type-meta", "{t.get(Msg::ConversationNoSources)}" }
        };
    }
    let error = |field: ConversationField| {
        draft
            .issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    let id = |field: ConversationField| field.id(&base);
    let source_options: Vec<(String, String)> = sources
        .iter()
        .map(|source| (source.connection.clone(), source.label.clone()))
        .collect();
    let channel_options: Vec<(String, String)> = sources
        .iter()
        .filter(|source| source.connection == draft.source)
        .flat_map(|source| source.channels.iter())
        .map(|channel| {
            (
                channel.clone(),
                t.get(Msg::ConversationChannelOption {
                    id: channel.clone(),
                })
                .into_owned(),
            )
        })
        .collect();
    let unit_group = id(ConversationField::Unit);
    rsx! {
        p { class: "type-meta", "{t.get(Msg::ConversationNotice)}" }
        SelectControl {
            id: id(ConversationField::Source),
            label: t.get(Msg::ConversationSourceLabel).into_owned(),
            options: source_options,
            value: draft.source.clone(),
            placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
            error: error(ConversationField::Source),
            onchange: move |event: FormEvent| onedit.call(ConversationEdit::Source(event.value())),
        }
        SelectControl {
            id: id(ConversationField::Channel),
            label: t.get(Msg::ConversationChannelLabel).into_owned(),
            options: channel_options,
            value: draft.channel.clone(),
            placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
            error: error(ConversationField::Channel),
            onchange: move |event: FormEvent| onedit.call(ConversationEdit::Channel(event.value())),
        }
        ChoiceGroup {
            id: unit_group.clone(),
            legend: t.get(Msg::ConversationUnitLabel).into_owned(),
            error: error(ConversationField::Unit),
            for unit in UnitChoice::ALL {
                RadioOption {
                    key: "{unit.token()}",
                    id: "{unit_group}-{unit.token()}",
                    name: "{unit_group}-choice",
                    value: unit.token(),
                    label: t.get(unit.label()).into_owned(),
                    checked: draft.unit == Some(unit),
                    onchange: move |_| onedit.call(ConversationEdit::Unit(unit.token().to_owned())),
                }
            }
        }
        if draft.unit == Some(UnitChoice::Thread) {
            InputControl {
                id: id(ConversationField::Link),
                label: t.get(Msg::ConversationLinkLabel).into_owned(),
                hint: t.get(Msg::ConversationLinkInvalid).into_owned(),
                value: Some(draft.link.clone()),
                error: error(ConversationField::Link),
                oninput: move |event: FormEvent| onedit.call(ConversationEdit::Link(event.value())),
            }
        }
        if draft.unit == Some(UnitChoice::Window) {
            InputControl {
                id: id(ConversationField::From),
                label: t.get(Msg::ConversationFromLabel).into_owned(),
                value: Some(draft.from.clone()),
                error: error(ConversationField::From),
                oninput: move |event: FormEvent| onedit.call(ConversationEdit::From(event.value())),
            }
            InputControl {
                id: id(ConversationField::To),
                label: t.get(Msg::ConversationToLabel).into_owned(),
                value: Some(draft.to.clone()),
                error: error(ConversationField::To),
                oninput: move |event: FormEvent| onedit.call(ConversationEdit::To(event.value())),
            }
        }
        InputControl {
            id: id(ConversationField::Title),
            label: t.get(Msg::MaterialTitleLabel).into_owned(),
            value: Some(draft.title.clone()),
            error: error(ConversationField::Title),
            oninput: move |event: FormEvent| onedit.call(ConversationEdit::Title(event.value())),
        }
        div { class: "action-row",
            ActionControl {
                id: "{base}-conversation-preview",
                label: t.get(Msg::PreviewConversationAction).into_owned(),
                kind: ActionKind::Secondary,
                // The form's own submit (a click or Enter in a field), so the
                // form's `onsubmit` is the one way a preview starts.
                submit: true,
                busy,
                busy_label: t.get(Msg::FetchingAction).into_owned(),
            }
        }
        if let Some(problem) = draft.preview_problem.clone() {
            FeedbackMessage {
                id: "{base}-conversation-preview-problem",
                tone: Tone::Error,
                text: t.get(problem).into_owned(),
            }
        }
        if let Some(shown) = draft.preview.clone().filter(|shown| preview_permitted(&sources, shown)) {
            section { "data-component": "conversation-preview", class: "source-record__group",
                h4 { class: "type-label", "{t.get(Msg::PreviewHeading)}" }
                match shown.result.clone() {
                    ConversationPreviewWire::Fetched { source, channel_name, boundary, scope_label, collected_at_micros, messages, speakers, first_at_micros, last_at_micros, sha256, chars: _, body } => rsx! {
                        p { class: "source-record__row", {t.get(Msg::OnlineSourceLine { source }).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::ConversationChannelLine { name: channel_name }).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::OnlineBoundaryLine { boundary }).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::ConversationScopeLine { label: scope_label }).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::OnlineCollectedLine { at: utc(collected_at_micros, &t) }).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::ConversationPreviewCountsLine { messages, speakers, first: utc(first_at_micros, &t), last: utc(last_at_micros, &t) }).into_owned()} }
                        p { class: "source-record__row", "{t.get(Msg::ConversationVersionLine)}" }
                        p { class: "source-record__row", title: "{sha256}", {t.get(Msg::OnlineShaLine { sha: sha256.clone() }).into_owned()} }
                        p { class: "type-meta", "{t.get(Msg::ConversationStoredNote)}" }
                        pre { class: "source-record__body", "{body}" }
                        div { class: "action-row",
                            ActionControl {
                                id: "{base}-conversation-register",
                                label: t.get(Msg::RegisterConversationAction).into_owned(),
                                kind: ActionKind::Primary,
                                busy,
                                busy_label: t.get(Msg::FormSubmitting).into_owned(),
                                onclick: move |_| onregister.call(()),
                            }
                        }
                    },
                    ConversationPreviewWire::Unconfirmed { source, scope_label, collected_at_micros, reason } => {
                        let direct = reason == machine_direct_reason;
                        rsx! {
                            p { class: "source-record__row", {t.get(Msg::OnlineSourceLine { source }).into_owned()} }
                            p { class: "source-record__row", {t.get(Msg::ConversationScopeLine { label: scope_label }).into_owned()} }
                            p { class: "source-record__row", {t.get(Msg::OnlineCollectedLine { at: utc(collected_at_micros, &t) }).into_owned()} }
                            p { class: "source-record__row", {t.get(Msg::OnlineCouldNotFetch { reason }).into_owned()} }
                            if direct {
                                p { class: "source-record__row", "{t.get(Msg::ConversationDirectRefused)}" }
                            } else {
                                p { class: "source-record__row", {t.get(Msg::ConversationBoundaryAssumedLine { boundary: machine_assumed_boundary.to_owned() }).into_owned()} }
                                p { class: "type-meta", "{t.get(Msg::ConversationUnconfirmedNote)}" }
                                div { class: "action-row",
                                    ActionControl {
                                        id: "{base}-conversation-register",
                                        label: t.get(Msg::RegisterUnconfirmedAction).into_owned(),
                                        kind: ActionKind::Secondary,
                                        busy,
                                        busy_label: t.get(Msg::FormSubmitting).into_owned(),
                                        onclick: move |_| onregister.call(()),
                                    }
                                }
                            }
                        }
                    },
                }
                {agreement_lines(t)}
            }
        }
    }
}

/// The fixed statement that a message that agrees is not the team's
/// agreement, with its explanation: shown wherever a conversation is.
pub(crate) fn agreement_lines(t: crate::i18n::Text) -> Element {
    rsx! {
        p { class: "source-record__row", "{t.get(Msg::ConversationAgreementNotice)}" }
        p { class: "type-meta", "{t.get(Msg::ConversationAgreementNote)}" }
    }
}

/// The boundary row of a conversation record: what the source observed, or,
/// when the source could not be read, the assumption the copy was recorded
/// with.
pub(crate) fn boundary_msg(online: &OnlineMaterialWire) -> Msg {
    let boundary = online.boundary.clone();
    if online.conversation.is_some() && online.issue.is_some() {
        Msg::ConversationBoundaryAssumedLine { boundary }
    } else {
        Msg::OnlineBoundaryLine { boundary }
    }
}

/// The lines S-05 adds for the registrant of a conversation, after the
/// source's boundary: the range, and the counts once the text was read.
pub(crate) fn record_lines(
    t: crate::i18n::Text,
    conversation: &ConversationMaterialWire,
    unconfirmed: bool,
) -> Element {
    rsx! {
        p { class: "source-record__row", {t.get(Msg::ConversationScopeLine { label: conversation.scope_label.clone() }).into_owned()} }
        if !unconfirmed {
            p { class: "source-record__row", {t.get(Msg::ConversationCountsLine { messages: conversation.messages, speakers: conversation.speakers }).into_owned()} }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The catalog's English of the browser's own pre-checks.
    const CONVERSATION_CHOOSE_SOURCE: &str = "Choose a conversation source.";
    const CONVERSATION_CHOOSE_CHANNEL: &str = "Choose an allowed channel.";
    const CONVERSATION_CHOOSE_UNIT: &str = "Choose what to import.";
    const CONVERSATION_LINK_INVALID: &str = "Paste the link to the first message of the thread.";
    const CONVERSATION_LINK_OTHER_CHANNEL: &str = "The link points to a different channel.";
    const CONVERSATION_LINK_IS_REPLY: &str =
        "This link points to a reply. Link the first message of the thread.";
    const CONVERSATION_WINDOW_FORMAT: &str =
        "Enter the start and end of the time window as YYYY-MM-DD HH:MM in UTC.";
    const CONVERSATION_WINDOW_ORDER: &str = "The time window must end after it starts.";
    const CONVERSATION_DIRECT_REFUSED: &str =
        "Direct messages and group direct messages cannot be imported.";
    const ONLINE_TITLE_EMPTY: &str = "Enter a material title.";
    const ONLINE_TITLE_TOO_LONG: &str = "The material title is too long (200 characters at most).";
    use crate::command::Retry;
    use ideapot_wire::UiLocale;

    const TOPIC: Uuid = Uuid::from_u128(9);
    const CHANNEL: &str = "C0ABCDEFGH";
    const LINK: &str = "https://fake-workspace.slack.test/archives/C0ABCDEFGH/p1762765920000100";

    fn sentence(msg: Msg) -> String {
        crate::i18n::Text::new(UiLocale::En).get(msg).into_owned()
    }

    fn fetched() -> ConversationPreviewWire {
        ConversationPreviewWire::Fetched {
            source: "Fake Slack".into(),
            channel_name: "design".into(),
            boundary: "Private channel".into(),
            scope_label: "Thread started 2025-11-10 09:12 UTC".into(),
            collected_at_micros: 1_793_523_700_000_000,
            messages: 4,
            speakers: 3,
            first_at_micros: 1_793_523_600_000_000,
            last_at_micros: 1_793_523_660_000_000,
            sha256: "0".repeat(64),
            chars: 120,
            body: "Slack conversation in #design\n\n> Mina · hello".into(),
        }
    }

    fn unconfirmed(reason: &str) -> ConversationPreviewWire {
        ConversationPreviewWire::Unconfirmed {
            source: "Fake Slack".into(),
            scope_label: "Thread started 2025-11-10 09:12 UTC".into(),
            collected_at_micros: 1_793_523_700_000_000,
            reason: reason.into(),
        }
    }

    fn sources() -> Vec<ConversationSourceWire> {
        vec![ConversationSourceWire {
            connection: "fake-slack".into(),
            label: "Fake Slack".into(),
            provider: "Slack".into(),
            channels: vec![CHANNEL.into()],
        }]
    }

    /// A draft for one thread of `C0ABCDEFGH`, with the preview it earned.
    fn ready() -> ConversationDraft {
        let mut draft = ConversationDraft::default();
        draft.apply(ConversationEdit::Source("fake-slack".into()));
        draft.apply(ConversationEdit::Channel(CHANNEL.into()));
        draft.apply(ConversationEdit::Unit("thread".into()));
        draft.apply(ConversationEdit::Link(LINK.into()));
        draft.apply(ConversationEdit::Title("Design thread".into()));
        draft.preview = Some(ConversationPreviewed {
            target: draft.target().unwrap(),
            result: fetched(),
        });
        draft
    }

    fn windowed() -> ConversationDraft {
        let mut draft = ready();
        draft.apply(ConversationEdit::Unit("window".into()));
        draft.apply(ConversationEdit::From("2025-11-10 09:00".into()));
        draft.apply(ConversationEdit::To("2025-11-10 11:00".into()));
        draft
    }

    #[test]
    fn the_browsers_sentences_are_the_servers() {
        for (msg, wire) in [
            (Msg::ConversationChooseSource, CONVERSATION_CHOOSE_SOURCE),
            (Msg::ConversationChooseChannel, CONVERSATION_CHOOSE_CHANNEL),
            (Msg::ConversationChooseUnit, CONVERSATION_CHOOSE_UNIT),
            (Msg::ConversationLinkInvalid, CONVERSATION_LINK_INVALID),
            (
                Msg::ConversationLinkOtherChannel,
                CONVERSATION_LINK_OTHER_CHANNEL,
            ),
            (Msg::ConversationLinkIsReply, CONVERSATION_LINK_IS_REPLY),
            (Msg::ConversationWindowFormat, CONVERSATION_WINDOW_FORMAT),
            (Msg::ConversationWindowOrder, CONVERSATION_WINDOW_ORDER),
            (Msg::ConversationDirectRefused, CONVERSATION_DIRECT_REFUSED),
            (
                Msg::ConversationAgreementNotice,
                CONVERSATION_AGREEMENT_NOTICE,
            ),
            (Msg::ConversationAgreementNote, CONVERSATION_AGREEMENT_NOTE),
        ] {
            assert_eq!(sentence(msg), wire);
        }
    }

    #[test]
    fn a_thread_link_is_judged_like_the_server_judges_it() {
        let reply = format!("{LINK}?thread_ts=1762765000.000100&cid={CHANNEL}");
        let same = format!("{LINK}?thread_ts=1762765920.000100&cid={CHANNEL}");
        for (raw, expected) in [
            (LINK, None),
            ("  1762765920.000100  ", None),
            (same.as_str(), None),
            ("", Some(Msg::ConversationLinkInvalid)),
            ("1762765920", Some(Msg::ConversationLinkInvalid)),
            ("not a link", Some(Msg::ConversationLinkInvalid)),
            (
                "https://x.test/archives/C0ABCDEFGH/1762765920000100",
                Some(Msg::ConversationLinkInvalid),
            ),
            (
                "https://x.test/archives/C0ABCDEFGH/p17627659200001",
                Some(Msg::ConversationLinkInvalid),
            ),
            (
                "https://x.test/archives/C0OTHERCHAN/p1762765920000100",
                Some(Msg::ConversationLinkOtherChannel),
            ),
            (reply.as_str(), Some(Msg::ConversationLinkIsReply)),
            // A broken workspace origin is judged before the channel.
            (
                "ftp://x.test/archives/C0OTHERCHAN/p1762765920000100",
                Some(Msg::ConversationLinkInvalid),
            ),
            (
                "https://x.test/team/archives/C0OTHERCHAN/p1762765920000100",
                Some(Msg::ConversationLinkInvalid),
            ),
            (
                "https://user@x.test/archives/C0OTHERCHAN/p1762765920000100",
                Some(Msg::ConversationLinkInvalid),
            ),
            ("1762765920.000100\n", Some(Msg::ConversationLinkInvalid)),
        ] {
            assert_eq!(link_problem(raw, CHANNEL), expected, "{raw:?}");
        }
    }

    #[test]
    fn a_time_window_is_judged_like_the_server_judges_it() {
        for (text, valid) in [
            ("2025-11-10 09:00", true),
            ("2024-02-29 23:59", true),
            ("2025-02-29 00:00", false),
            ("2025-13-01 00:00", false),
            ("2025-11-10 24:00", false),
            ("2025-11-10 09:60", false),
            ("2025-11-10T09:00", false),
            ("2025-11-10 9:00", false),
            ("1969-12-31 23:59", false),
            ("2025-11-10 09:00:00", false),
        ] {
            assert_eq!(minute_is_valid(text), valid, "{text}");
        }
        assert_eq!(
            window_minute(" 2025-11-10 09:00 "),
            Some("2025-11-10 09:00")
        );
        assert_eq!(window_minute("2025-11-10 09:00\n"), None);
        let mut draft = windowed();
        for (from, to, wire) in [
            (
                "2025-11-10 11:00",
                "2025-11-10 11:00",
                CONVERSATION_WINDOW_ORDER,
            ),
            (
                "2025-11-10 11:00",
                "2025-11-10 09:00",
                CONVERSATION_WINDOW_ORDER,
            ),
        ] {
            draft.apply(ConversationEdit::From(from.into()));
            draft.apply(ConversationEdit::To(to.into()));
            let found = draft.checked().unwrap_err();
            assert_eq!(
                sentence(found.message_of(ConversationField::To).cloned().unwrap()),
                wire
            );
        }
        draft.apply(ConversationEdit::From("yesterday".into()));
        draft.apply(ConversationEdit::To("".into()));
        let found = draft.checked().unwrap_err();
        for field in [ConversationField::From, ConversationField::To] {
            assert_eq!(
                sentence(found.message_of(field).cloned().unwrap()),
                CONVERSATION_WINDOW_FORMAT
            );
        }
        // Positive control: a window that ends later is fit to preview.
        draft.apply(ConversationEdit::From("2025-11-10 09:00".into()));
        draft.apply(ConversationEdit::To("2025-11-10 09:01".into()));
        assert!(draft.checked().is_ok());
    }

    #[test]
    fn a_preview_reports_every_problem_at_once_in_screen_order() {
        let found = ConversationDraft::default().checked().unwrap_err();
        assert_eq!(found.len(), 3);
        assert_eq!(
            found.first().map(|issue| issue.field),
            Some(ConversationField::Source),
            "the focus goes to the source"
        );
        for (field, wire) in [
            (ConversationField::Source, CONVERSATION_CHOOSE_SOURCE),
            (ConversationField::Channel, CONVERSATION_CHOOSE_CHANNEL),
            (ConversationField::Unit, CONVERSATION_CHOOSE_UNIT),
        ] {
            assert_eq!(sentence(found.message_of(field).cloned().unwrap()), wire);
        }
        // Once a unit is chosen its own fields are judged, and the other's are not.
        let mut draft = ConversationDraft::default();
        draft.apply(ConversationEdit::Unit("thread".into()));
        draft.apply(ConversationEdit::From("garbage".into()));
        let found = draft.checked().unwrap_err();
        assert_eq!(
            sentence(found.message_of(ConversationField::Link).cloned().unwrap()),
            CONVERSATION_LINK_INVALID
        );
        assert!(found.message_of(ConversationField::From).is_none());
        // An edit corrects the field's own problem only.
        let mut draft = ConversationDraft::default();
        let _ = begin_conversation_preview(&mut draft);
        assert_eq!(draft.issues.len(), 3);
        draft.apply(ConversationEdit::Channel(CHANNEL.into()));
        assert_eq!(draft.issues.len(), 2);
    }

    #[test]
    fn a_different_connection_channel_or_range_drops_the_preview_and_a_title_does_not() {
        let mut draft = ready();
        draft.preview_problem = Some(Msg::OnlinePreviewUnknown);
        draft.apply(ConversationEdit::Title("Another".into()));
        assert!(draft.preview.is_some(), "a title is not what was previewed");
        assert!(draft.preview_problem.is_some());
        // The same value typed again is still the preview's.
        draft.apply(ConversationEdit::Link(LINK.into()));
        assert!(draft.preview.is_some());
        // The other unit's text is not part of this thread.
        draft.apply(ConversationEdit::From("2025-11-10 09:00".into()));
        assert!(draft.preview.is_some());
        for edit in [
            ConversationEdit::Source("other".into()),
            ConversationEdit::Channel("C0OTHERCHAN".into()),
            ConversationEdit::Unit("window".into()),
            ConversationEdit::Link("1762765920.000200".into()),
        ] {
            let mut draft = ready();
            draft.preview_problem = Some(Msg::OnlinePreviewUnknown);
            draft.apply(edit.clone());
            assert!(draft.preview.is_none(), "{edit:?}");
            assert!(draft.preview_problem.is_none(), "{edit:?}");
        }
        let mut draft = windowed();
        draft.preview = Some(ConversationPreviewed {
            target: draft.target().unwrap(),
            result: fetched(),
        });
        for edit in [
            ConversationEdit::From("2025-11-10 08:00".into()),
            ConversationEdit::To("2025-11-10 12:00".into()),
        ] {
            let mut changed = draft.clone();
            changed.apply(edit.clone());
            assert!(changed.preview.is_none(), "{edit:?}");
        }
        // A new source has no channel of the old one's.
        let mut draft = ready();
        draft.apply(ConversationEdit::Source("other".into()));
        assert!(draft.channel.is_empty());
    }

    #[test]
    fn a_late_preview_of_changed_or_reset_fields_is_not_published() {
        let mut draft = ready();
        draft.preview = None;
        let ConversationPreviewStart::Go { target, attempt } =
            begin_conversation_preview(&mut draft)
        else {
            panic!("a preview starts");
        };
        assert!(draft.previewing);
        assert_eq!(
            begin_conversation_preview(&mut draft),
            ConversationPreviewStart::Busy,
            "one at a time"
        );
        draft.apply(ConversationEdit::Link("1762765920.000200".into()));
        assert!(finish_conversation_preview(
            &mut draft,
            attempt,
            target,
            Ok(fetched())
        ));
        assert!(!draft.previewing);
        assert!(draft.preview.is_none());
        // An answer of an attempt before a reset settles nothing.
        draft.apply(ConversationEdit::Link(LINK.into()));
        let ConversationPreviewStart::Go { target, attempt } =
            begin_conversation_preview(&mut draft)
        else {
            panic!("a preview starts");
        };
        draft.registered();
        assert!(!finish_conversation_preview(
            &mut draft,
            attempt,
            target,
            Ok(fetched())
        ));
        assert_eq!(draft.preview, None);
        assert!(!draft.previewing);
    }

    #[test]
    fn a_refused_preview_says_why_in_the_servers_words() {
        let mut draft = ready();
        draft.preview = None;
        let ConversationPreviewStart::Go { target, attempt } =
            begin_conversation_preview(&mut draft)
        else {
            panic!("a preview starts");
        };
        finish_conversation_preview(
            &mut draft,
            attempt,
            target,
            Err(crate::test_support::coded(
                MessageCodeWire::ConversationNotAllowed,
            )),
        );
        assert_eq!(
            draft.preview_problem,
            Some(Msg::Refused(Rejection::of(
                MessageCodeWire::ConversationNotAllowed
            )))
        );
        assert!(draft.preview.is_none());
        let ConversationPreviewStart::Go { target, attempt } =
            begin_conversation_preview(&mut draft)
        else {
            panic!("a preview starts");
        };
        let lost =
            ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()));
        finish_conversation_preview(&mut draft, attempt, target, Err(lost));
        assert_eq!(draft.preview_problem, Some(Msg::OnlinePreviewUnknown));
    }

    #[test]
    fn the_request_is_made_from_the_preview_and_keeps_its_identity_while_the_input_is_the_same() {
        let draft = ready();
        let request = draft.register_candidate(TOPIC).unwrap();
        assert_eq!(request.connection, "fake-slack");
        assert_eq!(request.channel, CHANNEL);
        assert_eq!(
            request.unit,
            ConversationUnitWire::Thread { link: LINK.into() }
        );
        assert_eq!(request.title, "Design thread");
        assert_eq!(
            request.expectation,
            OnlineExpectationWire::Fetched {
                sha256: "0".repeat(64)
            },
            "the conversation the member saw"
        );
        // A conversation that could not be read is registered as unconfirmed.
        let mut other = windowed();
        other.preview = Some(ConversationPreviewed {
            target: other.target().unwrap(),
            result: unconfirmed("The source is unavailable"),
        });
        let request = other.register_candidate(TOPIC).unwrap();
        assert_eq!(request.expectation, OnlineExpectationWire::Unconfirmed);
        assert_eq!(
            request.unit,
            ConversationUnitWire::Window {
                from_utc: "2025-11-10 09:00".into(),
                to_utc: "2025-11-10 11:00".into(),
            }
        );

        let mut retry = Retry::<ConversationRegisterWire>::new();
        let first = retry
            .submit(0, |_| draft.register_candidate(TOPIC).unwrap())
            .unwrap();
        retry.failed(&Failure::Unknown);
        // Unknown outcome: only the recovery sends, with the exact request.
        assert_eq!(
            retry.submit(0, |_| draft.register_candidate(TOPIC).unwrap()),
            None
        );
        assert_eq!(retry.recover(), Some(first.clone()));
        // A refusal that recorded nothing keeps the identity for the same
        // request and a changed title is a new command.
        retry.failed(&Failure::Rejected(Rejection::of(MessageCodeWire::Denied)));
        let same = retry
            .submit(0, |_| draft.register_candidate(TOPIC).unwrap())
            .unwrap();
        assert_eq!(same.command_id, first.command_id);
        retry.failed(&Failure::Rejected(Rejection::of(MessageCodeWire::Denied)));
        let mut retitled = ready();
        retitled.apply(ConversationEdit::Title("Another".into()));
        let changed = retry
            .submit(0, |_| retitled.register_candidate(TOPIC).unwrap())
            .unwrap();
        assert_ne!(changed.command_id, first.command_id);
        // A reload keeps an unknown request and forgets a conflicted one.
        retry.failed(&Failure::Unknown);
        retry.reloaded();
        assert_eq!(retry.recover(), Some(changed));
        retry.failed(&Failure::Conflict);
        retry.reloaded();
        assert!(retry.request.is_none());
    }

    #[test]
    fn registering_needs_a_preview_a_title_and_a_conversation_that_may_be_imported() {
        let mut draft = ready();
        draft.apply(ConversationEdit::Title("  ".into()));
        let found = draft.register_candidate(TOPIC).unwrap_err();
        assert_eq!(
            sentence(found.message_of(ConversationField::Title).cloned().unwrap()),
            ONLINE_TITLE_EMPTY
        );
        draft.apply(ConversationEdit::Title(
            "a".repeat(ONLINE_TITLE_MAX_CHARS + 1),
        ));
        assert_eq!(
            sentence(
                draft
                    .register_candidate(TOPIC)
                    .unwrap_err()
                    .message_of(ConversationField::Title)
                    .cloned()
                    .unwrap()
            ),
            ONLINE_TITLE_TOO_LONG
        );
        let mut empty = ConversationDraft::default();
        empty.apply(ConversationEdit::Title("Thread".into()));
        assert!(empty.register_candidate(TOPIC).is_err());
        // A direct message is refused, not registered as unconfirmed.
        let mut direct = ready();
        direct.preview = Some(ConversationPreviewed {
            target: direct.target().unwrap(),
            result: unconfirmed(crate::machine_text::CONVERSATION_DIRECT_REASON),
        });
        let found = direct.register_candidate(TOPIC).unwrap_err();
        assert_eq!(
            sentence(
                found
                    .message_of(ConversationField::Source)
                    .cloned()
                    .unwrap()
            ),
            CONVERSATION_DIRECT_REFUSED
        );
    }

    #[test]
    fn a_confirmed_registration_leaves_an_empty_draft_that_ignores_earlier_answers() {
        let mut draft = ready();
        draft.previewing = true;
        let before = draft.attempt;
        draft.registered();
        assert_eq!(
            draft,
            ConversationDraft {
                attempt: before + 1,
                ..ConversationDraft::default()
            }
        );
    }

    #[test]
    fn only_entered_input_is_held() {
        assert!(!ConversationDraft::default().holds_input());
        let mut draft = ConversationDraft::default();
        draft.apply(ConversationEdit::Unit("window".into()));
        assert!(draft.holds_input());
        let mut draft = ConversationDraft::default();
        draft.apply(ConversationEdit::Title("t".into()));
        assert!(draft.holds_input());
        assert!(ready().holds_input());
        let mut done = ready();
        done.registered();
        assert!(!done.holds_input());
    }

    #[test]
    fn a_preview_the_refreshed_sources_no_longer_permit_is_not_shown() {
        let shown = ready().preview.unwrap();
        assert!(preview_permitted(&sources(), &shown));
        let mut revoked = sources();
        revoked[0].channels = vec!["C0OTHERCHAN".into()];
        assert!(!preview_permitted(&revoked, &shown));
        let mut gone = sources();
        gone[0].connection = "another".into();
        assert!(!preview_permitted(&gone, &shown));
        assert!(!preview_permitted(&[], &shown));
    }

    #[derive(Clone, PartialEq)]
    struct ViewShown {
        draft: ConversationDraft,
        sources: Vec<ConversationSourceWire>,
        locale: UiLocale,
    }

    #[component]
    fn ViewHarness(shown: ViewShown) -> Element {
        use_context_provider(|| shown.locale);
        rsx! {
            ConversationFormView {
                base: "register-material",
                draft: shown.draft.clone(),
                sources: shown.sources.clone(),
                busy: false,
            }
        }
    }

    fn render(
        draft: ConversationDraft,
        sources: Vec<ConversationSourceWire>,
        locale: UiLocale,
    ) -> String {
        let mut vdom = VirtualDom::new_with_props(
            ViewHarness,
            ViewHarnessProps {
                shown: ViewShown {
                    draft,
                    sources,
                    locale,
                },
            },
        );
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn the_preview_action_is_the_forms_only_submit() {
        for html in [
            render(ConversationDraft::default(), sources(), UiLocale::En),
            render(ready(), sources(), UiLocale::En),
        ] {
            let at = html
                .find("id=\"register-material-conversation-preview\"")
                .unwrap_or_else(|| panic!("{html}"));
            let start = html[..at].rfind("<button").expect("a button");
            let end = at + html[at..].find('>').expect("its tag ends");
            assert!(html[start..end].contains("type=\"submit\""), "{html}");
            assert_eq!(
                html.matches("type=\"submit\"").count(),
                1,
                "registering is a deliberate click, never what Enter does: {html}"
            );
        }
    }

    #[test]
    fn the_branch_names_its_controls_and_says_when_nothing_is_allowed() {
        let html = render(ConversationDraft::default(), sources(), UiLocale::En);
        for label in ["Conversation source", "Channel", "Material title"] {
            assert!(
                html.contains(&format!("{label}</label>")),
                "{label}: {html}"
            );
        }
        for text in [
            "What to import",
            "One thread",
            "A time window",
            "Preview conversation",
            "A conversation is fetched from an allowed Slack channel when you preview it and again when you register it. Only you can see it until you share it. It is never sent to the AI or shared externally.",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        assert!(
            !html.contains("Thread link"),
            "a range's fields are drawn once it is chosen: {html}"
        );
        assert!(
            !html.contains("data-component=\"conversation-preview\""),
            "no preview before one is made: {html}"
        );
        let empty = render(ConversationDraft::default(), vec![], UiLocale::En);
        assert!(
            empty.contains("No conversations are allowed for this topic. A sharing administrator can allow channels."),
            "{empty}"
        );
        assert!(!empty.contains("Preview conversation"), "{empty}");
        // The unit chosen draws its own fields.
        let thread = render(ready(), sources(), UiLocale::En);
        // A channel is offered once its source is chosen.
        assert!(!html.contains("Channel C0ABCDEFGH"), "{html}");
        assert!(thread.contains("Channel C0ABCDEFGH"), "{thread}");
        assert!(thread.contains("Thread link</label>"), "{thread}");
        assert!(
            thread.contains("Paste the link to the first message of the thread."),
            "{thread}"
        );
        assert!(!thread.contains("From (UTC"), "{thread}");
        let window = render(windowed(), sources(), UiLocale::En);
        for label in ["From (UTC, YYYY-MM-DD HH:MM)", "To (UTC, YYYY-MM-DD HH:MM)"] {
            assert!(window.contains(&format!("{label}</label>")), "{window}");
        }
        assert!(!window.contains("Thread link"), "{window}");
    }

    #[test]
    fn a_fetched_preview_says_what_will_be_stored_and_that_agreement_is_not_team_agreement() {
        let html = render(ready(), sources(), UiLocale::En);
        assert!(
            html.contains("data-component=\"conversation-preview\""),
            "{html}"
        );
        for line in [
            "Source: Fake Slack",
            "Channel: #design",
            "Source boundary: Private channel",
            "Conversation scope: Thread started 2025-11-10 09:12 UTC",
            "Collected at: ",
            "4 messages from 3 speakers, ",
            "Version: content digest",
            &format!("SHA-256: {}", "0".repeat(64)),
            "Slack member IDs, email addresses, reactions and files are not stored.",
            CONVERSATION_AGREEMENT_NOTICE,
            CONVERSATION_AGREEMENT_NOTE,
            "Slack conversation in #design",
        ] {
            assert!(html.contains(line), "{line}: {html}");
        }
        assert!(
            html.contains("id=\"register-material-conversation-register\""),
            "{html}"
        );
        assert!(html.contains("Register conversation"), "{html}");
        assert!(!html.contains("Register as unconfirmed"), "{html}");
        // The text is shown as written, never rendered.
        assert!(
            html.contains("<pre class=\"source-record__body\">"),
            "{html}"
        );
    }

    #[test]
    fn an_unconfirmed_preview_assumes_private_and_offers_only_the_unconfirmed_registration() {
        let mut draft = ready();
        draft.preview = Some(ConversationPreviewed {
            target: draft.target().unwrap(),
            result: unconfirmed("The source is unavailable"),
        });
        let html = render(draft, sources(), UiLocale::En);
        for line in [
            "Could not fetch: The source is unavailable.",
            "Source boundary: Private channel (assumed: the source could not be read)",
            "Conversation scope: Thread started 2025-11-10 09:12 UTC",
            "Register as unconfirmed",
            "The material is marked unconfirmed and is never offered as evidence or AI context.",
        ] {
            assert!(html.contains(line), "{line}: {html}");
        }
        // The statement is about the conversation, not about what was read.
        for line in [CONVERSATION_AGREEMENT_NOTICE, CONVERSATION_AGREEMENT_NOTE] {
            assert!(html.contains(line), "{line}: {html}");
        }
        assert!(!html.contains("Register conversation"), "{html}");
        assert!(!html.contains("SHA-256"), "{html}");
        assert!(!html.contains("messages from"), "{html}");
    }

    #[test]
    fn a_direct_message_is_refused_and_has_no_unconfirmed_registration() {
        let mut draft = ready();
        draft.preview = Some(ConversationPreviewed {
            target: draft.target().unwrap(),
            result: unconfirmed(crate::machine_text::CONVERSATION_DIRECT_REASON),
        });
        let html = render(draft, sources(), UiLocale::En);
        assert!(
            html.contains("Could not fetch: The conversation is a direct message."),
            "{html}"
        );
        assert!(
            html.contains("Direct messages and group direct messages cannot be imported."),
            "{html}"
        );
        assert!(!html.contains("Register as unconfirmed"), "{html}");
        assert!(!html.contains("Register conversation"), "{html}");
        assert!(
            !html.contains("register-material-conversation-register"),
            "{html}"
        );
    }

    #[test]
    fn a_preview_for_a_channel_the_sources_no_longer_list_is_not_shown() {
        let mut revoked = sources();
        revoked[0].channels = vec!["C0OTHERCHAN".into()];
        let html = render(ready(), revoked, UiLocale::En);
        assert!(
            !html.contains("data-component=\"conversation-preview\""),
            "{html}"
        );
        assert!(!html.contains("Register conversation"), "{html}");
    }

    #[test]
    fn the_branch_and_its_preview_are_korean_in_the_korean_locale() {
        let html = render(ready(), sources(), UiLocale::Ko);
        for text in [
            "대화 출처",
            "채널 C0ABCDEFGH",
            "가져올 범위",
            "스레드 하나",
            "대화 미리보기",
            "대화 범위: ",
            "발화자 3명의 메시지 4개",
            "메시지 속 동의는 팀의 합의가 아닙니다",
            "대화 등록",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        for english in [
            "Conversation scope",
            "Agreement in a message",
            "Register conversation",
            "messages from",
        ] {
            assert!(!html.contains(english), "{english}: {html}");
        }
        let problems = ConversationDraft {
            issues: ConversationDraft::default().checked().unwrap_err(),
            ..ConversationDraft::default()
        };
        let html = render(problems, sources(), UiLocale::Ko);
        assert!(html.contains("대화 출처를 고르세요."), "{html}");
        assert!(html.contains("허용된 채널을 고르세요."), "{html}");
        assert!(html.contains("가져올 범위를 고르세요."), "{html}");
    }

    #[test]
    fn the_problems_are_drawn_on_their_fields() {
        let draft = ConversationDraft {
            issues: ConversationDraft::default().checked().unwrap_err(),
            ..ConversationDraft::default()
        };
        let html = render(draft, sources(), UiLocale::En);
        for (id, text) in [
            (
                "register-material-conversation-source",
                CONVERSATION_CHOOSE_SOURCE,
            ),
            (
                "register-material-conversation-channel",
                CONVERSATION_CHOOSE_CHANNEL,
            ),
            (
                "register-material-conversation-unit",
                CONVERSATION_CHOOSE_UNIT,
            ),
        ] {
            assert!(html.contains(&format!("id=\"{id}-error\"")), "{id}: {html}");
            assert!(html.contains(text), "{text}: {html}");
        }
    }

    fn material(issue: Option<&str>) -> OnlineMaterialWire {
        OnlineMaterialWire {
            source: "Fake Slack".into(),
            boundary: "Private channel".into(),
            collected_at_micros: 1_793_523_700_000_000,
            version_kind: None,
            sha256: None,
            issue: issue.map(str::to_owned),
            can_import_again: false,
            scope_revoked: false,
            can_refresh: false,
            newer: None,
            access_restored: Vec::new(),
            git: None,
            conversation: Some(ConversationMaterialWire {
                provider: "Slack".into(),
                unit: ConversationUnitKindWire::Thread,
                scope_label: "Thread started 2025-11-10 09:12 UTC".into(),
                messages: if issue.is_some() { 0 } else { 4 },
                speakers: if issue.is_some() { 0 } else { 3 },
            }),
        }
    }

    #[component]
    fn Lines(online: OnlineMaterialWire, locale: UiLocale) -> Element {
        use_context_provider(|| locale);
        let t = use_text();
        let conversation = online.conversation.clone().unwrap();
        rsx! {
            p { {t.get(boundary_msg(&online)).into_owned()} }
            {record_lines(t, &conversation, online.issue.is_some())}
            {agreement_lines(t)}
        }
    }

    fn render_lines(online: OnlineMaterialWire, locale: UiLocale) -> String {
        let mut vdom = VirtualDom::new_with_props(Lines, LinesProps { online, locale });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn the_record_lines_follow_what_was_registered_and_carry_no_provider_identifier() {
        let html = render_lines(material(None), UiLocale::En);
        for line in [
            "Source boundary: Private channel",
            "Conversation scope: Thread started 2025-11-10 09:12 UTC",
            "4 messages from 3 speakers",
            CONVERSATION_AGREEMENT_NOTICE,
            CONVERSATION_AGREEMENT_NOTE,
        ] {
            assert!(html.contains(line), "{line}: {html}");
        }
        assert!(!html.contains("assumed"), "{html}");
        // Unconfirmed: nothing was read, so no counts, and the boundary is an assumption.
        let html = render_lines(material(Some("The source is unavailable")), UiLocale::En);
        assert!(
            html.contains(
                "Source boundary: Private channel (assumed: the source could not be read)"
            ),
            "{html}"
        );
        assert!(!html.contains("messages from"), "{html}");
        assert!(html.contains(CONVERSATION_AGREEMENT_NOTICE), "{html}");
        // Singular counts read as singular.
        let mut one = material(None);
        if let Some(conversation) = &mut one.conversation {
            conversation.messages = 1;
            conversation.speakers = 1;
        }
        assert!(render_lines(one, UiLocale::En).contains("1 message from 1 speaker"),);
        for html in [
            render_lines(material(None), UiLocale::En),
            render_lines(material(None), UiLocale::Ko),
        ] {
            assert!(!html.contains("<a "), "no link is rendered: {html}");
            assert!(!html.contains("@U0"), "{html}");
        }
    }

    #[test]
    fn the_record_lines_read_in_korean() {
        let html = render_lines(material(None), UiLocale::Ko);
        for line in [
            "출처 범위: Private channel",
            "대화 범위: Thread started 2025-11-10 09:12 UTC",
            "발화자 3명의 메시지 4개",
            "메시지 속 동의는 팀의 합의가 아닙니다",
        ] {
            assert!(html.contains(line), "{line}: {html}");
        }
        let html = render_lines(material(Some("x")), UiLocale::Ko);
        assert!(html.contains("가정: 원본을 읽지 못했습니다"), "{html}");
    }
}
