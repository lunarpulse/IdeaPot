// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Every AI job as a progress stream (14.1, 14.2).
//!
//! The four server functions that call the model — `ask_topic_ai` (a private
//! question, an objection's question included), `generate_sharing_summary`,
//! `check_topic_breadth_depth` and `suggest_wording_clarification` — answer
//! with the `ideapot_wire::progress` framing: the magic, a `Progress` frame
//! for each stage the job enters, then exactly one `Completed` frame. The
//! client never looks at the HTTP status of a stream, so every refusal
//! travels inside the stream as a `Completed` frame.
//!
//! Each server function keeps its own checks before the job, in its own
//! order and with its own sentences ([`Job`]); [`job_stream`] turns a sentence
//! into its refusal code. Everything after is shared: the job runs as its own
//! task on the server runtime, with the requester's identity wrapped around
//! it again, so a requester who leaves does not cancel it and the same
//! command sent again replays its result. Before each frame the requester's
//! access to the session is decided again (AD-8); once it is lost, no further
//! stage is sent and the stream closes with a refusal that names nothing.
//! Progress goes to the requester's response only: no ledger, content store,
//! change feed or log.
//!
//! On the client [`read_job_stream`] reads the frames to the job's outcome
//! and turns a refusal code back into the coded error a server function
//! sends, so each form classifies it exactly as a refusal before the stream;
//! [`stage_text`] words each
//! stage it reports from the catalog, and [`ProgressLine`] shows it at the
//! control that started the job.

use dioxus::fullstack::{ByteStream, RequestError};
use dioxus::prelude::*;
use ideapot_wire::{
    AiSessionWire, DecodeError, JobFailureWire, JobKindWire, JobOutcomeWire, ProgressDecoder,
    ProgressFrameWire, ProgressStageWire, WIRE_SCHEMA_VERSION,
};

use crate::form::ProgressShown;
use crate::i18n::{use_text, Msg};

/// The refusal the server sent for `code` before the stream, as the coded
/// error every form classifies by code. A code this build does not know is the
/// general refusal.
pub(crate) fn refusal_error(code: JobFailureWire) -> ServerFnError {
    use ideapot_wire::MessageCodeWire as C;
    crate::refusal::refused(match code {
        JobFailureWire::Coded(coded) => match coded.code() {
            Some(code) => code,
            None => return crate::refusal::unrecognized(),
        },
        JobFailureWire::NotFound => C::NotFound,
        JobFailureWire::Unauthenticated => C::Unauthenticated,
        JobFailureWire::Denied => C::Denied,
        JobFailureWire::BudgetExhausted => C::BudgetExhausted,
        JobFailureWire::Conflict => C::RequestConflict,
        JobFailureWire::AiUnavailable => C::AiUnavailable,
        JobFailureWire::InvalidRequest => C::InvalidRequest,
        JobFailureWire::EvidenceChanged => C::EvidenceChanged,
        JobFailureWire::NotRelated => C::NotRelated,
        JobFailureWire::NoWording => C::NoWording,
        JobFailureWire::SourceNotSent => C::SourceNotSent,
        JobFailureWire::CallInterrupted => C::CallInterrupted,
        JobFailureWire::CallConflict => C::CallConflict,
        JobFailureWire::CallDenied => C::CallDenied,
        JobFailureWire::CallUnavailable => C::CallUnavailable,
        JobFailureWire::Unavailable | JobFailureWire::Unknown => C::SessionUnavailable,
    })
}

/// The server may or may not have recorded the job: the form keeps the exact
/// request, and sending it again returns the recorded result. `reason` is a
/// token for debugging; the screens never show it.
fn outcome_unknown(reason: &str) -> ServerFnError {
    ServerFnError::Request(RequestError::Decode(reason.to_owned()))
}

/// The error a layer in front of the server function wrote instead of a
/// stream (an expired session, for one); a body that is not one leaves the
/// outcome unknown.
fn unframed_error(body: &[u8]) -> ServerFnError {
    crate::refusal::from_error_body(body)
        .unwrap_or_else(|| outcome_unknown("unframed_body_unreadable"))
}

/// The sentence that says the stage a job entered. Progress carries codes
/// only; the catalog words them: gathering the context and waiting for the
/// model read alike for every job, checking and saving names what the job
/// records. A stage this build does not know (or of another schema version)
/// says the general `Working…`. A new job names its stages here.
pub(crate) fn stage_text(job: JobKindWire, stage: ProgressStageWire) -> Msg {
    match (job, stage) {
        (JobKindWire::ClaimDraftProposal, ProgressStageWire::ContextAssembly) => {
            Msg::ProgressClaimDraftContext
        }
        (JobKindWire::ClaimDraftProposal, ProgressStageWire::ModelWait) => {
            Msg::ProgressClaimDraftModel
        }
        (JobKindWire::ClaimDraftProposal, ProgressStageWire::Recording) => {
            Msg::ProgressClaimDraftRecording
        }
        (_, ProgressStageWire::ContextAssembly) => Msg::ProgressContext,
        (_, ProgressStageWire::ModelWait) => Msg::ProgressModel,
        (JobKindWire::PrivateQuestion, ProgressStageWire::Recording) => Msg::ProgressAskSaving,
        (JobKindWire::ShareSummary, ProgressStageWire::Recording) => Msg::ProgressSummarySaving,
        (JobKindWire::BreadthDepthCheck, ProgressStageWire::Recording) => Msg::ProgressCheckSaving,
        (JobKindWire::WordingClarification, ProgressStageWire::Recording) => {
            Msg::ProgressWordingSaving
        }
        (JobKindWire::AutomaticQuestions, ProgressStageWire::Recording) => {
            Msg::ProgressAutomaticQuestionRecording
        }
        (JobKindWire::AutomaticAnswerReview, ProgressStageWire::Recording) => {
            Msg::ProgressAutomaticAnswerReviewRecording
        }
        (JobKindWire::AutomaticContextCheck, ProgressStageWire::Recording) => {
            Msg::ProgressAutomaticContextCheckRecording
        }
        (_, ProgressStageWire::Unknown) => Msg::AskWorking,
    }
}

/// [`read_job_stream`], each stage told to `report` as a screen shows it.
pub(crate) async fn read_job_reporting(
    stream: ByteStream,
    mut report: impl FnMut(ProgressShown),
) -> Result<AiSessionWire, ServerFnError> {
    read_job_stream(stream, |job, stage, elapsed_s| {
        report(ProgressShown {
            job,
            stage,
            elapsed_s,
        })
    })
    .await
}

/// Whole seconds since the stage on screen arrived: a one-second tick in the
/// browser that every new stage starts again (the elapsed time shown is the
/// stage's own seconds plus these; no clock is read and the server sends no
/// heartbeat). Nothing ticks in the server render. The tick lives with the
/// component that calls it, so it is for a form that stays mounted while its
/// job runs (the panel's forms are hidden, never unmounted).
pub(crate) fn use_waited(progress: Option<ProgressShown>) -> u32 {
    let ticks = use_signal(|| (progress, 0u32));
    #[cfg(feature = "web")]
    {
        let mut ticks = ticks;
        let _ticking = use_resource(use_reactive!(|progress| async move {
            ticks.set((progress, 0));
            if progress.is_some() {
                loop {
                    gloo_timers::future::TimeoutFuture::new(1000).await;
                    ticks.with_mut(|(_, seconds)| *seconds += 1);
                }
            }
        }));
    }
    let counted = *ticks.read();
    waited_since(progress, counted)
}

/// The seconds `ticks` counted, when they count from the stage on screen; a
/// stage that just arrived has waited none yet.
pub(crate) fn waited_since(
    progress: Option<ProgressShown>,
    ticks: (Option<ProgressShown>, u32),
) -> u32 {
    match ticks {
        (counted, seconds) if counted == progress => seconds,
        _ => 0,
    }
}

