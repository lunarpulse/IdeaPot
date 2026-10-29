// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Private, version-pinned understanding records, independent of personal stance.
use crate::topic::ContentRef;
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AlignmentOutcome {
    Aligned,
    Held,
}

impl CanonicalEncode for AlignmentOutcome {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Aligned => "Aligned",
            Self::Held => "Held",
        });
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyQuestionAnswer {
    pub question_id: Uuid,
    pub answer: Option<ContentRef>,
    pub meaning_unclear: bool,
}

impl CanonicalEncode for KeyQuestionAnswer {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("answer", &self.answer);
        enc.field("meaning_unclear", &self.meaning_unclear);
        enc.field("question_id", &self.question_id);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordAlignment {
    pub alignment_id: Uuid,
    pub topic_id: Uuid,
    pub member: Uuid,
    pub topic_version: u64,
    pub answers: Vec<KeyQuestionAnswer>,
    pub reason: ContentRef,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlignmentRecorded {
    pub schema_version: u32,
    pub alignment_id: Uuid,
    pub topic_id: Uuid,
    pub member: Uuid,
    pub topic_version: u64,
    pub answers: Vec<KeyQuestionAnswer>,
    pub reason: ContentRef,
    pub outcome: AlignmentOutcome,
}

impl CanonicalEncode for AlignmentRecorded {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("alignment_id", &self.alignment_id);
        enc.field("answers", &self.answers);
        enc.field("member", &self.member);
        enc.field("outcome", &self.outcome);
        enc.field("reason", &self.reason);
        enc.field("schema_version", &self.schema_version);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AlignmentState {
    pub alignment: Option<AlignmentRecorded>,
    pub invalidated: Option<AlignmentInvalidated>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlignmentError {
    NoKeyQuestions,
    UnknownQuestion,
    DuplicateAnswer,
    AlreadyRecorded,
    InvalidContentReference,
    NotRecorded,
    TargetMismatch,
    AlreadyInvalidated,
    InvalidVersion,
}

impl core::fmt::Display for AlignmentError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::NoKeyQuestions => "at least one key question is required",
            Self::UnknownQuestion => "answer refers to an unknown key question",
            Self::DuplicateAnswer => "key question answered more than once",
            Self::AlreadyRecorded => "alignment already recorded",
            Self::NotRecorded => "alignment not recorded",
            Self::TargetMismatch => "alignment target does not match",
            Self::AlreadyInvalidated => "alignment already invalidated",
            Self::InvalidVersion => {
                "invalidation requires the next topic version and a revised material"
            }
            Self::InvalidContentReference => {
                "answer and reason references require a positive version"
            }
        })
    }
}
impl std::error::Error for AlignmentError {}

/// Every posed question is required. Missing answers remain explicit, in posed
/// order; neither another record nor a stance participates in the outcome.
pub fn decide_record_alignment(
    questions_in_posed_order: &[Uuid],
    state: &AlignmentState,
    command: RecordAlignment,
) -> Result<AlignmentRecorded, AlignmentError> {
    if state.alignment.is_some() {
        return Err(AlignmentError::AlreadyRecorded);
    }
    if questions_in_posed_order.is_empty() {
        return Err(AlignmentError::NoKeyQuestions);
    }
    if command.reason.version == 0
        || command
            .answers
            .iter()
            .any(|answer| answer.answer.as_ref().is_some_and(|r| r.version == 0))
    {
        return Err(AlignmentError::InvalidContentReference);
    }
    let mut submitted = BTreeMap::new();
    for answer in command.answers {
        if !questions_in_posed_order.contains(&answer.question_id) {
            return Err(AlignmentError::UnknownQuestion);
        }
        if submitted.insert(answer.question_id, answer).is_some() {
            return Err(AlignmentError::DuplicateAnswer);
        }
    }
    let answers: Vec<_> = questions_in_posed_order
        .iter()
        .map(|question_id| {
            submitted.remove(question_id).unwrap_or(KeyQuestionAnswer {
                question_id: *question_id,
                answer: None,
                meaning_unclear: false,
            })
        })
        .collect();
    let outcome = if answers
        .iter()
        .all(|answer| answer.answer.is_some() && !answer.meaning_unclear)
    {
        AlignmentOutcome::Aligned
    } else {
        AlignmentOutcome::Held
    };
    Ok(AlignmentRecorded {
        schema_version: 1,
        alignment_id: command.alignment_id,
        topic_id: command.topic_id,
        member: command.member,
        topic_version: command.topic_version,
        answers,
        reason: command.reason,
        outcome,
    })
}

