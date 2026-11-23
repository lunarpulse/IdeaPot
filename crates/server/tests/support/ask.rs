// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Reads the progress stream `ask_topic_ai` answers with (14.1).

use dioxus::fullstack::ByteStream;
use ideapot_wire::{
    encode_frame, AiSessionWire, JobOutcomeWire, ProgressDecoder, ProgressFrameWire, PROGRESS_MAGIC,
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

/// The session of an answered question.
pub async fn answered(stream: ByteStream) -> AiSessionWire {
    match frames(&body(stream).await).pop() {
        Some(ProgressFrameWire::Completed {
            outcome: JobOutcomeWire::Answered { session },
            ..
        }) => session,
        other => panic!("the question was not answered: {other:?}"),
    }
}