/// The progress line of a job under way (`{base}-progress-line`): the stage
/// it entered, alone in the status element, then the seconds it has taken
/// (the stage's own plus `waited` since it arrived), outside the
/// announcement. The status element is there before any stage (a live
/// region is read only when it changes), empty while nothing is under way,
/// so the line has no height then. It names no record and takes no focus.
/// It stands beside the control that started the job (the private
/// question's) or on its own row right below that control's row, as wide as
/// the form (every other job's).
#[component]
pub(crate) fn ProgressLine(base: String, progress: Option<ProgressShown>, waited: u32) -> Element {
    let t = use_text();
    let stage = progress
        .map(|shown| t.get(stage_text(shown.job, shown.stage)).into_owned())
        .unwrap_or_default();
    let elapsed = progress.map(|shown| {
        t.get(Msg::ProgressElapsed {
            seconds: shown.elapsed_s.saturating_add(waited),
        })
        .into_owned()
    });
    rsx! {
        p { id: "{base}-progress-line", class: "form-progress",
            span { id: "{base}-progress", role: "status", "{stage}" }
            if let Some(elapsed) = elapsed {
                span { class: "form-progress__elapsed", "{elapsed}" }
            }
        }
    }
}

/// Reads an AI job's response to its outcome. Each `Progress` frame goes to
/// `on_progress` as its job, stage and elapsed seconds (a frame of another
/// schema version as `ProgressStageWire::Unknown`). `Completed(Answered)` is
/// the session holding the recorded result, `Completed(Refused)` the sentence
/// of [`refusal_error`]. A `Completed` of another version, a malformed or
/// broken stream and a stream that ends without `Completed` leave the outcome
/// unknown. A body without the magic is read whole as an error payload (a
/// body longer than `ideapot_wire::MAX_UNFRAMED_BYTES` is malformed).
/// Nothing after the first `Completed` is read.
pub(crate) async fn read_job_stream(
    mut stream: ByteStream,
    mut on_progress: impl FnMut(JobKindWire, ProgressStageWire, u32),
) -> Result<AiSessionWire, ServerFnError> {
    let mut decoder = ProgressDecoder::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| outcome_unknown("progress_stream_broke"))?;
        let frames = match decoder.push(&chunk) {
            Ok(frames) => frames,
            Err(DecodeError::NotProgressStream) => continue,
            Err(DecodeError::Malformed) => {
                return Err(outcome_unknown("progress_stream_malformed"))
            }
        };
        for frame in frames {
            match frame {
                ProgressFrameWire::Progress {
                    schema_version,
                    job,
                    stage,
                    elapsed_s,
                } => {
                    let stage = if schema_version == WIRE_SCHEMA_VERSION {
                        stage
                    } else {
                        ProgressStageWire::Unknown
                    };
                    on_progress(job, stage, elapsed_s);
                }
                ProgressFrameWire::Completed {
                    schema_version,
                    outcome,
                } => {
                    return if schema_version != WIRE_SCHEMA_VERSION {
                        Err(outcome_unknown("outcome_schema_version_unknown"))
                    } else {
                        match outcome {
                            JobOutcomeWire::Answered { session } => Ok(session),
                            JobOutcomeWire::Refused(code) => Err(refusal_error(code)),
                        }
                    };
                }
                ProgressFrameWire::Unknown => {}
            }
        }
    }
    match decoder.into_unframed_body() {
        Some(body) => Err(unframed_error(&body)),
        None => Err(outcome_unknown("progress_stream_ended_without_outcome")),
    }
}

#[cfg(feature = "server")]
pub(crate) use server::{job_stream, Job, JobRequest, JobWork};

#[cfg(feature = "server")]
mod server {
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;

    use dioxus::fullstack::{body::Bytes, ByteStream};
    use dioxus::prelude::ServerFnError;
    use futures_channel::mpsc::{unbounded, UnboundedSender};
    use ideapot_application::ports::identity::with_request_principal;
    use ideapot_application::ports::ClockPort;
    use ideapot_application::services::automatic_questions::{
        answer_automatic_question_with_progress, start_automatic_questions_with_progress,
        AnswerAutomaticQuestionRequest, AutomaticQuestionPorts, StartAutomaticQuestionsRequest,
    };
    use ideapot_application::{
        ask_question_with_progress, check_breadth_depth_with_progress,
        compose_summary_with_progress, suggest_claim_draft_with_progress,
        suggest_wording_clarification_with_progress, AccessReadPort, AccessService,
        AiSessionCommandError, AiSessionModelPorts, AiSessionView, AskQuestionRequest, CheckArea,
        CheckBreadthDepthRequest, ComposeSummaryRequest, JobProgress, Principal, StageHook,
        SuggestClaimDraftRequest, SuggestWordingClarificationRequest,
    };
    use ideapot_kernel::Uuid;
    use ideapot_wire::{
        encode_frame, AiSessionWire, JobCodeWire, JobFailureWire, JobKindWire, JobOutcomeWire,
        MaterialCitationWire, ProgressFrameWire, ProgressStageWire, PROGRESS_MAGIC,
        WIRE_SCHEMA_VERSION,
    };

    use crate::app_state::{app_state, AppState};
    use crate::routes::{owned_ai_session, session_payload};

    /// The code of a refusal a server function writes, the inverse of
    /// [`super::refusal_error`]. `None` when the refusal leaves the outcome
    /// unknown (`command::failure` reads an unreachable service that way):
    /// the stream then ends without `Completed`. A code a screen words is
    /// carried as it is; a store that failed (or a refusal without a code this
    /// build knows) is the general refusal.
    pub(super) fn served_failure(error: &ServerFnError) -> Option<JobFailureWire> {
        use ideapot_wire::MessageCodeWire as C;
        // As `command::failure` reads it: an error without coded details
        // (and no 401) and an unreachable service (`Unavailable`) leave the
        // outcome unknown.
        if crate::command::failure(error) == crate::command::Failure::Unknown {
            return None;
        }
        Some(match crate::refusal::rejection_of(error).code() {
            Some(C::NotFound) => JobFailureWire::NotFound,
            Some(C::Unauthenticated) => JobFailureWire::Unauthenticated,
            Some(C::Denied) => JobFailureWire::Denied,
            Some(C::BudgetExhausted) => JobFailureWire::BudgetExhausted,
            Some(C::RequestConflict) => JobFailureWire::Conflict,
            Some(C::AiUnavailable) => JobFailureWire::AiUnavailable,
            Some(C::InvalidRequest) => JobFailureWire::InvalidRequest,
            Some(C::EvidenceChanged) => JobFailureWire::EvidenceChanged,
            Some(C::NotRelated) => JobFailureWire::NotRelated,
            Some(C::NoWording) => JobFailureWire::NoWording,
            Some(C::SourceNotSent) => JobFailureWire::SourceNotSent,
            Some(C::CallInterrupted) => JobFailureWire::CallInterrupted,
            Some(C::CallConflict) => JobFailureWire::CallConflict,
            Some(C::CallDenied) => JobFailureWire::CallDenied,
            Some(C::CallUnavailable) => JobFailureWire::CallUnavailable,
            Some(C::SessionUnavailable) | None => JobFailureWire::Unavailable,
            Some(code) => JobFailureWire::Coded(JobCodeWire::new(code)),
        })
    }

    /// The code of a job the application refused. A refusal every screen
    /// tells apart has a code of its own; any other reason travels as its
    /// application code and arguments, which every form words as it worded
    /// the refusal before the stream.
    pub(super) fn failure_code(error: AiSessionCommandError) -> JobFailureWire {
        use ideapot_wire::MessageCodeWire as C;
        use AiSessionCommandError as E;
        match error {
            E::Unauthenticated => JobFailureWire::Unauthenticated,
            E::NotFound => JobFailureWire::NotFound,
            E::Denied => JobFailureWire::Denied,
            E::BudgetExhausted => JobFailureWire::BudgetExhausted,
            E::Conflict => JobFailureWire::Conflict,
            E::Storage => JobFailureWire::Unavailable,
            E::ModelUnavailable | E::InvalidModelResponse => JobFailureWire::AiUnavailable,
            E::CallInterrupted => JobFailureWire::CallInterrupted,
            E::CallConflict => JobFailureWire::CallConflict,
            E::CallDenied => JobFailureWire::CallDenied,
            E::CallUnavailable => JobFailureWire::CallUnavailable,
            E::Invalid(C::EvidenceChanged) => JobFailureWire::EvidenceChanged,
            E::Invalid(C::NotRelated) => JobFailureWire::NotRelated,
            E::Invalid(C::NoWording) => JobFailureWire::NoWording,
            E::Invalid(C::SourceNotSent) => JobFailureWire::SourceNotSent,
            E::Invalid(C::InvalidRequest) => JobFailureWire::InvalidRequest,
            E::Invalid(code) => JobFailureWire::Coded(JobCodeWire::new(code)),
        }
    }

