//! The forms that change what the topic's materials say (S-05), on the shared
//! form behaviour: registering a material from a file (Markdown, PDF, DOCX or
//! an image), from an offline record or from an online source (the last in
//! `online_material.rs`), registering a new version, withdrawing a material and
//! reporting its original location unavailable.
//!
//! Every problem the input alone decides is shown at once in field order with
//! the server's sentence, the first one takes the focus, and a branch of the
//! registration (file, offline record, online) draws, checks and sends only the
//! fields it takes. A chosen original is uploaded once, after the checks and
//! before the request; the member's draft (the chosen file, the reference the
//! upload returned) belongs to the topic frame, so it stays through a move
//! between the topic's screens.

use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::workbench::{
    MaterialAttachmentWire, MaterialWire, OfflineRecordWire, TopicWorkbenchWire,
    WorkbenchActionWire, WorkbenchCommandWire,
};

use crate::claim_form::optional;
use crate::context_header::TopicContext;
use crate::controls::{
    ActionControl, ActionKind, ChoiceGroup, FeedbackMessage, FileControl, InputControl,
    RadioOption, SelectControl, Tone,
};
use crate::form::{
    action_offered, record_anchor, use_form, use_form_store, workbench_request, FormDisclosure,
    FormDisclosureView, FormShell, FormSpec, FormStatus, FormStore, Issue, Issues, PendingUpload,
};
use crate::i18n::{use_text, Msg};
use crate::materials::OriginalKind;
use crate::permission_panel::{PanelRow, PermissionPanel};
use crate::refusal::Rejection;
use crate::topic_frame::TopicFrameState;
use crate::workbench::{date_micros, server_field_name, ACCEPT_MARKDOWN};

// ── The file a member picked ─────────────────────────────────────────────

/// A file that passed the checks the browser can make: a Markdown text, or an
/// original (PDF, DOCX or image) that still has to be uploaded.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Picked {
    Markdown {
        filename: String,
        body: String,
    },
    Original {
        filename: String,
        kind: OriginalKind,
        bytes: Rc<[u8]>,
    },
}

impl Picked {
    fn filename(&self) -> &str {
        match self {
            Picked::Markdown { filename, .. } | Picked::Original { filename, .. } => filename,
        }
    }

    fn kind(&self) -> Option<OriginalKind> {
        match self {
            Picked::Markdown { .. } => None,
            Picked::Original { kind, .. } => Some(*kind),
        }
    }
}

/// What a form accepts a file of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Expect {
    /// A registration: Markdown or any original, by the file's extension.
    Any,
    /// A new version of a Markdown material.
    Markdown,
    /// A new version of an original keeps the material's channel.
    Original(OriginalKind),
    /// A corrected offline record may carry an original of any channel.
    Originals,
}

/// What the name of a picked file settles: the channel it is an original of
/// (`None` for Markdown), or why it cannot be taken.
pub(crate) fn pick_name(name: &str, expect: Expect) -> Result<Option<OriginalKind>, Msg> {
    let named = OriginalKind::of_filename(name);
    match expect {
        Expect::Any => {
            if named.is_none() && !name.to_ascii_lowercase().ends_with(".md") {
                return Err(Msg::OnlyRegistrationFiles);
            }
            Ok(named)
        }
        Expect::Original(wanted) => {
            if named == Some(wanted) {
                Ok(Some(wanted))
            } else {
                Err(wanted.only())
            }
        }
        Expect::Originals => named.map(Some).ok_or(Msg::OnlyOriginalFiles),
        Expect::Markdown => {
            if name.to_ascii_lowercase().ends_with(".md") {
                Ok(None)
            } else {
                Err(Msg::OnlyMarkdownFiles)
            }
        }
    }
}

/// What the bytes of a picked file settle, after its name did: an original
/// shows the signature of its channel (the server checks again), a Markdown
/// file is non-empty UTF-8.
pub(crate) fn pick_bytes(
    name: &str,
    channel: Option<OriginalKind>,
    bytes: &[u8],
) -> Result<Picked, Msg> {
    if let Some(kind) = channel {
        if !kind.matches(name, bytes) {
            return Err(kind.mismatch());
        }
        return Ok(Picked::Original {
            filename: name.to_owned(),
            kind,
            bytes: Rc::from(bytes),
        });
    }
    let body = std::str::from_utf8(bytes).map_err(|_| Msg::FileNotUtf8)?;
    if body.trim().is_empty() {
        return Err(Msg::MarkdownEmpty);
    }
    Ok(Picked::Markdown {
        filename: name.to_owned(),
        body: body.to_owned(),
    })
}

/// Reads a picked file and judges it.
async fn read_pick(file: dioxus::html::FileData, expect: Expect) -> Result<Picked, Msg> {
    let name = file.name();
    let channel = pick_name(&name, expect)?;
    let bytes = file.read_bytes().await.map_err(|_| Msg::FileUnreadable)?;
    pick_bytes(&name, channel, &bytes)
}

/// The file part of a draft: what was picked (or why it cannot be taken), the
/// reference its upload returned, and the counters that drop a late read and
/// empty the file control.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct FilePart {
    pub(crate) picked: Option<Picked>,
    /// Why the picked file cannot be taken, on the file's field at once.
    pub(crate) problem: Option<Msg>,
    pub(crate) reading: bool,
    /// Which pick a read answers; a later pick makes an earlier read stale.
    pub(crate) pick: u64,
    pub(crate) attachment: Option<MaterialAttachmentWire>,
    /// Changed to empty the file control, which cannot be set.
    pub(crate) control: u64,
}

impl FilePart {
    fn picking(&mut self) {
        self.cleared();
        self.reading = true;
    }

    fn cleared(&mut self) {
        self.picked = None;
        self.problem = None;
        self.attachment = None;
        self.reading = false;
        self.pick += 1;
    }

    /// The file's branch is left: nothing chosen stays, and the control is
    /// emptied the next time it is drawn.
    fn dropped(&mut self) {
        self.cleared();
        self.control += 1;
    }

    fn answered(&mut self, pick: u64, result: Result<Picked, Msg>) {
        if pick != self.pick {
            return;
        }
        self.reading = false;
        match result {
            Ok(picked) => self.picked = Some(picked),
            Err(problem) => self.problem = Some(problem),
        }
    }

    /// What is wrong with the file field: the pick's refusal, a read still
    /// under way, or no file at all (`required`).
    fn problem_with(&self, required: Msg) -> Option<Msg> {
        self.problem
            .clone()
            .or_else(|| self.reading.then_some(Msg::ReadingFile))
            .or_else(|| self.picked.is_none().then_some(required))
    }

    fn is_image(&self) -> bool {
        self.picked.as_ref().and_then(Picked::kind) == Some(OriginalKind::Image)
    }

    fn filename(&self) -> String {
        self.picked
            .as_ref()
            .map(|picked| picked.filename().to_owned())
            .unwrap_or_default()
    }

    fn body(&self) -> String {
        match &self.picked {
            Some(Picked::Markdown { body, .. }) => body.clone(),
            _ => String::new(),
        }
    }

    /// The original that still has to be uploaded.
    fn upload(&self) -> Option<PendingUpload> {
        match (&self.picked, &self.attachment) {
            (
                Some(Picked::Original {
                    filename, bytes, ..
                }),
                None,
            ) => Some(PendingUpload {
                filename: filename.clone(),
                bytes: bytes.clone(),
                target_material_id: None,
            }),
            _ => None,
        }
    }
}

/// The offline record kinds a registration offers, as the wire names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OfflineKind {
    /// A direct quote of the record and, optionally, the recorder's interpretation.
    Record,
    /// Only the recorder's interpretation; never evidence.
    Explanation,
    /// No record exists, only why; never evidence.
    Missing,
}

impl OfflineKind {
    pub(crate) const ALL: [Self; 3] = [Self::Record, Self::Explanation, Self::Missing];

    pub(crate) fn of_wire(kind: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|candidate| candidate.wire() == kind)
    }

    /// The kind a material read names (`OfflineMaterialWire::kind`) of a
    /// record that can be corrected: a missing record never is.
    pub(crate) fn correctable_of_label(label: &str) -> Option<Self> {
        match label {
            crate::machine_text::OFFLINE_LABEL_RECORD => Some(Self::Record),
            crate::machine_text::OFFLINE_LABEL_EXPLANATION => Some(Self::Explanation),
            _ => None,
        }
    }

    pub(crate) fn wire(self) -> &'static str {
        match self {
            Self::Record => crate::machine_text::OFFLINE_KIND_RECORD,
            Self::Explanation => crate::machine_text::OFFLINE_KIND_EXPLANATION,
            Self::Missing => crate::machine_text::OFFLINE_KIND_MISSING,
        }
    }

    /// The choice's label, as S-05 names the kind.
    pub(crate) fn label(self) -> Msg {
        match self {
            Self::Record => Msg::OfflineKindRecord,
            Self::Explanation => Msg::OfflineKindExplanation,
            Self::Missing => Msg::OfflineKindMissing,
        }
    }

    fn takes_quote(self) -> bool {
        self == Self::Record
    }

    fn takes_interpretation(self) -> bool {
        self != Self::Missing
    }

    fn takes_reason(self) -> bool {
        self == Self::Missing
    }
}

/// Which input a registration takes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum InputKind {
    #[default]
    File,
    Offline,
    Online,
    Git,
    Conversation,
}

impl InputKind {
    pub(crate) fn token(self) -> &'static str {
        match self {
            Self::File => crate::machine_text::FILE_INPUT,
            Self::Offline => crate::machine_text::OFFLINE_INPUT,
            Self::Online => crate::machine_text::ONLINE_INPUT,
            Self::Git => crate::machine_text::GIT_INPUT,
            Self::Conversation => crate::machine_text::CONVERSATION_INPUT,
        }
    }

    fn slug(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Offline => "offline",
            Self::Online => "online",
            Self::Git => "git",
            Self::Conversation => "conversation",
        }
    }

    pub(crate) fn label(self) -> Msg {
        match self {
            Self::File => Msg::InputFile,
            Self::Offline => Msg::ChannelOffline,
            Self::Online => Msg::ChannelOnline,
            Self::Git => Msg::ChannelGit,
            Self::Conversation => Msg::ChannelConversation,
        }
    }

    /// Whether the branch is drawn by a connector (its own title, preview and
    /// register action), not by this form's fields.
    pub(crate) fn is_connector(self) -> bool {
        matches!(self, Self::Online | Self::Git | Self::Conversation)
    }
}

// ── Register a material (a file or an offline record) ────────────────────

/// The fields of the registration; the declaration order is the screen order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum RegisterField {
    Input,
    Title,
    File,
    Interpretation,
    Position,
    OfflineKind,
    Context,
    Quote,
    RecorderInterpretation,
    MissingReason,
    Audience,
    OriginalLocation,
    OriginalVersion,
    AuthoredOn,
}

impl RegisterField {
    fn slug(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Title => "title",
            Self::File => "file",
            Self::Interpretation => "interpretation",
            Self::Position => "position",
            Self::OfflineKind => "offline-kind",
            Self::Context => "context",
            Self::Quote => "quote",
            Self::RecorderInterpretation => "recorder-interpretation",
            Self::MissingReason => "missing-reason",
            Self::Audience => "audience",
            Self::OriginalLocation => "original-location",
            Self::OriginalVersion => "original-version",
            Self::AuthoredOn => "authored-on",
        }
    }

    /// The field a server field name stands for.
    fn from_server_name(name: &str) -> Option<Self> {
        match name {
            crate::machine_text::MATERIAL_INPUT => Some(Self::Input),
            crate::machine_text::MATERIAL_TITLE => Some(Self::Title),
            crate::machine_text::MATERIAL_FILE | crate::machine_text::MARKDOWN_FILE => {
                Some(Self::File)
            }
            crate::machine_text::INTERPRETATION => Some(Self::Interpretation),
            crate::machine_text::POSITION => Some(Self::Position),
            crate::machine_text::OFFLINE_KIND => Some(Self::OfflineKind),
            crate::machine_text::PARTICIPATION_CONTEXT => Some(Self::Context),
            crate::machine_text::DIRECT_QUOTE => Some(Self::Quote),
            crate::machine_text::RECORDER_INTERPRETATION => Some(Self::RecorderInterpretation),
            crate::machine_text::MISSING_REASON => Some(Self::MissingReason),
            crate::machine_text::AUDIENCE => Some(Self::Audience),
            _ => None,
        }
    }
}

/// What has been entered. A branch the registration is not on keeps its text
/// (it comes back when the branch does) but is neither checked nor sent.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct RegisterDraft {
    pub(crate) input: InputKind,
    pub(crate) title: String,
    pub(crate) file: FilePart,
    pub(crate) interpretation: String,
    pub(crate) position: String,
    pub(crate) offline_kind: Option<OfflineKind>,
    pub(crate) context: String,
    pub(crate) quote: String,
    pub(crate) recorder_interpretation: String,
    pub(crate) missing_reason: String,
    /// `None` until the member chooses, so the sharing default may fill it;
    /// `Some("")` is an explicit return to "choose explicitly".
    pub(crate) audience: Option<String>,
    pub(crate) original_location: String,
    pub(crate) original_version: String,
    pub(crate) authored_on: String,
}

impl RegisterDraft {
    /// Whether the field is drawn, checked and sent: the one predicate the
    /// form's rendering, rules and request all use.
    pub(crate) fn applies(&self, field: RegisterField) -> bool {
        let file = self.input == InputKind::File;
        let offline = self.input == InputKind::Offline;
        let kind = self.offline_kind;
        match field {
            RegisterField::Input => true,
            RegisterField::Title
            | RegisterField::Audience
            | RegisterField::OriginalLocation
            | RegisterField::OriginalVersion
            | RegisterField::AuthoredOn => !self.input.is_connector(),
            RegisterField::File => file,
            RegisterField::Interpretation | RegisterField::Position => file && self.file.is_image(),
            RegisterField::OfflineKind | RegisterField::Context => offline,
            RegisterField::Quote => offline && kind.is_some_and(OfflineKind::takes_quote),
            RegisterField::RecorderInterpretation => {
                offline && kind.is_some_and(OfflineKind::takes_interpretation)
            }
            RegisterField::MissingReason => offline && kind.is_some_and(OfflineKind::takes_reason),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RegisterEdit {
    Input(InputKind),
    Title(String),
    /// A file was chosen and is being read.
    Picking,
    /// The file control was emptied.
    Cleared,
    /// The read for pick `pick` ended.
    Picked {
        pick: u64,
        result: Result<Picked, Msg>,
    },
    Interpretation(String),
    Position(String),
    OfflineKind(Option<OfflineKind>),
    Context(String),
    Quote(String),
    RecorderInterpretation(String),
    MissingReason(String),
    Audience(String),
    /// The sharing default, taken only while the member has not chosen.
    AudienceDefault(String),
    OriginalLocation(String),
    OriginalVersion(String),
    AuthoredOn(String),
}

/// The offline record a registration sends: only the fields its kind takes;
/// a direct record's blank interpretation is absent.
pub(crate) fn offline_record(kind: OfflineKind, draft: &RegisterDraft) -> OfflineRecordWire {
    OfflineRecordWire {
        kind: kind.wire().into(),
        participation_context: draft.context.clone(),
        quote: kind.takes_quote().then(|| draft.quote.clone()),
        interpretation: match kind {
            OfflineKind::Record => optional(&draft.recorder_interpretation),
            OfflineKind::Explanation => Some(draft.recorder_interpretation.clone()),
            OfflineKind::Missing => None,
        },
        reason: kind.takes_reason().then(|| draft.missing_reason.clone()),
    }
}

/// Every problem of a registration the input alone decides, none stopping the
/// others.
pub(crate) fn register_validate(draft: &RegisterDraft) -> Issues<RegisterField> {
    let mut issues = Vec::new();
    let mut add = |field, message| issues.push(Issue { field, message });
    let blank = |text: &str| text.trim().is_empty();
    if draft.applies(RegisterField::Title) && blank(&draft.title) {
        add(RegisterField::Title, Msg::MaterialTitleRequired);
    }
    if draft.applies(RegisterField::File) {
        if let Some(problem) = draft.file.problem_with(Msg::ChooseRegistrationFile) {
            add(RegisterField::File, problem);
        }
    }
    if draft.applies(RegisterField::Interpretation) && blank(&draft.interpretation) {
        add(RegisterField::Interpretation, Msg::InterpretationRequired);
    }
    if draft.applies(RegisterField::Position) && blank(&draft.position) {
        add(RegisterField::Position, Msg::InterpretationRequired);
    }
    if draft.applies(RegisterField::OfflineKind) && draft.offline_kind.is_none() {
        add(RegisterField::OfflineKind, Msg::OfflineKindRequired);
    }
    if draft.applies(RegisterField::Context) && blank(&draft.context) {
        add(RegisterField::Context, Msg::ContextRequired);
    }
    if draft.applies(RegisterField::Quote) && blank(&draft.quote) {
        add(RegisterField::Quote, Msg::QuoteRequired);
    }
    if draft.applies(RegisterField::RecorderInterpretation)
        && draft.offline_kind == Some(OfflineKind::Explanation)
        && blank(&draft.recorder_interpretation)
    {
        add(
            RegisterField::RecorderInterpretation,
            Msg::RecorderInterpretationRequired,
        );
    }
    if draft.applies(RegisterField::MissingReason) && blank(&draft.missing_reason) {
        add(RegisterField::MissingReason, Msg::MissingReasonRequired);
    }
    if draft.applies(RegisterField::Audience) && draft.audience.as_deref().is_none_or(blank) {
        add(RegisterField::Audience, Msg::AudienceRequired);
    }
    if draft.applies(RegisterField::AuthoredOn)
        && optional(&draft.authored_on).is_some_and(|date| date_micros(&date).is_none())
    {
        add(RegisterField::AuthoredOn, Msg::AuthoredOnInvalid);
    }
    Issues::new(issues)
}

/// The registration of a file or an offline record. Online material is the
/// other branch of the same form, on its own spec (`online_material.rs`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RegisterSpec;

impl RegisterSpec {
    /// Whether a server field name is one this draft draws.
    fn renders(draft: &RegisterDraft, name: &str) -> bool {
        RegisterField::from_server_name(name).is_some_and(|field| draft.applies(field))
    }
}

impl FormSpec for RegisterSpec {
    type Draft = RegisterDraft;
    type Field = RegisterField;
    type Edit = RegisterEdit;
    type Ctx = ();
    type Request = WorkbenchCommandWire;
    const FOLLOWS_READ: bool = false;

    fn initial(_: &()) -> RegisterDraft {
        RegisterDraft::default()
    }

    fn apply(draft: &mut RegisterDraft, edit: RegisterEdit) -> RegisterField {
        match edit {
            RegisterEdit::Input(input) => {
                // An offline or online record takes no file: any chosen or
                // uploaded original is dropped.
                if input != InputKind::File {
                    draft.file.dropped();
                }
                draft.input = input;
                RegisterField::Input
            }
            RegisterEdit::Title(text) => {
                draft.title = text;
                RegisterField::Title
            }
            RegisterEdit::Picking => {
                draft.file.picking();
                RegisterField::File
            }
            RegisterEdit::Cleared => {
                draft.file.cleared();
                RegisterField::File
            }
            RegisterEdit::Picked { pick, result } => {
                draft.file.answered(pick, result);
                RegisterField::File
            }
            RegisterEdit::Interpretation(text) => {
                draft.interpretation = text;
                RegisterField::Interpretation
            }
            RegisterEdit::Position(text) => {
                draft.position = text;
                RegisterField::Position
            }
            RegisterEdit::OfflineKind(kind) => {
                draft.offline_kind = kind;
                RegisterField::OfflineKind
            }
            RegisterEdit::Context(text) => {
                draft.context = text;
                RegisterField::Context
            }
            RegisterEdit::Quote(text) => {
                draft.quote = text;
                RegisterField::Quote
            }
            RegisterEdit::RecorderInterpretation(text) => {
                draft.recorder_interpretation = text;
                RegisterField::RecorderInterpretation
            }
            RegisterEdit::MissingReason(text) => {
                draft.missing_reason = text;
                RegisterField::MissingReason
            }
            RegisterEdit::Audience(text) => {
                draft.audience = Some(text);
                RegisterField::Audience
            }
            RegisterEdit::AudienceDefault(text) => {
                // An explicit choice, even back to "choose explicitly", wins
                // over a default that arrives after the member started.
                if draft.audience.is_none() {
                    draft.audience = Some(text);
                }
                RegisterField::Audience
            }
            RegisterEdit::OriginalLocation(text) => {
                draft.original_location = text;
                RegisterField::OriginalLocation
            }
            RegisterEdit::OriginalVersion(text) => {
                draft.original_version = text;
                RegisterField::OriginalVersion
            }
            RegisterEdit::AuthoredOn(text) => {
                draft.authored_on = text;
                RegisterField::AuthoredOn
            }
        }
    }

    fn validate(draft: &RegisterDraft) -> Issues<RegisterField> {
        register_validate(draft)
    }

    /// Changing the input, the kind of an offline record or the chosen file
    /// (an image takes more fields) decides which other fields apply.
    fn revalidates(field: RegisterField) -> bool {
        matches!(
            field,
            RegisterField::Input | RegisterField::OfflineKind | RegisterField::File
        )
    }

    fn request(topic_id: Uuid, draft: &RegisterDraft) -> WorkbenchCommandWire {
        let file = draft.input == InputKind::File;
        let image = draft.applies(RegisterField::Interpretation);
        let offline = (draft.input == InputKind::Offline)
            .then_some(draft.offline_kind)
            .flatten()
            .map(|kind| offline_record(kind, draft));
        workbench_request(
            topic_id,
            WorkbenchActionWire::RegisterMaterial {
                // An offline record sends no file: an empty name and body, no
                // attachment.
                filename: if file {
                    draft.file.filename()
                } else {
                    String::new()
                },
                title: draft.title.clone(),
                body: if file {
                    draft.file.body()
                } else {
                    String::new()
                },
                audience: draft.audience.clone().unwrap_or_default(),
                original_location: optional(&draft.original_location),
                source_revision: optional(&draft.original_version),
                authored_at_micros: optional(&draft.authored_on)
                    .and_then(|date| date_micros(&date)),
                attachment: draft.file.attachment.clone().filter(|_| file),
                interpretation: image.then(|| draft.interpretation.clone()),
                position: image.then(|| draft.position.clone()),
                offline,
            },
        )
    }

    fn field_id(field: RegisterField, base: &str) -> String {
        format!("{base}-{}", field.slug())
    }

    /// Any field the registration may draw: the one a server sentence names
    /// when the branch is not known.
    fn server_field(refusal: Rejection) -> Option<RegisterField> {
        // A new version's Markdown file control only; no registration draws it.
        if refusal.is(ideapot_wire::MessageCodeWire::ChooseMarkdownFile) {
            return None;
        }
        server_field_name(refusal, |name| {
            RegisterField::from_server_name(name).is_some()
        })
        .and_then(RegisterField::from_server_name)
    }

    /// The field among those the draft draws.
    fn server_field_in(draft: &RegisterDraft, refusal: Rejection) -> Option<RegisterField> {
        // The Markdown file's own refusal (a new version's file control) and
        // the empty Markdown file share the field name; a registration draws
        // the second one only.
        if refusal.is(ideapot_wire::MessageCodeWire::ChooseMarkdownFile) {
            return None;
        }
        server_field_name(refusal, |name| Self::renders(draft, name))
            .and_then(RegisterField::from_server_name)
    }

    fn upload(draft: &RegisterDraft) -> Option<PendingUpload> {
        draft
            .file
            .upload()
            .filter(|_| draft.input == InputKind::File)
    }

    fn upload_field(_: &RegisterDraft) -> Option<RegisterField> {
        Some(RegisterField::File)
    }

    fn attach(draft: &mut RegisterDraft, attachment: MaterialAttachmentWire) {
        draft.file.attachment = Some(attachment);
    }

    /// The stored original is gone or altered: only its reference is dropped,
    /// so the next submit uploads the chosen file again.
    fn after_refusal(draft: &mut RegisterDraft, refusal: Rejection) {
        if original_must_be_uploaded_again(refusal) {
            draft.file.attachment = None;
        }
    }

    /// The next registration starts empty but for the input the member was
    /// on (an offline record is often followed by another); the audience is
    /// the sharing default again.
    fn after_success(previous: &RegisterDraft) -> RegisterDraft {
        // The file control cannot be emptied by value: a new generation is a
        // new control, so the chosen file does not outlive the draft.
        RegisterDraft {
            input: previous.input,
            file: FilePart {
                control: previous.file.control + 1,
                ..FilePart::default()
            },
            ..RegisterDraft::default()
        }
    }
}

/// Whether the refusal says the stored original is gone or altered: the
/// chosen file has to be uploaded again.
fn original_must_be_uploaded_again(refusal: Rejection) -> bool {
    use ideapot_wire::MessageCodeWire as C;
    matches!(
        refusal.code(),
        Some(C::OriginalMissing | C::OriginalDigestMismatch | C::OriginalExpired)
    )
}

// ── Register a new version ────────────────────────────────────────────────

/// The fields of a new version; the declaration order is the screen order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum VersionField {
    /// A corrected offline record's direct quote and the recorder's
    /// interpretation come before its optional file.
    Quote,
    RecorderInterpretation,
    File,
    Interpretation,
    Position,
    Reason,
}

impl VersionField {
    fn slug(self) -> &'static str {
        match self {
            Self::Quote => "quote",
            Self::RecorderInterpretation => "recorder-interpretation",
            Self::File => "file",
            Self::Interpretation => "interpretation",
            Self::Position => "position",
            Self::Reason => "reason",
        }
    }
}

/// A new version being written: the material and the version it replaces
/// (pinned at the first touch), and what channel its file must be of.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct VersionDraft {
    pub(crate) material_id: Uuid,
    /// `None` until pinned, and again after a conflicted draft was kept
    /// through an explicit read again: the next touch pins the current one.
    pub(crate) version: Option<u64>,
    pub(crate) original: Option<OriginalKind>,
    /// The kind of the direct record or recorder explanation being corrected.
    pub(crate) offline: Option<OfflineKind>,
    pub(crate) file: FilePart,
    pub(crate) interpretation: String,
    pub(crate) position: String,
    pub(crate) quote: String,
    pub(crate) recorder_interpretation: String,
    pub(crate) reason: String,
}

