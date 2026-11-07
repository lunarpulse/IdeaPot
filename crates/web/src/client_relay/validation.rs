// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::*;

pub(super) fn text(fields: &Fields, name: &str) -> String {
    fields.get(name).cloned().unwrap_or_default()
}

/// Reject controls in the original field before the shared check trims it;
/// existing commands keep their own normalization contract.
pub(super) fn check_original(
    errors: &mut Fields,
    field: &'static str,
    text: &str,
    max_chars: usize,
    block: bool,
    wording: Wording,
) -> Option<String> {
    if ideapot_wire::client_text_has_controls(text, block) {
        errors.insert(field.into(), wording[1].into());
        return None;
    }
    check(errors, field, text, max_chars, block, wording)
}

pub(super) fn validate_question(fields: &Fields) -> Result<String, Fields> {
    let mut errors = Fields::new();
    check_original(
        &mut errors,
        QUESTION,
        &text(fields, QUESTION),
        QUESTION_MAX,
        true,
        QUESTION_WORDING,
    )
    .ok_or(errors)
}

/// A client statement's input, the same for an answer and an opinion.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct AnswerInput {
    pub(super) quote: String,
    pub(super) speaker: String,
    pub(super) channel: ClientChannelWire,
    pub(super) source_time_micros: i64,
    /// In candidate order, at the versions on screen.
    pub(super) changes: Vec<ClientContextMarkWire>,
}

pub(super) fn channel_of(value: &str) -> Option<ClientChannelWire> {
    CHANNELS
        .into_iter()
        .find(|channel| channel_value(channel) == value)
}

/// Midnight UTC of an exact `YYYY-MM-DD` calendar date.
pub(super) fn said_on(value: &str) -> Option<i64> {
    let value = value.trim();
    if value.len() != 10
        || value
            .as_bytes()
            .iter()
            .enumerate()
            .any(|(index, byte)| match index {
                4 | 7 => *byte != b'-',
                _ => !byte.is_ascii_digit(),
            })
    {
        return None;
    }
    date_micros(value).filter(|micros| utc_date(*micros) == format!("{value} UTC"))
}

/// The checked candidates, in candidate order; a checked record that is no
/// longer a candidate is not sent.
pub(super) fn marked(
    fields: &Fields,
    targets: &ClientContextCandidatesWire,
) -> Vec<ClientContextMarkWire> {
    candidates(targets)
        .into_iter()
        .filter(|candidate| fields.contains_key(&candidate.key))
        .map(|candidate| candidate.mark)
        .collect()
}

/// Checks an answer's or an opinion's input; both take the same fields.
pub(super) fn validate_answer(
    fields: &Fields,
    targets: &ClientContextCandidatesWire,
) -> Result<AnswerInput, Fields> {
    let mut errors = Fields::new();
    let quote = check_original(
        &mut errors,
        QUOTE,
        &text(fields, QUOTE),
        QUOTE_MAX,
        true,
        QUOTE_WORDING,
    );
    let speaker = check_original(
        &mut errors,
        SPEAKER,
        &text(fields, SPEAKER),
        SPEAKER_MAX,
        false,
        SPEAKER_WORDING,
    );
    let channel = channel_of(&text(fields, CHANNEL));
    if channel.is_none() {
        errors.insert(CHANNEL.into(), CHOOSE_CHANNEL.into());
    }
    let source_time_micros = said_on(&text(fields, SAID_ON));
    if source_time_micros.is_none() {
        errors.insert(SAID_ON.into(), DATE_FORMAT.into());
    }
    let changes = marked(fields, targets);
    let changes = if changes.len() > MAX_MARKS {
        errors.insert(CHANGES.into(), TOO_MANY_MARKS.into());
        None
    } else {
        Some(changes)
    };
    match (quote, speaker, channel, source_time_micros, changes) {
        (Some(quote), Some(speaker), Some(channel), Some(source_time_micros), Some(changes)) => {
            Ok(AnswerInput {
                quote,
                speaker,
                channel,
                source_time_micros,
                changes,
            })
        }
        _ => Err(errors),
    }
}

/// The form fields of one wording, as the correction form starts: the
/// current wording, its date as `YYYY-MM-DD`.
pub(super) fn wording_fields(wording: &ClientWordingWire) -> Fields {
    Fields::from([
        (QUOTE.into(), wording.quote.clone()),
        (SPEAKER.into(), wording.speaker.clone()),
        (CHANNEL.into(), channel_value(&wording.channel).into()),
        (
            SAID_ON.into(),
            utc_date(wording.source_time_micros)
                .trim_end_matches(" UTC")
                .into(),
        ),
    ])
}

/// A correction's input: the statement's whole new wording and why.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct CorrectionInput {
    pub(super) quote: String,
    pub(super) speaker: String,
    pub(super) channel: ClientChannelWire,
    pub(super) source_time_micros: i64,
    pub(super) reason: String,
}

