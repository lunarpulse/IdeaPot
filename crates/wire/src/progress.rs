//! Progress of one long-running job, carried on that request's own response
//! stream and nowhere else (no ledger, no content store, no change feed, no
//! log body).
//!
//! # Registry
//!
//! This module is the single owner of job kinds and their stages. A stage is
//! a closed code; the UI chooses the sentence for it from its catalog.
//!
//! | Stage | Meaning for every job |
//! |---|---|
//! | `ContextAssembly` | Authorization passed; the context the requester may see is gathered and assembled |
//! | `ModelWait` | Access, context and approval are checked a last time, then the model's answer is awaited |
//! | `Recording` | The model's answer is validated and recorded together with the question charge |
//!
//! Every job passes these three stages; what it records is its own:
//!
//! | Job | Recorded result |
//! |---|---|
//! | `PrivateQuestion` | The answer to the requester's question |
//! | `ShareSummary` | The summary of the selected Q&A and materials |
//! | `BreadthDepthCheck` | The breadth and depth check with its key-question proposals |
//! | `WordingClarification` | The suggested clearer wording of the current decision wording |
//! | `ClaimDraftProposal` | The private claim draft from the selected materials, with its citations |
//!
//! # Elapsed time
//!
//! `elapsed_s` is whole seconds since the server received the request,
//! measured with the server clock port and never decreasing within one
//! stream. A frame is sent only when the stage changes; the client counts
//! up from the last value on its own.
//!
//! # Extension rule
//!
//! A new job adds its kind to [`JobKindWire`], any new stages to
//! [`ProgressStageWire`], its ordered stage list to [`stages_of`] and any
//! refusal its screens tell apart to [`JobFailureWire`], here and only here.
//! It adds no other numeric meaning and no clock of its own.
//!
//! # Framing
//!
//! A progress stream starts with [`PROGRESS_MAGIC`]. Each frame follows as a
//! big-endian `u32` byte length and that many bytes of UTF-8 JSON encoding one
//! [`ProgressFrameWire`]. A frame longer than [`MAX_FRAME_BYTES`] is malformed.
//! A body that does not start with the magic is not a progress stream (for
//! example an error payload written by a middleware layer); it is kept up to
//! [`MAX_UNFRAMED_BYTES`] and malformed beyond. A stream carries
//! any number of `Progress` frames and then exactly one `Completed` frame.
//!
//! A `Progress` frame carries only the schema version, the job kind, the
//! stage code and the elapsed seconds: no question, answer, sentence, record
//! identifier, waiting reason, per-candidate stage or repetition.

use serde::{Deserialize, Serialize};

use crate::{AiSessionWire, MessageCodeWire};

/// First bytes of every progress stream.
pub const PROGRESS_MAGIC: [u8; 4] = *b"IPF1";

/// Largest frame body accepted or produced, in bytes.
pub const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;

/// Largest body kept when it is not a progress stream. Such a body is only
/// ever read as a small `{message, code}` error payload.
pub const MAX_UNFRAMED_BYTES: usize = 64 * 1024;

/// Kind of a job that reports progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobKindWire {
    /// One private AI question.
    PrivateQuestion,
    /// One share summary of selected Q&A and materials.
    ShareSummary,
    /// One breadth and depth check with its key-question proposals.
    BreadthDepthCheck,
    /// One suggestion of clearer decision wording.
    WordingClarification,
    /// One private claim draft from selected materials.
    ClaimDraftProposal,
    /// One run of automatic questions for the owner's topic.
    AutomaticQuestions,
    /// One automatic review of an owner's recorded answer.
    AutomaticAnswerReview,
    /// One automatic check of the context a review opened.
    AutomaticContextCheck,
}

/// A closed stage code; the stage a job has entered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProgressStageWire {
    ContextAssembly,
    ModelWait,
    Recording,
    /// A stage this build does not know; shown as generic work.
    #[serde(other)]
    Unknown,
}