    /// The code of a job whose store ports are missing: the summary's
    /// unavailable service is an unknown outcome (`None`), every other job's
    /// unavailable session a refusal.
    pub(super) fn missing_store_port(job: JobKindWire) -> Option<JobFailureWire> {
        match job {
            JobKindWire::ShareSummary => None,
            JobKindWire::PrivateQuestion
            | JobKindWire::BreadthDepthCheck
            | JobKindWire::WordingClarification
            | JobKindWire::ClaimDraftProposal
            | JobKindWire::AutomaticQuestions
            | JobKindWire::AutomaticAnswerReview
            | JobKindWire::AutomaticContextCheck => Some(JobFailureWire::Unavailable),
        }
    }

    fn completed(outcome: JobOutcomeWire) -> ProgressFrameWire {
        ProgressFrameWire::Completed {
            schema_version: WIRE_SCHEMA_VERSION,
            outcome,
        }
    }

    /// Sends one frame; a frame that does not encode closes the stream
    /// without it (the outcome is then unknown to the requester).
    fn send(sender: &UnboundedSender<Bytes>, frame: &ProgressFrameWire) {
        match encode_frame(frame) {
            Ok(bytes) => {
                // A receiver that is gone only means nobody reads any more.
                let _ = sender.unbounded_send(Bytes::from(bytes));
            }
            Err(_) => sender.close_channel(),
        }
    }

    /// An AI job's response: the magic, then either one refusal of the checks
    /// its server function made before the job (`prepare`, in that
    /// function's order and sentences), or the frames of the job's own task.
    /// The elapsed seconds count from the call.
    pub(crate) async fn job_stream(
        prepare: impl Future<Output = Result<Job, ServerFnError>>,
    ) -> ByteStream {
        let started = app_state().clock_port.now_millis();
        let (sender, receiver) = unbounded();
        let _ = sender.unbounded_send(Bytes::from_static(&PROGRESS_MAGIC));
        match prepare.await {
            Ok(job) => {
                let principal = Some(job.principal.clone());
                // Independent of the response: nothing awaits the handle, and
                // a receiver that goes away cancels nothing.
                tokio::spawn(with_request_principal(principal, job.run(sender, started)));
            }
            Err(error) => {
                if let Some(code) = served_failure(&error) {
                    send(&sender, &completed(JobOutcomeWire::Refused(code)));
                }
                sender.close_channel();
            }
        }
        ByteStream::new(receiver)
    }

    /// What one job asks the application, in its server function's terms.
    pub(crate) enum JobWork {
        Question {
            question: String,
            objection_id: Option<Uuid>,
            facilitation_mode: Option<String>,
        },
        Summary {
            turn_ids: Vec<Uuid>,
            material_ids: Vec<Uuid>,
        },
        Check {
            areas: Vec<CheckArea>,
        },
        Wording {
            topic_version: u64,
            wording_version: u64,
        },
        ClaimDraft {
            materials: Vec<MaterialCitationWire>,
        },
        AutomaticStart,
        AutomaticAnswer {
            run_id: Uuid,
            question_id: Uuid,
            answer: String,
        },
    }

    impl JobWork {
        pub(super) fn kind(&self) -> JobKindWire {
            match self {
                Self::Question { .. } => JobKindWire::PrivateQuestion,
                Self::Summary { .. } => JobKindWire::ShareSummary,
                Self::Check { .. } => JobKindWire::BreadthDepthCheck,
                Self::Wording { .. } => JobKindWire::WordingClarification,
                Self::ClaimDraft { .. } => JobKindWire::ClaimDraftProposal,
                Self::AutomaticStart | Self::AutomaticAnswer { .. } => {
                    JobKindWire::AutomaticQuestions
                }
            }
        }
    }

    /// One job's request after its server function's own checks. `probe` is
    /// the text the stage hook of a test build looks at after each stage:
    /// the requester's own words (the question, the area names, the chosen
    /// Q&A's questions), or for a wording suggestion the topic's title. It
    /// is built only when a hook is set and empty otherwise.
    pub(crate) struct JobRequest {
        pub(crate) session_id: Uuid,
        pub(crate) command_id: Uuid,
        pub(crate) model_id: String,
        pub(crate) probe: String,
        pub(crate) work: JobWork,
    }

