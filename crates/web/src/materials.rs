//! S-05: the materials of a topic, in the evidence and claims area. The
//! section lists each material as a source-record: what it is and who gave it
//! (provider, version, time, audience), its state by name (available,
//! withdrawn, original location unavailable, unconfirmed), the original apart
//! from what was extracted or interpreted from it, where it came from, the
//! claims that cite it, and who can open it and what it is used for.
//! Materials the member cannot read are never named: only how many cited
//! items are out of reach.

use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::connector::NewerOnlineVersionWire;
use ideapot_wire::workbench::{
    ChangeReasonWire, DeletionProgressWire, DeletionReasonWire, DeletionStageWire,
    MaterialDetailWire, MaterialReadWire, MaterialWire, TopicWorkbenchWire,
};

use crate::claim_record::{inaccessible_line, ClaimReference};
use crate::controls::{
    ActionControl, ActionKind, DetailDisclosure, EmptyState, FeedbackMessage, Tone,
};
use crate::form::{
    record_anchor, use_landing, use_outcome_shown, FormOutcome, FormRegion, FormToggle, Landing,
};
use crate::i18n::{use_text, Msg, Text};
use crate::material_forms::DeleteRequestForm;
use crate::material_forms::{
    InputKind, RegisterMaterialForm, ReportForm, VersionForm, WithdrawForm,
};
use crate::permission_panel::{effect_of, who_can_open, PanelRow, PermissionPanel};
use crate::topic_frame::TopicFrameState;
use crate::workbench::{
    image_interpretation, offline_blocks, read_workbench_deletion_progress,
    read_workbench_material_state_reflected, retry_workbench_deletion, utc, utc_date, ACCEPT_DOCX,
    ACCEPT_PDF,
};
use crate::workspace_nav::Area;

/// The first 12 hex digits of a SHA-256 digest; the record's `title` carries the full value.
pub(crate) fn digest_prefix(digest: &str) -> &str {
    digest.get(..12).unwrap_or(digest)
}

/// The binary input channel of an uploaded original, as `MaterialWire::channel` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OriginalKind {
    Pdf,
    Docx,
    /// PNG, JPEG or WebP; its body is a contributor interpretation, never extracted.
    Image,
}

impl OriginalKind {
    pub(crate) fn of_filename(name: &str) -> Option<Self> {
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".pdf") {
            Some(Self::Pdf)
        } else if lower.ends_with(".docx") {
            Some(Self::Docx)
        } else if [".png", ".jpg", ".jpeg", ".webp"]
            .iter()
            .any(|extension| lower.ends_with(extension))
        {
            Some(Self::Image)
        } else {
            None
        }
    }

    pub(crate) fn of_channel(channel: &str) -> Option<Self> {
        match channel {
            crate::machine_text::CHANNEL_PDF => Some(Self::Pdf),
            crate::machine_text::CHANNEL_DOCX => Some(Self::Docx),
            crate::machine_text::CHANNEL_IMAGE => Some(Self::Image),
            _ => None,
        }
    }

    pub(crate) fn label(self) -> Msg {
        match self {
            Self::Pdf => Msg::ChannelPdf,
            Self::Docx => Msg::ChannelDocx,
            Self::Image => Msg::ChannelImage,
        }
    }

    /// Whether `bytes` start with the signature of the channel (`%PDF-`, a zip
    /// local header) or, for an image, of the format its extension names
    /// (PNG, JPEG, `RIFF????WEBP`); the server checks them again.
    pub(crate) fn matches(self, name: &str, bytes: &[u8]) -> bool {
        match self {
            Self::Pdf => bytes.starts_with(b"%PDF-"),
            Self::Docx => bytes.starts_with(b"PK\x03\x04"),
            Self::Image => {
                let lower = name.to_ascii_lowercase();
                if lower.ends_with(".png") {
                    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
                } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
                    bytes.starts_with(b"\xFF\xD8\xFF")
                } else if lower.ends_with(".webp") {
                    bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(&b"WEBP"[..])
                } else {
                    false
                }
            }
        }
    }

    /// The file control's `accept` of a form that takes this channel.
    pub(crate) fn accept(self) -> &'static str {
        match self {
            Self::Pdf => ACCEPT_PDF,
            Self::Docx => ACCEPT_DOCX,
            Self::Image => crate::machine_text::ACCEPT_IMAGE,
        }
    }

    pub(crate) fn choose(self) -> Msg {
        match self {
            Self::Pdf => Msg::ChoosePdf,
            Self::Docx => Msg::ChooseDocx,
            Self::Image => Msg::ChooseImage,
        }
    }

    pub(crate) fn only(self) -> Msg {
        match self {
            Self::Pdf => Msg::OnlyPdf,
            Self::Docx => Msg::OnlyDocx,
            Self::Image => Msg::OnlyImage,
        }
    }

    pub(crate) fn mismatch(self) -> Msg {
        match self {
            Self::Pdf => Msg::MismatchPdf,
            Self::Docx => Msg::MismatchDocx,
            Self::Image => Msg::MismatchImage,
        }
    }

    /// What the form says about a selected original before it is uploaded.
    pub(crate) fn selected_note(self) -> Msg {
        match self {
            Self::Pdf | Self::Docx => Msg::OriginalNoteDocument,
            Self::Image => Msg::OriginalNoteImage,
        }
    }
}

/// The download route of a material's original; `None` opens the current version.
pub(crate) fn original_href(topic_id: Uuid, material_id: Uuid, version: Option<u64>) -> String {
    let path = format!("/api/topics/{topic_id}/materials/{material_id}/original");
    match version {
        Some(version) => format!("{path}?version={version}"),
        None => path,
    }
}

/// A version body as S-05 presents it for its `channel`: an offline record's
/// direct quote, recorder interpretation and missing reason apart, an image's
/// position and interpretation, never their raw markers; anything else as is.
/// Shared material content renders through the same component.
#[component]
pub(crate) fn MaterialBody(channel: String, body: String) -> Element {
    let t = use_text();
    if channel == crate::machine_text::CHANNEL_OFFLINE {
        if let Some(blocks) = offline_blocks(&body) {
            return rsx! {
                if let Some(quote) = blocks.quote {
                    div {
                        role: "group",
                        "aria-label": t.get(Msg::OfflineQuoteLabel).into_owned(),
                        class: "source-record__group",
                        h4 { class: "type-label", "{t.get(Msg::OfflineQuoteLabel)}" }
                        pre { class: "source-record__body", "{quote}" }
                    }
                }
                if let Some(interpretation) = blocks.interpretation {
                    div {
                        role: "group",
                        "aria-label": t.get(Msg::OfflineInterpretationLabel).into_owned(),
                        class: "source-record__group",
                        h4 { class: "type-label", "{t.get(Msg::OfflineInterpretationLabel)}" }
                        pre { class: "source-record__body", "{interpretation}" }
                    }
                }
                if let Some(reason) = blocks.reason {
                    div {
                        role: "group",
                        "aria-label": t.get(Msg::OfflineMissingReasonLabel).into_owned(),
                        class: "source-record__group",
                        h4 { class: "type-label", "{t.get(Msg::OfflineMissingReasonLabel)}" }
                        pre { class: "source-record__body", "{reason}" }
                    }
                }
            };
        }
    } else if OriginalKind::of_channel(&channel) == Some(OriginalKind::Image) {
        if let Some((position, interpretation)) = image_interpretation(&body) {
            return rsx! {
                p { class: "source-record__row",
                    {t.get(Msg::ImagePositionLine { position: position.to_owned() }).into_owned()}
                }
                pre { class: "source-record__body", "{interpretation}" }
            };
        }
    }
    rsx! {
        pre { class: "source-record__body", "{body}" }
    }
}

/// The name a channel token is shown by; a token the screen does not know is
/// shown as the server said it.
fn channel_msg(channel: &str) -> Msg {
    match channel {
        crate::machine_text::CHANNEL_MARKDOWN => Msg::ChannelMarkdown,
        crate::machine_text::CHANNEL_PDF => Msg::ChannelPdf,
        crate::machine_text::CHANNEL_DOCX => Msg::ChannelDocx,
        crate::machine_text::CHANNEL_IMAGE => Msg::ChannelImage,
        crate::machine_text::CHANNEL_OFFLINE => Msg::ChannelOffline,
        crate::machine_text::CHANNEL_ONLINE => Msg::ChannelOnline,
        crate::machine_text::CHANNEL_GIT => Msg::ChannelGit,
        crate::machine_text::CHANNEL_CONVERSATION => Msg::ChannelConversation,
        other => Msg::Verbatim(other.to_owned()),
    }
}

/// The name an audience token is shown by.
fn audience_msg(audience: &str) -> Msg {
    match audience {
        crate::machine_text::AUDIENCE_TOPIC_MEMBERS => Msg::AudienceTopicMembers,
        crate::machine_text::AUDIENCE_ONLY_ME => Msg::AudienceOnlyMe,
        other => Msg::Verbatim(other.to_owned()),
    }
}

/// The states a material is in, by name. A material that is none of them is
/// available. Withdrawal, a lost original location and an unconfirmed input
/// are different things (and may all hold), so each has its own name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MaterialState {
    Available,
    Withdrawn,
    LocationUnavailable,
    Unconfirmed,
}

impl MaterialState {
    fn msg(self) -> Msg {
        match self {
            Self::Available => Msg::StateAvailable,
            Self::Withdrawn => Msg::StateWithdrawn,
            Self::LocationUnavailable => Msg::StateLocationUnavailable,
            Self::Unconfirmed => Msg::StateUnconfirmed,
        }
    }
}

/// One state of a material by its name, with the symbol that tells it from
/// the others (the stylesheet draws it, so colour is never the only signal).
#[component]
fn StateName(state: MaterialState) -> Element {
    let t = use_text();
    let name = t.get(state.msg());
    match state {
        MaterialState::Available => rsx! {
            span { class: "source-record__state-name source-record__state--available", "{name}" }
        },
        MaterialState::Withdrawn => rsx! {
            span { class: "source-record__state-name source-record__state--withdrawn", "{name}" }
        },
        MaterialState::LocationUnavailable => rsx! {
            span { class: "source-record__state-name source-record__state--lost", "{name}" }
        },
        MaterialState::Unconfirmed => rsx! {
            span { class: "source-record__state-name source-record__state--unconfirmed", "{name}" }
        },
    }
}

/// The states of `material`, in the order the record names them.
pub(crate) fn material_states(material: &MaterialWire) -> Vec<MaterialState> {
    let mut states = Vec::new();
    if material.withdrawal.is_some() {
        states.push(MaterialState::Withdrawn);
    }
    if !material.access_losses.is_empty() {
        states.push(MaterialState::LocationUnavailable);
    }
    if material.unconfirmed
        || material
            .online
            .as_ref()
            .is_some_and(|online| online.issue.is_some())
        || material.extraction.as_deref() == Some(crate::machine_text::UNCONFIRMED_EXTRACTION)
    {
        states.push(MaterialState::Unconfirmed);
    }
    if states.is_empty() {
        states.push(MaterialState::Available);
    }
    states
}

/// Why a body read gave no text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unreadable {
    /// The read was refused or failed.
    Refused,
    /// The material's original text is awaiting deletion confirmation.
    DeletionPending,
}

/// What a material's body shows: the answer to the read for the opening the
/// member asked for (the current version, or one chosen from the history). An
/// answer that belongs to an earlier opening, or to a body since closed,
/// settles nothing.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct BodyRead {
    pub(crate) detail: Option<MaterialDetailWire>,
    pub(crate) pending: bool,
    pub(crate) failed: bool,
    /// The read says the original text's deletion is unconfirmed: the record
    /// is a progress row whatever the list still shows.
    pub(crate) deletion_pending: bool,
    pub(crate) generation: u64,
}

impl BodyRead {
    /// An open body is unsettled even before its read-start effect runs.
    pub(crate) fn busy(&self, open: bool) -> bool {
        open && !self.deletion_pending && (self.pending || (self.detail.is_none() && !self.failed))
    }

    /// An opening (or the lack of one) starts: whatever was read for an
    /// earlier one no longer answers it.
    pub(crate) fn begin(&mut self, open: bool) -> u64 {
        self.generation += 1;
        self.pending = open;
        self.failed = false;
        self.deletion_pending = false;
        self.detail = None;
        self.generation
    }

    /// The read for the opening of `generation` answers. `false` when that
    /// opening is no longer the current one.
    pub(crate) fn answer(
        &mut self,
        generation: u64,
        result: Result<MaterialDetailWire, Unreadable>,
    ) -> bool {
        if generation != self.generation {
            return false;
        }
        self.detail = None;
        match result {
            Ok(detail) => self.detail = Some(detail),
            Err(Unreadable::Refused) => self.failed = true,
            Err(Unreadable::DeletionPending) => self.deletion_pending = true,
        }
        self.pending = false;
        true
    }
}

/// The materials section: its heading with the button that opens the
/// registration in place (not a dialog), the form, the count of cited items
/// the member cannot access (never their names), and one source-record per
/// material. A confirmed registration closes the form, says so beside the
/// button and moves the focus to the button, then to the new material once the
/// read that holds it is on the screen.
#[component]
pub(crate) fn MaterialsSection(
    data: Rc<TopicWorkbenchWire>,
    reload: u64,
    onshare: Callback<Uuid>,
    /// Whether the list (or its empty state) is shown: the whole-area empty
    /// state of a topic with nothing recorded stands in for it.
    show_list: bool,
    /// Whether the list opens with the material-version gloss. The evidence
    /// screen turns it off: its claims section, above, carries the screen's one.
    #[props(default = true)]
    gloss: bool,
) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let register = frame.material_forms.register.slot(Uuid::nil());
    let on_demand = register.on_demand;
    let deferred = use_landing(on_demand, data.clone());
    // The branch the member registered on says what the success sentence is.
    let outcome = if register.model.read().draft.input == InputKind::Online {
        Msg::OutcomeOnlineRegistered
    } else {
        Msg::OutcomeMaterialRegistered
    };
    rsx! {
        section {
            "aria-labelledby": "materials-heading",
            class: "section stack",
            "data-focus-deferred": deferred().map(|landing| landing.element_id()),
            div { class: "action-row",
                h2 { id: "materials-heading", class: "type-heading", "{t.get(Msg::MaterialsHeading)}" }
                FormToggle {
                    base: "register-material",
                    label: Msg::RegisterMaterialOpen,
                    outcome,
                    on_demand,
                    offered: true,
                }
            }
            FormRegion { base: "register-material", on_demand,
                RegisterMaterialForm { data: data.clone(), reload_generation: reload }
            }
            if show_list && data.materials.is_empty() && data.pending_deletions.is_empty() {
                EmptyState { text: t.get(Msg::EmptyNone).into_owned() }
            }
            if data.inaccessible_evidence_count > 0 {
                p { "{inaccessible_line(t, data.inaccessible_evidence_count)}" }
            }
            ImportFeedback {}
            RefreshFeedback {}
            AdoptFeedback {}
            GitFeedback {}
            ConversationFeedback {}
            // <12.29> One gloss above the first material card, not one per card.
            if gloss && show_list && !data.materials.is_empty() {
                p { class: "type-meta", "data-gloss": "material", "{t.get(Msg::MaterialVersionGloss)}" }
            }
            for (id, material, position) in material_slots(&data, show_list) {
                MaterialSlot {
                    key: "{id}",
                    data: data.clone(),
                    material_id: id,
                    material,
                    position,
                    reload,
                    onshare,
                }
            }
        }
    }
}

/// For each material of the visible list, its place `(n, m)` among the
/// materials that share its exact title (in list order), or `None` when no
/// other visible material has that title. Only the list the viewer is allowed
/// to see is counted, so a hidden title never changes a name.
fn duplicate_positions(materials: &[MaterialWire]) -> Vec<Option<(usize, usize)>> {
    materials
        .iter()
        .enumerate()
        .map(|(index, material)| {
            let same = |other: &&MaterialWire| other.title == material.title;
            let total = materials.iter().filter(same).count();
            (total > 1).then(|| {
                let before = materials[..index].iter().filter(same).count();
                (before + 1, total)
            })
        })
        .collect()
}

/// The line of a change that took a material out of use: who, when and why,
/// then where its impact is reviewed.
fn change_lines(
    t: Text,
    topic_id: Uuid,
    change: &ChangeReasonWire,
    wording: impl Fn(String, String, String) -> Msg,
) -> Element {
    rsx! {
        p { class: "source-record__row",
            "{t.get(wording(change.changed_by.clone(), utc(change.changed_at_micros, &t), change.reason.clone()))}"
        }
        crate::topic_links::InAppLink {
            class: "link-control".to_owned(),
            href: crate::impact::impact_href(topic_id),
            "{t.get(Msg::ReviewImpact)}"
        }
    }
}

/// A recorder that was not told the outcome is unknown, and the confirmation
/// that sends the same request again.
#[component]
fn UnknownOutcome(
    id: String,
    unknown: Msg,
    reason: Msg,
    action: Msg,
    pending: bool,
    onretry: EventHandler<()>,
) -> Element {
    let t = use_text();
    let unknown = t.get(unknown).into_owned();
    let reason = t.get(reason).into_owned();
    let action = t.get(action).into_owned();
    rsx! {
        FeedbackMessage {
            id: "{id}-error",
            tone: Tone::Error,
            text: unknown,
        }
        p { id: "{id}-recovery-reason", class: "type-meta",
            "{reason}"
        }
        ActionControl {
            id: "{id}-recovery",
            label: action,
            kind: ActionKind::Secondary,
            busy: pending,
            busy_label: t.get(Msg::RetryingAction).into_owned(),
            described_by: format!("{id}-recovery-reason"),
            onclick: move |_| onretry.call(()),
        }
    }
}

/// The result is said while the section that draws it is here: leaving it
/// ends a success (a failure and the unconfirmed outcome with its recovery
/// are not success and stay), and a success confirmed away is never drawn.
fn use_success_lifetime(shown: Signal<bool>, outcome: Signal<Option<crate::command::Outcome>>) {
    crate::success_lifetime::use_presence(shown, true, move || {
        let mut outcome = outcome;
        if let Ok(mut said) = outcome.try_write() {
            if said.as_ref().is_some_and(|said| said.success) {
                *said = None;
            }
        };
    });
}

/// What the page's one Git registration says, drawn once whatever the form
/// shows: its result and, when its outcome is unknown, the confirmation that
/// sends the same request again. It does not depend on the form being open: a
/// registration whose answer was lost may already have been recorded. A
/// confirmed registration closes the form it was made in.
#[component]
fn GitFeedback() -> Element {
    let Some(online) = try_use_context::<crate::online_material::OnlineMaterial>() else {
        return rsx! {};
    };
    let frame = use_context::<TopicFrameState>();
    let mut on_demand = frame.material_forms.register.slot(Uuid::nil()).on_demand;
    use_success_lifetime(online.shown, online.git_register.outcome);
    let registered = (online.git_registered)();
    let mut seen = use_signal(move || registered);
    use_effect(use_reactive!(|registered| {
        if registered != *seen.peek() {
            seen.set(registered);
            on_demand.write().closed();
        }
    }));
    let retry = online.git_register.retry.read().clone();
    rsx! {
        if retry.unknown {
            UnknownOutcome {
                id: "git-register",
                unknown: Msg::GitRegisterUnknown,
                reason: Msg::GitRegisterRecoveryReason,
                action: Msg::GitRegisterRecoveryAction,
                pending: retry.pending,
                onretry: move |()| {
                    if let Some(request) = online.git_register.recover() {
                        online.send_git_register.call(request);
                    }
                },
            }
        }
        crate::command::OutcomeLine {
            id: "git-register".to_owned(),
            slot: online.git_register.outcome,
        }
    }
}

/// What the page's one conversation registration says, drawn once whatever
/// the form shows, as [`GitFeedback`] does for a Git document: a registration
/// whose answer was lost may already have been recorded, so its recovery is
/// outside the form.
#[component]
fn ConversationFeedback() -> Element {
    let Some(online) = try_use_context::<crate::online_material::OnlineMaterial>() else {
        return rsx! {};
    };
    let frame = use_context::<TopicFrameState>();
    let mut on_demand = frame.material_forms.register.slot(Uuid::nil()).on_demand;
    use_success_lifetime(online.shown, online.conversation_register.outcome);
    let registered = (online.conversation_registered)();
    let mut seen = use_signal(move || registered);
    use_effect(use_reactive!(|registered| {
        if registered != *seen.peek() {
            seen.set(registered);
            on_demand.write().closed();
        }
    }));
    let retry = online.conversation_register.retry.read().clone();
    rsx! {
        if retry.unknown {
            UnknownOutcome {
                id: "conversation-register",
                unknown: Msg::ConversationRegisterUnknown,
                reason: Msg::ConversationRegisterRecoveryReason,
                action: Msg::ConversationRegisterRecoveryAction,
                pending: retry.pending,
                onretry: move |()| {
                    if let Some(request) = online.conversation_register.recover() {
                        online.send_conversation_register.call(request);
                    }
                },
            }
        }
        crate::command::OutcomeLine {
            id: "conversation-register".to_owned(),
            slot: online.conversation_register.outcome,
        }
    }
}

/// The import-again action of an unconfirmed online material: the fetch in
/// progress shows on the button. What the page's one import reports is
/// [`ImportFeedback`]'s.
#[component]
fn ImportAgain(material_id: Uuid, version: u64) -> Element {
    let t = use_text();
    let Some(import) = try_use_context::<crate::online_material::OnlineMaterial>() else {
        return rsx! {};
    };
    let anchor = record_anchor("material", &material_id);
    rsx! {
        ActionControl {
            id: "{anchor}-import",
            label: t.get(Msg::ImportAgainAction).into_owned(),
            kind: ActionKind::Secondary,
            busy: import.importing(),
            busy_label: if import.fetching() { t.get(Msg::FetchingAction).into_owned() } else { t.get(Msg::ImportAgainAction).into_owned() },
            onclick: move |_| import.import_again(material_id, version),
        }
    }
}

