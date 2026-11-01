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

/// The member's own mark on one AI-proposed possible misunderstanding. There
/// is no default: only an explicit mark resolves the point, and disagreement
/// resolves it exactly as understanding does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MisunderstandingMark {
    Unmarked,
    Understood,
    Disagree,
}

impl CanonicalEncode for MisunderstandingMark {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Unmarked => "Unmarked",
            Self::Understood => "Understood",
            Self::Disagree => "Disagree",
        });
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkedMisunderstanding {
    pub misunderstanding: ContentRef,
    pub mark: MisunderstandingMark,
}

impl CanonicalEncode for MarkedMisunderstanding {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("mark", &self.mark);
        enc.field("misunderstanding", &self.misunderstanding);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonalKeyQuestionAnswer {
    pub question_id: Uuid,
    pub question: ContentRef,
    pub answer: Option<ContentRef>,
    pub misunderstandings: Vec<MarkedMisunderstanding>,
}

impl CanonicalEncode for PersonalKeyQuestionAnswer {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("answer", &self.answer);
        enc.field("misunderstandings", &self.misunderstandings);
        enc.field("question", &self.question);
        enc.field("question_id", &self.question_id);
        enc.finish_map();
    }
}

/// The member's private answers inside their own understanding check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonalKeyQuestions {
    pub session_id: Uuid,
    pub set_id: Uuid,
    pub answers: Vec<PersonalKeyQuestionAnswer>,
}

impl CanonicalEncode for PersonalKeyQuestions {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("answers", &self.answers);
        enc.field("session_id", &self.session_id);
        enc.field("set_id", &self.set_id);
        enc.finish_map();
    }
}

/// One required question of the member's current private set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonalKeyQuestionFacts {
    pub question_id: Uuid,
    pub question: ContentRef,
    pub misunderstandings: Vec<ContentRef>,
}

/// The member's current private set, as the alignment decision needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonalKeyQuestionSet {
    pub session_id: Uuid,
    pub set_id: Uuid,
    pub questions: Vec<PersonalKeyQuestionFacts>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonalAnswer {
    pub question_id: Uuid,
    pub answer: Option<ContentRef>,
    pub marks: Vec<MisunderstandingMark>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonalAnswers {
    pub set_id: Uuid,
    pub answers: Vec<PersonalAnswer>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordAlignment {
    pub alignment_id: Uuid,
    pub topic_id: Uuid,
    pub member: Uuid,
    pub topic_version: u64,
    pub answers: Vec<KeyQuestionAnswer>,
    pub reason: ContentRef,
    pub personal: Option<PersonalAnswers>,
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
    /// Present only when the member had a current private key-question set;
    /// omitted from canonical and stored JSON otherwise so existing bytes are
    /// unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub personal: Option<PersonalKeyQuestions>,
}

impl CanonicalEncode for AlignmentRecorded {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("alignment_id", &self.alignment_id);
        enc.field("answers", &self.answers);
        enc.field("member", &self.member);
        enc.field("outcome", &self.outcome);
        enc.field("personal", &self.personal);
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
    PersonalSetMismatch,
    InvalidMarks,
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
            Self::PersonalSetMismatch => "private key question set does not match",
            Self::InvalidMarks => "marks do not match the possible misunderstandings",
        })
    }
}
impl std::error::Error for AlignmentError {}

/// Every posed question is required. Missing answers remain explicit, in posed
/// order; neither another record nor a stance participates in the outcome.
/// A member's current private set adds its own required questions: each must
/// be answered and each possible misunderstanding explicitly marked, where a
/// disagreement mark resolves the point like an understood mark does.
pub fn decide_record_alignment(
    questions_in_posed_order: &[Uuid],
    personal_set: Option<&PersonalKeyQuestionSet>,
    state: &AlignmentState,
    command: RecordAlignment,
) -> Result<AlignmentRecorded, AlignmentError> {
    if state.alignment.is_some() {
        return Err(AlignmentError::AlreadyRecorded);
    }
    match (personal_set, &command.personal) {
        (None, None) => {}
        (Some(set), Some(personal)) if set.set_id == personal.set_id => {}
        _ => return Err(AlignmentError::PersonalSetMismatch),
    }
    if questions_in_posed_order.is_empty() && personal_set.is_none() {
        return Err(AlignmentError::NoKeyQuestions);
    }
    if command.reason.version == 0
        || command
            .answers
            .iter()
            .any(|answer| answer.answer.as_ref().is_some_and(|r| r.version == 0))
        || command.personal.as_ref().is_some_and(|personal| {
            personal
                .answers
                .iter()
                .any(|answer| answer.answer.as_ref().is_some_and(|r| r.version == 0))
        })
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
    let personal = match (personal_set, command.personal) {
        (Some(set), Some(personal)) => Some(decide_personal(set, personal)?),
        _ => None,
    };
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
    let personal_resolved = personal.as_ref().is_none_or(|personal| {
        personal.answers.iter().all(|answer| {
            answer.answer.is_some()
                && answer
                    .misunderstandings
                    .iter()
                    .all(|marked| marked.mark != MisunderstandingMark::Unmarked)
        })
    });
    let outcome = if personal_resolved
        && answers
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
        personal,
    })
}

