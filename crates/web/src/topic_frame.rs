//! What the screens of one topic (overview, evidence and claims,
//! understanding and stance, decision, concepts, impact, artifacts, client
//! relay, settings) share. The `TopicFrame` layout in `routes` reads the
//! topic once and owns the workbench read, the private AI session and the
//! sharing selection; moving between areas never reads them again and keeps
//! the person's drafts, content view and selections. The concepts read
//! starts the first time the concepts screen opens, the impact and
//! executions reads the first time the impact screen opens, the attention
//! list's read (with its read marks) the first time the overview or the
//! impact screen opens, the artifacts and handoff reads the first time
//! either screen of the artifacts area (the artifacts or the handoff screen)
//! opens, the client relay read the first time the client relay screen
//! opens, the client relay summary read the first time the overview opens,
//! and the sharing policy and notification settings reads the first time
//! the settings screen opens; each then lives with the frame, and so does
//! the external handoff's state (its choice, preview and kept requests).

use std::future::Future;
use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::agreement::TopicAgreementWire;
use ideapot_wire::artifact::ArtifactsWire;
use ideapot_wire::client_relay::{ClientRelaySummaryWire, ClientRelayWire};
use ideapot_wire::concept::ConceptsWire;
use ideapot_wire::connector::ConnectorScopesWire;
use ideapot_wire::delivery::HandoffCandidatesWire;
use ideapot_wire::execution::ExecutionsWire;
use ideapot_wire::impact::ImpactReviewWire;
use ideapot_wire::understanding::TopicUnderstandingWire;
use ideapot_wire::workbench::TopicWorkbenchWire;
use ideapot_wire::{
    AutomationLimitPolicyWire, DataProcessingWire, NotificationSettingsWire, SharingPolicyWire,
};

use crate::context_header::{RefusedTopic, TopicContext};
use crate::controls::{ActionControl, ActionKind, FeedbackMessage, Tone};
use crate::form::{use_form_store, FormStore};
use crate::i18n::{use_text, Msg};
use crate::objection_forms::{MaintainSpec, RaiseSpec, ResolveSpec};
use crate::refusal::{topic_read_refusal, Refusal};
use crate::relation_form::RelateSpec;
use crate::review_form::ReviewSpec;
use crate::topic_forms::{ProfileSpec, ProposeSpec, PurposeSpec, ReviseInvariantSpec};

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

/// One applied read of an understanding or decision panel: the wire value and
/// the reload generation the read was made under (forms discard or re-pin a
/// rejected draft when it changes).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PanelSnapshot<W> {
    /// Shared, so the panel's parts take it without copying the read.
    pub(crate) data: Rc<W>,
    pub(crate) cursor: String,
    /// The notification minimum this successful run actually read under;
    /// an older retained snapshot never adopts a newer run's minimum.
    pub(crate) minimum: Option<String>,
    pub(crate) reload: u64,
}

pub(crate) type UnderstandingSnapshot = PanelSnapshot<TopicUnderstandingWire>;
pub(crate) type AgreementSnapshot = PanelSnapshot<TopicAgreementWire>;
pub(crate) type ConceptsSnapshot = PanelSnapshot<ConceptsWire>;
pub(crate) type ImpactSnapshot = PanelSnapshot<ImpactReviewWire>;
pub(crate) type ExecutionsSnapshot = PanelSnapshot<ExecutionsWire>;
pub(crate) type ArtifactsSnapshot = PanelSnapshot<ArtifactsWire>;
pub(crate) type HandoffSnapshot = PanelSnapshot<HandoffCandidatesWire>;
pub(crate) type ClientRelaySnapshot = PanelSnapshot<ClientRelayWire>;
pub(crate) type RelaySummarySnapshot = PanelSnapshot<ClientRelaySummaryWire>;
pub(crate) type ConnectorScopesSnapshot = PanelSnapshot<ConnectorScopesWire>;

/// One applied read of a read that is not reflected (it has no cursor and
/// no live update): the wire value and the reload generation it was made
/// under.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PlainSnapshot<W> {
    pub(crate) data: Rc<W>,
    pub(crate) reload: u64,
}

pub(crate) type SharingPolicySnapshot = PlainSnapshot<SharingPolicyWire>;

/// The reads the frame makes, each with its own runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FrameRead {
    Topic,
    Workbench,
    Understanding,
    Agreement,
    Concepts,
    Impact,
    Executions,
    Attention,
    Artifacts,
    Handoff,
    ClientRelay,
    ClientRelaySummary,
    SharingPolicy,
    ConnectorScopes,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
struct Runs {
    started: u64,
    ok: u64,
    /// The runs started when the refusal arrived: only a later success counts.
    need: u64,
}

/// One refusal for the whole frame. A coded refusal of ANY read (the topic,
/// the workbench, the understanding, the agreement, the concepts, the impact,
/// the executions, the attention, the artifacts, the handoff, the client
/// relay, the client relay summary, the sharing policy or the connector
/// scopes read) latches it;
/// while latched nothing protected is shown, whatever any resource still
/// holds. It lifts only when every read has produced a successful result from
/// a run that started after the refusal, so a cached pre-refusal result can
/// never bring the frame back. A read that never ran (the concepts read
/// before its screen first opened, the impact and executions reads before the
/// impact screen first opened, the attention read before the overview or the
/// impact area first opened, the artifacts and handoff reads before a screen
/// of the artifacts area first opened, the client relay read before its
/// screen first opened, the summary read before the overview first opened,
/// the sharing policy and connector scopes reads before the settings screen
/// first opened) holds
/// nothing back. The person's notification settings are no read of the
/// topic and never latch it. A `Topic` change (a member admitted again is
/// told by one) starts every started read again while the frame is refused:
/// the reads that follow no `Topic` change by recovery; a refusal that lands
/// after such a change from a run that started before it starts the panel
/// reads again once by recovery too (see [`Recovery`]).
#[derive(Default, Debug, Clone, PartialEq)]
pub(crate) struct FrameLatch {
    runs: [Runs; 14],
    refusal: Option<Refusal>,
    /// How many refusals have latched the frame: the refusal in force is the
    /// latest of them.
    refusals: u64,
    /// A superseded wire attempt reported a refusal. Keep the report until
    /// the frame consumes it, even if the trailing request answers first.
    reported: Option<Refusal>,
    /// The latest `Topic` change (its cursor) that the refusal in force is
    /// older than: a read's refused run started before it, so access may
    /// have come back since and every started read runs once again for it
    /// (see [`Recovery`]).
    recovering: Option<String>,
}

impl FrameLatch {
    fn runs(&mut self, read: FrameRead) -> &mut Runs {
        &mut self.runs[read as usize]
    }

    /// A run of `read` starts: its number.
    pub(crate) fn start(&mut self, read: FrameRead) -> u64 {
        let runs = self.runs(read);
        runs.started += 1;
        runs.started
    }

    /// A run of `read` finished.
    pub(crate) fn done(&mut self, read: FrameRead, run: u64, ok: bool) {
        if ok {
            let runs = self.runs(read);
            runs.ok = runs.ok.max(run);
        }
    }

    pub(crate) fn start_topic(&mut self) -> u64 {
        self.start(FrameRead::Topic)
    }
    pub(crate) fn start_workbench(&mut self) -> u64 {
        self.start(FrameRead::Workbench)
    }
    pub(crate) fn topic_done(&mut self, run: u64, ok: bool) {
        self.done(FrameRead::Topic, run, ok);
    }
    pub(crate) fn workbench_done(&mut self, run: u64, ok: bool) {
        self.done(FrameRead::Workbench, run, ok);
    }
    /// A coded refusal was seen: results of runs started so far cannot lift it.
    pub(crate) fn refuse(&mut self, refusal: Refusal) {
        self.refusal = Some(refusal);
        self.refusals += 1;
        self.recovering = None;
        for runs in &mut self.runs {
            runs.need = runs.started;
        }
    }
    /// The refusal in force (its number among the refusals), if any.
    fn episode(&self) -> Option<u64> {
        self.in_force().map(|_| self.refusals)
    }
    /// The refusal in force, if it has not been lifted by fresh reads of all.
    pub(crate) fn in_force(&self) -> Option<Refusal> {
        self.refusal.filter(|_| {
            !self
                .runs
                .iter()
                .all(|runs| runs.started == 0 || runs.ok > runs.need)
        })
    }
}

pub(crate) type ReadResult<T> = Result<Rc<T>, ServerFnError>;
/// What a workbench read answers (the tests stand in for the browser's).
#[cfg(test)]
pub(crate) type WorkbenchResult = ReadResult<WorkbenchSnapshot>;

/// Whether an error of a read is a refusal of the topic.
pub(crate) type Refused = fn(&ServerFnError) -> Option<Refusal>;

/// A refusal of a panel read (the protected content of a topic): the topic
/// read's rule, then, because those two server functions refuse with the code
/// `NotFound`, that code. A server error that carries no coded details is a
/// refusal of a server that cannot say why: the read fails closed (the
/// snapshot is dropped, without reading any text), as an unrecognized
/// refusal. A transport failure (no server answered) stays retryable and
/// keeps what the panel shows.
pub(crate) fn panel_read_refused(error: &ServerFnError) -> Option<Refusal> {
    topic_read_refusal(error).or_else(|| {
        if matches!(error, ServerFnError::ServerError { details: None, .. }) {
            return Some(Refusal::Unrecognized);
        }
        crate::refusal::rejection_of(error)
            .is(ideapot_wire::MessageCodeWire::NotFound)
            .then_some(Refusal::TopicUnavailable)
    })
}

/// What the frame keeps of one of its reads: the last applied read (it stays
/// on screen through a transient failure) and the coded refusal, which is
/// sticky. A confirmed refusal drops the retained read and no later
/// transient failure brings it back; only a fresh successful read ends it.
#[derive(PartialEq)]
pub(crate) struct ReadState<T> {
    pub(crate) last: Option<Rc<T>>,
    pub(crate) refusal: Option<Refusal>,
}

impl<T> Clone for ReadState<T> {
    fn clone(&self) -> Self {
        Self {
            last: self.last.clone(),
            refusal: self.refusal,
        }
    }
}

impl<T> Default for ReadState<T> {
    fn default() -> Self {
        Self {
            last: None,
            refusal: None,
        }
    }
}

impl<T> ReadState<T> {
    /// Takes in a finished read.
    pub(crate) fn apply(&mut self, result: &ReadResult<T>, refused: Refused) {
        match result {
            Ok(snapshot) => {
                self.last = Some(snapshot.clone());
                self.refusal = None;
            }
            Err(error) => {
                if let Some(refusal) = refused(error) {
                    self.last = None;
                    self.refusal = Some(refusal);
                }
            }
        }
    }

    /// The read to show given the latest result.
    pub(crate) fn view(&self, latest: Option<&ReadResult<T>>, refused: Refused) -> Option<Rc<T>> {
        match latest {
            Some(Ok(snapshot)) => Some(snapshot.clone()),
            Some(Err(error)) if refused(error).is_some() => None,
            _ if self.refusal.is_some() => None,
            _ => self.last.clone(),
        }
    }

    /// The refusal in force: the latest result's, else the sticky one (unless
    /// the latest result is a fresh success).
    pub(crate) fn refusal_in_force(
        &self,
        latest: Option<&ReadResult<T>>,
        refused: Refused,
    ) -> Option<Refusal> {
        match latest {
            Some(Ok(_)) => None,
            Some(Err(error)) => refused(error).or(self.refusal),
            None => self.refusal,
        }
    }

    /// Drops the retained read: a refusal elsewhere in the frame.
    pub(crate) fn purge(&mut self, refusal: Refusal) {
        self.last = None;
        self.refusal = Some(refusal);
    }
}

/// One of the frame's reads: the latest result and what the frame keeps.
pub(crate) struct PanelRead<T: 'static> {
    pub(crate) resource: Resource<ReadResult<T>>,
    pub(crate) state: Signal<ReadState<T>>,
    pub(crate) latch: Signal<FrameLatch>,
    pub(crate) refused: Refused,
    /// Whether the read has started: `None` for a read that always runs,
    /// else the frame's flag that its screen has opened. Before that nothing
    /// is requested and it neither fails nor updates.
    pub(crate) active: Option<Signal<bool>>,
}

impl<T: 'static> Clone for PanelRead<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> Copy for PanelRead<T> {}

/// The frame's workbench read.
pub(crate) type WorkbenchRead = PanelRead<WorkbenchSnapshot>;

impl<T: 'static> PanelRead<T> {
    /// The newest applied read, never one that a refusal has dropped.
    pub(crate) fn snapshot(&self) -> Option<Rc<T>> {
        if self.latch.read().in_force().is_some() {
            return None;
        }
        self.state
            .read()
            .view(self.resource.read_unchecked().as_ref(), self.refused)
    }

    /// The refusal in force, if any (this read's own or the frame's).
    pub(crate) fn refusal(&self) -> Option<Refusal> {
        self.latch.read().in_force().or_else(|| {
            self.state
                .read()
                .refusal_in_force(self.resource.read_unchecked().as_ref(), self.refused)
        })
    }

    /// The refusal the latest result of this read carries, if any.
    pub(crate) fn latest_refusal(&self) -> Option<Refusal> {
        match &*self.resource.read_unchecked() {
            Some(Err(error)) => (self.refused)(error),
            _ => None,
        }
    }

    /// Whether the latest read failed (refused or not).
    pub(crate) fn failed(&self) -> bool {
        matches!(&*self.resource.read_unchecked(), Some(Err(_)))
    }

    /// Whether a read is under way (never before a read has started).
    pub(crate) fn updating(&self) -> bool {
        self.active.is_none_or(|active| active()) && !self.resource.finished()
    }

    /// Whether the read has started (a read that always runs has).
    pub(crate) fn started(&self) -> bool {
        self.active.is_none_or(|active| *active.peek())
    }

    /// Whether this read failed and whether one is under way.
    pub(crate) fn status(&self) -> ReadStatus {
        ReadStatus {
            failed: self.failed(),
            updating: self.updating(),
        }
    }
}

/// One of the panel reads of the frame (understanding or agreement), made in
/// the frame: it starts again with a confirmed submission of its screen
/// (`revision`), an explicit read again (`reload`) and the live changes of
/// `kinds`; a failed refresh leaves the last applied read in place (see
/// [`PanelRead`]). `fetch` is the screen's reflected server read.
pub(crate) fn use_panel_read<W, F, Fut>(
    read: FrameRead,
    kinds: &'static [ideapot_wire::ChangeKind],
    topic_id: String,
    revision: Signal<u64>,
    reload: Signal<u64>,
    latch: Signal<FrameLatch>,
    fetch: F,
) -> PanelRead<PanelSnapshot<W>>
where
    W: PartialEq + 'static,
    F: Fn(String, Option<String>) -> Fut + Copy + 'static,
    Fut: Future<Output = Result<ideapot_wire::ReflectedReadWire<W>, ServerFnError>> + 'static,
{
    let triggers = ReadTriggers {
        revision,
        reload,
        active: None,
    };
    use_panel_read_while(read, kinds, topic_id, triggers, latch, fetch)
}

/// What starts one of the frame's panel reads: a confirmed submission of its
/// screen (`revision`), an explicit read again (`reload`) and, for a read
/// that waits for its screen, the frame's flag that the screen has opened
/// (`active`; `None` for a read that always runs).
#[derive(Clone, Copy)]
pub(crate) struct ReadTriggers {
    pub(crate) revision: Signal<u64>,
    pub(crate) reload: Signal<u64>,
    pub(crate) active: Option<Signal<bool>>,
}

/// The kinds of change after which access to the topic may have come back:
/// a member admitted again is told by a `Topic` change (and the global ones
/// the live connection sends to every read).
const RECOVERY_KINDS: &[ideapot_wire::ChangeKind] = &[ideapot_wire::ChangeKind::Topic];

/// What starts a read again when access to its topic may have come back
/// though its own triggers would not start it (the client relay summary
/// read follows no `Topic` change, the sharing policy read no live change at
/// all): a refusal must lift once each started read succeeds again after it,
/// and the refusal screen has no Read again. Recovery only: such a change
/// starts the read again only while the frame is refused or the read's
/// latest run failed, never a healthy read.
///
/// A refusal can also land after the change that lifts it: a run that
/// started before the change (one started again by the removal) answers
/// `not found` after it. Recovery therefore looks again at the latest
/// change whenever the frame's refusal or the read's failure changes, not
/// only when a change arrives. Once the frame is refused, the read whose
/// refused run is older than the change marks it in the latch
/// ([`FrameLatch::recovering`]) and every started read runs once again for
/// it, those that followed the change too: their runs started before the
/// refusal. A change starts at most one recovery run of a read while the
/// frame is not refused and at most one more while a refusal older than it
/// is in force (a run started before that refusal cannot lift it).
#[derive(Clone, Copy)]
pub(crate) struct Recovery {
    /// The latest change of [`RECOVERY_KINDS`] of the topic (its cursor).
    change: Memo<Option<String>>,
    /// Counts the recovery runs: the read's resource follows it.
    runs: Signal<u64>,
    /// What the read's recovery keeps of the changes and of its runs.
    marks: CopyValue<RecoveryMarks>,
}

/// What a read's recovery keeps of the `Topic` changes and of its runs (no
/// render follows it). A refusal is named by its number in the latch
/// ([`FrameLatch::episode`]; `None`: the frame was not refused).
#[derive(Default)]
struct RecoveryMarks {
    /// The change in force when the read's latest run started: a failure of
    /// that run is not older than it.
    reflected: Option<String>,
    /// The latest change seen and the refusal in force then (that refusal
    /// is older than the change).
    arrived: Option<(String, Option<u64>)>,
    /// The latest change that started a recovery run, and the refusal in
    /// force then: the two start no other.
    consumed: Option<(String, Option<u64>)>,
}

pub(crate) fn use_recovery(topic_id: &str) -> Recovery {
    Recovery {
        change: crate::live_updates::use_minimum_cursor(Some(topic_id.to_owned()), RECOVERY_KINDS),
        runs: use_signal(|| 0_u64),
        marks: use_hook(|| CopyValue::new(RecoveryMarks::default())),
    }
}

impl Recovery {
    /// A run of the read starts: it reflects the change in force.
    pub(crate) fn run_started(self) {
        let mut marks = self.marks;
        marks.write().reflected = self.change.peek().clone();
    }

    /// The minimum a run of the read starting now reflects: its own (`own`),
    /// or, when the run is a recovery run (`recovered` is what the read's
    /// previous run saw of the recovery runs), the latest change after which
    /// access may have come back.
    pub(crate) fn minimum(
        self,
        own: Option<String>,
        recovered: &std::cell::Cell<u64>,
    ) -> Option<String> {
        let recovering = (self.runs)();
        if recovered.replace(recovering) == recovering {
            own
        } else {
            self.change.peek().clone()
        }
    }
}

#[cfg(test)]
thread_local! {
    /// How many recovery runs the reads of this test's frame have scheduled:
    /// what the tests pin apart from how many runs the reads started.
    static RECOVERY_SCHEDULED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Starts a recovery run of `resource` (see [`Recovery`]) for the latest
/// change of `recovery.change`, looked at again whenever the change, the
/// frame's refusal or the read's failure changes, if the read has started
/// and either its latest run failed and started before the change, or the
/// frame's refusal is older than the change (it was refused when the change
/// arrived, or a read's refused run started before it). A change the read's
/// own kinds follow (`own` is the read's own minimum, `None` for a read with
/// no live kinds) starts it anyway: no recovery run then, unless the refusal
/// landed after that run started. `refused` tells a refusal of the read.
pub(crate) fn use_recovery_runs<T: 'static>(
    recovery: Recovery,
    own: Option<Memo<crate::live_updates::Minimum>>,
    active: Option<Signal<bool>>,
    mut latch: Signal<FrameLatch>,
    resource: Resource<Result<T, ServerFnError>>,
    refused: Refused,
) {
    let Recovery {
        change,
        mut runs,
        mut marks,
    } = recovery;
    // The effect follows the frame's refusal and the read's failure too, so a
    // refusal that lands after the change is looked at again.
    let frame_state = use_memo(move || {
        let latch = latch.read();
        (latch.episode(), latch.recovering.clone())
    });
    // `None`: the latest run answered (or none has); else whether its
    // failure is a refusal.
    let latest_failure = use_memo(move || match &*resource.read() {
        Some(Err(error)) => Some(refused(error).is_some()),
        _ => None,
    });
    use_effect(move || {
        let Some(cursor) = change() else {
            return;
        };
        let (episode, recovering) = frame_state();
        let failure = latest_failure();
        let frame_refused = episode.is_some();
        let refused_before = {
            let mut marks = marks.write();
            let arrived = match &marks.arrived {
                Some((seen, refusal)) if *seen == cursor => *refusal,
                _ => {
                    marks.arrived = Some((cursor.clone(), episode));
                    episode
                }
            };
            frame_refused && arrived == episode
        };
        let started = active.is_none_or(|active| *active.peek());
        let key = (cursor, episode);
        if !started || marks.peek().consumed.as_ref() == Some(&key) {
            return;
        }
        let cursor = &key.0;
        let followed = own.is_some_and(|own| own.peek().cursor.as_ref() == Some(cursor));
        // The read's latest run failed and started before the change.
        let stale =
            failure.is_some() && !followed && marks.peek().reflected.as_ref() != Some(cursor);
        let refusal = failure == Some(true);
        if stale && refusal && frame_refused && recovering.as_ref() != Some(cursor) {
            latch.write().recovering = Some(cursor.clone());
        }
        // A read that saw the change while refused and follows it ran
        // again after the refusal by its own kinds.
        let lifting = frame_refused
            && (refused_before || recovering.as_ref() == Some(cursor))
            && !(followed && refused_before);
        // A refused run waits for the frame to latch: a run started before
        // the refusal cannot lift it.
        if (stale && (frame_refused || !refusal)) || lifting {
            marks.write().consumed = Some(key);
            runs += 1;
            #[cfg(test)]
            RECOVERY_SCHEDULED.with(|scheduled| scheduled.set(scheduled.get() + 1));
        }
    });
}

/// [`use_panel_read`] for a read that may start only once `active` is set
/// (its screen opened) and then follows the same triggers. Before that no
/// request is made and no run counts in the latch. Its requests follow a
/// [`crate::live_updates::ReadFlight`]: one on the wire at a time, and the
/// runs that restart it meanwhile make one request after it.
pub(crate) fn use_panel_read_while<W, F, Fut>(
    read: FrameRead,
    kinds: &'static [ideapot_wire::ChangeKind],
    topic_id: String,
    triggers: ReadTriggers,
    mut latch: Signal<FrameLatch>,
    fetch: F,
) -> PanelRead<PanelSnapshot<W>>
where
    W: PartialEq + 'static,
    F: Fn(String, Option<String>) -> Fut + Copy + 'static,
    Fut: Future<Output = Result<ideapot_wire::ReflectedReadWire<W>, ServerFnError>> + 'static,
{
    let ReadTriggers {
        revision,
        reload: reload_signal,
        active,
    } = triggers;
    let mut live = use_context::<crate::live_updates::LiveState>();
    let mut recovering_attempt = use_signal(|| None::<(u64, crate::live_updates::Minimum)>);
    let minimum = crate::live_updates::use_minimum(Some(topic_id.clone()), kinds);
    let runnable_minimum = use_memo(move || {
        let newest = minimum();
        recovering_attempt
            .read()
            .as_ref()
            .filter(|(_, active)| active.reset == newest.reset)
            .map_or(newest, |(_, active)| active.clone())
    });
    let recovery = use_recovery(&topic_id);
    let recovered = use_hook(|| Rc::new(std::cell::Cell::new(0_u64)));
    // One request of the read on the wire at a time: a run that restarts
    // the read while one is under way sends after its answer.
    let flight = crate::live_updates::use_read_flight();
    let mut state = use_signal(ReadState::default);
    let mut current_resource =
        use_hook(|| CopyValue::new(None::<Resource<ReadResult<PanelSnapshot<W>>>>));
    let mut target = use_hook(|| CopyValue::new((topic_id.clone(), 0_u64)));
    if target.peek().0 != topic_id {
        let generation = target.peek().1 + 1;
        target.set((topic_id.clone(), generation));
        recovering_attempt.set(None);
        state.set(ReadState::default());
        if let Some(mut previous) = *current_resource.peek() {
            previous.clear();
        }
    }
    let availability = use_hook(|| CopyValue::new((false, 0_u64)));
    let resource = use_resource(use_reactive!(|topic_id| {
        let started = active.is_none_or(|active| active());
        let mut availability = availability;
        if availability.peek().0 != started {
            let generation = availability.peek().1 + 1;
            availability.set((started, generation));
            if !started && recovering_attempt.peek().is_some() {
                recovering_attempt.set(None);
            }
        }
        let activation = availability.peek().1;
        let target_generation = target.peek().1;
        let requested_revision = revision();
        let reload = reload_signal();
        let own = runnable_minimum();
        let own = if recovering_attempt.peek().is_some() {
            minimum.peek().clone()
        } else {
            own
        };
        let reset = own.reset;
        let recovery_generation = *recovery.runs.peek();
        // A recovery run reflects the change after which access may have
        // come back.
        let asked = recovery.minimum(own.cursor.clone(), &recovered);
        let run = started.then(|| {
            recovery.run_started();
            latch.write().start(read)
        });
        // The attention list and the connector scopes wait briefly after a
        // change they have not read, so the rest of a burst goes with the
        // same request.
        let pause = if asked.is_some() {
            match read {
                FrameRead::Attention => crate::attention::TOPIC_ATTENTION_PAUSE_MS,
                FrameRead::ConnectorScopes => CONNECTOR_SCOPES_PAUSE_MS,
                _ => 0,
            }
        } else {
            0
        };
        let flight = flight.clone();
        async move {
            // Not started: no request, and no answer until the screen opens
            // (the next run replaces this one).
            let Some(run) = run else {
                return std::future::pending().await;
            };
            let same_scope = move || {
                *live.epoch.peek() == reset
                    && target.peek().1 == target_generation
                    && availability.peek().1 == activation
                    && active.is_none_or(|active| *active.peek())
            };
            let same_run = move || {
                same_scope()
                    && *revision.peek() == requested_revision
                    && *reload_signal.peek() == reload
                    && *recovery.runs.peek() == recovery_generation
            };
            let recovering = {
                let latch = latch.peek();
                latch.in_force().is_some() && run > latch.runs[read as usize].need
            };
            let finish_attempt = move || {
                let mut recovering_attempt = recovering_attempt;
                let is_current = recovering_attempt
                    .peek()
                    .as_ref()
                    .is_some_and(|(id, _)| *id == run);
                if is_current {
                    recovering_attempt.set(None);
                }
            };
            let result = flight
                .read(pause, move || {
                    let request = fetch(topic_id.clone(), asked.clone());
                    let asked = asked.clone();
                    // Live changes queue behind a recovery attempt that can
                    // satisfy the latch. Reset and explicit triggers can
                    // still replace it, and a Pending reply releases it.
                    if recovering && same_run() {
                        recovering_attempt.set(Some((run, own.clone())));
                    }
                    let own_cursor = own.cursor.clone();
                    let superseded = move || {
                        !same_run()
                            || runnable_minimum.peek().cursor != own_cursor
                            || latch.peek().runs[read as usize].started != run
                    };
                    async move {
                        let answer = request.await;
                        let superseded = superseded();
                        if superseded
                            || matches!(&answer, Ok(ideapot_wire::ReflectedReadWire::Pending))
                        {
                            finish_attempt();
                        }
                        match answer {
                            Err(error) => {
                                if let Some(refusal) = panel_read_refused(&error)
                                    .filter(|_| same_scope() && superseded)
                                {
                                    let mut state = state;
                                    state.write().purge(refusal);
                                    if let Some(mut resource) = *current_resource.peek() {
                                        resource.set(Some(Err(error.clone())));
                                    }
                                    let mut latch = latch;
                                    latch.write().reported = Some(refusal);
                                }
                                Err(error)
                            }
                            Ok(ideapot_wire::ReflectedReadWire::Pending) => {
                                Ok(ideapot_wire::ReflectedReadWire::Pending)
                            }
                            Ok(ideapot_wire::ReflectedReadWire::Ready { value, cursor }) => {
                                let snapshot = Rc::new(PanelSnapshot {
                                    data: Rc::new(value),
                                    cursor: cursor.clone(),
                                    minimum: asked,
                                    reload,
                                });
                                // A live change can replace the waiting resource during every
                                // roundtrip. A healthy same-scope response may still update the
                                // display, but never completes the newer run or lifts a refusal.
                                if same_run()
                                    && superseded
                                    && latch.peek().in_force().is_none()
                                    && state.peek().refusal.is_none()
                                {
                                    if let Some(mut resource) = *current_resource.peek() {
                                        let previous = resource.peek();
                                        let replace = match &*previous {
                                            Some(Err(error)) => panel_read_refused(error).is_none(),
                                            _ => true,
                                        };
                                        let had_previous = previous.is_some();
                                        drop(previous);
                                        if replace {
                                            if had_previous {
                                                resource.clear();
                                            }
                                            let mut state = state;
                                            state.write().last = Some(snapshot.clone());
                                            if snapshot.minimum.is_some() {
                                                let mut applied = live.applied;
                                                applied.set(Some(cursor.clone()));
                                            }
                                        }
                                    }
                                }
                                Ok(ideapot_wire::ReflectedReadWire::Ready {
                                    value: snapshot,
                                    cursor,
                                })
                            }
                        }
                    }
                })
                .await;
            finish_attempt();
            if !same_run() {
                return std::future::pending().await;
            }
            let result = result.map(|(snapshot, cursor)| {
                if snapshot.minimum.is_some() {
                    live.applied.set(Some(cursor));
                }
                snapshot
            });
            latch.write().done(read, run, result.is_ok());
            result
        }
    }));
    if current_resource.peek().is_none() {
        current_resource.set(Some(resource));
    }
    use_effect(move || {
        let response = resource.read();
        let Some(result) = &*response else {
            return;
        };
        let mut next = state.peek().clone();
        next.apply(result, panel_read_refused);
        if *state.peek() != next {
            state.set(next);
        }
    });
    use_recovery_runs(
        recovery,
        Some(minimum),
        active,
        latch,
        resource,
        panel_read_refused,
    );
    PanelRead {
        resource,
        state,
        latch,
        refused: panel_read_refused,
        active,
    }
}