impl VersionDraft {
    fn applies_interpretation(&self) -> bool {
        self.original == Some(OriginalKind::Image)
    }

    fn expects(&self) -> Expect {
        if self.offline.is_some() {
            return Expect::Originals;
        }
        self.original.map_or(Expect::Markdown, Expect::Original)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum VersionEdit {
    Picking,
    Cleared,
    Picked {
        pick: u64,
        result: Result<Picked, Msg>,
    },
    Interpretation(String),
    Position(String),
    Quote(String),
    RecorderInterpretation(String),
    Reason(String),
}

/// What a version form reads: the material it is about, its current version
/// and the channel its file must keep.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VersionCtx {
    pub(crate) material_id: Uuid,
    pub(crate) version: u64,
    pub(crate) original: Option<OriginalKind>,
    /// A direct record or recorder explanation is corrected with its text
    /// fields and an optional file of any channel.
    pub(crate) offline: Option<OfflineKind>,
}

impl VersionCtx {
    pub(crate) fn of(material: &MaterialWire) -> Self {
        Self {
            material_id: material.material_id,
            version: material.version,
            original: OriginalKind::of_channel(&material.channel),
            offline: material
                .offline
                .as_ref()
                .and_then(|record| OfflineKind::correctable_of_label(&record.kind)),
        }
    }
}

/// Every problem of a new version the input alone decides.
pub(crate) fn version_validate(draft: &VersionDraft) -> Issues<VersionField> {
    let mut issues = Vec::new();
    let mut add = |field, message| issues.push(Issue { field, message });
    let blank = |text: &str| text.trim().is_empty();
    if let Some(kind) = draft.offline {
        // A corrected offline record keeps its text fields; its file is optional.
        if kind.takes_quote() && blank(&draft.quote) {
            add(VersionField::Quote, Msg::QuoteRequired);
        }
        if kind == OfflineKind::Explanation && blank(&draft.recorder_interpretation) {
            add(
                VersionField::RecorderInterpretation,
                Msg::RecorderInterpretationRequired,
            );
        }
        if let Some(problem) = draft
            .file
            .problem
            .clone()
            .or_else(|| draft.file.reading.then_some(Msg::ReadingFile))
        {
            add(VersionField::File, problem);
        }
        if blank(&draft.reason) {
            add(VersionField::Reason, Msg::VersionReasonRequired);
        }
        return Issues::new(issues);
    }
    let required = draft
        .original
        .map_or(Msg::ChooseMarkdownFile, OriginalKind::choose);
    if let Some(problem) = draft.file.problem_with(required) {
        add(VersionField::File, problem);
    }
    if draft.applies_interpretation() && blank(&draft.interpretation) {
        add(VersionField::Interpretation, Msg::InterpretationRequired);
    }
    if draft.applies_interpretation() && blank(&draft.position) {
        add(VersionField::Position, Msg::InterpretationRequired);
    }
    if blank(&draft.reason) {
        add(VersionField::Reason, Msg::VersionReasonRequired);
    }
    Issues::new(issues)
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VersionSpec;

impl VersionSpec {
    /// Whether a server field name is one this draft draws: the file control
    /// is named for what the material takes.
    fn renders(draft: &VersionDraft, name: &str) -> Option<VersionField> {
        match name {
            crate::machine_text::MATERIAL_FILE
                if draft.original.is_some() || draft.offline.is_some() =>
            {
                Some(VersionField::File)
            }
            crate::machine_text::MARKDOWN_FILE
                if draft.original.is_none() && draft.offline.is_none() =>
            {
                Some(VersionField::File)
            }
            crate::machine_text::INTERPRETATION if draft.applies_interpretation() => {
                Some(VersionField::Interpretation)
            }
            crate::machine_text::POSITION if draft.applies_interpretation() => {
                Some(VersionField::Position)
            }
            crate::machine_text::VERSION_REASON => Some(VersionField::Reason),
            _ => None,
        }
    }
}

impl FormSpec for VersionSpec {
    type Draft = VersionDraft;
    type Field = VersionField;
    type Edit = VersionEdit;
    type Ctx = VersionCtx;
    type Request = WorkbenchCommandWire;
    const FOLLOWS_READ: bool = true;

    fn initial(ctx: &VersionCtx) -> VersionDraft {
        VersionDraft {
            material_id: ctx.material_id,
            version: Some(ctx.version),
            original: ctx.original,
            offline: ctx.offline,
            // A new version of the material is a new file control: the read
            // that holds the confirmed revision empties the one that held its file.
            file: FilePart {
                control: ctx.version,
                ..FilePart::default()
            },
            ..VersionDraft::default()
        }
    }

    fn apply(draft: &mut VersionDraft, edit: VersionEdit) -> VersionField {
        match edit {
            VersionEdit::Picking => {
                draft.file.picking();
                VersionField::File
            }
            VersionEdit::Cleared => {
                draft.file.cleared();
                VersionField::File
            }
            VersionEdit::Picked { pick, result } => {
                draft.file.answered(pick, result);
                VersionField::File
            }
            VersionEdit::Interpretation(text) => {
                draft.interpretation = text;
                VersionField::Interpretation
            }
            VersionEdit::Position(text) => {
                draft.position = text;
                VersionField::Position
            }
            VersionEdit::Quote(text) => {
                draft.quote = text;
                VersionField::Quote
            }
            VersionEdit::RecorderInterpretation(text) => {
                draft.recorder_interpretation = text;
                VersionField::RecorderInterpretation
            }
            VersionEdit::Reason(text) => {
                draft.reason = text;
                VersionField::Reason
            }
        }
    }

    fn validate(draft: &VersionDraft) -> Issues<VersionField> {
        version_validate(draft)
    }

    fn revalidates(_: VersionField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &VersionDraft) -> WorkbenchCommandWire {
        let image = draft.applies_interpretation();
        // A corrected offline record sends its quote as the version's text and
        // the recorder's interpretation beside it.
        let (body, interpretation) = match draft.offline {
            Some(kind) => (
                if kind.takes_quote() {
                    draft.quote.clone()
                } else {
                    String::new()
                },
                (!draft.recorder_interpretation.trim().is_empty())
                    .then(|| draft.recorder_interpretation.clone()),
            ),
            None => (
                draft.file.body(),
                image.then(|| draft.interpretation.clone()),
            ),
        };
        workbench_request(
            topic_id,
            WorkbenchActionWire::ReviseMaterial {
                material_id: draft.material_id,
                version: draft.version.unwrap_or_default(),
                filename: draft.file.filename(),
                body,
                reason: draft.reason.clone(),
                attachment: draft.file.attachment.clone(),
                interpretation,
                position: image.then(|| draft.position.clone()),
            },
        )
    }

    fn field_id(field: VersionField, base: &str) -> String {
        format!("{base}-{}", field.slug())
    }

    fn server_field(refusal: Rejection) -> Option<VersionField> {
        let named = |name: &str| match name {
            crate::machine_text::MATERIAL_FILE | crate::machine_text::MARKDOWN_FILE => {
                Some(VersionField::File)
            }
            crate::machine_text::INTERPRETATION => Some(VersionField::Interpretation),
            crate::machine_text::POSITION => Some(VersionField::Position),
            crate::machine_text::VERSION_REASON => Some(VersionField::Reason),
            _ => None,
        };
        server_field_name(refusal, |name| named(name).is_some()).and_then(named)
    }

    fn server_field_in(draft: &VersionDraft, refusal: Rejection) -> Option<VersionField> {
        server_field_name(refusal, |name| Self::renders(draft, name).is_some())
            .and_then(|name| Self::renders(draft, name))
    }

    /// A new version's original names the material it revises.
    fn upload(draft: &VersionDraft) -> Option<PendingUpload> {
        draft.file.upload().map(|pending| PendingUpload {
            target_material_id: Some(draft.material_id),
            ..pending
        })
    }

    fn upload_field(_: &VersionDraft) -> Option<VersionField> {
        Some(VersionField::File)
    }

    fn attach(draft: &mut VersionDraft, attachment: MaterialAttachmentWire) {
        draft.file.attachment = Some(attachment);
    }

    fn after_refusal(draft: &mut VersionDraft, refusal: Rejection) {
        if original_must_be_uploaded_again(refusal) {
            draft.file.attachment = None;
        }
    }

    /// A conflicted draft is the member's work (a chosen file, a reason): it
    /// stays, and only the version it was pinned at goes.
    fn keeps_on_read_again(draft: &mut VersionDraft) -> bool {
        draft.version = None;
        true
    }

    fn refresh_pin(draft: &mut VersionDraft, ctx: &VersionCtx) {
        draft.version.get_or_insert(ctx.version);
    }
}

// ── Withdraw a material and report its original location unavailable ─────

/// The only field of both forms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum SourceChangeField {
    Reason,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SourceChangeDraft {
    pub(crate) material_id: Uuid,
    pub(crate) reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SourceChangeEdit(pub(crate) String);

fn source_change_validate(draft: &SourceChangeDraft) -> Issues<SourceChangeField> {
    Issues::new(if draft.reason.trim().is_empty() {
        vec![Issue {
            field: SourceChangeField::Reason,
            message: Msg::MaterialReasonRequired,
        }]
    } else {
        Vec::new()
    })
}

fn source_change_server_field(refusal: Rejection) -> Option<SourceChangeField> {
    server_field_name(refusal, |name| name == crate::machine_text::REASON)
        .map(|_| SourceChangeField::Reason)
}

/// The withdrawal of a material.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WithdrawSpec;

impl FormSpec for WithdrawSpec {
    type Draft = SourceChangeDraft;
    type Field = SourceChangeField;
    type Edit = SourceChangeEdit;
    type Ctx = Uuid;
    type Request = WorkbenchCommandWire;
    const FOLLOWS_READ: bool = true;

    fn initial(material_id: &Uuid) -> SourceChangeDraft {
        SourceChangeDraft {
            material_id: *material_id,
            ..SourceChangeDraft::default()
        }
    }

    fn apply(draft: &mut SourceChangeDraft, edit: SourceChangeEdit) -> SourceChangeField {
        draft.reason = edit.0;
        SourceChangeField::Reason
    }

    fn validate(draft: &SourceChangeDraft) -> Issues<SourceChangeField> {
        source_change_validate(draft)
    }

    fn revalidates(_: SourceChangeField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &SourceChangeDraft) -> WorkbenchCommandWire {
        workbench_request(
            topic_id,
            WorkbenchActionWire::WithdrawMaterial {
                material_id: draft.material_id,
                reason: draft.reason.clone(),
            },
        )
    }

    fn field_id(_: SourceChangeField, base: &str) -> String {
        format!("{base}-reason")
    }

    fn server_field(refusal: Rejection) -> Option<SourceChangeField> {
        source_change_server_field(refusal)
    }
}

/// The report that a material's original location is unavailable to the member.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ReportSpec;

impl FormSpec for ReportSpec {
    type Draft = SourceChangeDraft;
    type Field = SourceChangeField;
    type Edit = SourceChangeEdit;
    type Ctx = Uuid;
    type Request = WorkbenchCommandWire;
    const FOLLOWS_READ: bool = true;

    fn initial(material_id: &Uuid) -> SourceChangeDraft {
        SourceChangeDraft {
            material_id: *material_id,
            ..SourceChangeDraft::default()
        }
    }

    fn apply(draft: &mut SourceChangeDraft, edit: SourceChangeEdit) -> SourceChangeField {
        draft.reason = edit.0;
        SourceChangeField::Reason
    }

    fn validate(draft: &SourceChangeDraft) -> Issues<SourceChangeField> {
        source_change_validate(draft)
    }

    fn revalidates(_: SourceChangeField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &SourceChangeDraft) -> WorkbenchCommandWire {
        workbench_request(
            topic_id,
            WorkbenchActionWire::ReportMaterialAccessLost {
                material_id: draft.material_id,
                reason: draft.reason.clone(),
            },
        )
    }

    fn field_id(_: SourceChangeField, base: &str) -> String {
        format!("{base}-reason")
    }

    fn server_field(refusal: Rejection) -> Option<SourceChangeField> {
        source_change_server_field(refusal)
    }
}

// ── Ask to delete the original text of a material ────────────────────────

/// The request to delete a material's original text. It has no field: who
/// asks, which versions and that nothing is deleted yet are the server's, so
/// the draft only names the material. The draft type is the withdrawal's; its
/// reason is never drawn or sent.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DeleteSpec;

impl FormSpec for DeleteSpec {
    type Draft = SourceChangeDraft;
    type Field = SourceChangeField;
    type Edit = SourceChangeEdit;
    type Ctx = Uuid;
    type Request = WorkbenchCommandWire;
    const FOLLOWS_READ: bool = true;

    fn initial(material_id: &Uuid) -> SourceChangeDraft {
        SourceChangeDraft {
            material_id: *material_id,
            ..SourceChangeDraft::default()
        }
    }

    fn apply(draft: &mut SourceChangeDraft, edit: SourceChangeEdit) -> SourceChangeField {
        draft.reason = edit.0;
        SourceChangeField::Reason
    }

    fn validate(_: &SourceChangeDraft) -> Issues<SourceChangeField> {
        Issues::new(Vec::new())
    }

    fn revalidates(_: SourceChangeField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &SourceChangeDraft) -> WorkbenchCommandWire {
        workbench_request(
            topic_id,
            WorkbenchActionWire::RequestMaterialDeletion {
                material_id: draft.material_id,
            },
        )
    }

    fn field_id(_: SourceChangeField, base: &str) -> String {
        format!("{base}-confirm")
    }

    fn server_field(_: Rejection) -> Option<SourceChangeField> {
        None
    }
}

// ── The frame's states ────────────────────────────────────────────────────

/// The frame's states of the material forms, one store per kind (see
/// [`crate::form::FormStore`]): the registration (and its online branch, which
/// opens and closes with it) are the topic's own forms; a new version, a
/// withdrawal and a report are kept per material. Drafts (a chosen file and
/// the reference its upload returned included), problems, status lines,
/// retained requests and the open or closed state outlive a move between the
/// topic's screens, and a coded refusal of the topic clears them all.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct MaterialForms {
    pub(crate) register: FormStore<RegisterSpec>,
    pub(crate) online: FormStore<crate::online_material::OnlineSpec>,
    pub(crate) version: FormStore<VersionSpec>,
    pub(crate) withdraw: FormStore<WithdrawSpec>,
    pub(crate) report: FormStore<ReportSpec>,
    pub(crate) delete: FormStore<DeleteSpec>,
    /// What the frame runs for the forms outside any screen: reading a picked
    /// file and fetching an online preview. Their lifetime is the frame's, as
    /// a submission's is, so a draft is never left waiting for a task that
    /// went away with its screen.
    pub(crate) read_register: Callback<ReadRegister>,
    pub(crate) read_version: Callback<ReadVersion>,
    pub(crate) online_preview: Callback<(Uuid, String)>,
}

type PickFuture = std::pin::Pin<Box<dyn std::future::Future<Output = Result<Picked, Msg>>>>;

/// A file of the registration being read.
pub(crate) struct ReadRegister {
    pub(crate) future: PickFuture,
    pub(crate) pick: u64,
    /// The model's generation when the read started.
    pub(crate) generation: u64,
}

/// A file of a new version being read.
pub(crate) struct ReadVersion {
    pub(crate) key: Uuid,
    pub(crate) ctx: VersionCtx,
    pub(crate) future: PickFuture,
    pub(crate) pick: u64,
    pub(crate) generation: u64,
}

/// What a finished read does to the registration: nothing, when the model
/// was reset since the read started (its counters start again, so a late
/// answer could otherwise be taken for the new draft's own).
pub(crate) fn settle_register_pick(
    model: &mut crate::form::FormModel<RegisterSpec>,
    generation: u64,
    pick: u64,
    result: Result<Picked, Msg>,
) -> bool {
    // A superseded pick must not reach `edit` either: it recomputes the
    // file's problems and the count.
    if model.generation != generation || model.draft.file.pick != pick {
        return false;
    }
    model.edit(RegisterEdit::Picked { pick, result });
    true
}

/// The same for a new version, which pins the version it was drafted against
/// only for an answer that is still the current one.
pub(crate) fn settle_version_pick(
    model: &mut crate::form::FormModel<VersionSpec>,
    ctx: &VersionCtx,
    generation: u64,
    pick: u64,
    result: Result<Picked, Msg>,
) -> bool {
    if model.generation != generation || model.draft.file.pick != pick {
        return false;
    }
    model.pin(ctx);
    model.edit(VersionEdit::Picked { pick, result });
    true
}

/// The stores of the material forms, created once per topic by the topic frame.
pub(crate) fn use_material_forms(workbench_revision: Signal<u64>) -> MaterialForms {
    use_material_forms_with(workbench_revision, crate::online_material::fetch_preview)
}

/// The same, with the way a preview is fetched given.
pub(crate) fn use_material_forms_with(
    workbench_revision: Signal<u64>,
    fetch: crate::online_material::PreviewFetch,
) -> MaterialForms {
    let register = use_form_store::<RegisterSpec>(workbench_revision);
    let online = use_form_store(workbench_revision);
    let version = use_form_store::<VersionSpec>(workbench_revision);
    let read_register = use_callback(move |read: ReadRegister| {
        spawn(async move {
            let result = read.future.await;
            let mut model = register.slot(Uuid::nil()).model;
            settle_register_pick(&mut model.write(), read.generation, read.pick, result);
        });
    });
    let read_version = use_callback(move |read: ReadVersion| {
        spawn(async move {
            let result = read.future.await;
            let mut model = version.slot(read.key).model;
            settle_version_pick(
                &mut model.write(),
                &read.ctx,
                read.generation,
                read.pick,
                result,
            );
        });
    });
    let online_preview = crate::online_material::use_preview(online, fetch);
    let forms = MaterialForms {
        register,
        online,
        version,
        withdraw: use_form_store(workbench_revision),
        report: use_form_store(workbench_revision),
        delete: use_form_store(workbench_revision),
        read_register,
        read_version,
        online_preview,
    };
    // The online branch is one form with the registration: it opens, closes
    // and tells its success through the registration's state.
    use_hook(move || {
        let shared = forms.register.slot(Uuid::nil()).on_demand;
        forms.online.slot_sharing(Uuid::nil(), shared);
    });
    forms
}

impl MaterialForms {
    /// An explicit read again, seen by the frame whether or not a screen
    /// shows the forms.
    pub(crate) fn observe_reload(self, generation: u64) {
        self.register.observe_reload(generation);
        self.online.observe_reload(generation);
        self.version.observe_reload(generation);
        self.withdraw.observe_reload(generation);
        self.report.observe_reload(generation);
        self.delete.observe_reload(generation);
    }

    /// What a coded refusal of the topic does: nothing protected stays. A
    /// request still in flight belongs to the generation before, and its late
    /// answer settles nothing.
    pub(crate) fn reset(self) {
        self.register.reset();
        self.online.reset();
        self.version.reset();
        self.withdraw.reset();
        self.report.reset();
        self.delete.reset();
    }
}

// ── The forms as drawn ────────────────────────────────────────────────────

/// The sharing default and the member's choice of the registration's
/// audience, as two rows of one permission-panel, and the default taken once
/// it is read (only while the member has not chosen).
#[component]
fn AudiencePanel(
    topic_id: Uuid,
    audience: Option<String>,
    ondefault: EventHandler<String>,
) -> Element {
    let t = use_text();
    let policy =
        use_resource(move || crate::sharing_policy::read_sharing_policy(topic_id.to_string()));
    let untouched = audience.is_none();
    use_effect(use_reactive!(|untouched| {
        if !untouched {
            return;
        }
        if let Some(Ok(policy)) = &*policy.read() {
            if let Some(default) =
                crate::sharing_policy::RegistrationKind::Material.audience(policy)
            {
                ondefault.call(default.to_owned());
            }
        }
    }));
    let (default, failed) = match &*policy.read() {
        Some(Ok(policy)) => match (&policy.effective_default, &policy.source) {
            (Some(audience), Some(source)) => (
                PanelRow::marked(
                    Msg::PermissionDefault,
                    Msg::DefaultSourceLine {
                        audience: t.get(audience_label(audience)).into_owned(),
                        source: t.get(source_label(source)).into_owned(),
                    },
                    "sharing-default-source",
                ),
                false,
            ),
            _ => (
                PanelRow::marked(
                    Msg::PermissionDefault,
                    Msg::DefaultNone,
                    "sharing-default-source",
                ),
                false,
            ),
        },
        Some(Err(_)) => (
            PanelRow::new(Msg::PermissionDefault, Msg::DefaultFailed),
            true,
        ),
        None => (
            PanelRow::new(Msg::PermissionDefault, Msg::DefaultLoading),
            false,
        ),
    };
    let choice = match audience.as_deref() {
        Some(crate::machine_text::AUDIENCE_TOPIC_MEMBERS) => Msg::PermissionTopicMembers,
        Some(crate::machine_text::AUDIENCE_ONLY_ME) => Msg::PermissionOnlyMe,
        _ => Msg::FormChooseExplicitly,
    };
    rsx! {
        PermissionPanel {
            id: "register-material-permission",
            heading: Msg::PermissionHeading,
            rows: vec![default, PanelRow::new(Msg::PermissionChoice, choice)],
            note: Some(Msg::PermissionDefaultNote),
            if failed {
                FeedbackMessage {
                    id: "register-material-default-failed",
                    tone: Tone::Error,
                    text: t.get(Msg::DefaultFailed).into_owned(),
                }
            }
        }
    }
}

pub(crate) fn audience_label(token: &str) -> Msg {
    match token {
        crate::machine_text::AUDIENCE_TOPIC_MEMBERS => Msg::AudienceTopicMembers,
        crate::machine_text::AUDIENCE_ONLY_ME => Msg::AudienceOnlyMe,
        other => Msg::Verbatim(other.to_owned()),
    }
}

pub(crate) fn source_label(token: &str) -> Msg {
    match token {
        crate::machine_text::SOURCE_TOPIC_DEFAULT => Msg::SourceTopicDefault,
        crate::machine_text::SOURCE_WORKSPACE_DEFAULT => Msg::SourceWorkspaceDefault,
        other => Msg::Verbatim(other.to_owned()),
    }
}

/// A pick the browser refused is the file field's problem at once (the member
/// is told before any submission); a submission lists it with the others.
fn file_problem(file: &FilePart, t: crate::i18n::Text) -> Option<String> {
    file.problem
        .clone()
        .map(|problem| t.get(problem).into_owned())
}

/// The part of a file branch that follows the control: a read under way, then
/// what the chosen original will do or the Markdown it is, and the image's
/// own fields.
#[component]
fn FileNotes(
    base: String,
    file: FilePart,
    /// Whether a Markdown preview is drawn (a new version of an original has none).
    markdown_preview: bool,
) -> Element {
    let t = use_text();
    rsx! {
        if file.reading {
            FeedbackMessage {
                id: "{base}-reading",
                tone: Tone::Info,
                text: t.get(Msg::ReadingFile).into_owned(),
            }
        }
        if let Some(Picked::Original { filename, kind, bytes }) = &file.picked {
            p { id: "{base}-selected", class: "type-meta",
                {t.get(Msg::OriginalSelected { label: t.get(kind.label()).into_owned(), filename: filename.clone(), bytes: bytes.len(), note: t.get(kind.selected_note()).into_owned() }).into_owned()}
            }
        } else if markdown_preview {
            h3 { class: "type-label", "{t.get(Msg::MarkdownPreviewHeading)}" }
            pre { class: "source-record__body", "{file.body()}" }
        }
    }
}

/// The view of the registration's offline branch.
#[component]
fn OfflineBranch(
    base: String,
    draft: RegisterDraft,
    issues: Issues<RegisterField>,
    onedit: EventHandler<RegisterEdit>,
) -> Element {
    let t = use_text();
    let error = |field: RegisterField| {
        issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    let id = |field: RegisterField| RegisterSpec::field_id(field, &base);
    let kind = draft.offline_kind;
    rsx! {
        p { class: "type-meta", "{t.get(Msg::OfflineNote)}" }
        SelectControl {
            id: id(RegisterField::OfflineKind),
            label: t.get(Msg::OfflineKindLabel).into_owned(),
            options: OfflineKind::ALL
                .map(|kind| (kind.wire().to_owned(), t.get(kind.label()).into_owned()))
                .to_vec(),
            value: kind.map(|kind| kind.wire().to_owned()).unwrap_or_default(),
            placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
            error: error(RegisterField::OfflineKind),
            onchange: move |event: FormEvent| onedit.call(RegisterEdit::OfflineKind(OfflineKind::of_wire(&event.value()))),
        }
        InputControl {
            id: id(RegisterField::Context),
            label: t.get(Msg::ParticipationContextLabel).into_owned(),
            multiline: true,
            value: Some(draft.context.clone()),
            hint: t.get(Msg::OfflineContextHelp).into_owned(),
            error: error(RegisterField::Context),
            oninput: move |event: FormEvent| onedit.call(RegisterEdit::Context(event.value())),
        }
        if draft.applies(RegisterField::Quote) {
            InputControl {
                id: id(RegisterField::Quote),
                label: t.get(Msg::OfflineQuoteLabel).into_owned(),
                multiline: true,
                value: Some(draft.quote.clone()),
                error: error(RegisterField::Quote),
                oninput: move |event: FormEvent| onedit.call(RegisterEdit::Quote(event.value())),
            }
        }
        if draft.applies(RegisterField::RecorderInterpretation) {
            InputControl {
                id: id(RegisterField::RecorderInterpretation),
                label: t.get(Msg::OfflineInterpretationLabel).into_owned(),
                multiline: true,
                value: Some(draft.recorder_interpretation.clone()),
                error: error(RegisterField::RecorderInterpretation),
                oninput: move |event: FormEvent| onedit.call(RegisterEdit::RecorderInterpretation(event.value())),
            }
        }
        if draft.applies(RegisterField::MissingReason) {
            InputControl {
                id: id(RegisterField::MissingReason),
                label: t.get(Msg::OfflineMissingReasonLabel).into_owned(),
                multiline: true,
                value: Some(draft.missing_reason.clone()),
                error: error(RegisterField::MissingReason),
                oninput: move |event: FormEvent| onedit.call(RegisterEdit::MissingReason(event.value())),
            }
        }
        match kind {
            Some(OfflineKind::Record) => rsx! { p { class: "type-meta", "{t.get(Msg::OfflineRecordHelp)}" } },
            Some(OfflineKind::Explanation) => rsx! { p { class: "type-meta", "{t.get(Msg::OfflineExplanationHelp)}" } },
            Some(OfflineKind::Missing) => rsx! { p { class: "type-meta", "{t.get(Msg::OfflineMissingHelp)}" } },
            None => rsx! {},
        }
    }
}

/// The registration as drawn: the choice of input, and for the branch chosen
/// its fields, then the audience (with what is the default and what is chosen)
/// and the record's provenance. The online and Git branches are drawn by
/// `connector`.
#[component]
pub(crate) fn RegisterMaterialFormView(
    base: String,
    topic_id: Uuid,
    draft: RegisterDraft,
    issues: Issues<RegisterField>,
    status: Option<FormStatus>,
    busy: bool,
    /// What the online or the Git branch draws, with the state of its own.
    connector: Element,
    #[props(default)] onedit: EventHandler<RegisterEdit>,
    #[props(default)] onpick: EventHandler<FormEvent>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let error = |field: RegisterField| {
        issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    let id = |field: RegisterField| RegisterSpec::field_id(field, &base);
    let connector_input = draft.input.is_connector();
    let group = format!("{base}-input");
    {
        let machine_audience_only_me = crate::machine_text::AUDIENCE_ONLY_ME;
        let machine_audience_topic_members = crate::machine_text::AUDIENCE_TOPIC_MEMBERS;
        let registration_accept = crate::machine_text::REGISTRATION_ACCEPT;
        rsx! {
            FormShell {
                base: base.clone(),
                name: t.get(Msg::RegisterMaterialFormName).into_owned(),
                submit: t.get(Msg::RegisterMaterialSubmit).into_owned(),
                working: t.get(Msg::FormSubmitting).into_owned(),
                busy,
                status,
                onsubmit,
                submit_shown: !connector_input,
                p { class: "type-meta", "{t.get(Msg::MaterialAudienceNote)}" }
                ChoiceGroup {
                    id: id(RegisterField::Input),
                    legend: t.get(Msg::MaterialInputLegend).into_owned(),
                    error: error(RegisterField::Input),
                    for input in [InputKind::File, InputKind::Offline, InputKind::Online, InputKind::Git, InputKind::Conversation] {
                        RadioOption {
                            key: "{input.token()}",
                            id: "{group}-{input.slug()}",
                            name: "{group}-choice",
                            value: input.token(),
                            label: t.get(input.label()).into_owned(),
                            checked: draft.input == input,
                            onchange: move |_| onedit.call(RegisterEdit::Input(input)),
                        }
                    }
                }
                if !connector_input {
                    InputControl {
                        id: id(RegisterField::Title),
                        label: t.get(Msg::MaterialTitleLabel).into_owned(),
                        value: Some(draft.title.clone()),
                        error: error(RegisterField::Title),
                        oninput: move |event: FormEvent| onedit.call(RegisterEdit::Title(event.value())),
                    }
                }
                if draft.input == InputKind::File {
                    FileControl {
                        id: id(RegisterField::File),
                        label: t.get(Msg::MaterialFileLabel).into_owned(),
                        accept: registration_accept.to_owned(),
                        generation: draft.file.control,
                        error: error(RegisterField::File).or_else(|| file_problem(&draft.file, t)),
                        onchange: move |event: FormEvent| onpick.call(event),
                    }
                    FileNotes { base: base.clone(), file: draft.file.clone(), markdown_preview: true }
                    if draft.applies(RegisterField::Interpretation) {
                        p { class: "type-meta", "{t.get(Msg::ImageHelp)}" }
                        InputControl {
                            id: id(RegisterField::Interpretation),
                            label: t.get(Msg::InterpretationLabel).into_owned(),
                            multiline: true,
                            value: Some(draft.interpretation.clone()),
                            error: error(RegisterField::Interpretation),
                            oninput: move |event: FormEvent| onedit.call(RegisterEdit::Interpretation(event.value())),
                        }
                        InputControl {
                            id: id(RegisterField::Position),
                            label: t.get(Msg::PositionLabel).into_owned(),
                            value: Some(draft.position.clone()),
                            error: error(RegisterField::Position),
                            oninput: move |event: FormEvent| onedit.call(RegisterEdit::Position(event.value())),
                        }
                    }
                }
                if draft.input == InputKind::Offline {
                    OfflineBranch {
                        base: base.clone(),
                        draft: draft.clone(),
                        issues: issues.clone(),
                        onedit,
                    }
                }
                if connector_input {
                    {connector}
                } else {
                    SelectControl {
                        id: id(RegisterField::Audience),
                        label: t.get(Msg::AudienceLabel).into_owned(),
                        options: vec![
                            (machine_audience_topic_members.to_owned(), t.get(Msg::AudienceTopicMembers).into_owned()),
                            (machine_audience_only_me.to_owned(), t.get(Msg::AudienceOnlyMe).into_owned()),
                        ],
                        value: draft.audience.clone().unwrap_or_default(),
                        placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
                        error: error(RegisterField::Audience),
                        onchange: move |event: FormEvent| onedit.call(RegisterEdit::Audience(event.value())),
                    }
                    AudiencePanel {
                        topic_id,
                        audience: draft.audience.clone(),
                        ondefault: move |audience: String| onedit.call(RegisterEdit::AudienceDefault(audience)),
                    }
                    InputControl {
                        id: id(RegisterField::OriginalLocation),
                        label: t.get(Msg::OriginalLocationLabel).into_owned(),
                        value: Some(draft.original_location.clone()),
                        oninput: move |event: FormEvent| onedit.call(RegisterEdit::OriginalLocation(event.value())),
                    }
                    InputControl {
                        id: id(RegisterField::OriginalVersion),
                        label: t.get(Msg::OriginalVersionLabel).into_owned(),
                        value: Some(draft.original_version.clone()),
                        oninput: move |event: FormEvent| onedit.call(RegisterEdit::OriginalVersion(event.value())),
                    }
                    InputControl {
                        id: id(RegisterField::AuthoredOn),
                        label: t.get(Msg::AuthoredOnLabel).into_owned(),
                        input_type: "date",
                        value: Some(draft.authored_on.clone()),
                        error: error(RegisterField::AuthoredOn),
                        oninput: move |event: FormEvent| onedit.call(RegisterEdit::AuthoredOn(event.value())),
                    }
                }
            }
        }
    }
}

/// The new-version form as drawn: the file (named for what the material
/// takes), an image's interpretation and position, and why.
#[component]
pub(crate) fn VersionFormView(
    base: String,
    original: Option<OriginalKind>,
    draft: VersionDraft,
    issues: Issues<VersionField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<VersionEdit>,
    #[props(default)] onpick: EventHandler<FormEvent>,
    #[props(default)] onsubmit: EventHandler<()>,
    #[props(default)] onreread: EventHandler<()>,
    /// The reason field's accessible name (it begins with the visible label).
    #[props(default)]
    accessible_name: Option<Msg>,
) -> Element {
    let t = use_text();
    let error = |field: VersionField| {
        issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    let id = |field: VersionField| VersionSpec::field_id(field, &base);
    let image = original == Some(OriginalKind::Image);
    let offline = draft.offline;
    let accept = if offline.is_some() {
        crate::machine_text::ACCEPT_ORIGINALS
    } else {
        original.map_or(ACCEPT_MARKDOWN, OriginalKind::accept)
    };
    rsx! {
        ActionControl {
            id: "{base}-read-again",
            label: t.get(Msg::ReadAgain).into_owned(),
            kind: ActionKind::Secondary,
            onclick: move |_| onreread.call(()),
        }
        FormShell {
            base: base.clone(),
            name: t.get(Msg::RegisterVersionFormName).into_owned(),
            submit: t.get(Msg::RegisterVersionSubmit).into_owned(),
            working: t.get(Msg::FormSubmitting).into_owned(),
            busy,
            status,
            onsubmit,
            p { class: "type-meta", "{t.get(Msg::MaterialAudienceNote)}" }
            if let Some(kind) = offline {
                p { class: "type-meta", "{t.get(Msg::OfflineCorrectionHelp)}" }
                if kind.takes_quote() {
                    InputControl {
                        id: id(VersionField::Quote),
                        label: t.get(Msg::OfflineQuoteLabel).into_owned(),
                        multiline: true,
                        value: Some(draft.quote.clone()),
                        error: error(VersionField::Quote),
                        oninput: move |event: FormEvent| onedit.call(VersionEdit::Quote(event.value())),
                    }
                }
                InputControl {
                    id: id(VersionField::RecorderInterpretation),
                    label: t.get(Msg::OfflineInterpretationLabel).into_owned(),
                    multiline: true,
                    value: Some(draft.recorder_interpretation.clone()),
                    error: error(VersionField::RecorderInterpretation),
                    oninput: move |event: FormEvent| onedit.call(VersionEdit::RecorderInterpretation(event.value())),
                }
            }
            FileControl {
                id: id(VersionField::File),
                label: if original.is_some() || offline.is_some() { t.get(Msg::MaterialFileLabel).into_owned() } else { t.get(Msg::MarkdownFileLabel).into_owned() },
                accept: accept.to_owned(),
                generation: draft.file.control,
                error: error(VersionField::File).or_else(|| file_problem(&draft.file, t)),
                onchange: move |event: FormEvent| onpick.call(event),
            }
            FileNotes { base: base.clone(), file: draft.file.clone(), markdown_preview: original.is_none() && offline.is_none() }
            if image {
                p { class: "type-meta", "{t.get(Msg::ImageHelp)}" }
                InputControl {
                    id: id(VersionField::Interpretation),
                    label: t.get(Msg::InterpretationLabel).into_owned(),
                    multiline: true,
                    value: Some(draft.interpretation.clone()),
                    error: error(VersionField::Interpretation),
                    oninput: move |event: FormEvent| onedit.call(VersionEdit::Interpretation(event.value())),
                }
                InputControl {
                    id: id(VersionField::Position),
                    label: t.get(Msg::PositionLabel).into_owned(),
                    value: Some(draft.position.clone()),
                    error: error(VersionField::Position),
                    oninput: move |event: FormEvent| onedit.call(VersionEdit::Position(event.value())),
                }
            }
            InputControl {
                id: id(VersionField::Reason),
                label: t.get(Msg::VersionReasonLabel).into_owned(),
                accessible_name: accessible_name.map(|name| t.get(name).into_owned()),
                multiline: true,
                value: Some(draft.reason.clone()),
                error: error(VersionField::Reason),
                oninput: move |event: FormEvent| onedit.call(VersionEdit::Reason(event.value())),
            }
        }
    }
}

/// The withdrawal or report form as drawn: only why.
#[component]
pub(crate) fn SourceChangeFormView(
    base: String,
    /// `true`: the withdrawal (which cannot be undone, so its button warns);
    /// `false`: the report of an unavailable original location.
    withdrawal: bool,
    draft: SourceChangeDraft,
    issues: Issues<SourceChangeField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<SourceChangeEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let (name, submit, kind) = if withdrawal {
        (
            Msg::WithdrawMaterialFormName,
            Msg::WithdrawMaterialSubmit,
            ActionKind::Danger,
        )
    } else {
        (
            Msg::ReportLocationFormName,
            Msg::ReportLocationSubmit,
            ActionKind::Primary,
        )
    };
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(name).into_owned(),
            submit: t.get(submit).into_owned(),
            working: t.get(Msg::FormSubmitting).into_owned(),
            busy,
            status,
            onsubmit,
            kind,
            p { class: "type-meta", "{t.get(Msg::MaterialAudienceNote)}" }
            InputControl {
                id: WithdrawSpec::field_id(SourceChangeField::Reason, &base),
                label: t.get(Msg::ReasonLabel).into_owned(),
                multiline: true,
                value: Some(draft.reason.clone()),
                error: issues
                    .message_of(SourceChangeField::Reason)
                    .map(|message| t.get(message.clone()).into_owned()),
                oninput: move |event: FormEvent| onedit.call(SourceChangeEdit(event.value())),
            }
        }
    }
}

/// Chooses the input branch. The choice is no input of this form: the
/// starting baseline follows it, so only what the member wrote elsewhere
/// keeps counting (a Git draft is counted once, by its own branch).
pub(crate) fn choose_input(model: &mut crate::form::FormModel<RegisterSpec>, next: InputKind) {
    model.edit_implied(RegisterEdit::Input(next));
    // How often the file control was emptied is a drawing detail, not
    // something the member wrote.
    model.start.file.control = model.draft.file.control;
}

// ── The forms on the frame's state ────────────────────────────────────────

/// The registration form on the frame's state: the file branch's picks, the
/// offline branch and, through `online`, the online branch.
#[component]
pub(crate) fn RegisterMaterialForm(
    data: Rc<TopicWorkbenchWire>,
    reload_generation: u64,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let base = "register-material".to_owned();
    let form = use_form(
        frame.material_forms.register,
        Uuid::nil(),
        data.topic_id,
        base.clone(),
        reload_generation,
    );
    let (draft, issues, status, busy) = form.shown(&());
    let online = crate::online_material::use_online_form(
        frame.material_forms.online,
        frame.material_forms.online_preview,
        data.topic_id,
        base.clone(),
        reload_generation,
    );
    let page = try_use_context::<crate::online_material::OnlineMaterial>();
    let input = draft.input;
    let (status, busy) = match input {
        InputKind::Online => (online.status(), online.busy()),
        InputKind::Git => (
            page.and_then(|page| page.git_status()),
            page.is_some_and(|page| page.git_busy()),
        ),
        InputKind::Conversation => (
            page.and_then(|page| page.conversation_status()),
            page.is_some_and(|page| page.conversation_busy()),
        ),
        InputKind::File | InputKind::Offline => (status, busy),
    };
    let connector = match input {
        InputKind::Online => online.view(),
        InputKind::Git => rsx! {
            crate::git_material::GitBranch { base: base.clone(), topic_id: data.topic_id }
        },
        InputKind::Conversation => rsx! {
            crate::conversation::ConversationBranch { base: base.clone(), topic_id: data.topic_id }
        },
        InputKind::File | InputKind::Offline => rsx! {},
    };
    let (editing, picking, submitting) = (form.clone(), form.clone(), form.clone());
    let previewing = online.clone();
    let git_base = base.clone();
    let reading = frame.material_forms.read_register;
    rsx! {
        RegisterMaterialFormView {
            base,
            topic_id: data.topic_id,
            draft,
            issues,
            status,
            busy,
            connector,
            // The panel's default is the policy's choice, not the member's:
            // an untouched form takes it into its baseline and so never
            // reports itself as holding unsent input (a member's explicit
            // choice still does).
            onedit: move |edit| match edit {
                RegisterEdit::AudienceDefault(_) => editing.edit_implied(&(), edit),
                RegisterEdit::Input(next) => {
                    let mut model = editing.slot.model;
                    let mut model = model.write();
                    model.pin(&());
                    choose_input(&mut model, next);
                }
                _ => editing.edit(&(), edit),
            },
            onpick: move |event: FormEvent| {
                let Some(file) = event.files().into_iter().next() else {
                    picking.edit(&(), RegisterEdit::Cleared);
                    return;
                };
                picking.edit(&(), RegisterEdit::Picking);
                let (pick, generation) = {
                    let model = picking.slot.model.peek();
                    (model.draft.file.pick, model.generation)
                };
                reading.call(ReadRegister {
                    future: Box::pin(read_pick(file, Expect::Any)),
                    pick,
                    generation,
                });
            },
            onsubmit: move |_| match input {
                InputKind::Online => previewing.preview(),
                InputKind::Git => {
                    if let Some(page) = page {
                        page.preview_git(git_base.clone());
                    }
                }
                InputKind::Conversation => {
                    if let Some(page) = page {
                        page.preview_conversation(git_base.clone());
                    }
                }
                InputKind::File | InputKind::Offline => submitting.submit(&()),
            },
        }
    }
}

/// One material's new-version form, offered where the read allows it.
#[component]
pub(crate) fn VersionForm(
    data: Rc<TopicWorkbenchWire>,
    material: MaterialWire,
    reload_generation: u64,
    /// The material's place among visible same-titled materials, `(n, m)`.
    position: Option<(usize, usize)>,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let base = record_anchor("revise-material", &material.material_id);
    let form = use_form(
        frame.material_forms.version,
        material.material_id,
        data.topic_id,
        base.clone(),
        reload_generation,
    );
    let ctx = VersionCtx::of(&material);
    let (draft, issues, status, busy) = form.shown(&ctx);
    let on_demand = form.slot.on_demand;
    let offered = action_offered(material.can_revise, &form.slot.model.read());
    if !offered && !on_demand().recorded {
        return rsx! {};
    }
    let (editing, picking, submitting) = (form.clone(), form.clone(), form.clone());
    let (edit_ctx, pick_ctx, submit_ctx) = (ctx.clone(), ctx.clone(), ctx);
    let original = draft.original.or(edit_ctx.original);
    let reread = try_use_context::<TopicContext>();
    let reading = frame.material_forms.read_version;
    let reason_name = Msg::VersionReasonName {
        title: material.title.clone(),
        position,
    };
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::RegisterVersionOpen,
            accessible_name: Some(Msg::RegisterVersionName { title: material.title.clone(), position }),
            outcome: Msg::OutcomeVersionRegistered,
            offered,
            on_demand,
            data: data.clone(),
            VersionFormView {
                accessible_name: Some(reason_name),
                base,
                original,
                draft,
                issues,
                status,
                busy,
                onedit: move |edit| editing.edit(&edit_ctx, edit),
                onpick: move |event: FormEvent| {
                    let Some(file) = event.files().into_iter().next() else {
                        picking.edit(&pick_ctx, VersionEdit::Cleared);
                        return;
                    };
                    picking.edit(&pick_ctx, VersionEdit::Picking);
                    let (pick, expect, generation) = {
                        let model = picking.slot.model.peek();
                        (
                            model.draft.file.pick,
                            model.draft.expects(),
                            model.generation,
                        )
                    };
                    reading.call(ReadVersion {
                        key: pick_ctx.material_id,
                        ctx: pick_ctx.clone(),
                        future: Box::pin(read_pick(file, expect)),
                        pick,
                        generation,
                    });
                },
                onsubmit: move |_| submitting.submit(&submit_ctx),
                onreread: move |_| {
                    if let Some(context) = reread {
                        let mut read_again = context.read_again;
                        read_again += 1;
                    }
                },
            }
        }
    }
}

