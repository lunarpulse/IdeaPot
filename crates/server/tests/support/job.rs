// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Reads the progress stream every AI job's server function answers with
//! (14.1, 14.2).

use dioxus::fullstack::ByteStream;
use ideapot_wire::{
    encode_frame, AiSessionWire, JobFailureWire, JobOutcomeWire, ProgressDecoder,
    ProgressFrameWire, ProgressStageWire, PROGRESS_MAGIC,
};

/// The whole response body, read to the end of the stream.
pub async fn body(mut stream: ByteStream) -> Vec<u8> {
    let mut body = Vec::new();
    while let Some(chunk) = stream.next().await {
        body.extend_from_slice(&chunk.expect("an unbroken stream"));
    }
    body
}

/// The frames of a progress stream body: the magic first, then whole
/// frames and nothing else, exactly one `Completed` and that one last.
pub fn frames(body: &[u8]) -> Vec<ProgressFrameWire> {
    assert!(body.starts_with(&PROGRESS_MAGIC), "a progress stream");
    let frames = ProgressDecoder::new()
        .push(body)
        .expect("well-formed frames");
    let framed: usize = frames
        .iter()
        .map(|frame| encode_frame(frame).expect("frame").len())
        .sum();
    assert_eq!(
        PROGRESS_MAGIC.len() + framed,
        body.len(),
        "no bytes besides the frames"
    );
    let completed = frames
        .iter()
        .filter(|frame| matches!(frame, ProgressFrameWire::Completed { .. }))
        .count();
    assert_eq!(completed, 1, "exactly one outcome: {frames:?}");
    assert!(
        matches!(frames.last(), Some(ProgressFrameWire::Completed { .. })),
        "the outcome comes last: {frames:?}"
    );
    frames
}

/// What a job's whole response says: the session holding its recorded
/// result, or its refusal code with the stages it entered before it.
pub fn settled(body: &[u8]) -> Result<AiSessionWire, (Vec<ProgressStageWire>, JobFailureWire)> {
    let mut frames = frames(body);
    let outcome = frames.pop();
    let stages = frames
        .into_iter()
        .filter_map(|frame| match frame {
            ProgressFrameWire::Progress { stage, .. } => Some(stage),
            _ => None,
        })
        .collect();
    match outcome {
        Some(ProgressFrameWire::Completed {
            outcome: JobOutcomeWire::Answered { session },
            ..
        }) => Ok(session),
        Some(ProgressFrameWire::Completed {
            outcome: JobOutcomeWire::Refused(code),
            ..
        }) => Err((stages, code)),
        other => panic!("no outcome: {other:?}"),
    }
}

/// The session of an answered job.
pub async fn answered(stream: ByteStream) -> AiSessionWire {
    settled(&body(stream).await)
        .unwrap_or_else(|refused| panic!("the job was not answered: {refused:?}"))
}
