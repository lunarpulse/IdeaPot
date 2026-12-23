//! The expert requests a member sent and the ones sent to them: the owner's
//! list in the private panel (with each recipient's response, sending a saved
//! request and withdrawing a pending one) and the recipient's section on the
//! overview (answering, "cannot answer" and withdrawing an answer). Both lists
//! are read live. Everything a member is in the middle of is the topic
//! frame's ([`ExpertState`]): a request in flight, a withdrawal waiting to be
//! confirmed, the open form and the sentence of the last outcome survive a
//! move between the screens and the panel's closing, and the frame sends the
//! requests, so an answer that arrives while the screen is away still settles
//! the state. Expert answers are human text: they never carry the generated
//! content notice and are never anyone's understanding check.
//!
//! A request is named in the page by an anchor ([`record_anchor`]), never by
//! its identifier.

use std::collections::BTreeMap;
use std::future::Future;
use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::{
    ChangeKind, ExpertExchangeCommandWire, ExpertRequestBlockWire, ExpertRequestStatusWire,
    ExpertRequestWire, ExpertResponseStateWire, ExpertResponseWire, IncomingExpertRequestWire,
};

use crate::command::{failure, Command, Retry};
use crate::controls::{ActionControl, ActionKind, FeedbackMessage, Tone};
use crate::expert_forms::{
    use_expert_forms, AnswerEdit, DeclineEdit, ExpertAnswerFormView, ExpertAnswerPreviewView,
    ExpertDeclineFormView, ExpertDraft, ExpertForms, ResponseCtx,
};
use crate::form::{
    action_offered, record_anchor, use_form, use_landing, FormRegion, Landing, LandingReads,
    OnDemand,
};
use crate::i18n::{use_text, Msg, Text};
use crate::topic_frame::TopicFrameState;
use crate::workbench::utc;

fn id_of(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap_or_else(|_| Uuid::nil())
}

/// What the sentence of the owner's list says right after a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SentNotice {
    /// This request was sent (or saved, when it could not be).
    Sent(Uuid),
    Withdrawn,
}

/// What the sentence of the recipient's list says right after a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IncomingOutcome {
    Answered(Uuid),
    Declined(Uuid),
    Withdrawn(Uuid),
}

/// The form of a request that is open for the recipient: one at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IncomingForm {
    Answer,
    Decline,
    WithdrawAnswer,
}

/// An action on one of the owner's sent requests, retained with its command id
/// until it is confirmed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SentAction {
    SendNow {
        session_id: String,
        request_id: String,
        command_id: Uuid,
    },
    Withdraw {
        session_id: String,
        request_id: String,
        command_id: Uuid,
    },
}

impl Command for SentAction {
    fn command_id(&self) -> Uuid {
        match self {
            SentAction::SendNow { command_id, .. } | SentAction::Withdraw { command_id, .. } => {
                *command_id
            }
        }
    }

    fn with_command_id(self, command_id: Uuid) -> Self {
        match self {
            SentAction::SendNow {
                session_id,
                request_id,
                ..
            } => SentAction::SendNow {
                session_id,
                request_id,
                command_id,
            },
            SentAction::Withdraw {
                session_id,
                request_id,
                ..
            } => SentAction::Withdraw {
                session_id,
                request_id,
                command_id,
            },
        }
    }
}

impl Command for ExpertExchangeCommandWire {
    fn command_id(&self) -> Uuid {
        id_of(&self.command_id)
    }

    fn with_command_id(self, command_id: Uuid) -> Self {
        Self {
            command_id: command_id.to_string(),
            ..self
        }
    }
}

/// The topic frame's state of the expert requests: the three forms' stores,
/// the open composer, what each list is in the middle of and the last read of
/// each list. `generation` is raised by a refusal of the topic, so an answer
/// to a request sent before it settles nothing.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct ExpertState {
    pub(crate) forms: ExpertForms,
    /// The turn whose composer is open.
    pub(crate) composing: Signal<Option<ExpertDraft>>,
    pub(crate) previewing: Signal<bool>,
    /// Raised to read the candidates again.
    pub(crate) candidates_generation: Signal<u64>,
    pub(crate) notice: Signal<Option<SentNotice>>,
    /// The owner's list as last read, for the landing of a sent request.
    pub(crate) sent: Signal<Option<Rc<Vec<ExpertRequestWire>>>>,
    pub(crate) sent_actions: Signal<BTreeMap<Uuid, Retry<SentAction>>>,
    pub(crate) confirming: Signal<Option<Uuid>>,
    pub(crate) sent_problem: Signal<Option<Msg>>,
    /// The recipient's list as last read, for the landing of a response.
    pub(crate) incoming: Signal<Option<Rc<Vec<IncomingExpertRequestWire>>>>,
    incoming_open: Signal<Option<(Uuid, IncomingForm)>>,
    pub(crate) answer_preview: Signal<Option<Uuid>>,
    pub(crate) answer_withdrawals: Signal<BTreeMap<Uuid, Retry<ExpertExchangeCommandWire>>>,
    pub(crate) incoming_outcome: Signal<Option<IncomingOutcome>>,
    pub(crate) incoming_problem: Signal<Option<Msg>>,
    /// Raised by a confirmed change: both lists read again.
    pub(crate) revision: Signal<u64>,
    generation: Signal<u64>,
    run_sent: Callback<(Uuid, SentAction)>,
    run_withdrawal: Callback<(Uuid, ExpertExchangeCommandWire)>,
    /// Every candidate any composer read: a request sent but not confirmed is
    /// confirmed unchanged, for the recipient it names, whoever can receive now.
    pub(crate) known: Signal<Vec<ideapot_wire::ExpertCandidateWire>>,
    /// Where a confirmed withdrawal leaves the focus (the owner's request, the
    /// recipient's answer): once the read that shows it is drawn.
    pub(crate) sent_landing: Signal<OnDemand>,
    pub(crate) incoming_landing: Signal<OnDemand>,
    /// Whether the screen that draws each list's success sentence is here: the
    /// owner's list while the private panel is open, the recipient's while
    /// the screen that holds it is mounted. A confirmation that arrives while
    /// it is away is told no sentence, and leaving it ends the sentence.
    pub(crate) sent_shown: Signal<bool>,
    pub(crate) incoming_shown: Signal<bool>,
    /// Raised whenever the member moves to another screen (the route
    /// changes): the panel stays open across it, so a request the frame sent
    /// before the move is told no sentence on the screen reached.
    departures: Signal<u64>,
    /// The requests and responses a form was sending when the member moved
    /// to another screen: their confirmation is told no sentence.
    departed: Signal<Vec<Uuid>>,
}

/// What the simple view would hide of the expert exchanges: every request
/// the panel keeps — sending a saved request or withdrawing an answer, on
/// its way or without a confirmed result — is one unconfirmed step each
/// (the forms' stores report their own input).
fn held_by_experts(
    sent: &BTreeMap<Uuid, Retry<SentAction>>,
    withdrawals: &BTreeMap<Uuid, Retry<ExpertExchangeCommandWire>>,
) -> crate::work_mode::Held {
    fn kept<T>(retry: &Retry<T>) -> u32 {
        u32::from(retry.pending || retry.unknown)
    }
    crate::work_mode::Held {
        unsent: 0,
        unconfirmed: sent.values().map(kept).sum::<u32>()
            + withdrawals.values().map(kept).sum::<u32>(),
    }
}

/// The state of the expert requests, created once per topic by the topic
/// frame; a confirmed request or "send now" reads the session again
/// (`session_revision`: its question budget changed).
pub(crate) fn use_expert_state(session_revision: Signal<u64>) -> ExpertState {
    let revision = use_signal(|| 0_u64);
    let composing = use_signal(|| None::<ExpertDraft>);
    let previewing = use_signal(|| false);
    let candidates_generation = use_signal(|| 0_u64);
    let notice = use_signal(|| None::<SentNotice>);
    let sent = use_signal(|| None::<Rc<Vec<ExpertRequestWire>>>);
    let sent_actions = use_signal(BTreeMap::<Uuid, Retry<SentAction>>::new);
    let confirming = use_signal(|| None::<Uuid>);
    let sent_problem = use_signal(|| None::<Msg>);
    let incoming = use_signal(|| None::<Rc<Vec<IncomingExpertRequestWire>>>);
    let incoming_open = use_signal(|| None::<(Uuid, IncomingForm)>);
    let answer_preview = use_signal(|| None::<Uuid>);
    let answer_withdrawals = use_signal(BTreeMap::<Uuid, Retry<ExpertExchangeCommandWire>>::new);
    let incoming_outcome = use_signal(|| None::<IncomingOutcome>);
    let incoming_problem = use_signal(|| None::<Msg>);
    let generation = use_signal(|| 0_u64);
    let known = use_signal(Vec::<ideapot_wire::ExpertCandidateWire>::new);
    let sent_landing = use_signal(OnDemand::default);
    let incoming_landing = use_signal(OnDemand::default);
    let sent_shown = use_signal(|| false);
    let incoming_shown = use_signal(|| false);
    let departures = use_signal(|| 0_u64);
    let departed = use_signal(Vec::<Uuid>::new);
    // A confirmed request closes its composer and is told on the owner's list
    // once that list holds it; the lists read again.
    let requested = use_callback(move |(key, recorded): (Uuid, Uuid)| {
        let before = sent_before_leaving(departed, key);
        request_confirmed(
            composing,
            previewing,
            notice,
            revision,
            *sent_shown.peek() && !before,
            key,
            recorded,
        );
    });
    let answered = use_callback(move |(key, _): (Uuid, Uuid)| {
        let before = sent_before_leaving(departed, key);
        answer_confirmed(
            incoming_open,
            answer_preview,
            incoming_outcome,
            *incoming_shown.peek() && !before,
            key,
        );
    });
    let declined = use_callback(move |(key, _): (Uuid, Uuid)| {
        let before = sent_before_leaving(departed, key);
        decline_confirmed(
            incoming_open,
            incoming_outcome,
            *incoming_shown.peek() && !before,
            key,
        );
    });
    let forms = use_expert_forms(session_revision, revision, requested, answered, declined);
    // The owner's actions on a sent request are sent by the frame.
    let run_sent = use_callback(move |(key, request): (Uuid, SentAction)| {
        let started = *generation.peek();
        let sent_in = *departures.peek();
        spawn(async move {
            let result = match request.clone() {
                SentAction::SendNow {
                    session_id,
                    request_id,
                    command_id,
                } => crate::routes::send_expert_request(
                    session_id,
                    request_id,
                    command_id.to_string(),
                )
                .await
                .map(|_| ()),
                SentAction::Withdraw {
                    session_id,
                    request_id,
                    command_id,
                } => crate::expert_request::withdraw_expert_request(
                    session_id,
                    request_id,
                    command_id.to_string(),
                )
                .await
                .map(|_| ()),
            };
            if *generation.peek() != started {
                return;
            }
            let withdrawing = matches!(request, SentAction::Withdraw { .. });
            let (mut actions, mut problem, mut notice, confirming) =
                (sent_actions, sent_problem, notice, confirming);
            let (mut revision, mut session) = (revision, session_revision);
            match result {
                Ok(()) => {
                    actions.write().remove(&key);
                    if withdrawing {
                        request_withdrawn(
                            confirming,
                            notice,
                            revision,
                            sent_landing,
                            *sent_shown.peek() && *departures.peek() == sent_in,
                            key,
                        );
                    } else {
                        if *sent_shown.peek() && *departures.peek() == sent_in {
                            notice.set(Some(SentNotice::Sent(key)));
                        }
                        revision += 1;
                        session += 1;
                    }
                }
                Err(error) => {
                    if let Some(retry) = actions.write().get_mut(&key) {
                        retry.failed(&failure(&error));
                    }
                    if !withdrawing {
                        problem.set(Some(Msg::SentFailed));
                    } else if crate::refusal::rejection_of(&error)
                        .is(ideapot_wire::MessageCodeWire::ExchangeNotOpen)
                    {
                        // The exchange moved on: nothing to withdraw, the list reads again.
                        problem.set(Some(Msg::RequestAlreadyResponded));
                        actions.write().remove(&key);
                        end_own_confirmation(confirming, key);
                        revision += 1;
                    } else {
                        problem.set(Some(Msg::RequestNotWithdrawn));
                    }
                }
            }
        });
    });
    // The recipient's withdrawal of their answer is sent by the frame too.
    let run_withdrawal = use_callback(move |(key, request): (Uuid, ExpertExchangeCommandWire)| {
        let started = *generation.peek();
        let sent_in = *departures.peek();
        spawn(async move {
            let result = crate::expert_request::withdraw_expert_answer(request).await;
            if *generation.peek() != started {
                return;
            }
            let (mut withdrawals, mut problem, outcome, open) = (
                answer_withdrawals,
                incoming_problem,
                incoming_outcome,
                incoming_open,
            );
            let mut revision = revision;
            match result {
                Ok(_) => {
                    withdrawals.write().remove(&key);
                    answer_withdrawn(
                        open,
                        outcome,
                        revision,
                        incoming_landing,
                        *incoming_shown.peek() && *departures.peek() == sent_in,
                        key,
                    );
                }
                Err(error) => {
                    let refusal = crate::refusal::rejection_of(&error);
                    problem.set(Some(
                        if refusal.is(ideapot_wire::MessageCodeWire::ExchangeNotOpen) {
                            Msg::AnswerNotOpen
                        } else {
                            Msg::AnswerNotWithdrawn
                        },
                    ));
                    if refusal.is(ideapot_wire::MessageCodeWire::NoAnswerToWithdraw) {
                        // There is nothing to withdraw any more: the list reads again.
                        withdrawals.write().remove(&key);
                        close_own_form(open, key, IncomingForm::WithdrawAnswer);
                        revision += 1;
                    } else if let Some(retry) = withdrawals.write().get_mut(&key) {
                        retry.failed(&failure(&error));
                    }
                }
            }
        });
    });
    // An exchange the panel keeps — sending a saved request or withdrawing
    // an answer, on its way or without a confirmed result — is a step the
    // simple view would hide; the forms' stores report their own.
    crate::work_mode::use_held_input(move || {
        held_by_experts(&sent_actions.read(), &answer_withdrawals.read())
    });
    ExpertState {
        forms,
        composing,
        previewing,
        candidates_generation,
        notice,
        sent,
        sent_actions,
        confirming,
        sent_problem,
        incoming,
        incoming_open,
        answer_preview,
        answer_withdrawals,
        incoming_outcome,
        incoming_problem,
        revision,
        generation,
        run_sent,
        run_withdrawal,
        known,
        sent_landing,
        incoming_landing,
        sent_shown,
        incoming_shown,
        departures,
        departed,
    }
}

/// Whether the form that confirmed `key` was sending it when the member moved
/// to another screen; the mark ends with the confirmation.
fn sent_before_leaving(departed: Signal<Vec<Uuid>>, key: Uuid) -> bool {
    let mut departed = departed;
    let marked = departed.peek().contains(&key);
    if marked {
        departed.write().retain(|held| *held != key);
    }
    marked
}

/// A confirmed answer closes its own form and preview only. Its sentence is
/// told only while the list's screen is here (`told`).
fn answer_confirmed(
    open: Signal<Option<(Uuid, IncomingForm)>>,
    preview: Signal<Option<Uuid>>,
    outcome: Signal<Option<IncomingOutcome>>,
    told: bool,
    key: Uuid,
) {
    close_own_form(open, key, IncomingForm::Answer);
    let (mut preview, mut outcome) = (preview, outcome);
    if *preview.peek() == Some(key) {
        preview.set(None);
    }
    if told {
        outcome.set(Some(IncomingOutcome::Answered(key)));
    }
}