/// One material's withdrawal form, offered where the read allows it.
#[component]
pub(crate) fn WithdrawForm(
    data: Rc<TopicWorkbenchWire>,
    material: MaterialWire,
    reload_generation: u64,
    /// The material's place among visible same-titled materials, `(n, m)`.
    position: Option<(usize, usize)>,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let id = material.material_id;
    let base = record_anchor("withdraw-material", &id);
    let form = use_form(
        frame.material_forms.withdraw,
        id,
        data.topic_id,
        base.clone(),
        reload_generation,
    );
    let (draft, issues, status, busy) = form.shown(&id);
    let on_demand = form.slot.on_demand;
    let offered = action_offered(material.can_withdraw, &form.slot.model.read());
    if !offered && !on_demand().recorded {
        return rsx! {};
    }
    let (editing, submitting) = (form.clone(), form.clone());
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::WithdrawMaterialOpen,
            accessible_name: Some(Msg::WithdrawMaterialName { title: material.title.clone(), position }),
            outcome: Msg::OutcomeMaterialWithdrawn,
            offered,
            on_demand,
            data: data.clone(),
            SourceChangeFormView {
                base,
                withdrawal: true,
                draft,
                issues,
                status,
                busy,
                onedit: move |edit| editing.edit(&id, edit),
                onsubmit: move |_| submitting.submit(&id),
            }
        }
    }
}

