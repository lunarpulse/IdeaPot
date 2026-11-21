use super::*;
use crate::i18n::Text;
use crate::test_support::has_uuid;

const DAY: i64 = 86_400_000_000;
/// 1970-01-13 00:00 UTC.
const RELAYED: i64 = 12 * DAY;

fn topic() -> Uuid {
    Uuid::from_u128(7)
}

fn en(msg: Msg) -> String {
    Text::english().get(msg).into_owned()
}

fn render<P: Clone + 'static>(component: fn(P) -> Element, props: P) -> String {
    let mut dom = VirtualDom::new_with_props(component, props);
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

// ── Fixtures ───────────────────────────────────────────────────────────────

fn answer(statement: u64) -> ClientAnswerWire {
    ClientAnswerWire {
        statement,
        quote: format!("Yes, folder {statement} too."),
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

fn opinion(statement: u64) -> ClientOpinionWire {
    ClientOpinionWire {
        statement,
        quote: format!("Opinion {statement}: weekly is too slow."),
        speaker: "Mr. Lee".into(),
        channel: ClientChannelWire::Meeting,
        source_time_micros: 2 * DAY,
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

fn interpretation(claim: u128) -> ClientInterpretationWire {
    ClientInterpretationWire {
        claim_id: Uuid::from_u128(claim),
        version: 2,
        text: "Reads it as a monthly need.".into(),
        state: "Fact".into(),
        author: "owner".into(),
        cited_version: None,
    }
}

fn question(n: u64, answers: Vec<ClientAnswerWire>) -> ClientQuestionWire {
    ClientQuestionWire {
        question: n,
        text: format!("Does the pilot include folder {n}?"),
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

fn relayed(relay: u64) -> ClientQuestionRelayWire {
    ClientQuestionRelayWire {
        relay,
        channel: ClientChannelWire::Email,
        relayed_on_micros: DAY,
        relayer: "owner".into(),
        topic_version: 4,
        recorded_at_micros: 3_000_000,
    }
}

fn no_response(k: u64) -> ClientNoResponseWire {
    ClientNoResponseWire {
        no_response: k,
        relay: 1,
        checked_on_micros: 2 * DAY,
        reason: "No reply yet.".into(),
        recorder: "owner".into(),
        topic_version: 4,
        recorded_at_micros: 3_000_000,
    }
}

fn empty_read() -> ClientRelayWire {
    ClientRelayWire {
        schema_version: 1,
        topic_version: 4,
        read_at_micros: 5_000_000,
        questions: vec![],
        context_targets: ClientContextCandidatesWire::default(),
        opinions: vec![],
        official: None,
        result_relays: vec![],
        latest_client_review: None,
        review_evidence_candidates: vec![],
    }
}

/// Question 2 relayed with no answer, question 1 answered (statement 1,
/// interpreted once, corrected once); opinion 2 and a later statement 3
/// superseding it; official version 1 relayed once with no response.
fn rich_read() -> ClientRelayWire {
    let mut waiting = question(2, vec![]);
    waiting.status = ClientQuestionStatusWire::Relayed;
    waiting.relays = vec![relayed(1), relayed(2)];
    waiting.no_responses = vec![no_response(1)];
    let mut said = answer(1);
    said.interpretations = vec![interpretation(40)];
    said.corrections = vec![ClientCorrectionWire {
        version: 2,
        reason: "Misheard.".into(),
        corrected_by: "owner".into(),
        corrected_at_micros: 9_000_000,
        context_topic_version: None,
        previous: ClientWordingWire {
            version: 1,
            quote: "Yes, folder one.".into(),
            speaker: "Ms. Han".into(),
            channel: ClientChannelWire::Call,
            source_time_micros: DAY,
        },
    }];
    let mut earlier = opinion(2);
    earlier.superseded_by = Some(3);
    let mut later = opinion(3);
    later.supersedes = Some(ClientSupersedesWire {
        statement: 2,
        context_topic_version: None,
    });
    let mut read = empty_read();
    read.questions = vec![waiting, question(1, vec![said])];
    read.opinions = vec![later, earlier];
    read.official = Some(ClientRelayOfficialWire {
        official_version: 1,
        wording_version: 2,
        topic_version: 6,
        wording: "Archive every folder monthly.".into(),
        conditions: None,
        uncertainty: None,
        agreement: None,
        officialized_at_micros: 10 * DAY,
    });
    read.result_relays = vec![ResultRelayWire {
        result_relay: 1,
        official_version: 1,
        wording_version: 2,
        official_topic_version: 6,
        agreement: None,
        currency: ResultRelayCurrencyWire::Current,
        wording: "Archive every folder monthly.".into(),
        conditions: None,
        uncertainty: None,
        channel: ClientChannelWire::Email,
        relayed_on_micros: RELAYED,
        relayer: "consultant".into(),
        topic_version: 7,
        recorded_at_micros: RELAYED + 5_000_000,
        reviews: vec![],
    }];
    read
}

// ── The screen in a test frame ─────────────────────────────────────────────

#[derive(Clone, PartialEq)]
struct AreaProps {
    read: Option<ClientRelayWire>,
    failed: bool,
    official: bool,
    text: Text,
}

#[component]
fn AreaHarness(props: AreaProps) -> Element {
    use_context_provider(|| props.text.locale());
    let data = crate::form::tests::fixtures::topic_data(vec![]);
    crate::test_support::provide_frame_artifacts(
        &data,
        crate::test_support::FrameReads {
            client_relay: props.read.clone(),
            client_relay_failed: props.failed,
            ..Default::default()
        },
    );
    if props.official {
        let mut view = use_context::<TopicContext>().view;
        use_hook(move || view.set(crate::context_header::ContentView::Official));
    }
    rsx! { ClientRelayArea { topic_id: topic().to_string() } }
}

fn render_area_with(read: Option<ClientRelayWire>, failed: bool, text: Text) -> String {
    let mut dom = VirtualDom::new_with_props(
        AreaHarness,
        AreaProps {
            read,
            failed,
            official: false,
            text,
        },
    );
    crate::test_support::provide_frame_roots(&mut dom);
    dom.rebuild_in_place();
    for _ in 0..4 {
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
    }
    dioxus_ssr::render(&dom)
}

fn render_area(read: ClientRelayWire) -> String {
    render_area_with(Some(read), false, Text::english())
}

fn section<'a>(html: &'a str, start: &str, end: &str) -> &'a str {
    let from = html
        .find(start)
        .unwrap_or_else(|| panic!("{start}: {html}"));
    let to = from
        + html[from..]
            .find(end)
            .unwrap_or_else(|| panic!("{end}: {html}"));
    &html[from..to]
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

/// The server-side rendering of an apostrophe and a double quote.
fn esc(text: &str) -> String {
    text.replace('\'', "&#39;").replace('"', "&#34;")
}

/// No article, no identifier and no status or alert before any action.
fn assert_quiet(html: &str) {
    for absent in ["<article", "role=\"status\"", "role=\"alert\"", "00000000-"] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

/// The heading and the no-interpretation line that end statement `s`'s
/// records, before its commands.
fn no_interpretation(s: u64) -> String {
    format!("<h4 id=\"client-statement-{s}-interpretations-heading\" class=\"type-label\">Team interpretations</h4><p id=\"client-statement-{s}-interpretations-none\" data-record-kind=\"no_team_interpretation\">No team interpretation recorded</p>")
}

/// Answer `statement` in two lines of the client's words.
fn spoken(statement: u64) -> ClientAnswerWire {
    let mut said = answer(statement);
    said.quote = format!("Yes, folder {statement} too.\nAll of them.");
    said
}

/// The question's own item, up to the end of the question list.
fn whole_question(html: &str, n: u64) -> &str {
    section(
        html,
        &format!("<li id=\"client-question-{n}\""),
        "</li></ol>",
    )
}

fn unconfirmed_lines(n: u64, stage: &str) -> String {
    format!("<p id=\"client-question-{n}-status\" data-record-kind=\"no_answer_recorded\">No client answer recorded</p><p id=\"client-question-{n}-unconfirmed\" data-record-kind=\"client_unconfirmed\">Unconfirmed by client</p><p id=\"client-question-{n}-stage\">{stage}</p>")
}

const NOT_MARKED: &str = "Not marked as changing the existing context.";
const NO_CANDIDATES: &str = "This topic has no claims, invariants or decision to mark yet.";

// ── The summary ────────────────────────────────────────────────────────────

#[test]
fn the_summary_leads_and_keeps_waiting_questions_and_uninterpreted_statements() {
    let html = render_area(rich_read());
    let body = section(
        &html,
        "class=\"client-relay__body\"",
        "id=\"client-questions\"",
    );
    // The summary is the body's first child, before every record.
    assert!(
        body.contains("data-topic-version=\"4\"><section id=\"relay-summary\""),
        "{body}"
    );
    assert_in_order(
        body,
        &[
            &en(Msg::RelayCounts {
                questions: 2,
                unconfirmed: 1,
                no_response: 0,
                statements: 2,
            }),
            &en(Msg::WaitingHeading),
            "<ul id=\"relay-waiting\"",
            "href=\"#client-question-2\"",
            &en(Msg::WaitingLine {
                question: 2,
                stage: en(Msg::StageRelayed),
            }),
            &esc(&en(Msg::RelaySources {
                statements: 3,
                interpretations: 1,
                uninterpreted: 2,
            })),
            "id=\"relay-summary-review\" data-client-review=\"relayed\"",
            "<p id=\"client-relay-boundary\">",
        ],
    );
    // The answered question is not waiting.
    assert!(!body.contains("#client-question-1"), "{body}");
    let model = relay_summary_of(&rich_read());
    assert_eq!(model.waiting, vec![(2, Msg::StageRelayed)]);
    // The counts sentence is the overview's: the superseded opinion 2 is
    // not a current statement there (as the summary read counts), while the
    // sources line keeps all three statements in the client's words.
    assert_eq!((model.current_statements, model.statements), (2, 3));
    let all = en(Msg::RelayCounts {
        questions: 2,
        unconfirmed: 1,
        no_response: 0,
        statements: 3,
    });
    assert!(!body.contains(&all), "{body}");
}

#[test]
fn the_summary_counts_only_what_the_read_holds() {
    let html = render_area(empty_read());
    for sentence in [
        en(Msg::RelayCountsNone),
        en(Msg::NothingWaiting),
        esc(&en(Msg::RelaySources {
            statements: 0,
            interpretations: 0,
            uninterpreted: 0,
        })),
        en(Msg::NoOfficialToRelay),
    ] {
        assert!(html.contains(&sentence), "{sentence}: {html}");
    }
    assert!(!html.contains("id=\"relay-waiting\""), "{html}");
    // Positive control: a read with records says their counts instead.
    let rich = render_area(rich_read());
    assert!(!rich.contains(&en(Msg::RelayCountsNone)), "{rich}");
    assert!(!rich.contains(&en(Msg::NothingWaiting)), "{rich}");
}

#[test]
fn the_client_relay_area_holds_exactly_one_reflected_cursor() {
    let html = render_area(rich_read());
    let area = &html[html.find("<section id=\"client-relay\"").expect("the area")..];
    assert_eq!(area.matches("data-reflected-cursor=").count(), 1, "{area}");
    assert!(area.contains("data-reflected-cursor=\"c6\""), "{area}");
    assert!(area.contains("data-area=\"client-relay\""), "{area}");
    assert!(area.contains("data-component=\"client-relay\""), "{area}");
    // Before the first read: the loading line and no cursor; a failed first
    // read says so with a way to read again.
    let loading = render_area_with(None, false, Text::english());
    assert!(loading.contains(&en(Msg::ClientRelayLoading)), "{loading}");
    assert!(!loading.contains("data-reflected-cursor"), "{loading}");
    let failed = render_area_with(None, true, Text::english());
    assert!(failed.contains(&en(Msg::ClientRelayLoadFailed)), "{failed}");
    assert!(failed.contains(&en(Msg::ReadAgain)), "{failed}");
    // No surface code and no storage word of the old screen, every form
    // included (the result relays' response forms too).
    let scanned = render_area(rich_read());
    for form in [
        crate::client_relay_forms::correct_base(1),
        crate::client_relay_forms::review_base(1),
    ] {
        assert!(
            scanned.contains(&format!("id=\"{form}-form-element\"")),
            "{form}: {scanned}"
        );
    }
    for html in [scanned, loading, failed] {
        for word in [
            "(S-",
            "Reload client relay",
            "Retry client relay",
            "Read at",
            "← Topic",
            "again to confirm",
        ] {
            assert!(!html.contains(word), "{word}: {html}");
        }
    }
}

#[test]
fn relay_records_and_earlier_wordings_are_on_demand_and_interpretations_are_not() {
    let html = render_area(rich_read());
    let question = section(
        &html,
        "<li id=\"client-question-2\"",
        "<li id=\"client-question-1\"",
    );
    let history = section(
        question,
        "<details id=\"client-question-2-history\"",
        "</details>",
    );
    assert!(
        history.contains("data-component=\"detail-disclosure\""),
        "{history}"
    );
    assert!(!history.contains(" open"), "{history}");
    assert!(
        history.contains(&en(Msg::RelayHistory { count: 3 })),
        "{history}"
    );
    for inside in [
        "id=\"client-question-relay-1\"",
        "id=\"client-question-relay-2\"",
        "id=\"client-question-no-response-1\"",
    ] {
        assert!(history.contains(inside), "{inside}: {history}");
    }
    let statement = section(
        &html,
        "<li id=\"client-statement-1\"",
        "id=\"client-statement-1-interpretations-heading\"",
    );
    let earlier = section(
        statement,
        "<details id=\"client-statement-1-earlier\"",
        "</details>",
    );
    assert!(
        earlier.contains(&en(Msg::EarlierWordings { count: 1 })),
        "{earlier}"
    );
    assert!(
        earlier.contains("id=\"client-statement-1-correction-2\""),
        "{earlier}"
    );
    // The current wording's line and the interpretation are in the default
    // view, outside any disclosure.
    let corrected = statement
        .find("id=\"client-statement-1-corrected\"")
        .expect("corrected line");
    assert!(
        corrected < statement.find("<details").expect("disclosure"),
        "{statement}"
    );
    let interpretations = section(&html, "id=\"client-statement-1-interpretations\"", "</ul>");
    assert!(!interpretations.contains("<details"), "{interpretations}");
    assert!(
        interpretations.contains("data-record-kind=\"team_interpretation\""),
        "{interpretations}"
    );
    // A question without relay records has no disclosure at all.
    let answered = section(&html, "<li id=\"client-question-1\"", "</li></ol>");
    assert!(
        !answered.contains("client-question-1-history"),
        "{answered}"
    );
}

#[test]
fn client_words_and_team_interpretations_keep_their_fixed_labels_and_record_kinds() {
    let html = render_area(rich_read());
    for present in [
        format!(
            "data-record-kind=\"team_question\">{}</p>",
            en(Msg::TeamQuestionLabel)
        ),
        format!(
            "data-record-kind=\"no_answer_recorded\">{}</p>",
            en(Msg::NoAnswerLabel)
        ),
        format!(
            "data-record-kind=\"client_unconfirmed\">{}</p>",
            en(Msg::UnconfirmedLabel)
        ),
        "data-record-kind=\"client_answer\"".to_owned(),
        "data-record-kind=\"client_opinion\"".to_owned(),
        format!(">{}</p>", en(Msg::ClientAnswerLabel)),
        format!(">{}</p>", en(Msg::ClientOpinionLabel)),
        format!(">{}</p>", en(Msg::TeamInterpretationLabel)),
        "data-record-kind=\"superseded_client_statement\"".to_owned(),
        "data-record-kind=\"corrected_client_statement\"".to_owned(),
        "data-record-kind=\"result_relayed\"".to_owned(),
        "data-record-kind=\"no_client_response\"".to_owned(),
    ] {
        assert!(html.contains(&present), "{present}: {html}");
    }
    // The team's interpretation is apart from the client's words: its own
    // item under the statement, after the quote.
    let statement = section(&html, "<li id=\"client-statement-1\"", "</ul>");
    let quote = statement
        .find("class=\"relay-record__quote\"")
        .expect("quote");
    let team = statement
        .find("relay-record__interpretation")
        .expect("interpretation");
    assert!(quote < team, "{statement}");
}

#[test]
fn migrated_lines_keep_their_text_order_and_separators() {
    let html = render_area(rich_read());
    for line in [
        "<p id=\"client-question-2-by\">Written by consultant at Topic v4 · 1970-01-01 00:00:02 UTC</p>",
        "<p id=\"client-question-relay-1-source\">Relay 1: relayed by owner · Email · relayed on 1970-01-02 UTC</p>",
        "<p id=\"client-question-relay-1-recorded\">Recorded at Topic v4 · 1970-01-01 00:00:03 UTC</p>",
        "<p id=\"client-question-no-response-1-source\">Checked on 1970-01-03 UTC for relay 1 · recorded by owner at Topic v4 · 1970-01-01 00:00:03 UTC</p>",
        "<p id=\"client-statement-1-source\">Said by Ms. Han, client PM · Email · said on 1970-01-02 UTC</p>",
        "<p id=\"client-statement-1-recorder\">Recorded by owner at Topic v4 · 1970-01-01 00:00:03 UTC</p>",
        "<p id=\"client-statement-1-correction-2-by\">Wording v2 replaced v1 · corrected by owner · 1970-01-01 00:00:09 UTC</p>",
        "<p id=\"client-statement-1-interpretation-1-by\">Fact · Written by owner · claim v2</p>",
        "<p id=\"client-result-relay-1-version\">Official version 1 · Decision wording v2 · Topic v6</p>",
        "<p id=\"client-result-relay-1-source\">Relay 1: relayed by consultant · Email · relayed on 1970-01-13 UTC</p>",
    ] {
        assert!(html.contains(line), "{line}: {html}");
    }
    // The question's lines keep their order: label, number, text, author,
    // history, status, stage.
    assert_in_order(
        &html,
        &[
            "id=\"client-question-2-kind\"",
            "Question 2",
            "id=\"client-question-2-text\"",
            "id=\"client-question-2-by\"",
            "id=\"client-question-2-history\"",
            "id=\"client-question-2-status\"",
            "id=\"client-question-2-unconfirmed\"",
            "id=\"client-question-2-stage\"",
        ],
    );
}

#[test]
fn nothing_the_area_renders_names_an_identifier_beyond_the_topics() {
    let html = render_area(rich_read());
    let claim = Uuid::from_u128(40);
    // The interpretation's claim is named by its pseudonym, never by its id.
    assert!(
        html.contains(&format!("#{}", crate::form::record_anchor("claim", &claim))),
        "{html}"
    );
    assert!(!html.contains(&claim.to_string()), "{html}");
    let stripped = html.replace(&topic().to_string(), "topic");
    let area = &stripped[stripped.find("<section id=\"client-relay\"").expect("area")..];
    assert!(!has_uuid(area), "{area}");
}

#[test]
fn links_move_through_the_router_and_name_no_surface_code() {
    let html = render_area(rich_read());
    let link = section(
        &html,
        "id=\"client-statement-1-interpretation-1-claim\"",
        "</a>",
    );
    assert!(
        link.contains(&format!(
            "href=\"/topics/{}/evidence#{}\"",
            topic(),
            crate::form::record_anchor("claim", &Uuid::from_u128(40))
        )),
        "{link}"
    );
    assert!(link.contains(&en(Msg::OpenClaim)), "{link}");
    let html = render_area(rich_read());
    for absent in ["(S-02)", "(S-09)", "(S-11)", "Open the claim"] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    // The statement and response addresses carry the client relay path, so
    // a link from another screen moves through the router to this one.
    assert_eq!(
        crate::client_relay::client_statement_href(topic(), 3),
        format!("/topics/{}/client-relay#client-statement-3", topic())
    );
    assert_eq!(
        crate::topic_links::anchor_area("client-review-2", crate::workspace_nav::Area::Overview),
        crate::workspace_nav::Area::ClientRelay
    );
}

/// The screen with a rich read, in `text`'s locale (for the locale tests).
pub(crate) fn render_area_in(text: Text) -> String {
    render_area_with(Some(rich_read()), false, text)
}

// ── The overview's line ────────────────────────────────────────────────────

#[derive(Clone, PartialEq)]
struct LineProps {
    summary: Option<ClientRelaySummaryWire>,
    failed: bool,
    text: Text,
}

#[component]
fn LineHarness(props: LineProps) -> Element {
    use_context_provider(|| props.text.locale());
    rsx! {
        ul {
            AreaStatusRelayLine { summary: props.summary.map(Rc::new), failed: props.failed,
                a { id: "client-relay-link", "Open Client relay" }
            }
        }
    }
}

/// The overview's client relay line with official content relayed and no
/// response yet, in `text`'s locale (for the locale tests).
pub(crate) fn render_line_in(text: Text) -> String {
    render(
        LineHarness,
        LineProps {
            summary: Some(summary_read(Some(ClientRelaySummaryOfficialWire {
                official_version: 1,
                latest_client_relay: None,
                latest_client_review: None,
            }))),
            failed: false,
            text,
        },
    )
}

fn summary_read(official: Option<ClientRelaySummaryOfficialWire>) -> ClientRelaySummaryWire {
    ClientRelaySummaryWire {
        schema_version: 1,
        topic_version: 4,
        read_at_micros: 0,
        questions: 2,
        unconfirmed_questions: 2,
        no_response_questions: 1,
        statements: 3,
        official,
    }
}

#[test]
fn the_area_status_has_a_client_relay_line_with_counts_review_and_a_way_in() {
    let line = |summary, failed| {
        render(
            LineHarness,
            LineProps {
                summary,
                failed,
                text: Text::english(),
            },
        )
    };
    let loaded = line(Some(summary_read(None)), false);
    assert!(
        loaded.contains("<li id=\"client-relay-summary\" data-component=\"client-relay-summary\">"),
        "{loaded}"
    );
    assert!(loaded.contains("Client questions: 2 kept · 2 unconfirmed by client · 1 with no response recorded (not an answer, agreement or acceptance). Client statements recorded: 3."), "{loaded}");
    assert!(!loaded.contains("client-relay-summary-review"), "{loaded}");
    assert!(loaded.contains("id=\"client-relay-link\""), "{loaded}");
    // Nothing recorded yet: the line says so, apart from the counts.
    let empty = line(
        Some(ClientRelaySummaryWire {
            questions: 0,
            unconfirmed_questions: 0,
            no_response_questions: 0,
            statements: 0,
            ..summary_read(None)
        }),
        false,
    );
    assert!(empty.contains(&en(Msg::RelayCountsNone)), "{empty}");
    assert!(!empty.contains("Client questions:"), "{empty}");
    assert!(!empty.contains("client-relay-summary-review"), "{empty}");
    assert!(empty.contains("id=\"client-relay-link\""), "{empty}");
    // A failed refresh keeps the counts it had and says nothing of it here.
    assert_eq!(line(Some(summary_read(None)), true), loaded);
    // With official content, the review line too.
    let reviewed = line(
        Some(summary_read(Some(ClientRelaySummaryOfficialWire {
            official_version: 1,
            latest_client_relay: None,
            latest_client_review: None,
        }))),
        false,
    );
    assert!(
        reviewed.contains(&en(Msg::ReviewLineNotRelayed {
            official_version: 1
        })),
        "{reviewed}"
    );
    assert!(
        reviewed.contains("data-client-review=\"not_relayed\""),
        "{reviewed}"
    );
    // Before the summary read and after a failed one: the waiting line or
    // the failure, and the way in all the same.
    let loading = line(None, false);
    assert!(loading.contains(&en(Msg::RelayStatusLoading)), "{loading}");
    let failed = line(None, true);
    assert!(failed.contains(&en(Msg::RelayStatusFailed)), "{failed}");
    for html in [&loading, &failed] {
        assert!(html.contains("id=\"client-relay-link\""), "{html}");
        assert!(!html.contains("Client questions:"), "{html}");
    }
    // As before the move: the waiting line is announced by no role, the
    // failure is an alert, and a line with counts announces nothing.
    assert!(
        failed.contains(&format!(
            "<span id=\"client-relay-summary-failed\" role=\"alert\">{}</span>",
            en(Msg::RelayStatusFailed)
        )),
        "{failed}"
    );
    assert!(
        loading.contains(&format!(
            "<span id=\"client-relay-summary-loading\">{}</span>",
            en(Msg::RelayStatusLoading)
        )),
        "{loading}"
    );
    for html in [&loading, &loaded] {
        assert!(!html.contains("role="), "{html}");
    }
}

/// The review sentences of the overview's line and of the screen's summary:
/// none, a response to the current official version, and one to a past
/// version (the current version's relay line, then the past sentence).
#[test]
fn the_overview_line_and_the_summary_say_current_and_past_client_reviews() {
    let current = review_latest(
        1,
        1,
        ClientReviewOutcomeWire::Accepted,
        ResultRelayCurrencyWire::Current,
    );
    let past = review_latest(
        2,
        1,
        ClientReviewOutcomeWire::ChangeRequested,
        ResultRelayCurrencyWire::Replaced {
            current_official_version: 2,
        },
    );
    for (version, review, value, past_value, sentence) in [
        (
            1,
            None,
            "not_relayed",
            None,
            "Client review: official version 1 has not been relayed to the client — no client response recorded.",
        ),
        (
            1,
            Some(current),
            "accepted",
            None,
            "Client review: the client accepted official version 1 (response 1 to relay 1, said on 1970-01-13 UTC).",
        ),
        (
            2,
            Some(past),
            "not_relayed",
            Some("change_requested"),
            "Client requested changes to past official version 1 (response 2, said on 1970-01-13 UTC)",
        ),
    ] {
        let (_, _, line) =
            client_review_status(Text::english(), version, None, review.as_ref());
        let line = esc(&en(line));
        assert!(line.contains(&esc(sentence)), "{line}");
        let attrs = match past_value {
            Some(past) => format!("data-client-review=\"{value}\" data-past-client-review=\"{past}\""),
            None => format!("data-client-review=\"{value}\""),
        };
        let overview = render(
            LineHarness,
            LineProps {
                summary: Some(summary_read(Some(ClientRelaySummaryOfficialWire {
                    official_version: version,
                    latest_client_relay: None,
                    latest_client_review: review,
                }))),
                failed: false,
                text: Text::english(),
            },
        );
        assert!(
            overview.contains(&format!(
                "<span id=\"client-relay-summary-review\" {attrs}>{line}</span>"
            )),
            "{overview}"
        );
        // The official view's own review line is not repeated here.
        assert!(!overview.contains("official-client-review"), "{overview}");
        let mut read = reviewed(Some(official_at(version, None)), vec![]);
        read.latest_client_review = review;
        let area = render_area(read.clone());
        let summary = format!("<p id=\"relay-summary-review\" {attrs}>{line}</p>");
        assert!(area.contains(&summary), "{area}");
        // A failed refresh keeps the summary the screen had.
        let refreshed = render_area_with(Some(read), true, Text::english());
        assert!(refreshed.contains(&summary), "{refreshed}");
        assert!(
            refreshed.contains(section(&area, "<p id=\"relay-summary-counts\"", "</p>")),
            "{refreshed}"
        );
    }
}

// ── Moved sentence tests ───────────────────────────────────────────────────

const UNDER_RECONSIDERATION: OfficialAgreementStateWire =
    OfficialAgreementStateWire::UnderReconsideration {
        reconsideration: 1,
        since_topic_version: 7,
    };
const NOT_CURRENT: OfficialAgreementStateWire = OfficialAgreementStateWire::NotCurrent {
    agreed_topic_version: 6,
};

#[test]
fn every_client_review_line_says_no_client_response_is_recorded_and_the_boundary() {
    let t = crate::i18n::Text::english();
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
            (2, None, "not_relayed", "Client review: official version 2 has not been relayed to the client — no client response recorded. Internal agreement and client acceptance are separate."),
            (2, Some(latest(3, 1, None, ResultRelayCurrencyWire::Replaced { current_official_version: 2 })), "not_relayed", "Client review: official version 2 has not been relayed to the client; the last relay was of official version 1 on 1970-01-13 UTC (relay 3) — no client response recorded. Internal agreement and client acceptance are separate."),
            (1, Some(latest(1, 1, None, ResultRelayCurrencyWire::Current)), "relayed", "Client review: official version 1 relayed to the client on 1970-01-13 UTC (relay 1) — no client response recorded. Internal agreement and client acceptance are separate."),
            (1, Some(latest(2, 1, Some(UNDER_RECONSIDERATION), ResultRelayCurrencyWire::Current)), "relayed", "Client review: official version 1 relayed to the client on 1970-01-13 UTC (relay 2) as under reconsideration 1 — no client response recorded. Internal agreement and client acceptance are separate."),
            (1, Some(latest(2, 1, Some(NOT_CURRENT), ResultRelayCurrencyWire::Current)), "relayed", "Client review: official version 1 relayed to the client on 1970-01-13 UTC (relay 2) — no client response recorded. Internal agreement and client acceptance are separate."),
            (1, Some(latest(1, 1, None, ResultRelayCurrencyWire::ReconsideredSince { reconsideration: 1, since_topic_version: 7 })), "relayed_before_reconsideration", "Client review: official version 1 was relayed to the client on 1970-01-13 UTC (relay 1), before reconsideration 1 opened — no client response recorded. Internal agreement and client acceptance are separate."),
        ];
    for (current, latest, review, line) in cases {
        let (attr, msg) = client_review_line(current, latest.as_ref(), &t);
        let text = en(msg);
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
}

fn review_latest(
    review: u64,
    official_version: u64,
    outcome: ClientReviewOutcomeWire,
    currency: ResultRelayCurrencyWire,
) -> LatestClientReviewWire {
    LatestClientReviewWire {
        review,
        result_relay: 1,
        official_version,
        outcome,
        source_time_micros: RELAYED,
        currency,
    }
}

const OUTCOMES: [(ClientReviewOutcomeWire, &str, &str); 4] = [
    (
        ClientReviewOutcomeWire::Accepted,
        "accepted",
        "Client accepted official version 1",
    ),
    (
        ClientReviewOutcomeWire::ConditionallyAccepted,
        "conditionally_accepted",
        "Client accepted official version 1 with conditions",
    ),
    (
        ClientReviewOutcomeWire::NotAccepted,
        "not_accepted",
        "Client did not accept official version 1",
    ),
    (
        ClientReviewOutcomeWire::ChangeRequested,
        "change_requested",
        "Client requested changes to official version 1",
    ),
];

const BOUNDARY: &str = "Internal agreement and client acceptance are separate.";

#[test]
fn the_client_review_line_keeps_entry_7_without_a_response_and_never_merges_agreement() {
    let t = Text::english();
    let relay = OfficialClientRelayWire {
        result_relay: 1,
        official_version: 1,
        relayed_on_micros: RELAYED,
        agreement: None,
        currency: ResultRelayCurrencyWire::Current,
    };
    // Without a response: the entry 7 line, unchanged.
    let (value, line) = client_review_line(1, Some(&relay), &t);
    assert_eq!(
        client_review_status(t, 1, Some(&relay), None),
        (value, None, line)
    );
    // A response of the current version, in every outcome and currency.
    let words = [
        "the client accepted official version 1 (response 1 to relay 1, said on 1970-01-13 UTC).",
        "the client accepted official version 1 with conditions (response 1 to relay 1, said on 1970-01-13 UTC). The conditions are in the client relay.",
        "the client did not accept official version 1 (response 1 to relay 1, said on 1970-01-13 UTC).",
        "the client requested changes to official version 1 (response 1 to relay 1, said on 1970-01-13 UTC).",
    ];
    for ((outcome, value, _), said) in OUTCOMES.into_iter().zip(words) {
        let current = review_latest(1, 1, outcome, ResultRelayCurrencyWire::Current);
        let (attr, past, msg) = client_review_status(t, 1, Some(&relay), Some(&current));
        assert_eq!((attr, past), (value, None));
        assert_eq!(en(msg), format!("Client review: {said} {BOUNDARY}"));
        let since = review_latest(
            1,
            1,
            outcome,
            ResultRelayCurrencyWire::ReconsideredSince {
                reconsideration: 1,
                since_topic_version: 9,
            },
        );
        assert_eq!(
            en(client_review_status(t, 1, Some(&relay), Some(&since)).2),
            format!("Client review: {said} Official version 1 has been under reconsideration since Topic v9 (reconsideration 1). {BOUNDARY}")
        );
    }
    // A response of a past version: the entry 7 line of the current
    // version, then the past sentence; never an acceptance of version 2.
    let replaced = OfficialClientRelayWire {
        currency: ResultRelayCurrencyWire::Replaced {
            current_official_version: 2,
        },
        ..relay
    };
    let (entry7_value, entry7) = client_review_line(2, Some(&replaced), &t);
    let entry7 = en(entry7);
    let pasts = [
        "Client accepted past official version 1",
        "Client accepted past official version 1 with conditions",
        "Client did not accept past official version 1",
        "Client requested changes to past official version 1",
    ];
    for ((outcome, value, _), past) in OUTCOMES.into_iter().zip(pasts) {
        let review = review_latest(
            1,
            1,
            outcome,
            ResultRelayCurrencyWire::Replaced {
                current_official_version: 2,
            },
        );
        let (attr, past_attr, msg) = client_review_status(t, 2, Some(&replaced), Some(&review));
        assert_eq!((attr, past_attr), (entry7_value, Some(value)));
        let line = en(msg);
        assert_eq!(
            line,
            format!("{entry7} {past} (response 1, said on 1970-01-13 UTC) — the current official version 2 has not been reviewed by the client.")
        );
        assert!(!line.contains("accepted official version 2"), "{line}");
        assert_eq!(line.matches(BOUNDARY).count(), 1, "{line}");
    }
}

fn response(review: u64, outcome: ClientReviewOutcomeWire) -> ClientReviewWire {
    ClientReviewWire {
        review,
        outcome,
        conditions: (outcome == ClientReviewOutcomeWire::ConditionallyAccepted)
            .then(|| "After the audit.".into()),
        quote: "We accept it.".into(),
        speaker: "Ms. Han".into(),
        channel: ClientChannelWire::Meeting,
        source_time_micros: RELAYED,
        recorder: "consultant".into(),
        topic_version: 7,
        recorded_at_micros: RELAYED + 5_000_000,
        evidence: None,
        replaces: None,
        replaced_by: None,
        context_change: None,
    }
}

fn record(review: ClientReviewWire, currency: ResultRelayCurrencyWire) -> String {
    render(
        ReviewRecord,
        ReviewRecordProps {
            topic_id: topic(),
            official_version: 1,
            currency,
            review,
        },
    )
}

#[test]
fn each_outcome_renders_its_fixed_label_and_its_boundary_or_context_line() {
    for (outcome, value, label) in OUTCOMES {
        let html = record(response(1, outcome), ResultRelayCurrencyWire::Current);
        assert!(
            html.contains(&format!("data-review-outcome=\"{value}\"")),
            "{html}"
        );
        assert!(
            html.contains(&format!("<p id=\"client-review-1-outcome\">{label}</p>")),
            "{html}"
        );
        assert!(html.contains("<p id=\"client-review-1-kind\" class=\"relay-record__kind\">Client review response 1 (the client&#39;s words, recorded by the team)</p>"), "{html}");
        assert!(html.contains("<p id=\"client-review-1-source\">Said by Ms. Han · Meeting · said on 1970-01-13 UTC</p>"), "{html}");
        assert!(
            html.contains("<p id=\"client-review-1-evidence\">No evidence material cited.</p>"),
            "{html}"
        );
        let acceptance = matches!(
            outcome,
            ClientReviewOutcomeWire::Accepted | ClientReviewOutcomeWire::ConditionallyAccepted
        );
        assert_eq!(
            html.contains("client-review-1-boundary"),
            acceptance,
            "{html}"
        );
        assert_eq!(
            html.contains(&format!(
                "<p id=\"client-review-1-context\">{}</p>",
                en(Msg::NotMarkedLine)
            )),
            !acceptance,
            "{html}"
        );
        assert_eq!(
            html.contains("Conditions the client stated: After the audit."),
            outcome == ClientReviewOutcomeWire::ConditionallyAccepted
        );
        for absent in ["<article", "role=\"status\"", "role=\"alert\"", "00000000-"] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
    }
}

#[test]
fn replacements_evidence_bindings_and_marks_read_as_worded() {
    let mut later = response(2, ClientReviewOutcomeWire::ChangeRequested);
    later.replaces = Some(ClientReviewReplacesWire {
        review: 1,
        kind: ClientReviewReplacementKindWire::LaterResponse,
        reason: None,
    });
    later.replaced_by = Some(ClientReviewReplacedByWire {
        review: 3,
        kind: ClientReviewReplacementKindWire::Correction,
    });
    later.evidence = Some(ClientReviewEvidenceWire {
        title: "Client mail".into(),
        version: 1,
        current_version: 2,
        available: true,
    });
    later.context_change = Some(ClientContextChangeWire {
        topic_version: 9,
        targets: vec![ClientContextTargetWire {
            kind: ClientContextTargetKindWire::Decision,
            version: 1,
            text: "Ship the pilot".into(),
        }],
    });
    let html = record(
        later.clone(),
        ResultRelayCurrencyWire::Replaced {
            current_official_version: 2,
        },
    );
    for present in [
        "<p id=\"client-review-2-replaces\">The client&#39;s later response; it replaces response 1.</p>",
        "<p id=\"client-review-2-replaced\">Corrected in response 3 by the member who recorded it.</p>",
        "<p id=\"client-review-2-evidence\">Evidence: “Client mail” v1 — the material is now v2.</p>",
        "<p id=\"client-review-2-binding\">Past official version v1; current is v2. This response does not review the current official version.</p>",
        "<p id=\"client-review-2-context\">Changed the existing context at Topic v9. Marked as changed:</p>",
        "id=\"client-review-2-targets\"",
        "href=\"/topics/00000000-0000-0000-0000-000000000007/impact#impact-change-v9\"",
        "data-review-current=\"false\"",
    ] {
        assert!(html.contains(present), "{present}: {html}");
    }
    assert!(!html.contains("(S-09)"), "{html}");
    later.replaces = Some(ClientReviewReplacesWire {
        review: 1,
        kind: ClientReviewReplacementKindWire::Correction,
        reason: Some("Misheard.".into()),
    });
    later.replaced_by = Some(ClientReviewReplacedByWire {
        review: 3,
        kind: ClientReviewReplacementKindWire::LaterResponse,
    });
    later.evidence.as_mut().expect("evidence").available = false;
    let html = record(
        later,
        ResultRelayCurrencyWire::ReconsideredSince {
            reconsideration: 1,
            since_topic_version: 9,
        },
    );
    for present in [
        "Corrects the record of response 1. Reason: Misheard.",
        "Replaced by response 3: the client responded again.",
        "— the material has since been withdrawn or become unavailable.",
        "About official version 1, under reconsideration since Topic v9 (reconsideration 1).",
    ] {
        assert!(html.contains(present), "{present}: {html}");
    }
    let html = record(
        response(1, ClientReviewOutcomeWire::Accepted),
        ResultRelayCurrencyWire::Current,
    );
    assert!(
        html.contains("About official version 1, still the current official content."),
        "{html}"
    );
    assert!(html.contains("data-review-current=\"true\""), "{html}");
}

// ── The records and where their forms are (moved from `client_relay`) ──────

fn statement_item(html: &str, s: u64) -> &str {
    section(
        html,
        &format!("<li id=\"client-statement-{s}\""),
        &format!("id=\"client-statement-{s}-interpretations-heading\""),
    )
}

fn question_item(html: &str, n: u64) -> &str {
    let start = html
        .find(&format!("<li id=\"client-question-{n}\""))
        .unwrap_or_else(|| panic!("question {n}: {html}"));
    let rest = &html[start..];
    &rest[..rest
        .find(&format!("id=\"client-question-{n}-no-response-close\""))
        .unwrap_or(rest.len())]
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
    assert_eq!(
        route.to_string(),
        crate::client_relay::client_relay_href(topic())
    );
    assert_eq!(
        crate::client_relay::CLIENT_RELAY_KINDS,
        &[
            ideapot_wire::ChangeKind::Topic,
            ideapot_wire::ChangeKind::ClientRelay,
            ideapot_wire::ChangeKind::Claim,
            ideapot_wire::ChangeKind::Agreement,
            ideapot_wire::ChangeKind::Material
        ]
    );
}

#[test]
fn only_relay_and_agreement_refresh_the_summary() {
    assert_eq!(
        crate::client_relay::CLIENT_RELAY_SUMMARY_KINDS,
        &[
            ideapot_wire::ChangeKind::ClientRelay,
            ideapot_wire::ChangeKind::Agreement
        ]
    );
}

#[test]
fn an_empty_relay_states_the_boundary_offers_the_question_and_opinion_forms_and_lists_nothing() {
    let html = render_area(empty_read());
    assert_in_order(
        &html,
        &[
            "<p id=\"client-relay-boundary\">",
            "<div id=\"client-relay-actions\"",
            "id=\"client-question-toggle\"",
            &en(Msg::AskOpen),
            "id=\"client-question-form\"",
            &format!("aria-label=\"{}\"", en(Msg::PoseFormName)),
            &en(Msg::ClientQuestionField),
            &en(Msg::SaveQuestion),
            "id=\"client-opinion-toggle\"",
            &en(Msg::OpinionOpen),
            &format!("aria-label=\"{}\"", en(Msg::OpinionFormName)),
            &esc(&en(Msg::QuoteField)),
            &en(Msg::NoMarkCandidates),
            &en(Msg::RecordOpinion),
            "<p id=\"client-relay-context-boundary\">",
            "<section id=\"client-questions\"",
            &en(Msg::NoQuestions),
            "<section id=\"client-opinions\"",
            &en(Msg::NoOpinions),
        ],
    );
    // The forms open on demand: closed, hidden, nothing typed.
    assert!(
        section(&html, "id=\"client-question-toggle\"", ">").contains("aria-expanded=\"false\""),
        "{html}"
    );
    assert!(
        section(&html, "id=\"client-question-form\"", ">").contains("hidden"),
        "{html}"
    );
    for absent in [
        "<ol",
        "client-question-1",
        "client-statement-",
        "<blockquote",
        "role=\"alert\"",
        "<article",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    // The opinion form says what an opinion is.
    assert!(html.contains(&esc(&en(Msg::OpinionHelp))), "{html}");
    assert_eq!(
        en(Msg::OpinionHelp),
        "Record what the client said on their own, not as an answer to a kept question, in their own words. Your handle is shown as the recorder, and the record is visible to every topic member. The client has no account here: who said it is display text."
    );
    assert_eq!(en(Msg::NoOpinions), "No client opinions in this topic yet.");
}

#[test]
fn a_question_without_an_answer_carries_the_team_question_and_no_answer_labels() {
    let mut read = empty_read();
    read.questions = vec![question(1, vec![])];
    let html = render_area(read);
    let item = question_item(&html, 1);
    assert_in_order(
        item,
        &[
            "<li id=\"client-question-1\" data-question-status=\"no_answer_recorded\"",
            &format!("data-record-kind=\"team_question\">{}</p>", en(Msg::TeamQuestionLabel)),
            "Question 1",
            "<p id=\"client-question-1-text\" class=\"pre-wrap\">Does the pilot include folder 1?</p>",
            "<p id=\"client-question-1-by\">Written by consultant at Topic v4 · 1970-01-01 00:00:02 UTC</p>",
            &format!("<p id=\"client-question-1-status\" data-record-kind=\"no_answer_recorded\">{}</p>", en(Msg::NoAnswerLabel)),
            "id=\"client-answer-1-toggle\"",
            &esc(&en(Msg::AnswerOpen)),
            "id=\"client-answer-1-form-element\"",
            &esc(&en(Msg::QuoteField)),
            &en(Msg::SpeakerField),
            &en(Msg::ChannelField),
            &en(Msg::FormChooseExplicitly),
            "Meeting</option>",
            "Phone or video call</option>",
            "Email</option>",
            "Chat or message</option>",
            "Other channel</option>",
            &en(Msg::SaidOnField),
            &en(Msg::RecordAnswer),
        ],
    );
    for absent in [
        "client-question-1-answers",
        "client-statement-",
        "client_answer",
    ] {
        assert!(!item.contains(absent), "{absent}: {item}");
    }
    // The question itself is quiet before any action (the empty opinion
    // list after it is a shared status component).
    let own = whole_question(&html, 1);
    for absent in ["role=\"status\"", "role=\"alert\"", "<article"] {
        assert!(!own.contains(absent), "{absent}: {own}");
    }
    assert!(!own.contains(&en(Msg::ClientAnswerLabel)), "{own}");
}

#[test]
fn an_answered_question_lists_each_verbatim_answer_with_its_source_and_recorder() {
    let mut read = empty_read();
    read.questions = vec![question(1, vec![spoken(1), spoken(3)])];
    let html = render_area(read);
    assert_in_order(
        &html,
        &[
            "<li id=\"client-question-1\" data-question-status=\"answer_recorded\"",
            "<p id=\"client-question-1-kind\" class=\"relay-record__kind\" data-record-kind=\"team_question\">Team question (written by the team)</p>",
            "<p id=\"client-question-1-by\">Written by consultant at Topic v4 · 1970-01-01 00:00:02 UTC</p>",
            "<ul id=\"client-question-1-answers\"",
            "<li id=\"client-statement-1\" data-record-kind=\"client_answer\"",
            "<p id=\"client-statement-1-kind\" class=\"relay-record__kind\">Client answer (client statement, verbatim)</p>",
            "<blockquote id=\"client-statement-1-quote\" class=\"relay-record__quote\">Yes, folder 1 too.\nAll of them.</blockquote>",
            "<p id=\"client-statement-1-source\">Said by Ms. Han, client PM · Email · said on 1970-01-02 UTC</p>",
            "<p id=\"client-statement-1-recorder\">Recorded by owner at Topic v4 · 1970-01-01 00:00:03 UTC</p>",
            &format!("<p id=\"client-statement-1-context\">{NOT_MARKED}</p>"),
            // Every statement ends with the team's interpretations of it.
            &no_interpretation(1),
            // Answers in the order they were recorded, as read.
            "<li id=\"client-statement-3\" data-record-kind=\"client_answer\"",
            "<p id=\"client-statement-3-source\">Said by Ms. Han, client PM · Email · said on 1970-01-02 UTC</p>",
            "</li></ul>",
            // Another answer can still be recorded, after the answers.
            "id=\"client-answer-1-toggle\"",
            "Record the client&#39;s answer</button>",
        ],
    );
    let item = whole_question(&html, 1);
    for absent in [
        "client-question-1-status".to_owned(),
        "no_answer_recorded".to_owned(),
        en(Msg::NoAnswerLabel),
    ] {
        assert!(!item.contains(&absent), "{absent}: {item}");
    }
    assert_quiet(item);

    for (channel, text) in [
        (ClientChannelWire::Meeting, "Meeting"),
        (ClientChannelWire::Call, "Phone or video call"),
        (ClientChannelWire::Email, "Email"),
        (ClientChannelWire::Message, "Chat or message"),
        (ClientChannelWire::Other, "Other channel"),
    ] {
        let mut said = spoken(1);
        said.channel = channel;
        let mut read = empty_read();
        read.questions = vec![question(1, vec![said])];
        let html = render_area(read);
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
    let mut read = empty_read();
    read.questions = vec![question(2, vec![]), question(1, vec![answer(1)])];
    let html = render_area(read);
    assert_in_order(
        &html,
        &[
            "<ol id=\"client-questions-list\"",
            "<li id=\"client-question-2\" data-question-status=\"no_answer_recorded\"",
            "<li id=\"client-question-1\" data-question-status=\"answer_recorded\"",
            "<li id=\"client-statement-1\" data-record-kind=\"client_answer\"",
        ],
    );
    assert!(
        html.contains("<p id=\"client-question-2-status\" data-record-kind=\"no_answer_recorded\">No client answer recorded</p>"),
        "{html}"
    );
    // An answered question has no status line.
    assert!(!html.contains("client-question-1-status"), "{html}");
    assert!(!html.contains("client-questions-none"), "{html}");
    assert!(!html.contains("role=\"alert\""), "{html}");
}

#[test]
fn the_answer_form_offers_optional_marks_after_the_date_and_says_when_there_is_nothing_to_mark() {
    let mut read = empty_read();
    read.questions = vec![question(1, vec![])];
    let html = render_area(read);
    let id = "client-answer-1-changes";
    assert_in_order(
        &html,
        &[
            "Said on (UTC date)</label><input id=\"client-answer-1-said-on\"",
            &format!("<fieldset id=\"{id}\" class=\"choice-group\" data-component=\"input-control\" aria-describedby=\"{id}-hint\">"),
            &format!("<legend class=\"input-control__label\">{}</legend>", esc(&en(Msg::ChangesLegend))),
            &format!("<p id=\"{id}-hint\" class=\"input-control__hint\">{}</p>", esc(&en(Msg::ChangesHelp))),
            &format!("<p id=\"{id}-none\" class=\"type-meta\">{NO_CANDIDATES}</p>"),
            "</fieldset>",
            "<button id=\"client-answer-1-submit\"",
            "type=\"submit\"",
            "Record answer</button>",
        ],
    );
    let item = whole_question(&html, 1);
    assert!(!item.contains("type=\"checkbox\""), "{item}");
    assert!(!item.contains(&format!("{id}-error")), "{item}");
    assert_quiet(item);
    assert_eq!(
        en(Msg::ChangesLegend),
        "What the client's words change (optional)"
    );
    assert_eq!(
        en(Msg::ChangesHelp),
        "Mark only the records the client's words change. Marking any record advances the topic context: understanding checks and decision statements stop being current, the impact review lists the change, and an official decision goes under reconsideration. Leave everything unmarked if the answer changes nothing."
    );
    assert_eq!(en(Msg::NoMarkCandidates), NO_CANDIDATES);
}

#[test]
fn statements_say_whether_they_were_marked_and_a_marked_one_lists_its_records_and_links_to_s09() {
    let mut marked = spoken(2);
    marked.context_change = Some(ClientContextChangeWire {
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
    let mut read = empty_read();
    read.questions = vec![question(1, vec![spoken(1), marked])];
    let html = render_area(read);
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
            &format!("<a id=\"client-statement-2-impact\" class=\"link-control\" href=\"/topics/{}/impact#impact-change-v5\">Review the impact</a>", topic()),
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
    assert_eq!(en(Msg::NotMarkedLine), NOT_MARKED);
    // The only identifier is the topic's, in the impact link.
    let mut rest = html.as_str();
    while let Some(at) = rest.find("00000000-") {
        assert_eq!(&rest[at..at + 36], topic().to_string(), "{html}");
        rest = &rest[at + 36..];
    }
}

#[test]
fn opinions_are_listed_newest_first_with_their_own_label_after_the_questions() {
    let mut said = opinion(4);
    said.speaker = "Mr. Lee, client lead".into();
    let mut read = empty_read();
    read.questions = vec![question(1, vec![answer(1)])];
    read.opinions = vec![said, opinion(2)];
    let html = render_area(read);
    assert_in_order(
        &html,
        &[
            // The opinion form is one of the screen's main actions now,
            // before both lists.
            "id=\"client-opinion-toggle\"",
            &format!("aria-label=\"{}\"", en(Msg::OpinionFormName)),
            "Record opinion</button>",
            "<section id=\"client-questions\"",
            "<li id=\"client-statement-1\" data-record-kind=\"client_answer\"",
            "<p id=\"client-statement-1-kind\" class=\"relay-record__kind\">Client answer (client statement, verbatim)</p>",
            "</ol></section>",
            "<section id=\"client-opinions\" class=\"section stack\" aria-labelledby=\"client-opinions-heading\"",
            "<ol id=\"client-opinions-list\" class=\"item-list\">",
            "<li id=\"client-statement-4\" data-record-kind=\"client_opinion\" data-context-change=\"unmarked\"",
            "<p id=\"client-statement-4-kind\" class=\"relay-record__kind\">Client opinion (client statement, verbatim)</p>",
            "<blockquote id=\"client-statement-4-quote\" class=\"relay-record__quote\">Opinion 4: weekly is too slow.</blockquote>",
            "<p id=\"client-statement-4-source\">Said by Mr. Lee, client lead · Meeting · said on 1970-01-03 UTC</p>",
            "<p id=\"client-statement-4-recorder\">Recorded by consultant at Topic v4 · 1970-01-01 00:00:04 UTC</p>",
            &format!("<p id=\"client-statement-4-context\">{NOT_MARKED}</p>"),
            &no_interpretation(4),
            "<li id=\"client-statement-2\" data-record-kind=\"client_opinion\" data-context-change=\"unmarked\"",
            "<p id=\"client-statement-2-kind\" class=\"relay-record__kind\">Client opinion (client statement, verbatim)</p>",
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
        en(Msg::ClientOpinionLabel),
        "Client opinion (client statement, verbatim)"
    );
    assert_quiet(section(
        &html,
        "<section id=\"client-questions\"",
        "<section id=\"client-result-review\"",
    ));
}

#[test]
fn interpretations_list_each_citing_claim_apart_from_the_clients_words_and_link_to_s02() {
    let interpreted = |claim: u128, state: &str, author: &str| {
        let mut cited = interpretation(claim);
        cited.text = format!("Claim {claim} reads it as\na monthly need.");
        cited.state = state.into();
        cited.author = author.into();
        cited
    };
    let mut said = spoken(1);
    said.interpretations = vec![
        interpreted(10, "Conditional assumption", "owner"),
        interpreted(11, "Uncertainty", "a former member"),
    ];
    let mut read = empty_read();
    read.questions = vec![question(1, vec![said, spoken(3)])];
    let html = render_area(read);
    let id = "client-statement-1-interpretation";
    let t = topic();
    let (ten, eleven) = (
        crate::form::record_anchor("claim", &Uuid::from_u128(10)),
        crate::form::record_anchor("claim", &Uuid::from_u128(11)),
    );
    assert_in_order(
        &html,
        &[
            "<li id=\"client-statement-1\" data-record-kind=\"client_answer\"",
            "<p id=\"client-statement-1-kind\" class=\"relay-record__kind\">Client answer (client statement, verbatim)</p>",
            "<blockquote id=\"client-statement-1-quote\"",
            &format!("<p id=\"client-statement-1-context\">{NOT_MARKED}</p>"),
            "<h4 id=\"client-statement-1-interpretations-heading\" class=\"type-label\">Team interpretations</h4>",
            "<ul id=\"client-statement-1-interpretations\" class=\"item-list\">",
            &format!("<li id=\"{id}-1\" class=\"relay-record relay-record__interpretation\" data-record-kind=\"team_interpretation\">"),
            &format!("<p id=\"{id}-1-label\" class=\"relay-record__kind\">Team interpretation (written by the team, not a client statement)</p>"),
            &format!("<p id=\"{id}-1-text\" class=\"pre-wrap\">Claim 10 reads it as\na monthly need.</p>"),
            &format!("<p id=\"{id}-1-by\">Conditional assumption · Written by owner · claim v2</p>"),
            &format!("<a id=\"{id}-1-claim\" class=\"link-control\" href=\"/topics/{t}/evidence#{ten}\">Open claim</a></li>"),
            &format!("<li id=\"{id}-2\" class=\"relay-record relay-record__interpretation\" data-record-kind=\"team_interpretation\">"),
            &format!("<p id=\"{id}-2-label\" class=\"relay-record__kind\">Team interpretation (written by the team, not a client statement)</p>"),
            &format!("<p id=\"{id}-2-text\" class=\"pre-wrap\">Claim 11 reads it as\na monthly need.</p>"),
            &format!("<p id=\"{id}-2-by\">Uncertainty · Written by a former member · claim v2</p>"),
            &format!("<a id=\"{id}-2-claim\" class=\"link-control\" href=\"/topics/{t}/evidence#{eleven}\">Open claim</a></li></ul>"),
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
    // The only identifier is the topic's: the citing claims are named by
    // their pseudonyms.
    let allowed = topic().to_string();
    let mut rest = html.as_str();
    while let Some(at) = rest.find("00000000-") {
        assert_eq!(&rest[at..at + 36], allowed, "{html}");
        rest = &rest[at + 36..];
    }
    assert_eq!(
        en(Msg::TeamInterpretationLabel),
        "Team interpretation (written by the team, not a client statement)"
    );
    assert_eq!(en(Msg::NoInterpretation), "No team interpretation recorded");
}

#[test]
fn an_opinion_shows_its_interpretations_and_its_marks_like_an_answer() {
    let mut said = opinion(2);
    said.interpretations = vec![interpretation(10)];
    said.context_change = Some(ClientContextChangeWire {
        topic_version: 6,
        targets: vec![ClientContextTargetWire {
            kind: ClientContextTargetKindWire::Decision,
            version: 2,
            text: "Archive every folder".into(),
        }],
    });
    let mut read = empty_read();
    read.opinions = vec![said];
    let html = render_area(read);
    assert_in_order(
        &html,
        &[
            "<li id=\"client-statement-2\" data-record-kind=\"client_opinion\" data-context-change=\"marked\"",
            &format!(
                "<p id=\"client-statement-2-kind\" class=\"relay-record__kind\">{}</p>",
                en(Msg::ClientOpinionLabel)
            ),
            "<p id=\"client-statement-2-context\">Changed the existing context at Topic v6. Marked as changed:</p>",
            "<ul id=\"client-statement-2-targets\"",
            "id=\"client-statement-2-impact\"",
            "<ul id=\"client-statement-2-interpretations\"",
            "data-record-kind=\"team_interpretation\"",
            "<p id=\"client-statement-2-interpretation-1-by\">Fact · Written by owner · claim v2</p>",
            "id=\"client-statement-2-correct-toggle\"",
            "id=\"client-statement-2-later-toggle\"",
        ],
    );
    assert!(
        !html.contains("client-statement-2-interpretations-none"),
        "{html}"
    );
    assert!(!html.contains("<article"), "{html}");
}

#[test]
fn an_uncorrected_statement_keeps_its_records_and_ends_with_its_two_commands() {
    let mut read = empty_read();
    read.questions = vec![question(1, vec![spoken(1)])];
    let html = render_area(read);
    let id = "client-statement-1";
    let correct_help = esc(&en(Msg::CorrectHelp {
        recorder: "owner".into(),
    }));
    assert!(
        correct_help.contains("Only the member who recorded it (owner) can correct it."),
        "{correct_help}"
    );
    assert_in_order(
        &html,
        &[
            &format!("<li id=\"{id}\" data-record-kind=\"client_answer\" data-context-change=\"unmarked\" data-statement-version=\"1\" data-statement-state=\"current\" class=\"relay-record\" tabindex=\"-1\">"),
            &format!("<p id=\"{id}-kind\" class=\"relay-record__kind\">Client answer (client statement, verbatim)</p><blockquote id=\"{id}-quote\" class=\"relay-record__quote\">Yes, folder 1 too.\nAll of them.</blockquote>"),
            &format!("<p id=\"{id}-recorder\">Recorded by owner at Topic v4 · 1970-01-01 00:00:03 UTC</p><p id=\"{id}-context\">{NOT_MARKED}</p>"),
            &no_interpretation(1),
            &format!("<button id=\"{id}-correct-toggle\""),
            "Correct a transcription error</button>",
            &format!("<form id=\"{id}-correct-form-element\" aria-label=\"Correct this record\""),
            "Client&#39;s words (verbatim)</label>",
            "Who said it (client side)</label>",
            "Channel</label>",
            "Said on (UTC date)</label>",
            "Reason for the correction</label>",
            &format!("<p id=\"{id}-correct-note\" class=\"form-note\">{correct_help}</p>"),
            &format!("aria-describedby=\"{id}-correct-note\">Correct record</button>"),
            &format!("<button id=\"{id}-later-toggle\""),
            "Record a later statement</button>",
            &format!("<form id=\"{id}-later-form-element\" aria-label=\"Record what the client said later\""),
            &format!("<fieldset id=\"{id}-later-changes\""),
            &format!("<p id=\"{id}-later-changes-none\" class=\"type-meta\">{NO_CANDIDATES}</p>"),
            &format!("<p id=\"{id}-later-note\" class=\"form-note\">Record what the client said later that differs from statement 1. It becomes a new client statement that supersedes statement 1; statement 1 stays visible as what the client said earlier. Any topic member can record it.</p>"),
            &format!("aria-describedby=\"{id}-later-note\">Record later statement</button>"),
            "</li></ul>",
        ],
    );
    let item = section(&html, "<li id=\"client-statement-1\"", "</li></ul>");
    // Nothing about corrections or supersession, and no reason field in
    // the later form.
    for absent in [
        "-corrected",
        "-corrections",
        "-earlier",
        "-superseded",
        "-supersedes",
        "-stale",
        "data-statement-state=\"superseded\"",
    ] {
        assert!(!item.contains(absent), "{absent}: {item}");
    }
    assert_eq!(
        item.matches(&en(Msg::CorrectionReasonField)).count(),
        1,
        "{item}"
    );
    assert_quiet(item);
    assert_eq!(
        en(Msg::CorrectHelp {
            recorder: "tracer_consultant".into()
        }),
        "Correct a transcription error: what was written down differs from what the client said. Only the member who recorded it (tracer_consultant) can correct it. The earlier wording stays visible as a past version. If the client later said something different, use \"Record what the client said later\" instead."
    );
}

#[test]
fn the_correction_form_starts_from_the_current_wording() {
    let wording = |version: u64, quote: &str| ClientWordingWire {
        version,
        quote: quote.into(),
        speaker: "Ms. Han".into(),
        channel: ClientChannelWire::Call,
        source_time_micros: DAY,
    };
    let correction = |version: u64, previous: &str, context_topic_version| ClientCorrectionWire {
        version,
        reason: format!("Misheard v{}.", version - 1),
        corrected_by: "owner".into(),
        corrected_at_micros: 6_000_000,
        context_topic_version,
        previous: wording(version - 1, previous),
    };
    // Answer 1 corrected twice: its current wording is version 3.
    let mut said = spoken(1);
    said.corrections = vec![
        correction(2, "Yes, folder one.", Some(5)),
        correction(3, "Yes, folder 1.", None),
    ];
    let current = Statement::answer(&said);
    assert_eq!(current.version, 3);
    // The draft starts from the current wording, which is its baseline;
    // the later statement starts empty.
    use crate::form::FormSpec;
    assert_eq!(
        crate::client_relay_forms::CorrectSpec::initial(
            &crate::client_relay_forms::CorrectCtx::of(&current)
        ),
        crate::client_relay_forms::CorrectDraft {
            statement: 1,
            baseline: Some(current.wording()),
            quote: "Yes, folder 1 too.\nAll of them.".into(),
            speaker: "Ms. Han, client PM".into(),
            channel: "email".into(),
            said_on: "1970-01-02".into(),
            reason: String::new(),
        }
    );
    assert_eq!(
        crate::client_relay_forms::LaterSpec::initial(&1),
        crate::client_relay_forms::StatementDraft {
            target: 1,
            ..Default::default()
        }
    );
    let mut read = empty_read();
    read.questions = vec![question(1, vec![said])];
    let html = render_area(read);
    assert!(
        html.contains("<li id=\"client-statement-1\" data-record-kind=\"client_answer\" data-context-change=\"unmarked\" data-statement-version=\"3\""),
        "{html}"
    );
    let form = section(
        &html,
        "id=\"client-statement-1-correct-form-element\"",
        "</form>",
    );
    assert_in_order(
        form,
        &[
            "<textarea id=\"client-statement-1-correct-quote\" class=\"input-control__field\" value=\"Yes, folder 1 too.\nAll of them.\"",
            "<input id=\"client-statement-1-correct-speaker\" class=\"input-control__field\" type=\"text\" value=\"Ms. Han, client PM\"",
            "<select id=\"client-statement-1-correct-channel\" class=\"input-control__field\" value=\"email\"",
            "<option value=\"email\" selected",
            "<input id=\"client-statement-1-correct-said-on\" class=\"input-control__field\" type=\"text\" value=\"1970-01-02\"",
            "<textarea id=\"client-statement-1-correct-reason\" class=\"input-control__field\" value=\"\"",
        ],
    );
    let later = section(
        &html,
        "id=\"client-statement-1-later-form-element\"",
        "</form>",
    );
    for field in ["quote", "speaker", "channel", "said-on"] {
        let tag = section(
            later,
            &format!("id=\"client-statement-1-later-{field}\""),
            ">",
        );
        assert!(
            tag.trim_end_matches('/').ends_with("value=\"\""),
            "{field}: {later}"
        );
    }
}

#[test]
fn corrections_show_every_earlier_wording_in_version_order_with_its_reason_and_corrector() {
    let html = render_area(rich_read());
    let statement = statement_item(&html, 1);
    assert_in_order(
        statement,
        &[
            &format!("<p id=\"client-statement-1-corrected\" data-record-kind=\"corrected_client_statement\">{}</p>", en(Msg::CorrectedRecordLine { version: 2 })),
            "<details id=\"client-statement-1-earlier\"",
            "<ol id=\"client-statement-1-corrections\"",
            "<li id=\"client-statement-1-correction-2\"",
            "<p id=\"client-statement-1-correction-2-by\">Wording v2 replaced v1 · corrected by owner · 1970-01-01 00:00:09 UTC</p>",
            "Misheard.",
            "<blockquote id=\"client-statement-1-correction-2-previous-quote\" class=\"relay-record__quote\">Yes, folder one.</blockquote>",
        ],
    );
    // Two corrections: every earlier wording in version order, each with its
    // reason, its source and, when it advanced the context, the impact link.
    let mut said = rich_read().questions[1].answers[0].clone();
    said.corrections[0].context_topic_version = Some(5);
    said.corrections.push(ClientCorrectionWire {
        version: 3,
        reason: "Misheard v2.".into(),
        corrected_by: "owner".into(),
        corrected_at_micros: 9_000_000,
        context_topic_version: None,
        previous: ClientWordingWire {
            version: 2,
            quote: "Yes, folder 1.".into(),
            speaker: "Ms. Han".into(),
            channel: ClientChannelWire::Meeting,
            source_time_micros: 0,
        },
    });
    let mut read = empty_read();
    read.questions = vec![question(1, vec![said])];
    let html = render_area(read);
    let statement = statement_item(&html, 1);
    let id = "client-statement-1";
    assert_in_order(
        statement,
        &[
            &format!("<p id=\"{id}-corrected\" data-record-kind=\"corrected_client_statement\">{}</p>", en(Msg::CorrectedRecordLine { version: 3 })),
            &format!("<li id=\"{id}-correction-2\""),
            &format!("<p id=\"{id}-correction-2-by\">Wording v2 replaced v1 · corrected by owner · 1970-01-01 00:00:09 UTC</p>"),
            &format!("<p id=\"{id}-correction-2-reason\" class=\"pre-wrap\">{}</p>", en(Msg::ChangeReasonLine { reason: "Misheard.".into() })),
            &en(Msg::ClientEarlierWording { version: 1 }),
            &format!("<blockquote id=\"{id}-correction-2-previous-quote\" class=\"relay-record__quote\">Yes, folder one.</blockquote>"),
            &format!("<p id=\"{id}-correction-2-previous-source\">Said by Ms. Han · Phone or video call · said on 1970-01-02 UTC</p>"),
            &format!("<p id=\"{id}-correction-2-context\">{}</p>", en(Msg::CorrectionContextLine { topic_version: 5 })),
            &format!("id=\"{id}-correction-2-impact\""),
            &format!("href=\"/topics/{}/impact#impact-change-v5\"", topic()),
            &format!("<li id=\"{id}-correction-3\""),
            &format!("<p id=\"{id}-correction-3-by\">Wording v3 replaced v2 · corrected by owner · 1970-01-01 00:00:09 UTC</p>"),
            &format!("<p id=\"{id}-correction-3-reason\" class=\"pre-wrap\">{}</p>", en(Msg::ChangeReasonLine { reason: "Misheard v2.".into() })),
            &en(Msg::ClientEarlierWording { version: 2 }),
            &format!("<blockquote id=\"{id}-correction-3-previous-quote\" class=\"relay-record__quote\">Yes, folder 1.</blockquote>"),
            &format!("<p id=\"{id}-correction-3-previous-source\">Said by Ms. Han · Meeting · said on 1970-01-01 UTC</p>"),
        ],
    );
    assert!(!statement.contains("correction-3-context"), "{statement}");
    // Only an advancing correction links to the impact.
    assert!(!statement.contains("correction-3-impact"), "{statement}");
    // The statement itself is at wording v3, with its own source and
    // recorder; its marks and interpretations follow the corrections.
    assert_in_order(
        &html,
        &[
            &format!("<li id=\"{id}\" data-record-kind=\"client_answer\" data-context-change=\"unmarked\" data-statement-version=\"3\" data-statement-state=\"current\""),
            &format!("<p id=\"{id}-source\">"),
            &format!("<p id=\"{id}-recorder\">"),
            &format!("<li id=\"{id}-correction-3\""),
            &format!("<p id=\"{id}-context\">{NOT_MARKED}</p>"),
            // Interpreted once (rich read): its interpretation follows.
            &format!("<h4 id=\"{id}-interpretations-heading\""),
            &format!("<li id=\"{id}-interpretation-1\""),
        ],
    );
    assert!(!html.contains("<article"), "{html}");
}

#[test]
fn a_superseded_statement_and_its_successor_link_to_each_other_and_only_the_current_one_takes_a_later_statement(
) {
    let mut earlier = spoken(1);
    earlier.superseded_by = Some(3);
    let mut later = spoken(3);
    later.quote = "No, only folder 1.".into();
    later.supersedes = Some(ClientSupersedesWire {
        statement: 1,
        context_topic_version: Some(6),
    });
    let mut read = empty_read();
    read.questions = vec![question(1, vec![earlier, later])];
    let html = render_area(read);
    assert_in_order(
        &html,
        &[
            "<ul id=\"client-question-1-answers\"",
            "<li id=\"client-statement-1\" data-record-kind=\"client_answer\" data-context-change=\"unmarked\" data-statement-version=\"1\" data-statement-state=\"superseded\"",
            "<p id=\"client-statement-1-kind\" class=\"relay-record__kind\">Client answer (client statement, verbatim)</p>",
            "<p id=\"client-statement-1-superseded\" data-record-kind=\"superseded_client_statement\">Superseded: the client later said something different (statement 3). This record is kept as what the client said earlier.</p>",
            "<a id=\"client-statement-1-superseded-link\" class=\"link-control\" href=\"#client-statement-3\">Go to statement 3</a>",
            "<blockquote id=\"client-statement-1-quote\" class=\"relay-record__quote\">Yes, folder 1 too.\nAll of them.</blockquote>",
            // A superseded statement can still be corrected.
            "<p id=\"client-statement-1-correct-note\"",
            "<li id=\"client-statement-3\" data-record-kind=\"client_answer\" data-context-change=\"unmarked\" data-statement-version=\"1\" data-statement-state=\"current\"",
            "<p id=\"client-statement-3-kind\" class=\"relay-record__kind\">Client answer (client statement, verbatim)</p>",
            "<p id=\"client-statement-3-supersedes\">Supersedes statement 1: the client later said this instead.</p>",
            "<a id=\"client-statement-3-supersedes-link\" class=\"link-control\" href=\"#client-statement-1\">Go to statement 1</a>",
            "<p id=\"client-statement-3-supersedes-context\">Recording it advanced the existing context at Topic v6.</p>",
            &format!("<a id=\"client-statement-3-supersedes-impact\" class=\"link-control\" href=\"/topics/{}/impact#impact-change-v6\">Review the impact</a>", topic()),
            "<blockquote id=\"client-statement-3-quote\" class=\"relay-record__quote\">No, only folder 1.</blockquote>",
            "<p id=\"client-statement-3-correct-note\"",
            "<p id=\"client-statement-3-later-note\"",
            "</li></ul>",
        ],
    );
    // The superseded statement offers no later statement of its own.
    for absent in [
        "client-statement-1-later-",
        "client-statement-1-supersedes",
        "client-statement-3-superseded",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    assert_eq!(
        html.matches(&format!("aria-label=\"{}\"", en(Msg::LaterFormName)))
            .count(),
        1
    );
    assert_eq!(
        html.matches(&format!("aria-label=\"{}\"", en(Msg::CorrectFormName)))
            .count(),
        2
    );
    // A supersession that did not advance the context says nothing of the
    // impact review.
    let mut quiet = spoken(3);
    quiet.supersedes = Some(ClientSupersedesWire {
        statement: 1,
        context_topic_version: None,
    });
    let mut read = empty_read();
    read.questions = vec![question(1, vec![quiet])];
    let html = render_area(read);
    let item = section(&html, "<li id=\"client-statement-3\"", "</li></ul>");
    assert!(
        item.contains("<p id=\"client-statement-3-supersedes\">"),
        "{item}"
    );
    assert!(
        !item.contains("client-statement-3-supersedes-context"),
        "{item}"
    );
    assert_quiet(item);
    // The same for opinions.
    let html = render_area(rich_read());
    assert_in_order(
        &html,
        &[
            "<li id=\"client-statement-3\"",
            "data-statement-state=\"current\"",
            "<a id=\"client-statement-3-supersedes-link\" class=\"link-control\" href=\"#client-statement-2\">",
            "id=\"client-statement-3-later-toggle\"",
            "<li id=\"client-statement-2\"",
            "data-statement-state=\"superseded\"",
            "data-record-kind=\"superseded_client_statement\"",
            "<a id=\"client-statement-2-superseded-link\" class=\"link-control\" href=\"#client-statement-3\">",
            "id=\"client-statement-2-correct-toggle\"",
        ],
    );
    assert!(
        !html.contains("id=\"client-statement-2-later-toggle\""),
        "{html}"
    );
}

#[test]
fn an_interpretation_of_an_earlier_wording_says_so() {
    let mut said = answer(1);
    said.corrections = rich_read().questions[1].answers[0].corrections.clone();
    let mut stale = interpretation(10);
    stale.cited_version = Some(1);
    let mut current = interpretation(11);
    current.author = "observer".into();
    said.interpretations = vec![stale, current];
    let mut read = empty_read();
    read.questions = vec![question(1, vec![said])];
    let html = render_area(read);
    let id = "client-statement-1-interpretation";
    assert_in_order(
        &html,
        &[
            &format!("<p id=\"{id}-1-by\">Fact · Written by owner · claim v2</p>"),
            &format!(
                "<p id=\"{id}-1-stale\">{}</p>",
                en(Msg::InterpretationStaleLine {
                    cited: 1,
                    version: 2
                })
            ),
            &format!("<a id=\"{id}-1-claim\""),
            &format!("<p id=\"{id}-2-by\">Fact · Written by observer · claim v2</p>"),
            &format!("<a id=\"{id}-2-claim\""),
        ],
    );
    // Only the interpretation of the earlier wording says so.
    assert!(!html.contains(&format!("{id}-2-stale")), "{html}");
}

#[test]
fn an_opinion_takes_the_same_commands_and_a_later_opinion() {
    let mut said = opinion(2);
    said.corrections = rich_read().questions[1].answers[0].corrections.clone();
    let mut read = empty_read();
    read.opinions = vec![said];
    let html = render_area(read);
    // Up to the result review: the corrections close a list of their own.
    let item = section(
        &html,
        "<li id=\"client-statement-2\"",
        "<section id=\"client-result-review\"",
    );
    assert_in_order(
        item,
        &[
            "<li id=\"client-statement-2\" data-record-kind=\"client_opinion\" data-context-change=\"unmarked\" data-statement-version=\"2\" data-statement-state=\"current\"",
            &format!(
                "<p id=\"client-statement-2-kind\" class=\"relay-record__kind\">{}</p>",
                en(Msg::ClientOpinionLabel)
            ),
            "<p id=\"client-statement-2-corrected\"",
        ],
    );
    for present in [
        "id=\"client-statement-2-correct-toggle\"",
        "id=\"client-statement-2-later-toggle\"",
        "id=\"client-statement-2-later-changes\"",
    ] {
        assert!(item.contains(present), "{present}: {item}");
    }
    assert!(
        item.contains(&esc(&en(Msg::CorrectHelp {
            recorder: "consultant".into()
        }))),
        "{item}"
    );
}

#[test]
fn the_questions_section_says_only_a_recorded_client_answer_confirms_a_question() {
    let html = render_area(empty_read());
    assert_in_order(
        &html,
        &[
            "<section id=\"client-questions\"",
            &format!(
                "<p id=\"client-questions-unconfirmed-help\">{}</p>",
                en(Msg::UnconfirmedHelp)
            ),
        ],
    );
    assert_eq!(
        en(Msg::UnconfirmedHelp),
        "A question stays unconfirmed by client until a client answer is recorded for it. Relaying it, a recorded no response, time passing, team agreement and officialization never confirm it."
    );
    // Nothing announces itself before any action.
    assert!(!html.contains("role=\"alert\""), "{html}");
    assert!(!html.contains("<article"), "{html}");
}

#[test]
fn each_stage_shows_its_status_and_stage_lines_and_an_answered_question_shows_neither() {
    // Question 1 with these records and the status the server derives from
    // them alone.
    let staged = |relays: Vec<ClientQuestionRelayWire>,
                  no_responses: Vec<ClientNoResponseWire>,
                  answers: Vec<ClientAnswerWire>| {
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
        let mut asked = question(1, answers);
        asked.status = status;
        asked.relays = relays;
        asked.no_responses = no_responses;
        let mut read = empty_read();
        read.questions = vec![asked];
        render_area(read)
    };
    let kept = staged(vec![], vec![], vec![]);
    let relayed_html = staged(vec![relayed(1)], vec![], vec![]);
    let no_response_html = staged(vec![relayed(1)], vec![no_response(1)], vec![]);
    let late_answer = staged(vec![relayed(1)], vec![no_response(1)], vec![answer(1)]);
    for (html, status, stage) in [
        (&kept, "no_answer_recorded", Msg::StageKept),
        (&relayed_html, "relayed", Msg::StageRelayed),
        (
            &no_response_html,
            "no_response_recorded",
            Msg::StageNoResponse,
        ),
    ] {
        let item = whole_question(html, 1);
        assert_in_order(
            item,
            &[
                &format!("<li id=\"client-question-1\" data-question-status=\"{status}\""),
                "<p id=\"client-question-1-by\">",
                &unconfirmed_lines(1, &en(stage)),
                // The answer and relay forms are always offered, in the
                // plan's order: answer, relay, then no response.
                "<button id=\"client-answer-1-toggle\"",
                &format!(
                    "aria-label=\"{}\"",
                    esc(&en(Msg::AnswerFormName { question: 1 }))
                ),
                "<button id=\"client-question-1-relay-toggle\"",
                &format!("aria-label=\"{}\"", en(Msg::RelayFormName { question: 1 })),
            ],
        );
        assert_quiet(item);
    }
    assert_eq!(en(Msg::StageKept), "Not relayed to the client yet.");
    assert_eq!(
        en(Msg::StageRelayed),
        "Relayed to the client; no client answer recorded yet."
    );
    assert_eq!(
        en(Msg::StageNoResponse),
        "No response recorded for the latest relay. A recorded no response is not an answer, an agreement or an acceptance."
    );
    assert_eq!(en(Msg::UnconfirmedLabel), "Unconfirmed by client");
    for absent in ["client-question-1-relays", "client-question-1-no-responses"] {
        assert!(!kept.contains(absent), "{absent}: {kept}");
    }
    // The no-response form only at the relayed stage.
    let no_response_form = format!(
        "aria-label=\"{}\"",
        en(Msg::NoResponseFormName { question: 1 })
    );
    assert!(relayed_html.contains(&no_response_form), "{relayed_html}");
    assert!(
        relayed_html.contains("id=\"client-question-1-no-response-toggle\""),
        "{relayed_html}"
    );
    for html in [&kept, &no_response_html, &late_answer] {
        assert!(!html.contains(&no_response_form), "{html}");
        assert!(
            !html.contains("id=\"client-question-1-no-response-toggle\""),
            "{html}"
        );
    }
    // A client answer recorded after a no response: answered, no
    // unconfirmed or stage line, the relay and no-response records kept.
    assert_in_order(
        &late_answer,
        &[
            "<li id=\"client-question-1\" data-question-status=\"answer_recorded\"",
            "<li id=\"client-question-relay-1\" data-record-kind=\"question_relayed\"",
            "<li id=\"client-question-no-response-1\" data-record-kind=\"no_response_recorded\"",
            "<p id=\"client-question-no-response-1-kind\" class=\"relay-record__kind\">No response recorded (not an answer, agreement or acceptance)</p>",
            "<ul id=\"client-question-1-answers\"",
            "<li id=\"client-statement-1\" data-record-kind=\"client_answer\"",
            "<button id=\"client-question-1-relay-toggle\"",
        ],
    );
    let late_item = whole_question(&late_answer, 1);
    for absent in [
        "client-question-1-status",
        "client-question-1-unconfirmed",
        "client-question-1-stage",
        "client_unconfirmed",
        "Unconfirmed by client",
    ] {
        assert!(!late_item.contains(absent), "{absent}: {late_item}");
    }
    assert_quiet(late_item);
    // No word for a confirmed, accepted or agreed question exists.
    for html in [&kept, &relayed_html, &no_response_html, &late_answer] {
        let item = whole_question(html, 1);
        for absent in [
            "Confirmed by client",
            "confirmed by the client",
            "accepted",
            "overdue",
            " ago",
        ] {
            assert!(!item.contains(absent), "{absent}: {item}");
        }
    }
}

#[test]
fn relay_and_no_response_records_come_before_the_answers_and_the_new_forms_before_the_answer_form()
{
    // The forms now come after the answers, in the order answer, relay, no
    // response; the records of relays and no responses stay before them.
    let mut asked = question(1, vec![answer(1)]);
    let mut third = relayed(3);
    third.relayer = "a former member".into();
    asked.relays = vec![relayed(1), third];
    asked.no_responses = vec![no_response(1)];
    let mut read = empty_read();
    read.questions = vec![asked];
    let html = render_area(read);
    assert_in_order(
        &html,
        &[
            "<details id=\"client-question-1-history\"",
            "<li id=\"client-question-relay-1\" data-record-kind=\"question_relayed\"",
            &format!(
                "<p id=\"client-question-relay-1-kind\" class=\"relay-record__kind\">{}</p>",
                en(Msg::RelayedKind)
            ),
            "<p id=\"client-question-relay-1-source\">Relay 1: relayed by owner · Email · relayed on 1970-01-02 UTC</p>",
            "<p id=\"client-question-relay-1-recorded\">",
            // Relays in recording order, as read.
            "<li id=\"client-question-relay-3\" data-record-kind=\"question_relayed\"",
            "<p id=\"client-question-relay-3-source\">Relay 3: relayed by a former member · Email",
            "<li id=\"client-question-no-response-1\" data-record-kind=\"no_response_recorded\"",
            &format!(
                "<p id=\"client-question-no-response-1-kind\" class=\"relay-record__kind\">{}</p>",
                en(Msg::NoResponseKind)
            ),
            "<p id=\"client-question-no-response-1-reason\" class=\"pre-wrap\">No reply yet.</p>",
            "<p id=\"client-question-no-response-1-source\">Checked on 1970-01-03 UTC for relay 1",
            "</details>",
            "<ul id=\"client-question-1-answers\"",
            "<li id=\"client-statement-1\"",
            "id=\"client-answer-1-toggle\"",
            "id=\"client-question-1-relay-toggle\"",
        ],
    );
    // Unanswered and relayed twice, a no response recorded for the earlier
    // relay: the stage lines come before the forms, and the no-response
    // form is for the latest relay on screen.
    let mut waiting = question(1, vec![]);
    waiting.status = ClientQuestionStatusWire::Relayed;
    let mut third = relayed(3);
    third.relayed_on_micros = 4 * DAY;
    waiting.relays = vec![relayed(1), third];
    waiting.no_responses = vec![no_response(2)];
    let mut read = empty_read();
    read.questions = vec![waiting];
    let html = render_area(read);
    let item = whole_question(&html, 1);
    assert_in_order(
        item,
        &[
            "<li id=\"client-question-1\" data-question-status=\"relayed\"",
            "<p id=\"client-question-1-by\">",
            "<li id=\"client-question-relay-1\"",
            "<li id=\"client-question-relay-3\"",
            "<li id=\"client-question-no-response-2\"",
            &unconfirmed_lines(1, &en(Msg::StageRelayed)),
            "id=\"client-answer-1-toggle\"",
            "id=\"client-question-1-relay-toggle\"",
            &en(Msg::RelayedOnField),
            &en(Msg::RecordRelay),
            "id=\"client-question-1-no-response-toggle\"",
            &esc(&en(Msg::NoResponseHelp { relay: 3 })),
            &en(Msg::RecordNoResponse),
        ],
    );
    assert!(
        !item.contains(&esc(&en(Msg::NoResponseHelp { relay: 1 }))),
        "{item}"
    );
    assert!(item.contains(&esc(&en(Msg::RelayHelp))), "{item}");
    assert!(!item.contains("role=\"alert\""), "{item}");
    assert_eq!(
        en(Msg::RelayHelp),
        "Record only that a topic member passed this question to the client, how and on which day. Nothing is sent from here. Relaying is not an answer: the question stays unconfirmed by client until a client answer is recorded. Your handle is shown as the member who relayed it."
    );
    assert_eq!(
        en(Msg::NoResponseHelp { relay: 3 }),
        "Record only that the client has not responded to the latest relay of this question (relay 3). Nothing records this on its own: no deadline or elapsed time does. A recorded no response is not an answer, an agreement or an acceptance, and a later client answer can still be recorded. Your handle is shown as the recorder, and the record is visible to every topic member."
    );
    assert_eq!(
        en(Msg::RelayedKind),
        "Relayed to the client (recorded by the team)"
    );
    assert_eq!(
        en(Msg::NoResponseKind),
        "No response recorded (not an answer, agreement or acceptance)"
    );
    for (channel, text) in [
        (ClientChannelWire::Meeting, "Meeting"),
        (ClientChannelWire::Call, "Phone or video call"),
        (ClientChannelWire::Email, "Email"),
        (ClientChannelWire::Message, "Chat or message"),
        (ClientChannelWire::Other, "Other channel"),
    ] {
        let mut asked = question(1, vec![]);
        asked.status = ClientQuestionStatusWire::Relayed;
        let mut one = relayed(1);
        one.channel = channel;
        asked.relays = vec![one];
        let mut read = empty_read();
        read.questions = vec![asked];
        let html = render_area(read);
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
    // Question 3 kept, question 2 relayed 400 days before the epoch,
    // question 1 relayed with a no response recorded.
    let mut old = question(2, vec![]);
    old.status = ClientQuestionStatusWire::Relayed;
    let mut first = relayed(1);
    first.relayed_on_micros = -400 * DAY;
    old.relays = vec![first];
    let mut unanswered = question(1, vec![]);
    unanswered.status = ClientQuestionStatusWire::NoResponseRecorded;
    let mut second = relayed(2);
    second.relayer = "consultant".into();
    unanswered.relays = vec![second];
    let mut checked = no_response(1);
    checked.relay = 2;
    checked.recorder = "observer".into();
    unanswered.no_responses = vec![checked];
    let mut read = empty_read();
    read.questions = vec![question(3, vec![]), old, unanswered];
    let list = |read_at_micros: i64| {
        let mut data = read.clone();
        data.read_at_micros = read_at_micros;
        let html = render_area(data);
        section(&html, "<ol id=\"client-questions-list\"", "</li></ol>").to_owned()
    };
    let now = list(5_000_000);
    assert_eq!(list(5_000_000 + 400 * DAY), now);
    assert_eq!(list(5_000_000 + 3_650 * DAY), now);
    assert_in_order(
        &now,
        &[
            "<li id=\"client-question-3\" data-question-status=\"no_answer_recorded\"",
            &unconfirmed_lines(3, &en(Msg::StageKept)),
            "<li id=\"client-question-1\" data-question-status=\"no_response_recorded\"",
            &unconfirmed_lines(1, &en(Msg::StageNoResponse)),
        ],
    );
    // The 400-day-old relay is still only relayed and unconfirmed.
    let old_item = section(
        &now,
        "<li id=\"client-question-2\"",
        "<li id=\"client-question-1\"",
    );
    assert_in_order(
        old_item,
        &[
            "<li id=\"client-question-2\" data-question-status=\"relayed\"",
            &unconfirmed_lines(2, &en(Msg::StageRelayed)),
        ],
    );
    assert!(
        old_item.contains("relayed on 1968-11-27 UTC</p>"),
        "{old_item}"
    );
    for absent in ["overdue", " ago", "Confirmed by client"] {
        assert!(!now.contains(absent), "{absent}: {now}");
    }
}

// ── The result review (moved from `client_relay`) ──────────────────────────

fn official_wording(version: u64) -> String {
    format!("Archive every folder monthly (v{version}).\nOnly the pilot team.")
}

/// Official version `version` at decision wording `version + 1`, agreed at
/// Topic v6 and officialized on 1970-01-11 at 01:00 UTC.
fn official_at(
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
    let mut read = empty_read();
    read.official = official;
    read.result_relays = relays;
    read
}

/// The result review section, the last one of a rendered read.
fn review_section(html: &str) -> &str {
    let start = html
        .find("<section id=\"client-result-review\"")
        .expect("the result review section");
    &html[start..]
}

/// The static outcome choices of a response form: the only nodes of a
/// read without any client response that may name an acceptance.
const OUTCOME_OPTIONS: [&str; 4] = [
    "<option value=\"accepted\">Accepted</option>",
    "<option value=\"conditionally_accepted\">Accepted with conditions</option>",
    "<option value=\"not_accepted\">Not accepted</option>",
    "<option value=\"change_requested\">Requested changes</option>",
];

/// The opening of a relay's closed response form region, up to the relay's
/// number.
const REVIEW_FORM_START: &str = "<div id=\"client-result-relay-";

/// The number of closed response form regions of a rendered read.
fn review_forms(html: &str) -> usize {
    html.match_indices(REVIEW_FORM_START)
        .filter(|(at, _)| {
            html[*at..].starts_with(REVIEW_FORM_START) && {
                let rest = &html[at + REVIEW_FORM_START.len()..];
                let tail = rest.trim_start_matches(|c: char| c.is_ascii_digit());
                tail.starts_with("-review-form\"")
            }
        })
        .count()
}

/// A rendered read with every closed response form kept whole except its
/// four static outcome option nodes, and how many forms it had. Each form
/// offers each option exactly once and nothing else is removed, so wording
/// anywhere else inside a form is still scanned.
fn without_outcome_options(html: &str) -> (String, usize) {
    let forms = review_forms(html);
    let mut scanned = html.to_owned();
    for option in OUTCOME_OPTIONS {
        assert_eq!(scanned.matches(option).count(), forms, "{option}: {html}");
        scanned = scanned.replace(option, "");
    }
    (scanned, forms)
}

#[test]
fn without_official_content_the_result_review_says_so_and_offers_no_preview() {
    let html = render_area(reviewed(None, vec![]));
    assert_in_order(
        &html,
        &[
            "<section id=\"client-opinions\"",
            "<section id=\"client-result-review\" class=\"section stack\" aria-labelledby=\"client-result-review-heading\"",
            &format!("<h3 id=\"client-result-review-heading\" class=\"type-heading\">{}</h3>", en(Msg::ResultReviewHeading)),
            &format!("<p id=\"client-result-review-help\">{}</p>", esc(&en(Msg::ResultReviewHelp))),
            &format!("<p id=\"client-result-review-none\">{}</p>", en(Msg::NoOfficialToRelay)),
            &format!("<p id=\"client-result-relays-none\">{}</p>", en(Msg::NoResultRelays)),
        ],
    );
    let section = review_section(&html);
    for absent in [
        "client-result-review-status",
        "data-client-review",
        "client-result-relay-toggle",
        "client-result-preview",
        "id=\"client-result-relays\"",
    ] {
        assert!(!section.contains(absent), "{absent}: {section}");
    }
    for absent in ["role=\"status\"", "role=\"alert\""] {
        assert!(!section.contains(absent), "{absent}: {section}");
    }
    assert_eq!(en(Msg::ResultReviewHelp), "Relay only the current official content to the client: its wording, conditions, uncertainty and version. Nothing is sent from here. Record only that you relayed it, how and on which day. A relay is not the client's response or acceptance.");
    // Positive control: with official content the opener is there.
    let offered = render_area(reviewed(Some(official_at(1, None)), vec![]));
    assert!(
        review_section(&offered).contains("id=\"client-result-relay-toggle\""),
        "{offered}"
    );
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
            (official_at(1, None), vec![], "not_relayed", "Client review: official version 1 has not been relayed to the client — no client response recorded."),
            (
                official_at(1, None),
                vec![result_relay(1, 1, None, current, 12 * DAY)],
                "relayed",
                "Client review: official version 1 relayed to the client on 1970-01-13 UTC (relay 1) — no client response recorded.",
            ),
            (
                official_at(1, Some(UNDER_RECONSIDERATION)),
                vec![result_relay(1, 1, None, reconsidered, 12 * DAY)],
                "relayed_before_reconsideration",
                "Client review: official version 1 was relayed to the client on 1970-01-13 UTC (relay 1), before reconsideration 1 opened — no client response recorded.",
            ),
            (
                official_at(1, Some(UNDER_RECONSIDERATION)),
                vec![
                    result_relay(2, 1, Some(UNDER_RECONSIDERATION), current, 13 * DAY),
                    result_relay(1, 1, None, reconsidered, 12 * DAY),
                ],
                "relayed",
                "Client review: official version 1 relayed to the client on 1970-01-14 UTC (relay 2) as under reconsideration 1 — no client response recorded.",
            ),
            (
                official_at(2, None),
                vec![
                    result_relay(2, 1, Some(UNDER_RECONSIDERATION), replaced, 13 * DAY),
                    result_relay(1, 1, None, replaced, 12 * DAY),
                ],
                "not_relayed",
                "Client review: official version 2 has not been relayed to the client; the last relay was of official version 1 on 1970-01-14 UTC (relay 2) — no client response recorded.",
            ),
        ];
    for (official, relays, review, line) in cases {
        let html = render_area(reviewed(Some(official), relays));
        assert_in_order(
            review_section(&html),
            &[
                &format!("<p id=\"client-result-review-help\">{}</p>", esc(&en(Msg::ResultReviewHelp))),
                &format!("<p id=\"client-result-review-status\" data-client-review=\"{review}\">{line} {BOUNDARY}</p>"),
                "id=\"client-result-relay-toggle\"",
                &en(Msg::ResultPreviewOpen),
            ],
        );
        assert!(!html.contains("client-result-review-none"), "{html}");
        // The preview opens on demand: closed, nothing of it drawn yet.
        assert!(!html.contains("id=\"client-result-preview\""), "{html}");
        assert!(
            section(&html, "id=\"client-result-relay-toggle\"", ">")
                .contains("aria-expanded=\"false\""),
            "{html}"
        );
    }
}

#[test]
fn result_relays_show_what_was_relayed_where_it_stood_whether_it_is_still_current_and_no_client_response(
) {
    let html = render_area(reviewed(
        Some(official_at(2, None)),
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
                format!("<p id=\"client-result-relay-{k}-kind\" class=\"relay-record__kind\">Official result relayed to the client (recorded by the team)</p>"),
                format!("<p id=\"client-result-relay-{k}-version\">Official version 1 · Decision wording v2 · Topic v6</p>"),
                format!("<p id=\"client-result-relay-{k}-standing\">{standing}</p>"),
                format!("<p id=\"client-result-relay-{k}-currency\">{line}</p>"),
                format!("<blockquote id=\"client-result-relay-{k}-wording\" class=\"relay-record__quote\">{}</blockquote>", official_wording(1)),
                format!("<p id=\"client-result-relay-{k}-conditions\">Conditions: Only reversible operations</p>"),
                format!("<p id=\"client-result-relay-{k}-uncertainty\">Uncertainty: None stated</p>"),
                format!("<p id=\"client-result-relay-{k}-source\">Relay {k}: relayed by consultant · Email · relayed on {day} UTC</p>"),
                format!("<p id=\"client-result-relay-{k}-recorded\">Recorded at Topic v7 · 1970-01-14 00:00:05 UTC</p>"),
                format!("<p id=\"client-result-relay-{k}-response\" data-record-kind=\"no_client_response\">No client response recorded</p>"),
                format!("id=\"client-result-relay-{k}-review-toggle\""),
                format!("<div id=\"client-result-relay-{k}-review-form\""),
            ]
    };
    let mut expected = vec!["<ol id=\"client-result-relays\" class=\"item-list\">".to_owned()];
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
    let expected: Vec<&str> = expected.iter().map(String::as_str).collect();
    // Every relay offers its closed response form right after its record.
    // The scan keeps every form whole but for its static outcome choices.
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
    for absent in ["role=\"status\"", "role=\"alert\""] {
        assert!(!review_section(&html).contains(absent), "{absent}");
    }
}

#[test]
fn the_inferred_acceptance_scan_still_reads_wording_inside_a_closed_response_form() {
    let html = render_area(reviewed(
        Some(official_at(2, None)),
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
    // Wording placed inside the closed form, outside its outcome choices,
    // is still scanned and caught.
    let region =
        "<div id=\"client-result-relay-1-review-form\" class=\"section stack\" hidden=true>";
    assert!(html.contains(region), "{html}");
    for (wording, caught) in [
        ("Client accepted official version 1", "accepted"),
        ("Client confirmed official version 1", "Client confirmed"),
        ("Reviewed by the client", "Reviewed by the client"),
    ] {
        let injected = html.replacen(region, &format!("{region}<p>{wording}</p>"), 1);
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
    let mut accepted = response(1, ClientReviewOutcomeWire::Accepted);
    accepted.quote = "We accept version 1.".into();
    accepted.recorder = "observer".into();
    relayed.reviews = vec![accepted];
    let mut data = reviewed(Some(official_at(2, None)), vec![relayed]);
    data.latest_client_review = Some(LatestClientReviewWire {
        review: 1,
        result_relay: 1,
        official_version: 1,
        outcome: ClientReviewOutcomeWire::Accepted,
        source_time_micros: 12 * DAY,
        currency: replaced,
    });
    let html = render_area(data);
    assert_in_order(
            review_section(&html),
            &[
                "<p id=\"client-result-review-status\" data-client-review=\"not_relayed\" data-past-client-review=\"accepted\">Client review: official version 2 has not been relayed to the client; the last relay was of official version 1 on 1970-01-13 UTC (relay 1) — no client response recorded. Internal agreement and client acceptance are separate. Client accepted past official version 1 (response 1, said on 1970-01-13 UTC) — the current official version 2 has not been reviewed by the client.</p>",
                "<li id=\"client-result-relay-1\" data-record-kind=\"result_relayed\" data-relay-currency=\"replaced\"",
                "<p id=\"client-result-relay-1-response\" data-record-kind=\"client_review_response\" data-review-outcome=\"accepted\">Current client response: Client accepted official version 1 (response 1, said on 1970-01-13 UTC).</p>",
                "<ol id=\"client-result-relay-1-reviews\"",
                "<li id=\"client-review-1\" data-record-kind=\"client_review_response\" data-review-outcome=\"accepted\" data-review-current=\"true\"",
                "<p id=\"client-review-1-binding\">Past official version v1; current is v2. This response does not review the current official version.</p>",
                &esc(&en(Msg::ReviewOpen)),
                "<p id=\"client-result-relay-1-review-binding\" class=\"form-note\">A response recorded here binds only to official version 1 as relayed in relay 1. Official version 1 is a past version; current is v2.</p>",
                &format!("{}</label>", en(Msg::RelationField { review: 1 })),
            ],
        );
    // The relay no longer says no response is recorded, and the current
    // official version is never shown as accepted.
    assert!(
        !html.contains("data-record-kind=\"no_client_response\""),
        "{html}"
    );
    assert!(!html.contains("accepted official version 2"), "{html}");
}