/// The stages `job` passes through, in order.
pub fn stages_of(job: JobKindWire) -> &'static [ProgressStageWire] {
    match job {
        JobKindWire::PrivateQuestion
        | JobKindWire::ShareSummary
        | JobKindWire::BreadthDepthCheck
        | JobKindWire::WordingClarification
        | JobKindWire::ClaimDraftProposal
        | JobKindWire::AutomaticAnswerReview
        | JobKindWire::AutomaticContextCheck
        | JobKindWire::AutomaticQuestions => &[
            ProgressStageWire::ContextAssembly,
            ProgressStageWire::ModelWait,
            ProgressStageWire::Recording,
        ],
    }
}

/// Why a job ended without its result. Job-local; the UI maps each code to
/// its existing refusal classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobFailureWire {
    NotFound,
    Unauthenticated,
    Denied,
    BudgetExhausted,
    Conflict,
    AiUnavailable,
    InvalidRequest,
    Unavailable,
    /// The selected Q&A rests on evidence that changed since it was answered.
    EvidenceChanged,
    /// Only a related member may request the job.
    NotRelated,
    /// There is no decision wording to work on.
    NoWording,
    /// The request used material whose source cannot be sent to the AI (a
    /// connector copy, or a record or earlier answer resting on one). Nothing
    /// was sent or charged.
    SourceNotSent,
    /// The call was admitted and debited, then interrupted before its result.
    CallInterrupted,
    /// The call was admitted and debited, then lost to a conflicting record.
    CallConflict,
    /// The call was admitted and debited, then denied on recheck.
    CallDenied,
    /// The call was admitted and debited, then its model was unavailable.
    CallUnavailable,
    /// Any other refusal of the job's request, as the application code (and
    /// typed arguments) its screen words, exactly as a server function
    /// refuses before the stream. A reader of an older build sees this
    /// variant as an unreadable frame and leaves the outcome unknown.
    Coded(JobCodeWire),
    /// A code this build does not know.
    #[serde(other)]
    Unknown,
}

/// The refusal code of [`JobFailureWire::Coded`]. A code this build does not
/// know (or whose arguments do not decode) still decodes, as a refusal
/// without a code, so the frame stays readable and the refusal definite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobCodeWire(Option<MessageCodeWire>);

impl JobCodeWire {
    pub const fn new(code: MessageCodeWire) -> Self {
        Self(Some(code))
    }

    /// The code, `None` for one this build does not know.
    pub const fn code(self) -> Option<MessageCodeWire> {
        self.0
    }
}

impl Serialize for JobCodeWire {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for JobCodeWire {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        Ok(Self(MessageCodeWire::deserialize(value).ok()))
    }
}

/// How a job ended.
///
/// One value exists per finished job and is encoded at once, so the answered
/// session stays inline: boxing it would add an allocation to every outcome.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobOutcomeWire {
    /// The job's result was recorded; the session as the requester may see it.
    Answered {
        session: AiSessionWire,
    },
    Refused(JobFailureWire),
}

/// One frame of a progress stream.
///
/// Frames are encoded as they are produced, one at a time, so the outcome
/// stays inline here as well.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "frame")]
pub enum ProgressFrameWire {
    Progress {
        schema_version: u32,
        job: JobKindWire,
        stage: ProgressStageWire,
        elapsed_s: u32,
    },
    Completed {
        schema_version: u32,
        outcome: JobOutcomeWire,
    },
    /// A frame kind this build does not know.
    #[serde(other)]
    Unknown,
}

/// A frame could not be encoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncodeError {
    /// The frame did not serialize.
    Serialize,
    /// The frame body exceeds [`MAX_FRAME_BYTES`].
    Oversized,
}

/// A progress stream could not be decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    /// The body does not start with [`PROGRESS_MAGIC`]; the caller reads the
    /// whole body as an error payload instead.
    NotProgressStream,
    /// A frame is oversized, not UTF-8 JSON, or not a frame.
    Malformed,
}