/// One material's report-unavailable form, offered where the read allows it.
#[component]
pub(crate) fn ReportForm(
    data: Rc<TopicWorkbenchWire>,
    material: MaterialWire,
    reload_generation: u64,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let id = material.material_id;
    let base = record_anchor("report-location", &id);
    let form = use_form(
        frame.material_forms.report,
        id,
        data.topic_id,
        base.clone(),
        reload_generation,
    );
    let (draft, issues, status, busy) = form.shown(&id);
    let on_demand = form.slot.on_demand;
    let offered = action_offered(material.can_report_access_lost, &form.slot.model.read());
    if !offered && !on_demand().recorded {
        return rsx! {};
    }
    let (editing, submitting) = (form.clone(), form.clone());
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::ReportLocationOpen,
            outcome: Msg::OutcomeLocationReported,
            offered,
            on_demand,
            data: data.clone(),
            SourceChangeFormView {
                base,
                withdrawal: false,
                draft,
                issues,
                status,
                busy,
                onedit: move |edit| editing.edit(&id, edit),
                onsubmit: move |_| submitting.submit(&id),
            }
        }
    }
}

/// The deletion request as drawn: what confirming does, and the one button
/// that confirms.
#[component]
pub(crate) fn DeletionRequestFormView(
    base: String,
    status: Option<FormStatus>,
    busy: bool,
    /// The material was imported from a remote source: the notice says the
    /// remote original is left as it is. Never said of any other material.
    #[props(default)]
    remote_original: bool,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let impact = t.get(Msg::DeleteMaterialImpact);
    let note = if remote_original {
        format!("{impact} {}", t.get(Msg::DeletionRemoteOriginal))
    } else {
        impact.into_owned()
    };
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::DeleteMaterialFormName).into_owned(),
            submit: t.get(Msg::DeleteMaterialSubmit).into_owned(),
            working: t.get(Msg::FormSubmitting).into_owned(),
            busy,
            status,
            onsubmit,
            kind: ActionKind::Danger,
            submit_note: note,
        }
    }
}

/// Whether a material was imported from a remote source (web, Git or Slack),
/// by the channel every reader of the material gets. The `online` field is
/// the registrant's alone, so it cannot decide this for an administrator.
fn is_remote_original(channel: &str) -> bool {
    matches!(
        channel,
        crate::machine_text::CHANNEL_ONLINE
            | crate::machine_text::CHANNEL_GIT
            | crate::machine_text::CHANNEL_CONVERSATION
    )
}

/// One material's deletion request, offered where the read allows it. Its
/// landing is the progress row's (the material stops being a record here
/// once the request is in), so this form is drawn without one.
#[component]
pub(crate) fn DeleteRequestForm(
    data: Rc<TopicWorkbenchWire>,
    material: MaterialWire,
    reload_generation: u64,
    /// The material's place among visible same-titled materials, `(n, m)`.
    position: Option<(usize, usize)>,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let id = material.material_id;
    let base = record_anchor("delete-material", &id);
    let form = use_form(
        frame.material_forms.delete,
        id,
        data.topic_id,
        base.clone(),
        reload_generation,
    );
    let (_, _, status, busy) = form.shown(&id);
    let on_demand = form.slot.on_demand;
    let offered = action_offered(material.can_request_deletion, &form.slot.model.read());
    if !offered && !on_demand().recorded {
        return rsx! {};
    }
    let submitting = form.clone();
    rsx! {
        FormDisclosureView {
            base: base.clone(),
            label: Msg::DeleteMaterialOpen,
            accessible_name: Some(Msg::DeleteMaterialName { title: material.title.clone(), position }),
            outcome: Msg::OutcomeMaterialDeletionRequested,
            offered,
            on_demand,
            DeletionRequestFormView {
                base,
                status,
                busy,
                remote_original: is_remote_original(&material.channel),
                onsubmit: move |_| submitting.submit(&id),
            }
        }
    }
}

#[cfg(all(test, feature = "server"))]
pub(crate) mod tests {
    use super::*;
    use crate::form::{FormModel, Submission};
    use crate::test_support::refusal;

    use ideapot_wire::{MessageCodeWire, OriginalKindWire, RefusalFieldWire, UiLocale};

    const TOPIC: Uuid = Uuid::from_u128(9);

    // ── What a pick makes of a file ──

