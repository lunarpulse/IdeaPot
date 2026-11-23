// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The private question as a progress stream (14.1).
//!
//! `ask_topic_ai` answers with the `ideapot_wire::progress` framing: the
//! magic, a `Progress` frame for each stage the question enters, then exactly
//! one `Completed` frame. The client never looks at the HTTP status of a
//! stream, so every refusal travels inside the stream as a `Completed` frame.
//!
//! On the server the question runs as its own task on the server runtime,
//! with the requester's identity wrapped around it again: a requester who
//! leaves does not cancel it, and the same command sent again replays its
//! result. Before each frame the requester's access to the session is
//! decided again (AD-8); once it is lost, no further stage is sent and the
//! stream closes with a refusal that names nothing. Progress goes to the
//! requester's response only: no ledger, content store, change feed or log.
//!
//! On the client [`read_ask_stream`] reads the frames to the question's
//! outcome and turns a refusal code back into the sentence the server used
//! to send, so the form classifies it exactly as before; [`stage_text`]
//! words each stage it reports from the catalog.

use dioxus::fullstack::{ByteStream, RequestError};
use dioxus::prelude::ServerFnError;
use ideapot_wire::{
    AiSessionWire, DecodeError, JobFailureWire, JobKindWire, JobOutcomeWire, ProgressDecoder,
    ProgressFrameWire, ProgressStageWire, WIRE_SCHEMA_VERSION,
};

use crate::i18n::Msg;

/// The sentence the server sent for `code` before the stream: the form's
/// classification and retry rules stay byte for byte what they were. A code
/// this build does not know is the general refusal.
pub(crate) fn refusal_error(code: JobFailureWire) -> ServerFnError {
    ServerFnError::new(match code {
        JobFailureWire::NotFound => crate::machine_text::NOT_FOUND,
        JobFailureWire::Unauthenticated => crate::machine_text::UNAUTHENTICATED_MESSAGE,
        JobFailureWire::Denied => crate::machine_text::REQUEST_DENIED,
        JobFailureWire::BudgetExhausted => crate::machine_text::BUDGET_EXHAUSTED,
        JobFailureWire::Conflict => crate::machine_text::REQUEST_CONFLICT,
        JobFailureWire::AiUnavailable => crate::machine_text::AI_UNAVAILABLE,
        JobFailureWire::InvalidRequest => crate::machine_text::INVALID_REQUEST,
        JobFailureWire::Unavailable | JobFailureWire::Unknown => {
            crate::machine_text::SESSION_UNAVAILABLE
        }
    })
}

/// The server may or may not have recorded the question: the form keeps the
/// exact request, and sending it again returns the recorded result. `reason`
/// is a token for debugging; the screens never show it.
fn outcome_unknown(reason: &str) -> ServerFnError {
    ServerFnError::Request(RequestError::Decode(reason.to_owned()))
}

/// The error payload a layer in front of the server function writes instead
/// of a stream (an expired session, for one).
#[derive(serde::Deserialize)]
struct UnframedError {
    message: String,
    code: u16,
}

fn unframed_error(body: &[u8]) -> ServerFnError {
    serde_json::from_slice::<UnframedError>(body).map_or_else(
        |_| outcome_unknown("unframed_body_unreadable"),
        |error| ServerFnError::ServerError {
            message: error.message,
            code: error.code,
            details: None,
        },
    )
}

/// The sentence that says the stage a job entered. Progress carries codes
/// only; the catalog words them. A stage this build does not know (or of
/// another schema version) says the general `Working…`. A new job names its
/// stages here.
pub(crate) fn stage_text(job: JobKindWire, stage: ProgressStageWire) -> Msg {
    match (job, stage) {
        (JobKindWire::PrivateQuestion, ProgressStageWire::ContextAssembly) => {
            Msg::ProgressAskContext
        }
        (JobKindWire::PrivateQuestion, ProgressStageWire::ModelWait) => Msg::ProgressAskModel,
        (JobKindWire::PrivateQuestion, ProgressStageWire::Recording) => Msg::ProgressAskSaving,
        (_, ProgressStageWire::Unknown) => Msg::AskWorking,
    }
}

