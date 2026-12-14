// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::*;
use crate::form::tests::fixtures;
use crate::form::{FormModel, FormSlot, Submission};
use crate::i18n::Text;
use crate::topic_frame::{FrameLatch, PanelSnapshot, ReadTriggers};
use crate::workbench::utc_date;

const DAY: i64 = 86_400_000_000;

fn topic() -> Uuid {
    Uuid::from_u128(7)
}

fn en(msg: Msg) -> String {
    Text::english().get(msg).into_owned()
}

fn lost() -> ServerFnError {
    ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()))
}

fn conflict() -> ServerFnError {
    ServerFnError::new(crate::machine_text::CONFLICT)
}

fn sent<F, R>(submission: Submission<F, R>) -> R {
    match submission {
        Submission::Send(request) => *request,
        _ => panic!("nothing sent"),
    }
}

fn found(issues: Issues<RelayField>) -> Vec<(RelayField, String)> {
    issues
        .into_vec()
        .into_iter()
        .map(|issue| (issue.field, en(issue.message)))
        .collect()
}

fn settle(dom: &mut VirtualDom) {
    for _ in 0..8 {
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
    }
}

async fn settled(dom: &mut VirtualDom) -> String {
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

fn html(dom: &mut VirtualDom) -> String {
    settle(dom);
    dioxus_ssr::render(dom)
}

/// The text from `start` up to and including the next `end`.
fn between<'a>(html: &'a str, start: &str, end: &str) -> &'a str {
    let at = html
        .find(start)
        .unwrap_or_else(|| panic!("{start} missing in {html}"));
    let rest = &html[at..];
    &rest[..rest.find(end).map_or(rest.len(), |to| to + end.len())]
}

fn assert_in_order(html: &str, texts: &[&str]) {
    let mut from = 0;
    for text in texts {
        let at = html[from..]
            .find(text)
            .unwrap_or_else(|| panic!("{text} missing after {from}: {html}"));
        from += at + text.len();
    }
}

/// The server-side rendering of an apostrophe.
fn esc(text: &str) -> String {
    text.replace('\'', "&#39;")
}

// ── Fixtures ───────────────────────────────────────────────────────────────

fn answer(statement: u64) -> ClientAnswerWire {
    ClientAnswerWire {
        statement,
        quote: format!("Yes, folder {statement} too.\nAll of them."),
        speaker: "Ms. Han, client PM".into(),
        channel: ClientChannelWire::Email,
        source_time_micros: DAY,
        recorder: "owner".into(),
        topic_version: 4,
        recorded_at_micros: 3_000_000,
        context_change: None,
        interpretations: vec![],
        corrections: vec![],
        superseded_by: None,
        supersedes: None,
    }
}

fn relayed_record(relay: u64, day: i64) -> ClientQuestionRelayWire {
    ClientQuestionRelayWire {
        relay,
        channel: ClientChannelWire::Email,
        relayed_on_micros: day * DAY,
        relayer: "owner".into(),
        topic_version: 4,
        recorded_at_micros: 6_000_000,
    }
}

fn question(n: u64, answers: Vec<ClientAnswerWire>) -> ClientQuestionWire {
    ClientQuestionWire {
        question: n,
        text: format!("Does the pilot include folder {n}?\nPlease confirm."),
        author: "consultant".into(),
        topic_version: 4,
        posed_at_micros: 2_000_000,
        status: if answers.is_empty() {
            ClientQuestionStatusWire::NoAnswerRecorded
        } else {
            ClientQuestionStatusWire::AnswerRecorded
        },
        answers,
        relays: vec![],
        no_responses: vec![],
    }
}

/// Question `n` relayed `relays` times, no answer and no no response yet.
fn relayed_question(n: u64, relays: u64) -> ClientQuestionWire {
    let mut question = question(n, vec![]);
    question.relays = (1..=relays)
        .map(|relay| relayed_record(relay, relay as i64))
        .collect();
    question.status = ClientQuestionStatusWire::Relayed;
    question
}

fn relay(questions: Vec<ClientQuestionWire>) -> ClientRelayWire {
    ClientRelayWire {
        schema_version: 1,
        topic_version: 4,
        read_at_micros: 5_000_000,
        questions,
        context_targets: ClientContextCandidatesWire::default(),
        opinions: vec![],
        official: None,
        result_relays: vec![],
        latest_client_review: None,
        review_evidence_candidates: vec![],
    }
}

/// Two claims, an invariant and the decision, as read.
fn targets() -> ClientContextCandidatesWire {
    ClientContextCandidatesWire {
        claims: vec![
            ClientClaimCandidateWire {
                claim_id: Uuid::from_u128(10),
                version: 1,
                text: "Folders are archived monthly".into(),
                state: "Conditional assumption".into(),
            },
            ClientClaimCandidateWire {
                claim_id: Uuid::from_u128(11),
                version: 2,
                text: "Only the pilot team uses it".into(),
                state: "Uncertainty".into(),
            },
        ],
        invariants: vec![ClientInvariantCandidateWire {
            invariant_id: Uuid::from_u128(20),
            version: 3,
            text: "Keep an audit trail".into(),
        }],
        decision: Some(ClientDecisionCandidateWire {
            wording_version: 2,
            text: "Archive every folder".into(),
        }),
    }
}

/// The edits of a valid client statement.
fn said_edits() -> Vec<RelayEdit> {
    vec![
        RelayEdit::Text(RelayField::Quote, " Yes,\nall folders ".into()),
        RelayEdit::Text(RelayField::Speaker, " Ms. Han ".into()),
        RelayEdit::Text(RelayField::Channel, "email".into()),
        RelayEdit::Text(RelayField::SaidOn, " 2025-11-03 ".into()),
    ]
}

/// A model of `S` pinned to `ctx` with `edits` applied.
fn drafted<S: FormSpec>(ctx: &S::Ctx, edits: Vec<S::Edit>) -> FormModel<S> {
    let mut model = FormModel::<S>::default();
    model.pin(ctx);
    for edit in edits {
        model.edit(edit);
    }
    model
}

fn checked(candidate: &Candidate) -> RelayEdit {
    RelayEdit::Mark {
        place: candidate.place,
        mark: candidate.mark,
        checked: true,
    }
}

fn wording(version: u64, quote: &str) -> ClientWordingWire {
    ClientWordingWire {
        version,
        quote: quote.into(),
        speaker: "Ms. Han".into(),
        channel: ClientChannelWire::Email,
        source_time_micros: DAY,
    }
}

fn correct_ctx(version: u64, quote: &str) -> CorrectCtx {
    CorrectCtx {
        statement: 1,
        wording: wording(version, quote),
    }
}

// ── The rules ──────────────────────────────────────────────────────────────

#[test]
fn client_validation_uses_the_server_limits_and_wording() {
    let pose = |text: &str| {
        PoseSpec::validate(&QuestionDraft {
            question: text.into(),
        })
    };
    let request = sent(
        drafted::<PoseSpec>(
            &(),
            vec![RelayEdit::Text(
                RelayField::Question,
                "  Does it\ninclude folders? ".into(),
            )],
        )
        .submit(topic()),
    );
    assert_eq!(request.question, "Does it\ninclude folders?");
    let long = "x".repeat(1001);
    for (text, message) in [
        ("   ", "Enter the question for the client."),
        (
            "Line\u{7}bell",
            "Remove control characters from the question.",
        ),
        (
            "Tab\tinside",
            "Remove control characters from the question.",
        ),
        (
            long.as_str(),
            "Keep the question to 1000 characters or fewer.",
        ),
    ] {
        assert_eq!(
            found(pose(text)),
            vec![(RelayField::Question, message.to_owned())],
            "{text}"
        );
    }
    assert!(pose(&"x".repeat(1000)).is_empty());

    let answer = |quote: &str, speaker: &str, channel: &str, date: &str| {
        AnswerSpec::validate(&StatementDraft {
            target: 1,
            quote: quote.into(),
            speaker: speaker.into(),
            channel: channel.into(),
            said_on: date.into(),
            marks: vec![],
        })
    };
    let model = drafted::<AnswerSpec>(&1, said_edits());
    assert!(AnswerSpec::validate(&model.draft).is_empty());
    let request = AnswerSpec::request(topic(), &model.draft);
    assert_eq!(
        (
            request.question,
            request.quote.as_str(),
            request.speaker.as_str(),
            request.channel,
            request.source_time_micros,
            request.changes.len()
        ),
        (
            1,
            "Yes,\nall folders",
            "Ms. Han",
            ClientChannelWire::Email,
            1_762_128_000_000_000,
            0
        )
    );
    assert_eq!(
        found(answer("", "Ms.\nHan", "", "")),
        vec![
            (RelayField::Quote, "Enter the client's words.".into()),
            (
                RelayField::Speaker,
                "Remove control characters and line breaks from who said it.".into()
            ),
            (RelayField::Channel, "Choose the channel.".into()),
            (
                RelayField::SaidOn,
                "Enter the date the client said it as YYYY-MM-DD.".into()
            ),
        ]
    );
    assert_eq!(
        found(answer("Bell\u{7}", &"y".repeat(121), "fax", "2025-02-30")),
        vec![
            (
                RelayField::Quote,
                "Remove control characters from the client's words.".into()
            ),
            (
                RelayField::Speaker,
                "Keep who said it to 120 characters or fewer.".into()
            ),
            (RelayField::Channel, "Choose the channel.".into()),
            (
                RelayField::SaidOn,
                "Enter the date the client said it as YYYY-MM-DD.".into()
            ),
        ]
    );
    assert_eq!(
        found(answer(&"x".repeat(4001), "  ", "meeting", "2025-1-3")),
        vec![
            (
                RelayField::Quote,
                "Keep the client's words to 4000 characters or fewer.".into()
            ),
            (RelayField::Speaker, "Enter who said it.".into()),
            (
                RelayField::SaidOn,
                "Enter the date the client said it as YYYY-MM-DD.".into()
            ),
        ]
    );
    assert!(answer(&"x".repeat(4000), &"y".repeat(120), "other", "1970-01-01").is_empty());
    for channel in CHANNELS {
        assert_eq!(channel_of(channel_value(&channel)), Some(channel));
    }
    assert_eq!(channel_of(""), None);
}

#[test]
fn original_boundary_controls_are_rejected_before_form_commands_can_be_built() {
    let valid = StatementDraft {
        target: 1,
        quote: "The client's words".into(),
        speaker: "Ms. Han".into(),
        channel: "email".into(),
        said_on: "2025-11-03".into(),
        marks: vec![],
    };
    for control in ['\t', '\r', '\u{b}', '\u{c}', '\u{85}'] {
        for value in [format!("{control}Text"), format!("Text{control}")] {
            assert_eq!(
                found(PoseSpec::validate(&QuestionDraft {
                    question: value.clone()
                })),
                vec![(
                    RelayField::Question,
                    "Remove control characters from the question.".into()
                )],
                "question {value:?}"
            );
            let quote = StatementDraft {
                quote: value.clone(),
                ..valid.clone()
            };
            assert_eq!(
                found(AnswerSpec::validate(&quote)),
                vec![(
                    RelayField::Quote,
                    "Remove control characters from the client's words.".into()
                )]
            );
            let speaker = StatementDraft {
                speaker: value.clone(),
                ..valid.clone()
            };
            assert_eq!(
                found(AnswerSpec::validate(&speaker)),
                vec![(
                    RelayField::Speaker,
                    "Remove control characters and line breaks from who said it.".into()
                )]
            );
        }
    }
    for speaker in ["\nMs. Han", "Ms. Han\n"] {
        let draft = StatementDraft {
            speaker: speaker.into(),
            ..valid.clone()
        };
        assert_eq!(
            found(AnswerSpec::validate(&draft)),
            vec![(
                RelayField::Speaker,
                "Remove control characters and line breaks from who said it.".into()
            )],
            "{speaker:?}"
        );
    }
    assert_eq!(
        PoseSpec::request(
            topic(),
            &QuestionDraft {
                question: "\n Question \n".into()
            }
        )
        .question,
        "Question"
    );
    let draft = StatementDraft {
        quote: "\n Client words \n".into(),
        ..valid
    };
    assert!(AnswerSpec::validate(&draft).is_empty());
    assert_eq!(AnswerSpec::request(topic(), &draft).quote, "Client words");
}

#[test]
fn said_on_checks_bounded_ascii_shape_before_numeric_conversion() {
    let t = crate::i18n::Text::english();
    for invalid_date in [
        "9223372036854775807-03-01",
        "9223372036854775807-01-01",
        "-9223372036854775808-01-01",
        "10000-01-01",
        "２０２５-11-03",
        "2025-٠١-03",
        "2025-1-03",
        "2025-11-3",
        "2025-02-30",
        "2025-11-03junk",
        "2025-11-03-01",
    ] {
        let draft = StatementDraft {
            target: 1,
            quote: "The client's words".into(),
            speaker: "Ms. Han".into(),
            channel: "email".into(),
            said_on: invalid_date.into(),
            marks: vec![],
        };
        assert_eq!(
            found(AnswerSpec::validate(&draft)),
            vec![(RelayField::SaidOn, en(Msg::SaidOnFormat))],
            "{invalid_date:?}"
        );
    }
    for valid_date in ["0000-03-01", "1970-01-01", "2024-02-29", "9999-12-31"] {
        let midnight = said_on(valid_date).expect("bounded valid calendar date");
        assert_eq!(midnight.rem_euclid(DAY), 0);
        assert_eq!(utc_date(midnight, &t), format!("{valid_date} UTC"));
        assert_eq!(date_value(midnight), valid_date);
    }
}

#[test]
fn marks_go_in_candidate_order_at_the_versions_on_screen_and_at_most_eight() {
    let read = targets();
    let listed = candidates(&read);
    assert_eq!(listed.len(), 4);
    // Checked in any order, sent claims, then invariants, then the decision.
    let model = drafted::<AnswerSpec>(
        &1,
        said_edits()
            .into_iter()
            .chain([
                checked(&listed[3]),
                checked(&listed[1]),
                checked(&listed[2]),
            ])
            .collect(),
    );
    assert_eq!(
        AnswerSpec::request(topic(), &model.draft).changes,
        vec![
            ClientContextMarkWire::Claim {
                claim_id: Uuid::from_u128(11),
                version: 2
            },
            ClientContextMarkWire::Invariant {
                invariant_id: Uuid::from_u128(20),
                version: 3
            },
            ClientContextMarkWire::Decision { wording_version: 2 },
        ]
    );
    // Nothing checked: the request has no marks; unchecking removes one.
    let mut unmarked = drafted::<AnswerSpec>(&1, said_edits());
    assert!(AnswerSpec::request(topic(), &unmarked.draft)
        .changes
        .is_empty());
    unmarked.edit(checked(&listed[0]));
    unmarked.edit(RelayEdit::Mark {
        place: 0,
        mark: listed[0].mark,
        checked: false,
    });
    assert!(unmarked.draft.marks.is_empty());
    // A live re-read at a newer version keeps the box checked, and a fresh
    // submit sends the version now on screen.
    let mut reviewed = read.clone();
    reviewed.claims[1].version = 3;
    reviewed.claims[1].state = "Verified fact".into();
    let mut model = drafted::<AnswerSpec>(
        &1,
        said_edits()
            .into_iter()
            .chain([checked(&listed[1])])
            .collect(),
    );
    prepare_statement_submit(&mut model, &candidates(&reviewed));
    assert_eq!(
        sent(model.submit(topic())).changes,
        vec![ClientContextMarkWire::Claim {
            claim_id: Uuid::from_u128(11),
            version: 3
        }]
    );
    // Nine checked: the server's wording, under the marks.
    let nine = ClientContextCandidatesWire {
        claims: (0..8_u128)
            .map(|n| ClientClaimCandidateWire {
                claim_id: Uuid::from_u128(100 + n),
                version: 1,
                text: format!("Claim {n}"),
                state: "Uncertainty".into(),
            })
            .collect(),
        invariants: vec![],
        decision: read.decision.clone(),
    };
    let all = candidates(&nine);
    assert_eq!(all.len(), 9);
    let nine_marked = drafted::<AnswerSpec>(
        &1,
        said_edits()
            .into_iter()
            .chain(all.iter().map(checked))
            .collect(),
    );
    assert_eq!(
        found(AnswerSpec::validate(&nine_marked.draft)),
        vec![(
            RelayField::Changes,
            "Mark at most 8 records the client's words change.".into()
        )]
    );
    let eight = drafted::<AnswerSpec>(
        &1,
        said_edits()
            .into_iter()
            .chain(all[..8].iter().map(checked))
            .collect(),
    );
    assert!(AnswerSpec::validate(&eight.draft).is_empty());
    assert_eq!(AnswerSpec::request(topic(), &eight.draft).changes.len(), 8);
}

#[test]
fn a_correction_uses_the_server_wording_and_refuses_the_wording_it_started_from() {
    let ctx = correct_ctx(2, "Yes, folder 1.");
    let start = CorrectSpec::initial(&ctx);
    assert_eq!(
        (
            start.quote.as_str(),
            start.speaker.as_str(),
            start.channel.as_str(),
            start.said_on.as_str()
        ),
        ("Yes, folder 1.", "Ms. Han", "email", "1970-01-02")
    );
    let with = |edits: &[(RelayField, &str)]| {
        let mut draft = start.clone();
        for (field, value) in edits {
            CorrectSpec::apply(&mut draft, RelayEdit::Text(*field, (*value).into()));
        }
        draft
    };
    let nothing = (RelayField::Quote, en(Msg::NothingToCorrect));
    // The same wording is nothing to correct, whatever the reason.
    assert_eq!(
        found(CorrectSpec::validate(&with(&[(
            RelayField::Reason,
            "Typo"
        )]))),
        vec![nothing.clone()]
    );
    assert_eq!(
        found(CorrectSpec::validate(&with(&[
            (RelayField::Quote, "  Yes, folder 1. "),
            (RelayField::Reason, "Typo")
        ]))),
        vec![nothing.clone()]
    );
    assert_eq!(
        en(Msg::NothingToCorrect),
        "Nothing to correct: change the client's words, who said it, the channel or the date."
    );
    // Every problem at once: an untouched draft says both.
    assert_eq!(
        found(CorrectSpec::validate(&with(&[]))),
        vec![
            nothing,
            (
                RelayField::Reason,
                "Give the reason for the correction.".into()
            )
        ]
    );
    // The reason: required, controls rejected in the original, at most 1000
    // characters, in the server's wording.
    let changed = (RelayField::Quote, "Yes, folder 2.");
    let reason = |text: &str| {
        found(CorrectSpec::validate(&with(&[
            changed,
            (RelayField::Reason, text),
        ])))
    };
    assert_eq!(
        reason("  "),
        vec![(
            RelayField::Reason,
            "Give the reason for the correction.".into()
        )]
    );
    assert_eq!(
        reason("Typo\u{85}"),
        vec![(
            RelayField::Reason,
            "Remove control characters from the reason.".into()
        )]
    );
    let long = "r".repeat(1001);
    assert_eq!(
        reason(&long),
        vec![(
            RelayField::Reason,
            "Keep the reason to 1000 characters or fewer.".into()
        )]
    );
    assert!(reason(&long[1..]).is_empty());
    // The wording: the answer form's checks.
    assert_eq!(
        found(CorrectSpec::validate(&with(&[
            (RelayField::Quote, "\u{85}Yes, folder 2."),
            (RelayField::Reason, "Typo")
        ]))),
        vec![(
            RelayField::Quote,
            "Remove control characters from the client's words.".into()
        )]
    );
    assert_eq!(
        found(CorrectSpec::validate(&with(&[
            (RelayField::Speaker, "\u{7}Ms. Han"),
            (RelayField::Reason, "Typo")
        ]))),
        vec![(
            RelayField::Speaker,
            "Remove control characters and line breaks from who said it.".into()
        )]
    );
    assert_eq!(
        found(CorrectSpec::validate(&with(&[
            (RelayField::SaidOn, "1970-1-2"),
            (RelayField::Reason, "Typo")
        ]))),
        vec![(RelayField::SaidOn, en(Msg::SaidOnFormat))]
    );
    // Any change of the wording is a correction, trimmed as the server
    // trims it, of the version it started from.
    let request = CorrectSpec::request(
        topic(),
        &with(&[
            (RelayField::Quote, " Yes, folder 2.\n"),
            (RelayField::Reason, " Misheard.\n"),
        ]),
    );
    assert_eq!(
        request,
        CorrectClientStatementWire {
            command_id: Uuid::nil(),
            topic_id: topic(),
            statement: 1,
            version: 2,
            quote: "Yes, folder 2.".into(),
            speaker: "Ms. Han".into(),
            channel: ClientChannelWire::Email,
            source_time_micros: DAY,
            reason: "Misheard.".into(),
        }
    );
    for edit in [
        (RelayField::Speaker, "Mr. Lee"),
        (RelayField::Channel, "call"),
        (RelayField::SaidOn, "1970-01-03"),
    ] {
        assert!(
            CorrectSpec::validate(&with(&[edit, (RelayField::Reason, "Misheard.")])).is_empty(),
            "{edit:?}"
        );
    }
}

#[test]
fn relay_and_no_response_validation_uses_the_server_limits_and_wording() {
    let relay_draft = |channel: &str, date: &str| RelayDraft {
        question: 1,
        channel: channel.into(),
        relayed_on: date.into(),
    };
    let good = relay_draft("email", " 2025-11-03 ");
    assert!(RelaySpec::validate(&good).is_empty());
    let request = RelaySpec::request(topic(), &good);
    assert_eq!(
        (request.question, request.channel, request.relayed_on_micros),
        (1, ClientChannelWire::Email, 1_762_128_000_000_000)
    );
    for date in [
        "",
        "2025-1-3",
        "2025-02-30",
        "10000-01-01",
        "2025-11-03junk",
    ] {
        assert_eq!(
            found(RelaySpec::validate(&relay_draft("fax", date))),
            vec![
                (RelayField::Channel, "Choose the channel.".into()),
                (
                    RelayField::RelayedOn,
                    "Enter the date the question was relayed as YYYY-MM-DD.".into()
                ),
            ],
            "{date:?}"
        );
    }

    let no_response = |reason: &str, date: &str| NoResponseDraft {
        question: 1,
        relay: 1,
        checked_on: date.into(),
        reason: reason.into(),
    };
    let good = no_response("  No reply\nafter two emails ", "2025-11-10");
    assert!(NoResponseSpec::validate(&good).is_empty());
    let request = NoResponseSpec::request(topic(), &good);
    assert_eq!(
        (
            request.reason.as_str(),
            request.checked_on_micros,
            request.relay
        ),
        ("No reply\nafter two emails", 1_762_732_800_000_000, 1)
    );
    let long = "x".repeat(1001);
    for (reason, message) in [
        ("", "Enter why you are recording no response."),
        ("   ", "Enter why you are recording no response."),
        (
            "Line\u{7}bell",
            "Remove control characters from the reason.",
        ),
        (
            long.as_str(),
            "Keep the reason to 1000 characters or fewer.",
        ),
    ] {
        assert_eq!(
            found(NoResponseSpec::validate(&no_response(reason, "2025-11-10"))),
            vec![(RelayField::NoResponseReason, message.to_owned())],
            "{reason:?}"
        );
    }
    for control in ['\t', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{7}'] {
        for reason in [format!("{control}No reply"), format!("No reply{control}")] {
            assert_eq!(
                found(NoResponseSpec::validate(&no_response(
                    &reason,
                    "2025-11-10"
                ))),
                vec![(
                    RelayField::NoResponseReason,
                    "Remove control characters from the reason.".into()
                )],
                "{reason:?}"
            );
        }
    }
    assert!(NoResponseSpec::validate(&no_response(&"x".repeat(1000), "2025-11-10")).is_empty());
    // The day checked comes first, as the form draws it.
    assert_eq!(
        found(NoResponseSpec::validate(&no_response("", "2025-1-3"))),
        vec![
            (
                RelayField::CheckedOn,
                "Enter the date you checked for a response as YYYY-MM-DD.".into()
            ),
            (
                RelayField::NoResponseReason,
                "Enter why you are recording no response.".into()
            ),
        ]
    );
    assert_eq!(
        found(NoResponseSpec::validate(&no_response(
            "No reply",
            "2025-11-10T00:00"
        ))),
        vec![(RelayField::CheckedOn, en(Msg::CheckDateFormat))]
    );
}

#[test]
fn a_question_answer_opinion_later_correction_relay_and_no_response_report_every_problem_at_once() {
    fn empty_submit<S: FormSpec<Field = RelayField>>(
        ctx: &S::Ctx,
    ) -> (RelayField, Option<FormStatus>, Vec<(RelayField, String)>) {
        let mut model = FormModel::<S>::default();
        model.pin(ctx);
        let first = match model.submit(topic()) {
            Submission::Invalid(field) => field,
            _ => panic!("an empty draft is sent"),
        };
        assert_eq!(model.retry.request, None, "nothing is retained");
        (first, model.status.clone(), found(model.issues.clone()))
    }
    let statement_problems = vec![
        (RelayField::Quote, "Enter the client's words.".to_owned()),
        (RelayField::Speaker, "Enter who said it.".to_owned()),
        (RelayField::Channel, "Choose the channel.".to_owned()),
        (
            RelayField::SaidOn,
            "Enter the date the client said it as YYYY-MM-DD.".to_owned(),
        ),
    ];
    assert_eq!(
        empty_submit::<PoseSpec>(&()),
        (
            RelayField::Question,
            Some(FormStatus::Invalid(1)),
            vec![(
                RelayField::Question,
                "Enter the question for the client.".into()
            )]
        )
    );
    for problems in [
        empty_submit::<AnswerSpec>(&1),
        empty_submit::<OpinionSpec>(&()),
        empty_submit::<LaterSpec>(&2),
    ] {
        assert_eq!(
            problems,
            (
                RelayField::Quote,
                Some(FormStatus::Invalid(4)),
                statement_problems.clone()
            )
        );
    }
    // A correction starts from the current wording: unchanged and without a
    // reason, it says both.
    assert_eq!(
        empty_submit::<CorrectSpec>(&correct_ctx(1, "Yes.")),
        (
            RelayField::Quote,
            Some(FormStatus::Invalid(2)),
            vec![
                (RelayField::Quote, en(Msg::NothingToCorrect)),
                (
                    RelayField::Reason,
                    "Give the reason for the correction.".into()
                ),
            ]
        )
    );
    assert_eq!(
        empty_submit::<RelaySpec>(&1),
        (
            RelayField::Channel,
            Some(FormStatus::Invalid(2)),
            vec![
                (RelayField::Channel, "Choose the channel.".into()),
                (
                    RelayField::RelayedOn,
                    "Enter the date the question was relayed as YYYY-MM-DD.".into()
                ),
            ]
        )
    );
    assert_eq!(
        empty_submit::<NoResponseSpec>(&NoResponseCtx {
            question: 1,
            latest_relay: 1
        }),
        (
            RelayField::CheckedOn,
            Some(FormStatus::Invalid(2)),
            vec![
                (
                    RelayField::CheckedOn,
                    "Enter the date you checked for a response as YYYY-MM-DD.".into()
                ),
                (
                    RelayField::NoResponseReason,
                    "Enter why you are recording no response.".into()
                ),
            ]
        )
    );
    // Drawn: the count summary, each control invalid and described by its
    // sentence, the first one's id the focus target.
    let mut model = FormModel::<AnswerSpec>::default();
    model.pin(&1);
    let _ = model.submit(topic());
    let page = render(
        StatementHarness,
        StatementHarnessProps {
            draft: model.draft.clone(),
            issues: model.issues.clone(),
            status: model.status.clone(),
        },
    );
    assert!(page.contains(&en(Msg::FormInvalid(4))), "{page}");
    assert!(page.contains("novalidate"), "{page}");
    for field in [
        RelayField::Quote,
        RelayField::Speaker,
        RelayField::Channel,
        RelayField::SaidOn,
    ] {
        let id = AnswerSpec::field_id(field, "client-answer-1");
        assert!(
            linked(
                &page,
                &id,
                &en(model.issues.message_of(field).cloned().expect("a problem"))
            ),
            "{id}: {page}"
        );
    }
    assert_eq!(
        AnswerSpec::field_id(RelayField::Quote, "client-answer-1"),
        "client-answer-1-quote"
    );
}

// ── The pins ───────────────────────────────────────────────────────────────