    fn png() -> Picked {
        Picked::Original {
            filename: "scan.png".into(),
            kind: OriginalKind::Image,
            bytes: Rc::from(&b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"[..]),
        }
    }

    fn pdf() -> Picked {
        Picked::Original {
            filename: "brief.pdf".into(),
            kind: OriginalKind::Pdf,
            bytes: Rc::from(&b"%PDF-1.4"[..]),
        }
    }

    fn markdown() -> Picked {
        Picked::Markdown {
            filename: "notes.md".into(),
            body: "# Notes".into(),
        }
    }

    /// A registration model of the file input with `picked` chosen.
    fn picked_model(picked: Picked) -> FormModel<RegisterSpec> {
        let mut model = FormModel::<RegisterSpec>::default();
        model.edit(RegisterEdit::Picking);
        let pick = model.draft.file.pick;
        model.edit(RegisterEdit::Picked {
            pick,
            result: Ok(picked),
        });
        model
    }

    fn fields_of(issues: &Issues<RegisterField>) -> Vec<RegisterField> {
        [
            RegisterField::Input,
            RegisterField::Title,
            RegisterField::File,
            RegisterField::Interpretation,
            RegisterField::Position,
            RegisterField::OfflineKind,
            RegisterField::Context,
            RegisterField::Quote,
            RegisterField::RecorderInterpretation,
            RegisterField::MissingReason,
            RegisterField::Audience,
            RegisterField::OriginalLocation,
            RegisterField::OriginalVersion,
            RegisterField::AuthoredOn,
        ]
        .into_iter()
        .filter(|field| issues.message_of(*field).is_some())
        .collect()
    }

    fn sentence(msg: Msg) -> String {
        crate::i18n::Text::new(UiLocale::En).get(msg).into_owned()
    }

    #[test]
    fn registration_validation_reports_every_issue_in_field_order() {
        // Nothing entered: the title, the file and the audience, in screen order.
        let issues = register_validate(&RegisterDraft::default());
        assert_eq!(
            fields_of(&issues),
            [
                RegisterField::Title,
                RegisterField::File,
                RegisterField::Audience
            ]
        );
        assert_eq!(
            issues.first().map(|issue| issue.field),
            Some(RegisterField::Title),
            "the focus goes to the first on the screen"
        );
        assert_eq!(
            sentence(issues.message_of(RegisterField::Title).cloned().unwrap()),
            "Material title is required"
        );
        assert_eq!(
            sentence(issues.message_of(RegisterField::File).cloned().unwrap()),
            "Choose a non-empty UTF-8 .md file, a .pdf or .docx file, or a .png, .jpg or .webp image."
        );
        assert_eq!(
            sentence(issues.message_of(RegisterField::Audience).cloned().unwrap()),
            "Choose who can access this material"
        );
        // Through the model: nothing is sent or uploaded, and the count says so.
        let mut model = FormModel::<RegisterSpec>::default();
        assert_eq!(
            model.submit(TOPIC),
            Submission::Invalid(RegisterField::Title)
        );
        assert_eq!(model.status, Some(FormStatus::Invalid(3)));
        assert!(!model.uploading && !model.retry.pending);
        // A bad date is one more problem, after the others.
        let mut draft = RegisterDraft {
            title: "T".into(),
            audience: Some(crate::machine_text::AUDIENCE_ONLY_ME.into()),
            authored_on: "not a date".into(),
            file: picked_model(markdown()).draft.file,
            ..RegisterDraft::default()
        };
        assert_eq!(
            fields_of(&register_validate(&draft)),
            [RegisterField::AuthoredOn]
        );
        // A choice left blank on purpose is still a missing choice.
        draft.authored_on.clear();
        draft.audience = Some(String::new());
        assert_eq!(
            fields_of(&register_validate(&draft)),
            [RegisterField::Audience]
        );
        draft.audience = Some(crate::machine_text::AUDIENCE_ONLY_ME.into());
        assert!(register_validate(&draft).is_empty());
    }

    #[test]
    fn a_file_the_browser_refused_is_the_file_fields_problem_at_once_and_at_submit() {
        let mut model = FormModel::<RegisterSpec>::default();
        model.edit(RegisterEdit::Picking);
        assert!(model.draft.file.reading);
        let pick = model.draft.file.pick;
        // A stale read (an earlier pick) changes nothing.
        model.edit(RegisterEdit::Picked {
            pick: pick - 1,
            result: Err(Msg::OnlyRegistrationFiles),
        });
        assert!(model.draft.file.reading && model.draft.file.problem.is_none());
        model.edit(RegisterEdit::Picked {
            pick,
            result: Err(Msg::OnlyRegistrationFiles),
        });
        assert!(!model.draft.file.reading);
        let issues = register_validate(&model.draft);
        assert_eq!(
            sentence(issues.message_of(RegisterField::File).cloned().unwrap()),
            "Only .md, .pdf, .docx, .png, .jpg or .webp files are supported."
        );
        // Submitting while a file is still being read is not a request.
        model.edit(RegisterEdit::Picking);
        let issues = register_validate(&model.draft);
        assert_eq!(
            sentence(issues.message_of(RegisterField::File).cloned().unwrap()),
            "Reading file…"
        );
    }

    #[test]
    fn what_a_pick_makes_of_a_file() {
        // By name: a registration takes Markdown or an original; a new
        // version keeps the material's channel.
        assert_eq!(pick_name("a.md", Expect::Any), Ok(None));
        assert_eq!(pick_name("A.PDF", Expect::Any), Ok(Some(OriginalKind::Pdf)));
        assert_eq!(
            pick_name("a.gif", Expect::Any),
            Err(Msg::OnlyRegistrationFiles)
        );
        assert_eq!(pick_name("a.md", Expect::Markdown), Ok(None));
        assert_eq!(
            pick_name("a.pdf", Expect::Markdown),
            Err(Msg::OnlyMarkdownFiles)
        );
        assert_eq!(
            pick_name("a.pdf", Expect::Original(OriginalKind::Pdf)),
            Ok(Some(OriginalKind::Pdf))
        );
        assert_eq!(
            pick_name("a.docx", Expect::Original(OriginalKind::Pdf)),
            Err(Msg::OnlyPdf)
        );
        assert_eq!(
            pick_name("a.md", Expect::Original(OriginalKind::Image)),
            Err(Msg::OnlyImage)
        );
        // By bytes: the signature of the channel; Markdown is non-empty UTF-8.
        assert!(matches!(
            pick_bytes("a.pdf", Some(OriginalKind::Pdf), b"%PDF-1.4"),
            Ok(Picked::Original { .. })
        ));
        assert_eq!(
            pick_bytes("a.pdf", Some(OriginalKind::Pdf), b"PK\x03\x04"),
            Err(Msg::MismatchPdf)
        );
        assert_eq!(
            pick_bytes("scan.png", Some(OriginalKind::Image), b"\xFF\xD8\xFF"),
            Err(Msg::MismatchImage)
        );
        assert_eq!(
            pick_bytes("a.md", None, b"# Title"),
            Ok(Picked::Markdown {
                filename: "a.md".into(),
                body: "# Title".into()
            })
        );
        assert_eq!(pick_bytes("a.md", None, b" \n"), Err(Msg::MarkdownEmpty));
        assert_eq!(pick_bytes("a.md", None, b"\xFF\xFE"), Err(Msg::FileNotUtf8));
        // The file controls accept only the form's channels.
        assert_eq!(OriginalKind::Pdf.accept(), ".pdf");
        assert_eq!(OriginalKind::Docx.accept(), ".docx");
        assert_eq!(OriginalKind::Image.accept(), ".png,.jpg,.jpeg,.webp");
        assert_eq!(
            crate::machine_text::REGISTRATION_ACCEPT,
            ".md,.pdf,.docx,.png,.jpg,.jpeg,.webp"
        );
        assert_eq!(OriginalKind::of_filename("notes.md"), None);
        assert_eq!(OriginalKind::of_filename("anim.gif"), None);
        for name in ["scan.png", "Scan.JPG", "photo.jpeg", "photo.WebP"] {
            assert_eq!(OriginalKind::of_filename(name), Some(OriginalKind::Image));
        }
        assert_eq!(OriginalKind::of_channel("PDF"), Some(OriginalKind::Pdf));
        assert_eq!(OriginalKind::of_channel("Markdown"), None);
        let jpeg = b"\xFF\xD8\xFF\xE0\0\x10JFIF";
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
        let webp = b"RIFF\x1a\0\0\0WEBPVP8L";
        assert!(OriginalKind::Image.matches("scan.PNG", png));
        assert!(OriginalKind::Image.matches("scan.jpeg", jpeg));
        assert!(OriginalKind::Image.matches("scan.webp", webp));
        // The extension must name the format the signature shows.
        assert!(!OriginalKind::Image.matches("scan.png", jpeg));
        assert!(!OriginalKind::Image.matches("scan.webp", b"RIFF\x1a\0\0\0WAVEfmt "));
        assert!(!OriginalKind::Image.matches("scan.gif", b"GIF89a"));
    }

    #[test]
    fn image_fields_render_and_validate_only_for_an_image() {
        // An image takes an interpretation and its position, both required.
        let mut model = picked_model(png());
        model.edit(RegisterEdit::Title("Scan".into()));
        model.edit(RegisterEdit::Audience(
            crate::machine_text::AUDIENCE_ONLY_ME.into(),
        ));
        let issues = register_validate(&model.draft);
        assert_eq!(
            fields_of(&issues),
            [RegisterField::Interpretation, RegisterField::Position]
        );
        assert_eq!(
            sentence(issues.message_of(RegisterField::Position).cloned().unwrap()),
            "Enter the interpretation and its position in the image"
        );
        assert_eq!(
            model.submit(TOPIC),
            Submission::Invalid(RegisterField::Interpretation)
        );
        model.edit(RegisterEdit::Interpretation("The sign reads Exit".into()));
        model.edit(RegisterEdit::Position("top-right sign".into()));
        // Valid: the original is uploaded first, then the request carries both.
        assert!(matches!(model.submit(TOPIC), Submission::Upload(_)));

        // Positive control: Markdown and a PDF take neither field.
        for picked in [markdown(), pdf()] {
            let mut model = picked_model(picked);
            model.edit(RegisterEdit::Title("T".into()));
            model.edit(RegisterEdit::Audience(
                crate::machine_text::AUDIENCE_ONLY_ME.into(),
            ));
            assert!(register_validate(&model.draft).is_empty());
            assert!(!model.draft.applies(RegisterField::Interpretation));
            assert!(!model.draft.applies(RegisterField::Position));
        }
        // The controls follow: drawn for the image, not for Markdown.
        let drawn = |draft: RegisterDraft| render_register(draft, vec![], None);
        let html = drawn(picked_model(png()).draft);
        assert!(
            html.contains("id=\"register-material-interpretation\""),
            "{html}"
        );
        assert!(html.contains("id=\"register-material-position\""), "{html}");
        let html = drawn(picked_model(markdown()).draft);
        assert!(!html.contains("register-material-interpretation"), "{html}");
        assert!(!html.contains("register-material-position"), "{html}");
        // The selected original says what happens to it before it is uploaded.
        let html = drawn(picked_model(pdf()).draft);
        assert!(
            html.contains("PDF original: brief.pdf · 8 bytes."),
            "{html}"
        );
        assert!(html.contains("its text is then extracted"), "{html}");
    }

    #[test]
    fn offline_records_send_only_the_fields_their_kind_takes() {
        let draft = RegisterDraft {
            input: InputKind::Offline,
            context: "Mina (chair), Joon (note-taker)".into(),
            quote: "\"Draft by Friday\"".into(),
            recorder_interpretation: "Read as a deadline".into(),
            missing_reason: "Nobody took notes".into(),
            ..RegisterDraft::default()
        };
        let context = || "Mina (chair), Joon (note-taker)".to_owned();
        assert_eq!(
            offline_record(OfflineKind::Record, &draft),
            OfflineRecordWire {
                kind: "Record".into(),
                participation_context: context(),
                quote: Some("\"Draft by Friday\"".into()),
                interpretation: Some("Read as a deadline".into()),
                reason: None,
            }
        );
        assert_eq!(
            offline_record(OfflineKind::Explanation, &draft),
            OfflineRecordWire {
                kind: "Explanation".into(),
                participation_context: context(),
                quote: None,
                interpretation: Some("Read as a deadline".into()),
                reason: None,
            }
        );
        assert_eq!(
            offline_record(OfflineKind::Missing, &draft),
            OfflineRecordWire {
                kind: "Missing".into(),
                participation_context: context(),
                quote: None,
                interpretation: None,
                reason: Some("Nobody took notes".into()),
            }
        );
        // A direct record's blank interpretation is absent, not empty.
        let quoted = RegisterDraft {
            recorder_interpretation: "  ".into(),
            ..draft.clone()
        };
        assert_eq!(
            offline_record(OfflineKind::Record, &quoted).interpretation,
            None
        );
        for kind in OfflineKind::ALL {
            assert_eq!(OfflineKind::of_wire(kind.wire()), Some(kind));
        }
        assert_eq!(OfflineKind::of_wire("Direct record"), None);
        assert_eq!(OfflineKind::of_wire(""), None);

        // The whole request: an empty name and body, no attachment, the
        // record only.
        let mut model = FormModel::<RegisterSpec>::default();
        model.edit(RegisterEdit::Input(InputKind::Offline));
        model.edit(RegisterEdit::Title("Minutes".into()));
        model.edit(RegisterEdit::Audience(
            crate::machine_text::AUDIENCE_TOPIC_MEMBERS.into(),
        ));
        model.edit(RegisterEdit::OfflineKind(Some(OfflineKind::Explanation)));
        model.edit(RegisterEdit::Context(context()));
        model.edit(RegisterEdit::RecorderInterpretation(
            "Read as a deadline".into(),
        ));
        let Submission::Send(request) = model.submit(TOPIC) else {
            panic!("a request");
        };
        let WorkbenchActionWire::RegisterMaterial {
            filename,
            body,
            attachment,
            offline,
            interpretation,
            position,
            ..
        } = request.action
        else {
            panic!("a registration");
        };
        assert_eq!((filename.as_str(), body.as_str()), ("", ""));
        assert_eq!((attachment, interpretation, position), (None, None, None));
        assert_eq!(
            offline.map(|record| record.kind),
            Some("Explanation".to_owned())
        );
    }

    #[test]
    fn offline_client_errors_name_each_blank_required_control() {
        let offline = |kind| {
            let mut draft = RegisterDraft {
                input: InputKind::Offline,
                title: "Minutes".into(),
                audience: Some(crate::machine_text::AUDIENCE_ONLY_ME.into()),
                ..RegisterDraft::default()
            };
            draft.offline_kind = kind;
            register_validate(&draft)
        };
        let said = |issues: &Issues<RegisterField>, field| {
            sentence(issues.message_of(field).cloned().expect("a problem"))
        };
        // No kind and no context: both named, kind first, no file asked for.
        let issues = offline(None);
        assert_eq!(
            fields_of(&issues),
            [RegisterField::OfflineKind, RegisterField::Context]
        );
        assert_eq!(
            said(&issues, RegisterField::OfflineKind),
            "Choose the kind of offline record"
        );
        assert_eq!(
            said(&issues, RegisterField::Context),
            "Enter who took part and in which role"
        );
        for (kind, field, message) in [
            (
                OfflineKind::Record,
                RegisterField::Quote,
                "Enter the direct quote of the record",
            ),
            (
                OfflineKind::Explanation,
                RegisterField::RecorderInterpretation,
                "Enter the recorder's interpretation",
            ),
            (
                OfflineKind::Missing,
                RegisterField::MissingReason,
                "Enter why no record exists",
            ),
        ] {
            let issues = offline(Some(kind));
            assert_eq!(fields_of(&issues), [RegisterField::Context, field]);
            assert_eq!(said(&issues, field), message);
        }
        // A whitespace-only context is blank; a direct record's interpretation is optional.
        let draft = RegisterDraft {
            input: InputKind::Offline,
            title: "Minutes".into(),
            audience: Some(crate::machine_text::AUDIENCE_ONLY_ME.into()),
            offline_kind: Some(OfflineKind::Record),
            context: " \n ".into(),
            quote: "Draft by Friday".into(),
            ..RegisterDraft::default()
        };
        assert_eq!(
            fields_of(&register_validate(&draft)),
            [RegisterField::Context]
        );
        let draft = RegisterDraft {
            context: "Mina (chair)".into(),
            ..draft
        };
        assert!(register_validate(&draft).is_empty());
    }

    #[test]
    fn a_hidden_branch_keeps_its_text_but_neither_checks_nor_sends_it() {
        let mut model = FormModel::<RegisterSpec>::default();
        model.edit(RegisterEdit::Title("Brief".into()));
        model.edit(RegisterEdit::Audience(
            crate::machine_text::AUDIENCE_ONLY_ME.into(),
        ));
        // Text of the branches the registration is not on.
        model.edit(RegisterEdit::Context("Hidden context".into()));
        model.edit(RegisterEdit::Quote("Hidden quote".into()));
        model.edit(RegisterEdit::OfflineKind(Some(OfflineKind::Record)));
        model.edit(RegisterEdit::Interpretation("Hidden interpretation".into()));
        model.edit(RegisterEdit::Position("Hidden position".into()));
        model.edit(RegisterEdit::Picking);
        let pick = model.draft.file.pick;
        model.edit(RegisterEdit::Picked {
            pick,
            result: Ok(markdown()),
        });
        // A Markdown file: none of those is checked or sent.
        assert!(register_validate(&model.draft).is_empty());
        let Submission::Send(request) = model.submit(TOPIC) else {
            panic!("a request");
        };
        let WorkbenchActionWire::RegisterMaterial {
            filename,
            body,
            interpretation,
            position,
            offline,
            ..
        } = request.action
        else {
            panic!("a registration");
        };
        assert_eq!((filename.as_str(), body.as_str()), ("notes.md", "# Notes"));
        assert_eq!((interpretation, position, offline), (None, None, None));
        // The text is still in the draft, and comes back with its branch.
        assert_eq!(model.draft.context, "Hidden context");
        assert_eq!(model.draft.interpretation, "Hidden interpretation");
        model.edit(RegisterEdit::Input(InputKind::Offline));
        assert_eq!(model.draft.context, "Hidden context");
        assert_eq!(model.draft.quote, "Hidden quote");
        // And now the offline record is what is checked and sent, not the file.
        assert_eq!(model.draft.file.picked, None);
        assert!(!model.draft.applies(RegisterField::File));
        assert!(model.draft.applies(RegisterField::Quote));
    }

    #[test]
    fn choosing_the_git_branch_is_no_input_of_the_registration_form() {
        let mut model = FormModel::<RegisterSpec>::default();
        choose_input(&mut model, InputKind::Git);
        assert_eq!(model.draft.input, InputKind::Git);
        assert!(!model.holds_input());
        choose_input(&mut model, InputKind::File);
        assert_eq!(model.draft.input, InputKind::File);
        assert!(!model.holds_input());
        // Any branch chosen without a word is still what it was.
        for input in [
            InputKind::Offline,
            InputKind::Online,
            InputKind::Git,
            InputKind::Conversation,
            InputKind::File,
        ] {
            choose_input(&mut model, input);
            assert_eq!(model.draft.input, input);
            assert!(!model.holds_input(), "{input:?}");
        }
        // What the member wrote elsewhere keeps counting through the Git
        // branch and after it.
        let mut written = FormModel::<RegisterSpec>::default();
        written.edit(RegisterEdit::Title("Kept".into()));
        choose_input(&mut written, InputKind::Git);
        assert!(written.holds_input());
        choose_input(&mut written, InputKind::Offline);
        assert!(written.holds_input());
        assert_eq!(written.draft.title, "Kept");
    }

    #[test]
    fn leaving_the_file_branch_drops_the_chosen_file() {
        let mut model = picked_model(pdf());
        model.edit(RegisterEdit::Title("T".into()));
        // An upload's reference is dropped with the file.
        model.draft.file.attachment = Some(crate::form::tests::sample_attachment());
        let control = model.draft.file.control;
        for input in [
            InputKind::Offline,
            InputKind::Online,
            InputKind::Git,
            InputKind::Conversation,
        ] {
            model.edit(RegisterEdit::Input(input));
            assert_eq!(model.draft.file.picked, None, "{input:?}");
            assert_eq!(model.draft.file.attachment, None, "{input:?}");
            assert!(model.draft.file.control > control, "the control is emptied");
            // Back on the file branch, nothing is chosen.
            model.edit(RegisterEdit::Input(InputKind::File));
            assert_eq!(model.draft.file.picked, None);
            assert_eq!(model.draft.title, "T", "other text stays");
            model.edit(RegisterEdit::Picking);
            let pick = model.draft.file.pick;
            model.edit(RegisterEdit::Picked {
                pick,
                result: Ok(pdf()),
            });
            model.draft.file.attachment = Some(crate::form::tests::sample_attachment());
        }
        // The control follows the counter: a new generation is a new control.
        let html = render_register(model.draft.clone(), vec![], None);
        assert!(html.contains("type=\"file\""), "{html}");
        let offline = RegisterDraft {
            input: InputKind::Offline,
            ..model.draft
        };
        let html = render_register(offline, vec![], None);
        assert!(!html.contains("type=\"file\""), "{html}");
    }

    #[test]
    fn changing_the_offline_kind_clears_problems_that_no_longer_apply() {
        let mut model = FormModel::<RegisterSpec>::default();
        model.edit(RegisterEdit::Input(InputKind::Offline));
        model.edit(RegisterEdit::Title("T".into()));
        model.edit(RegisterEdit::Audience(
            crate::machine_text::AUDIENCE_ONLY_ME.into(),
        ));
        model.edit(RegisterEdit::OfflineKind(Some(OfflineKind::Record)));
        assert_eq!(
            model.submit(TOPIC),
            Submission::Invalid(RegisterField::Context)
        );
        assert_eq!(
            fields_of(&model.issues),
            [RegisterField::Context, RegisterField::Quote]
        );
        // The kind decides which fields apply: the quote's problem goes, the
        // context's stays, and the count follows.
        model.edit(RegisterEdit::OfflineKind(Some(OfflineKind::Missing)));
        assert_eq!(fields_of(&model.issues), [RegisterField::Context]);
        assert_eq!(model.status, Some(FormStatus::Invalid(1)));
        // A server sentence keeps its place until its own field is edited.
        model.issues = Issues::new(vec![Issue {
            field: RegisterField::OfflineKind,
            message: Msg::Refused(refusal(MessageCodeWire::OnlyMissingTakesReason)),
        }]);
        model.edit(RegisterEdit::OfflineKind(Some(OfflineKind::Record)));
        assert!(model
            .issues
            .message_of(RegisterField::OfflineKind)
            .is_none());
        // Moving to the file branch clears every offline problem too.
        model.issues = register_validate(&model.draft);
        assert!(model.issues.message_of(RegisterField::Context).is_some());
        model.edit(RegisterEdit::Input(InputKind::File));
        assert!(model.issues.message_of(RegisterField::Context).is_none());
    }

    #[test]
    fn a_new_registration_keeps_the_input_kind_and_asks_for_the_audience_again() {
        let mut model = FormModel::<RegisterSpec>::default();
        model.edit(RegisterEdit::Input(InputKind::Offline));
        model.edit(RegisterEdit::Title("Minutes".into()));
        model.edit(RegisterEdit::Audience(
            crate::machine_text::AUDIENCE_ONLY_ME.into(),
        ));
        model.edit(RegisterEdit::OfflineKind(Some(OfflineKind::Missing)));
        model.edit(RegisterEdit::Context("Mina (chair)".into()));
        model.edit(RegisterEdit::MissingReason("Nobody took notes".into()));
        let Submission::Send(_) = model.submit(TOPIC) else {
            panic!("a request");
        };
        let generation = model.generation;
        let _ = model.settle(generation, Ok(Uuid::from_u128(1)));
        assert_eq!(model.draft.input, InputKind::Offline, "the input stays");
        assert_eq!(model.draft.title, "");
        assert_eq!(model.draft.context, "");
        assert_eq!(model.draft.offline_kind, None);
        assert_eq!(
            model.draft.audience, None,
            "the sharing default fills it again"
        );
        // The default is taken only while the member has not chosen.
        model.edit(RegisterEdit::AudienceDefault(
            crate::machine_text::AUDIENCE_TOPIC_MEMBERS.into(),
        ));
        assert_eq!(
            model.draft.audience.as_deref(),
            Some(crate::machine_text::AUDIENCE_TOPIC_MEMBERS)
        );
        model.edit(RegisterEdit::Audience(String::new()));
        model.edit(RegisterEdit::AudienceDefault(
            crate::machine_text::AUDIENCE_ONLY_ME.into(),
        ));
        assert_eq!(
            model.draft.audience.as_deref(),
            Some(""),
            "an explicit choice wins"
        );
    }

    #[test]
    fn a_policy_default_never_counts_as_the_members_unsent_input() {
        let mut model = FormModel::<RegisterSpec>::default();
        model.edit_implied(RegisterEdit::AudienceDefault(
            crate::machine_text::AUDIENCE_TOPIC_MEMBERS.into(),
        ));
        assert!(
            !model.holds_input(),
            "an untouched form the policy defaulted holds nothing"
        );
        // The member's own choice afterwards still counts.
        model.edit(RegisterEdit::Audience(
            crate::machine_text::AUDIENCE_ONLY_ME.into(),
        ));
        assert!(model.holds_input());
        // After a confirmed registration the form is reset — exactly a
        // fresh, untouched model — and takes the default again without
        // reporting unsent input.
        let mut reset = FormModel::<RegisterSpec>::default();
        reset.edit_implied(RegisterEdit::AudienceDefault(
            crate::machine_text::AUDIENCE_ONLY_ME.into(),
        ));
        assert!(!reset.holds_input(), "the reset form holds nothing");
        // A form the member already touched takes the default in its
        // baseline field too: clearing the member's own input then returns
        // the form to holding nothing.
        let mut touched = FormModel::<RegisterSpec>::default();
        touched.edit(RegisterEdit::Title("Touched".into()));
        touched.edit_implied(RegisterEdit::AudienceDefault(
            crate::machine_text::AUDIENCE_TOPIC_MEMBERS.into(),
        ));
        assert_eq!(
            touched.draft.audience.as_deref(),
            Some(crate::machine_text::AUDIENCE_TOPIC_MEMBERS)
        );
        assert!(touched.holds_input());
        touched.edit(RegisterEdit::Title(String::new()));
        assert!(
            !touched.holds_input(),
            "only the member's own field was input"
        );
    }

    // ── A new version ──

    fn version_ctx(original: Option<OriginalKind>, version: u64) -> VersionCtx {
        VersionCtx {
            material_id: Uuid::from_u128(5),
            version,
            original,
            offline: None,
        }
    }

    fn version_fields(issues: &Issues<VersionField>) -> Vec<VersionField> {
        [
            VersionField::Quote,
            VersionField::RecorderInterpretation,
            VersionField::File,
            VersionField::Interpretation,
            VersionField::Position,
            VersionField::Reason,
        ]
        .into_iter()
        .filter(|field| issues.message_of(*field).is_some())
        .collect()
    }

    #[test]
    fn version_validation_names_the_file_and_the_reason() {
        let said = |issues: &Issues<VersionField>, field| {
            sentence(issues.message_of(field).cloned().expect("a problem"))
        };
        // A Markdown material takes Markdown.
        let draft = VersionSpec::initial(&version_ctx(None, 2));
        let issues = version_validate(&draft);
        assert_eq!(
            version_fields(&issues),
            [VersionField::File, VersionField::Reason]
        );
        assert_eq!(
            said(&issues, VersionField::File),
            "Choose a non-empty UTF-8 .md file."
        );
        assert_eq!(
            said(&issues, VersionField::Reason),
            "Reason for new version is required"
        );
        // An original keeps its channel.
        for (original, required) in [
            (OriginalKind::Pdf, "Choose a .pdf file."),
            (OriginalKind::Docx, "Choose a .docx file."),
        ] {
            let issues = version_validate(&VersionSpec::initial(&version_ctx(Some(original), 1)));
            assert_eq!(said(&issues, VersionField::File), required);
            assert_eq!(
                version_fields(&issues),
                [VersionField::File, VersionField::Reason]
            );
        }
        // An image also takes its interpretation and position.
        let image = VersionSpec::initial(&version_ctx(Some(OriginalKind::Image), 1));
        let issues = version_validate(&image);
        assert_eq!(
            version_fields(&issues),
            [
                VersionField::File,
                VersionField::Interpretation,
                VersionField::Position,
                VersionField::Reason
            ]
        );
        assert_eq!(
            said(&issues, VersionField::File),
            "Choose a .png, .jpg or .webp file."
        );
        // The version is pinned at the first touch and a later read does not move it.
        let mut model = FormModel::<VersionSpec>::default();
        let ctx = version_ctx(Some(OriginalKind::Pdf), 2);
        assert_eq!(model.shown(&ctx).version, Some(2));
        model.pin(&ctx);
        model.edit(VersionEdit::Reason("A newer scan".into()));
        assert_eq!(
            model
                .shown(&version_ctx(Some(OriginalKind::Pdf), 5))
                .version,
            Some(2)
        );
        model.edit(VersionEdit::Picking);
        let pick = model.draft.file.pick;
        model.edit(VersionEdit::Picked {
            pick,
            result: Ok(pdf()),
        });
        let Submission::Upload(upload) = model.submit(TOPIC) else {
            panic!("the original is uploaded first");
        };
        assert_eq!(upload.filename, "brief.pdf");
        assert_eq!(
            upload.target_material_id,
            Some(model.draft.material_id),
            "a revision's upload names the material it revises"
        );
        let generation = model.generation;
        let _ = model.uploaded(generation, Ok(crate::form::tests::sample_attachment()));
        let Submission::Send(request) = model.submit(TOPIC) else {
            panic!("a request");
        };
        let WorkbenchActionWire::ReviseMaterial {
            material_id,
            version,
            reason,
            attachment,
            ..
        } = request.action
        else {
            panic!("a new version");
        };
        assert_eq!(
            (material_id, version, reason.as_str()),
            (Uuid::from_u128(5), 2, "A newer scan")
        );
        assert_eq!(attachment, Some(crate::form::tests::sample_attachment()));
        // The server's file refusals name the control the material takes.
        let markdown = VersionSpec::initial(&version_ctx(None, 1));
        let pdf_draft = VersionSpec::initial(&version_ctx(Some(OriginalKind::Pdf), 1));
        let in_version =
            |draft: &VersionDraft, code| VersionSpec::server_field_in(draft, refusal(code));
        assert_eq!(
            in_version(&markdown, MessageCodeWire::MarkdownEmpty),
            Some(VersionField::File)
        );
        assert_eq!(
            in_version(
                &pdf_draft,
                MessageCodeWire::OriginalTooLarge {
                    kind: OriginalKindWire::Pdf
                }
            ),
            Some(VersionField::File)
        );
        assert_eq!(
            in_version(
                &markdown,
                MessageCodeWire::OriginalTooLarge {
                    kind: OriginalKindWire::Pdf
                }
            ),
            None
        );
        assert_eq!(
            in_version(
                &pdf_draft,
                MessageCodeWire::Required {
                    field: RefusalFieldWire::VersionReason
                }
            ),
            Some(VersionField::Reason)
        );
        // Interpretation refusals link only where an image form draws them.
        assert_eq!(
            in_version(&pdf_draft, MessageCodeWire::InterpretationRequired),
            None
        );
        assert_eq!(
            in_version(&image, MessageCodeWire::InterpretationRequired),
            Some(VersionField::Interpretation)
        );
    }

    #[test]
    fn withdraw_and_report_require_a_reason() {
        for (spec_withdraws, name) in [(true, "withdrawal"), (false, "report")] {
            let draft = SourceChangeDraft {
                material_id: Uuid::from_u128(5),
                reason: " ".into(),
            };
            let issues = source_change_validate(&draft);
            assert_eq!(issues.len(), 1, "{name}");
            assert_eq!(
                sentence(
                    issues
                        .message_of(SourceChangeField::Reason)
                        .cloned()
                        .unwrap()
                ),
                "A reason is required",
                "{name}"
            );
            let draft = SourceChangeDraft {
                reason: "Source unavailable".into(),
                ..draft
            };
            assert!(source_change_validate(&draft).is_empty(), "{name}");
            let request = if spec_withdraws {
                WithdrawSpec::request(TOPIC, &draft)
            } else {
                ReportSpec::request(TOPIC, &draft)
            };
            match (spec_withdraws, request.action) {
                (
                    true,
                    WorkbenchActionWire::WithdrawMaterial {
                        material_id,
                        reason,
                    },
                )
                | (
                    false,
                    WorkbenchActionWire::ReportMaterialAccessLost {
                        material_id,
                        reason,
                    },
                ) => {
                    assert_eq!(material_id, Uuid::from_u128(5));
                    assert_eq!(reason, "Source unavailable");
                }
                other => panic!("{name}: {other:?}"),
            }
        }
        // The server's refusal is tied to the one field.
        assert_eq!(
            WithdrawSpec::server_field(refusal(MessageCodeWire::Required {
                field: RefusalFieldWire::Reason
            })),
            Some(SourceChangeField::Reason)
        );
        assert_eq!(
            WithdrawSpec::server_field(refusal(MessageCodeWire::Required {
                field: RefusalFieldWire::VersionReason
            })),
            None
        );
        // The form starts from the material it is about.
        let id = Uuid::from_u128(5);
        assert_eq!(WithdrawSpec::initial(&id).material_id, id);
        assert_eq!(ReportSpec::initial(&id).material_id, id);
    }

    #[test]
    fn an_unconfirmed_action_stays_offered_until_confirmed() {
        let id = Uuid::from_u128(5);
        let mut model = FormModel::<WithdrawSpec>::default();
        // Not allowed and nothing in flight: not offered (positive control
        // for the rule below).
        assert!(!action_offered(false, &model));
        assert!(action_offered(true, &model));
        // The member withdraws; the answer is lost. The next read says the
        // permission is gone, but the form that confirms the request stays.
        model.pin(&id);
        model.edit(SourceChangeEdit("Wrong file".into()));
        let Submission::Send(first) = model.submit(TOPIC) else {
            panic!("a request");
        };
        assert!(action_offered(false, &model), "in flight");
        let generation = model.generation;
        let lost =
            ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()));
        let _ = model.settle(generation, Err(lost));
        assert!(model.retry.unknown);
        assert!(action_offered(false, &model), "unknown outcome");
        // The same input confirms it with the same request.
        let Submission::Send(again) = model.submit(TOPIC) else {
            panic!("the same request again");
        };
        assert_eq!(*again, *first);
        // Once confirmed the opener goes, with the permission.
        let generation = model.generation;
        let _ = model.settle(generation, Ok(id));
        assert!(!action_offered(false, &model), "confirmed");
        // A refused request is not an unknown one: nothing keeps it offered.
        let mut refused = FormModel::<WithdrawSpec>::default();
        refused.pin(&id);
        refused.edit(SourceChangeEdit("Why".into()));
        let _ = refused.submit(TOPIC);
        let generation = refused.generation;
        let _ = refused.settle(
            generation,
            Err(crate::test_support::coded(
                ideapot_wire::MessageCodeWire::InvalidRequest,
            )),
        );
        assert!(!action_offered(false, &refused));
        // An original being uploaded is a request under way too.
        let uploading = FormModel::<RegisterSpec> {
            uploading: true,
            ..FormModel::default()
        };
        assert!(action_offered(false, &uploading));
    }

    // ── What the forms draw ──

    #[derive(Clone, PartialEq)]
    struct RegisterShown {
        draft: RegisterDraft,
        issues: Vec<Issue<RegisterField>>,
        status: Option<FormStatus>,
        locale: UiLocale,
    }

    #[component]
    fn RegisterHarness(shown: RegisterShown) -> Element {
        use_context_provider(|| shown.locale);
        rsx! {
            RegisterMaterialFormView {
                base: "register-material",
                topic_id: Uuid::from_u128(1),
                draft: shown.draft.clone(),
                issues: Issues::new(shown.issues.clone()),
                status: shown.status.clone(),
                busy: false,
                connector: rsx! { p { id: "online-branch", "the connector branch" } },
            }
        }
    }

    pub(crate) fn render_register_in(
        draft: RegisterDraft,
        issues: Vec<Issue<RegisterField>>,
        status: Option<FormStatus>,
        locale: UiLocale,
    ) -> String {
        let mut vdom = VirtualDom::new_with_props(
            RegisterHarness,
            RegisterHarnessProps {
                shown: RegisterShown {
                    draft,
                    issues,
                    status,
                    locale,
                },
            },
        );
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn render_register(
        draft: RegisterDraft,
        issues: Vec<Issue<RegisterField>>,
        status: Option<FormStatus>,
    ) -> String {
        render_register_in(draft, issues, status, UiLocale::En)
    }

    #[derive(Clone, PartialEq)]
    struct VersionShown {
        original: Option<OriginalKind>,
        draft: VersionDraft,
        issues: Vec<Issue<VersionField>>,
        status: Option<FormStatus>,
        locale: UiLocale,
    }

    #[component]
    fn VersionHarness(shown: VersionShown) -> Element {
        use_context_provider(|| shown.locale);
        rsx! {
            VersionFormView {
                base: "revise-material-5",
                original: shown.original,
                draft: shown.draft.clone(),
                issues: Issues::new(shown.issues.clone()),
                status: shown.status.clone(),
                busy: false,
            }
        }
    }

    pub(crate) fn render_version_in(
        original: Option<OriginalKind>,
        issues: Vec<Issue<VersionField>>,
        status: Option<FormStatus>,
        locale: UiLocale,
    ) -> String {
        let mut vdom = VirtualDom::new_with_props(
            VersionHarness,
            VersionHarnessProps {
                shown: VersionShown {
                    original,
                    draft: VersionSpec::initial(&version_ctx(original, 1)),
                    issues,
                    status,
                    locale,
                },
            },
        );
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[derive(Clone, PartialEq)]
    struct SourceChangeShown {
        withdrawal: bool,
        issues: Vec<Issue<SourceChangeField>>,
        status: Option<FormStatus>,
        locale: UiLocale,
    }

    #[component]
    fn SourceChangeHarness(shown: SourceChangeShown) -> Element {
        use_context_provider(|| shown.locale);
        rsx! {
            SourceChangeFormView {
                base: if shown.withdrawal { "withdraw-material-5" } else { "report-location-5" },
                withdrawal: shown.withdrawal,
                draft: SourceChangeDraft::default(),
                issues: Issues::new(shown.issues.clone()),
                status: shown.status.clone(),
                busy: false,
            }
        }
    }

    pub(crate) fn render_source_change_in(
        withdrawal: bool,
        issues: Vec<Issue<SourceChangeField>>,
        status: Option<FormStatus>,
        locale: UiLocale,
    ) -> String {
        let mut vdom = VirtualDom::new_with_props(
            SourceChangeHarness,
            SourceChangeHarnessProps {
                shown: SourceChangeShown {
                    withdrawal,
                    issues,
                    status,
                    locale,
                },
            },
        );
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[derive(Clone, PartialEq)]
    struct DeleteShown {
        remote_original: bool,
        locale: UiLocale,
    }

    #[component]
    fn DeleteHarness(shown: DeleteShown) -> Element {
        use_context_provider(|| shown.locale);
        rsx! {
            DeletionRequestFormView {
                base: "delete-material-5",
                status: None,
                busy: false,
                remote_original: shown.remote_original,
            }
        }
    }

    fn render_delete(remote_original: bool, locale: UiLocale) -> String {
        let mut vdom = VirtualDom::new_with_props(
            DeleteHarness,
            DeleteHarnessProps {
                shown: DeleteShown {
                    remote_original,
                    locale,
                },
            },
        );
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn the_remote_original_sentence_is_said_before_the_request_only_for_a_remote_material() {
        for (locale, sentence, impact) in [
            (
                UiLocale::En,
                "The remote original stays as it is. Only IdeaPot&#39;s copy is deleted.",
                "nobody can open, share, cite or reuse this text again",
            ),
            (
                UiLocale::Ko,
                "원격 원본은 그대로 남아 있으며 IdeaPot의 사본만 지워집니다.",
                "더 이상 열람·공유·인용·재사용할 수 없고",
            ),
        ] {
            let remote = render_delete(true, locale);
            assert!(remote.contains(impact), "{remote}");
            assert!(remote.contains(sentence), "{remote}");
            let local = render_delete(false, locale);
            assert!(local.contains(impact), "{local}");
            assert!(!local.contains(sentence), "{local}");
        }
    }

    #[test]
    fn a_material_is_remote_by_its_channel_whatever_the_online_field_says() {
        // An administrator who did not register the material reads no `online`
        // field; the channel is what every reader gets.
        for channel in ["Online material", "Git document", "Slack conversation"] {
            let mut material = crate::form::tests::fixtures::material(1, "Spec", 1);
            material.channel = channel.into();
            material.online = None;
            assert!(is_remote_original(&material.channel), "{channel}");
            let html = render_delete(is_remote_original(&material.channel), UiLocale::En);
            assert!(
                html.contains("The remote original stays as it is"),
                "{html}"
            );
        }
        for channel in ["Markdown", "PDF", "DOCX", "Image", "Offline record"] {
            assert!(!is_remote_original(channel), "{channel}");
        }
    }

    /// A refusal of `code` on `field`, as the form holds it.
    fn issue<F>(field: F, code: MessageCodeWire) -> Issue<F> {
        Issue {
            field,
            message: Msg::Refused(refusal(code)),
        }
    }

    /// Whether `html` shows `sentence` as the error of the control `id`,
    /// linked both ways, as it came.
    fn linked(html: &str, id: &str, message: &str) -> bool {
        let Some(at) = html.find(&format!(" id=\"{id}\"")) else {
            return false;
        };
        let open = html[..at].rfind('<').unwrap_or(0);
        let tag = &html[open..at + html[at..].find('>').unwrap_or(0)];
        let sentence = message
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('\'', "&#39;");
        tag.contains("aria-invalid=\"true\"")
            && tag.contains(&format!("{id}-error"))
            && html.contains(&format!(
                "<p id=\"{id}-error\" class=\"input-control__error\">{sentence}</p>"
            ))
    }

    /// The registrations a server sentence may come back to: each branch,
    /// each kind of offline record, an image and Markdown.
    fn register_branches() -> Vec<RegisterDraft> {
        let mut branches = vec![
            picked_model(markdown()).draft,
            picked_model(png()).draft,
            picked_model(pdf()).draft,
            RegisterDraft {
                input: InputKind::Offline,
                ..RegisterDraft::default()
            },
        ];
        for kind in OfflineKind::ALL {
            branches.push(RegisterDraft {
                input: InputKind::Offline,
                offline_kind: Some(kind),
                ..RegisterDraft::default()
            });
        }
        branches
    }

    fn version_branches() -> Vec<VersionDraft> {
        [
            None,
            Some(OriginalKind::Pdf),
            Some(OriginalKind::Docx),
            Some(OriginalKind::Image),
        ]
        .into_iter()
        .map(|original| VersionSpec::initial(&version_ctx(original, 1)))
        .collect()
    }

    /// Whether any material form maps the refusal of `code` to a field.
    fn a_material_form_maps(code: MessageCodeWire) -> bool {
        let refused = refusal(code);
        register_branches()
            .iter()
            .any(|draft| RegisterSpec::server_field_in(draft, refused).is_some())
            || version_branches()
                .iter()
                .any(|draft| VersionSpec::server_field_in(draft, refused).is_some())
            || WithdrawSpec::server_field(refused).is_some()
    }

    /// Whether the refusal of `code` shows, as the catalog words it, on the
    /// control of its field of every rendered material form that maps it (each
    /// branch of the registration, each kind of new version, the withdrawal and
    /// the report), and on at least one.
    pub(crate) fn server_code_is_linked(code: MessageCodeWire) -> bool {
        let refused = refusal(code);
        let sentence = crate::test_support::said(code);
        let mut results = Vec::new();
        let status = Some(FormStatus::Rejected(refused));
        for draft in register_branches() {
            if let Some(field) = RegisterSpec::server_field_in(&draft, refused) {
                let html = render_register(draft, vec![issue(field, code)], status.clone());
                results.push(linked(
                    &html,
                    &RegisterSpec::field_id(field, "register-material"),
                    &sentence,
                ));
            }
        }
        for draft in version_branches() {
            if let Some(field) = VersionSpec::server_field_in(&draft, refused) {
                let html = render_version_in(
                    draft.original,
                    vec![issue(field, code)],
                    status.clone(),
                    UiLocale::En,
                );
                results.push(linked(
                    &html,
                    &VersionSpec::field_id(field, "revise-material-5"),
                    &sentence,
                ));
            }
        }
        for (withdrawal, base) in [(true, "withdraw-material-5"), (false, "report-location-5")] {
            if let Some(field) = WithdrawSpec::server_field(refused) {
                let html = render_source_change_in(
                    withdrawal,
                    vec![issue(field, code)],
                    status.clone(),
                    UiLocale::En,
                );
                results.push(linked(
                    &html,
                    &WithdrawSpec::field_id(field, base),
                    &sentence,
                ));
            }
        }
        results.iter().any(|linked| *linked) && results.iter().all(|linked| *linked)
    }

    #[test]
    fn every_material_refusal_code_is_linked_on_a_rendered_field() {
        let mut mapped = 0;
        for code in MessageCodeWire::SAMPLES {
            // The codes are shared with the other authoring forms: one that no
            // material form draws is not an error here.
            if a_material_form_maps(*code) {
                assert!(server_code_is_linked(*code), "unlinked: {code:?}");
                mapped += 1;
            }
        }
        assert!(mapped >= 15, "the material codes are checked: {mapped}");
        // Every input rule on every field a material form draws names that
        // field's control, whatever limit the input budget sets.
        let mut by_field = 0;
        for field in [
            RefusalFieldWire::MaterialTitle,
            RefusalFieldWire::Audience,
            RefusalFieldWire::Interpretation,
            RefusalFieldWire::Position,
            RefusalFieldWire::OfflineKind,
            RefusalFieldWire::ParticipationContext,
            RefusalFieldWire::DirectQuote,
            RefusalFieldWire::RecorderInterpretation,
            RefusalFieldWire::MissingReason,
            RefusalFieldWire::VersionReason,
            RefusalFieldWire::Reason,
        ] {
            for code in [
                MessageCodeWire::Required { field },
                MessageCodeWire::Choose { field },
                MessageCodeWire::ControlCharacters { field },
                MessageCodeWire::OneLine { field },
                MessageCodeWire::TooLong { field, limit: 77 },
                MessageCodeWire::MarkerLine { field },
                MessageCodeWire::DateFormat { field },
            ] {
                assert!(a_material_form_maps(code), "no form maps {code:?}");
                assert!(server_code_is_linked(code), "unlinked: {code:?}");
                by_field += 1;
            }
        }
        assert_eq!(by_field, 77);
        // A limit names the control of the branch that draws it.
        let image = picked_model(png()).draft;
        let record = RegisterDraft {
            input: InputKind::Offline,
            offline_kind: Some(OfflineKind::Record),
            ..RegisterDraft::default()
        };
        for (draft, field_of_code, limit, field) in [
            (
                &image,
                RefusalFieldWire::Interpretation,
                4000,
                RegisterField::Interpretation,
            ),
            (
                &image,
                RefusalFieldWire::Position,
                200,
                RegisterField::Position,
            ),
            (
                &record,
                RefusalFieldWire::RecorderInterpretation,
                4000,
                RegisterField::RecorderInterpretation,
            ),
            (
                &record,
                RefusalFieldWire::DirectQuote,
                20000,
                RegisterField::Quote,
            ),
            (
                &record,
                RefusalFieldWire::ParticipationContext,
                1000,
                RegisterField::Context,
            ),
        ] {
            let code = MessageCodeWire::TooLong {
                field: field_of_code,
                limit,
            };
            assert_eq!(
                RegisterSpec::server_field_in(draft, refusal(code)),
                Some(field),
                "{code:?}"
            );
            assert!(server_code_is_linked(code), "{code:?}");
        }
        // But never to a control the branch does not draw.
        let pdf_draft = picked_model(pdf()).draft;
        let too_long = |field, limit| refusal(MessageCodeWire::TooLong { field, limit });
        assert_eq!(
            RegisterSpec::server_field_in(&pdf_draft, too_long(RefusalFieldWire::Position, 200)),
            None
        );
        assert_eq!(
            RegisterSpec::server_field_in(&image, too_long(RefusalFieldWire::DirectQuote, 20000)),
            None
        );
        assert_eq!(
            RegisterSpec::server_field_in(
                &image,
                too_long(RefusalFieldWire::RecorderInterpretation, 4000)
            ),
            None
        );
        // Unmapped and transport refusals are tied to nothing, and neither is
        // a code this build does not know.
        for code in [
            MessageCodeWire::NotFound,
            MessageCodeWire::Unavailable,
            MessageCodeWire::ContextChanged,
            MessageCodeWire::Required {
                field: RefusalFieldWire::Purpose,
            },
        ] {
            assert!(!server_code_is_linked(code), "{code:?}");
            assert_eq!(RegisterSpec::server_field(refusal(code)), None, "{code:?}");
        }
        assert_eq!(RegisterSpec::server_field(Rejection::unknown()), None);
        assert_eq!(VersionSpec::server_field(Rejection::unknown()), None);
        assert_eq!(WithdrawSpec::server_field(Rejection::unknown()), None);
        // An offline record takes no file; the refusal asks for another input.
        assert_eq!(
            RegisterSpec::server_field_in(&record, refusal(MessageCodeWire::OfflineTakesNoFile)),
            Some(RegisterField::Input)
        );
        // The refusal of an empty Markdown file names the file control.
        let markdown_draft = picked_model(markdown()).draft;
        assert_eq!(
            RegisterSpec::server_field_in(&markdown_draft, refusal(MessageCodeWire::MarkdownEmpty)),
            Some(RegisterField::File)
        );
        assert_eq!(
            RegisterSpec::server_field_in(&record, refusal(MessageCodeWire::MarkdownEmpty)),
            None
        );
    }

    #[test]
    fn the_forms_render_errors_linked_to_their_controls() {
        let html = render_register(
            RegisterDraft::default(),
            vec![
                Issue {
                    field: RegisterField::Title,
                    message: Msg::MaterialTitleRequired,
                },
                Issue {
                    field: RegisterField::File,
                    message: Msg::ChooseRegistrationFile,
                },
                Issue {
                    field: RegisterField::Audience,
                    message: Msg::AudienceRequired,
                },
            ],
            Some(FormStatus::Invalid(3)),
        );
        // The form is named, does not validate natively and says how many
        // problems there are, once.
        assert!(
            html.contains(
                "<form id=\"register-material-form-element\" aria-label=\"Register material\""
            ),
            "{html}"
        );
        assert!(html.contains("novalidate"), "{html}");
        assert_eq!(html.matches("role=\"alert\"").count(), 1, "{html}");
        assert!(
            html.contains("Not submitted: 3 fields need attention."),
            "{html}"
        );
        for (id, sentence) in [
            ("register-material-title", "Material title is required"),
            (
                "register-material-file",
                "Choose a non-empty UTF-8 .md file, a .pdf or .docx file, or a .png, .jpg or .webp image.",
            ),
            ("register-material-audience", "Choose who can access this material"),
        ] {
            assert!(linked(&html, id, sentence), "{id}: {html}");
        }
        // The controls without a problem are not invalid.
        let original = &html[html
            .find("id=\"register-material-original-location\"")
            .expect("a control")..];
        assert!(
            !original[..original.find('>').unwrap()].contains("aria-invalid"),
            "{original}"
        );
        // The group of inputs names its five choices; the online, the Git and
        // the conversation one draw their branch and no file, title or audience.
        assert!(
            html.contains("<legend class=\"input-control__label\">Material input</legend>"),
            "{html}"
        );
        for label in [
            "File",
            "Offline record",
            "Online material",
            "Git document",
            "Slack conversation",
        ] {
            assert!(
                html.contains(&format!("{label}</label>")),
                "{label}: {html}"
            );
        }
        assert!(!html.contains("id=\"online-branch\""), "{html}");
        let online = render_register(
            RegisterDraft {
                input: InputKind::Online,
                ..RegisterDraft::default()
            },
            vec![],
            None,
        );
        assert!(online.contains("id=\"online-branch\""), "{online}");
        assert!(!online.contains("register-material-file"), "{online}");
        assert!(!online.contains("register-material-title"), "{online}");
        assert!(!online.contains("register-material-submit"), "{online}");
        assert!(!online.contains("register-material-audience"), "{online}");
        let git = render_register(
            RegisterDraft {
                input: InputKind::Git,
                ..RegisterDraft::default()
            },
            vec![],
            None,
        );
        assert!(git.contains("id=\"online-branch\""), "{git}");
        assert!(!git.contains("register-material-file"), "{git}");
        assert!(!git.contains("register-material-title"), "{git}");
        assert!(!git.contains("register-material-submit"), "{git}");
        assert!(!git.contains("register-material-audience"), "{git}");
        let conversation = render_register(
            RegisterDraft {
                input: InputKind::Conversation,
                ..RegisterDraft::default()
            },
            vec![],
            None,
        );
        assert!(
            conversation.contains("id=\"online-branch\""),
            "{conversation}"
        );
        assert!(
            !conversation.contains("register-material-file"),
            "{conversation}"
        );
        assert!(
            !conversation.contains("register-material-title"),
            "{conversation}"
        );
        assert!(
            !conversation.contains("register-material-submit"),
            "{conversation}"
        );
        assert!(
            !conversation.contains("register-material-audience"),
            "{conversation}"
        );

        // A new version: the file's label follows what the material takes.
        for (original, label) in [
            (None, "Markdown file"),
            (Some(OriginalKind::Pdf), "Material file"),
        ] {
            let html = render_version_in(
                original,
                vec![
                    Issue {
                        field: VersionField::File,
                        message: Msg::ChooseMarkdownFile,
                    },
                    Issue {
                        field: VersionField::Reason,
                        message: Msg::VersionReasonRequired,
                    },
                ],
                Some(FormStatus::Invalid(2)),
                UiLocale::En,
            );
            assert!(
                html.contains(&format!(">{label}</label>")),
                "{label}: {html}"
            );
            assert!(
                linked(
                    &html,
                    "revise-material-5-file",
                    "Choose a non-empty UTF-8 .md file."
                ),
                "{html}"
            );
            assert!(
                linked(
                    &html,
                    "revise-material-5-reason",
                    "Reason for new version is required"
                ),
                "{html}"
            );
            assert!(
                html.contains("id=\"revise-material-5-read-again\""),
                "{html}"
            );
            assert!(!html.contains("revise-material-5-interpretation"), "{html}");
        }
        let html = render_version_in(Some(OriginalKind::Image), vec![], None, UiLocale::En);
        assert!(html.contains("revise-material-5-interpretation"), "{html}");
        assert!(html.contains("revise-material-5-position"), "{html}");

        // Withdraw and report: one reason; only the withdrawal warns.
        let html = render_source_change_in(
            true,
            vec![Issue {
                field: SourceChangeField::Reason,
                message: Msg::MaterialReasonRequired,
            }],
            Some(FormStatus::Invalid(1)),
            UiLocale::En,
        );
        assert!(
            linked(&html, "withdraw-material-5-reason", "A reason is required"),
            "{html}"
        );
        assert!(
            html.contains("action-control action-control--danger"),
            "{html}"
        );
        assert!(html.contains("aria-label=\"Withdraw material\""), "{html}");
        let html = render_source_change_in(false, vec![], None, UiLocale::En);
        assert!(!html.contains("action-control--danger"), "{html}");
        assert!(
            html.contains("aria-label=\"Report original location unavailable\""),
            "{html}"
        );
    }

    #[test]
    fn the_registration_says_which_audience_is_the_default_and_which_is_chosen() {
        let html = render_register(RegisterDraft::default(), vec![], None);
        // Both rows are there from the start; the default is read in the
        // background, so it is loading and the choice is still to make.
        assert!(html.contains("<dt>Default</dt>"), "{html}");
        assert!(html.contains("<dt>Your choice</dt>"), "{html}");
        assert!(html.contains("Loading sharing default…"), "{html}");
        assert!(html.contains("<dd>Choose explicitly</dd>"), "{html}");
        assert!(
            html.contains(
                "A default applies only to new materials; it never reveals earlier ones."
            ),
            "{html}"
        );
        // The choice is its effect: who can open it.
        for (audience, effect) in [
            (
                crate::machine_text::AUDIENCE_TOPIC_MEMBERS,
                "Every topic member can open it.",
            ),
            (
                crate::machine_text::AUDIENCE_ONLY_ME,
                "Only you can open it, and anyone you explicitly share it with.",
            ),
        ] {
            let html = render_register(
                RegisterDraft {
                    audience: Some(audience.into()),
                    ..RegisterDraft::default()
                },
                vec![],
                None,
            );
            let choice = &html[html.find("<dt>Your choice</dt>").expect("a choice row")..];
            assert!(
                choice.starts_with(&format!("<dt>Your choice</dt><dd>{effect}</dd>")),
                "{choice}"
            );
        }
    }

    #[test]
    fn the_frame_keeps_material_drafts_by_target_and_reset_clears_them_all() {
        use crate::form::OnDemand;
        #[component]
        fn Frame() -> Element {
            let revision = use_signal(|| 0_u64);
            let forms = use_material_forms(revision);
            let mut done = use_signal(|| false);
            let (one, two) = (Uuid::from_u128(1), Uuid::from_u128(2));
            // The registration and its online branch open and close together.
            let register = forms.register.slot(Uuid::nil());
            let online = forms.online.slot(Uuid::nil());
            let mut on_demand = register.on_demand;
            on_demand.write().opened();
            assert!(online.on_demand.peek().open, "one form, one open state");
            let mut register_model = register.model;
            register_model.write().draft.title = "Brief".into();
            let mut online_model = online.model;
            online_model.write().draft.address = "http://a.test/x".into();
            // A form per material and per kind.
            for (store_slot, name) in [
                (forms.version.slot(one).model, "version one"),
                (forms.version.slot(two).model, "version two"),
            ] {
                let mut model = store_slot;
                model.write().draft.reason = name.into();
            }
            let mut withdraw = forms.withdraw.slot(one).model;
            withdraw.write().draft.reason = "withdraw".into();
            let mut report = forms.report.slot(two).model;
            report.write().draft.reason = "report".into();
            assert_eq!(
                forms.version.slot(one).model.peek().draft.reason,
                "version one"
            );
            assert_eq!(
                forms.version.slot(two).model.peek().draft.reason,
                "version two"
            );
            assert_eq!(
                forms.withdraw.slot(one).model.peek().draft.reason,
                "withdraw"
            );
            assert!(forms
                .withdraw
                .slot(two)
                .model
                .peek()
                .draft
                .reason
                .is_empty());

            // A coded refusal of the topic clears every kind and keeps whether
            // the screen was left.
            forms.withdraw.slot(one).on_demand.set(OnDemand {
                away: true,
                open: true,
                ..OnDemand::default()
            });
            let generation = register_model.peek().generation;
            forms.reset();
            assert!(register_model.peek().draft.title.is_empty());
            assert!(online_model.peek().draft.address.is_empty());
            assert!(forms.version.slot(one).model.peek().draft.reason.is_empty());
            assert!(forms.version.slot(two).model.peek().draft.reason.is_empty());
            assert!(forms
                .withdraw
                .slot(one)
                .model
                .peek()
                .draft
                .reason
                .is_empty());
            assert!(forms.report.slot(two).model.peek().draft.reason.is_empty());
            assert!(
                register_model.peek().generation > generation,
                "late answers are stale"
            );
            assert!(!on_demand.peek().open);
            let withdrawn = forms.withdraw.slot(one).on_demand.peek().clone();
            assert!(!withdrawn.open && withdrawn.away);
            done.set(true);
            rsx! { p { "{done}" } }
        }
        let mut vdom = VirtualDom::new(Frame);
        vdom.rebuild_in_place();
        assert!(dioxus_ssr::render(&vdom).contains("true"));
    }

    // ── Review fixes ──

    #[test]
    fn a_refused_pick_is_on_the_rendered_file_control_before_any_submission() {
        let mut model = FormModel::<RegisterSpec>::default();
        model.edit(RegisterEdit::Picking);
        let pick = model.draft.file.pick;
        model.edit(RegisterEdit::Picked {
            pick,
            result: Err(Msg::MismatchPdf),
        });
        // The model holds no issue (nothing was submitted), yet the control says why.
        assert!(model.issues.is_empty() && model.status.is_none());
        let html = render_register(model.draft.clone(), vec![], None);
        assert!(
            linked(&html, "register-material-file", "The file is not a PDF."),
            "{html}"
        );
        assert!(!html.contains("role=\"alert\""), "no status line: {html}");
        // Positive control: an accepted pick leaves the control without a problem.
        let html = render_register(picked_model(pdf()).draft, vec![], None);
        assert!(!html.contains("register-material-file-error"), "{html}");
        // The same for a new version.
        let mut draft = VersionSpec::initial(&version_ctx(Some(OriginalKind::Pdf), 1));
        draft.file.problem = Some(Msg::OnlyPdf);
        let html = {
            let mut vdom = VirtualDom::new_with_props(
                VersionHarness,
                VersionHarnessProps {
                    shown: VersionShown {
                        original: Some(OriginalKind::Pdf),
                        draft,
                        issues: vec![],
                        status: None,
                        locale: UiLocale::En,
                    },
                },
            );
            vdom.rebuild_in_place();
            dioxus_ssr::render(&vdom)
        };
        assert!(
            linked(
                &html,
                "revise-material-5-file",
                "Only .pdf files are supported."
            ),
            "{html}"
        );
        assert!(!html.contains("role=\"alert\""), "{html}");
    }

    #[test]
    fn a_confirmed_request_empties_the_file_control() {
        // Registration: the draft that follows is a new control.
        let mut model = picked_model(markdown());
        model.edit(RegisterEdit::Title("T".into()));
        model.edit(RegisterEdit::Audience(
            crate::machine_text::AUDIENCE_ONLY_ME.into(),
        ));
        let before = model.draft.file.control;
        let Submission::Send(_) = model.submit(TOPIC) else {
            panic!("a request");
        };
        let generation = model.generation;
        let _ = model.settle(generation, Ok(Uuid::from_u128(1)));
        assert!(model.draft.file.control > before);
        assert!(model.draft.file.picked.is_none());
        // A refused request keeps the file, and its control.
        let mut refused = picked_model(markdown());
        refused.edit(RegisterEdit::Title("T".into()));
        refused.edit(RegisterEdit::Audience(
            crate::machine_text::AUDIENCE_ONLY_ME.into(),
        ));
        let before = refused.draft.file.control;
        let _ = refused.submit(TOPIC);
        let generation = refused.generation;
        let _ = refused.settle(
            generation,
            Err(crate::test_support::coded(
                ideapot_wire::MessageCodeWire::InvalidRequest,
            )),
        );
        assert_eq!(refused.draft.file.control, before);
        // New version: the revised material is a new control.
        let v1 = VersionSpec::initial(&version_ctx(None, 1)).file.control;
        let v2 = VersionSpec::initial(&version_ctx(None, 2)).file.control;
        assert_ne!(v1, v2);
    }

    #[test]
    fn a_late_read_of_an_old_draft_never_lands_on_a_new_one() {
        let ctx = version_ctx(None, 1);
        // Registration: reset, a new pick starts (its counter collides with
        // the old one's), then the old answer arrives.
        let mut model = FormModel::<RegisterSpec>::default();
        model.edit(RegisterEdit::Picking);
        let (old_pick, old_generation) = (model.draft.file.pick, model.generation);
        model.reset();
        model.edit(RegisterEdit::Picking);
        assert_eq!(model.draft.file.pick, old_pick, "the counter collides");
        assert!(!settle_register_pick(
            &mut model,
            old_generation,
            old_pick,
            Ok(markdown())
        ));
        assert!(model.draft.file.reading && model.draft.file.picked.is_none());
        let generation = model.generation;
        assert!(settle_register_pick(
            &mut model,
            generation,
            old_pick,
            Ok(pdf())
        ));
        assert!(model.draft.file.picked.is_some() && !model.draft.file.reading);

        // A new version: the same, and a stale answer pins nothing.
        let mut model = FormModel::<VersionSpec>::default();
        model.pin(&ctx);
        model.edit(VersionEdit::Picking);
        let (pick, generation) = (model.draft.file.pick, model.generation);
        model.reset();
        let newer = version_ctx(None, 9);
        assert!(!settle_version_pick(
            &mut model,
            &newer,
            generation,
            pick,
            Ok(markdown())
        ));
        assert!(model.following, "nothing was pinned to the old context");
        assert_eq!(model.shown(&newer).version, Some(9));
        // A superseded pick of the same draft pins nothing either.
        model.pin(&newer);
        model.edit(VersionEdit::Picking);
        let first = model.draft.file.pick;
        model.edit(VersionEdit::Picking);
        let generation = model.generation;
        assert!(!settle_version_pick(
            &mut model,
            &ctx,
            generation,
            first,
            Ok(markdown())
        ));
        assert_eq!(
            model.draft.version,
            Some(9),
            "the old context did not re-pin"
        );
    }

    #[test]
    fn a_slow_read_from_before_a_confirmation_never_lands_in_the_next_draft() {
        let mut model = FormModel::<RegisterSpec>::default();
        // A starts and is slow; B supersedes it and is read.
        model.edit(RegisterEdit::Picking);
        let (pick_a, generation_a) = (model.draft.file.pick, model.generation);
        model.edit(RegisterEdit::Picking);
        let (pick_b, generation) = (model.draft.file.pick, model.generation);
        assert!(settle_register_pick(
            &mut model,
            generation,
            pick_b,
            Ok(markdown())
        ));
        // B is confirmed; C starts in the draft that follows.
        model.edit(RegisterEdit::Title("T".into()));
        model.edit(RegisterEdit::Audience(
            crate::machine_text::AUDIENCE_ONLY_ME.into(),
        ));
        let Submission::Send(_) = model.submit(TOPIC) else {
            panic!("a request");
        };
        let generation = model.generation;
        let _ = model.settle(generation, Ok(Uuid::from_u128(1)));
        model.edit(RegisterEdit::Picking);
        assert_eq!(model.draft.file.pick, pick_a, "the counters collide");
        // A's answer arrives now: it belongs to a draft that is gone.
        assert!(!settle_register_pick(
            &mut model,
            generation_a,
            pick_a,
            Ok(pdf())
        ));
        assert!(model.draft.file.reading && model.draft.file.picked.is_none());
        // Positive control: C's own answer lands.
        let generation = model.generation;
        assert!(settle_register_pick(
            &mut model,
            generation,
            pick_a,
            Ok(pdf())
        ));
        assert!(model.draft.file.picked.is_some());
    }

    #[test]
    fn a_superseded_read_never_clears_the_issue_of_the_pick_that_replaced_it() {
        let mut model = FormModel::<RegisterSpec>::default();
        model.edit(RegisterEdit::Title("T".into()));
        model.edit(RegisterEdit::Audience(
            crate::machine_text::AUDIENCE_ONLY_ME.into(),
        ));
        model.edit(RegisterEdit::Picking);
        let pick_a = model.draft.file.pick;
        model.edit(RegisterEdit::Picking);
        let pick_b = model.draft.file.pick;
        let generation = model.generation;
        assert!(settle_register_pick(
            &mut model,
            generation,
            pick_b,
            Err(Msg::MismatchPdf)
        ));
        let _ = model.submit(TOPIC);
        assert!(fields_of(&model.issues).contains(&RegisterField::File));
        // A's slow answer lands after B was refused and submitted: nothing changes.
        assert!(!settle_register_pick(
            &mut model,
            generation,
            pick_a,
            Ok(markdown())
        ));
        assert!(
            fields_of(&model.issues).contains(&RegisterField::File),
            "the refused pick's problem stays in the summary"
        );
    }

    /// The expected field of each refusal code on each form and branch,
    /// written out (not derived from the mapping under test).
    #[test]
    fn refusal_codes_map_to_their_expected_field_on_each_form_and_branch() {
        use MessageCodeWire as C;
        use RefusalFieldWire as F;
        use RegisterField as R;
        let offline = |kind| RegisterDraft {
            input: InputKind::Offline,
            offline_kind: kind,
            ..RegisterDraft::default()
        };
        let markdown_file = picked_model(markdown()).draft;
        let image = picked_model(png()).draft;
        let record = offline(Some(OfflineKind::Record));
        let explanation = offline(Some(OfflineKind::Explanation));
        let missing = offline(Some(OfflineKind::Missing));
        let nothing = offline(None);
        let at = |draft: &RegisterDraft, code: MessageCodeWire| {
            RegisterSpec::server_field_in(draft, refusal(code))
        };
        let required = |field| C::Required { field };
        let choose = |field| C::Choose { field };
        let too_long = |field, limit| C::TooLong { field, limit };
        let marker = |field| C::MarkerLine { field };
        let too_large = |kind| C::OriginalTooLarge { kind };
        // The registration.
        for draft in [&markdown_file, &image, &record, &nothing] {
            assert_eq!(at(draft, required(F::MaterialTitle)), Some(R::Title));
            assert_eq!(at(draft, choose(F::Audience)), Some(R::Audience));
        }
        assert_eq!(at(&markdown_file, C::MarkdownEmpty), Some(R::File));
        assert_eq!(
            at(&image, too_large(OriginalKindWire::Image)),
            Some(R::File)
        );
        assert_eq!(at(&image, C::OriginalExpired), Some(R::File));
        assert_eq!(at(&image, C::ImageOnlyInterpretation), Some(R::File));
        assert_eq!(at(&record, too_large(OriginalKindWire::Image)), None);
        assert_eq!(at(&record, C::OriginalExpired), None);
        assert_eq!(
            at(&image, C::InterpretationRequired),
            Some(R::Interpretation)
        );
        assert_eq!(
            at(&image, C::OneLine { field: F::Position }),
            Some(R::Position)
        );
        assert_eq!(at(&markdown_file, C::InterpretationRequired), None);
        assert_eq!(at(&markdown_file, C::OneLine { field: F::Position }), None);
        assert_eq!(at(&image, too_long(F::Position, 200)), Some(R::Position));
        assert_eq!(
            at(&image, too_long(F::Interpretation, 4000)),
            Some(R::Interpretation)
        );
        assert_eq!(
            at(&record, too_long(F::RecorderInterpretation, 4000)),
            Some(R::RecorderInterpretation)
        );
        assert_eq!(
            at(&missing, too_long(F::RecorderInterpretation, 4000)),
            None
        );
        assert_eq!(at(&markdown_file, too_long(F::Interpretation, 4000)), None);
        for draft in [&nothing, &record, &explanation, &missing] {
            assert_eq!(at(draft, choose(F::OfflineKind)), Some(R::OfflineKind));
            assert_eq!(
                at(draft, required(F::ParticipationContext)),
                Some(R::Context)
            );
            assert_eq!(
                at(draft, too_long(F::ParticipationContext, 1000)),
                Some(R::Context)
            );
            assert_eq!(at(draft, marker(F::ParticipationContext)), Some(R::Context));
            assert_eq!(at(draft, C::OfflineTakesNoFile), Some(R::Input));
            for code in [
                C::OnlyMissingTakesReason,
                C::ExplanationHasNoQuote,
                C::MissingHasNoQuote,
            ] {
                assert_eq!(at(draft, code), Some(R::OfflineKind), "{code:?}");
            }
        }
        assert_eq!(at(&markdown_file, choose(F::OfflineKind)), None);
        assert_eq!(at(&markdown_file, required(F::ParticipationContext)), None);
        assert_eq!(at(&record, required(F::DirectQuote)), Some(R::Quote));
        assert_eq!(at(&record, marker(F::DirectQuote)), Some(R::Quote));
        assert_eq!(at(&explanation, required(F::DirectQuote)), None);
        assert_eq!(at(&nothing, required(F::DirectQuote)), None);
        assert_eq!(
            at(&explanation, required(F::RecorderInterpretation)),
            Some(R::RecorderInterpretation)
        );
        assert_eq!(
            at(&record, required(F::RecorderInterpretation)),
            Some(R::RecorderInterpretation)
        );
        assert_eq!(at(&missing, required(F::RecorderInterpretation)), None);
        assert_eq!(
            at(&missing, required(F::MissingReason)),
            Some(R::MissingReason)
        );
        assert_eq!(at(&record, required(F::MissingReason)), None);
        assert_eq!(
            at(&missing, too_long(F::MissingReason, 1000)),
            Some(R::MissingReason)
        );
        assert_eq!(at(&record, too_long(F::MissingReason, 1000)), None);
        // Negative controls: a field no registration draws, the withdrawal's
        // reason, transport refusals and a code this build does not know.
        for code in [
            required(F::Purpose),
            required(F::Reason),
            required(F::VersionReason),
            C::NotFound,
            C::Unavailable,
            C::ContextChanged,
        ] {
            assert_eq!(at(&markdown_file, code), None, "{code:?}");
        }
        assert_eq!(
            RegisterSpec::server_field_in(&markdown_file, Rejection::unknown()),
            None
        );

        // A new version, by what the material takes.
        use VersionField as V;
        let version = |original| VersionSpec::initial(&version_ctx(original, 1));
        let (md, pdf_v, docx, img) = (
            version(None),
            version(Some(OriginalKind::Pdf)),
            version(Some(OriginalKind::Docx)),
            version(Some(OriginalKind::Image)),
        );
        let in_version = |draft: &VersionDraft, code: MessageCodeWire| {
            VersionSpec::server_field_in(draft, refusal(code))
        };
        for draft in [&md, &pdf_v, &docx, &img] {
            assert_eq!(
                in_version(draft, required(F::VersionReason)),
                Some(V::Reason)
            );
            assert_eq!(in_version(draft, required(F::Reason)), None);
        }
        assert_eq!(in_version(&md, C::ChooseMarkdownFile), Some(V::File));
        assert_eq!(in_version(&pdf_v, C::ChooseMarkdownFile), None);
        assert_eq!(
            in_version(
                &pdf_v,
                C::ChooseOriginalOf {
                    kind: OriginalKindWire::Pdf
                }
            ),
            Some(V::File)
        );
        assert_eq!(
            in_version(
                &md,
                C::ChooseOriginalOf {
                    kind: OriginalKindWire::Pdf
                }
            ),
            None
        );
        assert_eq!(
            in_version(
                &docx,
                C::NotOriginalOf {
                    kind: OriginalKindWire::Docx
                }
            ),
            Some(V::File)
        );
        assert_eq!(
            in_version(
                &md,
                C::NotOriginalOf {
                    kind: OriginalKindWire::Docx
                }
            ),
            None
        );
        assert_eq!(
            in_version(&img, too_large(OriginalKindWire::Image)),
            Some(V::File)
        );
        assert_eq!(
            in_version(&img, C::InterpretationRequired),
            Some(V::Interpretation)
        );
        assert_eq!(in_version(&pdf_v, C::InterpretationRequired), None);
        assert_eq!(
            in_version(&img, too_long(F::Position, 200)),
            Some(V::Position)
        );
        assert_eq!(in_version(&md, too_long(F::Position, 200)), None);
        assert_eq!(in_version(&pdf_v, C::OriginalExpired), Some(V::File));
        assert_eq!(
            VersionSpec::server_field_in(&img, Rejection::unknown()),
            None
        );

        // Withdraw and report: one reason; nothing of the others.
        let reason = refusal(required(F::Reason));
        assert_eq!(
            WithdrawSpec::server_field(reason),
            Some(SourceChangeField::Reason)
        );
        assert_eq!(
            ReportSpec::server_field(reason),
            Some(SourceChangeField::Reason)
        );
        for code in [
            required(F::VersionReason),
            required(F::MaterialTitle),
            C::NotFound,
        ] {
            assert_eq!(WithdrawSpec::server_field(refusal(code)), None, "{code:?}");
            assert_eq!(ReportSpec::server_field(refusal(code)), None, "{code:?}");
        }
        // The online registration names no field: its refusals are the status line.
        for code in [
            C::OnlineChanged,
            required(F::MaterialTitle),
            choose(F::OnlineSource),
        ] {
            assert_eq!(
                crate::online_material::OnlineSpec::server_field(refusal(code)),
                None,
                "{code:?}"
            );
        }
    }

    /// Every refusal code a material form can draw, with the form, branch and
    /// field it belongs to, written out one by one (the wire's codes supply
    /// nothing here but their own names, which the last assertion ties to this
    /// list).
    #[test]
    fn every_material_refusal_code_has_its_explicit_form_branch_and_field() {
        use MessageCodeWire as C;
        use RefusalFieldWire as F;
        use RegisterField as R;
        use VersionField as V;
        struct Row {
            code: MessageCodeWire,
            /// The registration branches that draw it, and the field.
            register: Option<(RegisterField, &'static [&'static str])>,
            /// The new-version channels that draw it, and the field.
            version: Option<(VersionField, &'static [&'static str])>,
            /// The withdrawal and the report draw it as their reason.
            reason: bool,
        }
        const FILE_REGISTER: &[&str] = &["markdown", "image", "pdf"];
        const FILE_VERSION: &[&str] = &["pdf", "docx", "image"];
        const EVERY_REGISTER: &[&str] = &[
            "markdown",
            "image",
            "pdf",
            "offline",
            "record",
            "explanation",
            "missing",
        ];
        const EVERY_VERSION: &[&str] = &["markdown", "pdf", "docx", "image"];
        const OFFLINE: &[&str] = &["offline", "record", "explanation", "missing"];
        let register_only = |code, field, branches| Row {
            code,
            register: Some((field, branches)),
            version: None,
            reason: false,
        };
        let version_only = |code, field, channels| Row {
            code,
            register: None,
            version: Some((field, channels)),
            reason: false,
        };
        let both = |code, register: (RegisterField, &'static [&'static str]), version| Row {
            code,
            register: Some(register),
            version: Some(version),
            reason: false,
        };
        let mut rows: Vec<Row> = Vec::new();
        // The file control of a material that takes an original, whichever
        // original the refusal is about.
        let file_codes = [
            C::ChooseMaterialFile,
            C::ChooseUploadedOriginal,
            C::UnsupportedOriginal,
            C::ImageOnlyInterpretation,
            C::OriginalMissing,
            C::OriginalDigestMismatch,
            C::OriginalExpired,
        ]
        .into_iter()
        .chain(
            [
                OriginalKindWire::Pdf,
                OriginalKindWire::Docx,
                OriginalKindWire::Image,
            ]
            .into_iter()
            .flat_map(|kind| {
                [
                    C::ChooseOriginalOf { kind },
                    C::UploadOriginalFirst { kind },
                    C::NotOriginalOf { kind },
                    C::OriginalTooLarge { kind },
                ]
            }),
        );
        for code in file_codes {
            rows.push(both(
                code,
                (R::File, FILE_REGISTER),
                (V::File, FILE_VERSION),
            ));
        }
        // The Markdown file's own control: a registration draws one file
        // control for every file branch, a new version only for a Markdown
        // material.
        rows.push(version_only(C::ChooseMarkdownFile, V::File, &["markdown"]));
        rows.push(both(
            C::MarkdownEmpty,
            (R::File, FILE_REGISTER),
            (V::File, &["markdown"]),
        ));
        rows.push(both(
            C::InterpretationRequired,
            (R::Interpretation, &["image"]),
            (V::Interpretation, &["image"]),
        ));
        for (field, register, version) in [
            (
                F::Interpretation,
                (R::Interpretation, &["image"][..]),
                (V::Interpretation, &["image"][..]),
            ),
            (
                F::Position,
                (R::Position, &["image"][..]),
                (V::Position, &["image"][..]),
            ),
        ] {
            rows.push(both(C::OneLine { field }, register, version));
            rows.push(both(C::TooLong { field, limit: 77 }, register, version));
            rows.push(both(C::ControlCharacters { field }, register, version));
        }
        for (field, register) in [(F::MaterialTitle, R::Title), (F::Audience, R::Audience)] {
            for code in [
                C::Required { field },
                C::Choose { field },
                C::TooLong { field, limit: 77 },
                C::OneLine { field },
                C::ControlCharacters { field },
            ] {
                rows.push(register_only(code, register, EVERY_REGISTER));
            }
        }
        for code in [
            C::Required {
                field: F::VersionReason,
            },
            C::TooLong {
                field: F::VersionReason,
                limit: 77,
            },
            C::ControlCharacters {
                field: F::VersionReason,
            },
        ] {
            rows.push(version_only(code, V::Reason, EVERY_VERSION));
        }
        for code in [
            C::Choose {
                field: F::OfflineKind,
            },
            C::OnlyMissingTakesReason,
            C::ExplanationHasNoQuote,
            C::MissingHasNoQuote,
        ] {
            rows.push(register_only(code, R::OfflineKind, OFFLINE));
        }
        for code in [
            C::Required {
                field: F::ParticipationContext,
            },
            C::TooLong {
                field: F::ParticipationContext,
                limit: 77,
            },
            C::MarkerLine {
                field: F::ParticipationContext,
            },
        ] {
            rows.push(register_only(code, R::Context, OFFLINE));
        }
        for code in [
            C::Required {
                field: F::DirectQuote,
            },
            C::TooLong {
                field: F::DirectQuote,
                limit: 77,
            },
            C::MarkerLine {
                field: F::DirectQuote,
            },
        ] {
            rows.push(register_only(code, R::Quote, &["record"]));
        }
        for code in [
            C::Required {
                field: F::RecorderInterpretation,
            },
            C::TooLong {
                field: F::RecorderInterpretation,
                limit: 77,
            },
            C::MarkerLine {
                field: F::RecorderInterpretation,
            },
        ] {
            rows.push(register_only(
                code,
                R::RecorderInterpretation,
                &["record", "explanation"],
            ));
        }
        for code in [
            C::Required {
                field: F::MissingReason,
            },
            C::TooLong {
                field: F::MissingReason,
                limit: 77,
            },
            C::MarkerLine {
                field: F::MissingReason,
            },
        ] {
            rows.push(register_only(code, R::MissingReason, &["missing"]));
        }
        rows.push(register_only(
            C::OfflineTakesNoFile,
            R::Input,
            EVERY_REGISTER,
        ));
        for field in [F::Reason, F::ObjectionReason] {
            rows.push(Row {
                code: C::Required { field },
                register: None,
                version: None,
                reason: true,
            });
        }
        let offline = |kind| RegisterDraft {
            input: InputKind::Offline,
            offline_kind: kind,
            ..RegisterDraft::default()
        };
        let registrations = [
            ("markdown", picked_model(markdown()).draft),
            ("image", picked_model(png()).draft),
            ("pdf", picked_model(pdf()).draft),
            ("offline", offline(None)),
            ("record", offline(Some(OfflineKind::Record))),
            ("explanation", offline(Some(OfflineKind::Explanation))),
            ("missing", offline(Some(OfflineKind::Missing))),
        ];
        let version = |original| VersionSpec::initial(&version_ctx(original, 1));
        let versions = [
            ("markdown", version(None)),
            ("pdf", version(Some(OriginalKind::Pdf))),
            ("docx", version(Some(OriginalKind::Docx))),
            ("image", version(Some(OriginalKind::Image))),
        ];
        for row in &rows {
            let code = row.code;
            let refused = refusal(code);
            let sentence = crate::test_support::said(code);
            let status = Some(FormStatus::Rejected(refused));
            for (branch, draft) in &registrations {
                let expected = row
                    .register
                    .filter(|(_, branches)| branches.contains(branch))
                    .map(|(field, _)| field);
                assert_eq!(
                    RegisterSpec::server_field_in(draft, refused),
                    expected,
                    "register / {branch}: {code:?}"
                );
                if let Some(field) = expected {
                    let html =
                        render_register(draft.clone(), vec![issue(field, code)], status.clone());
                    assert!(
                        linked(
                            &html,
                            &RegisterSpec::field_id(field, "register-material"),
                            &sentence
                        ),
                        "register / {branch}: {code:?}"
                    );
                }
            }
            for (channel, draft) in &versions {
                let expected = row
                    .version
                    .filter(|(_, channels)| channels.contains(channel))
                    .map(|(field, _)| field);
                assert_eq!(
                    VersionSpec::server_field_in(draft, refused),
                    expected,
                    "version / {channel}: {code:?}"
                );
                if let Some(field) = expected {
                    let html = render_version_in(
                        draft.original,
                        vec![issue(field, code)],
                        status.clone(),
                        UiLocale::En,
                    );
                    assert!(
                        linked(
                            &html,
                            &VersionSpec::field_id(field, "revise-material-5"),
                            &sentence
                        ),
                        "version / {channel}: {code:?}"
                    );
                }
            }
            // Without a branch (the unknown case) a form maps what any of its branches draws.
            assert_eq!(
                RegisterSpec::server_field(refused),
                row.register.map(|(field, _)| field),
                "register: {code:?}"
            );
            assert_eq!(
                VersionSpec::server_field(refused),
                row.version.map(|(field, _)| field),
                "version: {code:?}"
            );
            let expected = row.reason.then_some(SourceChangeField::Reason);
            assert_eq!(WithdrawSpec::server_field(refused), expected, "{code:?}");
            assert_eq!(ReportSpec::server_field(refused), expected, "{code:?}");
            if let Some(field) = expected {
                for (withdrawal, base) in
                    [(true, "withdraw-material-5"), (false, "report-location-5")]
                {
                    let html = render_source_change_in(
                        withdrawal,
                        vec![issue(field, code)],
                        status.clone(),
                        UiLocale::En,
                    );
                    assert!(
                        linked(&html, &WithdrawSpec::field_id(field, base), &sentence),
                        "{base}: {code:?}"
                    );
                }
            }
            // The online branch draws none of them.
            assert_eq!(
                crate::online_material::OnlineSpec::server_field(refused),
                None,
                "online: {code:?}"
            );
        }
        // The list holds every code of the wire that names a material field
        // by its meaning alone: a code added to the wire has to be written
        // here. (The codes that take a field as an argument are the rules
        // listed above, by field.)
        let names = [
            crate::machine_text::MATERIAL_INPUT,
            crate::machine_text::MATERIAL_TITLE,
            crate::machine_text::MATERIAL_FILE,
            crate::machine_text::MARKDOWN_FILE,
            crate::machine_text::INTERPRETATION,
            crate::machine_text::POSITION,
            crate::machine_text::OFFLINE_KIND,
            crate::machine_text::PARTICIPATION_CONTEXT,
            crate::machine_text::DIRECT_QUOTE,
            crate::machine_text::RECORDER_INTERPRETATION,
            crate::machine_text::MISSING_REASON,
            crate::machine_text::AUDIENCE,
            crate::machine_text::VERSION_REASON,
            crate::machine_text::REASON,
        ];
        let takes_field = |code: &MessageCodeWire| {
            matches!(
                code,
                C::Required { .. }
                    | C::Choose { .. }
                    | C::ControlCharacters { .. }
                    | C::OneLine { .. }
                    | C::TooLong { .. }
                    | C::MarkerLine { .. }
                    | C::DateFormat { .. }
            )
        };
        let variant = |code: &MessageCodeWire| {
            format!("{code:?}")
                .split([' ', '{'])
                .next()
                .unwrap_or_default()
                .to_owned()
        };
        let mut wire: Vec<String> = MessageCodeWire::SAMPLES
            .iter()
            .filter(|code| !takes_field(code))
            .filter(|code| {
                code.field()
                    .and_then(crate::workbench::field_key)
                    .is_some_and(|key| names.contains(&key))
            })
            .map(variant)
            .collect();
        let mut listed: Vec<String> = rows
            .iter()
            .filter(|row| !takes_field(&row.code))
            .map(|row| variant(&row.code))
            .collect();
        wire.sort_unstable();
        wire.dedup();
        listed.sort_unstable();
        listed.dedup();
        assert_eq!(wire, listed);
    }

    #[test]
    fn a_hinted_field_is_described_by_its_hint_then_its_problem() {
        let required = MessageCodeWire::Required {
            field: RefusalFieldWire::ParticipationContext,
        };
        let draft = RegisterDraft {
            input: InputKind::Offline,
            offline_kind: Some(OfflineKind::Record),
            ..RegisterDraft::default()
        };
        let id = RegisterSpec::field_id(RegisterField::Context, "register-material");
        let html = render_register(
            draft.clone(),
            vec![issue(RegisterField::Context, required)],
            None,
        );
        assert!(
            html.contains(&format!("aria-describedby=\"{id}-hint {id}-error\"")),
            "{html}"
        );
        // Positive control: without a problem, the hint alone.
        let html = render_register(draft, vec![], None);
        assert!(
            html.contains(&format!("aria-describedby=\"{id}-hint\"")),
            "{html}"
        );
    }

    // ── The frame runs reads and previews ──

    type Shown = Option<(MaterialForms, Signal<bool>)>;

    #[derive(Clone)]
    struct Out(Rc<std::cell::RefCell<Shown>>);

    impl PartialEq for Out {
        fn eq(&self, _: &Self) -> bool {
            true
        }
    }

    /// Answers wait here until the test lets them go.
    #[derive(Clone, Default)]
    struct Gate(Rc<std::cell::RefCell<(bool, Vec<std::task::Waker>)>>);

    impl Gate {
        fn wait(&self) -> impl std::future::Future<Output = ()> + use<> {
            let gate = self.clone();
            std::future::poll_fn(move |cx| {
                let mut state = gate.0.borrow_mut();
                if state.0 {
                    std::task::Poll::Ready(())
                } else {
                    state.1.push(cx.waker().clone());
                    std::task::Poll::Pending
                }
            })
        }

        fn release(&self) {
            let mut state = self.0.borrow_mut();
            state.0 = true;
            for waker in state.1.drain(..) {
                waker.wake();
            }
        }
    }

    thread_local! {
        static GATE: Gate = Gate::default();
    }

    fn gate() -> Gate {
        GATE.with(Clone::clone)
    }

    fn gated_preview(
        _: ideapot_wire::connector::OnlineMaterialPreviewRequestWire,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                Output = Result<ideapot_wire::connector::OnlineMaterialPreviewWire, ServerFnError>,
            >,
        >,
    > {
        let gate = gate();
        Box::pin(async move {
            gate.wait().await;
            Ok(
                ideapot_wire::connector::OnlineMaterialPreviewWire::Unconfirmed {
                    address: "http://a.test/x.md".into(),
                    source: "Team docs".into(),
                    boundary: "Connection-internal document".into(),
                    collected_at_micros: 0,
                    reason: "The source denied access".into(),
                },
            )
        })
    }

    /// The screen that asks: a child scope of the frame that is removed.
    /// `through_frame` is how the product asks (the frame's callbacks); the
    /// other way is how a screen-owned task would (it dies with the child).
    #[component]
    fn Screen(forms: MaterialForms, through_frame: bool) -> Element {
        use_hook(move || {
            let ctx = version_ctx(None, 1);
            let mut register = forms.register.slot(Uuid::nil()).model;
            let mut version = forms.version.slot(Uuid::from_u128(5)).model;
            let mut online = forms.online.slot(Uuid::nil()).model;
            register.write().edit(RegisterEdit::Picking);
            let (pick, generation) = (register.peek().draft.file.pick, register.peek().generation);
            let waiting = gate();
            let register_future: PickFuture = Box::pin({
                let waiting = waiting.clone();
                async move {
                    waiting.wait().await;
                    Ok(markdown())
                }
            });
            version.write().pin(&ctx);
            version.write().edit(VersionEdit::Picking);
            let (version_pick, version_generation) =
                (version.peek().draft.file.pick, version.peek().generation);
            let version_future: PickFuture = Box::pin({
                let waiting = waiting.clone();
                async move {
                    waiting.wait().await;
                    Ok(pdf_for_version())
                }
            });
            online
                .write()
                .edit(crate::online_material::OnlineEdit::Source(
                    "fake-docs".into(),
                ));
            online
                .write()
                .edit(crate::online_material::OnlineEdit::Address(
                    "http://a.test/x.md".into(),
                ));
            if through_frame {
                forms.read_register.call(ReadRegister {
                    future: register_future,
                    pick,
                    generation,
                });
                forms.read_version.call(ReadVersion {
                    key: Uuid::from_u128(5),
                    ctx,
                    future: version_future,
                    pick: version_pick,
                    generation: version_generation,
                });
                forms
                    .online_preview
                    .call((TOPIC, "register-material".into()));
            } else {
                spawn(async move {
                    let result = register_future.await;
                    settle_register_pick(&mut register.write(), generation, pick, result);
                });
                spawn(async move {
                    let result = version_future.await;
                    settle_version_pick(
                        &mut version.write(),
                        &ctx,
                        version_generation,
                        version_pick,
                        result,
                    );
                });
                let start = crate::online_material::begin_preview(&mut online.write());
                if let crate::online_material::PreviewStart::Go {
                    connection,
                    address,
                    generation,
                } = start
                {
                    spawn(async move {
                        let answer = gated_preview(
                            ideapot_wire::connector::OnlineMaterialPreviewRequestWire {
                                topic_id: TOPIC,
                                connection: connection.clone(),
                                address: address.clone(),
                            },
                        )
                        .await;
                        crate::online_material::finish_preview(
                            &mut online.write(),
                            generation,
                            connection,
                            address,
                            answer,
                        );
                    });
                }
            }
        });
        rsx! { p { "the screen" } }
    }

    #[component]
    fn Frame(out: Out, through_frame: bool) -> Element {
        let revision = use_signal(|| 0_u64);
        let forms = use_material_forms_with(revision, gated_preview);
        let show = use_signal(|| true);
        *out.0.borrow_mut() = Some((forms, show));
        // The frame shows the models (so a change to them is a render).
        let _ = forms.register.slot(Uuid::nil()).model.read();
        let _ = forms.online.slot(Uuid::nil()).model.read();
        let _ = forms.version.slot(Uuid::from_u128(5)).model.read();
        rsx! { if show() { Screen { forms, through_frame } } }
    }

    async fn leave_the_screen_with_answers_pending(through_frame: bool) -> (Out, VirtualDom) {
        use dioxus::core::ScopeId;
        GATE.with(|gate| *gate.0.borrow_mut() = (false, Vec::new()));
        let out = Out(Rc::new(std::cell::RefCell::new(None)));
        let mut vdom = VirtualDom::new_with_props(
            Frame,
            FrameProps {
                out: out.clone(),
                through_frame,
            },
        );
        vdom.rebuild_in_place();
        // The screen has asked and nothing has answered.
        let (forms, mut show) = (*out.0.borrow()).expect("the frame's forms");
        assert!(
            forms
                .register
                .slot(Uuid::nil())
                .model
                .peek()
                .draft
                .file
                .reading
        );
        assert!(
            forms
                .version
                .slot(Uuid::from_u128(5))
                .model
                .peek()
                .draft
                .file
                .reading
        );
        for _ in 0..3 {
            tokio::select! {
                _ = vdom.wait_for_work() => {}
                _ = tokio::task::yield_now() => {}
            }
            vdom.render_immediate(&mut dioxus::core::NoOpMutations);
        }
        assert!(
            forms
                .register
                .slot(Uuid::nil())
                .model
                .peek()
                .draft
                .file
                .reading
        );
        // The screen is left, and only then are the answers let go.
        vdom.runtime().in_scope(ScopeId::ROOT, || show.set(false));
        vdom.render_immediate(&mut dioxus::core::NoOpMutations);
        gate().release();
        for _ in 0..40 {
            tokio::select! {
                _ = vdom.wait_for_work() => {}
                _ = tokio::task::yield_now() => {}
            }
            vdom.render_immediate(&mut dioxus::core::NoOpMutations);
        }
        (out, vdom)
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_read_and_a_preview_settle_after_the_screen_that_asked_is_gone() {
        let (out, _vdom) = leave_the_screen_with_answers_pending(true).await;
        let (forms, _) = (*out.0.borrow()).expect("the frame's forms");
        let (register, online, version) = (
            forms.register.slot(Uuid::nil()).model,
            forms.online.slot(Uuid::nil()).model,
            forms.version.slot(Uuid::from_u128(5)).model,
        );
        assert!(!online.peek().draft.previewing, "the preview ended");
        assert!(online.peek().draft.preview.is_some(), "and was kept");
        assert!(!register.peek().draft.file.reading);
        assert!(register.peek().draft.file.picked.is_some());
        assert!(!version.peek().draft.file.reading);
        assert!(version.peek().draft.file.picked.is_some());
    }

    /// Positive control: asked the way a screen-owned task would, the same
    /// answers never land and the drafts wait for good.
    #[tokio::test(flavor = "current_thread")]
    async fn answers_asked_by_the_screen_itself_die_with_it() {
        let (out, _vdom) = leave_the_screen_with_answers_pending(false).await;
        let (forms, _) = (*out.0.borrow()).expect("the frame's forms");
        assert!(forms.online.slot(Uuid::nil()).model.peek().draft.previewing);
        assert!(
            forms
                .register
                .slot(Uuid::nil())
                .model
                .peek()
                .draft
                .file
                .reading
        );
        assert!(
            forms
                .version
                .slot(Uuid::from_u128(5))
                .model
                .peek()
                .draft
                .file
                .reading
        );
    }

    fn pdf_for_version() -> Picked {
        markdown()
    }
}