/// Reads an `ask_topic_ai` response to the question's outcome. Each
/// `Progress` frame goes to `on_progress` as its job, stage and elapsed
/// seconds (a frame of another schema version as `ProgressStageWire::Unknown`).
/// `Completed(Answered)` is the session, `Completed(Refused)` the sentence of
/// [`refusal_error`]. A `Completed` of another version, a malformed or broken
/// stream and a stream that ends without `Completed` leave the outcome
/// unknown. A body without the magic is read whole as an error payload (a
/// body longer than `ideapot_wire::MAX_UNFRAMED_BYTES` is malformed).
/// Nothing after the first `Completed` is read.
pub(crate) async fn read_ask_stream(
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
pub(crate) use server::ask_stream;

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
    use ideapot_application::{
        ask_question_with_progress, AccessReadPort, AccessService, AiSessionCommandError,
        AiSessionModelPorts, AskQuestionRequest, JobProgress, Principal, StageHook,
    };
    use ideapot_kernel::Uuid;
    use ideapot_wire::{
        encode_frame, AiSessionWire, AskTopicAiRequestWire, JobFailureWire, JobKindWire,
        JobOutcomeWire, ProgressFrameWire, ProgressStageWire, PROGRESS_MAGIC, WIRE_SCHEMA_VERSION,
    };

    use crate::app_state::{app_state, AppState};
    use crate::routes::{owned_ai_session, request_principal, session_payload};

    /// The code of a refusal the server functions this stream reuses wrote
    /// as a sentence. `None` when the sentence leaves the outcome unknown
    /// (`command::failure` reads an unreachable service that way): the stream
    /// then ends without `Completed`.
    pub(super) fn served_failure(error: &ServerFnError) -> Option<JobFailureWire> {
        let ServerFnError::ServerError { message, .. } = error else {
            return None;
        };
        Some(match message.as_str() {
            crate::machine_text::NOT_FOUND => JobFailureWire::NotFound,
            crate::machine_text::UNAUTHENTICATED_MESSAGE => JobFailureWire::Unauthenticated,
            crate::machine_text::REQUEST_DENIED => JobFailureWire::Denied,
            crate::machine_text::AI_UNAVAILABLE => JobFailureWire::AiUnavailable,
            crate::machine_text::SERVICE_UNAVAILABLE
            | crate::machine_text::TOPIC_WORKBENCH_UNAVAILABLE => return None,
            _ => JobFailureWire::Unavailable,
        })
    }

    /// The code of a question the application refused.
    pub(super) fn failure_code(error: AiSessionCommandError) -> JobFailureWire {
        use AiSessionCommandError as E;
        match error {
            E::Unauthenticated => JobFailureWire::Unauthenticated,
            E::NotFound => JobFailureWire::NotFound,
            E::Denied => JobFailureWire::Denied,
            E::BudgetExhausted => JobFailureWire::BudgetExhausted,
            E::Conflict => JobFailureWire::Conflict,
            E::Storage => JobFailureWire::Unavailable,
            E::ModelUnavailable | E::InvalidModelResponse => JobFailureWire::AiUnavailable,
            E::Invalid(_) => JobFailureWire::InvalidRequest,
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

    /// The `ask_topic_ai` response: the magic, then either one refusal of
    /// the checks made before the question runs, or the frames of the
    /// question's own task.
    pub(crate) async fn ask_stream(request: AskTopicAiRequestWire) -> ByteStream {
        let (sender, receiver) = unbounded();
        let _ = sender.unbounded_send(Bytes::from_static(&PROGRESS_MAGIC));
        match prepare(request).await {
            Ok(job) => {
                let principal = Some(job.principal.clone());
                // Independent of the response: nothing awaits the handle, and
                // a receiver that goes away cancels nothing.
                tokio::spawn(with_request_principal(principal, job.run(sender)));
            }
            Err(Some(code)) => {
                send(&sender, &completed(JobOutcomeWire::Refused(code)));
                sender.close_channel();
            }
            Err(None) => sender.close_channel(),
        }
        ByteStream::new(receiver)
    }

    /// One accepted question, owning everything its task needs.
    struct AskJob {
        state: Arc<AppState>,
        principal: Principal,
        access: AccessService<dyn AccessReadPort>,
        viewer: Uuid,
        topic_id: Uuid,
        session_owner: Uuid,
        session_id: Uuid,
        command_id: Uuid,
        question: String,
        objection_id: Option<Uuid>,
        facilitation_mode: Option<String>,
        model_id: String,
        started: i64,
    }

    /// The checks `ask_topic_ai` made before the stream, in the same order:
    /// the requester's session, the model, the limits, then the ids.
    async fn prepare(request: AskTopicAiRequestWire) -> Result<AskJob, Option<JobFailureWire>> {
        let started = app_state().clock_port.now_millis();
        let AskTopicAiRequestWire {
            session_id,
            command_id,
            question,
            objection_id,
            facilitation_mode,
        } = request;
        let (state, view) = owned_ai_session(&session_id)
            .await
            .map_err(|error| served_failure(&error))?;
        let principal = request_principal(state.identity.as_ref())
            .await
            .ok_or(Some(JobFailureWire::Unauthenticated))?;
        let model_id = state
            .ai_model_id
            .as_deref()
            .filter(|model| !model.trim().is_empty())
            .ok_or(Some(JobFailureWire::AiUnavailable))?
            .to_owned();
        if state.ai_question_limit.is_none()
            || state
                .ai_context_input_budget
                .is_none_or(|budget| budget == 0)
        {
            return Err(Some(JobFailureWire::Denied));
        }
        let session_id =
            Uuid::parse_str(&session_id).map_err(|_| Some(JobFailureWire::NotFound))?;
        let command_id =
            Uuid::parse_str(&command_id).map_err(|_| Some(JobFailureWire::InvalidRequest))?;
        let objection_id = objection_id
            .map(|id| Uuid::parse_str(&id).map_err(|_| Some(JobFailureWire::NotFound)))
            .transpose()?;
        let viewer = Uuid::parse_str(&principal.actor.id)
            .map_err(|_| Some(JobFailureWire::Unauthenticated))?;
        let access = AccessService::new(
            state
                .topic_access
                .clone()
                .ok_or(Some(JobFailureWire::NotFound))?,
        );
        Ok(AskJob {
            principal,
            access,
            viewer,
            topic_id: view.state.topic_id,
            session_owner: view.state.owner_id,
            session_id,
            command_id,
            question,
            objection_id,
            facilitation_mode,
            model_id,
            started,
            state,
        })
    }

    impl AskJob {
        async fn run(self, sender: UnboundedSender<Bytes>) {
            let sink = AskSink {
                sender,
                access: &self.access,
                clock: self.state.clock_port.as_ref(),
                hook: self.state.ai_stage_hook.as_deref(),
                question: &self.question,
                viewer: self.viewer,
                topic_id: self.topic_id,
                session_owner: self.session_owner,
                started: self.started,
                elapsed_s: AtomicU32::new(0),
            };
            let outcome = self.answer(&sink).await;
            sink.finish(outcome).await;
        }

        /// The question's outcome; `None` when it is unknown.
        async fn answer(&self, sink: &AskSink<'_>) -> Option<JobOutcomeWire> {
            let state = self.state.as_ref();
            let ports = match model_ports(state) {
                Ok(ports) => ports,
                Err(code) => return Some(JobOutcomeWire::Refused(code)),
            };
            let asked = ask_question_with_progress(
                &ports,
                &self.principal,
                AskQuestionRequest {
                    session_id: self.session_id,
                    command_id: self.command_id,
                    question: self.question.clone(),
                    objection_id: self.objection_id,
                    facilitation_mode: self.facilitation_mode.clone(),
                    model_id: &self.model_id,
                    input_budget: state.ai_context_input_budget,
                },
                sink,
            )
            .await;
            if let Err(error) = asked {
                return Some(JobOutcomeWire::Refused(failure_code(error)));
            }
            let session = match owned_ai_session(&self.session_id.to_string()).await {
                Ok((_, view)) => session_payload(view).await,
                Err(error) => Err(error),
            };
            read_back(session)
        }
    }

    /// The outcome of a question that was recorded, from reading its session
    /// back. Only a session the requester may no longer see is a refusal;
    /// any other failure to read it leaves the outcome unknown, so the form
    /// keeps the command and sending it again replays the result (a refusal
    /// would tell the requester nothing was used, and a new command would
    /// ask, and charge, again).
    pub(super) fn read_back(
        session: Result<AiSessionWire, ServerFnError>,
    ) -> Option<JobOutcomeWire> {
        match session {
            Ok(session) => Some(JobOutcomeWire::Answered { session }),
            Err(error) => (served_failure(&error) == Some(JobFailureWire::NotFound))
                .then_some(JobOutcomeWire::Refused(JobFailureWire::NotFound)),
        }
    }

    fn model_ports(state: &AppState) -> Result<AiSessionModelPorts<'_>, JobFailureWire> {
        let unavailable = JobFailureWire::Unavailable;
        Ok(AiSessionModelPorts {
            commit: state.topic_commit.as_deref().ok_or(unavailable)?,
            reader: state.ai_session_read.as_deref().ok_or(unavailable)?,
            workbench: state.workbench_read.as_deref().ok_or(unavailable)?,
            content: state.topic_content.as_deref().ok_or(unavailable)?,
            model: state
                .ai_model
                .as_deref()
                .ok_or(JobFailureWire::AiUnavailable)?,
            ids: state.id_port.as_ref(),
            clock: state.clock_port.as_ref(),
        })
    }

    /// Where the question reports its stages: the requester's stream, each
    /// frame only while the requester may still see the session.
    struct AskSink<'a> {
        sender: UnboundedSender<Bytes>,
        access: &'a AccessService<dyn AccessReadPort>,
        clock: &'a dyn ClockPort,
        hook: Option<&'a dyn StageHook>,
        question: &'a str,
        viewer: Uuid,
        topic_id: Uuid,
        session_owner: Uuid,
        started: i64,
        elapsed_s: AtomicU32,
    }

    impl AskSink<'_> {
        /// Whether the requester may still see the session. When not, the
        /// stream closes: with a refusal that names nothing once access is
        /// lost, and without `Completed` when the check itself failed. The
        /// question may then still be recorded and charged, so its outcome
        /// is unknown and the same command sent again replays it.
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
                hook.after_stage(stage, self.question).await;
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
    impl JobProgress for AskSink<'_> {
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
    use dioxus::fullstack::body::Bytes;
    use ideapot_application::AiSessionCommandError;
    use ideapot_wire::{encode_frame, PROGRESS_MAGIC};

    /// What the question form says of a failed send.
    fn said(error: &ServerFnError) -> Result<Msg, FormStatus> {
        match classify(error) {
            FormStatus::Rejected(sentence) => Ok(ask_failure(&sentence)),
            other => Err(other),
        }
    }

    #[test]
    fn every_refusal_code_says_what_its_sentence_said() {
        use AiSessionCommandError as E;
        for error in [
            E::Unauthenticated,
            E::NotFound,
            E::Denied,
            E::BudgetExhausted,
            E::Conflict,
            E::Storage,
            E::ModelUnavailable,
            E::InvalidModelResponse,
            E::Invalid("unknown facilitation mode".into()),
        ] {
            let before = said(&crate::routes::ai_session_failure(error.clone()));
            let streamed = said(&refusal_error(server::failure_code(error.clone())));
            assert_eq!(streamed, before, "{error:?}");
        }
        for code in [
            JobFailureWire::NotFound,
            JobFailureWire::Unauthenticated,
            JobFailureWire::Denied,
            JobFailureWire::BudgetExhausted,
            JobFailureWire::Conflict,
            JobFailureWire::AiUnavailable,
            JobFailureWire::InvalidRequest,
            JobFailureWire::Unavailable,
            JobFailureWire::Unknown,
        ] {
            let expected = match code {
                JobFailureWire::Denied => Msg::AskFailDenied,
                JobFailureWire::BudgetExhausted => Msg::BudgetExhausted,
                JobFailureWire::Conflict => Msg::AskFailConflict,
                JobFailureWire::AiUnavailable => Msg::AskFailUnavailable,
                JobFailureWire::NotFound
                | JobFailureWire::Unauthenticated
                | JobFailureWire::InvalidRequest
                | JobFailureWire::Unavailable
                | JobFailureWire::Unknown => Msg::AskNotAnswered,
            };
            assert_eq!(said(&refusal_error(code)), Ok(expected), "{code:?}");
        }
    }

    /// The sentences of the server functions the stream reuses become codes
    /// the form reads exactly as it read the sentence.
    #[test]
    fn served_sentences_become_codes_the_form_reads_the_same_way() {
        use ideapot_application::PortError;
        let storage = crate::routes::persistence_failure(
            PortError::Unavailable("store_down".into()),
            "session",
        );
        for (served, code) in [
            (
                ServerFnError::new(crate::machine_text::NOT_FOUND),
                JobFailureWire::NotFound,
            ),
            (
                ServerFnError::new(crate::machine_text::UNAUTHENTICATED_MESSAGE),
                JobFailureWire::Unauthenticated,
            ),
            (
                ServerFnError::new(crate::machine_text::REQUEST_DENIED),
                JobFailureWire::Denied,
            ),
            (
                ServerFnError::new(crate::machine_text::AI_UNAVAILABLE),
                JobFailureWire::AiUnavailable,
            ),
            // Any other sentence (here a session read that failed) is the
            // general refusal, as its sentence was.
            (storage, JobFailureWire::Unavailable),
        ] {
            assert_eq!(server::served_failure(&served), Some(code), "{served:?}");
            assert_eq!(said(&refusal_error(code)), said(&served), "{served:?}");
        }
        // An unreachable service is no refusal: `command::failure` reads these
        // two sentences as an unknown outcome, so they have no code and the
        // stream ends without `Completed`; the form keeps the command.
        for sentence in [
            crate::machine_text::SERVICE_UNAVAILABLE,
            crate::machine_text::TOPIC_WORKBENCH_UNAVAILABLE,
        ] {
            let served = ServerFnError::new(sentence);
            assert_eq!(server::served_failure(&served), None, "{sentence}");
            assert_eq!(said(&served), Err(FormStatus::Unknown), "{sentence}");
        }
        // Neither has an error that carries no server sentence.
        let unframed = outcome_unknown("progress_stream_broke");
        assert_eq!(server::served_failure(&unframed), None);
        assert_eq!(said(&unframed), Err(FormStatus::Unknown));
    }

    /// After the application recorded the question, reading its session back
    /// refuses only a session the requester may no longer see; every other
    /// failure leaves the outcome unknown (the question was used).
    #[test]
    fn a_recorded_question_is_refused_only_when_its_session_is_out_of_sight() {
        use ideapot_application::PortError;
        assert_eq!(
            server::read_back(Err(ServerFnError::new(crate::machine_text::NOT_FOUND))),
            Some(JobOutcomeWire::Refused(JobFailureWire::NotFound))
        );
        for error in [
            crate::routes::persistence_failure(
                PortError::Unavailable("store_down".into()),
                "session",
            ),
            ServerFnError::new(crate::machine_text::UNAUTHENTICATED_MESSAGE),
            ServerFnError::new(crate::machine_text::REQUEST_DENIED),
            ServerFnError::new(crate::machine_text::AI_UNAVAILABLE),
            ServerFnError::new(crate::machine_text::SERVICE_UNAVAILABLE),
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
        let error = read_ask_stream(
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
        let error = read_ask_stream(stream(vec![unfinished]), |_, _, _| {})
            .await
            .expect_err("no outcome");
        assert_eq!(classify(&error), FormStatus::Unknown);

        // The payload is read as the JSON path read it: message and status.
        let json = br#"{"message":"unauthenticated","code":401}"#;
        let (head, tail) = json.split_at(2);
        let error = read_ask_stream(stream(vec![head.to_vec(), tail.to_vec()]), |_, _, _| {})
            .await
            .expect_err("middleware refusal");
        assert!(
            matches!(
                &error,
                ServerFnError::ServerError { message, code: 401, details: None }
                    if message == crate::machine_text::UNAUTHENTICATED_MESSAGE
            ),
            "{error:?}"
        );
        assert_eq!(classify(&error), FormStatus::TopicUnavailable);
        let error = read_ask_stream(stream(vec![b"<html>".to_vec()]), |_, _, _| {})
            .await
            .expect_err("unreadable");
        assert_eq!(classify(&error), FormStatus::Unknown);
    }
}