#[test]
fn a_correction_compares_with_the_wording_it_was_started_from() {
    let v1 = correct_ctx(1, "Yes, folder one.");
    let v2 = correct_ctx(2, "Yes, folder 2.");
    let mut model = FormModel::<CorrectSpec>::default();
    // Untouched, the draft is the current wording, whatever the read says.
    assert_eq!(model.shown(&v1).quote, "Yes, folder one.");
    assert_eq!(model.shown(&v2).quote, "Yes, folder 2.");
    // The first touch pins v1; a later read of v2 moves nothing.
    model.pin(&v1);
    model.edit(RelayEdit::Text(RelayField::Reason, "Typo".into()));
    model.pin(&v2);
    let draft = model.shown(&v2);
    assert_eq!(draft.quote, "Yes, folder one.");
    assert_eq!(
        draft.baseline.as_ref().map(|baseline| baseline.version),
        Some(1)
    );
    // Unchanged against v1 (though v2 differs) is nothing to correct.
    assert_eq!(
        model.submit(topic()),
        Submission::Invalid(RelayField::Quote)
    );
    assert_eq!(
        found(model.issues.clone()),
        vec![(RelayField::Quote, en(Msg::NothingToCorrect))]
    );
    // A changed wording corrects v1, the version it started from.
    model.pin(&v2);
    model.edit(RelayEdit::Text(RelayField::Quote, "Yes, folder 1.".into()));
    let request = sent(model.submit(topic()));
    assert_eq!(
        (request.version, request.quote.as_str()),
        (1, "Yes, folder 1.")
    );
}

#[test]
fn a_correction_draft_keeps_the_wording_it_started_from_and_a_clean_one_follows_live_updates() {
    let v1 = correct_ctx(1, "Yes, folder one.");
    let v2 = correct_ctx(2, "Yes, folder 2.");
    let mut model = FormModel::<CorrectSpec>::default();
    assert!(model.following);
    assert_eq!(model.shown(&v2), CorrectSpec::initial(&v2));
    let v3 = correct_ctx(3, "Yes, folder 2b.");
    model.pin(&v1);
    model.edit(RelayEdit::Text(RelayField::Quote, "Yes, folder 1.".into()));
    assert_eq!(model.shown(&v2).quote, "Yes, folder 1.");
    assert_eq!(model.shown(&v2).baseline, Some(v1.wording.clone()));
    // A live correction and a read again (no conflict) keep the draft and
    // the wording it started from.
    model.observe_reload(0);
    model.pin(&v3);
    model.observe_reload(1);
    model.pin(&v3);
    assert_eq!(model.shown(&v3).quote, "Yes, folder 1.");
    assert_eq!(model.shown(&v3).baseline, Some(v1.wording.clone()));
    // Its request carries the version it started from, which the server
    // refuses as a conflict.
    model.edit(RelayEdit::Text(RelayField::Reason, "Misheard.".into()));
    let request = sent(model.submit(topic()));
    assert_eq!(
        (request.version, request.quote.as_str()),
        (1, "Yes, folder 1.")
    );
    let generation = model.generation;
    let _ = model.settle(generation, Err(conflict()));
    assert_eq!(
        model.status,
        Some(FormStatus::Conflict(crate::machine_text::CONFLICT.into()))
    );
    // Until a read again the conflicted draft stays as typed.
    model.observe_reload(1);
    assert_eq!(model.shown(&v3).quote, "Yes, folder 1.");
    // A read again forgets the conflicted command and starts over from the
    // wording on screen.
    model.observe_reload(2);
    assert_eq!(model.retry.request, None);
    assert!(model.following);
    assert_eq!(model.shown(&v3), CorrectSpec::initial(&v3));
}

#[test]
fn a_no_response_is_pinned_to_the_relay_it_was_started_for() {
    let first = NoResponseCtx {
        question: 1,
        latest_relay: 1,
    };
    let later = NoResponseCtx {
        question: 1,
        latest_relay: 2,
    };
    let mut model = FormModel::<NoResponseSpec>::default();
    // Untouched, the form names the latest relay on screen.
    assert_eq!(model.shown(&later).relay_or(&later), 2);
    model.pin(&first);
    model.edit(RelayEdit::Text(RelayField::CheckedOn, "2025-11-10".into()));
    // A later relay a live read shows does not retarget the draft.
    model.pin(&later);
    model.edit(RelayEdit::Text(
        RelayField::NoResponseReason,
        "No reply.".into(),
    ));
    assert_eq!(model.shown(&later).relay_or(&later), 1);
    assert_eq!(sent(model.submit(topic())).relay, 1);
}

#[test]
fn the_first_edit_pins_the_relay_a_no_response_is_drafted_for_until_a_conflict_and_a_reload() {
    let first = NoResponseCtx {
        question: 1,
        latest_relay: 1,
    };
    let later = NoResponseCtx {
        question: 1,
        latest_relay: 2,
    };
    let mut model = drafted::<NoResponseSpec>(&first, no_response_edits());
    // A live read and a read again (no conflict) showing relay 2 keep the
    // relay the draft was started for.
    model.observe_reload(0);
    model.pin(&later);
    model.observe_reload(1);
    model.pin(&later);
    assert_eq!(model.draft.relay, 1);
    assert_eq!(model.shown(&later).relay_or(&later), 1);
    let first_sent = sent(model.submit(topic()));
    assert_eq!(
        first_sent.relay, 1,
        "the relay the draft was pinned to, not the one now on screen"
    );
    let generation = model.generation;
    let _ = model.settle(generation, Err(conflict()));
    assert_eq!(
        model.status,
        Some(FormStatus::Conflict(crate::machine_text::CONFLICT.into()))
    );
    // Until a read again the conflicted draft and request keep relay 1.
    model.observe_reload(1);
    model.pin(&later);
    assert_eq!(model.draft.relay, 1);
    assert_eq!(
        model.retry.request.as_ref().map(|request| request.relay),
        Some(1)
    );
    // Only a read again after the conflict drafts anew, at the latest relay.
    model.observe_reload(2);
    assert_eq!(model.retry.request, None);
    model.pin(&later);
    for edit in no_response_edits() {
        model.edit(edit);
    }
    assert_eq!(model.draft.relay, 2);
    let fresh = sent(model.submit(topic()));
    assert_eq!(fresh.relay, 2, "a new draft for the latest relay");
    assert_ne!(fresh.command_id, first_sent.command_id);
    // On the screen: a live read and a read again showing relay 2 leave the
    // note naming the relay the draft is pinned to; the conflict is said in
    // the form; only a read again after it drafts anew at relay 2.
    let (mut dom, probe) = area_dom(relay(vec![relayed_question(1, 1)]));
    let forms = forms_of(&dom, probe);
    let slot = dom.in_runtime(|| forms.no_response.slot(number_key(1)));
    let base = no_response_base(1);
    let note = |relay: u64| {
        format!(
            "<p id=\"{base}-note\" class=\"form-note\">{}</p>",
            esc(&en(Msg::NoResponseHelp { relay }))
        )
    };
    dom.in_runtime(|| {
        let mut open = slot.on_demand;
        open.write().opened();
        let mut model = slot.model;
        let mut model = model.write();
        model.pin(&first);
        for edit in no_response_edits() {
            model.edit(edit);
        }
    });
    let both = relay(vec![relayed_question(1, 2)]);
    apply_read(&mut dom, probe, both.clone(), false);
    apply_read(&mut dom, probe, both.clone(), true);
    let page = html(&mut dom);
    assert!(page.contains("id=\"client-question-relay-2\""), "{page}");
    assert!(page.contains(&note(1)), "{page}");
    assert!(!page.contains(&note(2)), "{page}");
    let first_sent = dom.in_runtime(|| {
        let mut model = slot.model;
        let mut model = model.write();
        let request = sent(model.submit(topic()));
        let generation = model.generation;
        let _ = model.settle(generation, Err(conflict()));
        request
    });
    assert_eq!(first_sent.relay, 1);
    let page = html(&mut dom);
    let region = between(&page, &format!("id=\"{base}-form\""), "</form>");
    let rejected = en(FormStatus::Conflict(crate::machine_text::CONFLICT.into()).message());
    assert!(region.contains(&esc(&rejected)), "{region}");
    assert!(page.contains(&note(1)), "until a read again: {page}");
    apply_read(&mut dom, probe, both, true);
    let page = html(&mut dom);
    assert!(
        page.contains(&note(2)),
        "the read again after the conflict: {page}"
    );
    let fresh = dom.in_runtime(|| {
        let mut model = slot.model;
        let mut model = model.write();
        assert_eq!(model.retry.request, None);
        model.pin(&later);
        for edit in no_response_edits() {
            model.edit(edit);
        }
        sent(model.submit(topic()))
    });
    assert_eq!(fresh.relay, 2, "a new draft for the latest relay");
    assert_ne!(fresh.command_id, first_sent.command_id);
}

#[test]
fn a_live_version_change_of_a_marked_record_is_no_member_edit() {
    let read = targets();
    let listed = candidates(&read);
    let mut model = drafted::<AnswerSpec>(
        &1,
        said_edits()
            .into_iter()
            .chain([checked(&listed[1])])
            .collect(),
    );
    prepare_statement_submit(&mut model, &listed);
    let original = sent(model.submit(topic()));
    let generation = model.generation;
    let _ = model.settle(generation, Err(lost()));
    assert!(model.retry.unknown);
    // A live read moves the marked claim to v3: the same submit sends the
    // retained request byte for byte (no edit of the member's).
    let mut moved = read.clone();
    moved.claims[1].version = 3;
    let now = candidates(&moved);
    model.pin(&1);
    prepare_statement_submit(&mut model, &now);
    let again = sent(model.submit(topic()));
    assert_eq!(again, original);
    assert_eq!(
        serde_json::to_string(&again).expect("serializes"),
        serde_json::to_string(&original).expect("serializes")
    );
    let generation = model.generation;
    let _ = model.settle(generation, Err(lost()));
    // The member unchecks the record: an edit, nothing is sent.
    model.pin(&1);
    model.edit(RelayEdit::Mark {
        place: 1,
        mark: now[1].mark,
        checked: false,
    });
    prepare_statement_submit(&mut model, &now);
    assert_eq!(model.submit(topic()), Submission::Edited);
    assert_eq!(model.status, Some(FormStatus::UnconfirmedEdited));
    // Checking it again reverts the edit: whatever version the screen
    // shows now, the retained selection comes back and the same submit
    // sends the retained request byte for byte.
    model.edit(checked(&now[1]));
    prepare_statement_submit(&mut model, &now);
    let reverted = sent(model.submit(topic()));
    assert_eq!(
        serde_json::to_string(&reverted).expect("serializes"),
        serde_json::to_string(&original).expect("serializes")
    );
    let generation = model.generation;
    let _ = model.settle(generation, Err(lost()));
    // A real divergence (another record marked too) is still an edit.
    model.edit(checked(&now[0]));
    prepare_statement_submit(&mut model, &now);
    assert_eq!(model.submit(topic()), Submission::Edited);
    assert_eq!(model.status, Some(FormStatus::UnconfirmedEdited));
}

/// A claim recorded after the marks were sent: listed before the invariant
/// and the decision, it moves both one place down.
fn with_new_claim(read: &ClientContextCandidatesWire) -> ClientContextCandidatesWire {
    let mut grown = read.clone();
    grown.claims.push(ClientClaimCandidateWire {
        claim_id: Uuid::from_u128(12),
        version: 1,
        text: "Folders older than a year are deleted".into(),
        state: "Uncertainty".into(),
    });
    grown
}

#[test]
fn rechecking_a_mark_after_a_new_record_moved_the_list_resends_the_original_order() {
    let read = targets();
    let listed = candidates(&read);
    let (invariant, decision) = (listed[2].clone(), listed[3].clone());
    let mut model = drafted::<AnswerSpec>(
        &1,
        said_edits()
            .into_iter()
            .chain([checked(&invariant), checked(&decision)])
            .collect(),
    );
    prepare_statement_submit(&mut model, &listed);
    let original = sent(model.submit(topic()));
    assert_eq!(original.changes, vec![invariant.mark, decision.mark]);
    let generation = model.generation;
    let _ = model.settle(generation, Err(lost()));
    assert!(model.retry.unknown);
    // A live read lists a new claim first: the marked records move from
    // places 2 and 3 to 3 and 4.
    let now = candidates(&with_new_claim(&read));
    assert_eq!((now[3].mark, now[4].mark), (invariant.mark, decision.mark));
    // The member unchecks the invariant: an edit, nothing is sent.
    model.pin(&1);
    model.edit(RelayEdit::Mark {
        place: now[3].place,
        mark: now[3].mark,
        checked: false,
    });
    prepare_statement_submit(&mut model, &now);
    assert_eq!(model.submit(topic()), Submission::Edited);
    assert_eq!(model.status, Some(FormStatus::UnconfirmedEdited));
    // Checking it again (at its new place, after the decision still checked
    // at its old one) restores the exact selection sent: the same submit
    // sends the retained request byte for byte, in its order.
    model.edit(checked(&now[3]));
    prepare_statement_submit(&mut model, &now);
    let reverted = sent(model.submit(topic()));
    assert_eq!(bytes(&reverted), bytes(&original), "the identical bytes");
    let generation = model.generation;
    let _ = model.settle(generation, Err(lost()));
    // Positive control: a selection that differs is still an edit.
    model.edit(RelayEdit::Mark {
        place: now[4].place,
        mark: now[4].mark,
        checked: false,
    });
    prepare_statement_submit(&mut model, &now);
    assert_eq!(model.submit(topic()), Submission::Edited);
}

#[test]
fn only_a_definite_refusal_releases_a_kept_request() {
    let mut model = drafted::<PoseSpec>(
        &(),
        vec![RelayEdit::Text(RelayField::Question, "Folders?".into())],
    );
    let first = sent(model.submit(topic()));
    // An unknown outcome and a network failure keep it.
    for failure in [
        lost(),
        ServerFnError::new(crate::machine_text::SERVICE_UNAVAILABLE),
    ] {
        let generation = model.generation;
        let _ = model.settle(generation, Err(failure));
        assert!(model.unsettled());
        assert_eq!(model.retry.request.as_ref(), Some(&first));
        assert_eq!(sent(model.submit(topic())), first);
    }
    // A definite refusal releases it: the next submit is a new command.
    let generation = model.generation;
    let _ = model.settle(
        generation,
        Err(ServerFnError::new(
            "Only a person can record client questions and answers.",
        )),
    );
    assert!(!model.unsettled());
    assert_eq!(model.retry.request, None);
    assert_eq!(
        model.status,
        Some(FormStatus::Rejected(
            "Only a person can record client questions and answers.".into()
        ))
    );
    let next = sent(model.submit(topic()));
    assert_ne!(next.command_id, first.command_id);
    assert_eq!(next.question, first.question);
}

/// An unknown outcome keeps its exact request through a read again. After a
/// conflict the same input keeps its command id until an explicit read again
/// (a live read changes nothing); that discards the conflicted draft, and
/// the same input submitted after it is a new command.
fn conflict_then_reload<S: FormSpec>(ctx: &S::Ctx, edits: Vec<S::Edit>)
where
    S::Edit: Clone,
    S::Request: PartialEq,
{
    use crate::command::Command;
    let mut model = drafted::<S>(ctx, edits.clone());
    model.observe_reload(3);
    let first = sent(model.submit(topic()));
    let generation = model.generation;
    let _ = model.settle(generation, Err(lost()));
    model.observe_reload(4);
    assert_eq!(model.retry.request.as_ref(), Some(&first));
    assert_eq!(sent(model.submit(topic())), first);
    let generation = model.generation;
    let _ = model.settle(generation, Err(conflict()));
    assert!(model.retry.conflicted);
    assert_eq!(
        model.status,
        Some(FormStatus::Conflict(crate::machine_text::CONFLICT.into()))
    );
    // Without a read again the same input keeps its command id.
    assert_eq!(sent(model.submit(topic())), first);
    let generation = model.generation;
    let _ = model.settle(generation, Err(conflict()));
    // A live read leaves it as it is.
    model.observe_reload(4);
    assert!(model.retry.conflicted);
    assert_eq!(model.retry.request.as_ref(), Some(&first));
    model.observe_reload(5);
    assert!(!model.retry.conflicted);
    assert_eq!(model.retry.request, None);
    assert_eq!(model.status, None);
    assert_eq!(model.draft, S::Draft::default(), "the draft is discarded");
    // The same input after the read again is a new command.
    model.pin(ctx);
    for edit in edits {
        model.edit(edit);
    }
    let fresh = sent(model.submit(topic()));
    assert_ne!(fresh.command_id(), first.command_id());
    assert_eq!(fresh.with_command_id(first.command_id()), first);
}

#[test]
fn only_a_reload_after_a_conflict_starts_a_new_question_command() {
    conflict_then_reload::<PoseSpec>(
        &(),
        vec![RelayEdit::Text(RelayField::Question, "Folders?".into())],
    );
}

#[test]
fn only_a_reload_after_a_conflict_starts_a_new_answer_command() {
    conflict_then_reload::<AnswerSpec>(&1, said_edits());
}

#[test]
fn only_a_reload_after_a_conflict_starts_a_new_opinion_command() {
    conflict_then_reload::<OpinionSpec>(&(), said_edits());
}

#[test]
fn only_a_reload_after_a_conflict_starts_new_correction_and_later_statement_commands() {
    conflict_then_reload::<CorrectSpec>(
        &correct_ctx(1, "Yes."),
        vec![
            RelayEdit::Text(RelayField::Quote, "Yes, all.".into()),
            RelayEdit::Text(RelayField::Reason, "Misheard.".into()),
        ],
    );
    conflict_then_reload::<LaterSpec>(&1, said_edits());
}

#[test]
fn only_a_reload_after_a_conflict_starts_new_relay_and_no_response_commands() {
    conflict_then_reload::<RelaySpec>(
        &1,
        vec![
            RelayEdit::Text(RelayField::Channel, "call".into()),
            RelayEdit::Text(RelayField::RelayedOn, "2025-11-03".into()),
        ],
    );
    conflict_then_reload::<NoResponseSpec>(
        &NoResponseCtx {
            question: 1,
            latest_relay: 1,
        },
        vec![
            RelayEdit::Text(RelayField::CheckedOn, "2025-11-10".into()),
            RelayEdit::Text(RelayField::NoResponseReason, "No reply.".into()),
        ],
    );
}

// ── The success sentences ──────────────────────────────────────────────────

fn result(question: u64, statement: Option<u64>) -> ClientRelayResultWire {
    ClientRelayResultWire {
        question,
        statement,
        cursor: "c".into(),
        context_topic_version: None,
    }
}

#[test]
fn results_say_what_was_recorded_and_failures_follow_the_shared_rules() {
    assert_eq!(
        en(RelayReceipt::Posed(result(2, None)).outcome()),
        "Question 2 saved. No client answer is recorded yet."
    );
    assert_eq!(
        en(RelayReceipt::Answered(result(1, Some(3))).outcome()),
        "Client answer recorded for question 1 as statement 3."
    );
    let mut marked = result(1, Some(3));
    marked.context_topic_version = Some(6);
    assert_eq!(
        en(RelayReceipt::Answered(marked).outcome()),
        "Client answer recorded for question 1 as statement 3. It changed the existing context at Topic v6."
    );
    // Failures: the shared status line; a server refusal in its own words.
    for (error, expected) in [
        (
            conflict(),
            FormStatus::Conflict(crate::machine_text::CONFLICT.into()),
        ),
        (
            ServerFnError::new("not found"),
            FormStatus::Rejected("Topic unavailable".into()),
        ),
        (lost(), FormStatus::Unknown),
        (
            ServerFnError::new("Topic workbench unavailable"),
            FormStatus::Unknown,
        ),
        (
            ServerFnError::new(crate::machine_text::SERVICE_UNAVAILABLE),
            FormStatus::Unknown,
        ),
        (
            ServerFnError::new("There is no such client question in this topic."),
            FormStatus::Rejected("There is no such client question in this topic.".into()),
        ),
    ] {
        let mut model = drafted::<PoseSpec>(
            &(),
            vec![RelayEdit::Text(RelayField::Question, "Q?".into())],
        );
        let _ = sent(model.submit(topic()));
        let generation = model.generation;
        let _ = model.settle(generation, Err(error));
        assert_eq!(model.status, Some(expected));
    }
}

#[test]
fn an_opinion_result_says_its_statement_and_any_context_change() {
    let opinion = |context_topic_version| ClientOpinionResultWire {
        statement: 4,
        cursor: "c".into(),
        context_topic_version,
    };
    assert_eq!(
        en(RelayReceipt::Opinion(opinion(None)).outcome()),
        "Client opinion recorded as statement 4."
    );
    assert_eq!(
        en(RelayReceipt::Opinion(opinion(Some(6))).outcome()),
        "Client opinion recorded as statement 4. It changed the existing context at Topic v6."
    );
}

#[test]
fn correction_and_later_statement_results_say_what_was_recorded() {
    let corrected = |context_topic_version| ClientCorrectionResultWire {
        statement: 1,
        version: 2,
        cursor: "c".into(),
        context_topic_version,
    };
    let later = |context_topic_version| ClientSupersessionResultWire {
        statement: 2,
        supersedes: 1,
        cursor: "c".into(),
        context_topic_version,
    };
    assert_eq!(
        en(RelayReceipt::Corrected(corrected(None)).outcome()),
        "Statement 1 corrected to wording v2."
    );
    assert_eq!(
        en(RelayReceipt::Corrected(corrected(Some(7))).outcome()),
        "Statement 1 corrected to wording v2. It advanced the existing context at Topic v7."
    );
    assert_eq!(
        en(RelayReceipt::Later(later(None)).outcome()),
        "The client's later statement is recorded as statement 2; it supersedes statement 1."
    );
    assert_eq!(
        en(RelayReceipt::Later(later(Some(8))).outcome()),
        "The client's later statement is recorded as statement 2; it supersedes statement 1. It advanced the existing context at Topic v8."
    );
}

#[test]
fn relay_and_no_response_results_say_what_was_recorded_and_failures_follow_the_shared_rules() {
    assert_eq!(
        en(RelayReceipt::Relayed(ClientQuestionRelayedResultWire {
            question: 1,
            relay: 2,
            cursor: "c".into()
        })
        .outcome()),
        "Relay 2 recorded for question 1."
    );
    assert_eq!(
        en(RelayReceipt::NoResponse(NoResponseReceipt {
            result: ClientNoResponseResultWire { question: 1, no_response: 3, cursor: "c".into() },
            relay: 2,
        })
        .outcome()),
        "No response recorded for question 1 after relay 2. It is not an answer, an agreement or an acceptance."
    );
    // The refusals that name no field are the status line, in the server's
    // own words.
    for message in [
        "No response is already recorded for the latest relay of this question. Record a new relay first.",
        "A client answer to this question is already recorded; record no response only for an unanswered question.",
        "Record that this question was relayed to the client before recording no response.",
    ] {
        assert_eq!(NoResponseSpec::server_field(message), None, "{message}");
        assert_eq!(RelaySpec::server_field(message), None, "{message}");
    }
}

// ── The forms on the screen ────────────────────────────────────────────────

#[derive(Clone, Copy)]
struct Probe {
    shown: Signal<bool>,
    frame: Signal<Option<TopicFrameState>>,
}

/// The client relay screen (while [`Probe::shown`]) in a frame whose client
/// relay read is `data`, the shell naming `handle`; the frame watches the
/// read as the topic frame does ([`use_client_relay_reload`]).
#[component]
fn AreaHarness(data: ClientRelayWire, handle: Option<String>) -> Element {
    let probe = use_context::<Probe>();
    use_context_provider(|| {
        handle.clone().map(|handle| SignedInWire {
            handle: Some(handle),
        })
    });
    let frame = crate::test_support::provide_frame_client_relay(
        &fixtures::topic_data(vec![]),
        Some(data),
        None,
    );
    use_client_relay_reload(frame.client_relay_forms, frame.client_relay);
    use_hook(|| {
        let mut handed = probe.frame;
        handed.set(Some(frame.clone()));
    });
    rsx! {
        if (probe.shown)() {
            crate::client_relay_area::ClientRelayArea { topic_id: topic().to_string() }
        }
    }
}

fn area_dom_as(data: ClientRelayWire, handle: Option<&str>) -> (VirtualDom, Probe) {
    let mut dom = VirtualDom::new_with_props(
        AreaHarness,
        AreaHarnessProps {
            data,
            handle: handle.map(str::to_owned),
        },
    );
    crate::test_support::provide_frame_roots(&mut dom);
    let probe = dom.in_scope(ScopeId::ROOT, || Probe {
        shown: Signal::new(true),
        frame: Signal::new(None),
    });
    dom.provide_root_context(probe);
    dom.rebuild_in_place();
    settle(&mut dom);
    (dom, probe)
}

fn area_dom(data: ClientRelayWire) -> (VirtualDom, Probe) {
    area_dom_as(data, None)
}

fn forms_of(dom: &VirtualDom, probe: Probe) -> ClientRelayForms {
    dom.in_runtime(|| probe.frame.peek().clone())
        .expect("the frame")
        .client_relay_forms
}

/// The frame's client relay read now says `data` (a live update applied;
/// with `reload`, an explicit read again).
fn apply_read(dom: &mut VirtualDom, probe: Probe, data: ClientRelayWire, reload: bool) {
    set_read(dom, probe, data, reload);
    settle(dom);
}

/// [`apply_read`] before the screen draws it.
fn set_read(dom: &mut VirtualDom, probe: Probe, data: ClientRelayWire, reload: bool) {
    let frame = dom
        .in_runtime(|| probe.frame.peek().clone())
        .expect("the frame");
    dom.in_runtime(|| {
        let mut state = frame.client_relay.state;
        let generation = state
            .peek()
            .last
            .as_ref()
            .map_or(0, |snapshot| snapshot.reload);
        state.write().last = Some(Rc::new(PanelSnapshot {
            data: Rc::new(data),
            cursor: "c9".into(),
            minimum: None,
            reload: generation + u64::from(reload),
        }));
    });
}

/// The elements drawn, by their `id`.
type Drawn = BTreeMap<String, dioxus::dioxus_core::ElementId>;

/// Notes each element `mutations` set an `id` on.
fn note(mutations: dioxus::dioxus_core::Mutations, drawn: &mut Drawn) {
    for edit in mutations.edits {
        if let dioxus::dioxus_core::Mutation::SetAttribute {
            name: "id",
            value: dioxus::dioxus_core::AttributeValue::Text(value),
            id,
            ..
        } = edit
        {
            drawn.insert(value, id);
        }
    }
}

/// [`settle`], noting what is drawn.
fn settle_noting(dom: &mut VirtualDom, drawn: &mut Drawn) {
    for _ in 0..8 {
        note(dom.render_immediate_to_vec(), drawn);
    }
}

/// [`area_dom`] whose elements are known by their `id`.
fn noted_area_dom(data: ClientRelayWire) -> (VirtualDom, Probe, Drawn) {
    let mut dom = VirtualDom::new_with_props(AreaHarness, AreaHarnessProps { data, handle: None });
    crate::test_support::provide_frame_roots(&mut dom);
    let probe = dom.in_scope(ScopeId::ROOT, || Probe {
        shown: Signal::new(true),
        frame: Signal::new(None),
    });
    dom.provide_root_context(probe);
    let mut drawn = Drawn::new();
    note(dom.rebuild_to_vec(), &mut drawn);
    settle_noting(&mut dom, &mut drawn);
    (dom, probe, drawn)
}

/// What a person does to an element.
enum Act {
    Click,
    Escape,
    Submit,
    /// Chooses the option of a select whose value is this.
    Choose(String),
}