/// Normalize the submitted private answers to the set's order; unanswered
/// questions stay explicit with every point unmarked.
fn decide_personal(
    set: &PersonalKeyQuestionSet,
    personal: PersonalAnswers,
) -> Result<PersonalKeyQuestions, AlignmentError> {
    let mut submitted = BTreeMap::new();
    for answer in personal.answers {
        let Some(facts) = set
            .questions
            .iter()
            .find(|facts| facts.question_id == answer.question_id)
        else {
            return Err(AlignmentError::UnknownQuestion);
        };
        if answer.marks.len() != facts.misunderstandings.len() {
            return Err(AlignmentError::InvalidMarks);
        }
        if submitted.insert(answer.question_id, answer).is_some() {
            return Err(AlignmentError::DuplicateAnswer);
        }
    }
    let answers = set
        .questions
        .iter()
        .map(|facts| {
            let (answer, marks) = match submitted.remove(&facts.question_id) {
                Some(submitted) => (submitted.answer, submitted.marks),
                None => (
                    None,
                    vec![MisunderstandingMark::Unmarked; facts.misunderstandings.len()],
                ),
            };
            PersonalKeyQuestionAnswer {
                question_id: facts.question_id,
                question: facts.question.clone(),
                answer,
                misunderstandings: facts
                    .misunderstandings
                    .iter()
                    .zip(marks)
                    .map(|(misunderstanding, mark)| MarkedMisunderstanding {
                        misunderstanding: misunderstanding.clone(),
                        mark,
                    })
                    .collect(),
            }
        })
        .collect();
    Ok(PersonalKeyQuestions {
        session_id: set.session_id,
        set_id: set.set_id,
        answers,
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
        || !crate::cause::valid_context_change(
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
            personal: None,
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
        let event = decide_record_alignment(
            &questions,
            None,
            &AlignmentState::default(),
            command.clone(),
        )?;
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
            let event =
                decide_record_alignment(&questions, None, &AlignmentState::default(), command)?;
            assert_eq!(event.outcome, AlignmentOutcome::Held);
            assert_eq!(event.answers.len(), 2);
            assert_eq!(event.answers[0].question_id, questions[0]);
            assert_eq!(event.answers[1].question_id, questions[1]);
        }
        let event =
            decide_record_alignment(&questions, None, &AlignmentState::default(), command())?;
        assert!(event.answers.iter().all(|a| a.answer.is_none()));
        Ok(())
    }

    #[test]
    fn rejects_no_questions_unknown_duplicate_and_invalid_references() {
        let question = Uuid::from_u128(8);
        let state = AlignmentState::default();
        assert_eq!(
            decide_record_alignment(&[], None, &state, command()),
            Err(AlignmentError::NoKeyQuestions)
        );
        let mut invalid = command();
        invalid.answers = vec![answer(Uuid::from_u128(9), false)];
        assert_eq!(
            decide_record_alignment(&[question], None, &state, invalid),
            Err(AlignmentError::UnknownQuestion)
        );
        let mut invalid = command();
        invalid.answers = vec![answer(question, false), answer(question, true)];
        assert_eq!(
            decide_record_alignment(&[question], None, &state, invalid),
            Err(AlignmentError::DuplicateAnswer)
        );
        let mut invalid = command();
        invalid.reason.version = 0;
        assert_eq!(
            decide_record_alignment(&[question], None, &state, invalid),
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
            decide_record_alignment(&[question], None, &state, invalid),
            Err(AlignmentError::InvalidContentReference)
        );
    }

    #[test]
    fn fold_retains_pinned_record_and_rejects_second_record() -> Result<(), AlignmentError> {
        let question = Uuid::from_u128(8);
        let event =
            decide_record_alignment(&[question], None, &AlignmentState::default(), command())?;
        let mut state = AlignmentState::default();
        evolve(
            &mut state,
            &crate::DomainEvent::AlignmentRecorded(event.clone()),
        );
        assert_eq!(state.alignment, Some(event));
        assert_eq!(
            decide_record_alignment(&[question], None, &state, command()),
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
        let aligned = decide_record_alignment(
            &[question],
            None,
            &AlignmentState::default(),
            command.clone(),
        )?;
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
        let fresh = decide_record_alignment(
            &topic.key_questions,
            None,
            &AlignmentState::default(),
            command,
        )?;
        assert_eq!(fresh.outcome, AlignmentOutcome::Held);
        assert_eq!(fresh.topic_version, 6);
        Ok(())
    }
    fn rf(id: u128) -> ContentRef {
        ContentRef {
            content_id: Uuid::from_u128(id),
            version: 1,
        }
    }

    /// Q1 has two possible misunderstandings, Q2 has one.
    fn personal_set() -> PersonalKeyQuestionSet {
        PersonalKeyQuestionSet {
            session_id: Uuid::from_u128(50),
            set_id: Uuid::from_u128(51),
            questions: vec![
                PersonalKeyQuestionFacts {
                    question_id: Uuid::from_u128(60),
                    question: rf(61),
                    misunderstandings: vec![rf(62), rf(63)],
                },
                PersonalKeyQuestionFacts {
                    question_id: Uuid::from_u128(70),
                    question: rf(71),
                    misunderstandings: vec![rf(72)],
                },
            ],
        }
    }

    fn personal_answer(
        question: u128,
        answered: bool,
        marks: Vec<MisunderstandingMark>,
    ) -> PersonalAnswer {
        PersonalAnswer {
            question_id: Uuid::from_u128(question),
            answer: answered.then(|| rf(question + 1000)),
            marks,
        }
    }

    fn with_personal(answers: Vec<PersonalAnswer>) -> RecordAlignment {
        let mut command = command();
        command.personal = Some(PersonalAnswers {
            set_id: Uuid::from_u128(51),
            answers,
        });
        command
    }

    fn decide_personal_case(
        topic_questions: &[Uuid],
        topic_answers: Vec<KeyQuestionAnswer>,
        answers: Vec<PersonalAnswer>,
    ) -> Result<AlignmentRecorded, AlignmentError> {
        let mut command = with_personal(answers);
        command.answers = topic_answers;
        decide_record_alignment(
            topic_questions,
            Some(&personal_set()),
            &AlignmentState::default(),
            command,
        )
    }

    use MisunderstandingMark::{Disagree, Understood, Unmarked};

    #[test]
    fn every_personal_question_answered_and_every_point_marked_aligns() -> Result<(), AlignmentError>
    {
        let event = decide_personal_case(
            &[],
            vec![],
            vec![
                personal_answer(70, true, vec![Understood]),
                personal_answer(60, true, vec![Understood, Understood]),
            ],
        )?;
        assert_eq!(event.outcome, AlignmentOutcome::Aligned);
        let personal = event.personal.ok_or(AlignmentError::NotRecorded)?;
        assert_eq!(personal.session_id, Uuid::from_u128(50));
        assert_eq!(personal.set_id, Uuid::from_u128(51));
        // Normalized to the set's order with the set's own references.
        assert_eq!(personal.answers[0].question_id, Uuid::from_u128(60));
        assert_eq!(personal.answers[0].question, rf(61));
        assert_eq!(
            personal.answers[0].misunderstandings[1].misunderstanding,
            rf(63)
        );
        assert_eq!(personal.answers[1].question_id, Uuid::from_u128(70));
        Ok(())
    }

    #[test]
    fn disagreement_resolves_a_point_like_understanding() -> Result<(), AlignmentError> {
        let event = decide_personal_case(
            &[],
            vec![],
            vec![
                personal_answer(60, true, vec![Disagree, Understood]),
                personal_answer(70, true, vec![Disagree]),
            ],
        )?;
        assert_eq!(event.outcome, AlignmentOutcome::Aligned);
        Ok(())
    }

    #[test]
    fn an_unanswered_or_unmarked_personal_question_holds() -> Result<(), AlignmentError> {
        for answers in [
            vec![],
            vec![personal_answer(60, true, vec![Understood, Understood])],
            vec![
                personal_answer(60, false, vec![Understood, Understood]),
                personal_answer(70, true, vec![Understood]),
            ],
            vec![
                personal_answer(60, true, vec![Understood, Unmarked]),
                personal_answer(70, true, vec![Understood]),
            ],
            vec![
                personal_answer(60, true, vec![Understood, Understood]),
                personal_answer(70, true, vec![Unmarked]),
            ],
        ] {
            let event = decide_personal_case(&[], vec![], answers)?;
            assert_eq!(event.outcome, AlignmentOutcome::Held);
            let personal = event.personal.ok_or(AlignmentError::NotRecorded)?;
            assert_eq!(personal.answers.len(), 2);
        }
        // Questions the member never touched stay explicit and unmarked.
        let untouched = decide_personal_case(&[], vec![], vec![])?
            .personal
            .ok_or(AlignmentError::NotRecorded)?;
        assert!(untouched
            .answers
            .iter()
            .all(|answer| answer.answer.is_none()
                && answer
                    .misunderstandings
                    .iter()
                    .all(|marked| marked.mark == Unmarked)));
        Ok(())
    }

    #[test]
    fn topic_questions_still_hold_regardless_of_personal_answers() -> Result<(), AlignmentError> {
        let topic_question = Uuid::from_u128(8);
        let personal = vec![
            personal_answer(60, true, vec![Understood, Understood]),
            personal_answer(70, true, vec![Understood]),
        ];
        let held = decide_personal_case(&[topic_question], vec![], personal.clone())?;
        assert_eq!(held.outcome, AlignmentOutcome::Held);
        let unclear = decide_personal_case(
            &[topic_question],
            vec![answer(topic_question, true)],
            personal.clone(),
        )?;
        assert_eq!(unclear.outcome, AlignmentOutcome::Held);
        let aligned = decide_personal_case(
            &[topic_question],
            vec![answer(topic_question, false)],
            personal,
        )?;
        assert_eq!(aligned.outcome, AlignmentOutcome::Aligned);
        Ok(())
    }

    #[test]
    fn a_private_set_alone_is_enough_questions_but_nothing_at_all_is_not() {
        assert!(decide_personal_case(
            &[],
            vec![],
            vec![
                personal_answer(60, true, vec![Understood, Understood]),
                personal_answer(70, true, vec![Understood]),
            ]
        )
        .is_ok());
        assert_eq!(
            decide_record_alignment(&[], None, &AlignmentState::default(), command()),
            Err(AlignmentError::NoKeyQuestions)
        );
    }

    #[test]
    fn a_set_mismatch_is_rejected_three_ways() {
        let state = AlignmentState::default();
        let set = personal_set();
        let topic = [Uuid::from_u128(8)];
        // A current set but no personal answers.
        assert_eq!(
            decide_record_alignment(&topic, Some(&set), &state, command()),
            Err(AlignmentError::PersonalSetMismatch)
        );
        // Personal answers for another set.
        let mut other = with_personal(vec![]);
        if let Some(personal) = other.personal.as_mut() {
            personal.set_id = Uuid::from_u128(99);
        }
        assert_eq!(
            decide_record_alignment(&topic, Some(&set), &state, other.clone()),
            Err(AlignmentError::PersonalSetMismatch)
        );
        // Personal answers without any current set.
        assert_eq!(
            decide_record_alignment(&topic, None, &state, other),
            Err(AlignmentError::PersonalSetMismatch)
        );
    }

    #[test]
    fn invalid_personal_answers_are_rejected() {
        for (answers, expected) in [
            (
                vec![personal_answer(999, true, vec![])],
                AlignmentError::UnknownQuestion,
            ),
            (
                vec![
                    personal_answer(70, true, vec![Understood]),
                    personal_answer(70, true, vec![Understood]),
                ],
                AlignmentError::DuplicateAnswer,
            ),
            (
                vec![personal_answer(60, true, vec![Understood])],
                AlignmentError::InvalidMarks,
            ),
            (
                vec![personal_answer(70, true, vec![Understood, Understood])],
                AlignmentError::InvalidMarks,
            ),
        ] {
            assert_eq!(decide_personal_case(&[], vec![], answers), Err(expected));
        }
        let mut zero = PersonalAnswer {
            question_id: Uuid::from_u128(70),
            answer: Some(ContentRef {
                content_id: Uuid::from_u128(1),
                version: 0,
            }),
            marks: vec![Understood],
        };
        assert_eq!(
            decide_personal_case(&[], vec![], vec![zero.clone()]),
            Err(AlignmentError::InvalidContentReference)
        );
        zero.answer = None;
        assert!(decide_personal_case(&[], vec![], vec![zero]).is_ok());
    }

    #[test]
    fn a_record_without_a_private_set_is_unchanged_by_the_new_rule() -> Result<(), AlignmentError> {
        let questions = [Uuid::from_u128(8)];
        let mut aligned = command();
        aligned.answers = vec![answer(questions[0], false)];
        let event = decide_record_alignment(&questions, None, &AlignmentState::default(), aligned)?;
        assert_eq!(event.outcome, AlignmentOutcome::Aligned);
        assert_eq!(event.personal, None);
        Ok(())
    }
}