/// Why the correction form sends nothing.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum CorrectionRefusal {
    /// A field breaks the server's limits, in its wording.
    Fields(Fields),
    /// The wording is the one the form was drafted against.
    Unchanged,
}

/// Checks a correction against the server's limits and wording, then
/// against the wording the draft started from: the same wording is nothing
/// to correct, whatever the reason.
pub(super) fn validate_correction(
    fields: &Fields,
    baseline: &ClientWordingWire,
) -> Result<CorrectionInput, CorrectionRefusal> {
    let wording = validate_answer(fields, &ClientContextCandidatesWire::default());
    let mut errors = wording.as_ref().err().cloned().unwrap_or_default();
    let reason = check_original(
        &mut errors,
        REASON,
        &text(fields, REASON),
        REASON_MAX,
        true,
        REASON_WORDING,
    );
    match (wording, reason) {
        (Ok(wording), Some(reason)) => {
            if wording.quote == baseline.quote
                && wording.speaker == baseline.speaker
                && wording.channel == baseline.channel
                && wording.source_time_micros == baseline.source_time_micros
            {
                Err(CorrectionRefusal::Unchanged)
            } else {
                Ok(CorrectionInput {
                    quote: wording.quote,
                    speaker: wording.speaker,
                    channel: wording.channel,
                    source_time_micros: wording.source_time_micros,
                    reason,
                })
            }
        }
        _ => Err(CorrectionRefusal::Fields(errors)),
    }
}

/// A relay's input: how and on which day a member passed the question on.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct RelayInput {
    pub(super) channel: ClientChannelWire,
    pub(super) relayed_on_micros: i64,
}

pub(super) fn validate_relay(fields: &Fields) -> Result<RelayInput, Fields> {
    let mut errors = Fields::new();
    let channel = channel_of(&text(fields, CHANNEL));
    if channel.is_none() {
        errors.insert(CHANNEL.into(), CHOOSE_CHANNEL.into());
    }
    let relayed_on_micros = said_on(&text(fields, RELAYED_ON));
    if relayed_on_micros.is_none() {
        errors.insert(RELAYED_ON.into(), RELAY_DATE_FORMAT.into());
    }
    match (channel, relayed_on_micros) {
        (Some(channel), Some(relayed_on_micros)) => Ok(RelayInput {
            channel,
            relayed_on_micros,
        }),
        _ => Err(errors),
    }
}

/// A no response's input: why, checked in the original text before any
/// trimming, and the day the member checked for a response.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct NoResponseInput {
    pub(super) reason: String,
    pub(super) checked_on_micros: i64,
}

pub(super) fn validate_no_response(fields: &Fields) -> Result<NoResponseInput, Fields> {
    let mut errors = Fields::new();
    let reason = check_original(
        &mut errors,
        NO_RESPONSE_REASON,
        &text(fields, NO_RESPONSE_REASON),
        REASON_MAX,
        true,
        NO_RESPONSE_REASON_WORDING,
    );
    let checked_on_micros = said_on(&text(fields, CHECKED_ON));
    if checked_on_micros.is_none() {
        errors.insert(CHECKED_ON.into(), CHECK_DATE_FORMAT.into());
    }
    match (reason, checked_on_micros) {
        (Some(reason), Some(checked_on_micros)) => Ok(NoResponseInput {
            reason,
            checked_on_micros,
        }),
        _ => Err(errors),
    }
}

/// Checks a result relay's channel and day; the day may not be before the
/// day the official version was officialized, in the server's wording.
pub(super) fn validate_result_relay(
    fields: &Fields,
    officialized_at_micros: i64,
) -> Result<RelayInput, Fields> {
    let mut errors = Fields::new();
    let channel = channel_of(&text(fields, CHANNEL));
    if channel.is_none() {
        errors.insert(CHANNEL.into(), CHOOSE_CHANNEL.into());
    }
    let officialized_on =
        officialized_at_micros.saturating_sub(officialized_at_micros.rem_euclid(DAY_MICROS));
    let relayed_on_micros = match said_on(&text(fields, RELAYED_ON)) {
        None => {
            errors.insert(RELAYED_ON.into(), RESULT_DATE_FORMAT.into());
            None
        }
        Some(day) if day < officialized_on => {
            errors.insert(RELAYED_ON.into(), RELAYED_BEFORE_OFFICIALIZATION.into());
            None
        }
        Some(day) => Some(day),
    };
    match (channel, relayed_on_micros) {
        (Some(channel), Some(relayed_on_micros)) => Ok(RelayInput {
            channel,
            relayed_on_micros,
        }),
        _ => Err(errors),
    }
}

/// A response's checked input, the request's fields.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ReviewInput {
    pub(super) outcome: ClientReviewOutcomeWire,
    pub(super) conditions: Option<String>,
    pub(super) quote: String,
    pub(super) speaker: String,
    pub(super) channel: ClientChannelWire,
    pub(super) source_time_micros: i64,
    pub(super) evidence: Option<MaterialCitationWire>,
    pub(super) replaces: Option<ClientReviewReplacesRequestWire>,
    pub(super) changes: Vec<ClientContextMarkWire>,
}