/// What the page's one import says, drawn once whichever material it was for:
/// when its outcome is unknown, the confirmation that sends the same request
/// again, and the last result. It does not depend on the material still
/// being importable: an import whose answer was lost may already have been
/// recorded, and the next read then says it is not importable any more.
#[component]
fn ImportFeedback() -> Element {
    let Some(import) = try_use_context::<crate::online_material::OnlineMaterial>() else {
        return rsx! {};
    };
    use_success_lifetime(import.shown, import.import.outcome);
    let retry = import.import.retry.read().clone();
    rsx! {
        if retry.unknown {
            UnknownOutcome {
                id: "online-import",
                unknown: Msg::ImportUnknown,
                reason: Msg::ImportRecoveryReason,
                action: Msg::ImportRecoveryAction,
                pending: retry.pending,
                onretry: move |()| {
                    if let Some(request) = import.import.recover() {
                        import.send_import.call(request);
                    }
                },
            }
        }
        crate::command::OutcomeLine {
            id: "online-import".to_owned(),
            slot: import.import.outcome,
        }
    }
}

/// The refresh action of a confirmed online material: the check in progress
/// shows on the button. What the page's one refresh reports is
/// [`RefreshFeedback`]'s.
#[component]
fn RefreshAction(material_id: Uuid, version: u64) -> Element {
    let t = use_text();
    let Some(online) = try_use_context::<crate::online_material::OnlineMaterial>() else {
        return rsx! {};
    };
    let anchor = record_anchor("material", &material_id);
    rsx! {
        ActionControl {
            id: "{anchor}-refresh",
            label: t.get(Msg::RefreshFromSource).into_owned(),
            kind: ActionKind::Secondary,
            busy: online.refreshing_of(material_id),
            busy_label: if online.checking() { t.get(Msg::CheckingSourceAction).into_owned() } else { t.get(Msg::RefreshFromSource).into_owned() },
            blocked: online.refreshing(),
            onclick: move |_| online.refresh_from_source(material_id, version),
        }
    }
}

/// What the page's one refresh says, drawn once whichever material it was
/// for: its result and, when its outcome is unknown, the confirmation that
/// sends the same request again.
#[component]
fn RefreshFeedback() -> Element {
    let Some(online) = try_use_context::<crate::online_material::OnlineMaterial>() else {
        return rsx! {};
    };
    use_success_lifetime(online.shown, online.refresh.outcome);
    let retry = online.refresh.retry.read().clone();
    rsx! {
        if retry.unknown {
            UnknownOutcome {
                id: "online-refresh",
                unknown: Msg::RefreshUnknown,
                reason: Msg::RefreshRecoveryReason,
                action: Msg::RefreshRecoveryAction,
                pending: retry.pending,
                onretry: move |()| {
                    if let Some(request) = online.refresh.recover() {
                        online.send_refresh.call(request);
                    }
                },
            }
        }
        crate::command::OutcomeLine {
            id: "online-refresh".to_owned(),
            slot: online.refresh.outcome,
        }
    }
}

/// What the page's one adoption says, drawn once whichever material it was
/// for. It does not depend on the newer version still being shown: an
/// adoption whose answer was lost may already have been recorded.
#[component]
fn AdoptFeedback() -> Element {
    let Some(online) = try_use_context::<crate::online_material::OnlineMaterial>() else {
        return rsx! {};
    };
    use_success_lifetime(online.shown, online.adopt.outcome);
    let retry = online.adopt.retry.read().clone();
    rsx! {
        if retry.unknown {
            UnknownOutcome {
                id: "online-adopt",
                unknown: Msg::AdoptUnknown,
                reason: Msg::AdoptRecoveryReason,
                action: Msg::AdoptRecoveryAction,
                pending: retry.pending,
                onretry: move |()| {
                    if let Some(request) = online.adopt.recover() {
                        online.send_adopt.call(request);
                    }
                },
            }
        }
        crate::command::OutcomeLine {
            id: "online-adopt".to_owned(),
            slot: online.adopt.outcome,
        }
    }
}

/// The adopt action of the newer version found at the source. The request
/// takes the version in use and the text's digest as they are when the
/// button is pressed, and the text of that digest must be on the screen.
#[component]
fn AdoptAction(material_id: Uuid, version: u64, sha256: String, reviewed: bool) -> Element {
    let t = use_text();
    let Some(online) = try_use_context::<crate::online_material::OnlineMaterial>() else {
        return rsx! {};
    };
    let anchor = record_anchor("material", &material_id);
    rsx! {
        ActionControl {
            id: "{anchor}-adopt",
            label: t.get(Msg::AdoptThisVersion).into_owned(),
            kind: ActionKind::Secondary,
            busy: online.adopting_of(material_id),
            busy_label: if online.adoption_in_flight() { t.get(Msg::AdoptingAction).into_owned() } else { t.get(Msg::AdoptThisVersion).into_owned() },
            // The registrant adopts the text the page showed: without it, or
            // while another card's adoption is open, nothing is sent.
            blocked: !reviewed || online.adopting(),
            described_by: format!("{anchor}-newer-text"),
            onclick: move |_| online.adopt_newer(material_id, version, sha256.clone()),
        }
    }
}

/// The newer version the source has, for the registrant: when it was found,
/// the markers of both versions, its text (shown as written, never rendered)
/// and the way to adopt it. The text is read with the material, so it is
/// there once the material is opened.
#[component]
fn NewerVersion(
    material_id: Uuid,
    version: u64,
    in_use: String,
    newer: NewerOnlineVersionWire,
    body: Option<String>,
    /// Whether the registrant may still adopt it (not withdrawn, in scope,
    /// confirmed); the observation is told either way.
    adoptable: bool,
    /// Whether the text of `newer` has been on the screen.
    reviewed: bool,
    /// Whether the registrant may compare the two versions (the material is
    /// not withdrawn).
    comparable: bool,
    /// Where a Git document lives and what was reviewed; its commits head
    /// the version lines.
    git: Option<ideapot_wire::connector::GitMaterialWire>,
) -> Element {
    let t = use_text();
    let anchor = record_anchor("material", &material_id);
    rsx! {
        section {
            id: "{anchor}-newer",
            role: "group",
            "aria-labelledby": "{anchor}-newer-heading",
            "data-component": "newer-version",
            class: "source-record__group",
            h4 { id: "{anchor}-newer-heading", class: "type-label", "{t.get(Msg::NewerVersionHeading)}" }
            p { class: "source-record__row",
                {t.get(Msg::NewerFoundLine { at: utc(newer.observed_at_micros, &t), version: newer.version }).into_owned()}
            }
            if let (Some(commit), Some((reviewed_commit, reviewed_at))) = (&newer.commit, git.as_ref().and_then(|git| git.commit.as_ref().zip(git.committed_at_micros))) {
                p { class: "source-record__row", title: "{reviewed_commit}",
                    {t.get(Msg::GitReviewedVersionLine { commit: crate::git_material::short_commit(reviewed_commit), at: utc(reviewed_at, &t) }).into_owned()}
                }
                p { class: "source-record__row", title: "{commit.sha}",
                    {t.get(Msg::GitLatestVersionLine { commit: crate::git_material::short_commit(&commit.sha), at: utc(commit.committed_at_micros, &t), found: utc(newer.observed_at_micros, &t) }).into_owned()}
                }
                p { class: "type-meta", "{t.get(Msg::GitOnlyChangedCommitsNote)}" }
            } else {
                p { class: "source-record__row",
                    {t.get(Msg::NewerInUseLine { marker: in_use }).into_owned()}
                }
                p { class: "source-record__row", title: "{newer.sha256}",
                    {t.get(Msg::NewerLatestLine { marker: newer.revision.clone(), prefix: digest_prefix(&newer.sha256).to_owned() }).into_owned()}
                }
            }
            DetailDisclosure {
                id: format!("{anchor}-newer-text"),
                summary: t.get(Msg::ShowNewerVersion).into_owned(),
                if let Some(body) = &body {
                    pre { class: "source-record__body", "{body}" }
                } else {
                    p { class: "source-record__row", "{t.get(Msg::NewerOpenToRead)}" }
                }
            }
            if comparable {
                crate::version_diff::CompareAction { material_id }
            }
            if adoptable {
                AdoptAction { material_id, version, sha256: newer.sha256.clone(), reviewed }
            }
        }
    }
}

/// The digest of the newer version the workbench list shows for a material.
fn listed_newer_sha(material: &MaterialWire) -> Option<String> {
    material
        .online
        .as_ref()
        .and_then(|online| online.newer.as_ref())
        .map(|newer| newer.sha256.clone())
}

/// The newer text the opened detail carries, only when the detail was read
/// for the very version the list shows: what the registrant reviews is then
/// what the adoption's digest names.
fn reviewed_newer_body(
    material: &MaterialWire,
    detail: Option<&MaterialDetailWire>,
) -> Option<String> {
    let listed = listed_newer_sha(material)?;
    let detail = detail?;
    (listed_newer_sha(&detail.material).as_deref() == Some(listed.as_str()))
        .then(|| detail.newer_body.clone())
        .flatten()
}

/// One material as a source-record: the article that every link and focus to
/// the material goes to (`#material-{id}`).
#[component]
pub(crate) fn SourceRecord(
    data: Rc<TopicWorkbenchWire>,
    material: MaterialWire,
    reload: u64,
    onshare: Callback<Uuid>,
    /// This material's place among the visible materials that share its
    /// title, `(n, m)`; `None` when its title is unique in the list.
    position: Option<(usize, usize)>,
    /// The element the focus of a confirmed deletion request is waiting to
    /// go to while the official view hides this content (set by the slot).
    #[props(default)]
    focus_deferred: Option<String>,
    /// Whether the body read of this slot ever said the original text's
    /// deletion is unconfirmed; the slot owns it and draws the progress row
    /// from then on, so this record never draws one itself.
    deletion_seen: Signal<bool>,
) -> Element {
    let t = use_text();
    let topic_id = data.topic_id;
    let material_id = material.material_id;
    let anchor = record_anchor("material", &material_id);
    let minimum_cursor = crate::live_updates::use_minimum(
        Some(topic_id.to_string()),
        &[
            ideapot_wire::ChangeKind::Material,
            ideapot_wire::ChangeKind::Share,
        ],
    );
    // What was asked for: nothing (closed), the current version or one chosen
    // from the history. Reading it again on every opening checks the member's
    // current permission.
    let mut selected = use_signal(|| None::<Option<u64>>);
    let mut body_read = use_signal(BodyRead::default);
    let current_version = material.version;
    // A second observation replaces the newer version the opened detail was
    // read for, so the digest the list shows asks for the detail again.
    let listed_newer = listed_newer_sha(&material);
    let online_page = try_use_context::<crate::online_material::OnlineMaterial>();
    let displayed = reviewed_newer_body(&material, body_read.read().detail.as_ref())
        .and_then(|_| listed_newer.clone());
    use_effect(use_reactive!(|displayed| {
        if let (Some(digest), Some(page)) = (displayed, online_page) {
            let mut reviewed = page.reviewed;
            reviewed.write().insert(material_id, digest);
        }
    }));
    let reviewed_before = online_page.is_some_and(|page| {
        listed_newer.is_some() && page.reviewed.read().get(&material_id) == listed_newer.as_ref()
    });
    use_effect(use_reactive!(|current_version, listed_newer| {
        let _ = (current_version, listed_newer);
        let minimum = minimum_cursor().cursor;
        let asked = selected();
        let generation = body_read.write().begin(asked.is_some());
        if let Some(version) = asked {
            spawn(async move {
                let result = crate::live_updates::read_reflected(|| {
                    read_workbench_material_state_reflected(
                        topic_id.to_string(),
                        material_id.to_string(),
                        version,
                        minimum.clone(),
                    )
                })
                .await
                .map_err(|_| Unreadable::Refused)
                .and_then(|(value, _)| match value {
                    MaterialReadWire::Available(detail) => Ok(*detail),
                    // The text stopped being readable before the list says
                    // so: the record is the progress row from now on.
                    MaterialReadWire::Pending { .. } => Err(Unreadable::DeletionPending),
                });
                settle_body_read(body_read, deletion_seen, generation, result);
            });
        }
    }));
    let read = body_read();
    if read.deletion_pending {
        // The slot draws the progress row in this record's place.
        return rsx! {};
    }
    let pending = read.pending;
    let failed = read.failed;
    let open = selected().is_some();
    let content_busy = read.busy(open);
    let (shown_version, latest_version) =
        read.detail
            .as_ref()
            .map_or((current_version, current_version), |value| {
                (
                    selected().flatten().unwrap_or(value.material.version),
                    current_version.max(value.material.version),
                )
            });
    let shown = read.detail;
    // The shown version's original and extraction; the current version's while closed.
    let shown_record = shown.as_ref().and_then(|value| {
        value
            .material
            .versions
            .iter()
            .find(|record| record.version == shown_version)
    });
    let (has_original, extraction, extraction_reason) = match shown_record {
        Some(record) => (
            record.has_original,
            record.extraction.clone(),
            record.extraction_reason.clone(),
        ),
        None => (
            material.has_original,
            material.extraction.clone(),
            material.extraction_reason.clone(),
        ),
    };
    let original_version = shown
        .as_ref()
        .map(|_| shown_version)
        .filter(|version| *version != latest_version);
    // An image's version body is the contributor's interpretation, never an extraction.
    let image = OriginalKind::of_channel(&material.channel) == Some(OriginalKind::Image);
    let known_time = material
        .authored_at_micros
        .map(|micros| utc_date(micros, &t))
        .unwrap_or_else(|| t.get(Msg::ValueUnknown).into_owned());
    let states = material_states(&material);
    let online = material.online.is_some();
    let linked: Vec<_> = data
        .claims
        .iter()
        .filter(|claim| {
            claim
                .evidence
                .iter()
                .any(|citation| citation.material_id == material_id)
        })
        .cloned()
        .collect();
    let panel_rows = vec![
        PanelRow::new(Msg::PermissionWho, who_can_open(&material.audience, online)),
        PanelRow::new(Msg::PermissionEffect, effect_of(material.excluded, online)),
    ];
    // The card names the version it shows: when and by whom that version was
    // recorded (the registration's only while the read lists no versions).
    let (meta_by, meta_at) = material
        .versions
        .iter()
        .find(|record| record.version == material.version)
        .map_or(
            (material.contributor.clone(), material.registered_at_micros),
            |current| (current.recorded_by.clone(), current.recorded_at_micros),
        );
    let note = material.can_share.then_some(Msg::PermissionShareNote);
    let open_name = t
        .get(if open {
            Msg::CloseMaterialName {
                title: material.title.clone(),
                position,
            }
        } else {
            Msg::OpenMaterialName {
                title: material.title.clone(),
                position,
            }
        })
        .into_owned();
    {
        let machine_extracted = crate::machine_text::EXTRACTED;
        rsx! {
            article {
                id: "{anchor}",
                class: "source-record",
                tabindex: "-1",
                "data-component": "source-record",
                "data-focus-deferred": focus_deferred,
                "aria-labelledby": "{anchor}-title",
                h3 { id: "{anchor}-title", class: "type-heading", "{material.title}" }
                p { class: "source-record__row",
                    {t.get(Msg::MaterialMeta { contributor: meta_by, version: material.version, at: utc(meta_at, &t), audience: t.get(audience_msg(&material.audience)).into_owned() }).into_owned()}
                }
                p { class: "source-record__row",
                    {t.get(Msg::ChannelLine { channel: t.get(channel_msg(&material.channel)).into_owned() }).into_owned()}
                }
                p { class: "source-record__state",
                    span { "{t.get(Msg::StateLabel)}" }
                    for state in states.iter().copied() {
                        StateName { key: "{state:?}", state }
                    }
                }
                if let Some(change) = &material.withdrawal {
                    {change_lines(t, topic_id, change, |who, at, reason| Msg::WithdrawnBy { who, at, reason })}
                }
                for change in &material.access_losses {
                    {change_lines(t, topic_id, change, |who, at, reason| Msg::LocationUnavailableBy { who, at, reason })}
                }
                if let Some(online) = &material.online {
                    div {
                        role: "group",
                        "aria-label": if online.conversation.is_some() { t.get(Msg::ConversationSourceLabel).into_owned() } else if online.git.is_some() { t.get(Msg::GitSourceLabel).into_owned() } else { t.get(Msg::OnlineSourceLabel).into_owned() },
                        class: "source-record__group",
                        p { class: "source-record__row", {t.get(Msg::OnlineSourceLine { source: online.source.clone() }).into_owned()} }
                        p { class: "source-record__row", {t.get(crate::conversation::boundary_msg(online)).into_owned()} }
                        if let Some(git) = &online.git {
                            {crate::git_material::record_lines(t, git, online.newer.is_some())}
                        }
                        if let Some(conversation) = &online.conversation {
                            {crate::conversation::record_lines(t, conversation, online.issue.is_some())}
                        }
                        p { class: "source-record__row", {t.get(Msg::OnlineCollectedLine { at: utc(online.collected_at_micros, &t) }).into_owned()} }
                        if let Some(kind) = &online.version_kind {
                            p { class: "source-record__row", {t.get(Msg::OnlineVersionKindLine { kind: kind.clone() }).into_owned()} }
                        }
                        if let Some(sha) = &online.sha256 {
                            p { class: "source-record__row", title: "{sha}",
                                {t.get(Msg::OnlineStoredShaLine { prefix: digest_prefix(sha).to_owned() }).into_owned()}
                            }
                        }
                        if let Some(issue) = &online.issue {
                            p { class: "source-record__row", {t.get(Msg::OnlineUnconfirmedLine { issue: issue.clone() }).into_owned()} }
                            p { class: "source-record__row", "{t.get(Msg::OnlineNeverOffered)}" }
                        }
                        if online.conversation.is_some() {
                            {crate::conversation::agreement_lines(t)}
                        }
                        if online.scope_revoked {
                            p { id: "{anchor}-scope-revoked", class: "source-record__row", "{t.get(Msg::OnlineScopeRevoked)}" }
                            p { class: "type-meta", "{t.get(Msg::OnlineScopeRevokedNote)}" }
                        }
                        if online.can_import_again {
                            ImportAgain { material_id, version: current_version }
                        }
                        if online.can_refresh {
                            RefreshAction { material_id, version: current_version }
                        }
                        for restored in &online.access_restored {
                            p { key: "{restored.changed_at_micros}-{restored.changed_by}", class: "source-record__row",
                                {t.get(Msg::AccessRestoredLine { who: restored.changed_by.clone(), at: utc(restored.changed_at_micros, &t) }).into_owned()}
                            }
                        }
                        // A loss the registrant recorded is the one the source's
                        // removal explains; a recipient's report is not.
                        if material.can_withdraw && !material.can_report_access_lost {
                            p { class: "source-record__row", "{t.get(Msg::WithdrawHint)}" }
                            if online.git.is_some() {
                                p { class: "source-record__row", "{t.get(Msg::GitMovedHint)}" }
                            }
                        }
                    }
                    if let Some(newer) = &online.newer {
                        NewerVersion {
                            material_id,
                            version: current_version,
                            in_use: material.source_revision.clone(),
                            newer: newer.clone(),
                            git: online.git.clone(),
                            body: reviewed_newer_body(&material, shown.as_ref()),
                            adoptable: online.can_refresh,
                            comparable: material.can_withdraw,
                            reviewed: reviewed_before || reviewed_newer_body(&material, shown.as_ref()).is_some(),
                        }
                    }
                    if material.can_withdraw {
                        crate::version_diff::VersionDiff {
                            material_id,
                            version: current_version,
                            in_use: material.source_revision.clone(),
                            newer: online.newer.clone(),
                        }
                    }
                }
                // The original first, then its position-marked extraction or, for
                // an image, the contributor's unverified interpretation. A
                // corrected offline record shows its blocks in its own group
                // and offers the original beside them.
                if has_original && material.offline.is_none() {
                    div {
                        role: "group",
                        "aria-label": if image { t.get(Msg::OriginalAndInterpretationGroup).into_owned() } else { t.get(Msg::OriginalAndExtractionGroup).into_owned() },
                        class: "source-record__parts",
                        div { class: "source-record__original",
                            h4 { class: "type-label", "{t.get(Msg::OriginalHeading)}" }
                            a {
                                class: "link-control",
                                href: original_href(topic_id, material_id, original_version),
                                download: "",
                                "{t.get(Msg::OpenOriginalLink)}"
                            }
                        }
                        if image {
                            div { class: "source-record__derived",
                                h4 { class: "type-label", "{t.get(Msg::InterpretationLabel)}" }
                                if let Some(extraction) = &extraction {
                                    p { "{extraction}" }
                                }
                                if let Some(reason) = &extraction_reason {
                                    p { {t.get(Msg::ExtractionReasonLine { reason: reason.clone() }).into_owned()} }
                                }
                                if let Some(value) = &shown {
                                    MaterialBody { channel: material.channel.clone(), body: value.body.clone() }
                                } else {
                                    p { "{t.get(Msg::OpenToReadInterpretation)}" }
                                }
                            }
                        } else {
                            div { class: "source-record__derived",
                                h4 { class: "type-label", "{t.get(Msg::ExtractionHeading)}" }
                                if let Some(extraction) = &extraction {
                                    p { "{extraction}" }
                                }
                                if let Some(reason) = &extraction_reason {
                                    p { {t.get(Msg::ExtractionReasonLine { reason: reason.clone() }).into_owned()} }
                                }
                                if let Some(value) = &shown {
                                    if value.body.is_empty() {
                                        p { "{t.get(Msg::NoExtractedText)}" }
                                    } else {
                                        pre { class: "source-record__body", "{value.body}" }
                                    }
                                } else if extraction.as_deref() == Some(machine_extracted) {
                                    p { "{t.get(Msg::OpenToReadExtraction)}" }
                                }
                            }
                        }
                    }
                } else if let Some(extraction) = &extraction {
                    p { class: "source-record__row", "{extraction}" }
                }
                // An offline record shows who recorded it, when and who took
                // part, then its direct quote and the recorder's interpretation
                // apart, or why no record exists; never its raw block markers.
                if let Some(offline) = &material.offline {
                    div {
                        role: "group",
                        "aria-label": t.get(Msg::ChannelOffline).into_owned(),
                        class: "source-record__group",
                        p { class: "source-record__row", {t.get(Msg::OfflineKindLine { kind: offline.kind.clone() }).into_owned()} }
                        if let Some(status) = &offline.status {
                            p { class: "source-record__row", "{status}" }
                        }
                        p { class: "source-record__row", {t.get(Msg::OfflineRecorderLine { recorder: material.contributor.clone() }).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::OfflineKnownTimeLine { time: known_time.clone() }).into_owned()} }
                        p { class: "source-record__row source-record__body",
                            {t.get(Msg::OfflineContextLine { context: offline.participation_context.clone() }).into_owned()}
                        }
                        if has_original {
                            div { class: "source-record__original",
                                h4 { class: "type-label", "{t.get(Msg::OriginalHeading)}" }
                                a {
                                    class: "link-control",
                                    href: original_href(topic_id, material_id, Some(shown_version)),
                                    download: "",
                                    "{t.get(Msg::OpenOriginalLink)}"
                                }
                            }
                        }
                        if let Some(value) = &shown {
                            MaterialBody { channel: material.channel.clone(), body: value.body.clone() }
                        } else {
                            p { class: "source-record__row", "{t.get(Msg::OpenToReadRecord)}" }
                        }
                    }
                }
                p { class: "source-record__row", {t.get(Msg::OriginalLocationLine { value: material.original_location.clone() }).into_owned()} }
                p { class: "source-record__row", {t.get(Msg::OriginalVersionLine { value: material.source_revision.clone() }).into_owned()} }
                if material.offline.is_none() {
                    p { class: "source-record__row", {t.get(Msg::AuthoredOnLine { value: known_time.clone() }).into_owned()} }
                }
                if let Some(digest) = &material.digest {
                    p { class: "source-record__row", title: "{digest}",
                        {t.get(Msg::DigestLine { prefix: digest_prefix(digest).to_owned() }).into_owned()}
                    }
                }
                if let Some(size) = material.size_bytes {
                    p { class: "source-record__row", {t.get(Msg::SizeLine { bytes: size }).into_owned()} }
                }
                section {
                    "aria-labelledby": "{anchor}-claims-heading",
                    class: "source-record__group",
                    h4 { id: "{anchor}-claims-heading", class: "type-label",
                        "{t.get(Msg::LinkedClaimsHeading)}"
                    }
                    if linked.is_empty() {
                        EmptyState { text: t.get(Msg::EmptyNone).into_owned() }
                    } else {
                        ul { class: "item-list",
                            for claim in linked {
                                ClaimReference {
                                    key: "{claim.claim_id}",
                                    data: data.clone(),
                                    claim,
                                    material_id,
                                    current: Area::Evidence,
                                }
                            }
                        }
                    }
                }
                PermissionPanel {
                    id: "{anchor}-permission",
                    heading: Msg::PermissionHeading,
                    nested: true,
                    rows: panel_rows,
                    note,
                    if material.can_share {
                        div { class: "action-row",
                            ActionControl {
                                id: "share-{anchor}",
                                label: t.get(Msg::ShareAction).into_owned(),
                                kind: ActionKind::Secondary,
                                onclick: move |_| onshare.call(material_id),
                            }
                        }
                    }
                }
                div { class: "action-row",
                    ActionControl {
                        id: "{anchor}-open",
                        accessible_name: Some(open_name),
                        stays_in_simple: true,
                        label: if open { t.get(Msg::CloseMaterialAction).into_owned() } else { t.get(Msg::OpenMaterialAction).into_owned() },
                        kind: ActionKind::Secondary,
                        expanded: open,
                        controls: "{anchor}-content",
                        busy: pending,
                        busy_label: if open { t.get(Msg::CloseMaterialAction).into_owned() } else { t.get(Msg::OpenMaterialAction).into_owned() },
                        onclick: move |_| {
                            if selected.peek().is_some() {
                                selected.set(None);
                            } else {
                                selected.set(Some(None));
                            }
                        },
                    }
                }
                div { id: "{anchor}-content", class: "source-record__group", hidden: !open,
                    "aria-busy": if content_busy { "true" } else { "false" },
                    if pending {
                        FeedbackMessage {
                            id: "{anchor}-loading",
                            tone: Tone::Info,
                            text: t.get(Msg::LoadingMaterial).into_owned(),
                        }
                    }
                    if failed {
                        FeedbackMessage {
                            id: "{anchor}-unavailable",
                            tone: Tone::Error,
                            text: t.get(Msg::MaterialUnavailable).into_owned(),
                        }
                    }
                    if let Some(value) = &shown {
                        if shown_version == latest_version {
                            p { class: "source-record__row", {t.get(Msg::ShowingVersionCurrent { version: shown_version }).into_owned()} }
                        } else {
                            p { class: "source-record__row",
                                {t.get(Msg::ShowingVersionOther { shown: shown_version, current: latest_version }).into_owned()}
                            }
                        }
                        // A Markdown body is the material itself; an original's
                        // extraction and an offline record's blocks show above.
                        if !has_original && material.offline.is_none() {
                            if material.online.is_some() && !value.body.is_empty() {
                                h4 { class: "type-label", "{t.get(Msg::StoredCopyHeading)}" }
                            }
                            if material.online.is_some() && value.body.is_empty() {
                                p { class: "source-record__row", "{ideapot_wire::connector::ONLINE_NO_STORED_COPY}" }
                            }
                            if material.online.is_none() || !value.body.is_empty() {
                                pre { class: "source-record__body", "{value.body}" }
                            }
                        }
                    }
                }
                DetailDisclosure {
                    id: format!("{anchor}-versions"),
                    summary: t.get(Msg::VersionHistoryHeading).into_owned(),
                    ol { class: "item-list",
                        for record in &material.versions {
                            li { key: "{record.version}", class: "source-record__group",
                                p { class: "source-record__row",
                                    {t.get(Msg::VersionLine { version: record.version, by: record.recorded_by.clone(), at: utc(record.recorded_at_micros, &t) }).into_owned()}
                                }
                                if let Some(issue) = &record.online_issue {
                                    p { class: "source-record__row", {t.get(Msg::OnlineUnconfirmedLine { issue: issue.clone() }).into_owned()} }
                                }
                                if let Some(reason) = &record.reason {
                                    p { class: "source-record__row", {t.get(Msg::VersionReasonLine { reason: reason.clone() }).into_owned()} }
                                }
                                if record.has_original {
                                    if let Some(extraction) = &record.extraction {
                                        p { class: "source-record__row",
                                            if let Some(reason) = &record.extraction_reason {
                                                {t.get(Msg::VersionExtractionReasonLine { extraction: extraction.clone(), reason: reason.clone() }).into_owned()}
                                            } else {
                                                {t.get(Msg::VersionExtractionLine { extraction: extraction.clone() }).into_owned()}
                                            }
                                        }
                                    }
                                    a {
                                        class: "link-control",
                                        href: original_href(topic_id, material_id, Some(record.version)),
                                        download: "",
                                        {t.get(Msg::OpenOriginalVersion { version: record.version }).into_owned()}
                                    }
                                }
                                div { class: "action-row",
                                    ActionControl {
                                        id: "{anchor}-version-{record.version}",
                                        stays_in_simple: true,
                                        label: t.get(Msg::OpenVersionAction { version: record.version }).into_owned(),
                                        kind: ActionKind::Secondary,
                                        onclick: {
                                            let version = record.version;
                                            move |_| selected.set(Some(Some(version)))
                                        },
                                    }
                                }
                            }
                        }
                    }
                }
                VersionForm { data: data.clone(), material: material.clone(), position, reload_generation: reload }
                WithdrawForm { data: data.clone(), material: material.clone(), position, reload_generation: reload }
                DeleteRequestForm { data: data.clone(), material: material.clone(), position, reload_generation: reload }
                ReportForm { data: data.clone(), material: material.clone(), reload_generation: reload }
            }
        }
    }
}

