//! What the four screens of one topic (overview, evidence and claims,
//! understanding and stance, decision) share. The `TopicFrame` layout in
//! `routes` reads the topic once and owns the workbench read, the private AI
//! session and the sharing selection; moving between areas never reads them
//! again and keeps the person's drafts, content view and selections.

use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::workbench::TopicWorkbenchWire;
use ideapot_wire::AiSessionWire;

use crate::context_header::TopicContext;
use crate::controls::{ActionControl, ActionKind, FeedbackMessage, Tone};
use crate::form::{use_form_store, FormStore};
use crate::i18n::{use_text, Msg};
use crate::objection_forms::{MaintainSpec, RaiseSpec, ResolveSpec};
use crate::refusal::{topic_read_refusal, Refusal};
use crate::relation_form::RelateSpec;
use crate::review_form::ReviewSpec;
use crate::topic_forms::{ProposeSpec, PurposeSpec, ReviseInvariantSpec};

/// A request for a record of the topic (an AI answer's link, the official
/// view's way to exploration). Every request is its own: asking for the same
/// record twice is two requests, each consumed once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetailRequest {
    pub id: u64,
    pub target: String,
}

impl DetailRequest {
    pub fn new(target: impl Into<String>) -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Self {
            id: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            target: target.into(),
        }
    }
}

/// One applied read of the workbench.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WorkbenchSnapshot {
    /// The request a link made when this read started.
    pub(crate) requested: Option<DetailRequest>,
    /// Shared, so the area's parts take it without copying the read.
    pub(crate) data: Rc<TopicWorkbenchWire>,
    pub(crate) cursor: String,
    /// The reload generation the read was made under; forms discard a
    /// rejected draft when it changes.
    pub(crate) reload: u64,
}

/// One refusal for the whole frame. A coded refusal of EITHER read (the
/// topic or the workbench) latches it; while latched nothing protected is
/// shown, whatever either resource still holds. It lifts only when both reads
/// have produced a successful result from a run that started after the
/// refusal, so a cached pre-refusal result can never bring the frame back.
#[derive(Default, Debug, Clone, PartialEq)]
pub(crate) struct FrameLatch {
    topic_started: u64,
    topic_ok: u64,
    wb_started: u64,
    wb_ok: u64,
    refusal: Option<Refusal>,
    topic_need: u64,
    wb_need: u64,
}

impl FrameLatch {
    pub(crate) fn start_topic(&mut self) -> u64 {
        self.topic_started += 1;
        self.topic_started
    }
    pub(crate) fn start_workbench(&mut self) -> u64 {
        self.wb_started += 1;
        self.wb_started
    }
    pub(crate) fn topic_done(&mut self, run: u64, ok: bool) {
        if ok {
            self.topic_ok = self.topic_ok.max(run);
        }
    }
    pub(crate) fn workbench_done(&mut self, run: u64, ok: bool) {
        if ok {
            self.wb_ok = self.wb_ok.max(run);
        }
    }
    /// A coded refusal was seen: results of runs started so far cannot lift it.
    pub(crate) fn refuse(&mut self, refusal: Refusal) {
        self.refusal = Some(refusal);
        self.topic_need = self.topic_started;
        self.wb_need = self.wb_started;
    }
    /// The refusal in force, if it has not been lifted by fresh reads of both.
    pub(crate) fn in_force(&self) -> Option<Refusal> {
        self.refusal
            .filter(|_| !(self.topic_ok > self.topic_need && self.wb_ok > self.wb_need))
    }
}

pub(crate) type WorkbenchResult = Result<Rc<WorkbenchSnapshot>, ServerFnError>;

/// What the frame keeps of its workbench reads: the last applied read (it
/// stays on screen through a transient failure) and the coded refusal, which
/// is sticky. A confirmed refusal drops the retained read and no later
/// transient failure brings it back; only a fresh successful read ends it.
#[derive(Default, Clone, PartialEq)]
pub(crate) struct ReadState {
    pub(crate) last: Option<Rc<WorkbenchSnapshot>>,
    pub(crate) refusal: Option<Refusal>,
}

