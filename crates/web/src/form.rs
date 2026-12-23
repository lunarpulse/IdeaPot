//! Shared form behaviour (EXPERIENCE.md input and feedback conventions): every
//! problem of a submission at once in field order, the first one taking the
//! focus, how a submission's result is classified and worded, and the state of
//! an on-demand form that closes and points at what it recorded. The retained
//! request and its failure classes are `command.rs`'s (`Retry`, `failure`);
//! the controls are `controls.rs`'s. A surface's form names its fields and
//! rules; nothing here knows a surface.

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::future::Future;
use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::agreement::{AgreementActionWire, ReconsiderationStatusWire, TopicAgreementWire};
use ideapot_wire::artifact::{ArtifactStatusWire, ArtifactsWire};
use ideapot_wire::client_relay::ClientRelayWire;
use ideapot_wire::concept::{
    ConceptsWire, LinkTargetChoiceWire, LinkTargetKindWire, MeaningEndWire,
};
use ideapot_wire::delivery::HandoffCandidatesWire;
use ideapot_wire::execution::ExecutionsWire;
use ideapot_wire::impact::ImpactReviewWire;
use ideapot_wire::understanding::{TopicUnderstandingWire, UnderstandingActionWire};
use ideapot_wire::workbench::{
    MaterialAttachmentWire, TopicWorkbenchWire, WorkbenchActionWire, WorkbenchCommandWire,
};
use ideapot_wire::{
    AiSessionWire, ExpertRequestWire, IncomingExpertRequestWire, JobKindWire, MessageCodeWire,
    NotificationDeliveryWire, NotificationSettingsWire, ProgressStageWire, SharingPolicyWire,
};

use crate::command::{failure, Command, Edited, Failure, Retry};
use crate::context_header::{ContentView, TopicContext};
use crate::controls::{ActionControl, ActionKind, FeedbackMessage, Tone};
use crate::i18n::{use_text, Msg};
use crate::refusal::{topic_read_refusal, Refusal, Rejection};
use crate::upload::{upload_original, UploadFailure};
use crate::workbench::{relation_anchor, submit_workbench};

/// One problem of a form: the field it belongs to and its sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Issue<F> {
    pub(crate) field: F,
    pub(crate) message: Msg,
}

/// The problems of a form in field order. `F` is the form's field enum whose
/// declaration order is the screen order, so the order of the list never
/// depends on the order the rules ran in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Issues<F>(Vec<Issue<F>>);

impl<F> Default for Issues<F> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<F: Copy + Ord> Issues<F> {
    pub(crate) fn new(mut issues: Vec<Issue<F>>) -> Self {
        issues.sort_by_key(|issue| issue.field);
        Self(issues)
    }

    pub(crate) fn none() -> Self {
        Self(Vec::new())
    }

    /// The first problem on the screen: where the focus goes.
    pub(crate) fn first(&self) -> Option<&Issue<F>> {
        self.0.first()
    }

    pub(crate) fn message_of(&self, field: F) -> Option<&Msg> {
        self.0
            .iter()
            .find(|issue| issue.field == field)
            .map(|issue| &issue.message)
    }

    /// A corrected field has no problem any more.
    pub(crate) fn clear(&mut self, field: F) {
        self.0.retain(|issue| issue.field != field);
    }

    pub(crate) fn retain(&mut self, keep: impl Fn(&Issue<F>) -> bool) {
        self.0.retain(keep);
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    /// The problems as a list, for the tests that draw them.
    #[cfg(test)]
    pub(crate) fn into_vec(self) -> Vec<Issue<F>> {
        self.0
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// What the status line under a form says about the last submission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FormStatus {
    /// The client's check found this many problems; nothing was sent.
    Invalid(usize),
    /// The server refused it; the catalog words its code.
    Rejected(Rejection),
    /// The server refused it with a token the form says in the catalog's
    /// words (an S-12 sharing default denied to a member who is no
    /// designated sharing administrator).
    Refused(Msg),
    /// The topic or the target changed; an explicit reload discards the draft.
    Conflict,
    /// The server may or may not have recorded it.
    Unknown,
    /// The original could not be uploaded, so nothing was committed.
    UploadUnavailable,
    /// The input changed while an earlier submission is unconfirmed.
    UnconfirmedEdited,
    /// The topic can no longer be reached by this member.
    TopicUnavailable,
}

impl FormStatus {
    /// The status line's tone: an edit blocked by an unconfirmed submission is
    /// a warning, every other status an error.
    pub(crate) fn tone(&self) -> Tone {
        match self {
            FormStatus::UnconfirmedEdited => Tone::Warning,
            _ => Tone::Error,
        }
    }

    pub(crate) fn message(&self) -> Msg {
        match self {
            FormStatus::Invalid(count) => Msg::FormInvalid(*count),
            FormStatus::Rejected(rejection) => Msg::FormRejected(*rejection),
            FormStatus::Conflict => {
                Msg::FormRejected(Rejection::of(MessageCodeWire::ContextChanged))
            }
            FormStatus::Unknown => Msg::FormUnknown,
            FormStatus::UploadUnavailable => Msg::FormUploadUnavailable,
            FormStatus::UnconfirmedEdited => Msg::FormUnconfirmedEdited,
            FormStatus::Refused(message) => message.clone(),
            FormStatus::TopicUnavailable => Msg::FormTopicUnavailable,
        }
    }
}

/// How a failed submission is told: a coded refusal of the topic first (the
/// code, never the message text, decides), then `command::failure`.
pub(crate) fn classify(error: &ServerFnError) -> FormStatus {
    // Only a refusal that says the topic is unavailable is told so (an
    // unrecognized code is a generic refusal of the submission; reads that
    // protect content still drop it).
    if topic_read_refusal(error) == Some(Refusal::TopicUnavailable) {
        return FormStatus::TopicUnavailable;
    }
    match failure(error) {
        Failure::Unknown => FormStatus::Unknown,
        Failure::Conflict => FormStatus::Conflict,
        Failure::Rejected(rejection) => FormStatus::Rejected(rejection),
    }
}

/// The form's one status line: a polite or assertive feedback-message of the
/// last submission, absent when there is nothing to say.
#[component]
pub(crate) fn FormStatusLine(id: String, status: Option<FormStatus>) -> Element {
    let t = use_text();
    let Some(status) = status else {
        return rsx! {};
    };
    rsx! {
        FeedbackMessage { id, tone: status.tone(), text: t.get(status.message()).into_owned() }
    }
}

/// The reads a confirmed record can be found in: the topic workbench for the
/// S-02 and S-05 records, the understanding and agreement reads for the S-07
/// and S-08 ones, the concepts read for the S-06 ones, the impact and
/// executions reads for the S-09 ones, the artifacts and handoff reads for
/// the S-10 ones, the client relay read for the S-11 ones and the sharing
/// policy and notification settings reads for the S-12 ones. A read that is
/// not there holds nothing.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LandingReads {
    pub(crate) workbench: Option<Rc<TopicWorkbenchWire>>,
    pub(crate) understanding: Option<Rc<TopicUnderstandingWire>>,
    pub(crate) agreement: Option<Rc<TopicAgreementWire>>,
    /// The private AI session read (a question, an insight or a summary, a
    /// breadth and depth check or the adoption of its key questions).
    pub(crate) session: Option<Rc<AiSessionWire>>,
    /// The owner's sent expert requests (a request just sent).
    pub(crate) sent: Option<Rc<Vec<ExpertRequestWire>>>,
    /// The expert requests addressed to the viewer (a response just given).
    pub(crate) incoming: Option<Rc<Vec<IncomingExpertRequestWire>>>,
    /// The concepts read (a concept, a meaning, a relation or a link).
    pub(crate) concepts: Option<Rc<ConceptsWire>>,
    /// The impact read (a participation objection raised or judged).
    pub(crate) impact: Option<Rc<ImpactReviewWire>>,
    /// The executions read (an execution registered, its progress, its
    /// completion or a judgment on it).
    pub(crate) executions: Option<Rc<ExecutionsWire>>,
    /// The artifacts read (a draft generated, updated or marked).
    pub(crate) artifacts: Option<Rc<ArtifactsWire>>,
    /// The handoff read (a delivery recorded on an export).
    pub(crate) handoff: Option<Rc<HandoffCandidatesWire>>,
    /// The client relay read (a question, a statement, a correction, a
    /// relay, a no response, a result relay or a client response).
    pub(crate) client_relay: Option<Rc<ClientRelayWire>>,
    /// The sharing policy read (a sharing default saved).
    pub(crate) sharing_policy: Option<Rc<SharingPolicyWire>>,
    /// The person's notification settings read (the settings saved).
    pub(crate) notifications: Option<NotificationSettingsWire>,
}

impl LandingReads {
    /// The workbench read alone (every S-02 and S-05 form).
    pub(crate) fn workbench(data: Rc<TopicWorkbenchWire>) -> Self {
        Self {
            workbench: Some(data),
            understanding: None,
            agreement: None,
            session: None,
            sent: None,
            incoming: None,
            concepts: None,
            impact: None,
            executions: None,
            artifacts: None,
            handoff: None,
            client_relay: None,
            sharing_policy: None,
            notifications: None,
        }
    }

    /// The newest topic version any of these reads is at: a read that holds a
    /// record the member just made is at least at the version that record
    /// left the topic in.
    pub(crate) fn topic_version(&self) -> Option<u64> {
        [
            self.workbench.as_ref().map(|read| read.topic_version),
            self.understanding.as_ref().map(|read| read.topic_version),
            self.agreement.as_ref().map(|read| read.topic_version),
            self.concepts.as_ref().map(|read| read.topic_version),
            self.impact.as_ref().map(|read| read.topic_version),
            self.executions.as_ref().map(|read| read.topic_version),
            self.artifacts.as_ref().map(|read| read.topic_version),
            self.handoff.as_ref().map(|read| read.topic_version),
            self.client_relay.as_ref().map(|read| read.topic_version),
        ]
        .into_iter()
        .flatten()
        .max()
    }
}

impl From<Rc<TopicWorkbenchWire>> for LandingReads {
    fn from(data: Rc<TopicWorkbenchWire>) -> Self {
        Self::workbench(data)
    }
}

/// What a confirmed record asks the focus to go to once the read that holds
/// it is on the screen. `past` is the version the record was at when the
/// form was drafted: the read holds the commit only when the record is newer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Landing {
    Claim {
        id: Uuid,
        past: Option<u64>,
    },
    Objection {
        id: Uuid,
        past: Option<u64>,
    },
    Invariant {
        id: Uuid,
        past: Option<u64>,
    },
    Purpose {
        past: u64,
    },
    Profile {
        past: u64,
    },
    Relation {
        from: Uuid,
        to: Uuid,
        kind: String,
    },
    Material {
        id: Uuid,
        past: Option<u64>,
    },
    MaterialWithdrawn {
        id: Uuid,
    },
    MaterialReported {
        id: Uuid,
    },
    /// A deletion request: the read holds it once the material is a progress
    /// row, and the focus goes to that row (the same `material-{id}`).
    MaterialDeletionRequested {
        id: Uuid,
    },
    /// A key question, an understanding check or a stance: the id the server
    /// answered with.
    KeyQuestion {
        id: Uuid,
    },
    Check {
        id: Uuid,
    },
    Stance {
        id: Uuid,
    },
    /// A question and its answer, an insight or a summary of the member's
    /// private AI session: the id the server answered with.
    Turn {
        id: Uuid,
    },
    Insight {
        id: Uuid,
    },
    Summary {
        id: Uuid,
    },
    /// An expert request the member sent (it is in the sent list), and the
    /// state line of a request addressed to the member once they responded.
    SentRequest {
        id: Uuid,
    },
    IncomingState {
        id: Uuid,
    },
    /// The same two lines once a withdrawal shows in the read: the owner's
    /// request withdrawn, the recipient's answer withdrawn.
    SentWithdrawn {
        id: Uuid,
    },
    IncomingWithdrawn {
        id: Uuid,
    },
    /// A breadth and depth check the member ran, and the line that says its
    /// key questions were added to the member's understanding check (`past`
    /// is the topic version of an earlier adoption of the same check).
    BreadthCheck {
        id: Uuid,
    },
    KeyQuestionsAdopted {
        check: Uuid,
        past: Option<u64>,
    },
    /// The decision wording: a first proposal (`past` is `None`) or a new
    /// version of the one at `past`.
    Wording {
        past: Option<u64>,
    },
    /// The member's own statement on the decision, as it was recorded: the
    /// reason tells it from an earlier statement of the same position.
    Statement {
        position: String,
        wording_version: u64,
        topic_version: u64,
        reason: String,
    },
    /// An S-06 concept, by its public number.
    Concept {
        concept: u64,
    },
    /// An S-06 meaning added or corrected: the read holds the commit once the
    /// meaning's current version is at least the confirmed one.
    Meaning {
        meaning: u64,
        version: u64,
    },
    /// An S-06 relation recorded or corrected, at least at the confirmed
    /// version; and one retracted.
    ConceptRelation {
        relation: u64,
        version: u64,
    },
    RelationRetracted {
        relation: u64,
    },
    /// An S-06 link just recorded: the receipt carries no link number (and
    /// nothing that orders a read against the commit: a link moves neither
    /// the topic version nor a number the read shows), so the read is
    /// searched for the link whose first version is the request's meaning
    /// end and target. `known` are the link numbers of the read the request
    /// was drafted against (none of them is the new link); a claim's handle
    /// is a number of the `target_snapshot` it came from (another snapshot
    /// may number the claims anew, so there it names nothing).
    LinkRecorded {
        meaning: MeaningEndWire,
        target: LinkTargetChoiceWire,
        target_snapshot: u64,
        known: Rc<[u64]>,
    },
    /// An S-06 link corrected (at least at the confirmed version) or
    /// retracted, by its number in the read.
    LinkChanged {
        link: u64,
        version: u64,
    },
    LinkRetracted {
        link: u64,
    },
    /// An S-09 participation objection raised or judged, by the number and
    /// version the server answered with (numbers are the topic's own and
    /// never renumbered by a read): the impact read holds the commit once
    /// the objection is there at least at that version.
    ScopeObjection {
        objection: u64,
        version: u64,
    },
    /// An S-09 execution registered, its progress or completion recorded or
    /// a judgment stated, by the number and version the server answered
    /// with: the executions read holds it at least at that version.
    Execution {
        number: u64,
        version: u64,
    },
    /// A confirmation that no change is needed: the open panel while the
    /// reconsideration stays open, else the decision's closed line (see
    /// [`Landing::resolve`]).
    NoChange {
        reconsideration: u64,
    },
    /// An S-10 draft generated or made by an update, by its kind's label
    /// and the version the server answered with (a draft's number is its
    /// kind's own, never renumbered by a read): the artifacts read holds it
    /// once that draft is there.
    ArtifactDraft {
        kind: String,
        version: u64,
    },
    /// An S-10 draft marked as an official artifact: the read holds it once
    /// that draft is there and marked.
    ArtifactMarked {
        kind: String,
        version: u64,
    },
    /// An S-10 delivery recorded on an export, by the export's number: the
    /// handoff read holds it once that export's row has a delivery.
    HandoffDelivered {
        export: u64,
    },
    /// An S-11 question, by the number the server answered with (numbers are
    /// the topic's own and never renumbered by a read).
    ClientQuestion {
        question: u64,
    },
    /// An S-11 client statement just recorded: an answer, an opinion or a
    /// later statement (a new statement of its own number).
    ClientStatement {
        statement: u64,
    },
    /// An S-11 statement corrected: the read holds it once the statement is
    /// at least at the corrected wording version.
    ClientCorrected {
        statement: u64,
        version: u64,
    },
    /// An S-11 relay of a question, a no response, a result relay and a
    /// client response, by their numbers.
    ClientRelayed {
        relay: u64,
    },
    ClientNoResponse {
        no_response: u64,
    },
    ClientResultRelay {
        result_relay: u64,
    },
    ClientReview {
        review: u64,
    },
    /// An S-12 sharing default saved (the save has no receipt: what was
    /// asked for): the policy read holds it once that scope's value is the
    /// saved audience.
    SettingsSharing {
        scope: SharingScopeKey,
        audience: String,
    },
    /// The person's S-12 notification settings saved: the settings read
    /// holds them once both categories are the saved ones.
    SettingsNotifications {
        expert_requests: NotificationDeliveryWire,
        changes_affecting_me: NotificationDeliveryWire,
    },
}

/// Which sharing default a save changed: the deployment's (`Workspace`) or
/// the topic's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SharingScopeKey {
    Workspace,
    Topic,
}

impl SharingScopeKey {
    /// The server's scope token of a save.
    pub(crate) fn token(self) -> &'static str {
        match self {
            SharingScopeKey::Workspace => crate::machine_text::SHARING_POLICY_SCOPE_WORKSPACE,
            SharingScopeKey::Topic => crate::machine_text::SHARING_POLICY_SCOPE_TOPIC,
        }
    }

    /// The value of this scope a policy read holds.
    pub(crate) fn value(self, policy: &SharingPolicyWire) -> Option<&str> {
        match self {
            SharingScopeKey::Workspace => policy.workspace_default.as_deref(),
            SharingScopeKey::Topic => policy.topic_default.as_deref(),
        }
    }
}

/// The random tail of a record's identifier: the 12 hex digits every name of
/// the record on the page is made of.
pub(crate) fn record_tail(id: &Uuid) -> String {
    format!("{:012x}", id.as_u128() & 0xffff_ffff_ffff)
}

/// The tail of a record's identifier given as text; text that is no
/// identifier (a fixture's `c1`) is its own tail.
pub(crate) fn record_tail_of(text: &str) -> String {
    Uuid::parse_str(text).map_or_else(|_| text.to_owned(), |id| record_tail(&id))
}

/// The element id of a record of a topic (an S-07 or workbench record, a
/// relation, a material, an expert request): the kind and the random tail of
/// its id. The record's own identifier is never in the page (AD-8): the
/// screens carry no identifier of a record, only this pseudonym, which the
/// landing, the links, the forms' bases and the choices' values compute the
/// same way from the id the server answered with. The two exceptions are the
/// topic's id and the original download's address (`materials::original_href`).
pub(crate) fn record_anchor(kind: &str, id: &Uuid) -> String {
    format!("{kind}-{}", record_tail(id))
}

/// The values a choice offers for records named `natural` in the order they
/// are offered: a name two offered records share (the tails of two ids are
/// 12 hex digits, so only a collision can make two the same) keeps its first
/// record and numbers the others (`-2`, `-3`), so no value stands for two
/// records and a selection always names the record it was made on. The
/// numbers are within the offered list only; nothing is stored under them.
pub(crate) fn distinct_values(natural: Vec<String>) -> Vec<String> {
    let mut seen: Vec<(String, usize)> = Vec::new();
    natural
        .into_iter()
        .map(
            |name| match seen.iter_mut().find(|(known, _)| *known == name) {
                Some((_, count)) => {
                    *count += 1;
                    format!("{name}-{count}")
                }
                None => {
                    seen.push((name.clone(), 1));
                    name
                }
            },
        )
        .collect()
}

/// [`record_anchor`] of an identifier given as text (a wire field that names
/// a record as text).
pub(crate) fn record_anchor_of(kind: &str, text: &str) -> String {
    format!("{kind}-{}", record_tail_of(text))
}

/// The key a form's state is kept under for a record named by its public
/// number (an S-06 concept, meaning, relation or link; an S-09 objection,
/// execution or reconsideration): the number as a uuid. The stores of forms
/// of different kinds never meet; the key is never drawn or sent.
pub(crate) fn number_key(number: u64) -> Uuid {
    Uuid::from_u128(u128::from(number))
}

/// Whether the id a read carries as text is this record's.
fn has_id(text: &str, id: &Uuid) -> bool {
    Uuid::parse_str(text).is_ok_and(|parsed| parsed == *id)
}

impl Landing {
    /// Whether the Official content view hides what the focus is to go to:
    /// the workbench records and the materials (their sections are not drawn
    /// there), not the S-07 and S-08 panels, which the view never hides, nor
    /// the S-06, S-09, S-10, S-11 and S-12 records (the concepts, impact,
    /// artifacts, client relay and settings screens have no content views;
    /// the decision's reconsideration panel is never hidden).
    pub(crate) fn hidden_by_official_view(&self) -> bool {
        match self {
            Landing::Claim { .. }
            | Landing::Objection { .. }
            | Landing::Invariant { .. }
            | Landing::Purpose { .. }
            | Landing::Profile { .. }
            | Landing::Relation { .. }
            | Landing::Material { .. }
            | Landing::MaterialWithdrawn { .. }
            | Landing::MaterialReported { .. }
            | Landing::MaterialDeletionRequested { .. } => true,
            Landing::KeyQuestion { .. }
            | Landing::Check { .. }
            | Landing::Stance { .. }
            | Landing::Wording { .. }
            | Landing::Statement { .. }
            | Landing::Turn { .. }
            | Landing::Insight { .. }
            | Landing::Summary { .. }
            | Landing::SentRequest { .. }
            | Landing::IncomingState { .. }
            | Landing::SentWithdrawn { .. }
            | Landing::IncomingWithdrawn { .. }
            | Landing::BreadthCheck { .. }
            | Landing::KeyQuestionsAdopted { .. }
            | Landing::Concept { .. }
            | Landing::Meaning { .. }
            | Landing::ConceptRelation { .. }
            | Landing::RelationRetracted { .. }
            | Landing::LinkRecorded { .. }
            | Landing::LinkChanged { .. }
            | Landing::LinkRetracted { .. }
            | Landing::ScopeObjection { .. }
            | Landing::Execution { .. }
            | Landing::NoChange { .. }
            | Landing::ArtifactDraft { .. }
            | Landing::ArtifactMarked { .. }
            | Landing::HandoffDelivered { .. }
            | Landing::ClientQuestion { .. }
            | Landing::ClientStatement { .. }
            | Landing::ClientCorrected { .. }
            | Landing::ClientRelayed { .. }
            | Landing::ClientNoResponse { .. }
            | Landing::ClientResultRelay { .. }
            | Landing::ClientReview { .. }
            | Landing::SettingsSharing { .. }
            | Landing::SettingsNotifications { .. } => false,
        }
    }

    /// Whether the focus waits for the Exploration view: only when the
    /// Official view is on and hides the landing.
    pub(crate) fn waits_for_exploration(&self, official: bool) -> bool {
        official && self.hidden_by_official_view()
    }

    /// The id of the element that takes the focus (for a recorded link, whose
    /// row the read decides, the list's, and for a confirmation that no change
    /// is needed the open panel's; see [`Landing::resolve`]).
    pub(crate) fn element_id(&self) -> String {
        match self {
            Landing::Claim { id, .. } => record_anchor("claim", id),
            Landing::Objection { id, .. } => record_anchor("objection", id),
            Landing::Invariant { id, .. } => record_anchor("invariant", id),
            Landing::Purpose { .. } => "context-purpose".to_owned(),
            Landing::Profile { .. } => "topic-profile".to_owned(),
            Landing::Relation { from, to, kind } => relation_anchor(kind, *from, *to),
            Landing::Material { id, .. }
            | Landing::MaterialWithdrawn { id }
            | Landing::MaterialReported { id }
            | Landing::MaterialDeletionRequested { id } => record_anchor("material", id),
            Landing::KeyQuestion { id } => record_anchor("key-question", id),
            Landing::Check { id } => record_anchor("check", id),
            Landing::Stance { id } => record_anchor("stance", id),
            Landing::Turn { id } => record_anchor("qa", id),
            Landing::Insight { id } => record_anchor("insight", id),
            Landing::Summary { id } => record_anchor("summary", id),
            Landing::SentRequest { id } | Landing::SentWithdrawn { id } => {
                record_anchor("sent-request", id)
            }
            Landing::IncomingState { id } | Landing::IncomingWithdrawn { id } => {
                format!("{}-state", record_anchor("incoming-request", id))
            }
            Landing::BreadthCheck { id } => record_anchor("breadth-depth-check", id),
            Landing::KeyQuestionsAdopted { check, .. } => {
                record_anchor("key-question-adopted", check)
            }
            Landing::Wording { .. } => "decision-wording".to_owned(),
            Landing::Statement { .. } => "alignment-member-you".to_owned(),
            Landing::Concept { concept } => format!("concept-{concept}"),
            Landing::Meaning { meaning, .. } => format!("meaning-{meaning}"),
            Landing::ConceptRelation { relation, .. } | Landing::RelationRetracted { relation } => {
                format!("relation-{relation}")
            }
            Landing::LinkRecorded { .. } => "link-list".to_owned(),
            Landing::LinkChanged { link, .. } | Landing::LinkRetracted { link } => {
                format!("link-{link}")
            }
            Landing::ScopeObjection { objection, .. } => {
                format!("impact-scope-objection-{objection}")
            }
            Landing::Execution { number, .. } => format!("execution-{number}"),
            Landing::NoChange { .. } => "decision-reconsideration".to_owned(),
            Landing::ArtifactDraft { kind, version }
            | Landing::ArtifactMarked { kind, version } => {
                crate::artifacts::draft_id(kind, *version)
            }
            Landing::HandoffDelivered { export } => format!("handoff-record-{export}"),
            Landing::ClientQuestion { question } => format!("client-question-{question}"),
            Landing::ClientStatement { statement } | Landing::ClientCorrected { statement, .. } => {
                format!("client-statement-{statement}")
            }
            Landing::ClientRelayed { relay } => format!("client-question-relay-{relay}"),
            Landing::ClientNoResponse { no_response } => {
                format!("client-question-no-response-{no_response}")
            }
            Landing::ClientResultRelay { result_relay } => {
                format!("client-result-relay-{result_relay}")
            }
            Landing::ClientReview { review } => format!("client-review-{review}"),
            Landing::SettingsSharing { .. } => "settings-sharing".to_owned(),
            Landing::SettingsNotifications { .. } => "notification-settings".to_owned(),
        }
    }

    /// The id of the element the focus goes to once `reads` hold the
    /// commit, `None` before. A recorded link's is its row when the read
    /// surely holds it in force, else the list of links (see the rule
    /// inside); a confirmation that no change is needed goes to the open
    /// panel once the read holds the viewer's confirmation, or to the
    /// decision's closed line once the reconsideration is closed; every
    /// other landing's is its element id.
    pub(crate) fn resolve(&self, reads: &LandingReads) -> Option<String> {
        match self {
            Landing::LinkRecorded {
                meaning,
                target,
                target_snapshot,
                known,
            } => {
                let data = reads.concepts.as_deref()?;
                // A claim's number holds only in the snapshot it came from;
                // the other targets keep theirs.
                let numbered_alike = target.kind != LinkTargetKindWire::Claim
                    || data.target_snapshot == *target_snapshot;
                // Every link the drafted-against read did not hold whose
                // first version is what the request recorded, whatever
                // happened to it since: another member may have corrected
                // or retracted the new link before this read.
                let mut new = data.links.iter().filter(|link| {
                    let first = link.previous.last().unwrap_or(&link.current);
                    !known.contains(&link.link)
                        && first.meaning == *meaning
                        && first.target.kind == target.kind
                        && first.target.recorded_version == target.version
                        && (!numbered_alike || first.target.handle == target.handle)
                });
                match (new.next(), new.next()) {
                    // Surely the new link, still in force: its row.
                    (Some(link), None) if link.retracted.is_none() => {
                        Some(format!("link-{}", link.link))
                    }
                    // Not there although the numbers compare: a read from
                    // before the commit (a corrected or retracted link stays
                    // in the read with its first version).
                    (None, _) if numbered_alike => None,
                    // A read from after the commit that holds no row surely
                    // the new link's in force: it was retracted since, the
                    // claims are numbered anew and nothing or more than one
                    // new link fits (another member linked the same meaning
                    // version to a claim of the same version meanwhile). The
                    // focus goes to the list of links, never to a row that
                    // may be another link, and the landing waits no longer.
                    _ => Some(self.element_id()),
                }
            }
            Landing::NoChange {
                reconsideration: number,
            } => {
                let reconsideration = reads
                    .agreement
                    .as_deref()?
                    .reconsideration
                    .as_ref()
                    .filter(|item| item.reconsideration == *number)?;
                if reconsideration.status != ReconsiderationStatusWire::Open {
                    Some("decision-reconsideration-closed".to_owned())
                } else if reconsideration.viewer_confirmed {
                    Some(self.element_id())
                } else {
                    None
                }
            }
            _ => self.drawn(reads).then(|| self.element_id()),
        }
    }

    /// Whether `reads` hold the commit: the record exists and, when it was
    /// drafted at a version, is newer than that. A read that is not there
    /// holds nothing.
    pub(crate) fn drawn(&self, reads: &LandingReads) -> bool {
        let understanding = reads.understanding.as_deref();
        let agreement = reads.agreement.as_deref();
        match self {
            Landing::KeyQuestion { id } => understanding.is_some_and(|data| {
                data.key_questions
                    .iter()
                    .any(|question| question.question_id == *id)
            }),
            Landing::Check { id } => understanding
                .is_some_and(|data| data.my_checks.iter().any(|check| check.alignment_id == *id)),
            Landing::Stance { id } => understanding
                .is_some_and(|data| data.my_stances.iter().any(|stance| stance.stance_id == *id)),
            Landing::Turn { id } => reads
                .session
                .as_deref()
                .is_some_and(|session| session.turns.iter().any(|turn| has_id(&turn.turn_id, id))),
            Landing::Insight { id } => reads.session.as_deref().is_some_and(|session| {
                session
                    .insights
                    .iter()
                    .any(|insight| has_id(&insight.insight_id, id))
            }),
            Landing::Summary { id } => reads.session.as_deref().is_some_and(|session| {
                session
                    .summaries
                    .iter()
                    .any(|summary| has_id(&summary.summary_id, id))
            }),
            Landing::SentRequest { id } => reads.sent.as_deref().is_some_and(|requests| {
                requests
                    .iter()
                    .any(|request| has_id(&request.request_id, id))
            }),
            Landing::IncomingState { id } => reads.incoming.as_deref().is_some_and(|requests| {
                requests
                    .iter()
                    .any(|request| has_id(&request.request_id, id) && request.response.is_some())
            }),
            Landing::SentWithdrawn { id } => reads.sent.as_deref().is_some_and(|requests| {
                requests.iter().any(|request| {
                    has_id(&request.request_id, id)
                        && request.response.as_ref().is_some_and(|response| {
                            response.state
                                == ideapot_wire::ExpertResponseStateWire::RequestWithdrawn
                        })
                })
            }),
            Landing::IncomingWithdrawn { id } => {
                reads.incoming.as_deref().is_some_and(|requests| {
                    requests.iter().any(|request| {
                        has_id(&request.request_id, id)
                            && request.response.as_ref().is_some_and(|response| {
                                response.state
                                    == ideapot_wire::ExpertResponseStateWire::AnswerWithdrawn
                            })
                    })
                })
            }
            Landing::BreadthCheck { id } => reads.session.as_deref().is_some_and(|session| {
                session
                    .breadth_depth_checks
                    .iter()
                    .any(|check| has_id(&check.check_id, id))
            }),
            // The line of an earlier adoption is on the screen already, so a
            // re-adoption of the same topic version lands on it at once.
            Landing::KeyQuestionsAdopted { check, past } => {
                reads.session.as_deref().is_some_and(|session| {
                    session
                        .breadth_depth_checks
                        .iter()
                        .filter(|candidate| has_id(&candidate.check_id, check))
                        .filter_map(|candidate| candidate.proposals.as_ref())
                        .filter_map(|proposals| proposals.adopted_for_topic_version)
                        .any(|version| past.is_none_or(|past| version >= past))
                })
            }
            Landing::Wording { past } => agreement.is_some_and(|data| {
                data.decision
                    .as_ref()
                    .is_some_and(|decision| past.is_none_or(|past| decision.wording_version > past))
            }),
            Landing::Statement {
                position,
                wording_version,
                topic_version,
                reason,
            } => agreement.is_some_and(|data| {
                data.related_members
                    .iter()
                    .filter(|member| member.is_viewer)
                    .filter_map(|member| member.statement.as_ref())
                    .any(|statement| {
                        statement.position == *position
                            && statement.wording_version == *wording_version
                            && statement.topic_version == *topic_version
                            && statement.reason.as_ref().is_none_or(|own| own == reason)
                    })
            }),
            Landing::LinkRecorded { .. } | Landing::NoChange { .. } => {
                self.resolve(reads).is_some()
            }
            Landing::ScopeObjection { objection, version } => {
                reads.impact.as_deref().is_some_and(|data| {
                    data.scope
                        .objections
                        .iter()
                        .any(|held| held.objection == *objection && held.version >= *version)
                })
            }
            Landing::Execution { number, version } => {
                reads.executions.as_deref().is_some_and(|data| {
                    data.executions
                        .iter()
                        .any(|held| held.number == *number && held.version >= *version)
                })
            }
            Landing::ArtifactDraft { kind, version } => {
                reads.artifacts.as_deref().is_some_and(|data| {
                    data.drafts
                        .iter()
                        .any(|draft| draft.kind == *kind && draft.version == *version)
                })
            }
            Landing::ArtifactMarked { kind, version } => {
                reads.artifacts.as_deref().is_some_and(|data| {
                    data.drafts.iter().any(|draft| {
                        draft.kind == *kind
                            && draft.version == *version
                            && draft.status == ArtifactStatusWire::OfficialMarked
                    })
                })
            }
            Landing::HandoffDelivered { export } => reads.handoff.as_deref().is_some_and(|data| {
                data.records
                    .iter()
                    .any(|record| record.export == *export && record.delivery.is_some())
            }),
            Landing::ClientQuestion { .. }
            | Landing::ClientStatement { .. }
            | Landing::ClientCorrected { .. }
            | Landing::ClientRelayed { .. }
            | Landing::ClientNoResponse { .. }
            | Landing::ClientResultRelay { .. }
            | Landing::ClientReview { .. } => reads
                .client_relay
                .as_deref()
                .is_some_and(|data| self.drawn_in_client_relay(data)),
            Landing::SettingsSharing { scope, audience } => reads
                .sharing_policy
                .as_deref()
                .is_some_and(|policy| scope.value(policy) == Some(audience.as_str())),
            Landing::SettingsNotifications {
                expert_requests,
                changes_affecting_me,
            } => reads.notifications.as_ref().is_some_and(|settings| {
                settings.expert_requests == *expert_requests
                    && settings.changes_affecting_me == *changes_affecting_me
            }),
            Landing::Concept { .. }
            | Landing::Meaning { .. }
            | Landing::ConceptRelation { .. }
            | Landing::RelationRetracted { .. }
            | Landing::LinkChanged { .. }
            | Landing::LinkRetracted { .. } => reads
                .concepts
                .as_deref()
                .is_some_and(|data| self.drawn_in_concepts(data)),
            workbench_record => reads
                .workbench
                .as_deref()
                .is_some_and(|data| workbench_record.drawn_in_workbench(data)),
        }
    }