/// One frame as its length prefix and JSON body, ready to follow the magic.
pub fn encode_frame(frame: &ProgressFrameWire) -> Result<Vec<u8>, EncodeError> {
    let body = serde_json::to_vec(frame).map_err(|_| EncodeError::Serialize)?;
    if body.len() > MAX_FRAME_BYTES {
        return Err(EncodeError::Oversized);
    }
    let length = u32::try_from(body.len()).map_err(|_| EncodeError::Oversized)?;
    let mut bytes = Vec::with_capacity(4 + body.len());
    bytes.extend_from_slice(&length.to_be_bytes());
    bytes.extend_from_slice(&body);
    Ok(bytes)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum DecodeState {
    #[default]
    Magic,
    Frames,
    Unframed,
    Failed,
}

/// Incremental decoder for a progress stream received in chunks of any size.
/// Bytes of a frame split across chunks are held until the frame is whole.
#[derive(Debug, Default)]
pub struct ProgressDecoder {
    state: DecodeState,
    buffer: Vec<u8>,
}

impl ProgressDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add the next chunk and return every frame it completes.
    ///
    /// Once a body is known not to be a progress stream, every later chunk
    /// is kept and `NotProgressStream` is returned again, up to
    /// [`MAX_UNFRAMED_BYTES`] in all; a body longer than that is
    /// `Malformed`. Once malformed, every later call returns `Malformed`.
    pub fn push(&mut self, chunk: &[u8]) -> Result<Vec<ProgressFrameWire>, DecodeError> {
        match self.state {
            DecodeState::Failed => return Err(DecodeError::Malformed),
            DecodeState::Unframed => return self.keep_unframed(chunk),
            DecodeState::Magic | DecodeState::Frames => self.buffer.extend_from_slice(chunk),
        }
        if self.state == DecodeState::Magic {
            let seen = self.buffer.len().min(PROGRESS_MAGIC.len());
            if self.buffer[..seen] != PROGRESS_MAGIC[..seen] {
                self.state = DecodeState::Unframed;
                return self.keep_unframed(&[]);
            }
            if seen < PROGRESS_MAGIC.len() {
                return Ok(Vec::new());
            }
            self.buffer.drain(..PROGRESS_MAGIC.len());
            self.state = DecodeState::Frames;
        }
        let mut frames = Vec::new();
        let mut start = 0;
        while let Some(prefix) = self.buffer.get(start..start + 4) {
            let length = u32::from_be_bytes([prefix[0], prefix[1], prefix[2], prefix[3]]);
            let length = match usize::try_from(length) {
                Ok(length) if length <= MAX_FRAME_BYTES => length,
                _ => return Err(self.fail()),
            };
            let Some(body) = self.buffer.get(start + 4..start + 4 + length) else {
                break;
            };
            match serde_json::from_slice(body) {
                Ok(frame) => frames.push(frame),
                Err(_) => return Err(self.fail()),
            }
            start += 4 + length;
        }
        self.buffer.drain(..start);
        Ok(frames)
    }

    /// The bytes received so far when the body is not a progress stream (at
    /// most [`MAX_UNFRAMED_BYTES`]; a longer body is malformed and has none).
    pub fn into_unframed_body(self) -> Option<Vec<u8>> {
        (self.state == DecodeState::Unframed).then_some(self.buffer)
    }

    /// Keeps `chunk` of a body that is not a progress stream, while the body
    /// stays within [`MAX_UNFRAMED_BYTES`].
    fn keep_unframed(&mut self, chunk: &[u8]) -> Result<Vec<ProgressFrameWire>, DecodeError> {
        if self.buffer.len() + chunk.len() > MAX_UNFRAMED_BYTES {
            return Err(self.fail());
        }
        self.buffer.extend_from_slice(chunk);
        Err(DecodeError::NotProgressStream)
    }

    fn fail(&mut self) -> DecodeError {
        self.state = DecodeState::Failed;
        self.buffer = Vec::new();
        DecodeError::Malformed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WIRE_SCHEMA_VERSION;
    use serde::de::IgnoredAny;
    use std::collections::BTreeMap;

    fn session() -> AiSessionWire {
        AiSessionWire {
            session_id: "s".into(),
            topic_id: "t".into(),
            question_limit: 5,
            questions_used: 1,
            remaining: 4,
            exhausted: false,
            resumed: false,
            turns: Vec::new(),
            insights: Vec::new(),
            summaries: Vec::new(),
            breadth_depth_checks: Vec::new(),
            wording_clarifications: Vec::new(),
            claim_drafts: Vec::new(),
            automatic_runs: Vec::new(),
        }
    }

    fn progress(stage: ProgressStageWire, elapsed_s: u32) -> ProgressFrameWire {
        ProgressFrameWire::Progress {
            schema_version: WIRE_SCHEMA_VERSION,
            job: JobKindWire::PrivateQuestion,
            stage,
            elapsed_s,
        }
    }

    fn completed(outcome: JobOutcomeWire) -> ProgressFrameWire {
        ProgressFrameWire::Completed {
            schema_version: WIRE_SCHEMA_VERSION,
            outcome,
        }
    }

    /// Every job kind; `every_job_lists_its_stages_in_order` makes a new kind
    /// classify its stages.
    const JOBS: &[JobKindWire] = &[
        JobKindWire::PrivateQuestion,
        JobKindWire::ShareSummary,
        JobKindWire::BreadthDepthCheck,
        JobKindWire::WordingClarification,
        JobKindWire::ClaimDraftProposal,
        JobKindWire::AutomaticQuestions,
        JobKindWire::AutomaticAnswerReview,
        JobKindWire::AutomaticContextCheck,
    ];

    fn keys(json: &str) -> Vec<String> {
        serde_json::from_str::<BTreeMap<String, IgnoredAny>>(json)
            .expect("json object")
            .into_keys()
            .collect()
    }

    fn sample_stream() -> (Vec<u8>, Vec<ProgressFrameWire>) {
        let frames = vec![
            progress(ProgressStageWire::ContextAssembly, 0),
            progress(ProgressStageWire::ModelWait, 1),
            progress(ProgressStageWire::Recording, 12),
            completed(JobOutcomeWire::Answered { session: session() }),
        ];
        let mut bytes = PROGRESS_MAGIC.to_vec();
        for frame in &frames {
            bytes.extend(encode_frame(frame).expect("encode"));
        }
        (bytes, frames)
    }

    fn decode_chunks(chunks: &[&[u8]]) -> Result<Vec<ProgressFrameWire>, DecodeError> {
        let mut decoder = ProgressDecoder::new();
        let mut frames = Vec::new();
        for chunk in chunks {
            frames.extend(decoder.push(chunk)?);
        }
        Ok(frames)
    }

    #[test]
    fn frames_have_the_exact_wire_shape() {
        let cases = [
            (
                progress(ProgressStageWire::ModelWait, 3),
                r#"{"frame":"Progress","schema_version":1,"job":"PrivateQuestion","stage":"ModelWait","elapsed_s":3}"#,
            ),
            (
                completed(JobOutcomeWire::Refused(JobFailureWire::AiUnavailable)),
                r#"{"frame":"Completed","schema_version":1,"outcome":{"Refused":"AiUnavailable"}}"#,
            ),
            (
                completed(JobOutcomeWire::Answered { session: session() }),
                r#"{"frame":"Completed","schema_version":1,"outcome":{"Answered":{"session":{"session_id":"s","topic_id":"t","question_limit":5,"questions_used":1,"remaining":4,"exhausted":false,"resumed":false,"turns":[],"insights":[],"summaries":[]}}}}"#,
            ),
            (
                ProgressFrameWire::Progress {
                    schema_version: WIRE_SCHEMA_VERSION,
                    job: JobKindWire::ShareSummary,
                    stage: ProgressStageWire::ContextAssembly,
                    elapsed_s: 0,
                },
                r#"{"frame":"Progress","schema_version":1,"job":"ShareSummary","stage":"ContextAssembly","elapsed_s":0}"#,
            ),
            (
                ProgressFrameWire::Progress {
                    schema_version: WIRE_SCHEMA_VERSION,
                    job: JobKindWire::BreadthDepthCheck,
                    stage: ProgressStageWire::ModelWait,
                    elapsed_s: 7,
                },
                r#"{"frame":"Progress","schema_version":1,"job":"BreadthDepthCheck","stage":"ModelWait","elapsed_s":7}"#,
            ),
            (
                ProgressFrameWire::Progress {
                    schema_version: WIRE_SCHEMA_VERSION,
                    job: JobKindWire::WordingClarification,
                    stage: ProgressStageWire::Recording,
                    elapsed_s: 61,
                },
                r#"{"frame":"Progress","schema_version":1,"job":"WordingClarification","stage":"Recording","elapsed_s":61}"#,
            ),
            (
                ProgressFrameWire::Progress {
                    schema_version: WIRE_SCHEMA_VERSION,
                    job: JobKindWire::ClaimDraftProposal,
                    stage: ProgressStageWire::ModelWait,
                    elapsed_s: 4,
                },
                r#"{"frame":"Progress","schema_version":1,"job":"ClaimDraftProposal","stage":"ModelWait","elapsed_s":4}"#,
            ),
            (
                completed(JobOutcomeWire::Refused(JobFailureWire::EvidenceChanged)),
                r#"{"frame":"Completed","schema_version":1,"outcome":{"Refused":"EvidenceChanged"}}"#,
            ),
            (
                completed(JobOutcomeWire::Refused(JobFailureWire::NotRelated)),
                r#"{"frame":"Completed","schema_version":1,"outcome":{"Refused":"NotRelated"}}"#,
            ),
            (
                completed(JobOutcomeWire::Refused(JobFailureWire::NoWording)),
                r#"{"frame":"Completed","schema_version":1,"outcome":{"Refused":"NoWording"}}"#,
            ),
            (
                completed(JobOutcomeWire::Refused(JobFailureWire::SourceNotSent)),
                r#"{"frame":"Completed","schema_version":1,"outcome":{"Refused":"SourceNotSent"}}"#,
            ),
            (
                ProgressFrameWire::Progress {
                    schema_version: WIRE_SCHEMA_VERSION,
                    job: JobKindWire::AutomaticQuestions,
                    stage: ProgressStageWire::ModelWait,
                    elapsed_s: 2,
                },
                r#"{"frame":"Progress","schema_version":1,"job":"AutomaticQuestions","stage":"ModelWait","elapsed_s":2}"#,
            ),
            (
                ProgressFrameWire::Progress {
                    schema_version: WIRE_SCHEMA_VERSION,
                    job: JobKindWire::AutomaticAnswerReview,
                    stage: ProgressStageWire::ContextAssembly,
                    elapsed_s: 1,
                },
                r#"{"frame":"Progress","schema_version":1,"job":"AutomaticAnswerReview","stage":"ContextAssembly","elapsed_s":1}"#,
            ),
            (
                ProgressFrameWire::Progress {
                    schema_version: WIRE_SCHEMA_VERSION,
                    job: JobKindWire::AutomaticContextCheck,
                    stage: ProgressStageWire::Recording,
                    elapsed_s: 3,
                },
                r#"{"frame":"Progress","schema_version":1,"job":"AutomaticContextCheck","stage":"Recording","elapsed_s":3}"#,
            ),
            (
                completed(JobOutcomeWire::Refused(JobFailureWire::CallInterrupted)),
                r#"{"frame":"Completed","schema_version":1,"outcome":{"Refused":"CallInterrupted"}}"#,
            ),
            (
                completed(JobOutcomeWire::Refused(JobFailureWire::CallConflict)),
                r#"{"frame":"Completed","schema_version":1,"outcome":{"Refused":"CallConflict"}}"#,
            ),
            (
                completed(JobOutcomeWire::Refused(JobFailureWire::CallDenied)),
                r#"{"frame":"Completed","schema_version":1,"outcome":{"Refused":"CallDenied"}}"#,
            ),
            (
                completed(JobOutcomeWire::Refused(JobFailureWire::CallUnavailable)),
                r#"{"frame":"Completed","schema_version":1,"outcome":{"Refused":"CallUnavailable"}}"#,
            ),
        ];
        for (frame, json) in cases {
            assert_eq!(serde_json::to_string(&frame).expect("json"), json);
            assert_eq!(
                serde_json::from_str::<ProgressFrameWire>(json).expect("frame"),
                frame
            );
        }
        let progress_json =
            serde_json::to_string(&progress(ProgressStageWire::Recording, 9)).expect("json");
        assert_eq!(
            keys(&progress_json),
            ["elapsed_s", "frame", "job", "schema_version", "stage"]
        );
        let completed_json = serde_json::to_string(&completed(JobOutcomeWire::Refused(
            JobFailureWire::NotFound,
        )))
        .expect("json");
        assert_eq!(
            keys(&completed_json),
            ["frame", "outcome", "schema_version"]
        );
    }

    #[test]
    fn progress_frames_carry_no_text_or_ids() {
        for &job in JOBS {
            for stage in stages_of(job)
                .iter()
                .copied()
                .chain([ProgressStageWire::Unknown])
            {
                let frame = ProgressFrameWire::Progress {
                    schema_version: WIRE_SCHEMA_VERSION,
                    job,
                    stage,
                    elapsed_s: u32::MAX,
                };
                let json = serde_json::to_string(&frame).expect("json");
                assert_eq!(
                    keys(&json),
                    ["elapsed_s", "frame", "job", "schema_version", "stage"],
                    "{json}"
                );
                // Only closed codes and a number: the whole frame is fixed by
                // its job and stage.
                assert_eq!(
                    json,
                    format!(
                        r#"{{"frame":"Progress","schema_version":1,"job":"{job:?}","stage":"{stage:?}","elapsed_s":4294967295}}"#
                    )
                );
            }
        }
    }

    #[test]
    fn a_stream_split_at_every_byte_decodes_the_same() {
        let (bytes, frames) = sample_stream();
        assert_eq!(decode_chunks(&[&bytes]), Ok(frames.clone()));
        let single: Vec<&[u8]> = bytes.chunks(1).collect();
        assert_eq!(decode_chunks(&single), Ok(frames.clone()));
        for first in 0..=bytes.len() {
            let (head, tail) = bytes.split_at(first);
            assert_eq!(decode_chunks(&[head, tail]), Ok(frames.clone()), "{first}");
            for second in first..=bytes.len() {
                let (middle, last) = tail.split_at(second - first);
                assert_eq!(
                    decode_chunks(&[head, middle, last]),
                    Ok(frames.clone()),
                    "{first} {second}"
                );
            }
        }
    }

    #[test]
    fn a_coded_refusal_carries_its_code_and_arguments_and_an_unknown_one_stays_readable() {
        let coded = completed(JobOutcomeWire::Refused(JobFailureWire::Coded(
            JobCodeWire::new(MessageCodeWire::TooManyAreas { limit: 5 }),
        )));
        let json = r#"{"frame":"Completed","schema_version":1,"outcome":{"Refused":{"Coded":{"TooManyAreas":{"limit":5}}}}}"#;
        assert_eq!(serde_json::to_string(&coded).expect("json"), json);
        assert_eq!(
            serde_json::from_str::<ProgressFrameWire>(json).expect("frame"),
            coded
        );
        for unknown in [
            r#""SomethingNew""#,
            r#"{"SomethingNew":{"export":1}}"#,
            r#"{"TooManyAreas":{"limit":"five"}}"#,
        ] {
            let json = format!(
                r#"{{"frame":"Completed","schema_version":1,"outcome":{{"Refused":{{"Coded":{unknown}}}}}}}"#
            );
            let ProgressFrameWire::Completed {
                outcome: JobOutcomeWire::Refused(JobFailureWire::Coded(code)),
                ..
            } = serde_json::from_str::<ProgressFrameWire>(&json).expect("frame")
            else {
                panic!("{unknown}: not a coded refusal");
            };
            assert_eq!(code.code(), None, "{unknown}");
        }
    }

    #[test]
    fn an_unframed_body_is_not_a_progress_stream() {
        let body = br#"{"message":"unauthenticated","code":401}"#;
        let mut decoder = ProgressDecoder::new();
        assert_eq!(
            decoder.push(&body[..1]),
            Err(DecodeError::NotProgressStream)
        );
        assert_eq!(
            decoder.push(&body[1..]),
            Err(DecodeError::NotProgressStream)
        );
        assert_eq!(decoder.into_unframed_body(), Some(body.to_vec()));

        // A body that diverges from the magic only after a matching prefix.
        let mut decoder = ProgressDecoder::new();
        assert_eq!(decoder.push(b"IP"), Ok(Vec::new()));
        assert_eq!(decoder.push(b"X"), Err(DecodeError::NotProgressStream));
        assert_eq!(decoder.into_unframed_body(), Some(b"IPX".to_vec()));

        let (bytes, _) = sample_stream();
        let mut decoder = ProgressDecoder::new();
        assert!(decoder.push(&bytes).is_ok());
        assert_eq!(decoder.into_unframed_body(), None);
    }

    #[test]
    fn an_unframed_body_beyond_its_cap_is_malformed() {
        // Up to the cap the body is kept, chunk by chunk.
        let mut decoder = ProgressDecoder::new();
        let head = vec![b'{'; MAX_UNFRAMED_BYTES - 1];
        assert_eq!(decoder.push(&head), Err(DecodeError::NotProgressStream));
        assert_eq!(decoder.push(b"}"), Err(DecodeError::NotProgressStream));
        assert_eq!(
            decoder.into_unframed_body().map(|body| body.len()),
            Some(MAX_UNFRAMED_BYTES)
        );

        // One byte more is malformed, and stays so with nothing kept.
        let mut decoder = ProgressDecoder::new();
        assert_eq!(decoder.push(&head), Err(DecodeError::NotProgressStream));
        assert_eq!(decoder.push(b"}}"), Err(DecodeError::Malformed));
        assert_eq!(decoder.push(b"}"), Err(DecodeError::Malformed));
        assert_eq!(decoder.into_unframed_body(), None);

        // So is a first chunk over the cap.
        let mut decoder = ProgressDecoder::new();
        let whole = vec![b'{'; MAX_UNFRAMED_BYTES + 1];
        assert_eq!(decoder.push(&whole), Err(DecodeError::Malformed));
        assert_eq!(decoder.into_unframed_body(), None);
    }

    #[test]
    fn oversized_or_broken_frames_are_malformed() {
        let oversized = u32::try_from(MAX_FRAME_BYTES + 1).expect("fits");
        let mut bytes = PROGRESS_MAGIC.to_vec();
        bytes.extend_from_slice(&oversized.to_be_bytes());
        assert_eq!(decode_chunks(&[&bytes]), Err(DecodeError::Malformed));

        for body in [
            &b"{not json"[..],
            &b"\xff\xfe"[..],
            &br#"{"schema_version":1}"#[..],
            &br#"{"frame":"Progress","schema_version":1,"job":"PrivateQuestion"}"#[..],
            &br#"{"frame":"Progress","schema_version":1,"job":"Elsewhere","stage":"ModelWait","elapsed_s":1}"#[..],
            &br#"{"frame":"Completed","schema_version":1,"outcome":{"Elsewhere":{}}}"#[..],
            &b"[]"[..],
        ] {
            let mut bytes = PROGRESS_MAGIC.to_vec();
            bytes.extend_from_slice(&u32::try_from(body.len()).expect("fits").to_be_bytes());
            bytes.extend_from_slice(body);
            let mut decoder = ProgressDecoder::new();
            assert_eq!(decoder.push(&bytes), Err(DecodeError::Malformed), "{body:?}");
            let (valid, _) = sample_stream();
            assert_eq!(
                decoder.push(&valid[PROGRESS_MAGIC.len()..]),
                Err(DecodeError::Malformed),
                "a malformed stream stays malformed"
            );
            assert_eq!(decoder.into_unframed_body(), None);
        }

        let mut huge = session();
        huge.session_id = "x".repeat(MAX_FRAME_BYTES);
        assert_eq!(
            encode_frame(&completed(JobOutcomeWire::Answered { session: huge })),
            Err(EncodeError::Oversized)
        );
    }

    #[test]
    fn unknown_stage_and_frame_decode_as_unknown() {
        for (json, expected) in [
            (
                r#"{"frame":"Progress","schema_version":1,"job":"PrivateQuestion","stage":"Rehearsal","elapsed_s":2}"#,
                progress(ProgressStageWire::Unknown, 2),
            ),
            (
                r#"{"frame":"Heartbeat","schema_version":1,"beat":3}"#,
                ProgressFrameWire::Unknown,
            ),
            (r#"{"frame":"Heartbeat"}"#, ProgressFrameWire::Unknown),
            (
                r#"{"frame":"Completed","schema_version":1,"outcome":{"Refused":"Overloaded"}}"#,
                completed(JobOutcomeWire::Refused(JobFailureWire::Unknown)),
            ),
            (
                r#"{"frame":"Completed","schema_version":1,"outcome":{"Refused":"CallInterrupted"}}"#,
                completed(JobOutcomeWire::Refused(JobFailureWire::CallInterrupted)),
            ),
            (
                r#"{"frame":"Completed","schema_version":1,"outcome":{"Refused":"CallConflict"}}"#,
                completed(JobOutcomeWire::Refused(JobFailureWire::CallConflict)),
            ),
            (
                r#"{"frame":"Completed","schema_version":1,"outcome":{"Refused":"CallDenied"}}"#,
                completed(JobOutcomeWire::Refused(JobFailureWire::CallDenied)),
            ),
            (
                r#"{"frame":"Completed","schema_version":1,"outcome":{"Refused":"CallUnavailable"}}"#,
                completed(JobOutcomeWire::Refused(JobFailureWire::CallUnavailable)),
            ),
            (
                r#"{"frame":"Progress","schema_version":2,"job":"PrivateQuestion","stage":"ModelWait","elapsed_s":2}"#,
                ProgressFrameWire::Progress {
                    schema_version: 2,
                    job: JobKindWire::PrivateQuestion,
                    stage: ProgressStageWire::ModelWait,
                    elapsed_s: 2,
                },
            ),
        ] {
            let mut bytes = PROGRESS_MAGIC.to_vec();
            bytes.extend_from_slice(&u32::try_from(json.len()).expect("fits").to_be_bytes());
            bytes.extend_from_slice(json.as_bytes());
            assert_eq!(decode_chunks(&[&bytes]), Ok(vec![expected]), "{json}");
        }
    }

    #[test]
    fn every_job_lists_its_stages_in_order() {
        for &job in JOBS {
            let expected: &[ProgressStageWire] = match job {
                JobKindWire::PrivateQuestion
                | JobKindWire::ShareSummary
                | JobKindWire::BreadthDepthCheck
                | JobKindWire::WordingClarification
                | JobKindWire::ClaimDraftProposal
                | JobKindWire::AutomaticQuestions
                | JobKindWire::AutomaticAnswerReview
                | JobKindWire::AutomaticContextCheck => &[
                    ProgressStageWire::ContextAssembly,
                    ProgressStageWire::ModelWait,
                    ProgressStageWire::Recording,
                ],
            };
            assert_eq!(stages_of(job), expected);
            assert!(!stages_of(job).contains(&ProgressStageWire::Unknown));
        }
    }
}