type MaterialSlotEntry = (Uuid, Option<MaterialWire>, Option<(usize, usize)>);

/// Every entry of the list in order: the materials whose text can be read,
/// then the progress rows of those whose deletion is unconfirmed. The row of
/// the second kind has an identifier and nothing else.
fn material_slots(data: &TopicWorkbenchWire, show_list: bool) -> Vec<MaterialSlotEntry> {
    if !show_list {
        return Vec::new();
    }
    data.materials
        .iter()
        .zip(duplicate_positions(&data.materials))
        .map(|(material, position)| (material.material_id, Some(material.clone()), position))
        .chain(
            data.pending_deletions
                .iter()
                .map(|row| (row.material_id, None, None)),
        )
        .collect()
}

/// One entry of the list, kept mounted through its states: a source-record
/// while the text can be read and a progress row once its deletion was
/// requested. The focus that follows a confirmed request waits here, above
/// both, so the change of state never ends the wait.
#[component]
fn MaterialSlot(
    data: Rc<TopicWorkbenchWire>,
    material_id: Uuid,
    material: Option<MaterialWire>,
    position: Option<(usize, usize)>,
    reload: u64,
    onshare: Callback<Uuid>,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let on_demand = frame.material_forms.delete.slot(material_id).on_demand;
    let deferred = use_landing(on_demand, data.clone());
    let focus_deferred = deferred().map(|landing| landing.element_id());
    // Once the body read said the text is awaiting deletion confirmation, the
    // slot stays a progress row whatever the list shows.
    let deletion_seen = use_signal(|| false);
    rsx! {
        SlotRecord {
            data,
            material_id,
            material,
            position,
            reload,
            onshare,
            focus_deferred,
            deletion_seen,
        }
    }
}

/// A body read answers for its opening: the answer settles the record's read
/// and, when it is the current one and says the original text's deletion is
/// unconfirmed, tells the slot, which draws the progress row from then on.
fn settle_body_read(
    mut body_read: Signal<BodyRead>,
    mut deletion_seen: Signal<bool>,
    generation: u64,
    result: Result<MaterialDetailWire, Unreadable>,
) {
    let unconfirmed = matches!(result, Err(Unreadable::DeletionPending));
    let current = body_read.write().answer(generation, result);
    if current && unconfirmed {
        deletion_seen.set(true);
    }
}

/// The record a slot draws: the progress row when the list or the body read
/// says the deletion is unconfirmed, a source-record otherwise. Both reasons
/// share one branch, so the row is the same component at the same place and
/// the list catching up with the body read never mounts it again.
#[component]
fn SlotRecord(
    data: Rc<TopicWorkbenchWire>,
    material_id: Uuid,
    material: Option<MaterialWire>,
    position: Option<(usize, usize)>,
    reload: u64,
    onshare: Callback<Uuid>,
    focus_deferred: Option<String>,
    deletion_seen: Signal<bool>,
) -> Element {
    match material {
        Some(material) if !deletion_seen() => rsx! {
            SourceRecord { data, material, position, reload, onshare, focus_deferred, deletion_seen }
        },
        _ => rsx! {
            PendingDeletionRecord { topic_id: data.topic_id, material_id, focus_deferred }
        },
    }
}

/// What a progress row has read of the server's judgment of its deletion.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ProgressRead {
    /// Not answered yet: the row says only that deletion is not confirmed.
    Loading,
    Shown(DeletionProgressWire),
    /// The status could not be read. Nothing of an earlier answer is kept.
    Unreadable,
}

/// The sentence of each closed reason.
fn reason_msg(reason: DeletionReasonWire) -> Msg {
    match reason {
        DeletionReasonWire::TextsNotRemoved => Msg::DeletionReasonTextsNotRemoved,
        DeletionReasonWire::BlobsNotRemoved => Msg::DeletionReasonBlobsNotRemoved,
        DeletionReasonWire::TraceIncomplete => Msg::DeletionReasonTraceIncomplete,
        DeletionReasonWire::RecordNotDurable => Msg::DeletionReasonRecordNotDurable,
        DeletionReasonWire::CopyRetained => Msg::DeletionReasonCopyRetained,
        DeletionReasonWire::InventoryUnattested => Msg::DeletionReasonInventoryUnattested,
    }
}

/// The state name of a stage; only `Confirmed` says the deletion is done.
fn stage_msg(stage: DeletionStageWire) -> Msg {
    match stage {
        DeletionStageWire::Removing => Msg::DeletionStageRemoving,
        DeletionStageWire::Remaining => Msg::DeletionStageRemaining,
        DeletionStageWire::Confirmed => Msg::DeletionStageConfirmed,
    }
}

/// What the stage means.
fn stage_note_msg(stage: DeletionStageWire) -> Msg {
    match stage {
        DeletionStageWire::Removing => Msg::DeletionNoteRemoving,
        DeletionStageWire::Remaining => Msg::DeletionNoteRemaining,
        DeletionStageWire::Confirmed => Msg::DeletionNoteConfirmed,
    }
}

/// The tone and sentence in which a check's answer is told.
fn notice_of(stage: DeletionStageWire) -> (Tone, Msg) {
    match stage {
        DeletionStageWire::Removing => (Tone::Warning, Msg::DeletionRetryStillRemoving),
        DeletionStageWire::Remaining => (Tone::Info, Msg::DeletionRetryNowRemaining),
        DeletionStageWire::Confirmed => (Tone::Success, Msg::DeletionRetryNowConfirmed),
    }
}

/// Whether `progress` names something the server is still finishing on its own
/// right after a request: the removal, or the recovery record, whose outcome
/// is written by a task after the commit. Every other reason waits for a person.
fn settles_by_itself(progress: &DeletionProgressWire) -> bool {
    progress.stage == DeletionStageWire::Removing
        || progress
            .reasons
            .contains(&DeletionReasonWire::RecordNotDurable)
}

/// The next generation of a progress row's requests; an answer of an earlier
/// one is dropped.
fn next_generation(mut generation: Signal<u64>) -> u64 {
    let mut current = generation.write();
    *current += 1;
    *current
}

/// A material whose original text is being confirmed for deletion, as drawn:
/// the same `material-{id}` article, with no title, text, version or request
/// action, because none of them is read any more. It says in a sentence which
/// stage the deletion is at and lists the closed reasons it is not confirmed;
/// "Check again" is the one action. `notice` is what the last check found,
/// told as a status or an alert.
#[component]
pub(crate) fn DeletionProgressView(
    material_id: Uuid,
    read: ProgressRead,
    busy: bool,
    notice: Option<DeletionStageWire>,
    #[props(default)] focus_deferred: Option<String>,
    #[props(default)] recorded: bool,
    #[props(default)] onretry: EventHandler<()>,
) -> Element {
    let t = use_text();
    let anchor = record_anchor("material", &material_id);
    let base = record_anchor("delete-progress", &material_id);
    let shown = match &read {
        ProgressRead::Shown(progress) => Some(progress),
        _ => None,
    };
    let confirmed = shown.is_some_and(|progress| progress.stage == DeletionStageWire::Confirmed);
    let heading = if confirmed {
        Msg::DeletionConfirmedHeading
    } else {
        Msg::PendingDeletionHeading
    };
    let heading_text = t.get(heading);
    let state_name = t.get(shown.map_or(Msg::PendingDeletionState, |progress| {
        stage_msg(progress.stage)
    }));
    let retry_shown = !confirmed && !matches!(read, ProgressRead::Loading);
    let unreadable = matches!(read, ProgressRead::Unreadable);
    let notice = shown.and(notice).map(notice_of);
    rsx! {
        article {
            id: "{anchor}",
            class: "source-record",
            tabindex: "-1",
            "data-component": "source-record",
            "data-focus-deferred": focus_deferred,
            "aria-labelledby": "{anchor}-title",
            h3 { id: "{anchor}-title", class: "type-heading", "{heading_text}" }
            p { class: "source-record__state",
                span { "{t.get(Msg::StateLabel)}" }
                if confirmed {
                    span { class: "source-record__state-name source-record__state--available",
                        "{state_name}"
                    }
                } else {
                    span { class: "source-record__state-name source-record__state--unconfirmed",
                        "{state_name}"
                    }
                }
            }
            if !confirmed {
                p { class: "source-record__row", "{t.get(Msg::PendingDeletionNote)}" }
            }
            if let Some(progress) = shown {
                p { class: "source-record__row", "{t.get(stage_note_msg(progress.stage))}" }
                if !progress.reasons.is_empty() {
                    p { id: "{base}-reasons-heading", class: "source-record__row",
                        "{t.get(Msg::DeletionReasonsHeading)}"
                    }
                    ul {
                        class: "item-list",
                        "aria-labelledby": "{base}-reasons-heading",
                        for reason in progress.reasons.iter().copied() {
                            li { key: "{reason:?}", "{t.get(reason_msg(reason))}" }
                        }
                    }
                }
                if progress.outside_copy {
                    p { class: "source-record__row", "{t.get(Msg::DeletionOutsideCopy)}" }
                }
                if progress.remote_original {
                    p { class: "source-record__row", "{t.get(Msg::DeletionRemoteOriginal)}" }
                }
            }
            if unreadable {
                FeedbackMessage {
                    id: format!("{base}-unreadable"),
                    tone: Tone::Error,
                    text: t.get(Msg::DeletionProgressUnreadable).into_owned(),
                }
            }
            if let Some((tone, msg)) = notice {
                FeedbackMessage {
                    id: format!("{base}-notice"),
                    tone,
                    text: t.get(msg).into_owned(),
                    focusable: true,
                }
            }
            if retry_shown {
                div { class: "action-row",
                    ActionControl {
                        id: format!("{base}-retry"),
                        label: t.get(Msg::DeletionRetryAction).into_owned(),
                        busy_label: Some(t.get(Msg::DeletionRetryBusy).into_owned()),
                        kind: ActionKind::Secondary,
                        busy,
                        stays_in_simple: true,
                        onclick: move |_| onretry.call(()),
                    }
                }
            }
            if recorded && !confirmed {
                FormOutcome {
                    base: record_anchor("delete-material", &material_id),
                    text: Msg::OutcomeMaterialDeletionRequested,
                }
            }
        }
    }
}

/// The waits before each automatic re-read of a row that still shows the
/// removing stage; after the last one the row is read only on a check.
const REMOVING_REREAD_MS: [u32; 5] = [500, 1000, 2000, 4000, 8000];

async fn wait_before_reread(_ms: u32) {
    #[cfg(feature = "web")]
    gloo_timers::future::TimeoutFuture::new(_ms).await;
    // Server rendering never reads again: the future never resolves and the
    // render drops it.
    #[cfg(not(feature = "web"))]
    std::future::pending::<()>().await;
}

/// Whether the keyboard focus is on the element `id` right now. On the server
/// build nothing has the focus.
#[cfg(feature = "web")]
fn has_focus(id: &str) -> bool {
    web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.active_element())
        .is_some_and(|active| active.id() == id)
}

#[cfg(not(feature = "web"))]
fn has_focus(_id: &str) -> bool {
    false
}

/// Tells the answer of a check: the stage is read and its notice shown. The
/// check button goes away with a confirmed deletion, so the focus follows to
/// the message that says so; it returns the element that takes the focus.
fn tell_check(
    progress: DeletionProgressWire,
    mut read: Signal<ProgressRead>,
    mut notice: Signal<Option<DeletionStageWire>>,
    base: &str,
) -> String {
    let confirmed = progress.stage == DeletionStageWire::Confirmed;
    notice.set(Some(progress.stage));
    read.set(ProgressRead::Shown(progress));
    if confirmed {
        format!("{base}-notice")
    } else {
        format!("{base}-retry")
    }
}

/// Shows what an automatic read found. It changes the focus only when the
/// deletion is confirmed while the focus is on the check button, which this
/// draw removes: then it tells the answer as a check does and moves the focus
/// to its notice. The focus is asked before the new state is drawn.
fn show_automatic(
    progress: DeletionProgressWire,
    mut read: Signal<ProgressRead>,
    notice: Signal<Option<DeletionStageWire>>,
    material_id: &Uuid,
) {
    let base = record_anchor("delete-progress", material_id);
    if progress.stage == DeletionStageWire::Confirmed && has_focus(&format!("{base}-retry")) {
        let focus = tell_check(progress, read, notice, &base);
        crate::section_scroll::focus_element_when_settled(&focus);
    } else {
        read.set(ProgressRead::Shown(progress));
    }
}