    /// Whether the concepts read holds the commit of an S-06 record: it is
    /// there, at least at the confirmed version, or retracted.
    fn drawn_in_concepts(&self, data: &ConceptsWire) -> bool {
        let relation = |number: u64| {
            data.relations
                .iter()
                .find(move |relation| relation.relation == number)
        };
        let link = |number: u64| data.links.iter().find(move |link| link.link == number);
        match self {
            Landing::Concept { concept } => data
                .concepts
                .iter()
                .any(|candidate| candidate.concept == *concept),
            Landing::Meaning { meaning, version } => data
                .concepts
                .iter()
                .flat_map(|concept| concept.meanings.iter())
                .find(|candidate| candidate.meaning == *meaning)
                .is_some_and(|candidate| candidate.current.version >= *version),
            Landing::ConceptRelation {
                relation: number,
                version,
            } => relation(*number).is_some_and(|relation| relation.current.version >= *version),
            Landing::RelationRetracted { relation: number } => {
                relation(*number).is_some_and(|relation| relation.retracted.is_some())
            }
            Landing::LinkChanged {
                link: number,
                version,
            } => link(*number).is_some_and(|link| link.current.version >= *version),
            Landing::LinkRetracted { link: number } => {
                link(*number).is_some_and(|link| link.retracted.is_some())
            }
            _ => false,
        }
    }

    /// Whether the client relay read holds the commit of an S-11 record: the
    /// numbered record is there (a corrected statement at least at the
    /// confirmed wording version). Numbers are the topic's own: a read never
    /// renumbers them.
    fn drawn_in_client_relay(&self, data: &ClientRelayWire) -> bool {
        // Every statement with its current wording version, answers and
        // opinions alike.
        let mut statements = data
            .questions
            .iter()
            .flat_map(|question| question.answers.iter())
            .map(|said| (said.statement, said.version()))
            .chain(
                data.opinions
                    .iter()
                    .map(|said| (said.statement, said.version())),
            );
        match self {
            Landing::ClientQuestion { question } => {
                data.questions.iter().any(|held| held.question == *question)
            }
            Landing::ClientStatement { statement } => {
                statements.any(|(held, _)| held == *statement)
            }
            Landing::ClientCorrected { statement, version } => {
                statements.any(|(held, current)| held == *statement && current >= *version)
            }
            Landing::ClientRelayed { relay } => data
                .questions
                .iter()
                .flat_map(|question| question.relays.iter())
                .any(|held| held.relay == *relay),
            Landing::ClientNoResponse { no_response } => data
                .questions
                .iter()
                .flat_map(|question| question.no_responses.iter())
                .any(|held| held.no_response == *no_response),
            Landing::ClientResultRelay { result_relay } => data
                .result_relays
                .iter()
                .any(|held| held.result_relay == *result_relay),
            Landing::ClientReview { review } => data
                .result_relays
                .iter()
                .flat_map(|relayed| relayed.reviews.iter())
                .any(|held| held.review == *review),
            _ => false,
        }
    }

    /// Whether the workbench holds the commit of one of its own records.
    fn drawn_in_workbench(&self, data: &TopicWorkbenchWire) -> bool {
        let newer = |version: u64, past: &Option<u64>| past.is_none_or(|past| version > past);
        match self {
            Landing::Claim { id, past } => data
                .claims
                .iter()
                .find(|claim| claim.claim_id == *id)
                .is_some_and(|claim| newer(claim.version, past)),
            Landing::Objection { id, past } => data
                .claims
                .iter()
                .flat_map(|claim| claim.objections.iter())
                .find(|objection| objection.objection_id == *id)
                .is_some_and(|objection| newer(objection.version, past)),
            Landing::Invariant { id, past } => data
                .invariants
                .iter()
                .find(|invariant| invariant.invariant_id == *id)
                .is_some_and(|invariant| newer(invariant.version, past)),
            Landing::Purpose { past } => data.purpose_version > *past,
            Landing::Profile { past } => data.profile.version > *past,
            Landing::Relation { from, to, kind } => data.relations.iter().any(|relation| {
                relation.claim_id == *from
                    && relation.related_claim_id == *to
                    && relation.kind == *kind
            }),
            Landing::Material { id, past } => data
                .materials
                .iter()
                .find(|material| material.material_id == *id)
                .is_some_and(|material| newer(material.version, past)),
            Landing::MaterialWithdrawn { id } => data
                .materials
                .iter()
                .find(|material| material.material_id == *id)
                .is_some_and(|material| material.withdrawal.is_some()),
            Landing::MaterialReported { id } => data
                .materials
                .iter()
                .find(|material| material.material_id == *id)
                .is_some_and(|material| {
                    !material.can_report_access_lost && !material.access_losses.is_empty()
                }),
            Landing::MaterialDeletionRequested { id } => data
                .pending_deletions
                .iter()
                .any(|row| row.material_id == *id),
            Landing::KeyQuestion { .. }
            | Landing::Check { .. }
            | Landing::Stance { .. }
            | Landing::Wording { .. }
            | Landing::Statement { .. }
            | Landing::Turn { .. }
            | Landing::Insight { .. }
            | Landing::Summary { .. }
            | Landing::SentRequest { .. }
            | Landing::IncomingState { .. }
            | Landing::SentWithdrawn { .. }
            | Landing::IncomingWithdrawn { .. }
            | Landing::BreadthCheck { .. }
            | Landing::KeyQuestionsAdopted { .. }
            | Landing::Concept { .. }
            | Landing::Meaning { .. }
            | Landing::ConceptRelation { .. }
            | Landing::RelationRetracted { .. }
            | Landing::LinkRecorded { .. }
            | Landing::LinkChanged { .. }
            | Landing::LinkRetracted { .. }
            | Landing::ScopeObjection { .. }
            | Landing::Execution { .. }
            | Landing::NoChange { .. }
            | Landing::ArtifactDraft { .. }
            | Landing::ArtifactMarked { .. }
            | Landing::HandoffDelivered { .. }
            | Landing::ClientQuestion { .. }
            | Landing::ClientStatement { .. }
            | Landing::ClientCorrected { .. }
            | Landing::ClientRelayed { .. }
            | Landing::ClientNoResponse { .. }
            | Landing::ClientResultRelay { .. }
            | Landing::ClientReview { .. }
            | Landing::SettingsSharing { .. }
            | Landing::SettingsNotifications { .. } => false,
        }
    }
}

/// Where a confirmed request leaves the focus: the record it made or changed,
/// from the request that was sent (its pinned versions) and the id the server
/// answered with. `None` for a request of a form that does not land.
pub(crate) fn landing_of(action: &WorkbenchActionWire, recorded: Uuid) -> Option<Landing> {
    use WorkbenchActionWire as Action;
    Some(match action {
        Action::RecordClaim { .. } | Action::AdoptClaimDraft { .. } => Landing::Claim {
            id: recorded,
            past: None,
        },
        Action::ReviewClaim {
            claim_id, version, ..
        } => Landing::Claim {
            id: *claim_id,
            past: Some(*version),
        },
        Action::RaiseObjection { .. } => Landing::Objection {
            id: recorded,
            past: None,
        },
        Action::MaintainObjection {
            objection_id,
            version,
            ..
        }
        | Action::ResolveObjection {
            objection_id,
            version,
            ..
        } => Landing::Objection {
            id: *objection_id,
            past: Some(*version),
        },
        Action::RevisePurpose {
            purpose_version, ..
        } => Landing::Purpose {
            past: *purpose_version,
        },
        Action::ReviseProfile {
            profile_version, ..
        } => Landing::Profile {
            past: *profile_version,
        },
        Action::ProposeInvariant { .. } => Landing::Invariant {
            id: recorded,
            past: None,
        },
        Action::ReviseInvariant {
            invariant_id,
            version,
            ..
        } => Landing::Invariant {
            id: *invariant_id,
            past: Some(*version),
        },
        Action::RelateClaim {
            claim_id,
            related_claim_id,
            kind,
        } => Landing::Relation {
            from: *claim_id,
            to: *related_claim_id,
            kind: kind.clone(),
        },
        Action::RegisterMaterial { .. } => Landing::Material {
            id: recorded,
            past: None,
        },
        Action::ReviseMaterial {
            material_id,
            version,
            ..
        } => Landing::Material {
            id: *material_id,
            past: Some(*version),
        },
        Action::WithdrawMaterial { material_id, .. } => {
            Landing::MaterialWithdrawn { id: *material_id }
        }
        Action::ReportMaterialAccessLost { material_id, .. } => {
            Landing::MaterialReported { id: *material_id }
        }
        Action::RequestMaterialDeletion { material_id } => {
            Landing::MaterialDeletionRequested { id: *material_id }
        }
    })
}

/// Where a confirmed S-07 request leaves the focus: the question, check or
/// stance the server answered with.
pub(crate) fn landing_of_understanding(
    action: &UnderstandingActionWire,
    recorded: Uuid,
) -> Landing {
    match action {
        UnderstandingActionWire::PoseKeyQuestion { .. } => Landing::KeyQuestion { id: recorded },
        UnderstandingActionWire::RecordAlignment { .. } => Landing::Check { id: recorded },
        UnderstandingActionWire::RecordStance { .. } => Landing::Stance { id: recorded },
    }
}

/// Where a confirmed S-08 request leaves the focus: the decision wording
/// (new, or newer than the version it revised) or the member's own row.
pub(crate) fn landing_of_agreement(action: &AgreementActionWire) -> Landing {
    match action {
        AgreementActionWire::ProposeDecision { .. } => Landing::Wording { past: None },
        AgreementActionWire::ReviseDecision {
            wording_version, ..
        } => Landing::Wording {
            past: Some(*wording_version),
        },
        AgreementActionWire::RecordDecisionStatement {
            topic_version,
            wording_version,
            position,
            reason,
            ..
        } => Landing::Statement {
            position: position.clone(),
            wording_version: *wording_version,
            topic_version: *topic_version,
            reason: reason.clone(),
        },
    }
}

/// The state of a form opened on demand beside what it adds to. It closes only
/// when the server has confirmed the record and then asks for the focus to go
/// to that record, once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct OnDemand {
    pub(crate) open: bool,
    /// Whether the last confirmed submission's success sentence is shown.
    pub(crate) recorded: bool,
    /// The record the focus is still to go to, once the read that holds it is
    /// on the screen.
    pub(crate) focus_pending: Option<Landing>,
    /// Whether the screen that holds the form has been left: a request the
    /// frame still sends confirms into the state but must not schedule a
    /// landing nobody is there for.
    pub(crate) away: bool,
    /// The topic version of the read the last confirmed record landed in
    /// (`None` until it has): once the topic is past it, the topic has moved
    /// on since (another member's change) and the success sentence is no
    /// longer said. A record that itself moved the topic lands in a read at
    /// the version it made, so its own sentence stays.
    pub(crate) recorded_at: Option<u64>,
    /// How many times the screen that holds the form has been left: a
    /// request remembers the visit it was sent in, and its confirmation says
    /// and focuses nothing in a later one.
    pub(crate) visit: u64,
}

impl OnDemand {
    pub(crate) fn opened(&mut self) {
        self.open = true;
        self.recorded = false;
        self.focus_pending = None;
        self.recorded_at = None;
    }

    pub(crate) fn closed(&mut self) {
        self.open = false;
    }

    /// A confirmed submission: the form closes and, while the screen that
    /// draws the sentence is there, the record's sentence is said and the
    /// focus waits for it. A record confirmed while the screen was away is
    /// told by nothing: the sentence is never drawn on return (the record is
    /// in the list).
    pub(crate) fn committed(&mut self, landing: Landing) {
        self.open = false;
        self.recorded = !self.away;
        self.focus_pending = (!self.away).then_some(landing);
        self.recorded_at = None;
    }

    /// The confirmed record is in a read on the screen at topic `version`;
    /// only the first read it is found in counts.
    pub(crate) fn landed_at(&mut self, version: u64) {
        if self.recorded && self.recorded_at.is_none() {
            self.recorded_at = Some(version);
        }
    }

    /// Whether the topic, now at `current`, has moved past the read the last
    /// confirmed record landed in.
    pub(crate) fn moved_on(&self, current: Option<u64>) -> bool {
        matches!((self.recorded_at, current), (Some(landed), Some(now)) if now > landed)
    }

    /// A submission settled: only a confirmed record closes the form; any
    /// failure, an unknown outcome included, leaves it as it is.
    pub(crate) fn settled(&mut self, outcome: Result<Landing, &FormStatus>) {
        if let Ok(landing) = outcome {
            self.committed(landing);
        }
    }

    /// [`OnDemand::committed`] for a request sent in visit `sent_visit`: when
    /// the screen has been left since, the record is in the list but the new
    /// visit is told nothing and waits for no focus. With `focus_allowed`
    /// false (the member handed the focus on purpose since the request was
    /// sent) the record is told as usual but no focus is waited for.
    pub(crate) fn committed_in(&mut self, landing: Landing, sent_visit: u64, focus_allowed: bool) {
        if sent_visit == self.visit {
            self.committed(landing);
            if !focus_allowed {
                self.focus_pending = None;
            }
        } else {
            self.open = false;
            self.recorded = false;
            self.focus_pending = None;
            self.recorded_at = None;
        }
    }

    pub(crate) fn focus_applied(&mut self) {
        self.focus_pending = None;
    }

    /// The screen that holds the form is gone: no wait stands, the success
    /// sentence of the member's own record ends with the screen, and a record
    /// confirmed from now on is neither told nor landed on.
    pub(crate) fn left(&mut self) {
        self.away = true;
        self.visit = self.visit.wrapping_add(1);
        self.focus_pending = None;
        self.recorded = false;
        self.recorded_at = None;
    }

    pub(crate) fn returned(&mut self) {
        self.away = false;
    }
}

/// The focus of a confirmed record: once the read that holds it is on the
/// screen and shown, the element takes the focus and the wait ends. While the
/// official view hides the exploration content the attempt is deferred (the
/// returned landing is the one waiting), and leaving the screen ends the wait:
/// coming back much later must not pull the focus to an old record. The
/// draft and the retained request are not touched; the topic version the
/// record landed at is kept for its success sentence
/// ([`OnDemand::landed_at`]): the newest of the reads and of the header.
pub(crate) fn use_landing(
    on_demand: Signal<OnDemand>,
    reads: impl Into<LandingReads>,
) -> Signal<Option<Landing>> {
    let reads: LandingReads = reads.into();
    let mut on_demand = on_demand;
    let context = try_use_context::<TopicContext>();
    let official = context.is_some_and(|context| (context.view)() == ContentView::Official);
    let ready = on_demand().focus_pending.and_then(|landing| {
        landing
            .resolve(&reads)
            .map(|element_id| (landing, element_id))
    });
    let landed = ready.as_ref().and_then(|_| {
        reads
            .topic_version()
            .max(context.and_then(shown_topic_version))
    });
    use_effect(use_reactive!(|landed| {
        if let Some(version) = landed {
            let waiting = {
                let state = on_demand.peek();
                state.recorded && state.recorded_at.is_none()
            };
            if waiting {
                if let Ok(mut state) = on_demand.try_write() {
                    state.landed_at(version);
                }
            }
        }
    }));
    let mut deferred = use_signal(|| None::<Landing>);
    let focus_scope = crate::section_scroll::use_focus_scope();
    use_effect(use_reactive!(|ready, official| {
        let Some((landing, element_id)) = ready else {
            if deferred.peek().is_some() {
                deferred.set(None);
            }
            return;
        };
        if landing.waits_for_exploration(official) {
            if deferred.peek().as_ref() != Some(&landing) {
                deferred.set(Some(landing));
            }
            return;
        }
        let scope = focus_scope.clone();
        spawn(async move {
            if scope.focus_when_shown(&element_id).await {
                deferred.set(None);
                if let Ok(mut state) = on_demand.try_write() {
                    state.focus_applied();
                }
            }
        });
    }));
    // Mounting says the screen is here; leaving ends the wait and tells later
    // confirmations (answers to requests the frame still sends) that no
    // screen is there to land on.
    use_effect(move || {
        if let Ok(mut state) = on_demand.try_write() {
            state.returned();
        }
    });
    use_drop(move || {
        if let Ok(mut state) = on_demand.try_write() {
            state.left();
        }
    });
    deferred
}

/// For a form drawn inside the private panel (`panel`): a closed panel is the
/// screen left ([`OnDemand::left`]: the success sentence ends, the wait for
/// the focus is cancelled, an answer that arrives meanwhile is told nothing)
/// and opening it is the return ([`OnDemand::returned`]). Failures, drafts and
/// retained requests are not touched. A form outside the panel passes `false`
/// and is unaffected.
pub(crate) fn use_panel_presence(on_demand: Signal<OnDemand>, panel: bool) {
    let open = crate::success_lifetime::use_panel_open();
    let mut on_demand = on_demand;
    use_effect(use_reactive!(|panel, open| {
        if panel {
            if let Ok(mut state) = on_demand.try_write() {
                if open {
                    state.returned();
                } else {
                    state.left();
                }
            };
        }
    }));
}

/// The sentence beside a form's opening button after a confirmed record.
#[component]
pub(crate) fn FormOutcome(base: String, text: Msg) -> Element {
    let t = use_text();
    rsx! {
        FeedbackMessage {
            id: "{base}-outcome",
            tone: Tone::Success,
            text: t.get(text).into_owned(),
        }
    }
}

/// The topic version the header shows now (`None` before the frame's read).
fn shown_topic_version(context: TopicContext) -> Option<u64> {
    (context.facts)().map(|facts| facts.topic_version)
}

/// The topic version the header shows now (`None` outside a topic frame or
/// before its read).
pub(crate) fn use_shown_topic_version() -> Option<u64> {
    try_use_context::<TopicContext>().and_then(shown_topic_version)
}

/// Whether the success sentence of the last record confirmed through
/// `on_demand` is still said: until the member changes something on the
/// surface ([`OnDemand::opened`]), the screen is left ([`OnDemand::left`]) or
/// the topic the header shows moves past the read that record landed in
/// ([`OnDemand::moved_on`]). A record confirmed while its screen was away is
/// never said (see [`OnDemand::committed`]).
pub(crate) fn use_outcome_shown(on_demand: Signal<OnDemand>) -> bool {
    let mut on_demand = on_demand;
    let now = use_shown_topic_version();
    let state = on_demand();
    let unlanded = now
        .filter(|_| state.recorded && state.recorded_at.is_none() && state.focus_pending.is_none());
    use_effect(use_reactive!(|unlanded| {
        if let Some(version) = unlanded {
            if let Ok(mut state) = on_demand.try_write() {
                state.landed_at(version);
            }
        }
    }));
    state.recorded && !state.moved_on(now)
}

/// The id of the reason drawn beside the opening button of form `base`
/// while it is blocked ([`FormToggle`]'s `blocked_reason`): the form's own
/// submit button names it with [`FormShell`]'s `blocked_by` instead of
/// saying it a second time.
pub(crate) fn opener_reason_id(base: &str) -> String {
    format!("{base}-toggle-reason")
}

/// The button that opens a form in place (`{base}-toggle`, controlling
/// `{base}-form`) and, beside it, the success sentence of the last confirmed
/// record until the topic moves past the read that record landed in
/// ([`OnDemand::moved_on`]). A form that is no longer offered keeps the
/// sentence and loses the button. Opening the form focuses its first field,
/// or the element `open_focus` names (a region the form opens with, read
/// before its fields).
#[component]
pub(crate) fn FormToggle(
    base: String,
    label: Msg,
    outcome: Msg,
    on_demand: Signal<OnDemand>,
    offered: bool,
    #[props(default)] blocked_reason: Option<Msg>,
    #[props(default)] accessible_name: Option<Msg>,
    #[props(default)] open_focus: Option<String>,
) -> Element {
    let t = use_text();
    let mut on_demand = on_demand;
    let open = on_demand().open;
    let recorded = use_outcome_shown(on_demand);
    rsx! {
        if offered {
            ActionControl {
                id: "{base}-toggle",
                label: t.get(label).into_owned(),
                kind: ActionKind::Primary,
                expanded: open,
                controls: "{base}-form",
                blocked_reason: blocked_reason.map(|reason| t.get(reason).into_owned()),
                accessible_name: accessible_name.map(|name| t.get(name).into_owned()),
                onclick: {
                    let base = base.clone();
                    move |_| {
                        if on_demand.peek().open {
                            on_demand.write().closed();
                            crate::section_scroll::focus_element_when_settled(&format!(
                                "{base}-toggle"
                            ));
                        } else {
                            on_demand.write().opened();
                            match &open_focus {
                                Some(id) => crate::section_scroll::focus_element_when_settled(id),
                                None => crate::section_scroll::focus_first_field_when_shown(
                                    &format!("{base}-form"),
                                ),
                            }
                        }
                    }
                },
            }
        }
        if recorded {
            FormOutcome { base: base.clone(), text: outcome }
        }
    }
}

/// The region a form opens into (`{base}-form`): hidden, never unmounted, so
/// what was typed stays through closing; with its own way to close it. The
/// simple view hides it too (`data-work-mode-hidden`), open or not, and keeps
/// what it holds.
#[component]
pub(crate) fn FormRegion(base: String, on_demand: Signal<OnDemand>, children: Element) -> Element {
    let t = use_text();
    let mut on_demand = on_demand;
    let open = on_demand().open;
    let simple = crate::work_mode::use_simple_view();
    rsx! {
        div {
            id: "{base}-form",
            class: "section stack",
            hidden: !open || simple,
            "data-work-mode-hidden": simple.then_some("true"),
            {children}
            ActionControl {
                id: "{base}-close",
                label: t.get(Msg::FormClose).into_owned(),
                kind: ActionKind::Secondary,
                onclick: {
                    let base = base.clone();
                    move |_| {
                        on_demand.write().closed();
                        crate::section_scroll::focus_element_when_settled(&format!("{base}-toggle"));
                    }
                },
            }
        }
    }
}

/// A form opened in place where it belongs: the opening button with its
/// success sentence, the form below it, and the focus that follows a confirmed
/// record. `offered = false` (a finished objection) draws neither button nor
/// form but keeps the sentence and the waiting focus.
#[component]
pub(crate) fn FormDisclosure(
    base: String,
    label: Msg,
    outcome: Msg,
    offered: bool,
    on_demand: Signal<OnDemand>,
    /// What the opening button says while it cannot be used: the reason is
    /// drawn beside it and the form does not open.
    #[props(default)]
    blocked_reason: Option<Msg>,
    /// What assistive technology names the opening button (it begins with the
    /// visible label).
    #[props(default)]
    accessible_name: Option<Msg>,
    /// What opening the form focuses instead of its first field.
    #[props(default)]
    open_focus: Option<String>,
    /// Whether the form is drawn inside the private panel: the panel is only
    /// hidden while closed, so for its success sentence a closed panel is the
    /// screen left ([`use_panel_presence`]).
    #[props(default)]
    panel: bool,
    #[props(into)] data: LandingReads,
    children: Element,
) -> Element {
    let deferred = use_landing(on_demand, data);
    use_panel_presence(on_demand, panel);
    rsx! {
        FormDisclosureView {
            base,
            label,
            outcome,
            offered,
            on_demand,
            blocked_reason,
            accessible_name,
            open_focus,
            deferred: deferred(),
            {children}
        }
    }
}

/// [`FormDisclosure`] without its landing: for a form whose place on the
/// screen is redrawn while the screen stays (the newest draft of a kind is
/// replaced by the draft its update created), the focus that follows its
/// confirmed record is waited for by a component of the screen itself
/// ([`use_landing`] there), so moving the form never ends the wait.
/// `deferred` is the landing that waits for the Exploration view, if any.
#[component]
pub(crate) fn FormDisclosureView(
    base: String,
    label: Msg,
    outcome: Msg,
    offered: bool,
    on_demand: Signal<OnDemand>,
    #[props(default)] blocked_reason: Option<Msg>,
    #[props(default)] accessible_name: Option<Msg>,
    #[props(default)] open_focus: Option<String>,
    #[props(default)] deferred: Option<Landing>,
    children: Element,
) -> Element {
    // The bordered wrapper holds the opener (with its blocked reason), the
    // success sentence and the deferred landing marker; with none of them it
    // would draw an empty box, so it is not drawn. A touched draft, a pending
    // or unknown request keep `offered` true at their callers. The hooks stay
    // mounted either way.
    let recorded = use_outcome_shown(on_demand);
    let boxed = offered || recorded || deferred.is_some();
    rsx! {
        if boxed {
            div {
                class: "section stack",
                "data-focus-deferred": deferred.map(|landing| landing.element_id()),
                div { class: "action-row",
                    FormToggle {
                        base: base.clone(),
                        label,
                        outcome,
                        on_demand,
                        offered,
                        blocked_reason,
                        accessible_name,
                        open_focus,
                    }
                }
                if offered {
                    FormRegion { base, on_demand, {children} }
                }
            }
        }
    }
}

/// The shape every authoring form has: `form#{base}-form-element`
/// (named, `novalidate`, described by its status line), its fields in a
/// fieldset that is disabled while a request is in flight, the note that
/// says who will see what is submitted (`{base}-note`, describing the submit
/// button), the submit button and the status line `{base}-status`. The
/// fields are the children.
#[component]
pub(crate) fn FormShell(
    base: String,
    name: String,
    submit: String,
    working: String,
    busy: bool,
    status: Option<FormStatus>,
    onsubmit: EventHandler<()>,
    /// The submit button's kind: a withdrawal cannot be undone.
    #[props(default = ActionKind::Primary)]
    kind: ActionKind,
    /// Whether the form draws its own submit button; a branch whose action
    /// is elsewhere in the form has none.
    #[props(default = true)]
    submit_shown: bool,
    /// Why the submit button cannot be used now: it stays focusable with the
    /// reason beside it and sends nothing.
    #[props(default)]
    blocked_reason: Option<String>,
    /// The id of the sentence outside the form that already says why the
    /// submit button cannot be used now (the reason beside the form's
    /// opening button): the button is blocked and described by it, and no
    /// second sentence is drawn.
    #[props(default)]
    blocked_by: Option<String>,
    /// What submitting makes visible and to whom, drawn just before the
    /// submit button and describing it.
    #[props(default)]
    submit_note: Option<String>,
    /// A sentence outside the form that also describes it (the result
    /// relay's boundary sentence), named before the status line.
    #[props(default)]
    described_by: Option<String>,
    /// What follows the submit button and the status line, still in the form
    /// (the private question's facilitation mode, kept below `Ask privately`
    /// so the ask fits the panel's visible height).
    #[props(default)]
    after_submit: Option<Element>,
    /// What stands beside the submit button in its row (the private
    /// question's progress line). The row then keeps one line and the button
    /// at its top, so what is beside it never moves it; without it the row is
    /// as every other form's.
    #[props(default)]
    beside_submit: Option<Element>,
    /// What stands on its own row right below the submit button's row, before
    /// the status line (the progress line of every other AI job the form
    /// starts): as wide as the form, it never narrows the button's row.
    #[props(default)]
    below_submit: Option<Element>,
    /// The submit button keeps one box for its label and its busy label (see
    /// `ActionControl`'s `steady`), so a busy label never moves it or what is
    /// below it.
    #[props(default)]
    steady_submit: bool,
    children: Element,
) -> Element {
    let described = match (described_by, status.is_some()) {
        (Some(mut outside), true) => {
            outside.push(' ');
            outside.push_str(&base);
            outside.push_str("-status");
            Some(outside)
        }
        (Some(outside), false) => Some(outside),
        (None, true) => Some(format!("{base}-status")),
        (None, false) => None,
    };
    let submit_blocked = blocked_by.is_some();
    let simple = crate::work_mode::use_simple_view();
    let submit_described = match (blocked_by, submit_note.is_some()) {
        (Some(mut reason), true) => {
            reason.push(' ');
            reason.push_str(&base);
            reason.push_str("-note");
            Some(reason)
        }
        (Some(reason), false) => Some(reason),
        (None, true) => Some(format!("{base}-note")),
        (None, false) => None,
    };
    let beside = beside_submit.is_some();
    rsx! {
        form {
            id: "{base}-form-element",
            hidden: simple,
            "data-work-mode-hidden": simple.then_some("true"),
            "aria-label": name,
            "aria-describedby": described,
            novalidate: true,
            onsubmit: move |event| {
                event.prevent_default();
                onsubmit.call(());
            },
            fieldset { class: "form-fields", disabled: busy, {children} }
            if let Some(note) = &submit_note {
                p { id: "{base}-note", class: "form-note", "{note}" }
            }
            div { class: if beside { "action-row action-row--beside" } else { "action-row" },
                if submit_shown {
                    ActionControl {
                        id: "{base}-submit",
                        label: submit,
                        kind,
                        submit: true,
                        busy,
                        busy_label: working,
                        blocked: submit_blocked,
                        blocked_reason,
                        described_by: submit_described,
                        steady: steady_submit,
                    }
                }
                if let Some(beside) = beside_submit {
                    {beside}
                }
            }
            if let Some(below) = below_submit {
                {below}
            }
            FormStatusLine { id: format!("{base}-status"), status: status.clone() }
            if let Some(after) = after_submit {
                {after}
            }
        }
    }
}

/// One stage a running request reported (14.1): the job, the stage it
/// entered and the server's elapsed seconds when it entered it. It says what
/// is under way, never that anything succeeded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ProgressShown {
    pub(crate) job: JobKindWire,
    pub(crate) stage: ProgressStageWire,
    pub(crate) elapsed_s: u32,
}

/// The request a form sends: how it is retained (its command id), sent and
/// where its confirmation lands.
pub(crate) trait FormRequest: Command + Debug + 'static {
    /// What the server answers a confirmed request with: the id of the
    /// record, or the public numbers of an S-06 record.
    type Receipt: Clone + Debug + 'static;
    /// Sends it; the receipt of the record the server confirmed.
    fn send(self) -> impl Future<Output = Result<Self::Receipt, ServerFnError>>;
    /// Sends it, telling `report` each stage the server says the request
    /// entered while it runs. A request whose answer reports no stage sends
    /// as [`FormRequest::send`] does.
    fn send_reporting(
        self,
        report: impl FnMut(ProgressShown) + 'static,
    ) -> impl Future<Output = Result<Self::Receipt, ServerFnError>> {
        let _ = report;
        self.send()
    }
    /// Where the focus goes once the read holds what the confirmed request
    /// made or changed; `receipt` is what the server answered with.
    fn landing(&self, receipt: &Self::Receipt) -> Option<Landing>;
}

/// The receipt of a form kind's request.
pub(crate) type Receipt<S> = <<S as FormSpec>::Request as FormRequest>::Receipt;

impl FormRequest for WorkbenchCommandWire {
    type Receipt = Uuid;

    async fn send(self) -> Result<Uuid, ServerFnError> {
        submit_workbench(self)
            .await
            .map(|recorded| recorded.target_id)
    }

    fn landing(&self, recorded: &Uuid) -> Option<Landing> {
        landing_of(&self.action, *recorded)
    }
}

/// A new workbench command for `action`.
pub(crate) fn workbench_request(
    topic_id: Uuid,
    action: WorkbenchActionWire,
) -> WorkbenchCommandWire {
    WorkbenchCommandWire {
        command_id: Uuid::now_v7(),
        topic_id,
        action,
    }
}

/// A chosen original that has to be uploaded before the request can carry its
/// reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PendingUpload {
    pub(crate) filename: String,
    pub(crate) bytes: Rc<[u8]>,
    /// The material the original is a new version of; `None` for a
    /// registration. The upload names it so a deletion request for that
    /// material reaches the stored bytes before the revision commits.
    pub(crate) target_material_id: Option<Uuid>,
}

/// What a form kind is: its draft, its fields (declaration order is screen
/// order), the rules that need only the input, and the request a valid draft
/// makes. Everything about when and how a submission is sent and answered is
/// [`FormModel`]'s, the same for every kind. The provided methods are what
/// only some kinds need (an original to upload, a draft that survives a
/// conflict, a request that is forgotten once refused); a kind that needs none
/// of them leaves them as they are.
pub(crate) trait FormSpec: Clone + PartialEq + Debug + 'static {
    type Draft: Clone + Default + PartialEq + Debug;
    type Field: Copy + Ord + Debug;
    type Edit;
    /// What the form reads from the workbench: its target and the current
    /// values a revision starts from.
    type Ctx;
    /// The request a valid draft makes: retained, sent and landed on.
    type Request: FormRequest;

    /// Whether an untouched draft is the read itself (a revision starts from
    /// the current values, a review from the current citations) until the
    /// first edit pins what it was drafted against.
    const FOLLOWS_READ: bool;

    /// What the read says an untouched draft is, versions and baselines
    /// included.
    fn initial(ctx: &Self::Ctx) -> Self::Draft;
    /// Applies the edit and says which field it changed.
    fn apply(draft: &mut Self::Draft, edit: Self::Edit) -> Self::Field;
    /// Every problem the client can know, none stopping the others.
    fn validate(draft: &Self::Draft) -> Issues<Self::Field>;
    /// Whether changing the field changes which other fields apply.
    fn revalidates(field: Self::Field) -> bool;
    /// The request of a draft that passed [`FormSpec::validate`].
    fn request(topic_id: Uuid, draft: &Self::Draft) -> Self::Request;
    /// The id of the field's control (the group's, for a group).
    fn field_id(field: Self::Field, base: &str) -> String;
    /// The field a server refusal is tied to (the input its code names),
    /// among the fields this form draws.
    fn server_field(refusal: Rejection) -> Option<Self::Field>;
    /// The same, among the fields this draft draws (a form with branches
    /// draws different fields in each); the refusal is tied to what is on
    /// the screen.
    fn server_field_in(_draft: &Self::Draft, refusal: Rejection) -> Option<Self::Field> {
        Self::server_field(refusal)
    }

    /// The original that still has to be uploaded: chosen, and without the
    /// reference an earlier upload returned.
    fn upload(_draft: &Self::Draft) -> Option<PendingUpload> {
        None
    }
    /// The field that names the chosen original, where an upload's refusal
    /// is shown.
    fn upload_field(_draft: &Self::Draft) -> Option<Self::Field> {
        None
    }
    /// Keeps the reference an upload returned.
    fn attach(_draft: &mut Self::Draft, _attachment: MaterialAttachmentWire) {}
    /// What a refusal does to the draft: the stored original is gone, so only
    /// its reference is dropped.
    fn after_refusal(_draft: &mut Self::Draft, _refusal: Rejection) {}
    /// Whether a refusal that is final lets the next attempt be a new command
    /// (a request nothing about which was recorded).
    fn forgets_refused() -> bool {
        false
    }
    /// Whether a conflicted draft survives an explicit read again (the
    /// version it was pinned at is dropped, so the next touch pins the
    /// current one) instead of being discarded.
    fn keeps_on_read_again(_draft: &mut Self::Draft) -> bool {
        false
    }
    /// Pins what a draft that no longer follows the read lacks: the current
    /// version after [`FormSpec::keeps_on_read_again`].
    fn refresh_pin(_draft: &mut Self::Draft, _ctx: &Self::Ctx) {}
    /// The draft after a confirmed record: what the next one keeps.
    fn after_success(_previous: &Self::Draft) -> Self::Draft {
        Self::Draft::default()
    }
}