/// What the form of a relay sees: the relay's current response, its date,
/// the records a response may mark and the citable materials, as read.
pub(super) struct ReviewContext<'a> {
    pub(super) current: Option<u64>,
    pub(super) relayed_on_micros: i64,
    pub(super) targets: &'a ClientContextCandidatesWire,
    pub(super) candidates: &'a [ClientReviewEvidenceCandidateWire],
}

/// Checks a response's input in the server's wording: an explicit outcome,
/// the conditions only and always for an acceptance with conditions, the
/// client's words, who said it, the channel, the date (not before the relay
/// day), the evidence among the candidates, how it relates to the relay's
/// current response, and marks only for a non-acceptance or change request.
pub(super) fn validate_review(
    fields: &Fields,
    context: &ReviewContext<'_>,
) -> Result<ReviewInput, Fields> {
    let mut errors = Fields::new();
    let outcome = outcome_of(&text(fields, OUTCOME));
    if outcome.is_none() {
        errors.insert(OUTCOME.into(), CHOOSE_OUTCOME.into());
    }
    let raw_conditions = text(fields, CONDITIONS_FIELD);
    let conditions = if outcome == Some(ClientReviewOutcomeWire::ConditionallyAccepted) {
        check_original(
            &mut errors,
            CONDITIONS_FIELD,
            &raw_conditions,
            CONDITIONS_MAX,
            true,
            CONDITIONS_WORDING,
        )
    } else {
        if !raw_conditions.trim().is_empty() {
            errors.insert(CONDITIONS_FIELD.into(), CONDITIONS_ONLY.into());
        }
        None
    };
    let quote = check_original(
        &mut errors,
        QUOTE,
        &text(fields, QUOTE),
        QUOTE_MAX,
        true,
        QUOTE_WORDING,
    );
    let speaker = check_original(
        &mut errors,
        SPEAKER,
        &text(fields, SPEAKER),
        SPEAKER_MAX,
        false,
        SPEAKER_WORDING,
    );
    let channel = channel_of(&text(fields, CHANNEL));
    if channel.is_none() {
        errors.insert(CHANNEL.into(), CHOOSE_CHANNEL.into());
    }
    let date = said_on(&text(fields, SAID_ON));
    match date {
        None => {
            errors.insert(SAID_ON.into(), REVIEW_DATE_FORMAT.into());
        }
        Some(date) if date < context.relayed_on_micros => {
            errors.insert(SAID_ON.into(), SAID_BEFORE_RELAY.into());
        }
        Some(_) => {}
    }
    let evidence_value_chosen = text(fields, EVIDENCE);
    let evidence = match evidence_value_chosen.as_str() {
        "" => None,
        chosen => match context
            .candidates
            .iter()
            .find(|candidate| evidence_value(candidate) == chosen)
        {
            Some(candidate) => Some(MaterialCitationWire {
                material_id: candidate.material_id,
                version: candidate.version,
            }),
            None => {
                errors.insert(EVIDENCE.into(), NO_SUCH_EVIDENCE.into());
                None
            }
        },
    };
    let replaces = match context.current {
        None => None,
        Some(p) => {
            let relates = relates_name(p);
            match text(fields, &relates).as_str() {
                "later_response" => {
                    Some(ClientReviewReplacesRequestWire::LaterResponse { review: p })
                }
                "correction" => check_original(
                    &mut errors,
                    REVIEW_REASON,
                    &text(fields, REVIEW_REASON),
                    REASON_MAX,
                    true,
                    REVIEW_REASON_WORDING,
                )
                .map(|reason| ClientReviewReplacesRequestWire::Correction { review: p, reason }),
                _ => {
                    errors.insert(
                        relates,
                        format!("Choose how this response relates to response {p}."),
                    );
                    None
                }
            }
        }
    };
    let changes = marked(fields, context.targets);
    let acceptance = matches!(
        outcome,
        Some(ClientReviewOutcomeWire::Accepted | ClientReviewOutcomeWire::ConditionallyAccepted)
    );
    if !changes.is_empty() && acceptance {
        errors.insert(CHANGES.into(), MARKS_NOT_ALLOWED.into());
    } else if changes.len() > MAX_MARKS {
        errors.insert(CHANGES.into(), TOO_MANY_MARKS.into());
    }
    match (outcome, quote, speaker, channel, date) {
        (Some(outcome), Some(quote), Some(speaker), Some(channel), Some(source_time_micros))
            if errors.is_empty() =>
        {
            Ok(ReviewInput {
                outcome,
                conditions,
                quote,
                speaker,
                channel,
                source_time_micros,
                evidence,
                replaces,
                changes,
            })
        }
        _ => Err(errors),
    }
}