    /// What every model call of a job shares: its ids, the model, and the
    /// screen language of the request that started it.
    struct Command<'a> {
        session_id: Uuid,
        command_id: Uuid,
        model_id: &'a str,
        answer_language: ideapot_application::AnswerLanguage,
    }

    /// One accepted job, owning everything its task needs.
    pub(crate) struct Job {
        state: Arc<AppState>,
        principal: Principal,
        access: AccessService<dyn AccessReadPort>,
        viewer: Uuid,
        topic_id: Uuid,
        session_owner: Uuid,
        request: JobRequest,
        /// The screen language of the request that started the job.
        answer_language: ideapot_application::AnswerLanguage,
    }

    impl Job {
        /// The job of `request` on the requester's session `view`, after the
        /// checks its server function made; the last two of them are shared:
        /// the requester's identity, then the access reads every frame is
        /// decided against.
        pub(crate) fn accepted(
            state: Arc<AppState>,
            view: &AiSessionView,
            principal: Principal,
            request: JobRequest,
        ) -> Result<Self, ServerFnError> {
            let viewer = Uuid::parse_str(&principal.actor.id)
                .map_err(|_| crate::refusal::unauthenticated())?;
            let access = AccessService::new(
                state
                    .topic_access
                    .clone()
                    .ok_or_else(crate::refusal::not_found)?,
            );
            Ok(Self {
                principal,
                access,
                viewer,
                topic_id: view.state.topic_id,
                session_owner: view.state.owner_id,
                request,
                state,
                answer_language: crate::i18n::request_answer_language(),
            })
        }

        async fn run(self, sender: UnboundedSender<Bytes>, started: i64) {
            let Self {
                state,
                principal,
                access,
                viewer,
                topic_id,
                session_owner,
                request,
                answer_language,
            } = self;
            let JobRequest {
                session_id,
                command_id,
                model_id,
                probe,
                work,
            } = request;
            let sink = JobSink {
                sender,
                access: &access,
                clock: state.clock_port.as_ref(),
                hook: state.ai_stage_hook.as_deref(),
                probe: &probe,
                viewer,
                topic_id,
                session_owner,
                started,
                elapsed_s: AtomicU32::new(0),
            };
            let outcome = recorded(
                state.as_ref(),
                &principal,
                Command {
                    session_id,
                    command_id,
                    model_id: &model_id,
                    answer_language,
                },
                work,
                &sink,
            )
            .await;
            sink.finish(outcome).await;
        }
    }

    /// The job's outcome; `None` when it is unknown.
    async fn recorded(
        state: &AppState,
        principal: &Principal,
        command: Command<'_>,
        work: JobWork,
        sink: &JobSink<'_>,
    ) -> Option<JobOutcomeWire> {
        let ports = match model_ports(state, work.kind()) {
            Ok(ports) => ports,
            Err(code) => return code.map(JobOutcomeWire::Refused),
        };
        let Command {
            session_id,
            command_id,
            model_id,
            answer_language,
        } = command;
        let input_budget = state.ai_context_input_budget;
        let result = match work {
            JobWork::Question {
                question,
                objection_id,
                facilitation_mode,
            } => {
                ask_question_with_progress(
                    &ports,
                    principal,
                    AskQuestionRequest {
                        session_id,
                        command_id,
                        question,
                        objection_id,
                        facilitation_mode,
                        model_id,
                        input_budget,
                        answer_language,
                    },
                    sink,
                )
                .await
            }
            JobWork::Summary {
                turn_ids,
                material_ids,
            } => {
                compose_summary_with_progress(
                    &ports,
                    principal,
                    ComposeSummaryRequest {
                        session_id,
                        command_id,
                        turn_ids,
                        material_ids,
                        model_id,
                        input_budget,
                        answer_language,
                    },
                    sink,
                )
                .await
            }
            JobWork::Check { areas } => {
                check_breadth_depth_with_progress(
                    &ports,
                    principal,
                    CheckBreadthDepthRequest {
                        session_id,
                        command_id,
                        areas,
                        model_id,
                        input_budget,
                        answer_language,
                    },
                    sink,
                )
                .await
            }
            JobWork::Wording {
                topic_version,
                wording_version,
            } => {
                suggest_wording_clarification_with_progress(
                    &ports,
                    principal,
                    SuggestWordingClarificationRequest {
                        session_id,
                        command_id,
                        topic_version,
                        wording_version,
                        model_id,
                        input_budget,
                        answer_language,
                    },
                    sink,
                )
                .await
            }
            JobWork::ClaimDraft { materials } => {
                suggest_claim_draft_with_progress(
                    &ports,
                    principal,
                    SuggestClaimDraftRequest {
                        session_id,
                        command_id,
                        materials,
                        model_id,
                        input_budget,
                        answer_language,
                    },
                    sink,
                )
                .await
            }
            JobWork::AutomaticStart => {
                start_automatic_questions_with_progress(
                    &AutomaticQuestionPorts {
                        model: ports,
                        ledger: state.ledger_reader.as_ref(),
                    },
                    principal,
                    StartAutomaticQuestionsRequest {
                        session_id,
                        command_id,
                        model_id,
                        input_budget,
                        answer_language,
                    },
                    sink,
                )
                .await
            }
            JobWork::AutomaticAnswer {
                run_id,
                question_id,
                answer,
            } => {
                answer_automatic_question_with_progress(
                    &AutomaticQuestionPorts {
                        model: ports,
                        ledger: state.ledger_reader.as_ref(),
                    },
                    principal,
                    AnswerAutomaticQuestionRequest {
                        session_id,
                        run_id,
                        question_id,
                        command_id,
                        answer,
                        model_id,
                        input_budget,
                        answer_language,
                    },
                    sink,
                )
                .await
            }
        };
        if let Err(error) = result {
            return Some(JobOutcomeWire::Refused(failure_code(error)));
        }
        let session = match owned_ai_session(&session_id.to_string()).await {
            Ok((_, view)) => session_payload(view).await,
            Err(error) => Err(error),
        };
        read_back(session)
    }

    /// The outcome of a job that was recorded, from reading its session back.
    /// Only a session the requester may no longer see is a refusal; any other
    /// failure to read it leaves the outcome unknown, so the form keeps the
    /// command and sending it again replays the result (a refusal would tell
    /// the requester nothing was used, and a new command would run, and
    /// charge, again).
    pub(super) fn read_back(
        session: Result<AiSessionWire, ServerFnError>,
    ) -> Option<JobOutcomeWire> {
        match session {
            Ok(session) => Some(JobOutcomeWire::Answered { session }),
            Err(error) => (served_failure(&error) == Some(JobFailureWire::NotFound))
                .then_some(JobOutcomeWire::Refused(JobFailureWire::NotFound)),
        }
    }

    /// The ports a job runs on; a missing one is the refusal (or unknown
    /// outcome) its server function wrote for it.
    fn model_ports(
        state: &AppState,
        job: JobKindWire,
    ) -> Result<AiSessionModelPorts<'_>, Option<JobFailureWire>> {
        let unavailable = || missing_store_port(job);
        Ok(AiSessionModelPorts {
            commit: state.topic_commit.as_deref().ok_or_else(unavailable)?,
            reader: state.ai_session_read.as_deref().ok_or_else(unavailable)?,
            workbench: state.workbench_read.as_deref().ok_or_else(unavailable)?,
            content: state.topic_content.as_deref().ok_or_else(unavailable)?,
            model: state
                .ai_model
                .as_deref()
                .ok_or(Some(JobFailureWire::AiUnavailable))?,
            ids: state.id_port.as_ref(),
            clock: state.clock_port.as_ref(),
        })
    }

    /// Where a job reports its stages: the requester's stream, each frame
    /// only while the requester may still see the session.
    struct JobSink<'a> {
        sender: UnboundedSender<Bytes>,
        access: &'a AccessService<dyn AccessReadPort>,
        clock: &'a dyn ClockPort,
        hook: Option<&'a dyn StageHook>,
        probe: &'a str,
        viewer: Uuid,
        topic_id: Uuid,
        session_owner: Uuid,
        started: i64,
        elapsed_s: AtomicU32,
    }

    impl JobSink<'_> {
        /// Whether the requester may still see the session. When not, the
        /// stream closes: with a refusal that names nothing once access is
        /// lost, and without `Completed` when the check itself failed. The
        /// job may then still be recorded and charged, so its outcome is
        /// unknown and the same command sent again replays it.
        async fn still_allowed(&self) -> bool {
            match self
                .access
                .session_access(self.viewer, self.topic_id, self.session_owner)
                .await
            {
                Ok(Some(decision)) if decision.allowed => true,
                Ok(_) => {
                    self.complete(JobOutcomeWire::Refused(JobFailureWire::NotFound));
                    false
                }
                Err(_) => {
                    self.sender.close_channel();
                    false
                }
            }
        }

        /// Whole seconds since the request arrived, never less than before.
        fn elapsed_s(&self) -> u32 {
            let millis = self.clock.now_millis().saturating_sub(self.started).max(0);
            let seconds = u32::try_from(millis / 1000).unwrap_or(u32::MAX);
            self.elapsed_s
                .fetch_max(seconds, Ordering::Relaxed)
                .max(seconds)
        }

        fn complete(&self, outcome: JobOutcomeWire) {
            send(&self.sender, &completed(outcome));
            self.sender.close_channel();
        }

        async fn report(&self, job: JobKindWire, stage: ProgressStageWire) {
            if self.sender.is_closed() {
                return;
            }
            if !self.still_allowed().await {
                return;
            }
            send(
                &self.sender,
                &ProgressFrameWire::Progress {
                    schema_version: WIRE_SCHEMA_VERSION,
                    job,
                    stage,
                    elapsed_s: self.elapsed_s(),
                },
            );
            if let Some(hook) = self.hook {
                hook.after_stage(job, stage, self.probe).await;
            }
        }

        /// Closes the stream with the outcome, decided against the
        /// requester's access once more; an unknown outcome closes it
        /// without `Completed`.
        async fn finish(&self, outcome: Option<JobOutcomeWire>) {
            if self.sender.is_closed() {
                return;
            }
            let Some(outcome) = outcome else {
                self.sender.close_channel();
                return;
            };
            if self.still_allowed().await {
                self.complete(outcome);
            }
        }
    }

    // The `async_trait` form of `JobProgress::entered`, written out: this
    // crate does not depend on the macro.
    impl JobProgress for JobSink<'_> {
        fn entered<'life0, 'async_trait>(
            &'life0 self,
            job: JobKindWire,
            stage: ProgressStageWire,
        ) -> Pin<Box<dyn Future<Output = ()> + Send + 'async_trait>>
        where
            'life0: 'async_trait,
            Self: 'async_trait,
        {
            Box::pin(self.report(job, stage))
        }
    }
}

#[cfg(all(test, feature = "server"))]
mod tests {
    use super::*;
    use crate::assistant_forms::ask_failure;
    use crate::form::{classify, FormStatus};
    use crate::i18n::Msg;
    use crate::wording_suggestions::{clarification_failure, failure_resets_request};
    use dioxus::fullstack::body::Bytes;
    use ideapot_application::AiSessionCommandError;
    use ideapot_wire::{encode_frame, JobCodeWire, PROGRESS_MAGIC};

    const JOBS: [JobKindWire; 8] = [
        JobKindWire::PrivateQuestion,
        JobKindWire::ShareSummary,
        JobKindWire::BreadthDepthCheck,
        JobKindWire::WordingClarification,
        JobKindWire::ClaimDraftProposal,
        JobKindWire::AutomaticQuestions,
        JobKindWire::AutomaticAnswerReview,
        JobKindWire::AutomaticContextCheck,
    ];

    const CODES: [JobFailureWire; 17] = [
        JobFailureWire::NotFound,
        JobFailureWire::Unauthenticated,
        JobFailureWire::Denied,
        JobFailureWire::BudgetExhausted,
        JobFailureWire::Conflict,
        JobFailureWire::AiUnavailable,
        JobFailureWire::InvalidRequest,
        JobFailureWire::Unavailable,
        JobFailureWire::EvidenceChanged,
        JobFailureWire::NotRelated,
        JobFailureWire::NoWording,
        JobFailureWire::SourceNotSent,
        JobFailureWire::CallInterrupted,
        JobFailureWire::CallConflict,
        JobFailureWire::CallDenied,
        JobFailureWire::CallUnavailable,
        JobFailureWire::Unknown,
    ];

    /// What the question form says of a failed send.
    fn said(error: &ServerFnError) -> Result<Msg, FormStatus> {
        match classify(error) {
            FormStatus::Rejected(refusal) => Ok(ask_failure(refusal)),
            other => Err(other),
        }
    }