/// What a submit asks the form to do.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Submission<F, R> {
    /// Problems were found: nothing is sent; the first field with one.
    Invalid(F),
    /// The input changed while an earlier submission is unconfirmed.
    Edited,
    /// A request is in flight.
    Busy,
    /// Upload this original, then submit again.
    Upload(PendingUpload),
    /// Send this request (a retained one, for an unchanged retry).
    Send(Box<R>),
}

/// How an answer ended and the field to focus: the receipt of the record the
/// server confirmed, or the failure's status.
pub(crate) type Settled<F, R> = (Result<R, FormStatus>, Option<F>);

/// How an upload ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Uploaded<F> {
    /// The upload was started before a reset: its answer is dropped.
    Stale,
    /// The reference is kept; submit again.
    Done,
    /// Nothing was sent; the field to focus, if the refusal names one.
    Failed(Option<F>),
}

/// A form's state, kept by the topic frame so it outlives a move between the
/// topic's screens: the draft, its problems, the status line and the retained
/// request. Every rule of what a submit, an edit, a result or a reload does is
/// a method here, with no signal in it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FormModel<S: FormSpec> {
    pub(crate) draft: S::Draft,
    /// Whether `draft` is not what the member typed but what the read says
    /// (see [`FormSpec::FOLLOWS_READ`]); the first edit or submit pins it.
    pub(crate) following: bool,
    pub(crate) issues: Issues<S::Field>,
    pub(crate) status: Option<FormStatus>,
    /// The retained request; its `conflicted` flag, not the status line, says
    /// the draft is a rejected one that an explicit reload discards.
    pub(crate) retry: Retry<S::Request>,
    /// Whether the original is being uploaded before the request.
    pub(crate) uploading: bool,
    pub(crate) applied_reload: Option<u64>,
    /// Bumped by every reset: a request sent before it is a stale one, and
    /// its late answer settles nothing.
    pub(crate) generation: u64,
    /// The draft this form started from (the default, or what the kind keeps
    /// after a confirmed record): `draft` differing from it is the member's
    /// own input (see [`FormModel::holds_input`]).
    pub(crate) start: S::Draft,
    /// The stage the request in flight last reported; gone once it settles.
    pub(crate) progress: Option<ProgressShown>,
}

impl<S: FormSpec> Default for FormModel<S> {
    fn default() -> Self {
        Self {
            draft: S::Draft::default(),
            start: S::Draft::default(),
            following: S::FOLLOWS_READ,
            issues: Issues::none(),
            status: None,
            retry: Retry::new(),
            uploading: false,
            applied_reload: None,
            generation: 0,
            progress: None,
        }
    }
}

impl<S: FormSpec> FormModel<S> {
    /// Back to nothing (a refusal of the topic); a request still in flight
    /// belongs to the generation before and is dropped when it answers.
    pub(crate) fn reset(&mut self) {
        let next = self.generation + 1;
        *self = Self::default();
        self.generation = next;
    }

    /// A stage the request of `generation` reported while it is in flight.
    /// A request sent before a reset, or one that already settled, says
    /// nothing.
    pub(crate) fn progressed(&mut self, generation: u64, shown: ProgressShown) {
        if generation == self.generation && self.retry.pending {
            self.progress = Some(shown);
        }
    }

    /// Whether the form is working: uploading the original or waiting for the
    /// answer.
    pub(crate) fn busy(&self) -> bool {
        self.retry.pending || self.uploading
    }

    /// Whether a request of this form is in flight, its original is being
    /// uploaded or its outcome is unknown: the form stays where the member
    /// can confirm it, whatever the read says.
    pub(crate) fn unsettled(&self) -> bool {
        self.retry.pending || self.retry.unknown || self.uploading
    }

    /// Whether the member has changed this form from where it started: the
    /// first touch of a form that follows the read (it stays so after the
    /// value is put back, which is the careful side), otherwise a draft that
    /// differs from the one it started with. A read, a reload and a
    /// confirmed record leave nothing here that the member did not write.
    pub(crate) fn holds_input(&self) -> bool {
        if S::FOLLOWS_READ {
            !self.following
        } else {
            self.draft != self.start
        }
    }

    /// The draft as drawn: the member's, or the read's while untouched.
    pub(crate) fn shown(&self, ctx: &S::Ctx) -> S::Draft {
        if self.following {
            S::initial(ctx)
        } else {
            self.draft.clone()
        }
    }

    /// The first touch pins what the draft was drafted against (the target's
    /// version, a review's citation baseline); after it the read no longer
    /// moves the draft, except for what a kind asks to be pinned again.
    pub(crate) fn pin(&mut self, ctx: &S::Ctx) {
        if self.following {
            self.draft = S::initial(ctx);
            self.following = false;
        } else {
            S::refresh_pin(&mut self.draft, ctx);
        }
    }

    /// Whether `generation` is a reload this model has not seen.
    pub(crate) fn reload_is_new(&self, generation: u64) -> bool {
        self.applied_reload != Some(generation)
    }

    /// An explicit read again discards only a conflicted draft (never a live
    /// refresh) and forgets only a conflicted request; an in-flight or unknown
    /// one keeps its exact request. A discarded revision starts from the
    /// current values again; a kind that keeps its conflicted draft keeps it
    /// and only clears what the conflict said.
    pub(crate) fn observe_reload(&mut self, generation: u64) {
        let seen = self.applied_reload.replace(generation);
        if seen.is_none() || seen == Some(generation) {
            return;
        }
        if self.retry.conflicted {
            if !S::keeps_on_read_again(&mut self.draft) {
                self.draft = S::Draft::default();
                self.following = S::FOLLOWS_READ;
            }
            self.issues = Issues::none();
            self.status = None;
        }
        self.retry.reloaded();
    }

    /// Applies an edit: the edited field's problem goes, and with a change of
    /// a field that decides which others apply so does every problem that no
    /// longer applies (a server refusal keeps its sentence until its own
    /// field is edited); a count that was shown follows.
    pub(crate) fn edit(&mut self, edit: S::Edit) {
        let field = S::apply(&mut self.draft, edit);
        self.issues.clear(field);
        if S::revalidates(field) {
            let current = S::validate(&self.draft);
            self.issues.retain(|issue| {
                matches!(issue.message, Msg::Refused(_))
                    || current.message_of(issue.field).is_some()
            });
        }
        if matches!(self.status, Some(FormStatus::Invalid(_))) {
            self.status = (!self.issues.is_empty()).then(|| FormStatus::Invalid(self.issues.len()));
        }
    }

    /// Applies an edit the product itself supplies — the sharing policy's
    /// default reaching a form: the same edit reaches the starting baseline
    /// too (only where the baseline still takes it, which the spec's `apply`
    /// decides), so [`FormModel::holds_input`] does not count the product's
    /// choice as the member's unsent input. Only the supplied field moves:
    /// whatever the member has edited elsewhere keeps counting, and a member's
    /// explicit value still wins over a default that arrives late.
    pub(crate) fn edit_implied(&mut self, edit: S::Edit)
    where
        S::Edit: Clone,
    {
        let before = self.draft.clone();
        self.edit(edit.clone());
        if self.draft != before {
            S::apply(&mut self.start, edit);
        }
    }

    /// The preview step of a form that sends from a preview: every problem
    /// of the visible fields at once, in field order, the first one returned
    /// for the focus. It sends nothing and leaves the retained request as it
    /// is (the send step compares with it). A draft without problems clears
    /// the count a former review showed.
    pub(crate) fn review(&mut self) -> Option<S::Field> {
        let found = S::validate(&self.draft);
        match found.first() {
            Some(first) => {
                let field = first.field;
                self.status = Some(FormStatus::Invalid(found.len()));
                self.issues = found;
                Some(field)
            }
            None => {
                self.issues = Issues::none();
                if matches!(self.status, Some(FormStatus::Invalid(_))) {
                    self.status = None;
                }
                None
            }
        }
    }

    /// One submit. An unconfirmed earlier submission is checked first: only
    /// the same input confirms it, a changed one (valid or not) is not sent and
    /// moves no focus. A draft that fails the rules is never the input that
    /// was sent (that one passed them), whatever its request would encode: a
    /// missing choice has no value of its own, and trimming can hide a
    /// refused character, so no request is made of it to compare. Otherwise
    /// every problem is found before anything is sent, and an original that
    /// is not uploaded yet is uploaded before the request.
    pub(crate) fn submit(&mut self, topic_id: Uuid) -> Submission<S::Field, S::Request> {
        if self.retry.pending || self.uploading {
            return Submission::Busy;
        }
        if self.retry.unknown {
            if !S::validate(&self.draft).is_empty() {
                self.status = Some(FormStatus::UnconfirmedEdited);
                return Submission::Edited;
            }
        } else {
            let found = S::validate(&self.draft);
            if let Some(first) = found.first() {
                let field = first.field;
                self.status = Some(FormStatus::Invalid(found.len()));
                self.issues = found;
                return Submission::Invalid(field);
            }
            if let Some(upload) = S::upload(&self.draft) {
                self.uploading = true;
                self.issues = Issues::none();
                self.status = None;
                return Submission::Upload(upload);
            }
        }
        let candidate = S::request(topic_id, &self.draft);
        match self.retry.resubmit(0, candidate) {
            Ok(Some(request)) => {
                self.issues = Issues::none();
                self.status = None;
                Submission::Send(Box::new(request))
            }
            Ok(None) => Submission::Busy,
            Err(Edited) => {
                self.status = Some(FormStatus::UnconfirmedEdited);
                Submission::Edited
            }
        }
    }

    /// The upload's answer. A reference is kept for the request (and for an
    /// unchanged retry, which then sends the same request); a failure keeps
    /// the draft and says why. A refusal of the file is tied to the file's
    /// field.
    pub(crate) fn uploaded(
        &mut self,
        generation: u64,
        result: Result<MaterialAttachmentWire, UploadFailure>,
    ) -> Uploaded<S::Field> {
        if generation != self.generation {
            return Uploaded::Stale;
        }
        self.uploading = false;
        match result {
            Ok(attachment) => {
                S::attach(&mut self.draft, attachment);
                Uploaded::Done
            }
            Err(UploadFailure::Rejected(reason)) => {
                let field = S::upload_field(&self.draft);
                self.issues = field
                    .map(|field| {
                        Issues::new(vec![Issue {
                            field,
                            message: Msg::Refused(reason),
                        }])
                    })
                    .unwrap_or_default();
                self.status = Some(FormStatus::Rejected(reason));
                Uploaded::Failed(field)
            }
            Err(UploadFailure::NotFound) => {
                self.status = Some(FormStatus::TopicUnavailable);
                Uploaded::Failed(None)
            }
            Err(UploadFailure::Unavailable) => {
                self.status = Some(FormStatus::UploadUnavailable);
                Uploaded::Failed(None)
            }
        }
    }

    /// What a confirmed record leaves: the draft that follows is a new one,
    /// and what was asked of the old one (a file being read) must not answer
    /// it, though its counters start again.
    fn confirmed(&mut self) {
        self.retry.succeeded();
        self.generation += 1;
        self.draft = S::after_success(&self.draft);
        self.start = self.draft.clone();
        self.following = S::FOLLOWS_READ;
        self.issues = Issues::none();
        self.status = None;
    }

    /// A read that holds the record settles a request whose answer was lost
    /// (its outcome unknown): there is nothing left to confirm. `false` when
    /// no such request is retained.
    pub(crate) fn confirmed_by_read(&mut self) -> bool {
        if !self.retry.unknown {
            return false;
        }
        self.confirmed();
        true
    }

    /// The server's answer. Only a confirmed record clears the draft (the next
    /// one starts from what the kind keeps, or the read again); every failure
    /// keeps it. Returns how it ended and the field to focus. `None` when the
    /// request was sent before a reset: its answer is dropped.
    pub(crate) fn settle(
        &mut self,
        generation: u64,
        result: Result<Receipt<S>, ServerFnError>,
    ) -> Option<Settled<S::Field, Receipt<S>>> {
        if generation != self.generation {
            return None;
        }
        // However it ended, nothing is under way any more.
        self.progress = None;
        Some(match result {
            Ok(recorded) => {
                self.confirmed();
                (Ok(recorded), None)
            }
            Err(error) => {
                self.retry.failed(&failure(&error));
                let failed = classify(&error);
                if let FormStatus::Rejected(rejection) = failed {
                    S::after_refusal(&mut self.draft, rejection);
                    // Keep the command if the outcome is uncertain. An
                    // explicit retry after a settled model failure is new work.
                    if rejection.settled_model_failure()
                        || (S::forgets_refused()
                            && !rejection.is(MessageCodeWire::NotFound)
                            && !rejection.is(MessageCodeWire::CallInterrupted))
                    {
                        self.retry.request = None;
                    }
                }
                let tied = match &failed {
                    FormStatus::Rejected(rejection) => S::server_field_in(&self.draft, *rejection)
                        .map(|field| {
                            Issues::new(vec![Issue {
                                field,
                                message: Msg::Refused(*rejection),
                            }])
                        }),
                    _ => None,
                }
                .unwrap_or_default();
                let target = tied.first().map(|issue| issue.field);
                self.issues = tied;
                self.status = Some(failed.clone());
                (Err(failed), target)
            }
        })
    }
}

/// Whether an action's form is drawn: the read allows it, or a request of the
/// form is in flight or its outcome unknown (a withdrawal whose answer was
/// lost may already be recorded; the form that confirms it must not vanish
/// with the permission).
pub(crate) fn action_offered<S: FormSpec>(allowed: bool, model: &FormModel<S>) -> bool {
    allowed || model.unsettled()
}

/// One form's frame state: its model and the on-demand state of the section
/// that holds it.
pub(crate) struct FormSlot<S: FormSpec> {
    pub(crate) model: Signal<FormModel<S>>,
    pub(crate) on_demand: Signal<OnDemand>,
}

impl<S: FormSpec> Clone for FormSlot<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S: FormSpec> Copy for FormSlot<S> {}

impl<S: FormSpec> PartialEq for FormSlot<S> {
    fn eq(&self, other: &Self) -> bool {
        self.model == other.model && self.on_demand == other.on_demand
    }
}

/// What the frame sends for one form: where its answer settles, and the
/// form's id base for the focus that follows it.
pub(crate) enum Outgoing<S: FormSpec> {
    /// An original to upload; the request follows its reference.
    Upload {
        key: Uuid,
        generation: u64,
        base: String,
        topic_id: Uuid,
        upload: PendingUpload,
    },
    Send {
        key: Uuid,
        generation: u64,
        base: String,
        request: S::Request,
    },
}

/// The frame's states of one kind of form, by target (the claim, objection or
/// invariant it is about; the nil id for a form of the topic itself). A state
/// appears when its form is first opened or touched and lives with the frame:
/// leaving the evidence screen, closing the form or a failed read keeps it.
/// The frame sends the requests, so an answer that arrives while the screen is
/// away still settles the state.
pub(crate) struct FormStore<S: FormSpec> {
    answers: Answers<S>,
    owner: ScopeId,
    send: Callback<Outgoing<S>>,
    #[cfg(all(test, feature = "server"))]
    expanded: bool,
}

impl<S: FormSpec> Clone for FormStore<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S: FormSpec> Copy for FormStore<S> {}

impl<S: FormSpec> PartialEq for FormStore<S> {
    fn eq(&self, other: &Self) -> bool {
        self.answers.slots == other.answers.slots
            && self.owner == other.owner
            && self.send == other.send
    }
}

/// What a request remembers of the screen when it is sent: the visit it was
/// sent in and the count of explicit focus handoffs (the work mode switch)
/// made so far. Its confirmation says and focuses nothing in a later visit,
/// and moves no focus once the member has handed the focus on since.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Sent {
    pub(crate) visit: u64,
    pub(crate) handoff: u64,
}

/// Where the server's answers to one kind of form's requests settle: the
/// forms' states, the read a confirmation starts again and whom else the
/// frame tells of it.
struct Answers<S: FormSpec> {
    slots: Signal<BTreeMap<Uuid, FormSlot<S>>>,
    revision: Signal<u64>,
    confirmed: Option<Callback<(Uuid, Receipt<S>)>>,
}

impl<S: FormSpec> Clone for Answers<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S: FormSpec> Copy for Answers<S> {}

impl<S: FormSpec> Answers<S> {
    /// The server's answer to `request`, sent for the form of `key` at
    /// `generation` (`base` is the form's id base) in visit `sent_visit` of
    /// the screen: the form's state settles;
    /// a confirmed record closes the form, asks for the focus to go to what
    /// the receipt names, is told with its receipt to whom the store tells
    /// it, starts the read again and returns the focus to the opening button;
    /// a failure focuses the field its sentence is tied to. A confirmation
    /// whose request was sent in an earlier visit still settles and lands in
    /// the list but says nothing and moves no focus in the visit that is
    /// there now. An answer to a request sent before a reset settles nothing.
    fn answered(
        self,
        key: Uuid,
        generation: u64,
        base: &str,
        request: &S::Request,
        result: Result<Receipt<S>, ServerFnError>,
        sent: Sent,
    ) {
        let Some(slot) = self.slots.peek().get(&key).copied() else {
            return;
        };
        let (mut model, mut on_demand) = (slot.model, slot.on_demand);
        let Some((settled, focus)) = model.write().settle(generation, result) else {
            return;
        };
        match settled {
            Ok(receipt) => {
                if let Some(landing) = request.landing(&receipt) {
                    on_demand.write().committed_in(
                        landing,
                        sent.visit,
                        sent.handoff == crate::section_scroll::handoff_epoch(),
                    );
                }
                if let Some(confirmed) = self.confirmed {
                    confirmed.call((key, receipt));
                }
                let mut revision = self.revision;
                revision += 1;
                if on_demand.peek().visit == sent.visit
                    && sent.handoff == crate::section_scroll::handoff_epoch()
                {
                    crate::section_scroll::focus_element_when_settled(&format!("{base}-toggle"));
                }
            }
            Err(status) => {
                on_demand.write().settled(Err(&status));
                if let Some(field) = focus {
                    crate::section_scroll::focus_field_when_drawn(&S::field_id(field, base));
                }
            }
        }
    }
}

/// Sends what the frame was asked to send and settles the form's state with
/// the answer: an upload is followed by the request that carries its
/// reference, and the request's answer is [`Answers::answered`].
async fn drive<S: FormSpec>(answers: Answers<S>, first: Outgoing<S>) {
    let sent_visit = match &first {
        Outgoing::Upload { key, .. } | Outgoing::Send { key, .. } => answers
            .slots
            .peek()
            .get(key)
            .copied()
            .map_or(0, |slot| slot.on_demand.peek().visit),
    };
    let sent = Sent {
        visit: sent_visit,
        handoff: crate::section_scroll::handoff_epoch(),
    };
    let mut outgoing = first;
    loop {
        match outgoing {
            Outgoing::Upload {
                key,
                generation,
                base,
                topic_id,
                upload,
            } => {
                let result = upload_original(
                    topic_id,
                    upload.target_material_id,
                    &upload.filename,
                    &upload.bytes,
                )
                .await;
                let Some(slot) = answers.slots.peek().get(&key).copied() else {
                    return;
                };
                let mut model = slot.model;
                let uploaded = model.write().uploaded(generation, result);
                match uploaded {
                    Uploaded::Stale => return,
                    Uploaded::Failed(field) => {
                        if let Some(field) = field {
                            crate::section_scroll::focus_field_when_drawn(&S::field_id(
                                field, &base,
                            ));
                        }
                        return;
                    }
                    Uploaded::Done => {
                        let submission = model.write().submit(topic_id);
                        match submission {
                            Submission::Send(request) => {
                                outgoing = Outgoing::Send {
                                    key,
                                    generation,
                                    base,
                                    request: *request,
                                };
                            }
                            Submission::Invalid(field) => {
                                crate::section_scroll::focus_field_when_drawn(&S::field_id(
                                    field, &base,
                                ));
                                return;
                            }
                            Submission::Upload(_) | Submission::Edited | Submission::Busy => {
                                return;
                            }
                        }
                    }
                }
            }
            Outgoing::Send {
                key,
                generation,
                base,
                request,
            } => {
                let slots = answers.slots;
                let report = move |shown: ProgressShown| {
                    if let Some(slot) = slots.peek().get(&key).copied() {
                        let mut model = slot.model;
                        model.write().progressed(generation, shown);
                    }
                };
                let result = request.clone().send_reporting(report).await;
                answers.answered(key, generation, &base, &request, result, sent);
                return;
            }
        }
    }
}

/// The store of one kind of form, created once per topic by the topic frame.
pub(crate) fn use_form_store<S: FormSpec>(workbench_revision: Signal<u64>) -> FormStore<S> {
    use_form_store_with(workbench_revision, None)
}

/// [`use_form_store`] for a form whose confirmation the frame also tells
/// elsewhere: `confirmed` is called, in the frame, with the form's key and the
/// receipt the server answered with, once a request is confirmed (never for
/// an answer that belongs to a generation before a reset).
pub(crate) fn use_form_store_with<S: FormSpec>(
    workbench_revision: Signal<u64>,
    confirmed: Option<Callback<(Uuid, Receipt<S>)>>,
) -> FormStore<S> {
    let answers = Answers {
        slots: use_signal(BTreeMap::<Uuid, FormSlot<S>>::new),
        revision: workbench_revision,
        confirmed,
    };
    let owner = dioxus::core::current_scope_id();
    let send = use_callback(move |outgoing: Outgoing<S>| {
        spawn(drive::<S>(answers, outgoing));
    });
    let store = FormStore {
        answers,
        owner,
        send,
        #[cfg(all(test, feature = "server"))]
        expanded: try_consume_context::<crate::test_support::ExpandedDisclosures>()
            .is_some_and(|expanded| expanded.0),
    };
    crate::work_mode::use_held_input(move || store.pending());
    store
}

impl<S: FormSpec> FormStore<S> {
    /// The state of the form for `key`, made when first asked for.
    pub(crate) fn slot(self, key: Uuid) -> FormSlot<S> {
        if let Some(slot) = self.answers.slots.peek().get(&key).copied() {
            return slot;
        }
        let on_demand = OnDemand::default();
        #[cfg(all(test, feature = "server"))]
        let on_demand = {
            let mut on_demand = on_demand;
            if self.expanded {
                on_demand.opened();
            }
            on_demand
        };
        let slot = FormSlot {
            model: Signal::new_in_scope(FormModel::default(), self.owner),
            on_demand: Signal::new_in_scope(on_demand, self.owner),
        };
        let mut slots = self.answers.slots;
        slots.write().insert(key, slot);
        slot
    }

    /// The state of the form for `key` sharing the on-demand state of a form
    /// of another kind that opens and closes with it (a branch of one form).
    /// Made once; the first call decides.
    pub(crate) fn slot_sharing(self, key: Uuid, on_demand: Signal<OnDemand>) -> FormSlot<S> {
        if let Some(slot) = self.answers.slots.peek().get(&key).copied() {
            return slot;
        }
        let slot = FormSlot {
            model: Signal::new_in_scope(FormModel::default(), self.owner),
            on_demand,
        };
        let mut slots = self.answers.slots;
        slots.write().insert(key, slot);
        slot
    }

    /// Whether a request of any of the store's forms is under way (read in
    /// an effect, it follows every form that is made later too).
    pub(crate) fn any_busy(self) -> bool {
        let slots = self.answers.slots.read();
        slots.values().any(|slot| slot.model.read().busy())
    }

    /// The forms of the store whose request is in flight or whose outcome is
    /// unknown, by key. Read in a component, it follows the state of every
    /// form already made (a form settling or losing its answer); the forms
    /// themselves are listed as they are now.
    pub(crate) fn unsettled(self) -> Vec<(Uuid, FormSlot<S>)> {
        let slots: Vec<(Uuid, FormSlot<S>)> = self
            .answers
            .slots
            .peek()
            .iter()
            .map(|(key, slot)| (*key, *slot))
            .collect();
        slots
            .into_iter()
            .filter(|(_, slot)| slot.model.read().unsettled())
            .collect()
    }

    /// What the simple view would hide of this store's forms: a request in
    /// flight or without a known result counts once, ahead of edited input.
    pub(crate) fn pending(self) -> crate::work_mode::Held {
        self.answers
            .slots
            .read()
            .values()
            .fold(crate::work_mode::Held::default(), |held, slot| {
                let model = slot.model.read();
                held + if model.unsettled() {
                    crate::work_mode::Held {
                        unsent: 0,
                        unconfirmed: 1,
                    }
                } else if model.holds_input() {
                    crate::work_mode::Held {
                        unsent: 1,
                        unconfirmed: 0,
                    }
                } else {
                    crate::work_mode::Held::default()
                }
            })
    }

    /// What a coded refusal of the topic does: nothing protected stays.
    pub(crate) fn reset(self) {
        let slots: Vec<FormSlot<S>> = self.answers.slots.peek().values().copied().collect();
        for slot in slots {
            let (mut model, mut on_demand) = (slot.model, slot.on_demand);
            model.write().reset();
            let (away, visit) = {
                let state = on_demand.peek();
                (state.away, state.visit)
            };
            on_demand.set(OnDemand {
                away,
                visit,
                ..OnDemand::default()
            });
        }
    }

    /// An explicit read again, seen by the frame whether or not a screen shows
    /// the form: a conflicted draft is discarded now, and a request still in
    /// flight keeps its place, so an answer that conflicts later is not
    /// mistaken for one an earlier read again already covered.
    pub(crate) fn observe_reload(self, generation: u64) {
        let slots: Vec<FormSlot<S>> = self.answers.slots.peek().values().copied().collect();
        for slot in slots {
            let mut model = slot.model;
            if model.peek().reload_is_new(generation) {
                model.write().observe_reload(generation);
            }
        }
    }

    /// The answer the frame settles a sent request with (what the store's
    /// task does once the server answered), for the tests that cannot reach
    /// a server: the configured confirmation and read again included.
    #[cfg(test)]
    pub(crate) fn answered(
        self,
        key: Uuid,
        generation: u64,
        base: &str,
        request: &S::Request,
        result: Result<Receipt<S>, ServerFnError>,
    ) {
        let sent_visit = self
            .answers
            .slots
            .peek()
            .get(&key)
            .map_or(0, |slot| slot.on_demand.peek().visit);
        self.answered_in(key, generation, base, request, result, sent_visit);
    }

    /// [`FormStore::answered_in`] for a request sent in visit `sent.visit`
    /// when the document had made `sent.handoff` focus handoffs.
    #[cfg(test)]
    pub(crate) fn answered_after_handoff(
        self,
        key: Uuid,
        generation: u64,
        base: &str,
        request: &S::Request,
        result: Result<Receipt<S>, ServerFnError>,
        sent: Sent,
    ) {
        self.answers
            .answered(key, generation, base, request, result, sent);
    }

    /// [`FormStore::answered`] for a request sent in visit `sent_visit`.
    #[cfg(test)]
    pub(crate) fn answered_in(
        self,
        key: Uuid,
        generation: u64,
        base: &str,
        request: &S::Request,
        result: Result<Receipt<S>, ServerFnError>,
        sent_visit: u64,
    ) {
        let sent = Sent {
            visit: sent_visit,
            handoff: crate::section_scroll::handoff_epoch(),
        };
        self.answers
            .answered(key, generation, base, request, result, sent);
    }
}

/// A form's handle in a component: the state for its target, sending through
/// the frame, and the rules every form of the kind follows on an edit, a submit
/// and a reload.
pub(crate) struct FormHandle<S: FormSpec> {
    pub(crate) slot: FormSlot<S>,
    key: Uuid,
    topic_id: Uuid,
    base: String,
    send: Callback<Outgoing<S>>,
}

impl<S: FormSpec> Clone for FormHandle<S> {
    fn clone(&self) -> Self {
        Self {
            slot: self.slot,
            key: self.key,
            topic_id: self.topic_id,
            base: self.base.clone(),
            send: self.send,
        }
    }
}

/// The handle of the form of `store` for `key`; it observes the reload
/// generation (an explicit read again discards a conflicted draft).
pub(crate) fn use_form<S: FormSpec>(
    store: FormStore<S>,
    key: Uuid,
    topic_id: Uuid,
    base: String,
    reload_generation: u64,
) -> FormHandle<S> {
    let slot = store.slot(key);
    let mut model = slot.model;
    use_effect(use_reactive!(|reload_generation| {
        if model.peek().reload_is_new(reload_generation) {
            model.write().observe_reload(reload_generation);
        }
    }));
    FormHandle {
        slot,
        key,
        topic_id,
        base,
        send: store.send,
    }
}

impl<S: FormSpec> FormHandle<S> {
    /// The id base of the form's controls.
    pub(crate) fn base(&self) -> String {
        self.base.clone()
    }

    pub(crate) fn topic_id(&self) -> Uuid {
        self.topic_id
    }

    /// The draft, problems, status line and busy flag to draw.
    pub(crate) fn shown(
        &self,
        ctx: &S::Ctx,
    ) -> (S::Draft, Issues<S::Field>, Option<FormStatus>, bool) {
        let model = self.slot.model.read();
        (
            model.shown(ctx),
            model.issues.clone(),
            model.status.clone(),
            model.busy(),
        )
    }

    /// The stage the form's request in flight last reported.
    pub(crate) fn progress(&self) -> Option<ProgressShown> {
        self.slot.model.read().progress
    }

    pub(crate) fn edit(&self, ctx: &S::Ctx, edit: S::Edit) {
        let mut model = self.slot.model;
        let mut model = model.write();
        model.pin(ctx);
        model.edit(edit);
    }

    /// The product-supplied variant of [`FormHandle::edit`]: the starting
    /// baseline follows what an untouched form is given (see
    /// [`FormModel::edit_implied`]).
    pub(crate) fn edit_implied(&self, ctx: &S::Ctx, edit: S::Edit)
    where
        S::Edit: Clone,
    {
        let mut model = self.slot.model;
        let mut model = model.write();
        model.pin(ctx);
        model.edit_implied(edit);
    }

    /// The preview step: every problem of the draft is shown at once and the
    /// first takes the focus. `true` when the draft has none (the preview may
    /// open); nothing is sent.
    pub(crate) fn review(&self, ctx: &S::Ctx) -> bool {
        let mut model = self.slot.model;
        let first = {
            let mut model = model.write();
            model.pin(ctx);
            model.review()
        };
        match first {
            Some(field) => {
                crate::section_scroll::focus_field_when_drawn(&S::field_id(field, &self.base));
                false
            }
            None => true,
        }
    }

    /// Submits; an invalid draft moves the focus to its first problem.
    pub(crate) fn submit(&self, ctx: &S::Ctx) {
        let mut model = self.slot.model;
        let submission = {
            let mut model = model.write();
            model.pin(ctx);
            model.submit(self.topic_id)
        };
        let generation = model.peek().generation;
        match submission {
            Submission::Invalid(field) => {
                crate::section_scroll::focus_field_when_drawn(&S::field_id(field, &self.base));
            }
            Submission::Send(request) => self.send.call(Outgoing::Send {
                key: self.key,
                generation,
                base: self.base.clone(),
                request: *request,
            }),
            Submission::Upload(upload) => self.send.call(Outgoing::Upload {
                key: self.key,
                generation,
                base: self.base.clone(),
                topic_id: self.topic_id,
                upload,
            }),
            Submission::Edited | Submission::Busy => {}
        }
    }
}

#[cfg(all(test, feature = "server"))]
pub(crate) mod tests {
    use super::*;
    use ideapot_wire::workbench::ClaimRelationWire;
    use ideapot_wire::MessageCodeWire;

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    enum Field {
        First,
        Second,
        Third,
    }

    fn issue(field: Field) -> Issue<Field> {
        Issue {
            field,
            message: Msg::ClaimBodyRequired,
        }
    }

    #[test]
    fn issues_keep_field_order_whatever_the_insert_order() {
        let issues = Issues::new(vec![
            issue(Field::Third),
            issue(Field::First),
            issue(Field::Second),
        ]);
        // Whatever order they were found in, the first is the first on screen.
        assert_eq!(issues.first().map(|issue| issue.field), Some(Field::First));
        assert_eq!(issues.len(), 3);

        let mut issues = issues;
        issues.clear(Field::First);
        assert_eq!(issues.first().map(|issue| issue.field), Some(Field::Second));
        issues.clear(Field::Second);
        issues.clear(Field::Third);
        assert!(issues.is_empty());
    }