/// A confirmed "cannot answer" closes its own form only.
fn decline_confirmed(
    open: Signal<Option<(Uuid, IncomingForm)>>,
    outcome: Signal<Option<IncomingOutcome>>,
    told: bool,
    key: Uuid,
) {
    close_own_form(open, key, IncomingForm::Decline);
    let mut outcome = outcome;
    if told {
        outcome.set(Some(IncomingOutcome::Declined(key)));
    }
}

/// A confirmed withdrawal of the owner's request: the focus goes to the
/// request once the read shows it withdrawn (the request is there with its
/// old state until then).
fn request_withdrawn(
    confirming: Signal<Option<Uuid>>,
    notice: Signal<Option<SentNotice>>,
    revision: Signal<u64>,
    landing: Signal<OnDemand>,
    told: bool,
    key: Uuid,
) {
    end_own_confirmation(confirming, key);
    let (mut notice, mut revision, mut landing) = (notice, revision, landing);
    if told {
        notice.set(Some(SentNotice::Withdrawn));
    }
    revision += 1;
    landing
        .write()
        .committed(Landing::SentWithdrawn { id: key });
}

/// A confirmed withdrawal of the recipient's answer: the same, on the state
/// line of the request.
fn answer_withdrawn(
    open: Signal<Option<(Uuid, IncomingForm)>>,
    outcome: Signal<Option<IncomingOutcome>>,
    revision: Signal<u64>,
    landing: Signal<OnDemand>,
    told: bool,
    key: Uuid,
) {
    close_own_form(open, key, IncomingForm::WithdrawAnswer);
    let (mut outcome, mut revision, mut landing) = (outcome, revision, landing);
    if told {
        outcome.set(Some(IncomingOutcome::Withdrawn(key)));
    }
    revision += 1;
    landing
        .write()
        .committed(Landing::IncomingWithdrawn { id: key });
}

/// A confirmed request closes its own composer and preview only: another
/// turn's composer opened while it was on its way, and its preview, stay.
fn request_confirmed(
    composing: Signal<Option<ExpertDraft>>,
    previewing: Signal<bool>,
    notice: Signal<Option<SentNotice>>,
    revision: Signal<u64>,
    told: bool,
    key: Uuid,
    recorded: Uuid,
) {
    let (mut composing, mut previewing, mut notice, mut revision) =
        (composing, previewing, notice, revision);
    let own = composing
        .peek()
        .as_ref()
        .is_some_and(|draft| id_of(&draft.turn_id) == key);
    if own {
        composing.set(None);
        previewing.set(false);
    }
    if told && !recorded.is_nil() {
        notice.set(Some(SentNotice::Sent(recorded)));
    }
    revision += 1;
}

/// Closes the recipient's open form only when it is `form` of request `key`:
/// the completion of one response leaves another request's open form alone.
fn close_own_form(open: Signal<Option<(Uuid, IncomingForm)>>, key: Uuid, form: IncomingForm) {
    let mut open = open;
    if *open.peek() == Some((key, form)) {
        open.set(None);
    }
}

/// Ends the owner's withdrawal confirmation only when it asks about `key`.
fn end_own_confirmation(confirming: Signal<Option<Uuid>>, key: Uuid) {
    let mut confirming = confirming;
    if *confirming.peek() == Some(key) {
        confirming.set(None);
    }
}

impl ExpertState {
    /// The member moved to another screen: the private panel stays open
    /// across it, so the owner's sentence ends here, a request the frame is
    /// sending is told none, and so is one a form is sending (marked by its
    /// key). Failures, the unknown outcome and the lists are untouched.
    pub(crate) fn screen_left(self) {
        let mut departures = self.departures;
        departures += 1;
        let mut notice = self.notice;
        if notice.peek().is_some() {
            notice.set(None);
        }
        let in_flight: Vec<Uuid> = self
            .composing
            .peek()
            .as_ref()
            .map(|draft| id_of(&draft.turn_id))
            .into_iter()
            .filter(|key| self.forms.request.slot(*key).model.peek().busy())
            .chain(self.incoming_open.peek().iter().filter_map(|(key, form)| {
                let busy = match form {
                    IncomingForm::Answer => self.forms.answer.slot(*key).model.peek().busy(),
                    IncomingForm::Decline => self.forms.decline.slot(*key).model.peek().busy(),
                    IncomingForm::WithdrawAnswer => false,
                };
                busy.then_some(*key)
            }))
            .collect();
        let mut departed = self.departed;
        departed.set(in_flight);
    }

    /// The frame read the topic and the private session again and got a new
    /// `cursor` (a live update: the session resumed, its limit changed, a
    /// request or its response moved): the lists read again too, whichever
    /// screen or panel is on show, since the frame owns this. Says whether the
    /// cursor is a new one. The first cursor of a topic is the lists' own first
    /// read, so it reads nothing again.
    pub(crate) fn frame_cursor(self, loaded: Signal<Option<String>>, cursor: &str) -> bool {
        let mut loaded = loaded;
        let earlier = loaded.peek().clone();
        if earlier.as_deref() == Some(cursor) {
            return false;
        }
        loaded.set(Some(cursor.to_owned()));
        if earlier.is_some() {
            let mut revision = self.revision;
            revision += 1;
        }
        true
    }

    /// Whether an action on a sent request is under way.
    pub(crate) fn sent_busy(self) -> bool {
        self.sent_actions.read().values().any(|retry| retry.pending)
    }

    /// Sends a saved request now, or withdraws a pending one, with the
    /// command the request already holds when an earlier try of the same is
    /// unconfirmed. The frame sends it.
    pub(crate) fn act_on_sent(self, request_id: Uuid, session_id: &str, withdraw: bool) {
        if self.sent_busy() {
            return;
        }
        let (session_id, id) = (session_id.to_owned(), request_id.to_string());
        let candidate = if withdraw {
            SentAction::Withdraw {
                session_id,
                request_id: id,
                command_id: Uuid::nil(),
            }
        } else {
            SentAction::SendNow {
                session_id,
                request_id: id,
                command_id: Uuid::nil(),
            }
        };
        let mut problem = self.sent_problem;
        problem.set(None);
        let mut notice = self.notice;
        notice.set(None);
        let sent = {
            let mut actions = self.sent_actions;
            let mut actions = actions.write();
            actions
                .entry(request_id)
                .or_insert_with(Retry::new)
                .resubmit(0, candidate)
        };
        match sent {
            Ok(Some(request)) => self.run_sent.call((request_id, request)),
            Ok(None) => {}
            // Another action while an earlier one is unconfirmed: nothing is sent
            // and the person is told to confirm the earlier one first.
            Err(_) => problem.set(Some(Msg::FormUnconfirmedEdited)),
        }
    }

    /// Withdraws the recipient's own answer, with the command an unconfirmed
    /// earlier try holds. The frame sends it.
    pub(crate) fn withdraw_answer(self, request_id: Uuid, topic_id: &str) {
        if self
            .answer_withdrawals
            .read()
            .values()
            .any(|retry| retry.pending)
        {
            return;
        }
        let candidate = ExpertExchangeCommandWire {
            topic_id: topic_id.to_owned(),
            request_id: request_id.to_string(),
            command_id: String::new(),
        };
        let mut problem = self.incoming_problem;
        problem.set(None);
        let mut outcome = self.incoming_outcome;
        outcome.set(None);
        let sent = {
            let mut withdrawals = self.answer_withdrawals;
            let mut withdrawals = withdrawals.write();
            withdrawals
                .entry(request_id)
                .or_insert_with(Retry::new)
                .resubmit(0, candidate)
        };
        if let Ok(Some(request)) = sent {
            self.run_withdrawal.call((request_id, request));
        }
    }

    /// Opens one of a request's forms for the recipient; only one is open at a
    /// time (what each was given stays).
    pub(crate) fn show(self, request_id: Uuid, form: IncomingForm) {
        let open = *self.incoming_open.peek();
        if open == Some((request_id, form)) {
            // Still the open form only while its region is open: the region's own
            // `Close` closes it without telling the frame.
            let shown = match form {
                IncomingForm::Answer => self.forms.answer.slot(request_id).on_demand.peek().open,
                IncomingForm::Decline => self.forms.decline.slot(request_id).on_demand.peek().open,
                IncomingForm::WithdrawAnswer => true,
            };
            if shown {
                return;
            }
        }
        if let Some((open_id, open_form)) = open {
            match open_form {
                IncomingForm::Answer => {
                    let mut earlier = self.forms.answer.slot(open_id).on_demand;
                    earlier.write().closed();
                }
                IncomingForm::Decline => {
                    let mut earlier = self.forms.decline.slot(open_id).on_demand;
                    earlier.write().closed();
                }
                IncomingForm::WithdrawAnswer => {}
            }
        }
        let anchor = record_anchor("incoming-request", &request_id);
        match form {
            IncomingForm::Answer => {
                let mut on_demand = self.forms.answer.slot(request_id).on_demand;
                on_demand.write().opened();
                crate::section_scroll::focus_first_field_when_shown(&format!(
                    "{anchor}-answer-form"
                ));
            }
            IncomingForm::Decline => {
                let mut on_demand = self.forms.decline.slot(request_id).on_demand;
                on_demand.write().opened();
                crate::section_scroll::focus_first_field_when_shown(&format!(
                    "{anchor}-decline-form"
                ));
            }
            IncomingForm::WithdrawAnswer => {}
        }
        let mut preview = self.answer_preview;
        preview.set(None);
        let mut incoming_open = self.incoming_open;
        incoming_open.set(Some((request_id, form)));
        let mut outcome = self.incoming_outcome;
        outcome.set(None);
        let mut problem = self.incoming_problem;
        problem.set(None);
    }

    /// Whether the withdrawal of a request's answer waits for its
    /// confirmation.
    pub(crate) fn withdrawal_open(self, request_id: Uuid) -> bool {
        (self.incoming_open)() == Some((request_id, IncomingForm::WithdrawAnswer))
    }

    /// The confirmation of a withdrawal was declined.
    pub(crate) fn keep_answer(self) {
        let mut open = self.incoming_open;
        open.set(None);
    }

    /// What a coded refusal of the topic does: nothing protected stays, and a
    /// request still in flight belongs to the generation before.
    pub(crate) fn reset(self) {
        let mut generation = self.generation;
        generation += 1;
        self.forms.reset();
        let (mut composing, mut previewing) = (self.composing, self.previewing);
        composing.set(None);
        previewing.set(false);
        let mut notice = self.notice;
        notice.set(None);
        let (mut sent, mut incoming) = (self.sent, self.incoming);
        sent.set(None);
        incoming.set(None);
        let mut actions = self.sent_actions;
        actions.set(BTreeMap::new());
        let mut confirming = self.confirming;
        confirming.set(None);
        let mut problem = self.sent_problem;
        problem.set(None);
        let mut open = self.incoming_open;
        open.set(None);
        let mut preview = self.answer_preview;
        preview.set(None);
        let mut withdrawals = self.answer_withdrawals;
        withdrawals.set(BTreeMap::new());
        let mut outcome = self.incoming_outcome;
        outcome.set(None);
        let mut problem = self.incoming_problem;
        problem.set(None);
    }
}

// ── What the lists say ────────────────────────────────────────────────────

/// Whether a failed read of the recipient's list is the topic saying there is
/// nothing for this viewer (a viewer who is not a member of the topic, or a
/// topic no longer reached): an empty list, not a failure to retry.
fn emptied_by_refusal(error: &ServerFnError) -> bool {
    crate::topic_frame::panel_read_refused(error).is_some()
}

/// A request the requester withdrew is no longer the recipient's to see.
fn listed(request: &IncomingExpertRequestWire) -> bool {
    request
        .response
        .as_ref()
        .is_none_or(|response| response.state != ExpertResponseStateWire::RequestWithdrawn)
}

/// The sentence of an owner's request that was not answered yet.
pub(crate) fn sent_status(request: &ExpertRequestWire, t: Text) -> Msg {
    match request.status {
        ExpertRequestStatusWire::Pending if request.recipient_can_see => Msg::SentPendingSees {
            handle: request
                .recipient_handle
                .clone()
                .unwrap_or_else(|| t.get(Msg::TheRecipient).into_owned()),
        },
        ExpertRequestStatusWire::Pending => Msg::SentPendingGone,
        ExpertRequestStatusWire::Unresolved => match request.blocked_by {
            Some(ExpertRequestBlockWire::QuestionLimit) => Msg::SentUnresolvedLimit,
            Some(ExpertRequestBlockWire::SessionPaused) => Msg::SentUnresolvedPaused,
            Some(ExpertRequestBlockWire::RecipientUnavailable) => Msg::SentUnresolvedGone,
            None => Msg::SentUnresolvedReady,
        },
    }
}

/// What the owner is told right after a send: the recipient it went to, or
/// that it was saved and not sent.
pub(crate) fn send_notice(request: &ExpertRequestWire, t: Text) -> Msg {
    match request.status {
        ExpertRequestStatusWire::Pending => Msg::RequestSent {
            handle: request
                .recipient_handle
                .clone()
                .unwrap_or_else(|| t.get(Msg::TheRecipient).into_owned()),
        },
        ExpertRequestStatusWire::Unresolved => Msg::RequestUnresolved,
    }
}

/// The owner's response lines for a request the recipient responded to.
#[component]
fn SentResponseLines(anchor: String, expert: String, response: ExpertResponseWire) -> Element {
    let t = use_text();
    match response.state {
        ExpertResponseStateWire::Answered => match (&response.answer, response.available) {
            (Some(answer), true) => rsx! {
                p { {t.get(Msg::AnsweredBy { expert: expert.clone() }).into_owned()} }
                p { id: "{anchor}-answer-label", class: "type-label",
                    {t.get(Msg::ExpertAnswerLabel { expert: expert.clone() }).into_owned()}
                }
                p { class: "pre-wrap", {t.get(Msg::ExpertAnswerLine { text: answer.clone() }).into_owned()} }
                if let (Some(version), Some(at)) = (response.context_topic_version, response.responded_at_micros) {
                    p { {t.get(Msg::AnsweredAtVersionAt { version, at: utc(at, &t) }).into_owned()} }
                }
            },
            _ => rsx! {
                p { "{t.get(Msg::AnswerGone)}" }
            },
        },
        ExpertResponseStateWire::Declined => rsx! {
            p { {t.get(Msg::SentDeclined { expert: expert.clone() }).into_owned()} }
            if let (Some(note), true) = (&response.note, response.available) {
                p { class: "pre-wrap", {t.get(Msg::NoteFrom { expert: expert.clone(), note: note.clone() }).into_owned()} }
            }
        },
        ExpertResponseStateWire::AnswerWithdrawn => rsx! {
            p { {t.get(Msg::SentAnswerWithdrawn { expert }).into_owned()} }
        },
        ExpertResponseStateWire::RequestWithdrawn => rsx! {
            p { "{t.get(Msg::SentRequestWithdrawn)}" }
        },
    }
}

// ── The live lists ────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq)]
struct ExpertListScope {
    target: u64,
    reset: u64,
    access: u64,
}

struct ExpertListSnapshot<T> {
    scope: ExpertListScope,
    rows: Option<Rc<T>>,
    failed: bool,
}

struct ExpertListView<T> {
    rows: Option<Rc<T>>,
    failed: bool,
    retry: Callback<()>,
}