/// Does `act` to the element drawn with `id`, then draws what follows.
fn act(dom: &mut VirtualDom, drawn: &mut Drawn, id: &str, act: Act) {
    use dioxus::html::{
        Code, Location, Modifiers, PlatformEventData, SerializedFormData,
        SerializedHtmlEventConverter, SerializedKeyboardData, SerializedMouseData,
    };
    dioxus::html::set_event_converter(Box::new(SerializedHtmlEventConverter));
    let element = *drawn.get(id).unwrap_or_else(|| panic!("{id} is not drawn"));
    let (name, data) = match act {
        Act::Click => (
            "click",
            PlatformEventData::new(Box::new(SerializedMouseData::default())),
        ),
        Act::Escape => (
            "keydown",
            PlatformEventData::new(Box::new(SerializedKeyboardData::new(
                Key::Escape,
                Code::Escape,
                Location::Standard,
                false,
                Modifiers::empty(),
                false,
            ))),
        ),
        Act::Submit => (
            "submit",
            PlatformEventData::new(Box::new(SerializedFormData::new(String::new(), Vec::new()))),
        ),
        Act::Choose(value) => (
            "change",
            PlatformEventData::new(Box::new(SerializedFormData::new(value, Vec::new()))),
        ),
    };
    dom.runtime()
        .handle_event(name, Event::new(Rc::new(data), true).into_any(), element);
    settle_noting(dom, drawn);
}

/// The focus moves asked for since the last call.
fn focus_asked() -> Vec<crate::section_scroll::FocusRequest> {
    crate::section_scroll::FOCUS_REQUESTS.with(|asked| asked.borrow_mut().drain(..).collect())
}

/// Pins `ctx` in `slot`'s model, applies `edits` and submits it, then loses
/// the answer: the request whose outcome is unknown.
fn lose<S: FormSpec>(
    dom: &mut VirtualDom,
    slot: FormSlot<S>,
    ctx: &S::Ctx,
    edits: Vec<S::Edit>,
) -> S::Request {
    let request = dom.in_runtime(|| {
        let mut model = slot.model;
        let mut model = model.write();
        model.pin(ctx);
        for edit in edits {
            model.edit(edit);
        }
        let request = sent(model.submit(topic()));
        let generation = model.generation;
        let _ = model.settle(generation, Err(lost()));
        assert!(model.retry.unknown);
        request
    });
    settle(dom);
    request
}

fn no_response_edits() -> Vec<RelayEdit> {
    vec![
        RelayEdit::Text(RelayField::CheckedOn, "2025-11-10".into()),
        RelayEdit::Text(RelayField::NoResponseReason, "No reply.".into()),
    ]
}

/// The blocked reason beside the opening button of form `base`, if any.
fn reason_of(html: &str, base: &str) -> Option<String> {
    let start = html.find(&format!("id=\"{base}-toggle-reason\""))?;
    let rest = &html[start..];
    let text = &rest[rest.find('>')? + 1..];
    Some(text[..text.find('<')?].to_owned())
}

#[test]
fn a_correction_is_blocked_for_a_member_who_did_not_record_it() {
    assert_eq!(
        recorder_block(Some("consultant"), "owner"),
        Some(Msg::ClientNotRecorder)
    );
    assert_eq!(recorder_block(None, "owner"), None);
    assert_eq!(recorder_block(Some("owner"), "owner"), None);
    assert_eq!(
        en(Msg::ClientNotRecorder),
        "Only the member who recorded this client statement can correct it."
    );
    let data = relay(vec![question(1, vec![answer(1)])]);
    let base = correct_base(1);
    // Another member: the opening button says why and does not open.
    let (mut dom, probe) = area_dom_as(data.clone(), Some("consultant"));
    let page = html(&mut dom);
    assert_eq!(
        reason_of(&page, &base),
        Some(en(Msg::ClientNotRecorder)),
        "{page}"
    );
    assert!(
        between(&page, &format!("id=\"{base}-toggle\""), ">").contains("aria-disabled=\"true\""),
        "{page}"
    );
    // The reason is said once, beside the opening button; the form's own
    // submit names it instead of saying it again.
    assert_reason_said_once(&page, &base);
    assert_eq!(
        page.matches(&en(Msg::ClientNotRecorder)).count(),
        1,
        "{page}"
    );
    // The later statement is anyone's.
    assert_eq!(reason_of(&page, &later_base(1)), None);
    // Unconfirmed, the correction stays confirmable by the same submit.
    let slot = dom.in_runtime(|| forms_of(&dom, probe).correct.slot(number_key(1)));
    let request = lose(
        &mut dom,
        slot,
        &CorrectCtx::of(&crate::client_relay_area::Statement::answer(&answer(1))),
        vec![
            RelayEdit::Text(RelayField::Quote, "Yes, folder one.".into()),
            RelayEdit::Text(RelayField::Reason, "Misheard.".into()),
        ],
    );
    let page = html(&mut dom);
    assert_eq!(reason_of(&page, &base), None, "{page}");
    let again = dom.in_runtime(|| {
        let mut model = slot.model;
        let submission = model.write().submit(topic());
        sent(submission)
    });
    assert_eq!(again, request);
    // The recorder, and a shell without a handle: no reason.
    for handle in [Some("owner"), None] {
        let (mut dom, _) = area_dom_as(data.clone(), handle);
        let page = html(&mut dom);
        assert_eq!(reason_of(&page, &base), None, "{handle:?}: {page}");
        assert!(page.contains(&format!("id=\"{base}-toggle\"")), "{page}");
    }
}

#[test]
fn sibling_forms_wait_for_an_unconfirmed_request_on_the_same_record() {
    let data = relay(vec![relayed_question(2, 1), relayed_question(1, 1)]);
    let (mut dom, probe) = area_dom(data);
    let forms = forms_of(&dom, probe);
    // Positive control: nothing unconfirmed, nothing waits.
    let page = html(&mut dom);
    for base in [
        answer_base(1),
        relay_base(1),
        no_response_base(1),
        answer_base(2),
    ] {
        assert_eq!(reason_of(&page, &base), None, "{base}: {page}");
    }
    let slot = dom.in_runtime(|| forms.answer.slot(number_key(1)));
    let _ = lose(&mut dom, slot, &1, said_edits());
    let page = html(&mut dom);
    let waiting = en(Msg::ConfirmEarlierFirst);
    assert_eq!(waiting, "Confirm the earlier request on this record first.");
    assert_eq!(
        reason_of(&page, &relay_base(1)),
        Some(waiting.clone()),
        "{page}"
    );
    assert_eq!(
        reason_of(&page, &no_response_base(1)),
        Some(waiting.clone()),
        "{page}"
    );
    // Each waiting form says why once, beside its opening button, whether
    // its form is open or not.
    for base in [relay_base(1), no_response_base(1)] {
        assert_reason_said_once(&page, &base);
    }
    assert_eq!(page.matches(&waiting).count(), 2, "{page}");
    // Positive control: the unconfirmed form's own submit is not blocked.
    assert!(
        !between(&page, &format!("id=\"{}-submit\"", answer_base(1)), ">")
            .contains("aria-disabled"),
        "{page}"
    );
    // The unconfirmed form itself stays usable; another question is free.
    assert_eq!(reason_of(&page, &answer_base(1)), None, "{page}");
    for base in [answer_base(2), relay_base(2), no_response_base(2)] {
        assert_eq!(reason_of(&page, &base), None, "{base}: {page}");
    }
    // A statement's two forms wait for each other the same way.
    let data = relay(vec![question(1, vec![answer(1), answer(2)])]);
    let (mut dom, probe) = area_dom_as(data, Some("owner"));
    let forms = forms_of(&dom, probe);
    // A correction drafted before the later statement was lost.
    let correct = dom.in_runtime(|| forms.correct.slot(number_key(1)));
    dom.in_runtime(|| {
        let mut model = correct.model;
        let mut model = model.write();
        model.pin(&correct_ctx(1, "Yes, folder 1 too.\nAll of them."));
        model.edit(RelayEdit::Text(
            RelayField::Reason,
            "The date was mistyped.".into(),
        ));
    });
    let slot = dom.in_runtime(|| forms.later.slot(number_key(1)));
    let request = lose(&mut dom, slot, &1, said_edits());
    let page = html(&mut dom);
    assert_eq!(
        reason_of(&page, &correct_base(1)),
        Some(waiting.clone()),
        "{page}"
    );
    assert_reason_said_once(&page, &correct_base(1));
    assert_eq!(page.matches(&waiting).count(), 1, "{page}");
    assert_eq!(reason_of(&page, &correct_base(2)), None, "{page}");
    let kept = |dom: &VirtualDom| dom.in_runtime(|| correct.model.peek().draft.reason.clone());
    assert_eq!(kept(&dom), "The date was mistyped.", "the draft waits too");
    // Once the later statement is confirmed, the correction opens again
    // with its draft.
    let generation = dom.in_runtime(|| slot.model.peek().generation);
    dom.in_scope(ScopeId::ROOT, || {
        forms.later.answered(
            number_key(1),
            generation,
            &later_base(1),
            &request,
            Ok(ClientSupersessionResultWire {
                statement: 3,
                supersedes: 1,
                cursor: "c".into(),
                context_topic_version: None,
            }),
        )
    });
    let page = html(&mut dom);
    assert_eq!(reason_of(&page, &correct_base(1)), None, "{page}");
    assert_eq!(kept(&dom), "The date was mistyped.");
}

/// A blocked form says why once, beside its opening button: its submit
/// button is blocked and described by that sentence (then by its note), and
/// the form, open or not, draws no second sentence.
fn assert_reason_said_once(page: &str, base: &str) {
    assert!(
        !page.contains(&format!("id=\"{base}-submit-reason\"")),
        "{base}: {page}"
    );
    let submit = between(page, &format!("id=\"{base}-submit\""), ">");
    assert!(submit.contains("aria-disabled=\"true\""), "{submit}");
    assert!(
        submit.contains(&format!(
            "aria-describedby=\"{base}-toggle-reason {base}-note\""
        )),
        "{submit}"
    );
}

/// Opens the form of `on_demand` with the success sentence of its last
/// record beside its opening button.
fn open_with_sentence(dom: &VirtualDom, on_demand: Signal<OnDemand>) {
    dom.in_runtime(|| {
        let mut on_demand = on_demand;
        let mut state = on_demand.write();
        state.open = true;
        state.recorded = true;
    });
}

/// Pins `ctx` in `slot`'s model, applies `edits` and submits it: nothing is
/// sent and the form shows its problems.
fn refuse<S: FormSpec>(dom: &VirtualDom, slot: FormSlot<S>, ctx: &S::Ctx, edits: Vec<S::Edit>) {
    dom.in_runtime(|| {
        let mut model = slot.model;
        let mut model = model.write();
        model.pin(ctx);
        for edit in edits {
            model.edit(edit);
        }
        assert!(matches!(model.submit(topic()), Submission::Invalid(_)));
    });
}

#[test]
fn every_id_on_the_client_relay_screen_is_unique_with_all_nine_forms_open() {
    let mut read = records_read();
    read.result_relays = vec![result_relay(
        1,
        vec![response(1, ClientReviewOutcomeWire::Accepted)],
    )];
    let statement_2 = CorrectCtx {
        statement: 2,
        wording: wording(1, "Yes, folder 2 too.\nAll of them."),
    };
    let result_ctx = Some(ResultCtx::of(&official(1, None)));
    let bases = [
        POSE_BASE.to_owned(),
        OPINION_BASE.to_owned(),
        answer_base(1),
        relay_base(1),
        no_response_base(1),
        correct_base(2),
        later_base(2),
        RESULT_BASE.to_owned(),
        review_base(1),
    ];
    // A member who did not record statement 2: its correction waits.
    let screen = || {
        let (dom, probe) = area_dom_as(read.clone(), Some("consultant"));
        let forms = forms_of(&dom, probe);
        let slots = dom.in_runtime(|| {
            (
                forms.pose.slot(Uuid::nil()),
                forms.opinion.slot(Uuid::nil()),
                forms.answer.slot(number_key(1)),
                forms.relay.slot(number_key(1)),
                forms.no_response.slot(number_key(1)),
                forms.correct.slot(number_key(2)),
                forms.later.slot(number_key(2)),
                forms.result.slot(Uuid::nil()),
                forms.review.slot(number_key(1)),
            )
        });
        let (pose, opinion, answer, relay, no_response, correct, later, result, review) = slots;
        for on_demand in [
            pose.on_demand,
            opinion.on_demand,
            answer.on_demand,
            relay.on_demand,
            no_response.on_demand,
            correct.on_demand,
            later.on_demand,
            result.on_demand,
            review.on_demand,
        ] {
            open_with_sentence(&dom, on_demand);
        }
        (dom, slots)
    };
    let assert_unique = |page: &str| {
        // Positive controls: every form is drawn with its success sentence
        // and its fields, and the records with theirs.
        for base in &bases {
            for suffix in ["outcome", "form", "form-element", "submit"] {
                assert!(
                    page.contains(&format!("id=\"{base}-{suffix}\"")),
                    "{base}-{suffix}: {page}"
                );
            }
        }
        for id in [
            RelayField::Outcome.id(&review_base(1)),
            "client-review-1-outcome".to_owned(),
            "client-result-relay-1-response".to_owned(),
            "client-statement-2".to_owned(),
            "client-question-1".to_owned(),
        ] {
            assert!(page.contains(&format!("id=\"{id}\"")), "{id}: {page}");
        }
        assert_eq!(
            crate::test_support::repeated_ids(page),
            Vec::<String>::new(),
            "{page}"
        );
    };

    // Every form refused before sending, its problems shown.
    let (mut dom, slots) = screen();
    let (pose, opinion, answer, relay, no_response, correct, later, result, review) = slots;
    settle(&mut dom);
    refuse(&dom, pose, &(), vec![]);
    refuse(&dom, opinion, &(), vec![]);
    refuse(&dom, answer, &1, vec![]);
    refuse(&dom, relay, &1, vec![]);
    refuse(
        &dom,
        no_response,
        &NoResponseCtx {
            question: 1,
            latest_relay: 1,
        },
        vec![],
    );
    refuse(&dom, correct, &statement_2, vec![]);
    refuse(&dom, later, &2, vec![]);
    refuse(&dom, result, &result_ctx, vec![]);
    refuse(
        &dom,
        review,
        &review_ctx(1),
        vec![RelayEdit::Text(
            RelayField::Outcome,
            "conditionally_accepted".into(),
        )],
    );
    let page = html(&mut dom);
    for base in &bases {
        assert!(
            page.contains(&format!("id=\"{base}-status\"")),
            "{base}: {page}"
        );
    }
    assert!(
        page.matches("class=\"input-control__error\"").count() >= bases.len(),
        "{page}"
    );
    assert_eq!(
        reason_of(&page, &correct_base(2)),
        Some(en(Msg::ClientNotRecorder))
    );
    assert_unique(&page);

    // Five requests unconfirmed; the forms of the same records wait.
    let (mut dom, slots) = screen();
    let (pose, opinion, answer, _, _, _, later, result, _) = slots;
    let _ = lose(
        &mut dom,
        pose,
        &(),
        vec![RelayEdit::Text(RelayField::Question, "Folders?".into())],
    );
    let _ = lose(&mut dom, opinion, &(), said_edits());
    let _ = lose(&mut dom, answer, &1, said_edits());
    let _ = lose(&mut dom, later, &2, said_edits());
    let _ = lose(&mut dom, result, &result_ctx, result_edits());
    let page = html(&mut dom);
    assert_eq!(page.matches(&en(Msg::FormUnknown)).count(), 5, "{page}");
    let waiting = en(Msg::ConfirmEarlierFirst);
    for base in [relay_base(1), no_response_base(1), review_base(1)] {
        assert_eq!(reason_of(&page, &base), Some(waiting.clone()), "{base}");
        assert_reason_said_once(&page, &base);
    }
    assert_reason_said_once(&page, &correct_base(2));
    assert_unique(&page);
}

#[test]
fn an_unconfirmed_later_statement_stays_offered_after_the_read_shows_it_superseded() {
    let data = relay(vec![question(1, vec![answer(1)])]);
    let (mut dom, probe) = area_dom(data);
    let forms = forms_of(&dom, probe);
    let slot = dom.in_runtime(|| forms.later.slot(number_key(1)));
    let request = lose(&mut dom, slot, &1, said_edits());
    // The read shows statement 1 superseded by 2.
    let mut superseded = answer(1);
    superseded.superseded_by = Some(2);
    let mut successor = answer(2);
    successor.supersedes = Some(ClientSupersedesWire {
        statement: 1,
        context_topic_version: None,
    });
    apply_read(
        &mut dom,
        probe,
        relay(vec![question(
            1,
            vec![superseded.clone(), successor.clone()],
        )]),
        false,
    );
    let page = html(&mut dom);
    let base = later_base(1);
    assert!(page.contains(&format!("id=\"{base}-toggle\"")), "{page}");
    assert!(
        page.contains(&format!("id=\"{base}-form-element\"")),
        "{page}"
    );
    let again = dom.in_runtime(|| {
        let mut model = slot.model;
        let submission = model.write().submit(topic());
        sent(submission)
    });
    assert_eq!(again, request);
    // Positive control: settled, a superseded statement offers no later
    // statement.
    let (mut fresh, probe) = area_dom(relay(vec![question(1, vec![superseded, successor])]));
    let page = html(&mut fresh);
    let _ = probe;
    assert!(!page.contains(&format!("id=\"{base}-toggle\"")), "{page}");
    assert!(
        page.contains(&format!("id=\"{}-toggle\"", later_base(2))),
        "{page}"
    );
}

#[test]
fn an_unconfirmed_no_response_stays_offered_after_the_stage_moved_on() {
    let (mut dom, probe) = area_dom(relay(vec![relayed_question(1, 1)]));
    let forms = forms_of(&dom, probe);
    let base = no_response_base(1);
    assert!(html(&mut dom).contains(&format!("id=\"{base}-toggle\"")));
    let slot = dom.in_runtime(|| forms.no_response.slot(number_key(1)));
    let request = lose(
        &mut dom,
        slot,
        &NoResponseCtx {
            question: 1,
            latest_relay: 1,
        },
        no_response_edits(),
    );
    // The read shows the no response recorded: the stage moved on.
    let mut moved = relayed_question(1, 1);
    moved.status = ClientQuestionStatusWire::NoResponseRecorded;
    apply_read(&mut dom, probe, relay(vec![moved.clone()]), false);
    let page = html(&mut dom);
    assert!(page.contains(&format!("id=\"{base}-toggle\"")), "{page}");
    let again = dom.in_runtime(|| {
        let mut model = slot.model;
        let submission = model.write().submit(topic());
        sent(submission)
    });
    assert_eq!(again, request);
    // Positive control: settled, a question past the relayed stage offers
    // none.
    let (mut fresh, _) = area_dom(relay(vec![moved]));
    assert!(!html(&mut fresh).contains(&format!("id=\"{base}-toggle\"")));
}

#[test]
fn a_late_confirmation_tells_only_its_own_form() {
    let (mut dom, probe) = area_dom(relay(vec![question(2, vec![]), question(1, vec![])]));
    let forms = forms_of(&dom, probe);
    let (one, two) = dom.in_runtime(|| {
        (
            forms.answer.slot(number_key(1)),
            forms.answer.slot(number_key(2)),
        )
    });
    // Question 2's answer form is open; question 1's answer is confirmed.
    let request = lose(&mut dom, one, &1, said_edits());
    let generation = dom.in_runtime(|| {
        let mut open = two.on_demand;
        open.write().opened();
        one.model.peek().generation
    });
    dom.in_scope(ScopeId::ROOT, || {
        forms.answer.answered(
            number_key(1),
            generation,
            &answer_base(1),
            &request,
            Ok(result(1, Some(5))),
        );
    });
    let page = html(&mut dom);
    let told = en(Msg::AnswerRecorded {
        question: 1,
        statement: 5,
        context: None,
    });
    assert_eq!(page.matches(&told).count(), 1, "{page}");
    assert!(
        page.contains(&format!("id=\"{}-outcome\"", answer_base(1))),
        "{page}"
    );
    assert!(
        !page.contains(&format!("id=\"{}-outcome\"", answer_base(2))),
        "{page}"
    );
    dom.in_runtime(|| {
        assert_eq!(
            forms
                .receipts
                .peek()
                .get(&(RelayFormKind::Answer, number_key(1))),
            Some(&RelayReceipt::Answered(result(1, Some(5))))
        );
        assert!(forms
            .receipts
            .peek()
            .get(&(RelayFormKind::Answer, number_key(2)))
            .is_none());
        assert!(two.on_demand.peek().open, "question 2's form stays open");
        assert!(!one.on_demand.peek().open);
        assert_eq!(
            one.on_demand.peek().focus_pending,
            Some(Landing::ClientStatement { statement: 5 })
        );
    });
    // After a reset, a late answer to a request sent before it settles
    // nothing and tells no form.
    let request = lose(&mut dom, two, &2, said_edits());
    let generation = dom.in_runtime(|| two.model.peek().generation);
    dom.in_runtime(|| forms.reset());
    dom.in_scope(ScopeId::ROOT, || {
        forms.answer.answered(
            number_key(2),
            generation,
            &answer_base(2),
            &request,
            Ok(result(2, Some(6))),
        );
    });
    dom.in_runtime(|| {
        assert!(forms.receipts.peek().is_empty());
        assert!(!two.on_demand.peek().recorded);
    });
}

#[test]
fn a_landing_survives_its_form_being_redrawn() {
    let (mut dom, probe) = area_dom(relay(vec![question(1, vec![answer(1)])]));
    let forms = forms_of(&dom, probe);
    let slot = dom.in_runtime(|| forms.later.slot(number_key(1)));
    let request = dom.in_runtime(|| {
        let mut open = slot.on_demand;
        open.write().opened();
        let mut model = slot.model;
        let mut model = model.write();
        model.pin(&1);
        for edit in said_edits() {
            model.edit(edit);
        }
        sent(model.submit(topic()))
    });
    let generation = dom.in_runtime(|| slot.model.peek().generation);
    dom.in_scope(ScopeId::ROOT, || {
        forms.later.answered(
            number_key(1),
            generation,
            &later_base(1),
            &request,
            Ok(ClientSupersessionResultWire {
                statement: 2,
                supersedes: 1,
                cursor: "c".into(),
                context_topic_version: None,
            }),
        );
    });
    settle(&mut dom);
    let landing = Landing::ClientStatement { statement: 2 };
    dom.in_runtime(|| assert_eq!(slot.on_demand.peek().focus_pending, Some(landing.clone())));
    // The read that holds statement 2 shows statement 1 superseded: its
    // later-statement button is gone, the wait stays with the screen.
    let mut superseded = answer(1);
    superseded.superseded_by = Some(2);
    let mut successor = answer(2);
    successor.supersedes = Some(ClientSupersedesWire {
        statement: 1,
        context_topic_version: None,
    });
    let read = relay(vec![question(1, vec![superseded, successor])]);
    apply_read(&mut dom, probe, read.clone(), false);
    let page = html(&mut dom);
    assert!(
        !page.contains(&format!("id=\"{}-toggle\"", later_base(1))),
        "{page}"
    );
    assert!(
        page.contains(&esc(&en(Msg::LaterRecorded {
            statement: 2,
            supersedes: 1,
            context: None
        }))),
        "{page}"
    );
    dom.in_runtime(|| {
        let on_demand = slot.on_demand.peek();
        assert_eq!(on_demand.focus_pending, Some(landing.clone()));
        assert!(!on_demand.away);
    });
    assert_eq!(
        landing.resolve(&relay_reads(Rc::new(read))).as_deref(),
        Some("client-statement-2")
    );
    // Leaving the screen ends the wait.
    dom.in_runtime(|| {
        let mut shown = probe.shown;
        shown.set(false);
    });
    settle(&mut dom);
    dom.in_runtime(|| {
        let on_demand = slot.on_demand.peek();
        assert_eq!(on_demand.focus_pending, None);
        assert!(on_demand.away);
    });
}

#[test]
fn an_unknown_answer_survives_a_live_update_and_a_reload_and_resends_the_exact_request() {
    let (mut dom, probe) = area_dom(relay(vec![question(1, vec![])]));
    let forms = forms_of(&dom, probe);
    let slot = dom.in_runtime(|| forms.answer.slot(number_key(1)));
    let request = lose(&mut dom, slot, &1, said_edits());
    // The lost request was committed: a live re-read shows its answer,
    // then the viewer reloads.
    let answered = relay(vec![question(1, vec![answer(1)])]);
    apply_read(&mut dom, probe, answered.clone(), false);
    apply_read(&mut dom, probe, answered, true);
    let page = html(&mut dom);
    assert_in_order(
        &page,
        &[
            "id=\"client-question-1\"",
            "id=\"client-statement-1\"",
            &format!("id=\"{}-form\"", answer_base(1)),
        ],
    );
    let region = between(&page, &format!("id=\"{}-form\"", answer_base(1)), "</form>");
    assert!(region.contains(&en(Msg::FormUnknown)), "{region}");
    let again = dom.in_runtime(|| {
        let mut model = slot.model;
        assert!(model.peek().retry.unknown);
        assert_eq!(
            model.peek().retry.request.as_ref(),
            Some(&request),
            "a live update and a reload keep the exact request"
        );
        let submission = model.write().submit(topic());
        sent(submission)
    });
    assert_eq!(again, request, "the exact retained request");
    let page = html(&mut dom);
    let region = between(&page, &format!("id=\"{}-form\"", answer_base(1)), "</form>");
    assert!(region.contains(&en(Msg::RelayRecording)), "{region}");
    assert!(!region.contains(&en(Msg::FormUnknown)), "{region}");
    // The resent request is confirmed: the recovery is gone and the
    // success says what was recorded.
    let generation = dom.in_runtime(|| slot.model.peek().generation);
    dom.in_scope(ScopeId::ROOT, || {
        forms.answer.answered(
            number_key(1),
            generation,
            &answer_base(1),
            &again,
            Ok(result(1, Some(1))),
        );
    });
    let page = html(&mut dom);
    assert!(!page.contains(&en(Msg::FormUnknown)), "{page}");
    let told = en(Msg::AnswerRecorded {
        question: 1,
        statement: 1,
        context: None,
    });
    assert_eq!(page.matches(&told).count(), 1, "{page}");
    assert!(
        page.contains(&format!("id=\"{}-outcome\"", answer_base(1))),
        "{page}"
    );
    dom.in_runtime(|| {
        assert!(!slot.model.peek().retry.unknown);
        assert!(slot.model.peek().retry.request.is_none());
    });
}

/// How many lines of `page` announce themselves with `role`, apart from the
/// empty-state lines (a shared component that is always a polite status).
fn announced(page: &str, role: &str) -> usize {
    let any = format!("role=\"{role}\"");
    let empty = format!("data-component=\"empty-state\" {any}");
    page.matches(&any).count() - page.matches(&empty).count()
}