/// The changes after which the topic read (it carries the private AI session)
/// reads again: the topic's own, the session's and the sharing's, and a
/// material's — the session's answers go stale when the evidence they used is
/// revised, withdrawn or lost, and a private revision tells only its owner by
/// a `Material` change.
const TOPIC_READ_KINDS: &[ideapot_wire::ChangeKind] = &[
    ideapot_wire::ChangeKind::Topic,
    ideapot_wire::ChangeKind::AiSession,
    ideapot_wire::ChangeKind::Share,
    ideapot_wire::ChangeKind::Material,
];

/// Whether a run of the topic read waits before it asks: the read has
/// answered once and a new change of a material woke it (see
/// `use_topic_read_from`). The frame's first read asks at once, whatever
/// notification was there when it was made.
fn material_wait(
    loaded: bool,
    previous: Option<&str>,
    minimum: Option<&str>,
    notification: Option<&ideapot_wire::ChangeNotificationWire>,
) -> bool {
    loaded
        && crate::workbench::woken_by(
            previous,
            minimum,
            notification,
            &[ideapot_wire::ChangeKind::Material],
        )
}

/// What the topic read answers: the topic's id, title and purpose and the
/// person's private AI session about it.
pub(crate) type TopicReadWire = (String, String, String, Option<ideapot_wire::AiSessionWire>);

/// The frame's topic read: the title, the purpose and the private AI
/// session. It starts again with the header's Read again (`reload`), a
/// confirmed AI turn (`revision`) and every live change of the topic, the
/// AI session or the sharing; a change after which access may have come
/// back also starts it by recovery (see [`Recovery`]), so a refusal that
/// lands after the admission lifts through it too. The reads of the frame
/// that no screen waits for (this one and the workbench read) always run.
pub(crate) fn use_topic_read_from<F, Fut>(
    topic_id: String,
    triggers: ReadTriggers,
    mut latch: Signal<FrameLatch>,
    fetch: F,
) -> Resource<Result<(TopicReadWire, String), ServerFnError>>
where
    F: Fn(String, Option<String>) -> Fut + Copy + 'static,
    Fut: Future<Output = Result<ideapot_wire::ReflectedReadWire<TopicReadWire>, ServerFnError>>
        + 'static,
{
    let ReadTriggers {
        revision, reload, ..
    } = triggers;
    let mut live = use_context::<crate::live_updates::LiveState>();
    let own = crate::live_updates::use_minimum(Some(topic_id.clone()), TOPIC_READ_KINDS);
    let recovery = use_recovery(&topic_id);
    let recovered = use_hook(|| Rc::new(std::cell::Cell::new(0_u64)));
    // The minimum of the previous read, to tell a change of a material from
    // the other triggers (see below). Kept outside the render: the resource
    // runs the latest render's closure.
    let previous_minimum = use_hook(|| Rc::new(std::cell::RefCell::new(None::<String>)));
    // Whether the read has answered once: the frame's first read never waits.
    let loaded = use_hook(|| Rc::new(std::cell::Cell::new(false)));
    let resource = use_resource(use_reactive!(|topic_id| {
        let _ = (reload(), revision());
        let own_cursor = own().cursor;
        // A public material change is told by a `Material` change and then by
        // a `Topic` one: a read woken by the first waits briefly, so the
        // second restarts it before any request is made and the change is
        // read once. A `Material` change alone (a private revision, told to
        // its owner only) is read when the wait ends.
        let debounce = material_wait(
            loaded.get(),
            previous_minimum.borrow().as_deref(),
            own_cursor.as_deref(),
            live.notification.peek().as_ref(),
        );
        *previous_minimum.borrow_mut() = own_cursor.clone();
        let minimum = recovery.minimum(own_cursor, &recovered);
        recovery.run_started();
        let run = latch.write().start_topic();
        let loaded = loaded.clone();
        async move {
            #[cfg(feature = "web")]
            if debounce {
                gloo_timers::future::TimeoutFuture::new(300).await;
            }
            #[cfg(not(feature = "web"))]
            let _ = debounce;
            let result =
                crate::live_updates::read_reflected(|| fetch(topic_id.clone(), minimum.clone()))
                    .await;
            if let Ok((_, cursor)) = &result {
                if minimum.is_some() {
                    live.applied.set(Some(cursor.clone()));
                }
            }
            if result.is_ok() {
                loaded.set(true);
            }
            latch.write().topic_done(run, result.is_ok());
            result
        }
    }));
    use_recovery_runs(
        recovery,
        Some(own),
        None,
        latch,
        resource,
        crate::refusal::topic_read_refusal,
    );
    resource
}

/// The frame's impact read: it starts the first time the impact screen opens
/// (`active`) and then again with a confirmed S-09 command (`revision`), the
/// header's Read again (`reload`) and every live change of the impact
/// review's kinds; a failed refresh keeps the last applied read and a coded
/// refusal (the bare `not found` included) drops it and latches the frame.
pub(crate) fn use_impact_read(
    topic_id: String,
    triggers: ReadTriggers,
    latch: Signal<FrameLatch>,
) -> PanelRead<ImpactSnapshot> {
    use_impact_read_from(
        topic_id,
        triggers,
        latch,
        crate::impact::read_impact_review_reflected,
    )
}

/// [`use_impact_read`] with the reflected read it makes (the tests stand in
/// for the server's).
pub(crate) fn use_impact_read_from<F, Fut>(
    topic_id: String,
    triggers: ReadTriggers,
    latch: Signal<FrameLatch>,
    fetch: F,
) -> PanelRead<ImpactSnapshot>
where
    F: Fn(String, Option<String>) -> Fut + Copy + 'static,
    Fut: Future<Output = Result<ideapot_wire::ReflectedReadWire<ImpactReviewWire>, ServerFnError>>
        + 'static,
{
    use_panel_read_while(
        FrameRead::Impact,
        crate::impact::IMPACT_KINDS,
        topic_id,
        triggers,
        latch,
        fetch,
    )
}

/// The frame's executions read: the impact screen's second read, started
/// with the impact read (the same `active` flag) and following the same
/// triggers with the executions' live kinds.
pub(crate) fn use_executions_read(
    topic_id: String,
    triggers: ReadTriggers,
    latch: Signal<FrameLatch>,
) -> PanelRead<ExecutionsSnapshot> {
    use_executions_read_from(
        topic_id,
        triggers,
        latch,
        crate::execution::read_executions_reflected,
    )
}

/// [`use_executions_read`] with the reflected read it makes (the tests stand
/// in for the server's).
pub(crate) fn use_executions_read_from<F, Fut>(
    topic_id: String,
    triggers: ReadTriggers,
    latch: Signal<FrameLatch>,
    fetch: F,
) -> PanelRead<ExecutionsSnapshot>
where
    F: Fn(String, Option<String>) -> Fut + Copy + 'static,
    Fut: Future<Output = Result<ideapot_wire::ReflectedReadWire<ExecutionsWire>, ServerFnError>>
        + 'static,
{
    use_panel_read_while(
        FrameRead::Executions,
        crate::execution::EXECUTION_KINDS,
        topic_id,
        triggers,
        latch,
        fetch,
    )
}

/// The frame's artifacts read: it starts the first time a screen of the
/// artifacts area opens (`active`, set by the artifacts or the handoff
/// screen) and then again with a confirmed S-10 draft command (`revision`),
/// the header's Read again (`reload`) and every live change of the kinds that
/// change the drafts; a failed refresh keeps the last applied read and a
/// coded refusal (the bare `not found` included) drops it and latches the
/// frame.
pub(crate) fn use_artifacts_read(
    topic_id: String,
    triggers: ReadTriggers,
    latch: Signal<FrameLatch>,
) -> PanelRead<ArtifactsSnapshot> {
    use_artifacts_read_from(
        topic_id,
        triggers,
        latch,
        crate::artifacts::read_artifacts_reflected,
    )
}

/// [`use_artifacts_read`] with the reflected read it makes (the tests stand
/// in for the server's).
pub(crate) fn use_artifacts_read_from<F, Fut>(
    topic_id: String,
    triggers: ReadTriggers,
    latch: Signal<FrameLatch>,
    fetch: F,
) -> PanelRead<ArtifactsSnapshot>
where
    F: Fn(String, Option<String>) -> Fut + Copy + 'static,
    Fut: Future<Output = Result<ideapot_wire::ReflectedReadWire<ArtifactsWire>, ServerFnError>>
        + 'static,
{
    use_panel_read_while(
        FrameRead::Artifacts,
        crate::artifacts::WAKE_KINDS,
        topic_id,
        triggers,
        latch,
        fetch,
    )
}

/// The frame's handoff read (the candidates and the export records): the
/// artifacts area's second read, started with the artifacts read (the same
/// `active` flag) and following its own triggers (`revision` is a settled
/// export or delivery) with the handoff's live kinds, a delivery included.
pub(crate) fn use_handoff_read(
    topic_id: String,
    triggers: ReadTriggers,
    latch: Signal<FrameLatch>,
) -> PanelRead<HandoffSnapshot> {
    use_handoff_read_from(
        topic_id,
        triggers,
        latch,
        crate::artifacts::read_handoff_candidates_reflected,
    )
}

/// [`use_handoff_read`] with the reflected read it makes (the tests stand in
/// for the server's).
pub(crate) fn use_handoff_read_from<F, Fut>(
    topic_id: String,
    triggers: ReadTriggers,
    latch: Signal<FrameLatch>,
    fetch: F,
) -> PanelRead<HandoffSnapshot>
where
    F: Fn(String, Option<String>) -> Fut + Copy + 'static,
    Fut: Future<
            Output = Result<ideapot_wire::ReflectedReadWire<HandoffCandidatesWire>, ServerFnError>,
        > + 'static,
{
    use_panel_read_while(
        FrameRead::Handoff,
        crate::artifacts::handoff::REFRESH_KINDS,
        topic_id,
        triggers,
        latch,
        fetch,
    )
}

/// The frame's client relay read: it starts the first time the client relay
/// screen opens (`active`) and then again with a confirmed S-11 command
/// (`revision`), the header's Read again (`reload`) and every live change
/// of the client relay's kinds; a failed refresh keeps the last applied read
/// and a coded refusal (the bare `not found` included) drops it and latches
/// the frame.
pub(crate) fn use_client_relay_read(
    topic_id: String,
    triggers: ReadTriggers,
    latch: Signal<FrameLatch>,
) -> PanelRead<ClientRelaySnapshot> {
    use_client_relay_read_from(
        topic_id,
        triggers,
        latch,
        crate::client_relay::read_client_relay_reflected,
    )
}

/// [`use_client_relay_read`] with the reflected read it makes (the tests
/// stand in for the server's).
pub(crate) fn use_client_relay_read_from<F, Fut>(
    topic_id: String,
    triggers: ReadTriggers,
    latch: Signal<FrameLatch>,
    fetch: F,
) -> PanelRead<ClientRelaySnapshot>
where
    F: Fn(String, Option<String>) -> Fut + Copy + 'static,
    Fut: Future<Output = Result<ideapot_wire::ReflectedReadWire<ClientRelayWire>, ServerFnError>>
        + 'static,
{
    use_panel_read_while(
        FrameRead::ClientRelay,
        crate::client_relay::CLIENT_RELAY_KINDS,
        topic_id,
        triggers,
        latch,
        fetch,
    )
}

/// The frame's client relay summary read (the overview's line): it starts
/// the first time the overview opens (`active`) and then again with a
/// confirmed S-11 command, the header's Read again and every live change of
/// the summary's kinds; a `Topic` change starts it again only while the
/// frame is refused or the read failed (see [`Recovery`]).
pub(crate) fn use_relay_summary_read(
    topic_id: String,
    triggers: ReadTriggers,
    latch: Signal<FrameLatch>,
) -> PanelRead<RelaySummarySnapshot> {
    use_relay_summary_read_from(
        topic_id,
        triggers,
        latch,
        crate::client_relay::read_client_relay_summary_reflected,
    )
}

/// [`use_relay_summary_read`] with the reflected read it makes (the tests
/// stand in for the server's).
pub(crate) fn use_relay_summary_read_from<F, Fut>(
    topic_id: String,
    triggers: ReadTriggers,
    latch: Signal<FrameLatch>,
    fetch: F,
) -> PanelRead<RelaySummarySnapshot>
where
    F: Fn(String, Option<String>) -> Fut + Copy + 'static,
    Fut: Future<
            Output = Result<ideapot_wire::ReflectedReadWire<ClientRelaySummaryWire>, ServerFnError>,
        > + 'static,
{
    use_panel_read_while(
        FrameRead::ClientRelaySummary,
        crate::client_relay::CLIENT_RELAY_SUMMARY_KINDS,
        topic_id,
        triggers,
        latch,
        fetch,
    )
}

/// One of the frame's reads that is not reflected (`fetch` answers the wire
/// value alone): the same lazy start as [`use_panel_read_while`] (nothing is
/// requested and no run counts in the latch before `active` is set), the
/// same latch, refusal and retained read, started again by `revision` and
/// `reload`; there is no live update to follow, but a `Topic` change starts
/// a refused or failed read again (see [`Recovery`]).
pub(crate) fn use_plain_panel_read_while<W, F, Fut>(
    read: FrameRead,
    topic_id: String,
    triggers: ReadTriggers,
    mut latch: Signal<FrameLatch>,
    fetch: F,
) -> PanelRead<PlainSnapshot<W>>
where
    W: PartialEq + 'static,
    F: Fn(String) -> Fut + Copy + 'static,
    Fut: Future<Output = Result<W, ServerFnError>> + 'static,
{
    let ReadTriggers {
        revision,
        reload,
        active,
    } = triggers;
    let recovery = use_recovery(&topic_id);
    let resource = use_resource(use_reactive!(|topic_id| {
        let started = active.is_none_or(|active| active());
        let _revision = revision();
        let reload = reload();
        let _recovery = (recovery.runs)();
        let run = started.then(|| {
            recovery.run_started();
            latch.write().start(read)
        });
        async move {
            // Not started: no request, and no answer until the screen opens
            // (the next run replaces this one).
            let Some(run) = run else {
                return std::future::pending().await;
            };
            let result = fetch(topic_id.clone()).await.map(|data| {
                Rc::new(PlainSnapshot {
                    data: Rc::new(data),
                    reload,
                })
            });
            latch.write().done(read, run, result.is_ok());
            result
        }
    }));
    let mut state = use_signal(ReadState::default);
    use_effect(move || {
        let response = resource.read();
        let Some(result) = &*response else {
            return;
        };
        let mut next = state.peek().clone();
        next.apply(result, panel_read_refused);
        if *state.peek() != next {
            state.set(next);
        }
    });
    use_recovery_runs(recovery, None, active, latch, resource, panel_read_refused);
    PanelRead {
        resource,
        state,
        latch,
        refused: panel_read_refused,
        active,
    }
}

/// The frame's sharing policy read (the settings screen's sharing
/// defaults): it starts the first time the settings screen opens (`active`)
/// and then again with a confirmed save (`revision`) and the header's Read
/// again (`reload`); the server sends no live change of it, but a `Topic`
/// change starts it again while the frame is refused or the read failed
/// (see [`Recovery`]). A coded refusal (the bare `not found` included) drops
/// it and latches the frame; `denied` and `unavailable` are transient
/// failures that keep the last read.
pub(crate) fn use_sharing_policy_read(
    topic_id: String,
    triggers: ReadTriggers,
    latch: Signal<FrameLatch>,
) -> PanelRead<SharingPolicySnapshot> {
    use_sharing_policy_read_from(
        topic_id,
        triggers,
        latch,
        crate::sharing_policy::read_sharing_policy,
    )
}

/// [`use_sharing_policy_read`] with the read it makes (the tests stand in
/// for the server's).
pub(crate) fn use_sharing_policy_read_from<F, Fut>(
    topic_id: String,
    triggers: ReadTriggers,
    latch: Signal<FrameLatch>,
    fetch: F,
) -> PanelRead<SharingPolicySnapshot>
where
    F: Fn(String) -> Fut + Copy + 'static,
    Fut: Future<Output = Result<SharingPolicyWire, ServerFnError>> + 'static,
{
    use_plain_panel_read_while(FrameRead::SharingPolicy, topic_id, triggers, latch, fetch)
}

/// The changes after which the connector scopes read reads again: a grant or
/// a revocation tells the topic's members by a `Topic` change.
pub(crate) const CONNECTOR_SCOPE_KINDS: &[ideapot_wire::ChangeKind] =
    &[ideapot_wire::ChangeKind::Topic];

/// How long the connector scopes read waits after a live change it has not
/// read (the same pause as the attention list's).
const CONNECTOR_SCOPES_PAUSE_MS: u32 = 300;

/// The frame's connector scopes read (the settings screen's read-only
/// section): it starts the first time the settings screen opens (`active`)
/// and then again with the header's Read again and every live `Topic`
/// change, one request on the wire at a time (see
/// [`crate::live_updates::ReadFlight`]). A coded refusal drops it and latches
/// the frame; any other failure is a transient one the section says.
pub(crate) fn use_connector_scopes_read(
    topic_id: String,
    triggers: ReadTriggers,
    latch: Signal<FrameLatch>,
) -> PanelRead<ConnectorScopesSnapshot> {
    use_connector_scopes_read_from(
        topic_id,
        triggers,
        latch,
        crate::sharing_policy::read_connector_scopes_reflected,
    )
}

/// [`use_connector_scopes_read`] with the reflected read it makes (the tests
/// stand in for the server's).
pub(crate) fn use_connector_scopes_read_from<F, Fut>(
    topic_id: String,
    triggers: ReadTriggers,
    latch: Signal<FrameLatch>,
    fetch: F,
) -> PanelRead<ConnectorScopesSnapshot>
where
    F: Fn(String, Option<String>) -> Fut + Copy + 'static,
    Fut: Future<Output = Result<ideapot_wire::ReflectedReadWire<ConnectorScopesWire>, ServerFnError>>
        + 'static,
{
    use_panel_read_while(
        FrameRead::ConnectorScopes,
        CONNECTOR_SCOPE_KINDS,
        topic_id,
        triggers,
        latch,
        fetch,
    )
}

/// The person's own notification settings, read for the settings screen.
/// They belong to the person, not to the topic: the read is outside the
/// frame's latch and refusal (a failure is said in its panel and makes the
/// header's line not current, nothing more). It starts the first time the
/// settings screen opens (`active`) and then again with a confirmed save
/// (`revision`) and the header's Read again (`reload`). The last
/// successful read stays shown through a failed one (see [`ReadState`]).
#[derive(Clone, Copy)]
pub(crate) struct NotificationRead {
    pub(crate) resource: Resource<ReadResult<NotificationSettingsWire>>,
    pub(crate) state: Signal<ReadState<NotificationSettingsWire>>,
    pub(crate) active: Signal<bool>,
}

/// No failure of the person's notification read is a refusal of the topic.
fn never_refused(_: &ServerFnError) -> Option<Refusal> {
    None
}

impl NotificationRead {
    /// The settings of the last successful read, through a failed read
    /// again; none before one answered or while the first one failed (the
    /// panel then says the settings could not be read).
    pub(crate) fn settings(&self) -> Option<NotificationSettingsWire> {
        self.state
            .read()
            .view(self.resource.read_unchecked().as_ref(), never_refused)
            .map(|settings| *settings)
    }

    /// Whether the latest read failed.
    pub(crate) fn failed(&self) -> bool {
        matches!(&*self.resource.read_unchecked(), Some(Err(_)))
    }

    /// Whether this read failed and whether one is under way; a read that
    /// has not started is neither.
    pub(crate) fn status(&self) -> ReadStatus {
        let started = (self.active)();
        ReadStatus {
            failed: started && self.failed(),
            updating: started && !self.resource.finished(),
        }
    }
}

/// The person's notification settings read (see [`NotificationRead`]):
/// started by `active`, then again by `revision` and `reload`.
pub(crate) fn use_notification_read(
    revision: Signal<u64>,
    reload: Signal<u64>,
    active: Signal<bool>,
) -> NotificationRead {
    use_notification_read_from(
        revision,
        reload,
        active,
        crate::attention::read_notification_settings,
    )
}

/// [`use_notification_read`] with the read it makes (the tests stand in
/// for the server's).
pub(crate) fn use_notification_read_from<F, Fut>(
    revision: Signal<u64>,
    reload: Signal<u64>,
    active: Signal<bool>,
    fetch: F,
) -> NotificationRead
where
    F: Fn() -> Fut + Copy + 'static,
    Fut: Future<Output = Result<NotificationSettingsWire, ServerFnError>> + 'static,
{
    let resource = use_resource(move || {
        let started = active();
        let _revision = revision();
        let _reload = reload();
        async move {
            // Not started: no request until the settings screen opens.
            if !started {
                return std::future::pending().await;
            }
            fetch().await.map(Rc::new)
        }
    });
    let mut state = use_signal(ReadState::default);
    use_effect(move || {
        let response = resource.read();
        let Some(result) = &*response else {
            return;
        };
        let mut next = state.peek().clone();
        next.apply(result, never_refused);
        if *state.peek() != next {
            state.set(next);
        }
    });
    NotificationRead {
        resource,
        state,
        active,
    }
}

/// The deployment's automation limit, read for the settings screen (S-12)
/// and the private panel's automatic questions (S-03). Like the person's
/// notification settings it is outside the frame's latch and refusal (a
/// failure is said where it is shown), starts the first time either screen
/// opens (`active`: no request before, so server rendering makes none) and
/// again with the header's Read again (`reload`). The last successful read
/// stays through a failed one (see [`ReadState`]).
#[derive(Clone, Copy)]
pub(crate) struct AutomationPolicyRead {
    pub(crate) resource: Resource<ReadResult<AutomationLimitPolicyWire>>,
    pub(crate) state: Signal<ReadState<AutomationLimitPolicyWire>>,
    pub(crate) active: Signal<bool>,
}

impl AutomationPolicyRead {
    /// The policy of the last successful read; none before one answered or
    /// while the first one failed.
    pub(crate) fn policy(&self) -> Option<AutomationLimitPolicyWire> {
        self.state
            .read()
            .view(self.resource.read_unchecked().as_ref(), never_refused)
            .map(|policy| *policy)
    }

    /// Whether the latest read failed.
    pub(crate) fn failed(&self) -> bool {
        matches!(&*self.resource.read_unchecked(), Some(Err(_)))
    }

    /// Whether this read failed and whether one is under way; a read that
    /// has not started is neither.
    pub(crate) fn status(&self) -> ReadStatus {
        let started = (self.active)();
        ReadStatus {
            failed: started && self.failed(),
            updating: started && !self.resource.finished(),
        }
    }
}

/// The automation limit read (see [`AutomationPolicyRead`]): started by
/// `active`, then again by `reload`.
pub(crate) fn use_automation_policy_read(
    topic_id: String,
    reload: Signal<u64>,
    active: Signal<bool>,
) -> AutomationPolicyRead {
    use_automation_policy_read_from(
        topic_id,
        reload,
        active,
        crate::automation_policy::read_automation_limit_policy,
    )
}

/// [`use_automation_policy_read`] with the read it makes (the tests stand
/// in for the server's).
pub(crate) fn use_automation_policy_read_from<F, Fut>(
    topic_id: String,
    reload: Signal<u64>,
    active: Signal<bool>,
    fetch: F,
) -> AutomationPolicyRead
where
    F: Fn(String) -> Fut + Copy + 'static,
    Fut: Future<Output = Result<AutomationLimitPolicyWire, ServerFnError>> + 'static,
{
    let resource = use_resource(move || {
        let started = active();
        let _reload = reload();
        let topic_id = topic_id.clone();
        async move {
            // Not started: no request until a screen that shows it opens.
            if !started {
                return std::future::pending().await;
            }
            fetch(topic_id).await.map(Rc::new)
        }
    });
    let mut state = use_signal(ReadState::default);
    use_effect(move || {
        let response = resource.read();
        let Some(result) = &*response else {
            return;
        };
        let mut next = state.peek().clone();
        next.apply(result, never_refused);
        if *state.peek() != next {
            state.set(next);
        }
    });
    AutomationPolicyRead {
        resource,
        state,
        active,
    }
}

/// The topic's model data-processing approvals, read for the settings screen
/// (S-12). Like the automation limit it is outside the frame's latch and
/// refusal (a failure is said where it is shown) and starts the first time the
/// settings screen opens (`active`: no request before, so server rendering
/// makes none). It reads again with the header's Read again (`reload`) and
/// after every write of the panel, confirmed or conflicted (`revision`): the
/// approvals are a security setting, so the last successful read stays
/// through a failed one only with its failure said (see [`ReadState`]).
#[derive(Clone, Copy)]
pub(crate) struct DataProcessingRead {
    pub(crate) resource: Resource<ReadResult<DataProcessingWire>>,
    pub(crate) state: Signal<ReadState<DataProcessingWire>>,
    pub(crate) active: Signal<bool>,
    pub(crate) revision: Signal<u64>,
}

impl DataProcessingRead {
    /// The approvals of the last successful read; none before one answered
    /// or while the first one failed.
    pub(crate) fn approvals(&self) -> Option<Rc<DataProcessingWire>> {
        self.state
            .read()
            .view(self.resource.read_unchecked().as_ref(), never_refused)
    }

    /// Whether the latest read failed.
    pub(crate) fn failed(&self) -> bool {
        matches!(&*self.resource.read_unchecked(), Some(Err(_)))
    }

    /// Whether this read failed and whether one is under way; a read that
    /// has not started is neither.
    pub(crate) fn status(&self) -> ReadStatus {
        let started = (self.active)();
        ReadStatus {
            failed: started && self.failed(),
            updating: started && !self.resource.finished(),
        }
    }

    /// Asks for one more read: a write of the panel was confirmed or found
    /// the approvals changed.
    pub(crate) fn read_again(&self) {
        let mut revision = self.revision;
        revision += 1;
    }
}

/// The data-processing approvals read (see [`DataProcessingRead`]): started
/// by `active`, then again by `revision` and `reload`.
pub(crate) fn use_data_processing_read(
    topic_id: String,
    revision: Signal<u64>,
    reload: Signal<u64>,
    active: Signal<bool>,
) -> DataProcessingRead {
    use_data_processing_read_from(
        topic_id,
        revision,
        reload,
        active,
        crate::data_processing_policy::read_data_processing_policy,
    )
}

/// [`use_data_processing_read`] with the read it makes (the tests stand in
/// for the server's).
pub(crate) fn use_data_processing_read_from<F, Fut>(
    topic_id: String,
    revision: Signal<u64>,
    reload: Signal<u64>,
    active: Signal<bool>,
    fetch: F,
) -> DataProcessingRead
where
    F: Fn(String) -> Fut + Copy + 'static,
    Fut: Future<Output = Result<DataProcessingWire, ServerFnError>> + 'static,
{
    let resource = use_resource(move || {
        let started = active();
        let _revision = revision();
        let _reload = reload();
        let topic_id = topic_id.clone();
        async move {
            // Not started: no request until the settings screen opens.
            if !started {
                return std::future::pending().await;
            }
            fetch(topic_id).await.map(Rc::new)
        }
    });
    let mut state = use_signal(ReadState::default);
    use_effect(move || {
        let response = resource.read();
        let Some(result) = &*response else {
            return;
        };
        let mut next = state.peek().clone();
        next.apply(result, never_refused);
        if *state.peek() != next {
            state.set(next);
        }
    });
    DataProcessingRead {
        resource,
        state,
        active,
        revision,
    }
}

/// The client relay, summary, sharing policy and connector scopes reads of a
/// test frame whose
/// screens never opened: they never start (and so never answer).
#[cfg(test)]
pub(crate) struct UnstartedReads {
    pub(crate) client_relay: PanelRead<ClientRelaySnapshot>,
    pub(crate) client_relay_summary: PanelRead<RelaySummarySnapshot>,
    pub(crate) sharing_policy: PanelRead<SharingPolicySnapshot>,
    pub(crate) connector_scopes: PanelRead<ConnectorScopesSnapshot>,
}