/// Keeps one wire attempt at a time and queues the latest minimum. An
/// intervening live notification doesn't invalidate an authorized answer:
/// otherwise a withdrawal could stay visible throughout a busy connection.
/// A different target, access generation, or explicit refresh still
/// supersedes the old answer.
fn use_expert_list_read<T, F, Fut>(
    topic_id: String,
    key: String,
    revision: Signal<u64>,
    access: Signal<u64>,
    mut cache: Signal<Option<Rc<T>>>,
    fetch: F,
) -> ExpertListView<T>
where
    T: 'static,
    F: Fn(String, Option<String>) -> Fut + Copy + 'static,
    Fut: Future<Output = Result<ideapot_wire::ReflectedReadWire<T>, ServerFnError>> + 'static,
{
    let live = use_context::<crate::live_updates::LiveState>();
    let identity = try_use_context::<Option<ideapot_wire::SignedInWire>>().flatten();
    let mut target = use_signal(|| (topic_id.clone(), key.clone(), identity.clone(), 0_u64));
    let target_changed = {
        let target = target.peek();
        target.0 != topic_id || target.1 != key || target.2 != identity
    };
    if target_changed {
        let generation = target.peek().3 + 1;
        target.set((topic_id.clone(), key.clone(), identity, generation));
    }
    let mut retry = use_signal(|| 0_u64);
    let snapshot = use_signal(|| None::<ExpertListSnapshot<T>>);
    let minimum = crate::live_updates::use_minimum(
        Some(topic_id),
        &[ChangeKind::ExpertRequest, ChangeKind::Topic],
    );
    let flight = crate::live_updates::use_read_flight();
    use_resource(use_reactive!(|key| {
        let minimum = minimum();
        let scope = ExpertListScope {
            target: target.read().3,
            reset: minimum.reset,
            access: access(),
        };
        let requested_revision = revision();
        let requested_retry = retry();
        let flight = flight.clone();
        let reflects_notification = minimum.cursor.is_some();
        // Explicit refreshes supersede ordinary results, not a same-scope
        // denial of access: a trailing transient error cannot undo a refusal.
        let publish = move |answer: Result<(T, &str), &ServerFnError>| {
            let refused = answer
                .as_ref()
                .err()
                .is_some_and(|error| emptied_by_refusal(error));
            if target.peek().3 != scope.target
                || *live.epoch.peek() != scope.reset
                || *access.peek() != scope.access
                || (!refused
                    && (*revision.peek() != requested_revision || *retry.peek() != requested_retry))
            {
                return;
            }
            let mut snapshot = snapshot;
            let mut shown = snapshot.write();
            let mut next = shown
                .take()
                .filter(|previous| previous.scope == scope)
                .unwrap_or(ExpertListSnapshot {
                    scope,
                    rows: None,
                    failed: false,
                });
            match answer {
                Ok((rows, cursor)) => {
                    next.rows = Some(Rc::new(rows));
                    next.failed = false;
                    if reflects_notification {
                        let mut applied = live.applied;
                        applied.set(Some(cursor.to_owned()));
                    }
                }
                Err(_) if refused => {
                    next.rows = None;
                    next.failed = false;
                }
                Err(_) => next.failed = true,
            }
            *shown = Some(next);
        };
        async move {
            let asked = minimum.cursor;
            let result = flight
                .read(0, move || {
                    let request = fetch(key.clone(), asked.clone());
                    async move {
                        match request.await {
                            Ok(ideapot_wire::ReflectedReadWire::Ready { value, cursor }) => {
                                publish(Ok((value, &cursor)));
                                Ok(ideapot_wire::ReflectedReadWire::Ready { value: (), cursor })
                            }
                            Ok(ideapot_wire::ReflectedReadWire::Pending) => {
                                Ok(ideapot_wire::ReflectedReadWire::Pending)
                            }
                            Err(error) => {
                                if emptied_by_refusal(&error) {
                                    publish(Err(&error));
                                }
                                Err(error)
                            }
                        }
                    }
                })
                .await;
            if let Err(error) = &result {
                if !emptied_by_refusal(error) {
                    publish(Err(error));
                }
            }
        }
    }));

    let scope = ExpertListScope {
        target: target.read().3,
        reset: (live.epoch)(),
        access: access(),
    };
    let snapshot = snapshot.read();
    let (rows, failed) = snapshot
        .as_ref()
        .filter(|view| view.scope == scope)
        .map_or((None, false), |view| (view.rows.clone(), view.failed));
    let same_cache = match (&*cache.peek(), &rows) {
        (None, None) => true,
        (Some(cached), Some(rows)) => Rc::ptr_eq(cached, rows),
        _ => false,
    };
    if !same_cache {
        cache.set(rows.clone());
    }
    ExpertListView {
        rows,
        failed,
        retry: use_callback(move |()| retry += 1),
    }
}

// ── The owner's list ──────────────────────────────────────────────────────

/// The owner's own requests in this session, with each one's delivery state
/// and the recipient's response, read live. The read starts again when a
/// confirmed change raises the frame's `revision`.
#[component]
pub(crate) fn SentExpertRequests(session: ideapot_wire::AiSessionWire) -> Element {
    let frame = use_context::<TopicFrameState>();
    let expert = frame.expert;
    let view = use_expert_list_read(
        session.topic_id.clone(),
        session.session_id.clone(),
        expert.revision,
        expert.generation,
        expert.sent,
        crate::expert_request::read_sent_expert_requests_reflected,
    );
    let current = view.rows.filter(|rows| !rows.is_empty());
    // The scope stays mounted whether or not the list holds a request: a
    // first request's sentence waits for the list that will hold it.
    rsx! {
        SentNoticeScope {}
        if let Some(current) = current {
            SentRequestsSection { session_id: session.session_id.clone(), requests: current.as_ref().clone() }
        }
    }
}

/// Where the owner's success sentence is drawn: the private panel. It says
/// whether the panel is open, and the sentence ends when the panel is closed
/// (the screen left) or unmounted.
#[component]
fn SentNoticeScope() -> Element {
    let expert = use_context::<TopicFrameState>().expert;
    let notice = expert.notice;
    let here = crate::success_lifetime::use_panel_open();
    crate::success_lifetime::use_presence(expert.sent_shown, here, move || {
        let mut notice = notice;
        if let Ok(mut said) = notice.try_write() {
            *said = None;
        };
    });
    rsx! {}
}

/// Where the recipient's success sentence is drawn: the screen that holds the
/// list. Leaving it ends the sentence.
#[component]
fn IncomingOutcomeScope() -> Element {
    let expert = use_context::<TopicFrameState>().expert;
    let outcome = expert.incoming_outcome;
    crate::success_lifetime::use_presence(expert.incoming_shown, true, move || {
        let mut outcome = outcome;
        if let Ok(mut said) = outcome.try_write() {
            *said = None;
        };
    });
    rsx! {}
}

/// The owner's section as drawn, from the list as read.
#[component]
pub(crate) fn SentRequestsSection(session_id: String, requests: Vec<ExpertRequestWire>) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let expert = frame.expert;
    let _landing = use_landing(
        expert.sent_landing,
        LandingReads {
            workbench: None,
            understanding: None,
            agreement: None,
            session: None,
            sent: (expert.sent)(),
            incoming: None,
            concepts: None,
            impact: None,
            executions: None,
            artifacts: None,
            handoff: None,
            client_relay: None,
            sharing_policy: None,
            notifications: None,
        },
    );
    // A request's own sentence ends once the topic moves past the version the
    // header showed when it was first said.
    let said = crate::success_lifetime::use_until_moved((expert.notice)());
    let notice = said.and_then(|notice| match notice {
        SentNotice::Withdrawn => Some(Msg::RequestWithdrawn),
        SentNotice::Sent(id) => requests
            .iter()
            .find(|request| id_of(&request.request_id) == id)
            .map(|request| send_notice(request, t)),
    });
    let problem = (expert.sent_problem)();
    rsx! {
        section {
            class: "expert-requests",
            "aria-labelledby": "sent-expert-requests-heading",
            "data-component": "sent-expert-requests",
            h3 { id: "sent-expert-requests-heading", "{t.get(Msg::SentHeading)}" }
            if let Some(notice) = notice {
                FeedbackMessage {
                    id: "sent-expert-requests-status",
                    tone: Tone::Success,
                    text: t.get(notice).into_owned(),
                }
            }
            if let Some(problem) = problem {
                FeedbackMessage {
                    id: "sent-expert-requests-problem",
                    tone: Tone::Error,
                    text: t.get(problem).into_owned(),
                }
            }
            ul { class: "item-list",
                for request in requests {
                    SentExpertRequestItem {
                        key: "{request.request_id}",
                        session_id: session_id.clone(),
                        request,
                    }
                }
            }
        }
    }
}

#[component]
fn SentExpertRequestItem(session_id: String, request: ExpertRequestWire) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let expert = frame.expert;
    let id = id_of(&request.request_id);
    // A send whose outcome is unknown is confirmed by sending it again, also
    // when a read has since made the request pending.
    let unconfirmed_send = expert.sent_actions.read().get(&id).is_some_and(|retry| {
        retry.unknown && matches!(retry.request, Some(SentAction::SendNow { .. }))
    });
    let anchor = if id.is_nil() {
        "sent-request-unrecorded".to_owned()
    } else {
        record_anchor("sent-request", &id)
    };
    let withdraw_id = format!("{anchor}-withdraw");
    let busy = expert.sent_busy();
    let expert_name = request
        .recipient_handle
        .clone()
        .unwrap_or_else(|| t.get(Msg::TheExpert).into_owned());
    let withdrawable =
        request.status == ExpertRequestStatusWire::Pending && request.response.is_none();
    let is_confirming = (expert.confirming)() == Some(id);
    // Starts a sentence in the confirmation line.
    let recipient = request
        .recipient_handle
        .clone()
        .unwrap_or_else(|| t.get(Msg::TheRecipientCap).into_owned());
    let handle_line = match &request.recipient_handle {
        Some(handle) => Msg::ExpertToLine {
            handle: handle.clone(),
        },
        None => Msg::SentToFormer,
    };
    let visible = match &request.recipient_handle {
        Some(handle) => Msg::ExpertVisibleTo {
            handle: handle.clone(),
        },
        None => Msg::SentVisibleRecipient,
    };
    rsx! {
        li { class: "expert-requests__record",
            p { "{t.get(handle_line.clone())}" }
            p { id: "{anchor}", tabindex: "-1", class: "pre-wrap focus-target",
                {t.get(Msg::ExpertQuestionLine { text: request.question.clone() }).into_owned()}
            }
            p { class: "pre-wrap", {t.get(Msg::ExpertReasonLine { text: request.reason.clone() }).into_owned()} }
            p { "{t.get(visible.clone())}" }
            p { {t.get(Msg::AskedAtVersion { version: request.context_topic_version }).into_owned()} }
            if let Some(response) = &request.response {
                SentResponseLines { anchor: anchor.clone(), expert: expert_name, response: response.clone() }
            } else {
                p { "{t.get(sent_status(&request, t))}" }
            }
            if (request.status == ExpertRequestStatusWire::Unresolved && request.blocked_by.is_none())
                || unconfirmed_send
            {
                div { class: "action-row",
                    ActionControl {
                        id: "{anchor}-send",
                        label: t.get(Msg::SendNow).into_owned(),
                        kind: ActionKind::Secondary,
                        busy,
                        described_by: Some(anchor.clone()),
                        onclick: {
                            let session_id = session_id.clone();
                            move |_| expert.act_on_sent(id, &session_id, false)
                        },
                    }
                }
            }
            if withdrawable {
                div { class: "action-row",
                    ActionControl {
                        id: "{withdraw_id}",
                        label: t.get(Msg::WithdrawRequest).into_owned(),
                        kind: ActionKind::Secondary,
                        busy,
                        described_by: Some(anchor.clone()),
                        onclick: move |_| {
                            let mut confirming = expert.confirming;
                            confirming.set(Some(id));
                        },
                    }
                }
                if is_confirming {
                    p { {t.get(Msg::WithdrawRequestConfirm { recipient }).into_owned()} }
                    div { class: "action-row",
                        ActionControl {
                            id: "{anchor}-withdraw-confirm",
                            label: t.get(Msg::ConfirmWithdrawal).into_owned(),
                            kind: ActionKind::Primary,
                            busy,
                            onclick: {
                                let session_id = session_id.clone();
                                move |_| expert.act_on_sent(id, &session_id, true)
                            },
                        }
                        ActionControl {
                            id: "{anchor}-withdraw-keep",
                            label: t.get(Msg::KeepRequest).into_owned(),
                            kind: ActionKind::Secondary,
                            busy,
                            onclick: {
                                let withdraw_id = withdraw_id.clone();
                                move |_| {
                                    let mut confirming = expert.confirming;
                                    confirming.set(None);
                                    crate::section_scroll::focus_element_when_settled(&withdraw_id);
                                }
                            },
                        }
                    }
                }
            }
        }
    }
}

// ── The recipient's list ──────────────────────────────────────────────────

/// Requests addressed to the viewer in this topic. Renders nothing until one
/// exists; the viewer never sees the requester's private session. A viewer
/// who is not a member of the topic gets an empty list.
#[component]
pub(crate) fn IncomingExpertRequests(topic_id: String) -> Element {
    let frame = use_context::<TopicFrameState>();
    let expert = frame.expert;
    let view = use_expert_list_read(
        topic_id.clone(),
        topic_id.clone(),
        expert.revision,
        expert.generation,
        expert.incoming,
        crate::expert_request::read_incoming_expert_requests_reflected,
    );
    let current = view.rows.as_deref().map(Vec::as_slice).unwrap_or_default();
    let drawn = current.iter().any(listed) || view.failed;
    rsx! {
        IncomingOutcomeScope {}
        if drawn {
            IncomingExpertRequestSection {
                topic_id,
                requests: current.to_vec(),
                failed: view.failed,
                onretry: view.retry,
            }
        }
    }
}

/// The recipient's section as drawn, from the list as read.
#[component]
pub(crate) fn IncomingExpertRequestSection(
    topic_id: String,
    requests: Vec<IncomingExpertRequestWire>,
    failed: bool,
    onretry: EventHandler<()>,
) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let expert = frame.expert;
    let _landing = use_landing(
        expert.incoming_landing,
        LandingReads {
            workbench: None,
            understanding: None,
            agreement: None,
            session: None,
            sent: None,
            incoming: (expert.incoming)(),
            concepts: None,
            impact: None,
            executions: None,
            artifacts: None,
            handoff: None,
            client_relay: None,
            sharing_policy: None,
            notifications: None,
        },
    );
    let shared = Rc::new(requests.clone());
    let said = crate::success_lifetime::use_until_moved((expert.incoming_outcome)());
    let outcome = said.and_then(|outcome| {
        let (id, text): (Uuid, fn(String) -> Msg) = match outcome {
            IncomingOutcome::Answered(id) => (id, |requester| Msg::AnswerSent { requester }),
            IncomingOutcome::Declined(id) => (id, |requester| Msg::DeclinedOutcome { requester }),
            IncomingOutcome::Withdrawn(id) => (id, |_| Msg::AnswerWithdrawn),
        };
        requests
            .iter()
            .find(|request| id_of(&request.request_id) == id)
            .map(|request| text(request.requester.clone()))
    });
    let problem = (expert.incoming_problem)();
    rsx! {
        section {
            class: "expert-requests",
            "aria-labelledby": "incoming-expert-requests-heading",
            "data-component": "incoming-expert-requests",
            h2 { id: "incoming-expert-requests-heading", class: "type-heading", "{t.get(Msg::IncomingHeading)}" }
            p { class: "type-meta", "{t.get(Msg::IncomingScope)}" }
            if failed {
                FeedbackMessage {
                    id: "incoming-expert-requests-load-failed",
                    tone: Tone::Error,
                    text: t.get(Msg::IncomingLoadFailed).into_owned(),
                }
                div { class: "action-row",
                    ActionControl {
                        id: "incoming-expert-requests-retry",
                        stays_in_simple: true,
                        label: t.get(Msg::RetryExpertRequests).into_owned(),
                        kind: ActionKind::Secondary,
                        onclick: move |_| onretry.call(()),
                    }
                }
            }
            if let Some(outcome) = outcome {
                FeedbackMessage {
                    id: "incoming-expert-requests-status",
                    tone: Tone::Success,
                    text: t.get(outcome).into_owned(),
                }
            }
            if let Some(problem) = problem {
                FeedbackMessage {
                    id: "incoming-expert-requests-problem",
                    tone: Tone::Error,
                    text: t.get(problem).into_owned(),
                }
            }
            ul { class: "item-list",
                for request in requests.into_iter().filter(listed) {
                    IncomingExpertRequestItem {
                        key: "{request.request_id}",
                        topic_id: topic_id.clone(),
                        request,
                        read: shared.clone(),
                    }
                }
            }
        }
    }
}