    /// What the form or region that starts `job` shows of a failed send, and
    /// whether it keeps its command: the question form says a catalog
    /// sentence of the server's; the summary form shows the server's sentence
    /// itself (`FormRejected`); the check form says `CheckNotRun` of every
    /// refusal; the wording region says a catalog sentence and drops its
    /// command on a conflict only.
    fn shown(job: JobKindWire, error: &ServerFnError) -> String {
        match job {
            JobKindWire::PrivateQuestion => format!("{:?}", said(error)),
            JobKindWire::ShareSummary => format!("{:?}", classify(error)),
            JobKindWire::BreadthDepthCheck => match classify(error) {
                FormStatus::Rejected(_) => "CheckNotRun".to_owned(),
                other => format!("{other:?}"),
            },
            JobKindWire::WordingClarification => format!(
                "{:?} resets={}",
                clarification_failure(error),
                failure_resets_request(error)
            ),
            JobKindWire::ClaimDraftProposal => {
                format!("{:?}", crate::claim_drafts::draft_failure(error))
            }
            JobKindWire::AutomaticQuestions
            | JobKindWire::AutomaticAnswerReview
            | JobKindWire::AutomaticContextCheck => format!("{:?}", said(error)),
        }
    }

    /// Every refusal the application can give `job`: the shared ones and the
    /// job's own `Invalid` codes.
    fn refusals(job: JobKindWire) -> Vec<AiSessionCommandError> {
        use AiSessionCommandError as E;
        let mut errors = vec![
            E::Unauthenticated,
            E::NotFound,
            E::Denied,
            E::BudgetExhausted,
            E::Conflict,
            E::Storage,
            E::ModelUnavailable,
            E::InvalidModelResponse,
            E::CallInterrupted,
            E::CallConflict,
            E::CallDenied,
            E::CallUnavailable,
        ];
        use ideapot_wire::MessageCodeWire as C;
        let invalid: &[C] = match job {
            JobKindWire::PrivateQuestion => &[C::InvalidRequest, C::SourceNotSent],
            JobKindWire::ShareSummary => &[C::EvidenceChanged, C::SourceNotSent],
            JobKindWire::BreadthDepthCheck => &[
                C::TooManyAreas { limit: 5 },
                C::AreaBlank,
                C::AreaMultiline,
                C::AreaTooLong { limit: 80 },
                C::DuplicateArea,
            ],
            JobKindWire::WordingClarification => &[
                C::PersonRequired,
                C::NotRelated,
                C::NoWording,
                C::SourceNotSent,
            ],
            JobKindWire::ClaimDraftProposal => &[C::Choose {
                field: ideapot_wire::RefusalFieldWire::DraftMaterials,
            }],
            JobKindWire::AutomaticQuestions
            | JobKindWire::AutomaticAnswerReview
            | JobKindWire::AutomaticContextCheck => &[C::SourceNotSent],
        };
        errors.extend(invalid.iter().map(|code| E::Invalid(*code)));
        errors
    }