    fn coded(message: &str) -> ServerFnError {
        ServerFnError::ServerError {
            message: message.into(),
            code: 500,
            details: Some(ideapot_wire::refusal_details(
                MessageCodeWire::TopicUnavailable,
            )),
        }
    }

    fn plain(message: &str) -> ServerFnError {
        ServerFnError::ServerError {
            message: message.into(),
            code: 500,
            details: None,
        }
    }

    /// The refusal the test forms tie to their text field.
    fn purpose_required() -> MessageCodeWire {
        MessageCodeWire::Required {
            field: ideapot_wire::RefusalFieldWire::Purpose,
        }
    }

    /// The refusal the upload form ties to its file field.
    fn image_too_large() -> MessageCodeWire {
        MessageCodeWire::OriginalTooLarge {
            kind: ideapot_wire::OriginalKindWire::Image,
        }
    }

    #[test]
    fn classify_reads_the_refusal_code_before_the_message() {
        // The code decides, whatever the message says.
        for message in ["request denied", "unauthenticated", "anything else"] {
            assert_eq!(
                classify(&coded(message)),
                FormStatus::TopicUnavailable,
                "{message}"
            );
        }
        // No code: the message is never read as a refusal of the topic, and
        // a sentence without a code (an older server's) says nothing of
        // whether the request was recorded.
        assert_eq!(classify(&plain("not found")), FormStatus::Unknown);
        assert_eq!(
            classify(&plain(
                "Context changed since you loaded it; reload to compare"
            )),
            FormStatus::Unknown
        );
        // A code this build does not know is a generic refusal of the
        // submission, not "topic unavailable".
        for raw in [
            r#"{"schema_version":1,"code":"SomethingNew"}"#,
            r#"{"schema_version":2,"code":"TopicUnavailable"}"#,
        ] {
            let error = ServerFnError::ServerError {
                message: "SomethingNew".into(),
                code: 500,
                details: Some(serde_json::from_str(raw).expect("json")),
            };
            assert_eq!(
                classify(&error),
                FormStatus::Rejected(Rejection::unknown()),
                "{raw}"
            );
        }
        // A code decides: the shared conflict, a refusal a screen words, and
        // an unreachable service (an unknown outcome).
        assert_eq!(
            classify(&crate::test_support::coded(MessageCodeWire::ContextChanged)),
            FormStatus::Conflict
        );
        let required = MessageCodeWire::Required {
            field: ideapot_wire::RefusalFieldWire::ClaimBody,
        };
        assert_eq!(
            classify(&crate::test_support::coded(required)),
            FormStatus::Rejected(Rejection::of(required))
        );
        assert_eq!(
            classify(&crate::test_support::coded(MessageCodeWire::Unavailable)),
            FormStatus::Unknown
        );
        assert_eq!(
            classify(&ServerFnError::Request(
                dioxus::fullstack::RequestError::Connect("down".into())
            )),
            FormStatus::Unknown
        );
    }

    #[test]
    fn on_demand_closes_and_targets_only_after_commit() {
        let id = Uuid::now_v7();
        let landing = Landing::Claim { id, past: None };
        let mut form = OnDemand::default();
        form.opened();
        assert!(form.open);

        // No failure closes the form or aims the focus.
        for status in [
            FormStatus::Unknown,
            FormStatus::Invalid(2),
            FormStatus::Rejected(Rejection::unknown()),
            FormStatus::Conflict,
            FormStatus::UnconfirmedEdited,
            FormStatus::TopicUnavailable,
        ] {
            form.settled(Err(&status));
            assert!(form.open, "{status:?}");
            assert!(!form.recorded, "{status:?}");
            assert_eq!(form.focus_pending, None, "{status:?}");
        }

        form.settled(Ok(landing.clone()));
        assert!(!form.open);
        assert!(form.recorded);
        assert_eq!(form.focus_pending, Some(landing));

        form.focus_applied();
        assert_eq!(form.focus_pending, None);
        assert!(form.recorded, "the sentence outlives the focus");

        form.opened();
        assert!(form.open);
        assert!(!form.recorded);
    }

    #[test]
    fn a_status_says_its_catalog_sentence_with_its_tone() {
        assert_eq!(FormStatus::Invalid(2).message(), Msg::FormInvalid(2));
        assert_eq!(FormStatus::Unknown.message(), Msg::FormUnknown);
        assert_eq!(
            FormStatus::Conflict.message(),
            Msg::FormRejected(Rejection::of(MessageCodeWire::ContextChanged))
        );
        assert_eq!(FormStatus::UnconfirmedEdited.tone(), Tone::Warning);
        assert_eq!(FormStatus::Unknown.tone(), Tone::Error);
    }

    // ── The shared model, on a small form of its own ──

    #[derive(Debug, Clone, PartialEq)]
    struct Note;

    #[derive(Debug, Clone, Default, PartialEq)]
    struct NoteDraft {
        text: String,
        reason: String,
        version: u64,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    enum NoteField {
        Text,
        Reason,
    }

    enum NoteEdit {
        Text(String),
        Reason(String),
    }

    /// What the read says: the current text and its version.
    type NoteCtx = (String, u64);

    impl FormSpec for Note {
        type Draft = NoteDraft;
        type Field = NoteField;
        type Edit = NoteEdit;
        type Ctx = NoteCtx;
        type Request = WorkbenchCommandWire;
        const FOLLOWS_READ: bool = true;

        fn initial(ctx: &NoteCtx) -> NoteDraft {
            NoteDraft {
                text: ctx.0.clone(),
                reason: String::new(),
                version: ctx.1,
            }
        }

        fn apply(draft: &mut NoteDraft, edit: NoteEdit) -> NoteField {
            match edit {
                NoteEdit::Text(text) => {
                    draft.text = text;
                    NoteField::Text
                }
                NoteEdit::Reason(reason) => {
                    draft.reason = reason;
                    NoteField::Reason
                }
            }
        }

        fn validate(draft: &NoteDraft) -> Issues<NoteField> {
            let mut issues = Vec::new();
            if draft.reason.trim().is_empty() {
                issues.push(Issue {
                    field: NoteField::Reason,
                    message: Msg::ClaimBodyRequired,
                });
            }
            if draft.text.trim().is_empty() {
                issues.push(Issue {
                    field: NoteField::Text,
                    message: Msg::ClaimBodyRequired,
                });
            }
            Issues::new(issues)
        }

        fn revalidates(_: NoteField) -> bool {
            false
        }

        fn request(topic_id: Uuid, draft: &NoteDraft) -> WorkbenchCommandWire {
            workbench_request(
                topic_id,
                WorkbenchActionWire::RevisePurpose {
                    purpose_version: draft.version,
                    purpose: draft.text.clone(),
                    reason: draft.reason.clone(),
                },
            )
        }

        fn field_id(field: NoteField, base: &str) -> String {
            match field {
                NoteField::Text => format!("{base}-text"),
                NoteField::Reason => format!("{base}-reason"),
            }
        }

        fn server_field(refusal: Rejection) -> Option<NoteField> {
            refusal.is(purpose_required()).then_some(NoteField::Text)
        }
    }

    type NoteModel = FormModel<Note>;

    #[test]
    fn held_input_counts_only_what_the_member_changed() {
        let mut plain = DocModel::default();
        assert!(!plain.holds_input());
        plain.edit(DocEdit::Reason("typed".into()));
        assert!(plain.holds_input());
        plain.edit(DocEdit::Reason(String::new()));
        assert!(!plain.holds_input());
        let mut following = NoteModel::default();
        assert!(!following.holds_input());
        // Pinning at the default value still counts: following is deliberately
        // conservative, not merely a comparison with the default draft.
        following.pin(&read("", 0));
        assert!(following.holds_input());
        following.reset();
        assert!(!following.holds_input());
        plain.edit(DocEdit::Kind("kept kind".into()));
        let generation = plain.generation;
        plain.settle(generation, Ok(Uuid::from_u128(1)));
        assert_eq!(plain.draft.kind, "kept kind");
        assert!(
            !plain.holds_input(),
            "after_success is the next starting draft"
        );
        plain.edit(DocEdit::Reason("new input".into()));
        plain.reset();
        assert!(!plain.holds_input());
    }

    fn pending_store() -> (VirtualDom, FormStore<Doc>) {
        let dom = VirtualDom::new(|| rsx! {});
        let store = dom.in_scope(ScopeId::ROOT, || FormStore {
            answers: Answers {
                slots: Signal::new(BTreeMap::new()),
                revision: Signal::new(0),
                confirmed: None,
            },
            owner: ScopeId::ROOT,
            send: Callback::new(|_: Outgoing<Doc>| {}),
            #[cfg(feature = "server")]
            expanded: false,
        });
        (dom, store)
    }

    #[test]
    fn a_request_without_a_known_result_is_counted_as_unconfirmed_not_as_input() {
        for state in 0..3 {
            let (dom, store) = pending_store();
            dom.in_runtime(|| {
                let mut slot = store.slot(Uuid::from_u128(1));
                slot.model.write().edit(DocEdit::Reason("typed".into()));
                match state {
                    0 => slot.model.write().retry.pending = true,
                    1 => slot.model.write().retry.unknown = true,
                    _ => slot.model.write().uploading = true,
                }
                assert_eq!(
                    store.pending(),
                    crate::work_mode::Held {
                        unsent: 0,
                        unconfirmed: 1
                    }
                );
            });
        }
    }

    #[test]
    fn a_store_adds_up_its_slots() {
        let (dom, store) = pending_store();
        dom.in_runtime(|| {
            for key in 1..=3 {
                let mut slot = store.slot(Uuid::from_u128(key));
                slot.model.write().edit(DocEdit::Reason("typed".into()));
                if key == 3 {
                    slot.model.write().retry.unknown = true;
                }
            }
            assert_eq!(
                store.pending(),
                crate::work_mode::Held {
                    unsent: 2,
                    unconfirmed: 1
                }
            );
        });
    }

    fn read(text: &str, version: u64) -> NoteCtx {
        (text.to_owned(), version)
    }

    fn touched(model: &mut NoteModel, ctx: &NoteCtx, reason: &str) {
        model.pin(ctx);
        model.edit(NoteEdit::Reason(reason.into()));
    }

    fn sent(model: &mut NoteModel) -> WorkbenchCommandWire {
        match model.submit(Uuid::from_u128(9)) {
            Submission::Send(request) => *request,
            other => panic!("expected a request, got {other:?}"),
        }
    }