#[component]
fn IncomingExpertRequestItem(
    topic_id: String,
    request: IncomingExpertRequestWire,
    read: Rc<Vec<IncomingExpertRequestWire>>,
) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let expert = frame.expert;
    let id = id_of(&request.request_id);
    let topic = id_of(&topic_id);
    let anchor = if id.is_nil() {
        "incoming-request-unrecorded".to_owned()
    } else {
        record_anchor("incoming-request", &id)
    };
    let state_id = format!("{anchor}-state");
    let answer_base = format!("{anchor}-answer");
    let decline_base = format!("{anchor}-decline");
    let answer = use_form(expert.forms.answer, id, topic, answer_base.clone(), 0);
    let decline = use_form(expert.forms.decline, id, topic, decline_base.clone(), 0);
    // A response lands on the request's state line once the list holds it.
    let reads = LandingReads {
        workbench: None,
        understanding: None,
        agreement: None,
        session: None,
        sent: None,
        incoming: Some(read),
        concepts: None,
        impact: None,
        executions: None,
        artifacts: None,
        handoff: None,
        client_relay: None,
        sharing_policy: None,
        notifications: None,
    };
    let _answer_landing = use_landing(answer.slot.on_demand, reads.clone());
    let _decline_landing = use_landing(decline.slot.on_demand, reads);
    let ctx = ResponseCtx {
        request_id: request.request_id.clone(),
    };
    let requester = request.requester.clone();
    let answer_offered = action_offered(request.response.is_none(), &answer.slot.model.read());
    let decline_offered = action_offered(request.response.is_none(), &decline.slot.model.read());
    let (answer_draft, answer_issues, answer_status, answer_busy) = answer.shown(&ctx);
    let (decline_draft, _, decline_status, decline_busy) = decline.shown(&ctx);
    let previewing = (expert.answer_preview)() == Some(id);
    let answer_open = answer.slot.on_demand.read().open;
    let decline_open = decline.slot.on_demand.read().open;
    let withdrawing = expert
        .answer_withdrawals
        .read()
        .get(&id)
        .is_some_and(|retry| retry.pending);
    let (editing, reviewing, sending) = (answer.clone(), answer.clone(), answer);
    let (declining, deciding) = (decline.clone(), decline);
    let (edit_ctx, review_ctx, send_ctx, decline_edit_ctx, decline_ctx) = (
        ctx.clone(),
        ctx.clone(),
        ctx.clone(),
        ctx.clone(),
        ctx.clone(),
    );
    let answer_region = answer_base.clone();
    let preview_question = request.question.clone();
    let preview_requester = requester.clone();
    let preview_draft = answer_draft.answer.clone();
    rsx! {
        li { class: "expert-requests__record",
            p { {t.get(Msg::IncomingFrom { requester: requester.clone() }).into_owned()} }
            p { id: "{anchor}", class: "pre-wrap",
                {t.get(Msg::ExpertQuestionLine { text: request.question.clone() }).into_owned()}
            }
            p { class: "pre-wrap", {t.get(Msg::ExpertReasonLine { text: request.reason.clone() }).into_owned()} }
            p { {t.get(Msg::ExpertVisibleTo { handle: requester.clone() }).into_owned()} }
            p {
                {t.get(Msg::IncomingAsked {
                    version: request.context_topic_version,
                    sent: utc(request.sent_at_micros, &t),
                }).into_owned()}
            }
            match &request.response {
                None => rsx! {
                    p { id: "{state_id}", tabindex: "-1", class: "focus-target", "{t.get(Msg::IncomingPending)}" }
                },
                Some(response) => match response.state {
                    ExpertResponseStateWire::Answered => rsx! {
                        p { id: "{state_id}", tabindex: "-1", class: "focus-target",
                            {t.get(Msg::IncomingAnswered { requester: requester.clone() }).into_owned()}
                        }
                        if let Some(text) = &response.answer {
                            p { class: "pre-wrap", {t.get(Msg::YourAnswerLine { text: text.clone() }).into_owned()} }
                        }
                        if let (Some(version), Some(at)) = (response.context_topic_version, response.responded_at_micros) {
                            p { {t.get(Msg::AnsweredAtVersionAt { version, at: utc(at, &t) }).into_owned()} }
                        }
                        div { class: "action-row",
                            ActionControl {
                                id: "{anchor}-withdraw",
                                label: t.get(Msg::WithdrawAnswer).into_owned(),
                                kind: ActionKind::Secondary,
                                busy: withdrawing,
                                described_by: Some(anchor.clone()),
                                onclick: move |_| expert.show(id, IncomingForm::WithdrawAnswer),
                            }
                        }
                        if expert.withdrawal_open(id) {
                            p { {t.get(Msg::WithdrawAnswerConfirm { requester: requester.clone() }).into_owned()} }
                            div { class: "action-row",
                                ActionControl {
                                    id: "{anchor}-withdraw-confirm",
                                    label: t.get(Msg::ConfirmWithdrawal).into_owned(),
                                    kind: ActionKind::Primary,
                                    busy: withdrawing,
                                    onclick: {
                                        let topic_id = topic_id.clone();
                                        move |_| expert.withdraw_answer(id, &topic_id)
                                    },
                                }
                                ActionControl {
                                    id: "{anchor}-withdraw-keep",
                                    label: t.get(Msg::KeepAnswer).into_owned(),
                                    kind: ActionKind::Secondary,
                                    busy: withdrawing,
                                    onclick: {
                                        let withdraw = format!("{anchor}-withdraw");
                                        move |_| {
                                            expert.keep_answer();
                                            crate::section_scroll::focus_element_when_settled(&withdraw);
                                        }
                                    },
                                }
                            }
                        }
                    },
                    ExpertResponseStateWire::Declined => rsx! {
                        p { id: "{state_id}", tabindex: "-1", class: "focus-target",
                            {t.get(Msg::IncomingDeclined { requester: requester.clone() }).into_owned()}
                        }
                        if let Some(text) = &response.note {
                            p { class: "pre-wrap", {t.get(Msg::YourNoteLine { text: text.clone() }).into_owned()} }
                        }
                    },
                    ExpertResponseStateWire::AnswerWithdrawn => rsx! {
                        p { id: "{state_id}", tabindex: "-1", class: "focus-target",
                            {t.get(Msg::IncomingAnswerWithdrawn { requester: requester.clone() }).into_owned()}
                        }
                    },
                    // Never listed: the requester withdrew it.
                    ExpertResponseStateWire::RequestWithdrawn => rsx! {},
                },
            }
            if answer_offered || decline_offered {
                div { class: "action-row",
                    if answer_offered {
                        ActionControl {
                            id: "{answer_base}-toggle",
                            label: t.get(Msg::Answer).into_owned(),
                            kind: ActionKind::Secondary,
                            busy: answer_busy,
                            expanded: answer_open,
                            controls: "{answer_base}-form",
                            described_by: Some(anchor.clone()),
                            onclick: move |_| expert.show(id, IncomingForm::Answer),
                        }
                    }
                    if decline_offered {
                        ActionControl {
                            id: "{decline_base}-toggle",
                            label: t.get(Msg::CannotAnswer).into_owned(),
                            kind: ActionKind::Secondary,
                            busy: decline_busy,
                            expanded: decline_open,
                            controls: "{decline_base}-form",
                            described_by: Some(anchor.clone()),
                            onclick: move |_| expert.show(id, IncomingForm::Decline),
                        }
                    }
                }
            }
            if answer_offered {
                FormRegion { base: answer_region, on_demand: reviewing.slot.on_demand,
                    if previewing {
                        ExpertAnswerPreviewView {
                            base: answer_base.clone(),
                            requester: preview_requester,
                            question: preview_question,
                            answer: preview_draft,
                            status: answer_status.clone(),
                            busy: answer_busy,
                            onsend: move |_| sending.submit(&send_ctx),
                            onedit: move |_| {
                                let mut preview = expert.answer_preview;
                                preview.set(None);
                            },
                        }
                    } else {
                        ExpertAnswerFormView {
                            base: answer_base.clone(),
                            requester: requester.clone(),
                            draft: answer_draft,
                            issues: answer_issues,
                            status: answer_status,
                            busy: answer_busy,
                            onedit: move |edit: AnswerEdit| editing.edit(&edit_ctx, edit),
                            onsubmit: move |_| {
                                if reviewing.review(&review_ctx) {
                                    let mut preview = expert.answer_preview;
                                    preview.set(Some(id));
                                }
                            },
                        }
                    }
                }
            }
            if decline_offered {
                FormRegion { base: decline_base.clone(), on_demand: deciding.slot.on_demand,
                    ExpertDeclineFormView {
                        base: decline_base,
                        requester: requester.clone(),
                        draft: decline_draft,
                        status: decline_status,
                        busy: decline_busy,
                        onedit: move |edit: DeclineEdit| declining.edit(&decline_edit_ctx, edit),
                        onsubmit: move |_| deciding.submit(&decline_ctx),
                    }
                }
            }
        }
    }
}

#[cfg(all(test, feature = "server"))]
mod tests {
    use super::*;
    use crate::form::tests::fixtures;
    use ideapot_wire::{AttentionLinkWire, AttentionScreenWire};

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn render<P: Clone + 'static>(root: fn(P) -> Element, props: P) -> String {
        let mut vdom = VirtualDom::new_with_props(root, props);
        crate::test_support::provide_frame_roots(&mut vdom);
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn response(
        state: ExpertResponseStateWire,
        answer: Option<&str>,
        note: Option<&str>,
        available: bool,
    ) -> ExpertResponseWire {
        ExpertResponseWire {
            state,
            answer: answer.map(Into::into),
            note: note.map(Into::into),
            responded_at_micros: Some(1_000_000),
            context_topic_version: Some(7),
            available,
        }
    }

    fn incoming(n: u128, response: Option<ExpertResponseWire>) -> IncomingExpertRequestWire {
        IncomingExpertRequestWire {
            request_id: id(n).to_string(),
            requester: "junho".into(),
            question: format!("Question {n}?"),
            reason: "Needs a reviewer".into(),
            context_topic_version: 4,
            sent_at_micros: 2_000_000,
            response,
        }
    }

    fn sent(n: u128, status: ExpertRequestStatusWire) -> ExpertRequestWire {
        ExpertRequestWire {
            request_id: id(n).to_string(),
            session_id: id(900).to_string(),
            topic_id: id(901).to_string(),
            recipient_id: id(902).to_string(),
            question: format!("Question {n}?"),
            reason: "Needs a reviewer".into(),
            scope: "recipient".into(),
            context_topic_version: 4,
            source_turn_id: id(903).to_string(),
            status,
            blocked_by: None,
            remaining: 2,
            recipient_handle: Some("jimin".into()),
            recipient_can_see: status == ExpertRequestStatusWire::Pending,
            sent_at_micros: Some(2_000_000),
            response: None,
        }
    }

    fn answered(n: u128, response: ExpertResponseWire) -> ExpertRequestWire {
        ExpertRequestWire {
            response: Some(response),
            ..sent(n, ExpertRequestStatusWire::Pending)
        }
    }