    /// Each job's screen reads every streamed refusal exactly as it read the
    /// sentence the server function sent before the stream.
    #[test]
    fn every_job_reads_a_streamed_refusal_as_it_read_the_sentence() {
        for job in JOBS {
            for error in refusals(job) {
                let before = shown(job, &crate::routes::ai_session_failure(error.clone()));
                let streamed = shown(job, &refusal_error(server::failure_code(error.clone())));
                assert_eq!(streamed, before, "{job:?} {error:?}");
            }
        }
        // The codes a screen tells apart by sentence keep their sentence.
        use ideapot_wire::MessageCodeWire as C;
        use AiSessionCommandError as E;
        for (reason, code) in [
            (C::EvidenceChanged, JobFailureWire::EvidenceChanged),
            (C::NotRelated, JobFailureWire::NotRelated),
            (C::NoWording, JobFailureWire::NoWording),
            (C::SourceNotSent, JobFailureWire::SourceNotSent),
            (C::InvalidRequest, JobFailureWire::InvalidRequest),
        ] {
            assert_eq!(server::failure_code(E::Invalid(reason)), code);
        }
        // Any other refusal of the request travels as its code and arguments,
        // so the client words it as before the stream.
        for reason in [
            C::TooManyAreas { limit: 5 },
            C::AreaTooLong { limit: 80 },
            C::Choose {
                field: ideapot_wire::RefusalFieldWire::DraftMaterials,
            },
        ] {
            let code = server::failure_code(E::Invalid(reason));
            assert_eq!(code, JobFailureWire::Coded(JobCodeWire::new(reason)));
            assert_eq!(
                crate::refusal::rejection_of(&refusal_error(code)),
                crate::refusal::Rejection::of(reason)
            );
            assert_eq!(server::served_failure(&refusal_error(code)), Some(code));
        }
        // A coded refusal this build cannot read is the generic refusal.
        let unrecognized = JobFailureWire::Coded(
            serde_json::from_str(r#"{"SomethingNew":{"export":1}}"#).expect("code"),
        );
        assert_eq!(
            crate::refusal::rejection_of(&refusal_error(unrecognized)),
            crate::refusal::Rejection::unknown()
        );
        // A request that used material the AI never receives is refused with
        // its own code, and every screen that starts such a job says so
        // definitely instead of leaving the outcome unknown.
        let streamed = refusal_error(JobFailureWire::SourceNotSent);
        assert_eq!(said(&streamed), Ok(Msg::ConnectorSourceNotSent));
        assert_eq!(
            clarification_failure(&streamed),
            Msg::ConnectorSourceNotSent
        );
        assert_eq!(
            crate::automatic_questions::automatic_failure(&streamed),
            (Msg::ConnectorSourceNotSent, false)
        );
    }

    #[test]
    fn every_refusal_code_says_what_its_sentence_said() {
        for code in CODES {
            // A charged call keeps its own sentence, never a pre-charge one.
            if crate::refusal::rejection_of(&refusal_error(code))
                .model_call_failure()
                .is_some()
            {
                continue;
            }
            let expected = match code {
                JobFailureWire::Denied => Msg::AskFailDenied,
                JobFailureWire::BudgetExhausted => Msg::BudgetExhausted,
                JobFailureWire::Conflict => Msg::AskFailConflict,
                JobFailureWire::AiUnavailable => Msg::AskFailUnavailable,
                JobFailureWire::SourceNotSent => Msg::ConnectorSourceNotSent,
                JobFailureWire::Coded(_) => unreachable!("CODES lists no coded refusal"),
                JobFailureWire::NotFound
                | JobFailureWire::Unauthenticated
                | JobFailureWire::InvalidRequest
                | JobFailureWire::Unavailable
                | JobFailureWire::EvidenceChanged
                | JobFailureWire::NotRelated
                | JobFailureWire::NoWording
                | JobFailureWire::CallInterrupted
                | JobFailureWire::CallConflict
                | JobFailureWire::CallDenied
                | JobFailureWire::CallUnavailable
                | JobFailureWire::Unknown => Msg::AskNotAnswered,
            };
            assert_eq!(said(&refusal_error(code)), Ok(expected), "{code:?}");
        }
    }

    /// The sentences a server function writes before its job become the
    /// codes that turn back into the same sentences, so every screen reads
    /// them exactly as it read the sentence.
    #[test]
    fn served_sentences_become_codes_the_form_reads_the_same_way() {
        use ideapot_application::PortError;
        // Every sentence a code says is that code again (a code this build
        // does not know says the general refusal).
        for code in CODES {
            let expected = match code {
                JobFailureWire::Unknown => JobFailureWire::Unavailable,
                code => code,
            };
            assert_eq!(
                server::served_failure(&refusal_error(code)),
                Some(expected),
                "{code:?}"
            );
        }
        for (served, code) in [
            (
                crate::test_support::coded(ideapot_wire::MessageCodeWire::NotFound),
                JobFailureWire::NotFound,
            ),
            (
                crate::test_support::coded(ideapot_wire::MessageCodeWire::Unauthenticated),
                JobFailureWire::Unauthenticated,
            ),
            (
                crate::test_support::coded(ideapot_wire::MessageCodeWire::Denied),
                JobFailureWire::Denied,
            ),
            (
                crate::test_support::coded(ideapot_wire::MessageCodeWire::AiUnavailable),
                JobFailureWire::AiUnavailable,
            ),
            (
                crate::test_support::coded(ideapot_wire::MessageCodeWire::InvalidRequest),
                JobFailureWire::InvalidRequest,
            ),
            // Any other code (here a session that could not be read or
            // written) is the general refusal, as its sentence was.
            (
                crate::test_support::coded(ideapot_wire::MessageCodeWire::SessionUnavailable),
                JobFailureWire::Unavailable,
            ),
        ] {
            assert_eq!(server::served_failure(&served), Some(code), "{served:?}");
            for job in JOBS {
                assert_eq!(
                    shown(job, &refusal_error(code)),
                    shown(job, &served),
                    "{job:?} {served:?}"
                );
            }
        }
        // An unreachable service is no refusal: `command::failure` reads the
        // `Unavailable` code as an unknown outcome, so it has no job code and
        // the stream ends without `Completed`; the form keeps the command.
        for served in [
            crate::test_support::coded(ideapot_wire::MessageCodeWire::Unavailable),
            crate::routes::persistence_failure(PortError::Unavailable("store_down".into())),
        ] {
            assert_eq!(server::served_failure(&served), None, "{served:?}");
            assert_eq!(said(&served), Err(FormStatus::Unknown), "{served:?}");
        }
        // Neither has an error that carries no server sentence.
        let unframed = outcome_unknown("progress_stream_broke");
        assert_eq!(server::served_failure(&unframed), None);
        assert_eq!(said(&unframed), Err(FormStatus::Unknown));
    }

    /// A missing store port is what each server function said of it: the
    /// summary's `Unavailable` an unknown outcome (no `Completed`), every
    /// other job's `SessionUnavailable` the general refusal.
    #[test]
    fn a_missing_store_port_reads_as_its_server_functions_sentence() {
        for job in JOBS {
            let (said_by_server, code) = match job {
                JobKindWire::ShareSummary => (
                    crate::test_support::coded(ideapot_wire::MessageCodeWire::Unavailable),
                    None,
                ),
                _ => (
                    crate::test_support::coded(ideapot_wire::MessageCodeWire::SessionUnavailable),
                    Some(JobFailureWire::Unavailable),
                ),
            };
            assert_eq!(server::missing_store_port(job), code, "{job:?}");
            let streamed = code.map_or_else(
                || outcome_unknown("progress_stream_ended_without_outcome"),
                refusal_error,
            );
            assert_eq!(
                shown(job, &streamed),
                shown(job, &said_by_server),
                "{job:?}"
            );
        }
    }

    /// After the application recorded a job, reading its session back
    /// refuses only a session the requester may no longer see; every other
    /// failure leaves the outcome unknown (the job was charged).
    #[test]
    fn a_recorded_job_is_refused_only_when_its_session_is_out_of_sight() {
        use ideapot_application::PortError;
        assert_eq!(
            server::read_back(Err(crate::test_support::coded(
                ideapot_wire::MessageCodeWire::NotFound
            ))),
            Some(JobOutcomeWire::Refused(JobFailureWire::NotFound))
        );
        for error in [
            crate::routes::persistence_failure(PortError::Unavailable("store_down".into())),
            crate::test_support::coded(ideapot_wire::MessageCodeWire::Unauthenticated),
            crate::test_support::coded(ideapot_wire::MessageCodeWire::Denied),
            crate::test_support::coded(ideapot_wire::MessageCodeWire::AiUnavailable),
            crate::test_support::coded(ideapot_wire::MessageCodeWire::Unavailable),
            outcome_unknown("progress_stream_broke"),
        ] {
            let shown = format!("{error:?}");
            assert_eq!(server::read_back(Err(error)), None, "{shown}");
        }
    }

    fn stream(chunks: Vec<Vec<u8>>) -> ByteStream {
        let (sender, receiver) = futures_channel::mpsc::unbounded();
        for chunk in chunks {
            sender
                .unbounded_send(Bytes::from(chunk))
                .expect("open channel");
        }
        ByteStream::new(receiver)
    }

    fn frame(frame: &ProgressFrameWire) -> Vec<u8> {
        encode_frame(frame).expect("frame")
    }

    #[tokio::test]
    async fn the_reader_reports_stages_and_ends_at_the_outcome() {
        let progress = frame(&ProgressFrameWire::Progress {
            schema_version: WIRE_SCHEMA_VERSION,
            job: JobKindWire::PrivateQuestion,
            stage: ProgressStageWire::ModelWait,
            elapsed_s: 2,
        });
        let other_version = frame(&ProgressFrameWire::Progress {
            schema_version: WIRE_SCHEMA_VERSION + 1,
            job: JobKindWire::PrivateQuestion,
            stage: ProgressStageWire::Recording,
            elapsed_s: 3,
        });
        let refused = frame(&ProgressFrameWire::Completed {
            schema_version: WIRE_SCHEMA_VERSION,
            outcome: JobOutcomeWire::Refused(JobFailureWire::BudgetExhausted),
        });
        // Split across chunks anywhere; the chunk after `Completed` is not read.
        let mut body = PROGRESS_MAGIC.to_vec();
        body.extend(&progress);
        body.extend(&other_version);
        body.extend(&refused);
        let (head, tail) = body.split_at(PROGRESS_MAGIC.len() + 3);
        let mut seen = Vec::new();
        let error = read_job_stream(
            stream(vec![
                head.to_vec(),
                tail.to_vec(),
                b"never read: not a frame".to_vec(),
            ]),
            |job, stage, s| seen.push((job, stage, s)),
        )
        .await
        .expect_err("refused");
        assert_eq!(
            seen,
            [
                (
                    JobKindWire::PrivateQuestion,
                    ProgressStageWire::ModelWait,
                    2
                ),
                (JobKindWire::PrivateQuestion, ProgressStageWire::Unknown, 3),
            ]
        );
        assert_eq!(said(&error), Ok(Msg::BudgetExhausted));

        let mut unfinished = PROGRESS_MAGIC.to_vec();
        unfinished.extend(&progress);
        let error = read_job_stream(stream(vec![unfinished]), |_, _, _| {})
            .await
            .expect_err("no outcome");
        assert_eq!(classify(&error), FormStatus::Unknown);

        // The payload is read as the JSON path read it: message and status.
        let json = br#"{"message":"unauthenticated","code":401}"#;
        let (head, tail) = json.split_at(2);
        let error = read_job_stream(stream(vec![head.to_vec(), tail.to_vec()]), |_, _, _| {})
            .await
            .expect_err("middleware refusal");
        assert!(
            matches!(
                &error,
                ServerFnError::ServerError { message, code: 401, details: None }
                    if message == "unauthenticated"
            ),
            "{error:?}"
        );
        assert_eq!(classify(&error), FormStatus::TopicUnavailable);
        let error = read_job_stream(stream(vec![b"<html>".to_vec()]), |_, _, _| {})
            .await
            .expect_err("unreadable");
        assert_eq!(classify(&error), FormStatus::Unknown);
    }

    /// A refusal a layer in front writes as the versioned envelope (an origin
    /// mismatch's `Denied`) is the refusal it carries, definite; one whose
    /// code this build does not know is the generic refusal.
    #[tokio::test]
    async fn an_unframed_refusal_envelope_is_read_as_a_definite_refusal() {
        use ideapot_wire::MessageCodeWire as C;
        let denied = ideapot_wire::refusal_details(C::Denied)
            .to_string()
            .into_bytes();
        let (head, tail) = denied.split_at(3);
        let error = read_job_stream(stream(vec![head.to_vec(), tail.to_vec()]), |_, _, _| {})
            .await
            .expect_err("denied before the function ran");
        assert_eq!(
            crate::refusal::rejection_of(&error),
            crate::refusal::Rejection::of(C::Denied)
        );
        assert_eq!(said(&error), Ok(Msg::AskFailDenied));
        let unknown = br#"{"schema_version":1,"code":"SomethingNew"}"#.to_vec();
        let error = read_job_stream(stream(vec![unknown]), |_, _, _| {})
            .await
            .expect_err("refused");
        assert_eq!(
            classify(&error),
            FormStatus::Rejected(crate::refusal::Rejection::unknown())
        );
    }

    /// A refusal that carries its application code reaches the screen as the
    /// code it words, arguments included.
    #[tokio::test]
    async fn a_coded_job_refusal_reaches_the_screen_with_its_arguments() {
        use ideapot_wire::MessageCodeWire as C;
        let code = C::TooManyAreas { limit: 5 };
        let mut body = PROGRESS_MAGIC.to_vec();
        body.extend(frame(&ProgressFrameWire::Completed {
            schema_version: WIRE_SCHEMA_VERSION,
            outcome: JobOutcomeWire::Refused(server::failure_code(AiSessionCommandError::Invalid(
                code,
            ))),
        }));
        let error = read_job_stream(stream(vec![body]), |_, _, _| {})
            .await
            .expect_err("refused");
        assert_eq!(
            classify(&error),
            FormStatus::Rejected(crate::refusal::Rejection::of(code))
        );
    }

    /// Every job's frames read alike: its own kind reported with each stage,
    /// a frame of another version as an unknown stage, and the outcome.
    #[tokio::test]
    async fn the_reader_reads_every_jobs_frames_alike() {
        for job in JOBS {
            let mut body = PROGRESS_MAGIC.to_vec();
            for (schema_version, stage, elapsed_s) in [
                (WIRE_SCHEMA_VERSION, ProgressStageWire::ContextAssembly, 0),
                (WIRE_SCHEMA_VERSION + 1, ProgressStageWire::ModelWait, 1),
                (WIRE_SCHEMA_VERSION, ProgressStageWire::Recording, 4),
            ] {
                body.extend(frame(&ProgressFrameWire::Progress {
                    schema_version,
                    job,
                    stage,
                    elapsed_s,
                }));
            }
            body.extend(frame(&ProgressFrameWire::Completed {
                schema_version: WIRE_SCHEMA_VERSION,
                outcome: JobOutcomeWire::Refused(JobFailureWire::NotRelated),
            }));
            let chunks = body.chunks(5).map(<[u8]>::to_vec).collect();
            let mut seen = Vec::new();
            let error = read_job_stream(stream(chunks), |kind, stage, s| {
                seen.push((kind, stage, s));
            })
            .await
            .expect_err("refused");
            assert_eq!(
                seen,
                [
                    (job, ProgressStageWire::ContextAssembly, 0),
                    (job, ProgressStageWire::Unknown, 1),
                    (job, ProgressStageWire::Recording, 4),
                ],
                "{job:?}"
            );
            assert_eq!(
                clarification_failure(&error),
                Msg::WordingNotRelated,
                "{job:?}"
            );
        }
    }

    /// The base of each job's progress line: the id of the form or region
    /// whose control starts it.
    fn base(job: JobKindWire) -> &'static str {
        match job {
            JobKindWire::PrivateQuestion => "ask-ai",
            JobKindWire::ShareSummary => "sharing-summary",
            JobKindWire::BreadthDepthCheck => "breadth-depth",
            JobKindWire::WordingClarification => "wording-clarification",
            JobKindWire::ClaimDraftProposal => "claim-draft",
            JobKindWire::AutomaticQuestions
            | JobKindWire::AutomaticAnswerReview
            | JobKindWire::AutomaticContextCheck => "automatic-questions",
        }
    }