#[test]
fn result_and_failure_lines_appear_only_after_an_action() {
    let (mut dom, probe) = area_dom(relay(vec![]));
    let page = html(&mut dom);
    // Positive control: the form is drawn.
    assert!(page.contains(&format!("id=\"{POSE_BASE}-form\"")), "{page}");
    for absent in [
        format!("id=\"{POSE_BASE}-outcome\""),
        format!("id=\"{POSE_BASE}-status\""),
        "<article".to_owned(),
    ] {
        assert!(!page.contains(&absent), "{absent}: {page}");
    }
    assert_eq!(announced(&page, "status"), 0, "{page}");
    assert_eq!(announced(&page, "alert"), 0, "{page}");
    let forms = forms_of(&dom, probe);
    let slot = dom.in_runtime(|| forms.pose.slot(Uuid::nil()));
    let request = dom.in_runtime(|| {
        let mut model = slot.model;
        let mut model = model.write();
        model.edit(RelayEdit::Text(RelayField::Question, "Folders?".into()));
        sent(model.submit(topic()))
    });
    let generation = dom.in_runtime(|| slot.model.peek().generation);
    dom.in_scope(ScopeId::ROOT, || {
        forms.pose.answered(
            Uuid::nil(),
            generation,
            POSE_BASE,
            &request,
            Ok(result(1, None)),
        )
    });
    let page = html(&mut dom);
    assert!(
        page.contains(&format!("<p id=\"{POSE_BASE}-outcome\" data-component=\"feedback-message\" role=\"status\" class=\"feedback-message feedback-message--success\"><span>Question 1 saved. No client answer is recorded yet.</span></p>")),
        "{page}"
    );
    assert_eq!(announced(&page, "alert"), 0, "{page}");
    // The member opens the form again (the success sentence goes with it);
    // a refusal is then the form's status line, an alert.
    dom.in_runtime(|| {
        let mut on_demand = slot.on_demand;
        on_demand.write().opened();
    });
    let request = dom.in_runtime(|| {
        let mut model = slot.model;
        let mut model = model.write();
        model.edit(RelayEdit::Text(RelayField::Question, "Other?".into()));
        sent(model.submit(topic()))
    });
    let generation = dom.in_runtime(|| slot.model.peek().generation);
    dom.in_scope(ScopeId::ROOT, || {
        forms.pose.answered(
            Uuid::nil(),
            generation,
            POSE_BASE,
            &request,
            Err(conflict()),
        )
    });
    let page = html(&mut dom);
    let shared = en(FormStatus::Conflict(crate::machine_text::CONFLICT.into()).message());
    assert!(
        page.contains(&format!(
            "<p id=\"{POSE_BASE}-status\" data-component=\"feedback-message\" role=\"alert\""
        )),
        "{page}"
    );
    assert!(
        between(&page, &format!("id=\"{POSE_BASE}-status\""), "</p>")
            .ends_with(&format!("<span>{}</span></p>", esc(&shared))),
        "{page}"
    );
    assert_eq!(announced(&page, "status"), 0, "{page}");
    assert!(
        !page.contains("-recovery"),
        "a conflict has no recovery: {page}"
    );

    // The answer form of a question: its sentence after a success, inside
    // the question, then the server's refusal as an alert.
    let (mut dom, probe) = area_dom(relay(vec![question(1, vec![])]));
    let page = html(&mut dom);
    assert!(
        page.contains(&format!("id=\"{}-form\"", answer_base(1))),
        "{page}"
    );
    assert!(!page.contains("<article"), "{page}");
    assert_eq!(announced(&page, "status"), 0, "{page}");
    assert_eq!(announced(&page, "alert"), 0, "{page}");
    let forms = forms_of(&dom, probe);
    let page = answer_from(
        &mut dom,
        forms.answer,
        number_key(1),
        &answer_base(1),
        &1,
        said_edits(),
        Ok(result(1, Some(1))),
    );
    let item = between(&page, "<li id=\"client-question-1\"", "</li></ol>");
    assert!(
        item.contains(&format!("<p id=\"{}-outcome\" data-component=\"feedback-message\" role=\"status\" class=\"feedback-message feedback-message--success\"><span>Client answer recorded for question 1 as statement 1.</span></p>", answer_base(1))),
        "{page}"
    );
    assert_eq!(announced(&page, "alert"), 0, "{page}");
    dom.in_runtime(|| {
        let mut on_demand = forms.answer.slot(number_key(1)).on_demand;
        on_demand.write().opened();
    });
    let rejected = "There is no such client question in this topic.";
    let page = answer_from(
        &mut dom,
        forms.answer,
        number_key(1),
        &answer_base(1),
        &1,
        said_edits(),
        Err(ServerFnError::new(rejected)),
    );
    let item = between(&page, "<li id=\"client-question-1\"", "</li></ol>");
    assert!(
        item.contains(&format!(
            "<p id=\"{}-status\" data-component=\"feedback-message\" role=\"alert\"",
            answer_base(1)
        )),
        "{page}"
    );
    assert!(
        between(item, &format!("id=\"{}-status\"", answer_base(1)), "</p>").ends_with(&format!(
            "<span>{}</span></p>",
            esc(&en(FormStatus::Rejected(rejected.into()).message()))
        )),
        "{page}"
    );
    assert_eq!(announced(&page, "status"), 0, "{page}");
    assert!(!page.contains("-recovery"), "{page}");
}

/// Pins `ctx` in form `key` of `store`, applies `edits`, submits it and
/// answers it with `result` as the frame does; the page after it.
fn answer_from<S: FormSpec>(
    dom: &mut VirtualDom,
    store: crate::form::FormStore<S>,
    key: Uuid,
    base: &str,
    ctx: &S::Ctx,
    edits: Vec<S::Edit>,
    result: Result<crate::form::Receipt<S>, ServerFnError>,
) -> String {
    let slot = dom.in_runtime(|| store.slot(key));
    let request = dom.in_runtime(|| {
        let mut model = slot.model;
        let mut model = model.write();
        model.pin(ctx);
        for edit in edits {
            model.edit(edit);
        }
        sent(model.submit(topic()))
    });
    let generation = dom.in_runtime(|| slot.model.peek().generation);
    dom.in_scope(ScopeId::ROOT, || {
        store.answered(key, generation, base, &request, result)
    });
    html(dom)
}

#[test]
fn opinion_relay_and_no_response_result_and_failure_lines_appear_only_after_an_action() {
    let (mut dom, probe) = area_dom(relay(vec![relayed_question(1, 1)]));
    let page = html(&mut dom);
    let bases = [OPINION_BASE.to_owned(), relay_base(1), no_response_base(1)];
    for base in &bases {
        // Positive control: each form is drawn.
        assert!(
            page.contains(&format!("id=\"{base}-form\"")),
            "{base}: {page}"
        );
        for absent in [
            format!("id=\"{base}-outcome\""),
            format!("id=\"{base}-status\""),
        ] {
            assert!(!page.contains(&absent), "{absent}: {page}");
        }
    }
    let forms = forms_of(&dom, probe);
    let key = number_key(1);
    let rejected = esc(&en(
        FormStatus::Rejected("Topic unavailable".into()).message()
    ));
    let outcome_of = |page: &str, base: &str| {
        between(page, &format!("id=\"{base}-outcome\""), "</p>").to_owned()
    };
    let status_of =
        |page: &str, base: &str| between(page, &format!("id=\"{base}-status\""), "</p>").to_owned();
    // The opinion: its sentence after a success, the status line after a
    // refusal.
    let page = answer_from(
        &mut dom,
        forms.opinion,
        Uuid::nil(),
        OPINION_BASE,
        &(),
        said_edits(),
        Ok(ClientOpinionResultWire {
            statement: 1,
            cursor: "c".into(),
            context_topic_version: None,
        }),
    );
    assert!(
        outcome_of(&page, OPINION_BASE).contains("Client opinion recorded as statement 1."),
        "{page}"
    );
    let page = answer_from(
        &mut dom,
        forms.opinion,
        Uuid::nil(),
        OPINION_BASE,
        &(),
        said_edits(),
        Err(ServerFnError::new("not found")),
    );
    assert!(status_of(&page, OPINION_BASE).contains(&rejected), "{page}");
    // The relay: its sentence, then a refusal of the no response beside it
    // (each line in its own form only).
    let page = answer_from(
        &mut dom,
        forms.relay,
        key,
        &relay_base(1),
        &1,
        vec![
            RelayEdit::Text(RelayField::Channel, "call".into()),
            RelayEdit::Text(RelayField::RelayedOn, "2025-11-03".into()),
        ],
        Ok(ClientQuestionRelayedResultWire {
            question: 1,
            relay: 2,
            cursor: "c".into(),
        }),
    );
    assert!(
        outcome_of(&page, &relay_base(1)).contains("Relay 2 recorded for question 1."),
        "{page}"
    );
    assert!(
        !page.contains(&format!("id=\"{}-outcome\"", no_response_base(1))),
        "{page}"
    );
    let ctx = NoResponseCtx {
        question: 1,
        latest_relay: 1,
    };
    let page = answer_from(
        &mut dom,
        forms.no_response,
        key,
        &no_response_base(1),
        &ctx,
        no_response_edits(),
        Err(ServerFnError::new("not found")),
    );
    assert!(
        status_of(&page, &no_response_base(1)).contains(&rejected),
        "{page}"
    );
    assert!(
        !page.contains(&format!("id=\"{}-status\"", relay_base(1))),
        "{page}"
    );
    let page = answer_from(
        &mut dom,
        forms.no_response,
        key,
        &no_response_base(1),
        &ctx,
        no_response_edits(),
        Ok(NoResponseReceipt {
            result: ClientNoResponseResultWire {
                question: 1,
                no_response: 3,
                cursor: "c".into(),
            },
            relay: 1,
        }),
    );
    assert!(
        outcome_of(&page, &no_response_base(1)).contains(&esc(
            "No response recorded for question 1 after relay 1. It is not an answer, an agreement or an acceptance."
        )),
        "{page}"
    );
}

// ── The server's sentences ─────────────────────────────────────────────────

/// The S-11 rows of `SERVER_FIELD_ERRORS` the nine forms draw, and the
/// field each form ties the sentence to (question, answer/opinion/later,
/// correction, relay, no response, result relay, client response).
fn s11_expected() -> Vec<(&'static str, [Option<RelayField>; 7])> {
    use RelayField as F;
    let only = |at: usize, field| {
        let mut tied = [None; 7];
        tied[at] = Some(field);
        tied
    };
    let said = |field| {
        [
            None,
            Some(field),
            Some(field),
            None,
            None,
            None,
            Some(field),
        ]
    };
    let relayed_on = [
        None,
        None,
        None,
        Some(F::RelayedOn),
        None,
        Some(F::RelayedOn),
        None,
    ];
    let marks = {
        let mut tied = only(1, F::Changes);
        tied[6] = Some(F::ReviewChanges);
        tied
    };
    let reason = [
        None,
        None,
        Some(F::Reason),
        None,
        Some(F::NoResponseReason),
        None,
        Some(F::ReviewReason),
    ];
    vec![
        ("Enter the question for the client.", only(0, F::Question)),
        ("Remove control characters from the question.", only(0, F::Question)),
        ("Keep the question to 1000 characters or fewer.", only(0, F::Question)),
        ("Enter the client's words.", said(F::Quote)),
        ("Remove control characters from the client's words.", said(F::Quote)),
        ("Keep the client's words to 4000 characters or fewer.", said(F::Quote)),
        ("Enter who said it.", said(F::Speaker)),
        ("Remove control characters and line breaks from who said it.", said(F::Speaker)),
        ("Keep who said it to 120 characters or fewer.", said(F::Speaker)),
        ("Choose the channel.", [None, Some(F::Channel), Some(F::Channel), Some(F::Channel), None, Some(F::Channel), Some(F::Channel)]),
        ("Enter the date the client said it as YYYY-MM-DD.", said(F::SaidOn)),
        ("The date the client said it cannot be later than today.", said(F::SaidOn)),
        ("Mark at most 8 records the client's words change.", marks),
        ("Choose what the client's words change from this topic's claims, invariants and decision.", marks),
        ("Mark each claim, invariant or the decision only once.", marks),
        ("Give the reason for the correction.", only(2, F::Reason)),
        ("Remove control characters from the reason.", reason),
        ("Keep the reason to 1000 characters or fewer.", reason),
        // Every form that draws the client's words is tied to it by name.
        ("Nothing to correct: change the client's words, who said it, the channel or the date.", said(F::Quote)),
        ("Enter the date the question was relayed as YYYY-MM-DD.", relayed_on),
        ("The date the question was relayed cannot be later than today.", relayed_on),
        ("Enter why you are recording no response.", only(4, F::NoResponseReason)),
        ("Enter the date you checked for a response as YYYY-MM-DD.", only(4, F::CheckedOn)),
        ("The date you checked for a response cannot be earlier than the date of the latest relay.", only(4, F::CheckedOn)),
        ("The date you checked for a response cannot be later than today.", only(4, F::CheckedOn)),
        ("Enter the date the result was relayed as YYYY-MM-DD.", relayed_on),
        ("The date the result was relayed cannot be earlier than the day this official version was officialized.", relayed_on),
        ("The date the result was relayed cannot be later than today.", relayed_on),
        ("Choose the client's response.", only(6, F::Outcome)),
        ("Enter the conditions the client stated.", only(6, F::Conditions)),
        ("Remove control characters from the conditions.", only(6, F::Conditions)),
        ("Keep the conditions to 2000 characters or fewer.", only(6, F::Conditions)),
        ("Conditions apply only to an acceptance with conditions.", only(6, F::Conditions)),
        ("Enter the date the client responded as YYYY-MM-DD.", said(F::SaidOn)),
        ("The date the client responded cannot be earlier than the day the result was relayed.", said(F::SaidOn)),
        ("Choose evidence from this topic's materials that every topic member can see.", only(6, F::Evidence)),
        ("Enter why the record is corrected.", only(6, F::ReviewReason)),
        ("Mark what the client's response changes only when the client did not accept or requested changes.", only(6, F::ReviewChanges)),
    ]
}

/// What each of the seven drawings ties `message` to.
fn tied(message: &str) -> [Option<RelayField>; 7] {
    [
        PoseSpec::server_field(message),
        AnswerSpec::server_field(message),
        CorrectSpec::server_field(message),
        RelaySpec::server_field(message),
        NoResponseSpec::server_field(message),
        ResultRelaySpec::server_field(message),
        ReviewSpec::server_field(message),
    ]
}

#[test]
fn every_s11_server_sentence_is_linked_on_each_rendered_form_and_nowhere_else() {
    for (message, expected) in s11_expected() {
        // The answer, opinion and later statement draw the same fields.
        assert_eq!(tied(message), expected, "{message}");
        assert_eq!(OpinionSpec::server_field(message), expected[1], "{message}");
        assert_eq!(LaterSpec::server_field(message), expected[1], "{message}");
        assert!(server_message_is_linked(message), "{message}");
    }
    // The table holds exactly these S-11 rows.
    let names = [
        crate::machine_text::CLIENT_RELAY_QUESTION_FIELD,
        crate::machine_text::CLIENT_RELAY_QUOTE_FIELD,
        crate::machine_text::CLIENT_RELAY_SPEAKER_FIELD,
        crate::machine_text::CLIENT_RELAY_CHANNEL_FIELD,
        crate::machine_text::CLIENT_RELAY_SAID_ON_FIELD,
        crate::machine_text::CLIENT_RELAY_CHANGES_FIELD,
        crate::machine_text::CLIENT_RELAY_CORRECTION_REASON_FIELD,
        crate::machine_text::CLIENT_RELAY_RELAYED_ON_FIELD,
        crate::machine_text::CLIENT_RELAY_NO_RESPONSE_REASON_FIELD,
        crate::machine_text::CLIENT_RELAY_CHECKED_ON_FIELD,
        crate::machine_text::CLIENT_RELAY_OUTCOME_FIELD,
        crate::machine_text::CLIENT_RELAY_CONDITIONS_FIELD,
        crate::machine_text::CLIENT_RELAY_EVIDENCE_FIELD,
        crate::machine_text::CLIENT_RELAY_RELATION_FIELD,
        crate::machine_text::CLIENT_RELAY_REVIEW_REASON_FIELD,
        crate::machine_text::CLIENT_RELAY_REVIEW_CHANGES_FIELD,
    ];
    let mut rows: Vec<&str> = crate::machine_text::SERVER_FIELD_ERRORS
        .iter()
        .filter(|(_, field)| names.contains(field))
        .map(|(message, _)| *message)
        .collect();
    rows.sort_unstable();
    rows.dedup();
    let mut listed: Vec<&str> = s11_expected().iter().map(|(message, _)| *message).collect();
    listed.sort_unstable();
    assert_eq!(rows, listed);
    // No S-11 name is an S-02 or S-06 form's (nor any other form's): a
    // sentence of theirs never reaches an S-11 field, and back.
    for (message, field) in crate::machine_text::SERVER_FIELD_ERRORS {
        if !names.contains(field) && !listed.contains(message) {
            assert_eq!(tied(message), [None; 7], "{message} -> {field}");
        }
    }
    for other in [
        crate::machine_text::CHANGE_REASON,
        crate::machine_text::STATEMENT,
        crate::machine_text::SOURCE,
        crate::machine_text::CONCEPT_CHANGE_REASON,
        "Reason",
    ] {
        assert!(!names.contains(&other), "{other}");
    }
    // A response ties a refusal only to a field it draws: the conditions of
    // an acceptance without them, the marks of an acceptance, the reason of
    // a later response are not on the screen.
    let accepted = ReviewDraft {
        outcome: "accepted".into(),
        current: 1,
        relation: LATER_RESPONSE.into(),
        ..ReviewDraft::default()
    };
    for message in [
        "Conditions apply only to an acceptance with conditions.",
        "Mark what the client's response changes only when the client did not accept or requested changes.",
        "Enter why the record is corrected.",
    ] {
        assert_eq!(ReviewSpec::server_field_in(&accepted, message), None, "{message}");
    }
    assert_eq!(
        ReviewSpec::server_field_in(&accepted, "Enter the client's words."),
        Some(RelayField::Quote)
    );
    // The refusals that name no field are the status line.
    for message in [
        "Only the member who recorded this client statement can correct it.",
        "Only a person can record client questions and answers.",
        "Only a current topic member can record client questions and answers.",
        "Conflict: the topic or the client relay has changed.",
        "There is no such result relay in this topic.",
        "There is no such client response to this relay.",
        "Only the member who recorded a client response can correct it. If the client said something new, record it as the client's later response.",
        "There is no official content to relay yet. A result can be relayed to the client only after the decision is officialized.",
        "Preview the current official version before recording a relay.",
        "not found",
    ] {
        assert_eq!(tied(message), [None; 7], "{message}");
    }
}

/// Whether `message` is shown on the control with id `id` in `html`.
fn linked(html: &str, id: &str, message: &str) -> bool {
    let Some(at) = html.find(&format!("id=\"{id}\"")) else {
        return false;
    };
    let start = html[..at].rfind('<').unwrap_or(at);
    let control = &html[start..start + html[start..].find('>').unwrap_or(0)];
    control.contains("aria-invalid=\"true\"")
        && control.contains(&format!("{id}-error"))
        && html.contains(&format!("id=\"{id}-error\""))
        && html.contains(&esc(message))
}