    fn assert_quiet(html: &str) {
        for absent in [
            "<article",
            "<details",
            "role=\"alert\"",
            "ai-generated-notice",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
    }

    /// The opening tag of the element with `id`.
    fn tag<'a>(html: &'a str, id: &str) -> &'a str {
        let at = html
            .find(&format!("id=\"{id}\""))
            .unwrap_or_else(|| panic!("{id}\n{html}"));
        let start = html[..at].rfind('<').unwrap();
        let end = at + html[at..].find('>').unwrap();
        &html[start..end]
    }

    // ── The owner's list ──

    #[derive(Clone, PartialEq, Props)]
    struct SentProps {
        requests: Vec<ExpertRequestWire>,
        notice: Option<SentNotice>,
        problem: Option<Msg>,
    }

    #[component]
    fn SentHarness(props: SentProps) -> Element {
        let frame = crate::test_support::provide_frame(&fixtures::topic_data(vec![]));
        let expert = frame.expert;
        use_hook(|| {
            let mut notice = expert.notice;
            notice.set(props.notice);
            let mut problem = expert.sent_problem;
            problem.set(props.problem.clone());
        });
        rsx! {
            SentRequestsSection { session_id: id(900).to_string(), requests: props.requests }
        }
    }

    fn render_sent_with(
        requests: Vec<ExpertRequestWire>,
        notice: Option<SentNotice>,
        problem: Option<Msg>,
    ) -> String {
        render(
            SentHarness,
            SentProps {
                requests,
                notice,
                problem,
            },
        )
    }

    fn render_sent(requests: Vec<ExpertRequestWire>) -> String {
        render_sent_with(requests, None, None)
    }

    #[test]
    fn the_send_notice_follows_the_recorded_status() {
        let english = Text::english();
        let pending = sent(1, ExpertRequestStatusWire::Pending);
        assert_eq!(
            english.get(send_notice(&pending, english)),
            "Request sent to jimin."
        );
        let mut nameless = pending.clone();
        nameless.recipient_handle = None;
        assert_eq!(
            english.get(send_notice(&nameless, english)),
            "Request sent to the recipient."
        );
        assert_eq!(
            english.get(send_notice(
                &sent(2, ExpertRequestStatusWire::Unresolved),
                english
            )),
            "Request saved as unresolved; it was not sent."
        );
        // The list says it with the status of the request it holds.
        let html = render_sent_with(
            vec![
                pending.clone(),
                sent(2, ExpertRequestStatusWire::Unresolved),
            ],
            Some(SentNotice::Sent(id(1))),
            None,
        );
        assert_eq!(html.matches("role=\"status\"").count(), 1, "{html}");
        assert!(
            html.contains("<span>Request sent to jimin.</span>"),
            "{html}"
        );
        assert!(tag(&html, "sent-expert-requests-status").contains("role=\"status\""));
        let html = render_sent_with(
            vec![
                pending.clone(),
                sent(2, ExpertRequestStatusWire::Unresolved),
            ],
            Some(SentNotice::Sent(id(2))),
            None,
        );
        assert!(
            html.contains("<span>Request saved as unresolved; it was not sent.</span>"),
            "{html}"
        );
        let html = render_sent_with(vec![pending.clone()], Some(SentNotice::Withdrawn), None);
        assert!(html.contains("<span>Request withdrawn.</span>"), "{html}");
        // A request the list does not hold yet is not told, and with no notice
        // there is no line.
        let html = render_sent_with(vec![pending.clone()], Some(SentNotice::Sent(id(9))), None);
        assert!(!html.contains("role=\"status\""), "{html}");
        let html = render_sent(vec![pending]);
        assert!(!html.contains("role=\"status\""), "{html}");
    }

    #[test]
    fn sent_actions_keep_their_command_until_settled() {
        use crate::command::{Failure, Retry};
        let send = |request: &str| SentAction::SendNow {
            session_id: "s".into(),
            request_id: request.into(),
            command_id: Uuid::nil(),
        };
        let withdraw = SentAction::Withdraw {
            session_id: "s".into(),
            request_id: "r".into(),
            command_id: Uuid::nil(),
        };
        let mut retry = Retry::<SentAction>::new();
        let first = retry.resubmit(0, send("r")).unwrap().expect("sent");
        assert!(!first.command_id().is_nil());
        assert!(retry.pending);
        // In flight: nothing is sent twice.
        assert_eq!(retry.resubmit(0, send("r")), Ok(None));
        // A refusal keeps the command for the next try of the same request.
        retry.failed(&Failure::Rejected(crate::test_support::refusal(
            ideapot_wire::MessageCodeWire::Denied,
        )));
        let again = retry.resubmit(0, send("r")).unwrap().expect("sent");
        assert_eq!(again.command_id(), first.command_id());
        // An unknown outcome is confirmed by the same command only.
        retry.failed(&Failure::Unknown);
        assert!(retry.resubmit(0, withdraw).is_err());
        let confirm = retry.resubmit(0, send("r")).unwrap().expect("sent");
        assert_eq!(confirm.command_id(), first.command_id());
        // A confirmed action is forgotten: the next one is a new command.
        retry.succeeded();
        let next = retry.resubmit(0, send("r")).unwrap().expect("sent");
        assert_ne!(next.command_id(), first.command_id());
        // The command of an answer's withdrawal is its own.
        let wire = ExpertExchangeCommandWire {
            topic_id: "t".into(),
            request_id: "r".into(),
            command_id: String::new(),
        };
        let mut retry = Retry::<ExpertExchangeCommandWire>::new();
        let first = retry.resubmit(0, wire.clone()).unwrap().expect("sent");
        retry.failed(&Failure::Unknown);
        let confirm = retry.resubmit(0, wire).unwrap().expect("sent");
        assert_eq!(confirm.command_id, first.command_id);
    }

    #[test]
    fn only_a_pending_request_without_response_can_be_withdrawn() {
        let html = render_sent(vec![
            sent(1, ExpertRequestStatusWire::Pending),
            sent(2, ExpertRequestStatusWire::Unresolved),
            answered(
                3,
                response(ExpertResponseStateWire::Declined, None, None, true),
            ),
        ]);
        assert_eq!(
            html.matches(">Withdraw request</button>").count(),
            1,
            "{html}"
        );
        let anchor = record_anchor("sent-request", &id(1));
        assert!(
            html.contains(&format!("id=\"{anchor}-withdraw\"")),
            "{html}"
        );
        assert!(
            html.contains("Pending — jimin can see this request. No response yet."),
            "{html}"
        );
        assert!(html.contains("Unresolved — ready to send."), "{html}");
        assert!(html.contains(">Send now</button>"), "{html}");
        // Each action says which request it is about.
        assert!(
            tag(&html, &format!("{anchor}-withdraw"))
                .contains(&format!("aria-describedby=\"{anchor}\"")),
            "{html}"
        );
        for absent in [
            "Withdraw this request?",
            "Keep request",
            "Confirm withdrawal",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        assert_quiet(&html);
    }

    #[test]
    fn the_requester_sees_attributed_answers_never_as_an_understanding_check() {
        let html = render_sent(vec![
            answered(
                1,
                response(ExpertResponseStateWire::Answered, Some("A-1"), None, true),
            ),
            answered(
                2,
                response(ExpertResponseStateWire::Answered, None, None, false),
            ),
            answered(
                3,
                response(
                    ExpertResponseStateWire::Declined,
                    None,
                    Some("Out of scope"),
                    true,
                ),
            ),
            answered(
                4,
                response(ExpertResponseStateWire::AnswerWithdrawn, None, None, true),
            ),
            answered(
                5,
                response(ExpertResponseStateWire::RequestWithdrawn, None, None, true),
            ),
        ]);
        for text in [
            "Answered by jimin.",
            "Expert answer by jimin · not your understanding check",
            "Answer: A-1",
            "Answered at topic version 7 · 1970-01-01 00:00:01 UTC",
            "Answered — this answer is no longer available.",
            "Not answered — jimin could not answer this request.",
            "Note from jimin: Out of scope",
            "Answer withdrawn by jimin.",
            "Withdrawn — you withdrew this request. The question it used is not returned.",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        let label = format!("{}-answer-label", record_anchor("sent-request", &id(1)));
        assert!(html.contains(&format!("id=\"{label}\"")), "{html}");
        assert_eq!(html.matches("Expert answer by").count(), 1, "{html}");
        for absent in ["Pending —", "Withdraw request", "Send now"] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        assert_quiet(&html);
    }

    #[test]
    fn an_unavailable_note_and_a_former_member_never_show_a_body_or_handle() {
        let mut request = answered(
            1,
            response(ExpertResponseStateWire::Declined, None, None, false),
        );
        request.recipient_handle = None;
        let html = render_sent(vec![request]);
        assert!(
            html.contains("Not answered — the expert could not answer this request."),
            "{html}"
        );
        assert!(html.contains("To: a former topic member"), "{html}");
        assert!(!html.contains("Note from"), "{html}");
        assert!(!html.contains("jimin"), "{html}");
    }

    #[test]
    fn a_withdrawal_and_a_failure_say_their_sentences() {
        let html = render_sent_with(
            vec![sent(1, ExpertRequestStatusWire::Pending)],
            None,
            Some(Msg::RequestAlreadyResponded),
        );
        assert!(
            html.contains("This request already has a response and cannot be withdrawn."),
            "{html}"
        );
        assert!(html.contains("role=\"alert\""), "{html}");
        let html = render_sent_with(
            vec![sent(1, ExpertRequestStatusWire::Pending)],
            None,
            Some(Msg::RequestNotWithdrawn),
        );
        assert!(
            html.contains("The request could not be withdrawn. Try again."),
            "{html}"
        );
        let html = render_sent_with(
            vec![sent(2, ExpertRequestStatusWire::Unresolved)],
            None,
            Some(Msg::SentFailed),
        );
        assert!(
            html.contains("The request could not be sent. Try again."),
            "{html}"
        );
    }

    // ── The recipient's list ──

    #[derive(Clone, PartialEq, Props)]
    struct IncomingProps {
        requests: Vec<IncomingExpertRequestWire>,
        /// Request `id(1)` has an answer whose outcome is unknown.
        unknown_answer: bool,
        outcome: Option<IncomingOutcome>,
        problem: Option<Msg>,
        withdrawing: bool,
    }

    #[component]
    fn IncomingHarness(props: IncomingProps) -> Element {
        let frame = crate::test_support::provide_frame(&fixtures::topic_data(vec![]));
        let expert = frame.expert;
        use_hook(|| {
            if props.unknown_answer {
                let mut model = expert.forms.answer.slot(id(1)).model;
                model.write().retry.unknown = true;
            }
            let mut outcome = expert.incoming_outcome;
            outcome.set(props.outcome);
            let mut problem = expert.incoming_problem;
            problem.set(props.problem.clone());
            if props.withdrawing {
                expert.show(id(1), IncomingForm::WithdrawAnswer);
            }
        });
        rsx! {
            IncomingExpertRequestSection {
                topic_id: id(901).to_string(),
                requests: props.requests,
                failed: false,
                onretry: move |_: ()| {},
            }
        }
    }

    fn render_incoming_with(
        requests: Vec<IncomingExpertRequestWire>,
        unknown_answer: bool,
        outcome: Option<IncomingOutcome>,
        problem: Option<Msg>,
        withdrawing: bool,
    ) -> String {
        render(
            IncomingHarness,
            IncomingProps {
                requests,
                unknown_answer,
                outcome,
                problem,
                withdrawing,
            },
        )
    }

    fn render_incoming(requests: Vec<IncomingExpertRequestWire>) -> String {
        render_incoming_with(requests, false, None, None, false)
    }

    #[test]
    fn an_open_request_offers_answer_and_cannot_answer_with_no_form_until_pressed() {
        let html = render_incoming(vec![incoming(1, None)]);
        let anchor = record_anchor("incoming-request", &id(1));
        for text in [
            "Expert requests for you",
            "<ul",
            "<li",
            "From: junho",
            &format!("id=\"{anchor}\""),
            "Question: Question 1?",
            "Visible to: you and junho only",
            &format!("id=\"{anchor}-state\""),
            "Pending — no response recorded yet.",
            ">Answer</button>",
            ">Cannot answer</button>",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        // Each opener says which request it is about and what it controls.
        assert_eq!(
            html.matches(&format!("aria-describedby=\"{anchor}\""))
                .count(),
            2,
            "{html}"
        );
        for (opener, form) in [
            (
                format!("{anchor}-answer-toggle"),
                format!("{anchor}-answer-form"),
            ),
            (
                format!("{anchor}-decline-toggle"),
                format!("{anchor}-decline-form"),
            ),
        ] {
            let button = tag(&html, &opener);
            assert!(button.contains("aria-expanded=\"false\""), "{html}");
            assert!(
                button.contains(&format!("aria-controls=\"{form}\"")),
                "{html}"
            );
            // The form is mounted (what is typed stays) and hidden until pressed.
            assert!(tag(&html, &form).contains("hidden=true"), "{html}");
        }
        assert!(!html.contains("Answer preview"), "{html}");
        assert!(!html.contains("Withdraw answer"), "{html}");
        assert_quiet(&html);
    }

    #[test]
    fn the_recipient_sees_each_response_state_and_withdraws_only_an_answer() {
        let html = render_incoming(vec![
            incoming(
                1,
                Some(response(
                    ExpertResponseStateWire::Answered,
                    Some("A-1"),
                    None,
                    true,
                )),
            ),
            incoming(
                2,
                Some(response(
                    ExpertResponseStateWire::Declined,
                    None,
                    Some("Out of scope"),
                    true,
                )),
            ),
            incoming(
                3,
                Some(response(
                    ExpertResponseStateWire::AnswerWithdrawn,
                    None,
                    None,
                    true,
                )),
            ),
        ]);
        for text in [
            "Answered — junho can see your answer.",
            "Your answer: A-1",
            "Answered at topic version 7 · 1970-01-01 00:00:01 UTC",
            ">Withdraw answer</button>",
            "Not answered — you told junho you cannot answer.",
            "Your note: Out of scope",
            "Answer withdrawn — junho no longer sees it.",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        for n in [1, 2, 3] {
            let state = format!("{}-state", record_anchor("incoming-request", &id(n)));
            assert!(tag(&html, &state).contains("tabindex=\"-1\""), "{html}");
        }
        assert_eq!(html.matches(">Withdraw answer</button>").count(), 1);
        for absent in [
            ">Answer</button>",
            ">Cannot answer</button>",
            "Pending — no response recorded yet.",
            "Withdraw your answer?",
            "Confirm withdrawal",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        assert_quiet(&html);
        // The withdrawal asks to be confirmed once it is pressed.
        let confirming = render_incoming_with(
            vec![incoming(
                1,
                Some(response(
                    ExpertResponseStateWire::Answered,
                    Some("A-1"),
                    None,
                    true,
                )),
            )],
            false,
            None,
            None,
            true,
        );
        for text in [
            "Withdraw your answer? junho will no longer see it, but may already have read it.",
            ">Confirm withdrawal</button>",
            ">Keep answer</button>",
        ] {
            assert!(confirming.contains(text), "{text}: {confirming}");
        }
    }

    #[test]
    fn a_request_the_requester_withdrew_is_not_rendered_to_the_recipient() {
        let html = render_incoming(vec![
            incoming(1, None),
            incoming(
                2,
                Some(response(
                    ExpertResponseStateWire::RequestWithdrawn,
                    None,
                    None,
                    true,
                )),
            ),
        ]);
        assert!(html.contains("Question 1?"), "{html}");
        assert!(!html.contains("Question 2?"), "{html}");
        assert_eq!(html.matches("<li").count(), 1, "{html}");
    }

    #[test]
    fn the_list_says_each_outcome_in_its_one_status_line() {
        let answered = Some(response(
            ExpertResponseStateWire::Answered,
            Some("A-1"),
            None,
            true,
        ));
        for (outcome, expected) in [
            (IncomingOutcome::Answered(id(1)), "Answer sent to junho."),
            (
                IncomingOutcome::Declined(id(1)),
                "junho will see that you could not answer.",
            ),
            (IncomingOutcome::Withdrawn(id(1)), "Answer withdrawn."),
        ] {
            let html = render_incoming_with(
                vec![incoming(1, answered.clone())],
                false,
                Some(outcome),
                None,
                false,
            );
            assert_eq!(html.matches("role=\"status\"").count(), 1, "{html}");
            assert!(
                html.contains(&format!("<span>{expected}</span>")),
                "{expected}: {html}"
            );
            assert!(tag(&html, "incoming-expert-requests-status").contains("role=\"status\""));
        }
        // No outcome, no line; an outcome of a request not listed is not told.
        let none = render_incoming(vec![incoming(1, answered.clone())]);
        assert!(!none.contains("role=\"status\""), "{none}");
        let other = render_incoming_with(
            vec![incoming(1, answered)],
            false,
            Some(IncomingOutcome::Answered(id(9))),
            None,
            false,
        );
        assert!(!other.contains("role=\"status\""), "{other}");
        // A withdrawal that failed is an alert of the list.
        let html = render_incoming_with(
            vec![incoming(1, None)],
            false,
            None,
            Some(Msg::AnswerNotWithdrawn),
            false,
        );
        assert!(
            html.contains("The answer could not be withdrawn. Try again."),
            "{html}"
        );
        assert!(html.contains("role=\"alert\""), "{html}");
    }

    #[test]
    fn an_unconfirmed_answer_keeps_its_opener_after_the_response_appears() {
        let answered = Some(response(
            ExpertResponseStateWire::Answered,
            Some("A-1"),
            None,
            true,
        ));
        let anchor = record_anchor("incoming-request", &id(1));
        // The response came with a read, but the answer sent for it is not
        // confirmed: the form that confirms it is still offered.
        let html =
            render_incoming_with(vec![incoming(1, answered.clone())], true, None, None, false);
        assert!(
            html.contains(&format!("id=\"{anchor}-answer-toggle\"")),
            "{html}"
        );
        assert!(
            html.contains(&format!("id=\"{anchor}-answer-form\"")),
            "{html}"
        );
        assert!(
            !html.contains(&format!("id=\"{anchor}-decline-toggle\"")),
            "{html}"
        );
        // Positive control: once confirmed (or never sent) it is gone.
        let html = render_incoming_with(vec![incoming(1, answered)], false, None, None, false);
        assert!(!html.contains(&format!("{anchor}-answer-toggle")), "{html}");
        assert!(!html.contains(&format!("{anchor}-answer-form")), "{html}");
    }

    #[derive(Clone, PartialEq, Props)]
    struct OneAtATimeProps {
        steps: Vec<(u128, IncomingForm)>,
    }

    /// Two requests, a draft in the first one's answer, and the forms the
    /// recipient opens one after another.
    #[component]
    fn OneAtATimeHarness(props: OneAtATimeProps) -> Element {
        let frame = crate::test_support::provide_frame(&fixtures::topic_data(vec![]));
        let expert = frame.expert;
        use_hook(|| {
            let mut model = expert.forms.answer.slot(id(1)).model;
            model.write().draft.answer = "Half an answer".into();
            for (request, form) in props.steps.clone() {
                expert.show(id(request), form);
            }
        });
        let open = |request: u128| {
            (
                expert.forms.answer.slot(id(request)).on_demand.read().open,
                expert.forms.decline.slot(id(request)).on_demand.read().open,
            )
        };
        let (a1, d1) = open(1);
        let (a2, d2) = open(2);
        let draft = expert
            .forms
            .answer
            .slot(id(1))
            .model
            .read()
            .draft
            .answer
            .clone();
        rsx! { p { "a1={a1} d1={d1} a2={a2} d2={d2} draft={draft}" } }
    }

    #[test]
    fn only_one_response_form_is_open_at_a_time() {
        for (steps, expected) in [
            (
                vec![(1, IncomingForm::Answer)],
                "a1=true d1=false a2=false d2=false",
            ),
            (
                vec![(1, IncomingForm::Answer), (2, IncomingForm::Decline)],
                "a1=false d1=false a2=false d2=true",
            ),
            (
                vec![
                    (1, IncomingForm::Answer),
                    (2, IncomingForm::Decline),
                    (1, IncomingForm::Decline),
                ],
                "a1=false d1=true a2=false d2=false",
            ),
            (
                vec![
                    (1, IncomingForm::Answer),
                    (1, IncomingForm::Decline),
                    (2, IncomingForm::Answer),
                ],
                "a1=false d1=false a2=true d2=false",
            ),
        ] {
            let html = render(
                OneAtATimeHarness,
                OneAtATimeProps {
                    steps: steps.clone(),
                },
            );
            assert!(html.contains(expected), "{steps:?}: {html}");
            // Whatever closed, what was typed stays.
            assert!(html.contains("draft=Half an answer"), "{steps:?}: {html}");
        }
    }

    #[test]
    fn a_not_found_incoming_read_is_an_empty_list() {
        // A viewer who is not a member gets nothing, not a failure to retry.
        assert!(emptied_by_refusal(&crate::test_support::coded(
            ideapot_wire::MessageCodeWire::NotFound
        )));
        // The message alone is never read: an uncoded server error is a
        // refusal that cannot say why, whatever its text, so the list is
        // emptied (fail closed) rather than retried.
        assert!(emptied_by_refusal(&ServerFnError::new("not found")));
        assert!(emptied_by_refusal(&ServerFnError::new("unavailable")));
        let coded = ServerFnError::ServerError {
            message: "Topic unavailable".into(),
            code: 500,
            details: Some(ideapot_wire::refusal_details(
                ideapot_wire::MessageCodeWire::TopicUnavailable,
            )),
        };
        assert!(emptied_by_refusal(&coded));
        // Positive control: a transport failure is a failure to retry.
        assert!(!emptied_by_refusal(&ServerFnError::Response(
            "unavailable".into()
        )));
        assert!(!emptied_by_refusal(&ServerFnError::Request(
            dioxus::fullstack::RequestError::Request("offline".into())
        )));
    }

    #[test]
    fn expert_records_never_carry_a_record_identifier() {
        let real = |n: u128| Uuid::from_u128(0x0123_4567_89ab_cdef_0123_4567_89ab_cdef + n);
        let with_real_ids = |mut request: ExpertRequestWire, n: u128| {
            request.request_id = real(n).to_string();
            request
        };
        let html = render_sent_with(
            vec![
                with_real_ids(sent(1, ExpertRequestStatusWire::Pending), 1),
                with_real_ids(sent(2, ExpertRequestStatusWire::Unresolved), 2),
                with_real_ids(
                    answered(
                        3,
                        response(ExpertResponseStateWire::Answered, Some("A"), None, true),
                    ),
                    3,
                ),
                with_real_ids(
                    answered(
                        4,
                        response(ExpertResponseStateWire::Declined, None, Some("N"), true),
                    ),
                    4,
                ),
            ],
            Some(SentNotice::Sent(real(1))),
            Some(Msg::RequestNotWithdrawn),
        );
        assert!(
            html.contains(&format!(
                "id=\"{}\"",
                record_anchor("sent-request", &real(1))
            )),
            "{html}"
        );
        assert!(!crate::test_support::has_uuid(&html), "{html}");
        let with_real = |mut request: IncomingExpertRequestWire, n: u128| {
            request.request_id = real(n).to_string();
            request
        };
        let html = render_incoming_with(
            vec![
                with_real(incoming(1, None), 1),
                with_real(
                    incoming(
                        2,
                        Some(response(
                            ExpertResponseStateWire::Answered,
                            Some("A"),
                            None,
                            true,
                        )),
                    ),
                    2,
                ),
                with_real(
                    incoming(
                        3,
                        Some(response(
                            ExpertResponseStateWire::Declined,
                            None,
                            Some("N"),
                            true,
                        )),
                    ),
                    3,
                ),
            ],
            false,
            Some(IncomingOutcome::Answered(real(2))),
            Some(Msg::AnswerNotOpen),
            false,
        );
        assert!(
            html.contains(&format!(
                "id=\"{}\"",
                record_anchor("incoming-request", &real(1))
            )),
            "{html}"
        );
        assert!(!crate::test_support::has_uuid(&html), "{html}");
        // Positive control: the detector sees an identifier when there is one.
        assert!(crate::test_support::has_uuid(&format!(
            "id=\"{}\"",
            real(1)
        )));
    }

    /// The request's anchor as an attention item's link says it, drawn by the
    /// attention list for the same request id.
    #[test]
    fn an_attention_link_reaches_the_expert_record_drawn_for_the_same_request() {
        let request_id = Uuid::from_u128(0x7a7a_0000_0000_0000_0000_0000_0000_beef);
        let topic = id(901);
        let sent_html = {
            let mut request = sent(1, ExpertRequestStatusWire::Pending);
            request.request_id = request_id.to_string();
            render_sent(vec![request])
        };
        let incoming_html = {
            let mut request = incoming(1, None);
            request.request_id = request_id.to_string();
            render_incoming(vec![request])
        };
        for (anchor, html) in [
            (format!("sent-expert-question-{request_id}"), &sent_html),
            (
                format!("incoming-expert-question-{request_id}"),
                &incoming_html,
            ),
        ] {
            let link = AttentionLinkWire {
                label: "Open".into(),
                anchor: anchor.clone(),
                screen: AttentionScreenWire::Topic,
            };
            for place in [
                crate::attention::LinkPlace::Home,
                crate::attention::LinkPlace::Area(crate::workspace_nav::Area::Overview),
                crate::attention::LinkPlace::Area(crate::workspace_nav::Area::Impact),
            ] {
                let href = crate::attention::link_href(place, topic, &link);
                assert!(!href.contains(&request_id.to_string()), "{href}");
                let fragment = href.split_once('#').expect("a fragment").1;
                assert!(
                    html.contains(&format!("id=\"{fragment}\"")),
                    "{anchor} place={place:?}: {href}\n{html}"
                );
            }
        }
    }

    // ── A completion is scoped to the form that completed ──

    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Scenario {
        ComposerOfAnotherTurn,
        ComposerOfTheTurn,
        AnswerWhileDeclineOpen,
        AnswerThenAnotherForm,
        AnswerOfTheOpenRequest,
        DeclineWhileAnswerOpen,
        WithdrawalWhileAnswerOpen,
        WithdrawalOfTheOpenRequest,
        ReopenAfterClose,
        RequestWithdrawn,
        OtherRequestConfirming,
        RequestWithdrawnAway,
        ConfirmedWhileAway,
    }

    #[derive(Clone, PartialEq, Props)]
    struct CompletionProps {
        scenario: Scenario,
    }

    fn draft(n: u128) -> ExpertDraft {
        ExpertDraft {
            index: n as usize,
            turn_id: id(n).to_string(),
            question: "q".into(),
            reason: "r".into(),
            prefilled: false,
        }
    }

    fn run(expert: ExpertState, scenario: Scenario) {
        let (mut composing, mut previewing, mut confirming) =
            (expert.composing, expert.previewing, expert.confirming);
        match scenario {
            Scenario::ComposerOfAnotherTurn | Scenario::ComposerOfTheTurn => {
                composing.set(Some(draft(2)));
                previewing.set(true);
                let key = if scenario == Scenario::ComposerOfTheTurn {
                    id(2)
                } else {
                    id(1)
                };
                request_confirmed(
                    expert.composing,
                    expert.previewing,
                    expert.notice,
                    expert.revision,
                    true,
                    key,
                    id(77),
                );
            }
            Scenario::AnswerWhileDeclineOpen | Scenario::AnswerThenAnotherForm => {
                expert.show(id(1), IncomingForm::Answer);
                expert.show(id(2), IncomingForm::Decline);
                answer_confirmed(
                    expert.incoming_open,
                    expert.answer_preview,
                    expert.incoming_outcome,
                    true,
                    id(1),
                );
                if scenario == Scenario::AnswerThenAnotherForm {
                    expert.show(id(3), IncomingForm::Answer);
                }
            }
            Scenario::AnswerOfTheOpenRequest => {
                expert.show(id(1), IncomingForm::Answer);
                answer_confirmed(
                    expert.incoming_open,
                    expert.answer_preview,
                    expert.incoming_outcome,
                    true,
                    id(1),
                );
            }
            Scenario::DeclineWhileAnswerOpen => {
                expert.show(id(1), IncomingForm::Decline);
                expert.show(id(2), IncomingForm::Answer);
                decline_confirmed(expert.incoming_open, expert.incoming_outcome, true, id(1));
            }
            Scenario::WithdrawalWhileAnswerOpen | Scenario::WithdrawalOfTheOpenRequest => {
                expert.show(id(1), IncomingForm::WithdrawAnswer);
                if scenario == Scenario::WithdrawalWhileAnswerOpen {
                    expert.show(id(2), IncomingForm::Answer);
                }
                answer_withdrawn(
                    expert.incoming_open,
                    expert.incoming_outcome,
                    expert.revision,
                    expert.incoming_landing,
                    true,
                    id(1),
                );
            }
            Scenario::ReopenAfterClose => {
                expert.show(id(1), IncomingForm::Answer);
                // The region's own `Close` closes it without telling the frame.
                let mut region = expert.forms.answer.slot(id(1)).on_demand;
                region.write().closed();
                expert.show(id(1), IncomingForm::Answer);
            }
            Scenario::RequestWithdrawn | Scenario::RequestWithdrawnAway => {
                confirming.set(Some(id(1)));
                if scenario == Scenario::RequestWithdrawnAway {
                    let mut landing = expert.sent_landing;
                    landing.write().left();
                }
                request_withdrawn(
                    expert.confirming,
                    expert.notice,
                    expert.revision,
                    expert.sent_landing,
                    scenario != Scenario::RequestWithdrawnAway,
                    id(1),
                );
            }
            Scenario::OtherRequestConfirming => {
                confirming.set(Some(id(2)));
                request_withdrawn(
                    expert.confirming,
                    expert.notice,
                    expert.revision,
                    expert.sent_landing,
                    true,
                    id(1),
                );
            }
            Scenario::ConfirmedWhileAway => {
                // Every record is confirmed while no screen of its sentence
                // is here: each lands (the lists read again), none is told.
                request_confirmed(
                    expert.composing,
                    expert.previewing,
                    expert.notice,
                    expert.revision,
                    false,
                    id(1),
                    id(77),
                );
                answer_confirmed(
                    expert.incoming_open,
                    expert.answer_preview,
                    expert.incoming_outcome,
                    false,
                    id(1),
                );
                decline_confirmed(expert.incoming_open, expert.incoming_outcome, false, id(2));
                answer_withdrawn(
                    expert.incoming_open,
                    expert.incoming_outcome,
                    expert.revision,
                    expert.incoming_landing,
                    false,
                    id(3),
                );
                request_withdrawn(
                    expert.confirming,
                    expert.notice,
                    expert.revision,
                    expert.sent_landing,
                    false,
                    id(4),
                );
            }
        }
    }

    #[component]
    fn CompletionHarness(props: CompletionProps) -> Element {
        let frame = crate::test_support::provide_frame(&fixtures::topic_data(vec![]));
        let expert = frame.expert;
        use_hook(|| run(expert, props.scenario));
        let open = |request: u128| {
            (
                expert.forms.answer.slot(id(request)).on_demand.read().open,
                expert.forms.decline.slot(id(request)).on_demand.read().open,
            )
        };
        let ((a1, d1), (a2, d2), (a3, _)) = (open(1), open(2), open(3));
        let text = format!(
            "composing={:?} previewing={} notice={:?} revision={} open={:?} a1={a1} d1={d1} a2={a2} d2={d2} a3={a3} outcome={:?} confirming={:?} sent_focus={:?} incoming_focus={:?}",
            expert.composing.read().as_ref().map(|draft| draft.index),
            (expert.previewing)(),
            (expert.notice)(),
            (expert.revision)(),
            (expert.incoming_open)().map(|(key, form)| (key.as_u128(), form)),
            (expert.incoming_outcome)(),
            (expert.confirming)(),
            expert.sent_landing.read().focus_pending,
            expert.incoming_landing.read().focus_pending,
        );
        rsx! { p { "{text}" } }
    }

    fn completed(scenario: Scenario) -> String {
        render(CompletionHarness, CompletionProps { scenario })
    }

    #[test]
    fn a_confirmed_request_closes_only_its_own_composer() {
        // Turn 2's composer is open, with its preview, when turn 1's request
        // is confirmed: it stays; the notice and the lists' read are the request's.
        let other = completed(Scenario::ComposerOfAnotherTurn);
        assert!(
            other.contains("composing=Some(2) previewing=true"),
            "{other}"
        );
        assert!(
            other.contains(&format!(
                "notice={:?} revision=1",
                Some(SentNotice::Sent(id(77)))
            )),
            "{other}"
        );
        // Positive control: the composer of the confirmed request closes.
        let own = completed(Scenario::ComposerOfTheTurn);
        assert!(own.contains("composing=None previewing=false"), "{own}");
    }

    #[test]
    fn a_record_confirmed_while_the_screen_is_away_lands_but_is_not_told() {
        let away = completed(Scenario::ConfirmedWhileAway);
        assert!(away.contains("notice=None"), "{away}");
        assert!(away.contains("outcome=None"), "{away}");
        // The records themselves landed: the lists read again for each.
        assert!(away.contains("revision=3"), "{away}");
        // Positive control: the same confirmations on the screen are told.
        let here = completed(Scenario::ComposerOfTheTurn);
        assert!(
            here.contains(&format!("notice={:?}", Some(SentNotice::Sent(id(77))))),
            "{here}"
        );
    }

    fn header(topic_version: u64) -> crate::context_header::HeaderFacts {
        crate::context_header::HeaderFacts {
            topic_id: id(901).to_string(),
            purpose: "Purpose".into(),
            purpose_version: 1,
            topic_version,
            purpose_change: None,
            freshness: crate::context_header::Freshness::Current,
        }
    }

    #[derive(Clone, Copy)]
    struct LifetimeProbe {
        shown: Signal<bool>,
        panel: Signal<bool>,
        facts: Signal<Option<crate::context_header::HeaderFacts>>,
        expert: Signal<Option<ExpertState>>,
    }

    /// Both lists' sentences as the frame draws them: the owner's inside the
    /// panel (open or closed), the recipient's on its screen (shown, then
    /// taken away), with the header at `facts`.
    #[component]
    fn LifetimeHarness() -> Element {
        let probe = use_context::<LifetimeProbe>();
        use_context_provider(move || crate::context_header::TopicContext {
            facts: probe.facts,
            view: Signal::new(crate::context_header::ContentView::Exploration),
            read_again: Signal::new(0),
            assistant: probe.panel,
        });
        let frame = crate::test_support::provide_frame(&fixtures::topic_data(vec![]));
        use_hook(|| {
            let mut held = probe.expert;
            held.set(Some(frame.expert));
        });
        rsx! {
            if (probe.shown)() {
                SentNoticeScope {}
                IncomingOutcomeScope {}
                SentRequestsSection {
                    session_id: id(900).to_string(),
                    requests: vec![sent(1, ExpertRequestStatusWire::Pending)],
                }
                IncomingExpertRequestSection {
                    topic_id: id(901).to_string(),
                    requests: vec![incoming(1, None)],
                    failed: false,
                    onretry: move |_: ()| {},
                }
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

    fn lifetime() -> (VirtualDom, LifetimeProbe, ExpertState) {
        let mut dom = VirtualDom::new(LifetimeHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || LifetimeProbe {
            shown: Signal::new(true),
            panel: Signal::new(true),
            facts: Signal::new(Some(header(4))),
            expert: Signal::new(None),
        });
        dom.provide_root_context(probe);
        crate::test_support::provide_frame_roots(&mut dom);
        dom.rebuild_in_place();
        settle(&mut dom);
        let expert = dom
            .in_runtime(|| (probe.expert)())
            .expect("the harness set the state");
        (dom, probe, expert)
    }

    /// The sentences of a send and of an answer, and a failure line of each
    /// list, as the frame holds them.
    fn said(dom: &mut VirtualDom, expert: ExpertState) {
        dom.in_runtime(|| {
            let mut notice = expert.notice;
            notice.set(Some(SentNotice::Sent(id(1))));
            let mut outcome = expert.incoming_outcome;
            outcome.set(Some(IncomingOutcome::Answered(id(1))));
            let mut sent_problem = expert.sent_problem;
            sent_problem.set(Some(Msg::SentFailed));
            let mut incoming_problem = expert.incoming_problem;
            incoming_problem.set(Some(Msg::AnswerNotWithdrawn));
        });
        settle(dom);
    }

    const SENT_STATUS: &str = "id=\"sent-expert-requests-status\"";
    const INCOMING_STATUS: &str = "id=\"incoming-expert-requests-status\"";
    const SENT_PROBLEM: &str = "id=\"sent-expert-requests-problem\"";
    const INCOMING_PROBLEM: &str = "id=\"incoming-expert-requests-problem\"";

    #[test]
    fn a_success_sentence_is_gone_after_leaving_and_returning_but_a_failure_stays() {
        let (mut dom, probe, expert) = lifetime();
        said(&mut dom, expert);
        let html = dioxus_ssr::render(&dom);
        for line in [SENT_STATUS, INCOMING_STATUS, SENT_PROBLEM, INCOMING_PROBLEM] {
            assert!(html.contains(line), "{line}\n{html}");
        }
        // Leave the screen: the sentences end; the failure lines are not success.
        dom.in_runtime(|| {
            let mut shown = probe.shown;
            shown.set(false);
        });
        settle(&mut dom);
        dom.in_runtime(|| {
            assert_eq!((expert.notice)(), None);
            assert_eq!((expert.incoming_outcome)(), None);
            assert_eq!((expert.sent_problem)(), Some(Msg::SentFailed));
            assert_eq!((expert.incoming_problem)(), Some(Msg::AnswerNotWithdrawn));
            assert_eq!(
                ((expert.sent_shown)(), (expert.incoming_shown)()),
                (false, false)
            );
        });
        // A record confirmed while away lands but is not told.
        dom.in_runtime(|| {
            request_confirmed(
                expert.composing,
                expert.previewing,
                expert.notice,
                expert.revision,
                *expert.sent_shown.peek(),
                id(1),
                id(1),
            );
            answer_confirmed(
                expert.incoming_open,
                expert.answer_preview,
                expert.incoming_outcome,
                *expert.incoming_shown.peek(),
                id(1),
            );
        });
        // Return: nothing of the sentences is drawn; the failures still are.
        dom.in_runtime(|| {
            let mut shown = probe.shown;
            shown.set(true);
        });
        settle(&mut dom);
        let back = dioxus_ssr::render(&dom);
        assert!(!back.contains(SENT_STATUS), "{back}");
        assert!(!back.contains(INCOMING_STATUS), "{back}");
        assert!(back.contains(SENT_PROBLEM), "{back}");
        assert!(back.contains(INCOMING_PROBLEM), "{back}");
        // Positive control: confirmed now, with the screen here, it is told.
        dom.in_runtime(|| {
            request_confirmed(
                expert.composing,
                expert.previewing,
                expert.notice,
                expert.revision,
                *expert.sent_shown.peek(),
                id(1),
                id(1),
            );
        });
        settle(&mut dom);
        assert!(dioxus_ssr::render(&dom).contains(SENT_STATUS));
    }

    #[test]
    fn closing_the_panel_ends_the_owners_sentence_only() {
        let (mut dom, probe, expert) = lifetime();
        said(&mut dom, expert);
        dom.in_runtime(|| {
            let mut panel = probe.panel;
            panel.set(false);
        });
        settle(&mut dom);
        dom.in_runtime(|| {
            assert_eq!((expert.notice)(), None);
            assert!(!*expert.sent_shown.peek());
            // The recipient's screen is not the panel: its sentence stays.
            assert_eq!(
                (expert.incoming_outcome)(),
                Some(IncomingOutcome::Answered(id(1)))
            );
            assert_eq!((expert.sent_problem)(), Some(Msg::SentFailed));
        });
        // Opened again: the owner's sentence does not come back.
        dom.in_runtime(|| {
            let mut panel = probe.panel;
            panel.set(true);
        });
        settle(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(!html.contains(SENT_STATUS), "{html}");
        assert!(html.contains(INCOMING_STATUS), "{html}");
    }

    #[test]
    fn a_route_change_with_the_panel_open_ends_the_owners_sentence() {
        let (mut dom, _, expert) = lifetime();
        said(&mut dom, expert);
        let before = dom.in_runtime(|| *expert.departures.peek());
        dom.in_runtime(|| expert.screen_left());
        settle(&mut dom);
        dom.in_runtime(|| {
            assert_eq!((expert.notice)(), None);
            assert_eq!(*expert.departures.peek(), before + 1);
            // The panel is still open; the failure line is not success.
            assert!(*expert.sent_shown.peek());
            assert_eq!((expert.sent_problem)(), Some(Msg::SentFailed));
            // A form that was sending when the member left: its confirmation
            // is marked once and told no sentence.
            let mut departed = expert.departed;
            departed.set(vec![id(1)]);
            assert!(sent_before_leaving(expert.departed, id(1)));
            assert!(!sent_before_leaving(expert.departed, id(1)));
            // Positive control: a request confirmed after the move is told.
            request_confirmed(
                expert.composing,
                expert.previewing,
                expert.notice,
                expert.revision,
                *expert.sent_shown.peek() && !sent_before_leaving(expert.departed, id(1)),
                id(1),
                id(1),
            );
            assert_eq!((expert.notice)(), Some(SentNotice::Sent(id(1))));
        });
    }

    #[test]
    fn a_follow_up_change_ends_the_sentence_of_the_list() {
        let (mut dom, _, expert) = lifetime();
        said(&mut dom, expert);
        dom.in_scope(ScopeId::ROOT, || {
            // The recipient opens a form: the next change on that surface.
            expert.show(id(1), IncomingForm::Decline);
        });
        settle(&mut dom);
        dom.in_runtime(|| {
            assert_eq!((expert.incoming_outcome)(), None);
        });
    }

    #[test]
    fn a_sentence_ends_once_the_topic_moves_past_the_version_it_was_first_said_at() {
        let (mut dom, probe, expert) = lifetime();
        said(&mut dom, expert);
        let set_header = |dom: &mut VirtualDom, version: u64| {
            dom.in_runtime(|| {
                let mut facts = probe.facts;
                facts.set(Some(header(version)));
            });
            settle(dom);
        };
        // At the version it was said at (and the topic not read yet) it stays.
        assert!(dioxus_ssr::render(&dom).contains(SENT_STATUS));
        // Another member's change raises the topic version: both end.
        set_header(&mut dom, 5);
        let moved = dioxus_ssr::render(&dom);
        assert!(!moved.contains(SENT_STATUS), "{moved}");
        assert!(!moved.contains(INCOMING_STATUS), "{moved}");
        // The failure lines have no version: they stay.
        assert!(moved.contains(SENT_PROBLEM), "{moved}");
        assert!(moved.contains(INCOMING_PROBLEM), "{moved}");
        // Positive control: a sentence said now is taken at version 5.
        dom.in_runtime(|| {
            let mut notice = expert.notice;
            notice.set(Some(SentNotice::Withdrawn));
        });
        settle(&mut dom);
        assert!(dioxus_ssr::render(&dom).contains(SENT_STATUS));
    }

    #[test]
    fn a_confirmed_response_leaves_another_requests_open_form_open() {
        // An answer is confirmed while the "cannot answer" form of another
        // request is open: that one stays, and the one-open-form rule holds.
        let answer = completed(Scenario::AnswerWhileDeclineOpen);
        assert!(answer.contains("open=Some((2, Decline))"), "{answer}");
        assert!(
            answer.contains("a1=false d1=false a2=false d2=true"),
            "{answer}"
        );
        assert!(
            answer.contains(&format!(
                "outcome={:?}",
                Some(IncomingOutcome::Answered(id(1)))
            )),
            "{answer}"
        );
        let next = completed(Scenario::AnswerThenAnotherForm);
        assert!(next.contains("open=Some((3, Answer))"), "{next}");
        assert!(next.contains("a2=false d2=false a3=true"), "{next}");
        // The same for a confirmed "cannot answer" and a confirmed withdrawal.
        let decline = completed(Scenario::DeclineWhileAnswerOpen);
        assert!(decline.contains("open=Some((2, Answer))"), "{decline}");
        assert!(decline.contains("a2=true"), "{decline}");
        let withdrawn = completed(Scenario::WithdrawalWhileAnswerOpen);
        assert!(withdrawn.contains("open=Some((2, Answer))"), "{withdrawn}");
        assert!(withdrawn.contains("a2=true"), "{withdrawn}");
        // Positive controls: the request's own open form closes.
        assert!(completed(Scenario::AnswerOfTheOpenRequest).contains("open=None"));
        assert!(completed(Scenario::WithdrawalOfTheOpenRequest).contains("open=None"));
    }

    #[test]
    fn a_confirmed_withdrawal_ends_only_its_own_confirmation() {
        let own = completed(Scenario::RequestWithdrawn);
        assert!(own.contains("confirming=None"), "{own}");
        let other = completed(Scenario::OtherRequestConfirming);
        assert!(
            other.contains(&format!("confirming={:?}", Some(id(2)))),
            "{other}"
        );
    }

    #[test]
    fn a_closed_response_form_opens_again_from_its_opener() {
        // After the region's own `Close` the frame still named the form as the
        // open one, and its opener did nothing.
        let html = completed(Scenario::ReopenAfterClose);
        assert!(html.contains("open=Some((1, Answer)) a1=true"), "{html}");
    }

    #[test]
    fn a_withdrawal_lands_the_focus_only_once_the_read_shows_it() {
        // Confirmed, the withdrawal waits for the read that shows it; the
        // request is on the screen with its old state until then.
        let waits = completed(Scenario::RequestWithdrawn);
        assert!(
            waits.contains(&format!(
                "sent_focus={:?}",
                Some(Landing::SentWithdrawn { id: id(1) })
            )),
            "{waits}"
        );
        let answer = completed(Scenario::WithdrawalOfTheOpenRequest);
        assert!(
            answer.contains(&format!(
                "incoming_focus={:?}",
                Some(Landing::IncomingWithdrawn { id: id(1) })
            )),
            "{answer}"
        );
        // The screen was left: its sentence is not told and no focus waits for it.
        let away = completed(Scenario::RequestWithdrawnAway);
        assert!(away.contains("sent_focus=None"), "{away}");
        assert!(away.contains("notice=None"), "{away}");
    }

    #[derive(Clone, PartialEq, Props)]
    struct UnconfirmedSendProps {
        unknown: bool,
        withdraw: bool,
    }

    /// A pending request whose "send now" lost its answer (a read has since
    /// made it pending), and the owner's next action on it.
    #[component]
    fn UnconfirmedSendHarness(props: UnconfirmedSendProps) -> Element {
        let frame = crate::test_support::provide_frame(&fixtures::topic_data(vec![]));
        let expert = frame.expert;
        use_hook(|| {
            if props.unknown {
                let mut retry = Retry::<SentAction>::new();
                retry.request = Some(SentAction::SendNow {
                    session_id: id(900).to_string(),
                    request_id: id(1).to_string(),
                    command_id: id(5),
                });
                retry.unknown = true;
                let mut actions = expert.sent_actions;
                actions.write().insert(id(1), retry);
            }
            if props.withdraw {
                expert.act_on_sent(id(1), &id(900).to_string(), true);
            }
        });
        rsx! {
            SentRequestsSection {
                session_id: id(900).to_string(),
                requests: vec![sent(1, ExpertRequestStatusWire::Pending)],
            }
        }
    }

    #[test]
    fn a_lost_send_is_confirmable_and_another_action_is_refused_aloud() {
        let anchor = record_anchor("sent-request", &id(1));
        let render_with = |unknown, withdraw| {
            render(
                UnconfirmedSendHarness,
                UnconfirmedSendProps { unknown, withdraw },
            )
        };
        // The request is pending, yet the unconfirmed send is still offered.
        let lost = render_with(true, false);
        assert!(lost.contains(&format!("id=\"{anchor}-send\"")), "{lost}");
        assert!(
            lost.contains(&format!("id=\"{anchor}-withdraw\"")),
            "{lost}"
        );
        // Positive control: with no unconfirmed send a pending request has none.
        let plain = render_with(false, false);
        assert!(!plain.contains(&format!("{anchor}-send")), "{plain}");
        // Withdrawing instead is not sent: the person is told to confirm first.
        let refused = render_with(true, true);
        assert!(
            refused.contains("The earlier submission is not confirmed yet."),
            "{refused}"
        );
        assert!(
            refused.contains("sent-expert-requests-problem"),
            "{refused}"
        );
        assert!(
            refused.contains(&format!("id=\"{anchor}-send\"")),
            "{refused}"
        );
        assert!(!plain.contains("sent-expert-requests-problem"), "{plain}");
    }

    #[derive(Clone, Copy)]
    struct HeldProbe {
        shown: Signal<bool>,
        expert: Signal<Option<ExpertState>>,
    }

    /// Both lists on the frame's state: shown, then taken away.
    #[component]
    fn HeldHarness() -> Element {
        let probe = use_context::<HeldProbe>();
        let frame = crate::test_support::provide_frame(&fixtures::topic_data(vec![]));
        use_hook(|| {
            let mut held = probe.expert;
            held.set(Some(frame.expert));
        });
        rsx! {
            if (probe.shown)() {
                SentRequestsSection {
                    session_id: id(900).to_string(),
                    requests: vec![sent(1, ExpertRequestStatusWire::Pending)],
                }
                IncomingExpertRequestSection {
                    topic_id: id(901).to_string(),
                    requests: vec![incoming(1, None)],
                    failed: false,
                    onretry: move |_: ()| {},
                }
            } else {
                p { "elsewhere" }
            }
        }
    }

    #[test]
    fn a_withdrawal_landing_ends_with_the_screen_that_holds_the_list() {
        let mut dom = VirtualDom::new(HeldHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || HeldProbe {
            shown: Signal::new(true),
            expert: Signal::new(None),
        });
        dom.provide_root_context(probe);
        crate::test_support::provide_frame_roots(&mut dom);
        dom.rebuild_in_place();
        let away = |dom: &mut VirtualDom| {
            dom.in_runtime(|| {
                let expert = (probe.expert)().expect("the harness set the state");
                let (sent, incoming) = (
                    expert.sent_landing.read().away,
                    expert.incoming_landing.read().away,
                );
                (sent, incoming)
            })
        };
        // Positive control: with both lists on the screen neither is away.
        assert_eq!(away(&mut dom), (false, false));
        // Leaving the screen ends the wait of both lists' landings: a
        // withdrawal confirmed from now on is told but not landed on.
        dom.in_runtime(|| {
            let mut shown = probe.shown;
            shown.set(false);
        });
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        assert_eq!(away(&mut dom), (true, true));
    }

    #[derive(Clone, PartialEq, Props)]
    struct CursorProps {
        steps: Vec<String>,
    }

    /// The frame's cursors as its reads deliver them, one after another.
    #[component]
    fn CursorHarness(props: CursorProps) -> Element {
        let frame = crate::test_support::provide_frame(&fixtures::topic_data(vec![]));
        let expert = frame.expert;
        let loaded = use_signal(|| None::<String>);
        let new = use_hook(|| {
            props
                .steps
                .iter()
                .map(|cursor| expert.frame_cursor(loaded, cursor))
                .collect::<Vec<_>>()
        });
        let text = format!("new={new:?} revision={}", (expert.revision)());
        rsx! { p { "{text}" } }
    }

    fn cursors(steps: &[&str]) -> String {
        render(
            CursorHarness,
            CursorProps {
                steps: steps.iter().map(|step| (*step).to_owned()).collect(),
            },
        )
    }

    #[test]
    fn a_new_frame_cursor_reads_both_lists_again() {
        // The first cursor of a topic is the lists' own first read; the same
        // cursor again reads nothing; every later cursor (the session resumed,
        // its limit changed, a request moved) reads both lists again.
        assert!(cursors(&["c1"]).contains("new=[true] revision=0"));
        assert!(cursors(&["c1", "c1"]).contains("new=[true, false] revision=0"));
        assert!(cursors(&["c1", "c2"]).contains("new=[true, true] revision=1"));
        assert!(cursors(&["c1", "c2", "c2", "c3"]).contains("revision=2"));
    }

    #[test]
    fn every_kept_expert_exchange_is_one_unconfirmed_step_each() {
        use crate::work_mode::Held;
        let step = Held {
            unsent: 0,
            unconfirmed: 1,
        };
        let two = Held {
            unsent: 0,
            unconfirmed: 2,
        };
        let mut sent = BTreeMap::new();
        let mut withdrawals = BTreeMap::new();
        assert_eq!(held_by_experts(&sent, &withdrawals), Held::default());
        let mut on_way = Retry::<SentAction>::new();
        let withdrawal = SentAction::Withdraw {
            session_id: "s".into(),
            request_id: "r".into(),
            command_id: Uuid::nil(),
        };
        let first = on_way.resubmit(0, withdrawal.clone());
        assert!(first.is_ok(), "sent");
        sent.insert(id(1), on_way);
        assert_eq!(held_by_experts(&sent, &withdrawals), step);
        let mut unknown = Retry::<ExpertExchangeCommandWire>::new();
        let _ = unknown.resubmit(
            0,
            ExpertExchangeCommandWire {
                topic_id: "t".into(),
                request_id: "r".into(),
                command_id: String::new(),
            },
        );
        unknown.failed(&crate::command::Failure::Unknown);
        withdrawals.insert(id(2), unknown);
        // Both lists held at once: one step per kept request.
        assert_eq!(held_by_experts(&sent, &withdrawals), two);
        // A definite refusal keeps nothing.
        let mut refused = Retry::<SentAction>::new();
        let _ = refused.resubmit(0, withdrawal);
        refused.failed(&crate::command::Failure::Rejected(
            crate::test_support::refusal(ideapot_wire::MessageCodeWire::Denied),
        ));
        let none = BTreeMap::new();
        assert_eq!(
            held_by_experts(&refused_as_map(refused), &none),
            Held::default()
        );
    }

    fn refused_as_map(retry: Retry<SentAction>) -> BTreeMap<Uuid, Retry<SentAction>> {
        let mut map = BTreeMap::new();
        map.insert(id(3), retry);
        map
    }

    // ── The live lists: one read on the wire ──────────────────────────────

    #[cfg(feature = "server")]
    use crate::live_updates::held_reads;

    #[cfg(feature = "server")]
    #[derive(Clone, Copy)]
    struct SentProbe {
        name: &'static str,
        session: Signal<u64>,
        revision: Signal<u64>,
        access: Signal<u64>,
        rows: Signal<Option<Rc<Vec<ExpertRequestWire>>>>,
        retry: Signal<Option<Callback<()>>>,
    }

    #[cfg(feature = "server")]
    #[derive(Clone, Copy)]
    struct IncomingProbe {
        revision: Signal<u64>,
        access: Signal<u64>,
        rows: Signal<Option<Rc<Vec<IncomingExpertRequestWire>>>>,
        retry: Signal<Option<Callback<()>>>,
    }

    /// The owner's list read as [`SentExpertRequests`] reads it (session
    /// 900 of topic 901), its requests held back.
    #[cfg(feature = "server")]
    #[component]
    fn SentListHarness() -> Element {
        let probe = use_context::<SentProbe>();
        let view = use_expert_list_read(
            id(901).to_string(),
            id(u128::from((probe.session)())).to_string(),
            probe.revision,
            probe.access,
            probe.rows,
            move |_session: String, minimum| {
                held_reads::read(probe.name, minimum, |number| {
                    let response = if number == 0 {
                        response(
                            ExpertResponseStateWire::Answered,
                            Some("Protected field notes"),
                            None,
                            true,
                        )
                    } else {
                        response(ExpertResponseStateWire::AnswerWithdrawn, None, None, false)
                    };
                    vec![answered(u128::try_from(number).unwrap(), response)]
                })
            },
        );
        use_hook(|| {
            let mut handed = probe.retry;
            handed.set(Some(view.retry));
        });
        rsx! {
            if let Some(answer) = view.rows.as_ref().and_then(|rows| rows[0].response.clone()) {
                SentResponseLines { anchor: "expert-answer", expert: "jimin", response: answer }
            }
        }
    }

    /// The recipient's list read as [`IncomingExpertRequests`] reads it
    /// (topic 901), its requests held back.
    #[cfg(feature = "server")]
    #[component]
    fn IncomingListHarness() -> Element {
        let probe = use_context::<IncomingProbe>();
        let view = use_expert_list_read(
            id(901).to_string(),
            id(901).to_string(),
            probe.revision,
            probe.access,
            probe.rows,
            |_topic: String, minimum| {
                held_reads::read("incoming", minimum, |number| {
                    vec![incoming(u128::try_from(number).unwrap(), None)]
                })
            },
        );
        use_hook(|| {
            let mut handed = probe.retry;
            handed.set(Some(view.retry));
        });
        rsx! {}
    }

    /// A page of one expert list (`name`): while its request is on the wire,
    /// live changes, a confirmed change (`revision`) and Read again
    /// (`restart`) send nothing; its answer is superseded and not applied
    /// (`shown` reads the row the list shows); exactly one request
    /// follows, with the newest minimum, and its answer is applied.
    #[cfg(feature = "server")]
    async fn an_expert_list_keeps_one_read_on_the_wire(
        dom: &mut VirtualDom,
        live: crate::live_updates::LiveState,
        name: &'static str,
        revision: Signal<u64>,
        restart: Signal<Option<Callback<()>>>,
        shown: impl Fn() -> Option<String>,
    ) {
        let c = |cursor: &str| Some(cursor.to_owned());
        held_reads::drive(dom).await;
        assert_eq!(held_reads::sent(name), [None]);
        held_reads::notify(dom, live, ChangeKind::ExpertRequest, id(901), "c1");
        held_reads::drive(dom).await;
        held_reads::notify(dom, live, ChangeKind::Topic, id(901), "c2");
        held_reads::drive(dom).await;
        dom.in_runtime(|| {
            let mut revision = revision;
            revision += 1;
        });
        held_reads::drive(dom).await;
        dom.in_runtime(|| {
            restart
                .peek()
                .expect("the harness hands over Read again")
                .call(())
        });
        held_reads::drive(dom).await;
        assert_eq!(held_reads::sent(name).len(), 1);
        held_reads::answer(name);
        held_reads::drive(dom).await;
        assert_eq!(held_reads::sent(name), [None, c("c2")]);
        assert_eq!(dom.in_runtime(&shown), None);
        held_reads::answer(name);
        held_reads::drive(dom).await;
        assert_eq!(held_reads::sent(name).len(), 2);
        assert_eq!(dom.in_runtime(shown), c(&id(1).to_string()));
        assert_eq!(dom.in_runtime(|| live.applied.peek().clone()), c("r1"));
    }

    #[cfg(feature = "server")]
    fn sent_list_harness(
        name: &'static str,
    ) -> (VirtualDom, SentProbe, crate::live_updates::LiveState) {
        let mut dom = VirtualDom::new(SentListHarness);
        dom.provide_root_context(ideapot_wire::UiLocale::En);
        let probe = dom.in_scope(ScopeId::ROOT, || SentProbe {
            name,
            session: Signal::new(900),
            revision: Signal::new(0),
            access: Signal::new(0),
            rows: Signal::new(None),
            retry: Signal::new(None),
        });
        dom.provide_root_context(probe);
        let live = dom.in_scope(ScopeId::ROOT, held_reads::live_state);
        dom.provide_root_context(live);
        dom.rebuild_in_place();
        (dom, probe, live)
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn sent_requests_keep_one_read_on_the_wire() {
        let (mut dom, probe, live) = sent_list_harness("sent");
        an_expert_list_keeps_one_read_on_the_wire(
            &mut dom,
            live,
            "sent",
            probe.revision,
            probe.retry,
            || {
                probe
                    .rows
                    .peek()
                    .as_ref()
                    .map(|rows| rows[0].request_id.clone())
            },
        )
        .await;
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn incoming_requests_keep_one_read_on_the_wire() {
        let mut dom = VirtualDom::new(IncomingListHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || IncomingProbe {
            revision: Signal::new(0),
            access: Signal::new(0),
            rows: Signal::new(None),
            retry: Signal::new(None),
        });
        dom.provide_root_context(probe);
        let live = dom.in_scope(ScopeId::ROOT, held_reads::live_state);
        dom.provide_root_context(live);
        dom.rebuild_in_place();
        an_expert_list_keeps_one_read_on_the_wire(
            &mut dom,
            live,
            "incoming",
            probe.revision,
            probe.retry,
            || {
                probe
                    .rows
                    .peek()
                    .as_ref()
                    .map(|rows| rows[0].request_id.clone())
            },
        )
        .await;
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn a_withdrawn_answer_disappears_while_expert_notifications_continue() {
        let name = "expert answer withdrawal";
        let (mut dom, probe, live) = sent_list_harness(name);
        let notify = |dom: &mut VirtualDom, cursor: &str| {
            held_reads::notify(dom, live, ChangeKind::ExpertRequest, id(901), cursor);
        };
        held_reads::drive(&mut dom).await;
        held_reads::answer(name);
        held_reads::drive(&mut dom).await;
        assert!(dioxus_ssr::render(&dom).contains("Protected field notes"));

        notify(&mut dom, "c1");
        held_reads::drive(&mut dom).await;
        notify(&mut dom, "c2");
        held_reads::drive(&mut dom).await;
        assert_eq!(held_reads::on_the_wire(name), 1);
        held_reads::answer(name);
        held_reads::drive(&mut dom).await;
        for cursor in ["c3", "c4"] {
            notify(&mut dom, cursor);
            held_reads::drive(&mut dom).await;
            let html = dioxus_ssr::render(&dom);
            assert!(!html.contains("Protected field notes"), "{html}");
            assert!(html.contains("Answer withdrawn by jimin."), "{html}");
            assert_eq!(held_reads::on_the_wire(name), 1);
            held_reads::answer(name);
            held_reads::drive(&mut dom).await;
        }
        assert_eq!(
            held_reads::sent(name),
            [
                None,
                Some("c1".into()),
                Some("c2".into()),
                Some("c3".into()),
                Some("c4".into())
            ]
        );

        // An answer queued before a reset must not reappear. A session
        // change also invalidates a held answer even within one live epoch.
        held_reads::reset(&mut dom, live);
        held_reads::drive(&mut dom).await;
        assert!(!dioxus_ssr::render(&dom).contains("Answer withdrawn"));
        held_reads::answer(name);
        held_reads::drive(&mut dom).await;
        assert!(dom.in_runtime(|| probe.rows.peek().is_none()));
        dom.in_runtime(|| {
            let mut session = probe.session;
            session.set(905);
        });
        held_reads::drive(&mut dom).await;
        held_reads::answer(name);
        held_reads::drive(&mut dom).await;
        assert!(dom.in_runtime(|| probe.rows.peek().is_none()));
        assert_eq!(held_reads::on_the_wire(name), 1);
        held_reads::answer(name);
        held_reads::drive(&mut dom).await;
        assert!(dioxus_ssr::render(&dom).contains("Answer withdrawn by jimin."));
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn a_same_scope_expert_refusal_survives_retries_and_a_transient_failure() {
        let name = "expert refusal while retrying";
        let (mut dom, probe, live) = sent_list_harness(name);
        held_reads::drive(&mut dom).await;
        held_reads::answer(name);
        held_reads::drive(&mut dom).await;
        assert!(dioxus_ssr::render(&dom).contains("Protected field notes"));

        held_reads::notify(&mut dom, live, ChangeKind::ExpertRequest, id(901), "c1");
        held_reads::drive(&mut dom).await;
        for _ in 0..4 {
            dom.in_runtime(|| probe.retry.peek().expect("Read again").call(()));
            held_reads::drive(&mut dom).await;
            assert_eq!(held_reads::sent(name).len(), 2);
        }
        held_reads::fail(name, ideapot_wire::MessageCodeWire::TopicUnavailable);
        held_reads::drive(&mut dom).await;
        assert_eq!(
            held_reads::sent(name),
            [None, Some("c1".into()), Some("c1".into())]
        );
        assert!(dom.in_runtime(|| probe.rows.peek().is_none()));
        assert!(!dioxus_ssr::render(&dom).contains("Protected field notes"));
        held_reads::fail(name, ideapot_wire::MessageCodeWire::Unavailable);
        held_reads::drive(&mut dom).await;
        assert!(dom.in_runtime(|| probe.rows.peek().is_none()));
        assert!(!dioxus_ssr::render(&dom).contains("Protected field notes"));
    }
}
