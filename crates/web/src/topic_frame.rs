//! What the screens of one topic (overview, evidence and claims,
//! understanding and stance, decision, concepts, impact, artifacts) share. The
//! `TopicFrame` layout in `routes` reads the topic once and owns the
//! workbench read, the private AI session and the sharing selection; moving
//! between areas never reads them again and keeps the person's drafts,
//! content view and selections. The concepts read starts the first time the
//! concepts screen opens, the impact and executions reads the first time the
//! impact screen opens, the attention list's read (with its read marks) the
//! first time the overview or the impact screen opens, the artifacts and
//! handoff reads the first time either screen of the artifacts area (the
//! artifacts or the handoff screen) opens; each then lives with the frame,
//! and so does the external handoff's state (its choice, preview and kept
//! requests).

use std::future::Future;
use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::agreement::TopicAgreementWire;
use ideapot_wire::artifact::ArtifactsWire;
use ideapot_wire::concept::ConceptsWire;
use ideapot_wire::delivery::HandoffCandidatesWire;
use ideapot_wire::execution::ExecutionsWire;
use ideapot_wire::impact::ImpactReviewWire;
use ideapot_wire::understanding::TopicUnderstandingWire;
use ideapot_wire::workbench::TopicWorkbenchWire;

use crate::context_header::{RefusedTopic, TopicContext};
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

/// One applied read of an understanding or decision panel: the wire value and
/// the reload generation the read was made under (forms discard or re-pin a
/// rejected draft when it changes).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PanelSnapshot<W> {
    /// Shared, so the panel's parts take it without copying the read.
    pub(crate) data: Rc<W>,
    pub(crate) cursor: String,
    pub(crate) reload: u64,
}