/// A material whose original text is being confirmed for deletion: the same
/// `material-{id}` article, with no title, text, version or action, because
/// none of them is read any more.
#[component]
fn PendingDeletionRecord(
    topic_id: Uuid,
    material_id: Uuid,
    focus_deferred: Option<String>,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let slot = frame.material_forms.delete.slot(material_id);
    let on_demand = slot.on_demand;
    // The row is the server's word that the request was recorded: a retained
    // request whose answer was lost has nothing left to confirm, and the
    // focus lands here as it would have on the receipt.
    let unknown = slot.model.read().retry.unknown;
    use_effect(use_reactive!(|unknown| {
        if unknown {
            let (mut model, mut on_demand) = (slot.model, slot.on_demand);
            if model.write().confirmed_by_read() {
                on_demand
                    .write()
                    .committed(Landing::MaterialDeletionRequested { id: material_id });
            }
        }
    }));
    let recorded = use_outcome_shown(on_demand);
    // The server's judgment, read when the row appears and again after each
    // check. An answer that comes after a newer request is dropped.
    let mut read = use_signal(|| ProgressRead::Loading);
    let mut busy = use_signal(|| false);
    let mut notice = use_signal(|| None::<DeletionStageWire>);
    let generation = use_signal(|| 0u64);
    use_effect(use_reactive!(|topic_id, material_id| {
        let mine = next_generation(generation);
        spawn(async move {
            let answer =
                read_workbench_deletion_progress(topic_id.to_string(), material_id.to_string())
                    .await;
            if generation() != mine {
                return;
            }
            let mut settling = matches!(&answer, Ok(progress) if settles_by_itself(progress));
            match answer {
                Ok(progress) => show_automatic(progress, read, notice, &material_id),
                Err(_) => read.set(ProgressRead::Unreadable),
            }
            // The live update can draw the row before the removal has ended or
            // the recovery record holds its outcome: while the answer still
            // names one of them, read again a bounded number of times. An
            // automatic read changes only what is shown; a failed one keeps the
            // last state and still counts.
            for wait in REMOVING_REREAD_MS {
                if !settling {
                    return;
                }
                wait_before_reread(wait).await;
                if generation() != mine {
                    return;
                }
                let answer =
                    read_workbench_deletion_progress(topic_id.to_string(), material_id.to_string())
                        .await;
                if generation() != mine {
                    return;
                }
                if let Ok(progress) = answer {
                    settling = settles_by_itself(&progress);
                    show_automatic(progress, read, notice, &material_id);
                }
            }
        });
    }));
    let onretry = EventHandler::new(move |()| {
        if busy() {
            return;
        }
        busy.set(true);
        notice.set(None);
        let mine = next_generation(generation);
        spawn(async move {
            let answer =
                retry_workbench_deletion(topic_id.to_string(), material_id.to_string()).await;
            busy.set(false);
            if generation() != mine {
                return;
            }
            let base = record_anchor("delete-progress", &material_id);
            // The check button goes away with a confirmed deletion: the focus
            // follows to the message that says so.
            let focus = match answer {
                Ok(progress) => tell_check(progress, read, notice, &base),
                Err(_) => {
                    read.set(ProgressRead::Unreadable);
                    format!("{base}-retry")
                }
            };
            crate::section_scroll::focus_element_when_settled(&focus);
        });
    });
    rsx! {
        DeletionProgressView {
            material_id,
            read: read(),
            busy: busy(),
            notice: notice(),
            focus_deferred,
            recorded,
            onretry,
        }
    }
}

#[cfg(all(test, feature = "server"))]
pub(crate) mod tests {
    use super::*;
    use crate::form::tests::fixtures;
    use ideapot_wire::connector::OnlineMaterialWire;
    use ideapot_wire::workbench::{MaterialVersionWire, OfflineMaterialWire};
    use ideapot_wire::UiLocale;

    #[test]
    fn only_what_the_server_finishes_by_itself_is_read_again() {
        use DeletionReasonWire::*;
        let progress = |stage, reasons| DeletionProgressWire {
            material_id: Uuid::from_u128(1),
            stage,
            reasons,
            outside_copy: false,
            remote_original: false,
        };
        for (stage, reasons, again) in [
            (DeletionStageWire::Removing, vec![TextsNotRemoved], true),
            (
                DeletionStageWire::Remaining,
                vec![RecordNotDurable, InventoryUnattested],
                true,
            ),
            (
                DeletionStageWire::Remaining,
                vec![InventoryUnattested],
                false,
            ),
            (DeletionStageWire::Remaining, vec![CopyRetained], false),
            (DeletionStageWire::Confirmed, vec![], false),
        ] {
            let shown = progress(stage, reasons);
            assert_eq!(settles_by_itself(&shown), again, "{shown:?}");
        }
    }

    #[test]
    fn a_check_is_told_in_the_tone_and_sentence_of_the_stage_it_found() {
        assert_eq!(
            notice_of(DeletionStageWire::Removing),
            (Tone::Warning, Msg::DeletionRetryStillRemoving)
        );
        assert_eq!(
            notice_of(DeletionStageWire::Remaining),
            (Tone::Info, Msg::DeletionRetryNowRemaining)
        );
        assert_eq!(
            notice_of(DeletionStageWire::Confirmed),
            (Tone::Success, Msg::DeletionRetryNowConfirmed)
        );
    }

    #[derive(Clone, PartialEq)]
    struct Shown {
        data: TopicWorkbenchWire,
        locale: UiLocale,
        page_state: bool,
    }

    #[component]
    fn Harness(shown: Shown) -> Element {
        use_context_provider(|| shown.locale);
        use_context_provider(|| crate::live_updates::LiveState {
            notification: Signal::new(None),
            epoch: Signal::new(0),
            applied: Signal::new(None),
        });
        let frame = crate::test_support::provide_frame(&shown.data);
        if shown.page_state {
            crate::online_material::use_online_material(
                shown.data.topic_id,
                0,
                frame.workbench_revision,
            );
        }
        rsx! {
            MaterialsSection {
                data: Rc::new(shown.data.clone()),
                reload: 0,
                onshare: |_| {},
                show_list: true,
            }
        }
    }

    pub(crate) fn render_in(
        data: TopicWorkbenchWire,
        locale: UiLocale,
        page_state: bool,
    ) -> String {
        let mut vdom = VirtualDom::new_with_props(
            Harness,
            HarnessProps {
                shown: Shown {
                    data,
                    locale,
                    page_state,
                },
            },
        );
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn render(materials: Vec<MaterialWire>) -> String {
        let mut data = fixtures::topic_data(vec![]);
        data.materials = materials;
        render_in(data, UiLocale::En, true)
    }

    /// The article of material `n`, up to the start of the next one.
    fn record(html: &str, n: u128) -> String {
        let start = html
            .find(&format!(
                "<article id=\"{}\"",
                record_anchor("material", &Uuid::from_u128(n))
            ))
            .unwrap_or_else(|| panic!("no record {n}: {html}"));
        let rest = &html[start + 1..];
        let end = rest.find("<article ").unwrap_or(rest.len());
        html[start..start + 1 + end].to_owned()
    }

    fn state_line(record: &str) -> String {
        let start = record
            .find("class=\"source-record__state\"")
            .expect("a state line");
        let rest = &record[start..];
        rest[..rest.find("</p>").expect("end")].to_owned()
    }

    fn change(who: &str, reason: &str) -> ChangeReasonWire {
        ChangeReasonWire {
            reason: reason.into(),
            changed_by: who.into(),
            changed_at_micros: 0,
        }
    }

    fn assert_in_order(html: &str, texts: &[&str]) {
        let mut from = 0;
        for text in texts {
            let at = html[from..]
                .find(text)
                .unwrap_or_else(|| panic!("{text} missing after {from}: {html}"));
            from += at + text.len();
        }
    }

    #[test]
    fn only_the_reader_the_server_names_gets_the_deletion_request_control() {
        let mut asked = fixtures::material(1, "Spec", 1);
        asked.can_request_deletion = true;
        let html = render(vec![asked, fixtures::material(2, "Memo", 1)]);
        let first = record(&html, 1);
        let base = record_anchor("delete-material", &Uuid::from_u128(1));
        assert!(first.contains("Request deletion of the original text: Spec"));
        let note = format!("id=\"{base}-note\"");
        let at = first.find(&note).expect("the impact note is drawn");
        assert!(first[at..].contains("nobody can open, share, cite or reuse this text again"));
        let submit = first
            .find(&format!("id=\"{base}-submit\""))
            .expect("the confirm button is drawn");
        let button = &first[first[..submit].rfind('<').unwrap()..];
        let button = &button[..button.find('>').unwrap()];
        assert!(
            button.contains(&format!("aria-describedby=\"{base}-note\"")),
            "{button}"
        );
        assert!(first.contains("Confirm deletion request"));
        let second = record(&html, 2);
        assert!(!second.contains("Request deletion of the original text"));
        assert!(!second.contains("delete-material"));
    }

    #[test]
    fn a_material_whose_deletion_is_unconfirmed_is_a_row_with_nothing_to_open_or_do() {
        use ideapot_wire::workbench::PendingDeletionWire;
        let mut data = fixtures::topic_data(vec![]);
        data.materials = vec![fixtures::material(1, "Kept", 1)];
        data.pending_deletions = vec![PendingDeletionWire {
            material_id: Uuid::from_u128(7),
        }];
        for (locale, heading, state) in [
            (
                UiLocale::En,
                "Material awaiting deletion confirmation",
                "Deletion not confirmed yet",
            ),
            (UiLocale::Ko, "삭제 확인 중인 자료", "삭제 확인 중"),
        ] {
            let html = render_in(data.clone(), locale, true);
            let row = record(&html, 7);
            assert!(row.contains(heading) && row.contains(state), "{row}");
            assert!(!row.contains("<button") && !row.contains("<a "), "{row}");
            assert!(!row.contains("<pre"), "{row}");
            // The other material is as it was.
            assert!(record(&html, 1).contains("Kept"));
        }
    }

    /// What a slot's harness is told by the test: whether the list still shows
    /// the material, and whether its body read said the deletion is unconfirmed.
    #[derive(Clone, Copy)]
    struct SlotProbe {
        listed: Signal<bool>,
        seen: Signal<bool>,
    }

    #[derive(Clone, PartialEq)]
    struct SlotShown {
        data: TopicWorkbenchWire,
    }

    #[component]
    fn SlotHarness(shown: SlotShown) -> Element {
        use_context_provider(|| UiLocale::En);
        use_context_provider(|| crate::live_updates::LiveState {
            notification: Signal::new(None),
            epoch: Signal::new(0),
            applied: Signal::new(None),
        });
        crate::test_support::provide_frame(&shown.data);
        let probe = use_context::<SlotProbe>();
        let still_listed = *probe.listed.read();
        let listed = still_listed.then(|| fixtures::material(7, "Kept", 1));
        rsx! {
            SlotRecord {
                data: Rc::new(shown.data.clone()),
                material_id: Uuid::from_u128(7),
                material: listed,
                position: None,
                reload: 0,
                onshare: Callback::new(|_: Uuid| {}),
                focus_deferred: None,
                deletion_seen: probe.seen,
            }
        }
    }

    #[test]
    fn a_progress_row_the_body_read_started_stays_mounted_when_the_list_catches_up() {
        let data = fixtures::topic_data(vec![]);
        let mut dom = VirtualDom::new_with_props(
            SlotHarness,
            SlotHarnessProps {
                shown: SlotShown { data },
            },
        );
        let probe = dom.in_scope(ScopeId::ROOT, || SlotProbe {
            listed: Signal::new(true),
            seen: Signal::new(false),
        });
        dom.provide_root_context(probe);
        dom.rebuild_in_place();
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains("Kept"), "{html}");
        assert!(!html.contains("awaiting deletion confirmation"), "{html}");

        // The body read says the text is awaiting deletion confirmation while
        // the list still shows the material: the slot draws the progress row.
        dom.in_runtime(|| {
            let mut seen = probe.seen;
            seen.set(true);
        });
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        let html = dioxus_ssr::render(&dom);
        assert!(
            html.contains("Material awaiting deletion confirmation"),
            "{html}"
        );
        assert!(!html.contains("Kept"), "{html}");

        // The list catches up: the same row goes on, nothing is drawn again.
        dom.in_runtime(|| {
            let mut listed = probe.listed;
            listed.set(false);
        });
        let mutations = dom.render_immediate_to_vec();
        assert!(
            mutations.edits.is_empty(),
            "the progress row was drawn again: {:?}",
            mutations.edits
        );
        let html = dioxus_ssr::render(&dom);
        assert!(
            html.contains("Material awaiting deletion confirmation"),
            "{html}"
        );
    }

    #[test]
    fn only_the_current_body_read_that_says_deletion_is_unconfirmed_tells_the_slot() {
        let mut dom = VirtualDom::new(|| rsx! {});
        dom.rebuild_in_place();
        dom.in_scope(ScopeId::ROOT, || {
            let mut body_read = Signal::new(BodyRead::default());
            let seen = Signal::new(false);
            let generation = body_read.write().begin(true);
            // An answer of an opening that is no longer the current one.
            settle_body_read(
                body_read,
                seen,
                generation + 1,
                Err(Unreadable::DeletionPending),
            );
            assert!(!*seen.peek() && !body_read.peek().deletion_pending);
            // A refused read says nothing about the deletion.
            settle_body_read(body_read, seen, generation, Err(Unreadable::Refused));
            assert!(!*seen.peek() && body_read.peek().failed);
            let generation = body_read.write().begin(true);
            settle_body_read(
                body_read,
                seen,
                generation,
                Err(Unreadable::DeletionPending),
            );
            assert!(*seen.peek() && body_read.peek().deletion_pending);
        });
    }

    #[derive(Clone, PartialEq)]
    struct ProgressShown {
        read: ProgressRead,
        busy: bool,
        notice: Option<DeletionStageWire>,
        locale: UiLocale,
    }

    #[component]
    fn ProgressHarness(shown: ProgressShown) -> Element {
        use_context_provider(|| shown.locale);
        rsx! {
            DeletionProgressView {
                material_id: Uuid::from_u128(7),
                read: shown.read.clone(),
                busy: shown.busy,
                notice: shown.notice,
            }
        }
    }