impl ReadState {
    /// Takes in a finished read.
    pub(crate) fn apply(&mut self, result: &WorkbenchResult) {
        match result {
            Ok(snapshot) => {
                self.last = Some(snapshot.clone());
                self.refusal = None;
            }
            Err(error) => {
                if let Some(refusal) = topic_read_refusal(error) {
                    self.last = None;
                    self.refusal = Some(refusal);
                }
            }
        }
    }

    /// The read to show given the latest result.
    pub(crate) fn view(&self, latest: Option<&WorkbenchResult>) -> Option<Rc<WorkbenchSnapshot>> {
        match latest {
            Some(Ok(snapshot)) => Some(snapshot.clone()),
            Some(Err(error)) if topic_read_refusal(error).is_some() => None,
            _ if self.refusal.is_some() => None,
            _ => self.last.clone(),
        }
    }

    /// The refusal in force: the latest result's, else the sticky one (unless
    /// the latest result is a fresh success).
    pub(crate) fn refusal_in_force(&self, latest: Option<&WorkbenchResult>) -> Option<Refusal> {
        match latest {
            Some(Ok(_)) => None,
            Some(Err(error)) => topic_read_refusal(error).or(self.refusal),
            None => self.refusal,
        }
    }

    /// Drops the retained read: a refusal elsewhere in the frame.
    pub(crate) fn purge(&mut self, refusal: Refusal) {
        self.last = None;
        self.refusal = Some(refusal);
    }
}

/// The frame's workbench read: the latest result and what the frame keeps.
#[derive(Clone, Copy)]
pub(crate) struct WorkbenchRead {
    pub(crate) resource: Resource<WorkbenchResult>,
    pub(crate) state: Signal<ReadState>,
    pub(crate) latch: Signal<FrameLatch>,
}

impl WorkbenchRead {
    /// The newest applied read, never one that a refusal has dropped.
    pub(crate) fn snapshot(&self) -> Option<Rc<WorkbenchSnapshot>> {
        if self.latch.read().in_force().is_some() {
            return None;
        }
        self.state
            .read()
            .view(self.resource.read_unchecked().as_ref())
    }

    /// The refusal in force, if any (this read's own or the frame's).
    pub(crate) fn refusal(&self) -> Option<Refusal> {
        self.latch.read().in_force().or_else(|| {
            self.state
                .read()
                .refusal_in_force(self.resource.read_unchecked().as_ref())
        })
    }

    /// The refusal the latest result of this read carries, if any.
    pub(crate) fn latest_refusal(&self) -> Option<Refusal> {
        match &*self.resource.read_unchecked() {
            Some(Err(error)) => topic_read_refusal(error),
            _ => None,
        }
    }

    /// Whether the latest read failed (refused or not).
    pub(crate) fn failed(&self) -> bool {
        matches!(&*self.resource.read_unchecked(), Some(Err(_)))
    }

    /// Whether a read is under way.
    pub(crate) fn updating(&self) -> bool {
        !self.resource.finished()
    }
}

/// The frame's states of the S-02 authoring forms, one store per kind of form
/// (see [`crate::form::FormStore`]): drafts, problems, status lines, retained
/// requests and the open or closed state outlive a move between the topic's
/// screens, and a coded refusal of the topic clears them all.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct WorkbenchForms {
    pub(crate) review: FormStore<ReviewSpec>,
    pub(crate) raise: FormStore<RaiseSpec>,
    pub(crate) maintain: FormStore<MaintainSpec>,
    pub(crate) resolve: FormStore<ResolveSpec>,
    pub(crate) purpose: FormStore<PurposeSpec>,
    pub(crate) propose: FormStore<ProposeSpec>,
    pub(crate) revise_invariant: FormStore<ReviseInvariantSpec>,
    pub(crate) relate: FormStore<RelateSpec>,
}