pub(crate) type UnderstandingSnapshot = PanelSnapshot<TopicUnderstandingWire>;
pub(crate) type AgreementSnapshot = PanelSnapshot<TopicAgreementWire>;
pub(crate) type ConceptsSnapshot = PanelSnapshot<ConceptsWire>;
pub(crate) type ImpactSnapshot = PanelSnapshot<ImpactReviewWire>;
pub(crate) type ExecutionsSnapshot = PanelSnapshot<ExecutionsWire>;
pub(crate) type ArtifactsSnapshot = PanelSnapshot<ArtifactsWire>;
pub(crate) type HandoffSnapshot = PanelSnapshot<HandoffCandidatesWire>;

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
/// the executions, the attention, the artifacts or the handoff read) latches
/// it; while latched nothing protected is shown, whatever any resource still
/// holds. It lifts only when every read has produced a successful result from
/// a run that started after the refusal, so a cached pre-refusal result can
/// never bring the frame back. A read that never ran (the concepts read
/// before its screen first opened, the impact and executions reads before the
/// impact screen first opened, the attention read before the overview or the
/// impact area first opened, the artifacts and handoff reads before a screen
/// of the artifacts area first opened) holds nothing back.
#[derive(Default, Debug, Clone, PartialEq)]
pub(crate) struct FrameLatch {
    runs: [Runs; 10],
    refusal: Option<Refusal>,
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
        for runs in &mut self.runs {
            runs.need = runs.started;
        }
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

/// A refusal of an understanding or agreement read: the code first (the
/// topic read's rule), then, because those two server functions refuse with
/// the bare message `not found`, that message. This is the one comparison of
/// a panel read's message text in the crate.
pub(crate) fn panel_read_refused(error: &ServerFnError) -> Option<Refusal> {
    topic_read_refusal(error).or_else(|| match error {
        ServerFnError::ServerError { message, .. } if message == crate::command::NOT_FOUND => {
            Some(Refusal::TopicUnavailable)
        }
        _ => None,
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

/// [`use_panel_read`] for a read that may start only once `active` is set
/// (its screen opened) and then follows the same triggers. Before that no
/// request is made and no run counts in the latch.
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
        reload,
        active,
    } = triggers;
    let mut live = use_context::<crate::live_updates::LiveState>();
    let minimum = crate::live_updates::use_minimum(Some(topic_id.clone()), kinds);
    let resource = use_resource(use_reactive!(|topic_id| {
        let started = active.is_none_or(|active| active());
        let _revision = revision();
        let reload = reload();
        let minimum = minimum();
        let run = started.then(|| latch.write().start(read));
        async move {
            // Not started: no request, and no answer until the screen opens
            // (the next run replaces this one).
            let Some(run) = run else {
                return std::future::pending().await;
            };
            let result =
                crate::live_updates::read_reflected(|| fetch(topic_id.clone(), minimum.clone()))
                    .await
                    .map(|(data, cursor)| {
                        if minimum.is_some() {
                            live.applied.set(Some(cursor.clone()));
                        }
                        Rc::new(PanelSnapshot {
                            data: Rc::new(data),
                            cursor,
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
    PanelRead {
        resource,
        state,
        latch,
        refused: panel_read_refused,
        active,
    }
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

/// The panels', the concepts screen's, the impact screen's and the artifacts
/// area's reads and forms the frame owns.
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
    pub(crate) understanding_forms: crate::understanding_forms::UnderstandingForms,
    pub(crate) agreement_forms: crate::agreement_forms::AgreementForms,
    pub(crate) concept_forms: crate::concept_forms::ConceptForms,
    pub(crate) impact_forms: crate::impact_forms::ImpactForms,
    pub(crate) artifact_forms: crate::artifact_forms::ArtifactForms,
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
/// concepts, impact, executions, attention, artifacts and handoff reads' too,
/// once started) is dropped, the attention list's read marks and
/// announcements are cleared and the S-07, S-08, S-06, S-09 and S-10 drafts
/// and requests are cleared, the handoff's kept requests of the topic in the
/// app layout included. `earlier` is
/// the fresh refusal of the topic and workbench reads (`purge_workbench` drops
/// the workbench's retained read), `held` the workbench's refusal in force.
/// Returns the refusal in force, the one the refusal screen shows.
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
        understanding_forms,
        agreement_forms,
        concept_forms,
        impact_forms,
        artifact_forms,
        handoff,
        assistant,
        sharing,
        expert,
        suggestions,
        open,
        attention,
    } = panels;
    let fresh = earlier
        .or(understanding.latest_refusal())
        .or(agreement.latest_refusal())
        .or(concepts.latest_refusal())
        .or(impact.latest_refusal())
        .or(executions.latest_refusal())
        .or(attention.read.latest_refusal())
        .or(artifacts.latest_refusal())
        .or(handoff_read.latest_refusal());
    let in_force = fresh
        .or(held)
        .or(understanding.refusal())
        .or(agreement.refusal())
        .or(concepts.refusal())
        .or(impact.refusal())
        .or(executions.refusal())
        .or(attention.read.refusal())
        .or(artifacts.refusal())
        .or(handoff_read.refusal());
    let mut latch = latch;
    use_effect(use_reactive!(|fresh| {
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
                attention.reset();
                understanding_forms.reset();
                agreement_forms.reset();
                concept_forms.reset();
                impact_forms.reset();
                artifact_forms.reset();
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
/// of the frame's ten reads makes it "not current" (the last read stays on
/// screen), a read under way "updating" (a read that has not started is
/// neither).
pub(crate) fn frame_freshness(reads: [ReadStatus; 10]) -> crate::context_header::Freshness {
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

#[cfg(all(test, feature = "server"))]
mod tests {
    use super::*;

    const READS: [FrameRead; 10] = [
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
    ];

    /// A frame whose ten reads each finished well once.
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
            panel_read_refused(&ServerFnError::new(crate::command::NOT_FOUND)),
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
                panel_read_refused(&ServerFnError::new(message)),
                None,
                "{message}"
            );
        }
        assert_eq!(
            topic_read_refusal(&ServerFnError::new(crate::command::NOT_FOUND)),
            None
        );
    }

    #[test]
    fn a_refused_panel_read_is_dropped_for_good_and_a_transient_failure_keeps_it() {
        let snapshot = Rc::new(PanelSnapshot {
            data: Rc::new(7_u8),
            cursor: "c1".into(),
            reload: 0,
        });
        let ok: ReadResult<PanelSnapshot<u8>> = Ok(snapshot);
        let transient: ReadResult<PanelSnapshot<u8>> = Err(ServerFnError::new("down"));
        let refused: ReadResult<PanelSnapshot<u8>> =
            Err(ServerFnError::new(crate::command::NOT_FOUND));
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

    fn status(failed: bool, updating: bool) -> ReadStatus {
        ReadStatus { failed, updating }
    }

    #[test]
    fn a_failed_panel_read_makes_the_header_not_current() {
        use crate::context_header::Freshness;
        let fine = status(false, false);
        // Positive control: nothing failing or under way is current.
        assert_eq!(frame_freshness([fine; 10]), Freshness::Current);
        // A failure of any one of the ten reads, the workbench read being
        // fine, is not current.
        for failing in 0..10 {
            let mut reads = [fine; 10];
            reads[failing] = status(true, false);
            assert_eq!(
                frame_freshness(reads),
                Freshness::NotCurrent,
                "read {failing} failed"
            );
        }
        // A read under way is updating, and a failure wins over it.
        for updating in 0..10 {
            let mut reads = [fine; 10];
            reads[updating] = status(false, true);
            assert_eq!(
                frame_freshness(reads),
                Freshness::Updating,
                "read {updating}"
            );
            reads[(updating + 1) % 10] = status(true, false);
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
        Err(ServerFnError::new("down"))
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
            #[cfg(feature = "web")]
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
        /// artifacts read, 9: the handoff read (10: it fails in passing).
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

    /// The frame's panel reads, forms and refusal reaction, with a draft in
    /// each store, drawn as the facts the tests read.
    #[component]
    fn RefusalHarness() -> Element {
        let probe = use_context::<Refuse>();
        let understanding_revision = use_signal(|| 0_u64);
        let agreement_revision = use_signal(|| 0_u64);
        let refusing = probe.refusing;
        let understanding = use_panel_read(
            FrameRead::Understanding,
            KINDS,
            "topic".into(),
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
            "topic".into(),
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
            "topic".into(),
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
        let impact = use_impact_read_from(
            "topic".into(),
            impact_triggers,
            probe.latch,
            move |_topic: String, _minimum: Option<String>| async move {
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
            "topic".into(),
            impact_triggers,
            probe.latch,
            move |_topic: String, _minimum: Option<String>| async move {
                if *refusing.peek() == 5 {
                    // The bare message the service refuses with.
                    Err(ServerFnError::new(crate::command::NOT_FOUND))
                } else {
                    Ok(ideapot_wire::ReflectedReadWire::Ready {
                        value: crate::form::tests::executions_read(),
                        cursor: "c1".into(),
                    })
                }
            },
        );
        let attention = crate::attention::use_topic_attention_from(
            "topic".into(),
            probe.reload,
            probe.latch,
            probe.attention_active,
            move |_topic: String, _minimum: Option<String>| async move {
                if *refusing.peek() == 6 {
                    Err(coded())
                } else if *refusing.peek() == 7 {
                    Err(ServerFnError::new("down"))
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
            "topic".into(),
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
            "topic".into(),
            artifacts_triggers,
            probe.latch,
            move |_topic: String, _minimum: Option<String>| async move {
                if *refusing.peek() == 9 {
                    // The bare message the service refuses with.
                    Err(ServerFnError::new(crate::command::NOT_FOUND))
                } else if *refusing.peek() == 10 {
                    Err(ServerFnError::new("down"))
                } else {
                    Ok(ideapot_wire::ReflectedReadWire::Ready {
                        value: crate::form::tests::handoff_read(),
                        cursor: "c1".into(),
                    })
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
            None,
            None,
            PanelFrame {
                understanding,
                agreement,
                concepts,
                impact,
                executions,
                artifacts,
                handoff_read,
                understanding_forms,
                agreement_forms,
                concept_forms,
                impact_forms,
                artifact_forms: crate::artifact_forms::use_artifact_forms(use_signal(|| 0_u64)),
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
                "refusal={refusal:?} understanding={understanding.snapshot().is_some()} agreement={agreement.snapshot().is_some()} stance_open={stance_open} statement_open={statement_open} pending={pending} question={question} session={session} selection={selection} open={open} composing={composing} notice={notice} outcome={outcome} check_draft={check_draft} adopting={adopting} suggestion={suggestion} confirm={confirm} concepts={concepts.snapshot().is_some()} concept_term={concept_term} concept_add_open={concept_add_open} corrected={corrected} impact={impact.snapshot().is_some()} executions={executions.snapshot().is_some()} attention={attention.read.snapshot().is_some()} marks=[{marks_line}] seen={seen_line} announcement={announcement_line} artifacts={artifacts.snapshot().is_some()} handoff={handoff_read.snapshot().is_some()}"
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
                #[cfg(feature = "web")]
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
            #[cfg(feature = "web")]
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
                #[cfg(feature = "web")]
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
            #[cfg(feature = "web")]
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
            #[cfg(feature = "web")]
            epoch: Signal::new(0),
            applied: Signal::new(None),
        }
    }

    /// The refusal harness with the impact screen opened or not.
    fn refusal_dom(impact_active: bool) -> (VirtualDom, Refuse) {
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
        let live = dom.in_scope(ScopeId::ROOT, live_state);
        dom.provide_root_context(live);
        dom.rebuild_in_place();
        (dom, probe)
    }

    fn refuse_with(dom: &mut VirtualDom, probe: Refuse, refusing: u8) {
        dom.in_runtime(|| {
            let (mut refusing_signal, mut reload) = (probe.refusing, probe.reload);
            refusing_signal.set(refusing);
            reload += 1;
        });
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
                    Err::<ideapot_wire::ReflectedReadWire<ImpactReviewWire>, _>(ServerFnError::new(
                        "down",
                    ))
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
                    Err::<ideapot_wire::ReflectedReadWire<ExecutionsWire>, _>(ServerFnError::new(
                        "down",
                    ))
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
        Err(ServerFnError::new("down"))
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
                #[cfg(feature = "web")]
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
                        ServerFnError::new("down"),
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
                    Err::<ideapot_wire::ReflectedReadWire<ArtifactsWire>, _>(ServerFnError::new(
                        "down",
                    ))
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
                        ServerFnError::new("down"),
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
}