    fn render_progress(
        read: ProgressRead,
        busy: bool,
        notice: Option<DeletionStageWire>,
        locale: UiLocale,
    ) -> String {
        let mut vdom = VirtualDom::new_with_props(
            ProgressHarness,
            ProgressHarnessProps {
                shown: ProgressShown {
                    read,
                    busy,
                    notice,
                    locale,
                },
            },
        );
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn progress(
        stage: DeletionStageWire,
        reasons: &[DeletionReasonWire],
        outside_copy: bool,
        remote_original: bool,
    ) -> ProgressRead {
        ProgressRead::Shown(DeletionProgressWire {
            material_id: Uuid::from_u128(7),
            stage,
            reasons: reasons.to_vec(),
            outside_copy,
            remote_original,
        })
    }

    #[test]
    fn each_stage_is_told_by_a_sentence_and_only_the_confirmed_one_says_deleted() {
        use DeletionReasonWire::*;
        for (locale, confirmed, removing, remaining, note, retry) in [
            (
                UiLocale::En,
                "Deletion confirmed",
                "Removing, not confirmed yet",
                "Removal confirmed, steps remain",
                "This does not mean the text has been deleted",
                "Check again",
            ),
            (
                UiLocale::Ko,
                "삭제 확인됨",
                "제거 중, 아직 확인되지 않음",
                "제거 확인됨, 남은 항목 있음",
                "원문이 삭제되었다는 뜻은 아닙니다",
                "다시 확인",
            ),
        ] {
            let stage_removing = render_progress(
                progress(
                    DeletionStageWire::Removing,
                    &[TextsNotRemoved],
                    false,
                    false,
                ),
                false,
                None,
                locale,
            );
            assert!(stage_removing.contains(removing), "{stage_removing}");
            assert!(!stage_removing.contains(confirmed), "{stage_removing}");
            assert!(stage_removing.contains(note), "{stage_removing}");
            assert!(stage_removing.contains(retry), "{stage_removing}");
            assert!(stage_removing.contains("source-record__state--unconfirmed"));

            let stage_remaining = render_progress(
                progress(
                    DeletionStageWire::Remaining,
                    &[TraceIncomplete, InventoryUnattested],
                    false,
                    false,
                ),
                false,
                None,
                locale,
            );
            assert!(stage_remaining.contains(remaining), "{stage_remaining}");
            assert!(!stage_remaining.contains(confirmed), "{stage_remaining}");
            assert!(stage_remaining.contains(note), "{stage_remaining}");

            let done = render_progress(
                progress(DeletionStageWire::Confirmed, &[], false, false),
                false,
                None,
                locale,
            );
            assert!(done.contains(confirmed), "{done}");
            assert!(done.contains("source-record__state--available"), "{done}");
            assert!(!done.contains(note), "{done}");
            assert!(!done.contains("<button"), "{done}");
            assert!(!done.contains("<ul"), "{done}");
        }
    }

    #[test]
    fn the_closed_reasons_are_listed_in_the_server_order_with_no_label_or_count() {
        use DeletionReasonWire::*;
        let html = render_progress(
            progress(
                DeletionStageWire::Remaining,
                &[
                    TraceIncomplete,
                    RecordNotDurable,
                    CopyRetained,
                    InventoryUnattested,
                ],
                false,
                false,
            ),
            false,
            None,
            UiLocale::En,
        );
        assert_in_order(
            &html,
            &[
                "Still open",
                "Some AI outputs have no recorded source",
                "The recovery record does not yet durably hold this deletion.",
                "A backup or provider copy is not yet confirmed gone.",
                "The operator has not yet stated that every backup and provider copy is listed.",
            ],
        );
        assert_eq!(html.matches("<li").count(), 4, "{html}");
        let removing = render_progress(
            progress(
                DeletionStageWire::Removing,
                &[TextsNotRemoved, BlobsNotRemoved],
                false,
                false,
            ),
            false,
            None,
            UiLocale::Ko,
        );
        assert_in_order(
            &removing,
            &[
                "저장된 원문의 제거를 확인하지 못했습니다.",
                "저장된 파일의 제거를 확인하지 못했습니다.",
            ],
        );
    }

    #[test]
    fn an_exported_file_and_a_remote_original_get_their_own_sentence_only_when_true() {
        let plain = render_progress(
            progress(
                DeletionStageWire::Remaining,
                &[DeletionReasonWire::CopyRetained],
                false,
                false,
            ),
            false,
            None,
            UiLocale::En,
        );
        assert!(!plain.contains("already exported"), "{plain}");
        assert!(!plain.contains("remote original"), "{plain}");
        let both = render_progress(
            progress(
                DeletionStageWire::Remaining,
                &[DeletionReasonWire::CopyRetained],
                true,
                true,
            ),
            false,
            None,
            UiLocale::En,
        );
        assert!(
            both.contains("IdeaPot cannot take back a file that has left it"),
            "{both}"
        );
        assert!(
            both.contains(
                "The remote original stays as it is. Only IdeaPot&#39;s copy is deleted."
            ) || both
                .contains("The remote original stays as it is. Only IdeaPot's copy is deleted."),
            "{both}"
        );
        let korean = render_progress(
            progress(
                DeletionStageWire::Remaining,
                &[DeletionReasonWire::CopyRetained],
                true,
                true,
            ),
            false,
            None,
            UiLocale::Ko,
        );
        assert!(
            korean.contains("원격 원본은 그대로 남아 있으며"),
            "{korean}"
        );
    }

    #[test]
    fn a_check_is_told_by_a_status_or_an_alert_and_a_busy_button_cannot_run_twice() {
        use DeletionReasonWire::TextsNotRemoved;
        let warned = render_progress(
            progress(
                DeletionStageWire::Removing,
                &[TextsNotRemoved],
                false,
                false,
            ),
            false,
            Some(DeletionStageWire::Removing),
            UiLocale::En,
        );
        let at = warned
            .find("Checked again, but the removal is not confirmed yet.")
            .expect("the result of the check is told");
        let message = &warned[warned[..at].rfind("<p").unwrap()..at];
        assert!(message.contains("role=\"alert\""), "{message}");
        assert!(message.contains("feedback-message--warning"), "{message}");
        let remaining = render_progress(
            progress(
                DeletionStageWire::Remaining,
                &[DeletionReasonWire::InventoryUnattested],
                false,
                false,
            ),
            false,
            Some(DeletionStageWire::Remaining),
            UiLocale::En,
        );
        let at = remaining
            .find("Checked again. The removal is confirmed; the steps below remain.")
            .expect("told");
        assert!(remaining[remaining[..at].rfind("<p").unwrap()..at].contains("role=\"status\""));
        let done = render_progress(
            progress(DeletionStageWire::Confirmed, &[], false, false),
            false,
            Some(DeletionStageWire::Confirmed),
            UiLocale::En,
        );
        assert!(
            done.contains("Checked again. Deletion is confirmed."),
            "{done}"
        );
        assert!(done.contains("tabindex=\"-1\""), "{done}");

        let busy = render_progress(
            progress(
                DeletionStageWire::Removing,
                &[TextsNotRemoved],
                false,
                false,
            ),
            true,
            None,
            UiLocale::En,
        );
        let button = &busy[busy.find("<button").expect("the button stays drawn")..];
        let button = &button[..button.find('>').unwrap()];
        assert!(button.contains("disabled"), "{button}");
        assert!(button.contains("aria-busy=\"true\""), "{button}");
        assert!(busy.contains("Checking…"), "{busy}");
    }

    #[test]
    fn an_unreadable_status_is_an_alert_with_the_same_button_and_no_stage() {
        let html = render_progress(ProgressRead::Unreadable, false, None, UiLocale::En);
        let at = html
            .find("The deletion status could not be checked. Try again.")
            .expect("told");
        assert!(html[html[..at].rfind("<p").unwrap()..at].contains("role=\"alert\""));
        assert!(html.contains("Check again"), "{html}");
        assert!(html.contains("Deletion not confirmed yet"), "{html}");
        assert!(!html.contains("Deletion confirmed"), "{html}");
        // Never a completion before the server answers.
        let loading = render_progress(ProgressRead::Loading, false, None, UiLocale::En);
        assert!(!loading.contains("<button"), "{loading}");
        assert!(!loading.contains("Deletion confirmed"), "{loading}");
    }

    #[test]
    fn withdrawal_and_original_location_loss_are_distinct_named_states() {
        let mut withdrawn = fixtures::material(1, "Withdrawn one", 2);
        withdrawn.withdrawal = Some(change("owner", "Superseded"));
        withdrawn.excluded = true;
        let mut lost = fixtures::material(2, "Lost one", 1);
        lost.access_losses = vec![change("member", "The file server is gone")];
        lost.excluded = true;
        let mut both = fixtures::material(3, "Both", 1);
        both.withdrawal = Some(change("owner", "Wrong file"));
        both.access_losses = vec![change("member", "Moved")];
        both.excluded = true;
        let fine = fixtures::material(4, "Fine", 1);
        let html = render(vec![withdrawn, lost, both, fine]);

        let a = record(&html, 1);
        assert!(state_line(&a).contains("Withdrawn"), "{a}");
        assert!(
            !state_line(&a).contains("Original location unavailable"),
            "{a}"
        );
        assert!(a.contains("Withdrawn by owner on 1970-01-01"), "{a}");
        assert!(a.contains(": Superseded"), "{a}");
        assert!(a.contains("Review the impact"), "{a}");
        assert!(
            !a.contains("Original location unavailable (reported by"),
            "{a}"
        );

        let b = record(&html, 2);
        assert!(
            state_line(&b).contains("Original location unavailable"),
            "{b}"
        );
        assert!(!state_line(&b).contains("Withdrawn"), "{b}");
        assert!(
            b.contains("Original location unavailable (reported by member on 1970-01-01"),
            "{b}"
        );
        assert!(!b.contains("Withdrawn by"), "{b}");

        // Both hold: both are named, each with its own line.
        let c = record(&html, 3);
        let line = state_line(&c);
        assert!(
            line.contains("Withdrawn") && line.contains("Original location unavailable"),
            "{c}"
        );
        assert!(c.contains("Withdrawn by owner"), "{c}");
        assert!(c.contains("reported by member"), "{c}");
        // Neither is told as a rebuttal.
        for text in [&a, &b, &c] {
            assert!(!text.to_lowercase().contains("rebut"), "{text}");
            assert!(
                text.contains("Not offered as evidence or AI context."),
                "{text}"
            );
        }

        // The state is a name with its own marker, so colour is never the only signal.
        assert!(a.contains("source-record__state--withdrawn"), "{a}");
        assert!(b.contains("source-record__state--lost"), "{b}");
        assert!(!a.contains("source-record__state--lost"), "{a}");

        // Positive control: a material that is none of these is available.
        let d = record(&html, 4);
        assert!(state_line(&d).contains("State:"), "{d}");
        assert!(state_line(&d).contains("Available"), "{d}");
        assert!(d.contains("source-record__state--available"), "{d}");
        assert!(!d.contains("Review the impact"), "{d}");
        assert!(
            d.contains("Can be cited as evidence and selected as input when you generate a private AI summary."),
            "{d}"
        );
    }

    #[test]
    fn unconfirmed_material_is_named_and_excluded() {
        // An image's extraction is always unconfirmed.
        let mut image = fixtures::material(1, "Scan", 1);
        image.channel = crate::machine_text::CHANNEL_IMAGE.into();
        image.has_original = true;
        image.unconfirmed = true;
        image.excluded = true;
        image.extraction = Some(crate::machine_text::UNCONFIRMED_EXTRACTION.into());
        image.extraction_reason =
            Some("Interpretation entered by a contributor; not verified".into());
        // An unclear PDF extraction.
        let mut pdf = fixtures::material(2, "Brief", 1);
        pdf.channel = crate::machine_text::CHANNEL_PDF.into();
        pdf.has_original = true;
        pdf.excluded = true;
        pdf.extraction = Some(crate::machine_text::UNCONFIRMED_EXTRACTION.into());
        // A recorder explanation.
        let mut offline = fixtures::material(3, "Minutes", 1);
        offline.channel = crate::machine_text::CHANNEL_OFFLINE.into();
        offline.unconfirmed = true;
        offline.excluded = true;
        offline.offline = Some(OfflineMaterialWire {
            kind: "Recorder explanation".into(),
            participation_context: "Mina (chair)".into(),
            status: Some("Recorder explanation — not verified".into()),
        });
        // A failed online import.
        let mut online = fixtures::material(4, "Doc", 1);
        online.channel = crate::machine_text::CHANNEL_ONLINE.into();
        online.excluded = true;
        online.online = Some(OnlineMaterialWire {
            source: "Team docs".into(),
            boundary: "Connection-internal document".into(),
            collected_at_micros: 0,
            version_kind: None,
            sha256: None,
            issue: Some("The source denied access".into()),
            can_import_again: false,
            scope_revoked: false,
            can_refresh: false,
            newer: None,
            access_restored: Vec::new(),
            git: None,
            conversation: None,
        });
        let html = render(vec![image, pdf, offline, online]);
        for n in 1..=4 {
            let record = record(&html, n);
            assert!(state_line(&record).contains("Unconfirmed"), "{n}: {record}");
            assert!(
                record.contains("source-record__state--unconfirmed"),
                "{n}: {record}"
            );
            assert!(
                record.contains("Not offered as evidence or AI context."),
                "{n}: {record}"
            );
            assert!(!state_line(&record).contains("Available"), "{n}: {record}");
        }
        assert!(
            record(&html, 4).contains("Unconfirmed: The source denied access"),
            "{html}"
        );
        // An unconfirmed online material says the same in the panel: not offered.
        assert!(!record(&html, 4).contains("never sent to the AI"), "{html}");

        // Positive control: a clean online material can be cited but never goes to the AI.
        let mut clean = fixtures::material(5, "Clean", 1);
        clean.channel = crate::machine_text::CHANNEL_ONLINE.into();
        clean.online = Some(OnlineMaterialWire {
            source: "Team docs".into(),
            boundary: "Connection-internal document".into(),
            collected_at_micros: 0,
            version_kind: Some("ETag".into()),
            sha256: Some("ab".repeat(32)),
            issue: None,
            can_import_again: false,
            scope_revoked: false,
            can_refresh: false,
            newer: None,
            access_restored: Vec::new(),
            git: None,
            conversation: None,
        });
        let html = render(vec![clean]);
        let record = record(&html, 5);
        assert!(state_line(&record).contains("Available"), "{record}");
        assert!(
            record.contains("Can be cited as evidence; never sent to the AI."),
            "{record}"
        );
        assert!(
            record.contains(
                "Only you can open it, and anyone you explicitly share its stored copy with."
            ),
            "{record}"
        );
    }

    #[test]
    fn the_original_and_its_extraction_are_separate_groups_in_reading_order() {
        let mut pdf = fixtures::material(1, "Brief", 1);
        pdf.channel = crate::machine_text::CHANNEL_PDF.into();
        pdf.has_original = true;
        pdf.extraction = Some(crate::machine_text::EXTRACTED.into());
        let mut image = fixtures::material(2, "Scan", 1);
        image.channel = crate::machine_text::CHANNEL_IMAGE.into();
        image.has_original = true;
        image.unconfirmed = true;
        image.excluded = true;
        image.extraction = Some(crate::machine_text::UNCONFIRMED_EXTRACTION.into());
        let markdown = fixtures::material(3, "Notes", 1);
        let html = render(vec![pdf, image, markdown]);

        let pdf = record(&html, 1);
        assert!(
            pdf.contains("aria-label=\"Original and extraction\""),
            "{pdf}"
        );
        assert_in_order(
            &pdf,
            &[
                "class=\"source-record__parts\"",
                "class=\"source-record__original\"",
                "<h4 class=\"type-label\">Original</h4>",
                "Open original",
                "class=\"source-record__derived\"",
                "<h4 class=\"type-label\">Extraction</h4>",
                "Open material to read the extracted text.",
            ],
        );
        // An image has an interpretation, never an extraction.
        let image = record(&html, 2);
        assert!(
            image.contains("aria-label=\"Original and interpretation\""),
            "{image}"
        );
        assert!(
            image.contains("<h4 class=\"type-label\">Interpretation</h4>"),
            "{image}"
        );
        assert!(
            !image.contains("<h4 class=\"type-label\">Extraction</h4>"),
            "{image}"
        );
        assert!(
            image.contains("Open material to read the interpretation and its position."),
            "{image}"
        );
        // Markdown is the material itself: no original, no derived part.
        let markdown = record(&html, 3);
        assert!(!markdown.contains("source-record__parts"), "{markdown}");
        assert!(!markdown.contains("Open original"), "{markdown}");
    }

    #[test]
    fn a_source_record_lists_the_claims_citing_it_as_claim_records() {
        let (cited, other) = (
            fixtures::material(1, "Cited", 2),
            fixtures::material(2, "Not cited", 1),
        );
        let mut first = fixtures::claim(10, 1);
        first.evidence = vec![ideapot_wire::workbench::MaterialCitationWire {
            material_id: Uuid::from_u128(1),
            version: 1,
        }];
        let mut second = fixtures::claim(11, 1);
        second.evidence = vec![ideapot_wire::workbench::MaterialCitationWire {
            material_id: Uuid::from_u128(1),
            version: 2,
        }];
        second.state = "If premise".into();
        // Cites only the other material: it must not be listed under the first.
        let mut elsewhere = fixtures::claim(12, 1);
        elsewhere.evidence = vec![ideapot_wire::workbench::MaterialCitationWire {
            material_id: Uuid::from_u128(2),
            version: 1,
        }];
        let mut data = fixtures::topic_data(vec![first, second, elsewhere]);
        data.materials = vec![cited, other];
        let html = render_in(data, UiLocale::En, true);

        let cited = record(&html, 1);
        assert!(cited.contains("Claims citing this material"), "{cited}");
        assert_eq!(
            cited.matches("data-component=\"claim-record\"").count(),
            2,
            "{cited}"
        );
        assert!(cited.contains("Claim 10"), "{cited}");
        assert!(cited.contains("Claim 11"), "{cited}");
        assert!(!cited.contains("Claim 12"), "{cited}");
        // Each is a short claim-record: the body links to the full record on
        // this screen; the state, condition and cited version follow.
        assert!(cited.contains("#claim-00000000000a"), "{cited}");
        assert!(cited.contains("Cited v1 (now v2)"), "{cited}");
        assert!(cited.contains("Cited v2"), "{cited}");
        assert!(cited.contains("Not adopted as true"), "{cited}");
        // The full record's id, forms and history are not drawn twice.
        assert!(!cited.contains("id=\"claim-"), "{cited}");
        assert!(!cited.contains("<form"), "{cited}");

        // Positive control: a material nothing cites says so.
        let other = record(&html, 2);
        assert_eq!(
            other.matches("data-component=\"claim-record\"").count(),
            1,
            "{other}"
        );
        assert!(other.contains("Claim 12"), "{other}");
        let none = {
            let mut data = fixtures::topic_data(vec![]);
            data.materials = vec![fixtures::material(5, "Alone", 1)];
            record(&render_in(data, UiLocale::En, true), 5)
        };
        assert!(none.contains("None yet"), "{none}");
        assert!(!none.contains("data-component=\"claim-record\""), "{none}");
    }

    #[test]
    fn inaccessible_evidence_is_only_a_count_and_independent_review_limit() {
        assert_eq!(
            inaccessible_line(Text::new(UiLocale::En), 2),
            "2 cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal"
        );
        // A material the member cannot read is not in the read: the section
        // names nothing, only how many cited items are out of reach.
        let mut data = fixtures::topic_data(vec![]);
        data.materials = vec![fixtures::material(1, "Readable", 1)];
        data.inaccessible_evidence_count = 1;
        let html = render_in(data, UiLocale::En, true);
        assert!(
            html.contains("1 cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal"),
            "{html}"
        );
        assert!(!html.contains(&Uuid::from_u128(99).to_string()), "{html}");
        assert_eq!(
            html.matches("data-component=\"source-record\"").count(),
            1,
            "{html}"
        );
        // Positive control: the readable one is there, and without a limit no line.
        assert!(html.contains("Readable"), "{html}");
        let mut data = fixtures::topic_data(vec![]);
        data.materials = vec![fixtures::material(1, "Readable", 1)];
        assert!(!render_in(data, UiLocale::En, true).contains("you cannot access"));
    }

    fn detail(version: u64, body: &str) -> MaterialDetailWire {
        MaterialDetailWire {
            material: fixtures::material(1, "M", version),
            body: body.into(),
            newer_body: None,
        }
    }

    #[test]
    fn a_material_body_read_answers_only_its_own_opening() {
        let mut read = BodyRead::default();
        assert!(!read.busy(false), "closed content is settled");
        assert!(read.busy(true), "opening is busy before its effect starts");
        // Opening starts a read; its answer is the body.
        let opening = read.begin(true);
        assert!(read.pending && read.detail.is_none());
        assert!(read.busy(true));
        assert!(
            !read.busy(false),
            "closing settles even before its effect runs"
        );
        assert!(read.answer(opening, Ok(detail(1, "First"))));
        assert!(!read.pending);
        assert_eq!(read.detail.as_ref().map(|d| d.body.as_str()), Some("First"));
        assert!(!read.busy(true), "an applied body settles the opening");

        // Opening again (a live change, another version) reads again, and the
        // answer of the earlier one, arriving late, settles nothing.
        let early = read.begin(true);
        let later = read.begin(true);
        assert!(!read.answer(early, Ok(detail(1, "Late"))));
        assert!(
            read.pending && read.detail.is_none(),
            "still waiting for its own"
        );
        assert!(read.answer(later, Ok(detail(2, "Second"))));
        assert_eq!(
            read.detail.as_ref().map(|d| d.body.as_str()),
            Some("Second")
        );

        // Closing drops the body, and an answer that was on its way is not
        // shown for a body that is closed.
        let asked = read.begin(true);
        let closed = read.begin(false);
        assert!(!read.answer(asked, Ok(detail(2, "Too late"))));
        assert!(read.detail.is_none() && !read.pending && !read.failed);
        assert_ne!(asked, closed);

        // A refusal says so without a name, and a later opening clears it.
        let refused = read.begin(true);
        assert!(read.answer(refused, Err(Unreadable::Refused)));
        assert!(read.failed && read.detail.is_none() && !read.pending);
        assert!(!read.busy(true), "a refusal settles the opening");
        read.begin(true);
        assert!(!read.failed);

        // A deletion request the list has not shown yet is no refusal: the
        // record is a progress row at once, with nothing of the old read.
        let asked = read.begin(true);
        assert!(read.answer(asked, Err(Unreadable::DeletionPending)));
        assert!(read.deletion_pending && !read.failed && read.detail.is_none());
        assert!(!read.busy(true), "the progress row has nothing to wait for");
        read.begin(true);
        assert!(!read.deletion_pending);
    }

    #[test]
    fn originals_open_the_current_version_unless_one_is_chosen() {
        let (topic, material) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let path = format!("/api/topics/{topic}/materials/{material}/original");
        assert_eq!(original_href(topic, material, None), path);
        assert_eq!(
            original_href(topic, material, Some(2)),
            format!("{path}?version=2")
        );
    }

    #[test]
    fn digest_prefix_shows_twelve_hex_digits() {
        let digest = "0123456789abcdef".repeat(4);
        assert_eq!(digest_prefix(&digest), "0123456789ab");
        assert_eq!(digest_prefix("abc"), "abc");
    }

    fn online(issue: Option<&str>, can_import_again: bool) -> OnlineMaterialWire {
        OnlineMaterialWire {
            source: "Fake team docs".into(),
            boundary: "Connection-internal document".into(),
            collected_at_micros: 1_700_000_000_000_000,
            version_kind: issue.is_none().then(|| "ETag".to_owned()),
            sha256: None,
            issue: issue.map(Into::into),
            can_import_again,
            scope_revoked: false,
            can_refresh: false,
            newer: None,
            access_restored: Vec::new(),
            git: None,
            conversation: None,
        }
    }

    fn version(number: u64, issue: Option<&str>) -> MaterialVersionWire {
        MaterialVersionWire {
            version: number,
            recorded_by: "mina".into(),
            recorded_at_micros: 0,
            reason: None,
            extraction: None,
            extraction_reason: None,
            has_original: false,
            online_issue: issue.map(Into::into),
        }
    }

    /// The first row of a record: who, which version, when, for whom.
    fn meta_line(record: &str) -> String {
        let start = record
            .find("class=\"source-record__row\"")
            .expect("a meta line");
        let rest = &record[start..];
        rest[..rest.find("</p>").expect("end")].to_owned()
    }

    #[test]
    fn the_card_names_the_time_and_recorder_of_the_version_it_shows() {
        let (t1, t2) = (1_700_000_000_000_000, 1_710_000_000_000_000);
        let mut material = fixtures::material(3, "Revised doc", 2);
        material.contributor = "mina".into();
        material.registered_at_micros = t1;
        material.versions = vec![
            MaterialVersionWire {
                recorded_at_micros: t1,
                ..version(1, None)
            },
            // A recorder other than the registrant, so the line shows whose
            // version it is rather than whose registration.
            MaterialVersionWire {
                recorded_by: "jun".into(),
                recorded_at_micros: t2,
                ..version(2, None)
            },
        ];
        let en = Text::new(UiLocale::En);
        let line = meta_line(&record(&render(vec![material.clone()]), 3));
        assert!(
            line.contains(&format!("jun · Version 2 · {} · ", utc(t2, &en))),
            "{line}"
        );
        assert!(!line.contains("mina"), "{line}");
        assert!(!line.contains(&crate::workbench::utc_value(t1)), "{line}");
        let mut data = fixtures::topic_data(vec![]);
        data.materials = vec![material.clone()];
        let ko = Text::new(UiLocale::Ko);
        let line = meta_line(&record(&render_in(data, UiLocale::Ko, true), 3));
        assert!(
            line.contains(&format!("jun · 버전 2 · {} · ", utc(t2, &ko))),
            "{line}"
        );
        assert!(!line.contains("mina"), "{line}");
        assert!(!line.contains(&crate::workbench::utc_value(t1)), "{line}");
        // Counter-case: a read that lists no versions keeps the registration.
        material.versions.clear();
        let line = meta_line(&record(&render(vec![material]), 3));
        assert!(
            line.contains(&format!("mina · Version 2 · {} · ", utc(t1, &en))),
            "{line}"
        );
    }

    fn online_record(
        online: OnlineMaterialWire,
        versions: Vec<MaterialVersionWire>,
    ) -> MaterialWire {
        MaterialWire {
            title: "Online doc".into(),
            contributor: "mina".into(),
            version: versions.len() as u64,
            audience: "Only me".into(),
            versions,
            original_location: "http://connector-fake:8090/docs/a.md".into(),
            source_revision: "Unknown".into(),
            channel: crate::machine_text::CHANNEL_ONLINE.into(),
            unconfirmed: online.issue.is_some(),
            excluded: online.issue.is_some(),
            online: Some(online),
            ..fixtures::material(7, "Online doc", 1)
        }
    }

    #[test]
    fn an_unconfirmed_material_offers_import_again_only_to_its_registrant_with_the_page_state() {
        let reason = "The source denied access";
        let render = |material: MaterialWire, page_state: bool| {
            let mut data = fixtures::topic_data(vec![]);
            data.materials = vec![material];
            render_in(data, UiLocale::En, page_state)
        };
        let html = render(
            online_record(online(Some(reason), true), vec![version(1, Some(reason))]),
            true,
        );
        assert!(html.contains("Import again"), "{html}");
        assert!(html.contains(&format!("Unconfirmed: {reason}")), "{html}");
        assert!(
            html.contains("Never offered as evidence or AI context."),
            "{html}"
        );
        assert!(!html.contains("Fetching…"), "{html}");
        // Not the registrant (or not unconfirmed any more): no button.
        let html = render(
            online_record(online(Some(reason), false), vec![version(1, Some(reason))]),
            true,
        );
        assert!(!html.contains("Import again"), "{html}");
    }

    #[test]
    fn a_material_whose_connector_scope_was_revoked_says_so_and_cannot_be_imported_again() {
        let render = |scope_revoked: bool, locale: UiLocale| {
            let wire = OnlineMaterialWire {
                scope_revoked,
                ..online(None, false)
            };
            let mut data = fixtures::topic_data(vec![]);
            data.materials = vec![online_record(wire, vec![version(1, None)])];
            render_in(data, locale, true)
        };
        let html = render(true, UiLocale::En);
        assert!(
            html.contains("id=\"material-000000000007-scope-revoked\""),
            "{html}"
        );
        assert!(html.contains(">Connector scope revoked<"), "{html}");
        assert!(
            html.contains(
                "An administrator revoked the scope this material was fetched under. It keeps its recorded versions, but it cannot be imported again, refreshed, or cited as new evidence."
            ),
            "{html}"
        );
        assert!(!html.contains("Import again"), "{html}");
        let korean = render(true, UiLocale::Ko);
        assert!(korean.contains("커넥터 범위 철회됨"), "{korean}");
        assert!(!korean.contains(">Connector scope revoked<"), "{korean}");
        // Positive control: a material under an active scope shows nothing of it.
        let html = render(false, UiLocale::En);
        assert!(!html.contains("Connector scope revoked"), "{html}");
        assert!(!html.contains("-scope-revoked"), "{html}");
    }

    #[test]
    fn import_again_keeps_its_controller_and_draws_shared_controls() {
        #[component]
        fn Unknown(material: MaterialWire) -> Element {
            use_context_provider(|| crate::live_updates::LiveState {
                notification: Signal::new(None),
                epoch: Signal::new(0),
                applied: Signal::new(None),
            });
            let mut data = fixtures::topic_data(vec![]);
            data.materials = vec![material.clone()];
            let frame = crate::test_support::provide_frame(&data);
            let online = crate::online_material::use_online_material(
                data.topic_id,
                0,
                frame.workbench_revision,
            );
            // An import whose answer was lost: the controller keeps the request.
            let mut retry = online.import.retry;
            retry.write().submit(0, |_| {
                ideapot_wire::connector::ImportOnlineMaterialAgainRequestWire {
                    topic_id: data.topic_id,
                    command_id: Uuid::from_u128(5),
                    material_id: material.material_id,
                    expected_version: 1,
                }
            });
            retry.write().failed(&crate::command::Failure::Unknown);
            rsx! {
                MaterialsSection {
                    data: Rc::new(data.clone()),
                    reload: 0,
                    onshare: |_| {},
                    show_list: true,
                }
            }
        }
        let reason = "The source denied access";
        let material = online_record(online(Some(reason), true), vec![version(1, Some(reason))]);
        let mut vdom = VirtualDom::new_with_props(Unknown, UnknownProps { material });
        vdom.rebuild_in_place();
        let html = dioxus_ssr::render(&vdom);
        // The outcome is unknown: the button waits, and the same request is
        // offered again beside the shared feedback and action controls.
        assert!(html.contains("<p id=\"online-import-error\""), "{html}");
        assert!(html.contains("role=\"alert\""), "{html}");
        assert!(
            html.contains("Outcome unknown: the import may have been recorded."),
            "{html}"
        );
        assert!(
            html.contains("Retry sends the same request again; nothing is imported twice."),
            "{html}"
        );
        let recovery = &html[html
            .find("id=\"online-import-recovery\"")
            .expect("the recovery")..];
        let recovery = &recovery[..recovery.find("</button>").expect("end")];
        assert!(
            recovery.contains("data-component=\"action-control\""),
            "{recovery}"
        );
        assert!(
            recovery.contains("aria-describedby=\"online-import-recovery-reason\""),
            "{recovery}"
        );
        assert!(
            recovery.ends_with("Retry importing the online material"),
            "{recovery}"
        );
        // The import button is not a fetch in progress, but it cannot start another.
        let import = &html[html
            .find("id=\"material-000000000007-import\"")
            .expect("the button")..];
        let import = &import[..import.find("</button>").expect("end")];
        assert!(import.contains("disabled"), "{import}");
        assert!(import.ends_with("Import again"), "{import}");
    }

    const GIT_COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

    fn git_material(git: Option<ideapot_wire::connector::GitMaterialWire>) -> MaterialWire {
        let wire = OnlineMaterialWire {
            version_kind: Some("Git commit".into()),
            git,
            ..online(None, false)
        };
        MaterialWire {
            channel: crate::machine_text::CHANNEL_GIT.into(),
            original_location: "team/handbook:docs/guide.md".into(),
            source_revision: GIT_COMMIT.into(),
            ..online_record(wire, vec![version(1, None)])
        }
    }

    fn registrant_git() -> ideapot_wire::connector::GitMaterialWire {
        ideapot_wire::connector::GitMaterialWire {
            repository: "team/handbook".into(),
            path: "docs/guide.md".into(),
            ref_kind: ideapot_wire::connector::GitRefKindWire::Branch,
            reference: "main".into(),
            tracked: true,
            commit: Some(GIT_COMMIT.into()),
            committed_at_micros: Some(1_700_000_000_000_000),
            blob: Some("b".repeat(40)),
            reviewed_at_source: None,
        }
    }

    fn render_material(material: MaterialWire, locale: UiLocale) -> String {
        let mut data = fixtures::topic_data(vec![]);
        data.materials = vec![material];
        record(&render_in(data, locale, true), 7)
    }

    #[test]
    fn a_git_material_names_its_repository_commit_and_tracking_to_its_registrant_only() {
        let html = render_material(git_material(Some(registrant_git())), UiLocale::En);
        for text in [
            "Channel: Git document",
            "aria-label=\"Git source\"",
            "Source: Fake team docs",
            "Repository: team/handbook",
            "Path: docs/guide.md",
            "Requested: branch main",
            &format!("Reviewed commit: {GIT_COMMIT}"),
            "Committed at: ",
            "Blob: bbbbbbbbbbbb…",
            "Tracking: branch main — newer commits are only observed, never adopted automatically.",
            "Version kind: Git commit",
            "Original location: team/handbook:docs/guide.md",
            &format!("Original version: {GIT_COMMIT}"),
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        assert!(!html.contains("aria-label=\"Online source\""), "{html}");
        // This record's flags offer no refresh, and nothing of one is said.
        assert!(!html.contains("Refresh from source"), "{html}");

        // A tag and a commit are not tracked.
        for (kind, reference, line) in [
            (
                ideapot_wire::connector::GitRefKindWire::Tag,
                "v1",
                "Not tracked: registered at a tag.",
            ),
            (
                ideapot_wire::connector::GitRefKindWire::Commit,
                GIT_COMMIT,
                "Not tracked: registered at a commit.",
            ),
        ] {
            let git = ideapot_wire::connector::GitMaterialWire {
                ref_kind: kind,
                reference: reference.into(),
                tracked: false,
                ..registrant_git()
            };
            let html = render_material(git_material(Some(git)), UiLocale::En);
            assert!(html.contains(line), "{line}: {html}");
            assert!(!html.contains("Tracking: branch"), "{html}");
        }

        // Unconfirmed: nothing was pinned, so no commit, time, blob or tracking line.
        let git = ideapot_wire::connector::GitMaterialWire {
            commit: None,
            committed_at_micros: None,
            blob: None,
            ..registrant_git()
        };
        let wire = OnlineMaterialWire {
            issue: Some("The source has no document at this address".into()),
            version_kind: None,
            git: Some(git),
            ..online(None, false)
        };
        let mut unconfirmed = git_material(None);
        unconfirmed.online = Some(wire);
        unconfirmed.unconfirmed = true;
        unconfirmed.excluded = true;
        let html = render_material(unconfirmed, UiLocale::En);
        assert!(html.contains("Requested: branch main"), "{html}");
        assert!(
            html.contains("Unconfirmed: The source has no document at this address"),
            "{html}"
        );
        for absent in ["Reviewed commit", "Committed at", "Blob:", "Tracking:"] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }

        // A recipient of a share sees the online block of 11.5 and nothing of the repository, path or commit.
        let shared = render_material(git_material(None), UiLocale::En);
        assert!(shared.contains("aria-label=\"Online source\""), "{shared}");
        for absent in [
            "Repository:",
            "Requested:",
            "Reviewed commit",
            "Tracking:",
            "Blob:",
        ] {
            assert!(!shared.contains(absent), "{absent}: {shared}");
        }

        let korean = render_material(git_material(Some(registrant_git())), UiLocale::Ko);
        for text in [
            "Git 문서",
            "aria-label=\"Git 출처\"",
            "저장소: team/handbook",
            "요청: 브랜치 main",
            &format!("검토한 커밋: {GIT_COMMIT}"),
        ] {
            assert!(korean.contains(text), "{text}: {korean}");
        }
        assert!(!korean.contains("Reviewed commit"), "{korean}");
    }

    #[test]
    fn a_git_registration_whose_answer_was_lost_keeps_its_recovery_outside_the_form() {
        #[component]
        fn LostGit() -> Element {
            use_context_provider(|| crate::live_updates::LiveState {
                notification: Signal::new(None),
                epoch: Signal::new(0),
                applied: Signal::new(None),
            });
            let data = fixtures::topic_data(vec![]);
            let frame = crate::test_support::provide_frame(&data);
            let online = crate::online_material::use_online_material(
                data.topic_id,
                0,
                frame.workbench_revision,
            );
            let mut retry = online.git_register.retry;
            retry
                .write()
                .submit(0, |_| ideapot_wire::connector::GitDocumentRegisterWire {
                    topic_id: data.topic_id,
                    command_id: Uuid::from_u128(5),
                    connection: "fake-git".into(),
                    repository: "team/handbook".into(),
                    path: "docs/guide.md".into(),
                    ref_kind: ideapot_wire::connector::GitRefKindWire::Branch,
                    reference: "main".into(),
                    title: "Guide".into(),
                    expectation: ideapot_wire::connector::GitExpectationWire::Unconfirmed,
                });
            retry.write().failed(&crate::command::Failure::Unknown);
            rsx! {
                MaterialsSection {
                    data: Rc::new(data.clone()),
                    reload: 0,
                    onshare: |_| {},
                    show_list: true,
                }
            }
        }
        let mut vdom = VirtualDom::new(LostGit);
        vdom.rebuild_in_place();
        let html = dioxus_ssr::render(&vdom);
        assert!(
            html.contains("Outcome unknown: the Git document may have been registered."),
            "{html}"
        );
        assert!(
            html.contains("Retry sends the same request again; a document that was already registered is not registered twice."),
            "{html}"
        );
        let recovery = &html[html
            .find("id=\"git-register-recovery\"")
            .expect("the recovery")..];
        let recovery = &recovery[..recovery.find("</button>").expect("end")];
        assert!(
            recovery.contains("aria-describedby=\"git-register-recovery-reason\""),
            "{recovery}"
        );
        assert!(
            recovery.ends_with("Retry registering the Git document"),
            "{recovery}"
        );
        // The form's region ends with its own close button; the recovery is drawn after it.
        let closed = html
            .find("id=\"register-material-close\"")
            .expect("the form's close");
        assert!(
            html.find("id=\"git-register-recovery\"").unwrap() > closed,
            "{html}"
        );
    }

    fn conversation_material(unconfirmed: bool, conversation: bool) -> MaterialWire {
        let wire = OnlineMaterialWire {
            boundary: "Private channel".into(),
            version_kind: (!unconfirmed).then(|| "content digest".into()),
            issue: unconfirmed.then(|| "The source is unavailable".into()),
            conversation: conversation.then(|| ideapot_wire::connector::ConversationMaterialWire {
                provider: "Slack".into(),
                unit: ideapot_wire::connector::ConversationUnitKindWire::Thread,
                scope_label: "Thread started 2025-11-10 09:12 UTC".into(),
                messages: if unconfirmed { 0 } else { 4 },
                speakers: if unconfirmed { 0 } else { 3 },
            }),
            ..online(None, false)
        };
        MaterialWire {
            channel: crate::machine_text::CHANNEL_CONVERSATION.into(),
            original_location:
                "https://fake-workspace.slack.test/archives/C0ABCDEFGH/p1762765920000100".into(),
            unconfirmed,
            excluded: unconfirmed,
            ..online_record(wire, vec![version(1, None)])
        }
    }

    #[test]
    fn a_conversation_names_its_scope_counts_and_boundary_and_never_agreement_to_its_registrant_only(
    ) {
        let html = render_material(conversation_material(false, true), UiLocale::En);
        for text in [
            "Channel: Slack conversation",
            "aria-label=\"Conversation source\"",
            "Source boundary: Private channel",
            "Conversation scope: Thread started 2025-11-10 09:12 UTC",
            "4 messages from 3 speakers",
            "Version kind: content digest",
            "Original location: https://fake-workspace.slack.test/archives/C0ABCDEFGH/p1762765920000100",
            "Agreement in a message is not team agreement",
            "Messages that agree, and reactions, never become claims, stances, decision agreement or alignment, and IdeaPot never asks the AI to look for agreement in them. Record your own position in the topic.",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        assert!(!html.contains("aria-label=\"Online source\""), "{html}");
        assert!(
            !html.contains("href=\"https://fake-workspace"),
            "the permalink is text, never a link: {html}"
        );
        assert!(!html.contains("assumed"), "{html}");

        // Unconfirmed: the boundary is an assumption and nothing was counted.
        let html = render_material(conversation_material(true, true), UiLocale::En);
        for text in [
            "Source boundary: Private channel (assumed: the source could not be read)",
            "Conversation scope: Thread started 2025-11-10 09:12 UTC",
            "Unconfirmed: The source is unavailable",
            "Agreement in a message is not team agreement",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        assert!(!html.contains("messages from"), "{html}");

        // A recipient of a share sees the online block of 11.5 and nothing of the range or counts.
        let shared = render_material(conversation_material(false, false), UiLocale::En);
        assert!(shared.contains("aria-label=\"Online source\""), "{shared}");
        for absent in [
            "Conversation scope",
            "messages from",
            "Agreement in a message",
            "assumed",
        ] {
            assert!(!shared.contains(absent), "{absent}: {shared}");
        }

        let korean = render_material(conversation_material(false, true), UiLocale::Ko);
        for text in [
            "Slack 대화",
            "aria-label=\"대화 출처\"",
            "대화 범위: Thread started 2025-11-10 09:12 UTC",
            "발화자 3명의 메시지 4개",
            "메시지 속 동의는 팀의 합의가 아닙니다",
        ] {
            assert!(korean.contains(text), "{text}: {korean}");
        }
        assert!(!korean.contains("Agreement in a message"), "{korean}");
    }

    #[test]
    fn a_conversation_registration_whose_answer_was_lost_keeps_its_recovery_outside_the_form() {
        #[component]
        fn LostConversation() -> Element {
            use_context_provider(|| crate::live_updates::LiveState {
                notification: Signal::new(None),
                epoch: Signal::new(0),
                applied: Signal::new(None),
            });
            let data = fixtures::topic_data(vec![]);
            let frame = crate::test_support::provide_frame(&data);
            let online = crate::online_material::use_online_material(
                data.topic_id,
                0,
                frame.workbench_revision,
            );
            let mut retry = online.conversation_register.retry;
            retry
                .write()
                .submit(0, |_| ideapot_wire::connector::ConversationRegisterWire {
                    topic_id: data.topic_id,
                    command_id: Uuid::from_u128(5),
                    connection: "fake-slack".into(),
                    channel: "C0ABCDEFGH".into(),
                    unit: ideapot_wire::connector::ConversationUnitWire::Thread {
                        link: "1762765920.000100".into(),
                    },
                    title: "Design thread".into(),
                    expectation: ideapot_wire::connector::OnlineExpectationWire::Unconfirmed,
                });
            retry.write().failed(&crate::command::Failure::Unknown);
            rsx! {
                MaterialsSection {
                    data: Rc::new(data.clone()),
                    reload: 0,
                    onshare: |_| {},
                    show_list: true,
                }
            }
        }
        let mut vdom = VirtualDom::new(LostConversation);
        vdom.rebuild_in_place();
        let html = dioxus_ssr::render(&vdom);
        assert!(
            html.contains("Outcome unknown: the conversation may have been registered."),
            "{html}"
        );
        let recovery = &html[html
            .find("id=\"conversation-register-recovery\"")
            .expect("the recovery")..];
        let recovery = &recovery[..recovery.find("</button>").expect("end")];
        assert!(
            recovery.contains("aria-describedby=\"conversation-register-recovery-reason\""),
            "{recovery}"
        );
        assert!(
            recovery.ends_with("Retry registering the conversation"),
            "{recovery}"
        );
        let closed = html
            .find("id=\"register-material-close\"")
            .expect("the form's close");
        assert!(
            html.find("id=\"conversation-register-recovery\"").unwrap() > closed,
            "{html}"
        );
    }

    /// The page with the given materials whose one import's answer was lost.
    #[component]
    fn LostImport(materials: Vec<MaterialWire>, retried: usize, result: Option<String>) -> Element {
        use_context_provider(|| crate::live_updates::LiveState {
            notification: Signal::new(None),
            epoch: Signal::new(0),
            applied: Signal::new(None),
        });
        let mut data = fixtures::topic_data(vec![]);
        data.materials = materials.clone();
        let frame = crate::test_support::provide_frame(&data);
        let online =
            crate::online_material::use_online_material(data.topic_id, 0, frame.workbench_revision);
        let mut retry = online.import.retry;
        retry.write().submit(0, |_| {
            ideapot_wire::connector::ImportOnlineMaterialAgainRequestWire {
                topic_id: data.topic_id,
                command_id: Uuid::from_u128(5),
                material_id: materials[retried].material_id,
                expected_version: 1,
            }
        });
        retry.write().failed(&crate::command::Failure::Unknown);
        if let Some(text) = result.clone() {
            online.import.report(true, text);
        }
        rsx! {
            MaterialsSection {
                data: Rc::new(data.clone()),
                reload: 0,
                onshare: |_| {},
                show_list: true,
            }
        }
    }

    fn render_lost(materials: Vec<MaterialWire>, retried: usize) -> String {
        render_lost_with(materials, retried, None)
    }

    fn render_lost_with(
        materials: Vec<MaterialWire>,
        retried: usize,
        result: Option<String>,
    ) -> String {
        let mut vdom = VirtualDom::new_with_props(
            LostImport,
            LostImportProps {
                materials,
                retried,
                result,
            },
        );
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn a_lost_import_is_confirmed_even_after_the_read_says_it_is_no_longer_importable() {
        let reason = "The source denied access";
        // The import was recorded: the live read shows the material confirmed
        // (nothing to import again), but the retained request is still unknown.
        let recorded = online_record(online(None, false), vec![version(2, None)]);
        let html = render_lost(vec![recorded], 0);
        assert!(
            !html.contains("Import again"),
            "no longer importable: {html}"
        );
        assert!(html.contains("id=\"online-import-error\""), "{html}");
        assert!(html.contains("id=\"online-import-recovery\""), "{html}");
        assert!(
            html.contains("Retry importing the online material"),
            "{html}"
        );
        // Positive control: still importable, the same one confirmation.
        let pending = online_record(online(Some(reason), true), vec![version(1, Some(reason))]);
        let html = render_lost(vec![pending], 0);
        assert_eq!(
            html.matches("id=\"online-import-recovery\"").count(),
            1,
            "{html}"
        );
    }

    #[test]
    fn two_importable_records_share_one_recovery_and_one_result_line() {
        let reason = "The source denied access";
        let first = online_record(online(Some(reason), true), vec![version(1, Some(reason))]);
        let second = MaterialWire {
            material_id: Uuid::from_u128(8),
            ..online_record(online(Some(reason), true), vec![version(1, Some(reason))])
        };
        let html = render_lost_with(
            vec![first, second],
            1,
            Some("Imported again as version 2.".into()),
        );
        // The one result is one line, whatever the number of records.
        assert_eq!(
            html.matches("id=\"online-import-result\"").count(),
            1,
            "{html}"
        );
        assert_eq!(
            html.matches("Imported again as version 2.").count(),
            1,
            "{html}"
        );
        // Two import buttons (one per material), one confirmation for the one
        // retained request: no duplicate ids, no second button that would
        // resend the other record's request.
        assert_eq!(html.matches(">Import again</button>").count(), 2, "{html}");
        assert_eq!(
            html.matches("id=\"online-import-recovery\"").count(),
            1,
            "{html}"
        );
        assert_eq!(
            html.matches("id=\"online-import-error\"").count(),
            1,
            "{html}"
        );
        assert_eq!(
            html.matches("id=\"online-import-recovery-reason\"").count(),
            1,
            "{html}"
        );
        // Nothing unknown, nothing drawn.
        let mut data = fixtures::topic_data(vec![]);
        data.materials = vec![online_record(
            online(Some(reason), true),
            vec![version(1, Some(reason))],
        )];
        let html = render_in(data, UiLocale::En, true);
        assert!(!html.contains("online-import-recovery"), "{html}");
    }

    #[derive(Clone, Copy)]
    struct ImportProbe {
        shown: Signal<bool>,
        held: Signal<Option<(crate::online_material::OnlineMaterial, Signal<u64>)>>,
    }

    /// The materials section with the page's one import: shown, then taken
    /// away and put back.
    #[component]
    fn ImportLifetime() -> Element {
        let probe = use_context::<ImportProbe>();
        use_context_provider(|| crate::live_updates::LiveState {
            notification: Signal::new(None),
            epoch: Signal::new(0),
            applied: Signal::new(None),
        });
        let reason = "The source denied access";
        let mut data = fixtures::topic_data(vec![]);
        data.materials = vec![online_record(
            online(Some(reason), true),
            vec![version(1, Some(reason))],
        )];
        let frame = crate::test_support::provide_frame(&data);
        let page_import =
            crate::online_material::use_online_material(data.topic_id, 0, frame.workbench_revision);
        use_hook(|| {
            let mut held = probe.held;
            held.set(Some((page_import, frame.workbench_revision)));
        });
        rsx! {
            if (probe.shown)() {
                ImportFeedback {}
            } else {
                p { "elsewhere" }
            }
        }
    }

    fn settle(dom: &mut VirtualDom) {
        for _ in 0..4 {
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
    }

    #[test]
    fn an_import_success_ends_on_leaving_and_is_not_told_away_but_a_failure_stays() {
        use ideapot_wire::connector::{ImportOnlineMaterialAgainWire, ImportOnlineOutcomeWire};
        const RESULT: &str = "id=\"online-import-result\"";
        let mut dom = VirtualDom::new(ImportLifetime);
        let probe = dom.in_scope(ScopeId::ROOT, || ImportProbe {
            shown: Signal::new(true),
            held: Signal::new(None),
        });
        dom.provide_root_context(probe);
        dom.rebuild_in_place();
        settle(&mut dom);
        let (page_import, revision) = dom
            .in_runtime(|| (probe.held)())
            .expect("the harness set the state");
        let answer = |outcome, version, reason: Option<&str>| ImportOnlineMaterialAgainWire {
            outcome,
            version,
            reason: reason.map(Into::into),
            cursor: None,
        };
        let told = |dom: &mut VirtualDom, answer: ImportOnlineMaterialAgainWire| {
            dom.in_runtime(|| {
                crate::online_material::told_import(
                    page_import.import,
                    page_import.shown,
                    revision,
                    crate::i18n::Text::english(),
                    answer,
                );
            });
            settle(dom);
        };
        let said = |dom: &mut VirtualDom| {
            dom.in_runtime(|| {
                page_import
                    .import
                    .outcome
                    .peek()
                    .as_ref()
                    .map(|said| said.success)
            })
        };
        let set_shown = |dom: &mut VirtualDom, shown: bool| {
            dom.in_runtime(|| {
                let mut slot = probe.shown;
                slot.set(shown);
            });
            settle(dom);
        };
        // On the screen the success is told.
        told(
            &mut dom,
            answer(ImportOnlineOutcomeWire::Imported, Some(2), None),
        );
        assert!(dioxus_ssr::render(&dom).contains(RESULT));
        // A new import is the follow-up change.
        dom.in_runtime(|| page_import.import.sending());
        assert_eq!(said(&mut dom), None);
        // Told again, then the screen is left: the sentence ends.
        told(
            &mut dom,
            answer(ImportOnlineOutcomeWire::Imported, Some(2), None),
        );
        set_shown(&mut dom, false);
        assert_eq!(said(&mut dom), None);
        // Confirmed while away: the record lands (the read again), no sentence.
        let before = dom.in_runtime(|| *revision.peek());
        told(
            &mut dom,
            answer(ImportOnlineOutcomeWire::Imported, Some(3), None),
        );
        assert_eq!(dom.in_runtime(|| *revision.peek()), before + 1);
        assert_eq!(said(&mut dom), None);
        set_shown(&mut dom, true);
        assert!(!dioxus_ssr::render(&dom).contains(RESULT));
        // A failed fetch is a result line whatever the screen: it stays.
        told(
            &mut dom,
            answer(
                ImportOnlineOutcomeWire::Unconfirmed,
                None,
                Some("The source denied access"),
            ),
        );
        assert_eq!(said(&mut dom), Some(false));
        set_shown(&mut dom, false);
        set_shown(&mut dom, true);
        assert_eq!(said(&mut dom), Some(false));
    }

    #[test]
    fn the_meta_line_says_the_audience_as_the_server_did_and_the_panel_draws_no_names() {
        for (audience, panel) in [
            (
                "Only me · shared with joon, mina",
                "Only you can open it, and anyone you explicitly share it with.",
            ),
            (
                "Shared with you by tracer_owner",
                "Shared with you. Only the person who registered it and the people they chose can open it.",
            ),
        ] {
            let mut shared = fixtures::material(1, "Shared one", 1);
            shared.audience = audience.into();
            shared.contributor = "registrant".into();
            let html = render(vec![shared]);
            let record = record(&html, 1);
            // The meta line is the server's sentence (the contributor chose the
            // recipients; the recipient is told who shared it).
            assert!(
                record.contains(&format!(
                    "registrant · Version 1 · 1970-01-01 00:00:00 UTC · {audience}"
                )),
                "{record}"
            );
            // The permission panel explains who can open it, without a name.
            let from = record.find("-permission\"").expect("the panel");
            let to = from + record[from..].find("-open\"").expect("the open action");
            let panel_html = &record[from..to];
            assert!(panel_html.contains(panel), "{panel_html}");
            for name in ["joon", "mina", "tracer_owner", "shared with"] {
                assert!(!panel_html.contains(name), "{name}: {panel_html}");
            }
        }
        // Positive control: the plain audiences are as before.
        let html = render(vec![fixtures::material(2, "Plain", 1)]);
        assert!(record(&html, 2).contains("Every topic member can open it."));
    }

    #[test]
    fn the_version_history_names_the_reason_of_each_unconfirmed_version_and_only_those() {
        let reason = "The source could not be reached or reported an error";
        let html = render(vec![online_record(
            online(None, false),
            vec![version(1, Some(reason)), version(2, None)],
        )]);
        assert!(!html.contains("Import again"), "{html}");
        // The current version is confirmed: only the history keeps the reason.
        assert_eq!(html.matches("Unconfirmed:").count(), 1, "{html}");
        assert_in_order(
            &html,
            &[
                "Version 1 ·",
                &format!("Unconfirmed: {reason}"),
                "Version 2 ·",
            ],
        );
        // Each version opens by itself.
        assert!(html.contains("Open version 1"), "{html}");
        assert!(html.contains("Open version 2"), "{html}");
    }

    #[test]
    fn the_source_record_has_its_name_label_and_focus_target() {
        let html = render(vec![fixtures::material(1, "Notes", 1)]);
        let tag = &html[html.find("<article").expect("an article")..];
        let tag = &tag[..tag.find('>').expect("end")];
        for attribute in [
            "class=\"source-record\"",
            "data-component=\"source-record\"",
            "tabindex=\"-1\"",
            "aria-labelledby=\"material-000000000001-title\"",
        ] {
            assert!(tag.contains(attribute), "{attribute}: {tag}");
        }
        assert!(
            html.contains("<h3 id=\"material-000000000001-title\""),
            "{html}"
        );
        let permission = "material-000000000001-permission-heading";
        assert!(
            html.contains(&format!("<h4 id=\"{permission}\" class=\"type-label\">")),
            "{html}"
        );
        assert!(
            !html.contains(&format!("<h3 id=\"{permission}\"")),
            "{html}"
        );
        // The body opens by a toggle that names what it controls.
        assert!(
            html.contains("aria-controls=\"material-000000000001-content\""),
            "{html}"
        );
        assert!(html.contains("aria-expanded=\"false\""), "{html}");
        let content = &html[html
            .find("id=\"material-000000000001-content\"")
            .expect("content")..];
        assert!(
            content[..content.find('>').unwrap()].contains("hidden"),
            "{content}"
        );
        assert!(
            content[..content.find('>').unwrap()].contains("aria-busy=\"false\""),
            "{content}"
        );
        // The meta line carries provider, version, time and audience.
        assert!(
            html.contains("tracer_owner · Version 1 · 1970-01-01 00:00:00 UTC · Topic members"),
            "{html}"
        );
    }

    fn actionable(id: u128, title: &str) -> MaterialWire {
        let mut material = fixtures::material(id, title, 1);
        material.can_revise = true;
        material.can_withdraw = true;
        material
    }

    /// The four per-material controls carry the visible label first, then the
    /// title, as their accessible name; the visible text is unchanged.
    #[test]
    fn the_materials_list_glosses_the_material_version_once_above_the_cards() {
        let html = render(vec![actionable(1, "Alpha"), actionable(2, "Beta")]);
        assert_eq!(html.matches("data-gloss=\"material\"").count(), 1, "{html}");
        assert!(
            html.find("data-gloss=\"material\"").unwrap() < html.find("<article").unwrap(),
            "{html}"
        );
        assert!(!render(Vec::new()).contains("data-gloss"));
    }

    #[test]
    fn per_material_actions_are_named_by_their_material() {
        let html = render(vec![actionable(1, "Alpha"), actionable(2, "Beta")]);
        for (n, title) in [(1, "Alpha"), (2, "Beta")] {
            let record = record(&html, n);
            for name in [
                "Open material",
                "Register a new version",
                "Withdraw this material",
                "Reason for new version",
            ] {
                assert!(
                    record.contains(&format!("aria-label=\"{name}: {title}\"")),
                    "{name}: {title}: {record}"
                );
            }
            let other = if title == "Alpha" { "Beta" } else { "Alpha" };
            assert!(!record.contains(&format!(": {other}\"")), "{record}");
            // The visible labels stay as they are.
            assert!(record.contains(">Open material</button>"), "{record}");
            assert!(
                record.contains(">Register a new version</button>"),
                "{record}"
            );
            assert!(
                record.contains(">Withdraw this material</button>"),
                "{record}"
            );
            assert!(
                record.contains(">Reason for new version</label>"),
                "{record}"
            );
            // The names that are not part of this change stay the same.
            assert!(
                !record.contains(&format!("aria-label=\"Share: {title}")),
                "{record}"
            );
        }
    }

    #[test]
    fn same_titled_visible_materials_are_told_apart_by_their_position() {
        let html = render(vec![
            actionable(1, "Spec"),
            actionable(2, "Spec"),
            actionable(3, "Other"),
        ]);
        let (first, second, other) = (record(&html, 1), record(&html, 2), record(&html, 3));
        for name in [
            "Open material",
            "Register a new version",
            "Withdraw this material",
            "Reason for new version",
        ] {
            assert!(
                first.contains(&format!("aria-label=\"{name}: Spec (1 of 2)\"")),
                "{name}: {first}"
            );
            assert!(
                second.contains(&format!("aria-label=\"{name}: Spec (2 of 2)\"")),
                "{name}: {second}"
            );
            assert!(
                other.contains(&format!("aria-label=\"{name}: Other\"")),
                "{name}: {other}"
            );
        }
        assert!(!other.contains("of 2"), "{other}");
    }

    /// A title the viewer cannot see is not in the data, so it appears in no
    /// text, attribute or name, and it never makes a visible title a duplicate.
    #[test]
    fn a_title_the_viewer_cannot_see_is_absent_and_adds_no_suffix() {
        let html = render(vec![actionable(1, "Spec")]);
        assert!(!html.contains("Secret spec"), "{html}");
        let only = record(&html, 1);
        assert!(
            only.contains("aria-label=\"Open material: Spec\""),
            "{only}"
        );
        assert!(!only.contains("1 of"), "{only}");
        assert_eq!(
            duplicate_positions(&[
                fixtures::material(1, "Spec", 1),
                fixtures::material(2, "Other", 1),
                fixtures::material(3, "Spec", 1),
                fixtures::material(4, "spec", 1),
            ]),
            vec![Some((1, 2)), None, Some((2, 2)), None]
        );
    }

    #[test]
    fn a_viewer_without_permission_gets_no_version_or_withdraw_control() {
        let html = render(vec![fixtures::material(1, "Alpha", 1)]);
        assert!(
            html.contains("aria-label=\"Open material: Alpha\""),
            "{html}"
        );
        assert!(!html.contains("Register a new version: Alpha"), "{html}");
        assert!(!html.contains("Withdraw this material: Alpha"), "{html}");
    }

    #[test]
    fn per_material_action_names_are_korean_in_korean() {
        let mut data = fixtures::topic_data(vec![]);
        data.materials = vec![actionable(1, "Spec"), actionable(2, "Spec")];
        let html = render_in(data, UiLocale::Ko, true);
        let first = record(&html, 1);
        for name in [
            "자료 열기",
            "새 버전 등록하기",
            "이 자료 철회하기",
            "새 버전의 이유",
        ] {
            assert!(
                first.contains(&format!("aria-label=\"{name}: Spec (1/2)\"")),
                "{name}: {first}"
            );
            assert!(first.contains(&format!(">{name}<")), "{name}: {first}");
        }
        assert!(
            record(&html, 2).contains("aria-label=\"자료 열기: Spec (2/2)\""),
            "{html}"
        );
    }

    const NEWER_SHA: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const OBSERVED_AT: i64 = 1_700_000_000_000_000;

    fn newer_wire() -> NewerOnlineVersionWire {
        NewerOnlineVersionWire {
            observed_at_micros: OBSERVED_AT,
            version_kind: "ETag".into(),
            version: 1,
            revision: "v2-tag".into(),
            sha256: NEWER_SHA.into(),
            commit: None,
        }
    }

    fn refreshable(newer: Option<NewerOnlineVersionWire>) -> MaterialWire {
        let wire = OnlineMaterialWire {
            can_refresh: true,
            newer,
            ..online(None, false)
        };
        MaterialWire {
            source_revision: "v1-tag".into(),
            can_withdraw: true,
            can_report_access_lost: true,
            can_request_deletion: false,
            ..online_record(wire, vec![version(1, None)])
        }
    }

    #[test]
    fn the_registrant_refreshes_and_reviews_the_newer_version_before_adopting_it() {
        let en = Text::new(UiLocale::En);
        let html = render(vec![refreshable(Some(newer_wire()))]);
        let shown = record(&html, 7);
        assert_in_order(
            &shown,
            &[
                ">Refresh from source<",
                "data-component=\"newer-version\"",
                "Newer version at the source",
                &format!(
                    "Found at the source on {}. The topic still uses version 1.",
                    utc(OBSERVED_AT, &en)
                ),
                "Version in use: v1-tag",
                "Latest at the source: v2-tag · SHA-256 bbbbbbbbbbbb…",
                "Show the newer version",
                "Open this material to read the newer version here.",
                ">Compare with the newer version<",
                ">Adopt this version<",
            ],
        );
        // The section is a named group, and the full digest is on hover.
        assert!(shown.contains("role=\"group\""), "{shown}");
        assert!(shown.contains(&format!("title=\"{NEWER_SHA}\"")), "{shown}");
        // Counter-case: nothing newer was found, so only the refresh is offered.
        let html = render(vec![refreshable(None)]);
        let shown = record(&html, 7);
        assert!(shown.contains(">Refresh from source<"), "{shown}");
        assert!(!shown.contains("newer-version"), "{shown}");
        assert!(!shown.contains("Adopt this version"), "{shown}");
        assert!(!shown.contains("Compare with the newer version"), "{shown}");
    }

    #[test]
    fn a_git_document_shows_its_reviewed_and_latest_commits_to_its_registrant() {
        const LATEST: &str = "fedcba9876543210fedcba9876543210fedcba98";
        let en = Text::new(UiLocale::En);
        let git_newer = || NewerOnlineVersionWire {
            commit: Some(ideapot_wire::connector::GitCommitWire {
                sha: LATEST.into(),
                committed_at_micros: OBSERVED_AT,
            }),
            ..newer_wire()
        };
        let tracked = |newer: Option<NewerOnlineVersionWire>, git| {
            let mut material = refreshable(newer);
            material.online.as_mut().unwrap().git = Some(git);
            material
        };
        let html = render(vec![tracked(Some(git_newer()), registrant_git())]);
        let shown = record(&html, 7);
        assert_in_order(
            &shown,
            &[
                "data-component=\"newer-version\"",
                &format!(
                    "Reviewed version: commit 0123456789ab · committed {}",
                    utc(1_700_000_000_000_000, &en)
                ),
                &format!(
                    "Latest at the source: commit fedcba987654 · committed {} · found {}",
                    utc(OBSERVED_AT, &en),
                    utc(OBSERVED_AT, &en)
                ),
                "Only commits that changed this document count as newer.",
                "Show the newer version",
                ">Adopt this version<",
            ],
        );
        // The full commits are on hover; the generic marker lines are replaced.
        assert!(shown.contains(&format!("title=\"{LATEST}\"")), "{shown}");
        assert!(
            shown.contains(&format!("title=\"{GIT_COMMIT}\"")),
            "{shown}"
        );
        assert!(!shown.contains("Version in use:"), "{shown}");
        assert!(!shown.contains("Reviewed version unavailable"), "{shown}");
        assert!(shown.contains(">Refresh from source<"), "{shown}");

        // The reviewed commit left the branch: a newer text also shows the
        // line, an unchanged text says the branch has the same text.
        let gone = ideapot_wire::connector::GitMaterialWire {
            reviewed_at_source: Some(ideapot_wire::connector::ReviewedAtSourceWire::Unavailable),
            ..registrant_git()
        };
        let both = record(&render(vec![tracked(Some(git_newer()), gone.clone())]), 7);
        assert!(
            both.contains("Reviewed version unavailable at the source"),
            "{both}"
        );
        assert!(!both.contains("still has the same text"), "{both}");
        assert!(both.contains(">Adopt this version<"), "{both}");
        let status_only = record(&render(vec![tracked(None, gone.clone())]), 7);
        for text in [
            "Reviewed version unavailable at the source",
            "The stored copy, the version in use and its citations are unchanged.",
            "The tracked branch still has the same text.",
            ">Refresh from source<",
        ] {
            assert!(status_only.contains(text), "{text}: {status_only}");
        }
        assert!(!status_only.contains("newer-version"), "{status_only}");
        assert!(!status_only.contains("still adopt"), "{status_only}");
        let korean = render_material(tracked(None, gone), UiLocale::Ko);
        assert!(
            korean.contains("원본에서 검토한 버전을 찾을 수 없습니다"),
            "{korean}"
        );
        assert!(!korean.contains("Reviewed version unavailable"), "{korean}");

        // A tag or a commit has nothing to refresh and says why.
        let mut fixed = tracked(
            None,
            ideapot_wire::connector::GitMaterialWire {
                ref_kind: ideapot_wire::connector::GitRefKindWire::Tag,
                reference: "v1".into(),
                tracked: false,
                ..registrant_git()
            },
        );
        fixed.online.as_mut().unwrap().can_refresh = false;
        let shown = record(&render(vec![fixed]), 7);
        assert!(!shown.contains("Refresh from source"), "{shown}");
        assert!(
            shown.contains("This document is pinned to a fixed revision and is not tracked."),
            "{shown}"
        );

        // A removed document's loss is the registrant's to explain, and a Git
        // document may have moved.
        let mut lost = tracked(None, registrant_git());
        lost.can_report_access_lost = false;
        let shown = record(&render(vec![lost]), 7);
        assert!(
            shown.contains(
                "If the document was moved or renamed, register it again from its new path."
            ),
            "{shown}"
        );

        // Another member sees none of it: no Git block, no commits, no state.
        let mut recipient = refreshable(None);
        recipient.online.as_mut().unwrap().can_refresh = false;
        let shown = record(&render(vec![recipient]), 7);
        for absent in [
            "Reviewed version",
            "Latest at the source: commit",
            "unavailable at the source",
            "pinned to a fixed revision",
            "moved or renamed",
        ] {
            assert!(!shown.contains(absent), "{absent}: {shown}");
        }
    }

    #[component]
    fn NewerText(body: Option<String>) -> Element {
        use_context_provider(|| UiLocale::En);
        use_context_provider(|| crate::live_updates::LiveState {
            notification: Signal::new(None),
            epoch: Signal::new(0),
            applied: Signal::new(None),
        });
        let data = fixtures::topic_data(vec![]);
        let frame = crate::test_support::provide_frame(&data);
        crate::online_material::use_online_material(data.topic_id, 0, frame.workbench_revision);
        rsx! {
            NewerVersion {
                material_id: Uuid::from_u128(7),
                version: 1,
                in_use: "v1-tag".to_owned(),
                newer: newer_wire(),
                reviewed: body.is_some(),
                body,
                adoptable: true,
                comparable: true,
                git: None,
            }
        }
    }

    fn render_newer(body: Option<&str>) -> String {
        let mut vdom = VirtualDom::new_with_props(
            NewerText,
            NewerTextProps {
                body: body.map(Into::into),
            },
        );
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn the_newer_text_is_shown_as_written_and_never_rendered() {
        let html = render_newer(Some("# Title\n<b>bold</b>"));
        assert!(
            html.contains("<pre class=\"source-record__body\">"),
            "{html}"
        );
        assert!(
            html.contains("# Title\n&#60;b&#62;bold&#60;/b&#62;"),
            "{html}"
        );
        assert!(!html.contains("<h1"), "{html}");
        assert!(!html.contains("<b>"), "{html}");
        assert!(
            !html.contains("Open this material to read the newer version here."),
            "{html}"
        );
        // The text is inside the disclosure that the summary names.
        assert_in_order(&html, &["<details", "Show the newer version", "<pre"]);
        // Not opened yet: the way to read it, and no empty block.
        let html = render_newer(None);
        assert!(!html.contains("<pre"), "{html}");
        assert!(
            html.contains("Open this material to read the newer version here."),
            "{html}"
        );
    }

    #[test]
    fn a_recipient_sees_only_the_restoration_line_and_no_refresh_surface() {
        let en = Text::new(UiLocale::En);
        let wire = OnlineMaterialWire {
            access_restored: vec![ChangeReasonWire {
                reason: ideapot_wire::connector::ONLINE_ACCESS_RESTORED_LINE.into(),
                changed_by: "mina".into(),
                changed_at_micros: OBSERVED_AT,
            }],
            ..online(None, false)
        };
        let recipient = MaterialWire {
            can_withdraw: false,
            can_report_access_lost: true,
            can_request_deletion: false,
            ..online_record(wire, vec![version(1, None)])
        };
        let html = render(vec![recipient]);
        let record = record(&html, 7);
        assert!(
            record.contains(&format!(
                "Original location available again (confirmed by mina on {}).",
                utc(OBSERVED_AT, &en)
            )),
            "{record}"
        );
        for absent in [
            "Refresh from source",
            "newer-version",
            "Adopt this version",
            "you can withdraw this material",
        ] {
            assert!(!record.contains(absent), "{absent}: {record}");
        }
        // Counter-case: without a restoration the line is not drawn.
        let html = render(vec![MaterialWire {
            can_withdraw: false,
            can_report_access_lost: true,
            can_request_deletion: false,
            ..online_record(online(None, false), vec![version(1, None)])
        }]);
        assert!(!html.contains("available again"), "{html}");
    }

    #[test]
    fn the_withdraw_hint_belongs_to_the_registrant_whose_own_loss_is_open() {
        let lost = |can_withdraw: bool, can_report: bool| {
            let mut material = MaterialWire {
                can_withdraw,
                can_report_access_lost: can_report,
                can_request_deletion: false,
                ..online_record(online(None, false), vec![version(1, None)])
            };
            material.access_losses = vec![ChangeReasonWire {
                reason: ideapot_wire::connector::ONLINE_ACCESS_LOST_REASON.into(),
                changed_by: "mina".into(),
                changed_at_micros: OBSERVED_AT,
            }];
            record(&render(vec![material]), 7)
        };
        let hint = "If the document was removed at its source, you can withdraw this material.";
        // The registrant recorded the loss (the refresh did): the hint.
        assert!(lost(true, false).contains(hint));
        // The registrant has not recorded one (a recipient's report is open),
        // or the viewer is not the registrant: no hint.
        assert!(!lost(true, true).contains(hint));
        assert!(!lost(false, false).contains(hint));
    }

    #[test]
    fn the_refresh_surface_is_korean_in_korean() {
        let mut data = fixtures::topic_data(vec![]);
        data.materials = vec![refreshable(Some(newer_wire()))];
        let html = render_in(data, UiLocale::Ko, true);
        for text in [
            "원본에서 새로고침",
            "원본의 새 버전",
            "새 버전 보기",
            "이 버전 채택",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        for english in [
            "Refresh from source",
            "Newer version at the source",
            "Adopt this version",
        ] {
            assert!(!html.contains(english), "{english}: {html}");
        }
    }

    #[derive(Clone, Copy)]
    struct OnlineProbe {
        held: Signal<Option<(crate::online_material::OnlineMaterial, Signal<u64>)>>,
        reload: Signal<u64>,
    }

    /// The page's online commands with their feedback drawn, and a reload
    /// generation the test can move.
    #[component]
    fn OnlineCommands() -> Element {
        let probe = use_context::<OnlineProbe>();
        use_context_provider(|| crate::live_updates::LiveState {
            notification: Signal::new(None),
            epoch: Signal::new(0),
            applied: Signal::new(None),
        });
        let data = fixtures::topic_data(vec![]);
        let frame = crate::test_support::provide_frame(&data);
        let online = crate::online_material::use_online_material(
            data.topic_id,
            (probe.reload)(),
            frame.workbench_revision,
        );
        use_hook(|| {
            let mut held = probe.held;
            held.set(Some((online, frame.workbench_revision)));
        });
        rsx! {
            RefreshFeedback {}
            AdoptFeedback {}
        }
    }

    fn online_commands() -> (
        VirtualDom,
        OnlineProbe,
        crate::online_material::OnlineMaterial,
        Signal<u64>,
    ) {
        let mut dom = VirtualDom::new(OnlineCommands);
        let probe = dom.in_scope(ScopeId::ROOT, || OnlineProbe {
            held: Signal::new(None),
            reload: Signal::new(0),
        });
        dom.provide_root_context(probe);
        dom.rebuild_in_place();
        settle(&mut dom);
        let (online, revision) = dom
            .in_runtime(|| (probe.held)())
            .expect("the harness set the state");
        (dom, probe, online, revision)
    }

    #[test]
    fn a_refresh_is_told_by_its_outcome_in_the_catalog_sentences() {
        use ideapot_wire::connector::{
            online_could_not_refresh, online_newer_found, RefreshOnlineMaterialWire,
            RefreshOnlineOutcomeWire as Outcome,
        };
        let (mut dom, _probe, online, revision) = online_commands();
        let answer = |outcome, newer, reason: Option<&str>, cursor: Option<&str>| {
            RefreshOnlineMaterialWire {
                outcome,
                newer,
                version: 3,
                reason: reason.map(Into::into),
                cursor: cursor.map(Into::into),
            }
        };
        let told = |dom: &mut VirtualDom, answer: RefreshOnlineMaterialWire| {
            dom.in_runtime(|| {
                crate::online_material::told_refresh(
                    online.refresh,
                    online.shown,
                    revision,
                    crate::i18n::Text::english(),
                    answer,
                );
            });
            settle(dom);
            dom.in_runtime(|| {
                online
                    .refresh
                    .outcome
                    .peek()
                    .as_ref()
                    .map(|said| (said.success, said.text.clone()))
            })
        };
        let reads = |dom: &mut VirtualDom| dom.in_runtime(|| *revision.peek());
        for (outcome, text) in [
            (
                Outcome::UpToDate,
                ideapot_wire::connector::ONLINE_REFRESH_UP_TO_DATE.to_owned(),
            ),
            (
                Outcome::StillNewer,
                ideapot_wire::connector::ONLINE_REFRESH_STILL_NEWER.to_owned(),
            ),
            (
                Outcome::StillUnavailable,
                ideapot_wire::connector::ONLINE_REFRESH_STILL_UNAVAILABLE.to_owned(),
            ),
            (
                Outcome::StillReviewedUnavailable,
                "The reviewed version is still unavailable at the source. Nothing was changed."
                    .to_owned(),
            ),
        ] {
            let before = reads(&mut dom);
            assert_eq!(
                told(&mut dom, answer(outcome, false, None, None)),
                Some((true, text))
            );
            assert_eq!(reads(&mut dom), before, "nothing was written");
        }
        // What wrote something reads the records again.
        for (outcome, newer, text) in [
            (Outcome::NewerVersion, true, online_newer_found(3)),
            (
                Outcome::AccessLost,
                false,
                ideapot_wire::connector::ONLINE_REFRESH_ACCESS_LOST.to_owned(),
            ),
            (
                Outcome::AccessRestored,
                false,
                ideapot_wire::connector::ONLINE_REFRESH_ACCESS_RESTORED.to_owned(),
            ),
            (
                Outcome::AccessRestored,
                true,
                format!(
                    "{} {}",
                    ideapot_wire::connector::ONLINE_REFRESH_ACCESS_RESTORED,
                    online_newer_found(3)
                ),
            ),
            (
                Outcome::ReviewedUnavailable,
                false,
                "The reviewed version is no longer available at the source. The stored copy and the version this topic uses were not changed.".to_owned(),
            ),
            (
                Outcome::ReviewedUnavailable,
                true,
                format!(
                    "The reviewed version is no longer available at the source. The stored copy and the version this topic uses were not changed. {}",
                    online_newer_found(3)
                ),
            ),
            (
                Outcome::ReviewedAvailable,
                false,
                "The reviewed version is available at the source again. Nothing else was changed.".to_owned(),
            ),
        ] {
            let before = reads(&mut dom);
            assert_eq!(
                told(&mut dom, answer(outcome, newer, None, Some("cursor"))),
                Some((true, text))
            );
            assert_eq!(reads(&mut dom), before + 1);
        }
        // No verdict is a failure line with the closed reason.
        assert_eq!(
            told(
                &mut dom,
                answer(
                    Outcome::Unchanged,
                    false,
                    Some("The source is unavailable"),
                    None
                )
            ),
            Some((false, online_could_not_refresh("The source is unavailable")))
        );
        // A verdict confirmed while the section is away is told no sentence,
        // but the records still read again; a failure is told whatever the screen.
        dom.in_runtime(|| {
            let mut shown = online.shown;
            shown.set(false);
            let mut outcome = online.refresh.outcome;
            outcome.set(None);
        });
        let before = reads(&mut dom);
        assert_eq!(
            told(
                &mut dom,
                answer(Outcome::NewerVersion, true, None, Some("cursor"))
            ),
            None
        );
        assert_eq!(reads(&mut dom), before + 1);
        assert_eq!(
            told(
                &mut dom,
                answer(
                    Outcome::Unchanged,
                    false,
                    Some("The source is unavailable"),
                    None
                )
            ),
            Some((false, online_could_not_refresh("The source is unavailable")))
        );
    }

    #[test]
    fn an_adoption_is_told_and_always_reads_the_records_again() {
        let (mut dom, _probe, online, revision) = online_commands();
        let adopted = |dom: &mut VirtualDom| {
            dom.in_runtime(|| {
                crate::online_material::told_adopt(
                    online.adopt,
                    online.shown,
                    revision,
                    crate::i18n::Text::english(),
                    ideapot_wire::connector::AdoptOnlineVersionWire {
                        version: 2,
                        cursor: "cursor".into(),
                    },
                );
            });
            settle(dom);
            dom.in_runtime(|| {
                online
                    .adopt
                    .outcome
                    .peek()
                    .as_ref()
                    .map(|said| (said.success, said.text.clone()))
            })
        };
        let before = dom.in_runtime(|| *revision.peek());
        assert_eq!(
            adopted(&mut dom),
            Some((true, ideapot_wire::connector::online_adopted(2)))
        );
        assert!(dioxus_ssr::render(&dom).contains("Adopted as version 2."));
        assert_eq!(dom.in_runtime(|| *revision.peek()), before + 1);
        // Away: no sentence, same read.
        dom.in_runtime(|| {
            let mut shown = online.shown;
            shown.set(false);
            let mut outcome = online.adopt.outcome;
            outcome.set(None);
        });
        assert_eq!(adopted(&mut dom), None);
        assert_eq!(dom.in_runtime(|| *revision.peek()), before + 2);
    }

    #[test]
    fn an_unconfirmed_adoption_keeps_its_request_through_live_reads_and_reloads() {
        use crate::command::Failure;
        let (mut dom, probe, online, _revision) = online_commands();
        let request = ideapot_wire::connector::AdoptOnlineVersionRequestWire {
            topic_id: Uuid::from_u128(7),
            command_id: Uuid::from_u128(9),
            material_id: Uuid::from_u128(7),
            expected_version: 1,
            sha256: NEWER_SHA.into(),
        };
        let kept = dom.in_runtime(|| {
            let mut retry = online.adopt.retry;
            let sent = retry.write().submit(0, |_| request.clone());
            retry.write().failed(&Failure::Unknown);
            sent
        });
        settle(&mut dom);
        let reload = |dom: &mut VirtualDom| {
            dom.in_runtime(|| {
                let mut reload = probe.reload;
                reload += 1;
            });
            settle(dom);
        };
        let retained = |dom: &mut VirtualDom| {
            dom.in_runtime(|| {
                let retry = online.adopt.retry.peek();
                (retry.request.clone(), retry.unknown)
            })
        };
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains("Retry adopting the newer version"), "{html}");
        assert!(
            html.contains("Outcome unknown: the newer version may have been adopted."),
            "{html}"
        );
        // Explicit reloads, one after the other, do not touch it.
        reload(&mut dom);
        reload(&mut dom);
        assert_eq!(retained(&mut dom), (kept.clone(), true));
        assert!(dioxus_ssr::render(&dom).contains("id=\"online-adopt-recovery\""));
        // Only a confirmed conflict is forgotten by a reload.
        dom.in_runtime(|| {
            let mut retry = online.adopt.retry;
            retry.write().failed(&Failure::Conflict);
        });
        reload(&mut dom);
        assert_eq!(retained(&mut dom), (None, false));
        assert!(!dioxus_ssr::render(&dom).contains("online-adopt-recovery"));
    }

    #[test]
    fn each_unknown_online_command_has_its_own_confirmation() {
        use crate::command::Failure;
        let (mut dom, _probe, online, _revision) = online_commands();
        let html = dioxus_ssr::render(&dom);
        assert!(!html.contains("online-refresh-recovery"), "{html}");
        assert!(!html.contains("online-adopt-recovery"), "{html}");
        dom.in_runtime(|| {
            let mut retry = online.refresh.retry;
            retry.write().submit(0, |_| {
                ideapot_wire::connector::RefreshOnlineMaterialRequestWire {
                    topic_id: Uuid::from_u128(7),
                    command_id: Uuid::from_u128(9),
                    material_id: Uuid::from_u128(7),
                    expected_version: 1,
                }
            });
            retry.write().failed(&Failure::Unknown);
        });
        settle(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert_eq!(
            html.matches("id=\"online-refresh-recovery\"").count(),
            1,
            "{html}"
        );
        assert!(!html.contains("online-adopt-recovery"), "{html}");
        assert!(
            html.contains("Retry refreshing the online material"),
            "{html}"
        );
        assert!(
            html.contains("Outcome unknown: the refresh may have been recorded."),
            "{html}"
        );
        assert!(
            html.contains("aria-describedby=\"online-refresh-recovery-reason\""),
            "{html}"
        );
    }

    fn adopt_button(html: &str) -> String {
        let start = html
            .find("id=\"material-000000000007-adopt\"")
            .expect("the adopt button");
        let rest = &html[start..];
        rest[..rest.find("</button>").expect("end")].to_owned()
    }

    #[test]
    fn adopting_waits_for_the_text_the_registrant_was_shown() {
        // The reviewed text is on the screen: the adoption is offered.
        let shown = adopt_button(&render_newer(Some("# Newer")));
        assert!(!shown.contains("aria-disabled"), "{shown}");
        // Not read yet: the button is there but does nothing.
        let unread = adopt_button(&render_newer(None));
        assert!(unread.contains("aria-disabled=\"true\""), "{unread}");
    }

    #[test]
    fn the_detail_counts_as_reviewed_only_for_the_digest_the_list_shows() {
        let listed = refreshable(Some(newer_wire()));
        let detail =
            |newer: Option<NewerOnlineVersionWire>, body: Option<&str>| MaterialDetailWire {
                material: refreshable(newer),
                body: "current".into(),
                newer_body: body.map(Into::into),
            };
        let reviewed = |detail: Option<&MaterialDetailWire>| reviewed_newer_body(&listed, detail);
        assert_eq!(
            reviewed(Some(&detail(Some(newer_wire()), Some("B")))),
            Some("B".into())
        );
        // A second observation replaced the text the detail was read for.
        let replaced = NewerOnlineVersionWire {
            sha256: "c".repeat(64),
            ..newer_wire()
        };
        assert_eq!(reviewed(Some(&detail(Some(replaced), Some("C")))), None);
        assert_eq!(reviewed(Some(&detail(None, None))), None);
        assert_eq!(reviewed(None), None);
        // Nothing newer is listed: nothing is reviewed.
        assert_eq!(
            reviewed_newer_body(
                &refreshable(None),
                Some(&detail(Some(newer_wire()), Some("B")))
            ),
            None
        );
    }

    #[test]
    fn a_withdrawn_or_scope_revoked_material_tells_the_observation_but_offers_no_adoption() {
        let ineligible = |scope_revoked: bool| {
            let wire = OnlineMaterialWire {
                can_refresh: false,
                scope_revoked,
                newer: Some(newer_wire()),
                ..online(None, false)
            };
            MaterialWire {
                can_withdraw: false,
                ..online_record(wire, vec![version(1, None)])
            }
        };
        for scope_revoked in [false, true] {
            let html = render(vec![ineligible(scope_revoked)]);
            let shown = record(&html, 7);
            assert!(shown.contains("Newer version at the source"), "{shown}");
            assert!(shown.contains("Latest at the source: v2-tag"), "{shown}");
            assert!(!shown.contains("Adopt this version"), "{shown}");
            assert!(!shown.contains("Refresh from source"), "{shown}");
        }
        // Positive control: the registrant of a live, in-scope material is offered both.
        let html = render(vec![refreshable(Some(newer_wire()))]);
        assert!(html.contains("Adopt this version"), "{html}");
    }

    /// The page with two refreshable materials whose first one's refresh and
    /// adoption are in flight.
    #[component]
    fn Busy(adopting: bool) -> Element {
        use_context_provider(|| crate::live_updates::LiveState {
            notification: Signal::new(None),
            epoch: Signal::new(0),
            applied: Signal::new(None),
        });
        let first = refreshable(Some(newer_wire()));
        let second = MaterialWire {
            material_id: Uuid::from_u128(8),
            ..refreshable(Some(newer_wire()))
        };
        let mut data = fixtures::topic_data(vec![]);
        data.materials = vec![first.clone(), second];
        let frame = crate::test_support::provide_frame(&data);
        let online =
            crate::online_material::use_online_material(data.topic_id, 0, frame.workbench_revision);
        use_hook(|| {
            if adopting {
                let mut retry = online.adopt.retry;
                retry.write().submit(0, |_| {
                    ideapot_wire::connector::AdoptOnlineVersionRequestWire {
                        topic_id: data.topic_id,
                        command_id: Uuid::from_u128(5),
                        material_id: first.material_id,
                        expected_version: 1,
                        sha256: NEWER_SHA.into(),
                    }
                });
            } else {
                let mut retry = online.refresh.retry;
                retry.write().submit(0, |_| {
                    ideapot_wire::connector::RefreshOnlineMaterialRequestWire {
                        topic_id: data.topic_id,
                        command_id: Uuid::from_u128(5),
                        material_id: first.material_id,
                        expected_version: 1,
                    }
                });
            }
        });
        rsx! {
            MaterialsSection { data: Rc::new(data.clone()), reload: 0, onshare: |_| {}, show_list: true }
        }
    }

    #[test]
    fn only_the_material_being_refreshed_or_adopted_says_so() {
        let page = |adopting: bool| {
            let mut vdom = VirtualDom::new_with_props(Busy, BusyProps { adopting });
            vdom.rebuild_in_place();
            dioxus_ssr::render(&vdom)
        };
        let html = page(false);
        assert_eq!(html.matches("Checking the source…").count(), 1, "{html}");
        assert!(record(&html, 7).contains("Checking the source…"), "{html}");
        assert!(record(&html, 8).contains(">Refresh from source<"), "{html}");
        assert!(!record(&html, 8).contains("aria-busy=\"true\""), "{html}");
        let html = page(true);
        assert_eq!(html.matches("Adopting…").count(), 1, "{html}");
        assert!(record(&html, 7).contains("Adopting…"), "{html}");
        assert!(record(&html, 8).contains(">Adopt this version<"), "{html}");
        assert!(!record(&html, 8).contains("aria-busy=\"true\""), "{html}");
    }

    #[test]
    fn an_adoption_clears_only_the_refresh_verdict_of_its_material() {
        use crate::command::Failure;
        let (mut dom, _probe, online, _revision) = online_commands();
        let (adopted, other) = (Uuid::from_u128(7), Uuid::from_u128(8));
        let told = |dom: &mut VirtualDom, material: Uuid| {
            dom.in_runtime(|| {
                online
                    .refresh
                    .report(true, "A newer version was found.".into());
                let mut of = online.verdict_of;
                of.set(Some(material));
            });
        };
        let said =
            |dom: &mut VirtualDom| dom.in_runtime(|| online.refresh.outcome.peek().is_some());
        told(&mut dom, other);
        dom.in_runtime(|| {
            crate::online_material::supersede_refresh_verdict(
                online.refresh,
                online.verdict_of,
                adopted,
            )
        });
        assert!(said(&mut dom), "another material's verdict stays");
        told(&mut dom, adopted);
        dom.in_runtime(|| {
            crate::online_material::supersede_refresh_verdict(
                online.refresh,
                online.verdict_of,
                adopted,
            )
        });
        assert!(!said(&mut dom));
        // A refresh still waiting for its confirmation keeps its request and control.
        dom.in_runtime(|| {
            let mut retry = online.refresh.retry;
            retry.write().submit(0, |_| {
                ideapot_wire::connector::RefreshOnlineMaterialRequestWire {
                    topic_id: Uuid::from_u128(7),
                    command_id: Uuid::from_u128(9),
                    material_id: adopted,
                    expected_version: 1,
                }
            });
            retry.write().failed(&Failure::Unknown);
            let mut of = online.verdict_of;
            of.set(Some(adopted));
            crate::online_material::supersede_refresh_verdict(
                online.refresh,
                online.verdict_of,
                adopted,
            );
        });
        settle(&mut dom);
        assert!(dioxus_ssr::render(&dom).contains("id=\"online-refresh-recovery\""));
    }

    #[test]
    fn a_refusal_and_an_unknown_outcome_are_never_drawn_for_one_request() {
        use crate::command::Failure;
        let (mut dom, _probe, online, _revision) = online_commands();
        let request = || ideapot_wire::connector::RefreshOnlineMaterialRequestWire {
            topic_id: Uuid::from_u128(7),
            command_id: Uuid::from_u128(9),
            material_id: Uuid::from_u128(7),
            expected_version: 1,
        };
        let not_found = || {
            Err::<(), _>(crate::test_support::coded(
                ideapot_wire::MessageCodeWire::NotFound,
            ))
        };
        // A first send the server refuses: the refusal alone, and nothing to retry.
        dom.in_runtime(|| {
            let mut retry = online.refresh.retry;
            retry.write().submit(0, |_| request());
            assert!(crate::online_material::settle_online(online.refresh, not_found()).is_none());
        });
        settle(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert_eq!(
            html.matches("id=\"online-refresh-error\"").count(),
            1,
            "{html}"
        );
        assert!(!html.contains("online-refresh-recovery"), "{html}");
        assert!(!html.contains("Outcome unknown"), "{html}");
        assert_eq!(
            dom.in_runtime(|| online.refresh.retry.peek().request.clone()),
            None
        );
        // The answer to a request already unconfirmed may be a replay: the
        // unknown outcome and its recovery alone, not also a refusal line.
        dom.in_runtime(|| {
            let mut retry = online.refresh.retry;
            retry.write().submit(0, |_| request());
            retry.write().failed(&Failure::Unknown);
            assert!(retry.write().recover().is_some());
            assert!(crate::online_material::settle_online(online.refresh, not_found()).is_none());
        });
        settle(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert_eq!(
            html.matches("id=\"online-refresh-error\"").count(),
            1,
            "{html}"
        );
        assert_eq!(
            html.matches("id=\"online-refresh-recovery\"").count(),
            1,
            "{html}"
        );
        assert!(
            html.contains("Outcome unknown: the refresh may have been recorded."),
            "{html}"
        );
    }

    #[component]
    fn Remembered(digest: Option<String>) -> Element {
        use_context_provider(|| crate::live_updates::LiveState {
            notification: Signal::new(None),
            epoch: Signal::new(0),
            applied: Signal::new(None),
        });
        let mut data = fixtures::topic_data(vec![]);
        data.materials = vec![refreshable(Some(newer_wire()))];
        let frame = crate::test_support::provide_frame(&data);
        let online =
            crate::online_material::use_online_material(data.topic_id, 0, frame.workbench_revision);
        use_hook(|| {
            if let Some(digest) = digest.clone() {
                let mut reviewed = online.reviewed;
                reviewed.write().insert(Uuid::from_u128(7), digest);
            }
        });
        rsx! {
            MaterialsSection { data: Rc::new(data.clone()), reload: 0, onshare: |_| {}, show_list: true }
        }
    }

    #[test]
    fn an_adoption_stays_offered_for_the_digest_already_reviewed_whatever_the_detail_does_next() {
        let page = |digest: Option<&str>| {
            let mut vdom = VirtualDom::new_with_props(
                Remembered,
                RememberedProps {
                    digest: digest.map(Into::into),
                },
            );
            vdom.rebuild_in_place();
            adopt_button(&dioxus_ssr::render(&vdom))
        };
        // The text of this digest was shown; the detail is closed or being read again.
        assert!(!page(Some(NEWER_SHA)).contains("aria-disabled"));
        // What was shown was another observation's text, or nothing.
        assert!(page(Some(&"c".repeat(64))).contains("aria-disabled=\"true\""));
        assert!(page(None).contains("aria-disabled=\"true\""));
    }
}