/// [`UnstartedReads`] in `latch`, made the way the frame makes them.
#[cfg(test)]
pub(crate) fn use_unstarted_reads(latch: Signal<FrameLatch>) -> UnstartedReads {
    async fn never<W>(
        _topic: String,
        _minimum: Option<String>,
    ) -> Result<ideapot_wire::ReflectedReadWire<W>, ServerFnError> {
        std::future::pending().await
    }
    let triggers = ReadTriggers {
        revision: use_signal(|| 0_u64),
        reload: use_signal(|| 0_u64),
        active: Some(use_signal(|| false)),
    };
    UnstartedReads {
        client_relay: use_client_relay_read_from("topic".into(), triggers, latch, never),
        client_relay_summary: use_relay_summary_read_from("topic".into(), triggers, latch, never),
        sharing_policy: use_sharing_policy_read_from(
            "topic".into(),
            triggers,
            latch,
            |_topic: String| std::future::pending(),
        ),
        connector_scopes: use_connector_scopes_read_from("topic".into(), triggers, latch, never),
    }
}

/// The panels', the concepts screen's, the impact screen's, the artifacts
/// area's, the client relay screen's and the settings screen's reads and
/// forms the frame owns.
#[derive(Clone, Copy)]
pub(crate) struct PanelFrame {
    pub(crate) understanding: PanelRead<UnderstandingSnapshot>,
    pub(crate) agreement: PanelRead<AgreementSnapshot>,
    /// The concepts read (it may not have started yet).
    pub(crate) concepts: PanelRead<ConceptsSnapshot>,
    /// The impact and executions reads (they may not have started yet).
    pub(crate) impact: PanelRead<ImpactSnapshot>,
    pub(crate) executions: PanelRead<ExecutionsSnapshot>,
    /// The artifacts and handoff reads (they may not have started yet).
    pub(crate) artifacts: PanelRead<ArtifactsSnapshot>,
    pub(crate) handoff_read: PanelRead<HandoffSnapshot>,
    /// The client relay and client relay summary reads and the sharing
    /// policy read (they may not have started yet).
    pub(crate) client_relay: PanelRead<ClientRelaySnapshot>,
    pub(crate) client_relay_summary: PanelRead<RelaySummarySnapshot>,
    pub(crate) sharing_policy: PanelRead<SharingPolicySnapshot>,
    /// The connector scopes read (it may not have started yet).
    pub(crate) connector_scopes: PanelRead<ConnectorScopesSnapshot>,
    pub(crate) understanding_forms: crate::understanding_forms::UnderstandingForms,
    pub(crate) agreement_forms: crate::agreement_forms::AgreementForms,
    pub(crate) concept_forms: crate::concept_forms::ConceptForms,
    pub(crate) impact_forms: crate::impact_forms::ImpactForms,
    pub(crate) artifact_forms: crate::artifact_forms::ArtifactForms,
    /// The S-11 forms, the result preview and the receipts.
    pub(crate) client_relay_forms: crate::client_relay_forms::ClientRelayForms,
    /// The S-12 forms (the two sharing defaults and the notifications).
    pub(crate) settings_forms: crate::settings_forms::SettingsForms,
    /// The external handoff's choice, preview and requests (and the app
    /// layout's kept requests of the topic).
    pub(crate) handoff: crate::handoff_forms::HandoffState,
    /// The attention list's read (it may not have started yet) and marks.
    pub(crate) attention: crate::attention::TopicAttention,
    /// The private AI panel's state, the sharing state and whether the panel
    /// is open: a refusal clears all three.
    pub(crate) assistant: crate::private_facilitator::AssistantState,
    pub(crate) sharing: crate::sharing_preview::SharingState,
    /// The expert requests the member sent and was sent, and the composer.
    pub(crate) expert: crate::expert_records::ExpertState,
    pub(crate) suggestions: crate::wording_suggestions::SuggestionState,
    pub(crate) open: Signal<bool>,
}

/// The frame's one reaction to a coded refusal of any of its reads: the
/// refusal latches the frame (see [`FrameLatch`]), every retained read (the
/// concepts, impact, executions, attention, artifacts, handoff, client relay,
/// client relay summary and sharing policy reads' too, once started) is
/// dropped, the attention list's read marks and announcements are cleared
/// and the S-07, S-08, S-06, S-09, S-10 and S-11 drafts and requests (and
/// the S-11 result preview) are cleared, the handoff's kept requests of the
/// topic in the app layout included.
/// `earlier` is the fresh refusal of the topic and workbench reads
/// (`purge_workbench` drops the workbench's retained read), `held` the
/// workbench's refusal in force. Returns the refusal in force, the one the
/// refusal screen shows.
pub(crate) fn use_frame_refusal(
    earlier: Option<Refusal>,
    held: Option<Refusal>,
    panels: PanelFrame,
    latch: Signal<FrameLatch>,
    purge_workbench: Callback<Refusal>,
) -> Option<Refusal> {
    let PanelFrame {
        understanding,
        agreement,
        concepts,
        impact,
        executions,
        artifacts,
        handoff_read,
        client_relay,
        client_relay_summary,
        sharing_policy,
        connector_scopes,
        understanding_forms,
        agreement_forms,
        concept_forms,
        impact_forms,
        artifact_forms,
        client_relay_forms,
        settings_forms,
        handoff,
        assistant,
        sharing,
        expert,
        suggestions,
        open,
        attention,
    } = panels;
    let reported = use_memo(move || latch.read().reported);
    let fresh = earlier
        .or(understanding.latest_refusal())
        .or(agreement.latest_refusal())
        .or(concepts.latest_refusal())
        .or(impact.latest_refusal())
        .or(executions.latest_refusal())
        .or(attention.read.latest_refusal())
        .or(artifacts.latest_refusal())
        .or(handoff_read.latest_refusal())
        .or(client_relay.latest_refusal())
        .or(client_relay_summary.latest_refusal())
        .or(sharing_policy.latest_refusal())
        .or(connector_scopes.latest_refusal());
    let in_force = reported()
        .or(fresh)
        .or(held)
        .or(understanding.refusal())
        .or(agreement.refusal())
        .or(concepts.refusal())
        .or(impact.refusal())
        .or(executions.refusal())
        .or(attention.read.refusal())
        .or(artifacts.refusal())
        .or(handoff_read.refusal())
        .or(client_relay.refusal())
        .or(client_relay_summary.refusal())
        .or(sharing_policy.refusal())
        .or(connector_scopes.refusal());
    let mut latch = latch;
    use_effect(use_reactive!(|fresh| {
        // A new report can carry the same refusal already displayed by a
        // panel. Follow the report independently so it is still consumed.
        let fresh = if reported().is_some() {
            latch.write().reported.take().or(fresh)
        } else {
            fresh
        };
        if let Some(refusal) = fresh {
            if latch.peek().in_force().is_none() {
                latch.write().refuse(refusal);
                purge_workbench.call(refusal);
                let mut retained = understanding.state;
                retained.write().purge(refusal);
                let mut retained = agreement.state;
                retained.write().purge(refusal);
                // A read that never started holds nothing to drop; a
                // refusal marked on it would outlive the latch, because only
                // its own fresh success clears it and it does not run.
                if concepts.started() {
                    let mut retained = concepts.state;
                    retained.write().purge(refusal);
                }
                if impact.started() {
                    let mut retained = impact.state;
                    retained.write().purge(refusal);
                }
                if executions.started() {
                    let mut retained = executions.state;
                    retained.write().purge(refusal);
                }
                if attention.read.started() {
                    let mut retained = attention.read.state;
                    retained.write().purge(refusal);
                }
                if artifacts.started() {
                    let mut retained = artifacts.state;
                    retained.write().purge(refusal);
                }
                if handoff_read.started() {
                    let mut retained = handoff_read.state;
                    retained.write().purge(refusal);
                }
                if client_relay.started() {
                    let mut retained = client_relay.state;
                    retained.write().purge(refusal);
                }
                if client_relay_summary.started() {
                    let mut retained = client_relay_summary.state;
                    retained.write().purge(refusal);
                }
                if sharing_policy.started() {
                    let mut retained = sharing_policy.state;
                    retained.write().purge(refusal);
                }
                if connector_scopes.started() {
                    let mut retained = connector_scopes.state;
                    retained.write().purge(refusal);
                }
                attention.reset();
                understanding_forms.reset();
                agreement_forms.reset();
                concept_forms.reset();
                impact_forms.reset();
                artifact_forms.reset();
                client_relay_forms.reset();
                settings_forms.reset();
                handoff.reset();
                assistant.reset();
                sharing.reset();
                expert.reset();
                suggestions.reset();
                let mut open = open;
                open.set(false);
            }
        }
    }));
    in_force
}

/// The frame tells the shell ([`RefusedTopic`]) that it shows its refusal of
/// `topic_id`, in the render that shows it (an effect would leave one render
/// with the refusal screen under the topic's title), and that it no longer
/// does once the refusal lifts or the frame goes. The shell then names the
/// topic nowhere, though its list, read again only after the refusal, may
/// still hold it.
pub(crate) fn use_refusal_told_to_shell(topic_id: &str, refused: bool) {
    let shell = try_use_context::<RefusedTopic>();
    if let Some(RefusedTopic(mut shown)) = shell {
        let told = refused.then(|| topic_id.to_owned());
        if *shown.peek() != told {
            shown.set(told);
        }
    }
    let topic_id = topic_id.to_owned();
    use_drop(move || {
        if let Some(RefusedTopic(mut shown)) = shell {
            if shown.peek().as_deref() == Some(topic_id.as_str()) {
                shown.set(None);
            }
        }
    });
}

/// What one of the frame's reads is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReadStatus {
    pub(crate) failed: bool,
    pub(crate) updating: bool,
}

