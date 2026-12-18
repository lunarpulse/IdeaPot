// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The stored receipt of a private question or a share summary.
//!
//! A receipt keeps what identifies the command (session, topic, remaining
//! budget, facilitation mode, cursor) and the reference of the output it
//! committed, never the text of the answer: the text lives in the content
//! table alone, so deleting what an answer was made from removes it from every
//! stored column. A receipt of an earlier release holds the answer inline
//! (`answer`) and has no `output`; [`holds_answer_body`] finds those,
//! [`committed_output`] attributes one to the output its commit recorded, and
//! [`into_reference`] rewrites it into the form a fresh command writes.

use serde::{Deserialize, Serialize};

use crate::{AiSessionEvent, ContentRef, DomainEvent, ModelAnswer, Uuid};

/// The command types whose receipts have this shape.
pub const ANSWER_COMMANDS: [&str; 2] = ["AskQuestion", "ComposeSummary"];

/// Whether `command_type` names a command whose receipt is an
/// [`AnswerReceipt`].
pub fn is_answer_command(command_type: &str) -> bool {
    ANSWER_COMMANDS.contains(&command_type)
}

/// The stored bytes of an answering command's receipt. A new receipt has
/// `output` and no `answer`; `answer` is read from receipts of an earlier
/// release and is never written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnswerReceipt {
    pub session_id: Uuid,
    pub topic_id: Uuid,
    pub remaining: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<ModelAnswer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<ContentRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facilitation_mode: Option<String>,
    pub cursor: String,
}

/// Whether the receipt holds the answer inline: an `answer` object and no
/// `output`. A receipt with `answer: null`, without `answer`, or that already
/// names its output holds none. An `answer` that is not an object is an error.
pub fn holds_answer_body(bytes: &[u8]) -> Result<bool, serde_json::Error> {
    /// Only what the question needs: whether `answer` is an object and
    /// whether `output` is set. Anything else in the receipt is not read.
    #[derive(Deserialize)]
    struct Shape {
        #[serde(default)]
        answer: Option<std::collections::BTreeMap<String, serde::de::IgnoredAny>>,
        #[serde(default)]
        output: Option<serde::de::IgnoredAny>,
    }
    let shape: Shape = serde_json::from_slice(bytes)?;
    Ok(shape.answer.is_some() && shape.output.is_none())
}

/// The receipt rewritten into the reference-only form: `answer` dropped,
/// `output` set, every other field kept. The bytes are what a fresh command
/// writes for the same fields.
pub fn into_reference(bytes: &[u8], output: &ContentRef) -> Result<Vec<u8>, serde_json::Error> {
    let mut receipt: AnswerReceipt = serde_json::from_slice(bytes)?;
    receipt.answer = None;
    receipt.output = Some(output.clone());
    serde_json::to_vec(&receipt)
}

