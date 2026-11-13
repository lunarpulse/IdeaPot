use super::*;

const TOPIC: u128 = 7;

fn topic() -> Uuid {
    Uuid::from_u128(TOPIC)
}

fn answer(statement: u64) -> ClientAnswerWire {
    ClientAnswerWire {
        statement,
        quote: format!("Yes, folder {statement} too.\nAll of them."),
        speaker: "Ms. Han, client PM".into(),
        channel: ClientChannelWire::Email,
        source_time_micros: 86_400_000_000,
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

fn opinion(statement: u64) -> ClientOpinionWire {
    ClientOpinionWire {
        statement,
        quote: format!("Opinion {statement}: weekly is too slow."),
        speaker: "Mr. Lee, client lead".into(),
        channel: ClientChannelWire::Meeting,
        source_time_micros: 2 * 86_400_000_000,
        recorder: "consultant".into(),
        topic_version: 4,
        recorded_at_micros: 4_000_000,
        context_change: None,
        interpretations: vec![],
        corrections: vec![],
        superseded_by: None,
        supersedes: None,
    }
}

fn interpretation(claim: u128, state: &str, author: &str) -> ClientInterpretationWire {
    ClientInterpretationWire {
        claim_id: Uuid::from_u128(claim),
        version: 2,
        text: format!("Claim {claim} reads it as\na monthly need."),
        state: state.into(),
        author: author.into(),
        cited_version: None,
    }
}

/// The heading and the no-interpretation line that end statement `s`'s
/// records, before its commands.
fn no_interpretation(s: u64) -> String {
    format!("<h4 id=\"client-statement-{s}-interpretations-heading\" class=\"mt-3 font-semibold\">Team interpretations</h4><p id=\"client-statement-{s}-interpretations-none\" data-record-kind=\"no_team_interpretation\">No team interpretation recorded</p>")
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

fn result(question: u64, statement: Option<u64>) -> ClientRelayResultWire {
    ClientRelayResultWire {
        question,
        statement,
        cursor: "c".into(),
        context_topic_version: None,
    }
}

fn pose_request(text: &str) -> PoseClientQuestionWire {
    PoseClientQuestionWire {
        command_id: Uuid::nil(),
        topic_id: topic(),
        question: text.into(),
    }
}

fn answer_request(quote: &str) -> RecordClientAnswerWire {
    RecordClientAnswerWire {
        command_id: Uuid::nil(),
        topic_id: topic(),
        question: 1,
        quote: quote.into(),
        speaker: "Ms. Han".into(),
        channel: ClientChannelWire::Meeting,
        source_time_micros: 0,
        changes: vec![],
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

fn claim_label(text: &str, state: &str) -> String {
    format!("Claim: “{text}” ({state})")
}

/// A valid answer with these candidate keys checked.
fn checked(keys: &[&str]) -> Fields {
    let mut fields = Fields::from([
        (QUOTE.into(), "The client's words".into()),
        (SPEAKER.into(), "Ms. Han".into()),
        (CHANNEL.into(), "email".into()),
        (SAID_ON.into(), "2025-11-03".into()),
    ]);
    for key in keys {
        fields.insert((*key).into(), "marked".into());
    }
    fields
}

/// An answer marked as changing a claim, an invariant and the decision.
fn marked_answer(statement: u64) -> ClientAnswerWire {
    let mut said = answer(statement);
    said.context_change = Some(ClientContextChangeWire {
        topic_version: 5,
        targets: vec![
            ClientContextTargetWire {
                kind: ClientContextTargetKindWire::Claim,
                version: 1,
                text: "Folders are archived monthly".into(),
            },
            ClientContextTargetWire {
                kind: ClientContextTargetKindWire::Invariant,
                version: 3,
                text: "Keep an audit trail".into(),
            },
            ClientContextTargetWire {
                kind: ClientContextTargetKindWire::Decision,
                version: 2,
                text: "Archive every folder".into(),
            },
        ],
    });
    said
}

/// The server-side rendering of an apostrophe.
fn esc(text: &str) -> String {
    text.replace('\'', "&#39;")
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

/// No article, no identifier and no status or alert before any action.
fn assert_quiet(html: &str) {
    for absent in ["<article", "role=\"status\"", "role=\"alert\"", "00000000-"] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

#[derive(Clone, Copy)]
struct Probe {
    reload: Signal<u64>,
    /// A live re-read's version of the harness question.
    live: Signal<Option<ClientQuestionWire>>,
    /// A live re-read's candidates.
    live_targets: Signal<Option<ClientContextCandidatesWire>>,
    pose: Signal<Option<Controller<PoseClientQuestionWire>>>,
    answer: Signal<Option<Controller<RecordClientAnswerWire>>>,
    opinion: Signal<Option<Controller<RecordClientOpinionWire>>>,
    /// A live re-read of the whole relay.
    live_relay: Signal<Option<ClientRelayWire>>,
    /// A live re-read of the harness statement.
    live_statement: Signal<Option<Statement>>,
    /// Whether the harness statement withholds its forms, as while a
    /// command of its question has an unknown outcome.
    hide_forms: Signal<bool>,
    correct: Signal<Option<Controller<CorrectClientStatementWire>>>,
    later: Signal<Option<Controller<SupersedeClientStatementWire>>>,
    baseline: Signal<Option<Signal<Option<ClientWordingWire>>>>,
    relay: Signal<Option<Controller<RecordClientQuestionRelayedWire>>>,
    no_response: Signal<Option<Controller<RecordClientNoResponseWire>>>,
    result: Signal<Option<Controller<RecordResultReviewRelayWire>>>,
    preview: Signal<Option<Signal<Option<PreviewState>>>>,
}

/// The records with question, opinion and result relay controllers and
/// the result preview the test can reach, which outlive the forms and
/// the live re-reads, as in `ClientRelayRecords`.
#[component]
fn RecordsHarness(data: ClientRelayWire) -> Element {
    let mut probe = use_context::<Probe>();
    let reload_generation = (probe.reload)();
    let pose = use_controller::<PoseClientQuestionWire>(reload_generation);
    let opinion = use_controller::<RecordClientOpinionWire>(reload_generation);
    let result = use_controller::<RecordResultReviewRelayWire>(reload_generation);
    let preview = use_signal(|| None::<PreviewState>);
    use_effect(move || probe.pose.set(Some(pose)));
    use_effect(move || probe.opinion.set(Some(opinion)));
    use_effect(move || probe.result.set(Some(result)));
    use_effect(move || probe.preview.set(Some(preview)));
    let data = (probe.live_relay)().unwrap_or(data);
    rsx! {
        RecordsBody { topic_id: topic(), data, reload_generation, pose, onpose: move |_| {}, onrecover: move |_| {},
            opinion, onopinion: move |_| {}, onrecoveropinion: move |_| {},
            result, preview, onresult: move |_| {}, onrecoverresult: move |_| {}, oncommitted: move |_| {}
        }
    }
}

/// One question whose answer, relay and no-response controllers outlive
/// its forms and its live re-reads, as in `QuestionItem`.
#[component]
fn QuestionHarness(question: ClientQuestionWire, targets: ClientContextCandidatesWire) -> Element {
    let mut probe = use_context::<Probe>();
    let reload_generation = (probe.reload)();
    let answer = use_controller::<RecordClientAnswerWire>(reload_generation);
    let relay = use_controller::<RecordClientQuestionRelayedWire>(reload_generation);
    let no_response = use_controller::<RecordClientNoResponseWire>(reload_generation);
    use_effect(move || probe.answer.set(Some(answer)));
    use_effect(move || probe.relay.set(Some(relay)));
    use_effect(move || probe.no_response.set(Some(no_response)));
    let question = (probe.live)().unwrap_or(question);
    let targets = (probe.live_targets)().unwrap_or(targets);
    rsx! {
        ol { QuestionRecord { topic_id: topic(), question, targets, reload_generation, answer, onanswer: move |_| {}, onrecover: move |_| {},
            relay, onrelay: move |_| {}, onrecoverrelay: move |_| {},
            no_response, onnoresponse: move |_| {}, onrecovernoresponse: move |_| {},
            oncommitted: move |_| {}
        } }
    }
}

/// One statement whose correction and later-statement controllers
/// outlive its forms and its live re-reads, as in `StatementItem`.
#[component]
fn StatementHarness(said: Statement, targets: ClientContextCandidatesWire) -> Element {
    let mut probe = use_context::<Probe>();
    let reload_generation = (probe.reload)();
    let correct = use_controller::<CorrectClientStatementWire>(reload_generation);
    let later = use_controller::<SupersedeClientStatementWire>(reload_generation);
    let said = (probe.live_statement)().unwrap_or(said);
    let baseline = use_correction_baseline(correct, said.wording());
    use_effect(move || probe.correct.set(Some(correct)));
    use_effect(move || probe.later.set(Some(later)));
    use_effect(move || probe.baseline.set(Some(baseline)));
    rsx! {
        ul { StatementRecord { topic_id: topic(), said, targets, correct, baseline,
            oncorrect: move |_| {}, onrecovercorrect: move |_| {},
            later, onlater: move |_| {}, onrecoverlater: move |_| {},
            hide_forms: (probe.hide_forms)()
        } }
    }
}

fn settle_dom(dom: &mut VirtualDom) {
    for _ in 0..8 {
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
    }
}

fn probe(dom: &mut VirtualDom) -> Probe {
    let probe = dom.in_scope(ScopeId::ROOT, || Probe {
        reload: Signal::new(0),
        live: Signal::new(None),
        live_targets: Signal::new(None),
        pose: Signal::new(None),
        answer: Signal::new(None),
        opinion: Signal::new(None),
        live_relay: Signal::new(None),
        live_statement: Signal::new(None),
        hide_forms: Signal::new(false),
        correct: Signal::new(None),
        later: Signal::new(None),
        baseline: Signal::new(None),
        relay: Signal::new(None),
        no_response: Signal::new(None),
        result: Signal::new(None),
        preview: Signal::new(None),
    });
    dom.provide_root_context(probe);
    dom.rebuild_in_place();
    settle_dom(dom);
    probe
}

fn records_dom(data: ClientRelayWire) -> VirtualDom {
    VirtualDom::new_with_props(RecordsHarness, RecordsHarnessProps { data })
}

fn statement_dom(said: Statement, targets: ClientContextCandidatesWire) -> VirtualDom {
    VirtualDom::new_with_props(StatementHarness, StatementHarnessProps { said, targets })
}

fn render_statement(said: Statement) -> String {
    let mut dom = statement_dom(said, ClientContextCandidatesWire::default());
    probe(&mut dom);
    dioxus_ssr::render(&dom)
}

fn question_dom(question: ClientQuestionWire) -> VirtualDom {
    question_dom_with(question, ClientContextCandidatesWire::default())
}

fn question_dom_with(
    question: ClientQuestionWire,
    targets: ClientContextCandidatesWire,
) -> VirtualDom {
    VirtualDom::new_with_props(QuestionHarness, QuestionHarnessProps { question, targets })
}

fn render_records(data: ClientRelayWire) -> String {
    let mut dom = records_dom(data);
    probe(&mut dom);
    dioxus_ssr::render(&dom)
}

fn render_question(question: ClientQuestionWire) -> String {
    render_question_with(question, ClientContextCandidatesWire::default())
}

fn render_question_with(
    question: ClientQuestionWire,
    targets: ClientContextCandidatesWire,
) -> String {
    let mut dom = question_dom_with(question, targets);
    probe(&mut dom);
    dioxus_ssr::render(&dom)
}

fn offline() -> ServerFnError {
    ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()))
}

#[test]
fn the_screen_has_its_own_route_and_wakes_on_topic_relay_claim_and_agreement_changes() {
    let route = crate::Route::ClientRelay {
        topic_id: topic().to_string(),
    };
    assert_eq!(
        route.to_string(),
        "/topics/00000000-0000-0000-0000-000000000007/client-relay"
    );
    assert_eq!(route.to_string(), client_relay_href(topic()));
    assert_eq!(
        client_statement_href(topic(), 3),
        "/topics/00000000-0000-0000-0000-000000000007/client-relay#client-statement-3"
    );
    // Claims and the decision are candidates a recorder can mark.
    assert_eq!(
        CLIENT_RELAY_KINDS,
        &[
            ChangeKind::Topic,
            ChangeKind::ClientRelay,
            ChangeKind::Claim,
            ChangeKind::Agreement,
            ChangeKind::Material
        ]
    );
}

#[test]
fn an_empty_relay_states_the_boundary_offers_the_question_and_opinion_forms_and_lists_nothing() {
    let html = render_records(relay(vec![]));
    assert_in_order(
            &html,
            &[
                "<p>Topic v4 · Read at 1970-01-01 00:00:05 UTC</p>",
                &format!("<p id=\"client-relay-boundary\">{}</p>", esc(BOUNDARY)),
                "<p id=\"client-relay-context-boundary\">The no-change rule above applies to answers with no records marked as changed. Marking a record changes the existing context and can open reconsideration of official content.</p>",
                "<section id=\"client-questions\" aria-labelledby=\"client-questions-heading\"",
                "<h2 id=\"client-questions-heading\" class=\"text-doc-h3\">Client questions and answers</h2>",
                "<details",
                "<summary>Add a question for the client</summary>",
                &format!("<p id=\"client-question-help\">{POSE_HELP}</p>"),
                "<form aria-label=\"Add a question for the client\" aria-describedby=\"client-question-help\"",
                "Question for the client<textarea",
                "<button type=\"submit\"",
                "Save question</button>",
                "</details>",
                "<p id=\"client-questions-none\">No client questions in this topic yet.</p></section>",
                // The opinions follow the questions.
                "<section id=\"client-opinions\" aria-labelledby=\"client-opinions-heading\"",
                "<h2 id=\"client-opinions-heading\" class=\"text-doc-h3\">Client opinions</h2>",
                "<details",
                "<summary>Record a client opinion</summary>",
                &format!("<p id=\"client-opinion-help\">{OPINION_HELP}</p>"),
                "<form aria-label=\"Record a client opinion\" aria-describedby=\"client-opinion-help\"",
                &format!("{}<textarea", esc(QUOTE)),
                "Who said it (client side)<input",
                "Channel<select",
                "Said on (UTC date)<input",
                "<fieldset id=\"client-opinion-changes\" class=\"mt-3 rounded border border-rule p-3\" aria-describedby=\"client-opinion-changes-help\">",
                &format!("<legend>{}</legend>", esc(CHANGES_LEGEND)),
                &format!("<p id=\"client-opinion-changes-help\">{}</p>", esc(CHANGES_HELP)),
                &format!("<p id=\"client-opinion-changes-none\">{NO_CANDIDATES}</p>"),
                "</fieldset>",
                "<button type=\"submit\"",
                "Record opinion</button>",
                "</details>",
                "<p id=\"client-opinions-none\">No client opinions in this topic yet.</p></section>",
            ],
        );
    for absent in [
        "<ol",
        "client-question-1",
        "client-statement-",
        "data-record-kind",
        "<blockquote",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    assert_quiet(&html);
    assert_eq!(
            OPINION_HELP,
            "Record what the client said on their own, not as an answer to a kept question, in their own words. Your handle is shown as the recorder, and the record is visible to every topic member. The client has no account here: who said it is display text."
        );
    assert_eq!(NO_OPINIONS, "No client opinions in this topic yet.");
}

#[test]
fn a_question_without_an_answer_carries_the_team_question_and_no_answer_labels() {
    let html = render_question(question(1, vec![]));
    let id = "client-question-1";
    assert_in_order(
            &html,
            &[
                &format!("<li id=\"{id}\" data-question-status=\"no_answer_recorded\""),
                &format!("<p id=\"{id}-kind\" data-record-kind=\"team_question\">Team question (written by the team)</p>"),
                "<h3 class=\"font-semibold\">Question 1</h3>",
                &format!("<p id=\"{id}-text\" class=\"whitespace-pre-wrap\">Does the pilot include folder 1?\nPlease confirm.</p>"),
                &format!("<p id=\"{id}-by\">Written by consultant at Topic v4 · 1970-01-01 00:00:02 UTC</p>"),
                &format!("<p id=\"{id}-status\" data-record-kind=\"no_answer_recorded\">No client answer recorded</p>"),
                "<details",
                &format!("<summary>{}</summary>", esc(&answer_form(1))),
                &format!("<p id=\"{id}-answer-help\">{ANSWER_HELP}</p>"),
                "<form aria-label=\"Record the client",
                &format!("answer to question 1\" aria-describedby=\"{id}-answer-help\""),
                &format!("{}<textarea", esc(QUOTE)),
                "Who said it (client side)<input",
                "Channel<select",
                "Choose explicitly</option>",
                "Meeting</option>",
                "Phone or video call</option>",
                "Email</option>",
                "Chat or message</option>",
                "Other channel</option>",
                "Said on (UTC date)<input",
                "<button type=\"submit\"",
                "Record answer</button>",
                "</details></li>",
            ],
        );
    for absent in [
        "client-question-1-answers",
        "client-statement-",
        "client_answer",
        CLIENT_ANSWER,
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    assert_quiet(&html);
}

#[test]
fn an_answered_question_lists_each_verbatim_answer_with_its_source_and_recorder() {
    let html = render_question(question(1, vec![answer(1), answer(3)]));
    assert_in_order(
            &html,
            &[
                "<li id=\"client-question-1\" data-question-status=\"answer_recorded\"",
                "<p id=\"client-question-1-kind\" data-record-kind=\"team_question\">Team question (written by the team)</p>",
                "<p id=\"client-question-1-by\">Written by consultant at Topic v4 · 1970-01-01 00:00:02 UTC</p>",
                "<ul id=\"client-question-1-answers\"",
                "<li id=\"client-statement-1\" data-record-kind=\"client_answer\"",
                "<p id=\"client-statement-1-kind\">Client answer (client statement, verbatim)</p>",
                "<blockquote id=\"client-statement-1-quote\" class=\"whitespace-pre-wrap\">Yes, folder 1 too.\nAll of them.</blockquote>",
                "<p id=\"client-statement-1-source\">Said by Ms. Han, client PM · Email · said on 1970-01-02 UTC</p>",
                "<p id=\"client-statement-1-recorder\">Recorded by owner at Topic v4 · 1970-01-01 00:00:03 UTC</p>",
                "<p id=\"client-statement-1-context\">Not marked as changing the existing context.</p>",
                // Every statement ends with the team's interpretations of it.
                &no_interpretation(1),
                // Answers in the order they were recorded, as read.
                "<li id=\"client-statement-3\" data-record-kind=\"client_answer\"",
                "<p id=\"client-statement-3-source\">Said by Ms. Han, client PM · Email · said on 1970-01-02 UTC</p>",
                "</li></ul>",
                // Another answer can still be recorded.
                "<summary>Record the client",
            ],
        );
    for absent in ["client-question-1-status", "no_answer_recorded", NO_ANSWER] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    assert_quiet(&html);

    for (channel, text) in [
        (ClientChannelWire::Meeting, "Meeting"),
        (ClientChannelWire::Call, "Phone or video call"),
        (ClientChannelWire::Email, "Email"),
        (ClientChannelWire::Message, "Chat or message"),
        (ClientChannelWire::Other, "Other channel"),
    ] {
        let mut said = answer(1);
        said.channel = channel;
        let html = render_question(question(1, vec![said]));
        assert!(
            html.contains(&format!(
                "Said by Ms. Han, client PM · {text} · said on 1970-01-02 UTC</p>"
            )),
            "{text}: {html}"
        );
    }
}

#[test]
fn questions_keep_the_read_order_newest_first() {
    let html = render_records(relay(vec![
        question(2, vec![]),
        question(1, vec![answer(1)]),
    ]));
    assert_in_order(
            &html,
            &[
                "<summary>Add a question for the client</summary>",
                "<ol id=\"client-questions-list\"",
                "<li id=\"client-question-2\" data-question-status=\"no_answer_recorded\"",
                "<p id=\"client-question-2-status\" data-record-kind=\"no_answer_recorded\">No client answer recorded</p>",
                "<li id=\"client-question-1\" data-question-status=\"answer_recorded\"",
                "<li id=\"client-statement-1\" data-record-kind=\"client_answer\"",
                "</ol></section>",
            ],
        );
    assert!(!html.contains("client-questions-none"), "{html}");
    assert!(!html.contains("client-question-1-status"), "{html}");
    assert_quiet(&html);
}

#[test]
fn results_say_what_was_recorded_and_failures_follow_the_shared_rules() {
    assert_eq!(
        posed_text(&result(2, None)),
        "Question 2 saved. No client answer is recorded yet."
    );
    assert_eq!(
        answered_text(&result(1, Some(3))),
        "Client answer recorded for question 1 as statement 3."
    );
    let mut marked = result(1, Some(3));
    marked.context_topic_version = Some(6);
    assert_eq!(
            answered_text(&marked),
            "Client answer recorded for question 1 as statement 3. It changed the existing context at Topic v6."
        );
    for (message, expected) in [
        (crate::command::CONFLICT, Some(CONFLICT_TEXT)),
        ("not found", Some("Topic unavailable")),
        ("Topic workbench unavailable", None),
        ("unavailable", None),
        (
            "There is no such client question in this topic.",
            Some("There is no such client question in this topic."),
        ),
        (
            "The date the client said it cannot be later than today.",
            Some("The date the client said it cannot be later than today."),
        ),
        (
            "Remove control characters from the question.",
            Some("Remove control characters from the question."),
        ),
    ] {
        assert_eq!(
            failure_text(&failure(&ServerFnError::new(message)), CONFLICT_TEXT).as_deref(),
            expected,
            "{message}"
        );
    }
    assert_eq!(failure(&offline()), Failure::Unknown);
    assert_eq!(
            CONFLICT_TEXT,
            "Not recorded: the topic or the client relay changed. Reload the client relay and try again."
        );
    assert_eq!(
        UNKNOWN_TEXT,
        "Outcome unknown. Reload the client relay before trying again."
    );
}

#[test]
fn result_and_failure_lines_appear_only_after_an_action() {
    let mut dom = records_dom(relay(vec![]));
    let mounted = probe(&mut dom);
    let pose = dom.in_runtime(|| *mounted.pose.peek()).expect("mounted");
    assert_quiet(&dioxus_ssr::render(&dom));
    dom.in_runtime(|| pose.report(true, posed_text(&result(1, None))));
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(html.contains("<p id=\"client-question-result\" role=\"status\" tabindex=\"-1\">Question 1 saved. No client answer is recorded yet.</p>"), "{html}");
    dom.in_runtime(|| {
        pose.sending();
        assert_eq!(
            pose.settle::<ClientRelayResultWire>(
                Err(ServerFnError::new(crate::command::CONFLICT)),
                CONFLICT_TEXT
            ),
            None
        );
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(
        html.contains(&format!(
            "<p id=\"client-question-error\" role=\"alert\">{CONFLICT_TEXT}</p>"
        )),
        "{html}"
    );
    assert!(!html.contains("role=\"status\""), "{html}");
    assert!(
        !html.contains("-recovery"),
        "a conflict has no recovery: {html}"
    );

    let mut dom = question_dom(question(1, vec![]));
    let probe = probe(&mut dom);
    let answer = dom.in_runtime(|| *probe.answer.peek()).expect("mounted");
    assert_quiet(&dioxus_ssr::render(&dom));
    dom.in_runtime(|| answer.report(true, answered_text(&result(1, Some(1)))));
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(html.contains("<p id=\"client-answer-1-result\" role=\"status\" tabindex=\"-1\">Client answer recorded for question 1 as statement 1.</p></li>"), "{html}");
    dom.in_runtime(|| {
        answer.sending();
        let rejected = "There is no such client question in this topic.";
        assert_eq!(
            answer
                .settle::<ClientRelayResultWire>(Err(ServerFnError::new(rejected)), CONFLICT_TEXT),
            None
        );
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(html.contains("<p id=\"client-answer-1-error\" role=\"alert\">There is no such client question in this topic.</p></li>"), "{html}");
    assert!(!html.contains("role=\"status\""), "{html}");
    assert!(!html.contains("-recovery"), "{html}");
}

#[test]
fn an_unknown_question_shows_only_its_recovery_and_a_reload_keeps_the_exact_request() {
    let mut dom = records_dom(relay(vec![]));
    let probe = probe(&mut dom);
    let pose = dom.in_runtime(|| *probe.pose.peek()).expect("mounted");
    let sent = dom.in_runtime(|| {
        let mut retry = pose.retry;
        let sent = retry
            .write()
            .submit(0, |_| pose_request("Does it include folders?"));
        pose.sending();
        assert_eq!(
            pose.settle::<ClientRelayResultWire>(Err(offline()), CONFLICT_TEXT),
            None
        );
        let mut reload = probe.reload;
        reload += 1;
        sent
    });
    assert!(sent.is_some());
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert_in_order(
        &html,
        &[
            "<h2 id=\"client-questions-heading\"",
            &format!(
                "<p id=\"client-question-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"
            ),
            &format!(
                "<p id=\"client-question-recovery-reason\">{}</p>",
                POSE_RECOVERY.reason
            ),
            "<button id=\"client-question-recovery\" type=\"button\"",
            "aria-describedby=\"client-question-recovery-reason\"",
            "Save question again to confirm</button>",
            "<p id=\"client-questions-none\">",
        ],
    );
    let questions_html = html
        .split_once("<section id=\"client-opinions\"")
        .expect("the independent opinions section remains mounted")
        .0;
    assert!(
        html.contains("<summary>Record a client opinion</summary>"),
        "{html}"
    );
    for absent in ["<form", "<details", POSE_FORM] {
        assert!(
            !questions_html.contains(absent),
            "the form is hidden meanwhile: {html}"
        );
    }
    dom.in_runtime(|| {
        assert_eq!(
            pose.retry.read().request,
            sent,
            "a reload keeps the exact request"
        );
        assert_eq!(pose.recover(), sent, "the exact retained request");
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(html.contains("Confirming question…</button>"), "{html}");
    let questions_html = html
        .split_once("<section id=\"client-opinions\"")
        .expect("the independent opinions section remains mounted")
        .0;
    assert!(!questions_html.contains("<form"), "{html}");
    dom.in_runtime(|| {
        assert_eq!(
            pose.settle::<ClientRelayResultWire>(
                Err(ServerFnError::new(crate::command::CONFLICT)),
                CONFLICT_TEXT
            ),
            None
        );
        assert!(pose.retry.read().conflicted);
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(
        html.contains(&format!(
            "<p id=\"client-question-error\" role=\"alert\">{CONFLICT_TEXT}</p>"
        )),
        "{html}"
    );
    assert!(!html.contains("client-question-recovery"), "{html}");
    assert!(
        html.contains("<summary>Add a question for the client</summary>"),
        "{html}"
    );
}

#[test]
fn only_a_reload_after_a_conflict_starts_a_new_question_command() {
    let mut dom = records_dom(relay(vec![]));
    let probe = probe(&mut dom);
    let pose = dom.in_runtime(|| *probe.pose.peek()).expect("mounted");
    let first = dom.in_runtime(|| {
        let mut retry = pose.retry;
        let first = retry
            .write()
            .submit(0, |_| pose_request("Q"))
            .expect("sent");
        assert_eq!(
            pose.settle::<ClientRelayResultWire>(
                Err(ServerFnError::new(crate::command::CONFLICT)),
                CONFLICT_TEXT
            ),
            None
        );
        // Without a reload the same input keeps its command id.
        let again = retry
            .write()
            .submit(0, |_| pose_request("Q"))
            .expect("sent");
        assert_eq!(again, first);
        assert_eq!(
            pose.settle::<ClientRelayResultWire>(
                Err(ServerFnError::new(crate::command::CONFLICT)),
                CONFLICT_TEXT
            ),
            None
        );
        let mut reload = probe.reload;
        reload += 1;
        first
    });
    settle_dom(&mut dom);
    dom.in_runtime(|| {
        let mut retry = pose.retry;
        assert_eq!(
            retry.read().request,
            None,
            "the reload forgot the conflicted command"
        );
        let fresh = retry
            .write()
            .submit(0, |_| pose_request("Q"))
            .expect("sent");
        assert_ne!(fresh.command_id, first.command_id);
    });
}

#[test]
fn an_unknown_answer_survives_a_live_update_and_a_reload_and_resends_the_exact_request() {
    let mut dom = question_dom(question(1, vec![]));
    let probe = probe(&mut dom);
    let answer_controller = dom.in_runtime(|| *probe.answer.peek()).expect("mounted");
    let sent = dom.in_runtime(|| {
        let mut retry = answer_controller.retry;
        let sent = retry
            .write()
            .submit(0, |_| answer_request("Yes, all folders."));
        answer_controller.sending();
        assert_eq!(
            answer_controller.settle::<ClientRelayResultWire>(Err(offline()), CONFLICT_TEXT),
            None
        );
        // The lost request was committed: a live re-read shows its
        // answer, then the viewer reloads.
        let mut live = probe.live;
        live.set(Some(question(1, vec![answer(1)])));
        let mut reload = probe.reload;
        reload += 1;
        sent
    });
    assert!(sent.is_some());
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert_in_order(
        &html,
        &[
            "<li id=\"client-question-1\" data-question-status=\"answer_recorded\"",
            "<li id=\"client-statement-1\" data-record-kind=\"client_answer\"",
            "</ul>",
            &format!(
                "<p id=\"client-answer-1-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"
            ),
            &format!(
                "<p id=\"client-answer-1-recovery-reason\">{}</p>",
                ANSWER_RECOVERY.reason
            ),
            "<button id=\"client-answer-1-recovery\" type=\"button\"",
            "aria-describedby=\"client-answer-1-recovery-reason\"",
            "Record answer again to confirm</button>",
            "</li></ol>",
        ],
    );
    // The answer form, and meanwhile the statement's forms too.
    for absent in ["client-question-1-answer-help", "client-answer-1-changes"] {
        assert!(
            !html.contains(absent),
            "the form is hidden meanwhile: {html}"
        );
    }
    dom.in_runtime(|| {
        assert_eq!(
            answer_controller.retry.read().request,
            sent,
            "a live update and a reload keep the exact request"
        );
        assert_eq!(
            answer_controller.recover(),
            sent,
            "the exact retained request"
        );
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(html.contains("Confirming answer…</button>"), "{html}");
    assert!(!html.contains("client-question-1-answer-help"), "{html}");
    dom.in_runtime(|| {
        let confirmed = answer_controller
            .settle::<ClientRelayResultWire>(Ok(result(1, Some(1))), CONFLICT_TEXT)
            .expect("confirmed");
        answer_controller.report(true, answered_text(&confirmed));
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(!html.contains("-recovery"), "{html}");
    assert!(!html.contains("client-answer-1-error"), "{html}");
    assert!(html.contains("<p id=\"client-answer-1-result\" role=\"status\" tabindex=\"-1\">Client answer recorded for question 1 as statement 1.</p></li>"), "{html}");
    assert!(html.contains("<summary>Record the client"), "{html}");
}

#[test]
fn only_a_reload_after_a_conflict_starts_a_new_answer_command() {
    let mut dom = question_dom(question(1, vec![]));
    let probe = probe(&mut dom);
    let answer_controller = dom.in_runtime(|| *probe.answer.peek()).expect("mounted");
    let first = dom.in_runtime(|| {
        let mut retry = answer_controller.retry;
        let first = retry
            .write()
            .submit(0, |_| answer_request("Yes"))
            .expect("sent");
        assert_eq!(
            answer_controller.settle::<ClientRelayResultWire>(Err(offline()), CONFLICT_TEXT),
            None
        );
        // While the outcome is unknown the form cannot send another request.
        assert_eq!(retry.write().submit(0, |_| answer_request("No")), None);
        let mut reload = probe.reload;
        reload += 1;
        first
    });
    settle_dom(&mut dom);
    dom.in_runtime(|| {
        assert_eq!(answer_controller.retry.read().request, Some(first.clone()));
        assert_eq!(answer_controller.recover(), Some(first.clone()));
        assert_eq!(
            answer_controller.settle::<ClientRelayResultWire>(
                Err(ServerFnError::new(crate::command::CONFLICT)),
                CONFLICT_TEXT
            ),
            None
        );
        let mut reload = probe.reload;
        reload += 1;
    });
    settle_dom(&mut dom);
    dom.in_runtime(|| {
        let mut retry = answer_controller.retry;
        assert_eq!(
            retry.read().request,
            None,
            "the reload forgot the conflicted command"
        );
        let fresh = retry
            .write()
            .submit(0, |_| answer_request("Yes"))
            .expect("sent");
        assert_ne!(fresh.command_id, first.command_id);
    });
}

#[test]
fn client_validation_uses_the_server_limits_and_wording() {
    let pose = |text: &str| validate_question(&Fields::from([(QUESTION.into(), text.into())]));
    assert_eq!(
        pose("  Does it\ninclude folders? "),
        Ok("Does it\ninclude folders?".into())
    );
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
            pose(text),
            Err(Fields::from([(QUESTION.into(), message.into())])),
            "{text}"
        );
    }
    assert!(pose(&"x".repeat(1000)).is_ok());

    let answer = |quote: &str, speaker: &str, channel: Option<&str>, date: &str| {
        let mut fields = Fields::from([
            (QUOTE.into(), quote.into()),
            (SPEAKER.into(), speaker.into()),
            (SAID_ON.into(), date.into()),
        ]);
        if let Some(channel) = channel {
            fields.insert(CHANNEL.into(), channel.into());
        }
        validate_answer(&fields, &ClientContextCandidatesWire::default())
    };
    assert_eq!(
        answer(
            " Yes,\nall folders ",
            " Ms. Han ",
            Some("email"),
            " 2025-11-03 "
        ),
        Ok(AnswerInput {
            quote: "Yes,\nall folders".into(),
            speaker: "Ms. Han".into(),
            channel: ClientChannelWire::Email,
            source_time_micros: 1_762_128_000_000_000,
            changes: vec![],
        })
    );
    assert_eq!(
        answer("", "Ms.\nHan", None, ""),
        Err(Fields::from([
            (QUOTE.into(), "Enter the client's words.".into()),
            (
                SPEAKER.into(),
                "Remove control characters and line breaks from who said it.".into()
            ),
            (CHANNEL.into(), "Choose the channel.".into()),
            (
                SAID_ON.into(),
                "Enter the date the client said it as YYYY-MM-DD.".into()
            ),
        ]))
    );
    assert_eq!(
        answer("Bell\u{7}", &"y".repeat(121), Some("fax"), "2025-02-30"),
        Err(Fields::from([
            (
                QUOTE.into(),
                "Remove control characters from the client's words.".into()
            ),
            (
                SPEAKER.into(),
                "Keep who said it to 120 characters or fewer.".into()
            ),
            (CHANNEL.into(), "Choose the channel.".into()),
            (
                SAID_ON.into(),
                "Enter the date the client said it as YYYY-MM-DD.".into()
            ),
        ]))
    );
    assert_eq!(
        answer(&"x".repeat(4001), "  ", Some("meeting"), "2025-1-3"),
        Err(Fields::from([
            (
                QUOTE.into(),
                "Keep the client's words to 4000 characters or fewer.".into()
            ),
            (SPEAKER.into(), "Enter who said it.".into()),
            (
                SAID_ON.into(),
                "Enter the date the client said it as YYYY-MM-DD.".into()
            ),
        ]))
    );
    assert_eq!(
        answer(
            &"x".repeat(4000),
            &"y".repeat(120),
            Some("other"),
            "1970-01-01"
        )
        .map(|input| (input.channel, input.source_time_micros)),
        Ok((ClientChannelWire::Other, 0))
    );
    for channel in CHANNELS {
        assert_eq!(channel_of(channel_value(&channel)), Some(channel));
    }
    assert_eq!(channel_of(""), None);
}

#[test]
fn original_boundary_controls_are_rejected_before_form_commands_can_be_built() {
    let valid_answer = Fields::from([
        (QUOTE.into(), "The client's words".into()),
        (SPEAKER.into(), "Ms. Han".into()),
        (CHANNEL.into(), "email".into()),
        (SAID_ON.into(), "2025-11-03".into()),
    ]);
    for control in ['\t', '\r', '\u{b}', '\u{c}', '\u{85}'] {
        for value in [format!("{control}Text"), format!("Text{control}")] {
            assert_eq!(
                validate_question(&Fields::from([(QUESTION.into(), value.clone())])),
                Err(Fields::from([(
                    QUESTION.into(),
                    "Remove control characters from the question.".into(),
                )])),
                "question {value:?}"
            );
            for (field, wording) in [
                (QUOTE, "Remove control characters from the client's words."),
                (
                    SPEAKER,
                    "Remove control characters and line breaks from who said it.",
                ),
            ] {
                let mut fields = valid_answer.clone();
                fields.insert(field.into(), value.clone());
                assert_eq!(
                    validate_answer(&fields, &ClientContextCandidatesWire::default()),
                    Err(Fields::from([(field.into(), wording.into())])),
                    "{field}: {value:?}"
                );
            }
        }
    }
    for speaker in ["\nMs. Han", "Ms. Han\n"] {
        let mut fields = valid_answer.clone();
        fields.insert(SPEAKER.into(), speaker.into());
        assert_eq!(
            validate_answer(&fields, &ClientContextCandidatesWire::default()),
            Err(Fields::from([(
                SPEAKER.into(),
                "Remove control characters and line breaks from who said it.".into(),
            )])),
            "{speaker:?}"
        );
    }
    assert_eq!(
        validate_question(&Fields::from([(QUESTION.into(), "\n Question \n".into())])),
        Ok("Question".into())
    );
    let mut fields = valid_answer;
    fields.insert(QUOTE.into(), "\n Client words \n".into());
    assert_eq!(
        validate_answer(&fields, &ClientContextCandidatesWire::default())
            .map(|answer| answer.quote),
        Ok("Client words".into())
    );
}

#[test]
fn said_on_checks_bounded_ascii_shape_before_numeric_conversion() {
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
        let fields = Fields::from([
            (QUOTE.into(), "The client's words".into()),
            (SPEAKER.into(), "Ms. Han".into()),
            (CHANNEL.into(), "email".into()),
            (SAID_ON.into(), invalid_date.into()),
        ]);
        assert_eq!(
            validate_answer(&fields, &ClientContextCandidatesWire::default()),
            Err(Fields::from([(SAID_ON.into(), DATE_FORMAT.into())])),
            "{invalid_date:?}"
        );
    }
    for valid_date in ["0000-03-01", "1970-01-01", "2024-02-29", "9999-12-31"] {
        let midnight = said_on(valid_date).expect("bounded valid calendar date");
        assert_eq!(midnight.rem_euclid(86_400_000_000), 0);
        assert_eq!(utc_date(midnight), format!("{valid_date} UTC"));
    }
}

#[test]
fn the_answer_form_offers_optional_marks_after_the_date_and_says_when_there_is_nothing_to_mark() {
    let html = render_question(question(1, vec![]));
    let id = "client-answer-1-changes";
    assert_in_order(
            &html,
            &[
                "Said on (UTC date)<input",
                &format!("<fieldset id=\"{id}\" class=\"mt-3 rounded border border-rule p-3\" aria-describedby=\"{id}-help\">"),
                &format!("<legend>{}</legend>", esc(CHANGES_LEGEND)),
                &format!("<p id=\"{id}-help\">{}</p>", esc(CHANGES_HELP)),
                &format!("<p id=\"{id}-none\">{NO_CANDIDATES}</p>"),
                "</fieldset>",
                "<button type=\"submit\"",
                "Record answer</button>",
            ],
        );
    assert!(!html.contains("type=\"checkbox\""), "{html}");
    assert!(!html.contains(&format!("{id}-error")), "{html}");
    assert_quiet(&html);
    assert_eq!(CHANGES_LEGEND, "What the client's words change (optional)");
    assert_eq!(
            CHANGES_HELP,
            "Mark only the records the client's words change. Marking any record advances the topic context: understanding checks and decision statements stop being current, the impact review (S-09) lists the change, and an official decision goes under reconsideration. Leave everything unmarked if the answer changes nothing."
        );
    assert_eq!(
        NO_CANDIDATES,
        "This topic has no claims, invariants or decision to mark yet."
    );
}

#[test]
fn candidates_are_checkboxes_named_by_their_record_in_claim_invariant_decision_order() {
    let html = render_question_with(question(1, vec![]), targets());
    assert_in_order(
        &html,
        &[
            "<fieldset id=\"client-answer-1-changes\"",
            "<p id=\"client-answer-1-changes-help\">",
            "<ul><li><label class=\"block\"><input type=\"checkbox\"",
            &format!(
                "{}</label></li>",
                claim_label("Folders are archived monthly", "Conditional assumption")
            ),
            "<li><label class=\"block\"><input type=\"checkbox\"",
            &format!(
                "{}</label></li>",
                claim_label("Only the pilot team uses it", "Uncertainty")
            ),
            "<li><label class=\"block\"><input type=\"checkbox\"",
            "Invariant: “Keep an audit trail” (v3)</label></li>",
            "<li><label class=\"block\"><input type=\"checkbox\"",
            "Decision wording v2: “Archive every folder”</label></li></ul>",
            "</fieldset>",
            "Record answer</button>",
        ],
    );
    assert_eq!(html.matches("type=\"checkbox\"").count(), 4, "{html}");
    assert!(!html.contains("client-answer-1-changes-none"), "{html}");
    // Candidates are addressed by their text: no identifier reaches the DOM.
    assert_quiet(&html);
}

#[test]
fn statements_say_whether_they_were_marked_and_a_marked_one_lists_its_records_and_links_to_s09() {
    let html = render_question(question(1, vec![answer(1), marked_answer(2)]));
    assert_in_order(
            &html,
            &[
                "<li id=\"client-statement-1\" data-record-kind=\"client_answer\" data-context-change=\"unmarked\"",
                "<p id=\"client-statement-1-recorder\">",
                &format!("<p id=\"client-statement-1-context\">{NOT_MARKED}</p>"),
                &no_interpretation(1),
                "<li id=\"client-statement-2\" data-record-kind=\"client_answer\" data-context-change=\"marked\"",
                "<blockquote id=\"client-statement-2-quote\"",
                "<p id=\"client-statement-2-recorder\">Recorded by owner at Topic v4 · 1970-01-01 00:00:03 UTC</p>",
                "<p id=\"client-statement-2-context\">Changed the existing context at Topic v5. Marked as changed:</p>",
                "<ul id=\"client-statement-2-targets\"><li>Claim: “Folders are archived monthly” (v1)</li><li>Invariant: “Keep an audit trail” (v3)</li><li>Decision wording v2: “Archive every folder”</li></ul>",
                "<a id=\"client-statement-2-impact\" class=\"block underline\" href=\"/topics/00000000-0000-0000-0000-000000000007/impact#impact-change-v5\">Review the impact (S-09)</a>",
                &no_interpretation(2),
            ],
        );
    for absent in [
        "client-statement-1-targets",
        "client-statement-1-impact",
        "Marked as changed:</p><p",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    assert_eq!(html.matches("data-context-change=").count(), 2, "{html}");
    assert_eq!(NOT_MARKED, "Not marked as changing the existing context.");
    // The only identifier is the topic's, in the S-09 link.
    let mut rest = html.as_str();
    while let Some(at) = rest.find("00000000-") {
        assert_eq!(&rest[at..at + 36], topic().to_string(), "{html}");
        rest = &rest[at + 36..];
    }
}

#[test]
fn marks_go_in_candidate_order_at_the_versions_on_screen_and_at_most_eight() {
    let read = targets();
    let keys: Vec<String> = candidates(&read)
        .into_iter()
        .map(|candidate| candidate.key)
        .collect();
    assert_eq!(keys.len(), 4);
    // Checked in any order, sent claims, then invariants, then the decision.
    let fields = checked(&[keys[3].as_str(), keys[1].as_str(), keys[2].as_str()]);
    assert_eq!(
        validate_answer(&fields, &read).map(|input| input.changes),
        Ok(vec![
            ClientContextMarkWire::Claim {
                claim_id: Uuid::from_u128(11),
                version: 2
            },
            ClientContextMarkWire::Invariant {
                invariant_id: Uuid::from_u128(20),
                version: 3
            },
            ClientContextMarkWire::Decision { wording_version: 2 },
        ])
    );
    // Nothing checked: the request has no marks.
    assert_eq!(
        validate_answer(&checked(&[]), &read).map(|input| input.changes),
        Ok(vec![])
    );
    // A live re-read at a newer version keeps the box checked and sends
    // the version now on screen.
    let mut reviewed = read.clone();
    reviewed.claims[1].version = 3;
    reviewed.claims[1].state = "Verified fact".into();
    assert_eq!(
        validate_answer(&checked(&[keys[1].as_str()]), &reviewed).map(|input| input.changes),
        Ok(vec![ClientContextMarkWire::Claim {
            claim_id: Uuid::from_u128(11),
            version: 3
        }])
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
    let all: Vec<String> = candidates(&nine)
        .into_iter()
        .map(|candidate| candidate.key)
        .collect();
    let all: Vec<&str> = all.iter().map(String::as_str).collect();
    assert_eq!(all.len(), 9);
    assert_eq!(
        validate_answer(&checked(&all), &nine),
        Err(Fields::from([(CHANGES.into(), TOO_MANY_MARKS.into())]))
    );
    assert_eq!(
        validate_answer(&checked(&all[..8]), &nine).map(|input| input.changes.len()),
        Ok(8)
    );
    assert_eq!(
        TOO_MANY_MARKS,
        "Mark at most 8 records the client's words change."
    );
}

#[test]
fn too_many_marks_show_their_error_under_the_marks() {
    let mut dom = question_dom_with(question(1, vec![]), targets());
    let probe = probe(&mut dom);
    let answer_controller = dom.in_runtime(|| *probe.answer.peek()).expect("mounted");
    dom.in_runtime(|| {
        let mut errors = answer_controller.errors;
        errors.set(Fields::from([(CHANGES.into(), TOO_MANY_MARKS.into())]));
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert_in_order(
            &html,
            &[
                "<fieldset id=\"client-answer-1-changes\" class=\"mt-3 rounded border border-rule p-3\" aria-describedby=\"client-answer-1-changes-help client-answer-1-changes-error\">",
                "Decision wording v2: “Archive every folder”</label></li></ul>",
                &format!(
                    "<p id=\"client-answer-1-changes-error\">{}</p>",
                    esc(TOO_MANY_MARKS)
                ),
                "</fieldset>",
                "Record answer</button>",
            ],
        );
}

#[test]
fn an_unknown_marked_answer_keeps_its_exact_request_through_live_candidate_changes_and_a_reload() {
    let mut dom = question_dom_with(question(1, vec![]), targets());
    let probe = probe(&mut dom);
    let answer_controller = dom.in_runtime(|| *probe.answer.peek()).expect("mounted");
    let mut request = answer_request("Yes, all folders.");
    request.changes = vec![
        ClientContextMarkWire::Claim {
            claim_id: Uuid::from_u128(10),
            version: 1,
        },
        ClientContextMarkWire::Decision { wording_version: 2 },
    ];
    let sent = dom.in_runtime(|| {
        let mut retry = answer_controller.retry;
        let sent = retry.write().submit(0, |_| request.clone());
        answer_controller.sending();
        assert_eq!(
            answer_controller.settle::<ClientRelayResultWire>(Err(offline()), CONFLICT_TEXT),
            None
        );
        // It was committed: live re-reads show the marked statement and
        // newer candidates, then the viewer reloads.
        let mut live = probe.live;
        live.set(Some(question(1, vec![marked_answer(1)])));
        let mut newer = targets();
        newer.claims[0].version = 2;
        newer.decision = Some(ClientDecisionCandidateWire {
            wording_version: 3,
            text: "Archive old folders".into(),
        });
        let mut live_targets = probe.live_targets;
        live_targets.set(Some(newer));
        let mut reload = probe.reload;
        reload += 1;
        sent
    });
    let sent = sent.expect("sent");
    assert_eq!(sent.changes, request.changes);
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert_in_order(
            &html,
            &[
                "<li id=\"client-statement-1\" data-record-kind=\"client_answer\" data-context-change=\"marked\"",
                "</ul>",
                &format!("<p id=\"client-answer-1-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"),
                "<button id=\"client-answer-1-recovery\" type=\"button\"",
                "Record answer again to confirm</button>",
            ],
        );
    // Only the recovery: no answer form, no marks to change meanwhile.
    for absent in ["client-question-1-answer-help", "client-answer-1-changes"] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    dom.in_runtime(|| {
        assert_eq!(
            answer_controller.retry.read().request,
            Some(sent.clone()),
            "live updates and a reload keep the exact request with its marks"
        );
        assert_eq!(
            answer_controller.recover(),
            Some(sent.clone()),
            "the recovery resends it unchanged"
        );
    });
}

fn opinion_request(quote: &str) -> RecordClientOpinionWire {
    RecordClientOpinionWire {
        command_id: Uuid::nil(),
        topic_id: topic(),
        quote: quote.into(),
        speaker: "Mr. Lee".into(),
        channel: ClientChannelWire::Meeting,
        source_time_micros: 0,
        changes: vec![],
    }
}

fn opinion_result(statement: u64, context_topic_version: Option<u64>) -> ClientOpinionResultWire {
    ClientOpinionResultWire {
        statement,
        cursor: "c".into(),
        context_topic_version,
    }
}

#[test]
fn opinions_are_listed_newest_first_with_their_own_label_after_the_questions() {
    let mut data = relay(vec![question(1, vec![answer(1)])]);
    data.opinions = vec![opinion(4), opinion(2)];
    let html = render_records(data);
    assert_in_order(
            &html,
            &[
                "<li id=\"client-statement-1\" data-record-kind=\"client_answer\"",
                "<p id=\"client-statement-1-kind\">Client answer (client statement, verbatim)</p>",
                "</ol></section>",
                "<section id=\"client-opinions\" aria-labelledby=\"client-opinions-heading\"",
                "<summary>Record a client opinion</summary>",
                "Record opinion</button>",
                "<ol id=\"client-opinions-list\" class=\"mt-4 flex flex-col gap-4\">",
                "<li id=\"client-statement-4\" data-record-kind=\"client_opinion\" data-context-change=\"unmarked\"",
                "<p id=\"client-statement-4-kind\">Client opinion (client statement, verbatim)</p>",
                "<blockquote id=\"client-statement-4-quote\" class=\"whitespace-pre-wrap\">Opinion 4: weekly is too slow.</blockquote>",
                "<p id=\"client-statement-4-source\">Said by Mr. Lee, client lead · Meeting · said on 1970-01-03 UTC</p>",
                "<p id=\"client-statement-4-recorder\">Recorded by consultant at Topic v4 · 1970-01-01 00:00:04 UTC</p>",
                &format!("<p id=\"client-statement-4-context\">{NOT_MARKED}</p>"),
                &no_interpretation(4),
                "<li id=\"client-statement-2\" data-record-kind=\"client_opinion\" data-context-change=\"unmarked\"",
                "<p id=\"client-statement-2-kind\">Client opinion (client statement, verbatim)</p>",
                &no_interpretation(2),
                "</ol></section>",
            ],
        );
    assert!(!html.contains("client-opinions-none"), "{html}");
    assert_eq!(
        html.matches("data-record-kind=\"client_opinion\"").count(),
        2
    );
    assert_eq!(
        html.matches("data-record-kind=\"client_answer\"").count(),
        1
    );
    assert_eq!(
        CLIENT_OPINION,
        "Client opinion (client statement, verbatim)"
    );
    assert_quiet(&html);
}

#[test]
fn interpretations_list_each_citing_claim_apart_from_the_clients_words_and_link_to_s02() {
    let mut said = answer(1);
    said.interpretations = vec![
        interpretation(10, "Conditional assumption", "owner"),
        interpretation(11, "Uncertainty", "a former member"),
    ];
    let html = render_question(question(1, vec![said, answer(3)]));
    let id = "client-statement-1-interpretation";
    assert_in_order(
            &html,
            &[
                "<li id=\"client-statement-1\" data-record-kind=\"client_answer\"",
                "<p id=\"client-statement-1-kind\">Client answer (client statement, verbatim)</p>",
                "<blockquote id=\"client-statement-1-quote\"",
                &format!("<p id=\"client-statement-1-context\">{NOT_MARKED}</p>"),
                "<h4 id=\"client-statement-1-interpretations-heading\" class=\"mt-3 font-semibold\">Team interpretations</h4>",
                "<ul id=\"client-statement-1-interpretations\" class=\"mt-2 flex flex-col gap-2\">",
                &format!("<li id=\"{id}-1\" data-record-kind=\"team_interpretation\" class=\"rounded border border-rule p-3\">"),
                &format!("<p id=\"{id}-1-label\">Team interpretation (written by the team, not a client statement)</p>"),
                &format!("<p id=\"{id}-1-text\" class=\"whitespace-pre-wrap\">Claim 10 reads it as\na monthly need.</p>"),
                &format!("<p id=\"{id}-1-by\">Conditional assumption · Written by owner · claim v2</p>"),
                &format!("<a id=\"{id}-1-claim\" class=\"block underline\" href=\"/topics/00000000-0000-0000-0000-000000000007/evidence#claim-00000000-0000-0000-0000-00000000000a\">Open the claim (S-02)</a></li>"),
                &format!("<li id=\"{id}-2\" data-record-kind=\"team_interpretation\""),
                &format!("<p id=\"{id}-2-label\">Team interpretation (written by the team, not a client statement)</p>"),
                &format!("<p id=\"{id}-2-text\" class=\"whitespace-pre-wrap\">Claim 11 reads it as\na monthly need.</p>"),
                &format!("<p id=\"{id}-2-by\">Uncertainty · Written by a former member · claim v2</p>"),
                &format!("<a id=\"{id}-2-claim\" class=\"block underline\" href=\"/topics/00000000-0000-0000-0000-000000000007/evidence#claim-00000000-0000-0000-0000-00000000000b\">Open the claim (S-02)</a></li></ul>"),
                // A statement no claim cites says so.
                "<li id=\"client-statement-3\" data-record-kind=\"client_answer\"",
                &no_interpretation(3),
            ],
        );
    assert!(
        !html.contains("client-statement-1-interpretations-none"),
        "{html}"
    );
    assert_eq!(
        html.matches("data-record-kind=\"team_interpretation\"")
            .count(),
        2
    );
    assert!(!html.contains("<article"), "{html}");
    // The only identifiers are the topic's and the citing claims'.
    let allowed = [topic(), Uuid::from_u128(10), Uuid::from_u128(11)].map(|id| id.to_string());
    let mut rest = html.as_str();
    while let Some(at) = rest.find("00000000-") {
        assert!(allowed.contains(&rest[at..at + 36].to_owned()), "{html}");
        rest = &rest[at + 36..];
    }
    assert_eq!(
        TEAM_INTERPRETATION,
        "Team interpretation (written by the team, not a client statement)"
    );
    assert_eq!(NO_INTERPRETATION, "No team interpretation recorded");
}

#[test]
fn an_opinion_shows_its_interpretations_and_its_marks_like_an_answer() {
    let mut said = opinion(2);
    said.interpretations = vec![interpretation(10, "Uncertainty", "observer")];
    said.context_change = marked_answer(2).context_change;
    let mut data = relay(vec![]);
    data.opinions = vec![said];
    let html = render_records(data);
    assert_in_order(
            &html,
            &[
                "<li id=\"client-statement-2\" data-record-kind=\"client_opinion\" data-context-change=\"marked\"",
                "<p id=\"client-statement-2-kind\">Client opinion (client statement, verbatim)</p>",
                "<p id=\"client-statement-2-context\">Changed the existing context at Topic v5. Marked as changed:</p>",
                "<ul id=\"client-statement-2-targets\">",
                "<a id=\"client-statement-2-impact\" class=\"block underline\" href=\"/topics/00000000-0000-0000-0000-000000000007/impact#impact-change-v5\">Review the impact (S-09)</a>",
                "<h4 id=\"client-statement-2-interpretations-heading\"",
                "<ul id=\"client-statement-2-interpretations\"",
                "<p id=\"client-statement-2-interpretation-1-by\">Uncertainty · Written by observer · claim v2</p>",
                "</li></ul>",
                // The statement ends with its own commands.
                "<summary>Correct this record</summary>",
                "<summary>Record what the client said later</summary>",
                "</details></li></ol></section>",
            ],
        );
    assert!(
        !html.contains("client-statement-2-interpretations-none"),
        "{html}"
    );
    assert!(!html.contains("<article"), "{html}");
}

#[test]
fn an_opinion_result_says_its_statement_and_any_context_change() {
    assert_eq!(
        opinion_text(&opinion_result(2, None)),
        "Client opinion recorded as statement 2."
    );
    assert_eq!(
        opinion_text(&opinion_result(2, Some(6))),
        "Client opinion recorded as statement 2. It changed the existing context at Topic v6."
    );
    assert_eq!(
            OPINION_RECOVERY.reason,
            "Record opinion again to confirm sends your earlier request unchanged; it cannot record a second opinion."
        );
    assert_eq!(OPINION_RECOVERY.label, "Record opinion again to confirm");
    assert_eq!(OPINION_RECOVERY.busy, "Confirming opinion…");
}

#[test]
fn opinion_result_and_failure_lines_appear_only_after_an_action() {
    let mut dom = records_dom(relay(vec![]));
    let probe = probe(&mut dom);
    let opinion = dom.in_runtime(|| *probe.opinion.peek()).expect("mounted");
    assert_quiet(&dioxus_ssr::render(&dom));
    dom.in_runtime(|| opinion.report(true, opinion_text(&opinion_result(1, None))));
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert_in_order(
            &html,
            &[
                "<section id=\"client-opinions\"",
                "Record opinion</button>",
                "</details>",
                "<p id=\"client-opinion-result\" role=\"status\" tabindex=\"-1\">Client opinion recorded as statement 1.</p>",
                "<p id=\"client-opinions-none\">",
            ],
        );
    dom.in_runtime(|| {
        opinion.sending();
        let rejected = "The date the client said it cannot be later than today.";
        assert_eq!(
            opinion.settle::<ClientOpinionResultWire>(
                Err(ServerFnError::new(rejected)),
                CONFLICT_TEXT
            ),
            None
        );
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(html.contains("<p id=\"client-opinion-error\" role=\"alert\">The date the client said it cannot be later than today.</p>"), "{html}");
    assert!(!html.contains("role=\"status\""), "{html}");
    assert!(!html.contains("-recovery"), "{html}");
    assert!(
        html.contains("<summary>Record a client opinion</summary>"),
        "{html}"
    );
}

#[test]
fn an_unknown_opinion_shows_only_its_recovery_and_live_updates_and_a_reload_keep_the_exact_request()
{
    let mut dom = records_dom(relay(vec![]));
    let probe = probe(&mut dom);
    let opinion_controller = dom.in_runtime(|| *probe.opinion.peek()).expect("mounted");
    let mut request = opinion_request("Weekly is too slow.");
    request.changes = vec![ClientContextMarkWire::Claim {
        claim_id: Uuid::from_u128(10),
        version: 1,
    }];
    let sent = dom.in_runtime(|| {
        let mut retry = opinion_controller.retry;
        let sent = retry.write().submit(0, |_| request.clone());
        opinion_controller.sending();
        assert_eq!(
            opinion_controller.settle::<ClientOpinionResultWire>(Err(offline()), CONFLICT_TEXT),
            None
        );
        // While the outcome is unknown the form cannot send another request.
        assert_eq!(retry.write().submit(0, |_| opinion_request("Other")), None);
        // It was committed: a live re-read shows the opinion with newer
        // candidates, then the viewer reloads.
        let mut read = relay(vec![]);
        read.opinions = vec![opinion(1)];
        read.context_targets = targets();
        let mut live = probe.live_relay;
        live.set(Some(read));
        let mut reload = probe.reload;
        reload += 1;
        sent
    });
    let sent = sent.expect("sent");
    assert_eq!(sent.changes, request.changes);
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert_in_order(
        &html,
        &[
            // The question form is unaffected.
            "<summary>Add a question for the client</summary>",
            "<section id=\"client-opinions\"",
            "<h2 id=\"client-opinions-heading\" class=\"text-doc-h3\">Client opinions</h2>",
            &format!(
                "<p id=\"client-opinion-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"
            ),
            &format!(
                "<p id=\"client-opinion-recovery-reason\">{}</p>",
                OPINION_RECOVERY.reason
            ),
            "<button id=\"client-opinion-recovery\" type=\"button\"",
            "aria-describedby=\"client-opinion-recovery-reason\"",
            "Record opinion again to confirm</button>",
            "<ol id=\"client-opinions-list\"",
            "<li id=\"client-statement-1\" data-record-kind=\"client_opinion\"",
        ],
    );
    for absent in [
        OPINION_FORM,
        "client-opinion-changes",
        "client-opinion-help",
    ] {
        assert!(
            !html.contains(absent),
            "the form is hidden meanwhile: {html}"
        );
    }
    dom.in_runtime(|| {
        assert_eq!(
            opinion_controller.retry.read().request,
            Some(sent.clone()),
            "live updates and a reload keep the exact request with its marks"
        );
        assert_eq!(
            opinion_controller.recover(),
            Some(sent.clone()),
            "the recovery resends it unchanged"
        );
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(html.contains("Confirming opinion…</button>"), "{html}");
    assert!(!html.contains(OPINION_FORM), "{html}");
    dom.in_runtime(|| {
        let confirmed = opinion_controller
            .settle::<ClientOpinionResultWire>(Ok(opinion_result(1, Some(5))), CONFLICT_TEXT)
            .expect("confirmed");
        opinion_controller.report(true, opinion_text(&confirmed));
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(!html.contains("-recovery"), "{html}");
    assert!(!html.contains("client-opinion-error"), "{html}");
    assert!(html.contains("<p id=\"client-opinion-result\" role=\"status\" tabindex=\"-1\">Client opinion recorded as statement 1. It changed the existing context at Topic v5.</p>"), "{html}");
    assert!(
        html.contains("<summary>Record a client opinion</summary>"),
        "{html}"
    );
    dom.in_runtime(|| assert_eq!(opinion_controller.retry.read().request, None));
}

#[test]
fn only_a_reload_after_a_conflict_starts_a_new_opinion_command() {
    let mut dom = records_dom(relay(vec![]));
    let probe = probe(&mut dom);
    let opinion_controller = dom.in_runtime(|| *probe.opinion.peek()).expect("mounted");
    let first = dom.in_runtime(|| {
        let mut retry = opinion_controller.retry;
        let first = retry
            .write()
            .submit(0, |_| opinion_request("Weekly"))
            .expect("sent");
        assert_eq!(
            opinion_controller.settle::<ClientOpinionResultWire>(Err(offline()), CONFLICT_TEXT),
            None
        );
        let mut reload = probe.reload;
        reload += 1;
        first
    });
    settle_dom(&mut dom);
    dom.in_runtime(|| {
        assert_eq!(
            opinion_controller.retry.read().request,
            Some(first.clone()),
            "a reload keeps an unknown request"
        );
        assert_eq!(opinion_controller.recover(), Some(first.clone()));
        assert_eq!(
            opinion_controller.settle::<ClientOpinionResultWire>(
                Err(ServerFnError::new(crate::command::CONFLICT)),
                CONFLICT_TEXT
            ),
            None
        );
        let mut reload = probe.reload;
        reload += 1;
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(!html.contains("client-opinion-recovery"), "{html}");
    assert!(
        html.contains("<summary>Record a client opinion</summary>"),
        "{html}"
    );
    dom.in_runtime(|| {
        let mut retry = opinion_controller.retry;
        assert_eq!(
            retry.read().request,
            None,
            "the reload forgot the conflicted command"
        );
        let fresh = retry
            .write()
            .submit(0, |_| opinion_request("Weekly"))
            .expect("sent");
        assert_ne!(fresh.command_id, first.command_id);
    });
}

/// The later form's disclosure; the correction help names the form too.
const LATER_SUMMARY: &str = "<summary>Record what the client said later</summary>";

fn wording(version: u64, quote: &str) -> ClientWordingWire {
    ClientWordingWire {
        version,
        quote: quote.into(),
        speaker: "Ms. Han".into(),
        channel: ClientChannelWire::Meeting,
        source_time_micros: 0,
    }
}

fn correction(
    version: u64,
    previous: &str,
    context_topic_version: Option<u64>,
) -> ClientCorrectionWire {
    ClientCorrectionWire {
        version,
        reason: format!("Misheard v{}.", version - 1),
        corrected_by: "owner".into(),
        corrected_at_micros: 6_000_000,
        context_topic_version,
        previous: wording(version - 1, previous),
    }
}

/// Answer 1 corrected twice: the correction to v2 advanced the context,
/// the one to v3 did not.
fn corrected_answer() -> ClientAnswerWire {
    let mut said = answer(1);
    said.corrections = vec![
        correction(2, "Yes, folder one.", Some(5)),
        correction(3, "Yes, folder 1.", None),
    ];
    said
}

fn correction_request(version: u64, quote: &str) -> CorrectClientStatementWire {
    CorrectClientStatementWire {
        command_id: Uuid::nil(),
        topic_id: topic(),
        statement: 1,
        version,
        quote: quote.into(),
        speaker: "Ms. Han, client PM".into(),
        channel: ClientChannelWire::Email,
        source_time_micros: 86_400_000_000,
        reason: "Misheard.".into(),
    }
}

fn later_request(quote: &str) -> SupersedeClientStatementWire {
    SupersedeClientStatementWire {
        command_id: Uuid::nil(),
        topic_id: topic(),
        supersedes: 1,
        quote: quote.into(),
        speaker: "Ms. Han".into(),
        channel: ClientChannelWire::Call,
        source_time_micros: 0,
        changes: vec![],
    }
}

fn corrected_result(context_topic_version: Option<u64>) -> ClientCorrectionResultWire {
    ClientCorrectionResultWire {
        statement: 1,
        version: 2,
        cursor: "c".into(),
        context_topic_version,
    }
}

fn later_result(context_topic_version: Option<u64>) -> ClientSupersessionResultWire {
    ClientSupersessionResultWire {
        statement: 2,
        supersedes: 1,
        cursor: "c".into(),
        context_topic_version,
    }
}

#[test]
fn an_uncorrected_statement_keeps_its_records_and_ends_with_its_two_commands() {
    let html = render_statement(Statement::answer(&answer(1)));
    let id = "client-statement-1";
    assert_in_order(
            &html,
            &[
                &format!("<li id=\"{id}\" data-record-kind=\"client_answer\" data-context-change=\"unmarked\" data-statement-version=\"1\" data-statement-state=\"current\" class=\"rounded border border-rule p-3\">"),
                &format!("<p id=\"{id}-kind\">Client answer (client statement, verbatim)</p><blockquote id=\"{id}-quote\" class=\"whitespace-pre-wrap\">Yes, folder 1 too.\nAll of them.</blockquote>"),
                &format!("<p id=\"{id}-recorder\">Recorded by owner at Topic v4 · 1970-01-01 00:00:03 UTC</p><p id=\"{id}-context\">{NOT_MARKED}</p>"),
                &no_interpretation(1),
                "<details",
                "<summary>Correct this record</summary>",
                &format!("<p id=\"{id}-correct-help\">"),
                "Only the member who recorded it (owner) can correct it.",
                &format!("<form aria-label=\"Correct this record\" aria-describedby=\"{id}-correct-help\""),
                "Client",
                "Who said it (client side)",
                "Channel",
                "Said on (UTC date)",
                "Reason for the correction",
                "Correct record</button>",
                "</details>",
                "<details",
                "<summary>Record what the client said later</summary>",
                &format!("<p id=\"{id}-later-help\">Record what the client said later that differs from statement 1. It becomes a new client statement that supersedes statement 1; statement 1 stays visible as what the client said earlier. Any topic member can record it.</p>"),
                &format!("<form aria-label=\"Record what the client said later\" aria-describedby=\"{id}-later-help\""),
                &format!("<fieldset id=\"{id}-later-changes\""),
                &format!("<p id=\"{id}-later-changes-none\">{NO_CANDIDATES}</p>"),
                "Record later statement</button>",
                "</details></li></ul>",
            ],
        );
    // Nothing about corrections or supersession, and no reason field in
    // the later form.
    for absent in [
        "-corrected",
        "-corrections",
        "-superseded",
        "-supersedes",
        "-stale",
        "data-statement-state=\"superseded\"",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    assert_eq!(html.matches(REASON).count(), 1, "{html}");
    assert_quiet(&html);
    assert_eq!(
            correct_help("tracer_consultant"),
            "Correct a transcription error: what was written down differs from what the client said. Only the member who recorded it (tracer_consultant) can correct it. The earlier wording stays visible as a past version. If the client later said something different, use \"Record what the client said later\" instead."
        );
}

#[test]
fn the_correction_form_starts_from_the_current_wording() {
    let said = Statement::answer(&corrected_answer());
    let mut dom = statement_dom(said.clone(), ClientContextCandidatesWire::default());
    let probe = probe(&mut dom);
    let correct = dom.in_runtime(|| *probe.correct.peek()).expect("mounted");
    let baseline = dom.in_runtime(|| *probe.baseline.peek()).expect("mounted");
    dom.in_runtime(|| {
        assert_eq!(*baseline.read(), Some(said.wording()));
        assert_eq!(
            *correct.fields.read(),
            Fields::from([
                (QUOTE.into(), "Yes, folder 1 too.\nAll of them.".into()),
                (SPEAKER.into(), "Ms. Han, client PM".into()),
                (CHANNEL.into(), "email".into()),
                (SAID_ON.into(), "1970-01-02".into()),
            ])
        );
    });
    assert_eq!(said.version, 3);
    // The later form starts empty.
    let later = dom.in_runtime(|| *probe.later.peek()).expect("mounted");
    dom.in_runtime(|| assert!(later.fields.read().is_empty()));
}

#[test]
fn corrections_show_every_earlier_wording_in_version_order_with_its_reason_and_corrector() {
    let html = render_statement(Statement::answer(&corrected_answer()));
    let id = "client-statement-1";
    let impact = "/topics/00000000-0000-0000-0000-000000000007/impact";
    assert_in_order(
            &html,
            &[
                &format!("<li id=\"{id}\" data-record-kind=\"client_answer\" data-context-change=\"unmarked\" data-statement-version=\"3\" data-statement-state=\"current\""),
                &format!("<p id=\"{id}-kind\">Client answer (client statement, verbatim)</p><blockquote id=\"{id}-quote\" class=\"whitespace-pre-wrap\">Yes, folder 1 too.\nAll of them.</blockquote>"),
                &format!("<p id=\"{id}-source\">Said by Ms. Han, client PM · Email · said on 1970-01-02 UTC</p>"),
                &format!("<p id=\"{id}-recorder\">Recorded by owner at Topic v4 · 1970-01-01 00:00:03 UTC</p>"),
                &format!("<p id=\"{id}-corrected\" data-record-kind=\"corrected_client_statement\">Corrected record: wording v3 is current. Earlier wording is kept below.</p>"),
                &format!("<h4 id=\"{id}-corrections-heading\" class=\"mt-3 font-semibold\">Corrections</h4>"),
                &format!("<ol id=\"{id}-corrections\" class=\"mt-2 flex flex-col gap-2\">"),
                &format!("<li id=\"{id}-correction-2\" class=\"rounded border border-rule p-3\">"),
                &format!("<p id=\"{id}-correction-2-by\">Wording v2 replaced v1 · corrected by owner · 1970-01-01 00:00:06 UTC</p>"),
                &format!("<p id=\"{id}-correction-2-reason\" class=\"whitespace-pre-wrap\">Reason: Misheard v1.</p>"),
                "<p>Earlier wording (v1):</p>",
                &format!("<blockquote id=\"{id}-correction-2-previous-quote\" class=\"whitespace-pre-wrap\">Yes, folder one.</blockquote>"),
                &format!("<p id=\"{id}-correction-2-previous-source\">Said by Ms. Han · Meeting · said on 1970-01-01 UTC</p>"),
                &format!("<p id=\"{id}-correction-2-context\">This correction advanced the existing context at Topic v5.</p>"),
                &format!("<a id=\"{id}-correction-2-impact\" class=\"block underline\" href=\"{impact}#impact-change-v5\">Review the impact (S-09)</a></li>"),
                &format!("<li id=\"{id}-correction-3\""),
                &format!("<p id=\"{id}-correction-3-by\">Wording v3 replaced v2 · corrected by owner · 1970-01-01 00:00:06 UTC</p>"),
                &format!("<p id=\"{id}-correction-3-reason\" class=\"whitespace-pre-wrap\">Reason: Misheard v2.</p>"),
                "<p>Earlier wording (v2):</p>",
                &format!("<blockquote id=\"{id}-correction-3-previous-quote\" class=\"whitespace-pre-wrap\">Yes, folder 1.</blockquote>"),
                &format!("<p id=\"{id}-correction-3-previous-source\">Said by Ms. Han · Meeting · said on 1970-01-01 UTC</p></li></ol>"),
                // The marks and the interpretations follow, unchanged.
                &format!("<p id=\"{id}-context\">{NOT_MARKED}</p>"),
                &no_interpretation(1),
                "<summary>Correct this record</summary>",
            ],
        );
    // Only an advancing correction links to S-09.
    for absent in [
        "client-statement-1-correction-3-context",
        "client-statement-1-correction-3-impact",
        "<article",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

#[test]
fn a_superseded_statement_and_its_successor_link_to_each_other_and_only_the_current_one_takes_a_later_statement(
) {
    let mut earlier = answer(1);
    earlier.superseded_by = Some(3);
    let mut later = answer(3);
    later.quote = "No, only folder 1.".into();
    later.supersedes = Some(ClientSupersedesWire {
        statement: 1,
        context_topic_version: Some(6),
    });
    let html = render_question(question(1, vec![earlier, later]));
    assert_in_order(
            &html,
            &[
                "<ul id=\"client-question-1-answers\"",
                "<li id=\"client-statement-1\" data-record-kind=\"client_answer\" data-context-change=\"unmarked\" data-statement-version=\"1\" data-statement-state=\"superseded\"",
                "<p id=\"client-statement-1-kind\">Client answer (client statement, verbatim)</p>",
                "<p id=\"client-statement-1-superseded\" data-record-kind=\"superseded_client_statement\">Superseded: the client later said something different (statement 3). This record is kept as what the client said earlier.</p>",
                "<a id=\"client-statement-1-superseded-link\" class=\"block underline\" href=\"#client-statement-3\">Go to statement 3</a>",
                "<blockquote id=\"client-statement-1-quote\" class=\"whitespace-pre-wrap\">Yes, folder 1 too.\nAll of them.</blockquote>",
                // A superseded statement can still be corrected.
                "<p id=\"client-statement-1-correct-help\">",
                "<li id=\"client-statement-3\" data-record-kind=\"client_answer\" data-context-change=\"unmarked\" data-statement-version=\"1\" data-statement-state=\"current\"",
                "<p id=\"client-statement-3-kind\">Client answer (client statement, verbatim)</p>",
                "<p id=\"client-statement-3-supersedes\">Supersedes statement 1: the client later said this instead.</p>",
                "<a id=\"client-statement-3-supersedes-link\" class=\"block underline\" href=\"#client-statement-1\">Go to statement 1</a>",
                "<p id=\"client-statement-3-supersedes-context\">Recording it advanced the existing context at Topic v6.</p>",
                "<a id=\"client-statement-3-supersedes-impact\" class=\"block underline\" href=\"/topics/00000000-0000-0000-0000-000000000007/impact#impact-change-v6\">Review the impact (S-09)</a>",
                "<blockquote id=\"client-statement-3-quote\" class=\"whitespace-pre-wrap\">No, only folder 1.</blockquote>",
                "<p id=\"client-statement-3-correct-help\">",
                "<p id=\"client-statement-3-later-help\">",
                "</li></ul>",
            ],
        );
    // The superseded statement offers no later statement of its own.
    for absent in [
        "client-statement-1-later-help",
        "client-statement-1-supersedes",
        "client-statement-3-superseded",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    assert_eq!(
        html.matches("<summary>Record what the client said later</summary>")
            .count(),
        1
    );
    assert_eq!(
        html.matches("<summary>Correct this record</summary>")
            .count(),
        2
    );
    // A supersession that did not advance the context says nothing of S-09.
    let mut quiet = answer(3);
    quiet.supersedes = Some(ClientSupersedesWire {
        statement: 1,
        context_topic_version: None,
    });
    let html = render_statement(Statement::answer(&quiet));
    assert!(
        html.contains("<p id=\"client-statement-3-supersedes\">"),
        "{html}"
    );
    assert!(
        !html.contains("client-statement-3-supersedes-context"),
        "{html}"
    );
    assert_quiet(&html);
}

#[test]
fn an_interpretation_of_an_earlier_wording_says_so() {
    let mut said = corrected_answer();
    let mut stale = interpretation(10, "Uncertainty", "owner");
    stale.cited_version = Some(1);
    said.interpretations = vec![stale, interpretation(11, "Uncertainty", "observer")];
    let html = render_statement(Statement::answer(&said));
    let id = "client-statement-1-interpretation";
    assert_in_order(
            &html,
            &[
                &format!("<p id=\"{id}-1-by\">Uncertainty · Written by owner · claim v2</p>"),
                &format!("<p id=\"{id}-1-stale\">This interpretation cites wording v1; the statement is now at wording v3.</p>"),
                &format!("<a id=\"{id}-1-claim\""),
                &format!("<p id=\"{id}-2-by\">Uncertainty · Written by observer · claim v2</p>"),
                &format!("<a id=\"{id}-2-claim\""),
            ],
        );
    assert!(!html.contains(&format!("{id}-2-stale")), "{html}");
}

#[test]
fn correction_and_later_statement_results_say_what_was_recorded() {
    assert_eq!(
        corrected_text(&corrected_result(None)),
        "Statement 1 corrected to wording v2."
    );
    assert_eq!(
        corrected_text(&corrected_result(Some(5))),
        "Statement 1 corrected to wording v2. It advanced the existing context at Topic v5."
    );
    assert_eq!(
        later_text(&later_result(None)),
        "The client's later statement is recorded as statement 2; it supersedes statement 1."
    );
    assert_eq!(
            later_text(&later_result(Some(6))),
            "The client's later statement is recorded as statement 2; it supersedes statement 1. It advanced the existing context at Topic v6."
        );
    assert_eq!(
            CORRECT_RECOVERY,
            RecoveryWording {
                reason: "Correct record again to confirm sends your earlier request unchanged; it cannot record a second correction.",
                label: "Correct record again to confirm",
                busy: "Confirming correction…",
            }
        );
    assert_eq!(
            LATER_RECOVERY,
            RecoveryWording {
                reason: "Record later statement again to confirm sends your earlier request unchanged; it cannot record a second later statement.",
                label: "Record later statement again to confirm",
                busy: "Confirming later statement…",
            }
        );
}

#[test]
fn a_correction_uses_the_server_wording_and_refuses_the_wording_it_started_from() {
    let current = ClientWordingWire {
        version: 2,
        quote: "Yes, folder 1.".into(),
        speaker: "Ms. Han".into(),
        channel: ClientChannelWire::Email,
        source_time_micros: 86_400_000_000,
    };
    let start = wording_fields(&current);
    assert_eq!(
        start,
        Fields::from([
            (QUOTE.into(), "Yes, folder 1.".into()),
            (SPEAKER.into(), "Ms. Han".into()),
            (CHANNEL.into(), "email".into()),
            (SAID_ON.into(), "1970-01-02".into()),
        ])
    );
    let with = |edits: &[(&str, &str)]| {
        let mut fields = start.clone();
        for (name, value) in edits {
            fields.insert((*name).into(), (*value).into());
        }
        validate_correction(&fields, &current)
    };
    let refused = |name: &str, text: &str| -> Result<CorrectionInput, CorrectionRefusal> {
        Err(CorrectionRefusal::Fields(Fields::from([(
            name.to_owned(),
            text.to_owned(),
        )])))
    };
    // The same wording is nothing to correct, whatever the reason.
    assert_eq!(with(&[(REASON, "Typo")]), Err(CorrectionRefusal::Unchanged));
    assert_eq!(
        with(&[(QUOTE, "  Yes, folder 1. "), (REASON, "Typo")]),
        Err(CorrectionRefusal::Unchanged)
    );
    assert_eq!(
        NOTHING_TO_CORRECT,
        "Nothing to correct: change the client's words, who said it, the channel or the date."
    );
    // The reason: required, controls rejected in the original, at most
    // 1000 characters, in the server's wording.
    let changed = (QUOTE, "Yes, folder 2.");
    assert_eq!(
        with(&[]),
        refused(REASON, "Give the reason for the correction.")
    );
    assert_eq!(
        with(&[changed, (REASON, "  ")]),
        refused(REASON, "Give the reason for the correction.")
    );
    assert_eq!(
        with(&[changed, (REASON, "Typo\u{85}")]),
        refused(REASON, "Remove control characters from the reason.")
    );
    let long = "r".repeat(1001);
    assert_eq!(
        with(&[changed, (REASON, long.as_str())]),
        refused(REASON, "Keep the reason to 1000 characters or fewer.")
    );
    assert!(with(&[changed, (REASON, &long[1..])]).is_ok());
    // The wording: the answer form's checks.
    assert_eq!(
        with(&[(QUOTE, "\u{85}Yes, folder 2."), (REASON, "Typo")]),
        refused(QUOTE, "Remove control characters from the client's words.")
    );
    assert_eq!(
        with(&[(SPEAKER, "\u{7}Ms. Han"), (REASON, "Typo")]),
        refused(
            SPEAKER,
            "Remove control characters and line breaks from who said it."
        )
    );
    assert_eq!(
        with(&[(SAID_ON, "1970-1-2"), (REASON, "Typo")]),
        refused(SAID_ON, DATE_FORMAT)
    );
    // Any change of the wording is a correction, trimmed as the server
    // trims it.
    assert_eq!(
        with(&[(QUOTE, " Yes, folder 2.\n"), (REASON, " Misheard.\n")]),
        Ok(CorrectionInput {
            quote: "Yes, folder 2.".into(),
            speaker: "Ms. Han".into(),
            channel: ClientChannelWire::Email,
            source_time_micros: 86_400_000_000,
            reason: "Misheard.".into(),
        })
    );
    for edit in [
        (SPEAKER, "Mr. Lee"),
        (CHANNEL, "call"),
        (SAID_ON, "1970-01-03"),
    ] {
        assert!(with(&[edit, (REASON, "Misheard.")]).is_ok(), "{edit:?}");
    }
}

#[test]
fn a_correction_draft_keeps_the_wording_it_started_from_and_a_clean_one_follows_live_updates() {
    let v1 = Statement::answer(&answer(1));
    let mut dom = statement_dom(v1.clone(), ClientContextCandidatesWire::default());
    let probe = probe(&mut dom);
    let correct = dom.in_runtime(|| *probe.correct.peek()).expect("mounted");
    let baseline = dom.in_runtime(|| *probe.baseline.peek()).expect("mounted");
    let corrected = |version: u64, quote: &str| {
        let mut said = answer(1);
        said.quote = quote.into();
        said.corrections = (2..=version)
            .map(|v| correction(v, &format!("Wording {}", v - 1), None))
            .collect();
        Statement::answer(&said)
    };
    // A clean form follows a live correction.
    let v2 = corrected(2, "Yes, folder 2.");
    dom.in_runtime(|| {
        let mut live = probe.live_statement;
        live.set(Some(v2.clone()));
    });
    settle_dom(&mut dom);
    dom.in_runtime(|| {
        assert_eq!(*baseline.read(), Some(v2.wording()));
        assert_eq!(*correct.fields.read(), wording_fields(&v2.wording()));
    });
    // An edited draft keeps the wording it started from through a live
    // correction and a reload.
    dom.in_runtime(|| {
        let mut fields = correct.fields;
        fields.write().insert(QUOTE.into(), "Yes, folder 3.".into());
        fields.write().insert(REASON.into(), "Misheard.".into());
        let mut live = probe.live_statement;
        live.set(Some(corrected(3, "Yes, folder 2b.")));
        let mut reload = probe.reload;
        reload += 1;
    });
    settle_dom(&mut dom);
    dom.in_runtime(|| {
        assert_eq!(*baseline.read(), Some(v2.wording()));
        assert_eq!(text(&correct.fields.read(), QUOTE), "Yes, folder 3.");
        // Its request carries the version it started from, which the
        // server refuses as a conflict.
        let drafted = baseline.read().clone().expect("drafted");
        let input = validate_correction(&correct.fields.read(), &drafted).expect("changed");
        let mut retry = correct.retry;
        let request = retry
            .write()
            .submit(drafted.version, |version| CorrectClientStatementWire {
                version,
                quote: input.quote,
                reason: input.reason,
                ..correction_request(0, "")
            })
            .expect("sent");
        assert_eq!(request.version, 2);
        assert_eq!(request.quote, "Yes, folder 3.");
        assert_eq!(
            settle_correction(
                correct,
                baseline,
                Err(ServerFnError::new(crate::command::CONFLICT))
            ),
            None
        );
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(
        html.contains(&format!(
            "<p id=\"client-statement-1-correct-error\" role=\"alert\">{CONFLICT_TEXT}</p>"
        )),
        "{html}"
    );
    // Until the reload the conflicted draft stays as typed.
    dom.in_runtime(|| assert_eq!(text(&correct.fields.read(), QUOTE), "Yes, folder 3."));
    dom.in_runtime(|| {
        let mut reload = probe.reload;
        reload += 1;
    });
    settle_dom(&mut dom);
    // The reload forgets the conflicted command and starts over from the
    // wording on screen.
    let v3 = corrected(3, "Yes, folder 2b.");
    dom.in_runtime(|| {
        assert_eq!(correct.retry.read().request, None);
        assert_eq!(*baseline.read(), Some(v3.wording()));
        assert_eq!(*correct.fields.read(), wording_fields(&v3.wording()));
    });
    assert_eq!(v1.version, 1);
}

#[test]
fn an_unknown_correction_keeps_only_its_recovery_through_supersession_and_a_reload() {
    let mut dom = statement_dom(
        Statement::answer(&answer(1)),
        ClientContextCandidatesWire::default(),
    );
    let probe = probe(&mut dom);
    let correct = dom.in_runtime(|| *probe.correct.peek()).expect("mounted");
    let baseline = dom.in_runtime(|| *probe.baseline.peek()).expect("mounted");
    let sent = dom.in_runtime(|| {
        let mut retry = correct.retry;
        let sent = retry.write().submit(1, |version| {
            correction_request(version, "Yes, folder 2 too.")
        });
        correct.sending();
        assert_eq!(settle_correction(correct, baseline, Err(offline())), None);
        // While the outcome is unknown the form cannot send another request.
        assert_eq!(
            retry
                .write()
                .submit(1, |version| correction_request(version, "Other")),
            None
        );
        // It was committed and the client later said something else: a
        // live re-read shows the statement corrected and superseded, then
        // the viewer reloads.
        let mut said = answer(1);
        said.quote = "Yes, folder 2 too.".into();
        said.corrections = vec![correction(2, "Yes, folder 1 too.\nAll of them.", Some(5))];
        said.superseded_by = Some(2);
        let mut live = probe.live_statement;
        live.set(Some(Statement::answer(&said)));
        let mut reload = probe.reload;
        reload += 1;
        sent
    });
    let sent = sent.expect("sent");
    assert_eq!(sent.version, 1);
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    let id = "client-statement-1";
    assert_in_order(
        &html,
        &[
            "data-statement-version=\"2\" data-statement-state=\"superseded\"",
            &format!(
                "<p id=\"{id}-correct-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"
            ),
            &format!(
                "<p id=\"{id}-correct-recovery-reason\">{}</p>",
                CORRECT_RECOVERY.reason
            ),
            &format!("<button id=\"{id}-correct-recovery\" type=\"button\""),
            &format!("aria-describedby=\"{id}-correct-recovery-reason\""),
            "Correct record again to confirm</button>",
            "</li></ul>",
        ],
    );
    // Only the recovery: the correction form is hidden meanwhile, and the
    // superseded statement takes no later statement.
    for absent in [
        "client-statement-1-correct-help",
        CORRECT_FORM,
        "client-statement-1-later-help",
        LATER_SUMMARY,
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    dom.in_runtime(|| {
        assert_eq!(
            correct.retry.read().request,
            Some(sent.clone()),
            "a live update and a reload keep the exact request"
        );
        assert_eq!(
            *baseline.read(),
            Some(Statement::answer(&answer(1)).wording()),
            "and the wording it started from"
        );
        assert_eq!(
            correct.recover(),
            Some(sent.clone()),
            "the recovery resends it unchanged"
        );
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(html.contains("Confirming correction…</button>"), "{html}");
    dom.in_runtime(|| {
        let confirmed =
            settle_correction(correct, baseline, Ok(corrected_result(Some(5)))).expect("confirmed");
        correct.report(true, corrected_text(&confirmed));
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(!html.contains("-recovery"), "{html}");
    assert!(!html.contains("client-statement-1-correct-error"), "{html}");
    assert!(html.contains("<p id=\"client-statement-1-correct-result\" role=\"status\" tabindex=\"-1\">Statement 1 corrected to wording v2. It advanced the existing context at Topic v5.</p>"), "{html}");
    assert!(
        html.contains("<summary>Correct this record</summary>"),
        "{html}"
    );
    assert!(!html.contains(LATER_SUMMARY), "{html}");
    dom.in_runtime(|| {
        assert_eq!(correct.retry.read().request, None);
        // The next draft starts from the corrected wording.
        assert_eq!(text(&correct.fields.read(), QUOTE), "Yes, folder 2 too.");
        assert_eq!(
            baseline.read().as_ref().map(|drafted| drafted.version),
            Some(2)
        );
    });
}

#[test]
fn an_unknown_later_statement_keeps_its_recovery_after_the_statement_is_superseded() {
    let mut dom = statement_dom(
        Statement::answer(&answer(1)),
        ClientContextCandidatesWire::default(),
    );
    let probe = probe(&mut dom);
    let later = dom.in_runtime(|| *probe.later.peek()).expect("mounted");
    let sent = dom.in_runtime(|| {
        let mut retry = later.retry;
        let sent = retry
            .write()
            .submit(0, |_| later_request("No, only folder 1."));
        later.sending();
        assert_eq!(
            later.settle::<ClientSupersessionResultWire>(Err(offline()), CONFLICT_TEXT),
            None
        );
        assert_eq!(retry.write().submit(0, |_| later_request("Other")), None);
        // It was committed: the statement is now superseded.
        let mut said = answer(1);
        said.superseded_by = Some(2);
        let mut live = probe.live_statement;
        live.set(Some(Statement::answer(&said)));
        let mut reload = probe.reload;
        reload += 1;
        sent
    });
    let sent = sent.expect("sent");
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    let id = "client-statement-1";
    assert_in_order(
        &html,
        &[
            &format!("<p id=\"{id}-superseded\""),
            // The correction form is independent and stays.
            "<summary>Correct this record</summary>",
            &format!("<p id=\"{id}-later-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"),
            &format!(
                "<p id=\"{id}-later-recovery-reason\">{}</p>",
                LATER_RECOVERY.reason
            ),
            &format!("<button id=\"{id}-later-recovery\" type=\"button\""),
            "Record later statement again to confirm</button>",
            "</li></ul>",
        ],
    );
    assert!(!html.contains(LATER_SUMMARY), "{html}");
    dom.in_runtime(|| {
        assert_eq!(later.retry.read().request, Some(sent.clone()));
        assert_eq!(later.recover(), Some(sent.clone()));
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(
        html.contains("Confirming later statement…</button>"),
        "{html}"
    );
    dom.in_runtime(|| {
        let confirmed = later
            .settle::<ClientSupersessionResultWire>(Ok(later_result(None)), CONFLICT_TEXT)
            .expect("confirmed");
        later.report(true, later_text(&confirmed));
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(!html.contains("-recovery"), "{html}");
    assert!(
            html.contains(&format!(
                "<p id=\"client-statement-1-later-result\" role=\"status\" tabindex=\"-1\">{}</p>",
                esc("The client's later statement is recorded as statement 2; it supersedes statement 1.")
            )),
            "{html}"
        );
    // The result stays although the statement takes no later statement now.
    assert!(!html.contains(LATER_SUMMARY), "{html}");
}

#[test]
fn only_a_reload_after_a_conflict_starts_new_correction_and_later_statement_commands() {
    let mut dom = statement_dom(
        Statement::answer(&answer(1)),
        ClientContextCandidatesWire::default(),
    );
    let probe = probe(&mut dom);
    let correct = dom.in_runtime(|| *probe.correct.peek()).expect("mounted");
    let later = dom.in_runtime(|| *probe.later.peek()).expect("mounted");
    let (first_correction, first_later) = dom.in_runtime(|| {
        let mut retry = correct.retry;
        let first_correction = retry
            .write()
            .submit(1, |version| correction_request(version, "Yes"))
            .expect("sent");
        assert_eq!(
            correct.settle::<ClientCorrectionResultWire>(Err(offline()), CONFLICT_TEXT),
            None
        );
        let mut retry = later.retry;
        let first_later = retry
            .write()
            .submit(0, |_| later_request("No"))
            .expect("sent");
        assert_eq!(
            later.settle::<ClientSupersessionResultWire>(Err(offline()), CONFLICT_TEXT),
            None
        );
        let mut reload = probe.reload;
        reload += 1;
        (first_correction, first_later)
    });
    settle_dom(&mut dom);
    dom.in_runtime(|| {
        assert_eq!(
            correct.retry.read().request,
            Some(first_correction.clone()),
            "a reload keeps an unknown correction"
        );
        assert_eq!(
            later.retry.read().request,
            Some(first_later.clone()),
            "a reload keeps an unknown later statement"
        );
        assert_eq!(correct.recover(), Some(first_correction.clone()));
        assert_eq!(later.recover(), Some(first_later.clone()));
        assert_eq!(
            correct.settle::<ClientCorrectionResultWire>(
                Err(ServerFnError::new(crate::command::CONFLICT)),
                CONFLICT_TEXT
            ),
            None
        );
        assert_eq!(
            later.settle::<ClientSupersessionResultWire>(
                Err(ServerFnError::new(crate::command::CONFLICT)),
                CONFLICT_TEXT
            ),
            None
        );
        let mut reload = probe.reload;
        reload += 1;
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(!html.contains("-recovery"), "{html}");
    assert!(
        html.contains("<summary>Correct this record</summary>"),
        "{html}"
    );
    assert!(
        html.contains("<summary>Record what the client said later</summary>"),
        "{html}"
    );
    dom.in_runtime(|| {
        let mut retry = correct.retry;
        assert_eq!(
            retry.read().request,
            None,
            "the reload forgot the conflicted correction"
        );
        let fresh = retry
            .write()
            .submit(1, |version| correction_request(version, "Yes"))
            .expect("sent");
        assert_ne!(fresh.command_id, first_correction.command_id);
        let mut retry = later.retry;
        assert_eq!(
            retry.read().request,
            None,
            "the reload forgot the conflicted later statement"
        );
        let fresh = retry
            .write()
            .submit(0, |_| later_request("No"))
            .expect("sent");
        assert_ne!(fresh.command_id, first_later.command_id);
    });
}

#[test]
fn an_opinion_takes_the_same_commands_and_a_later_opinion() {
    let mut said = opinion(2);
    said.corrections = vec![correction(2, "Opinion 2: weekly is fine.", None)];
    let html = render_statement(Statement::opinion(&said));
    assert_in_order(
            &html,
            &[
                "<li id=\"client-statement-2\" data-record-kind=\"client_opinion\" data-context-change=\"unmarked\" data-statement-version=\"2\" data-statement-state=\"current\"",
                "<p id=\"client-statement-2-kind\">Client opinion (client statement, verbatim)</p>",
                "<p id=\"client-statement-2-corrected\"",
                "<p id=\"client-statement-2-correct-help\">",
                "Only the member who recorded it (consultant) can correct it.",
                "<p id=\"client-statement-2-later-help\">Record what the client said later that differs from statement 2.",
            ],
        );
}

// ── Relays, no responses and the unconfirmed-by-client stage ──────────

const DAY: i64 = 86_400_000_000;

fn relayed_record(relay: u64, day: i64, relayer: &str) -> ClientQuestionRelayWire {
    ClientQuestionRelayWire {
        relay,
        channel: ClientChannelWire::Email,
        relayed_on_micros: day * DAY,
        relayer: relayer.into(),
        topic_version: 4,
        recorded_at_micros: 6_000_000,
    }
}

fn no_response_record(
    no_response: u64,
    relay: u64,
    day: i64,
    recorder: &str,
) -> ClientNoResponseWire {
    ClientNoResponseWire {
        no_response,
        relay,
        checked_on_micros: day * DAY,
        reason: format!("No reply to relay {relay}.\nChased once by email."),
        recorder: recorder.into(),
        topic_version: 4,
        recorded_at_micros: 7_000_000,
    }
}

/// Question `n` with these records and the status the server derives
/// from them alone.
fn staged_question(
    n: u64,
    relays: Vec<ClientQuestionRelayWire>,
    no_responses: Vec<ClientNoResponseWire>,
    answers: Vec<ClientAnswerWire>,
) -> ClientQuestionWire {
    let latest = relays.last().map(|relayed| relayed.relay);
    let status = if !answers.is_empty() {
        ClientQuestionStatusWire::AnswerRecorded
    } else if latest.is_none() {
        ClientQuestionStatusWire::NoAnswerRecorded
    } else if no_responses
        .iter()
        .any(|recorded| Some(recorded.relay) == latest)
    {
        ClientQuestionStatusWire::NoResponseRecorded
    } else {
        ClientQuestionStatusWire::Relayed
    };
    let mut question = question(n, answers);
    question.status = status;
    question.relays = relays;
    question.no_responses = no_responses;
    question
}

fn relay_request(question: u64) -> RecordClientQuestionRelayedWire {
    RecordClientQuestionRelayedWire {
        command_id: Uuid::nil(),
        topic_id: topic(),
        question,
        channel: ClientChannelWire::Email,
        relayed_on_micros: DAY,
    }
}

fn no_response_request(relay: u64) -> RecordClientNoResponseWire {
    RecordClientNoResponseWire {
        command_id: Uuid::nil(),
        topic_id: topic(),
        question: 1,
        relay,
        checked_on_micros: 2 * DAY,
        reason: "No reply after two emails.".into(),
    }
}

fn relayed_result(question: u64, relay: u64) -> ClientQuestionRelayedResultWire {
    ClientQuestionRelayedResultWire {
        question,
        relay,
        cursor: "c".into(),
    }
}

fn no_response_result(question: u64, no_response: u64) -> ClientNoResponseResultWire {
    ClientNoResponseResultWire {
        question,
        no_response,
        cursor: "c".into(),
    }
}

/// The question's own item, up to the end of its list.
fn question_item(html: &str, n: u64) -> &str {
    let start = html
        .find(&format!("<li id=\"client-question-{n}\""))
        .unwrap_or_else(|| panic!("question {n}: {html}"));
    let rest = &html[start..];
    &rest[..rest.find("</li></ol>").expect("the question list ends") + "</li>".len()]
}

fn unconfirmed_lines(n: u64, stage: &str) -> String {
    format!("<p id=\"client-question-{n}-status\" data-record-kind=\"no_answer_recorded\">No client answer recorded</p><p id=\"client-question-{n}-unconfirmed\" data-record-kind=\"client_unconfirmed\">Unconfirmed by client</p><p id=\"client-question-{n}-stage\">{stage}</p>")
}

#[test]
fn the_questions_section_says_only_a_recorded_client_answer_confirms_a_question() {
    let html = render_records(relay(vec![]));
    assert!(
            html.contains(&format!("<h2 id=\"client-questions-heading\" class=\"text-doc-h3\">Client questions and answers</h2><p id=\"client-questions-unconfirmed-help\">{UNCONFIRMED_HELP}</p>")),
            "{html}"
        );
    assert_eq!(
            UNCONFIRMED_HELP,
            "A question stays unconfirmed by client until a client answer is recorded for it. Relaying it, a recorded no response, time passing, team agreement and officialization never confirm it."
        );
    assert_quiet(&html);
}

#[test]
fn each_stage_shows_its_status_and_stage_lines_and_an_answered_question_shows_neither() {
    let kept = render_question(staged_question(1, vec![], vec![], vec![]));
    let relayed = render_question(staged_question(
        1,
        vec![relayed_record(1, 1, "owner")],
        vec![],
        vec![],
    ));
    let no_response = render_question(staged_question(
        1,
        vec![relayed_record(1, 1, "owner")],
        vec![no_response_record(1, 1, 2, "observer")],
        vec![],
    ));
    let late_answer = render_question(staged_question(
        1,
        vec![relayed_record(1, 1, "owner")],
        vec![no_response_record(1, 1, 2, "observer")],
        vec![answer(1)],
    ));
    for (html, status, stage) in [
        (&kept, "no_answer_recorded", STAGE_KEPT),
        (&relayed, "relayed", STAGE_RELAYED),
        (&no_response, "no_response_recorded", STAGE_NO_RESPONSE),
    ] {
        assert_in_order(
            html,
            &[
                &format!("<li id=\"client-question-1\" data-question-status=\"{status}\""),
                "<p id=\"client-question-1-by\">",
                &unconfirmed_lines(1, stage),
                // The relay form is always offered, the answer form last.
                "<summary>Record that question 1 was relayed to the client</summary>",
                &format!("<summary>{}</summary>", esc(&answer_form(1))),
                "</details></li>",
            ],
        );
        assert_quiet(html);
    }
    assert_eq!(STAGE_KEPT, "Not relayed to the client yet.");
    assert_eq!(
        STAGE_RELAYED,
        "Relayed to the client; no client answer recorded yet."
    );
    assert_eq!(
            STAGE_NO_RESPONSE,
            "No response recorded for the latest relay. A recorded no response is not an answer, an agreement or an acceptance."
        );
    assert_eq!(UNCONFIRMED, "Unconfirmed by client");
    for absent in ["client-question-1-relays", "client-question-1-no-responses"] {
        assert!(!kept.contains(absent), "{absent}: {kept}");
    }
    // The no-response form only at the relayed stage.
    let no_response_form =
        "<summary>Record that the client did not respond to question 1</summary>";
    assert!(relayed.contains(no_response_form), "{relayed}");
    for html in [&kept, &no_response, &late_answer] {
        assert!(!html.contains(no_response_form), "{html}");
    }
    // A client answer recorded after a no response: answered, no
    // unconfirmed or stage line, the relay and no-response records kept.
    assert_in_order(
        &late_answer,
        &[
            "<li id=\"client-question-1\" data-question-status=\"answer_recorded\"",
            "<li id=\"client-question-relay-1\" data-record-kind=\"question_relayed\"",
            "<li id=\"client-question-no-response-1\" data-record-kind=\"no_response_recorded\"",
            &format!("<p id=\"client-question-no-response-1-kind\">{NO_RESPONSE_KIND}</p>"),
            "<ul id=\"client-question-1-answers\"",
            "<li id=\"client-statement-1\" data-record-kind=\"client_answer\"",
            "<summary>Record that question 1 was relayed to the client</summary>",
        ],
    );
    for absent in [
        "client-question-1-status",
        "client-question-1-unconfirmed",
        "client-question-1-stage",
        "client_unconfirmed",
        UNCONFIRMED,
    ] {
        assert!(!late_answer.contains(absent), "{absent}: {late_answer}");
    }
    assert_quiet(&late_answer);
    // No word for a confirmed, accepted or agreed question exists.
    for html in [&kept, &relayed, &no_response, &late_answer] {
        for absent in [
            "Confirmed by client",
            "confirmed by the client",
            "accepted",
            "overdue",
            " ago",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
    }
}

#[test]
fn relay_and_no_response_records_come_before_the_answers_and_the_new_forms_before_the_answer_form()
{
    let html = render_question(staged_question(
        1,
        vec![
            relayed_record(1, 1, "owner"),
            relayed_record(3, 4, "a former member"),
        ],
        vec![no_response_record(2, 1, 3, "observer")],
        vec![],
    ));
    let id = "client-question-1";
    assert_in_order(
            &html,
            &[
                &format!("<li id=\"{id}\" data-question-status=\"relayed\""),
                &format!("<p id=\"{id}-by\">"),
                &format!("<ul id=\"{id}-relays\" class=\"mt-3 flex flex-col gap-2\">"),
                "<li id=\"client-question-relay-1\" data-record-kind=\"question_relayed\" class=\"rounded border border-rule p-3\">",
                "<p id=\"client-question-relay-1-kind\">Relayed to the client (recorded by the team)</p>",
                "<p id=\"client-question-relay-1-source\">Relay 1: relayed by owner · Email · relayed on 1970-01-02 UTC</p>",
                "<p id=\"client-question-relay-1-recorded\">Recorded at Topic v4 · 1970-01-01 00:00:06 UTC</p></li>",
                // Relays in recording order, as read.
                "<li id=\"client-question-relay-3\" data-record-kind=\"question_relayed\"",
                "<p id=\"client-question-relay-3-source\">Relay 3: relayed by a former member · Email · relayed on 1970-01-05 UTC</p>",
                "</li></ul>",
                &format!("<ul id=\"{id}-no-responses\" class=\"mt-3 flex flex-col gap-2\">"),
                "<li id=\"client-question-no-response-2\" data-record-kind=\"no_response_recorded\" class=\"rounded border border-rule p-3\">",
                "<p id=\"client-question-no-response-2-kind\">No response recorded (not an answer, agreement or acceptance)</p>",
                "<p id=\"client-question-no-response-2-reason\" class=\"whitespace-pre-wrap\">No reply to relay 1.\nChased once by email.</p>",
                "<p id=\"client-question-no-response-2-source\">Checked on 1970-01-04 UTC for relay 1 · recorded by observer at Topic v4 · 1970-01-01 00:00:07 UTC</p></li></ul>",
                &unconfirmed_lines(1, STAGE_RELAYED),
                // The relay form.
                "<details class=\"mt-4 rounded border border-rule p-4\"><summary>Record that question 1 was relayed to the client</summary>",
                &format!("<p id=\"{id}-relay-help\">{RELAY_HELP}</p>"),
                &format!("<form aria-label=\"Record that question 1 was relayed to the client\" aria-describedby=\"{id}-relay-help\""),
                "Channel<select",
                "Choose explicitly</option>",
                "Other channel</option>",
                "Relayed on (UTC date)<input",
                "<button type=\"submit\"",
                "Record relay</button>",
                "</details>",
                // The no-response form, for the latest relay on screen.
                "<details class=\"mt-4 rounded border border-rule p-4\"><summary>Record that the client did not respond to question 1</summary>",
                &format!("<p id=\"{id}-no-response-help\">{}</p>", esc(&no_response_help(3))),
                &format!("<form aria-label=\"Record that the client did not respond to question 1\" aria-describedby=\"{id}-no-response-help\""),
                "Reason for recording no response<textarea",
                "Checked on (UTC date)<input",
                "<button type=\"submit\"",
                "Record no response</button>",
                "</details>",
                // The answer form stays last.
                &format!("<summary>{}</summary>", esc(&answer_form(1))),
                "Record answer</button>",
                "</details></li>",
            ],
        );
    assert_quiet(&html);
    assert_eq!(
            RELAY_HELP,
            "Record only that a topic member passed this question to the client, how and on which day. Nothing is sent from here. Relaying is not an answer: the question stays unconfirmed by client until a client answer is recorded. Your handle is shown as the member who relayed it."
        );
    assert_eq!(
            no_response_help(3),
            "Record only that the client has not responded to the latest relay of this question (relay 3). Nothing records this on its own: no deadline or elapsed time does. A recorded no response is not an answer, an agreement or an acceptance, and a later client answer can still be recorded. Your handle is shown as the recorder, and the record is visible to every topic member."
        );
    assert_eq!(RELAYED_KIND, "Relayed to the client (recorded by the team)");
    assert_eq!(
        NO_RESPONSE_KIND,
        "No response recorded (not an answer, agreement or acceptance)"
    );
    for (channel, text) in [
        (ClientChannelWire::Meeting, "Meeting"),
        (ClientChannelWire::Call, "Phone or video call"),
        (ClientChannelWire::Email, "Email"),
        (ClientChannelWire::Message, "Chat or message"),
        (ClientChannelWire::Other, "Other channel"),
    ] {
        let mut relayed = relayed_record(1, 1, "owner");
        relayed.channel = channel;
        let html = render_question(staged_question(1, vec![relayed], vec![], vec![]));
        assert!(
            html.contains(&format!(
                "Relay 1: relayed by owner · {text} · relayed on 1970-01-02 UTC</p>"
            )),
            "{text}: {html}"
        );
    }
}

#[test]
fn a_question_renders_the_same_whatever_the_read_time() {
    let questions = vec![
        staged_question(3, vec![], vec![], vec![]),
        staged_question(2, vec![relayed_record(1, -400, "owner")], vec![], vec![]),
        staged_question(
            1,
            vec![relayed_record(2, 1, "consultant")],
            vec![no_response_record(1, 2, 2, "observer")],
            vec![],
        ),
    ];
    let list = |read_at_micros: i64| {
        let mut data = relay(questions.clone());
        data.read_at_micros = read_at_micros;
        let html = render_records(data);
        let start = html
            .find("<ol id=\"client-questions-list\"")
            .expect("the questions are listed");
        let end = start + html[start..].find("</ol>").expect("the list ends");
        html[start..end].to_owned()
    };
    let now = list(5_000_000);
    assert_eq!(list(5_000_000 + 400 * DAY), now);
    assert_eq!(list(5_000_000 + 3_650 * DAY), now);
    // The 400-day-old relay is still only relayed and unconfirmed.
    assert_in_order(
        &now,
        &[
            "<li id=\"client-question-2\" data-question-status=\"relayed\"",
            "relayed on 1968-11-27 UTC</p>",
            &unconfirmed_lines(2, STAGE_RELAYED),
        ],
    );
}

#[test]
fn relay_and_no_response_results_say_what_was_recorded_and_failures_follow_the_shared_rules() {
    assert_eq!(
        relayed_text(&relayed_result(2, 1)),
        "Relay 1 recorded for question 2."
    );
    assert_eq!(
            no_response_text(&no_response_result(1, 1), 2),
            "No response recorded for question 1 after relay 2. It is not an answer, an agreement or an acceptance."
        );
    for message in [
            "Record that this question was relayed to the client before recording no response.",
            "A client answer to this question is already recorded; record no response only for an unanswered question.",
            "No response is already recorded for the latest relay of this question. Record a new relay first.",
            "There is no such relay of this question.",
            "The date you checked for a response cannot be earlier than the date of the latest relay.",
            "The date the question was relayed cannot be later than today.",
            "The date you checked for a response cannot be later than today.",
        ] {
            assert_eq!(
                failure_text(&failure(&ServerFnError::new(message)), CONFLICT_TEXT).as_deref(),
                Some(message),
                "{message}"
            );
        }
    assert_eq!(
            RELAY_RECOVERY,
            RecoveryWording {
                reason: "Record relay again to confirm sends your earlier request unchanged; it cannot record a second relay.",
                label: "Record relay again to confirm",
                busy: "Confirming relay…",
            }
        );
    assert_eq!(
            NO_RESPONSE_RECOVERY,
            RecoveryWording {
                reason: "Record no response again to confirm sends your earlier request unchanged; it cannot record a second no response.",
                label: "Record no response again to confirm",
                busy: "Confirming no response…",
            }
        );
}

#[test]
fn relay_and_no_response_result_lines_come_before_the_answer_form_and_only_after_an_action() {
    let mut dom = question_dom(staged_question(
        1,
        vec![relayed_record(1, 1, "owner")],
        vec![],
        vec![],
    ));
    let probe = probe(&mut dom);
    let relay = dom.in_runtime(|| *probe.relay.peek()).expect("mounted");
    let no_response = dom
        .in_runtime(|| *probe.no_response.peek())
        .expect("mounted");
    assert_quiet(&dioxus_ssr::render(&dom));
    dom.in_runtime(|| relay.report(true, relayed_text(&relayed_result(1, 1))));
    dom.in_runtime(|| {
        no_response.sending();
        let rejected = "There is no such relay of this question.";
        assert_eq!(
            no_response.settle::<ClientNoResponseResultWire>(
                Err(ServerFnError::new(rejected)),
                CONFLICT_TEXT
            ),
            None
        );
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert_in_order(
            &html,
            &[
                "Record no response</button>",
                "<p id=\"client-question-1-relay-result\" role=\"status\" tabindex=\"-1\">Relay 1 recorded for question 1.</p>",
                "<p id=\"client-question-1-no-response-error\" role=\"alert\">There is no such relay of this question.</p>",
                &format!("<summary>{}</summary>", esc(&answer_form(1))),
                "</details></li>",
            ],
        );
    assert!(
        !html.contains("-recovery"),
        "a rejection has no recovery: {html}"
    );
}

#[test]
fn an_unknown_relay_hides_every_form_of_its_question_through_a_live_update_and_a_reload() {
    let mut dom = question_dom(question(1, vec![]));
    let probe = probe(&mut dom);
    let relay = dom.in_runtime(|| *probe.relay.peek()).expect("mounted");
    let sent = dom.in_runtime(|| {
        let mut retry = relay.retry;
        let sent = retry.write().submit(0, |_| relay_request(1));
        relay.sending();
        assert_eq!(
            relay.settle::<ClientQuestionRelayedResultWire>(Err(offline()), CONFLICT_TEXT),
            None
        );
        // The lost request was committed: a live re-read shows the relay
        // and the relayed stage, then the viewer reloads.
        let mut live = probe.live;
        live.set(Some(staged_question(
            1,
            vec![relayed_record(1, 1, "owner")],
            vec![],
            vec![],
        )));
        let mut reload = probe.reload;
        reload += 1;
        sent
    });
    let sent = sent.expect("sent");
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    let item = question_item(&html, 1);
    assert_in_order(
            item,
            &[
                "<li id=\"client-question-1\" data-question-status=\"relayed\"",
                "<li id=\"client-question-relay-1\" data-record-kind=\"question_relayed\"",
                &unconfirmed_lines(1, STAGE_RELAYED),
                &format!("<p id=\"client-question-1-relay-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"),
                &format!("<p id=\"client-question-1-relay-recovery-reason\">{}</p>", RELAY_RECOVERY.reason),
                "<button id=\"client-question-1-relay-recovery\" type=\"button\"",
                "aria-describedby=\"client-question-1-relay-recovery-reason\"",
                "Record relay again to confirm</button></li>",
            ],
        );
    // No relay, no-response or answer form meanwhile, though the
    // question is at the relayed stage.
    for absent in [
        "<form",
        "<details",
        "-help\"",
        "client-answer-1-recovery",
        "no-response-recovery",
    ] {
        assert!(!item.contains(absent), "{absent}: {html}");
    }
    dom.in_runtime(|| {
        assert_eq!(
            relay.retry.read().request,
            Some(sent.clone()),
            "a live update and a reload keep the exact request"
        );
        assert_eq!(
            relay.recover(),
            Some(sent.clone()),
            "the exact retained request"
        );
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(html.contains("Confirming relay…</button>"), "{html}");
    assert!(!question_item(&html, 1).contains("<form"), "{html}");
    dom.in_runtime(|| {
        let confirmed = relay
            .settle::<ClientQuestionRelayedResultWire>(Ok(relayed_result(1, 1)), CONFLICT_TEXT)
            .expect("confirmed");
        relay.report(true, relayed_text(&confirmed));
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(!html.contains("-recovery"), "{html}");
    assert_in_order(
            &html,
            &[
                "<summary>Record that question 1 was relayed to the client</summary>",
                "<summary>Record that the client did not respond to question 1</summary>",
                "<p id=\"client-question-1-relay-result\" role=\"status\" tabindex=\"-1\">Relay 1 recorded for question 1.</p>",
                &format!("<summary>{}</summary>", esc(&answer_form(1))),
                "</details></li>",
            ],
        );
    dom.in_runtime(|| assert_eq!(relay.retry.read().request, None));
}

#[test]
fn an_unknown_no_response_keeps_its_recovery_when_its_form_condition_turns_false() {
    let mut dom = question_dom(staged_question(
        1,
        vec![relayed_record(1, 1, "owner")],
        vec![],
        vec![],
    ));
    let probe = probe(&mut dom);
    let no_response = dom
        .in_runtime(|| *probe.no_response.peek())
        .expect("mounted");
    assert!(dioxus_ssr::render(&dom)
        .contains("<summary>Record that the client did not respond to question 1</summary>"));
    let sent = dom.in_runtime(|| {
        let mut retry = no_response.retry;
        let sent = retry.write().submit(1, no_response_request);
        no_response.sending();
        assert_eq!(
            no_response.settle::<ClientNoResponseResultWire>(Err(offline()), CONFLICT_TEXT),
            None
        );
        // It was committed: the live re-read moves the question to the
        // no-response stage, where no no-response form is offered.
        let mut live = probe.live;
        live.set(Some(staged_question(
            1,
            vec![relayed_record(1, 1, "owner")],
            vec![no_response_record(1, 1, 2, "consultant")],
            vec![],
        )));
        sent
    });
    let sent = sent.expect("sent");
    assert_eq!(sent.relay, 1);
    let check = |dom: &VirtualDom| {
        let html = dioxus_ssr::render(dom);
        let item = question_item(&html, 1).to_owned();
        assert_in_order(
                &item,
                &[
                    "<li id=\"client-question-1\" data-question-status=\"no_response_recorded\"",
                    "<li id=\"client-question-no-response-1\" data-record-kind=\"no_response_recorded\"",
                    &unconfirmed_lines(1, STAGE_NO_RESPONSE),
                    &format!("<p id=\"client-question-1-no-response-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"),
                    &format!("<p id=\"client-question-1-no-response-recovery-reason\">{}</p>", NO_RESPONSE_RECOVERY.reason),
                    "<button id=\"client-question-1-no-response-recovery\" type=\"button\"",
                    "Record no response again to confirm</button></li>",
                ],
            );
        for absent in ["<form", "<details", "client-question-1-relay-recovery"] {
            assert!(!item.contains(absent), "{absent}: {item}");
        }
    };
    settle_dom(&mut dom);
    check(&dom);
    dom.in_runtime(|| {
        let mut reload = probe.reload;
        reload += 1;
    });
    settle_dom(&mut dom);
    check(&dom);
    dom.in_runtime(|| {
        assert_eq!(
            no_response.retry.read().request,
            Some(sent.clone()),
            "the form going away, a live update and a reload keep the exact request"
        );
        assert_eq!(no_response.recover(), Some(sent.clone()));
    });
    settle_dom(&mut dom);
    assert!(dioxus_ssr::render(&dom).contains("Confirming no response…</button>"));
    dom.in_runtime(|| {
        let confirmed = no_response
            .settle::<ClientNoResponseResultWire>(Ok(no_response_result(1, 1)), CONFLICT_TEXT)
            .expect("confirmed");
        no_response.report(true, no_response_text(&confirmed, sent.relay));
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    let item = question_item(&html, 1);
    assert!(!item.contains("-recovery"), "{item}");
    assert!(
        !item.contains("Record that the client did not respond"),
        "{item}"
    );
    assert_in_order(
            item,
            &[
                "<summary>Record that question 1 was relayed to the client</summary>",
                "<p id=\"client-question-1-no-response-result\" role=\"status\" tabindex=\"-1\">No response recorded for question 1 after relay 1. It is not an answer, an agreement or an acceptance.</p>",
                &format!("<summary>{}</summary>", esc(&answer_form(1))),
            ],
        );
}

#[test]
fn an_unknown_answer_hides_the_relay_and_no_response_forms_too() {
    let mut dom = question_dom(staged_question(
        1,
        vec![relayed_record(1, 1, "owner")],
        vec![],
        vec![],
    ));
    let probe = probe(&mut dom);
    let answer_controller = dom.in_runtime(|| *probe.answer.peek()).expect("mounted");
    dom.in_runtime(|| {
        let mut retry = answer_controller.retry;
        assert!(retry.write().submit(0, |_| answer_request("Yes")).is_some());
        assert_eq!(
            answer_controller.settle::<ClientRelayResultWire>(Err(offline()), CONFLICT_TEXT),
            None
        );
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    let item = question_item(&html, 1);
    for absent in [
        "<form",
        "<details",
        "client-question-1-relay-",
        "client-question-1-no-response-",
    ] {
        assert!(!item.contains(absent), "{absent}: {item}");
    }
    assert!(
        item.ends_with("Record answer again to confirm</button></li>"),
        "{item}"
    );
}

#[test]
fn only_a_reload_after_a_conflict_starts_new_relay_and_no_response_commands() {
    let mut dom = question_dom(staged_question(
        1,
        vec![relayed_record(1, 1, "owner")],
        vec![],
        vec![],
    ));
    let probe = probe(&mut dom);
    let relay = dom.in_runtime(|| *probe.relay.peek()).expect("mounted");
    let no_response = dom
        .in_runtime(|| *probe.no_response.peek())
        .expect("mounted");
    let (first_relay, first_no_response) = dom.in_runtime(|| {
        let (mut relay_retry, mut no_response_retry) = (relay.retry, no_response.retry);
        let first_relay = relay_retry
            .write()
            .submit(0, |_| relay_request(1))
            .expect("sent");
        assert_eq!(
            relay.settle::<ClientQuestionRelayedResultWire>(Err(offline()), CONFLICT_TEXT),
            None
        );
        // While the outcome is unknown no other relay can be sent.
        assert_eq!(relay_retry.write().submit(0, |_| relay_request(2)), None);
        let first_no_response = no_response_retry
            .write()
            .submit(1, no_response_request)
            .expect("sent");
        assert_eq!(
            no_response.settle::<ClientNoResponseResultWire>(
                Err(ServerFnError::new(crate::command::CONFLICT)),
                CONFLICT_TEXT
            ),
            None
        );
        // Without a reload the same input keeps its command id and the
        // relay it was drafted for, whatever relay is now on screen.
        let again = no_response_retry
            .write()
            .submit(2, no_response_request)
            .expect("sent");
        assert_eq!(again, first_no_response);
        assert_eq!(
            no_response.settle::<ClientNoResponseResultWire>(
                Err(ServerFnError::new(crate::command::CONFLICT)),
                CONFLICT_TEXT
            ),
            None
        );
        let mut reload = probe.reload;
        reload += 1;
        (first_relay, first_no_response)
    });
    settle_dom(&mut dom);
    dom.in_runtime(|| {
        // The reload keeps the unknown relay and forgets the conflicted
        // no response.
        assert_eq!(relay.retry.read().request, Some(first_relay.clone()));
        assert_eq!(relay.recover(), Some(first_relay.clone()));
        assert_eq!(
            relay.settle::<ClientQuestionRelayedResultWire>(
                Err(ServerFnError::new(crate::command::CONFLICT)),
                CONFLICT_TEXT
            ),
            None
        );
        let mut no_response_retry = no_response.retry;
        assert_eq!(no_response_retry.read().request, None);
        let fresh = no_response_retry
            .write()
            .submit(2, no_response_request)
            .expect("sent");
        assert_ne!(fresh.command_id, first_no_response.command_id);
        assert_eq!(fresh.relay, 2, "the relay now on screen");
        let mut reload = probe.reload;
        reload += 1;
    });
    settle_dom(&mut dom);
    dom.in_runtime(|| {
        let mut retry = relay.retry;
        assert_eq!(
            retry.read().request,
            None,
            "the reload forgot the conflicted relay"
        );
        let fresh = retry.write().submit(0, |_| relay_request(1)).expect("sent");
        assert_ne!(fresh.command_id, first_relay.command_id);
    });
}

#[test]
fn relay_and_no_response_validation_uses_the_server_limits_and_wording() {
    let relay_input = |channel: Option<&str>, date: &str| {
        let mut fields = Fields::from([(RELAYED_ON.into(), date.into())]);
        if let Some(channel) = channel {
            fields.insert(CHANNEL.into(), channel.into());
        }
        validate_relay(&fields)
    };
    assert_eq!(
        relay_input(Some("email"), " 2025-11-03 "),
        Ok(RelayInput {
            channel: ClientChannelWire::Email,
            relayed_on_micros: 1_762_128_000_000_000,
        })
    );
    assert_eq!(
        relay_input(None, "2025-1-3"),
        Err(Fields::from([
            (CHANNEL.into(), "Choose the channel.".into()),
            (
                RELAYED_ON.into(),
                "Enter the date the question was relayed as YYYY-MM-DD.".into()
            ),
        ]))
    );
    for date in ["", "2025-02-30", "10000-01-01", "2025-11-03junk"] {
        assert_eq!(
            relay_input(Some("fax"), date),
            Err(Fields::from([
                (CHANNEL.into(), CHOOSE_CHANNEL.into()),
                (RELAYED_ON.into(), RELAY_DATE_FORMAT.into()),
            ])),
            "{date:?}"
        );
    }

    let no_response = |reason: &str, date: &str| {
        validate_no_response(&Fields::from([
            (NO_RESPONSE_REASON.into(), reason.into()),
            (CHECKED_ON.into(), date.into()),
        ]))
    };
    assert_eq!(
        no_response("  No reply\nafter two emails ", "2025-11-10"),
        Ok(NoResponseInput {
            reason: "No reply\nafter two emails".into(),
            checked_on_micros: 1_762_732_800_000_000,
        })
    );
    let reason_error = |message: &str| -> Result<NoResponseInput, Fields> {
        Err(Fields::from([(
            NO_RESPONSE_REASON.into(),
            message.to_owned(),
        )]))
    };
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
            no_response(reason, "2025-11-10"),
            reason_error(message),
            "{reason:?}"
        );
    }
    // Controls at either end are refused before trimming could drop them.
    for control in ['\t', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{7}'] {
        for reason in [format!("{control}No reply"), format!("No reply{control}")] {
            assert_eq!(
                no_response(&reason, "2025-11-10"),
                reason_error("Remove control characters from the reason."),
                "{reason:?}"
            );
        }
    }
    assert!(no_response(&"x".repeat(1000), "2025-11-10").is_ok());
    assert_eq!(
        no_response("", "2025-1-3"),
        Err(Fields::from([
            (
                NO_RESPONSE_REASON.into(),
                "Enter why you are recording no response.".into()
            ),
            (
                CHECKED_ON.into(),
                "Enter the date you checked for a response as YYYY-MM-DD.".into()
            ),
        ]))
    );
    assert_eq!(
        no_response("No reply", "2025-11-10T00:00"),
        Err(Fields::from([(
            CHECKED_ON.into(),
            CHECK_DATE_FORMAT.into()
        )]))
    );
}

#[test]
fn an_unknown_relay_on_an_answered_question_withholds_its_statements_forms_too() {
    let mut dom = question_dom(staged_question(1, vec![], vec![], vec![answer(1)]));
    let probe = probe(&mut dom);
    let relay = dom.in_runtime(|| *probe.relay.peek()).expect("mounted");
    let html = dioxus_ssr::render(&dom);
    let item = question_item(&html, 1);
    for present in [
        "<summary>Correct this record</summary>",
        "<summary>Record what the client said later</summary>",
        "<summary>Record that question 1 was relayed to the client</summary>",
        "<summary>Record the client",
    ] {
        assert!(item.contains(present), "{present}: {item}");
    }
    let sent = dom.in_runtime(|| {
        let mut retry = relay.retry;
        let sent = retry.write().submit(0, |_| relay_request(1));
        relay.sending();
        assert_eq!(
            relay.settle::<ClientQuestionRelayedResultWire>(Err(offline()), CONFLICT_TEXT),
            None
        );
        // Relaying an answered question keeps it answered; the lost
        // relay was committed and a live re-read shows it, then the
        // viewer reloads.
        let mut live = probe.live;
        live.set(Some(staged_question(
            1,
            vec![relayed_record(1, 1, "owner")],
            vec![],
            vec![answer(1)],
        )));
        let mut reload = probe.reload;
        reload += 1;
        sent
    });
    let sent = sent.expect("sent");
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    let item = question_item(&html, 1);
    assert_in_order(
            item,
            &[
                "<li id=\"client-question-1\" data-question-status=\"answer_recorded\"",
                "<li id=\"client-question-relay-1\" data-record-kind=\"question_relayed\"",
                "<li id=\"client-statement-1\" data-record-kind=\"client_answer\"",
                &no_interpretation(1),
                "</li></ul>",
                &format!("<p id=\"client-question-1-relay-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"),
                "Record relay again to confirm</button></li>",
            ],
        );
    // No form anywhere in the question, the statement's included.
    assert_eq!(item.matches("<form").count(), 0, "{item}");
    assert_eq!(item.matches("<details").count(), 0, "{item}");
    dom.in_runtime(|| {
        assert_eq!(relay.retry.read().request, Some(sent.clone()));
        assert_eq!(
            relay.recover(),
            Some(sent.clone()),
            "the exact retained request"
        );
        let confirmed = relay
            .settle::<ClientQuestionRelayedResultWire>(Ok(relayed_result(1, 1)), CONFLICT_TEXT)
            .expect("confirmed");
        relay.report(true, relayed_text(&confirmed));
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    let item = question_item(&html, 1);
    // Confirmed: every form is offered again, the statement's included.
    for present in [
            "<summary>Correct this record</summary>",
            "<summary>Record what the client said later</summary>",
            "<summary>Record that question 1 was relayed to the client</summary>",
            "<summary>Record the client",
            "<p id=\"client-question-1-relay-result\" role=\"status\" tabindex=\"-1\">Relay 1 recorded for question 1.</p>",
        ] {
            assert!(item.contains(present), "{present}: {item}");
        }
    assert!(!item.contains("-recovery"), "{item}");
}

#[test]
fn a_statement_withholding_its_forms_keeps_its_drafts_recoveries_and_result_lines() {
    let mut dom = statement_dom(
        Statement::answer(&answer(1)),
        ClientContextCandidatesWire::default(),
    );
    let probe = probe(&mut dom);
    let correct = dom.in_runtime(|| *probe.correct.peek()).expect("mounted");
    let later = dom.in_runtime(|| *probe.later.peek()).expect("mounted");
    let sent = dom.in_runtime(|| {
        let mut fields = correct.fields;
        fields
            .write()
            .insert(REASON.into(), "The date was mistyped.".into());
        correct.report(false, NOTHING_TO_CORRECT.into());
        let mut retry = later.retry;
        let sent = retry
            .write()
            .submit(0, |_| later_request("Weekly after all."));
        later.sending();
        assert_eq!(
            later.settle::<ClientSupersessionResultWire>(Err(offline()), CONFLICT_TEXT),
            None
        );
        let mut hide = probe.hide_forms;
        hide.set(true);
        sent
    });
    let sent = sent.expect("sent");
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    for absent in ["<form", "<details", "client-statement-1-correct-help"] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    assert_in_order(
            &html,
            &[
                &no_interpretation(1),
                &format!("<p id=\"client-statement-1-correct-error\" role=\"alert\">{}</p>", esc(NOTHING_TO_CORRECT)),
                &format!("<p id=\"client-statement-1-later-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"),
                "<button id=\"client-statement-1-later-recovery\" type=\"button\"",
                "Record later statement again to confirm</button>",
            ],
        );
    dom.in_runtime(|| {
        assert_eq!(later.retry.read().request, Some(sent.clone()));
        assert_eq!(
            correct.fields.read().get(REASON).map(String::as_str),
            Some("The date was mistyped."),
            "the correction draft is kept while its form is withheld"
        );
        let mut hide = probe.hide_forms;
        hide.set(false);
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    // The correction form is offered again; the later statement still
    // awaits confirmation, so only its recovery shows.
    assert!(
        html.contains("<summary>Correct this record</summary>"),
        "{html}"
    );
    assert!(
        !html.contains("<summary>Record what the client said later</summary>"),
        "{html}"
    );
    assert!(html.contains("client-statement-1-later-recovery"), "{html}");
    dom.in_runtime(|| {
        assert_eq!(
            correct.fields.read().get(REASON).map(String::as_str),
            Some("The date was mistyped.")
        );
        assert_eq!(later.recover(), Some(sent.clone()));
    });
}

#[test]
fn the_first_edit_pins_the_relay_a_no_response_is_drafted_for_until_a_conflict_and_a_reload() {
    let mut dom = question_dom(staged_question(
        1,
        vec![relayed_record(1, 1, "owner")],
        vec![],
        vec![],
    ));
    let probe = probe(&mut dom);
    let no_response = dom
        .in_runtime(|| *probe.no_response.peek())
        .expect("mounted");
    let input = || NoResponseInput {
        reason: "No reply after two emails.".into(),
        checked_on_micros: 2 * DAY,
    };
    let help = |relay: u64| {
        format!(
            "<p id=\"client-question-1-no-response-help\">{}</p>",
            esc(&no_response_help(relay))
        )
    };
    dom.in_runtime(|| {
        // The form's input handler, on the first edit with relay 1 on
        // screen, before anything is submitted.
        pin_no_response_relay(no_response.retry, 1);
        assert_eq!(no_response.retry.read().draft, Some(1));
        assert_eq!(no_response.retry.read().request, None);
        // Another member relays the question again: a live update shows
        // relay 2, then the viewer reloads; neither is a conflict.
        let mut live = probe.live;
        live.set(Some(staged_question(
            1,
            vec![
                relayed_record(1, 1, "owner"),
                relayed_record(2, 2, "observer"),
            ],
            vec![],
            vec![],
        )));
        let mut reload = probe.reload;
        reload += 1;
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(
        html.contains("<li id=\"client-question-relay-2\""),
        "{html}"
    );
    // The help names the latest relay on screen, while the draft stays
    // pinned to the relay it was started for.
    assert!(html.contains(&help(2)), "{html}");
    assert!(!html.contains(&help(1)), "{html}");
    dom.in_runtime(|| assert_eq!(no_response.retry.read().draft, Some(1)));
    let sent = dom.in_runtime(|| {
        // A later edit, with relay 2 on screen, keeps relay 1.
        pin_no_response_relay(no_response.retry, 2);
        assert_eq!(no_response.retry.read().draft, Some(1));
        let sent = submit_no_response(no_response.retry, topic(), 1, 2, input()).expect("sent");
        assert_eq!(
            sent.relay, 1,
            "the relay the draft was pinned to, not the one now on screen"
        );
        no_response.sending();
        // The server refuses relay 1 as no longer the latest.
        assert_eq!(
            no_response.settle::<ClientNoResponseResultWire>(
                Err(ServerFnError::new(crate::command::CONFLICT)),
                CONFLICT_TEXT
            ),
            None
        );
        sent
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(
        html.contains(&format!(
            "<p id=\"client-question-1-no-response-error\" role=\"alert\">{CONFLICT_TEXT}</p>"
        )),
        "{html}"
    );
    assert!(html.contains(&help(2)), "{html}");
    dom.in_runtime(|| {
        let retry = no_response.retry.read();
        assert_eq!(retry.draft, Some(1), "until a reload");
        assert_eq!(retry.request.as_ref().map(|request| request.relay), Some(1));
    });
    dom.in_runtime(|| {
        let mut reload = probe.reload;
        reload += 1;
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(
        html.contains(&help(2)),
        "the reload after the conflict: {html}"
    );
    dom.in_runtime(|| {
        assert_eq!(no_response.retry.read().draft, None);
        assert_eq!(no_response.retry.read().request, None);
        pin_no_response_relay(no_response.retry, 2);
        let fresh = submit_no_response(no_response.retry, topic(), 1, 2, input()).expect("sent");
        assert_eq!(fresh.relay, 2, "a new draft for the latest relay");
        assert_ne!(fresh.command_id, sent.command_id);
    });
}

// ── Result review ───────────────────────────────────────────────────────

const UNDER_RECONSIDERATION: OfficialAgreementStateWire =
    OfficialAgreementStateWire::UnderReconsideration {
        reconsideration: 1,
        since_topic_version: 7,
    };
const NOT_CURRENT: OfficialAgreementStateWire = OfficialAgreementStateWire::NotCurrent {
    agreed_topic_version: 6,
};

fn official_wording(version: u64) -> String {
    format!("Archive every folder monthly (v{version}).\nOnly the pilot team.")
}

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
        wording: official_wording(version),
        conditions: Some("Only reversible operations".into()),
        uncertainty: None,
        agreement,
        officialized_at_micros: 10 * DAY + 3_600_000_000,
    }
}

fn result_relay(
    k: u64,
    version: u64,
    agreement: Option<OfficialAgreementStateWire>,
    currency: ResultRelayCurrencyWire,
    relayed_on_micros: i64,
) -> ResultRelayWire {
    ResultRelayWire {
        result_relay: k,
        official_version: version,
        wording_version: version + 1,
        official_topic_version: 6,
        agreement,
        currency,
        wording: official_wording(version),
        conditions: Some("Only reversible operations".into()),
        uncertainty: None,
        channel: ClientChannelWire::Email,
        relayed_on_micros,
        relayer: "consultant".into(),
        topic_version: 7,
        recorded_at_micros: 13 * DAY + 5_000_000,
        reviews: vec![],
    }
}

fn reviewed(
    official: Option<ClientRelayOfficialWire>,
    relays: Vec<ResultRelayWire>,
) -> ClientRelayWire {
    let mut data = relay(vec![]);
    data.official = official;
    data.result_relays = relays;
    data
}

fn result_request(
    official_version: u64,
    agreement: Option<OfficialAgreementStateWire>,
) -> RecordResultReviewRelayWire {
    RecordResultReviewRelayWire {
        command_id: Uuid::nil(),
        topic_id: topic(),
        official_version,
        agreement,
        channel: ClientChannelWire::Email,
        relayed_on_micros: 12 * DAY,
    }
}

fn result_receipt(k: u64, version: u64) -> ResultReviewRelayResultWire {
    ResultReviewRelayResultWire {
        result_relay: k,
        official_version: version,
        cursor: "c".into(),
    }
}

/// The opening of a relay's closed response form, up to the relay's
/// number.
const REVIEW_FORM_START: &str = "<details class=\"mt-4 rounded border border-rule p-4\"><summary>Record the client&#39;s response to relay ";

/// The static outcome choices of a response form: the only nodes of a
/// read without any client response that may name an acceptance.
const OUTCOME_OPTIONS: [&str; 4] = [
    "<option value=\"accepted\">Accepted</option>",
    "<option value=\"conditionally_accepted\">Accepted with conditions</option>",
    "<option value=\"not_accepted\">Not accepted</option>",
    "<option value=\"change_requested\">Requested changes</option>",
];

/// A rendered read with every closed response form kept whole except
/// its four static outcome option nodes, and how many forms it had.
/// Each form offers each option exactly once and nothing else is
/// removed, so wording anywhere else inside a form is still scanned.
fn without_outcome_options(html: &str) -> (String, usize) {
    let forms = html.matches(REVIEW_FORM_START).count();
    let mut scanned = html.to_owned();
    for option in OUTCOME_OPTIONS {
        assert_eq!(scanned.matches(option).count(), forms, "{option}: {html}");
        scanned = scanned.replace(option, "");
    }
    (scanned, forms)
}

/// The result review section, the last one of a rendered read.
fn review_section(html: &str) -> &str {
    let start = html
        .find("<section id=\"client-result-review\"")
        .expect("the result review section");
    &html[start..]
}

/// The preview region of a rendered read.
fn preview_region(html: &str) -> &str {
    let start = html
        .find("<section id=\"client-result-preview\"")
        .expect("the preview is open");
    let end = start + html[start..].find("</section>").expect("the preview ends");
    &html[start..end]
}

/// Opens the preview as its opener does, at the official content shown.
fn open_preview(
    dom: &mut VirtualDom,
    probe: Probe,
    official: &ClientRelayOfficialWire,
) -> Signal<Option<PreviewState>> {
    let preview = dom.in_runtime(|| *probe.preview.peek()).expect("mounted");
    let key = PreviewKey::of(official);
    dom.in_runtime(|| {
        let mut preview = preview;
        preview.set(Some(PreviewState::Open(key)));
    });
    settle_dom(dom);
    preview
}

fn live_read(dom: &VirtualDom, probe: Probe, data: ClientRelayWire) {
    dom.in_runtime(|| {
        let mut live = probe.live_relay;
        live.set(Some(data));
    });
}

#[test]
fn every_client_review_line_says_no_client_response_is_recorded_and_the_boundary() {
    let latest = |k: u64,
                  version: u64,
                  agreement: Option<OfficialAgreementStateWire>,
                  currency: ResultRelayCurrencyWire| OfficialClientRelayWire {
        result_relay: k,
        official_version: version,
        relayed_on_micros: 12 * DAY,
        agreement,
        currency,
    };
    let cases = [
            (
                2,
                None,
                "not_relayed",
                "Client review: official version 2 has not been relayed to the client — no client response recorded. Internal agreement and client acceptance are separate.",
            ),
            (
                2,
                Some(latest(
                    3,
                    1,
                    None,
                    ResultRelayCurrencyWire::Replaced {
                        current_official_version: 2,
                    },
                )),
                "not_relayed",
                "Client review: official version 2 has not been relayed to the client; the last relay was of official version 1 on 1970-01-13 UTC (relay 3) — no client response recorded. Internal agreement and client acceptance are separate.",
            ),
            (
                1,
                Some(latest(1, 1, None, ResultRelayCurrencyWire::Current)),
                "relayed",
                "Client review: official version 1 relayed to the client on 1970-01-13 UTC (relay 1) — no client response recorded. Internal agreement and client acceptance are separate.",
            ),
            (
                1,
                Some(latest(
                    2,
                    1,
                    Some(UNDER_RECONSIDERATION),
                    ResultRelayCurrencyWire::Current,
                )),
                "relayed",
                "Client review: official version 1 relayed to the client on 1970-01-13 UTC (relay 2) as under reconsideration 1 — no client response recorded. Internal agreement and client acceptance are separate.",
            ),
            (
                1,
                Some(latest(
                    2,
                    1,
                    Some(NOT_CURRENT),
                    ResultRelayCurrencyWire::Current,
                )),
                "relayed",
                "Client review: official version 1 relayed to the client on 1970-01-13 UTC (relay 2) — no client response recorded. Internal agreement and client acceptance are separate.",
            ),
            (
                1,
                Some(latest(
                    1,
                    1,
                    None,
                    ResultRelayCurrencyWire::ReconsideredSince {
                        reconsideration: 1,
                        since_topic_version: 7,
                    },
                )),
                "relayed_before_reconsideration",
                "Client review: official version 1 was relayed to the client on 1970-01-13 UTC (relay 1), before reconsideration 1 opened — no client response recorded. Internal agreement and client acceptance are separate.",
            ),
        ];
    for (current, latest, review, line) in cases {
        let (attr, text) = client_review_line(current, latest.as_ref());
        assert_eq!((attr, text.as_str()), (review, line));
        for absent in [
            "Accepted",
            "accepted",
            "Client confirmed",
            "Reviewed by the client",
            "Reconsider",
        ] {
            assert!(!text.contains(absent), "{absent}: {text}");
        }
    }
    assert_eq!(
        RESULT_BOUNDARY,
        "Internal agreement and client acceptance are separate."
    );
}

#[test]
fn without_official_content_the_result_review_says_so_and_offers_no_preview() {
    let html = render_records(reviewed(None, vec![]));
    assert_in_order(
            &html,
            &[
                "<section id=\"client-opinions\"",
                "<section id=\"client-result-review\" aria-labelledby=\"client-result-review-heading\"",
                "<h2 id=\"client-result-review-heading\" class=\"text-doc-h3\">Client review of the official result</h2>",
                &format!("<p id=\"client-result-review-help\">{}</p>", esc(RESULT_HELP)),
                "<p id=\"client-result-review-none\">There is no official content to relay yet. A result can be relayed to the client only after the decision is officialized.</p>",
                "<p id=\"client-result-relays-none\">No result relays recorded yet.</p></section>",
            ],
        );
    for absent in [
        "client-result-review-status",
        "data-client-review",
        RESULT_OPENER_ID,
        "client-result-preview",
        "client-result-relays\"",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    assert_quiet(&html);
    assert_eq!(RESULT_HELP, "Relay only the current official content to the client: its wording, conditions, uncertainty and version. Nothing is sent from here. Record only that you relayed it, how and on which day. A relay is not the client's response or acceptance.");
}

#[test]
fn the_status_line_reads_the_newest_result_relay_with_the_shared_review_line() {
    let replaced = ResultRelayCurrencyWire::Replaced {
        current_official_version: 2,
    };
    let reconsidered = ResultRelayCurrencyWire::ReconsideredSince {
        reconsideration: 1,
        since_topic_version: 7,
    };
    let current = ResultRelayCurrencyWire::Current;
    let cases = [
            (official(1, None), vec![], "not_relayed", "Client review: official version 1 has not been relayed to the client — no client response recorded."),
            (
                official(1, None),
                vec![result_relay(1, 1, None, current, 12 * DAY)],
                "relayed",
                "Client review: official version 1 relayed to the client on 1970-01-13 UTC (relay 1) — no client response recorded.",
            ),
            (
                official(1, Some(UNDER_RECONSIDERATION)),
                vec![result_relay(1, 1, None, reconsidered, 12 * DAY)],
                "relayed_before_reconsideration",
                "Client review: official version 1 was relayed to the client on 1970-01-13 UTC (relay 1), before reconsideration 1 opened — no client response recorded.",
            ),
            (
                official(1, Some(UNDER_RECONSIDERATION)),
                vec![
                    result_relay(2, 1, Some(UNDER_RECONSIDERATION), current, 13 * DAY),
                    result_relay(1, 1, None, reconsidered, 12 * DAY),
                ],
                "relayed",
                "Client review: official version 1 relayed to the client on 1970-01-14 UTC (relay 2) as under reconsideration 1 — no client response recorded.",
            ),
            (
                official(2, None),
                vec![
                    result_relay(2, 1, Some(UNDER_RECONSIDERATION), replaced, 13 * DAY),
                    result_relay(1, 1, None, replaced, 12 * DAY),
                ],
                "not_relayed",
                "Client review: official version 2 has not been relayed to the client; the last relay was of official version 1 on 1970-01-14 UTC (relay 2) — no client response recorded.",
            ),
        ];
    for (current, relays, review, line) in cases {
        let html = render_records(reviewed(Some(current), relays));
        assert_in_order(
                review_section(&html),
                &[
                    &format!("<p id=\"client-result-review-help\">{}</p>", esc(RESULT_HELP)),
                    &format!("<p id=\"client-result-review-status\" data-client-review=\"{review}\">{line} {RESULT_BOUNDARY}</p>"),
                    "<button id=\"client-result-preview-opener\" type=\"button\"",
                    "Preview the result relay</button>",
                ],
            );
        assert!(!html.contains("client-result-review-none"), "{html}");
        assert!(!html.contains("client-result-preview\""), "{html}");
        assert_quiet(&html);
    }
}

#[test]
fn the_preview_shows_only_the_official_content_where_it_stands_and_the_boundary() {
    for (agreement, standing, text) in [
            (None, "current", PREVIEW_CURRENT),
            (
                Some(UNDER_RECONSIDERATION),
                "under_reconsideration",
                "Under reconsideration: official version 1 is being reconsidered (reconsideration 1, since Topic v7). Tell the client that this result is under reconsideration.",
            ),
            (
                Some(NOT_CURRENT),
                "not_current",
                "Official version 1 is no longer the current agreement: the topic changed after Topic v6. It stays the official content; tell the client so.",
            ),
        ] {
            let current = official(1, agreement);
            let mut dom = records_dom(reviewed(
                Some(current.clone()),
                vec![result_relay(
                    1,
                    1,
                    agreement,
                    ResultRelayCurrencyWire::Current,
                    12 * DAY,
                )],
            ));
            let probe = probe(&mut dom);
            assert!(!dioxus_ssr::render(&dom).contains("client-result-preview\""));
            open_preview(&mut dom, probe, &current);
            let html = dioxus_ssr::render(&dom);
            assert_in_order(
                review_section(&html),
                &[
                    "<p id=\"client-result-review-status\"",
                    "Preview the result relay</button>",
                    "<section id=\"client-result-preview\"",
                    "<ol id=\"client-result-relays\"",
                ],
            );
            let region = preview_region(&html);
            assert_in_order(
                region,
                &[
                    "<section id=\"client-result-preview\" aria-label=\"Result relay preview\" tabindex=\"-1\"",
                    "<h3 class=\"font-semibold\">Relay preview: official version 1</h3>",
                    "<p id=\"client-result-preview-version\">Official version 1 · Decision wording v2 · Topic v6 · officialized 1970-01-11 01:00:00 UTC</p>",
                    &format!("<p id=\"client-result-preview-standing\" data-official-standing=\"{standing}\">{text}</p>"),
                    &format!("<h4>Wording</h4><p id=\"client-result-preview-wording\" class=\"whitespace-pre-wrap\">{}</p>", official_wording(1)),
                    "<h4>Conditions</h4><p id=\"client-result-preview-conditions\" class=\"whitespace-pre-wrap\">Only reversible operations</p>",
                    "<h4>Uncertainty</h4><p id=\"client-result-preview-uncertainty\" class=\"whitespace-pre-wrap\">None stated</p>",
                    "<p id=\"client-result-preview-boundary\">Internal agreement and client acceptance are separate.</p>",
                    "<p id=\"client-result-preview-excluded\">Only the official wording, conditions, uncertainty and version are relayed. Positions, reasons, member handles, private content and execution state are not part of the relay.</p>",
                    "<form aria-label=\"Record that this result was relayed to the client\" aria-describedby=\"client-result-preview-boundary\"",
                    "Channel<select",
                    "Choose explicitly</option>",
                    "Relayed on (UTC date)<input",
                    "Record result relay</button>",
                    "</form>",
                    "Close preview</button>",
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
        }
}

#[test]
fn a_read_that_changes_the_official_version_or_its_standing_invalidates_an_open_preview_for_good() {
    let current = official(1, None);
    let data = reviewed(Some(current.clone()), vec![]);
    for changed in [
        official(1, Some(UNDER_RECONSIDERATION)),
        official(1, Some(NOT_CURRENT)),
        official(2, None),
    ] {
        let mut dom = records_dom(data.clone());
        let probe = probe(&mut dom);
        let preview = open_preview(&mut dom, probe, &current);
        assert!(dioxus_ssr::render(&dom).contains(RESULT_FORM));
        live_read(&dom, probe, reviewed(Some(changed), vec![]));
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(
                html.contains("id=\"client-result-preview-opener\" type=\"button\" class=\"mt-3 rounded border border-rule px-4 py-3\" aria-disabled=\"true\""),
                "{html}"
            );
        let region = preview_region(&html);
        assert_eq!(
                region,
                format!("<section id=\"client-result-preview\" aria-label=\"Result relay preview\" tabindex=\"-1\"><p id=\"client-result-preview-invalid\">{RESULT_INVALID}</p><button type=\"button\" class=\"mt-2 rounded border border-rule px-4 py-3\">Close</button>"),
            );
        for absent in [
            "<form",
            "Record result relay</button>",
            "client-result-preview-wording",
            "client-result-preview-boundary",
        ] {
            assert!(!region.contains(absent), "{absent}: {region}");
        }
        dom.in_runtime(|| assert_eq!(*preview.peek(), Some(PreviewState::Invalidated)));
        // A later read showing what it captured does not revive it.
        live_read(&dom, probe, data.clone());
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains("client-result-preview-invalid"), "{html}");
        assert!(!html.contains("<form aria-label=\"Record that"), "{html}");
        // Closed, the opener previews the official content now shown.
        dom.in_runtime(|| close_preview(preview, true));
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(!html.contains("client-result-preview\""), "{html}");
        assert!(html.contains("Preview the result relay</button>"), "{html}");
    }
    assert_eq!(RESULT_INVALID, "This preview is no longer valid: the official version or its reconsideration state changed. Close it and preview the current official version again.");
}

#[test]
fn result_relays_show_what_was_relayed_where_it_stood_whether_it_is_still_current_and_no_client_response(
) {
    let html = render_records(reviewed(
        Some(official(2, None)),
        vec![
            result_relay(
                3,
                1,
                Some(NOT_CURRENT),
                ResultRelayCurrencyWire::Replaced {
                    current_official_version: 2,
                },
                13 * DAY,
            ),
            result_relay(
                2,
                1,
                Some(UNDER_RECONSIDERATION),
                ResultRelayCurrencyWire::ReconsideredSince {
                    reconsideration: 2,
                    since_topic_version: 9,
                },
                12 * DAY,
            ),
            result_relay(1, 1, None, ResultRelayCurrencyWire::Current, 11 * DAY),
        ],
    ));
    let item = |k: u64, currency: &str, standing: &str, line: &str, day: &str| {
        vec![
                format!("<li id=\"client-result-relay-{k}\" data-record-kind=\"result_relayed\" data-relay-currency=\"{currency}\""),
                format!("<p id=\"client-result-relay-{k}-kind\">Official result relayed to the client (recorded by the team)</p>"),
                format!("<p id=\"client-result-relay-{k}-version\">Official version 1 · Decision wording v2 · Topic v6</p>"),
                format!("<p id=\"client-result-relay-{k}-standing\">{standing}</p>"),
                format!("<p id=\"client-result-relay-{k}-currency\">{line}</p>"),
                format!("<blockquote id=\"client-result-relay-{k}-wording\" class=\"whitespace-pre-wrap\">{}</blockquote>", official_wording(1)),
                format!("<p id=\"client-result-relay-{k}-conditions\">Conditions: Only reversible operations</p>"),
                format!("<p id=\"client-result-relay-{k}-uncertainty\">Uncertainty: None stated</p>"),
                format!("<p id=\"client-result-relay-{k}-source\">Relay {k}: relayed by consultant · Email · relayed on {day} UTC</p>"),
                format!("<p id=\"client-result-relay-{k}-recorded\">Recorded at Topic v7 · 1970-01-14 00:00:05 UTC</p>"),
                format!("<p id=\"client-result-relay-{k}-response\" data-record-kind=\"no_client_response\">No client response recorded</p>{REVIEW_FORM_START}{k}</summary>"),
                "</details></li>".to_owned(),
            ]
    };
    let mut expected =
        vec!["<ol id=\"client-result-relays\" class=\"mt-4 flex flex-col gap-4\">".to_owned()];
    expected.extend(item(
            3,
            "replaced",
            "Relayed as official content that was no longer the current agreement (the topic changed after Topic v6).",
            "Relayed official version v1; current is v2.",
            "1970-01-14",
        ));
    expected.extend(item(
            2,
            "reconsidered_since",
            "Relayed as under reconsideration (reconsideration 1, since Topic v7).",
            "Official version 1 has been under reconsideration since Topic v9 (reconsideration 2); this relay was recorded before it opened.",
            "1970-01-13",
        ));
    expected.extend(item(
        1,
        "current",
        "Relayed as the current official content.",
        "Official version 1 is still the current official content.",
        "1970-01-12",
    ));
    expected.push("</ol></section>".to_owned());
    let expected: Vec<&str> = expected.iter().map(String::as_str).collect();
    // Every relay now offers its closed response form (entry 8) right
    // after its record, which reads as entry 7 shows it. The scan keeps
    // every form whole but for its static outcome choices.
    let (scanned, forms) = without_outcome_options(&html);
    assert_eq!(forms, 3, "{html}");
    assert_in_order(review_section(&scanned), &expected);
    assert_eq!(
        html.matches("No client response recorded</p>").count(),
        3,
        "{html}"
    );
    for absent in [
        "client-result-relays-none",
        "Accepted",
        "accepted",
        "Client confirmed",
        "Reviewed by the client",
    ] {
        assert!(!scanned.contains(absent), "{absent}: {scanned}");
    }
    assert_quiet(&html);
}

#[test]
fn the_inferred_acceptance_scan_still_reads_wording_inside_a_closed_response_form() {
    let html = render_records(reviewed(
        Some(official(2, None)),
        vec![result_relay(
            1,
            1,
            None,
            ResultRelayCurrencyWire::Current,
            11 * DAY,
        )],
    ));
    let (scanned, forms) = without_outcome_options(&html);
    assert_eq!(forms, 1, "{html}");
    for absent in [
        "Accepted",
        "accepted",
        "Client confirmed",
        "Reviewed by the client",
    ] {
        assert!(!scanned.contains(absent), "{absent}: {scanned}");
    }
    // Wording placed inside the closed form, outside its outcome
    // choices, is still scanned and caught.
    let summary = format!("{REVIEW_FORM_START}1</summary>");
    for (wording, caught) in [
        ("Client accepted official version 1", "accepted"),
        ("Client confirmed official version 1", "Client confirmed"),
        ("Reviewed by the client", "Reviewed by the client"),
    ] {
        let injected = html.replacen(&summary, &format!("{summary}<p>{wording}</p>"), 1);
        assert_ne!(injected, html, "{html}");
        let (scanned, forms) = without_outcome_options(&injected);
        assert_eq!(forms, 1, "{injected}");
        assert!(scanned.contains(&format!("<p>{wording}</p>")), "{scanned}");
        assert!(scanned.contains(caught), "{caught}: {scanned}");
    }
}

#[test]
fn a_recorded_response_is_its_relays_current_response_and_a_past_version_sentence_of_the_status_line(
) {
    let replaced = ResultRelayCurrencyWire::Replaced {
        current_official_version: 2,
    };
    let mut relayed = result_relay(1, 1, None, replaced, 12 * DAY);
    relayed.reviews = vec![ClientReviewWire {
        review: 1,
        outcome: ClientReviewOutcomeWire::Accepted,
        conditions: None,
        quote: "We accept version 1.".into(),
        speaker: "Ms. Han".into(),
        channel: ClientChannelWire::Meeting,
        source_time_micros: 12 * DAY,
        recorder: "observer".into(),
        topic_version: 7,
        recorded_at_micros: 13 * DAY,
        evidence: None,
        replaces: None,
        replaced_by: None,
        context_change: None,
    }];
    let mut data = reviewed(Some(official(2, None)), vec![relayed]);
    data.latest_client_review = Some(LatestClientReviewWire {
        review: 1,
        result_relay: 1,
        official_version: 1,
        outcome: ClientReviewOutcomeWire::Accepted,
        source_time_micros: 12 * DAY,
        currency: replaced,
    });
    let html = render_records(data);
    assert_in_order(
            review_section(&html),
            &[
                "<p id=\"client-result-review-status\" data-client-review=\"not_relayed\" data-past-client-review=\"accepted\">Client review: official version 2 has not been relayed to the client; the last relay was of official version 1 on 1970-01-13 UTC (relay 1) — no client response recorded. Internal agreement and client acceptance are separate. Client accepted past official version 1 (response 1, said on 1970-01-13 UTC) — the current official version 2 has not been reviewed by the client.</p>",
                "<li id=\"client-result-relay-1\" data-record-kind=\"result_relayed\" data-relay-currency=\"replaced\"",
                "<p id=\"client-result-relay-1-response\" data-record-kind=\"client_review_response\" data-review-outcome=\"accepted\">Current client response: Client accepted official version 1 (response 1, said on 1970-01-13 UTC).</p>",
                "<ol id=\"client-result-relay-1-reviews\"",
                "<li id=\"client-review-1\" data-record-kind=\"client_review_response\" data-review-outcome=\"accepted\" data-review-current=\"true\"",
                "<p id=\"client-review-1-binding\">Past official version v1; current is v2. This response does not review the current official version.</p>",
                "<summary>Record the client&#39;s response to relay 1</summary>",
                "Official version 1 is a past version; current is v2.",
                "How this response relates to response 1<select",
            ],
        );
    // The relay no longer says no response is recorded, and the current
    // official version is never shown as accepted.
    assert!(
        !html.contains("data-record-kind=\"no_client_response\""),
        "{html}"
    );
    assert!(!html.contains("accepted official version 2"), "{html}");
    assert_quiet(&html);
}

#[test]
fn a_result_relay_needs_a_channel_and_a_day_from_the_officialization_day_in_the_servers_wording() {
    let officialized_at = 10 * DAY + 3_600_000_000;
    let fields = |channel: &str, day: &str| {
        Fields::from([
            (CHANNEL.to_owned(), channel.to_owned()),
            (RELAYED_ON.to_owned(), day.to_owned()),
        ])
    };
    let only = |field: &str, text: &str| Fields::from([(field.to_owned(), text.to_owned())]);
    assert_eq!(
        validate_result_relay(&fields("", "1970-01-12"), officialized_at),
        Err(only(CHANNEL, "Choose the channel."))
    );
    for bad in ["", "1970-1-12", "1970-01-32", "12/01/1970", "1970-01-1"] {
        assert_eq!(
            validate_result_relay(&fields("email", bad), officialized_at),
            Err(only(
                RELAYED_ON,
                "Enter the date the result was relayed as YYYY-MM-DD."
            )),
            "{bad}"
        );
    }
    // The day before the officialization day, whatever the hour.
    assert_eq!(
            validate_result_relay(&fields("email", "1970-01-10"), officialized_at),
            Err(only(
                RELAYED_ON,
                "The date the result was relayed cannot be earlier than the day this official version was officialized."
            ))
        );
    // The officialization day itself and later days pass; the server
    // bounds the future.
    assert_eq!(
        validate_result_relay(&fields("email", "1970-01-11"), officialized_at),
        Ok(RelayInput {
            channel: ClientChannelWire::Email,
            relayed_on_micros: 10 * DAY,
        })
    );
    assert_eq!(
        validate_result_relay(&fields("call", "1970-01-12"), officialized_at),
        Ok(RelayInput {
            channel: ClientChannelWire::Call,
            relayed_on_micros: 11 * DAY,
        })
    );
    // Both fields are reported at once.
    assert_eq!(
        validate_result_relay(&fields("", ""), officialized_at)
            .expect_err("refused")
            .len(),
        2
    );
}

#[test]
fn an_unknown_result_relay_keeps_only_its_recovery_and_the_exact_request_through_a_new_official_version_and_a_reload(
) {
    let current = official(1, None);
    let mut dom = records_dom(reviewed(Some(current.clone()), vec![]));
    let probe = probe(&mut dom);
    let result = dom.in_runtime(|| *probe.result.peek()).expect("mounted");
    let preview = open_preview(&mut dom, probe, &current);
    let sent = dom.in_runtime(|| {
        let mut retry = result.retry;
        let sent = retry
            .write()
            .submit(1, |_| result_request(1, None))
            .expect("sent");
        result.sending();
        assert_eq!(
            result.settle::<ResultReviewRelayResultWire>(Err(offline()), RESULT_CONFLICT_TEXT),
            None
        );
        sent
    });
    settle_dom(&mut dom);
    let check = |dom: &VirtualDom| {
        let html = dioxus_ssr::render(dom);
        let section = review_section(&html);
        assert_in_order(
                section,
                &[
                    "<p id=\"client-result-review-status\"",
                    &format!("<p id=\"client-result-relay-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"),
                    &format!("<p id=\"client-result-relay-recovery-reason\">{}</p>", RESULT_RECOVERY.reason),
                    "<button id=\"client-result-relay-recovery\" type=\"button\"",
                    "aria-describedby=\"client-result-relay-recovery-reason\"",
                    "Record result relay again to confirm</button>",
                ],
            );
        for absent in [
            RESULT_OPENER_ID,
            "client-result-preview",
            "<form",
            RESULT_FORM,
        ] {
            assert!(!section.contains(absent), "{absent}: {section}");
        }
    };
    check(&dom);
    // A live read shows the relay committed after all, and then a new
    // official version.
    live_read(
        &dom,
        probe,
        reviewed(
            Some(current.clone()),
            vec![result_relay(
                1,
                1,
                None,
                ResultRelayCurrencyWire::Current,
                12 * DAY,
            )],
        ),
    );
    settle_dom(&mut dom);
    check(&dom);
    live_read(
        &dom,
        probe,
        reviewed(
            Some(official(2, None)),
            vec![result_relay(
                1,
                1,
                None,
                ResultRelayCurrencyWire::Replaced {
                    current_official_version: 2,
                },
                12 * DAY,
            )],
        ),
    );
    settle_dom(&mut dom);
    check(&dom);
    assert!(dioxus_ssr::render(&dom).contains("<li id=\"client-result-relay-1\""));
    // And an explicit reload.
    dom.in_runtime(|| {
        let mut reload = probe.reload;
        reload += 1;
    });
    settle_dom(&mut dom);
    check(&dom);
    dom.in_runtime(|| {
        assert_eq!(
            result.retry.read().request.as_ref(),
            Some(&sent),
            "the exact request"
        );
        assert_eq!(
            (sent.official_version, sent.agreement),
            (1, None),
            "what the preview captured"
        );
        assert_eq!(
            result.recover(),
            Some(sent.clone()),
            "the recovery sends the exact retained request"
        );
    });
    settle_dom(&mut dom);
    assert!(dioxus_ssr::render(&dom).contains("Confirming result relay…</button>"));
    // Confirmed as `ClientRelayRecords` settles it.
    dom.in_runtime(|| {
        let receipt = result
            .settle::<ResultReviewRelayResultWire>(Ok(result_receipt(1, 1)), RESULT_CONFLICT_TEXT)
            .expect("confirmed");
        close_preview(preview, false);
        result.report(true, result_relayed_text(&receipt));
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    let section = review_section(&html);
    assert_in_order(
            section,
            &[
                "Preview the result relay</button>",
                "<p id=\"client-result-relay-result\" role=\"status\" tabindex=\"-1\">Relay 1 of official version 1 recorded. No client response is recorded yet.</p>",
                "<li id=\"client-result-relay-1\"",
            ],
        );
    for absent in [
        "-recovery",
        "client-result-relay-error",
        "client-result-preview\"",
    ] {
        assert!(!section.contains(absent), "{absent}: {section}");
    }
    dom.in_runtime(|| assert_eq!(result.retry.read().request, None));
}

#[test]
fn a_result_relay_conflict_says_to_preview_again_and_only_a_reload_after_it_starts_a_new_command() {
    let current = official(1, None);
    let mut dom = records_dom(reviewed(Some(current.clone()), vec![]));
    let probe = probe(&mut dom);
    let result = dom.in_runtime(|| *probe.result.peek()).expect("mounted");
    open_preview(&mut dom, probe, &current);
    let first = dom.in_runtime(|| {
        let mut retry = result.retry;
        let first = retry
            .write()
            .submit(1, |_| result_request(1, None))
            .expect("sent");
        result.sending();
        assert_eq!(
            result.settle::<ResultReviewRelayResultWire>(
                Err(ServerFnError::new(crate::command::CONFLICT)),
                RESULT_CONFLICT_TEXT
            ),
            None
        );
        // Without a reload the same input keeps its command id.
        let again = retry
            .write()
            .submit(1, |_| result_request(1, None))
            .expect("sent");
        assert_eq!(again, first);
        assert_eq!(
            result.settle::<ResultReviewRelayResultWire>(
                Err(ServerFnError::new(crate::command::CONFLICT)),
                RESULT_CONFLICT_TEXT
            ),
            None
        );
        first
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(
        html.contains(&format!(
            "<p id=\"client-result-relay-error\" role=\"alert\">{RESULT_CONFLICT_TEXT}</p>"
        )),
        "{html}"
    );
    assert!(!html.contains("client-result-relay-recovery"), "{html}");
    assert!(!html.contains("role=\"status\""), "{html}");
    dom.in_runtime(|| {
        let mut reload = probe.reload;
        reload += 1;
    });
    settle_dom(&mut dom);
    dom.in_runtime(|| {
        let mut retry = result.retry;
        assert_eq!(
            retry.read().request,
            None,
            "the reload forgot the conflicted command"
        );
        let fresh = retry
            .write()
            .submit(1, |_| result_request(1, None))
            .expect("sent");
        assert_ne!(fresh.command_id, first.command_id);
    });
    assert_eq!(RESULT_CONFLICT_TEXT, "Not recorded: the official content, the topic or the client relay changed. Reload the client relay and preview the current official version again.");
    // The other client relay commands keep their own conflict line.
    assert_eq!(
        <RecordClientQuestionRelayedWire as RelayCommand>::CONFLICT,
        CONFLICT_TEXT
    );
    assert_eq!(
        failure_text(
            &failure(&ServerFnError::new("not found")),
            RESULT_CONFLICT_TEXT
        )
        .as_deref(),
        Some("Topic unavailable")
    );
}