/// The stores of the S-02 authoring forms, created once per topic by the
/// topic frame.
pub(crate) fn use_workbench_forms(workbench_revision: Signal<u64>) -> WorkbenchForms {
    WorkbenchForms {
        review: use_form_store(workbench_revision),
        raise: use_form_store(workbench_revision),
        maintain: use_form_store(workbench_revision),
        resolve: use_form_store(workbench_revision),
        purpose: use_form_store(workbench_revision),
        propose: use_form_store(workbench_revision),
        revise_invariant: use_form_store(workbench_revision),
        relate: use_form_store(workbench_revision),
    }
}

impl WorkbenchForms {
    /// An explicit read again, seen by the frame whether or not a screen
    /// shows the forms.
    pub(crate) fn observe_reload(self, generation: u64) {
        self.review.observe_reload(generation);
        self.raise.observe_reload(generation);
        self.maintain.observe_reload(generation);
        self.resolve.observe_reload(generation);
        self.purpose.observe_reload(generation);
        self.propose.observe_reload(generation);
        self.revise_invariant.observe_reload(generation);
        self.relate.observe_reload(generation);
    }

    /// What a coded refusal of the topic does: nothing protected stays. A
    /// request still in flight belongs to the generation before, and its late
    /// answer settles nothing.
    pub(crate) fn reset(self) {
        self.review.reset();
        self.raise.reset();
        self.maintain.reset();
        self.resolve.reset();
        self.purpose.reset();
        self.propose.reset();
        self.revise_invariant.reset();
        self.relate.reset();
    }
}

/// Everything an area screen reads from its frame.
#[derive(Clone)]
pub(crate) struct TopicFrameState {
    /// The anchor a link outside the page's own records asked for
    /// (AI answers, the official view): the frame moves to the area that shows
    /// it, the area scrolls to it.
    pub(crate) detail_request: Signal<Option<DetailRequest>>,
    pub(crate) workbench_revision: Signal<u64>,
    /// The record-claim form's draft and retained request, kept beyond the
    /// evidence screen.
    pub(crate) claim_form: crate::claim_form::ClaimFormState,
    /// The other authoring forms' states, kept beyond the evidence screen.
    pub(crate) workbench_forms: WorkbenchForms,
    /// The material forms' states (the registration with its online branch,
    /// and a new version, a withdrawal and a report per material), kept
    /// beyond the evidence screen.
    pub(crate) material_forms: crate::material_forms::MaterialForms,
    pub(crate) selected_objection: Signal<Option<Uuid>>,
    pub(crate) session: Signal<Option<AiSessionWire>>,
    pub(crate) workbench: WorkbenchRead,
    /// Opens the sharing preview for one material.
    pub(crate) share_material: Callback<Uuid>,
}

/// `true` once the screen has hydrated in the browser, for the area root's
/// `data-hydrated` (the server's HTML says `false`).
pub(crate) fn use_hydrated() -> Signal<bool> {
    let mut hydrated = use_signal(|| false);
    use_effect(move || hydrated.set(true));
    hydrated
}

/// What an area shows until its first workbench read has been applied: a
/// loading line, or, when that read failed, the failure and the way to read
/// again.
#[component]
pub(crate) fn AreaPending() -> Element {
    let t = use_text();
    let state = use_context::<TopicFrameState>();
    let context = use_context::<TopicContext>();
    if state.workbench.failed() {
        rsx! {
            div { class: "section stack",
                FeedbackMessage {
                    id: "topic-content-failed",
                    tone: Tone::Error,
                    text: t.get(Msg::TopicContentFailed).into_owned(),
                }
                ActionControl {
                    id: "topic-read-again-first",
                    label: t.get(Msg::ReadAgain).into_owned(),
                    kind: ActionKind::Secondary,
                    onclick: move |_| {
                        let mut read_again = context.read_again;
                        read_again += 1;
                    },
                }
            }
        }
    } else {
        rsx! {
            p { role: "status", class: "type-meta", "{t.get(Msg::TopicLoading)}" }
        }
    }
}