fn render<P: Clone + 'static, M: 'static>(
    root: impl dioxus::dioxus_core::ComponentFunction<P, M>,
    props: P,
) -> String {
    let mut dom = VirtualDom::new_with_props(root, props);
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

#[component]
fn QuestionHarness(issues: Issues<RelayField>, status: Option<FormStatus>) -> Element {
    rsx! { QuestionView { base: POSE_BASE, draft: QuestionDraft::default(), issues, status, busy: false } }
}

#[component]
fn StatementHarness(
    draft: StatementDraft,
    issues: Issues<RelayField>,
    status: Option<FormStatus>,
) -> Element {
    rsx! { StatementView { base: answer_base(1), kind: StatementKind::Answer, draft, candidates: candidates(&targets()), issues, status, busy: false } }
}

#[component]
fn CorrectHarness(issues: Issues<RelayField>, status: Option<FormStatus>) -> Element {
    rsx! { CorrectView { base: correct_base(1), draft: CorrectSpec::initial(&correct_ctx(1, "Yes.")), recorder: "owner", issues, status, busy: false } }
}

#[component]
fn RelayHarness(issues: Issues<RelayField>, status: Option<FormStatus>) -> Element {
    rsx! { RelayView { base: relay_base(1), draft: RelayDraft { question: 1, ..RelayDraft::default() }, issues, status, busy: false } }
}

#[component]
fn NoResponseHarness(issues: Issues<RelayField>, status: Option<FormStatus>) -> Element {
    rsx! { NoResponseView { base: no_response_base(1), draft: NoResponseDraft { question: 1, relay: 1, ..NoResponseDraft::default() }, relay: 1, issues, status, busy: false } }
}

/// Whether every S-11 form that ties `message` to a field shows it on that
/// field's control, and at least one does.
pub(crate) fn server_message_is_linked(message: &str) -> bool {
    let issues = |field| {
        Issues::new(vec![Issue {
            field,
            message: Msg::ServerSentence(message.into()),
        }])
    };
    let status = Some(FormStatus::Rejected(message.into()));
    let mut any = false;
    let mut check = |field: Option<RelayField>, page: &dyn Fn(RelayField) -> String, base: &str| {
        if let Some(field) = field {
            any = true;
            let html = page(field);
            assert!(
                linked(&html, &field.id(base), message),
                "{message} on {base}: {html}"
            );
        }
    };
    check(
        PoseSpec::server_field(message),
        &|field| {
            render(
                QuestionHarness,
                QuestionHarnessProps {
                    issues: issues(field),
                    status: status.clone(),
                },
            )
        },
        POSE_BASE,
    );
    let answer = answer_base(1);
    check(
        AnswerSpec::server_field(message),
        &|field| {
            render(
                StatementHarness,
                StatementHarnessProps {
                    draft: StatementDraft {
                        target: 1,
                        ..StatementDraft::default()
                    },
                    issues: issues(field),
                    status: status.clone(),
                },
            )
        },
        &answer,
    );
    check(
        CorrectSpec::server_field(message),
        &|field| {
            render(
                CorrectHarness,
                CorrectHarnessProps {
                    issues: issues(field),
                    status: status.clone(),
                },
            )
        },
        &correct_base(1),
    );
    check(
        RelaySpec::server_field(message),
        &|field| {
            render(
                RelayHarness,
                RelayHarnessProps {
                    issues: issues(field),
                    status: status.clone(),
                },
            )
        },
        &relay_base(1),
    );
    check(
        NoResponseSpec::server_field(message),
        &|field| {
            render(
                NoResponseHarness,
                NoResponseHarnessProps {
                    issues: issues(field),
                    status: status.clone(),
                },
            )
        },
        &no_response_base(1),
    );
    check(
        ResultRelaySpec::server_field(message),
        &|field| {
            render(
                ResultRelayHarness,
                ResultRelayHarnessProps {
                    issues: issues(field),
                    status: status.clone(),
                },
            )
        },
        RESULT_BASE,
    );
    check(
        ReviewSpec::server_field(message),
        &|field| {
            render(
                ReviewHarness,
                ReviewHarnessProps {
                    draft: review_draft_showing(field),
                    issues: issues(field),
                    status: status.clone(),
                },
            )
        },
        &review_base(1),
    );
    any
}

#[component]
fn ResultRelayHarness(issues: Issues<RelayField>, status: Option<FormStatus>) -> Element {
    rsx! { ResultRelayView { draft: ResultRelayDraft::default(), issues, status, busy: false } }
}

/// A material every member can see, to cite as evidence.
fn evidence_candidate() -> ClientReviewEvidenceCandidateWire {
    ClientReviewEvidenceCandidateWire {
        material_id: Uuid::from_u128(30),
        version: 2,
        title: "Client mail".into(),
    }
}

#[component]
fn ReviewHarness(
    draft: ReviewDraft,
    issues: Issues<RelayField>,
    status: Option<FormStatus>,
) -> Element {
    rsx! {
        ReviewView {
            base: review_base(1),
            draft,
            binding: Msg::ReviewBinding { official_version: 1, relay: 1 },
            candidates: candidates(&targets()),
            evidence: vec![evidence_candidate()],
            issues,
            status,
            busy: false,
        }
    }
}

/// A response to relay 1 whose draft draws `field` (an outcome or a
/// relation shows it).
fn review_draft_showing(field: RelayField) -> ReviewDraft {
    let outcome = match field {
        RelayField::Conditions => "conditionally_accepted",
        RelayField::ReviewChanges => "change_requested",
        _ => "",
    };
    let related = matches!(field, RelayField::Relation | RelayField::ReviewReason);
    ReviewDraft {
        result_relay: 1,
        current: if related { 2 } else { 0 },
        outcome: outcome.into(),
        relation: if field == RelayField::ReviewReason {
            CORRECTION.into()
        } else {
            String::new()
        },
        ..ReviewDraft::default()
    }
}

#[test]
fn candidates_are_checkboxes_named_by_their_record_in_claim_invariant_decision_order() {
    let page = render(
        StatementHarness,
        StatementHarnessProps {
            draft: StatementDraft {
                target: 1,
                ..StatementDraft::default()
            },
            issues: Issues::none(),
            status: None,
        },
    );
    let group = between(&page, "id=\"client-answer-1-changes\"", "</fieldset>");
    assert_in_order(
        group,
        &[
            &esc(&en(Msg::ChangesLegend)),
            &esc(&en(Msg::ChangesHelp)),
            "id=\"client-answer-1-mark-0\"",
            "Claim: “Folders are archived monthly” (Conditional assumption)",
            "id=\"client-answer-1-mark-1\"",
            "Claim: “Only the pilot team uses it” (Uncertainty)",
            "id=\"client-answer-1-mark-2\"",
            "Invariant: “Keep an audit trail” (v3)",
            "id=\"client-answer-1-mark-3\"",
            "Decision wording v2: “Archive every folder”",
        ],
    );
    assert_eq!(group.matches("type=\"checkbox\"").count(), 4, "{group}");
    assert!(!group.contains("client-answer-1-changes-none"), "{group}");
    // Candidates are addressed by their place: no identifier reaches the DOM.
    assert!(!crate::test_support::has_uuid(&page), "{page}");
    // The marks follow the date, before the submit.
    assert_in_order(
        &page,
        &[
            "id=\"client-answer-1-said-on\"",
            "id=\"client-answer-1-changes\"",
            "id=\"client-answer-1-submit\"",
        ],
    );
}

#[test]
fn too_many_marks_show_their_error_under_the_marks() {
    let page = render(
        StatementHarness,
        StatementHarnessProps {
            draft: StatementDraft {
                target: 1,
                ..StatementDraft::default()
            },
            issues: Issues::new(vec![Issue {
                field: RelayField::Changes,
                message: Msg::TooManyMarks,
            }]),
            status: Some(FormStatus::Invalid(1)),
        },
    );
    let group = between(
        &page,
        "<fieldset id=\"client-answer-1-changes\"",
        "</fieldset>",
    );
    assert!(group.contains("aria-invalid=\"true\""), "{group}");
    assert!(group.contains("client-answer-1-changes-error"), "{group}");
    assert_in_order(
        group,
        &[
            "Decision wording v2: “Archive every folder”",
            &esc(&en(Msg::TooManyMarks)),
        ],
    );
}

// ── The frame's watch and refusal ──────────────────────────────────────────

#[derive(Clone, Copy)]
struct FrameProbe {
    reload: Signal<u64>,
    revision: Signal<u64>,
    forms: Signal<Option<ClientRelayForms>>,
}

fn frame_dom<P: Clone + 'static, M: 'static>(
    root: impl dioxus::dioxus_core::ComponentFunction<P, M>,
    props: P,
) -> (VirtualDom, FrameProbe) {
    let mut dom = VirtualDom::new_with_props(root, props);
    crate::test_support::provide_frame_roots(&mut dom);
    let probe = dom.in_scope(ScopeId::ROOT, || FrameProbe {
        reload: Signal::new(0),
        revision: Signal::new(0),
        forms: Signal::new(None),
    });
    dom.provide_root_context(probe);
    dom.rebuild_in_place();
    (dom, probe)
}

/// The frame's client relay read, the stores and the frame's watch on it;
/// no screen draws a form.
#[component]
fn ReloadHarness() -> Element {
    let probe = use_context::<FrameProbe>();
    let latch = use_signal(FrameLatch::default);
    let triggers = ReadTriggers {
        revision: probe.revision,
        reload: probe.reload,
        active: Some(use_signal(|| true)),
    };
    let read = crate::topic_frame::use_client_relay_read_from(
        "topic".into(),
        triggers,
        latch,
        move |_topic: String, _minimum: Option<String>| {
            // The first read shows official version 1, every later one none.
            let first = *probe.reload.peek() == 0;
            async move {
                let mut value = relay(vec![question(1, vec![])]);
                if first {
                    value.official = Some(official_v1());
                }
                Ok(ideapot_wire::ReflectedReadWire::Ready {
                    value,
                    cursor: "c1".into(),
                })
            }
        },
    );
    let forms = use_client_relay_forms(probe.revision);
    use_client_relay_reload(forms, read);
    use_hook(|| {
        forms.answer.slot(number_key(1));
        let mut handed = probe.forms;
        handed.set(Some(forms));
    });
    let reload = read.snapshot().map(|snapshot| snapshot.reload);
    rsx! {
        p { "reload={reload:?}" }
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_conflicted_answer_is_discarded_on_read_again_while_the_screen_is_away() {
    let (mut dom, probe) = frame_dom(ReloadHarness, ());
    let first = settled(&mut dom).await;
    assert!(first.contains("reload=Some(0)"), "{first}");
    let forms = dom.in_runtime(|| *probe.forms.peek()).expect("the stores");
    let model = dom.in_runtime(|| {
        let mut model = forms.answer.slot(number_key(1)).model;
        {
            let mut model = model.write();
            model.pin(&1);
            for edit in said_edits() {
                model.edit(edit);
            }
            let _ = sent(model.submit(topic()));
            let generation = model.generation;
            let _ = model.settle(generation, Err(conflict()));
            assert!(model.retry.conflicted);
        }
        model
    });
    // Positive control: a refresh after a confirmed command keeps it.
    dom.in_runtime(|| {
        let mut revision = probe.revision;
        revision += 1;
    });
    let _ = settled(&mut dom).await;
    dom.in_runtime(|| {
        assert_eq!(model.peek().draft.speaker, " Ms. Han ");
        assert!(model.peek().retry.conflicted);
    });
    // The header's read again, with no screen drawing the form.
    dom.in_runtime(|| {
        let mut reload = probe.reload;
        reload += 1;
    });
    let after = settled(&mut dom).await;
    assert!(after.contains("reload=Some(1)"), "{after}");
    dom.in_runtime(|| {
        let model = model.peek();
        assert_eq!(model.draft, StatementDraft::default());
        assert_eq!(model.status, None);
        assert_eq!(model.retry.request, None);
    });
}

#[tokio::test(flavor = "current_thread")]
async fn the_preview_is_invalidated_by_the_frame_while_the_screen_is_away() {
    let (mut dom, probe) = frame_dom(ReloadHarness, ());
    let _ = settled(&mut dom).await;
    let forms = dom.in_runtime(|| *probe.forms.peek()).expect("the stores");
    let key = PreviewKey::of(&official_v1());
    dom.in_runtime(|| {
        let mut preview = forms.preview;
        preview.set(Some(PreviewState::Open(key)));
    });
    // The read shows no official content: the open preview is invalid for
    // good, with no screen drawing it.
    dom.in_runtime(|| {
        let mut reload = probe.reload;
        reload += 1;
    });
    let _ = settled(&mut dom).await;
    dom.in_runtime(|| assert_eq!(*forms.preview.peek(), Some(PreviewState::Invalidated)));
    // A read showing the same official content keeps an open preview.
    let mut data = relay(vec![]);
    data.official = Some(official_v1());
    dom.in_runtime(|| {
        let mut preview = forms.preview;
        preview.set(Some(PreviewState::Open(key)));
        forms.invalidate_preview(&data);
        assert_eq!(*forms.preview.peek(), Some(PreviewState::Open(key)));
    });
}

/// Official version 1, at decision wording 2, officialized on day 10.
fn official_v1() -> ClientRelayOfficialWire {
    ClientRelayOfficialWire {
        official_version: 1,
        wording_version: 2,
        topic_version: 6,
        wording: "Archive".into(),
        conditions: None,
        uncertainty: None,
        agreement: None,
        officialized_at_micros: 10 * DAY,
    }
}

/// A read of the frame that never answers (the stores alone are tested).
fn unanswered<W>(
    _topic: String,
    _minimum: Option<String>,
) -> std::future::Pending<Result<ideapot_wire::ReflectedReadWire<W>, ServerFnError>> {
    std::future::pending()
}

/// The S-11 stores among the frame's others and the frame's one reaction to
/// a coded refusal: the read again that `reload` counts is answered with a
/// coded refusal of the topic. No screen draws a form.
#[component]
fn StoresHarness() -> Element {
    use crate::topic_frame::{use_frame_refusal, use_panel_read, FrameRead, PanelFrame};
    let probe = use_context::<FrameProbe>();
    let latch = use_signal(FrameLatch::default);
    let (understanding_revision, agreement_revision) = (use_signal(|| 0_u64), use_signal(|| 0_u64));
    let understanding = use_panel_read(
        FrameRead::Understanding,
        &[],
        "topic".into(),
        understanding_revision,
        probe.reload,
        latch,
        unanswered,
    );
    let agreement = use_panel_read(
        FrameRead::Agreement,
        &[],
        "topic".into(),
        agreement_revision,
        probe.reload,
        latch,
        unanswered,
    );
    let concepts = crate::relation_list::use_concepts_read_from(
        "topic".into(),
        probe.revision,
        probe.reload,
        latch,
        use_signal(|| false),
        unanswered,
    );
    let triggers = ReadTriggers {
        revision: probe.revision,
        reload: probe.reload,
        active: Some(use_signal(|| false)),
    };
    let impact =
        crate::topic_frame::use_impact_read_from("topic".into(), triggers, latch, unanswered);
    let executions =
        crate::topic_frame::use_executions_read_from("topic".into(), triggers, latch, unanswered);
    let forms = use_client_relay_forms(probe.revision);
    let assistant = crate::private_facilitator::use_assistant_state();
    let unstarted = crate::topic_frame::use_unstarted_reads(latch);
    let panels = PanelFrame {
        understanding,
        agreement,
        concepts,
        impact,
        executions,
        artifacts: crate::topic_frame::use_artifacts_read_from(
            "topic".into(),
            triggers,
            latch,
            unanswered,
        ),
        handoff_read: crate::topic_frame::use_handoff_read_from(
            "topic".into(),
            triggers,
            latch,
            unanswered,
        ),
        client_relay: unstarted.client_relay,
        client_relay_summary: unstarted.client_relay_summary,
        sharing_policy: unstarted.sharing_policy,
        connector_scopes: unstarted.connector_scopes,
        understanding_forms: crate::understanding_forms::use_understanding_forms(
            understanding_revision,
        ),
        agreement_forms: crate::agreement_forms::use_agreement_forms(agreement_revision),
        concept_forms: crate::concept_forms::use_concept_forms(probe.revision),
        impact_forms: crate::impact_forms::use_impact_forms(probe.revision, agreement_revision),
        artifact_forms: crate::artifact_forms::use_artifact_forms(probe.revision),
        client_relay_forms: forms,
        settings_forms: crate::settings_forms::use_settings_forms(probe.revision),
        handoff: crate::handoff_forms::use_idle_handoff("topic".into()),
        assistant,
        sharing: crate::sharing_preview::use_sharing_state(assistant.session, use_signal(|| 0_u64)),
        expert: crate::expert_records::use_expert_state(assistant.session_revision),
        suggestions: crate::wording_suggestions::use_suggestion_state(assistant.session),
        open: use_signal(|| false),
        attention: crate::attention::use_topic_attention_from(
            "topic".into(),
            probe.reload,
            latch,
            use_signal(|| false),
            crate::attention::fixtures::unanswered_list,
        ),
    };
    let refused = ((probe.reload)() > 0).then_some(crate::refusal::Refusal::TopicUnavailable);
    let purge = use_callback(|_: crate::refusal::Refusal| {});
    let refusal = use_frame_refusal(refused, None, panels, latch, purge);
    use_hook(|| {
        let mut handed = probe.forms;
        handed.set(Some(forms));
    });
    rsx! {
        p { "refusal={refusal:?}" }
    }
}

#[test]
fn a_coded_refusal_clears_every_client_relay_draft() {
    let (mut dom, probe) = frame_dom(StoresHarness, ());
    settle(&mut dom);
    let forms = dom.in_runtime(|| *probe.forms.peek()).expect("the stores");
    let (pose, answer, correct, no_response) = dom.in_runtime(|| {
        (
            forms.pose.slot(Uuid::nil()),
            forms.answer.slot(number_key(1)),
            forms.correct.slot(number_key(1)),
            forms.no_response.slot(number_key(1)),
        )
    });
    let generation = dom.in_runtime(|| {
        // A question whose outcome is unknown, its form open; an answer in
        // flight; a typed correction; a confirmed no response's sentence and
        // an open result preview; the screen was left.
        let mut posing = pose.model;
        posing
            .write()
            .edit(RelayEdit::Text(RelayField::Question, "Folders?".into()));
        let _ = sent(posing.write().submit(topic()));
        let generation = posing.peek().generation;
        let _ = posing.write().settle(generation, Err(lost()));
        let mut open = pose.on_demand;
        open.write().opened();
        let mut answering = answer.model;
        answering.write().pin(&1);
        for edit in said_edits() {
            answering.write().edit(edit);
        }
        let _ = sent(answering.write().submit(topic()));
        let mut correcting = correct.model;
        correcting.write().pin(&correct_ctx(1, "Yes."));
        correcting
            .write()
            .edit(RelayEdit::Text(RelayField::Reason, "Misheard.".into()));
        record_receipt(
            forms.receipts,
            RelayFormKind::NoResponse,
            number_key(1),
            RelayReceipt::NoResponse(NoResponseReceipt {
                result: ClientNoResponseResultWire {
                    question: 1,
                    no_response: 1,
                    cursor: "c".into(),
                },
                relay: 1,
            }),
        );
        let mut preview = forms.preview;
        preview.set(Some(PreviewState::Invalidated));
        let mut away = no_response.on_demand;
        away.write().left();
        let generation = answering.peek().generation;
        generation
    });
    // Positive control: nothing is refused yet, the drafts are there.
    assert!(dioxus_ssr::render(&dom).contains("refusal=None"));
    dom.in_runtime(|| {
        assert!(pose.model.peek().unsettled());
        assert!(answer.model.peek().busy());
        assert_eq!(correct.model.peek().draft.reason, "Misheard.");
        assert_eq!(forms.receipts.peek().len(), 1);
    });
    dom.in_runtime(|| {
        let mut reload = probe.reload;
        reload += 1;
    });
    settle(&mut dom);
    let page = dioxus_ssr::render(&dom);
    assert!(page.contains("refusal=Some(TopicUnavailable)"), "{page}");
    dom.in_runtime(|| {
        assert_eq!(pose.model.peek().draft, QuestionDraft::default());
        assert!(!pose.model.peek().unsettled());
        assert_eq!(pose.model.peek().retry.request, None);
        assert!(!pose.on_demand.peek().open);
        assert!(!answer.model.peek().unsettled());
        assert_eq!(answer.model.peek().draft, StatementDraft::default());
        assert_eq!(correct.model.peek().draft, CorrectDraft::default());
        assert!(correct.model.peek().following);
        assert!(forms.receipts.peek().is_empty());
        assert_eq!(*forms.preview.peek(), None);
        assert!(no_response.on_demand.peek().away);
        // A late answer of a request sent before the refusal settles nothing.
        let mut answering = answer.model;
        assert!(answering
            .write()
            .settle(generation, Ok(result(1, Some(2))))
            .is_none());
    });
}

// ── The forms in a locale ──────────────────────────────────────────────────

/// The seven S-11 question and statement forms open with their problems in
/// `text`'s locale (the opening buttons, two of them saying why they wait).
#[component]
fn OpenFormsHarness(text: Text) -> Element {
    use_context_provider(|| text.locale());
    let open = || {
        let mut on_demand = OnDemand::default();
        on_demand.opened();
        on_demand
    };
    let slots = [
        use_signal(open),
        use_signal(open),
        use_signal(open),
        use_signal(open),
        use_signal(open),
        use_signal(open),
        use_signal(open),
    ];
    let invalid = |fields: &[(RelayField, Msg)]| {
        Issues::new(
            fields
                .iter()
                .map(|(field, message)| Issue {
                    field: *field,
                    message: message.clone(),
                })
                .collect(),
        )
    };
    let statement = vec![
        (RelayField::Quote, Msg::QuoteEmpty),
        (RelayField::Speaker, Msg::SpeakerEmpty),
        (RelayField::Channel, Msg::ChooseChannel),
        (RelayField::SaidOn, Msg::SaidOnFormat),
    ];
    let status = |n: usize| Some(FormStatus::Invalid(n));
    rsx! {
        FormDisclosureView { base: POSE_BASE, label: Msg::AskOpen, outcome: Msg::AskOpen, offered: true, on_demand: slots[0],
            QuestionView { base: POSE_BASE, draft: QuestionDraft::default(), issues: invalid(&[(RelayField::Question, Msg::ClientQuestionEmpty)]), status: status(1), busy: false }
        }
        FormDisclosureView { base: OPINION_BASE, label: Msg::OpinionOpen, outcome: Msg::OpinionOpen, offered: true, on_demand: slots[1],
            StatementView { base: OPINION_BASE, kind: StatementKind::Opinion, draft: StatementDraft::default(), candidates: vec![], issues: invalid(&statement), status: status(4), busy: false }
        }
        FormDisclosureView { base: answer_base(1), label: Msg::AnswerOpen, outcome: Msg::AnswerOpen, offered: true, on_demand: slots[2],
            StatementView { base: answer_base(1), kind: StatementKind::Answer, draft: StatementDraft { target: 1, ..StatementDraft::default() }, candidates: vec![], issues: invalid(&statement), status: status(4), busy: false }
        }
        FormDisclosureView { base: relay_base(1), label: Msg::RelayOpen, outcome: Msg::RelayOpen, offered: true, on_demand: slots[3], blocked_reason: Msg::ConfirmEarlierFirst,
            RelayView { base: relay_base(1), draft: RelayDraft { question: 1, ..RelayDraft::default() }, issues: invalid(&[(RelayField::Channel, Msg::ChooseChannel), (RelayField::RelayedOn, Msg::RelayDateFormat)]), status: status(2), busy: false, blocked: true }
        }
        FormDisclosureView { base: no_response_base(1), label: Msg::NoResponseOpen, outcome: Msg::NoResponseOpen, offered: true, on_demand: slots[4],
            NoResponseView { base: no_response_base(1), draft: NoResponseDraft { question: 1, relay: 1, ..NoResponseDraft::default() }, relay: 1, issues: invalid(&[(RelayField::CheckedOn, Msg::CheckDateFormat), (RelayField::NoResponseReason, Msg::NoResponseReasonEmpty)]), status: status(2), busy: false }
        }
        FormDisclosureView { base: correct_base(1), label: Msg::CorrectOpen, outcome: Msg::CorrectOpen, offered: true, on_demand: slots[5], blocked_reason: Msg::ClientNotRecorder,
            CorrectView { base: correct_base(1), draft: CorrectSpec::initial(&correct_ctx(1, "Yes.")), recorder: "owner", issues: invalid(&[(RelayField::Quote, Msg::NothingToCorrect), (RelayField::Reason, Msg::CorrectionReasonEmpty)]), status: status(2), busy: false, blocked: true }
        }
        FormDisclosureView { base: later_base(1), label: Msg::LaterOpen, outcome: Msg::LaterOpen, offered: true, on_demand: slots[6],
            StatementView { base: later_base(1), kind: StatementKind::Later, draft: StatementDraft { target: 1, ..StatementDraft::default() }, candidates: vec![], issues: invalid(&statement), status: status(4), busy: false }
        }
    }
}

/// The seven S-11 forms open with their problems, in `text`'s locale.
pub(crate) fn render_open_forms_in(text: Text) -> String {
    render(OpenFormsHarness, OpenFormsHarnessProps { text })
}

/// The result relay (its preview open, then invalid) and a client response
/// open with their problems in `text`'s locale, the response's every
/// conditional field shown.
#[component]
fn OpenResultFormsHarness(text: Text) -> Element {
    use_context_provider(|| text.locale());
    let open = || {
        let mut on_demand = OnDemand::default();
        on_demand.opened();
        on_demand
    };
    let slots = [use_signal(open), use_signal(open)];
    let official = official(1, None);
    let key = PreviewKey::of(&official);
    let relay_issues = Issues::new(vec![
        Issue {
            field: RelayField::Channel,
            message: Msg::ChooseChannel,
        },
        Issue {
            field: RelayField::RelayedOn,
            message: Msg::ResultDateFormat,
        },
    ]);
    let review_issues = Issues::new(vec![
        Issue {
            field: RelayField::Outcome,
            message: Msg::ChooseOutcome,
        },
        Issue {
            field: RelayField::Conditions,
            message: Msg::ClientConditionsEmpty,
        },
        Issue {
            field: RelayField::SaidOn,
            message: Msg::SaidBeforeRelay,
        },
        Issue {
            field: RelayField::Evidence,
            message: Msg::NoSuchEvidence,
        },
        Issue {
            field: RelayField::Relation,
            message: Msg::ChooseRelation { review: 2 },
        },
        Issue {
            field: RelayField::ReviewReason,
            message: Msg::ReviewReasonEmpty,
        },
    ]);
    let conditional = ReviewDraft {
        result_relay: 1,
        current: 2,
        outcome: "conditionally_accepted".into(),
        relation: CORRECTION.into(),
        ..ReviewDraft::default()
    };
    let changing = ReviewDraft {
        result_relay: 1,
        outcome: "change_requested".into(),
        ..ReviewDraft::default()
    };
    rsx! {
        FormDisclosureView { base: RESULT_BASE, label: Msg::ResultPreviewOpen, outcome: Msg::ResultPreviewOpen, offered: true, on_demand: slots[0], blocked_reason: Msg::ConfirmEarlierFirst,
            ResultPreviewBody { official: Some(official.clone()), state: PreviewState::Open(key), onclose: move |_| {},
                ResultRelayView { draft: ResultRelayDraft::default(), issues: relay_issues, status: Some(FormStatus::Invalid(2)), busy: false, blocked: true }
            }
        }
        ResultPreviewBody { official: None, state: PreviewState::Invalidated, onclose: move |_| {} }
        FormDisclosureView { base: review_base(1), label: Msg::ReviewOpen, outcome: Msg::ReviewOpen, offered: true, on_demand: slots[1],
            ReviewView { base: review_base(1), draft: conditional, binding: Msg::ReviewBindingPast { official_version: 1, relay: 1, current: 2 }, candidates: vec![], evidence: vec![evidence_candidate()], issues: review_issues, status: Some(FormStatus::Invalid(6)), busy: false }
        }
        ReviewView { base: review_base(2), draft: changing, binding: Msg::ReviewBinding { official_version: 1, relay: 2 }, candidates: vec![], evidence: vec![], issues: Issues::none(), status: None, busy: false }
    }
}

/// The result relay and client response forms open with their problems, in
/// `text`'s locale.
pub(crate) fn render_open_result_forms_in(text: Text) -> String {
    render(OpenResultFormsHarness, OpenResultFormsHarnessProps { text })
}

// ── The result relay and the client's response ─────────────────────────────

const UNDER_RECONSIDERATION: OfficialAgreementStateWire =
    OfficialAgreementStateWire::UnderReconsideration {
        reconsideration: 1,
        since_topic_version: 7,
    };

/// Official version `version` at decision wording `version + 1`, agreed at
/// Topic v6 and officialized on 1970-01-11 at 01:00 UTC.
fn official(
    version: u64,
    agreement: Option<OfficialAgreementStateWire>,
) -> ClientRelayOfficialWire {
    ClientRelayOfficialWire {
        official_version: version,
        wording_version: version + 1,
        topic_version: 6,
        wording: format!("Archive every folder monthly (v{version})."),
        conditions: Some("Only reversible operations".into()),
        uncertainty: None,
        agreement,
        officialized_at_micros: 10 * DAY + 3_600_000_000,
    }
}

/// Result relay `k` of official version 1, relayed on 1970-01-13.
fn result_relay(k: u64, reviews: Vec<ClientReviewWire>) -> ResultRelayWire {
    ResultRelayWire {
        result_relay: k,
        official_version: 1,
        wording_version: 2,
        official_topic_version: 6,
        agreement: None,
        currency: ResultRelayCurrencyWire::Current,
        wording: "Archive every folder monthly (v1).".into(),
        conditions: None,
        uncertainty: None,
        channel: ClientChannelWire::Email,
        relayed_on_micros: 12 * DAY,
        relayer: "consultant".into(),
        topic_version: 7,
        recorded_at_micros: 12 * DAY,
        reviews,
    }
}

fn reviewed(
    official: Option<ClientRelayOfficialWire>,
    relays: Vec<ResultRelayWire>,
) -> ClientRelayWire {
    let mut data = relay(vec![]);
    data.official = official;
    data.result_relays = relays;
    data.context_targets = targets();
    data.review_evidence_candidates = vec![evidence_candidate()];
    data
}

fn response(review: u64, outcome: ClientReviewOutcomeWire) -> ClientReviewWire {
    ClientReviewWire {
        review,
        outcome,
        conditions: None,
        quote: "We accept it.".into(),
        speaker: "Ms. Han".into(),
        channel: ClientChannelWire::Meeting,
        source_time_micros: 12 * DAY,
        recorder: "consultant".into(),
        topic_version: 7,
        recorded_at_micros: 12 * DAY,
        evidence: None,
        replaces: None,
        replaced_by: None,
        context_change: None,
    }
}

/// What a response to relay 1 (relayed on 1970-01-13) reads, its current
/// response `current`.
fn review_ctx(current: u64) -> ReviewCtx {
    ReviewCtx {
        result_relay: 1,
        relayed_on_micros: 12 * DAY,
        current,
    }
}

/// The edits of a valid response with outcome `outcome`.
fn review_edits(outcome: &str) -> Vec<RelayEdit> {
    vec![
        RelayEdit::Text(RelayField::Outcome, outcome.into()),
        RelayEdit::Text(RelayField::Quote, " Change the scope. ".into()),
        RelayEdit::Text(RelayField::Speaker, "Ms. Han".into()),
        RelayEdit::Text(RelayField::Channel, "meeting".into()),
        RelayEdit::Text(RelayField::SaidOn, "1970-01-13".into()),
    ]
}

/// The edits of a valid result relay.
fn result_edits() -> Vec<RelayEdit> {
    vec![
        RelayEdit::Text(RelayField::Channel, "email".into()),
        RelayEdit::Text(RelayField::RelayedOn, "1970-01-12".into()),
    ]
}

fn bytes<T: serde::Serialize>(request: &T) -> String {
    serde_json::to_string(request).expect("request bytes")
}

#[test]
fn a_result_relay_needs_a_channel_and_a_day_from_the_officialization_day_in_the_servers_wording() {
    let captured = ResultCtx::of(&official(1, None));
    let problems = |channel: &str, day: &str| {
        found(ResultRelaySpec::validate(&ResultRelayDraft {
            captured: Some(captured),
            channel: channel.into(),
            relayed_on: day.into(),
        }))
    };
    assert_eq!(
        problems("", "1970-01-12"),
        vec![(RelayField::Channel, "Choose the channel.".to_owned())]
    );
    for bad in ["", "1970-1-12", "1970-01-32", "12/01/1970", "1970-01-1"] {
        assert_eq!(
            problems("email", bad),
            vec![(
                RelayField::RelayedOn,
                "Enter the date the result was relayed as YYYY-MM-DD.".to_owned()
            )],
            "{bad}"
        );
    }
    // The day before the officialization day, whatever the hour.
    assert_eq!(
        problems("email", "1970-01-10"),
        vec![(
            RelayField::RelayedOn,
            "The date the result was relayed cannot be earlier than the day this official version was officialized.".to_owned()
        )]
    );
    // The officialization day itself and later days pass; the server
    // bounds the future.
    assert!(problems("email", "1970-01-11").is_empty());
    assert!(problems("call", "1970-01-12").is_empty());
    let request = ResultRelaySpec::request(
        topic(),
        &ResultRelayDraft {
            captured: Some(captured),
            channel: "call".into(),
            relayed_on: "1970-01-11".into(),
        },
    );
    assert_eq!(
        (request.channel, request.relayed_on_micros),
        (ClientChannelWire::Call, 10 * DAY)
    );
    // Both fields are reported at once.
    assert_eq!(problems("", "").len(), 2);
}

#[test]
fn client_validation_uses_the_server_wording_and_sends_nothing_invalid() {
    let submit = |ctx: ReviewCtx, edits: Vec<RelayEdit>| {
        let mut model = drafted::<ReviewSpec>(&ctx, edits);
        let submission = model.submit(topic());
        (submission, found(model.issues.clone()))
    };
    let problem_of = |ctx, edits: Vec<RelayEdit>, field| {
        let (submission, problems) = submit(ctx, edits);
        assert!(matches!(submission, Submission::Invalid(_)), "{problems:?}");
        problems
            .into_iter()
            .find(|(at, _)| *at == field)
            .map(|(_, message)| message)
    };
    let with = |extra: Vec<RelayEdit>| {
        let mut edits = review_edits("accepted");
        edits.extend(extra);
        edits
    };
    assert_eq!(
        problem_of(
            review_ctx(0),
            with(vec![RelayEdit::Text(RelayField::Outcome, String::new())]),
            RelayField::Outcome
        )
        .as_deref(),
        Some("Choose the client's response.")
    );
    assert_eq!(
        problem_of(
            review_ctx(0),
            with(vec![RelayEdit::Text(
                RelayField::Outcome,
                "conditionally_accepted".into()
            )]),
            RelayField::Conditions
        )
        .as_deref(),
        Some("Enter the conditions the client stated.")
    );
    assert_eq!(
        problem_of(
            review_ctx(0),
            with(vec![RelayEdit::Text(
                RelayField::SaidOn,
                "1970-01-12".into()
            )]),
            RelayField::SaidOn
        )
        .as_deref(),
        Some(
            "The date the client responded cannot be earlier than the day the result was relayed."
        )
    );
    assert_eq!(
        problem_of(
            review_ctx(0),
            with(vec![RelayEdit::Text(RelayField::SaidOn, "13 Jan".into())]),
            RelayField::SaidOn
        )
        .as_deref(),
        Some("Enter the date the client responded as YYYY-MM-DD.")
    );
    assert_eq!(
        problem_of(review_ctx(1), with(vec![]), RelayField::Relation).as_deref(),
        Some("Choose how this response relates to response 1.")
    );
    assert_eq!(
        problem_of(
            review_ctx(1),
            with(vec![RelayEdit::Text(
                RelayField::Relation,
                CORRECTION.into()
            )]),
            RelayField::ReviewReason
        )
        .as_deref(),
        Some("Enter why the record is corrected.")
    );
    assert_eq!(
        problem_of(
            review_ctx(0),
            with(vec![RelayEdit::Evidence {
                value: "material-00000000001f-v1".into(),
                citation: None
            }]),
            RelayField::Evidence
        )
        .as_deref(),
        Some("Choose evidence from this topic's materials that every topic member can see.")
    );
    // Nine marks of a change request: the server's limit and wording.
    let many = ClientContextCandidatesWire {
        claims: (1..=9)
            .map(|n| ClientClaimCandidateWire {
                claim_id: Uuid::from_u128(100 + n),
                version: 1,
                text: format!("Claim {n}"),
                state: "Uncertainty".into(),
            })
            .collect(),
        invariants: Vec::new(),
        decision: None,
    };
    let mut nine = review_edits("change_requested");
    nine.extend(candidates(&many).iter().map(checked));
    assert_eq!(
        problem_of(review_ctx(0), nine, RelayField::ReviewChanges).as_deref(),
        Some("Mark at most 8 records the client's words change.")
    );
    // A correction of response 1, and a marked change request citing
    // evidence, as the server reads them.
    let (corrected, _) = submit(
        review_ctx(1),
        with(vec![
            RelayEdit::Text(RelayField::Relation, CORRECTION.into()),
            RelayEdit::Text(RelayField::ReviewReason, " Misheard. ".into()),
        ]),
    );
    assert_eq!(
        sent(corrected).replaces,
        Some(ClientReviewReplacesRequestWire::Correction {
            review: 1,
            reason: "Misheard.".into(),
        })
    );
    let decision = candidates(&targets())
        .into_iter()
        .last()
        .expect("the decision candidate");
    let evidence = evidence_candidate();
    let mut marked = review_edits("change_requested");
    marked.push(checked(&decision));
    marked.push(RelayEdit::Evidence {
        value: review_evidence_value(&evidence),
        citation: evidence_of(
            &review_evidence_value(&evidence),
            std::slice::from_ref(&evidence),
        ),
    });
    let (marked, _) = submit(review_ctx(0), marked);
    let request = sent(marked);
    assert_eq!(
        request,
        RecordClientReviewWire {
            command_id: request.command_id,
            topic_id: topic(),
            result_relay: 1,
            outcome: ClientReviewOutcomeWire::ChangeRequested,
            conditions: None,
            quote: "Change the scope.".into(),
            speaker: "Ms. Han".into(),
            channel: ClientChannelWire::Meeting,
            source_time_micros: 12 * DAY,
            evidence: Some(MaterialCitationWire {
                material_id: Uuid::from_u128(30),
                version: 2,
            }),
            replaces: None,
            changes: vec![ClientContextMarkWire::Decision { wording_version: 2 }],
        }
    );
    let (later, _) = submit(
        review_ctx(1),
        with(vec![RelayEdit::Text(
            RelayField::Relation,
            LATER_RESPONSE.into(),
        )]),
    );
    assert_eq!(
        sent(later).replaces,
        Some(ClientReviewReplacesRequestWire::LaterResponse { review: 1 })
    );
}

#[test]
fn a_response_reports_every_visible_problem_at_once() {
    let empty = |ctx: ReviewCtx| {
        let mut model = FormModel::<ReviewSpec>::default();
        model.pin(&ctx);
        let first = match model.submit(topic()) {
            Submission::Invalid(field) => field,
            _ => panic!("an empty response is sent"),
        };
        assert_eq!(model.retry.request, None, "nothing is retained");
        (first, model.status.clone(), found(model.issues.clone()))
    };
    let visible = vec![
        (
            RelayField::Outcome,
            "Choose the client's response.".to_owned(),
        ),
        (RelayField::Quote, "Enter the client's words.".to_owned()),
        (RelayField::Speaker, "Enter who said it.".to_owned()),
        (RelayField::Channel, "Choose the channel.".to_owned()),
        (
            RelayField::SaidOn,
            "Enter the date the client responded as YYYY-MM-DD.".to_owned(),
        ),
    ];
    assert_eq!(
        empty(review_ctx(0)),
        (
            RelayField::Outcome,
            Some(FormStatus::Invalid(5)),
            visible.clone()
        )
    );
    // With a current response the relation is a field too.
    let mut related = visible;
    related.push((
        RelayField::Relation,
        "Choose how this response relates to response 2.".to_owned(),
    ));
    assert_eq!(
        empty(review_ctx(2)),
        (RelayField::Outcome, Some(FormStatus::Invalid(6)), related)
    );
    // An acceptance with conditions and a correction: every visible field's
    // problem at once, in field order.
    let mut model = drafted::<ReviewSpec>(
        &review_ctx(2),
        vec![
            RelayEdit::Text(RelayField::Outcome, "conditionally_accepted".into()),
            RelayEdit::Text(RelayField::SaidOn, "1970-01-12".into()),
            RelayEdit::Evidence {
                value: "material-000000000031-v1".into(),
                citation: None,
            },
            RelayEdit::Text(RelayField::Relation, CORRECTION.into()),
        ],
    );
    assert_eq!(
        model.submit(topic()),
        Submission::Invalid(RelayField::Conditions)
    );
    assert_eq!(model.status, Some(FormStatus::Invalid(7)));
    assert_eq!(
        found(model.issues.clone())
            .into_iter()
            .map(|(field, _)| field)
            .collect::<Vec<_>>(),
        vec![
            RelayField::Conditions,
            RelayField::Quote,
            RelayField::Speaker,
            RelayField::Channel,
            RelayField::SaidOn,
            RelayField::Evidence,
            RelayField::ReviewReason,
        ]
    );
    assert_eq!(model.retry.request, None);
}

#[test]
fn a_response_shows_conditions_relation_reason_and_marks_only_when_they_apply() {
    let base = review_base(1);
    let page = |draft: ReviewDraft| {
        render(
            ReviewHarness,
            ReviewHarnessProps {
                draft,
                issues: Issues::none(),
                status: None,
            },
        )
    };
    let has = |html: &str, field: RelayField| html.contains(&format!("id=\"{}\"", field.id(&base)));
    for (outcome, conditions, changes) in [
        ("", false, false),
        ("accepted", false, false),
        ("conditionally_accepted", true, false),
        ("not_accepted", false, true),
        ("change_requested", false, true),
    ] {
        let html = page(ReviewDraft {
            result_relay: 1,
            outcome: outcome.into(),
            ..ReviewDraft::default()
        });
        assert_eq!(
            has(&html, RelayField::Conditions),
            conditions,
            "{outcome}: {html}"
        );
        assert_eq!(
            has(&html, RelayField::ReviewChanges),
            changes,
            "{outcome}: {html}"
        );
        for absent in [RelayField::Relation, RelayField::ReviewReason] {
            assert!(!has(&html, absent), "{absent:?} {outcome}: {html}");
        }
        for always in [
            RelayField::Outcome,
            RelayField::Quote,
            RelayField::Speaker,
            RelayField::Channel,
            RelayField::SaidOn,
            RelayField::Evidence,
        ] {
            assert!(has(&html, always), "{always:?} {outcome}: {html}");
        }
    }
    // The relation only with a current response, the reason only for a
    // correction of it.
    let related = page(ReviewDraft {
        result_relay: 1,
        current: 2,
        ..ReviewDraft::default()
    });
    assert!(has(&related, RelayField::Relation), "{related}");
    assert!(
        related.contains(&en(Msg::RelationField { review: 2 })),
        "{related}"
    );
    assert!(!has(&related, RelayField::ReviewReason), "{related}");
    let correcting = page(ReviewDraft {
        result_relay: 1,
        current: 2,
        relation: CORRECTION.into(),
        ..ReviewDraft::default()
    });
    assert!(has(&correcting, RelayField::ReviewReason), "{correcting}");
    // A hidden field keeps its value but is neither checked nor sent.
    let decision = candidates(&targets())
        .into_iter()
        .last()
        .expect("the decision candidate");
    let mut edits = review_edits("conditionally_accepted");
    edits.extend([
        RelayEdit::Text(RelayField::Conditions, "After the audit.".into()),
        RelayEdit::Text(RelayField::Relation, CORRECTION.into()),
        RelayEdit::Text(RelayField::ReviewReason, "Misheard.".into()),
        RelayEdit::Text(RelayField::Outcome, "change_requested".into()),
        checked(&decision),
    ]);
    let mut model = drafted::<ReviewSpec>(&review_ctx(2), edits);
    model.edit(RelayEdit::Text(RelayField::Outcome, "accepted".into()));
    model.edit(RelayEdit::Text(RelayField::Relation, LATER_RESPONSE.into()));
    model.edit(RelayEdit::Text(RelayField::Conditions, " ".into()));
    assert_eq!(model.draft.reason, "Misheard.");
    assert_eq!(model.draft.marks.len(), 1);
    let request = sent(model.submit(topic()));
    assert_eq!(request.conditions, None);
    assert_eq!(
        request.replaces,
        Some(ClientReviewReplacesRequestWire::LaterResponse { review: 2 })
    );
    assert!(request.changes.is_empty());
    // Shown again, the kept values are what is checked and sent.
    let mut model = drafted::<ReviewSpec>(&review_ctx(2), {
        let mut edits = review_edits("change_requested");
        edits.extend([
            checked(&decision),
            RelayEdit::Text(RelayField::Relation, CORRECTION.into()),
        ]);
        edits
    });
    assert_eq!(
        model.submit(topic()),
        Submission::Invalid(RelayField::ReviewReason)
    );
    model.edit(RelayEdit::Text(
        RelayField::ReviewReason,
        "Misheard.".into(),
    ));
    let request = sent(model.submit(topic()));
    assert_eq!(
        request.changes,
        vec![ClientContextMarkWire::Decision { wording_version: 2 }]
    );
}

#[test]
fn the_form_has_no_default_outcome_and_offers_replacement_and_evidence_choices() {
    let page = |draft: ReviewDraft| {
        render(
            ReviewHarness,
            ReviewHarnessProps {
                draft,
                issues: Issues::none(),
                status: None,
            },
        )
    };
    let select = |html: &str, id: &str| -> String {
        between(html, &format!("<select id=\"{id}\""), "</select>").to_owned()
    };
    let base = review_base(1);
    let html = page(ReviewDraft {
        result_relay: 1,
        current: 1,
        ..ReviewDraft::default()
    });
    assert_in_order(
        &html,
        &[
            &format!(
                "aria-label=\"{}\"",
                esc(&en(Msg::ClientReviewFormName { relay: 1 }))
            ),
            &format!("id=\"{base}-binding\""),
            &esc(&en(Msg::OutcomeField)),
            &esc(&en(Msg::QuoteField)),
            &en(Msg::EvidenceField),
            &en(Msg::RelationField { review: 1 }),
            &esc(&en(Msg::ReviewHelp)),
            &en(Msg::RecordClientResponse),
        ],
    );
    // No outcome is chosen for the member.
    let outcome = select(&html, &RelayField::Outcome.id(&base));
    assert!(
        outcome.contains(&format!(
            "<option value=\"\" selected=true>{}</option>",
            en(Msg::FormChooseExplicitly)
        )),
        "{outcome}"
    );
    assert_eq!(outcome.matches("selected=true").count(), 1, "{outcome}");
    // The optional evidence starts at no evidence and offers the material
    // every member can see; the relation starts at an explicit choice.
    let evidence = select(&html, &format!("{base}-evidence"));
    assert!(
        evidence.contains(&format!("{}</option>", en(Msg::NoEvidenceOption))),
        "{evidence}"
    );
    assert!(evidence.contains("“Client mail” v2</option>"), "{evidence}");
    assert!(
        !evidence.contains(&en(Msg::FormChooseExplicitly)),
        "{evidence}"
    );
    let relation = select(&html, &format!("{base}-relation"));
    for option in [
        en(Msg::FormChooseExplicitly),
        en(Msg::RelationLater),
        en(Msg::RelationCorrection { review: 1 }),
    ] {
        assert!(relation.contains(&option), "{option}: {relation}");
    }
    // The response's marks are not worded as the statements' marks.
    let marking = page(ReviewDraft {
        result_relay: 1,
        outcome: "not_accepted".into(),
        ..ReviewDraft::default()
    });
    assert!(
        marking.contains(&esc(&en(Msg::ReviewChangesLegend))),
        "{marking}"
    );
    assert!(
        marking.contains(&esc(&en(Msg::ReviewChangesHelp))),
        "{marking}"
    );
    assert!(
        !marking.contains(&esc(&en(Msg::ChangesLegend))),
        "{marking}"
    );
    for absent in ["<article", "role=\"status\"", "role=\"alert\"", "(S-"] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

#[test]
fn evidence_choices_carry_a_pseudonym_and_map_back_to_the_material() {
    let candidate = evidence_candidate();
    let value = review_evidence_value(&candidate);
    assert_eq!(
        value,
        format!(
            "{}-v2",
            crate::form::record_anchor("material", &candidate.material_id)
        )
    );
    let html = render(
        ReviewHarness,
        ReviewHarnessProps {
            draft: ReviewDraft {
                result_relay: 1,
                ..ReviewDraft::default()
            },
            issues: Issues::none(),
            status: None,
        },
    );
    assert!(
        html.contains(&format!("<option value=\"{value}\">")),
        "{html}"
    );
    // No identifier of a record reaches the page.
    assert!(!crate::test_support::has_uuid(&html), "{html}");
    // The value names the material again, among those on screen only.
    let citation = MaterialCitationWire {
        material_id: candidate.material_id,
        version: 2,
    };
    assert_eq!(
        evidence_of(&value, std::slice::from_ref(&candidate)),
        Some(citation.clone())
    );
    assert_eq!(evidence_of(&value, &[]), None);
    assert_eq!(
        evidence_of(
            &format!("{}:2", candidate.material_id),
            std::slice::from_ref(&candidate)
        ),
        None
    );
    let mut edits = review_edits("accepted");
    edits.push(RelayEdit::Evidence {
        value: value.clone(),
        citation: evidence_of(&value, &[candidate]),
    });
    let mut model = drafted::<ReviewSpec>(&review_ctx(0), edits);
    assert_eq!(sent(model.submit(topic())).evidence, Some(citation));
    // Back to no evidence: none is sent.
    let mut model = drafted::<ReviewSpec>(&review_ctx(0), {
        let mut edits = review_edits("accepted");
        edits.push(RelayEdit::Evidence {
            value: String::new(),
            citation: None,
        });
        edits
    });
    assert_eq!(sent(model.submit(topic())).evidence, None);
}

#[test]
fn the_form_pins_its_first_edit_including_no_response_through_live_reads_and_reload() {
    for original in [0, 1] {
        // The first touch pins the relay's current response, even none.
        let mut model = FormModel::<ReviewSpec>::default();
        model.pin(&review_ctx(original));
        for edit in review_edits("accepted") {
            model.edit(edit);
        }
        if original != 0 {
            model.edit(RelayEdit::Text(RelayField::Relation, LATER_RESPONSE.into()));
        }
        // A live read and a read again show response `original + 1`: the
        // draft keeps the response it was started against.
        model.observe_reload(1);
        model.observe_reload(2);
        let later = review_ctx(original + 1);
        assert_eq!(model.shown(&later).current, original);
        model.pin(&later);
        let sent_first = sent(model.submit(topic()));
        assert_eq!(
            sent_first.replaces,
            (original != 0)
                .then_some(ClientReviewReplacesRequestWire::LaterResponse { review: original })
        );
        // A conflict alone keeps it; a read again after it starts again
        // from the read.
        let generation = model.generation;
        let _ = model.settle(generation, Err(conflict()));
        assert_eq!(model.draft.current, original);
        model.observe_reload(3);
        assert!(model.following);
        assert_eq!(model.shown(&later).current, original + 1);
        model.pin(&later);
        for edit in review_edits("accepted") {
            model.edit(edit);
        }
        model.edit(RelayEdit::Text(RelayField::Relation, LATER_RESPONSE.into()));
        let fresh = sent(model.submit(topic()));
        assert_ne!(fresh.command_id, sent_first.command_id);
        assert_eq!(
            fresh.replaces,
            Some(ClientReviewReplacesRequestWire::LaterResponse {
                review: original + 1
            })
        );
        // Lost, then a live read showing a newer response and a read again:
        // the same submit resends the fresh request byte for byte.
        let generation = model.generation;
        let _ = model.settle(generation, Err(lost()));
        model.observe_reload(4);
        model.pin(&review_ctx(original + 2));
        assert_eq!(bytes(&sent(model.submit(topic()))), bytes(&fresh));
    }
}

#[test]
fn only_a_reload_after_a_conflict_starts_a_new_response_command() {
    conflict_then_reload::<ReviewSpec>(&review_ctx(1), {
        let mut edits = review_edits("change_requested");
        edits.push(RelayEdit::Text(RelayField::Relation, LATER_RESPONSE.into()));
        edits
    });
    // Without a read again the same input keeps its command id.
    let mut model = drafted::<ReviewSpec>(&review_ctx(0), review_edits("accepted"));
    let first = sent(model.submit(topic()));
    let generation = model.generation;
    let _ = model.settle(generation, Err(conflict()));
    assert_eq!(sent(model.submit(topic())).command_id, first.command_id);
}

/// Opens the result relay form of the screen in `dom` as its opening button
/// does: the preview opens at what the read shows.
fn open_result(dom: &mut VirtualDom, slot: FormSlot<ResultRelaySpec>) {
    dom.in_runtime(|| {
        let mut open = slot.on_demand;
        open.write().opened();
    });
    settle(dom);
}

#[test]
fn the_preview_shows_only_the_official_content_where_it_stands_and_the_boundary() {
    for (agreement, standing, text) in [
        (None, "current", en(Msg::PreviewCurrent)),
        (
            Some(UNDER_RECONSIDERATION),
            "under_reconsideration",
            "Under reconsideration: official version 1 is being reconsidered (reconsideration 1, since Topic v7). Tell the client that this result is under reconsideration.".to_owned(),
        ),
        (
            Some(OfficialAgreementStateWire::NotCurrent {
                agreed_topic_version: 6,
            }),
            "not_current",
            "Official version 1 is no longer the current agreement: the topic changed after Topic v6. It stays the official content; tell the client so.".to_owned(),
        ),
    ] {
        let current = official(1, agreement);
        let (mut dom, probe) = area_dom(reviewed(Some(current.clone()), vec![result_relay(1, vec![])]));
        let forms = forms_of(&dom, probe);
        let slot = dom.in_runtime(|| forms.result.slot(Uuid::nil()));
        assert!(!html(&mut dom).contains("id=\"client-result-preview\""));
        open_result(&mut dom, slot);
        let page = html(&mut dom);
        assert_in_order(
            &page,
            &[
                "<p id=\"client-result-review-status\"",
                "id=\"client-result-relay-toggle\"",
                "<section id=\"client-result-preview\"",
                "<ol id=\"client-result-relays\"",
            ],
        );
        let region = between(&page, "<section id=\"client-result-preview\"", "</section>");
        assert_in_order(
            region,
            &[
                &format!("aria-label=\"{}\" tabindex=\"-1\"", en(Msg::ResultPreviewLabel)),
                "Relay preview: official version 1</h4>",
                "<p id=\"client-result-preview-version\">Official version 1 · Decision wording v2 · Topic v6 · officialized 1970-01-11 01:00:00 UTC</p>",
                &format!("<p id=\"client-result-preview-standing\" data-official-standing=\"{standing}\">{text}</p>"),
                "<p id=\"client-result-preview-wording\" class=\"pre-wrap\">Archive every folder monthly (v1).</p>",
                "<p id=\"client-result-preview-conditions\" class=\"pre-wrap\">Only reversible operations</p>",
                "<p id=\"client-result-preview-uncertainty\" class=\"pre-wrap\">None stated</p>",
                "<p id=\"client-result-preview-boundary\">Internal agreement and client acceptance are separate.</p>",
                "<p id=\"client-result-preview-excluded\">Only the official wording, conditions, uncertainty and version are relayed. Positions, reasons, member handles, private content and execution state are not part of the relay.</p>",
                // The boundary sentence describes the relay form.
                "id=\"client-result-relay-form-element\" aria-label=\"Record that this result was relayed to the client\" aria-describedby=\"client-result-preview-boundary\"",
                &format!("{}</label>", en(Msg::ChannelField)),
                &format!("{}</option>", en(Msg::FormChooseExplicitly)),
                &format!("{}</label>", en(Msg::RelayedOnField)),
                &en(Msg::RecordResultRelay),
                "</form>",
            ],
        );
        // Only the official content: no handle, agreement, premise or
        // execution fact, and nothing the member has not done yet.
        for absent in [
            "consultant",
            "owner",
            "Agreed by",
            "Officialized by",
            "Premises",
            "Execution",
            "halted",
            "Halted",
            "client-result-preview-invalid",
            "<article",
            "role=\"status\"",
            "role=\"alert\"",
            "00000000-",
        ] {
            assert!(!region.contains(absent), "{absent}: {region}");
        }
        dom.in_runtime(|| {
            assert_eq!(
                slot.model.peek().draft.captured,
                Some(ResultCtx::of(&current))
            );
            assert_eq!(
                *forms.preview.peek(),
                Some(PreviewState::Open(PreviewKey::of(&current)))
            );
        });
    }
}

#[test]
fn a_read_that_changes_the_official_version_or_its_standing_invalidates_an_open_preview_for_good() {
    let current = official(1, None);
    let data = reviewed(Some(current.clone()), vec![]);
    for changed in [
        official(1, Some(UNDER_RECONSIDERATION)),
        official(
            1,
            Some(OfficialAgreementStateWire::NotCurrent {
                agreed_topic_version: 6,
            }),
        ),
        official(2, None),
    ] {
        let (mut dom, probe) = area_dom(data.clone());
        let forms = forms_of(&dom, probe);
        let slot = dom.in_runtime(|| forms.result.slot(Uuid::nil()));
        open_result(&mut dom, slot);
        assert!(html(&mut dom).contains("id=\"client-result-relay-form-element\""));
        apply_read(&mut dom, probe, reviewed(Some(changed), vec![]), false);
        let page = html(&mut dom);
        let region = between(&page, "<section id=\"client-result-preview\"", "</section>");
        assert_in_order(
            region,
            &[
                &format!(
                    "<p id=\"client-result-preview-invalid\">{}</p>",
                    en(Msg::ResultPreviewInvalid)
                ),
                "id=\"client-result-preview-close\"",
                &en(Msg::ClosePreview),
            ],
        );
        for absent in [
            "<form",
            "client-result-preview-wording",
            "client-result-preview-boundary",
        ] {
            assert!(!region.contains(absent), "{absent}: {region}");
        }
        dom.in_runtime(|| assert_eq!(*forms.preview.peek(), Some(PreviewState::Invalidated)));
        // A later read showing what it captured does not revive it.
        apply_read(&mut dom, probe, data.clone(), false);
        let page = html(&mut dom);
        assert!(page.contains("client-result-preview-invalid"), "{page}");
        assert!(
            !page.contains("id=\"client-result-relay-form-element\""),
            "{page}"
        );
        // Closed, the opener previews the official content now shown.
        dom.in_runtime(|| {
            let mut open = slot.on_demand;
            open.write().closed();
        });
        let page = html(&mut dom);
        assert!(!page.contains("id=\"client-result-preview\""), "{page}");
        dom.in_runtime(|| assert_eq!(*forms.preview.peek(), None));
        open_result(&mut dom, slot);
        assert!(html(&mut dom).contains("id=\"client-result-relay-form-element\""));
    }
    assert_eq!(en(Msg::ResultPreviewInvalid), "This preview is no longer valid: the official version or its reconsideration state changed. Close it and preview the current official version again.");
}

#[test]
fn a_result_relay_sends_what_its_preview_captured_when_it_opened() {
    let opened = official(1, None);
    let (mut dom, probe) = area_dom(reviewed(Some(opened.clone()), vec![]));
    let forms = forms_of(&dom, probe);
    let slot = dom.in_runtime(|| forms.result.slot(Uuid::nil()));
    open_result(&mut dom, slot);
    let moved = official(1, Some(UNDER_RECONSIDERATION));
    // The member types while the preview shows version 1 as current.
    dom.in_runtime(|| {
        let mut model = slot.model;
        let mut model = model.write();
        for edit in result_edits() {
            model.pin(&Some(ResultCtx::of(&opened)));
            model.edit(edit);
        }
    });
    // A read moves where version 1 stands: the preview is invalid and its
    // form is gone, so nothing can be sent from it.
    apply_read(
        &mut dom,
        probe,
        reviewed(Some(moved.clone()), vec![]),
        false,
    );
    let page = html(&mut dom);
    assert!(page.contains("client-result-preview-invalid"), "{page}");
    assert!(
        !page.contains("id=\"client-result-relay-form-element\""),
        "{page}"
    );
    // Whatever read a touch sees, the request is what the preview captured.
    let request = dom.in_runtime(|| {
        let mut model = slot.model;
        let mut model = model.write();
        model.pin(&Some(ResultCtx::of(&moved)));
        sent(model.submit(topic()))
    });
    assert_eq!(
        (request.official_version, request.agreement),
        (1, None),
        "what the preview captured"
    );
    assert_eq!(
        (request.channel, request.relayed_on_micros),
        (ClientChannelWire::Email, 11 * DAY)
    );
}

#[test]
fn an_invalidated_preview_keeps_an_unknown_relay_confirmable() {
    let opened = official(1, None);
    let (mut dom, probe) = area_dom(reviewed(Some(opened.clone()), vec![]));
    let forms = forms_of(&dom, probe);
    let slot = dom.in_runtime(|| forms.result.slot(Uuid::nil()));
    open_result(&mut dom, slot);
    let request = lose(
        &mut dom,
        slot,
        &Some(ResultCtx::of(&opened)),
        result_edits(),
    );
    assert_eq!((request.official_version, request.agreement), (1, None));
    let check = |dom: &mut VirtualDom| {
        let page = html(dom);
        assert!(
            between(&page, "id=\"client-result-relay-toggle\"", ">")
                .contains("aria-expanded=\"true\""),
            "{page}"
        );
        let region = between(&page, "<section id=\"client-result-preview\"", "</section>");
        assert_in_order(
            region,
            &[
                "client-result-preview-invalid",
                "id=\"client-result-preview-close\"",
                "id=\"client-result-relay-form-element\"",
                "id=\"client-result-relay-submit\"",
                &en(Msg::FormUnknown),
            ],
        );
        // No boundary sentence is drawn, so the form names only its status
        // line (no reference to an element that is not there).
        assert!(
            region.contains("aria-describedby=\"client-result-relay-status\""),
            "{region}"
        );
        assert!(
            !region.contains("client-result-preview-boundary"),
            "{region}"
        );
    };
    // The relay was recorded after all and a new official version followed.
    let mut replaced = result_relay(1, vec![]);
    replaced.currency = ResultRelayCurrencyWire::Replaced {
        current_official_version: 2,
    };
    apply_read(
        &mut dom,
        probe,
        reviewed(Some(official(2, None)), vec![replaced]),
        false,
    );
    check(&mut dom);
    // The official content vanishes from the read: absence is no
    // confirmation, the form stays offered.
    apply_read(&mut dom, probe, reviewed(None, vec![]), true);
    check(&mut dom);
    // The same submit sends the retained request, byte for byte.
    let again = dom.in_runtime(|| {
        let mut model = slot.model;
        let mut model = model.write();
        model.pin(&None);
        sent(model.submit(topic()))
    });
    assert_eq!(bytes(&again), bytes(&request));
    // Positive control: confirmed, the form is no longer offered without
    // official content; the success sentence stays.
    let generation = dom.in_runtime(|| slot.model.peek().generation);
    dom.in_scope(ScopeId::ROOT, || {
        forms.result.answered(
            Uuid::nil(),
            generation,
            RESULT_BASE,
            &request,
            Ok(ResultReviewRelayResultWire {
                result_relay: 1,
                official_version: 1,
                cursor: "c".into(),
            }),
        );
    });
    let page = html(&mut dom);
    assert!(
        !page.contains("id=\"client-result-relay-toggle\""),
        "{page}"
    );
    assert!(!page.contains("id=\"client-result-preview\""), "{page}");
    assert!(
        page.contains(&en(Msg::ResultRelayRecorded {
            relay: 1,
            official_version: 1
        })),
        "{page}"
    );
}

#[test]
fn an_unknown_result_relay_stays_confirmable_through_a_new_official_version_and_a_read_again() {
    let current = official(1, None);
    let (mut dom, probe) = area_dom(reviewed(Some(current.clone()), vec![]));
    let forms = forms_of(&dom, probe);
    let slot = dom.in_runtime(|| forms.result.slot(Uuid::nil()));
    open_result(&mut dom, slot);
    let sent_first = lose(
        &mut dom,
        slot,
        &Some(ResultCtx::of(&current)),
        result_edits(),
    );
    // A live read shows the relay committed after all, then a new official
    // version, then the member reads again.
    apply_read(
        &mut dom,
        probe,
        reviewed(Some(current.clone()), vec![result_relay(1, vec![])]),
        false,
    );
    let mut replaced = result_relay(1, vec![]);
    replaced.currency = ResultRelayCurrencyWire::Replaced {
        current_official_version: 2,
    };
    apply_read(
        &mut dom,
        probe,
        reviewed(Some(official(2, None)), vec![replaced.clone()]),
        false,
    );
    apply_read(
        &mut dom,
        probe,
        reviewed(Some(official(2, None)), vec![replaced]),
        true,
    );
    let page = html(&mut dom);
    let status = between(&page, "id=\"client-result-relay-status\"", "</p>");
    assert!(status.contains(&en(Msg::FormUnknown)), "{status}");
    assert!(page.contains("<li id=\"client-result-relay-1\""), "{page}");
    // The response forms wait meanwhile.
    assert_eq!(
        reason_of(&page, &review_base(1)),
        Some(en(Msg::ConfirmEarlierFirst))
    );
    // No recovery of the previous generation outside the form.
    for absent in [
        "-recovery",
        "Outcome unknown. Reload",
        "Confirming result relay",
    ] {
        assert!(!page.contains(absent), "{absent}: {page}");
    }
    // A member edit is not the request that was lost: nothing is sent.
    dom.in_runtime(|| {
        let mut model = slot.model;
        assert!(model.peek().retry.unknown);
        let mut model = model.write();
        model.edit(RelayEdit::Text(RelayField::Channel, "call".into()));
        assert_eq!(model.submit(topic()), Submission::Edited);
        assert_eq!(model.status, Some(FormStatus::UnconfirmedEdited));
    });
    // Reverted, the same submit sends the exact retained request, whatever
    // the read shows now.
    let again = dom.in_runtime(|| {
        let mut model = slot.model;
        let mut model = model.write();
        model.edit(RelayEdit::Text(RelayField::Channel, "email".into()));
        model.pin(&Some(ResultCtx::of(&official(2, None))));
        sent(model.submit(topic()))
    });
    assert_eq!(again, sent_first, "the exact retained request");
}

#[test]
fn a_result_relay_conflict_says_to_preview_again_and_only_a_reload_after_it_starts_a_new_command() {
    let current = official(1, None);
    let (mut dom, probe) = area_dom(reviewed(Some(current.clone()), vec![]));
    let forms = forms_of(&dom, probe);
    let slot = dom.in_runtime(|| forms.result.slot(Uuid::nil()));
    open_result(&mut dom, slot);
    let first = dom.in_runtime(|| {
        let mut model = slot.model;
        let mut model = model.write();
        let ctx = Some(ResultCtx::of(&current));
        model.pin(&ctx);
        for edit in result_edits() {
            model.edit(edit);
        }
        let first = sent(model.submit(topic()));
        let generation = model.generation;
        let _ = model.settle(generation, Err(conflict()));
        // Without a read again the same input keeps its command id.
        assert_eq!(sent(model.submit(topic())), first);
        let generation = model.generation;
        let _ = model.settle(generation, Err(conflict()));
        first
    });
    let page = html(&mut dom);
    let status = between(&page, "id=\"client-result-relay-status\"", "</p>");
    assert!(
        status.contains(&esc(&en(FormStatus::Conflict(
            crate::machine_text::CONFLICT.into()
        )
        .message()))),
        "{status}"
    );
    assert!(!page.contains("role=\"status\" tabindex"), "{page}");
    // The read again discards the conflicted draft and its command, what
    // its preview captured with it, and so closes the preview: no form is
    // left that would send no official version.
    apply_read(
        &mut dom,
        probe,
        reviewed(Some(current.clone()), vec![]),
        true,
    );
    let page = html(&mut dom);
    assert!(!page.contains("id=\"client-result-preview\""), "{page}");
    dom.in_runtime(|| {
        assert_eq!(*forms.preview.peek(), None);
        assert!(!slot.on_demand.peek().open, "the form is closed");
        let model = slot.model.peek();
        assert_eq!(model.retry.request, None, "the read again forgot it");
        assert_eq!(model.draft, ResultRelayDraft::default());
    });
    // Previewing again, as its opening button does, captures what the read
    // shows; the member's new input sends it with a new command.
    open_result(&mut dom, slot);
    let page = html(&mut dom);
    assert!(
        page.contains("<section id=\"client-result-preview\""),
        "{page}"
    );
    let fresh = dom.in_runtime(|| {
        let mut model = slot.model;
        let mut model = model.write();
        for edit in result_edits() {
            model.edit(edit);
        }
        sent(model.submit(topic()))
    });
    assert_ne!(fresh.command_id, first.command_id);
    assert_eq!(
        (fresh.official_version, fresh.agreement),
        (1, None),
        "what the new preview captured"
    );
}

/// Submits form `slot` with `ctx` pinned and `edits` applied; its request
/// and the generation it was sent at.
fn send_now<S: FormSpec>(
    dom: &mut VirtualDom,
    slot: FormSlot<S>,
    ctx: &S::Ctx,
    edits: Vec<S::Edit>,
) -> (S::Request, u64) {
    dom.in_runtime(|| {
        let mut model = slot.model;
        let mut model = model.write();
        model.pin(ctx);
        for edit in edits {
            model.edit(edit);
        }
        let request = sent(model.submit(topic()));
        (request, model.generation)
    })
}

#[test]
fn a_result_relay_success_closes_only_its_preview() {
    let current = official(1, None);
    let (mut dom, probe) = area_dom(reviewed(
        Some(current.clone()),
        vec![result_relay(1, vec![])],
    ));
    let forms = forms_of(&dom, probe);
    let (result, review) = dom.in_runtime(|| {
        (
            forms.result.slot(Uuid::nil()),
            forms.review.slot(number_key(1)),
        )
    });
    open_result(&mut dom, result);
    // A confirmed client response leaves the preview open.
    dom.in_runtime(|| {
        let mut open = review.on_demand;
        open.write().opened();
    });
    let (request, generation) =
        send_now(&mut dom, review, &review_ctx(0), review_edits("accepted"));
    dom.in_scope(ScopeId::ROOT, || {
        forms.review.answered(
            number_key(1),
            generation,
            &review_base(1),
            &request,
            Ok(ClientReviewResultWire {
                review: 1,
                result_relay: 1,
                official_version: 1,
                context_topic_version: None,
                cursor: "c".into(),
            }),
        );
    });
    settle(&mut dom);
    dom.in_runtime(|| {
        assert_eq!(
            *forms.preview.peek(),
            Some(PreviewState::Open(PreviewKey::of(&current)))
        );
        assert!(result.on_demand.peek().open);
        assert!(!review.on_demand.peek().open);
        let mut open = review.on_demand;
        open.write().opened();
    });
    // The result relay's own confirmation closes its preview, and only it.
    let (request, generation) = send_now(
        &mut dom,
        result,
        &Some(ResultCtx::of(&current)),
        result_edits(),
    );
    dom.in_scope(ScopeId::ROOT, || {
        forms.result.answered(
            Uuid::nil(),
            generation,
            RESULT_BASE,
            &request,
            Ok(ResultReviewRelayResultWire {
                result_relay: 2,
                official_version: 1,
                cursor: "c".into(),
            }),
        );
    });
    let page = html(&mut dom);
    dom.in_runtime(|| {
        assert_eq!(*forms.preview.peek(), None);
        assert!(!result.on_demand.peek().open);
        assert!(review.on_demand.peek().open, "the response form stays open");
        assert_eq!(
            result.on_demand.peek().focus_pending,
            Some(Landing::ClientResultRelay { result_relay: 2 })
        );
        assert_eq!(
            forms
                .receipts
                .peek()
                .get(&(RelayFormKind::ResultRelay, Uuid::nil())),
            Some(&RelayReceipt::ResultRelayed(ResultReviewRelayResultWire {
                result_relay: 2,
                official_version: 1,
                cursor: "c".into(),
            }))
        );
    });
    assert!(!page.contains("id=\"client-result-preview\""), "{page}");
    assert!(
        page.contains(&en(Msg::ResultRelayRecorded {
            relay: 2,
            official_version: 1
        })),
        "{page}"
    );
    // The response's receipt stays its own (its form was opened again, so
    // its sentence is not shown).
    dom.in_runtime(|| {
        assert!(matches!(
            forms
                .receipts
                .peek()
                .get(&(RelayFormKind::Review, number_key(1))),
            Some(RelayReceipt::Reviewed(_))
        ));
    });
}

#[test]
fn the_result_relay_and_each_response_wait_for_one_another() {
    let current = official(1, None);
    let data = reviewed(
        Some(current.clone()),
        vec![result_relay(2, vec![]), result_relay(1, vec![])],
    );
    // Positive control: nothing unconfirmed, nothing waits.
    let (mut dom, probe) = area_dom(data.clone());
    let page = html(&mut dom);
    for base in [RESULT_BASE.to_owned(), review_base(1), review_base(2)] {
        assert_eq!(reason_of(&page, &base), None, "{base}");
    }
    // An unconfirmed result relay holds every response form.
    let forms = forms_of(&dom, probe);
    let result = dom.in_runtime(|| forms.result.slot(Uuid::nil()));
    open_result(&mut dom, result);
    let _ = lose(
        &mut dom,
        result,
        &Some(ResultCtx::of(&current)),
        result_edits(),
    );
    let page = html(&mut dom);
    let wait = Some(en(Msg::ConfirmEarlierFirst));
    assert_eq!(reason_of(&page, &review_base(1)), wait);
    assert_eq!(reason_of(&page, &review_base(2)), wait);
    assert_eq!(reason_of(&page, RESULT_BASE), None);
    // An unconfirmed response holds the result relay, not the other
    // response.
    let (mut dom, probe) = area_dom(data);
    let forms = forms_of(&dom, probe);
    let review = dom.in_runtime(|| forms.review.slot(number_key(1)));
    let _ = lose(&mut dom, review, &review_ctx(0), review_edits("accepted"));
    let page = html(&mut dom);
    assert_eq!(reason_of(&page, RESULT_BASE), wait);
    assert_eq!(reason_of(&page, &review_base(1)), None);
    assert_eq!(reason_of(&page, &review_base(2)), None);
    // A held opening button does not open its form.
    let toggle = between(&page, "id=\"client-result-relay-toggle\"", ">");
    assert!(toggle.contains("aria-expanded=\"false\""), "{toggle}");
}

#[test]
fn a_response_to_a_relay_a_read_added_after_the_preview_opened_holds_the_result_relay() {
    let current = official(1, None);
    let ctx = Some(ResultCtx::of(&current));
    let (mut dom, probe, mut drawn) = noted_area_dom(reviewed(Some(current.clone()), vec![]));
    let forms = forms_of(&dom, probe);
    // The member opens the preview and fills in the result relay.
    act(&mut dom, &mut drawn, RESULT_TOGGLE, Act::Click);
    let result = dom.in_runtime(|| forms.result.slot(Uuid::nil()));
    dom.in_runtime(|| {
        let mut model = result.model;
        let mut model = model.write();
        for edit in result_edits() {
            model.edit(edit);
        }
    });
    settle_noting(&mut dom, &mut drawn);
    // A live read adds result relay 1 after the result relay form is drawn.
    set_read(
        &mut dom,
        probe,
        reviewed(Some(current.clone()), vec![result_relay(1, vec![])]),
        false,
    );
    settle_noting(&mut dom, &mut drawn);
    let page = html(&mut dom);
    // Positive control: nothing is unconfirmed yet, nothing waits.
    assert_eq!(reason_of(&page, RESULT_BASE), None, "{page}");
    assert!(
        page.contains("<section id=\"client-result-preview\""),
        "{page}"
    );
    // The new relay's response is sent and its outcome is lost.
    let review = dom.in_runtime(|| forms.review.slot(number_key(1)));
    dom.in_runtime(|| {
        let mut model = review.model;
        let mut model = model.write();
        model.pin(&review_ctx(0));
        for edit in review_edits("accepted") {
            model.edit(edit);
        }
        let _ = sent(model.submit(topic()));
        let generation = model.generation;
        let _ = model.settle(generation, Err(lost()));
        assert!(model.retry.unknown);
    });
    settle_noting(&mut dom, &mut drawn);
    // The open result relay form says why it waits and sends nothing.
    let page = html(&mut dom);
    assert_eq!(
        reason_of(&page, RESULT_BASE),
        Some(en(Msg::ConfirmEarlierFirst)),
        "{page}"
    );
    act(
        &mut dom,
        &mut drawn,
        "client-result-relay-form-element",
        Act::Submit,
    );
    dom.in_runtime(|| {
        let model = result.model.peek();
        assert!(!model.retry.pending, "nothing is sent");
        assert_eq!(model.retry.request, None);
        assert_eq!(model.draft.captured, ctx);
    });
}

#[test]
fn opening_the_preview_focuses_it_and_escape_closes_it_back_to_its_opening_button() {
    use crate::section_scroll::FocusRequest;
    let (mut dom, probe, mut drawn) = noted_area_dom(reviewed(Some(official(1, None)), vec![]));
    let forms = forms_of(&dom, probe);
    let _ = focus_asked();
    // Positive control: another form's opening button focuses its first
    // field, as every form's does.
    act(&mut dom, &mut drawn, "client-question-toggle", Act::Click);
    assert_eq!(
        focus_asked(),
        vec![FocusRequest::FirstField("client-question-form".into())]
    );
    let result = dom.in_runtime(|| forms.result.slot(Uuid::nil()));
    let opened = |dom: &mut VirtualDom, drawn: &mut Drawn| {
        act(dom, drawn, RESULT_TOGGLE, Act::Click);
        assert_eq!(
            focus_asked(),
            vec![FocusRequest::Element(RESULT_PREVIEW.into())],
            "the preview region, not its first field"
        );
        let page = html(dom);
        assert!(
            page.contains("<section id=\"client-result-preview\""),
            "{page}"
        );
    };
    let closed = |dom: &mut VirtualDom, from: &str| {
        assert_eq!(
            focus_asked(),
            vec![FocusRequest::Element(RESULT_TOGGLE.into())],
            "{from}"
        );
        dom.in_runtime(|| {
            assert!(!result.on_demand.peek().open, "{from}");
            assert_eq!(*forms.preview.peek(), None, "{from}");
        });
        let page = html(dom);
        assert!(
            !page.contains("id=\"client-result-preview\""),
            "{from}: {page}"
        );
    };
    // Escape from the region or either field closes it.
    for from in [
        RESULT_PREVIEW.to_owned(),
        RelayField::Channel.id(RESULT_BASE),
        RelayField::RelayedOn.id(RESULT_BASE),
    ] {
        opened(&mut dom, &mut drawn);
        act(&mut dom, &mut drawn, &from, Act::Escape);
        closed(&mut dom, &from);
    }
    // And once a read made it invalid, from the region...
    opened(&mut dom, &mut drawn);
    set_read(
        &mut dom,
        probe,
        reviewed(Some(official(2, None)), vec![]),
        false,
    );
    settle_noting(&mut dom, &mut drawn);
    assert!(html(&mut dom).contains("id=\"client-result-preview-invalid\""));
    act(&mut dom, &mut drawn, RESULT_PREVIEW, Act::Escape);
    closed(&mut dom, "the invalid region");
    // ...or from a field of the unconfirmed form it keeps.
    opened(&mut dom, &mut drawn);
    dom.in_runtime(|| {
        let mut model = result.model;
        let mut model = model.write();
        for edit in result_edits() {
            model.edit(edit);
        }
        let _ = sent(model.submit(topic()));
        let generation = model.generation;
        let _ = model.settle(generation, Err(lost()));
    });
    set_read(
        &mut dom,
        probe,
        reviewed(Some(official(3, None)), vec![]),
        false,
    );
    settle_noting(&mut dom, &mut drawn);
    let page = html(&mut dom);
    assert!(
        page.contains("id=\"client-result-preview-invalid\""),
        "{page}"
    );
    assert!(
        page.contains("id=\"client-result-relay-form-element\""),
        "{page}"
    );
    act(
        &mut dom,
        &mut drawn,
        &RelayField::Channel.id(RESULT_BASE),
        Act::Escape,
    );
    closed(&mut dom, "a field of the invalid region");
}

#[test]
fn an_unknown_response_survives_a_live_update_and_a_reload_and_resends_the_exact_request() {
    let (mut dom, probe) = area_dom(reviewed(
        Some(official(1, None)),
        vec![result_relay(
            1,
            vec![response(1, ClientReviewOutcomeWire::Accepted)],
        )],
    ));
    let forms = forms_of(&dom, probe);
    let review = dom.in_runtime(|| forms.review.slot(number_key(1)));
    let decision = candidates(&targets())
        .into_iter()
        .last()
        .expect("the decision candidate");
    let evidence = evidence_candidate();
    let mut edits = review_edits("change_requested");
    edits.extend([
        RelayEdit::Text(RelayField::Relation, LATER_RESPONSE.into()),
        checked(&decision),
        RelayEdit::Evidence {
            value: review_evidence_value(&evidence),
            citation: evidence_of(
                &review_evidence_value(&evidence),
                std::slice::from_ref(&evidence),
            ),
        },
    ]);
    let request = lose(&mut dom, review, &review_ctx(1), edits);
    assert_eq!(
        request.replaces,
        Some(ClientReviewReplacesRequestWire::LaterResponse { review: 1 })
    );
    // The lost request was committed: a live read shows its response, now
    // the relay's current one, and the decision at a new version; then the
    // member reads again.
    let mut later = response(2, ClientReviewOutcomeWire::ChangeRequested);
    later.replaces = Some(ClientReviewReplacesWire {
        review: 1,
        kind: ClientReviewReplacementKindWire::LaterResponse,
        reason: None,
    });
    let mut earlier = response(1, ClientReviewOutcomeWire::Accepted);
    earlier.replaced_by = Some(ClientReviewReplacedByWire {
        review: 2,
        kind: ClientReviewReplacementKindWire::LaterResponse,
    });
    let mut moved = reviewed(
        Some(official(1, None)),
        vec![result_relay(1, vec![earlier, later])],
    );
    if let Some(decision) = moved.context_targets.decision.as_mut() {
        decision.wording_version += 1;
    }
    apply_read(&mut dom, probe, moved.clone(), false);
    apply_read(&mut dom, probe, moved, true);
    let page = html(&mut dom);
    assert_in_order(
        &page,
        &[
            "id=\"client-result-relay-1\"",
            "id=\"client-review-1\"",
            "id=\"client-review-2\"",
        ],
    );
    let region = between(&page, &format!("id=\"{}-form\"", review_base(1)), "</form>");
    assert!(region.contains(&en(Msg::FormUnknown)), "{region}");
    // The draft still names the response it was started against.
    assert!(
        region.contains(&en(Msg::RelationField { review: 1 })),
        "{region}"
    );
    assert_eq!(
        reason_of(&page, RESULT_BASE),
        Some(en(Msg::ConfirmEarlierFirst))
    );
    let again = dom.in_runtime(|| {
        let mut model = review.model;
        assert!(model.peek().retry.unknown);
        let mut model = model.write();
        model.pin(&review_ctx(2));
        sent(model.submit(topic()))
    });
    assert_eq!(bytes(&again), bytes(&request), "the exact retained request");
    let page = html(&mut dom);
    let region = between(&page, &format!("id=\"{}-form\"", review_base(1)), "</form>");
    assert!(region.contains(&en(Msg::RelayRecording)), "{region}");
    assert!(!region.contains(&en(Msg::FormUnknown)), "{region}");
    // The resent request is confirmed: the recovery is gone, the success
    // says what was recorded, and the form is offered again against the
    // live current response.
    let generation = dom.in_runtime(|| review.model.peek().generation);
    dom.in_scope(ScopeId::ROOT, || {
        forms.review.answered(
            number_key(1),
            generation,
            &review_base(1),
            &again,
            Ok(ClientReviewResultWire {
                review: 2,
                result_relay: 1,
                official_version: 1,
                context_topic_version: Some(9),
                cursor: "c".into(),
            }),
        );
    });
    let page = html(&mut dom);
    assert!(!page.contains(&en(Msg::FormUnknown)), "{page}");
    let told = en(Msg::ReviewRecorded {
        relay: 1,
        review: 2,
        context: Some(9),
    });
    assert_eq!(page.matches(&told).count(), 1, "{page}");
    assert_eq!(reason_of(&page, RESULT_BASE), None, "{page}");
    dom.in_runtime(|| {
        assert!(!review.model.peek().retry.unknown);
        let mut open = review.on_demand;
        open.write().opened();
    });
    let page = html(&mut dom);
    let region = between(&page, &format!("id=\"{}-form\"", review_base(1)), "</form>");
    assert!(
        region.contains(&en(Msg::RelationField { review: 2 })),
        "{region}"
    );
}

// ── The retained requests ──────────────────────────────────────────────────

#[test]
fn reverting_a_review_mark_after_a_live_version_change_resends_the_identical_bytes() {
    let read = targets();
    let listed = candidates(&read);
    let decision = listed.last().cloned().expect("the decision candidate");
    let ctx = review_ctx(0);
    let mut model = drafted::<ReviewSpec>(
        &ctx,
        review_edits("change_requested")
            .into_iter()
            .chain([checked(&decision)])
            .collect(),
    );
    prepare_review_submit(&mut model, &ctx, &listed, &[]);
    let original = sent(model.submit(topic()));
    assert_eq!(original.changes, vec![decision.mark]);
    let generation = model.generation;
    let _ = model.settle(generation, Err(lost()));
    assert!(model.retry.unknown);
    // A live read moves the marked decision to a new version.
    let mut moved = read.clone();
    if let Some(decision) = moved.decision.as_mut() {
        decision.wording_version += 1;
    }
    let now = candidates(&moved);
    let moved_decision = now.last().cloned().expect("the decision candidate");
    assert_ne!(moved_decision.mark, decision.mark, "the version moved");
    // The member unchecks the decision: an edit, nothing is sent.
    model.edit(RelayEdit::Mark {
        place: moved_decision.place,
        mark: moved_decision.mark,
        checked: false,
    });
    prepare_review_submit(&mut model, &ctx, &now, &[]);
    assert_eq!(model.submit(topic()), Submission::Edited);
    // Checking it again at the version on screen reverts the edit: the same
    // submit sends the retained request byte for byte.
    model.edit(checked(&moved_decision));
    prepare_review_submit(&mut model, &ctx, &now, &[]);
    let reverted = sent(model.submit(topic()));
    assert_eq!(bytes(&reverted), bytes(&original), "the identical bytes");
}

#[test]
fn rechecking_a_review_mark_after_a_new_record_moved_the_list_resends_the_original_order() {
    let read = targets();
    let listed = candidates(&read);
    let (invariant, decision) = (listed[2].clone(), listed[3].clone());
    let ctx = review_ctx(0);
    let mut model = drafted::<ReviewSpec>(
        &ctx,
        review_edits("change_requested")
            .into_iter()
            .chain([checked(&invariant), checked(&decision)])
            .collect(),
    );
    prepare_review_submit(&mut model, &ctx, &listed, &[]);
    let original = sent(model.submit(topic()));
    assert_eq!(original.changes, vec![invariant.mark, decision.mark]);
    let generation = model.generation;
    let _ = model.settle(generation, Err(lost()));
    assert!(model.retry.unknown);
    // A live read lists a new claim first: the marked records move from
    // places 2 and 3 to 3 and 4.
    let now = candidates(&with_new_claim(&read));
    assert_eq!((now[3].mark, now[4].mark), (invariant.mark, decision.mark));
    // The member unchecks the invariant: an edit, nothing is sent.
    model.edit(RelayEdit::Mark {
        place: now[3].place,
        mark: now[3].mark,
        checked: false,
    });
    prepare_review_submit(&mut model, &ctx, &now, &[]);
    assert_eq!(model.submit(topic()), Submission::Edited);
    // Checking it again restores the exact selection sent, in its order.
    model.edit(checked(&now[3]));
    prepare_review_submit(&mut model, &ctx, &now, &[]);
    let reverted = sent(model.submit(topic()));
    assert_eq!(bytes(&reverted), bytes(&original), "the identical bytes");
    let generation = model.generation;
    let _ = model.settle(generation, Err(lost()));
    // Positive control: a selection that differs is still an edit.
    model.edit(checked(&now[0]));
    prepare_review_submit(&mut model, &ctx, &now, &[]);
    assert_eq!(model.submit(topic()), Submission::Edited);
}

/// Question 3 with answer 2, question 1 relayed once (relay 1), and result
/// relay 1 of official version 1 without a response.
fn records_read() -> ClientRelayWire {
    let mut read = reviewed(Some(official(1, None)), vec![result_relay(1, vec![])]);
    let mut asked = question(1, vec![]);
    asked.status = ClientQuestionStatusWire::Relayed;
    asked.relays = vec![relayed_record(1, 11)];
    read.questions = vec![question(3, vec![answer(2)]), asked];
    read
}

/// The frame's client relay read is gone: none is applied (not loaded).
fn drop_read(dom: &mut VirtualDom, probe: Probe) {
    let frame = dom
        .in_runtime(|| probe.frame.peek().clone())
        .expect("the frame");
    dom.in_runtime(|| {
        let mut state = frame.client_relay.state;
        state.write().last = None;
    });
    settle(dom);
}

/// The block of the retained requests, if drawn.
fn retained_block(html: &str) -> Option<&str> {
    let at = html.find("<section id=\"client-relay-retained\"")?;
    Some(between(
        &html[at..],
        "<section id=\"client-relay-retained\"",
        "</section>",
    ))
}

/// Every `id` value in `html`.
fn ids(html: &str) -> Vec<&str> {
    html.match_indices(" id=\"")
        .filter_map(|(at, start)| {
            let rest = &html[at + start.len()..];
            rest.find('"').map(|end| &rest[..end])
        })
        .collect()
}

/// AD-8: an id names numbers only, never a record's identifier.
fn assert_numbers_only(html: &str) {
    assert!(!crate::test_support::has_uuid(html), "{html}");
    for id in ids(html) {
        for part in id.split('-') {
            let hex = part.len() >= 8 && part.bytes().all(|byte| byte.is_ascii_hexdigit());
            assert!(!hex, "{id}");
        }
    }
}

/// The unknown status line of form `base`, which must be in `block`.
fn assert_retained_form(block: &str, base: &str) {
    let region = between(block, &format!("id=\"{base}-form\""), "</form>");
    assert!(region.contains(&en(Msg::FormUnknown)), "{base}: {region}");
}

#[test]
fn a_retained_request_of_a_record_the_read_no_longer_shows_stays_confirmable_and_resendable() {
    let (mut dom, probe) = area_dom(records_read());
    let forms = forms_of(&dom, probe);
    let (answer_slot, relay_slot, no_response_slot, correct_slot, later_slot, review_slot) = dom
        .in_runtime(|| {
            (
                forms.answer.slot(number_key(1)),
                forms.relay.slot(number_key(1)),
                forms.no_response.slot(number_key(1)),
                forms.correct.slot(number_key(2)),
                forms.later.slot(number_key(2)),
                forms.review.slot(number_key(1)),
            )
        });
    let answered = lose(&mut dom, answer_slot, &1, said_edits());
    let relayed = lose(
        &mut dom,
        relay_slot,
        &1,
        vec![
            RelayEdit::Text(RelayField::Channel, "call".into()),
            RelayEdit::Text(RelayField::RelayedOn, "1970-01-12".into()),
        ],
    );
    let unanswered = lose(
        &mut dom,
        no_response_slot,
        &NoResponseCtx {
            question: 1,
            latest_relay: 1,
        },
        no_response_edits(),
    );
    let corrected = lose(
        &mut dom,
        correct_slot,
        &CorrectCtx {
            statement: 2,
            wording: wording(1, "Yes, folder 2 too.\nAll of them."),
        },
        vec![
            RelayEdit::Text(RelayField::Quote, "Yes, folder two.".into()),
            RelayEdit::Text(RelayField::Reason, "Typo.".into()),
        ],
    );
    let later = lose(&mut dom, later_slot, &2, said_edits());
    let reviewed_request = lose(
        &mut dom,
        review_slot,
        &review_ctx(0),
        review_edits("accepted"),
    );
    // A read that no longer shows question 1, statement 2 or relay 1.
    apply_read(
        &mut dom,
        probe,
        reviewed(Some(official(1, None)), vec![]),
        false,
    );
    let page = html(&mut dom);
    let block = retained_block(&page).unwrap_or_else(|| panic!("the retained block: {page}"));
    assert_in_order(
        block,
        &[
            "aria-labelledby=\"client-relay-retained-heading\"",
            "<h3 id=\"client-relay-retained-heading\"",
            &en(Msg::RetainedRequestsHeading),
            &en(Msg::RetainedRequestsHelp),
        ],
    );
    for base in [
        answer_base(1),
        relay_base(1),
        no_response_base(1),
        correct_base(2),
        later_base(2),
        review_base(1),
    ] {
        assert_retained_form(block, &base);
        assert_eq!(reason_of(&page, &base), None, "{base} opens");
        assert_eq!(
            page.matches(&format!("id=\"{base}-form\"")).count(),
            1,
            "{base} once"
        );
    }
    // The forms are named from their numbers and drafts alone.
    for line in [
        en(Msg::AnswerFormName { question: 1 }),
        en(Msg::RelayFormName { question: 1 }),
        en(Msg::NoResponseFormName { question: 1 }),
        en(Msg::NoResponseHelp { relay: 1 }),
        en(Msg::CorrectHelpRetained),
        en(Msg::LaterHelp { statement: 2 }),
        en(Msg::ClientReviewFormName { relay: 1 }),
        en(Msg::ReviewBindingRetained { relay: 1 }),
    ] {
        assert!(block.contains(&esc(&line)), "{line}: {block}");
    }
    // No record is drawn as current.
    for absent in [
        "<li id=\"client-question-1\"",
        "<li id=\"client-statement-2\"",
        "<li id=\"client-result-relay-1\"",
        "Does the pilot include folder 1",
        "All of them.",
    ] {
        assert!(!page.contains(absent), "{absent}: {page}");
    }
    assert_numbers_only(block);
    // The same submit sends each retained request, byte for byte.
    dom.in_runtime(|| {
        let mut model = answer_slot.model;
        assert_eq!(
            bytes(&sent(model.write().submit(topic()))),
            bytes(&answered)
        );
        let mut model = relay_slot.model;
        assert_eq!(bytes(&sent(model.write().submit(topic()))), bytes(&relayed));
        let mut model = no_response_slot.model;
        assert_eq!(
            bytes(&sent(model.write().submit(topic()))),
            bytes(&unanswered)
        );
        let mut model = correct_slot.model;
        assert_eq!(
            bytes(&sent(model.write().submit(topic()))),
            bytes(&corrected)
        );
        let mut model = later_slot.model;
        assert_eq!(bytes(&sent(model.write().submit(topic()))), bytes(&later));
        let mut model = review_slot.model;
        assert_eq!(
            bytes(&sent(model.write().submit(topic()))),
            bytes(&reviewed_request)
        );
    });
    // Positive control: once the read shows the records again, each form is
    // drawn in its record alone and the block goes.
    apply_read(&mut dom, probe, records_read(), false);
    let page = html(&mut dom);
    assert_eq!(retained_block(&page), None, "{page}");
    assert!(page.contains("<li id=\"client-question-1\""), "{page}");
    for base in [answer_base(1), correct_base(2), review_base(1)] {
        assert_eq!(
            page.matches(&format!("id=\"{base}-form\"")).count(),
            1,
            "{base} once"
        );
    }
}

#[test]
fn without_a_read_the_screen_draws_the_retained_forms_and_no_record() {
    let (mut dom, probe) = area_dom(records_read());
    let forms = forms_of(&dom, probe);
    let (pose, opinion, answer, result) = dom.in_runtime(|| {
        (
            forms.pose.slot(Uuid::nil()),
            forms.opinion.slot(Uuid::nil()),
            forms.answer.slot(number_key(3)),
            forms.result.slot(Uuid::nil()),
        )
    });
    let posed = lose(
        &mut dom,
        pose,
        &(),
        vec![RelayEdit::Text(RelayField::Question, "Folders?".into())],
    );
    let marked = candidates(&targets());
    let said = lose(
        &mut dom,
        opinion,
        &(),
        said_edits()
            .into_iter()
            .chain([checked(&marked[0])])
            .collect(),
    );
    let answered = lose(&mut dom, answer, &3, said_edits());
    open_result(&mut dom, result);
    let relayed = lose(
        &mut dom,
        result,
        &Some(ResultCtx::of(&official(1, None))),
        result_edits(),
    );
    drop_read(&mut dom, probe);
    let page = html(&mut dom);
    // The screen's heading and its loading line stay; no read is drawn.
    assert_in_order(
        &page,
        &[
            "id=\"client-relay-heading\"",
            &en(Msg::ClientRelayLoading),
            "<section id=\"client-relay-retained\"",
        ],
    );
    for absent in [
        "client-relay__body",
        "data-reflected-cursor",
        "id=\"relay-summary\"",
        "Does the pilot include folder",
        "Archive every folder monthly",
        "Yes, folder 2 too.",
        &en(Msg::NoMarkCandidates),
        &en(Msg::NoEvidenceCandidates),
        "-mark-0",
    ] {
        assert!(!page.contains(absent), "{absent}: {page}");
    }
    let block = retained_block(&page).unwrap_or_else(|| panic!("the retained block: {page}"));
    for base in [POSE_BASE, OPINION_BASE, &answer_base(3)] {
        assert_retained_form(block, base);
    }
    // The opinion's marks are kept though no record to mark is listed.
    assert!(block.contains(&en(Msg::RetainedMarksKept)), "{block}");
    // The result relay keeps its form under the preview's invalid line.
    assert!(
        block.contains("id=\"client-result-preview-invalid\""),
        "{block}"
    );
    let status = between(block, "id=\"client-result-relay-status\"", "</p>");
    assert!(status.contains(&en(Msg::FormUnknown)), "{status}");
    assert_numbers_only(block);
    dom.in_runtime(|| {
        let mut model = pose.model;
        assert_eq!(bytes(&sent(model.write().submit(topic()))), bytes(&posed));
        let mut model = opinion.model;
        assert_eq!(bytes(&sent(model.write().submit(topic()))), bytes(&said));
        let mut model = answer.model;
        assert_eq!(
            bytes(&sent(model.write().submit(topic()))),
            bytes(&answered)
        );
        let mut model = result.model;
        assert_eq!(bytes(&sent(model.write().submit(topic()))), bytes(&relayed));
    });
    // Positive control: with the read the forms are back in place, once.
    apply_read(&mut dom, probe, records_read(), false);
    let page = html(&mut dom);
    assert_eq!(retained_block(&page), None, "{page}");
    for base in [POSE_BASE, OPINION_BASE, RESULT_BASE] {
        assert_eq!(
            page.matches(&format!("id=\"{base}-form\"")).count(),
            1,
            "{base} once"
        );
    }
}

/// The client relay screen whose read failed before it answered, in
/// `text`'s locale, while [`Probe::shown`].
#[component]
fn UnreadAreaHarness(text: Text) -> Element {
    use_context_provider(|| text.locale());
    let probe = use_context::<Probe>();
    let frame = crate::test_support::provide_frame_artifacts(
        &fixtures::topic_data(vec![]),
        crate::test_support::FrameReads {
            client_relay_failed: true,
            ..crate::test_support::FrameReads::default()
        },
    );
    use_hook(|| {
        let mut handed = probe.frame;
        handed.set(Some(frame.clone()));
    });
    rsx! {
        if (probe.shown)() {
            crate::client_relay_area::ClientRelayArea { topic_id: topic().to_string() }
        }
    }
}

/// The failed screen in `text`'s locale after a question's request was
/// lost (the screen is drawn again, as when the member comes back to it).
fn failed_with_lost_question(
    text: Text,
) -> (
    String,
    QuestionDraft,
    PoseClientQuestionWire,
    VirtualDom,
    FormSlot<PoseSpec>,
) {
    let mut dom = VirtualDom::new_with_props(UnreadAreaHarness, UnreadAreaHarnessProps { text });
    crate::test_support::provide_frame_roots(&mut dom);
    let probe = dom.in_scope(ScopeId::ROOT, || Probe {
        shown: Signal::new(true),
        frame: Signal::new(None),
    });
    dom.provide_root_context(probe);
    dom.rebuild_in_place();
    settle(&mut dom);
    let forms = forms_of(&dom, probe);
    let pose = dom.in_runtime(|| forms.pose.slot(Uuid::nil()));
    let posed = lose(
        &mut dom,
        pose,
        &(),
        vec![RelayEdit::Text(RelayField::Question, "Folders?".into())],
    );
    for shown in [false, true] {
        dom.in_runtime(|| {
            let mut toggle = probe.shown;
            toggle.set(shown);
        });
        settle(&mut dom);
    }
    let draft = dom.in_runtime(|| pose.model.peek().draft.clone());
    (html(&mut dom), draft, posed, dom, pose)
}

/// The failed screen with its retained question, in `text`'s locale (for
/// the locale tests).
pub(crate) fn render_retained_in(text: Text) -> String {
    failed_with_lost_question(text).0
}

#[test]
fn a_failed_first_read_keeps_the_retained_question_confirmable() {
    let (page, draft, posed, dom, pose) = failed_with_lost_question(Text::english());
    assert_in_order(
        &page,
        &[
            &en(Msg::ClientRelayLoadFailed),
            "id=\"client-relay-read-again-first\"",
            "<section id=\"client-relay-retained\"",
            &en(Msg::RetainedRequestsHeading),
        ],
    );
    let block = retained_block(&page).expect("the retained block");
    assert_retained_form(block, POSE_BASE);
    assert!(block.contains(&draft.question), "{block}");
    assert_numbers_only(block);
    dom.in_runtime(|| {
        let mut model = pose.model;
        assert_eq!(bytes(&sent(model.write().submit(topic()))), bytes(&posed));
    });
}

#[test]
fn the_screen_keeps_the_landing_of_a_retained_request_whose_record_the_read_no_longer_shows() {
    let (mut dom, probe) = area_dom(records_read());
    let forms = forms_of(&dom, probe);
    let slot = dom.in_runtime(|| forms.answer.slot(number_key(1)));
    dom.in_runtime(|| {
        let mut open = slot.on_demand;
        open.write().opened();
    });
    let request = lose(&mut dom, slot, &1, said_edits());
    // A read without question 1: the wait stays with the screen.
    apply_read(
        &mut dom,
        probe,
        reviewed(Some(official(1, None)), vec![]),
        false,
    );
    dom.in_runtime(|| assert!(!slot.on_demand.peek().away, "the screen still waits"));
    // The resent request is confirmed while the read still lacks it.
    let generation = dom.in_runtime(|| slot.model.peek().generation);
    dom.in_scope(ScopeId::ROOT, || {
        forms.answer.answered(
            number_key(1),
            generation,
            &answer_base(1),
            &request,
            Ok(result(1, Some(5))),
        );
    });
    settle(&mut dom);
    let landing = Landing::ClientStatement { statement: 5 };
    dom.in_runtime(|| {
        let on_demand = slot.on_demand.peek();
        assert_eq!(on_demand.focus_pending, Some(landing.clone()));
        assert!(!on_demand.away);
    });
    // The read that shows the answer: the landing waits on until it lands.
    let mut shown = records_read();
    shown.questions[1].answers = vec![answer(5)];
    apply_read(&mut dom, probe, shown.clone(), false);
    let page = html(&mut dom);
    assert_eq!(retained_block(&page), None, "{page}");
    dom.in_runtime(|| assert!(!slot.on_demand.peek().away));
    assert_eq!(
        landing.resolve(&relay_reads(Rc::new(shown))).as_deref(),
        Some("client-statement-5")
    );
}

// ── An evidence version a read no longer offers ───────────────────────────

/// [`evidence_candidate`] at `version`.
fn evidence_at(version: u64) -> ClientReviewEvidenceCandidateWire {
    ClientReviewEvidenceCandidateWire {
        version,
        ..evidence_candidate()
    }
}

/// The edit that chooses `candidate` among the choices on screen.
fn choosing(candidate: &ClientReviewEvidenceCandidateWire) -> RelayEdit {
    let value = review_evidence_value(candidate);
    RelayEdit::Evidence {
        citation: evidence_of(&value, std::slice::from_ref(candidate)),
        value,
    }
}

/// The edits of a valid acceptance citing `candidate`.
fn citing(candidate: &ClientReviewEvidenceCandidateWire) -> Vec<RelayEdit> {
    let mut edits = review_edits("accepted");
    edits.push(choosing(candidate));
    edits
}

#[test]
fn a_chosen_evidence_version_no_read_offers_any_more_is_never_sent_unseen() {
    let chosen = evidence_candidate();
    let ctx = review_ctx(0);
    // A live read offers version 3 only, or no material at all.
    for offered in [vec![evidence_at(3)], vec![]] {
        let mut model = drafted::<ReviewSpec>(&ctx, citing(&chosen));
        prepare_review_submit(&mut model, &ctx, &[], &offered);
        assert_eq!(
            model.submit(topic()),
            Submission::Invalid(RelayField::Evidence),
            "{offered:?}"
        );
        assert_eq!(
            model.issues.message_of(RelayField::Evidence),
            Some(&Msg::NoSuchEvidence)
        );
        assert_eq!(model.retry.request, None, "nothing is sent");
        // The member clears it: the response goes without evidence.
        model.edit(RelayEdit::Evidence {
            value: String::new(),
            citation: None,
        });
        prepare_review_submit(&mut model, &ctx, &[], &offered);
        assert_eq!(sent(model.submit(topic())).evidence, None);
    }
    // ...or chooses the version offered now: that one is cited.
    let now = evidence_at(3);
    let mut model = drafted::<ReviewSpec>(&ctx, citing(&chosen));
    model.edit(choosing(&now));
    prepare_review_submit(&mut model, &ctx, &[], std::slice::from_ref(&now));
    assert_eq!(
        sent(model.submit(topic())).evidence,
        Some(MaterialCitationWire {
            material_id: now.material_id,
            version: 3,
        })
    );
    // Positive control: the chosen version still offered is cited.
    let mut model = drafted::<ReviewSpec>(&ctx, citing(&chosen));
    prepare_review_submit(&mut model, &ctx, &[], &[evidence_at(3), chosen.clone()]);
    assert_eq!(
        sent(model.submit(topic())).evidence,
        Some(MaterialCitationWire {
            material_id: chosen.material_id,
            version: 2,
        })
    );
}

#[test]
fn an_unknown_response_keeps_its_exact_evidence_for_the_resend_whatever_the_read_offers() {
    let chosen = evidence_candidate();
    let ctx = review_ctx(0);
    let mut model = drafted::<ReviewSpec>(&ctx, citing(&chosen));
    prepare_review_submit(&mut model, &ctx, &[], std::slice::from_ref(&chosen));
    let original = sent(model.submit(topic()));
    assert!(original.evidence.is_some());
    let generation = model.generation;
    let _ = model.settle(generation, Err(lost()));
    assert!(model.retry.unknown);
    // A read offers another version, then none: absence is no edit, the
    // same submit sends the retained request byte for byte.
    for offered in [vec![evidence_at(3)], vec![]] {
        prepare_review_submit(&mut model, &ctx, &[], &offered);
        let again = sent(model.submit(topic()));
        assert_eq!(bytes(&again), bytes(&original), "{offered:?}");
        let generation = model.generation;
        let _ = model.settle(generation, Err(lost()));
    }
    // Positive control: clearing the evidence is the member's edit.
    model.edit(RelayEdit::Evidence {
        value: String::new(),
        citation: None,
    });
    prepare_review_submit(&mut model, &ctx, &[], &[]);
    assert_eq!(model.submit(topic()), Submission::Edited);
}

/// How a response's request is released.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Release {
    Confirmed,
    Refused,
    Conflicted,
}

const RELEASES: [Release; 3] = [Release::Confirmed, Release::Refused, Release::Conflicted];

/// The answer that releases a response's request: its confirmation, a
/// definite refusal or a conflict.
fn released(release: Release) -> Result<ClientReviewResultWire, ServerFnError> {
    match release {
        Release::Confirmed => Ok(ClientReviewResultWire {
            review: 1,
            result_relay: 1,
            official_version: 1,
            context_topic_version: None,
            cursor: "c".into(),
        }),
        Release::Refused => Err(ServerFnError::new(
            "Only a person can record client questions and answers.",
        )),
        Release::Conflicted => Err(conflict()),
    }
}

#[test]
fn the_evidence_of_an_unknown_response_stays_a_choice_until_it_is_confirmed_or_refused() {
    let chosen = evidence_candidate();
    let value = review_evidence_value(&chosen);
    let ctx = review_ctx(0);
    // A live read offers version 3 only.
    let offered = vec![evidence_at(3)];
    for release in RELEASES {
        let mut model = drafted::<ReviewSpec>(&ctx, citing(&chosen));
        prepare_review_submit(&mut model, &ctx, &[], std::slice::from_ref(&chosen));
        let original = sent(model.submit(topic()));
        assert!(original.evidence.is_some());
        let generation = model.generation;
        let _ = model.settle(generation, Err(lost()));
        assert_eq!(retained_evidence(&model), original.evidence);
        // The member clears the evidence, or chooses version 3: the submit
        // is blocked and sends nothing...
        for away in [
            RelayEdit::Evidence {
                value: String::new(),
                citation: None,
            },
            choosing(&evidence_at(3)),
        ] {
            model.edit(away);
            prepare_review_submit(&mut model, &ctx, &[], &offered);
            assert_eq!(model.submit(topic()), Submission::Edited, "{release:?}");
            assert_eq!(model.status, Some(FormStatus::UnconfirmedEdited));
            assert!(
                model.retry.unknown && !model.retry.pending,
                "nothing is sent"
            );
            assert_eq!(model.retry.request.as_ref(), Some(&original));
            // ...then chooses the retained evidence again: it names the
            // exact citation sent, and the same submit resends the retained
            // request byte for byte, under the same command id.
            let retained = retained_evidence(&model);
            let citation = evidence_choice(&value, &offered, retained.as_ref());
            assert_eq!(citation, original.evidence);
            // A value naming neither an offered nor the retained version
            // names no material.
            let other = review_evidence_value(&evidence_at(4));
            assert_eq!(evidence_choice(&other, &offered, retained.as_ref()), None);
            model.edit(RelayEdit::Evidence {
                value: value.clone(),
                citation,
            });
            prepare_review_submit(&mut model, &ctx, &[], &offered);
            let again = sent(model.submit(topic()));
            assert_eq!(bytes(&again), bytes(&original));
            assert_eq!(again.command_id, original.command_id);
            let generation = model.generation;
            let _ = model.settle(generation, Err(lost()));
        }
        // Confirmed, refused or in conflict, the request is released: its
        // evidence is no choice any more, and a fresh submit cites only
        // what is offered.
        let generation = model.generation;
        let _ = model.settle(generation, released(release));
        assert!(!model.unsettled());
        assert_eq!(retained_evidence(&model), None, "{release:?}");
        assert_eq!(evidence_choice(&value, &offered, None), None);
        model.pin(&ctx);
        for edit in citing(&chosen) {
            model.edit(edit);
        }
        prepare_review_submit(&mut model, &ctx, &[], &offered);
        assert_eq!(
            model.submit(topic()),
            Submission::Invalid(RelayField::Evidence),
            "{release:?}"
        );
        assert!(!model.retry.pending, "nothing is sent");
    }
}

#[test]
fn the_screen_offers_the_evidence_of_an_unknown_response_again_until_it_is_released() {
    let chosen = evidence_candidate();
    let value = review_evidence_value(&chosen);
    let select = RelayField::Evidence.id(&review_base(1));
    let retained_option = format!(
        "<option value=\"{value}\">{}</option>",
        en(Msg::RetainedEvidenceOption)
    );
    let relays = || vec![result_relay(1, vec![])];
    for release in RELEASES {
        let (mut dom, probe, mut drawn) =
            noted_area_dom(reviewed(Some(official(1, None)), relays()));
        let forms = forms_of(&dom, probe);
        let review = dom.in_runtime(|| forms.review.slot(number_key(1)));
        dom.in_runtime(|| {
            let mut on_demand = review.on_demand;
            on_demand.write().opened();
        });
        let request = lose(&mut dom, review, &review_ctx(0), citing(&chosen));
        // A live read offers version 3 only.
        let mut moved = reviewed(Some(official(1, None)), relays());
        moved.review_evidence_candidates = vec![evidence_at(3)];
        set_read(&mut dom, probe, moved, false);
        settle_noting(&mut dom, &mut drawn);
        let region = |dom: &mut VirtualDom| {
            let page = html(dom);
            between(&page, &format!("id=\"{}-form\"", review_base(1)), "</form>").to_owned()
        };
        // Still chosen, the retained evidence is its one choice.
        let kept = region(&mut dom);
        assert!(!kept.contains(&retained_option), "{kept}");
        assert_eq!(
            kept.matches(&format!("<option value=\"{value}\"")).count(),
            1
        );
        // The member clears it: it stays a choice of its own, by its
        // pseudonymous value.
        act(&mut dom, &mut drawn, &select, Act::Choose(String::new()));
        let cleared = region(&mut dom);
        let field = between(&cleared, &format!("<select id=\"{select}\""), "</select>");
        assert!(field.contains(&retained_option), "{field}");
        assert!(
            field.contains("<option value=\"\" selected=true>"),
            "{field}"
        );
        assert!(!crate::test_support::has_uuid(&cleared), "{cleared}");
        // The submit is blocked: nothing is sent.
        act(
            &mut dom,
            &mut drawn,
            &format!("{}-form-element", review_base(1)),
            Act::Submit,
        );
        dom.in_runtime(|| {
            let model = review.model.peek();
            assert_eq!(model.status, Some(FormStatus::UnconfirmedEdited));
            assert!(
                model.retry.unknown && !model.retry.pending,
                "nothing is sent"
            );
            assert_eq!(model.retry.request.as_ref(), Some(&request));
        });
        // Chosen again, it names the exact citation sent and the same submit
        // resends the retained request.
        act(&mut dom, &mut drawn, &select, Act::Choose(value.clone()));
        let again = dom.in_runtime(|| {
            let mut model = review.model;
            let mut model = model.write();
            assert_eq!(model.draft.citation, request.evidence);
            prepare_review_submit(&mut model, &review_ctx(0), &[], &[evidence_at(3)]);
            sent(model.submit(topic()))
        });
        assert_eq!(bytes(&again), bytes(&request));
        assert_eq!(again.command_id, request.command_id);
        // Confirmed, refused or in conflict, it is no choice of its own any
        // more.
        let generation = dom.in_runtime(|| review.model.peek().generation);
        dom.in_scope(ScopeId::ROOT, || {
            forms.review.answered(
                number_key(1),
                generation,
                &review_base(1),
                &again,
                released(release),
            );
        });
        settle_noting(&mut dom, &mut drawn);
        dom.in_runtime(|| {
            assert!(!review.model.peek().unsettled());
            let mut on_demand = review.on_demand;
            on_demand.write().opened();
        });
        settle_noting(&mut dom, &mut drawn);
        if release != Release::Confirmed {
            act(&mut dom, &mut drawn, &select, Act::Choose(String::new()));
        }
        let after = region(&mut dom);
        assert!(
            after.contains(&format!("<select id=\"{select}\"")),
            "{after}"
        );
        assert!(!after.contains(&en(Msg::RetainedEvidenceOption)), "{after}");
        assert!(!after.contains(&format!("value=\"{value}\"")), "{after}");
    }
}

#[component]
fn EvidenceHarness(
    draft: ReviewDraft,
    evidence: Vec<ClientReviewEvidenceCandidateWire>,
    unsettled: bool,
    #[props(default)] retained: Option<MaterialCitationWire>,
    #[props(default)] unread: bool,
) -> Element {
    rsx! {
        ReviewView {
            base: review_base(1),
            draft,
            binding: Msg::ReviewBinding { official_version: 1, relay: 1 },
            candidates: vec![],
            evidence,
            issues: Issues::none(),
            status: None,
            busy: false,
            unread,
            unsettled,
            retained,
        }
    }
}

#[test]
fn the_retained_evidence_is_a_choice_of_its_own_while_the_draft_chose_another() {
    let chosen = evidence_candidate();
    let value = review_evidence_value(&chosen);
    let retained = evidence_of(&value, std::slice::from_ref(&chosen));
    let select = RelayField::Evidence.id(&review_base(1));
    let option = format!(
        "<option value=\"{value}\">{}</option>",
        en(Msg::RetainedEvidenceOption)
    );
    let cleared = ReviewDraft {
        result_relay: 1,
        ..ReviewDraft::default()
    };
    let draw = |draft: ReviewDraft,
                evidence: Vec<ClientReviewEvidenceCandidateWire>,
                retained: Option<MaterialCitationWire>,
                unread: bool| {
        render(
            EvidenceHarness,
            EvidenceHarnessProps {
                draft,
                evidence,
                unsettled: true,
                retained,
                unread,
            },
        )
    };
    // With a read offering version 3, or without a read, the cleared draft
    // can choose the retained evidence again (no record id on the page).
    for (evidence, unread) in [(vec![evidence_at(3)], false), (vec![], true)] {
        let html = draw(cleared.clone(), evidence.clone(), retained.clone(), unread);
        let field = between(&html, &format!("<select id=\"{select}\""), "</select>");
        assert!(field.contains(&option), "{field}");
        assert!(
            field.contains("<option value=\"\" selected=true>"),
            "{field}"
        );
        assert!(!crate::test_support::has_uuid(&html), "{html}");
        // Without a retained request (released) it is no choice.
        let released = draw(cleared.clone(), evidence, None, unread);
        assert!(
            !released.contains(&en(Msg::RetainedEvidenceOption)),
            "{released}"
        );
        assert!(
            !released.contains(&format!("value=\"{value}\"")),
            "{released}"
        );
    }
    // The draft at the retained evidence: one choice of it, chosen; without
    // a read it is said to be kept and nothing is offered to choose.
    let at = ReviewDraft {
        evidence: value.clone(),
        citation: retained.clone(),
        ..cleared.clone()
    };
    let html = draw(at.clone(), vec![evidence_at(3)], retained.clone(), false);
    assert_eq!(
        html.matches(&format!("<option value=\"{value}\"")).count(),
        1,
        "{html}"
    );
    assert!(!html.contains(&en(Msg::RetainedEvidenceOption)), "{html}");
    let unread = draw(at, vec![], retained.clone(), true);
    assert!(unread.contains(&en(Msg::RetainedEvidenceKept)), "{unread}");
    assert!(
        !unread.contains(&format!("<select id=\"{select}\"")),
        "{unread}"
    );
    // Still offered, it is an ordinary choice.
    let html = draw(cleared, vec![evidence_at(3), chosen], retained, false);
    assert!(!html.contains(&en(Msg::RetainedEvidenceOption)), "{html}");
    assert_eq!(
        html.matches(&format!("<option value=\"{value}\"")).count(),
        1,
        "{html}"
    );
}

#[test]
fn a_chosen_evidence_version_no_longer_offered_is_shown_unavailable_and_can_be_cleared() {
    let chosen = evidence_candidate();
    let value = review_evidence_value(&chosen);
    let draft = ReviewDraft {
        result_relay: 1,
        evidence: value.clone(),
        citation: evidence_of(&value, std::slice::from_ref(&chosen)),
        ..ReviewDraft::default()
    };
    let select = RelayField::Evidence.id(&review_base(1));
    let draw = |evidence: Vec<ClientReviewEvidenceCandidateWire>, unsettled: bool| {
        render(
            EvidenceHarness,
            EvidenceHarnessProps {
                draft: draft.clone(),
                evidence,
                unsettled,
                retained: None,
                unread: false,
            },
        )
    };
    for offered in [vec![evidence_at(3)], vec![]] {
        let html = draw(offered.clone(), false);
        // The choice stays drawn, chosen and said to be unavailable, beside
        // "no evidence material" to clear it.
        let field = between(&html, &format!("<select id=\"{select}\""), "</select>");
        assert!(
            field.contains(&format!(
                "<option value=\"{value}\" selected=true>{}</option>",
                en(Msg::EvidenceUnavailableOption)
            )),
            "{field}"
        );
        assert!(
            field.contains(&format!(
                "<option value=\"\">{}</option>",
                en(Msg::NoEvidenceOption)
            )),
            "{field}"
        );
        assert!(html.contains(&en(Msg::EvidenceUnavailable)), "{html}");
        assert!(
            html.contains(&format!("aria-describedby=\"{select}-hint\"")),
            "{html}"
        );
        assert!(!crate::test_support::has_uuid(&html), "{html}");
        // A request in flight or unconfirmed keeps it, and says so.
        let kept = draw(offered, true);
        assert!(kept.contains(&en(Msg::EvidenceUnavailableKept)), "{kept}");
        assert!(!kept.contains(&en(Msg::EvidenceUnavailable)), "{kept}");
    }
    // Without materials the screen still says none is offered.
    assert!(draw(vec![], false).contains(&en(Msg::NoEvidenceCandidates)));
    // Positive control: the chosen version offered is an ordinary choice.
    let html = draw(vec![evidence_at(3), chosen.clone()], false);
    assert!(
        !html.contains(&en(Msg::EvidenceUnavailableOption))
            && !html.contains(&en(Msg::EvidenceUnavailable)),
        "{html}"
    );
    assert!(
        html.contains(&format!("<option value=\"{value}\" selected=true>")),
        "{html}"
    );
}

#[test]
fn the_screen_refuses_to_cite_a_version_its_live_read_no_longer_offers() {
    let relays = || vec![result_relay(1, vec![])];
    let (mut dom, probe, mut drawn) = noted_area_dom(reviewed(Some(official(1, None)), relays()));
    let forms = forms_of(&dom, probe);
    let review = dom.in_runtime(|| forms.review.slot(number_key(1)));
    dom.in_runtime(|| {
        let mut on_demand = review.on_demand;
        on_demand.write().opened();
        let mut model = review.model;
        let mut model = model.write();
        model.pin(&review_ctx(0));
        for edit in citing(&evidence_candidate()) {
            model.edit(edit);
        }
    });
    settle_noting(&mut dom, &mut drawn);
    // A live read offers version 3 instead.
    let mut moved = reviewed(Some(official(1, None)), relays());
    moved.review_evidence_candidates = vec![evidence_at(3)];
    set_read(&mut dom, probe, moved, false);
    settle_noting(&mut dom, &mut drawn);
    let page = html(&mut dom);
    let region = between(&page, &format!("id=\"{}-form\"", review_base(1)), "</form>");
    assert!(region.contains(&en(Msg::EvidenceUnavailable)), "{region}");
    act(
        &mut dom,
        &mut drawn,
        &format!("{}-form-element", review_base(1)),
        Act::Submit,
    );
    dom.in_runtime(|| {
        let model = review.model.peek();
        assert!(!model.retry.pending, "nothing is sent");
        assert_eq!(model.retry.request, None);
        assert_eq!(
            model.issues.message_of(RelayField::Evidence),
            Some(&Msg::NoSuchEvidence)
        );
    });
}