pub fn evolve(state: &mut AlignmentState, event: &crate::DomainEvent) {
    match event {
        crate::DomainEvent::AlignmentRecorded(alignment) => {
            state.alignment = Some(alignment.clone());
        }
        crate::DomainEvent::AlignmentInvalidated(invalidation)
            if state.alignment.as_ref().is_some_and(|a| {
                a.alignment_id == invalidation.alignment_id && a.topic_id == invalidation.topic_id
            }) =>
        {
            state.invalidated = Some(invalidation.clone());
        }
        _ => {}
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlignmentInvalidated {
    pub schema_version: u32,
    pub alignment_id: Uuid,
    pub topic_id: Uuid,
    pub member: Uuid,
    pub topic_version: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material_version: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<crate::cause::ChangeCause>,
}

impl CanonicalEncode for AlignmentInvalidated {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("alignment_id", &self.alignment_id);
        enc.field("cause", &self.cause);
        enc.field("material_id", &self.material_id);
        enc.field("material_version", &self.material_version);
        enc.field("member", &self.member);
        enc.field("schema_version", &self.schema_version);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidateAlignment {
    pub alignment_id: Uuid,
    pub topic_id: Uuid,
    pub member: Uuid,
    pub topic_version: u64,
    pub material_id: Option<Uuid>,
    pub material_version: Option<u64>,
    pub cause: Option<crate::cause::ChangeCause>,
}

pub fn decide_invalidate_alignment(
    state: &AlignmentState,
    command: InvalidateAlignment,
) -> Result<AlignmentInvalidated, AlignmentError> {
    let alignment = state
        .alignment
        .as_ref()
        .ok_or(AlignmentError::NotRecorded)?;
    if alignment.alignment_id != command.alignment_id
        || alignment.topic_id != command.topic_id
        || alignment.member != command.member
    {
        return Err(AlignmentError::TargetMismatch);
    }
    if state.invalidated.is_some() {
        return Err(AlignmentError::AlreadyInvalidated);
    }
    if alignment.topic_version.checked_add(1) != Some(command.topic_version)
        || !crate::cause::valid_material_change(
            command.material_id,
            command.material_version,
            command.cause.as_ref(),
        )
    {
        return Err(AlignmentError::InvalidVersion);
    }
    Ok(AlignmentInvalidated {
        schema_version: 1,
        alignment_id: command.alignment_id,
        topic_id: command.topic_id,
        member: command.member,
        topic_version: command.topic_version,
        material_id: command.material_id,
        material_version: command.material_version,
        cause: command.cause,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command() -> RecordAlignment {
        RecordAlignment {
            alignment_id: Uuid::from_u128(1),
            topic_id: Uuid::from_u128(2),
            member: Uuid::from_u128(3),
            topic_version: 5,
            answers: vec![],
            reason: ContentRef {
                content_id: Uuid::from_u128(4),
                version: 1,
            },
        }
    }

    fn answer(question_id: Uuid, meaning_unclear: bool) -> KeyQuestionAnswer {
        KeyQuestionAnswer {
            question_id,
            answer: Some(command().reason),
            meaning_unclear,
        }
    }

    #[test]
    fn complete_answers_align_and_normalize_to_posed_order() -> Result<(), AlignmentError> {
        let questions = [Uuid::from_u128(8), Uuid::from_u128(6)];
        let mut command = command();
        command.answers = vec![answer(questions[1], false), answer(questions[0], false)];
        let event =
            decide_record_alignment(&questions, &AlignmentState::default(), command.clone())?;
        assert_eq!(event.outcome, AlignmentOutcome::Aligned);
        assert_eq!(event.answers[0].question_id, questions[0]);
        assert_eq!(event.answers[1].question_id, questions[1]);
        assert_eq!(event.topic_version, 5);
        assert_eq!(event.member, command.member);
        assert_eq!(event.reason, command.reason);
        assert_eq!(event.schema_version, 1);
        Ok(())
    }

    #[test]
    fn missing_empty_or_unclear_answers_hold() -> Result<(), AlignmentError> {
        let questions = [Uuid::from_u128(8), Uuid::from_u128(6)];
        for submitted in [
            vec![],
            vec![answer(questions[0], false)],
            vec![answer(questions[0], false), answer(questions[1], true)],
            vec![answer(questions[0], true), answer(questions[1], true)],
            vec![
                answer(questions[0], false),
                KeyQuestionAnswer {
                    question_id: questions[1],
                    answer: None,
                    meaning_unclear: true,
                },
            ],
        ] {
            let mut command = command();
            command.answers = submitted;
            let event = decide_record_alignment(&questions, &AlignmentState::default(), command)?;
            assert_eq!(event.outcome, AlignmentOutcome::Held);
            assert_eq!(event.answers.len(), 2);
            assert_eq!(event.answers[0].question_id, questions[0]);
            assert_eq!(event.answers[1].question_id, questions[1]);
        }
        let event = decide_record_alignment(&questions, &AlignmentState::default(), command())?;
        assert!(event.answers.iter().all(|a| a.answer.is_none()));
        Ok(())
    }

    #[test]
    fn rejects_no_questions_unknown_duplicate_and_invalid_references() {
        let question = Uuid::from_u128(8);
        let state = AlignmentState::default();
        assert_eq!(
            decide_record_alignment(&[], &state, command()),
            Err(AlignmentError::NoKeyQuestions)
        );
        let mut invalid = command();
        invalid.answers = vec![answer(Uuid::from_u128(9), false)];
        assert_eq!(
            decide_record_alignment(&[question], &state, invalid),
            Err(AlignmentError::UnknownQuestion)
        );
        let mut invalid = command();
        invalid.answers = vec![answer(question, false), answer(question, true)];
        assert_eq!(
            decide_record_alignment(&[question], &state, invalid),
            Err(AlignmentError::DuplicateAnswer)
        );
        let mut invalid = command();
        invalid.reason.version = 0;
        assert_eq!(
            decide_record_alignment(&[question], &state, invalid),
            Err(AlignmentError::InvalidContentReference)
        );
        let mut invalid = command();
        let mut invalid_answer = answer(question, false);
        invalid_answer.answer = Some(ContentRef {
            content_id: question,
            version: 0,
        });
        invalid.answers = vec![invalid_answer];
        assert_eq!(
            decide_record_alignment(&[question], &state, invalid),
            Err(AlignmentError::InvalidContentReference)
        );
    }

    #[test]
    fn fold_retains_pinned_record_and_rejects_second_record() -> Result<(), AlignmentError> {
        let question = Uuid::from_u128(8);
        let event = decide_record_alignment(&[question], &AlignmentState::default(), command())?;
        let mut state = AlignmentState::default();
        evolve(
            &mut state,
            &crate::DomainEvent::AlignmentRecorded(event.clone()),
        );
        assert_eq!(state.alignment, Some(event));
        assert_eq!(
            decide_record_alignment(&[question], &state, command()),
            Err(AlignmentError::AlreadyRecorded)
        );
        Ok(())
    }

    #[test]
    fn alignment_and_stance_folds_are_independent_and_preserve_old_context(
    ) -> Result<(), Box<dyn std::error::Error>> {
        use crate::stance::{
            decide_record_stance, evolve as evolve_stance, RecordStance, StanceAudience,
            StancePosition, StanceState,
        };
        use crate::topic::{evolve_workbench, TopicKeyQuestionPosed, TopicWorkbenchState};
        use crate::DomainEvent;

        let question = Uuid::from_u128(8);
        let mut command = command();
        command.answers = vec![answer(question, false)];
        let aligned =
            decide_record_alignment(&[question], &AlignmentState::default(), command.clone())?;
        let alignment_event = DomainEvent::AlignmentRecorded(aligned.clone());
        let mut alignment = AlignmentState::default();
        let mut stance = StanceState::default();
        evolve(&mut alignment, &alignment_event);
        evolve_stance(&mut stance, &alignment_event);
        assert_eq!(stance, StanceState::default());

        let opposed = decide_record_stance(
            &stance,
            RecordStance {
                stance_id: Uuid::from_u128(9),
                topic_id: command.topic_id,
                member: command.member,
                topic_version: command.topic_version,
                position: StancePosition::Oppose,
                reason: command.reason.clone(),
                audience: StanceAudience::TopicMembers,
            },
        )?;
        let stance_event = DomainEvent::StanceRecorded(opposed.clone());
        evolve(&mut alignment, &stance_event);
        evolve_stance(&mut stance, &stance_event);
        assert_eq!(alignment.alignment, Some(aligned.clone()));
        assert_eq!(stance.stance, Some(opposed.clone()));
        evolve_stance(&mut stance, &alignment_event);
        assert_eq!(stance.stance, Some(opposed));

        let mut topic = TopicWorkbenchState {
            topic_id: Some(command.topic_id),
            key_questions: vec![question],
            ..Default::default()
        };
        let new_question = DomainEvent::TopicKeyQuestionPosed(TopicKeyQuestionPosed {
            schema_version: 1,
            topic_id: command.topic_id,
            question_id: Uuid::from_u128(10),
            question: command.reason.clone(),
            posed_by: command.member,
        });
        evolve_workbench(&mut topic, &new_question);
        evolve(&mut alignment, &new_question);
        assert_eq!(alignment.alignment, Some(aligned));
        assert_eq!(topic.key_questions.len(), 2);
        command.alignment_id = Uuid::from_u128(11);
        command.topic_version += 1;
        let fresh =
            decide_record_alignment(&topic.key_questions, &AlignmentState::default(), command)?;
        assert_eq!(fresh.outcome, AlignmentOutcome::Held);
        assert_eq!(fresh.topic_version, 6);
        Ok(())
    }
}