/// The header's one line of how current the screens are: a failed read of ANY
/// of the frame's fourteen reads or of the person's notification settings
/// makes it "not current" (the last read stays on screen), a read under way
/// "updating" (a read that has not started is neither).
pub(crate) fn frame_freshness(reads: [ReadStatus; 15]) -> crate::context_header::Freshness {
    use crate::context_header::Freshness;
    if reads.iter().any(|read| read.failed) {
        Freshness::NotCurrent
    } else if reads.iter().any(|read| read.updating) {
        Freshness::Updating
    } else {
        Freshness::Current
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
    pub(crate) profile: FormStore<ProfileSpec>,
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
        profile: use_form_store(workbench_revision),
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
        self.profile.observe_reload(generation);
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
        self.profile.reset();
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
    /// The private AI panel's state (the session, its three forms, the
    /// session actions and the expert request draft), kept beyond any screen.
    pub(crate) assistant: crate::private_facilitator::AssistantState,
    /// What the member chose to share, the open preview and its requests.
    pub(crate) sharing: crate::sharing_preview::SharingState,
    /// The expert requests the member sent and was sent, the composer and the
    /// forms that answer them, kept beyond any screen.
    pub(crate) expert: crate::expert_records::ExpertState,
    /// The AI wording suggestion request of the decision screen: its retained
    /// request and what it left, kept beyond that screen.
    pub(crate) suggestions: crate::wording_suggestions::SuggestionState,
    pub(crate) workbench: WorkbenchRead,
    /// The understanding and the agreement reads: one read each for the four
    /// screens (the overview's state line, the member table of the
    /// understanding and decision panels, the header's one line).
    pub(crate) understanding: PanelRead<UnderstandingSnapshot>,
    pub(crate) agreement: PanelRead<AgreementSnapshot>,
    /// The S-07 forms' states (a key question, an understanding check and a
    /// stance), kept beyond the understanding screen.
    pub(crate) understanding_forms: crate::understanding_forms::UnderstandingForms,
    /// The S-08 forms' states (a decision wording, its revision and a
    /// statement), the wording editor, and the officialization request: kept
    /// beyond the decision screen.
    pub(crate) agreement_forms: crate::agreement_forms::AgreementForms,
    /// The concepts read, started the first time the concepts screen opens
    /// (`concepts_active`, set by that screen and never cleared while the
    /// frame lives): a later confirmation, read again or refusal is seen
    /// after the screen is left.
    pub(crate) concepts: PanelRead<ConceptsSnapshot>,
    pub(crate) concepts_active: Signal<bool>,
    /// The states of the nine S-06 forms, kept beyond the concepts screen; a
    /// confirmed one starts the concepts read again.
    pub(crate) concept_forms: crate::concept_forms::ConceptForms,
    /// The impact and executions reads, started the first time the impact
    /// screen opens (`impact_active`, set by that screen and never cleared
    /// while the frame lives): a later confirmation, read again or refusal
    /// is seen after the screen is left.
    pub(crate) impact: PanelRead<ImpactSnapshot>,
    pub(crate) executions: PanelRead<ExecutionsSnapshot>,
    pub(crate) impact_active: Signal<bool>,
    /// The states of the S-09 forms, kept beyond the impact screen; a
    /// confirmed one starts the impact and executions reads again.
    pub(crate) impact_forms: crate::impact_forms::ImpactForms,
    /// The attention list's read and read marks, started the first time the
    /// overview or the impact area opens (`attention.active`, set by those
    /// screens and never cleared while the frame lives): the list, the keys
    /// already announced and the marks outlive the screen that shows them, and
    /// a later answer, live change, read again or refusal is seen after it is
    /// left.
    pub(crate) attention: crate::attention::TopicAttention,
    /// The artifacts and handoff reads, started the first time a screen of
    /// the artifacts area opens (`artifacts_active`, set by that screen and
    /// never cleared while the frame lives): a later confirmation, read
    /// again, live change or refusal is seen after the screen is left.
    pub(crate) artifacts: PanelRead<ArtifactsSnapshot>,
    pub(crate) handoff_read: PanelRead<HandoffSnapshot>,
    pub(crate) artifacts_active: Signal<bool>,
    /// The states of the S-10 draft forms (a generation, and each kind's
    /// update and mark), kept beyond the artifacts screen; a confirmed one
    /// starts the artifacts read again.
    pub(crate) artifact_forms: crate::artifact_forms::ArtifactForms,
    /// The external handoff's choice, preview, export and delivery
    /// statements, kept beyond the handoff screen; a settled command starts
    /// the handoff read again.
    pub(crate) handoff: crate::handoff_forms::HandoffState,
    /// The client relay read, started the first time the client relay
    /// screen opens (`client_relay_active`, set by that screen and never
    /// cleared while the frame lives): a later confirmation, read again,
    /// live change or refusal is seen after the screen is left. A confirmed
    /// S-11 command reads it and the summary again (`client_relay_revision`).
    pub(crate) client_relay: PanelRead<ClientRelaySnapshot>,
    pub(crate) client_relay_active: Signal<bool>,
    /// The states of the S-11 forms (the question, the opinion, and each
    /// question's answer, relay and no response and each statement's
    /// correction and later statement), the result preview and the last
    /// receipt of each form, kept beyond the client relay screen; a
    /// confirmed one reads the client relay and its summary again.
    pub(crate) client_relay_forms: crate::client_relay_forms::ClientRelayForms,
    /// The client relay summary read (the overview's line), started the
    /// first time the overview opens (`relay_summary_active`).
    pub(crate) client_relay_summary: PanelRead<RelaySummarySnapshot>,
    pub(crate) relay_summary_active: Signal<bool>,
    /// The sharing policy read and the person's notification settings read,
    /// started the first time the settings screen opens (`settings_active`);
    /// a confirmed save reads both again (`settings_revision`).
    pub(crate) sharing_policy: PanelRead<SharingPolicySnapshot>,
    /// The connector scopes read (the settings screen's read-only section),
    /// started with the settings screen too.
    pub(crate) connector_scopes: PanelRead<ConnectorScopesSnapshot>,
    pub(crate) notifications: NotificationRead,
    pub(crate) settings_active: Signal<bool>,
    /// The deployment's automation limit read, shown by the settings screen
    /// and by the private panel's automatic questions; started the first
    /// time either opens (`automation_active`).
    pub(crate) automation_policy: AutomationPolicyRead,
    pub(crate) automation_active: Signal<bool>,
    /// The topic's model data-processing approvals, read for the settings
    /// screen (`settings_active` starts it); a write of the panel reads it
    /// again.
    pub(crate) data_processing: DataProcessingRead,
    /// The S-12 forms: the drafts, retained requests and open forms of the
    /// two sharing defaults and the notification settings, kept beyond the
    /// settings screen; a confirmed save reads the settings again.
    pub(crate) settings_forms: crate::settings_forms::SettingsForms,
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
                    stays_in_simple: true,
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

#[cfg(all(test, feature = "server"))]
mod tests {
    use super::*;

    const READS: [FrameRead; 14] = [
        FrameRead::Topic,
        FrameRead::Workbench,
        FrameRead::Understanding,
        FrameRead::Agreement,
        FrameRead::Concepts,
        FrameRead::Impact,
        FrameRead::Executions,
        FrameRead::Attention,
        FrameRead::Artifacts,
        FrameRead::Handoff,
        FrameRead::ClientRelay,
        FrameRead::ClientRelaySummary,
        FrameRead::SharingPolicy,
        FrameRead::ConnectorScopes,
    ];

    /// A frame whose thirteen reads each finished well once.
    fn every_read_ok() -> FrameLatch {
        let mut latch = FrameLatch::default();
        for read in READS {
            let run = latch.start(read);
            latch.done(read, run, true);
        }
        latch
    }

    #[test]
    fn the_latch_lifts_only_after_every_frame_read_succeeds_again() {
        // Whichever read recovers last, the others recovering is not enough.
        for last in READS {
            let mut latch = every_read_ok();
            assert_eq!(latch.in_force(), None);
            let refused = latch.start(FrameRead::Agreement);
            latch.done(FrameRead::Agreement, refused, false);
            latch.refuse(Refusal::TopicUnavailable);
            assert_eq!(latch.in_force(), Some(Refusal::TopicUnavailable));
            for read in READS.into_iter().filter(|read| *read != last) {
                let run = latch.start(read);
                latch.done(read, run, true);
                assert_eq!(
                    latch.in_force(),
                    Some(Refusal::TopicUnavailable),
                    "{read:?} alone does not lift it (last: {last:?})"
                );
            }
            let run = latch.start(last);
            latch.done(last, run, true);
            assert_eq!(latch.in_force(), None, "{last:?} was the last to recover");
        }
    }

    #[test]
    fn a_read_in_flight_when_a_panel_read_is_refused_cannot_lift_the_refusal() {
        let mut latch = every_read_ok();
        let in_flight: Vec<(FrameRead, u64)> = READS
            .into_iter()
            .map(|read| (read, latch.start(read)))
            .collect();
        latch.refuse(Refusal::TopicUnavailable);
        for (read, run) in in_flight {
            latch.done(read, run, true);
        }
        assert_eq!(latch.in_force(), Some(Refusal::TopicUnavailable));
        // Fresh runs lift it.
        for read in READS {
            let run = latch.start(read);
            latch.done(read, run, true);
        }
        assert_eq!(latch.in_force(), None);
    }

    #[test]
    fn the_latch_waits_only_for_started_reads() {
        let four = [
            FrameRead::Topic,
            FrameRead::Workbench,
            FrameRead::Understanding,
            FrameRead::Agreement,
        ];
        // The four reads that always run finished well; the reads that wait
        // for their screen (the concepts read, the impact and executions
        // reads, the attention read, the artifacts and handoff reads) have
        // not started (their screen never opened).
        let only_the_four = || {
            let mut latch = FrameLatch::default();
            for read in four {
                let run = latch.start(read);
                latch.done(read, run, true);
            }
            latch
        };
        let recover = |latch: &mut FrameLatch, reads: &[FrameRead]| {
            for read in reads {
                let run = latch.start(*read);
                latch.done(*read, run, true);
            }
        };
        // A refusal lifts once the four that ran recover: the reads that
        // never ran hold nothing back.
        let mut latch = only_the_four();
        latch.refuse(Refusal::TopicUnavailable);
        recover(&mut latch, &four[..3]);
        assert_eq!(latch.in_force(), Some(Refusal::TopicUnavailable));
        recover(&mut latch, &four[3..]);
        assert_eq!(latch.in_force(), None);
        for lazy in [
            FrameRead::Concepts,
            FrameRead::Impact,
            FrameRead::Executions,
            FrameRead::Attention,
            FrameRead::Artifacts,
            FrameRead::Handoff,
            FrameRead::ClientRelay,
            FrameRead::ClientRelaySummary,
            FrameRead::SharingPolicy,
            FrameRead::ConnectorScopes,
        ] {
            // Positive control: once the read has started, the refusal waits
            // for it too.
            let mut latch = only_the_four();
            let run = latch.start(lazy);
            latch.done(lazy, run, true);
            latch.refuse(Refusal::TopicUnavailable);
            recover(&mut latch, &four);
            assert_eq!(
                latch.in_force(),
                Some(Refusal::TopicUnavailable),
                "{lazy:?}"
            );
            recover(&mut latch, &[lazy]);
            assert_eq!(latch.in_force(), None, "{lazy:?}");
            // A read that starts after the refusal (its screen opened since)
            // waits until it has read well.
            let mut latch = only_the_four();
            latch.refuse(Refusal::TopicUnavailable);
            recover(&mut latch, &four);
            let run = latch.start(lazy);
            assert_eq!(
                latch.in_force(),
                Some(Refusal::TopicUnavailable),
                "{lazy:?}"
            );
            latch.done(lazy, run, true);
            assert_eq!(latch.in_force(), None, "{lazy:?}");
        }
    }

    #[test]
    fn a_read_that_never_ran_holds_nothing_back() {
        let mut latch = FrameLatch::default();
        for read in [FrameRead::Topic, FrameRead::Workbench] {
            let run = latch.start(read);
            latch.done(read, run, true);
        }
        latch.refuse(Refusal::TopicUnavailable);
        for read in [FrameRead::Topic, FrameRead::Workbench] {
            let run = latch.start(read);
            latch.done(read, run, true);
        }
        assert_eq!(latch.in_force(), None);
    }

    fn coded() -> ServerFnError {
        ServerFnError::ServerError {
            message: "anything".into(),
            code: 500,
            details: Some(ideapot_wire::refusal_details(
                ideapot_wire::MessageCodeWire::TopicUnavailable,
            )),
        }
    }

    #[test]
    fn a_coded_refusal_of_a_panel_read_clears_the_frame() {
        // The code decides, whatever the message says.
        assert_eq!(
            panel_read_refused(&coded()),
            Some(Refusal::TopicUnavailable)
        );
        // The understanding and agreement services refuse with the bare
        // message: that is the one message the frame reads as a refusal.
        assert_eq!(
            panel_read_refused(&crate::test_support::coded(
                ideapot_wire::MessageCodeWire::NotFound
            )),
            Some(Refusal::TopicUnavailable)
        );
        assert_eq!(
            panel_read_refused(&ServerFnError::ServerError {
                message: "unauthenticated".into(),
                code: 401,
                details: None,
            }),
            Some(Refusal::TopicUnavailable)
        );
        // Everything else is a transient failure; the workbench read still
        // does not take the bare message for one.
        for message in ["unavailable", "Topic workbench unavailable", "down", ""] {
            assert_eq!(
                panel_read_refused(&ServerFnError::Response(message.into())),
                None,
                "{message}"
            );
            assert_eq!(
                topic_read_refusal(&ServerFnError::new(message)),
                None,
                "{message}"
            );
        }
        // A server error with no coded details cannot say why it refused: the
        // panel read fails closed, whatever its text says (and an older
        // server's sentence is no word to match).
        for message in ["unavailable", "Topic workbench unavailable", "down", ""] {
            assert_eq!(
                panel_read_refused(&ServerFnError::new(message)),
                Some(Refusal::Unrecognized),
                "{message}"
            );
        }
        // Transport failures stay retryable.
        assert_eq!(
            panel_read_refused(&ServerFnError::Request(
                dioxus::fullstack::RequestError::Request("offline".into())
            )),
            None
        );
        assert_eq!(
            topic_read_refusal(&crate::test_support::coded(
                ideapot_wire::MessageCodeWire::NotFound
            )),
            None
        );
    }

    #[test]
    fn a_refused_panel_read_is_dropped_for_good_and_a_transient_failure_keeps_it() {
        let snapshot = Rc::new(PanelSnapshot {
            data: Rc::new(7_u8),
            cursor: "c1".into(),
            minimum: None,
            reload: 0,
        });
        let ok: ReadResult<PanelSnapshot<u8>> = Ok(snapshot);
        let transient: ReadResult<PanelSnapshot<u8>> = Err(ServerFnError::Response("down".into()));
        let refused: ReadResult<PanelSnapshot<u8>> = Err(crate::test_support::coded(
            ideapot_wire::MessageCodeWire::NotFound,
        ));
        let mut state = ReadState::default();
        state.apply(&ok, panel_read_refused);
        state.apply(&transient, panel_read_refused);
        assert!(state.view(Some(&transient), panel_read_refused).is_some());
        // The bare message the services refuse with drops the read for good.
        state.apply(&refused, panel_read_refused);
        assert!(state.view(Some(&refused), panel_read_refused).is_none());
        state.apply(&transient, panel_read_refused);
        assert!(state.view(Some(&transient), panel_read_refused).is_none());
        assert_eq!(
            state.refusal_in_force(Some(&transient), panel_read_refused),
            Some(Refusal::TopicUnavailable)
        );
        // Only a fresh success ends it.
        state.apply(&ok, panel_read_refused);
        assert!(state.view(Some(&ok), panel_read_refused).is_some());
    }

    #[test]
    fn an_uncoded_server_refusal_of_a_panel_read_drops_what_it_showed() {
        let snapshot = Rc::new(PanelSnapshot {
            data: Rc::new(7_u8),
            cursor: "c1".into(),
            minimum: None,
            reload: 0,
        });
        let ok: ReadResult<PanelSnapshot<u8>> = Ok(snapshot);
        let uncoded: ReadResult<PanelSnapshot<u8>> = Err(ServerFnError::new("down"));
        let transport: ReadResult<PanelSnapshot<u8>> = Err(ServerFnError::Response("down".into()));
        // A transport failure keeps the read; an uncoded server refusal drops
        // it for good, whatever its text says.
        let mut kept = ReadState::default();
        kept.apply(&ok, panel_read_refused);
        kept.apply(&transport, panel_read_refused);
        assert!(kept.view(Some(&transport), panel_read_refused).is_some());
        let mut state = ReadState::default();
        state.apply(&ok, panel_read_refused);
        state.apply(&uncoded, panel_read_refused);
        assert!(state.view(Some(&uncoded), panel_read_refused).is_none());
        assert!(state.last.is_none());
        assert_eq!(state.refusal, Some(Refusal::Unrecognized));
        state.apply(&transport, panel_read_refused);
        assert!(state.view(Some(&transport), panel_read_refused).is_none());
        // Only a fresh success ends it.
        state.apply(&ok, panel_read_refused);
        assert!(state.view(Some(&ok), panel_read_refused).is_some());
    }

    fn status(failed: bool, updating: bool) -> ReadStatus {
        ReadStatus { failed, updating }
    }

    #[test]
    fn a_failed_panel_read_makes_the_header_not_current() {
        use crate::context_header::Freshness;
        let fine = status(false, false);
        // Positive control: nothing failing or under way is current.
        assert_eq!(frame_freshness([fine; 15]), Freshness::Current);
        // A failure of any one of the fourteen reads, the workbench read
        // being fine, is not current.
        for failing in 0..15 {
            let mut reads = [fine; 15];
            reads[failing] = status(true, false);
            assert_eq!(
                frame_freshness(reads),
                Freshness::NotCurrent,
                "read {failing} failed"
            );
        }
        // A read under way is updating, and a failure wins over it.
        for updating in 0..15 {
            let mut reads = [fine; 15];
            reads[updating] = status(false, true);
            assert_eq!(
                frame_freshness(reads),
                Freshness::Updating,
                "read {updating}"
            );
            reads[(updating + 1) % 15] = status(true, false);
            assert_eq!(frame_freshness(reads), Freshness::NotCurrent);
        }
    }

    #[derive(Clone, Copy)]
    struct Probe {
        reload: Signal<u64>,
        understanding_revision: Signal<u64>,
        agreement_revision: Signal<u64>,
        latch: Signal<FrameLatch>,
    }

    async fn offline(
        _topic: String,
        _minimum: Option<String>,
    ) -> Result<ideapot_wire::ReflectedReadWire<u8>, ServerFnError> {
        Err(ServerFnError::Response("down".into()))
    }

    const KINDS: &[ideapot_wire::ChangeKind] = &[ideapot_wire::ChangeKind::Topic];

    /// The two panel reads the way the frame makes them (the same shared hook
    /// the understanding and agreement hooks call, with a fetch that fails at
    /// once).
    #[component]
    fn ReadsHarness() -> Element {
        let probe = use_context::<Probe>();
        let _understanding = use_panel_read(
            FrameRead::Understanding,
            KINDS,
            "topic".into(),
            probe.understanding_revision,
            probe.reload,
            probe.latch,
            offline,
        );
        let _agreement = use_panel_read(
            FrameRead::Agreement,
            KINDS,
            "topic".into(),
            probe.agreement_revision,
            probe.reload,
            probe.latch,
            offline,
        );
        rsx! {}
    }

    fn started(dom: &mut VirtualDom, probe: Probe) -> (u64, u64) {
        for _ in 0..8 {
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
        dom.in_runtime(|| {
            let latch = probe.latch.peek();
            (
                latch.runs[FrameRead::Understanding as usize].started,
                latch.runs[FrameRead::Agreement as usize].started,
            )
        })
    }

    #[test]
    fn read_again_restarts_every_frame_read() {
        let mut dom = VirtualDom::new(ReadsHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || Probe {
            reload: Signal::new(0),
            understanding_revision: Signal::new(0),
            agreement_revision: Signal::new(0),
            latch: Signal::new(FrameLatch::default()),
        });
        dom.provide_root_context(probe);
        let live = dom.in_scope(ScopeId::ROOT, || crate::live_updates::LiveState {
            notification: Signal::new(None),
            epoch: Signal::new(0),
            applied: Signal::new(None),
        });
        dom.provide_root_context(live);
        dom.rebuild_in_place();
        assert_eq!(started(&mut dom, probe), (1, 1));
        // The header's Read again: both reads again.
        dom.in_runtime(|| {
            let mut reload = probe.reload;
            reload += 1;
        });
        assert_eq!(started(&mut dom, probe), (2, 2));
        // A confirmed S-07 submission reads the understanding again only; an
        // S-08 one the agreement only.
        dom.in_runtime(|| {
            let mut revision = probe.understanding_revision;
            revision += 1;
        });
        assert_eq!(started(&mut dom, probe), (3, 2));
        dom.in_runtime(|| {
            let mut revision = probe.agreement_revision;
            revision += 1;
        });
        assert_eq!(started(&mut dom, probe), (3, 3));
    }

    #[derive(Clone, Copy)]
    struct Refuse {
        reload: Signal<u64>,
        latch: Signal<FrameLatch>,
        /// 0: no read is refused, 1: the understanding read, 2: the agreement
        /// read, 3: the concepts read, 4: the impact read, 5: the executions
        /// read, 6: the attention read (7: it fails in passing), 8: the
        /// artifacts read, 9: the handoff read (10: it fails in passing), 11:
        /// the client relay read, 12: the client relay summary read, 13: the
        /// sharing policy read (14: it fails in passing, `denied`), 15: the
        /// client relay read fails in passing, 16: the topic read is refused
        /// by the session that ended.
        refusing: Signal<u8>,
        /// Whether the concepts screen has opened (the concepts read runs).
        concepts_active: Signal<bool>,
        /// Whether the impact screen has opened (the impact and executions
        /// reads run).
        impact_active: Signal<bool>,
        /// Whether the overview or the impact area has opened (the attention
        /// read runs).
        attention_active: Signal<bool>,
        /// Whether a screen of the artifacts area has opened (the artifacts
        /// and handoff reads run).
        artifacts_active: Signal<bool>,
    }

    /// Which of the S-11 and S-12 screens have opened (their reads run);
    /// none unless a test provides it.
    #[derive(Clone, Copy)]
    struct RelayOpened {
        client_relay: Signal<bool>,
        relay_summary: Signal<bool>,
        settings: Signal<bool>,
    }

    fn relay_opened(client_relay: bool, relay_summary: bool, settings: bool) -> RelayOpened {
        RelayOpened {
            client_relay: Signal::new(client_relay),
            relay_summary: Signal::new(relay_summary),
            settings: Signal::new(settings),
        }
    }

    thread_local! {
        /// Whether the summary and policy reads of [`RefusalHarness`] hold
        /// their answers back, and the wakers of the answers held.
        static HELD: std::cell::RefCell<(bool, Vec<std::task::Waker>)> =
            const { std::cell::RefCell::new((false, Vec::new())) };
    }

    thread_local! {
        /// Whether the topic and workbench reads of [`RefusalHarness`] hold
        /// their answers back, and the wakers of the answers held.
        static HELD_FRAME: std::cell::RefCell<(bool, Vec<std::task::Waker>)> =
            const { std::cell::RefCell::new((false, Vec::new())) };
    }

    /// Holds the answers of the topic and workbench reads started from now
    /// on (`true`) until it is called with `false`.
    fn hold_frame_answers(hold: bool) {
        HELD_FRAME.with(|held| {
            let mut held = held.borrow_mut();
            held.0 = hold;
            if !hold {
                held.1.drain(..).for_each(std::task::Waker::wake);
            }
        });
    }

    /// Waits while the frame's answers are held, if they were when the read
    /// started.
    fn held_frame_answer() -> impl Future<Output = ()> {
        let held = HELD_FRAME.with(|held| held.borrow().0);
        std::future::poll_fn(move |cx| {
            HELD_FRAME.with(|state| {
                let mut state = state.borrow_mut();
                if held && state.0 {
                    state.1.push(cx.waker().clone());
                    std::task::Poll::Pending
                } else {
                    std::task::Poll::Ready(())
                }
            })
        })
    }

    /// Holds the answers of the summary and policy reads started from now on
    /// (`true`) until it is called with `false`.
    fn hold_answers(hold: bool) {
        HELD.with(|held| {
            let mut held = held.borrow_mut();
            held.0 = hold;
            if !hold {
                held.1.drain(..).for_each(std::task::Waker::wake);
            }
        });
    }

    /// Waits while the answers are held (see [`hold_answers`]), if they were
    /// when the read started.
    fn held_answer() -> impl Future<Output = ()> {
        let held = HELD.with(|held| held.borrow().0);
        std::future::poll_fn(move |cx| {
            HELD.with(|state| {
                let mut state = state.borrow_mut();
                if held && state.0 {
                    state.1.push(cx.waker().clone());
                    std::task::Poll::Pending
                } else {
                    std::task::Poll::Ready(())
                }
            })
        })
    }

    /// The frame's panel reads, forms and refusal reaction, with a draft in
    /// each store, drawn as the facts the tests read.
    #[component]
    fn RefusalHarness() -> Element {
        let probe = use_context::<Refuse>();
        let understanding_revision = use_signal(|| 0_u64);
        let agreement_revision = use_signal(|| 0_u64);
        let refusing = probe.refusing;
        // A topic id the live changes can name.
        let topic = concepts_topic().to_string();
        // The topic and the workbench reads always run and answer (16: the
        // topic read is refused by the session that ended).
        let topic_read = use_topic_read_from(
            topic.clone(),
            ReadTriggers {
                revision: use_signal(|| 0_u64),
                reload: probe.reload,
                active: None,
            },
            probe.latch,
            move |_topic: String, _minimum: Option<String>| {
                let held = held_frame_answer();
                async move {
                    held.await;
                    if *refusing.peek() == 16 {
                        Err(ServerFnError::ServerError {
                            message: "unauthenticated".into(),
                            code: 401,
                            details: None,
                        })
                    } else {
                        Ok(ideapot_wire::ReflectedReadWire::Ready {
                            value: (
                                concepts_topic().to_string(),
                                "Pilot evidence".to_owned(),
                                "Check the pilot".to_owned(),
                                None,
                            ),
                            cursor: "c1".into(),
                        })
                    }
                }
            },
        );
        let topic_refusal = match &*topic_read.read_unchecked() {
            Some(Err(error)) => topic_read_refusal(error),
            _ => None,
        };
        let _workbench_read = crate::workbench::use_workbench_read_from(
            topic.clone(),
            use_signal(|| None),
            use_signal(|| 0_u64),
            probe.reload,
            use_signal(|| None),
            probe.latch,
            |_topic: String, _minimum: Option<String>| {
                let held = held_frame_answer();
                async move {
                    held.await;
                    Ok(ideapot_wire::ReflectedReadWire::Ready {
                        value: crate::form::tests::fixtures::topic_data(vec![]),
                        cursor: "c1".into(),
                    })
                }
            },
        );
        let understanding = use_panel_read(
            FrameRead::Understanding,
            KINDS,
            topic.clone(),
            understanding_revision,
            probe.reload,
            probe.latch,
            move |_topic: String, _minimum: Option<String>| async move {
                if *refusing.peek() == 1 {
                    Err(coded())
                } else {
                    Ok(ideapot_wire::ReflectedReadWire::Ready {
                        value: crate::member_states::tests::understanding(),
                        cursor: "c1".into(),
                    })
                }
            },
        );
        let agreement = use_panel_read(
            FrameRead::Agreement,
            KINDS,
            topic.clone(),
            agreement_revision,
            probe.reload,
            probe.latch,
            move |_topic: String, _minimum: Option<String>| async move {
                if *refusing.peek() == 2 {
                    Err(coded())
                } else {
                    Ok(ideapot_wire::ReflectedReadWire::Ready {
                        value: crate::member_states::tests::agreement(vec![]),
                        cursor: "c1".into(),
                    })
                }
            },
        );
        let concepts = crate::relation_list::use_concepts_read_from(
            topic.clone(),
            use_signal(|| 0_u64),
            probe.reload,
            probe.latch,
            probe.concepts_active,
            move |_topic: String, _minimum: Option<String>| async move {
                if *refusing.peek() == 3 {
                    Err(coded())
                } else {
                    Ok(ideapot_wire::ReflectedReadWire::Ready {
                        value: crate::form::tests::concepts_read(),
                        cursor: "c1".into(),
                    })
                }
            },
        );
        let impact_triggers = ReadTriggers {
            revision: use_signal(|| 0_u64),
            reload: probe.reload,
            active: Some(probe.impact_active),
        };
        let held_impact = try_use_context::<HeldImpact>();
        let impact = use_impact_read_from(
            topic.clone(),
            impact_triggers,
            probe.latch,
            move |_topic: String, minimum: Option<String>| async move {
                if let Some(HeldImpact(name)) = held_impact {
                    return crate::live_updates::held_reads::read(name, minimum, |_| {
                        crate::form::tests::impact_read()
                    })
                    .await;
                }
                if *refusing.peek() == 4 {
                    Err(coded())
                } else {
                    Ok(ideapot_wire::ReflectedReadWire::Ready {
                        value: crate::form::tests::impact_read(),
                        cursor: "c1".into(),
                    })
                }
            },
        );
        let executions = use_executions_read_from(
            topic.clone(),
            impact_triggers,
            probe.latch,
            move |_topic: String, _minimum: Option<String>| async move {
                if *refusing.peek() == 5 {
                    // The bare message the service refuses with.
                    Err(crate::test_support::coded(
                        ideapot_wire::MessageCodeWire::NotFound,
                    ))
                } else {
                    Ok(ideapot_wire::ReflectedReadWire::Ready {
                        value: crate::form::tests::executions_read(),
                        cursor: "c1".into(),
                    })
                }
            },
        );
        let attention = crate::attention::use_topic_attention_from(
            topic.clone(),
            probe.reload,
            probe.latch,
            probe.attention_active,
            move |_topic: String, _minimum: Option<String>| async move {
                if *refusing.peek() == 6 {
                    Err(coded())
                } else if *refusing.peek() == 7 {
                    Err(ServerFnError::Response("down".into()))
                } else {
                    Ok(ideapot_wire::ReflectedReadWire::Ready {
                        value: crate::attention::fixtures::list(
                            Some(concepts_topic()),
                            crate::attention::fixtures::immediate(),
                            vec![crate::attention::fixtures::item(
                                "a",
                                ideapot_wire::AttentionCategoryWire::ExpertRequests,
                                1,
                            )],
                        ),
                        cursor: "c1".into(),
                    })
                }
            },
        );
        let artifacts_triggers = ReadTriggers {
            revision: use_signal(|| 0_u64),
            reload: probe.reload,
            active: Some(probe.artifacts_active),
        };
        let artifacts = use_artifacts_read_from(
            topic.clone(),
            artifacts_triggers,
            probe.latch,
            move |_topic: String, _minimum: Option<String>| async move {
                if *refusing.peek() == 8 {
                    Err(coded())
                } else {
                    Ok(ideapot_wire::ReflectedReadWire::Ready {
                        value: crate::form::tests::artifacts_read(),
                        cursor: "c1".into(),
                    })
                }
            },
        );
        let handoff_read = use_handoff_read_from(
            topic.clone(),
            artifacts_triggers,
            probe.latch,
            move |_topic: String, _minimum: Option<String>| async move {
                if *refusing.peek() == 9 {
                    // The bare message the service refuses with.
                    Err(crate::test_support::coded(
                        ideapot_wire::MessageCodeWire::NotFound,
                    ))
                } else if *refusing.peek() == 10 {
                    Err(ServerFnError::Response("down".into()))
                } else {
                    Ok(ideapot_wire::ReflectedReadWire::Ready {
                        value: crate::form::tests::handoff_read(),
                        cursor: "c1".into(),
                    })
                }
            },
        );
        let provided = try_use_context::<RelayOpened>();
        let opened = use_hook(|| provided.unwrap_or_else(|| relay_opened(false, false, false)));
        let client_relay = use_client_relay_read_from(
            topic.clone(),
            ReadTriggers {
                revision: use_signal(|| 0_u64),
                reload: probe.reload,
                active: Some(opened.client_relay),
            },
            probe.latch,
            move |_topic: String, _minimum: Option<String>| async move {
                match *refusing.peek() {
                    11 => Err(coded()),
                    15 => Err(ServerFnError::Response("down".into())),
                    _ => Ok(ideapot_wire::ReflectedReadWire::Ready {
                        value: crate::form::tests::client_relay_read(),
                        cursor: "c1".into(),
                    }),
                }
            },
        );
        let client_relay_summary = use_relay_summary_read_from(
            topic.clone(),
            ReadTriggers {
                revision: use_signal(|| 0_u64),
                reload: probe.reload,
                active: Some(opened.relay_summary),
            },
            probe.latch,
            move |_topic: String, _minimum: Option<String>| {
                // The answer is the one due when the read started.
                let refused = *refusing.peek() == 12;
                let held = held_answer();
                async move {
                    held.await;
                    if refused {
                        // The bare message the service refuses with.
                        Err(crate::test_support::coded(
                            ideapot_wire::MessageCodeWire::NotFound,
                        ))
                    } else {
                        Ok(ideapot_wire::ReflectedReadWire::Ready {
                            value: relay_summary_read(),
                            cursor: "c1".into(),
                        })
                    }
                }
            },
        );
        // The connector scopes read of the settings screen never opens here.
        let connector_scopes = use_connector_scopes_read_from(
            topic.clone(),
            ReadTriggers {
                revision: use_signal(|| 0_u64),
                reload: probe.reload,
                active: Some(use_signal(|| false)),
            },
            probe.latch,
            |_topic: String, _minimum: Option<String>| {
                std::future::pending::<
                    Result<ideapot_wire::ReflectedReadWire<ConnectorScopesWire>, ServerFnError>,
                >()
            },
        );
        let sharing_policy = use_sharing_policy_read_from(
            topic,
            ReadTriggers {
                revision: use_signal(|| 0_u64),
                reload: probe.reload,
                active: Some(opened.settings),
            },
            probe.latch,
            move |_topic: String| {
                let answer = *refusing.peek();
                let held = held_answer();
                async move {
                    held.await;
                    match answer {
                        // The bare message the server refuses a non-member with.
                        13 => Err(crate::test_support::coded(
                            ideapot_wire::MessageCodeWire::NotFound,
                        )),
                        14 => Err(ServerFnError::Response("denied".into())),
                        _ => Ok(crate::form::tests::sharing_policy_read()),
                    }
                }
            },
        );
        let understanding_forms =
            crate::understanding_forms::use_understanding_forms(understanding_revision);
        let agreement_forms = crate::agreement_forms::use_agreement_forms(agreement_revision);
        let concept_forms = crate::concept_forms::use_concept_forms(use_signal(|| 0_u64));
        let impact_forms =
            crate::impact_forms::use_impact_forms(use_signal(|| 0_u64), agreement_revision);
        let assistant = crate::private_facilitator::use_assistant_state();
        let sharing =
            crate::sharing_preview::use_sharing_state(assistant.session, use_signal(|| 0_u64));
        let expert = crate::expert_records::use_expert_state(assistant.session_revision);
        let suggestions = crate::wording_suggestions::use_suggestion_state(assistant.session);
        let open = use_signal(|| true);
        let key = Uuid::from_u128(9);
        // A draft in every store the refusal must clear.
        use_hook(|| {
            let mut open = understanding_forms.stance.slot(key).on_demand;
            open.write().open = true;
            let mut open = agreement_forms.statement.slot(key).on_demand;
            open.write().open = true;
            let mut official = agreement_forms.officialization;
            official.write().pending = true;
            // The panel: a question draft, a session, a chosen item and the
            // open flag.
            let mut question = assistant.forms.ask.slot(Uuid::nil()).model;
            question.write().draft.question = "What matters?".into();
            let mut session = assistant.session;
            session.set(Some(crate::form::tests::session_read()));
            let mut selection = sharing.selection;
            selection.set(vec![ideapot_wire::ShareSelectionWire::Material {
                material_id: key,
            }]);
            // The expert requests and the checks: an open composer, the
            // sentences of both lists, a check being written and a review's
            // count.
            let mut composing = expert.composing;
            composing.set(Some(crate::expert_forms::ExpertDraft {
                index: 0,
                turn_id: key.to_string(),
                question: String::new(),
                reason: String::new(),
                prefilled: false,
            }));
            let mut notice = expert.notice;
            notice.set(Some(crate::expert_records::SentNotice::Withdrawn));
            let mut outcome = expert.incoming_outcome;
            outcome.set(Some(crate::expert_records::IncomingOutcome::Withdrawn(key)));
            let mut check = assistant.checks.breadth.slot(Uuid::nil()).model;
            check
                .write()
                .draft
                .areas
                .push(crate::breadth_depth::AreaDraft {
                    uid: 0,
                    label: "Cost".into(),
                    high: false,
                });
            let mut adopting = assistant.checks.adopting;
            adopting.write().insert(key, 2);
            // A suggestion request whose outcome is unknown, and a replacement
            // waiting to be confirmed.
            let mut request = suggestions.request;
            request.write().unknown = true;
            let mut confirm = suggestions.confirm;
            confirm.set(Some(2));
            // A typed concept, an open meaning form and a confirmed
            // correction's sentence.
            let mut created = concept_forms.create.slot(Uuid::nil()).model;
            created.write().draft.term = "Account".into();
            let mut adding = concept_forms.add.slot(key).on_demand;
            adding.write().open = true;
            let mut corrected = concept_forms.corrected;
            corrected.write().insert(1, 2);
            // A read mark whose answer was lost: its request and its failure
            // line.
            attention.marks.seed_unconfirmed(
                crate::attention::AttentionPart::List,
                ideapot_wire::MarkAttentionReadWire {
                    command_id: Uuid::from_u128(1),
                    topic_id: Some(concepts_topic()),
                    item_keys: vec!["a".repeat(64)],
                },
            );
        });
        let purge = use_callback(|_: Refusal| {});
        let refusal = use_frame_refusal(
            topic_refusal,
            None,
            PanelFrame {
                understanding,
                agreement,
                concepts,
                impact,
                executions,
                artifacts,
                handoff_read,
                client_relay,
                client_relay_summary,
                sharing_policy,
                connector_scopes,
                understanding_forms,
                agreement_forms,
                concept_forms,
                impact_forms,
                artifact_forms: crate::artifact_forms::use_artifact_forms(use_signal(|| 0_u64)),
                client_relay_forms: crate::client_relay_forms::use_client_relay_forms(use_signal(
                    || 0_u64,
                )),
                settings_forms: crate::settings_forms::use_settings_forms(use_signal(|| 0_u64)),
                handoff: crate::handoff_forms::use_idle_handoff("topic".into()),
                assistant,
                sharing,
                expert,
                suggestions,
                open,
                attention,
            },
            probe.latch,
            purge,
        );
        // As the frame does: the shell is told (when a test provides one).
        use_refusal_told_to_shell(&concepts_topic().to_string(), refusal.is_some());
        let stance_open = understanding_forms.stance.slot(key).on_demand.read().open;
        let statement_open = agreement_forms.statement.slot(key).on_demand.read().open;
        let pending = agreement_forms.officialization.read().pending;
        let question = assistant
            .forms
            .ask
            .slot(Uuid::nil())
            .model
            .read()
            .draft
            .question
            .clone();
        let session = assistant.session.read().is_some();
        let selection = sharing.selection.read().len();
        let open = open();
        let composing = expert.composing.read().is_some();
        let notice = expert.notice.read().is_some();
        let outcome = expert.incoming_outcome.read().is_some();
        let check_draft = assistant
            .checks
            .breadth
            .slot(Uuid::nil())
            .model
            .read()
            .draft
            .areas
            .len();
        let adopting = assistant.checks.adopting.read().len();
        let suggestion = suggestions.request.read().unknown;
        let confirm = suggestions.confirm.read().is_some();
        let concept_term = concept_forms
            .create
            .slot(Uuid::nil())
            .model
            .read()
            .draft
            .term
            .clone();
        let concept_add_open = concept_forms.add.slot(key).on_demand.read().open;
        let corrected = concept_forms.corrected.read().len();
        let marks_line = attention.marks.describe();
        let seen_line = attention.seen.read().is_some();
        let announcement_line = attention.announcement.read().clone();
        rsx! {
            p {
                "refusal={refusal:?} understanding={understanding.snapshot().is_some()} agreement={agreement.snapshot().is_some()} stance_open={stance_open} statement_open={statement_open} pending={pending} question={question} session={session} selection={selection} open={open} composing={composing} notice={notice} outcome={outcome} check_draft={check_draft} adopting={adopting} suggestion={suggestion} confirm={confirm} concepts={concepts.snapshot().is_some()} concept_term={concept_term} concept_add_open={concept_add_open} corrected={corrected} impact={impact.snapshot().is_some()} executions={executions.snapshot().is_some()} attention={attention.read.snapshot().is_some()} marks=[{marks_line}] seen={seen_line} announcement={announcement_line} artifacts={artifacts.snapshot().is_some()} handoff={handoff_read.snapshot().is_some()} client_relay={client_relay.snapshot().is_some()} relay_summary={client_relay_summary.snapshot().is_some()} sharing_policy={sharing_policy.snapshot().is_some()}"
            }
        }
    }

    async fn settled(dom: &mut VirtualDom) -> String {
        // Drives the reads' tasks; `wait_for_work` alone never returns once
        // nothing is left to do.
        for _ in 0..12 {
            tokio::select! {
                biased;
                () = dom.wait_for_work() => {}
                () = tokio::task::yield_now() => {}
            }
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
        dioxus_ssr::render(dom)
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_coded_refusal_of_either_panel_read_clears_the_frame_and_its_forms() {
        for refusing in [1_u8, 2_u8] {
            let mut dom = VirtualDom::new(RefusalHarness);
            let probe = dom.in_scope(ScopeId::ROOT, || Refuse {
                reload: Signal::new(0),
                latch: Signal::new(FrameLatch::default()),
                refusing: Signal::new(0),
                concepts_active: Signal::new(false),
                impact_active: Signal::new(false),
                attention_active: Signal::new(false),
                artifacts_active: Signal::new(false),
            });
            dom.provide_root_context(probe);
            let live = dom.in_scope(ScopeId::ROOT, || crate::live_updates::LiveState {
                notification: Signal::new(None),
                epoch: Signal::new(0),
                applied: Signal::new(None),
            });
            dom.provide_root_context(live);
            dom.rebuild_in_place();
            // Positive control: both reads applied, the drafts are there, no
            // refusal.
            let before = settled(&mut dom).await;
            assert!(
                before.contains("refusal=None understanding=true agreement=true stance_open=true statement_open=true pending=true question=What matters? session=true selection=1 open=true composing=true notice=true outcome=true check_draft=1 adopting=1 suggestion=true confirm=true"),
                "{before}"
            );
            // The panel read is refused: the refusal screen's refusal is in
            // force, BOTH reads are dropped (the frame has one refusal) and
            // both forms' states are cleared.
            dom.in_runtime(|| {
                let (mut refusing_signal, mut reload) = (probe.refusing, probe.reload);
                refusing_signal.set(refusing);
                reload += 1;
            });
            let after = settled(&mut dom).await;
            assert!(
                after.contains("refusal=Some(TopicUnavailable) understanding=false agreement=false stance_open=false statement_open=false pending=false question= session=false selection=0 open=false composing=false notice=false outcome=false check_draft=0 adopting=0 suggestion=false confirm=false"),
                "refusing {refusing}: {after}"
            );
            assert!(dom.in_runtime(|| probe.latch.peek().in_force()).is_some());
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_coded_refusal_of_the_concepts_read_clears_the_frame_and_its_forms() {
        let mut dom = VirtualDom::new(RefusalHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || Refuse {
            reload: Signal::new(0),
            latch: Signal::new(FrameLatch::default()),
            refusing: Signal::new(0),
            concepts_active: Signal::new(true),
            impact_active: Signal::new(false),
            attention_active: Signal::new(false),
            artifacts_active: Signal::new(false),
        });
        dom.provide_root_context(probe);
        let live = dom.in_scope(ScopeId::ROOT, || crate::live_updates::LiveState {
            notification: Signal::new(None),
            epoch: Signal::new(0),
            applied: Signal::new(None),
        });
        dom.provide_root_context(live);
        dom.rebuild_in_place();
        // Positive control: every read applied (the concepts read too), the
        // drafts are there, no refusal.
        let before = settled(&mut dom).await;
        assert!(
            before.contains("refusal=None understanding=true agreement=true stance_open=true statement_open=true pending=true question=What matters? session=true selection=1 open=true composing=true notice=true outcome=true check_draft=1 adopting=1 suggestion=true confirm=true concepts=true concept_term=Account concept_add_open=true corrected=1"),
            "{before}"
        );
        // The concepts read alone is refused (the bare server refusal's code):
        // the frame's one refusal is in force, every read is dropped and every
        // store the frame keeps is cleared.
        dom.in_runtime(|| {
            let (mut refusing, mut reload) = (probe.refusing, probe.reload);
            refusing.set(3);
            reload += 1;
        });
        let after = settled(&mut dom).await;
        assert!(
            after.contains("refusal=Some(TopicUnavailable) understanding=false agreement=false stance_open=false statement_open=false pending=false question= session=false selection=0 open=false composing=false notice=false outcome=false check_draft=0 adopting=0 suggestion=false confirm=false concepts=false concept_term= concept_add_open=false corrected=0"),
            "{after}"
        );
        assert!(dom.in_runtime(|| probe.latch.peek().in_force()).is_some());
        // And a refusal of another read drops the concepts read with the rest.
        for refusing in [1_u8, 2_u8] {
            let mut dom = VirtualDom::new(RefusalHarness);
            let probe = dom.in_scope(ScopeId::ROOT, || Refuse {
                reload: Signal::new(0),
                latch: Signal::new(FrameLatch::default()),
                refusing: Signal::new(0),
                concepts_active: Signal::new(true),
                impact_active: Signal::new(false),
                attention_active: Signal::new(false),
                artifacts_active: Signal::new(false),
            });
            dom.provide_root_context(probe);
            dom.provide_root_context(live);
            dom.rebuild_in_place();
            assert!(settled(&mut dom).await.contains("concepts=true"));
            dom.in_runtime(|| {
                let (mut refusing_signal, mut reload) = (probe.refusing, probe.reload);
                refusing_signal.set(refusing);
                reload += 1;
            });
            let after = settled(&mut dom).await;
            assert!(
                after.contains("refusal=Some(TopicUnavailable)")
                    && after.contains("concepts=false"),
                "refusing {refusing}: {after}"
            );
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_refusal_lifts_once_the_reads_that_ran_succeed_again_whether_or_not_the_concepts_screen_opened(
    ) {
        for concepts_active in [false, true] {
            let mut dom = VirtualDom::new(RefusalHarness);
            let probe = dom.in_scope(ScopeId::ROOT, || Refuse {
                reload: Signal::new(0),
                latch: Signal::new(FrameLatch::default()),
                refusing: Signal::new(0),
                concepts_active: Signal::new(concepts_active),
                impact_active: Signal::new(false),
                attention_active: Signal::new(false),
                artifacts_active: Signal::new(false),
            });
            dom.provide_root_context(probe);
            let live = dom.in_scope(ScopeId::ROOT, || crate::live_updates::LiveState {
                notification: Signal::new(None),
                epoch: Signal::new(0),
                applied: Signal::new(None),
            });
            dom.provide_root_context(live);
            dom.rebuild_in_place();
            let before = settled(&mut dom).await;
            assert!(
                before.contains("refusal=None understanding=true agreement=true")
                    && before.contains(&format!("concepts={concepts_active}")),
                "concepts read started {concepts_active}: {before}"
            );
            // The member is removed: a read of the frame is refused, the
            // frame shows its refusal.
            dom.in_runtime(|| {
                let (mut refusing, mut reload) = (probe.refusing, probe.reload);
                refusing.set(1);
                reload += 1;
            });
            let refused = settled(&mut dom).await;
            assert!(
                refused
                    .contains("refusal=Some(TopicUnavailable) understanding=false agreement=false"),
                "concepts read started {concepts_active}: {refused}"
            );
            // The member is admitted again: every read that runs answers
            // again and the frame shows the topic, the concepts read too once
            // its screen had opened; a concepts read that never started holds
            // nothing back.
            dom.in_runtime(|| {
                let (mut refusing, mut reload) = (probe.refusing, probe.reload);
                refusing.set(0);
                reload += 1;
            });
            let recovered = settled(&mut dom).await;
            assert!(
                recovered.contains("refusal=None understanding=true agreement=true")
                    && recovered.contains(&format!("concepts={concepts_active}")),
                "concepts read started {concepts_active}: {recovered}"
            );
            assert!(dom.in_runtime(|| probe.latch.peek().in_force()).is_none());
        }
    }

    /// The shell over the frame's reads: its topic list holds the topic (the
    /// list read again after a removal has not answered), drawn as the title
    /// the navigation, the context header and the page title would name, on
    /// the concepts screen or the impact screen.
    #[component]
    fn ShellHarness(impact: bool) -> Element {
        let topic = concepts_topic();
        use_context_provider(|| {
            crate::workspace_nav::SeededTopicList(vec![ideapot_wire::TopicListItemWire {
                topic_id: topic,
                title: "Pilot evidence".into(),
                version: 1,
                cursor: "c1".into(),
            }])
        });
        let refused = use_signal(|| None::<String>);
        use_context_provider(|| RefusedTopic(refused));
        let route = if impact {
            crate::routes::Route::ImpactReview {
                topic_id: topic.to_string(),
            }
        } else {
            crate::routes::Route::Concepts {
                topic_id: topic.to_string(),
            }
        };
        let topics = crate::workspace_nav::use_topic_list(&route, Some(topic.to_string()));
        let title = crate::workspace_nav::nav_model(&route, topics.as_deref())
            .topic_title()
            .unwrap_or_default();
        rsx! {
            p { "title={title}" }
            RefusalHarness {}
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_coded_refusal_of_the_concepts_read_names_the_topic_nowhere_in_the_shell() {
        let mut dom = VirtualDom::new_with_props(ShellHarness, ShellHarnessProps { impact: false });
        let probe = dom.in_scope(ScopeId::ROOT, || Refuse {
            reload: Signal::new(0),
            latch: Signal::new(FrameLatch::default()),
            refusing: Signal::new(0),
            concepts_active: Signal::new(true),
            impact_active: Signal::new(false),
            attention_active: Signal::new(false),
            artifacts_active: Signal::new(false),
        });
        dom.provide_root_context(probe);
        let live = dom.in_scope(ScopeId::ROOT, || crate::live_updates::LiveState {
            notification: Signal::new(None),
            epoch: Signal::new(0),
            applied: Signal::new(None),
        });
        dom.provide_root_context(live);
        dom.rebuild_in_place();
        // Positive control: the topic is accessible, the shell names it.
        let before = settled(&mut dom).await;
        assert!(
            before.contains("title=Pilot evidence") && before.contains("refusal=None"),
            "{before}"
        );
        // The concepts read is refused by code: the frame shows its refusal and
        // the shell names the topic nowhere, though its list still holds it.
        dom.in_runtime(|| {
            let (mut refusing, mut reload) = (probe.refusing, probe.reload);
            refusing.set(3);
            reload += 1;
        });
        let refused = settled(&mut dom).await;
        assert!(
            refused.contains("<p>title=</p>")
                && refused.contains("refusal=Some(TopicUnavailable)")
                && !refused.contains("Pilot evidence")
                && !refused.contains(&concepts_topic().to_string()),
            "{refused}"
        );
        // Admitted again: the refusal lifts and the shell names the topic.
        dom.in_runtime(|| {
            let (mut refusing, mut reload) = (probe.refusing, probe.reload);
            refusing.set(0);
            reload += 1;
        });
        let recovered = settled(&mut dom).await;
        assert!(
            recovered.contains("title=Pilot evidence") && recovered.contains("refusal=None"),
            "{recovered}"
        );
    }

    fn live_state() -> crate::live_updates::LiveState {
        crate::live_updates::LiveState {
            notification: Signal::new(None),
            epoch: Signal::new(0),
            applied: Signal::new(None),
        }
    }

    /// The refusal harness with the impact screen opened or not.
    fn refusal_dom(impact_active: bool) -> (VirtualDom, Refuse) {
        let (dom, probe, _) = refusal_harness(impact_active, None);
        (dom, probe)
    }

    #[derive(Clone, Copy)]
    struct HeldImpact(&'static str);

    fn refusal_harness(
        impact_active: bool,
        held: Option<HeldImpact>,
    ) -> (VirtualDom, Refuse, crate::live_updates::LiveState) {
        let mut dom = VirtualDom::new(RefusalHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || Refuse {
            reload: Signal::new(0),
            latch: Signal::new(FrameLatch::default()),
            refusing: Signal::new(0),
            concepts_active: Signal::new(false),
            impact_active: Signal::new(impact_active),
            attention_active: Signal::new(false),
            artifacts_active: Signal::new(false),
        });
        dom.provide_root_context(probe);
        if let Some(held) = held {
            dom.provide_root_context(held);
        }
        let live = dom.in_scope(ScopeId::ROOT, live_state);
        dom.provide_root_context(live);
        dom.rebuild_in_place();
        (dom, probe, live)
    }

    fn refuse_with(dom: &mut VirtualDom, probe: Refuse, refusing: u8) {
        dom.in_runtime(|| {
            let (mut refusing_signal, mut reload) = (probe.refusing, probe.reload);
            refusing_signal.set(refusing);
            reload += 1;
        });
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_superseded_panel_refusal_purges_the_frame_before_a_transient_failure() {
        use crate::live_updates::held_reads;
        let name = "superseded impact refusal";
        let (mut dom, probe, live) = refusal_harness(true, Some(HeldImpact(name)));
        let notify = |dom: &mut VirtualDom, cursor: &str| {
            held_reads::notify(
                dom,
                live,
                ideapot_wire::ChangeKind::Claim,
                concepts_topic(),
                cursor,
            );
        };
        held_reads::drive(&mut dom).await;
        held_reads::answer(name);
        let original = settled(&mut dom).await;
        assert!(original.contains("refusal=None understanding=true"));
        assert!(original.contains("question=What matters?") && original.contains("impact=true"));
        notify(&mut dom, "c1");
        held_reads::drive(&mut dom).await;
        notify(&mut dom, "c2");
        held_reads::drive(&mut dom).await;
        assert_eq!(held_reads::sent(name), [None, Some("c1".into())]);
        held_reads::fail(name, ideapot_wire::MessageCodeWire::TopicUnavailable);
        let refused = settled(&mut dom).await;
        assert!(refused.contains("refusal=Some(TopicUnavailable) understanding=false"));
        assert!(refused.contains("question= session=false") && refused.contains("impact=false"));
        assert_eq!(
            held_reads::sent(name),
            [None, Some("c1".into()), Some("c2".into())]
        );
        held_reads::fail(name, ideapot_wire::MessageCodeWire::Unavailable);
        let unavailable = settled(&mut dom).await;
        assert!(unavailable.contains("refusal=Some(TopicUnavailable) understanding=false"));
        assert!(
            unavailable.contains("question= session=false") && unavailable.contains("impact=false")
        );
        assert!(dom.in_runtime(|| probe.latch.peek().in_force().is_some()));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn repeated_identical_panel_refusals_are_consumed_before_access_returns() {
        use crate::live_updates::held_reads;
        let name = "repeated impact refusal reports";
        let (mut dom, probe, live) = refusal_harness(true, Some(HeldImpact(name)));
        held_reads::drive(&mut dom).await;
        held_reads::answer(name);
        assert!(settled(&mut dom).await.contains("refusal=None"));
        held_reads::notify(
            &mut dom,
            live,
            ideapot_wire::ChangeKind::Claim,
            concepts_topic(),
            "c1",
        );
        held_reads::drive(&mut dom).await;

        for sent in 2..=3 {
            // An explicit reload supersedes even a held recovery attempt.
            assert_eq!(held_reads::sent(name).len(), sent);
            refuse_with(&mut dom, probe, 0);
            held_reads::drive(&mut dom).await;
            held_reads::fail(name, ideapot_wire::MessageCodeWire::TopicUnavailable);
            let refused = settled(&mut dom).await;
            assert!(
                refused.contains("refusal=Some(TopicUnavailable)"),
                "{refused}"
            );
            assert!(dom.in_runtime(|| probe.latch.peek().reported.is_none()));
            assert_eq!(held_reads::on_the_wire(name), 1);
        }
        held_reads::answer(name);
        let restored = settled(&mut dom).await;
        assert!(
            restored.contains("refusal=None understanding=true")
                && restored.contains("impact=true"),
            "{restored}"
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_panel_refusal_from_before_the_reset_does_not_purge_the_frame() {
        use crate::live_updates::held_reads;
        let name = "impact refusal from previous epoch";
        let (mut dom, probe, live) = refusal_harness(true, Some(HeldImpact(name)));
        held_reads::drive(&mut dom).await;
        held_reads::answer(name);
        assert!(settled(&mut dom).await.contains("impact=true"));
        held_reads::notify(
            &mut dom,
            live,
            ideapot_wire::ChangeKind::Claim,
            concepts_topic(),
            "old",
        );
        held_reads::drive(&mut dom).await;
        held_reads::reset(&mut dom, live);
        held_reads::drive(&mut dom).await;
        held_reads::fail(name, ideapot_wire::MessageCodeWire::TopicUnavailable);
        let healthy = settled(&mut dom).await;
        assert!(healthy.contains("refusal=None") && healthy.contains("question=What matters?"));
        assert_eq!(held_reads::on_the_wire(name), 1);
        held_reads::answer(name);
        assert!(settled(&mut dom).await.contains("impact=true"));
        assert!(dom.in_runtime(|| probe.latch.peek().in_force().is_none()));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn post_refusal_panel_recovery_finishes_while_notifications_continue() {
        use crate::live_updates::held_reads;
        let name = "impact recovery under live changes";
        let (mut dom, probe, live) = refusal_harness(true, Some(HeldImpact(name)));
        held_reads::drive(&mut dom).await;
        // The impact read is still on the wire when understanding refuses.
        refuse_with(&mut dom, probe, 1);
        assert!(settled(&mut dom)
            .await
            .contains("refusal=Some(TopicUnavailable)"));
        held_reads::answer(name);
        assert!(settled(&mut dom)
            .await
            .contains("refusal=Some(TopicUnavailable)"));
        // The read already queued by the refusal can fail without recovery.
        assert_eq!(held_reads::on_the_wire(name), 1);
        held_reads::fail(name, ideapot_wire::MessageCodeWire::Unavailable);
        held_reads::drive(&mut dom).await;
        dom.in_runtime(|| {
            let mut refusing = probe.refusing;
            refusing.set(0);
        });
        // Access returns. Subsequent topic notifications must not continually
        // cancel the eligible recovery attempt.
        let notify = |dom: &mut VirtualDom, cursor: &str| {
            held_reads::notify(
                dom,
                live,
                ideapot_wire::ChangeKind::Topic,
                concepts_topic(),
                cursor,
            );
        };
        for cursor in ["rejoin", "c2", "c3"] {
            notify(&mut dom, cursor);
            let refused = settled(&mut dom).await;
            assert!(
                refused.contains("refusal=Some(TopicUnavailable)"),
                "{refused}"
            );
            assert_eq!(held_reads::on_the_wire(name), 1);
        }
        assert_eq!(held_reads::sent(name), [None, None, Some("rejoin".into())]);
        held_reads::answer(name);
        let recovered = settled(&mut dom).await;
        assert!(
            recovered.contains("refusal=None") && recovered.contains("impact=true"),
            "{recovered}"
        );
        assert_eq!(
            held_reads::sent(name),
            [None, None, Some("rejoin".into()), Some("c3".into())]
        );
        held_reads::answer(name);
        held_reads::drive(&mut dom).await;
        assert!(dom.in_runtime(|| probe.latch.peek().in_force().is_none()));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_refused_impact_or_executions_read_refuses_the_whole_frame() {
        // 4: the impact read refused by code; 5: the executions read refused
        // with the bare message its service refuses with.
        for refusing in [4_u8, 5_u8] {
            let (mut dom, probe) = refusal_dom(true);
            // Positive control: every read applied (both impact reads too),
            // the drafts are there, no refusal.
            let before = settled(&mut dom).await;
            assert!(
                before.contains("refusal=None understanding=true agreement=true stance_open=true statement_open=true pending=true question=What matters? session=true")
                    && before.contains("impact=true executions=true"),
                "refusing {refusing}: {before}"
            );
            // One impact read is refused: the frame's one refusal is in
            // force, every read is dropped (the other impact read too) and
            // every store the frame keeps is cleared.
            refuse_with(&mut dom, probe, refusing);
            let after = settled(&mut dom).await;
            assert!(
                after.contains("refusal=Some(TopicUnavailable) understanding=false agreement=false stance_open=false statement_open=false pending=false question= session=false selection=0 open=false composing=false notice=false outcome=false check_draft=0 adopting=0 suggestion=false confirm=false")
                    && after.contains("impact=false executions=false"),
                "refusing {refusing}: {after}"
            );
            assert!(dom.in_runtime(|| probe.latch.peek().in_force()).is_some());
        }
        // And a refusal of another read drops both impact reads with the rest.
        let (mut dom, probe) = refusal_dom(true);
        assert!(settled(&mut dom)
            .await
            .contains("impact=true executions=true"));
        refuse_with(&mut dom, probe, 1);
        let after = settled(&mut dom).await;
        assert!(
            after.contains("refusal=Some(TopicUnavailable)")
                && after.contains("impact=false executions=false"),
            "{after}"
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_refusal_lifts_once_the_reads_that_ran_succeed_again_whether_or_not_the_impact_screen_opened(
    ) {
        for impact_active in [false, true] {
            let (mut dom, probe) = refusal_dom(impact_active);
            let before = settled(&mut dom).await;
            assert!(
                before.contains("refusal=None understanding=true agreement=true")
                    && before.contains(&format!(
                        "impact={impact_active} executions={impact_active}"
                    )),
                "impact screen opened {impact_active}: {before}"
            );
            // The member is removed: a read of the frame is refused, the
            // frame shows its refusal.
            refuse_with(&mut dom, probe, 1);
            let refused = settled(&mut dom).await;
            assert!(
                refused
                    .contains("refusal=Some(TopicUnavailable) understanding=false agreement=false"),
                "impact screen opened {impact_active}: {refused}"
            );
            // The member is admitted again: every read that runs answers
            // again and the frame shows the topic, both impact reads too once
            // their screen had opened; impact reads that never started hold
            // nothing back.
            refuse_with(&mut dom, probe, 0);
            let recovered = settled(&mut dom).await;
            assert!(
                recovered.contains("refusal=None understanding=true agreement=true")
                    && recovered.contains(&format!(
                        "impact={impact_active} executions={impact_active}"
                    )),
                "impact screen opened {impact_active}: {recovered}"
            );
            assert!(dom.in_runtime(|| probe.latch.peek().in_force()).is_none());
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_coded_refusal_of_the_impact_read_names_the_topic_nowhere_in_the_shell() {
        let mut dom = VirtualDom::new_with_props(ShellHarness, ShellHarnessProps { impact: true });
        let probe = dom.in_scope(ScopeId::ROOT, || Refuse {
            reload: Signal::new(0),
            latch: Signal::new(FrameLatch::default()),
            refusing: Signal::new(0),
            concepts_active: Signal::new(false),
            impact_active: Signal::new(true),
            attention_active: Signal::new(false),
            artifacts_active: Signal::new(false),
        });
        dom.provide_root_context(probe);
        let live = dom.in_scope(ScopeId::ROOT, live_state);
        dom.provide_root_context(live);
        dom.rebuild_in_place();
        // Positive control: the topic is accessible, the shell names it.
        let before = settled(&mut dom).await;
        assert!(
            before.contains("title=Pilot evidence")
                && before.contains("refusal=None")
                && before.contains("impact=true"),
            "{before}"
        );
        // The impact read is refused by code: the frame shows its refusal and
        // the shell names the topic nowhere, though its list still holds it.
        refuse_with(&mut dom, probe, 4);
        let refused = settled(&mut dom).await;
        assert!(
            refused.contains("<p>title=</p>")
                && refused.contains("refusal=Some(TopicUnavailable)")
                && !refused.contains("Pilot evidence")
                && !refused.contains(&concepts_topic().to_string()),
            "{refused}"
        );
        // Admitted again: the refusal lifts and the shell names the topic.
        refuse_with(&mut dom, probe, 0);
        let recovered = settled(&mut dom).await;
        assert!(
            recovered.contains("title=Pilot evidence") && recovered.contains("refusal=None"),
            "{recovered}"
        );
    }

    #[derive(Clone, Copy)]
    struct ImpactProbe {
        reload: Signal<u64>,
        revision: Signal<u64>,
        active: Signal<bool>,
        latch: Signal<FrameLatch>,
        /// The requests each read made.
        impact_calls: Signal<u64>,
        executions_calls: Signal<u64>,
    }

    /// The frame's impact and executions reads the way the frame makes them,
    /// with fetches that count their requests and fail at once, and the
    /// header's line of how current the frame is with the other five reads
    /// fine.
    #[component]
    fn ImpactReadsHarness() -> Element {
        let probe = use_context::<ImpactProbe>();
        let triggers = ReadTriggers {
            revision: probe.revision,
            reload: probe.reload,
            active: Some(probe.active),
        };
        let (impact_calls, executions_calls) = (probe.impact_calls, probe.executions_calls);
        let impact = use_impact_read_from(
            concepts_topic().to_string(),
            triggers,
            probe.latch,
            move |_topic: String, _minimum: Option<String>| {
                let mut calls = impact_calls;
                calls += 1;
                async move {
                    Err::<ideapot_wire::ReflectedReadWire<ImpactReviewWire>, _>(
                        ServerFnError::Response("down".into()),
                    )
                }
            },
        );
        let executions = use_executions_read_from(
            concepts_topic().to_string(),
            triggers,
            probe.latch,
            move |_topic: String, _minimum: Option<String>| {
                let mut calls = executions_calls;
                calls += 1;
                async move {
                    Err::<ideapot_wire::ReflectedReadWire<ExecutionsWire>, _>(
                        ServerFnError::Response("down".into()),
                    )
                }
            },
        );
        let fine = ReadStatus {
            failed: false,
            updating: false,
        };
        let freshness = frame_freshness([
            fine,
            fine,
            fine,
            fine,
            fine,
            impact.status(),
            executions.status(),
            fine,
            fine,
            fine,
            fine,
            fine,
            fine,
            fine,
            fine,
        ]);
        rsx! {
            p { "freshness={freshness:?}" }
        }
    }

    /// The runs of the two impact reads in the latch and the requests they
    /// made.
    fn impact_runs(dom: &mut VirtualDom, probe: ImpactProbe) -> (u64, u64, u64, u64) {
        for _ in 0..8 {
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
        dom.in_runtime(|| {
            let latch = probe.latch.peek();
            (
                latch.runs[FrameRead::Impact as usize].started,
                latch.runs[FrameRead::Executions as usize].started,
                *probe.impact_calls.peek(),
                *probe.executions_calls.peek(),
            )
        })
    }

    #[tokio::test(flavor = "current_thread")]
    async fn the_impact_reads_start_only_once_the_impact_screen_opened() {
        let mut dom = VirtualDom::new(ImpactReadsHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || ImpactProbe {
            reload: Signal::new(0),
            revision: Signal::new(0),
            active: Signal::new(false),
            latch: Signal::new(FrameLatch::default()),
            impact_calls: Signal::new(0),
            executions_calls: Signal::new(0),
        });
        dom.provide_root_context(probe);
        let live = dom.in_scope(ScopeId::ROOT, live_state);
        dom.provide_root_context(live);
        dom.rebuild_in_place();
        // Before the impact screen opened: no request, no run in the latch,
        // and the header's line is current (neither read is failing nor under
        // way), whatever else happens: a read again, a confirmed command.
        assert_eq!(impact_runs(&mut dom, probe), (0, 0, 0, 0));
        dom.in_runtime(|| {
            let (mut reload, mut revision) = (probe.reload, probe.revision);
            reload += 1;
            revision += 1;
        });
        assert!(
            settled(&mut dom).await.contains("freshness=Current"),
            "not started"
        );
        assert_eq!(impact_runs(&mut dom, probe), (0, 0, 0, 0));
        // The screen opens: both reads start and ask (and, failing here, say
        // so).
        dom.in_runtime(|| {
            let mut active = probe.active;
            active.set(true);
        });
        assert!(settled(&mut dom).await.contains("freshness=NotCurrent"));
        let (impact, executions, impact_calls, executions_calls) = impact_runs(&mut dom, probe);
        assert_eq!((impact, executions), (1, 1));
        assert!(impact_calls >= 1 && executions_calls >= 1);
        // The flag outlives the screen: the reads keep following their
        // triggers after it (a confirmed S-09 command, the header's Read
        // again).
        dom.in_runtime(|| {
            let mut revision = probe.revision;
            revision += 1;
        });
        let (impact, executions, _, _) = impact_runs(&mut dom, probe);
        assert_eq!((impact, executions), (2, 2));
        dom.in_runtime(|| {
            let mut reload = probe.reload;
            reload += 1;
        });
        let (impact, executions, _, _) = impact_runs(&mut dom, probe);
        assert_eq!((impact, executions), (3, 3));
    }

    /// The topic the concepts read tests read, as live updates name it.
    fn concepts_topic() -> Uuid {
        Uuid::from_u128(7)
    }

    #[derive(Clone, Copy)]
    struct ConceptsProbe {
        reload: Signal<u64>,
        revision: Signal<u64>,
        active: Signal<bool>,
        latch: Signal<FrameLatch>,
        live: crate::live_updates::LiveState,
    }

    async fn concepts_offline(
        _topic: String,
        _minimum: Option<String>,
    ) -> Result<ideapot_wire::ReflectedReadWire<ConceptsWire>, ServerFnError> {
        Err(ServerFnError::Response("down".into()))
    }

    /// The frame's concepts read the way the frame makes it, with a fetch
    /// that fails at once, and the header's line of how current the frame is
    /// with the other four reads fine.
    #[component]
    fn ConceptsReadHarness() -> Element {
        let probe = use_context::<ConceptsProbe>();
        let concepts = crate::relation_list::use_concepts_read_from(
            concepts_topic().to_string(),
            probe.revision,
            probe.reload,
            probe.latch,
            probe.active,
            concepts_offline,
        );
        let fine = ReadStatus {
            failed: false,
            updating: false,
        };
        let freshness = frame_freshness([
            fine,
            fine,
            fine,
            fine,
            concepts.status(),
            fine,
            fine,
            fine,
            fine,
            fine,
            fine,
            fine,
            fine,
            fine,
            fine,
        ]);
        rsx! {
            p { "freshness={freshness:?}" }
        }
    }

    fn concepts_dom() -> (VirtualDom, ConceptsProbe) {
        let mut dom = VirtualDom::new(ConceptsReadHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || ConceptsProbe {
            reload: Signal::new(0),
            revision: Signal::new(0),
            active: Signal::new(false),
            latch: Signal::new(FrameLatch::default()),
            live: crate::live_updates::LiveState {
                notification: Signal::new(None),
                epoch: Signal::new(0),
                applied: Signal::new(None),
            },
        });
        dom.provide_root_context(probe);
        dom.provide_root_context(probe.live);
        dom.rebuild_in_place();
        (dom, probe)
    }

    fn concepts_started(dom: &mut VirtualDom, probe: ConceptsProbe) -> u64 {
        for _ in 0..8 {
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
        dom.in_runtime(|| probe.latch.peek().runs[FrameRead::Concepts as usize].started)
    }

    #[tokio::test(flavor = "current_thread")]
    async fn the_concepts_read_starts_only_once_the_concepts_screen_opened() {
        let (mut dom, probe) = concepts_dom();
        // Before the concepts screen opened: no request, no run in the latch,
        // and the header's line is current (the read is neither failing nor
        // under way), whatever else happens.
        assert_eq!(concepts_started(&mut dom, probe), 0);
        dom.in_runtime(|| {
            let (mut reload, mut revision) = (probe.reload, probe.revision);
            reload += 1;
            revision += 1;
        });
        assert_eq!(concepts_started(&mut dom, probe), 0);
        assert!(
            settled(&mut dom).await.contains("freshness=Current"),
            "not started"
        );
        assert_eq!(concepts_started(&mut dom, probe), 0);
        // The screen opens: the read starts (and, failing here, says so).
        dom.in_runtime(|| {
            let mut active = probe.active;
            active.set(true);
        });
        assert_eq!(concepts_started(&mut dom, probe), 1);
        assert!(settled(&mut dom).await.contains("freshness=NotCurrent"));
        // The flag outlives the screen: the read keeps following its
        // triggers after it.
        dom.in_runtime(|| {
            let mut revision = probe.revision;
            revision += 1;
        });
        assert_eq!(concepts_started(&mut dom, probe), 2);
    }

    #[test]
    fn the_concepts_read_restarts_on_its_live_kinds_read_again_and_a_confirmed_command() {
        use ideapot_wire::{ChangeKind, ChangeNotificationWire};
        let (mut dom, probe) = concepts_dom();
        dom.in_runtime(|| {
            let mut active = probe.active;
            active.set(true);
        });
        assert_eq!(concepts_started(&mut dom, probe), 1);
        // The header's Read again.
        dom.in_runtime(|| {
            let mut reload = probe.reload;
            reload += 1;
        });
        assert_eq!(concepts_started(&mut dom, probe), 2);
        // A confirmed S-06 command.
        dom.in_runtime(|| {
            let mut revision = probe.revision;
            revision += 1;
        });
        assert_eq!(concepts_started(&mut dom, probe), 3);
        let notify = |dom: &mut VirtualDom, kind: ChangeKind, topic: Uuid, cursor: &str| {
            dom.in_runtime(|| {
                let mut notification = probe.live.notification;
                notification.set(Some(ChangeNotificationWire {
                    schema_version: 1,
                    kind,
                    topic_id: Some(topic),
                    cursor: cursor.to_owned(),
                }));
            });
        };
        // Negative controls: a change of another kind, and one of the same
        // kind in another topic, start nothing.
        notify(
            &mut dom,
            ChangeKind::AiSession,
            concepts_topic(),
            "other-kind",
        );
        assert_eq!(concepts_started(&mut dom, probe), 3);
        notify(
            &mut dom,
            ChangeKind::Concept,
            Uuid::from_u128(8),
            "other-topic",
        );
        assert_eq!(concepts_started(&mut dom, probe), 3);
        // Every live change of the seven kinds that change what the screen
        // shows (the topic version and members, the concepts, the materials
        // and shares a source may cite, client statements, claims and the
        // decision a link points at) reads it again.
        let mut expected = 3;
        for (n, kind) in [
            ChangeKind::Topic,
            ChangeKind::Concept,
            ChangeKind::Material,
            ChangeKind::Share,
            ChangeKind::ClientRelay,
            ChangeKind::Claim,
            ChangeKind::Agreement,
        ]
        .into_iter()
        .enumerate()
        {
            notify(
                &mut dom,
                kind.clone(),
                concepts_topic(),
                &format!("live-{n}"),
            );
            expected += 1;
            assert_eq!(concepts_started(&mut dom, probe), expected, "{kind:?}");
        }
    }

    // ── The attention read ─────────────────────────────────────────────────

    /// The refusal harness with the overview or the impact area opened or not.
    fn attention_refusal_dom(attention_active: bool) -> (VirtualDom, Refuse) {
        let mut dom = VirtualDom::new(RefusalHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || Refuse {
            reload: Signal::new(0),
            latch: Signal::new(FrameLatch::default()),
            refusing: Signal::new(0),
            concepts_active: Signal::new(false),
            impact_active: Signal::new(false),
            attention_active: Signal::new(attention_active),
            artifacts_active: Signal::new(false),
        });
        dom.provide_root_context(probe);
        let live = dom.in_scope(ScopeId::ROOT, live_state);
        dom.provide_root_context(live);
        dom.rebuild_in_place();
        (dom, probe)
    }

    /// What the harness says of the attention list while a read mark whose
    /// answer was lost is kept.
    const MARK_KEPT: &str = "attention=true marks=[pending=false outcome=Some((List, false)) retained=true generation=0 asked=None] seen=true";
    const MARK_CLEARED: &str = "attention=false marks=[pending=false outcome=None retained=false generation=1 asked=None] seen=false announcement=";

    #[tokio::test(flavor = "current_thread")]
    async fn a_refused_attention_read_refuses_the_whole_frame_and_clears_the_marks() {
        // 6: the attention read refused by code; 7: it fails in passing.
        let (mut dom, probe) = attention_refusal_dom(true);
        // Positive control: every read applied (the attention read too), the
        // drafts and the kept read mark are there, no refusal.
        let before = settled(&mut dom).await;
        assert!(
            before.contains("refusal=None understanding=true agreement=true stance_open=true")
                && before.contains(MARK_KEPT),
            "{before}"
        );
        // Negative control: a failure that is no refusal keeps the list and
        // the marks.
        refuse_with(&mut dom, probe, 7);
        let transient = settled(&mut dom).await;
        assert!(
            transient.contains("refusal=None understanding=true agreement=true")
                && transient.contains(MARK_KEPT),
            "{transient}"
        );
        // The attention read alone is refused by code: the frame's one refusal
        // is in force, every read is dropped, the stores are cleared and so
        // are the read marks and the announcements.
        refuse_with(&mut dom, probe, 6);
        let after = settled(&mut dom).await;
        assert!(
            after.contains("refusal=Some(TopicUnavailable) understanding=false agreement=false stance_open=false statement_open=false pending=false question= session=false selection=0 open=false composing=false notice=false outcome=false check_draft=0 adopting=0 suggestion=false confirm=false")
                && after.contains("impact=false executions=false")
                && after.contains(MARK_CLEARED),
            "{after}"
        );
        assert!(dom.in_runtime(|| probe.latch.peek().in_force()).is_some());
        // And a refusal of another read drops the attention read and its
        // marks with the rest.
        let (mut dom, probe) = attention_refusal_dom(true);
        assert!(settled(&mut dom).await.contains(MARK_KEPT));
        refuse_with(&mut dom, probe, 1);
        let after = settled(&mut dom).await;
        assert!(
            after.contains("refusal=Some(TopicUnavailable)") && after.contains(MARK_CLEARED),
            "{after}"
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_refusal_lifts_once_the_reads_that_ran_succeed_again_whether_or_not_the_attention_list_opened(
    ) {
        for attention_active in [false, true] {
            let (mut dom, probe) = attention_refusal_dom(attention_active);
            let before = settled(&mut dom).await;
            assert!(
                before.contains("refusal=None understanding=true agreement=true")
                    && before.contains(&format!("attention={attention_active} ")),
                "attention list opened {attention_active}: {before}"
            );
            // The member is removed: a read of the frame is refused, the
            // frame shows its refusal.
            refuse_with(&mut dom, probe, 1);
            let refused = settled(&mut dom).await;
            assert!(
                refused
                    .contains("refusal=Some(TopicUnavailable) understanding=false agreement=false"),
                "attention list opened {attention_active}: {refused}"
            );
            // The member is admitted again: every read that runs answers
            // again and the frame shows the topic, the attention read too once
            // its areas had opened; an attention read that never started holds
            // nothing back.
            refuse_with(&mut dom, probe, 0);
            let recovered = settled(&mut dom).await;
            assert!(
                recovered.contains("refusal=None understanding=true agreement=true")
                    && recovered.contains(&format!("attention={attention_active} ")),
                "attention list opened {attention_active}: {recovered}"
            );
            assert!(dom.in_runtime(|| probe.latch.peek().in_force()).is_none());
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_coded_refusal_of_the_attention_read_names_the_topic_nowhere_in_the_shell() {
        let mut dom = VirtualDom::new_with_props(ShellHarness, ShellHarnessProps { impact: false });
        let probe = dom.in_scope(ScopeId::ROOT, || Refuse {
            reload: Signal::new(0),
            latch: Signal::new(FrameLatch::default()),
            refusing: Signal::new(0),
            concepts_active: Signal::new(false),
            impact_active: Signal::new(false),
            attention_active: Signal::new(true),
            artifacts_active: Signal::new(false),
        });
        dom.provide_root_context(probe);
        let live = dom.in_scope(ScopeId::ROOT, live_state);
        dom.provide_root_context(live);
        dom.rebuild_in_place();
        // Positive control: the topic is accessible, the shell names it.
        let before = settled(&mut dom).await;
        assert!(
            before.contains("title=Pilot evidence")
                && before.contains("refusal=None")
                && before.contains("attention=true"),
            "{before}"
        );
        // The attention read is refused by code: the frame shows its refusal
        // and the shell names the topic nowhere, though its list still holds
        // it.
        refuse_with(&mut dom, probe, 6);
        let refused = settled(&mut dom).await;
        assert!(
            refused.contains("<p>title=</p>")
                && refused.contains("refusal=Some(TopicUnavailable)")
                && !refused.contains("Pilot evidence")
                && !refused.contains(&concepts_topic().to_string()),
            "{refused}"
        );
        // The fresh refusal of the attention read is what propagates to the
        // whole frame: the latch is held and every other read is dropped too
        // (not only the attention read hiding itself).
        assert!(
            refused.contains("understanding=false agreement=false"),
            "{refused}"
        );
        assert!(dom.in_runtime(|| probe.latch.peek().in_force()).is_some());
        // Admitted again: the refusal lifts and the shell names the topic.
        refuse_with(&mut dom, probe, 0);
        let recovered = settled(&mut dom).await;
        assert!(
            recovered.contains("title=Pilot evidence") && recovered.contains("refusal=None"),
            "{recovered}"
        );
        assert!(dom.in_runtime(|| probe.latch.peek().in_force()).is_none());
    }

    #[derive(Clone, Copy)]
    struct AttentionProbe {
        reload: Signal<u64>,
        active: Signal<bool>,
        latch: Signal<FrameLatch>,
        /// The requests the read made.
        calls: Signal<u64>,
        live: crate::live_updates::LiveState,
        /// The frame's attention state the harness made.
        attention: Signal<Option<crate::attention::TopicAttention>>,
    }

    /// The frame's attention state the way the frame makes it, with a fetch
    /// that counts its requests and fails at once, and the header's line of
    /// how current the frame is with the other seven reads fine.
    #[component]
    fn AttentionReadsHarness() -> Element {
        let probe = use_context::<AttentionProbe>();
        let calls = probe.calls;
        let attention = crate::attention::use_topic_attention_from(
            concepts_topic().to_string(),
            probe.reload,
            probe.latch,
            probe.active,
            move |_topic: String, _minimum: Option<String>| {
                let mut calls = calls;
                calls += 1;
                async move {
                    Err::<ideapot_wire::ReflectedReadWire<ideapot_wire::AttentionListWire>, _>(
                        ServerFnError::Response("down".into()),
                    )
                }
            },
        );
        use_hook(|| {
            let mut handed = probe.attention;
            handed.set(Some(attention));
        });
        let fine = ReadStatus {
            failed: false,
            updating: false,
        };
        let freshness = frame_freshness([
            fine,
            fine,
            fine,
            fine,
            fine,
            fine,
            fine,
            attention.read.status(),
            fine,
            fine,
            fine,
            fine,
            fine,
            fine,
            fine,
        ]);
        rsx! {
            p { "freshness={freshness:?}" }
        }
    }

    fn attention_dom() -> (VirtualDom, AttentionProbe) {
        let mut dom = VirtualDom::new(AttentionReadsHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || AttentionProbe {
            reload: Signal::new(0),
            active: Signal::new(false),
            latch: Signal::new(FrameLatch::default()),
            calls: Signal::new(0),
            live: live_state(),
            attention: Signal::new(None),
        });
        dom.provide_root_context(probe);
        dom.provide_root_context(probe.live);
        dom.rebuild_in_place();
        (dom, probe)
    }

    /// A confirmed read mark: its answer counts the marks' revision, which
    /// reads the list again.
    fn bump_attention_revision(dom: &mut VirtualDom, probe: AttentionProbe) {
        dom.in_runtime(|| {
            let attention = (*probe.attention.peek())
                .expect("the harness hands over the frame's attention state");
            attention.marks.bump_revision();
        });
    }

    /// The runs of the attention read in the latch and the requests it made.
    fn attention_runs(dom: &mut VirtualDom, probe: AttentionProbe) -> (u64, u64) {
        for _ in 0..8 {
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
        dom.in_runtime(|| {
            (
                probe.latch.peek().runs[FrameRead::Attention as usize].started,
                *probe.calls.peek(),
            )
        })
    }

    #[tokio::test(flavor = "current_thread")]
    async fn the_attention_read_starts_only_once_the_overview_or_impact_area_opened() {
        let (mut dom, probe) = attention_dom();
        // Before an area that shows the list opened: no request, no run in
        // the latch, and the header's line is current (the read is neither
        // failing nor under way), whatever else happens: a read again, a
        // confirmed read mark.
        assert_eq!(attention_runs(&mut dom, probe), (0, 0));
        dom.in_runtime(|| {
            let mut reload = probe.reload;
            reload += 1;
        });
        bump_attention_revision(&mut dom, probe);
        assert!(
            settled(&mut dom).await.contains("freshness=Current"),
            "not started"
        );
        assert_eq!(attention_runs(&mut dom, probe), (0, 0));
        // An area opens: the read starts and asks (and, failing here, says
        // so).
        dom.in_runtime(|| {
            let mut active = probe.active;
            active.set(true);
        });
        assert!(settled(&mut dom).await.contains("freshness=NotCurrent"));
        let (runs, calls) = attention_runs(&mut dom, probe);
        assert_eq!(runs, 1);
        assert!(calls >= 1);
        // The flag outlives the area: the read keeps following its triggers
        // after it (a confirmed read mark, the header's Read again).
        bump_attention_revision(&mut dom, probe);
        assert_eq!(attention_runs(&mut dom, probe).0, 2);
        dom.in_runtime(|| {
            let mut reload = probe.reload;
            reload += 1;
        });
        assert_eq!(attention_runs(&mut dom, probe).0, 3);
    }

    #[test]
    fn the_attention_read_restarts_on_its_live_kinds_read_again_and_a_confirmed_mark() {
        use ideapot_wire::{ChangeKind, ChangeNotificationWire};
        let (mut dom, probe) = attention_dom();
        dom.in_runtime(|| {
            let mut active = probe.active;
            active.set(true);
        });
        assert_eq!(attention_runs(&mut dom, probe).0, 1);
        // The header's Read again.
        dom.in_runtime(|| {
            let mut reload = probe.reload;
            reload += 1;
        });
        assert_eq!(attention_runs(&mut dom, probe).0, 2);
        // A confirmed read mark.
        bump_attention_revision(&mut dom, probe);
        assert_eq!(attention_runs(&mut dom, probe).0, 3);
        let notify = |dom: &mut VirtualDom, kind: ChangeKind, topic: Uuid, cursor: &str| {
            dom.in_runtime(|| {
                let mut notification = probe.live.notification;
                notification.set(Some(ChangeNotificationWire {
                    schema_version: 1,
                    kind,
                    topic_id: Some(topic),
                    cursor: cursor.to_owned(),
                }));
            });
        };
        // Negative controls: a change of a kind no item follows, and one of
        // an attention kind in another topic, start nothing.
        notify(&mut dom, ChangeKind::Share, concepts_topic(), "other-kind");
        assert_eq!(attention_runs(&mut dom, probe).0, 3);
        notify(
            &mut dom,
            ChangeKind::Agreement,
            Uuid::from_u128(8),
            "other-topic",
        );
        assert_eq!(attention_runs(&mut dom, probe).0, 3);
        // Every live change of every kind an item follows reads it again,
        // whichever area is shown.
        let mut expected = 3;
        for (n, kind) in crate::attention::ATTENTION_KINDS.iter().enumerate() {
            notify(
                &mut dom,
                kind.clone(),
                concepts_topic(),
                &format!("live-{n}"),
            );
            expected += 1;
            assert_eq!(attention_runs(&mut dom, probe).0, expected, "{kind:?}");
        }
    }

    // ── The artifacts and handoff reads ───────────────────────────────────

    #[derive(Clone, Copy)]
    struct ArtifactsProbe {
        reload: Signal<u64>,
        artifacts_revision: Signal<u64>,
        handoff_revision: Signal<u64>,
        active: Signal<bool>,
        latch: Signal<FrameLatch>,
        /// The requests each read made.
        artifacts_calls: Signal<u64>,
        handoff_calls: Signal<u64>,
        live: crate::live_updates::LiveState,
    }

    /// The frame's artifacts and handoff reads the way the frame makes them,
    /// with fetches that count their requests and fail at once, and the
    /// header's line of how current the frame is with the other eight reads
    /// fine.
    #[component]
    fn ArtifactsReadsHarness() -> Element {
        let probe = use_context::<ArtifactsProbe>();
        let (artifacts_calls, handoff_calls) = (probe.artifacts_calls, probe.handoff_calls);
        let artifacts = use_artifacts_read_from(
            concepts_topic().to_string(),
            ReadTriggers {
                revision: probe.artifacts_revision,
                reload: probe.reload,
                active: Some(probe.active),
            },
            probe.latch,
            move |_topic: String, _minimum: Option<String>| {
                let mut calls = artifacts_calls;
                calls += 1;
                async move {
                    Err::<ideapot_wire::ReflectedReadWire<ArtifactsWire>, _>(
                        ServerFnError::Response("down".into()),
                    )
                }
            },
        );
        let handoff_read = use_handoff_read_from(
            concepts_topic().to_string(),
            ReadTriggers {
                revision: probe.handoff_revision,
                reload: probe.reload,
                active: Some(probe.active),
            },
            probe.latch,
            move |_topic: String, _minimum: Option<String>| {
                let mut calls = handoff_calls;
                calls += 1;
                async move {
                    Err::<ideapot_wire::ReflectedReadWire<HandoffCandidatesWire>, _>(
                        ServerFnError::Response("down".into()),
                    )
                }
            },
        );
        let fine = ReadStatus {
            failed: false,
            updating: false,
        };
        let freshness = frame_freshness([
            fine,
            fine,
            fine,
            fine,
            fine,
            fine,
            fine,
            fine,
            artifacts.status(),
            handoff_read.status(),
            fine,
            fine,
            fine,
            fine,
            fine,
        ]);
        rsx! {
            p { "freshness={freshness:?}" }
        }
    }

    fn artifacts_dom() -> (VirtualDom, ArtifactsProbe) {
        let mut dom = VirtualDom::new(ArtifactsReadsHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || ArtifactsProbe {
            reload: Signal::new(0),
            artifacts_revision: Signal::new(0),
            handoff_revision: Signal::new(0),
            active: Signal::new(false),
            latch: Signal::new(FrameLatch::default()),
            artifacts_calls: Signal::new(0),
            handoff_calls: Signal::new(0),
            live: live_state(),
        });
        dom.provide_root_context(probe);
        dom.provide_root_context(probe.live);
        dom.rebuild_in_place();
        (dom, probe)
    }

    /// The runs of the two reads in the latch and the requests they made.
    fn artifacts_runs(dom: &mut VirtualDom, probe: ArtifactsProbe) -> (u64, u64, u64, u64) {
        for _ in 0..8 {
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
        dom.in_runtime(|| {
            let latch = probe.latch.peek();
            (
                latch.runs[FrameRead::Artifacts as usize].started,
                latch.runs[FrameRead::Handoff as usize].started,
                *probe.artifacts_calls.peek(),
                *probe.handoff_calls.peek(),
            )
        })
    }

    fn notify_artifacts(
        dom: &mut VirtualDom,
        probe: ArtifactsProbe,
        kind: ideapot_wire::ChangeKind,
        cursor: &str,
    ) {
        dom.in_runtime(|| {
            let mut notification = probe.live.notification;
            notification.set(Some(ideapot_wire::ChangeNotificationWire {
                schema_version: 1,
                kind,
                topic_id: Some(concepts_topic()),
                cursor: cursor.to_owned(),
            }));
        });
    }

    #[tokio::test(flavor = "current_thread")]
    async fn the_artifact_reads_start_only_once_an_artifacts_screen_opened() {
        use ideapot_wire::ChangeKind;
        let (mut dom, probe) = artifacts_dom();
        // Before a screen of the artifacts area opened: no request, no run in
        // the latch, and the header's line is current (neither read is
        // failing nor under way), whatever else happens: a read again, a
        // confirmed command, a live change of the drafts or a delivery.
        assert_eq!(artifacts_runs(&mut dom, probe), (0, 0, 0, 0));
        dom.in_runtime(|| {
            let (mut reload, mut artifacts, mut handoff) = (
                probe.reload,
                probe.artifacts_revision,
                probe.handoff_revision,
            );
            reload += 1;
            artifacts += 1;
            handoff += 1;
        });
        notify_artifacts(&mut dom, probe, ChangeKind::Artifact, "before-1");
        notify_artifacts(&mut dom, probe, ChangeKind::Delivery, "before-2");
        assert!(
            settled(&mut dom).await.contains("freshness=Current"),
            "not started"
        );
        assert_eq!(artifacts_runs(&mut dom, probe), (0, 0, 0, 0));
        // A screen of the area opens (the artifacts screen or the handoff
        // screen set the same flag): both reads start and ask (and, failing
        // here, say so).
        dom.in_runtime(|| {
            let mut active = probe.active;
            active.set(true);
        });
        assert!(settled(&mut dom).await.contains("freshness=NotCurrent"));
        let (artifacts, handoff, artifacts_calls, handoff_calls) = artifacts_runs(&mut dom, probe);
        assert_eq!((artifacts, handoff), (1, 1));
        assert!(artifacts_calls >= 1 && handoff_calls >= 1);
        // The flag outlives the screen: each read keeps following its own
        // triggers after it is left (a confirmed draft command reads the
        // artifacts, a settled export or delivery the handoff, the header's
        // Read again both).
        dom.in_runtime(|| {
            let mut revision = probe.artifacts_revision;
            revision += 1;
        });
        assert_eq!(artifacts_runs(&mut dom, probe).0, 2);
        assert_eq!(artifacts_runs(&mut dom, probe).1, 1);
        dom.in_runtime(|| {
            let mut revision = probe.handoff_revision;
            revision += 1;
        });
        assert_eq!(artifacts_runs(&mut dom, probe).1, 2);
        dom.in_runtime(|| {
            let mut reload = probe.reload;
            reload += 1;
        });
        let (artifacts, handoff, _, _) = artifacts_runs(&mut dom, probe);
        assert_eq!((artifacts, handoff), (3, 3));
    }

    #[test]
    fn the_artifact_reads_restart_on_their_own_live_kinds() {
        use ideapot_wire::ChangeKind;
        let (mut dom, probe) = artifacts_dom();
        dom.in_runtime(|| {
            let mut active = probe.active;
            active.set(true);
        });
        assert_eq!(artifacts_runs(&mut dom, probe).0, 1);
        assert_eq!(artifacts_runs(&mut dom, probe).1, 1);
        // Negative controls: a change of a kind neither read follows, and one
        // of the drafts in another topic, start nothing.
        notify_artifacts(&mut dom, probe, ChangeKind::AiSession, "other-kind");
        dom.in_runtime(|| {
            let mut notification = probe.live.notification;
            notification.set(Some(ideapot_wire::ChangeNotificationWire {
                schema_version: 1,
                kind: ChangeKind::Artifact,
                topic_id: Some(Uuid::from_u128(8)),
                cursor: "other-topic".to_owned(),
            }));
        });
        let (artifacts, handoff, _, _) = artifacts_runs(&mut dom, probe);
        assert_eq!((artifacts, handoff), (1, 1));
        // A delivery changes only the records: the handoff read alone.
        notify_artifacts(&mut dom, probe, ChangeKind::Delivery, "live-1");
        let (artifacts, handoff, _, _) = artifacts_runs(&mut dom, probe);
        assert_eq!((artifacts, handoff), (1, 2));
        // A change of the drafts reads both.
        notify_artifacts(&mut dom, probe, ChangeKind::Artifact, "live-2");
        let (artifacts, handoff, _, _) = artifacts_runs(&mut dom, probe);
        assert_eq!((artifacts, handoff), (2, 3));
    }

    /// Whether the stand-in of the artifacts screen is mounted.
    #[derive(Clone, Copy)]
    struct ScreenShown(Signal<bool>);

    /// What the artifacts screen does to the frame's reads: its mount sets
    /// the frame's flag (as `artifact_panel::ArtifactsArea` does).
    #[component]
    fn ArtifactsScreenStandIn() -> Element {
        let probe = use_context::<ArtifactsProbe>();
        let mut active = probe.active;
        use_effect(move || {
            if !*active.peek() {
                active.set(true);
            }
        });
        rsx! { p { "screen" } }
    }

    /// The frame's two S-10 reads with the artifacts screen mounted while
    /// `ScreenShown` says so.
    #[component]
    fn ArtifactsScreenHarness() -> Element {
        let shown = use_context::<ScreenShown>().0;
        rsx! {
            ArtifactsReadsHarness {}
            if shown() {
                ArtifactsScreenStandIn {}
            }
        }
    }

    #[test]
    fn a_live_change_reads_the_artifacts_again_after_the_screen_is_left() {
        let mut dom = VirtualDom::new(ArtifactsScreenHarness);
        let (probe, shown) = dom.in_scope(ScopeId::ROOT, || {
            (
                ArtifactsProbe {
                    reload: Signal::new(0),
                    artifacts_revision: Signal::new(0),
                    handoff_revision: Signal::new(0),
                    active: Signal::new(false),
                    latch: Signal::new(FrameLatch::default()),
                    artifacts_calls: Signal::new(0),
                    handoff_calls: Signal::new(0),
                    live: live_state(),
                },
                ScreenShown(Signal::new(true)),
            )
        });
        dom.provide_root_context(probe);
        dom.provide_root_context(probe.live);
        dom.provide_root_context(shown);
        dom.rebuild_in_place();
        // The screen opened: both reads started.
        let (artifacts, handoff, _, _) = artifacts_runs(&mut dom, probe);
        assert_eq!((artifacts, handoff), (1, 1));
        // The member leaves the screen (another area of the frame).
        dom.in_runtime(|| {
            let mut shown = shown.0;
            shown.set(false);
        });
        let (artifacts, _, _, _) = artifacts_runs(&mut dom, probe);
        assert_eq!(artifacts, 1);
        assert!(dom.in_runtime(|| *probe.active.peek()), "the flag stays");
        // Every kind that changes the drafts reads the artifacts again,
        // with no screen to ask for it.
        let mut runs = artifacts;
        for (n, kind) in crate::artifacts::WAKE_KINDS.iter().enumerate() {
            notify_artifacts(&mut dom, probe, kind.clone(), &format!("left-{n}"));
            let (now, _, _, _) = artifacts_runs(&mut dom, probe);
            assert!(now > runs, "{kind:?}: {now} after {runs}");
            runs = now;
        }
    }

    /// The refusal harness with a screen of the artifacts area opened or
    /// not.
    fn artifacts_refusal_dom(artifacts_active: bool) -> (VirtualDom, Refuse) {
        let mut dom = VirtualDom::new(RefusalHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || Refuse {
            reload: Signal::new(0),
            latch: Signal::new(FrameLatch::default()),
            refusing: Signal::new(0),
            concepts_active: Signal::new(false),
            impact_active: Signal::new(false),
            attention_active: Signal::new(false),
            artifacts_active: Signal::new(artifacts_active),
        });
        dom.provide_root_context(probe);
        let live = dom.in_scope(ScopeId::ROOT, live_state);
        dom.provide_root_context(live);
        dom.rebuild_in_place();
        (dom, probe)
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_refused_artifacts_or_handoff_read_refuses_the_whole_frame() {
        const CLEARED: &str = "refusal=Some(TopicUnavailable) understanding=false agreement=false stance_open=false statement_open=false pending=false question= session=false selection=0 open=false composing=false notice=false outcome=false check_draft=0 adopting=0 suggestion=false confirm=false";
        // 8: the artifacts read refused by code; 9: the handoff read refused
        // with the bare message its service refuses with.
        for refusing in [8_u8, 9_u8] {
            let (mut dom, probe) = artifacts_refusal_dom(true);
            // Positive control: every read applied (both S-10 reads too), the
            // drafts are there, no refusal.
            let before = settled(&mut dom).await;
            assert!(
                before.contains("refusal=None understanding=true agreement=true stance_open=true statement_open=true pending=true question=What matters? session=true")
                    && before.contains("artifacts=true handoff=true"),
                "refusing {refusing}: {before}"
            );
            // Negative control: a failure of the handoff read that is no
            // refusal keeps everything.
            refuse_with(&mut dom, probe, 10);
            let transient = settled(&mut dom).await;
            assert!(
                transient.contains("refusal=None understanding=true agreement=true")
                    && transient.contains("artifacts=true handoff=true"),
                "{transient}"
            );
            // One S-10 read is refused: the frame's one refusal is in force,
            // every read is dropped (the other S-10 read too) and every store
            // the frame keeps is cleared.
            refuse_with(&mut dom, probe, refusing);
            let after = settled(&mut dom).await;
            assert!(
                after.contains(CLEARED) && after.contains("artifacts=false handoff=false"),
                "refusing {refusing}: {after}"
            );
            assert!(dom.in_runtime(|| probe.latch.peek().in_force()).is_some());
        }
        // And a refusal of another read drops both S-10 reads with the rest.
        let (mut dom, probe) = artifacts_refusal_dom(true);
        assert!(settled(&mut dom)
            .await
            .contains("artifacts=true handoff=true"));
        refuse_with(&mut dom, probe, 1);
        let after = settled(&mut dom).await;
        assert!(
            after.contains("refusal=Some(TopicUnavailable)")
                && after.contains("artifacts=false handoff=false"),
            "{after}"
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_refusal_before_the_artifacts_screen_opened_lifts_without_its_reads() {
        for artifacts_active in [false, true] {
            let (mut dom, probe) = artifacts_refusal_dom(artifacts_active);
            let before = settled(&mut dom).await;
            assert!(
                before.contains("refusal=None understanding=true agreement=true")
                    && before.contains(&format!(
                        "artifacts={artifacts_active} handoff={artifacts_active}"
                    )),
                "artifacts area opened {artifacts_active}: {before}"
            );
            // The member is removed: a read of the frame is refused, the
            // frame shows its refusal.
            refuse_with(&mut dom, probe, 1);
            let refused = settled(&mut dom).await;
            assert!(
                refused
                    .contains("refusal=Some(TopicUnavailable) understanding=false agreement=false"),
                "artifacts area opened {artifacts_active}: {refused}"
            );
            // The member is admitted again: every read that runs answers
            // again and the frame shows the topic, both S-10 reads too once
            // their area had opened; S-10 reads that never started hold
            // nothing back.
            refuse_with(&mut dom, probe, 0);
            let recovered = settled(&mut dom).await;
            assert!(
                recovered.contains("refusal=None understanding=true agreement=true")
                    && recovered.contains(&format!(
                        "artifacts={artifacts_active} handoff={artifacts_active}"
                    )),
                "artifacts area opened {artifacts_active}: {recovered}"
            );
            assert!(dom.in_runtime(|| probe.latch.peek().in_force()).is_none());
        }
    }

    // ── The client relay, summary, sharing policy and notification reads ──

    fn relay_summary_read() -> ClientRelaySummaryWire {
        ClientRelaySummaryWire {
            schema_version: 1,
            topic_version: 6,
            read_at_micros: 0,
            questions: 1,
            unconfirmed_questions: 0,
            no_response_questions: 0,
            statements: 2,
            official: None,
        }
    }

    #[derive(Clone, Copy)]
    struct RelayProbe {
        reload: Signal<u64>,
        relay_revision: Signal<u64>,
        settings_revision: Signal<u64>,
        opened: RelayOpened,
        latch: Signal<FrameLatch>,
        /// The requests each read made.
        relay_calls: Signal<u64>,
        summary_calls: Signal<u64>,
        policy_calls: Signal<u64>,
        notification_calls: Signal<u64>,
        /// The policy read fails in passing from now on.
        policy_failing: Signal<bool>,
        live: crate::live_updates::LiveState,
    }

    /// The frame's S-11 and S-12 reads the way the frame makes them, with
    /// fetches that count their requests (the client relay and summary reads
    /// fail at once, the policy read answers until `policy_failing`, the
    /// notification read answers), and the header's line of how current the
    /// frame is with the other ten reads fine.
    #[component]
    fn RelayReadsHarness() -> Element {
        let probe = use_context::<RelayProbe>();
        let (relay_calls, summary_calls, policy_calls, notification_calls) = (
            probe.relay_calls,
            probe.summary_calls,
            probe.policy_calls,
            probe.notification_calls,
        );
        let policy_failing = probe.policy_failing;
        let relay = use_client_relay_read_from(
            concepts_topic().to_string(),
            ReadTriggers {
                revision: probe.relay_revision,
                reload: probe.reload,
                active: Some(probe.opened.client_relay),
            },
            probe.latch,
            move |_topic: String, _minimum: Option<String>| {
                let mut calls = relay_calls;
                calls += 1;
                async move {
                    Err::<ideapot_wire::ReflectedReadWire<ClientRelayWire>, _>(
                        ServerFnError::Response("down".into()),
                    )
                }
            },
        );
        let summary = use_relay_summary_read_from(
            concepts_topic().to_string(),
            ReadTriggers {
                revision: probe.relay_revision,
                reload: probe.reload,
                active: Some(probe.opened.relay_summary),
            },
            probe.latch,
            move |_topic: String, _minimum: Option<String>| {
                let mut calls = summary_calls;
                calls += 1;
                async move {
                    Err::<ideapot_wire::ReflectedReadWire<ClientRelaySummaryWire>, _>(
                        ServerFnError::Response("down".into()),
                    )
                }
            },
        );
        let policy = use_sharing_policy_read_from(
            concepts_topic().to_string(),
            ReadTriggers {
                revision: probe.settings_revision,
                reload: probe.reload,
                active: Some(probe.opened.settings),
            },
            probe.latch,
            move |_topic: String| {
                let mut calls = policy_calls;
                calls += 1;
                let failing = *policy_failing.peek();
                async move {
                    if failing {
                        Err(ServerFnError::Response("unavailable".into()))
                    } else {
                        Ok(crate::form::tests::sharing_policy_read())
                    }
                }
            },
        );
        let notifications = use_notification_read_from(
            probe.settings_revision,
            probe.reload,
            probe.opened.settings,
            move || {
                let mut calls = notification_calls;
                calls += 1;
                async move { Ok(crate::form::tests::notifications_read()) }
            },
        );
        let fine = ReadStatus {
            failed: false,
            updating: false,
        };
        let freshness = frame_freshness([
            fine,
            fine,
            fine,
            fine,
            fine,
            fine,
            fine,
            fine,
            fine,
            fine,
            relay.status(),
            summary.status(),
            policy.status(),
            notifications.status(),
            fine,
        ]);
        let shown = policy
            .snapshot()
            .and_then(|snapshot| snapshot.data.topic_default.clone())
            .unwrap_or_else(|| "none".to_owned());
        rsx! {
            p { "freshness={freshness:?} policy={shown} policy_failed={policy.failed()} notifications={notifications.settings().is_some()}" }
        }
    }

    fn relay_dom() -> (VirtualDom, RelayProbe) {
        let mut dom = VirtualDom::new(RelayReadsHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || RelayProbe {
            reload: Signal::new(0),
            relay_revision: Signal::new(0),
            settings_revision: Signal::new(0),
            opened: relay_opened(false, false, false),
            latch: Signal::new(FrameLatch::default()),
            relay_calls: Signal::new(0),
            summary_calls: Signal::new(0),
            policy_calls: Signal::new(0),
            notification_calls: Signal::new(0),
            policy_failing: Signal::new(false),
            live: live_state(),
        });
        dom.provide_root_context(probe);
        dom.provide_root_context(probe.live);
        dom.rebuild_in_place();
        (dom, probe)
    }

    /// The runs of the client relay, summary and policy reads in the latch,
    /// and the requests of the notification read (it is outside the latch).
    fn relay_runs(dom: &mut VirtualDom, probe: RelayProbe) -> (u64, u64, u64, u64) {
        for _ in 0..8 {
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
        dom.in_runtime(|| {
            let latch = probe.latch.peek();
            (
                latch.runs[FrameRead::ClientRelay as usize].started,
                latch.runs[FrameRead::ClientRelaySummary as usize].started,
                latch.runs[FrameRead::SharingPolicy as usize].started,
                *probe.notification_calls.peek(),
            )
        })
    }

    fn open(flag: Signal<bool>) {
        let mut flag = flag;
        flag.set(true);
    }

    fn bump(counter: Signal<u64>) {
        let mut counter = counter;
        counter += 1;
    }

    #[tokio::test(flavor = "current_thread")]
    async fn the_client_relay_reads_start_only_once_their_screens_opened() {
        use ideapot_wire::ChangeKind;
        let (mut dom, probe) = relay_dom();
        // Before any of their screens opened: no request, no run in the
        // latch, and the header's line is current, whatever else happens.
        assert_eq!(relay_runs(&mut dom, probe), (0, 0, 0, 0));
        dom.in_runtime(|| {
            bump(probe.reload);
            bump(probe.relay_revision);
            bump(probe.settings_revision);
        });
        notify_relay(&mut dom, probe, ChangeKind::ClientRelay, "before-1");
        assert!(
            settled(&mut dom).await.contains("freshness=Current"),
            "not started"
        );
        assert_eq!(relay_runs(&mut dom, probe), (0, 0, 0, 0));
        let calls = |dom: &mut VirtualDom| {
            dom.in_runtime(|| {
                (
                    *probe.relay_calls.peek(),
                    *probe.summary_calls.peek(),
                    *probe.policy_calls.peek(),
                )
            })
        };
        assert_eq!(calls(&mut dom), (0, 0, 0));
        // The client relay screen opens: its read alone starts (and,
        // failing here, says so).
        dom.in_runtime(|| open(probe.opened.client_relay));
        assert!(settled(&mut dom).await.contains("freshness=NotCurrent"));
        assert_eq!(relay_runs(&mut dom, probe), (1, 0, 0, 0));
        // The overview opens: the summary read starts.
        dom.in_runtime(|| open(probe.opened.relay_summary));
        assert_eq!(relay_runs(&mut dom, probe), (1, 1, 0, 0));
        // The settings screen opens: the policy and the notification reads
        // start.
        dom.in_runtime(|| open(probe.opened.settings));
        settled(&mut dom).await;
        let (relay, summary, policy, notifications) = relay_runs(&mut dom, probe);
        assert_eq!((relay, summary, policy), (1, 1, 1));
        assert!(notifications >= 1);
        let (relay_calls, summary_calls, policy_calls) = calls(&mut dom);
        assert!(relay_calls >= 1 && summary_calls >= 1 && policy_calls >= 1);
        // The flags outlive their screens: each read keeps following its own
        // triggers after they are left (a confirmed S-11 command reads both
        // client relay reads, a confirmed save both settings reads, the
        // header's Read again all four).
        dom.in_runtime(|| bump(probe.relay_revision));
        let (relay, summary, policy, _) = relay_runs(&mut dom, probe);
        assert_eq!((relay, summary, policy), (2, 2, 1));
        let before = relay_runs(&mut dom, probe).3;
        dom.in_runtime(|| bump(probe.settings_revision));
        settled(&mut dom).await;
        let (relay, summary, policy, notifications) = relay_runs(&mut dom, probe);
        assert_eq!((relay, summary, policy), (2, 2, 2));
        assert!(notifications > before, "{notifications} after {before}");
        dom.in_runtime(|| bump(probe.reload));
        let (relay, summary, policy, _) = relay_runs(&mut dom, probe);
        assert_eq!((relay, summary, policy), (3, 3, 3));
    }

    fn notify_relay(
        dom: &mut VirtualDom,
        probe: RelayProbe,
        kind: ideapot_wire::ChangeKind,
        cursor: &str,
    ) {
        dom.in_runtime(|| {
            let mut notification = probe.live.notification;
            notification.set(Some(ideapot_wire::ChangeNotificationWire {
                schema_version: 1,
                kind,
                topic_id: Some(concepts_topic()),
                cursor: cursor.to_owned(),
            }));
        });
    }

    #[test]
    fn the_client_relay_read_restarts_on_its_live_kinds_read_again_and_a_confirmed_command() {
        use ideapot_wire::ChangeKind;
        let (mut dom, probe) = relay_dom();
        dom.in_runtime(|| open(probe.opened.client_relay));
        assert_eq!(relay_runs(&mut dom, probe).0, 1);
        // The header's Read again, and a confirmed S-11 command.
        dom.in_runtime(|| bump(probe.reload));
        assert_eq!(relay_runs(&mut dom, probe).0, 2);
        dom.in_runtime(|| bump(probe.relay_revision));
        assert_eq!(relay_runs(&mut dom, probe).0, 3);
        // Negative controls: a change of a kind the read does not follow,
        // and one of a followed kind in another topic, start nothing.
        notify_relay(&mut dom, probe, ChangeKind::AiSession, "other-kind");
        assert_eq!(relay_runs(&mut dom, probe).0, 3);
        dom.in_runtime(|| {
            let mut notification = probe.live.notification;
            notification.set(Some(ideapot_wire::ChangeNotificationWire {
                schema_version: 1,
                kind: ChangeKind::ClientRelay,
                topic_id: Some(Uuid::from_u128(8)),
                cursor: "other-topic".to_owned(),
            }));
        });
        assert_eq!(relay_runs(&mut dom, probe).0, 3);
        // Every live change of the five kinds that change what the screen
        // shows (the topic version and members, the records, the claims and
        // the decision a recorder can mark, the official content, the
        // materials a response may cite) reads it again, each on a frame of
        // its own (no earlier change can stand in for it).
        for kind in [
            ChangeKind::Topic,
            ChangeKind::ClientRelay,
            ChangeKind::Claim,
            ChangeKind::Agreement,
            ChangeKind::Material,
        ] {
            let (mut dom, probe) = relay_dom();
            dom.in_runtime(|| open(probe.opened.client_relay));
            assert_eq!(relay_runs(&mut dom, probe).0, 1, "{kind:?}");
            notify_relay(&mut dom, probe, kind.clone(), "live");
            assert_eq!(relay_runs(&mut dom, probe).0, 2, "{kind:?}");
        }
        // The summary follows its own two kinds once the overview opened: a
        // change of the records and of the official content (not one of the
        // materials), each on a frame of its own. A `Topic` change is no kind
        // of it, but its read fails here, and a failed (or refused) read is
        // read again by a `Topic` change: access may have come back. A
        // healthy summary is left (see
        // `a_topic_change_lifts_a_refusal_through_every_started_read`).
        for (kind, restarts) in [
            (ChangeKind::Material, false),
            (ChangeKind::Topic, true),
            (ChangeKind::ClientRelay, true),
            (ChangeKind::Agreement, true),
        ] {
            let (mut dom, probe) = relay_dom();
            dom.in_runtime(|| open(probe.opened.relay_summary));
            assert_eq!(relay_runs(&mut dom, probe).1, 1, "{kind:?}");
            notify_relay(&mut dom, probe, kind.clone(), "summary");
            let expected = if restarts { 2 } else { 1 };
            assert_eq!(relay_runs(&mut dom, probe).1, expected, "{kind:?}");
        }
    }

    #[test]
    fn the_policy_read_restarts_on_read_again_and_a_confirmed_save() {
        use ideapot_wire::ChangeKind;
        let (mut dom, probe) = relay_dom();
        dom.in_runtime(|| open(probe.opened.settings));
        assert_eq!(relay_runs(&mut dom, probe).2, 1);
        // The header's Read again and a confirmed save.
        dom.in_runtime(|| bump(probe.reload));
        assert_eq!(relay_runs(&mut dom, probe).2, 2);
        dom.in_runtime(|| bump(probe.settings_revision));
        assert_eq!(relay_runs(&mut dom, probe).2, 3);
        // The server sends no live change of it: no live change reads it
        // while the frame is not refused and its read answered (it does
        // here); a `Topic` change reads it again only to recover (see
        // `a_topic_change_reads_a_failed_summary_or_policy_read_again` and
        // `a_topic_change_lifts_a_refusal_through_every_started_read`).
        for (n, kind) in [
            ChangeKind::Topic,
            ChangeKind::ClientRelay,
            ChangeKind::Share,
        ]
        .into_iter()
        .enumerate()
        {
            notify_relay(&mut dom, probe, kind.clone(), &format!("live-{n}"));
            assert_eq!(relay_runs(&mut dom, probe).2, 3, "{kind:?}");
        }
        // A confirmed S-11 command is no save.
        dom.in_runtime(|| bump(probe.relay_revision));
        assert_eq!(relay_runs(&mut dom, probe).2, 3);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_topic_change_reads_a_failed_summary_or_policy_read_again() {
        use ideapot_wire::ChangeKind;
        let (mut dom, probe) = relay_dom();
        // The summary read fails here: a change of a kind it does not follow
        // leaves it, a `Topic` change (access may have come back) reads it
        // again.
        dom.in_runtime(|| open(probe.opened.relay_summary));
        settled(&mut dom).await;
        assert_eq!(relay_runs(&mut dom, probe).1, 1);
        notify_relay(&mut dom, probe, ChangeKind::Material, "material");
        settled(&mut dom).await;
        assert_eq!(relay_runs(&mut dom, probe).1, 1);
        notify_relay(&mut dom, probe, ChangeKind::Topic, "topic-1");
        settled(&mut dom).await;
        assert_eq!(relay_runs(&mut dom, probe).1, 2);
        // The policy read answered: a `Topic` change leaves it (recovery
        // only, no refetch of a healthy read).
        dom.in_runtime(|| open(probe.opened.settings));
        assert!(settled(&mut dom).await.contains("policy_failed=false"));
        let healthy = relay_runs(&mut dom, probe).2;
        notify_relay(&mut dom, probe, ChangeKind::Topic, "topic-2");
        settled(&mut dom).await;
        assert_eq!(relay_runs(&mut dom, probe).2, healthy);
        // It fails in passing: a `Topic` change reads it again, and it
        // answers again.
        dom.in_runtime(|| {
            let mut failing = probe.policy_failing;
            failing.set(true);
            bump(probe.reload);
        });
        assert!(settled(&mut dom).await.contains("policy_failed=true"));
        let failed = relay_runs(&mut dom, probe).2;
        dom.in_runtime(|| {
            let mut failing = probe.policy_failing;
            failing.set(false);
        });
        notify_relay(&mut dom, probe, ChangeKind::Topic, "topic-3");
        let again = settled(&mut dom).await;
        assert_eq!(relay_runs(&mut dom, probe).2, failed + 1);
        assert!(again.contains("policy_failed=false"), "{again}");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_failed_policy_read_shows_no_retained_value_as_current() {
        let (mut dom, probe) = relay_dom();
        dom.in_runtime(|| open(probe.opened.settings));
        let read = settled(&mut dom).await;
        // Positive control: the read answered, nothing failed.
        assert!(
            read.contains(
                "freshness=Current policy=Topic members policy_failed=false notifications=true"
            ),
            "{read}"
        );
        // A refresh fails in passing: the last read stays (the screen keeps
        // its rows) but is never current: the read says it failed, so the
        // screen says the values are from the last read, and the header
        // says not current.
        dom.in_runtime(|| {
            let mut failing = probe.policy_failing;
            failing.set(true);
            bump(probe.reload);
        });
        let failed = settled(&mut dom).await;
        assert!(
            failed.contains("freshness=NotCurrent policy=Topic members policy_failed=true"),
            "{failed}"
        );
        // A later read that answers is current again.
        dom.in_runtime(|| {
            let mut failing = probe.policy_failing;
            failing.set(false);
            bump(probe.reload);
        });
        let again = settled(&mut dom).await;
        assert!(again.contains("policy_failed=false"), "{again}");
        assert!(!again.contains("freshness=NotCurrent"), "{again}");
    }

    /// The refusal harness with the client relay screen, the overview and
    /// the settings screen opened or not.
    fn relay_refusal_dom(opened: bool) -> (VirtualDom, Refuse) {
        let mut dom = VirtualDom::new(RefusalHarness);
        let (probe, relay) = dom.in_scope(ScopeId::ROOT, || {
            (
                Refuse {
                    reload: Signal::new(0),
                    latch: Signal::new(FrameLatch::default()),
                    refusing: Signal::new(0),
                    concepts_active: Signal::new(false),
                    impact_active: Signal::new(false),
                    attention_active: Signal::new(false),
                    artifacts_active: Signal::new(false),
                },
                relay_opened(opened, opened, opened),
            )
        });
        dom.provide_root_context(probe);
        dom.provide_root_context(relay);
        let live = dom.in_scope(ScopeId::ROOT, live_state);
        dom.provide_root_context(live);
        dom.rebuild_in_place();
        (dom, probe)
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_refused_client_relay_summary_or_policy_read_refuses_the_whole_frame() {
        const CLEARED: &str = "refusal=Some(TopicUnavailable) understanding=false agreement=false stance_open=false statement_open=false pending=false question= session=false selection=0 open=false composing=false notice=false outcome=false check_draft=0 adopting=0 suggestion=false confirm=false";
        const ALL_THREE: &str = "client_relay=true relay_summary=true sharing_policy=true";
        // 11: the client relay read refused by code; 12: the summary read
        // and 13: the policy read refused with the bare message their
        // services refuse with.
        for refusing in [11_u8, 12_u8, 13_u8] {
            let (mut dom, probe) = relay_refusal_dom(true);
            // Positive control: every read applied (the three too), the
            // drafts are there, no refusal.
            let before = settled(&mut dom).await;
            assert!(
                before.contains("refusal=None understanding=true agreement=true stance_open=true")
                    && before.contains(ALL_THREE),
                "refusing {refusing}: {before}"
            );
            // Negative controls: a failure of the policy read that is no
            // refusal (`denied`), and one of the client relay read, keep
            // everything.
            for transient in [14_u8, 15_u8] {
                refuse_with(&mut dom, probe, transient);
                let kept = settled(&mut dom).await;
                assert!(
                    kept.contains("refusal=None understanding=true agreement=true")
                        && kept.contains(ALL_THREE),
                    "transient {transient}: {kept}"
                );
            }
            // One of the three is refused: the frame's one refusal is in
            // force, every read is dropped and every store is cleared.
            refuse_with(&mut dom, probe, refusing);
            let after = settled(&mut dom).await;
            assert!(
                after.contains(CLEARED)
                    && after
                        .contains("client_relay=false relay_summary=false sharing_policy=false"),
                "refusing {refusing}: {after}"
            );
            assert!(dom.in_runtime(|| probe.latch.peek().in_force()).is_some());
        }
        // And a refusal of another read drops the three with the rest.
        let (mut dom, probe) = relay_refusal_dom(true);
        assert!(settled(&mut dom).await.contains(ALL_THREE));
        refuse_with(&mut dom, probe, 1);
        let after = settled(&mut dom).await;
        assert!(
            after.contains("refusal=Some(TopicUnavailable)")
                && after.contains("client_relay=false relay_summary=false sharing_policy=false"),
            "{after}"
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_refusal_lifts_though_the_client_relay_reads_never_started() {
        for opened in [false, true] {
            let (mut dom, probe) = relay_refusal_dom(opened);
            let shown =
                format!("client_relay={opened} relay_summary={opened} sharing_policy={opened}");
            let before = settled(&mut dom).await;
            assert!(
                before.contains("refusal=None understanding=true agreement=true")
                    && before.contains(&shown),
                "opened {opened}: {before}"
            );
            // The member is removed: another read of the frame is refused.
            refuse_with(&mut dom, probe, 1);
            let refused = settled(&mut dom).await;
            assert!(
                refused
                    .contains("refusal=Some(TopicUnavailable) understanding=false agreement=false"),
                "opened {opened}: {refused}"
            );
            // Admitted again: every read that runs answers again and the
            // refusal lifts; the three reads that never started hold nothing
            // back (a refusal marked on them would never clear).
            refuse_with(&mut dom, probe, 0);
            let recovered = settled(&mut dom).await;
            assert!(
                recovered.contains("refusal=None understanding=true agreement=true")
                    && recovered.contains(&shown),
                "opened {opened}: {recovered}"
            );
            assert!(dom.in_runtime(|| probe.latch.peek().in_force()).is_none());
        }
        // The shell names the refused topic nowhere, and names it again once
        // the refusal lifts, though the three reads never started.
        let mut dom = VirtualDom::new_with_props(ShellHarness, ShellHarnessProps { impact: false });
        let (probe, relay) = dom.in_scope(ScopeId::ROOT, || {
            (
                Refuse {
                    reload: Signal::new(0),
                    latch: Signal::new(FrameLatch::default()),
                    refusing: Signal::new(0),
                    concepts_active: Signal::new(false),
                    impact_active: Signal::new(false),
                    attention_active: Signal::new(false),
                    artifacts_active: Signal::new(false),
                },
                relay_opened(false, false, false),
            )
        });
        dom.provide_root_context(probe);
        dom.provide_root_context(relay);
        let live = dom.in_scope(ScopeId::ROOT, live_state);
        dom.provide_root_context(live);
        dom.rebuild_in_place();
        let before = settled(&mut dom).await;
        assert!(before.contains("title=Pilot evidence"), "{before}");
        refuse_with(&mut dom, probe, 1);
        let refused = settled(&mut dom).await;
        assert!(
            refused.contains("<p>title=</p>")
                && !refused.contains("Pilot evidence")
                && !refused.contains(&concepts_topic().to_string()),
            "{refused}"
        );
        refuse_with(&mut dom, probe, 0);
        let recovered = settled(&mut dom).await;
        assert!(
            recovered.contains("title=Pilot evidence") && recovered.contains("refusal=None"),
            "{recovered}"
        );
    }

    /// The refusal harness with only the screen of `read` opened (the
    /// understanding and agreement reads always run), and its live state.
    fn recovery_dom(read: FrameRead) -> (VirtualDom, Refuse, crate::live_updates::LiveState) {
        let mut dom = VirtualDom::new(RefusalHarness);
        let (probe, relay, live) = dom.in_scope(ScopeId::ROOT, || {
            (
                Refuse {
                    reload: Signal::new(0),
                    latch: Signal::new(FrameLatch::default()),
                    refusing: Signal::new(0),
                    concepts_active: Signal::new(read == FrameRead::Concepts),
                    impact_active: Signal::new(matches!(
                        read,
                        FrameRead::Impact | FrameRead::Executions
                    )),
                    attention_active: Signal::new(read == FrameRead::Attention),
                    artifacts_active: Signal::new(matches!(
                        read,
                        FrameRead::Artifacts | FrameRead::Handoff
                    )),
                },
                relay_opened(
                    read == FrameRead::ClientRelay,
                    read == FrameRead::ClientRelaySummary,
                    read == FrameRead::SharingPolicy,
                ),
                live_state(),
            )
        });
        dom.provide_root_context(probe);
        dom.provide_root_context(relay);
        dom.provide_root_context(live);
        dom.rebuild_in_place();
        (dom, probe, live)
    }

    fn notify_topic(dom: &mut VirtualDom, live: crate::live_updates::LiveState, cursor: &str) {
        dom.in_runtime(|| {
            let mut notification = live.notification;
            notification.set(Some(ideapot_wire::ChangeNotificationWire {
                schema_version: 1,
                kind: ideapot_wire::ChangeKind::Topic,
                topic_id: Some(concepts_topic()),
                cursor: cursor.to_owned(),
            }));
        });
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_topic_change_lifts_a_refusal_through_every_started_read() {
        // Each read that waits for its screen, started alone; whether its own
        // kinds include `Topic` (the summary and policy reads' do not).
        for (read, follows_topic) in [
            (FrameRead::Topic, true),
            (FrameRead::Workbench, true),
            (FrameRead::Concepts, true),
            (FrameRead::Impact, true),
            (FrameRead::Executions, true),
            (FrameRead::Attention, true),
            (FrameRead::Artifacts, true),
            (FrameRead::Handoff, true),
            (FrameRead::ClientRelay, true),
            (FrameRead::ClientRelaySummary, false),
            (FrameRead::SharingPolicy, false),
        ] {
            let (mut dom, probe, live) = recovery_dom(read);
            let runs = |dom: &mut VirtualDom| {
                dom.in_runtime(|| probe.latch.peek().runs[read as usize].started)
            };
            let before = settled(&mut dom).await;
            assert!(
                before.contains("refusal=None understanding=true agreement=true"),
                "{read:?}: {before}"
            );
            assert_eq!(runs(&mut dom), 1, "{read:?}");
            // Recovery only: a `Topic` change of a frame that is not refused
            // reads again only the reads that follow it.
            notify_topic(&mut dom, live, "healthy");
            settled(&mut dom).await;
            let healthy = runs(&mut dom);
            assert_eq!(healthy, if follows_topic { 2 } else { 1 }, "{read:?}");
            // The member is removed: another read of the frame is refused.
            refuse_with(&mut dom, probe, 1);
            let refused = settled(&mut dom).await;
            assert!(
                refused.contains("refusal=Some(TopicUnavailable)"),
                "{read:?}: {refused}"
            );
            let at_refusal = runs(&mut dom);
            // Admitted again, told by a `Topic` change alone (the refusal
            // screen has no Read again): the read runs again, answers, and
            // the refusal lifts.
            dom.in_runtime(|| {
                let mut refusing = probe.refusing;
                refusing.set(0);
            });
            notify_topic(&mut dom, live, "admitted");
            let recovered = settled(&mut dom).await;
            assert!(runs(&mut dom) > at_refusal, "{read:?}");
            // The topic and the workbench reads follow the change by their
            // own kinds: one run, no recovery run beside it.
            if matches!(read, FrameRead::Topic | FrameRead::Workbench) {
                assert_eq!(runs(&mut dom), at_refusal + 1, "{read:?}");
            }
            assert!(
                recovered.contains("refusal=None understanding=true agreement=true"),
                "{read:?}: {recovered}"
            );
            assert!(
                dom.in_runtime(|| probe.latch.peek().in_force()).is_none(),
                "{read:?}"
            );
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_refusal_that_lands_after_the_admission_lifts_by_one_recovery_run() {
        // The summary and policy reads follow no `Topic` change; the
        // understanding and agreement reads (always started) do.
        for (read, refusing) in [
            (FrameRead::ClientRelaySummary, 12_u8),
            (FrameRead::SharingPolicy, 13_u8),
        ] {
            let (mut dom, probe, live) = recovery_dom(read);
            let runs = |dom: &mut VirtualDom, read: FrameRead| {
                dom.in_runtime(|| probe.latch.peek().runs[read as usize].started)
            };
            let before = settled(&mut dom).await;
            assert!(
                before.contains("refusal=None understanding=true agreement=true"),
                "{read:?}: {before}"
            );
            // The member is removed: the read starts again and its answer, a
            // refusal, is still on its way.
            hold_answers(true);
            refuse_with(&mut dom, probe, refusing);
            settled(&mut dom).await;
            // Admitted again, told by a `Topic` change while that answer is
            // on its way: nothing is refused yet, so nothing recovers.
            dom.in_runtime(|| {
                let mut refusing = probe.refusing;
                refusing.set(0);
            });
            notify_topic(&mut dom, live, "admitted");
            let admitted = settled(&mut dom).await;
            assert!(admitted.contains("refusal=None"), "{read:?}: {admitted}");
            assert!(
                dom.in_runtime(|| probe.latch.peek().refusal).is_none(),
                "{read:?}"
            );
            let at_admission = runs(&mut dom, read);
            let understanding = runs(&mut dom, FrameRead::Understanding);
            // The late refusal lands and latches the frame. Recovery looks
            // again at the admission: the read runs once more, and so does
            // every other started read (its run for the admission started
            // before the refusal); the refusal lifts.
            hold_answers(false);
            let recovered = settled(&mut dom).await;
            assert!(
                dom.in_runtime(|| probe.latch.peek().refusal).is_some(),
                "{read:?}: the late refusal latched the frame"
            );
            assert_eq!(runs(&mut dom, read), at_admission + 1, "{read:?}");
            assert_eq!(
                runs(&mut dom, FrameRead::Understanding),
                understanding + 1,
                "{read:?}"
            );
            assert!(
                recovered.contains("refusal=None understanding=true agreement=true"),
                "{read:?}: {recovered}"
            );
            assert!(
                dom.in_runtime(|| probe.latch.peek().in_force()).is_none(),
                "{read:?}"
            );
            // Nothing more for the same change.
            settled(&mut dom).await;
            assert_eq!(runs(&mut dom, read), at_admission + 1, "{read:?}");
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_late_refusal_after_the_admission_reads_the_topic_and_the_workbench_again_once() {
        // The panel read that is refused follows no `Topic` change; the topic
        // and the workbench reads do, and run for the admission before the
        // refusal lands: only a run after it can lift it.
        for (read, refusing) in [
            (FrameRead::ClientRelaySummary, 12_u8),
            (FrameRead::SharingPolicy, 13_u8),
        ] {
            let (mut dom, probe, live) = recovery_dom(read);
            let runs = |dom: &mut VirtualDom, read: FrameRead| {
                dom.in_runtime(|| probe.latch.peek().runs[read as usize].started)
            };
            let before = settled(&mut dom).await;
            assert!(before.contains("refusal=None"), "{read:?}: {before}");
            // The member is removed: the refusal of the panel read is on its
            // way. Admitted again, told by a `Topic` change: both frame reads
            // run for it by their own kinds and answer.
            hold_answers(true);
            refuse_with(&mut dom, probe, refusing);
            settled(&mut dom).await;
            dom.in_runtime(|| {
                let mut refusing = probe.refusing;
                refusing.set(0);
            });
            notify_topic(&mut dom, live, "admitted");
            let admitted = settled(&mut dom).await;
            assert!(admitted.contains("refusal=None"), "{read:?}: {admitted}");
            let topic = runs(&mut dom, FrameRead::Topic);
            let workbench = runs(&mut dom, FrameRead::Workbench);
            // The late refusal latches the frame: both reads run once more
            // (their runs for the admission started before it) and the
            // refusal lifts. Every started read schedules exactly one
            // recovery run for it.
            let started = started_runs(&mut dom, probe)
                .iter()
                .filter(|runs| **runs > 0)
                .count() as u64;
            let scheduled_before = scheduled();
            hold_answers(false);
            let recovered = settled(&mut dom).await;
            assert!(
                dom.in_runtime(|| probe.latch.peek().refusal).is_some(),
                "{read:?}: the late refusal latched the frame"
            );
            assert_eq!(scheduled() - scheduled_before, started, "{read:?}");
            assert_eq!(runs(&mut dom, FrameRead::Topic), topic + 1, "{read:?}");
            assert_eq!(
                runs(&mut dom, FrameRead::Workbench),
                workbench + 1,
                "{read:?}"
            );
            assert!(recovered.contains("refusal=None"), "{read:?}: {recovered}");
            assert!(
                dom.in_runtime(|| probe.latch.peek().in_force()).is_none(),
                "{read:?}"
            );
            // Nothing more for the same change.
            settled(&mut dom).await;
            assert_eq!(scheduled() - scheduled_before, started, "{read:?}");
            assert_eq!(runs(&mut dom, FrameRead::Topic), topic + 1, "{read:?}");
            assert_eq!(
                runs(&mut dom, FrameRead::Workbench),
                workbench + 1,
                "{read:?}"
            );
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_topic_change_the_reads_follow_schedules_no_recovery_run_for_a_refusal_in_force() {
        // The frame is refused when the change arrives and every started read
        // follows `Topic` by its own kinds: each runs again for it and none
        // is scheduled besides (that is the start-count guarantee of the
        // healthy frame, pinned here on the recovery schedule itself). The
        // topic and workbench reads' answers are held, so the frame is still
        // refused when recovery looks at the change.
        let (mut dom, probe, live) = recovery_dom(FrameRead::Concepts);
        let before = settled(&mut dom).await;
        assert!(before.contains("refusal=None"), "{before}");
        refuse_with(&mut dom, probe, 1);
        let refused = settled(&mut dom).await;
        assert!(
            refused.contains("refusal=Some(TopicUnavailable)"),
            "{refused}"
        );
        let scheduled_before = scheduled();
        let topic = started_runs(&mut dom, probe)[FrameRead::Topic as usize];
        hold_frame_answers(true);
        dom.in_runtime(|| {
            let mut refusing = probe.refusing;
            refusing.set(0);
        });
        notify_topic(&mut dom, live, "admitted");
        let waiting = settled(&mut dom).await;
        assert!(
            waiting.contains("refusal=Some(TopicUnavailable)"),
            "the frame is refused while the answers are held: {waiting}"
        );
        assert_eq!(
            started_runs(&mut dom, probe)[FrameRead::Topic as usize],
            topic + 1,
            "the topic read ran for the change by its own kinds"
        );
        assert_eq!(scheduled(), scheduled_before);
        hold_frame_answers(false);
        let recovered = settled(&mut dom).await;
        assert!(recovered.contains("refusal=None"), "{recovered}");
        assert_eq!(scheduled(), scheduled_before);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_late_refusal_after_a_reset_that_left_no_notification_still_recovers() {
        // The policy read follows no live change: a reset leaves it alone, so
        // its refusal, held back, lands after the admission and after the
        // reset. The frame has rendered again in between, and the change the
        // admission brought is still the one recovery looks at.
        let read = FrameRead::SharingPolicy;
        let (mut dom, probe, live) = recovery_dom(read);
        let before = settled(&mut dom).await;
        assert!(before.contains("refusal=None"), "{before}");
        hold_answers(true);
        refuse_with(&mut dom, probe, 13);
        settled(&mut dom).await;
        dom.in_runtime(|| {
            let mut refusing = probe.refusing;
            refusing.set(0);
        });
        notify_topic(&mut dom, live, "admitted");
        settled(&mut dom).await;
        reset_unreadable(&mut dom, live);
        let reset = settled(&mut dom).await;
        assert!(reset.contains("refusal=None"), "{reset}");
        let topic = started_runs(&mut dom, probe)[FrameRead::Topic as usize];
        let started = started_runs(&mut dom, probe)
            .iter()
            .filter(|runs| **runs > 0)
            .count() as u64;
        let scheduled_before = scheduled();
        hold_answers(false);
        let recovered = settled(&mut dom).await;
        assert!(
            dom.in_runtime(|| probe.latch.peek().refusal).is_some(),
            "the late refusal latched the frame"
        );
        assert_eq!(scheduled() - scheduled_before, started);
        assert_eq!(
            started_runs(&mut dom, probe)[FrameRead::Topic as usize],
            topic + 1
        );
        assert!(recovered.contains("refusal=None"), "{recovered}");
        assert!(dom.in_runtime(|| probe.latch.peek().in_force()).is_none());
    }

    fn notify_kinds(
        dom: &mut VirtualDom,
        live: crate::live_updates::LiveState,
        changes: &[(ideapot_wire::ChangeKind, &str)],
    ) {
        // Every notification of one tick: what the frame sees of them is the
        // latest, as when they reach it together.
        dom.in_runtime(|| {
            let mut notification = live.notification;
            for (kind, cursor) in changes {
                notification.set(Some(ideapot_wire::ChangeNotificationWire {
                    schema_version: 1,
                    kind: kind.clone(),
                    topic_id: Some(concepts_topic()),
                    cursor: (*cursor).to_owned(),
                }));
            }
        });
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_material_change_reads_the_topic_once_alone_or_with_the_topic_change_it_comes_with() {
        use ideapot_wire::ChangeKind::{ExpertRequest, Material, Topic};
        let (mut dom, probe, live) = recovery_dom(FrameRead::Concepts);
        let before = settled(&mut dom).await;
        assert!(before.contains("refusal=None"), "{before}");
        let started = |dom: &mut VirtualDom| started_runs(dom, probe)[FrameRead::Topic as usize];
        let mut expected = started(&mut dom);
        // A change of a kind the topic read does not follow reads nothing.
        notify_kinds(&mut dom, live, &[(ExpertRequest, "other")]);
        settled(&mut dom).await;
        assert_eq!(started(&mut dom), expected);
        // A public material change is told by a `Material` and a `Topic`
        // change: the topic read starts once for both.
        notify_kinds(&mut dom, live, &[(Material, "m1"), (Topic, "t1")]);
        settled(&mut dom).await;
        expected += 1;
        assert_eq!(started(&mut dom), expected);
        // A private revision is told to its owner by a `Material` change
        // alone: the topic read starts once for it (the session's answers it
        // used may be stale).
        notify_kinds(&mut dom, live, &[(Material, "m2")]);
        settled(&mut dom).await;
        expected += 1;
        assert_eq!(started(&mut dom), expected);
    }

    #[test]
    fn the_first_read_of_the_frame_never_waits_for_a_material_change() {
        let material = ideapot_wire::ChangeNotificationWire {
            schema_version: 1,
            kind: ideapot_wire::ChangeKind::Material,
            topic_id: Some(concepts_topic()),
            cursor: "c2".into(),
        };
        // A `Material` change that was there when the frame made its first
        // read: asked at once.
        assert!(!material_wait(false, None, Some("c2"), Some(&material)));
        // After the first answer a new one waits, so a `Topic` change that
        // follows replaces the run before it asks.
        assert!(material_wait(true, Some("c1"), Some("c2"), Some(&material)));
        // The same minimum (a reload) and no notification ask at once.
        assert!(!material_wait(
            true,
            Some("c2"),
            Some("c2"),
            Some(&material)
        ));
        assert!(!material_wait(true, Some("c1"), Some("c2"), None));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_healthy_topic_change_starts_no_recovery_run_of_the_topic_or_workbench_read() {
        let (mut dom, probe, live) = recovery_dom(FrameRead::Concepts);
        let runs = |dom: &mut VirtualDom, read: FrameRead| {
            dom.in_runtime(|| probe.latch.peek().runs[read as usize].started)
        };
        let before = settled(&mut dom).await;
        assert!(before.contains("refusal=None"), "{before}");
        assert_eq!(runs(&mut dom, FrameRead::Topic), 1);
        assert_eq!(runs(&mut dom, FrameRead::Workbench), 1);
        // Each `Topic` change reads both once, by their own kinds, however
        // long it settles: no recovery run joins them while nothing is refused.
        for (n, cursor) in ["t1", "t2", "t3"].into_iter().enumerate() {
            notify_topic(&mut dom, live, cursor);
            settled(&mut dom).await;
            settled(&mut dom).await;
            assert_eq!(runs(&mut dom, FrameRead::Topic), 2 + n as u64, "{cursor}");
            assert_eq!(
                runs(&mut dom, FrameRead::Workbench),
                2 + n as u64,
                "{cursor}"
            );
        }
    }

    /// A reset of the live connection that carries no notification (an
    /// unreadable frame, a closed connection): only the epoch moves.
    fn reset_live(dom: &mut VirtualDom, live: crate::live_updates::LiveState) {
        dom.in_runtime(|| {
            let mut epoch = live.epoch;
            epoch += 1;
        });
    }

    /// A reset whose frame could not be read: the epoch moves and no
    /// notification is left.
    fn reset_unreadable(dom: &mut VirtualDom, live: crate::live_updates::LiveState) {
        dom.in_runtime(|| {
            let (mut epoch, mut notification) = (live.epoch, live.notification);
            epoch += 1;
            notification.set(None);
        });
    }

    /// The recovery runs scheduled so far on this thread (a test's own).
    fn scheduled() -> u64 {
        super::RECOVERY_SCHEDULED.with(std::cell::Cell::get)
    }

    fn started_runs(dom: &mut VirtualDom, probe: Refuse) -> [u64; 13] {
        dom.in_runtime(|| {
            let latch = probe.latch.peek();
            std::array::from_fn(|read| latch.runs[read].started)
        })
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_reset_reads_every_started_read_again_once() {
        // Each read that waits for its screen, started alone, beside the
        // reads that always run (the topic, the workbench, the understanding
        // and the agreement). The sharing policy read follows no live
        // change, so a reset is no reason to read it.
        for read in [
            FrameRead::Concepts,
            FrameRead::Impact,
            FrameRead::Executions,
            FrameRead::Attention,
            FrameRead::Artifacts,
            FrameRead::Handoff,
            FrameRead::ClientRelay,
            FrameRead::ClientRelaySummary,
        ] {
            let (mut dom, probe, live) = recovery_dom(read);
            let before = settled(&mut dom).await;
            assert!(before.contains("refusal=None"), "{read:?}: {before}");
            let started = started_runs(&mut dom, probe);
            assert_eq!(started[read as usize], 1, "{read:?}");
            reset_live(&mut dom, live);
            let after = settled(&mut dom).await;
            settled(&mut dom).await;
            // Every started read once more, the others none, and the frame
            // is what it was.
            let expected: [u64; 13] = std::array::from_fn(|n| match started[n] {
                0 => 0,
                runs => runs + 1,
            });
            assert_eq!(started_runs(&mut dom, probe), expected, "{read:?}");
            assert!(after.contains("refusal=None"), "{read:?}: {after}");
            // A second reset reads them once more.
            reset_live(&mut dom, live);
            settled(&mut dom).await;
            let expected: [u64; 13] = std::array::from_fn(|n| match started[n] {
                0 => 0,
                runs => runs + 2,
            });
            assert_eq!(started_runs(&mut dom, probe), expected, "{read:?}");
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_reset_starts_no_recovery_run_of_a_read_that_follows_no_live_change() {
        let read = FrameRead::SharingPolicy;
        let (mut dom, probe, live) = recovery_dom(read);
        settled(&mut dom).await;
        // The policy read fails in passing, and a `Topic` change reads it
        // again by recovery (there is a change to recover from).
        refuse_with(&mut dom, probe, 14);
        settled(&mut dom).await;
        notify_topic(&mut dom, live, "t1");
        settled(&mut dom).await;
        let failed = started_runs(&mut dom, probe)[read as usize];
        // A reset is no change of the topic: it starts no recovery run of
        // the read, however many times it comes.
        for _ in 0..2 {
            reset_live(&mut dom, live);
            settled(&mut dom).await;
            settled(&mut dom).await;
            assert_eq!(started_runs(&mut dom, probe)[read as usize], failed);
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_reset_that_meets_unauthenticated_clears_the_frame() {
        let (mut dom, probe, live) = recovery_dom(FrameRead::Concepts);
        let before = settled(&mut dom).await;
        // Positive control: every read applied, the drafts are there.
        assert!(
            before.contains("refusal=None understanding=true agreement=true stance_open=true statement_open=true pending=true question=What matters? session=true"),
            "{before}"
        );
        // The session ended: the live connection closes (the epoch alone
        // moves) and the topic read, started again, is refused by the
        // authentication layer.
        dom.in_runtime(|| {
            let mut refusing = probe.refusing;
            refusing.set(16);
        });
        reset_live(&mut dom, live);
        let after = settled(&mut dom).await;
        assert!(
            after.contains("refusal=Some(TopicUnavailable) understanding=false agreement=false stance_open=false statement_open=false pending=false question= session=false selection=0 open=false composing=false notice=false outcome=false check_draft=0 adopting=0 suggestion=false confirm=false"),
            "{after}"
        );
        assert!(dom.in_runtime(|| probe.latch.peek().in_force()).is_some());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_reset_keeps_drafts_and_unknown_requests_while_reads_succeed() {
        let (mut dom, _probe, live) = recovery_dom(FrameRead::Concepts);
        let before = settled(&mut dom).await;
        // Positive control: the drafts, the unknown suggestion request and
        // the read mark whose answer was lost are there.
        assert!(
            before.contains("refusal=None understanding=true agreement=true stance_open=true statement_open=true pending=true question=What matters? session=true")
                && before.contains("suggestion=true")
                && before.contains("composing=true"),
            "{before}"
        );
        // A reset whose reads all succeed again changes none of it.
        reset_live(&mut dom, live);
        settled(&mut dom).await;
        let after = settled(&mut dom).await;
        assert_eq!(after, before);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_failed_read_runs_again_once_per_topic_change() {
        let read = FrameRead::SharingPolicy;
        let (mut dom, probe, live) = recovery_dom(read);
        let runs = |dom: &mut VirtualDom| {
            dom.in_runtime(|| probe.latch.peek().runs[read as usize].started)
        };
        settled(&mut dom).await;
        // The policy read fails in passing (`denied`, no refusal).
        refuse_with(&mut dom, probe, 14);
        let failed = settled(&mut dom).await;
        assert!(failed.contains("refusal=None"), "{failed}");
        let mut expected = runs(&mut dom);
        // Each `Topic` change reads it again once, however long it settles.
        for cursor in ["t1", "t2", "t3"] {
            notify_topic(&mut dom, live, cursor);
            settled(&mut dom).await;
            expected += 1;
            assert_eq!(runs(&mut dom), expected, "{cursor}");
            settled(&mut dom).await;
            assert_eq!(runs(&mut dom), expected, "{cursor}");
        }
        // The frame is refused, by a refusal no older than `t3` (no read
        // marks it): recovery looks again and the same change starts nothing.
        dom.in_runtime(|| {
            let mut latch = probe.latch;
            latch.write().refuse(Refusal::TopicUnavailable);
        });
        let refused = settled(&mut dom).await;
        assert!(
            refused.contains("refusal=Some(TopicUnavailable)"),
            "{refused}"
        );
        assert_eq!(runs(&mut dom), expected);
        // A refusal older than `t3` (a read's refused run started before
        // it): one run after that refusal (only such a run counts toward
        // lifting it), and no other though the read's answer changes (it
        // reads well now) while the refusal is in force (the understanding
        // read keeps the frame refused).
        dom.in_runtime(|| {
            let (mut refusing, mut latch) = (probe.refusing, probe.latch);
            refusing.set(1);
            let mut latch = latch.write();
            latch.refuse(Refusal::TopicUnavailable);
            latch.recovering = Some("t3".into());
        });
        let refused = settled(&mut dom).await;
        expected += 1;
        assert_eq!(runs(&mut dom), expected);
        assert!(
            refused.contains("refusal=Some(TopicUnavailable)"),
            "{refused}"
        );
        settled(&mut dom).await;
        assert_eq!(runs(&mut dom), expected);
    }

    /// The person's notification read beside the frame's reads, failing
    /// with what would be a refusal of a topic read.
    #[component]
    fn NotificationLine() -> Element {
        let probe = use_context::<Refuse>();
        let opened = use_context::<RelayOpened>();
        let notifications = use_notification_read_from(
            use_signal(|| 0_u64),
            probe.reload,
            opened.settings,
            || async { Err(coded()) },
        );
        let fine = ReadStatus {
            failed: false,
            updating: false,
        };
        let mut reads = [fine; 15];
        reads[13] = notifications.status();
        let freshness = frame_freshness(reads);
        rsx! {
            p { "notifications_failed={notifications.failed()} settings={notifications.settings().is_some()} freshness={freshness:?}" }
        }
    }

    #[component]
    fn NotificationHarness() -> Element {
        rsx! {
            RefusalHarness {}
            NotificationLine {}
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_failed_notification_read_does_not_refuse_the_frame() {
        let mut dom = VirtualDom::new(NotificationHarness);
        let (probe, relay) = dom.in_scope(ScopeId::ROOT, || {
            (
                Refuse {
                    reload: Signal::new(0),
                    latch: Signal::new(FrameLatch::default()),
                    refusing: Signal::new(0),
                    concepts_active: Signal::new(false),
                    impact_active: Signal::new(false),
                    attention_active: Signal::new(false),
                    artifacts_active: Signal::new(false),
                },
                relay_opened(false, false, true),
            )
        });
        dom.provide_root_context(probe);
        dom.provide_root_context(relay);
        let live = dom.in_scope(ScopeId::ROOT, live_state);
        dom.provide_root_context(live);
        dom.rebuild_in_place();
        // The settings are the person's: their read fails (with a coded
        // refusal, even) and says so in its panel and in the header's line,
        // but the frame shows the topic, its reads and its drafts.
        let html = settled(&mut dom).await;
        assert!(
            html.contains("notifications_failed=true settings=false freshness=NotCurrent"),
            "{html}"
        );
        assert!(
            html.contains("refusal=None understanding=true agreement=true stance_open=true")
                && html.contains("sharing_policy=true"),
            "{html}"
        );
        assert!(dom.in_runtime(|| probe.latch.peek().in_force()).is_none());
        // A read again changes nothing about that.
        refuse_with(&mut dom, probe, 0);
        let again = settled(&mut dom).await;
        assert!(again.contains("refusal=None"), "{again}");
        // Positive control: the same refusal on the topic's policy read
        // refuses the frame.
        refuse_with(&mut dom, probe, 13);
        let refused = settled(&mut dom).await;
        assert!(
            refused.contains("refusal=Some(TopicUnavailable)"),
            "{refused}"
        );
    }

    thread_local! {
        /// Whether the stand-in notification read fails.
        static NOTIFICATIONS_FAIL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// The header's Read again of [`NotificationRetained`].
    #[derive(Clone, Copy)]
    struct NotificationReload(Signal<u64>);

    /// The person's notification read, answering per [`NOTIFICATIONS_FAIL`].
    #[component]
    fn NotificationRetained() -> Element {
        let NotificationReload(reload) = use_context::<NotificationReload>();
        let notifications = use_notification_read_from(
            use_signal(|| 0_u64),
            reload,
            use_signal(|| true),
            || async {
                if NOTIFICATIONS_FAIL.with(std::cell::Cell::get) {
                    Err(ServerFnError::Response("offline".into()))
                } else {
                    Ok(NotificationSettingsWire {
                        expert_requests: ideapot_wire::NotificationDeliveryWire::DailySummary,
                        changes_affecting_me: ideapot_wire::NotificationDeliveryWire::Immediate,
                    })
                }
            },
        );
        let fine = ReadStatus {
            failed: false,
            updating: false,
        };
        let mut reads = [fine; 15];
        reads[13] = notifications.status();
        let freshness = frame_freshness(reads);
        let shown = notifications
            .settings()
            .map(|settings| settings.expert_requests);
        rsx! {
            p { "failed={notifications.failed()} settings={shown:?} freshness={freshness:?}" }
        }
    }

    fn notification_dom(fail: bool) -> (VirtualDom, NotificationReload) {
        NOTIFICATIONS_FAIL.with(|failing| failing.set(fail));
        let mut dom = VirtualDom::new(NotificationRetained);
        let reload = dom.in_scope(ScopeId::ROOT, || NotificationReload(Signal::new(0)));
        dom.provide_root_context(reload);
        dom.rebuild_in_place();
        (dom, reload)
    }

    fn read_notifications_again(dom: &mut VirtualDom, reload: NotificationReload, fail: bool) {
        NOTIFICATIONS_FAIL.with(|failing| failing.set(fail));
        dom.in_runtime(|| {
            let NotificationReload(mut reload) = reload;
            reload += 1;
        });
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_failed_notification_read_again_keeps_the_last_successful_settings() {
        let (mut dom, reload) = notification_dom(false);
        let read = settled(&mut dom).await;
        assert!(
            read.contains("failed=false settings=Some(DailySummary) freshness=Current"),
            "{read}"
        );
        // A read again fails: the last successful settings stay, the read
        // says it failed and the header's line is not current.
        read_notifications_again(&mut dom, reload, true);
        let failed = settled(&mut dom).await;
        assert!(
            failed.contains("failed=true settings=Some(DailySummary) freshness=NotCurrent"),
            "{failed}"
        );
        // A read again that succeeds is current again.
        read_notifications_again(&mut dom, reload, false);
        let again = settled(&mut dom).await;
        assert!(
            again.contains("failed=false settings=Some(DailySummary) freshness=Current"),
            "{again}"
        );
        // A first read that fails has nothing to keep.
        let (mut dom, _) = notification_dom(true);
        let first = settled(&mut dom).await;
        assert!(
            first.contains("failed=true settings=None freshness=NotCurrent"),
            "{first}"
        );
    }

    // ── The panel reads: one request on the wire ─────────────────────────

    #[derive(Clone, Copy)]
    struct FlightProbe {
        topic: Signal<Uuid>,
        active: Signal<bool>,
        revision: Signal<u64>,
        reload: Signal<u64>,
        latch: Signal<FrameLatch>,
        attention: Signal<Option<PanelRead<crate::attention::AttentionSnapshot>>>,
        impact: Signal<Option<PanelRead<ImpactSnapshot>>>,
    }

    /// The frame's attention and impact reads, their requests held back.
    #[component]
    fn PanelFlightHarness() -> Element {
        let probe = use_context::<FlightProbe>();
        let triggers = ReadTriggers {
            revision: probe.revision,
            reload: probe.reload,
            active: Some(probe.active),
        };
        let topic = (probe.topic)().to_string();
        let attention = crate::attention::use_attention_read_from(
            topic.clone(),
            triggers,
            probe.latch,
            |_topic: String, minimum| {
                crate::live_updates::held_reads::read("attention", minimum, |_| {
                    crate::attention::fixtures::list(
                        None,
                        crate::attention::fixtures::immediate(),
                        Vec::new(),
                    )
                })
            },
        );
        let impact =
            use_impact_read_from(topic, triggers, probe.latch, |_topic: String, minimum| {
                crate::live_updates::held_reads::read("impact", minimum, |_| {
                    crate::form::tests::impact_read()
                })
            });
        use_hook(|| {
            let (mut handed_attention, mut handed_impact) = (probe.attention, probe.impact);
            handed_attention.set(Some(attention));
            handed_impact.set(Some(impact));
        });
        rsx! {}
    }

    fn panel_flight_harness() -> (VirtualDom, FlightProbe, crate::live_updates::LiveState) {
        let mut dom = VirtualDom::new(PanelFlightHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || FlightProbe {
            topic: Signal::new(concepts_topic()),
            active: Signal::new(true),
            revision: Signal::new(0),
            reload: Signal::new(0),
            latch: Signal::new(FrameLatch::default()),
            attention: Signal::new(None),
            impact: Signal::new(None),
        });
        dom.provide_root_context(probe);
        let live = dom.in_scope(ScopeId::ROOT, live_state);
        dom.provide_root_context(live);
        dom.rebuild_in_place();
        (dom, probe, live)
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_panel_shows_completed_reads_while_changes_keep_arriving() {
        use crate::live_updates::held_reads;
        let (mut dom, probe, live) = panel_flight_harness();
        let names = ["attention", "impact"];
        let shown = |dom: &VirtualDom, expected: &str, asked: Option<&str>| {
            dom.in_runtime(|| {
                let attention = probe.attention.peek().unwrap().snapshot().unwrap();
                let impact = probe.impact.peek().unwrap().snapshot().unwrap();
                assert_eq!(attention.cursor, expected);
                assert_eq!(impact.cursor, expected);
                assert_eq!(attention.minimum.as_deref(), asked);
                assert_eq!(impact.minimum.as_deref(), asked);
            });
        };
        held_reads::drive(&mut dom).await;
        for (change, reflected, asked) in [("c1", "r0", None), ("c2", "r1", Some("c1"))] {
            held_reads::notify(
                &mut dom,
                live,
                ideapot_wire::ChangeKind::Topic,
                concepts_topic(),
                change,
            );
            held_reads::drive(&mut dom).await;
            for name in names {
                assert_eq!(held_reads::on_the_wire(name), 1);
                held_reads::answer(name);
            }
            held_reads::drive(&mut dom).await;
            shown(&dom, reflected, asked);
            dom.in_runtime(|| {
                let latch = probe.latch.peek();
                for read in [FrameRead::Attention, FrameRead::Impact] {
                    assert_eq!(latch.runs[read as usize].ok, 0);
                }
            });
        }
        for name in names {
            assert_eq!(
                held_reads::sent(name),
                [None, Some("c1".into()), Some("c2".into())]
            );
            assert_eq!(held_reads::on_the_wire(name), 1);
            held_reads::answer(name);
        }
        held_reads::drive(&mut dom).await;
        shown(&dom, "r2", Some("c2"));
        dom.in_runtime(|| {
            let latch = probe.latch.peek();
            for read in [FrameRead::Attention, FrameRead::Impact] {
                assert_eq!(
                    latch.runs[read as usize].ok,
                    latch.runs[read as usize].started
                );
            }
        });
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_panel_does_not_show_answers_from_a_previous_activation_or_topic() {
        use crate::live_updates::held_reads;
        let (mut dom, probe, live) = panel_flight_harness();
        let names = ["attention", "impact"];
        let shown = |dom: &VirtualDom| {
            dom.in_runtime(|| {
                (
                    probe
                        .attention
                        .peek()
                        .unwrap()
                        .snapshot()
                        .map(|read| read.cursor.clone()),
                    probe
                        .impact
                        .peek()
                        .unwrap()
                        .snapshot()
                        .map(|read| read.cursor.clone()),
                )
            })
        };
        held_reads::drive(&mut dom).await;
        let mut active = probe.active;
        dom.in_runtime(|| active.set(false));
        held_reads::drive(&mut dom).await;
        dom.in_runtime(|| active.set(true));
        held_reads::notify(
            &mut dom,
            live,
            ideapot_wire::ChangeKind::Topic,
            concepts_topic(),
            "c1",
        );
        held_reads::drive(&mut dom).await;
        for name in names {
            assert_eq!(held_reads::sent(name).len(), 1);
            held_reads::answer(name);
        }
        held_reads::drive(&mut dom).await;
        assert_eq!(shown(&dom), (None, None));
        for name in names {
            assert_eq!(held_reads::sent(name), [None, Some("c1".into())]);
        }

        let next = Uuid::from_u128(100);
        let mut topic = probe.topic;
        dom.in_runtime(|| topic.set(next));
        held_reads::notify(&mut dom, live, ideapot_wire::ChangeKind::Topic, next, "c2");
        held_reads::drive(&mut dom).await;
        for name in names {
            held_reads::answer(name);
        }
        held_reads::drive(&mut dom).await;
        assert_eq!(shown(&dom), (None, None));
        for name in names {
            assert_eq!(
                held_reads::sent(name),
                [None, Some("c1".into()), Some("c2".into())]
            );
            held_reads::answer(name);
        }
        held_reads::drive(&mut dom).await;
        assert_eq!(shown(&dom), (Some("r2".into()), Some("r2".into())));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_panel_read_keeps_one_request_on_the_wire_and_reads_once_after_it() {
        use crate::live_updates::held_reads;
        let (mut dom, probe, live) = panel_flight_harness();
        let c = |cursor: &str| Some(cursor.to_owned());
        let shown = |dom: &VirtualDom| {
            dom.in_runtime(|| {
                let attention = (*probe.attention.peek()).expect("the attention read");
                let impact = (*probe.impact.peek()).expect("the impact read");
                (
                    attention.snapshot().map(|read| read.cursor.clone()),
                    impact.snapshot().map(|read| read.cursor.clone()),
                )
            })
        };
        let runs = |dom: &VirtualDom, read: FrameRead| {
            dom.in_runtime(|| {
                let runs = probe.latch.peek().runs[read as usize];
                (runs.started, runs.ok)
            })
        };
        held_reads::drive(&mut dom).await;
        for name in ["attention", "impact"] {
            assert_eq!(held_reads::sent(name), [None], "{name}");
        }
        // While each request is on the wire, live changes both reads follow,
        // a reset, a confirmed command and Read again restart the reads and
        // send nothing.
        for cursor in ["c1", "c2", "c3"] {
            held_reads::notify(
                &mut dom,
                live,
                ideapot_wire::ChangeKind::Topic,
                concepts_topic(),
                cursor,
            );
            held_reads::drive(&mut dom).await;
        }
        held_reads::reset(&mut dom, live);
        dom.in_runtime(|| {
            let (mut revision, mut reload) = (probe.revision, probe.reload);
            revision += 1;
            reload += 1;
        });
        held_reads::drive(&mut dom).await;
        for name in ["attention", "impact"] {
            assert_eq!(held_reads::on_the_wire(name), 1, "{name}");
            assert_eq!(held_reads::sent(name).len(), 1, "{name}");
        }
        // The answers of the superseded runs are not applied, and those runs
        // count no success in the latch; exactly one more request of each
        // read follows, with the newest minimum.
        for name in ["attention", "impact"] {
            held_reads::answer(name);
        }
        held_reads::drive(&mut dom).await;
        for name in ["attention", "impact"] {
            assert_eq!(held_reads::sent(name), [None, c("c3")], "{name}");
        }
        assert_eq!(shown(&dom), (None, None));
        let (attention_started, attention_ok) = runs(&dom, FrameRead::Attention);
        let (impact_started, impact_ok) = runs(&dom, FrameRead::Impact);
        assert!(attention_started > 2 && impact_started > 2);
        assert_eq!((attention_ok, impact_ok), (0, 0));
        for name in ["attention", "impact"] {
            held_reads::answer(name);
        }
        held_reads::drive(&mut dom).await;
        for name in ["attention", "impact"] {
            assert_eq!(held_reads::sent(name).len(), 2, "{name}");
        }
        assert_eq!(shown(&dom), (c("r1"), c("r1")));
        // The latest run is the one that succeeded.
        for read in [FrameRead::Attention, FrameRead::Impact] {
            let (started, ok) = runs(&dom, read);
            assert_eq!(ok, started, "{read:?}");
        }
    }
}