    #[component]
    fn LineHarness(
        base: String,
        progress: Option<ProgressShown>,
        waited: u32,
        korean: bool,
    ) -> Element {
        use_context_provider(move || {
            if korean {
                ideapot_wire::UiLocale::Ko
            } else {
                ideapot_wire::UiLocale::En
            }
        });
        rsx! {
            ProgressLine { base, progress, waited }
        }
    }

    fn line(
        job: JobKindWire,
        progress: Option<ProgressShown>,
        waited: u32,
        korean: bool,
    ) -> String {
        let mut dom = VirtualDom::new_with_props(
            LineHarness,
            LineHarnessProps {
                base: base(job).to_owned(),
                progress,
                waited,
                korean,
            },
        );
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    fn stage_shown(
        job: JobKindWire,
        stage: ProgressStageWire,
        elapsed_s: u32,
    ) -> Option<ProgressShown> {
        Some(ProgressShown {
            job,
            stage,
            elapsed_s,
        })
    }

    /// G7, a11y: for every job only the stage is in the status element,
    /// which is there (empty) before any stage; the seconds (the stage's own
    /// plus those waited since) are its sibling, outside it. Nothing in the
    /// line takes the focus or is hidden from a reader, and it names no
    /// record.
    #[test]
    fn the_elapsed_time_spells_its_unit_out_in_both_languages() {
        for (seconds, english, korean) in [
            (0, "0 seconds", "0초"),
            (1, "1 second", "1초"),
            (12, "12 seconds", "12초"),
        ] {
            for (korean_locale, expected) in [(false, english), (true, korean)] {
                let html = line(
                    JOBS[0],
                    stage_shown(JOBS[0], ProgressStageWire::ModelWait, seconds),
                    0,
                    korean_locale,
                );
                let span = format!("<span class=\"form-progress__elapsed\">{expected}</span>");
                assert!(html.contains(&span), "{span}: {html}");
                // The elapsed span is a sibling of the status element, never inside it.
                let status = &html[html.find("role=\"status\"").unwrap()..];
                assert!(
                    !status[..status.find("</span>").unwrap()].contains("form-progress__elapsed"),
                    "{html}"
                );
            }
        }
    }

    #[test]
    fn only_the_stage_is_announced() {
        for job in JOBS {
            let base = base(job);
            let waiting = if job == JobKindWire::ClaimDraftProposal {
                "Waiting for the AI to draft a claim"
            } else {
                "Waiting for the AI model"
            };
            let html = line(
                job,
                stage_shown(job, ProgressStageWire::ModelWait, 7),
                2,
                false,
            );
            assert_eq!(
                html,
                format!(
                    "<p id=\"{base}-progress-line\" class=\"form-progress\"><span id=\"{base}-progress\" role=\"status\">{waiting}</span><span class=\"form-progress__elapsed\">9 seconds</span></p>"
                ),
                "{job:?}"
            );
            for absent in ["tabindex", "autofocus", "aria-hidden", "aria-live"] {
                assert!(!html.contains(absent), "{job:?} {absent}: {html}");
            }
            let idle = line(job, None, 3, false);
            assert_eq!(
                idle,
                format!(
                    "<p id=\"{base}-progress-line\" class=\"form-progress\"><span id=\"{base}-progress\" role=\"status\"></span></p>"
                ),
                "{job:?}"
            );
        }
    }

    /// Each job's stages say their catalog sentences, in English and Korean:
    /// gathering the context and waiting for the model are the same for
    /// every job, checking and saving names what the job records; a stage
    /// this build does not know says the general `Working…`. No stage says
    /// that anything is done.
    #[test]
    fn each_stage_says_its_catalog_sentence_in_both_locales() {
        // The two step jobs' sentences are the catalog's own; the loop below
        // asserts each differs from the general `Working…`.
        let catalog = |locale: ideapot_wire::UiLocale, msg: Msg| {
            crate::i18n::Text::new(locale).get(msg).into_owned()
        };
        let review_en = catalog(
            ideapot_wire::UiLocale::En,
            Msg::ProgressAutomaticAnswerReviewRecording,
        );
        let review_ko = catalog(
            ideapot_wire::UiLocale::Ko,
            Msg::ProgressAutomaticAnswerReviewRecording,
        );
        let check_en = catalog(
            ideapot_wire::UiLocale::En,
            Msg::ProgressAutomaticContextCheckRecording,
        );
        let check_ko = catalog(
            ideapot_wire::UiLocale::Ko,
            Msg::ProgressAutomaticContextCheckRecording,
        );
        let saving = |job: JobKindWire| match job {
            JobKindWire::PrivateQuestion => (
                Msg::ProgressAskSaving,
                "Checking and saving the answer",
                "답을 확인하고 저장하는 중",
            ),
            JobKindWire::ShareSummary => (
                Msg::ProgressSummarySaving,
                "Checking and saving the summary",
                "요약을 확인하고 저장하는 중",
            ),
            JobKindWire::BreadthDepthCheck => (
                Msg::ProgressCheckSaving,
                "Checking and saving the check",
                "점검 결과를 확인하고 저장하는 중",
            ),
            JobKindWire::WordingClarification => (
                Msg::ProgressWordingSaving,
                "Checking and saving the suggestion",
                "제안을 확인하고 저장하는 중",
            ),
            JobKindWire::ClaimDraftProposal => (
                Msg::ProgressClaimDraftRecording,
                "Checking citations and saving the private draft",
                "인용을 확인하고 비공개 초안을 저장하는 중",
            ),
            JobKindWire::AutomaticQuestions => (
                Msg::ProgressAutomaticQuestionRecording,
                "Checking and saving the automatic question",
                "자동 질문을 확인하고 저장하는 중",
            ),
            JobKindWire::AutomaticAnswerReview => (
                Msg::ProgressAutomaticAnswerReviewRecording,
                review_en.as_str(),
                review_ko.as_str(),
            ),
            JobKindWire::AutomaticContextCheck => (
                Msg::ProgressAutomaticContextCheckRecording,
                check_en.as_str(),
                check_ko.as_str(),
            ),
        };
        for job in JOBS {
            let (recording, english, korean) = saving(job);
            let draft = job == JobKindWire::ClaimDraftProposal;
            for (stage, msg, english, korean) in [
                if draft {
                    (
                        ProgressStageWire::ContextAssembly,
                        Msg::ProgressClaimDraftContext,
                        "Checking the selected sources",
                        "선택한 자료를 확인하는 중",
                    )
                } else {
                    (
                        ProgressStageWire::ContextAssembly,
                        Msg::ProgressContext,
                        "Gathering the topic context",
                        "사안 맥락을 모으는 중",
                    )
                },
                if draft {
                    (
                        ProgressStageWire::ModelWait,
                        Msg::ProgressClaimDraftModel,
                        "Waiting for the AI to draft a claim",
                        "AI가 주장 초안을 작성하는 중",
                    )
                } else {
                    (
                        ProgressStageWire::ModelWait,
                        Msg::ProgressModel,
                        "Waiting for the AI model",
                        "AI 모델의 답을 기다리는 중",
                    )
                },
                (ProgressStageWire::Recording, recording, english, korean),
                (
                    ProgressStageWire::Unknown,
                    Msg::AskWorking,
                    "Working…",
                    "처리 중…",
                ),
            ] {
                assert_eq!(stage_text(job, stage), msg, "{job:?} {stage:?}");
                let html = line(job, stage_shown(job, stage, 4), 1, false);
                assert!(
                    html.contains(&format!(
                        "role=\"status\">{english}</span><span class=\"form-progress__elapsed\">5 seconds</span>"
                    )),
                    "{job:?} {stage:?}: {html}"
                );
                let html = line(job, stage_shown(job, stage, 4), 1, true);
                assert!(
                    html.contains(&format!(
                        "role=\"status\">{korean}</span><span class=\"form-progress__elapsed\">5초</span>"
                    )),
                    "{job:?} {stage:?}: {html}"
                );
                assert!(!html.contains(english), "{job:?} {stage:?}: {html}");
                for done in ["saved", "done", "complete", "저장했", "완료"] {
                    assert!(!html.contains(done), "{job:?} {stage:?}: {html}");
                }
            }
        }
    }

    /// The job registry: every job words every stage it reports, each work of
    /// the automatic questions is that one job, and the four charged-call
    /// codes are distinct from each other and from every pre-charge refusal,
    /// in both directions (application error, code, sentence), so a charged
    /// call is never told as a free retry.
    #[test]
    fn the_job_registry_covers_every_stage_work_and_charged_code() {
        use AiSessionCommandError as E;
        for job in JOBS {
            for stage in ideapot_wire::stages_of(job) {
                assert_ne!(
                    stage_text(job, *stage),
                    Msg::AskWorking,
                    "{job:?} {stage:?}"
                );
            }
        }
        for work in [
            server::JobWork::AutomaticStart,
            server::JobWork::AutomaticAnswer {
                run_id: ideapot_kernel::Uuid::nil(),
                question_id: ideapot_kernel::Uuid::nil(),
                answer: String::new(),
            },
        ] {
            assert_eq!(work.kind(), JobKindWire::AutomaticQuestions);
        }
        let charged_of = |error: &ServerFnError| {
            crate::refusal::rejection_of(error)
                .model_call_failure()
                .is_some()
        };
        let mut charged = Vec::new();
        for (code, error) in [
            (JobFailureWire::CallInterrupted, E::CallInterrupted),
            (JobFailureWire::CallConflict, E::CallConflict),
            (JobFailureWire::CallDenied, E::CallDenied),
            (JobFailureWire::CallUnavailable, E::CallUnavailable),
        ] {
            let served = refusal_error(code);
            assert_eq!(server::failure_code(error.clone()), code);
            assert_eq!(server::served_failure(&served), Some(code));
            assert_eq!(
                crate::refusal::rejection_of(&crate::routes::ai_session_failure(error)),
                crate::refusal::rejection_of(&served)
            );
            assert!(charged_of(&served));
            assert!(!charged.contains(&code), "{code:?}");
            charged.push(code);
        }
        for code in CODES {
            assert_eq!(
                charged_of(&refusal_error(code)),
                charged.contains(&code),
                "{code:?}"
            );
        }
    }

    /// One start or answer job's stream changes `job` between its steps: the
    /// reader tells each frame's job and stage as it came, and the screen's
    /// shown stage and counted seconds follow each frame's job and stage (a
    /// frame of another job is another stage, so its seconds start again).
    #[tokio::test]
    async fn a_stream_may_change_its_job_between_the_steps_of_one_command() {
        let steps = [
            (
                JobKindWire::AutomaticAnswerReview,
                ProgressStageWire::ContextAssembly,
                0,
            ),
            (
                JobKindWire::AutomaticAnswerReview,
                ProgressStageWire::Recording,
                1,
            ),
            (
                JobKindWire::AutomaticContextCheck,
                ProgressStageWire::ContextAssembly,
                1,
            ),
            (
                JobKindWire::AutomaticContextCheck,
                ProgressStageWire::Recording,
                2,
            ),
            (
                JobKindWire::AutomaticQuestions,
                ProgressStageWire::ContextAssembly,
                2,
            ),
            (
                JobKindWire::AutomaticQuestions,
                ProgressStageWire::Recording,
                3,
            ),
        ];
        let mut body = PROGRESS_MAGIC.to_vec();
        for (job, stage, elapsed_s) in steps {
            body.extend(frame(&ProgressFrameWire::Progress {
                schema_version: WIRE_SCHEMA_VERSION,
                job,
                stage,
                elapsed_s,
            }));
        }
        body.extend(frame(&ProgressFrameWire::Completed {
            schema_version: WIRE_SCHEMA_VERSION,
            outcome: JobOutcomeWire::Refused(JobFailureWire::BudgetExhausted),
        }));
        let mut shown = Vec::new();
        let error = read_job_reporting(stream(vec![body]), |progress| shown.push(progress))
            .await
            .expect_err("refused");
        assert_eq!(said(&error), Ok(Msg::BudgetExhausted));
        assert_eq!(
            shown,
            steps.map(|(job, stage, elapsed_s)| ProgressShown {
                job,
                stage,
                elapsed_s
            })
        );
        // The same stage of the next step's job is not the stage counted.
        let review = Some(shown[0]);
        let check = Some(shown[2]);
        assert_eq!(waited_since(review, (review, 3)), 3);
        assert_eq!(waited_since(check, (review, 3)), 0);
        assert_eq!(
            stage_text(shown[1].job, shown[1].stage),
            Msg::ProgressAutomaticAnswerReviewRecording
        );
        assert_eq!(
            stage_text(shown[3].job, shown[3].stage),
            Msg::ProgressAutomaticContextCheckRecording
        );
        assert_eq!(
            stage_text(shown[5].job, shown[5].stage),
            Msg::ProgressAutomaticQuestionRecording
        );
    }

    /// The seconds a tick counted belong to the stage on screen only: a new
    /// stage has waited none until the tick starts again for it.
    #[test]
    fn the_seconds_waited_count_from_the_stage_on_screen() {
        let model_wait = stage_shown(
            JobKindWire::PrivateQuestion,
            ProgressStageWire::ModelWait,
            3,
        );
        let recording = stage_shown(
            JobKindWire::PrivateQuestion,
            ProgressStageWire::Recording,
            5,
        );
        let other_job = stage_shown(JobKindWire::ShareSummary, ProgressStageWire::ModelWait, 3);
        assert_eq!(waited_since(model_wait, (model_wait, 4)), 4);
        assert_eq!(waited_since(recording, (model_wait, 4)), 0);
        assert_eq!(waited_since(other_job, (model_wait, 4)), 0);
        assert_eq!(waited_since(None, (model_wait, 4)), 0);
        assert_eq!(waited_since(recording, (recording, 0)), 0);
    }
}