/// The output the events of one commit recorded: the `QuestionAnswered`
/// answer or the `SummaryComposed` output. `None` unless there is exactly one
/// such event.
pub fn committed_output<'a>(events: impl Iterator<Item = &'a DomainEvent>) -> Option<ContentRef> {
    let mut found: Option<ContentRef> = None;
    for event in events {
        let output = match event {
            DomainEvent::AiSession(AiSessionEvent::QuestionAnswered { answer, .. }) => answer,
            DomainEvent::AiSession(AiSessionEvent::SummaryComposed { output, .. }) => output,
            _ => continue,
        };
        if found.replace(output.clone()).is_some() {
            return None;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference(content: u128) -> ContentRef {
        ContentRef {
            content_id: Uuid::from_u128(content),
            version: 1,
        }
    }

    fn answer() -> ModelAnswer {
        let mut answer = ModelAnswer::withheld();
        answer.stale.clear();
        answer.evidence = vec!["the finding".into()];
        answer
    }

    fn legacy(mode: Option<&str>) -> Vec<u8> {
        let mut receipt = serde_json::json!({
            "session_id": Uuid::from_u128(1),
            "topic_id": Uuid::from_u128(2),
            "remaining": 7,
            "answer": answer(),
            "cursor": "cursor-token",
        });
        if let Some(mode) = mode {
            receipt["facilitation_mode"] = serde_json::json!(mode);
        }
        serde_json::to_vec(&receipt).expect("encode legacy receipt")
    }

    fn answered(output: u128) -> DomainEvent {
        DomainEvent::AiSession(AiSessionEvent::QuestionAnswered {
            session_id: Uuid::from_u128(1),
            owner_id: Uuid::from_u128(3),
            question: reference(90),
            answer: reference(output),
        })
    }

    fn composed(output: u128) -> DomainEvent {
        DomainEvent::AiSession(AiSessionEvent::SummaryComposed {
            session_id: Uuid::from_u128(1),
            owner_id: Uuid::from_u128(3),
            summary_id: Uuid::from_u128(output),
            turns: Vec::new(),
            materials: Vec::new(),
            output: reference(output),
        })
    }

    fn other() -> DomainEvent {
        DomainEvent::AiSession(AiSessionEvent::QuestionBudgetDebited {
            session_id: Uuid::from_u128(1),
            used: 1,
        })
    }

    #[test]
    fn a_legacy_receipt_parses_with_its_answer_and_without_an_output() {
        let receipt: AnswerReceipt =
            serde_json::from_slice(&legacy(Some("socratic"))).expect("legacy receipt");
        assert_eq!(receipt.answer, Some(answer()));
        assert_eq!(receipt.output, None);
        assert_eq!(receipt.remaining, 7);
        assert_eq!(receipt.facilitation_mode.as_deref(), Some("socratic"));
        assert_eq!(receipt.cursor, "cursor-token");
    }

    #[test]
    fn into_reference_keeps_every_field_but_the_answer_and_is_stable() {
        let output = reference(40);
        let converted = into_reference(&legacy(Some("socratic")), &output).expect("convert");
        let receipt: AnswerReceipt = serde_json::from_slice(&converted).expect("converted");
        assert_eq!(receipt.answer, None);
        assert_eq!(receipt.output, Some(output.clone()));
        assert_eq!(
            (
                receipt.session_id,
                receipt.topic_id,
                receipt.remaining,
                receipt.facilitation_mode.as_deref(),
                receipt.cursor.as_str()
            ),
            (
                Uuid::from_u128(1),
                Uuid::from_u128(2),
                7,
                Some("socratic"),
                "cursor-token"
            )
        );
        assert!(!String::from_utf8_lossy(&converted).contains("the finding"));
        // What a fresh command writes for the same fields.
        assert_eq!(
            converted,
            serde_json::to_vec(&AnswerReceipt {
                session_id: Uuid::from_u128(1),
                topic_id: Uuid::from_u128(2),
                remaining: 7,
                answer: None,
                output: Some(output.clone()),
                facilitation_mode: Some("socratic".into()),
                cursor: "cursor-token".into(),
            })
            .expect("encode")
        );
        // Converting again changes nothing, and the result holds no body.
        assert_eq!(
            into_reference(&converted, &output).expect("convert again"),
            converted
        );
        assert_eq!(holds_answer_body(&converted).ok(), Some(false));
    }

    #[test]
    fn holds_answer_body_is_true_only_for_an_inline_answer_without_an_output() {
        assert_eq!(holds_answer_body(&legacy(None)).ok(), Some(true));
        let reference_only = into_reference(&legacy(None), &reference(40)).expect("convert");
        assert_eq!(holds_answer_body(&reference_only).ok(), Some(false));
        for bytes in [
            br#"{"session_id":"x","answer":null,"cursor":""}"#.as_slice(),
            br#"{"session_id":"x","cursor":""}"#.as_slice(),
            br#"{"answer":{"evidence":[]},"output":{"content_id":"x","version":1}}"#.as_slice(),
        ] {
            assert_eq!(
                holds_answer_body(bytes).ok(),
                Some(false),
                "{}",
                String::from_utf8_lossy(bytes)
            );
        }
        assert!(holds_answer_body(b"not json").is_err());
        // An answer that is no object is not a shape any release wrote: it is
        // refused rather than read as "no body".
        assert!(holds_answer_body(br#"{"answer":"text"}"#).is_err());
    }

    #[test]
    fn committed_output_is_the_one_question_or_summary_output() {
        assert_eq!(committed_output([other()].iter()), None);
        assert_eq!(committed_output(std::iter::empty()), None);
        assert_eq!(
            committed_output([answered(10), other()].iter()),
            Some(reference(10))
        );
        assert_eq!(
            committed_output([other(), composed(11)].iter()),
            Some(reference(11))
        );
        assert_eq!(committed_output([answered(10), composed(11)].iter()), None);
        assert_eq!(committed_output([answered(10), answered(12)].iter()), None);
    }
}