    fn lost() -> ServerFnError {
        ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()))
    }

    #[test]
    fn a_model_follows_the_read_until_the_first_edit_and_then_keeps_its_pin() {
        let mut model = NoteModel::default();
        // Untouched: the read is the draft, whatever it becomes.
        assert_eq!(model.shown(&read("Now", 3)).version, 3);
        let later = model.shown(&read("Later", 4));
        assert_eq!((later.text.as_str(), later.version), ("Later", 4));

        // The first edit pins what the draft was drafted against.
        touched(&mut model, &read("Later", 4), "Scope grew");
        let pinned = model.shown(&read("Newest", 5));
        assert_eq!((pinned.text.as_str(), pinned.version), ("Later", 4));
        // And the request carries the pinned version, not the read's.
        let request = sent(&mut model);
        let WorkbenchActionWire::RevisePurpose {
            purpose_version,
            purpose,
            ..
        } = request.action
        else {
            panic!("a purpose revision");
        };
        assert_eq!((purpose_version, purpose.as_str()), (4, "Later"));

        // A confirmed record starts the next draft from the read again.
        let generation = model.generation;
        let _ = model.settle(generation, Ok(Uuid::from_u128(1)));
        assert_eq!(model.shown(&read("Newest", 5)).version, 5);
    }

    #[test]
    fn a_conflicted_draft_returns_to_the_read_on_read_again() {
        let mut model = NoteModel::default();
        model.observe_reload(1);
        touched(&mut model, &read("Mine", 3), "Because");
        sent(&mut model);
        let generation = model.generation;
        let conflict = crate::test_support::coded(ideapot_wire::MessageCodeWire::ContextChanged);
        let _ = model.settle(generation, Err(conflict));
        assert!(model.retry.conflicted);
        // A live refresh of the same read changes nothing.
        model.observe_reload(1);
        assert_eq!(model.shown(&read("Theirs", 4)).text, "Mine");
        // Read again: the discarded draft is the read's current values.
        model.observe_reload(2);
        let shown = model.shown(&read("Theirs", 4));
        assert_eq!((shown.text.as_str(), shown.version), ("Theirs", 4));
        assert!(shown.reason.is_empty());
        assert!(model.issues.is_empty() && model.status.is_none());
        assert_eq!(model.retry, Retry::new());
    }

    #[test]
    fn an_unknown_outcome_is_compared_before_the_rules() {
        let mut model = NoteModel::default();
        touched(&mut model, &read("Mine", 3), "Because");
        let first = sent(&mut model);
        let generation = model.generation;
        let _ = model.settle(generation, Err(lost()));
        // Changed to something the rules refuse: not "invalid", not sent.
        model.edit(NoteEdit::Reason(String::new()));
        assert_eq!(model.submit(Uuid::from_u128(9)), Submission::Edited);
        assert_eq!(model.status, Some(FormStatus::UnconfirmedEdited));
        assert!(model.issues.is_empty());
        // Put back, the retained request goes out again unchanged.
        model.edit(NoteEdit::Reason("Because".into()));
        assert_eq!(sent(&mut model), first);
    }

    #[test]
    fn a_late_answer_after_reset_settles_nothing() {
        for stale in [Err(lost()), Ok(Uuid::from_u128(5))] {
            let mut model = NoteModel::default();
            touched(&mut model, &read("Mine", 3), "Because");
            let _ = sent(&mut model);
            let old = model.generation;
            model.reset();
            assert_ne!(model.generation, old);
            touched(&mut model, &read("Mine", 3), "Typed after");
            assert!(model.settle(old, stale).is_none());
            assert_eq!(model.draft.reason, "Typed after");
            assert_eq!(model.retry, Retry::new());
            assert!(matches!(
                model.submit(Uuid::from_u128(9)),
                Submission::Send(_)
            ));
        }
    }

    /// 14.1: the stage a request reported is shown only while that request
    /// is in flight. However it settles (confirmed, refused, outcome
    /// unknown) the stage is gone, a reset forgets it, and a request of a
    /// generation before a reset, or one not sent, reports nothing.
    #[test]
    fn progress_is_cleared_when_the_request_settles() {
        let shown = ProgressShown {
            job: JobKindWire::PrivateQuestion,
            stage: ProgressStageWire::ModelWait,
            elapsed_s: 2,
        };
        let later = ProgressShown {
            stage: ProgressStageWire::Recording,
            elapsed_s: 4,
            ..shown
        };
        for (result, status) in [
            (Ok(Uuid::from_u128(1)), None),
            (
                Err(crate::test_support::coded(purpose_required())),
                Some(FormStatus::Rejected(Rejection::of(purpose_required()))),
            ),
            (Err(lost()), Some(FormStatus::Unknown)),
        ] {
            let mut model = NoteModel::default();
            touched(&mut model, &read("Mine", 3), "Because");
            // Nothing is under way before the request is sent.
            let generation = model.generation;
            model.progressed(generation, shown);
            assert_eq!(model.progress, None);
            let _ = sent(&mut model);
            model.progressed(generation, shown);
            assert_eq!(model.progress, Some(shown));
            model.progressed(generation, later);
            assert_eq!(model.progress, Some(later));
            assert!(model.settle(generation, result).is_some());
            assert_eq!(model.progress, None, "{status:?}");
            assert_eq!(model.status, status);
            // A report that comes after its request settled says nothing.
            model.progressed(model.generation, later);
            assert_eq!(model.progress, None, "{status:?}");
        }
        // A reset forgets the stage; the old request's late reports and
        // answer settle nothing.
        let mut model = NoteModel::default();
        touched(&mut model, &read("Mine", 3), "Because");
        let _ = sent(&mut model);
        let old = model.generation;
        model.progressed(old, shown);
        model.reset();
        assert_eq!(model.progress, None);
        touched(&mut model, &read("Mine", 3), "Typed after");
        let _ = sent(&mut model);
        model.progressed(old, later);
        assert_eq!(model.progress, None);
        assert!(model.settle(old, Err(lost())).is_none());
        // Positive control: the request of the current generation shows.
        model.progressed(model.generation, later);
        assert_eq!(model.progress, Some(later));
    }

    #[test]
    fn a_coded_refusal_of_a_submission_keeps_the_draft_and_the_frame() {
        let mut model = NoteModel::default();
        touched(&mut model, &read("Mine", 3), "Because");
        sent(&mut model);
        let generation = model.generation;
        let refusal = crate::routes::topic_refused();
        let (settled, focus) = model
            .settle(generation, Err(refusal))
            .expect("a current request");
        assert_eq!(settled, Err(FormStatus::TopicUnavailable));
        assert_eq!(focus, None, "nothing to focus");
        assert_eq!(model.status, Some(FormStatus::TopicUnavailable));
        assert_eq!(model.draft.reason, "Because", "the draft stays");
        assert_eq!(model.generation, generation, "the frame is not cleared");
        assert!(!model.retry.unknown && !model.retry.conflicted);
        // The same input goes out again as a new submission.
        assert!(matches!(
            model.submit(Uuid::from_u128(9)),
            Submission::Send(_)
        ));
    }

    #[test]
    fn a_rejection_of_a_mapped_sentence_names_its_field_and_other_rejections_none() {
        let mut model = NoteModel::default();
        touched(&mut model, &read("Mine", 3), "Because");
        sent(&mut model);
        let generation = model.generation;
        let (_, focus) = model
            .settle(
                generation,
                Err(crate::test_support::coded(purpose_required())),
            )
            .expect("current");
        assert_eq!(focus, Some(NoteField::Text));
        assert_eq!(
            model.issues.message_of(NoteField::Text),
            Some(&Msg::Refused(Rejection::of(purpose_required())))
        );
        // Editing the field the sentence is on clears it.
        model.edit(NoteEdit::Text("Other".into()));
        assert!(model.issues.is_empty());

        sent(&mut model);
        let generation = model.generation;
        let (_, focus) = model
            .settle(generation, Err(plain("Unmapped validation")))
            .expect("current");
        assert_eq!(focus, None);
        assert!(model.issues.is_empty());
    }

    #[test]
    fn landing_is_drawn_only_when_the_read_holds_the_commit() {
        let (claim_id, objection_id, invariant_id) =
            (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
        let mut claim = fixtures::claim(1, 2);
        claim.objections = vec![fixtures::objection(2, 5)];
        let mut data = fixtures::topic_data(vec![claim]);
        data.invariants = vec![fixtures::invariant(3, 4)];
        data.purpose_version = 3;
        data.relations = vec![ClaimRelationWire {
            claim_id,
            related_claim_id: Uuid::from_u128(9),
            kind: "Depends on".into(),
            status: "unresolved".into(),
        }];
        let drawn =
            |landing: Landing| landing.drawn(&LandingReads::workbench(Rc::new(data.clone())));

        // A new record only has to be there.
        assert!(drawn(Landing::Claim {
            id: claim_id,
            past: None
        }));
        assert!(!drawn(Landing::Claim {
            id: Uuid::from_u128(77),
            past: None
        }));
        // A changed record has to be newer than the version it was drafted at.
        assert!(drawn(Landing::Claim {
            id: claim_id,
            past: Some(1)
        }));
        assert!(!drawn(Landing::Claim {
            id: claim_id,
            past: Some(2)
        }));
        assert!(drawn(Landing::Objection {
            id: objection_id,
            past: Some(4)
        }));
        assert!(!drawn(Landing::Objection {
            id: objection_id,
            past: Some(5)
        }));
        assert!(drawn(Landing::Objection {
            id: objection_id,
            past: None
        }));
        assert!(drawn(Landing::Invariant {
            id: invariant_id,
            past: Some(3)
        }));
        assert!(!drawn(Landing::Invariant {
            id: invariant_id,
            past: Some(4)
        }));
        assert!(drawn(Landing::Purpose { past: 2 }));
        assert!(!drawn(Landing::Purpose { past: 3 }));
        // A relation has no version: all three values must match.
        let relation = |kind: &str, to: u128| Landing::Relation {
            from: claim_id,
            to: Uuid::from_u128(to),
            kind: kind.into(),
        };
        assert!(drawn(relation("Depends on", 9)));
        assert!(!drawn(relation("Disputes", 9)));
        assert!(!drawn(relation("Depends on", 8)));
    }

    #[test]
    fn a_confirmed_request_lands_on_the_record_it_made_or_changed() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let recorded = Uuid::from_u128(40);
        let review = WorkbenchActionWire::ReviewClaim {
            claim_id: a,
            version: 3,
            state: "Uncertainty".into(),
            evidence: vec![],
            condition: None,
            result: "Kept".into(),
            interprets: None,
        };
        assert_eq!(
            landing_of(&review, recorded),
            Some(Landing::Claim {
                id: a,
                past: Some(3)
            })
        );
        let relate = WorkbenchActionWire::RelateClaim {
            claim_id: a,
            related_claim_id: b,
            kind: "Disputes".into(),
        };
        assert_eq!(
            landing_of(&relate, recorded),
            Some(Landing::Relation {
                from: a,
                to: b,
                kind: "Disputes".into()
            })
        );
        // A new objection or invariant is the id the server answered with.
        let raise = WorkbenchActionWire::RaiseObjection {
            claim_id: a,
            version: 1,
            cited_evidence: None,
            reason: "Why".into(),
        };
        assert_eq!(
            landing_of(&raise, recorded),
            Some(Landing::Objection {
                id: recorded,
                past: None
            })
        );
        // A resolution that corrected the claim still lands on the objection.
        let resolve = WorkbenchActionWire::ResolveObjection {
            objection_id: b,
            version: 2,
            claim_version: 1,
            status: "Accepted".into(),
            known_reason: None,
            state: "Uncertainty".into(),
            evidence: vec![],
            condition: None,
            result: "Kept".into(),
        };
        assert_eq!(
            landing_of(&resolve, a),
            Some(Landing::Objection {
                id: b,
                past: Some(2)
            })
        );
        // A material form lands on its material, from the version it was
        // drafted at; a new one on the id the server answered with.
        let withdraw = WorkbenchActionWire::WithdrawMaterial {
            material_id: a,
            reason: "Why".into(),
        };
        assert_eq!(
            landing_of(&withdraw, recorded),
            Some(Landing::MaterialWithdrawn { id: a })
        );
    }

    #[test]
    fn a_deletion_request_lands_on_its_progress_row_and_nowhere_before_it() {
        let id = Uuid::from_u128(0x0456_789a_bcde_f000);
        let landing = Landing::MaterialDeletionRequested { id };
        let mut data = crate::form::tests::fixtures::topic_data(vec![]);
        let reads =
            |data: &TopicWorkbenchWire| LandingReads::workbench(std::rc::Rc::new(data.clone()));
        // The record is still a material, or not in the read at all: no focus yet.
        assert_eq!(landing.resolve(&reads(&data)), None);
        data.pending_deletions
            .push(ideapot_wire::workbench::PendingDeletionWire { material_id: id });
        assert_eq!(
            landing.resolve(&reads(&data)),
            Some(record_anchor("material", &id))
        );
        assert_eq!(
            landing_of(
                &WorkbenchActionWire::RequestMaterialDeletion { material_id: id },
                Uuid::nil()
            ),
            Some(landing)
        );
    }

    #[test]
    fn relation_anchor_keeps_the_dispute_form() {
        let (from, to) = (Uuid::from_u128(1), Uuid::from_u128(2));
        // The two claims are named by their tails, never by their ids.
        assert_eq!(
            relation_anchor("Disputes", from, to),
            format!(
                "relation-disputes-{}-{}",
                record_tail(&from),
                record_tail(&to)
            )
        );
        assert_eq!(
            relation_anchor("Depends on", from, to),
            "relation-depends-on-000000000001-000000000002"
        );
        assert!(!relation_anchor("Disputes", from, to).contains(&from.to_string()));
        // The perspective notice names a dispute by the same anchor.
        assert_eq!(
            relation_anchor("Disputes", from.to_string(), to.to_string()),
            relation_anchor("Disputes", from, to)
        );
    }

    #[derive(Clone, PartialEq)]
    struct Disclosed {
        offered: bool,
        recorded: bool,
    }

    #[component]
    fn DisclosureHarness(shown: Disclosed) -> Element {
        let on_demand = use_signal(|| OnDemand {
            open: false,
            recorded: shown.recorded,
            focus_pending: None,
            ..OnDemand::default()
        });
        rsx! {
            FormDisclosure {
                base: "review-claim-1",
                label: Msg::RecordClaimOpen,
                outcome: Msg::ClaimRecorded,
                offered: shown.offered,
                on_demand,
                data: std::rc::Rc::new(fixtures::topic_data(vec![])),
                p { id: "inside", "the form" }
            }
        }
    }

    fn disclosed(offered: bool, recorded: bool) -> String {
        let mut vdom = VirtualDom::new_with_props(
            DisclosureHarness,
            DisclosureHarnessProps {
                shown: Disclosed { offered, recorded },
            },
        );
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn an_unoffered_toggle_keeps_its_outcome() {
        let html = disclosed(false, true);
        assert!(!html.contains("review-claim-1-toggle"), "{html}");
        assert!(!html.contains("review-claim-1-form"), "{html}");
        assert!(!html.contains("the form"), "{html}");
        assert!(html.contains("id=\"review-claim-1-outcome\""), "{html}");
        assert!(html.contains("Claim recorded."), "{html}");

        // Positive control: offered, the toggle controls the hidden region.
        let html = disclosed(true, true);
        assert!(html.contains("id=\"review-claim-1-toggle\""), "{html}");
        assert!(
            html.contains("aria-controls=\"review-claim-1-form\""),
            "{html}"
        );
        assert!(html.contains("aria-expanded=\"false\""), "{html}");
        let region = &html[html.find("id=\"review-claim-1-form\"").expect("region")..];
        assert!(
            region.starts_with("id=\"review-claim-1-form\" class=\"section stack\" hidden=true"),
            "{html}"
        );
        assert!(html.contains("the form"), "{html}");
        // Nothing recorded, no sentence.
        assert!(!disclosed(true, false).contains("review-claim-1-outcome"));
    }

    // ── The S-07 and S-08 landings, and the opener that is blocked ──

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn understanding_read() -> TopicUnderstandingWire {
        use ideapot_wire::understanding::{AlignmentCheckWire, KeyQuestionWire, StanceWire};
        TopicUnderstandingWire {
            schema_version: 1,
            topic_id: id(100),
            topic_version: 4,
            read_at_micros: 0,
            key_questions: vec![KeyQuestionWire {
                question_id: id(1),
                question: "Question".into(),
                posed_by: "owner".into(),
                posed_at_micros: 0,
            }],
            my_checks: vec![AlignmentCheckWire {
                alignment_id: id(2),
                topic_version: 4,
                answers: vec![],
                reason: "Reason".into(),
                outcome: "Aligned".into(),
                recorded_at_micros: 0,
                invalidation: None,
                context_changed: false,
                invalidation_reasons: vec![],
                personal_answers: vec![],
            }],
            my_stances: vec![StanceWire {
                stance_id: id(3),
                member: "owner".into(),
                topic_version: 4,
                position: "Support".into(),
                reason: "Reason".into(),
                audience: "Holder".into(),
                recorded_at_micros: 0,
            }],
            shared_stances: vec![],
            my_key_questions: None,
        }
    }

    fn agreement_read(wording_version: Option<u64>) -> TopicAgreementWire {
        use ideapot_wire::agreement::{
            ConsensusWire, DecisionStatementWire, DecisionUnderstandingWire, DecisionWordingWire,
            RelatedDecisionMemberWire,
        };
        let statement = |position: &str, topic_version: u64| DecisionStatementWire {
            position: position.into(),
            wording_version: 2,
            topic_version,
            reason: Some("Old reason".into()),
            recorded_at_micros: 0,
        };
        let member = |handle: &str, is_viewer: bool, statement| RelatedDecisionMemberWire {
            handle: handle.into(),
            is_viewer,
            participation_reason: "Related".into(),
            understanding: DecisionUnderstandingWire::NoneYet,
            statement,
        };
        TopicAgreementWire {
            schema_version: 1,
            topic_id: id(100),
            topic_version: 7,
            read_at_micros: 0,
            viewer_related: true,
            decision: wording_version.map(|wording_version| DecisionWordingWire {
                wording_version,
                topic_version: 7,
                wording: "Pilot".into(),
                conditions: None,
                uncertainty: None,
                recorded_by: "owner".into(),
                recorded_at_micros: 0,
                revision_reason: None,
                earlier_versions: vec![],
                premises: vec![],
                premise_review: None,
                premise_chain_truncated: false,
            }),
            // The viewer stated Agree at v7; another member stated Dissent
            // (the same wording and topic version).
            related_members: vec![
                member("owner", true, Some(statement("Agree", 7))),
                member("observer", false, Some(statement("Dissent", 7))),
            ],
            consensus: ConsensusWire {
                outcome: "NotConsensus".into(),
                block_reason: None,
                related: 2,
                agree: 1,
                dissent: 1,
                hold: 0,
                not_stated: 0,
            },
            history: vec![],
            context_change: None,
            official: None,
            premise_candidates: vec![],
            reconsideration: None,
        }
    }

    fn reads(
        understanding: Option<TopicUnderstandingWire>,
        agreement: Option<TopicAgreementWire>,
    ) -> LandingReads {
        LandingReads {
            workbench: None,
            understanding: understanding.map(Rc::new),
            agreement: agreement.map(Rc::new),
            session: None,
            sent: None,
            incoming: None,
            concepts: None,
            impact: None,
            executions: None,
            artifacts: None,
            handoff: None,
            client_relay: None,
            sharing_policy: None,
            notifications: None,
        }
    }

    /// A private session holding a question, an insight and a summary.
    pub(crate) fn session_read() -> AiSessionWire {
        let answer = ideapot_wire::AiAnswerWire {
            evidence: vec![],
            hypotheses: vec![],
            unknowns: vec![],
            inaccessible_evidence_count: 0,
            follow_up: None,
            partial_perspective: Default::default(),
            stale: vec![],
        };
        AiSessionWire {
            claim_drafts: Vec::new(),
            automatic_runs: Vec::new(),
            session_id: id(7).to_string(),
            topic_id: id(8).to_string(),
            question_limit: 5,
            questions_used: 1,
            remaining: 4,
            exhausted: false,
            resumed: false,
            turns: vec![ideapot_wire::AiSessionTurnWire {
                turn_id: id(4).to_string(),
                question: "Q".into(),
                answer: answer.clone(),
                facilitation_mode: None,
            }],
            insights: vec![ideapot_wire::AiInsightWire {
                insight_id: id(5).to_string(),
                body: "B".into(),
            }],
            summaries: vec![ideapot_wire::AiSummaryWire {
                summary_id: id(6).to_string(),
                answer: Some(answer),
                inputs: vec![],
                available: true,
                stale: vec![],
            }],
            breadth_depth_checks: vec![],
            wording_clarifications: vec![],
        }
    }

    /// Every kind of landing, with whether the Official view hides it.
    fn every_landing() -> Vec<(Landing, bool)> {
        vec![
            (
                Landing::Claim {
                    id: id(1),
                    past: None,
                },
                true,
            ),
            (
                Landing::Objection {
                    id: id(1),
                    past: None,
                },
                true,
            ),
            (
                Landing::Invariant {
                    id: id(1),
                    past: None,
                },
                true,
            ),
            (Landing::Purpose { past: 1 }, true),
            (
                Landing::Relation {
                    from: id(1),
                    to: id(2),
                    kind: "DependsOn".into(),
                },
                true,
            ),
            (
                Landing::Material {
                    id: id(1),
                    past: None,
                },
                true,
            ),
            (Landing::MaterialWithdrawn { id: id(1) }, true),
            (Landing::MaterialReported { id: id(1) }, true),
            (Landing::KeyQuestion { id: id(1) }, false),
            (Landing::Check { id: id(2) }, false),
            (Landing::Stance { id: id(3) }, false),
            (Landing::Wording { past: None }, false),
            (
                Landing::Statement {
                    position: "Agree".into(),
                    wording_version: 2,
                    topic_version: 7,
                    reason: "R".into(),
                },
                false,
            ),
            (Landing::Turn { id: id(4) }, false),
            (Landing::Insight { id: id(5) }, false),
            (Landing::Summary { id: id(6) }, false),
            (Landing::SentRequest { id: id(30) }, false),
            (Landing::IncomingState { id: id(31) }, false),
            (Landing::BreadthCheck { id: id(20) }, false),
            (
                Landing::KeyQuestionsAdopted {
                    check: id(20),
                    past: None,
                },
                false,
            ),
            (Landing::Concept { concept: 1 }, false),
            (
                Landing::Meaning {
                    meaning: 1,
                    version: 2,
                },
                false,
            ),
            (
                Landing::ConceptRelation {
                    relation: 1,
                    version: 2,
                },
                false,
            ),
            (Landing::RelationRetracted { relation: 2 }, false),
            (recorded_link(end(1, 1, 1), claim_target(3, 1), &[1]), false),
            (
                Landing::LinkChanged {
                    link: 3,
                    version: 2,
                },
                false,
            ),
            (Landing::LinkRetracted { link: 1 }, false),
            (
                Landing::ScopeObjection {
                    objection: 1,
                    version: 2,
                },
                false,
            ),
            (
                Landing::Execution {
                    number: 1,
                    version: 3,
                },
                false,
            ),
            (Landing::NoChange { reconsideration: 1 }, false),
            (
                Landing::ArtifactDraft {
                    kind: "UX".into(),
                    version: 2,
                },
                false,
            ),
            (
                Landing::ArtifactMarked {
                    kind: "PRD".into(),
                    version: 2,
                },
                false,
            ),
            (Landing::HandoffDelivered { export: 1 }, false),
            (Landing::ClientQuestion { question: 1 }, false),
            (Landing::ClientStatement { statement: 2 }, false),
            (
                Landing::ClientCorrected {
                    statement: 2,
                    version: 2,
                },
                false,
            ),
            (Landing::ClientRelayed { relay: 1 }, false),
            (Landing::ClientNoResponse { no_response: 1 }, false),
            (Landing::ClientResultRelay { result_relay: 1 }, false),
            (Landing::ClientReview { review: 1 }, false),
            (
                Landing::SettingsSharing {
                    scope: SharingScopeKey::Topic,
                    audience: "Topic members".into(),
                },
                false,
            ),
            (
                Landing::SettingsNotifications {
                    expert_requests: NotificationDeliveryWire::Immediate,
                    changes_affecting_me: NotificationDeliveryWire::DailySummary,
                },
                false,
            ),
        ]
    }

    // ── The S-06 landings, on a concepts read of their own ──

    fn end(concept: u64, meaning: u64, version: u64) -> MeaningEndWire {
        MeaningEndWire {
            concept,
            meaning,
            version,
        }
    }

    fn claim_target(handle: u64, version: u64) -> LinkTargetChoiceWire {
        LinkTargetChoiceWire {
            kind: ideapot_wire::concept::LinkTargetKindWire::Claim,
            handle,
            version,
        }
    }

    /// A link recorded from `meaning` to `target` under target snapshot 1
    /// (the snapshot of [`concepts_read`]), drafted against a read that held
    /// the links `known`.
    fn recorded_link(
        meaning: MeaningEndWire,
        target: LinkTargetChoiceWire,
        known: &[u64],
    ) -> Landing {
        Landing::LinkRecorded {
            meaning,
            target,
            target_snapshot: 1,
            known: known.into(),
        }
    }

    fn meaning_version(version: u64) -> ideapot_wire::concept::MeaningVersionWire {
        ideapot_wire::concept::MeaningVersionWire {
            version,
            text: format!("Meaning text v{version}"),
            recorded_by: "tracer_owner".into(),
            reason: (version > 1).then(|| "Clearer".to_owned()),
            sources: vec![],
            correction_impact: None,
        }
    }

    fn meaning(number: u64, current: u64) -> ideapot_wire::concept::MeaningWire {
        ideapot_wire::concept::MeaningWire {
            meaning: number,
            current: meaning_version(current),
            previous: (1..current).rev().map(meaning_version).collect(),
        }
    }

    fn retraction(version: u64) -> ideapot_wire::concept::RetractionWire {
        ideapot_wire::concept::RetractionWire {
            version,
            recorded_by: "tracer_owner".into(),
            reason: "No longer holds".into(),
        }
    }

    fn relation(number: u64, version: u64, retracted: bool) -> ideapot_wire::concept::RelationWire {
        ideapot_wire::concept::RelationWire {
            relation: number,
            recorded_by: "tracer_owner".into(),
            current: ideapot_wire::concept::RelationVersionWire {
                version,
                from: end(1, 1, 2),
                to: end(2, 3, 1),
                relation_type: ideapot_wire::concept::RelationTypeWire::DependsOn,
                condition: None,
                recorded_by: "tracer_owner".into(),
                reason: None,
                sources: vec![],
            },
            previous: vec![],
            retracted: retracted.then(|| retraction(version)),
        }
    }

    fn link(
        number: u64,
        version: u64,
        from: MeaningEndWire,
        target: LinkTargetChoiceWire,
        retracted: bool,
    ) -> ideapot_wire::concept::MeaningLinkWire {
        ideapot_wire::concept::MeaningLinkWire {
            link: number,
            recorded_by: "tracer_owner".into(),
            current: ideapot_wire::concept::LinkVersionWire {
                version,
                meaning: from,
                target: ideapot_wire::concept::LinkedTargetWire {
                    kind: target.kind,
                    handle: target.handle,
                    recorded_version: target.version,
                    current_version: target.version,
                    changed: false,
                    text: Some("Claim text".into()),
                    epistemic_state: None,
                    condition: None,
                    uncertainty: None,
                    standing: None,
                    superseded: false,
                },
                condition: None,
                recorded_by: "tracer_owner".into(),
                reason: None,
                sources: vec![],
            },
            previous: vec![],
            retracted: retracted.then(|| retraction(version)),
        }
    }

    /// Two concepts (meaning 1 corrected to version 2, meanings 2 and 3 at
    /// version 1), relation 1 at version 2 and relation 2 retracted, link 1
    /// (retracted) and link 2 (live) from meaning 1 version 1 to claim 3
    /// version 1, and link 3 at version 2 to the decision wording.
    pub(crate) fn concepts_read() -> ConceptsWire {
        ConceptsWire {
            schema_version: 1,
            topic_version: 6,
            read_at_micros: 0,
            candidate_snapshot: 1,
            concepts: vec![
                ideapot_wire::concept::ConceptWire {
                    concept: 1,
                    term: "Account".into(),
                    recorded_by: "tracer_owner".into(),
                    meanings: vec![meaning(1, 2), meaning(2, 1)],
                },
                ideapot_wire::concept::ConceptWire {
                    concept: 2,
                    term: "Order".into(),
                    recorded_by: "tracer_owner".into(),
                    meanings: vec![meaning(3, 1)],
                },
            ],
            material_candidates: vec![],
            statement_candidates: vec![],
            relations: vec![relation(1, 2, false), relation(2, 1, true)],
            links: vec![
                link(1, 1, end(1, 1, 1), claim_target(3, 1), true),
                link(2, 1, end(1, 1, 1), claim_target(3, 1), false),
                link(
                    3,
                    2,
                    end(1, 2, 1),
                    LinkTargetChoiceWire {
                        kind: ideapot_wire::concept::LinkTargetKindWire::Decision,
                        handle: 0,
                        version: 4,
                    },
                    false,
                ),
            ],
            link_snapshot: 1,
            target_snapshot: 1,
            target_candidates: vec![],
        }
    }

    fn with_concepts(data: ConceptsWire) -> LandingReads {
        LandingReads {
            concepts: Some(Rc::new(data)),
            ..reads(None, None)
        }
    }

    #[test]
    fn concept_landings_are_resolved_only_when_the_read_holds_the_change() {
        let held = with_concepts(concepts_read());
        let resolved = |landing: Landing| landing.resolve(&held);
        // The read holds each commit: the record's element id.
        for (landing, element) in [
            (Landing::Concept { concept: 2 }, "concept-2"),
            (
                Landing::Meaning {
                    meaning: 1,
                    version: 2,
                },
                "meaning-1",
            ),
            (
                Landing::ConceptRelation {
                    relation: 1,
                    version: 2,
                },
                "relation-1",
            ),
            (Landing::RelationRetracted { relation: 2 }, "relation-2"),
            (
                recorded_link(end(1, 1, 1), claim_target(3, 1), &[1]),
                "link-2",
            ),
            (
                Landing::LinkChanged {
                    link: 3,
                    version: 2,
                },
                "link-3",
            ),
            (Landing::LinkRetracted { link: 1 }, "link-1"),
        ] {
            assert_eq!(
                resolved(landing.clone()).as_deref(),
                Some(element),
                "{landing:?}"
            );
            assert!(landing.drawn(&held), "{landing:?}");
            // No concepts read: nothing is there yet.
            assert_eq!(landing.resolve(&reads(None, None)), None, "{landing:?}");
            assert!(!landing.drawn(&reads(None, None)), "{landing:?}");
        }
        // A read from before the commit: not there, an older version, not
        // retracted yet.
        for landing in [
            Landing::Concept { concept: 3 },
            Landing::Meaning {
                meaning: 1,
                version: 3,
            },
            Landing::Meaning {
                meaning: 4,
                version: 1,
            },
            Landing::ConceptRelation {
                relation: 1,
                version: 3,
            },
            Landing::RelationRetracted { relation: 1 },
            Landing::LinkChanged {
                link: 3,
                version: 3,
            },
            Landing::LinkRetracted { link: 2 },
            Landing::LinkRetracted { link: 9 },
            // The read the link was drafted against held link 2 already.
            recorded_link(end(1, 1, 1), claim_target(3, 1), &[1, 2, 3]),
        ] {
            assert_eq!(resolved(landing.clone()), None, "{landing:?}");
            assert!(!landing.drawn(&held), "{landing:?}");
        }
    }

    #[test]
    fn a_recorded_link_lands_on_the_row_that_holds_it() {
        // Drafted against a read that held link 1.
        let landing = |meaning: MeaningEndWire, target: LinkTargetChoiceWire| {
            recorded_link(meaning, target, &[1])
        };
        let held = with_concepts(concepts_read());
        // Link 1 has the same meaning end and target but was there before:
        // the new link is the live row, link 2.
        assert_eq!(
            landing(end(1, 1, 1), claim_target(3, 1)).resolve(&held),
            Some("link-2".to_owned())
        );
        // Another version of the target or of the meaning is another link.
        assert_eq!(
            landing(end(1, 1, 1), claim_target(3, 2)).resolve(&held),
            None
        );
        assert_eq!(
            landing(end(1, 1, 2), claim_target(3, 1)).resolve(&held),
            None
        );
        // Another kind with the same number is another target.
        let decision = LinkTargetChoiceWire {
            kind: ideapot_wire::concept::LinkTargetKindWire::Decision,
            handle: 3,
            version: 1,
        };
        assert_eq!(landing(end(1, 1, 1), decision).resolve(&held), None);
        // A read where only the row that was there before holds it: not
        // landed on, still waited for.
        let mut retracted_only = concepts_read();
        retracted_only.links.retain(|link| link.link != 2);
        assert_eq!(
            landing(end(1, 1, 1), claim_target(3, 1)).resolve(&with_concepts(retracted_only)),
            None
        );
        // Drafted against a read without link 1: both rows are new and fit,
        // so neither is surely this one.
        assert_eq!(
            recorded_link(end(1, 1, 1), claim_target(3, 1), &[]).resolve(&held),
            Some("link-list".to_owned())
        );
    }

    #[test]
    fn a_recorded_link_another_member_changed_before_the_read_is_neither_waited_for_nor_mistaken() {
        // Drafted against a read of target snapshot 1 that held link 1, from
        // meaning 1 v1 to claim 1 (v1): the new link goes from the same
        // meaning version to claim 2 (v1).
        let landing = Landing::LinkRecorded {
            meaning: end(1, 1, 1),
            target: claim_target(2, 1),
            target_snapshot: 1,
            known: Rc::from([1_u64]),
        };
        let read = |snapshot: u64, links: Vec<ideapot_wire::concept::MeaningLinkWire>| {
            with_concepts(ConceptsWire {
                target_snapshot: snapshot,
                links,
                ..concepts_read()
            })
        };
        // `first` corrected to version 2 from `meaning` to `target`.
        let corrected = |first: ideapot_wire::concept::MeaningLinkWire,
                         meaning: MeaningEndWire,
                         target: LinkTargetChoiceWire| {
            let mut later = link(first.link, 2, meaning, target, false);
            later.previous = vec![first.current];
            later
        };
        let before = link(1, 1, end(1, 1, 1), claim_target(1, 1), false);
        // A read of the same snapshot from before the commit: not there yet.
        assert_eq!(landing.resolve(&read(1, vec![before.clone()])), None);
        // The ordinary read after the commit: its row.
        let ours = link(2, 1, end(1, 1, 1), claim_target(2, 1), false);
        assert_eq!(
            landing.resolve(&read(1, vec![before.clone(), ours.clone()])),
            Some("link-2".to_owned())
        );
        // Another member retracted the new link before the read: the read
        // holds it (so it is after the commit) but not in force. The list,
        // and no waiting for a row that never comes.
        let retracted = link(2, 1, end(1, 1, 1), claim_target(2, 1), true);
        let gone = read(1, vec![before.clone(), retracted.clone()]);
        assert_eq!(landing.resolve(&gone), Some("link-list".to_owned()));
        assert!(landing.drawn(&gone));
        // Another member corrected it to claim 4 before the read: still the
        // new link by its first version, so its row.
        let moved = corrected(ours.clone(), end(1, 1, 1), claim_target(4, 1));
        assert_eq!(
            landing.resolve(&read(1, vec![before.clone(), moved])),
            Some("link-2".to_owned())
        );
        // Negative control: a link that only now points at claim 2 (first
        // recorded to claim 5) is not the new link; the read is from before
        // the commit.
        let retargeted = corrected(
            link(2, 1, end(1, 1, 1), claim_target(5, 1), false),
            end(1, 1, 1),
            claim_target(2, 1),
        );
        assert_eq!(landing.resolve(&read(1, vec![before, retargeted])), None);
        // The claims numbered anew (claim 1 is now 2, claim 2 now 3), the
        // new link retracted or corrected away since, and another member's
        // new link from the same meaning version to a claim of the same
        // version in force: the list, never that other link.
        let shifted = link(1, 1, end(1, 1, 1), claim_target(2, 1), false);
        let theirs = link(3, 1, end(1, 1, 1), claim_target(5, 1), false);
        let renumbered_retracted = link(2, 1, end(1, 1, 1), claim_target(3, 1), true);
        assert_eq!(
            landing.resolve(&read(
                2,
                vec![shifted.clone(), renumbered_retracted, theirs.clone()]
            )),
            Some("link-list".to_owned())
        );
        let renumbered_moved = corrected(
            link(2, 1, end(1, 1, 1), claim_target(3, 1), false),
            end(1, 2, 1),
            claim_target(3, 1),
        );
        assert_eq!(
            landing.resolve(&read(2, vec![shifted, renumbered_moved, theirs])),
            Some("link-list".to_owned())
        );
    }

    #[test]
    fn a_recorded_link_never_lands_on_another_link_when_the_claims_are_numbered_anew() {
        // Drafted against a read of target snapshot 1 that held link 1, from
        // meaning 1 v1 to claim 1 (v1): the new link goes from the same
        // meaning version to claim 2 (v1).
        let landing = Landing::LinkRecorded {
            meaning: end(1, 1, 1),
            target: claim_target(2, 1),
            target_snapshot: 1,
            known: Rc::from([1_u64]),
        };
        let read = |snapshot: u64, links: Vec<ideapot_wire::concept::MeaningLinkWire>| {
            with_concepts(ConceptsWire {
                target_snapshot: snapshot,
                links,
                ..concepts_read()
            })
        };
        let before = link(1, 1, end(1, 1, 1), claim_target(1, 1), false);
        // A read of the same snapshot from before the commit: not there yet.
        assert_eq!(landing.resolve(&read(1, vec![before.clone()])), None);
        // The same snapshot after the commit: its row by the claim's number.
        let ours = link(2, 1, end(1, 1, 1), claim_target(2, 1), false);
        assert_eq!(
            landing.resolve(&read(1, vec![before, ours])),
            Some("link-2".to_owned())
        );
        // A claim was added before both claims between the commit and the
        // read: claim 1 is now number 2 and the new link's claim number 3.
        // Link 1 now carries the number the request named; the new link is
        // the row the drafted-against read did not hold.
        let shifted = link(1, 1, end(1, 1, 1), claim_target(2, 1), false);
        let ours = link(2, 1, end(1, 1, 1), claim_target(3, 1), false);
        let renumbered = read(2, vec![shifted.clone(), ours.clone()]);
        assert_eq!(landing.resolve(&renumbered), Some("link-2".to_owned()));
        assert!(landing.drawn(&renumbered));
        // Another member linked the same meaning version to a claim of the
        // same version meanwhile: no row is surely this one, so the list
        // takes the focus, never link 1 or the other member's row.
        let theirs = link(3, 1, end(1, 1, 1), claim_target(5, 1), false);
        assert_eq!(
            landing.resolve(&read(2, vec![shifted.clone(), ours, theirs])),
            Some("link-list".to_owned())
        );
        // Numbered anew and nothing new left to tell (the new link was
        // retracted since): the list, never link 1.
        let gone = link(2, 2, end(1, 1, 1), claim_target(3, 1), true);
        assert_eq!(
            landing.resolve(&read(2, vec![shifted, gone])),
            Some("link-list".to_owned())
        );
        // A target the snapshot does not number keeps its number: another
        // snapshot's read still finds its row by it, and waits without one.
        let decision = LinkTargetChoiceWire {
            kind: LinkTargetKindWire::Decision,
            handle: 0,
            version: 4,
        };
        let wording = Landing::LinkRecorded {
            meaning: end(1, 1, 1),
            target: decision,
            target_snapshot: 1,
            known: Rc::from([1_u64]),
        };
        let other = link(1, 1, end(1, 1, 1), claim_target(1, 1), false);
        assert_eq!(wording.resolve(&read(2, vec![other.clone()])), None);
        let recorded = link(2, 1, end(1, 1, 1), decision, false);
        assert_eq!(
            wording.resolve(&read(2, vec![other, recorded])),
            Some("link-2".to_owned())
        );
    }

    #[test]
    fn s06_landings_are_never_held_back_by_the_official_view() {
        let s06: Vec<Landing> = every_landing()
            .into_iter()
            .map(|(landing, _)| landing)
            .filter(|landing| {
                matches!(
                    landing,
                    Landing::Concept { .. }
                        | Landing::Meaning { .. }
                        | Landing::ConceptRelation { .. }
                        | Landing::RelationRetracted { .. }
                        | Landing::LinkRecorded { .. }
                        | Landing::LinkChanged { .. }
                        | Landing::LinkRetracted { .. }
                )
            })
            .collect();
        assert_eq!(s06.len(), 7);
        let held = with_concepts(concepts_read());
        // Positive control: a landing the view hides waits in the same
        // harness.
        let mut cases = vec![(Landing::Purpose { past: 1 }, true)];
        for landing in s06 {
            assert!(!landing.hidden_by_official_view(), "{landing:?}");
            assert!(!landing.waits_for_exploration(true), "{landing:?}");
            // Held by the read the harness gives: it goes to the focus at once.
            assert!(landing.resolve(&held).is_some(), "{landing:?}");
            cases.push((landing, false));
        }
        for (landing, hidden) in cases {
            let mut dom = VirtualDom::new_with_props(
                OfficialLanding,
                OfficialLandingProps {
                    pending: PendingLanding {
                        landing: landing.clone(),
                    },
                },
            );
            dom.rebuild_in_place();
            for _ in 0..4 {
                dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
            }
            let html = dioxus_ssr::render(&dom);
            assert!(
                html.contains(&format!("deferred={hidden}")),
                "{landing:?}: {html}"
            );
        }
    }

    // ── The S-09 landings, on impact, executions and agreement reads ──

    fn scope_objection(number: u64, version: u64) -> ideapot_wire::ScopeObjectionWire {
        ideapot_wire::ScopeObjectionWire {
            objection: number,
            version,
            objector: "tracer_consultant".into(),
            raised_topic_version: 5,
            raised_at_micros: 0,
            impact: "I run the pilot".into(),
            reason: "I know the site".into(),
            status: ideapot_wire::ScopeObjectionStatusWire::Reviewing,
            pending: None,
            stated: 1,
            required: 3,
            parties: vec![],
            resolution: None,
            viewer_may_judge: true,
        }
    }

    /// An impact read whose participation scope holds objection 1 at version
    /// 2 and objection 2 at version 1.
    pub(crate) fn impact_read() -> ImpactReviewWire {
        ImpactReviewWire {
            schema_version: 1,
            topic_version: 7,
            read_at_micros: 0,
            current: None,
            changes: vec![],
            reconsiderations: vec![],
            scope: ideapot_wire::ParticipationScopeWire {
                related: vec![],
                viewer_may_raise: false,
                viewer_open_objection: None,
                objections: vec![scope_objection(2, 1), scope_objection(1, 2)],
            },
            generated_drafts_unavailable: false,
        }
    }

    fn execution(number: u64, version: u64) -> ideapot_wire::execution::ExecutionWire {
        use ideapot_wire::execution::{ExecutionStateWire, ReversibilityWire, RoundStatusWire};
        ideapot_wire::execution::ExecutionWire {
            number,
            version,
            name: "Pilot".into(),
            description: "Run the pilot".into(),
            assignee: "tracer_observer".into(),
            registered_by: "tracer_owner".into(),
            registered_at_micros: 0,
            official_version: 1,
            reversibility: ReversibilityWire::Irreversible,
            treated_as_irreversible: true,
            state: ExecutionStateWire::NotJudged,
            completed: false,
            progress: vec![],
            round: 1,
            round_status: RoundStatusWire::NotStated,
            pending_reason: None,
            judges: vec![],
            held: vec![],
            viewer_may_record_progress: true,
            allowed_judgments: vec![],
            judgment_request: None,
        }
    }

    /// An executions read holding execution 1 at version 3 and execution 2
    /// at version 1.
    pub(crate) fn executions_read() -> ExecutionsWire {
        ExecutionsWire {
            schema_version: 1,
            topic_version: 7,
            read_at_micros: 0,
            current_official_version: Some(1),
            viewer_may_register: true,
            assignable: vec![],
            executions: vec![execution(1, 3), execution(2, 1)],
        }
    }

    fn reconsideration(
        number: u64,
        status: ReconsiderationStatusWire,
        viewer_confirmed: bool,
    ) -> ideapot_wire::agreement::ReconsiderationWire {
        ideapot_wire::agreement::ReconsiderationWire {
            reconsideration: number,
            official_version: 1,
            agreed_topic_version: 5,
            opened_topic_version: 6,
            opened_at_micros: 0,
            status,
            closed_topic_version: (status != ReconsiderationStatusWire::Open).then_some(8),
            closed_at_micros: None,
            reofficialized_as: None,
            causes: vec![],
            confirmations: vec![],
            confirmed: 1,
            required: 2,
            too_few: false,
            viewer_may_confirm: true,
            viewer_confirmed,
        }
    }

    fn agreement_with(
        reconsideration: ideapot_wire::agreement::ReconsiderationWire,
    ) -> TopicAgreementWire {
        TopicAgreementWire {
            reconsideration: Some(reconsideration),
            ..agreement_read(Some(2))
        }
    }

    fn with_s09(
        impact: Option<ImpactReviewWire>,
        executions: Option<ExecutionsWire>,
        agreement: Option<TopicAgreementWire>,
    ) -> LandingReads {
        LandingReads {
            impact: impact.map(Rc::new),
            executions: executions.map(Rc::new),
            ..reads(None, agreement)
        }
    }

    #[test]
    fn impact_landings_are_resolved_only_when_the_read_holds_the_change() {
        let held = with_s09(Some(impact_read()), Some(executions_read()), None);
        // The read holds the objection or execution at the answered version
        // or a later one: its numbered record.
        for (landing, element) in [
            (
                Landing::ScopeObjection {
                    objection: 1,
                    version: 2,
                },
                "impact-scope-objection-1",
            ),
            (
                Landing::ScopeObjection {
                    objection: 2,
                    version: 1,
                },
                "impact-scope-objection-2",
            ),
            (
                Landing::Execution {
                    number: 1,
                    version: 2,
                },
                "execution-1",
            ),
            (
                Landing::Execution {
                    number: 1,
                    version: 3,
                },
                "execution-1",
            ),
        ] {
            assert_eq!(
                landing.resolve(&held).as_deref(),
                Some(element),
                "{landing:?}"
            );
            assert!(landing.drawn(&held), "{landing:?}");
        }
        // A read from before the commit (the record at an older version, or
        // not there yet) holds nothing: the focus waits.
        for landing in [
            Landing::ScopeObjection {
                objection: 1,
                version: 3,
            },
            Landing::ScopeObjection {
                objection: 3,
                version: 1,
            },
            Landing::Execution {
                number: 1,
                version: 4,
            },
            Landing::Execution {
                number: 3,
                version: 1,
            },
        ] {
            assert_eq!(landing.resolve(&held), None, "{landing:?}");
            assert!(!landing.drawn(&held), "{landing:?}");
        }
        // Without the read that holds it, nothing is drawn, whatever the
        // other read says (an objection is not an execution).
        let objection = Landing::ScopeObjection {
            objection: 1,
            version: 2,
        };
        let execution = Landing::Execution {
            number: 1,
            version: 3,
        };
        let only_executions = with_s09(None, Some(executions_read()), None);
        let only_impact = with_s09(Some(impact_read()), None, None);
        assert_eq!(objection.resolve(&only_executions), None);
        assert_eq!(execution.resolve(&only_impact), None);
        assert_eq!(objection.resolve(&reads(None, None)), None);
        assert_eq!(execution.resolve(&reads(None, None)), None);
        // The anchors are numbers, never an identifier.
        assert_eq!(objection.element_id(), "impact-scope-objection-1");
        assert_eq!(execution.element_id(), "execution-1");
    }

    #[test]
    fn a_no_change_landing_goes_to_the_open_panel_or_the_closed_line() {
        use ReconsiderationStatusWire as Status;
        let landing = Landing::NoChange { reconsideration: 1 };
        let resolved = |status, confirmed| {
            landing.resolve(&with_s09(
                None,
                None,
                Some(agreement_with(reconsideration(1, status, confirmed))),
            ))
        };
        // Still open and the read holds the viewer's confirmation: the panel.
        assert_eq!(
            resolved(Status::Open, true).as_deref(),
            Some("decision-reconsideration")
        );
        // Closed by the confirmation (or by a new official version since):
        // the decision's closed line, which is drawn instead of the panel.
        for status in [Status::NoChangeNeeded, Status::Reofficialized] {
            for confirmed in [false, true] {
                assert_eq!(
                    resolved(status, confirmed).as_deref(),
                    Some("decision-reconsideration-closed"),
                    "{status:?}"
                );
            }
        }
        // Open without the viewer's confirmation: a read from before the
        // commit; the focus waits.
        assert_eq!(resolved(Status::Open, false), None);
        // Another reconsideration, no reconsideration or no agreement read:
        // nothing to land on.
        let other = with_s09(
            None,
            None,
            Some(agreement_with(reconsideration(
                2,
                Status::NoChangeNeeded,
                true,
            ))),
        );
        assert_eq!(landing.resolve(&other), None);
        assert_eq!(
            landing.resolve(&with_s09(None, None, Some(agreement_read(Some(2))))),
            None
        );
        assert_eq!(landing.resolve(&reads(None, None)), None);
        assert!(!landing.drawn(&reads(None, None)));
        assert!(landing.drawn(&with_s09(
            None,
            None,
            Some(agreement_with(reconsideration(1, Status::Open, true)))
        )));
    }

    #[test]
    fn impact_landings_are_never_deferred_by_the_official_view() {
        let s09 = [
            Landing::ScopeObjection {
                objection: 1,
                version: 2,
            },
            Landing::Execution {
                number: 1,
                version: 3,
            },
            Landing::NoChange { reconsideration: 1 },
        ];
        // Positive control: a claim of the evidence area, which the view
        // hides, waits in the same harness under the same view.
        let mut cases = vec![(
            Landing::Claim {
                id: id(1),
                past: None,
            },
            true,
        )];
        for landing in s09 {
            assert!(!landing.hidden_by_official_view(), "{landing:?}");
            assert!(!landing.waits_for_exploration(true), "{landing:?}");
            cases.push((landing, false));
        }
        for (landing, hidden) in cases {
            let mut dom = VirtualDom::new_with_props(
                OfficialLanding,
                OfficialLandingProps {
                    pending: PendingLanding {
                        landing: landing.clone(),
                    },
                },
            );
            dom.rebuild_in_place();
            for _ in 0..4 {
                dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
            }
            let html = dioxus_ssr::render(&dom);
            // Held by the harness's reads (a landing nobody holds would not
            // wait either, which would prove nothing).
            assert!(html.contains("resolved=true"), "{landing:?}: {html}");
            assert!(
                html.contains(&format!("deferred={hidden}")),
                "{landing:?}: {html}"
            );
        }
    }

    // ── The S-10 landings, on the artifacts and handoff reads ──

    /// A current draft of `kind` at `version` with `status`.
    fn artifact_draft(
        kind: &str,
        version: u64,
        status: ArtifactStatusWire,
    ) -> ideapot_wire::artifact::ArtifactDraftWire {
        ideapot_wire::artifact::ArtifactDraftWire {
            kind: kind.into(),
            version,
            generated_topic_version: 7,
            official_version: 1,
            wording_version: 1,
            official_topic_version: 5,
            generated_by: "tracer_owner".into(),
            standing: ideapot_wire::artifact::DraftStandingWire::Current,
            status,
            superseded: false,
            mark: None,
            update: None,
            pending: None,
            body: Some("Draft — not official content".into()),
            sections: vec![],
            impacts: vec![],
            impacts_unavailable: false,
        }
    }

    /// An artifacts read holding UX draft v2 (not marked) and PRD draft v2
    /// (marked) over PRD draft v1.
    pub(crate) fn artifacts_read() -> ArtifactsWire {
        let mut superseded = artifact_draft("PRD", 1, ArtifactStatusWire::Draft);
        superseded.superseded = true;
        ArtifactsWire {
            schema_version: 1,
            topic_version: 7,
            read_at_micros: 0,
            official_stream_version: 1,
            generated_version: 3,
            official: None,
            drafts: vec![
                artifact_draft("UX", 2, ArtifactStatusWire::Draft),
                artifact_draft("PRD", 2, ArtifactStatusWire::OfficialMarked),
                superseded,
            ],
        }
    }

    /// An export record with its delivery, if any.
    fn export_record(
        export: u64,
        delivery: Option<ideapot_wire::delivery::HandoffDeliveryRecordWire>,
    ) -> ideapot_wire::delivery::HandoffExportRecordWire {
        ideapot_wire::delivery::HandoffExportRecordWire {
            export,
            context_version: 7,
            item_count: 1,
            exported_by: "tracer_owner".into(),
            exported_at_micros: 0,
            target: "Implementation agent".into(),
            purpose: "Build the pilot".into(),
            items: vec!["PRD draft v2".into()],
            bundle_sha256: "a".repeat(64),
            delivery,
            item_refs: vec![],
            redelivers: None,
            redelivered_as: vec![],
            comparison: None,
        }
    }

    /// A handoff read whose export 1 is recorded as delivered and export 2
    /// is not.
    pub(crate) fn handoff_read() -> HandoffCandidatesWire {
        HandoffCandidatesWire {
            schema_version: 1,
            topic_version: 7,
            read_at_micros: 0,
            items: vec![],
            records: vec![
                export_record(2, None),
                export_record(
                    1,
                    Some(ideapot_wire::delivery::HandoffDeliveryRecordWire {
                        delivery: 1,
                        confirmed_by: "tracer_owner".into(),
                        delivered_on_micros: 0,
                    }),
                ),
            ],
            records_total: 2,
            records_unavailable: false,
        }
    }

    fn with_s10(
        artifacts: Option<ArtifactsWire>,
        handoff: Option<HandoffCandidatesWire>,
    ) -> LandingReads {
        LandingReads {
            artifacts: artifacts.map(Rc::new),
            handoff: handoff.map(Rc::new),
            ..reads(None, None)
        }
    }

    #[test]
    fn artifact_landings_are_resolved_only_when_the_read_holds_the_draft() {
        let draft = |kind: &str, version| Landing::ArtifactDraft {
            kind: kind.into(),
            version,
        };
        let marked = |kind: &str, version| Landing::ArtifactMarked {
            kind: kind.into(),
            version,
        };
        let held = with_s10(Some(artifacts_read()), Some(handoff_read()));
        // The read holds the draft (marked, for a mark) or the export's
        // delivery: its numbered record.
        for (landing, element) in [
            (draft("UX", 2), "artifact-draft-ux-2"),
            (draft("PRD", 2), "artifact-draft-2"),
            (draft("PRD", 1), "artifact-draft-1"),
            (marked("PRD", 2), "artifact-draft-2"),
            (Landing::HandoffDelivered { export: 1 }, "handoff-record-1"),
        ] {
            assert_eq!(
                landing.resolve(&held).as_deref(),
                Some(element),
                "{landing:?}"
            );
            assert!(landing.drawn(&held), "{landing:?}");
        }
        // A read from before the commit holds nothing: the draft is not
        // there yet (or only another kind's of the same number), the draft is
        // there but not marked yet, the export is there but has no delivery
        // yet, or it is not there at all.
        for landing in [
            draft("UX", 3),
            draft("Epic", 2),
            marked("UX", 2),
            marked("PRD", 3),
            marked("PRD", 1),
            Landing::HandoffDelivered { export: 2 },
            Landing::HandoffDelivered { export: 3 },
        ] {
            assert_eq!(landing.resolve(&held), None, "{landing:?}");
            assert!(!landing.drawn(&held), "{landing:?}");
        }
        // Without the read that holds it nothing is drawn, whatever the
        // other read says.
        let only_artifacts = with_s10(Some(artifacts_read()), None);
        let only_handoff = with_s10(None, Some(handoff_read()));
        assert_eq!(draft("UX", 2).resolve(&only_handoff), None);
        assert_eq!(marked("PRD", 2).resolve(&only_handoff), None);
        assert_eq!(
            Landing::HandoffDelivered { export: 1 }.resolve(&only_artifacts),
            None
        );
        for landing in [
            draft("UX", 2),
            marked("PRD", 2),
            Landing::HandoffDelivered { export: 1 },
        ] {
            assert_eq!(landing.resolve(&reads(None, None)), None, "{landing:?}");
            assert!(!landing.drawn(&reads(None, None)), "{landing:?}");
        }
    }

    #[test]
    fn artifact_landings_are_never_deferred_by_the_official_view() {
        let s10 = [
            Landing::ArtifactDraft {
                kind: "UX".into(),
                version: 2,
            },
            Landing::ArtifactMarked {
                kind: "PRD".into(),
                version: 2,
            },
            Landing::HandoffDelivered { export: 1 },
        ];
        // Positive control: a claim of the evidence area, which the view
        // hides, waits in the same harness under the same view.
        let mut cases = vec![(
            Landing::Claim {
                id: id(1),
                past: None,
            },
            true,
        )];
        for landing in s10 {
            assert!(!landing.hidden_by_official_view(), "{landing:?}");
            assert!(!landing.waits_for_exploration(true), "{landing:?}");
            cases.push((landing, false));
        }
        for (landing, hidden) in cases {
            let mut dom = VirtualDom::new_with_props(
                OfficialLanding,
                OfficialLandingProps {
                    pending: PendingLanding {
                        landing: landing.clone(),
                    },
                },
            );
            dom.rebuild_in_place();
            for _ in 0..4 {
                dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
            }
            let html = dioxus_ssr::render(&dom);
            // Held by the harness's reads (a landing nobody holds would not
            // wait either, which would prove nothing).
            assert!(html.contains("resolved=true"), "{landing:?}: {html}");
            assert!(
                html.contains(&format!("deferred={hidden}")),
                "{landing:?}: {html}"
            );
        }
    }

    #[test]
    fn artifact_landing_ids_carry_kind_and_number_only() {
        for (landing, element) in [
            (
                Landing::ArtifactDraft {
                    kind: "UX".into(),
                    version: 2,
                },
                "artifact-draft-ux-2",
            ),
            (
                Landing::ArtifactDraft {
                    kind: "PRD".into(),
                    version: 2,
                },
                "artifact-draft-2",
            ),
            (
                Landing::ArtifactMarked {
                    kind: "Architecture".into(),
                    version: 4,
                },
                "artifact-draft-architecture-4",
            ),
            (Landing::HandoffDelivered { export: 1 }, "handoff-record-1"),
        ] {
            assert_eq!(landing.element_id(), element, "{landing:?}");
            let hex: usize = element.chars().filter(char::is_ascii_hexdigit).count();
            assert!(hex < 32, "{element} carries no uuid");
        }
    }

    // ── The S-11 and S-12 landings ──

    fn client_wording(version: u64) -> ideapot_wire::client_relay::ClientWordingWire {
        ideapot_wire::client_relay::ClientWordingWire {
            version,
            quote: format!("Wording v{version}"),
            speaker: "Ms. Han".into(),
            channel: ideapot_wire::client_relay::ClientChannelWire::Email,
            source_time_micros: 0,
        }
    }

    /// A client relay read: question 1 relayed once (relay 1) with a no
    /// response (1) and an answer (statement 2) corrected to wording v2,
    /// opinion statement 3, and result relay 1 with client response 1.
    pub(crate) fn client_relay_read() -> ClientRelayWire {
        use ideapot_wire::client_relay::*;
        let answer = ClientAnswerWire {
            statement: 2,
            quote: "Wording v2".into(),
            speaker: "Ms. Han".into(),
            channel: ClientChannelWire::Email,
            source_time_micros: 0,
            recorder: "tracer_owner".into(),
            topic_version: 4,
            recorded_at_micros: 0,
            context_change: None,
            interpretations: vec![],
            corrections: vec![ClientCorrectionWire {
                version: 2,
                reason: "Typo".into(),
                corrected_by: "tracer_owner".into(),
                corrected_at_micros: 0,
                context_topic_version: None,
                previous: client_wording(1),
            }],
            superseded_by: None,
            supersedes: None,
        };
        let opinion = ClientOpinionWire {
            statement: 3,
            quote: "Weekly is too slow".into(),
            speaker: "Mr. Lee".into(),
            channel: ClientChannelWire::Meeting,
            source_time_micros: 0,
            recorder: "tracer_owner".into(),
            topic_version: 4,
            recorded_at_micros: 0,
            context_change: None,
            interpretations: vec![],
            corrections: vec![],
            superseded_by: None,
            supersedes: None,
        };
        ClientRelayWire {
            schema_version: 1,
            topic_version: 6,
            read_at_micros: 0,
            questions: vec![ClientQuestionWire {
                question: 1,
                text: "Does the pilot include folder 1?".into(),
                author: "tracer_owner".into(),
                topic_version: 3,
                posed_at_micros: 0,
                status: ClientQuestionStatusWire::AnswerRecorded,
                answers: vec![answer],
                relays: vec![ClientQuestionRelayWire {
                    relay: 1,
                    channel: ClientChannelWire::Email,
                    relayed_on_micros: 0,
                    relayer: "tracer_owner".into(),
                    topic_version: 3,
                    recorded_at_micros: 0,
                }],
                no_responses: vec![ClientNoResponseWire {
                    no_response: 1,
                    relay: 1,
                    checked_on_micros: 0,
                    reason: "No reply".into(),
                    recorder: "tracer_owner".into(),
                    topic_version: 3,
                    recorded_at_micros: 0,
                }],
            }],
            context_targets: ClientContextCandidatesWire::default(),
            opinions: vec![opinion],
            official: None,
            result_relays: vec![ResultRelayWire {
                result_relay: 1,
                official_version: 1,
                wording_version: 1,
                official_topic_version: 5,
                agreement: None,
                currency: ResultRelayCurrencyWire::Current,
                wording: "Archive every folder".into(),
                conditions: None,
                uncertainty: None,
                channel: ClientChannelWire::Email,
                relayed_on_micros: 0,
                relayer: "tracer_owner".into(),
                topic_version: 5,
                recorded_at_micros: 0,
                reviews: vec![ClientReviewWire {
                    review: 1,
                    outcome: ClientReviewOutcomeWire::Accepted,
                    conditions: None,
                    quote: "Fine".into(),
                    speaker: "Ms. Han".into(),
                    channel: ClientChannelWire::Email,
                    source_time_micros: 0,
                    recorder: "tracer_owner".into(),
                    topic_version: 6,
                    recorded_at_micros: 0,
                    evidence: None,
                    replaces: None,
                    replaced_by: None,
                    context_change: None,
                }],
            }],
            latest_client_review: None,
            review_evidence_candidates: vec![],
        }
    }

    /// A sharing policy read: no workspace default, the topic's `Topic
    /// members`.
    pub(crate) fn sharing_policy_read() -> SharingPolicyWire {
        SharingPolicyWire {
            workspace_default: None,
            topic_default: Some("Topic members".into()),
            effective_default: Some("Topic members".into()),
            source: Some("Topic default".into()),
            can_edit: true,
        }
    }

    pub(crate) fn notifications_read() -> NotificationSettingsWire {
        NotificationSettingsWire {
            expert_requests: NotificationDeliveryWire::Immediate,
            changes_affecting_me: NotificationDeliveryWire::DailySummary,
        }
    }

    fn with_s11_s12(
        client_relay: Option<ClientRelayWire>,
        sharing_policy: Option<SharingPolicyWire>,
        notifications: Option<NotificationSettingsWire>,
    ) -> LandingReads {
        LandingReads {
            client_relay: client_relay.map(Rc::new),
            sharing_policy: sharing_policy.map(Rc::new),
            notifications,
            ..reads(None, None)
        }
    }

    #[test]
    fn client_relay_landings_are_resolved_only_when_the_read_holds_the_record() {
        let held = with_s11_s12(Some(client_relay_read()), None, None);
        // The read holds the numbered record (a correction at least at its
        // version): its element, by number.
        for (landing, element) in [
            (Landing::ClientQuestion { question: 1 }, "client-question-1"),
            (
                Landing::ClientStatement { statement: 2 },
                "client-statement-2",
            ),
            (
                Landing::ClientStatement { statement: 3 },
                "client-statement-3",
            ),
            (
                Landing::ClientCorrected {
                    statement: 2,
                    version: 2,
                },
                "client-statement-2",
            ),
            (
                Landing::ClientCorrected {
                    statement: 2,
                    version: 1,
                },
                "client-statement-2",
            ),
            (
                Landing::ClientRelayed { relay: 1 },
                "client-question-relay-1",
            ),
            (
                Landing::ClientNoResponse { no_response: 1 },
                "client-question-no-response-1",
            ),
            (
                Landing::ClientResultRelay { result_relay: 1 },
                "client-result-relay-1",
            ),
            (Landing::ClientReview { review: 1 }, "client-review-1"),
        ] {
            assert_eq!(
                landing.resolve(&held).as_deref(),
                Some(element),
                "{landing:?}"
            );
            assert!(landing.drawn(&held), "{landing:?}");
        }
        // A read from before the commit holds nothing: the number is not
        // there yet, or the statement is not yet at the corrected version
        // (the statement itself is there: only the version decides).
        let before = [
            Landing::ClientQuestion { question: 2 },
            Landing::ClientStatement { statement: 4 },
            Landing::ClientCorrected {
                statement: 2,
                version: 3,
            },
            Landing::ClientCorrected {
                statement: 3,
                version: 2,
            },
            Landing::ClientRelayed { relay: 2 },
            Landing::ClientNoResponse { no_response: 2 },
            Landing::ClientResultRelay { result_relay: 2 },
            Landing::ClientReview { review: 2 },
        ];
        for landing in before.iter().chain(&[Landing::ClientCorrected {
            statement: 4,
            version: 1,
        }]) {
            assert_eq!(landing.resolve(&held), None, "{landing:?}");
            assert!(!landing.drawn(&held), "{landing:?}");
        }
        // The number is the topic's own, never relative to a read: a read
        // that lists other records first still resolves the same element.
        let mut reordered = client_relay_read();
        let mut later = reordered.questions[0].clone();
        later.question = 5;
        later.answers.clear();
        later.relays.clear();
        later.no_responses.clear();
        reordered.questions.insert(0, later);
        let reordered = with_s11_s12(Some(reordered), None, None);
        assert_eq!(
            Landing::ClientQuestion { question: 1 }
                .resolve(&reordered)
                .as_deref(),
            Some("client-question-1")
        );
        // Without the client relay read nothing is drawn, whatever the other
        // reads say.
        let others = with_s11_s12(
            None,
            Some(sharing_policy_read()),
            Some(notifications_read()),
        );
        for landing in [
            Landing::ClientQuestion { question: 1 },
            Landing::ClientStatement { statement: 2 },
            Landing::ClientCorrected {
                statement: 2,
                version: 2,
            },
            Landing::ClientRelayed { relay: 1 },
            Landing::ClientNoResponse { no_response: 1 },
            Landing::ClientResultRelay { result_relay: 1 },
            Landing::ClientReview { review: 1 },
        ] {
            assert_eq!(landing.resolve(&others), None, "{landing:?}");
            assert_eq!(landing.resolve(&reads(None, None)), None, "{landing:?}");
        }
    }

    #[test]
    fn settings_landings_are_resolved_only_when_the_read_shows_the_saved_value() {
        let held = with_s11_s12(
            None,
            Some(sharing_policy_read()),
            Some(notifications_read()),
        );
        let topic = |audience: &str| Landing::SettingsSharing {
            scope: SharingScopeKey::Topic,
            audience: audience.into(),
        };
        let workspace = |audience: &str| Landing::SettingsSharing {
            scope: SharingScopeKey::Workspace,
            audience: audience.into(),
        };
        let saved = Landing::SettingsNotifications {
            expert_requests: NotificationDeliveryWire::Immediate,
            changes_affecting_me: NotificationDeliveryWire::DailySummary,
        };
        // The read shows the saved value: the panel.
        assert_eq!(
            topic("Topic members").resolve(&held).as_deref(),
            Some("settings-sharing")
        );
        assert_eq!(
            saved.resolve(&held).as_deref(),
            Some("notification-settings")
        );
        // Not yet: another value of the scope, the other scope's (unset)
        // value, one category still at its old value.
        for landing in [
            topic("Only me"),
            workspace("Topic members"),
            Landing::SettingsNotifications {
                expert_requests: NotificationDeliveryWire::DailySummary,
                changes_affecting_me: NotificationDeliveryWire::DailySummary,
            },
        ] {
            assert_eq!(landing.resolve(&held), None, "{landing:?}");
            assert!(!landing.drawn(&held), "{landing:?}");
        }
        // Once the workspace value is saved, that scope resolves.
        let mut policy = sharing_policy_read();
        policy.workspace_default = Some("Only me".into());
        let saved_workspace = with_s11_s12(None, Some(policy), None);
        assert_eq!(
            workspace("Only me").resolve(&saved_workspace).as_deref(),
            Some("settings-sharing")
        );
        // Without its read nothing is drawn.
        let none = with_s11_s12(Some(client_relay_read()), None, None);
        assert_eq!(topic("Topic members").resolve(&none), None);
        assert_eq!(saved.resolve(&none), None);
        assert_eq!(saved.resolve(&saved_workspace), None);
    }

    #[test]
    fn client_relay_and_settings_landings_are_never_deferred_by_the_official_view() {
        let s11_s12 = [
            Landing::ClientQuestion { question: 1 },
            Landing::ClientStatement { statement: 2 },
            Landing::ClientCorrected {
                statement: 2,
                version: 2,
            },
            Landing::ClientRelayed { relay: 1 },
            Landing::ClientNoResponse { no_response: 1 },
            Landing::ClientResultRelay { result_relay: 1 },
            Landing::ClientReview { review: 1 },
            Landing::SettingsSharing {
                scope: SharingScopeKey::Topic,
                audience: "Topic members".into(),
            },
            Landing::SettingsNotifications {
                expert_requests: NotificationDeliveryWire::Immediate,
                changes_affecting_me: NotificationDeliveryWire::DailySummary,
            },
        ];
        // Positive control: a claim of the evidence area, which the view
        // hides, waits in the same harness under the same view.
        let mut cases = vec![(
            Landing::Claim {
                id: id(1),
                past: None,
            },
            true,
        )];
        for landing in s11_s12 {
            assert!(!landing.hidden_by_official_view(), "{landing:?}");
            assert!(!landing.waits_for_exploration(true), "{landing:?}");
            cases.push((landing, false));
        }
        for (landing, hidden) in cases {
            let mut dom = VirtualDom::new_with_props(
                OfficialLanding,
                OfficialLandingProps {
                    pending: PendingLanding {
                        landing: landing.clone(),
                    },
                },
            );
            dom.rebuild_in_place();
            for _ in 0..4 {
                dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
            }
            let html = dioxus_ssr::render(&dom);
            // Held by the harness's reads (a landing nobody holds would not
            // wait either, which would prove nothing).
            assert!(html.contains("resolved=true"), "{landing:?}: {html}");
            assert!(
                html.contains(&format!("deferred={hidden}")),
                "{landing:?}: {html}"
            );
        }
    }

    #[test]
    fn client_relay_landing_ids_carry_numbers_only() {
        for (landing, element) in [
            (Landing::ClientQuestion { question: 3 }, "client-question-3"),
            (
                Landing::ClientStatement { statement: 4 },
                "client-statement-4",
            ),
            (
                Landing::ClientCorrected {
                    statement: 4,
                    version: 2,
                },
                "client-statement-4",
            ),
            (
                Landing::ClientRelayed { relay: 5 },
                "client-question-relay-5",
            ),
            (
                Landing::ClientNoResponse { no_response: 6 },
                "client-question-no-response-6",
            ),
            (
                Landing::ClientResultRelay { result_relay: 7 },
                "client-result-relay-7",
            ),
            (Landing::ClientReview { review: 8 }, "client-review-8"),
            (
                Landing::SettingsSharing {
                    scope: SharingScopeKey::Workspace,
                    audience: "Only me".into(),
                },
                "settings-sharing",
            ),
            (
                Landing::SettingsNotifications {
                    expert_requests: NotificationDeliveryWire::Immediate,
                    changes_affecting_me: NotificationDeliveryWire::Immediate,
                },
                "notification-settings",
            ),
        ] {
            assert_eq!(landing.element_id(), element, "{landing:?}");
            let hex: usize = element.chars().filter(char::is_ascii_hexdigit).count();
            assert!(hex < 32, "{element} carries no uuid");
        }
    }

    #[test]
    fn number_keys_never_collide_between_progress_and_completion() {
        // One store keeps the progress form of execution n under 2n and its
        // completion form under 2n + 1: every key is its own.
        let mut keys = std::collections::BTreeSet::new();
        for number in 1..=64_u64 {
            assert!(keys.insert(number_key(2 * number)), "progress {number}");
            assert!(
                keys.insert(number_key(2 * number + 1)),
                "completion {number}"
            );
        }
        assert_eq!(keys.len(), 128);
        // The key is the number itself, and it is never a record's id: the
        // nil key (a form of the screen as a whole) is not one of them.
        assert_eq!(number_key(7), Uuid::from_u128(7));
        assert!(!keys.contains(&Uuid::nil()));
    }

    #[test]
    fn only_landings_the_official_view_hides_wait_for_exploration() {
        for (landing, hidden) in every_landing() {
            assert_eq!(landing.hidden_by_official_view(), hidden, "{landing:?}");
            // Official view on: only a hidden record waits. Off: nothing does.
            assert_eq!(landing.waits_for_exploration(true), hidden, "{landing:?}");
            assert!(!landing.waits_for_exploration(false), "{landing:?}");
        }
    }

    #[derive(Clone, PartialEq)]
    struct PendingLanding {
        landing: Landing,
    }

    /// `use_landing` under the Official view with `landing` waiting and the
    /// reads holding it.
    #[component]
    fn OfficialLanding(pending: PendingLanding) -> Element {
        let facts = use_signal(|| None);
        let view = use_signal(|| ContentView::Official);
        let read_again = use_signal(|| 0_u64);
        use_context_provider(move || TopicContext {
            facts,
            view,
            read_again,
            assistant: Signal::new(false),
        });
        let landing = pending.landing.clone();
        let on_demand = use_signal(move || OnDemand {
            focus_pending: Some(landing.clone()),
            ..OnDemand::default()
        });
        let mut workbench = fixtures::topic_data(vec![fixtures::claim(1, 2)]);
        workbench.purpose_version = 3;
        let reads = LandingReads {
            workbench: Some(Rc::new(workbench)),
            understanding: Some(Rc::new(understanding_read())),
            agreement: Some(Rc::new(agreement_with(reconsideration(
                1,
                ReconsiderationStatusWire::Open,
                true,
            )))),
            session: Some(Rc::new(session_read())),
            sent: None,
            incoming: None,
            concepts: Some(Rc::new(concepts_read())),
            impact: Some(Rc::new(impact_read())),
            executions: Some(Rc::new(executions_read())),
            artifacts: Some(Rc::new(artifacts_read())),
            handoff: Some(Rc::new(handoff_read())),
            client_relay: Some(Rc::new(client_relay_read())),
            sharing_policy: Some(Rc::new(sharing_policy_read())),
            notifications: Some(notifications_read()),
        };
        let resolved = pending.landing.resolve(&reads).is_some();
        let deferred = use_landing(on_demand, reads);
        rsx! {
            p { "deferred={deferred.read().is_some()}" }
            p { "resolved={resolved}" }
        }
    }

    #[test]
    fn under_the_official_view_a_panel_landing_goes_straight_to_the_focus() {
        for (landing, hidden) in [
            (Landing::Check { id: id(2) }, false),
            (Landing::KeyQuestion { id: id(1) }, false),
            (Landing::Stance { id: id(3) }, false),
            // Positive control: a workbench record the view hides waits.
            (Landing::Purpose { past: 1 }, true),
            // The private session's records are in the panel, which the view
            // never hides.
            (Landing::Turn { id: id(4) }, false),
            (Landing::Insight { id: id(5) }, false),
            (Landing::Summary { id: id(6) }, false),
        ] {
            let mut dom = VirtualDom::new_with_props(
                OfficialLanding,
                OfficialLandingProps {
                    pending: PendingLanding {
                        landing: landing.clone(),
                    },
                },
            );
            dom.rebuild_in_place();
            for _ in 0..4 {
                dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
            }
            let html = dioxus_ssr::render(&dom);
            assert!(
                html.contains(&format!("deferred={hidden}")),
                "{landing:?}: {html}"
            );
        }
    }

    #[test]
    fn assistant_landings_are_drawn_only_when_the_session_holds_the_record() {
        let landings = [
            Landing::Turn { id: id(4) },
            Landing::Insight { id: id(5) },
            Landing::Summary { id: id(6) },
        ];
        let held = LandingReads {
            session: Some(Rc::new(session_read())),
            ..reads(None, None)
        };
        for landing in &landings {
            assert!(landing.drawn(&held), "{landing:?}");
            // No session read: nothing is drawn.
            assert!(!landing.drawn(&reads(None, None)), "{landing:?}");
            // A session read without the record: not drawn.
            let mut emptied = session_read();
            emptied.turns.clear();
            emptied.insights.clear();
            emptied.summaries.clear();
            let without = LandingReads {
                session: Some(Rc::new(emptied)),
                ..reads(None, None)
            };
            assert!(!landing.drawn(&without), "{landing:?}");
        }
        // Another kind's id is not this record.
        assert!(!Landing::Turn { id: id(5) }.drawn(&held));
        assert!(!Landing::Insight { id: id(6) }.drawn(&held));
        assert!(!Landing::Summary { id: id(4) }.drawn(&held));
    }

    #[test]
    fn assistant_landings_use_record_anchors() {
        let uuid = Uuid::from_u128(0x0123_4567_89ab_cdef_0123_4567_89ab_cdef);
        for (landing, kind) in [
            (Landing::Turn { id: uuid }, "qa"),
            (Landing::Insight { id: uuid }, "insight"),
            (Landing::Summary { id: uuid }, "summary"),
        ] {
            let anchor = landing.element_id();
            assert_eq!(anchor, record_anchor(kind, &uuid), "{landing:?}");
            assert!(!crate::test_support::has_uuid(&anchor), "{anchor}");
            assert!(!anchor.contains(&uuid.to_string()), "{anchor}");
        }
    }

    #[test]
    fn workbench_landings_use_record_anchors() {
        let uuid = Uuid::from_u128(0x0123_4567_89ab_cdef_0123_4567_89ab_cdef);
        let other = Uuid::from_u128(0xfedc_ba98_7654_3210_fedc_ba98_7654_3210);
        for (landing, kind) in [
            (
                Landing::Claim {
                    id: uuid,
                    past: None,
                },
                "claim",
            ),
            (
                Landing::Objection {
                    id: uuid,
                    past: Some(2),
                },
                "objection",
            ),
            (
                Landing::Invariant {
                    id: uuid,
                    past: None,
                },
                "invariant",
            ),
            (
                Landing::Material {
                    id: uuid,
                    past: None,
                },
                "material",
            ),
            (Landing::MaterialWithdrawn { id: uuid }, "material"),
            (Landing::MaterialReported { id: uuid }, "material"),
        ] {
            let anchor = landing.element_id();
            assert_eq!(anchor, record_anchor(kind, &uuid), "{landing:?}");
            assert_eq!(anchor, format!("{kind}-456789abcdef"), "{landing:?}");
            assert!(!crate::test_support::has_uuid(&anchor), "{anchor}");
            assert!(!anchor.contains(&uuid.to_string()), "{anchor}");
        }
        // A relation lands on its row, named by the two claims' tails.
        let relation = Landing::Relation {
            from: uuid,
            to: other,
            kind: "Disputes".into(),
        };
        assert_eq!(
            relation.element_id(),
            "relation-disputes-456789abcdef-ba9876543210"
        );
        assert!(!crate::test_support::has_uuid(&relation.element_id()));
        // The text form of the same identifier names the same record.
        assert_eq!(
            record_anchor_of("claim", &uuid.to_string()),
            record_anchor("claim", &uuid)
        );
        assert_eq!(record_anchor_of("claim", "c1"), "claim-c1");
    }

    // ── Expert requests, breadth and depth checks, key question reviews ──

    fn sent_request(n: u128) -> ExpertRequestWire {
        ExpertRequestWire {
            request_id: id(n).to_string(),
            session_id: id(7).to_string(),
            topic_id: id(8).to_string(),
            recipient_id: id(9).to_string(),
            question: "Q".into(),
            reason: "R".into(),
            scope: "topic".into(),
            context_topic_version: 1,
            source_turn_id: id(4).to_string(),
            status: ideapot_wire::ExpertRequestStatusWire::Pending,
            blocked_by: None,
            remaining: 3,
            recipient_handle: Some("tracer_observer".into()),
            recipient_can_see: true,
            sent_at_micros: Some(1),
            response: None,
        }
    }

    fn incoming_request(n: u128, answered: bool) -> IncomingExpertRequestWire {
        IncomingExpertRequestWire {
            request_id: id(n).to_string(),
            requester: "tracer_owner".into(),
            question: "Q".into(),
            reason: "R".into(),
            context_topic_version: 1,
            sent_at_micros: 1,
            response: answered.then(|| ideapot_wire::ExpertResponseWire {
                state: ideapot_wire::ExpertResponseStateWire::Answered,
                answer: Some("A".into()),
                note: None,
                responded_at_micros: Some(2),
                context_topic_version: Some(1),
                available: true,
            }),
        }
    }

    /// A session holding one breadth and depth check (`id(20)`) whose key
    /// questions were added for `adopted`.
    fn session_with_check(adopted: Option<u64>) -> AiSessionWire {
        let mut session = session_read();
        session.breadth_depth_checks = vec![ideapot_wire::BreadthDepthCheckWire {
            check_id: id(20).to_string(),
            areas: vec![],
            answer: session.turns[0].answer.clone(),
            missing_members: vec![],
            members_changed: false,
            records_used: ideapot_wire::RecordsUsedWire {
                perspective_records: 0,
                materials: 0,
                related_reasons: 0,
            },
            proposals: Some(ideapot_wire::KeyQuestionProposalsWire {
                status: ideapot_wire::ProposalStatusWire::Current,
                questions: vec![],
                adopted_for_topic_version: adopted,
                replaces_current: false,
            }),
        }];
        session
    }

    fn expert_landings() -> [Landing; 5] {
        [
            Landing::SentRequest { id: id(30) },
            Landing::IncomingState { id: id(31) },
            Landing::BreadthCheck { id: id(20) },
            Landing::KeyQuestionsAdopted {
                check: id(20),
                past: None,
            },
            Landing::KeyQuestionsAdopted {
                check: id(20),
                past: Some(3),
            },
        ]
    }

    #[test]
    fn a_review_reports_every_problem_and_sends_nothing() {
        let mut model = NoteModel::default();
        model.pin(&read("", 1));
        model.edit(NoteEdit::Reason("  ".into()));
        // Both rules fail: both are reported, in field order, the first one
        // for the focus; nothing is retained or sent.
        assert_eq!(model.review(), Some(NoteField::Text));
        assert_eq!(model.status, Some(FormStatus::Invalid(2)));
        assert!(model.issues.message_of(NoteField::Text).is_some());
        assert!(model.issues.message_of(NoteField::Reason).is_some());
        assert!(model.retry.request.is_none());
        assert!(!model.busy());
        // A corrected field loses only its own problem.
        model.edit(NoteEdit::Text("Scope".into()));
        assert_eq!(model.review(), Some(NoteField::Reason));
        assert_eq!(model.status, Some(FormStatus::Invalid(1)));
        // Positive control: a valid draft has no problem, the count that was
        // shown goes and the retained request stays as it was.
        model.edit(NoteEdit::Reason("Because".into()));
        assert_eq!(model.review(), None);
        assert!(model.status.is_none());
        assert!(model.issues.is_empty());
        let first = sent(&mut model);
        let generation = model.generation;
        assert!(model.settle(generation, Err(lost())).unwrap().0.is_err());
        assert!(model.retry.unknown);
        assert_eq!(model.review(), None);
        assert_eq!(model.status, Some(FormStatus::Unknown));
        // The send step still compares with the retained request.
        assert_eq!(sent(&mut model), first);
    }

    #[test]
    fn expert_landings_wait_for_the_read_that_holds_the_record() {
        let held = LandingReads {
            session: Some(Rc::new(session_with_check(Some(4)))),
            sent: Some(Rc::new(vec![sent_request(30)])),
            incoming: Some(Rc::new(vec![incoming_request(31, true)])),
            ..reads(None, None)
        };
        for landing in expert_landings() {
            assert!(landing.drawn(&held), "{landing:?}");
            // No read at all holds nothing.
            assert!(!landing.drawn(&reads(None, None)), "{landing:?}");
        }
        // A read without the record does not hold it.
        let without = LandingReads {
            session: Some(Rc::new(session_read())),
            sent: Some(Rc::new(vec![sent_request(32)])),
            incoming: Some(Rc::new(vec![incoming_request(31, false)])),
            ..reads(None, None)
        };
        for landing in expert_landings() {
            assert!(!landing.drawn(&without), "{landing:?}");
        }
        // The breadth and depth check is there before its questions are added.
        assert!(Landing::BreadthCheck { id: id(20) }.drawn(&LandingReads {
            session: Some(Rc::new(session_with_check(None))),
            ..reads(None, None)
        }));
        // Another request or check is not this record.
        assert!(!Landing::SentRequest { id: id(31) }.drawn(&held));
        assert!(!Landing::IncomingState { id: id(30) }.drawn(&held));
        assert!(!Landing::BreadthCheck { id: id(21) }.drawn(&held));
        assert!(!Landing::KeyQuestionsAdopted {
            check: id(21),
            past: None
        }
        .drawn(&held));
        // A re-adoption of an older topic version waits for the newer one.
        assert!(!Landing::KeyQuestionsAdopted {
            check: id(20),
            past: Some(5)
        }
        .drawn(&held));
    }

    fn withdrawal_landings() -> [Landing; 2] {
        [
            Landing::SentWithdrawn { id: id(30) },
            Landing::IncomingWithdrawn { id: id(31) },
        ]
    }

    #[test]
    fn a_withdrawal_landing_waits_for_the_read_that_shows_the_withdrawal() {
        use ideapot_wire::{ExpertResponseStateWire as State, ExpertResponseWire};
        let response = |state: State| ExpertResponseWire {
            state,
            answer: None,
            note: None,
            responded_at_micros: Some(2),
            context_topic_version: Some(1),
            available: false,
        };
        // The request and the answer are on the screen with their old state
        // (pending, answered): the focus would land before the change is drawn.
        let old = LandingReads {
            sent: Some(Rc::new(vec![sent_request(30)])),
            incoming: Some(Rc::new(vec![incoming_request(31, true)])),
            ..reads(None, None)
        };
        for landing in withdrawal_landings() {
            assert!(!landing.drawn(&old), "{landing:?}");
            assert!(!landing.drawn(&reads(None, None)), "{landing:?}");
        }
        // The read that shows the withdrawal holds it.
        let mut withdrawn_request = sent_request(30);
        withdrawn_request.response = Some(response(State::RequestWithdrawn));
        let mut withdrawn_answer = incoming_request(31, true);
        withdrawn_answer.response = Some(response(State::AnswerWithdrawn));
        let shown = LandingReads {
            sent: Some(Rc::new(vec![withdrawn_request.clone()])),
            incoming: Some(Rc::new(vec![withdrawn_answer.clone()])),
            ..reads(None, None)
        };
        for landing in withdrawal_landings() {
            assert!(landing.drawn(&shown), "{landing:?}");
            assert!(!landing.hidden_by_official_view(), "{landing:?}");
        }
        // Another request's withdrawal is not this one, and a declined
        // request is not a withdrawn answer.
        let mut declined = incoming_request(31, true);
        declined.response = Some(response(State::Declined));
        // A request the expert answered or declined is not a withdrawn request.
        for state in [State::Answered, State::Declined] {
            let mut other = sent_request(30);
            other.response = Some(response(state));
            assert!(!Landing::SentWithdrawn { id: id(30) }.drawn(&LandingReads {
                sent: Some(Rc::new(vec![other])),
                ..reads(None, None)
            }));
        }
        assert!(!Landing::SentWithdrawn { id: id(32) }.drawn(&shown));
        assert!(!Landing::IncomingWithdrawn { id: id(32) }.drawn(&shown));
        assert!(
            !Landing::IncomingWithdrawn { id: id(31) }.drawn(&LandingReads {
                incoming: Some(Rc::new(vec![declined])),
                ..reads(None, None)
            })
        );
    }

    #[test]
    fn expert_and_check_landings_are_not_hidden_by_the_official_view() {
        for landing in expert_landings() {
            assert!(!landing.hidden_by_official_view(), "{landing:?}");
            assert!(!landing.waits_for_exploration(true), "{landing:?}");
            assert!(!landing.waits_for_exploration(false), "{landing:?}");
        }
        // Positive control: a workbench record the view hides does wait.
        assert!(Landing::Purpose { past: 1 }.waits_for_exploration(true));
    }

    #[test]
    fn expert_landings_carry_anchors_not_identifiers() {
        let uuid = Uuid::from_u128(0x0123_4567_89ab_cdef_0123_4567_89ab_cdef);
        for (landing, expected) in [
            (
                Landing::SentRequest { id: uuid },
                record_anchor("sent-request", &uuid),
            ),
            (
                Landing::IncomingState { id: uuid },
                format!("{}-state", record_anchor("incoming-request", &uuid)),
            ),
            (
                Landing::BreadthCheck { id: uuid },
                record_anchor("breadth-depth-check", &uuid),
            ),
            (
                Landing::KeyQuestionsAdopted {
                    check: uuid,
                    past: None,
                },
                record_anchor("key-question-adopted", &uuid),
            ),
            (
                Landing::SentWithdrawn { id: uuid },
                record_anchor("sent-request", &uuid),
            ),
            (
                Landing::IncomingWithdrawn { id: uuid },
                format!("{}-state", record_anchor("incoming-request", &uuid)),
            ),
        ] {
            let anchor = landing.element_id();
            assert_eq!(anchor, expected, "{landing:?}");
            assert!(!crate::test_support::has_uuid(&anchor), "{anchor}");
            assert!(!anchor.contains(&uuid.to_string()), "{anchor}");
        }
    }

    #[test]
    fn panel_landings_are_drawn_only_when_the_read_holds_the_record() {
        let (question, check, stance) = (
            Landing::KeyQuestion { id: id(1) },
            Landing::Check { id: id(2) },
            Landing::Stance { id: id(3) },
        );
        let held = reads(Some(understanding_read()), None);
        for landing in [&question, &check, &stance] {
            assert!(landing.drawn(&held), "{landing:?}");
            // No understanding read, or one without the record: not drawn.
            assert!(!landing.drawn(&reads(None, Some(agreement_read(Some(1))))));
            let mut other = understanding_read();
            other.key_questions.clear();
            other.my_checks.clear();
            other.my_stances.clear();
            assert!(!landing.drawn(&reads(Some(other), None)), "{landing:?}");
        }
        // Another record's id is not this record.
        assert!(!Landing::Check { id: id(1) }.drawn(&held));
        assert!(!Landing::Stance { id: id(2) }.drawn(&held));

        // The wording: a first proposal needs a decision, a revision a newer one.
        let proposal = Landing::Wording { past: None };
        let revision = Landing::Wording { past: Some(2) };
        assert!(!proposal.drawn(&reads(None, Some(agreement_read(None)))));
        assert!(proposal.drawn(&reads(None, Some(agreement_read(Some(1))))));
        assert!(!proposal.drawn(&reads(Some(understanding_read()), None)));
        assert!(!revision.drawn(&reads(None, Some(agreement_read(Some(2))))));
        assert!(revision.drawn(&reads(None, Some(agreement_read(Some(3))))));

        // The statement: the viewer's own row says exactly it, nobody else's.
        let own = Landing::Statement {
            position: "Agree".into(),
            wording_version: 2,
            topic_version: 7,
            reason: "Old reason".into(),
        };
        // The same position again with a new reason is not the old record:
        // the focus waits for the read that holds the new one.
        let again = Landing::Statement {
            position: "Agree".into(),
            wording_version: 2,
            topic_version: 7,
            reason: "New reason".into(),
        };
        assert!(!again.drawn(&reads(None, Some(agreement_read(Some(2))))));
        assert!(own.drawn(&reads(None, Some(agreement_read(Some(2))))));
        let other_members = Landing::Statement {
            position: "Dissent".into(),
            wording_version: 2,
            topic_version: 7,
            reason: "Old reason".into(),
        };
        assert!(!other_members.drawn(&reads(None, Some(agreement_read(Some(2))))));
        let older = Landing::Statement {
            position: "Agree".into(),
            wording_version: 2,
            topic_version: 6,
            reason: "Old reason".into(),
        };
        assert!(!older.drawn(&reads(None, Some(agreement_read(Some(2))))));
        assert!(!own.drawn(&reads(Some(understanding_read()), None)));

        // A workbench record is found in the workbench read only.
        let mut workbench = fixtures::topic_data(vec![]);
        workbench.purpose_version = 3;
        let purpose = Landing::Purpose { past: 1 };
        assert!(purpose.drawn(&LandingReads::workbench(Rc::new(workbench))));
        assert!(!purpose.drawn(&held));
    }

    #[test]
    fn understanding_and_agreement_requests_land_where_their_commit_is() {
        use ideapot_wire::agreement::AgreementActionWire;
        use ideapot_wire::understanding::UnderstandingActionWire;
        let recorded = id(8);
        for (action, landing, element) in [
            (
                UnderstandingActionWire::PoseKeyQuestion {
                    question: "Q".into(),
                },
                Landing::KeyQuestion { id: recorded },
                record_anchor("key-question", &recorded),
            ),
            (
                UnderstandingActionWire::RecordAlignment {
                    topic_version: 4,
                    answers: vec![],
                    reason: "R".into(),
                    personal: None,
                },
                Landing::Check { id: recorded },
                record_anchor("check", &recorded),
            ),
            (
                UnderstandingActionWire::RecordStance {
                    topic_version: 4,
                    position: "Support".into(),
                    reason: "R".into(),
                    audience: "Holder".into(),
                },
                Landing::Stance { id: recorded },
                record_anchor("stance", &recorded),
            ),
        ] {
            let landed = landing_of_understanding(&action, recorded);
            assert_eq!(landed, landing);
            assert_eq!(landed.element_id(), element);
            // The page names the record by its pseudonym, never by its id.
            assert!(!landed.element_id().contains(&recorded.to_string()));
        }
        let propose = AgreementActionWire::ProposeDecision {
            topic_version: 7,
            wording: "W".into(),
            conditions: String::new(),
            uncertainty: String::new(),
            premises: vec![],
        };
        let revise = AgreementActionWire::ReviseDecision {
            topic_version: 7,
            wording_version: 4,
            wording: "W".into(),
            conditions: String::new(),
            uncertainty: String::new(),
            reason: "R".into(),
            premises: vec![],
        };
        let statement = AgreementActionWire::RecordDecisionStatement {
            topic_version: 7,
            wording_version: 2,
            position: "Agree".into(),
            reason: "R".into(),
            audience: "Holder".into(),
        };
        assert_eq!(
            landing_of_agreement(&propose),
            Landing::Wording { past: None }
        );
        assert_eq!(
            landing_of_agreement(&revise),
            Landing::Wording { past: Some(4) }
        );
        let landed = landing_of_agreement(&statement);
        assert_eq!(
            landed,
            Landing::Statement {
                position: "Agree".into(),
                wording_version: 2,
                topic_version: 7,
                reason: "R".into(),
            }
        );
        assert_eq!(landed.element_id(), "alignment-member-you");
        assert_eq!(
            landing_of_agreement(&revise).element_id(),
            "decision-wording"
        );
    }

    #[test]
    fn an_unconfirmed_form_stays_offered_when_it_is_no_longer_allowed() {
        let ctx = read("Text", 1);
        let mut model = NoteModel::default();
        // Not allowed and nothing in flight: not offered (positive control).
        assert!(!action_offered(false, &model));
        assert!(action_offered(true, &model));
        touched(&mut model, &ctx, "Why");
        let first = sent(&mut model);
        assert!(action_offered(false, &model), "in flight");
        let generation = model.generation;
        let _ = model.settle(generation, Err(lost()));
        assert!(model.retry.unknown);
        assert!(action_offered(false, &model), "unknown outcome");
        // The same input confirms it with the same request.
        assert_eq!(sent(&mut model), first);
        let generation = model.generation;
        let _ = model.settle(generation, Ok(id(5)));
        assert!(!action_offered(false, &model), "confirmed");
        assert!(action_offered(true, &model));
    }

    #[component]
    fn BlockedHarness(blocked: bool) -> Element {
        let on_demand = use_signal(OnDemand::default);
        rsx! {
            FormDisclosure {
                base: "check-understanding",
                label: Msg::CheckUnderstandingOpen,
                outcome: Msg::CheckRecorded,
                offered: true,
                blocked_reason: blocked.then_some(Msg::CheckBlocked),
                on_demand,
                data: std::rc::Rc::new(fixtures::topic_data(vec![])),
                p { id: "inside", "the form" }
            }
        }
    }

    fn blocked_opener(blocked: bool) -> String {
        let mut vdom = VirtualDom::new_with_props(BlockedHarness, BlockedHarnessProps { blocked });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn a_blocked_opener_is_aria_disabled_with_an_adjacent_reason() {
        let html = blocked_opener(true);
        let opener = &html[html
            .find("id=\"check-understanding-toggle\"")
            .expect("opener")..];
        let opener = &opener[..opener.find("</button>").expect("end")];
        assert!(opener.contains("aria-disabled=\"true\""), "{html}");
        assert!(
            opener.contains("aria-describedby=\"check-understanding-toggle-reason\""),
            "{html}"
        );
        assert!(
            html.contains("id=\"check-understanding-toggle-reason\""),
            "{html}"
        );
        assert!(
            html.contains("Add a key question before checking understanding."),
            "{html}"
        );
        // Positive control: an opener that is not blocked has neither.
        let free = blocked_opener(false);
        assert!(!free.contains("aria-disabled"), "{free}");
        assert!(
            !free.contains("check-understanding-toggle-reason"),
            "{free}"
        );
    }

    // ── A kind with an original to upload, a pinned version and a final refusal ──

    #[derive(Debug, Clone, PartialEq)]
    struct Doc;

    #[derive(Debug, Clone, Default, PartialEq)]
    struct DocDraft {
        file: Option<PendingUpload>,
        attachment: Option<MaterialAttachmentWire>,
        version: Option<u64>,
        reason: String,
        kind: String,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    enum DocField {
        File,
        Reason,
    }

    enum DocEdit {
        File(Option<PendingUpload>),
        Reason(String),
        Kind(String),
    }

    /// What the read says: the material's current version.
    type DocCtx = u64;

    impl FormSpec for Doc {
        type Draft = DocDraft;
        type Field = DocField;
        type Edit = DocEdit;
        type Ctx = DocCtx;
        type Request = WorkbenchCommandWire;
        const FOLLOWS_READ: bool = false;

        fn initial(_: &DocCtx) -> DocDraft {
            DocDraft::default()
        }

        fn apply(draft: &mut DocDraft, edit: DocEdit) -> DocField {
            match edit {
                DocEdit::File(file) => {
                    draft.file = file;
                    draft.attachment = None;
                    DocField::File
                }
                DocEdit::Reason(reason) => {
                    draft.reason = reason;
                    DocField::Reason
                }
                DocEdit::Kind(kind) => {
                    draft.kind = kind;
                    DocField::Reason
                }
            }
        }

        fn validate(draft: &DocDraft) -> Issues<DocField> {
            let mut issues = Vec::new();
            if draft.file.is_none() {
                issues.push(Issue {
                    field: DocField::File,
                    message: Msg::ClaimBodyRequired,
                });
            }
            if draft.reason.trim().is_empty() {
                issues.push(Issue {
                    field: DocField::Reason,
                    message: Msg::ClaimBodyRequired,
                });
            }
            Issues::new(issues)
        }

        fn revalidates(_: DocField) -> bool {
            false
        }

        fn request(topic_id: Uuid, draft: &DocDraft) -> WorkbenchCommandWire {
            workbench_request(
                topic_id,
                WorkbenchActionWire::ReviseMaterial {
                    material_id: Uuid::from_u128(5),
                    version: draft.version.unwrap_or(0),
                    filename: draft
                        .file
                        .as_ref()
                        .map(|file| file.filename.clone())
                        .unwrap_or_default(),
                    body: String::new(),
                    reason: draft.reason.clone(),
                    attachment: draft.attachment.clone(),
                    interpretation: None,
                    position: None,
                },
            )
        }

        fn field_id(field: DocField, base: &str) -> String {
            match field {
                DocField::File => format!("{base}-file"),
                DocField::Reason => format!("{base}-reason"),
            }
        }

        fn server_field(refusal: Rejection) -> Option<DocField> {
            refusal.is(image_too_large()).then_some(DocField::File)
        }

        fn upload(draft: &DocDraft) -> Option<PendingUpload> {
            draft.file.clone().filter(|_| draft.attachment.is_none())
        }

        fn upload_field(_: &DocDraft) -> Option<DocField> {
            Some(DocField::File)
        }

        fn attach(draft: &mut DocDraft, attachment: MaterialAttachmentWire) {
            draft.attachment = Some(attachment);
        }

        fn after_refusal(draft: &mut DocDraft, refusal: Rejection) {
            if refusal.is(MessageCodeWire::OriginalExpired) {
                draft.attachment = None;
            }
        }

        fn forgets_refused() -> bool {
            true
        }

        fn keeps_on_read_again(draft: &mut DocDraft) -> bool {
            draft.version = None;
            true
        }

        fn refresh_pin(draft: &mut DocDraft, ctx: &DocCtx) {
            draft.version.get_or_insert(*ctx);
        }

        fn after_success(previous: &DocDraft) -> DocDraft {
            DocDraft {
                kind: previous.kind.clone(),
                ..DocDraft::default()
            }
        }
    }

    type DocModel = FormModel<Doc>;

    fn pdf() -> PendingUpload {
        PendingUpload {
            filename: "memo.pdf".into(),
            bytes: Rc::from(&b"%PDF-1.7"[..]),
            target_material_id: None,
        }
    }

    pub(crate) fn sample_attachment() -> MaterialAttachmentWire {
        MaterialAttachmentWire {
            blob: ideapot_kernel::blob::BlobRef::of(
                ideapot_kernel::blob::BlobKey(Uuid::from_u128(7)),
                b"%PDF-1.7",
            ),
            media_type: "application/pdf".into(),
        }
    }

    /// A draft with a file and a reason, pinned at version `3`.
    fn doc_ready() -> DocModel {
        let mut model = DocModel::default();
        model.pin(&3);
        model.edit(DocEdit::File(Some(pdf())));
        model.edit(DocEdit::Reason("Newer scan".into()));
        model
    }

    const TOPIC: Uuid = Uuid::from_u128(9);

    fn doc_sent(model: &mut DocModel) -> WorkbenchCommandWire {
        match model.submit(TOPIC) {
            Submission::Send(request) => *request,
            other => panic!("expected a request, got {other:?}"),
        }
    }

    /// Submits, uploads and submits again, as the frame does.
    fn doc_uploaded_and_sent(model: &mut DocModel) -> WorkbenchCommandWire {
        assert!(matches!(model.submit(TOPIC), Submission::Upload(_)));
        let generation = model.generation;
        assert_eq!(
            model.uploaded(generation, Ok(sample_attachment())),
            Uploaded::Done
        );
        doc_sent(model)
    }

    #[test]
    fn an_upload_happens_once_after_validation_and_before_the_request() {
        let mut model = DocModel::default();
        model.pin(&3);
        // Problems first: nothing is uploaded for a draft that is not valid.
        model.edit(DocEdit::File(Some(pdf())));
        assert_eq!(
            model.submit(TOPIC),
            Submission::Invalid(DocField::Reason),
            "the reason is missing"
        );
        assert!(!model.uploading, "no upload for an invalid draft");

        model.edit(DocEdit::Reason("Newer scan".into()));
        assert_eq!(model.submit(TOPIC), Submission::Upload(pdf()));
        assert!(model.uploading && model.unsettled());
        assert_eq!(
            model.submit(TOPIC),
            Submission::Busy,
            "one upload at a time"
        );

        // The reference comes back: the request carries it, and the file is
        // not uploaded again.
        let generation = model.generation;
        assert_eq!(
            model.uploaded(generation, Ok(sample_attachment())),
            Uploaded::Done
        );
        assert!(!model.uploading);
        let request = doc_sent(&mut model);
        let WorkbenchActionWire::ReviseMaterial {
            attachment,
            version,
            ..
        } = request.action
        else {
            panic!("a new version");
        };
        assert_eq!(attachment, Some(sample_attachment()));
        assert_eq!(version, 3, "the pinned version");
    }

    #[test]
    fn an_unknown_registration_resubmits_the_same_uploaded_reference() {
        let mut model = doc_ready();
        let first = doc_uploaded_and_sent(&mut model);
        let generation = model.generation;
        let _ = model.settle(generation, Err(lost()));
        assert!(model.retry.unknown);
        // Unchanged: the same request (same command id, same reference), with
        // no second upload.
        assert_eq!(doc_sent(&mut model), first);
        // A changed reason is not sent and does not upload either.
        let generation = model.generation;
        let _ = model.settle(generation, Err(lost()));
        model.edit(DocEdit::Reason("Other".into()));
        assert_eq!(model.submit(TOPIC), Submission::Edited);
        assert!(!model.uploading);
        assert_eq!(model.draft.attachment, Some(sample_attachment()), "kept");
    }

    #[test]
    fn a_refusal_to_upload_again_drops_only_the_reference() {
        let mut model = doc_ready();
        let first = doc_uploaded_and_sent(&mut model);
        let generation = model.generation;
        let _ = model.settle(
            generation,
            Err(crate::test_support::coded(MessageCodeWire::OriginalExpired)),
        );
        assert_eq!(model.draft.attachment, None, "the reference is gone");
        assert_eq!(model.draft.file, Some(pdf()), "the file stays");
        assert_eq!(model.draft.reason, "Newer scan", "so does the reason");
        // The next submit uploads again and sends a new command.
        let second = doc_uploaded_and_sent(&mut model);
        assert_ne!(second.command_id, first.command_id);

        // Any other refusal keeps the reference.
        let generation = model.generation;
        let _ = model.settle(
            generation,
            Err(crate::test_support::coded(image_too_large())),
        );
        assert_eq!(model.draft.attachment, Some(sample_attachment()));
    }

    #[test]
    fn upload_failures_keep_the_draft_and_say_why() {
        for (failure, status, focus) in [
            (
                UploadFailure::Rejected(Rejection::of(image_too_large())),
                FormStatus::Rejected(Rejection::of(image_too_large())),
                Some(DocField::File),
            ),
            (UploadFailure::NotFound, FormStatus::TopicUnavailable, None),
            (
                UploadFailure::Unavailable,
                FormStatus::UploadUnavailable,
                None,
            ),
        ] {
            let mut model = doc_ready();
            let before = model.draft.clone();
            assert!(matches!(model.submit(TOPIC), Submission::Upload(_)));
            let generation = model.generation;
            assert_eq!(
                model.uploaded(generation, Err(failure)),
                Uploaded::Failed(focus)
            );
            assert_eq!(model.status.as_ref(), Some(&status));
            assert_eq!(model.draft, before, "{status:?}: the draft stays");
            assert!(!model.uploading && !model.unsettled());
            // A refused file is the file field's problem, in the server's words.
            assert_eq!(
                model.issues.message_of(DocField::File).is_some(),
                focus.is_some()
            );
            // Submitting again uploads again.
            assert!(matches!(model.submit(TOPIC), Submission::Upload(_)));
        }
        assert_eq!(FormStatus::UploadUnavailable.tone(), Tone::Error);
        assert_eq!(
            FormStatus::UploadUnavailable.message(),
            Msg::FormUploadUnavailable
        );

        // An answer to an upload started before a reset settles nothing.
        let mut model = doc_ready();
        assert!(matches!(model.submit(TOPIC), Submission::Upload(_)));
        let old = model.generation;
        model.reset();
        assert_eq!(
            model.uploaded(old, Ok(sample_attachment())),
            Uploaded::Stale
        );
        assert_eq!(model.draft, DocDraft::default());
    }

    #[test]
    fn an_upload_in_flight_keeps_the_form_unsettled() {
        let mut model = doc_ready();
        assert!(!model.unsettled() && !model.busy());
        assert!(matches!(model.submit(TOPIC), Submission::Upload(_)));
        // Nothing is pending or unknown yet: only the upload says so.
        assert!(!model.retry.pending && !model.retry.unknown);
        assert!(model.unsettled());
        assert!(model.busy(), "the button says it is working");
        let generation = model.generation;
        let _ = model.uploaded(generation, Err(UploadFailure::Unavailable));
        assert!(!model.unsettled() && !model.busy());
    }

    #[test]
    fn a_kept_draft_takes_the_current_version_after_read_again() {
        let mut model = doc_ready();
        model.observe_reload(1);
        let _ = doc_uploaded_and_sent(&mut model);
        let generation = model.generation;
        let conflict = crate::test_support::coded(ideapot_wire::MessageCodeWire::ContextChanged);
        let _ = model.settle(generation, Err(conflict));
        assert!(model.retry.conflicted);
        // A live refresh of the same read changes nothing.
        model.observe_reload(1);
        assert_eq!(model.draft.version, Some(3));

        // Read again: the draft stays (file, reference, reason), the problem
        // and the old pin go, and the next touch pins the current version.
        model.observe_reload(2);
        assert_eq!(model.draft.file, Some(pdf()));
        assert_eq!(model.draft.attachment, Some(sample_attachment()));
        assert_eq!(model.draft.reason, "Newer scan");
        assert_eq!(model.draft.version, None);
        assert!(model.status.is_none() && model.issues.is_empty());
        assert_eq!(model.retry, Retry::new());
        model.pin(&5);
        assert_eq!(model.draft.version, Some(5), "the current version");
        let request = doc_sent(&mut model);
        let WorkbenchActionWire::ReviseMaterial {
            version,
            attachment,
            ..
        } = request.action
        else {
            panic!("a new version");
        };
        assert_eq!((version, attachment), (5, Some(sample_attachment())));

        // A kind that does not keep its draft discards it, as before.
        let mut note = NoteModel::default();
        note.observe_reload(1);
        touched(&mut note, &read("Mine", 3), "Because");
        sent(&mut note);
        let generation = note.generation;
        let conflict = crate::test_support::coded(ideapot_wire::MessageCodeWire::ContextChanged);
        let _ = note.settle(generation, Err(conflict));
        note.observe_reload(2);
        assert_eq!(note.shown(&read("Theirs", 4)).text, "Theirs");
    }

    #[test]
    fn a_refused_request_is_forgotten_only_when_the_spec_says_so() {
        // A kind that forgets: a final refusal frees the identity.
        let mut model = doc_ready();
        let first = doc_uploaded_and_sent(&mut model);
        let generation = model.generation;
        let _ = model.settle(
            generation,
            Err(crate::test_support::coded(MessageCodeWire::Denied)),
        );
        assert_eq!(model.retry.request, None);
        let second = doc_sent(&mut model);
        assert_ne!(second.command_id, first.command_id);

        // An unreachable topic, an unknown outcome and a conflict keep it.
        for error in [
            crate::test_support::coded(MessageCodeWire::NotFound),
            lost(),
            crate::test_support::coded(ideapot_wire::MessageCodeWire::ContextChanged),
            crate::routes::topic_refused(),
        ] {
            let mut model = doc_ready();
            let first = doc_uploaded_and_sent(&mut model);
            let generation = model.generation;
            let _ = model.settle(generation, Err(error));
            assert_eq!(model.retry.request, Some(first));
        }

        // A kind that does not (the default): the same input is the same
        // command after a refusal.
        let mut note = NoteModel::default();
        touched(&mut note, &read("Mine", 3), "Because");
        let first = sent(&mut note);
        let generation = note.generation;
        let _ = note.settle(
            generation,
            Err(crate::test_support::coded(purpose_required())),
        );
        assert_eq!(note.retry.request, Some(first.clone()));
        assert_eq!(sent(&mut note), first);
    }

    #[test]
    fn after_success_keeps_what_the_spec_keeps() {
        let mut model = doc_ready();
        model.edit(DocEdit::Kind("Offline record".into()));
        let _ = doc_uploaded_and_sent(&mut model);
        let generation = model.generation;
        let _ = model.settle(generation, Ok(Uuid::from_u128(1)));
        assert_eq!(model.draft.kind, "Offline record", "what the kind keeps");
        assert_eq!(model.draft.file, None);
        assert_eq!(model.draft.attachment, None);
        assert_eq!(model.draft.reason, "");
        assert_eq!(model.retry, Retry::new());

        // The default starts from nothing (the note's text is the read's).
        let mut note = NoteModel::default();
        touched(&mut note, &read("Mine", 3), "Because");
        sent(&mut note);
        let generation = note.generation;
        let _ = note.settle(generation, Ok(Uuid::from_u128(1)));
        assert_eq!(note.draft, NoteDraft::default());
    }

    #[test]
    fn material_landings_are_drawn_only_when_the_read_holds_the_change() {
        use ideapot_wire::workbench::ChangeReasonWire;
        let change = || ChangeReasonWire {
            reason: "Why".into(),
            changed_by: "owner".into(),
            changed_at_micros: 0,
        };
        let mut plain_material = fixtures::material(1, "Plain", 2);
        plain_material.can_withdraw = true;
        plain_material.can_report_access_lost = true;
        let mut withdrawn = fixtures::material(2, "Withdrawn", 3);
        withdrawn.withdrawal = Some(change());
        let mut reported = fixtures::material(3, "Reported", 1);
        reported.access_losses = vec![change()];
        // Reported by someone else, and still mine to report: not mine yet.
        let mut elsewhere = fixtures::material(4, "Elsewhere", 1);
        elsewhere.access_losses = vec![change()];
        elsewhere.can_report_access_lost = true;
        let mut data = fixtures::topic_data(vec![]);
        data.materials = vec![plain_material, withdrawn, reported, elsewhere];
        let drawn =
            |landing: Landing| landing.drawn(&LandingReads::workbench(Rc::new(data.clone())));
        let id = |n: u128| Uuid::from_u128(n);

        // A new material only has to be there.
        assert!(drawn(Landing::Material {
            id: id(1),
            past: None
        }));
        assert!(!drawn(Landing::Material {
            id: id(77),
            past: None
        }));
        // A new version has to be newer than the version it was drafted at.
        assert!(drawn(Landing::Material {
            id: id(1),
            past: Some(1)
        }));
        assert!(!drawn(Landing::Material {
            id: id(1),
            past: Some(2)
        }));
        // A withdrawal has to be on the record.
        assert!(drawn(Landing::MaterialWithdrawn { id: id(2) }));
        assert!(!drawn(Landing::MaterialWithdrawn { id: id(1) }));
        // A report has to be this member's own, and no longer offered.
        assert!(drawn(Landing::MaterialReported { id: id(3) }));
        assert!(!drawn(Landing::MaterialReported { id: id(1) }));
        assert!(!drawn(Landing::MaterialReported { id: id(4) }));

        // They land on the material's article.
        for landing in [
            Landing::Material {
                id: id(1),
                past: None,
            },
            Landing::MaterialWithdrawn { id: id(1) },
            Landing::MaterialReported { id: id(1) },
        ] {
            assert_eq!(landing.element_id(), record_anchor("material", &id(1)));
        }

        // And a request lands where it made or changed something.
        let revise = WorkbenchActionWire::ReviseMaterial {
            material_id: id(1),
            version: 4,
            filename: String::new(),
            body: String::new(),
            reason: "Why".into(),
            attachment: None,
            interpretation: None,
            position: None,
        };
        assert_eq!(
            landing_of(&revise, id(99)),
            Some(Landing::Material {
                id: id(1),
                past: Some(4)
            })
        );
        let register = WorkbenchActionWire::RegisterMaterial {
            filename: String::new(),
            title: "T".into(),
            body: String::new(),
            audience: "Only me".into(),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            attachment: None,
            interpretation: None,
            position: None,
            offline: None,
        };
        assert_eq!(
            landing_of(&register, id(99)),
            Some(Landing::Material {
                id: id(99),
                past: None
            })
        );
        let report = WorkbenchActionWire::ReportMaterialAccessLost {
            material_id: id(1),
            reason: "Why".into(),
        };
        assert_eq!(
            landing_of(&report, id(99)),
            Some(Landing::MaterialReported { id: id(1) })
        );
    }

    #[component]
    fn ShellHarness(danger: bool, hidden_submit: bool, plain: bool) -> Element {
        if plain {
            return rsx! {
                FormShell {
                    base: "shell",
                    name: "Shell form",
                    submit: "Send",
                    working: "Sending…",
                    busy: false,
                    status: None,
                    onsubmit: move |_| {},
                    p { "fields" }
                }
            };
        }
        rsx! {
            FormShell {
                base: "shell",
                name: "Shell form",
                submit: "Send",
                working: "Sending…",
                busy: false,
                status: None,
                onsubmit: move |_| {},
                kind: if danger { ActionKind::Danger } else { ActionKind::Primary },
                submit_shown: !hidden_submit,
                p { "fields" }
            }
        }
    }

    fn shell(danger: bool, hidden_submit: bool, plain: bool) -> String {
        let mut vdom = VirtualDom::new_with_props(
            ShellHarness,
            ShellHarnessProps {
                danger,
                hidden_submit,
                plain,
            },
        );
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn form_shell_defaults_keep_the_s02_markup() {
        // Without the new props: a primary submit button, always drawn.
        let html = shell(false, false, true);
        assert!(html.contains("id=\"shell-submit\""), "{html}");
        assert!(html.contains("type=\"submit\""), "{html}");
        assert!(html.contains("class=\"action-control\""), "{html}");
        assert!(!html.contains("action-control--danger"), "{html}");
        assert!(html.contains("id=\"shell-form-element\""), "{html}");
        assert!(html.contains("novalidate"), "{html}");
        // Explicit defaults are the same markup.
        assert_eq!(html, shell(false, false, false));

        // Positive controls: a danger submit, and no submit at all.
        let html = shell(true, false, false);
        assert!(
            html.contains("action-control action-control--danger"),
            "{html}"
        );
        let html = shell(false, true, false);
        assert!(!html.contains("shell-submit"), "{html}");
        assert!(html.contains("<p>fields</p>"), "{html}");
    }

    #[component]
    fn NoteShell(note: Option<String>) -> Element {
        rsx! {
            FormShell {
                base: "shell",
                name: "Shell form",
                submit: "Send",
                working: "Sending…",
                busy: false,
                status: None,
                onsubmit: |_| {},
                submit_note: note,
                p { "fields" }
            }
        }
    }

    #[test]
    fn a_form_note_describes_its_submit() {
        let render = |note: Option<&str>| {
            let mut vdom = VirtualDom::new_with_props(
                NoteShell,
                NoteShellProps {
                    note: note.map(str::to_owned),
                },
            );
            vdom.rebuild_in_place();
            dioxus_ssr::render(&vdom)
        };
        let html = render(Some("Visible to all current topic members."));
        let note = html
            .find("<p id=\"shell-note\" class=\"form-note\">Visible to all current topic members.</p>")
            .expect("the note is drawn");
        let submit = html.find("id=\"shell-submit\"").expect("the submit");
        // After the fields, just before the submit button, which it describes.
        assert!(html.find("<p>fields</p>").expect("fields") < note, "{html}");
        assert!(note < submit, "{html}");
        assert!(html.contains("aria-describedby=\"shell-note\""), "{html}");
        // Without a note: no note and nothing describes the submit.
        let html = render(None);
        assert!(!html.contains("shell-note"), "{html}");
        assert!(!html.contains("aria-describedby"), "{html}");
        assert_eq!(html, shell(false, false, true));
    }

    #[component]
    fn BesideShell(beside: Option<String>) -> Element {
        rsx! {
            FormShell {
                base: "shell",
                name: "Shell form",
                submit: "Send",
                working: "Sending…",
                busy: false,
                status: None,
                onsubmit: |_| {},
                beside_submit: beside.map(|text| rsx! {
                    p { id: "shell-beside", "{text}" }
                }),
                p { "fields" }
            }
        }
    }

    /// 14.1: every form without something beside its submit button is drawn
    /// as before: its action row is the plain one and holds the button only.
    /// With the slot, its content follows the button in the same row.
    #[test]
    fn a_form_without_progress_renders_as_before() {
        let render = |beside: Option<&str>| {
            let mut vdom = VirtualDom::new_with_props(
                BesideShell,
                BesideShellProps {
                    beside: beside.map(str::to_owned),
                },
            );
            vdom.rebuild_in_place();
            dioxus_ssr::render(&vdom)
        };
        let plain = shell(false, false, true);
        assert_eq!(render(None), plain);
        let row = &plain[plain
            .find("<div class=\"action-row\"><button id=\"shell-submit\"")
            .expect("the plain row starts with the submit")..];
        let row = &row[..row.find("</div>").expect("the row ends")];
        assert!(row.ends_with("Send</button>"), "{row}");
        assert_eq!(row.matches('<').count(), 3, "the row and its button: {row}");
        assert!(!plain.contains("action-row--beside"), "{plain}");
        // Positive control: the slot's content, after the button, in its row.
        let beside = render(Some("Beside"));
        assert_ne!(beside, plain);
        let row = &beside[beside
            .find("<div class=\"action-row action-row--beside\">")
            .expect("the row with something beside")..];
        let row = &row[..row.find("</div>").expect("the row ends")];
        let submit = row.find("id=\"shell-submit\"").expect("the submit");
        let next = row
            .find("<p id=\"shell-beside\">Beside</p>")
            .expect("beside the submit");
        assert!(submit < next, "{row}");
    }

    // ── A receipt that is not an id ──

    #[derive(Debug, Clone, PartialEq)]
    struct Numbered;

    #[derive(Debug, Clone, PartialEq)]
    struct NumberedRequest {
        command_id: Uuid,
        meaning: u64,
    }

    impl Command for NumberedRequest {
        fn command_id(&self) -> Uuid {
            self.command_id
        }

        fn with_command_id(self, command_id: Uuid) -> Self {
            Self { command_id, ..self }
        }
    }

    /// The public numbers a confirmed S-06 command answers with.
    #[derive(Debug, Clone, PartialEq)]
    struct Numbers {
        meaning: u64,
        version: u64,
    }

    impl FormRequest for NumberedRequest {
        type Receipt = Numbers;

        async fn send(self) -> Result<Numbers, ServerFnError> {
            Ok(Numbers {
                meaning: self.meaning,
                version: 3,
            })
        }

        fn landing(&self, receipt: &Numbers) -> Option<Landing> {
            Some(Landing::Meaning {
                meaning: receipt.meaning,
                version: receipt.version,
            })
        }
    }

    impl FormSpec for Numbered {
        type Draft = u64;
        type Field = NoteField;
        type Edit = u64;
        type Ctx = ();
        type Request = NumberedRequest;
        const FOLLOWS_READ: bool = false;

        fn initial(_: &()) -> u64 {
            0
        }

        fn apply(draft: &mut u64, edit: u64) -> NoteField {
            *draft = edit;
            NoteField::Text
        }

        fn validate(_: &u64) -> Issues<NoteField> {
            Issues::none()
        }

        fn revalidates(_: NoteField) -> bool {
            false
        }

        fn request(_: Uuid, draft: &u64) -> NumberedRequest {
            NumberedRequest {
                command_id: Uuid::nil(),
                meaning: *draft,
            }
        }

        fn field_id(_: NoteField, base: &str) -> String {
            base.to_owned()
        }

        fn server_field(_: Rejection) -> Option<NoteField> {
            None
        }
    }

    /// A store whose confirmation is told to the frame, and one submit of
    /// meaning 7 for key 5.
    #[component]
    fn ReceiptHarness() -> Element {
        let mut told = use_signal(Vec::<(Uuid, Numbers)>::new);
        let confirmed = use_callback(move |(key, receipt): (Uuid, Numbers)| {
            told.write().push((key, receipt));
        });
        let store = use_form_store_with::<Numbered>(use_signal(|| 0_u64), Some(confirmed));
        let form = use_form(store, id(5), id(9), "numbered".into(), 0);
        use_hook(|| {
            form.edit(&(), 7);
            form.submit(&());
        });
        let pending = form.slot.on_demand.read().focus_pending.clone();
        rsx! {
            p { "pending={pending:?} told={told:?}" }
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_receipt_reaches_the_landing_and_the_confirmed_callback() {
        // The model settles with the receipt the request's kind answers with.
        let mut model = FormModel::<Numbered>::default();
        model.edit(7);
        assert!(matches!(model.submit(id(9)), Submission::Send(_)));
        let generation = model.generation;
        let numbers = Numbers {
            meaning: 7,
            version: 3,
        };
        assert_eq!(
            model.settle(generation, Ok(numbers.clone())),
            Some((Ok(numbers), None))
        );
        // Sent by the store: the landing is the receipt's record and the
        // frame is told the form's key with the receipt.
        let mut dom = VirtualDom::new(ReceiptHarness);
        dom.rebuild_in_place();
        for _ in 0..8 {
            tokio::select! {
                biased;
                () = dom.wait_for_work() => {}
                () = tokio::task::yield_now() => {}
            }
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
        let html = dioxus_ssr::render(&dom);
        assert!(
            html.contains(&format!(
                "pending=Some(Meaning {{ meaning: 7, version: 3 }}) told=[({}, Numbers {{ meaning: 7, version: 3 }})]",
                id(5)
            )),
            "{html}"
        );
    }

    /// The check-style harness for the visit rule: a store of `Numbered`
    /// forms (key 5) whose requests the test sends and answers itself.
    #[derive(Clone, Copy)]
    struct SeamProbe {
        store: Signal<Option<FormStore<Numbered>>>,
        told: Signal<u32>,
    }

    #[component]
    fn SeamHarness() -> Element {
        let probe = use_context::<SeamProbe>();
        let mut told = probe.told;
        let confirmed = use_callback(move |_: (Uuid, Numbers)| {
            told += 1;
        });
        let store = use_form_store_with::<Numbered>(use_signal(|| 0_u64), Some(confirmed));
        let _form = use_form(store, id(5), id(9), "numbered".into(), 0);
        use_hook(|| {
            let mut shared = probe.store;
            shared.set(Some(store));
        });
        rsx! {
            p { "form" }
        }
    }

    fn seam_dom() -> (VirtualDom, SeamProbe) {
        let mut dom = VirtualDom::new(SeamHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || SeamProbe {
            store: Signal::new(None),
            told: Signal::new(0),
        });
        dom.provide_root_context(probe);
        dom.rebuild_in_place();
        (dom, probe)
    }

    fn seam_store(dom: &VirtualDom, probe: SeamProbe) -> FormStore<Numbered> {
        dom.in_runtime(|| probe.store.peek().expect("the harness shared its store"))
    }

    /// Submits meaning 7 for key 5 without sending it (the test answers),
    /// returning the request's generation.
    fn seam_submit(dom: &VirtualDom, store: FormStore<Numbered>) -> u64 {
        dom.in_runtime(|| {
            let mut model = store.slot(id(5)).model;
            let mut write = model.write();
            write.edit(7);
            assert!(matches!(write.submit(id(9)), Submission::Send(_)));
            write.generation
        })
    }

    fn seam_answer(
        dom: &VirtualDom,
        store: FormStore<Numbered>,
        generation: u64,
        sent_visit: u64,
        result: Result<Numbers, ServerFnError>,
    ) {
        let request = NumberedRequest {
            command_id: Uuid::nil(),
            meaning: 7,
        };
        dom.in_scope(ScopeId::ROOT, || {
            store.answered_in(id(5), generation, "numbered", &request, result, sent_visit);
        });
    }

    fn seam_state(dom: &VirtualDom, store: FormStore<Numbered>) -> OnDemand {
        dom.in_runtime(|| store.slot(id(5)).on_demand.peek().clone())
    }

    fn seam_numbers() -> Result<Numbers, ServerFnError> {
        Ok(Numbers {
            meaning: 7,
            version: 3,
        })
    }

    fn seam_visit(dom: &VirtualDom, store: FormStore<Numbered>, leave: bool) {
        dom.in_runtime(|| {
            let mut on_demand = store.slot(id(5)).on_demand;
            if leave {
                on_demand.write().left();
            } else {
                on_demand.write().returned();
            }
        });
    }

    #[test]
    fn an_answer_from_an_earlier_visit_neither_tells_nor_lands_in_the_new_visit() {
        let (dom, probe) = seam_dom();
        let store = seam_store(&dom, probe);
        dom.in_runtime(|| {
            let mut on_demand = store.slot(id(5)).on_demand;
            on_demand.write().opened();
        });
        let generation = seam_submit(&dom, store);
        let sent_visit = seam_state(&dom, store).visit;
        seam_visit(&dom, store, true);
        seam_visit(&dom, store, false);
        assert_eq!(seam_state(&dom, store).visit, sent_visit + 1);
        seam_answer(&dom, store, generation, sent_visit, seam_numbers());
        let state = seam_state(&dom, store);
        assert!(!state.open, "the record settled: the form closes");
        assert!(!state.recorded, "no sentence in the new visit");
        assert!(state.focus_pending.is_none(), "no landing in the new visit");
        assert_eq!(
            dom.in_runtime(|| *probe.told.peek()),
            1,
            "the record is still told to the frame"
        );
    }

    #[test]
    fn an_answer_from_the_same_visit_tells_and_lands() {
        let (dom, probe) = seam_dom();
        let store = seam_store(&dom, probe);
        let generation = seam_submit(&dom, store);
        let sent_visit = seam_state(&dom, store).visit;
        seam_answer(&dom, store, generation, sent_visit, seam_numbers());
        let state = seam_state(&dom, store);
        assert!(state.recorded);
        assert_eq!(
            state.focus_pending,
            Some(Landing::Meaning {
                meaning: 7,
                version: 3
            })
        );
    }

    #[test]
    fn the_visit_rule_survives_a_reset() {
        let (dom, probe) = seam_dom();
        let store = seam_store(&dom, probe);
        seam_visit(&dom, store, true);
        seam_visit(&dom, store, false);
        let visit = seam_state(&dom, store).visit;
        assert_eq!(visit, 1);
        dom.in_runtime(|| store.reset());
        assert_eq!(
            seam_state(&dom, store).visit,
            visit,
            "a reset keeps the visit"
        );
        // Sent in this visit after the reset, answered in the next one.
        let generation = seam_submit(&dom, store);
        seam_visit(&dom, store, true);
        seam_visit(&dom, store, false);
        seam_answer(&dom, store, generation, visit, seam_numbers());
        let state = seam_state(&dom, store);
        assert!(!state.recorded && state.focus_pending.is_none());
        // A request sent in the visit that is still current tells.
        let generation = seam_submit(&dom, store);
        seam_answer(&dom, store, generation, visit + 1, seam_numbers());
        assert!(seam_state(&dom, store).recorded);
    }

    fn seam_answer_sent(dom: &VirtualDom, store: FormStore<Numbered>, generation: u64, sent: Sent) {
        let request = NumberedRequest {
            command_id: Uuid::nil(),
            meaning: 7,
        };
        dom.in_scope(ScopeId::ROOT, || {
            store.answered_after_handoff(
                id(5),
                generation,
                "numbered",
                &request,
                seam_numbers(),
                sent,
            );
        });
    }

    fn toggle_focus_requests() -> usize {
        crate::section_scroll::FOCUS_REQUESTS.with(|asked| {
            asked
                .borrow()
                .iter()
                .filter(|request| {
                    matches!(request, crate::section_scroll::FocusRequest::Element(name) if name == "numbered-toggle")
                })
                .count()
        })
    }

    #[test]
    fn an_answer_after_an_explicit_handoff_tells_but_takes_no_focus() {
        let (dom, probe) = seam_dom();
        let store = seam_store(&dom, probe);
        let generation = seam_submit(&dom, store);
        let sent = Sent {
            visit: seam_state(&dom, store).visit,
            handoff: crate::section_scroll::handoff_epoch(),
        };
        dom.in_scope(ScopeId::ROOT, || {
            crate::section_scroll::focus_element_in_view_when_settled("work-mode-switch");
        });
        crate::section_scroll::FOCUS_REQUESTS.with(|asked| asked.borrow_mut().clear());
        seam_answer_sent(&dom, store, generation, sent);
        let state = seam_state(&dom, store);
        assert!(state.recorded, "the record is still told");
        assert!(!state.open, "and the form closes");
        assert!(state.focus_pending.is_none(), "no landing after a handoff");
        assert_eq!(toggle_focus_requests(), 0, "no focus back to the toggle");
        assert_eq!(dom.in_runtime(|| *probe.told.peek()), 1);
    }

    #[test]
    fn an_answer_with_no_handoff_since_it_was_sent_lands_and_focuses() {
        let (dom, probe) = seam_dom();
        let store = seam_store(&dom, probe);
        let generation = seam_submit(&dom, store);
        // A handoff before the request was sent does not count.
        dom.in_scope(ScopeId::ROOT, || {
            crate::section_scroll::focus_element_in_view_when_settled("work-mode-switch");
        });
        crate::section_scroll::FOCUS_REQUESTS.with(|asked| asked.borrow_mut().clear());
        let sent = Sent {
            visit: seam_state(&dom, store).visit,
            handoff: crate::section_scroll::handoff_epoch(),
        };
        seam_answer_sent(&dom, store, generation, sent);
        let state = seam_state(&dom, store);
        assert!(state.recorded);
        assert!(state.focus_pending.is_some());
        assert_eq!(toggle_focus_requests(), 1);
    }

    #[test]
    fn an_earlier_visit_and_a_handoff_together_still_tell_the_frame_and_focus_nothing() {
        let (dom, probe) = seam_dom();
        let store = seam_store(&dom, probe);
        let generation = seam_submit(&dom, store);
        let sent = Sent {
            visit: seam_state(&dom, store).visit,
            handoff: crate::section_scroll::handoff_epoch(),
        };
        seam_visit(&dom, store, true);
        seam_visit(&dom, store, false);
        dom.in_scope(ScopeId::ROOT, || {
            crate::section_scroll::focus_element_in_view_when_settled("work-mode-switch");
        });
        crate::section_scroll::FOCUS_REQUESTS.with(|asked| asked.borrow_mut().clear());
        seam_answer_sent(&dom, store, generation, sent);
        let state = seam_state(&dom, store);
        assert!(!state.recorded && state.focus_pending.is_none());
        assert_eq!(toggle_focus_requests(), 0);
        assert_eq!(dom.in_runtime(|| *probe.told.peek()), 1);
    }

    #[test]
    fn a_failure_from_an_earlier_visit_still_reaches_the_model() {
        let (dom, probe) = seam_dom();
        let store = seam_store(&dom, probe);
        dom.in_runtime(|| {
            let mut on_demand = store.slot(id(5)).on_demand;
            on_demand.write().opened();
        });
        let generation = seam_submit(&dom, store);
        let sent_visit = seam_state(&dom, store).visit;
        assert!(dom.in_runtime(|| store.slot(id(5)).model.peek().busy()));
        seam_visit(&dom, store, true);
        seam_visit(&dom, store, false);
        seam_answer(
            &dom,
            store,
            generation,
            sent_visit,
            Err(crate::test_support::coded(MessageCodeWire::InvalidRequest)),
        );
        assert!(
            !dom.in_runtime(|| store.slot(id(5)).model.peek().busy()),
            "the failure settled the model"
        );
        assert!(
            seam_state(&dom, store).open,
            "a failure leaves the form open"
        );
        assert_eq!(dom.in_runtime(|| *probe.told.peek()), 0);
    }

    /// Wire values for the tests that need a read.
    pub(crate) mod fixtures {
        use ideapot_kernel::Uuid;
        use ideapot_wire::workbench::{
            ClaimWire, InvariantWire, MaterialWire, ObjectionWire, TopicWorkbenchWire,
        };

        /// An answer to `question`, or an opinion when there is none.
        pub(crate) fn statement(
            statement: u64,
            question: Option<u64>,
        ) -> ideapot_wire::workbench::ClientStatementCandidateWire {
            use ideapot_wire::client_relay::ClientStatementKindWire;
            ideapot_wire::workbench::ClientStatementCandidateWire {
                statement,
                version: 1,
                kind: if question.is_some() {
                    ClientStatementKindWire::Answer
                } else {
                    ClientStatementKindWire::Opinion
                },
                question,
                recorder: "consultant".into(),
                source_time_micros: 86_400_000_000,
                superseded_by: None,
            }
        }

        pub(crate) fn claim(id: u128, version: u64) -> ClaimWire {
            ClaimWire {
                ai_proposed: false,
                claim_id: Uuid::from_u128(id),
                version,
                body: format!("Claim {id}"),
                form: "Claim".into(),
                state: "Uncertainty".into(),
                contributor: "owner".into(),
                evidence: vec![],
                inaccessible_evidence_count: 0,
                condition: None,
                scope: None,
                review_history: vec![],
                evidence_unavailable_count: 0,
                private_material_revisions: vec![],
                interprets: vec![],
                meaning_corrections: vec![],
                objections: vec![],
            }
        }

        pub(crate) fn objection(id: u128, version: u64) -> ObjectionWire {
            ObjectionWire {
                objection_id: Uuid::from_u128(id),
                version,
                status: "Reviewing".into(),
                raised_by: "member".into(),
                raised_at_micros: 0,
                cited_evidence: None,
                inaccessible_evidence_count: 0,
                reason: "Why".into(),
                positions: vec![],
                resolutions: vec![],
                correction: None,
            }
        }

        pub(crate) fn invariant(id: u128, version: u64) -> InvariantWire {
            InvariantWire {
                invariant_id: Uuid::from_u128(id),
                version,
                statement: "Always".into(),
                source: "Law".into(),
                applicability: "All".into(),
                status: "Active".into(),
                latest_change: None,
                history: vec![],
            }
        }

        pub(crate) fn material(id: u128, title: &str, version: u64) -> MaterialWire {
            MaterialWire {
                material_id: Uuid::from_u128(id),
                title: title.into(),
                contributor: "tracer_owner".into(),
                registered_at_micros: 0,
                version,
                audience: "Topic members".into(),
                can_share: false,
                can_revise: false,
                versions: Vec::new(),
                original_location: String::new(),
                source_revision: String::new(),
                authored_at_micros: None,
                channel: "Markdown".into(),
                digest: None,
                size_bytes: None,
                extraction: None,
                extraction_reason: None,
                has_original: false,
                unconfirmed: false,
                offline: None,
                excluded: false,
                can_withdraw: false,
                can_report_access_lost: false,
                can_request_deletion: false,
                withdrawal: None,
                access_losses: Vec::new(),
                online: None,
            }
        }

        pub(crate) fn topic_data(claims: Vec<ClaimWire>) -> TopicWorkbenchWire {
            TopicWorkbenchWire {
                schema_version: ideapot_wire::workbench::WORKBENCH_SCHEMA_VERSION,
                topic_id: Uuid::from_u128(7),
                title: "Pilot".into(),
                purpose: "Ship the pilot".into(),
                purpose_version: 1,
                purpose_change: None,
                profile: Default::default(),
                topic_version: 1,
                read_at_micros: 0,
                related_members: vec![],
                invariants: vec![],
                materials: vec![],
                claims,
                relations: vec![],
                summary: vec![],
                inaccessible_evidence_count: 0,
                client_statements: vec![],
                pending_deletions: vec![],
            }
        }

        /// A topic with no claims and these materials.
        pub(crate) fn topic_data_with_materials(
            materials: Vec<MaterialWire>,
        ) -> TopicWorkbenchWire {
            TopicWorkbenchWire {
                materials,
                ..topic_data(vec![])
            }
        }
    }

    #[derive(Clone, Copy)]
    struct LandingProbe {
        shown: Signal<bool>,
    }

    #[component]
    fn LandingHolder() -> Element {
        let on_demand = use_signal(OnDemand::default);
        let _ = use_landing(on_demand, reads(None, None));
        rsx! { p { "here" } }
    }

    #[component]
    fn LandingHarness() -> Element {
        let probe = use_context::<LandingProbe>();
        rsx! {
            if (probe.shown)() {
                LandingHolder {}
            } else {
                p { "elsewhere" }
            }
        }
    }

    #[test]
    fn a_landing_cancels_its_scheduled_focus_when_the_screen_is_left() {
        // The record a confirmed form lands on must not take the focus after
        // the screen was left and drawn again: the scheduled attempt ends with it.
        crate::section_scroll::CANCELLED_FOCUS_SCOPES
            .with(|cancelled| cancelled.borrow_mut().clear());
        let mut dom = VirtualDom::new(LandingHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || LandingProbe {
            shown: Signal::new(true),
        });
        dom.provide_root_context(probe);
        dom.rebuild_in_place();
        assert!(crate::section_scroll::CANCELLED_FOCUS_SCOPES
            .with(|cancelled| cancelled.borrow().is_empty()));
        dom.in_runtime(|| {
            let mut shown = probe.shown;
            shown.set(false);
        });
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        assert_eq!(
            crate::section_scroll::CANCELLED_FOCUS_SCOPES
                .with(|cancelled| cancelled.borrow().len()),
            1
        );
    }

    // ── A success sentence after the topic moved on (12.25) ────────────────

    fn facts(topic_version: u64) -> crate::context_header::HeaderFacts {
        crate::context_header::HeaderFacts {
            topic_id: id(100).to_string(),
            purpose: "Purpose".into(),
            purpose_version: 1,
            topic_version,
            purpose_change: None,
            freshness: crate::context_header::Freshness::Current,
        }
    }

    #[derive(Clone, Copy)]
    struct Outcome {
        facts: Signal<Option<crate::context_header::HeaderFacts>>,
        on_demand: Signal<OnDemand>,
    }

    /// The check form's opener and sentence with the header at
    /// [`Outcome::facts`] and the understanding read (Topic v4) holding the
    /// check `id(2)`.
    #[component]
    fn OutcomeHarness() -> Element {
        let probe = use_context::<Outcome>();
        use_context_provider(move || TopicContext {
            facts: probe.facts,
            view: Signal::new(ContentView::Exploration),
            read_again: Signal::new(0),
            assistant: Signal::new(false),
        });
        rsx! {
            FormDisclosure {
                base: "check-understanding",
                label: Msg::CheckUnderstandingOpen,
                outcome: Msg::CheckRecorded,
                offered: true,
                on_demand: probe.on_demand,
                data: reads(Some(understanding_read()), None),
                p { "the form" }
            }
        }
    }

    fn outcome_dom(header: u64, on_demand: OnDemand) -> (VirtualDom, Outcome) {
        let mut dom = VirtualDom::new(OutcomeHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || Outcome {
            facts: Signal::new(Some(facts(header))),
            on_demand: Signal::new(on_demand),
        });
        dom.provide_root_context(probe);
        dom.rebuild_in_place();
        settle_outcome(&mut dom);
        (dom, probe)
    }

    fn settle_outcome(dom: &mut VirtualDom) {
        for _ in 0..4 {
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
    }

    /// Moves the header to `topic_version`; whether the sentence is said then.
    fn header_at(dom: &mut VirtualDom, probe: Outcome, topic_version: u64) -> bool {
        dom.in_runtime(|| {
            let mut shown = probe.facts;
            shown.set(Some(facts(topic_version)));
        });
        settle_outcome(dom);
        let html = dioxus_ssr::render(dom);
        assert!(html.contains("id=\"check-understanding-toggle\""), "{html}");
        html.contains("id=\"check-understanding-outcome\"")
    }

    #[test]
    fn a_success_line_goes_once_the_topic_moves_on() {
        // The rule: said until the topic is past the read the record landed
        // in; the first read it lands in counts; opening again forgets it.
        let mut state = OnDemand::default();
        state.committed(Landing::Check { id: id(2) });
        assert!(!state.moved_on(Some(9)), "not landed yet");
        state.landed_at(4);
        state.landed_at(6);
        assert_eq!(state.recorded_at, Some(4));
        assert!(!state.moved_on(Some(4)));
        assert!(state.moved_on(Some(5)));
        assert!(!state.moved_on(None));
        state.opened();
        assert_eq!(state.recorded_at, None);
        let mut unconfirmed = OnDemand::default();
        unconfirmed.landed_at(3);
        assert_eq!(unconfirmed.recorded_at, None, "nothing was recorded");

        // The member's own record moved the topic to v4: the read that holds
        // it is at v4 while the header still says v3. The sentence stays at
        // v3 and v4, and goes when another member moves the topic to v5.
        let committed = OnDemand {
            recorded: true,
            focus_pending: Some(Landing::Check { id: id(2) }),
            ..OnDemand::default()
        };
        let (mut dom, probe) = outcome_dom(3, committed);
        assert_eq!(
            dom.in_runtime(|| probe.on_demand.peek().recorded_at),
            Some(4)
        );
        assert!(header_at(&mut dom, probe, 3));
        assert!(header_at(&mut dom, probe, 4));
        assert!(!header_at(&mut dom, probe, 5));
        // The same version: still said.
        let (mut dom, probe) = outcome_dom(4, committed_at(Landing::Check { id: id(2) }));
        assert!(header_at(&mut dom, probe, 4));

        // Confirmed while the screen was away: never said, on return or
        // later, and nothing is waited for.
        let mut away = OnDemand::default();
        away.left();
        away.committed(Landing::Check { id: id(2) });
        assert!(!away.recorded && away.focus_pending.is_none());
        let (mut dom, probe) = outcome_dom(7, away);
        assert!(!header_at(&mut dom, probe, 7));
        assert!(!header_at(&mut dom, probe, 8));

        // A sentence drawn without a landing wait is taken as landed at the
        // version the header shows.
        let unwaited = OnDemand {
            recorded: true,
            ..OnDemand::default()
        };
        let (mut dom, probe) = outcome_dom(7, unwaited);
        assert_eq!(
            dom.in_runtime(|| probe.on_demand.peek().recorded_at),
            Some(7)
        );
        assert!(header_at(&mut dom, probe, 7));
        assert!(!header_at(&mut dom, probe, 8));
    }

    #[derive(Clone, Copy)]
    struct Here(Signal<bool>);

    /// [`OutcomeHarness`] whose form can be left and come back.
    #[component]
    fn LeaveHarness() -> Element {
        let probe = use_context::<Outcome>();
        let here = use_context::<Here>();
        use_context_provider(move || TopicContext {
            facts: probe.facts,
            view: Signal::new(ContentView::Exploration),
            read_again: Signal::new(0),
            assistant: Signal::new(false),
        });
        rsx! {
            if (here.0)() {
                FormDisclosure {
                    base: "check-understanding",
                    label: Msg::CheckUnderstandingOpen,
                    outcome: Msg::CheckRecorded,
                    offered: true,
                    on_demand: probe.on_demand,
                    data: reads(Some(understanding_read()), None),
                    p { "the form" }
                }
            }
        }
    }

    fn leave_dom(header: u64) -> (VirtualDom, Outcome, Here) {
        let mut dom = VirtualDom::new(LeaveHarness);
        let (probe, here) = dom.in_scope(ScopeId::ROOT, || {
            (
                Outcome {
                    facts: Signal::new(Some(facts(header))),
                    on_demand: Signal::new(OnDemand::default()),
                },
                Here(Signal::new(true)),
            )
        });
        dom.provide_root_context(probe);
        dom.provide_root_context(here);
        dom.rebuild_in_place();
        settle_outcome(&mut dom);
        (dom, probe, here)
    }

    fn confirm(dom: &mut VirtualDom, probe: Outcome) {
        dom.in_runtime(|| {
            let mut on_demand = probe.on_demand;
            on_demand.write().committed(Landing::Check { id: id(2) });
        });
        settle_outcome(dom);
    }

    fn be_here(dom: &mut VirtualDom, here: Here, present: bool) {
        dom.in_runtime(|| {
            let mut signal = here.0;
            signal.set(present);
        });
        settle_outcome(dom);
    }

    fn said(dom: &VirtualDom) -> bool {
        dioxus_ssr::render(dom).contains("id=\"check-understanding-outcome\"")
    }

    #[test]
    fn a_success_line_ends_when_the_screen_is_left_and_never_comes_back() {
        let (mut dom, probe, here) = leave_dom(3);
        confirm(&mut dom, probe);
        assert!(said(&dom), "said while the screen is here");
        be_here(&mut dom, here, false);
        assert!(!dom.in_runtime(|| probe.on_demand.peek().recorded));
        be_here(&mut dom, here, true);
        assert!(!said(&dom), "gone on return");
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains("id=\"check-understanding-toggle\""), "{html}");

        // Confirmed while away: settles the state, draws nothing on return,
        // waits for no focus.
        be_here(&mut dom, here, false);
        confirm(&mut dom, probe);
        be_here(&mut dom, here, true);
        assert!(!said(&dom));
        assert!(dom.in_runtime(|| probe.on_demand.peek().focus_pending.is_none()));
    }

    #[test]
    fn a_success_line_ends_on_a_follow_up_change_and_when_the_topic_moves_past_it() {
        let (mut dom, probe, _) = leave_dom(3);
        confirm(&mut dom, probe);
        assert!(said(&dom));
        // Opening the form again is the member's follow-up change.
        dom.in_runtime(|| {
            let mut on_demand = probe.on_demand;
            on_demand.write().opened();
        });
        settle_outcome(&mut dom);
        assert!(!said(&dom));
        // Another member's change raises the topic past the landed read.
        let (mut dom, probe, _) = leave_dom(3);
        confirm(&mut dom, probe);
        assert!(said(&dom));
        dom.in_runtime(|| {
            let mut shown = probe.facts;
            shown.set(Some(facts(4)));
        });
        settle_outcome(&mut dom);
        assert!(said(&dom), "the read it landed in is at v4");
        dom.in_runtime(|| {
            let mut shown = probe.facts;
            shown.set(Some(facts(5)));
        });
        settle_outcome(&mut dom);
        assert!(!said(&dom));
    }

    #[component]
    fn BoxHarness(offered: bool, recorded: bool, deferred: bool) -> Element {
        let on_demand = use_signal(move || OnDemand {
            recorded,
            ..OnDemand::default()
        });
        rsx! {
            FormDisclosureView {
                base: "box",
                label: Msg::CheckUnderstandingOpen,
                outcome: Msg::CheckRecorded,
                offered,
                on_demand,
                deferred: deferred.then(|| Landing::Check { id: id(2) }),
                p { "the form" }
            }
        }
    }

    #[test]
    fn a_disclosure_with_nothing_to_show_draws_no_box() {
        let empty = dioxus_ssr::render_element(rsx! {
            BoxHarness { offered: false, recorded: false, deferred: false }
        });
        assert!(
            !empty.contains("section stack") && !empty.contains("action-row"),
            "{empty}"
        );
        // Each state that has something to say still draws the box.
        let offered = dioxus_ssr::render_element(rsx! {
            BoxHarness { offered: true, recorded: false, deferred: false }
        });
        assert!(offered.contains("id=\"box-toggle\""), "{offered}");
        let said = dioxus_ssr::render_element(rsx! {
            BoxHarness { offered: false, recorded: true, deferred: false }
        });
        assert!(
            said.contains("action-row") && said.contains("id=\"box-outcome\""),
            "{said}"
        );
        let waiting = dioxus_ssr::render_element(rsx! {
            BoxHarness { offered: false, recorded: false, deferred: true }
        });
        assert!(waiting.contains("data-focus-deferred"), "{waiting}");
    }

    fn committed_at(landing: Landing) -> OnDemand {
        let mut state = OnDemand::default();
        state.committed(landing);
        state
    }

    #[derive(Clone, Copy)]
    struct PanelProbe {
        facts: Signal<Option<crate::context_header::HeaderFacts>>,
        on_demand: Signal<OnDemand>,
        assistant: Signal<bool>,
        panel: bool,
    }

    /// [`OutcomeHarness`] whose context says whether the private panel is
    /// open, and whose disclosure is (or is not) drawn inside the panel.
    #[component]
    fn PanelHarness() -> Element {
        let probe = use_context::<PanelProbe>();
        use_context_provider(move || TopicContext {
            facts: probe.facts,
            view: Signal::new(ContentView::Exploration),
            read_again: Signal::new(0),
            assistant: probe.assistant,
        });
        rsx! {
            FormDisclosure {
                base: "check-understanding",
                label: Msg::CheckUnderstandingOpen,
                outcome: Msg::CheckRecorded,
                offered: true,
                on_demand: probe.on_demand,
                panel: probe.panel,
                data: reads(Some(understanding_read()), None),
                p { "the form" }
            }
        }
    }

    fn panel_dom(panel: bool, on_demand: OnDemand) -> (VirtualDom, PanelProbe) {
        let mut dom = VirtualDom::new(PanelHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || PanelProbe {
            facts: Signal::new(Some(facts(4))),
            on_demand: Signal::new(on_demand),
            assistant: Signal::new(true),
            panel,
        });
        dom.provide_root_context(probe);
        dom.rebuild_in_place();
        settle_outcome(&mut dom);
        (dom, probe)
    }

    fn set_panel(dom: &mut VirtualDom, probe: PanelProbe, open: bool) {
        dom.in_runtime(|| {
            let mut assistant = probe.assistant;
            assistant.set(open);
        });
        settle_outcome(dom);
    }

    fn panel_said(dom: &mut VirtualDom) -> bool {
        let html = dioxus_ssr::render(dom);
        assert!(html.contains("id=\"check-understanding-toggle\""), "{html}");
        html.contains("id=\"check-understanding-outcome\"")
    }

    #[test]
    fn a_panel_form_success_line_ends_when_the_panel_closes() {
        let (mut dom, probe) = panel_dom(true, committed_at(Landing::Check { id: id(2) }));
        assert!(panel_said(&mut dom));
        set_panel(&mut dom, probe, false);
        assert!(!panel_said(&mut dom), "a closed panel is the screen left");
        set_panel(&mut dom, probe, true);
        assert!(!panel_said(&mut dom), "never told again on reopening");
        let state = dom.in_runtime(|| probe.on_demand.peek().clone());
        assert!(!state.away && state.focus_pending.is_none());
    }

    #[test]
    fn a_panel_form_answer_arriving_while_the_panel_is_closed_is_not_told() {
        let (mut dom, probe) = panel_dom(true, OnDemand::default());
        let sent_in = dom.in_runtime(|| probe.on_demand.peek().visit);
        set_panel(&mut dom, probe, false);
        dom.in_runtime(|| {
            let mut state = probe.on_demand;
            state
                .write()
                .committed_in(Landing::Check { id: id(2) }, sent_in, true);
        });
        settle_outcome(&mut dom);
        set_panel(&mut dom, probe, true);
        assert!(!panel_said(&mut dom));
        let state = dom.in_runtime(|| probe.on_demand.peek().clone());
        assert!(
            state.focus_pending.is_none(),
            "no landing nobody is there for"
        );
        // The reopened panel tells what is answered from then on.
        dom.in_runtime(|| {
            let mut state = probe.on_demand;
            let visit = state.peek().visit;
            state
                .write()
                .committed_in(Landing::Check { id: id(2) }, visit, true);
        });
        settle_outcome(&mut dom);
        assert!(panel_said(&mut dom));
    }

    #[test]
    fn closing_the_panel_keeps_what_is_not_success() {
        let open = OnDemand {
            open: true,
            ..OnDemand::default()
        };
        let (mut dom, probe) = panel_dom(true, open);
        set_panel(&mut dom, probe, false);
        set_panel(&mut dom, probe, true);
        let state = dom.in_runtime(|| probe.on_demand.peek().clone());
        assert!(state.open, "an opened form with its draft stays open");
    }

    #[test]
    fn a_form_outside_the_panel_keeps_its_success_line_when_the_panel_closes() {
        let (mut dom, probe) = panel_dom(false, committed_at(Landing::Check { id: id(2) }));
        assert!(panel_said(&mut dom));
        set_panel(&mut dom, probe, false);
        assert!(panel_said(&mut dom));
        set_panel(&mut dom, probe, true);
        assert!(panel_said(&mut dom));
    }
}

#[cfg(test)]
mod work_mode_tests {
    use super::*;
    use crate::{test_support::ModeHarness, work_mode::WorkMode};

    #[component]
    fn OpenForms(view: bool) -> Element {
        let on_demand = use_signal(|| OnDemand {
            open: true,
            recorded: true,
            ..OnDemand::default()
        });
        let fields = rsx! { input { value: "member input" } };
        rsx! {
            if view {
                FormDisclosureView {
                    base: "test-disclosure", label: Msg::RecordClaimOpen,
                    outcome: Msg::ClaimRecorded, offered: true, on_demand,
                    {fields}
                }
            } else {
                FormDisclosure {
                    base: "test-disclosure", label: Msg::RecordClaimOpen,
                    outcome: Msg::ClaimRecorded, offered: true, on_demand,
                    data: LandingReads {
                        workbench: None, understanding: None, agreement: None,
                        session: None, sent: None, incoming: None, concepts: None,
                        impact: None, executions: None, artifacts: None, handoff: None,
                        client_relay: None, sharing_policy: None, notifications: None,
                    },
                    {fields}
                }
            }
        }
    }

    #[test]
    fn an_open_form_is_hidden_but_kept_in_the_simple_view() {
        for view in [false, true] {
            for mode in [WorkMode::Full, WorkMode::Simple] {
                let html = dioxus_ssr::render_element(rsx! {
                    ModeHarness { mode, OpenForms { view } }
                });
                assert!(html.contains("value=\"member input\""), "{html}");
                let region = &html[html.find("id=\"test-disclosure-form\"").unwrap()..];
                let region = &region[..region.find('>').unwrap()];
                assert_eq!(
                    region.contains(" hidden"),
                    mode == WorkMode::Simple,
                    "{region}"
                );
                assert_eq!(
                    html.contains("data-work-mode-hidden=\"true\""),
                    mode == WorkMode::Simple,
                    "{html}"
                );
                assert_eq!(
                    html.contains("id=\"test-disclosure-toggle\""),
                    mode == WorkMode::Full,
                    "{html}"
                );
                assert!(html.contains("id=\"test-disclosure-outcome\""), "{html}");
            }
        }
    }

    #[component]
    fn StandingForms() -> Element {
        rsx! {
            ActionControl {
                id: "test-standing-toggle", label: "Open", kind: ActionKind::Secondary,
                blocked_reason: "One reason",
            }
            FormShell {
                base: "test-standing", name: "Standing", submit: "Send", working: "Sending",
                busy: false, status: None, onsubmit: move |_| {},
                blocked_by: "test-standing-toggle-reason",
                input { value: "member input" }
            }
        }
    }

    #[test]
    fn a_standing_form_is_hidden_but_kept_in_the_simple_view() {
        for mode in [WorkMode::Full, WorkMode::Simple] {
            let html = dioxus_ssr::render_element(rsx! {
                ModeHarness { mode, StandingForms {} }
            });
            assert!(html.contains("value=\"member input\""), "{html}");
            let form = &html[html.find("id=\"test-standing-form-element\"").unwrap()..];
            let form = &form[..form.find('>').unwrap()];
            assert_eq!(form.contains(" hidden"), mode == WorkMode::Simple, "{form}");
            assert_eq!(
                html.contains("data-work-mode-hidden=\"true\""),
                mode == WorkMode::Simple,
                "{html}"
            );
            if mode == WorkMode::Full {
                assert_eq!(html.matches("One reason").count(), 1, "{html}");
                assert!(
                    html.contains("aria-describedby=\"test-standing-toggle-reason\""),
                    "{html}"
                );
            }
        }
    }
}
