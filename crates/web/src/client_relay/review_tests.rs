use super::*;

const DAY: i64 = 86_400_000_000;
/// 1970-01-13 00:00 UTC.
const RELAYED: i64 = 12 * DAY;

fn topic() -> Uuid {
    Uuid::from_u128(7)
}

fn render<P: Clone + 'static>(component: fn(P) -> Element, props: P) -> String {
    let mut dom = VirtualDom::new_with_props(component, props);
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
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

fn latest(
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
        assert!(html.contains("<p id=\"client-review-1-kind\">Client review response 1 (the client&#39;s words, recorded by the team)</p>"), "{html}");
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
                "<p id=\"client-review-1-context\">{NOT_MARKED}</p>"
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
    later.replaces = Some(ClientReviewReplacesWire {
        review: 1,
        kind: ClientReviewReplacementKindWire::Correction,
        reason: Some("Misheard.".into()),
    });
    later.replaced_by = Some(ClientReviewReplacedByWire {
        review: 3,
        kind: ClientReviewReplacementKindWire::LaterResponse,
    });
    later.evidence.as_mut().unwrap().available = false;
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

#[test]
fn the_client_review_line_keeps_entry_7_without_a_response_and_never_merges_agreement() {
    let relay = OfficialClientRelayWire {
        result_relay: 1,
        official_version: 1,
        relayed_on_micros: RELAYED,
        agreement: None,
        currency: ResultRelayCurrencyWire::Current,
    };
    // Without a response: the entry 7 line, unchanged.
    let (value, line) = client_review_line(1, Some(&relay));
    assert_eq!(
        client_review_status(1, Some(&relay), None),
        (value, None, line)
    );
    // A response of the current version, in every outcome and currency.
    let words = [
            "the client accepted official version 1 (response 1 to relay 1, said on 1970-01-13 UTC).",
            "the client accepted official version 1 with conditions (response 1 to relay 1, said on 1970-01-13 UTC). The conditions are in the client relay (S-11).",
            "the client did not accept official version 1 (response 1 to relay 1, said on 1970-01-13 UTC).",
            "the client requested changes to official version 1 (response 1 to relay 1, said on 1970-01-13 UTC).",
        ];
    for ((outcome, value, _), said) in OUTCOMES.into_iter().zip(words) {
        let current = latest(1, 1, outcome, ResultRelayCurrencyWire::Current);
        assert_eq!(
            client_review_status(1, Some(&relay), Some(&current)),
            (
                value,
                None,
                format!("Client review: {said} {RESULT_BOUNDARY}")
            )
        );
        let since = latest(
            1,
            1,
            outcome,
            ResultRelayCurrencyWire::ReconsideredSince {
                reconsideration: 1,
                since_topic_version: 9,
            },
        );
        assert_eq!(
                client_review_status(1, Some(&relay), Some(&since)).2,
                format!("Client review: {said} Official version 1 has been under reconsideration since Topic v9 (reconsideration 1). {RESULT_BOUNDARY}")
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
    let (entry7_value, entry7) = client_review_line(2, Some(&replaced));
    let pasts = [
        "Client accepted past official version 1",
        "Client accepted past official version 1 with conditions",
        "Client did not accept past official version 1",
        "Client requested changes to past official version 1",
    ];
    for ((outcome, value, _), past) in OUTCOMES.into_iter().zip(pasts) {
        let review = latest(
            1,
            1,
            outcome,
            ResultRelayCurrencyWire::Replaced {
                current_official_version: 2,
            },
        );
        let (attr, past_attr, line) = client_review_status(2, Some(&replaced), Some(&review));
        assert_eq!((attr, past_attr), (entry7_value, Some(value)));
        assert_eq!(
                line,
                format!("{entry7} {past} (response 1, said on 1970-01-13 UTC) — the current official version 2 has not been reviewed by the client.")
            );
        assert!(!line.contains("accepted official version 2"), "{line}");
        assert_eq!(line.matches(RESULT_BOUNDARY).count(), 1, "{line}");
    }
}

fn fields(entries: &[(&str, &str)]) -> Fields {
    entries
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

#[test]
fn client_validation_uses_the_server_wording_and_sends_nothing_invalid() {
    let targets = ClientContextCandidatesWire {
        claims: Vec::new(),
        invariants: Vec::new(),
        decision: Some(ClientDecisionCandidateWire {
            wording_version: 1,
            text: "Ship the pilot".into(),
        }),
    };
    let citable = vec![ClientReviewEvidenceCandidateWire {
        material_id: Uuid::from_u128(30),
        version: 2,
        title: "Client mail".into(),
    }];
    let context = |current| ReviewContext {
        current,
        relayed_on_micros: RELAYED,
        targets: &targets,
        candidates: &citable,
    };
    let valid = [
        (OUTCOME, "accepted"),
        (QUOTE, "We accept it."),
        (SPEAKER, "Ms. Han"),
        (CHANNEL, "meeting"),
        (SAID_ON, "1970-01-13"),
    ];
    let base = fields(&valid);
    let input = validate_review(&base, &context(None)).expect("valid");
    assert_eq!(
        (
            input.outcome,
            input.evidence,
            input.replaces,
            input.changes.len()
        ),
        (ClientReviewOutcomeWire::Accepted, None, None, 0)
    );
    let with = |extra: &[(&str, &str)]| {
        let mut entries = base.clone();
        for (key, value) in extra {
            entries.insert((*key).to_owned(), (*value).to_owned());
        }
        entries
    };
    let error_of = |entries: Fields, current: Option<u64>, field: &str| {
        validate_review(&entries, &context(current))
            .expect_err("refused")
            .get(field)
            .cloned()
    };
    assert_eq!(
        error_of(with(&[(OUTCOME, "")]), None, OUTCOME).as_deref(),
        Some("Choose the client's response.")
    );
    assert_eq!(
        error_of(
            with(&[(OUTCOME, "conditionally_accepted")]),
            None,
            CONDITIONS_FIELD
        )
        .as_deref(),
        Some("Enter the conditions the client stated.")
    );
    assert_eq!(
        error_of(with(&[(CONDITIONS_FIELD, "x")]), None, CONDITIONS_FIELD).as_deref(),
        Some(CONDITIONS_ONLY)
    );
    assert_eq!(
        error_of(with(&[(SAID_ON, "1970-01-12")]), None, SAID_ON).as_deref(),
        Some(SAID_BEFORE_RELAY)
    );
    assert_eq!(
        error_of(with(&[(SAID_ON, "13 Jan")]), None, SAID_ON).as_deref(),
        Some(REVIEW_DATE_FORMAT)
    );
    let relates = relates_name(1);
    assert_eq!(relates, "How this response relates to response 1");
    assert_eq!(
        error_of(base.clone(), Some(1), &relates).as_deref(),
        Some("Choose how this response relates to response 1.")
    );
    assert_eq!(
        error_of(
            with(&[(relates.as_str(), "correction")]),
            Some(1),
            REVIEW_REASON
        )
        .as_deref(),
        Some("Enter why the record is corrected.")
    );
    // A choice made while response 1 was current is not sent once
    // response 2 is: the viewer chooses again.
    assert_eq!(
        error_of(
            with(&[(relates.as_str(), "later_response")]),
            Some(2),
            &relates_name(2)
        )
        .as_deref(),
        Some("Choose how this response relates to response 2.")
    );
    let corrected = validate_review(
        &with(&[
            (relates.as_str(), "correction"),
            (REVIEW_REASON, " Misheard. "),
        ]),
        &context(Some(1)),
    )
    .expect("a correction");
    assert_eq!(
        corrected.replaces,
        Some(ClientReviewReplacesRequestWire::Correction {
            review: 1,
            reason: "Misheard.".into(),
        })
    );
    assert_eq!(
        error_of(
            with(&[(EVIDENCE, "00000000-0000-0000-0000-000000000031:1")]),
            None,
            EVIDENCE
        )
        .as_deref(),
        Some(NO_SUCH_EVIDENCE)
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
    let mut nine = with(&[(OUTCOME, "change_requested")]);
    for candidate in candidates(&many) {
        nine.insert(candidate.key, "marked".into());
    }
    let refused = validate_review(
        &nine,
        &ReviewContext {
            current: None,
            relayed_on_micros: RELAYED,
            targets: &many,
            candidates: &[],
        },
    )
    .expect_err("nine marks");
    assert_eq!(
        refused.get(CHANGES).map(String::as_str),
        Some(TOO_MANY_MARKS)
    );
    let decision_key = candidates(&targets)
        .into_iter()
        .next()
        .expect("the decision candidate")
        .key;
    assert_eq!(
        error_of(with(&[(decision_key.as_str(), "marked")]), None, CHANGES).as_deref(),
        Some(MARKS_NOT_ALLOWED)
    );
    let evidence = evidence_value(&citable[0]);
    let marked = validate_review(
        &with(&[
            (OUTCOME, "change_requested"),
            (decision_key.as_str(), "marked"),
            (EVIDENCE, evidence.as_str()),
        ]),
        &context(None),
    )
    .expect("a marked change request");
    assert_eq!(
        marked.changes,
        [ClientContextMarkWire::Decision { wording_version: 1 }]
    );
    assert_eq!(
        marked.evidence,
        Some(MaterialCitationWire {
            material_id: Uuid::from_u128(30),
            version: 2,
        })
    );
    let later = validate_review(
        &with(&[(relates.as_str(), "later_response")]),
        &context(Some(1)),
    )
    .expect("the client's later response");
    assert_eq!(
        later.replaces,
        Some(ClientReviewReplacesRequestWire::LaterResponse { review: 1 })
    );
}

#[test]
fn the_form_has_no_default_outcome_and_offers_replacement_and_evidence_choices() {
    #[component]
    fn FormHarness(
        relayed: ResultRelayWire,
        candidates: Vec<ClientReviewEvidenceCandidateWire>,
    ) -> Element {
        let controller = use_controller::<RecordClientReviewWire>(0);
        rsx! {
            ReviewForm { topic_id: topic(), relayed, targets: ClientContextCandidatesWire::default(), candidates, controller, onreview: move |_| {} }
        }
    }
    let relayed = ResultRelayWire {
        result_relay: 1,
        official_version: 1,
        wording_version: 1,
        official_topic_version: 6,
        agreement: None,
        currency: ResultRelayCurrencyWire::Current,
        wording: "Ship the pilot".into(),
        conditions: None,
        uncertainty: None,
        channel: ClientChannelWire::Email,
        relayed_on_micros: RELAYED,
        relayer: "consultant".into(),
        topic_version: 7,
        recorded_at_micros: RELAYED,
        reviews: vec![],
    };
    let html = render(
        FormHarness,
        FormHarnessProps {
            relayed: relayed.clone(),
            candidates: vec![],
        },
    );
    let marks = "<fieldset id=\"client-result-relay-1-review-changes\" class=\"mt-3 rounded border border-rule p-3\" aria-describedby=\"client-result-relay-1-review-changes-help\">";
    let legend = "<legend>What the client&#39;s response changes (optional)</legend>";
    let marks_help =
        format!("<p id=\"client-result-relay-1-review-changes-help\">{REVIEW_CHANGES_HELP}</p>");
    for present in [
        "<summary>Record the client&#39;s response to relay 1</summary>",
        "Client&#39;s response<select",
        "Choose explicitly</option>",
        "id=\"client-result-relay-1-review-help\"",
        "A response recorded here binds only to official version 1 as relayed in relay 1.",
        NO_EVIDENCE_CANDIDATES,
        marks,
        legend,
        marks_help.as_str(),
        "Record client response</button>",
    ] {
        assert!(html.contains(present), "{present}: {html}");
    }
    assert_eq!(
            REVIEW_CHANGES_HELP,
            "Only for a response that does not accept or requests changes. Marking any record advances the topic context: understanding checks and decision statements stop being current, the impact review (S-09) lists the change, and the official decision goes under reconsideration. Leave everything unmarked if the response changes nothing yet."
        );
    // The response's marks are not worded as the statements' marks.
    assert!(
        !html.contains("Leave everything unmarked if the answer changes nothing."),
        "{html}"
    );
    assert!(!html.contains("words change (optional)"), "{html}");
    assert!(!html.contains("How this response relates"), "{html}");
    assert!(!html.contains("Why the record is corrected"), "{html}");
    let mut answered = relayed;
    answered.reviews = vec![response(1, ClientReviewOutcomeWire::Accepted)];
    answered.currency = ResultRelayCurrencyWire::Replaced {
        current_official_version: 2,
    };
    let html = render(
        FormHarness,
        FormHarnessProps {
            relayed: answered,
            candidates: vec![ClientReviewEvidenceCandidateWire {
                material_id: Uuid::from_u128(30),
                version: 2,
                title: "Client mail".into(),
            }],
        },
    );
    for present in [
        "How this response relates to response 1<select",
        "Correct the record of response 1</option>",
        "The client responded again</option>",
        "Why the record is corrected",
        "Official version 1 is a past version; current is v2.",
        marks,
        legend,
    ] {
        assert!(html.contains(present), "{present}: {html}");
    }
    // The optional evidence starts at no evidence, not at an explicit
    // choice, and offers the material every member can see.
    let evidence = html
        .split_once("Evidence material (optional)<select")
        .and_then(|(_, rest)| rest.split_once("</select>"))
        .map(|(select, _)| select)
        .unwrap_or_else(|| panic!("the evidence choice: {html}"));
    assert!(
        evidence.contains("<option value=\"\">No evidence material</option>"),
        "{evidence}"
    );
    assert!(evidence.contains("“Client mail” v2</option>"), "{evidence}");
    assert!(!evidence.contains("Choose explicitly"), "{evidence}");
    let relates = html
        .split_once("How this response relates to response 1<select")
        .and_then(|(_, rest)| rest.split_once("</select>"))
        .map(|(select, _)| select)
        .unwrap_or_else(|| panic!("the replacement choice: {html}"));
    assert!(
        relates.contains("<option value=\"\">Choose explicitly</option>"),
        "{relates}"
    );
    // A candidate's material id is the only identifier the form carries.
    for absent in ["<article", "role=\"status\"", "role=\"alert\""] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

// ── The response command's ownership, as in `ResultRelayItem` ─────────

#[derive(Clone, Copy)]
struct ReviewProbe {
    reload: Signal<u64>,
    /// A live re-read of the harness relay.
    live: Signal<Option<ResultRelayWire>>,
    review: Signal<Option<Controller<RecordClientReviewWire>>>,
    form: Signal<Option<dioxus::dioxus_core::ElementId>>,
    sent: Signal<Option<RecordClientReviewWire>>,
}

fn decision_targets() -> ClientContextCandidatesWire {
    ClientContextCandidatesWire {
        claims: Vec::new(),
        invariants: Vec::new(),
        decision: Some(ClientDecisionCandidateWire {
            wording_version: 1,
            text: "Ship the pilot".into(),
        }),
    }
}

/// One result relay whose response controller outlives its form and
/// its live re-reads, as in `ResultRelayItem`.
#[component]
fn RelayHarness(relayed: ResultRelayWire) -> Element {
    let mut probe = use_context::<ReviewProbe>();
    let reload_generation = (probe.reload)();
    let review = use_controller::<RecordClientReviewWire>(reload_generation);
    use_effect(move || probe.review.set(Some(review)));
    let relayed = (probe.live)().unwrap_or(relayed);
    rsx! {
        ol { ResultRelayRecord { topic_id: topic(), relayed, targets: decision_targets(), candidates: Vec::new(), review, hide_forms: false,
            onreview: move |request| probe.sent.set(Some(request)), onrecover: move |_| {}
        } }
    }
}

fn settle_dom(dom: &mut VirtualDom) {
    for _ in 0..8 {
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
    }
}

fn relay_dom(relayed: ResultRelayWire) -> (VirtualDom, ReviewProbe) {
    let mut dom = VirtualDom::new_with_props(RelayHarness, RelayHarnessProps { relayed });
    let probe = dom.in_scope(ScopeId::ROOT, || ReviewProbe {
        reload: Signal::new(0),
        live: Signal::new(None),
        review: Signal::new(None),
        form: Signal::new(None),
        sent: Signal::new(None),
    });
    dom.provide_root_context(probe);
    let mutations = dom.rebuild_to_vec();
    let form = mutations
        .edits
        .into_iter()
        .find_map(|edit| match edit {
            dioxus::dioxus_core::Mutation::NewEventListener { name, id } if name == "submit" => {
                Some(id)
            }
            _ => None,
        })
        .expect("the mounted review form");
    dom.in_runtime(|| {
        let mut slot = probe.form;
        slot.set(Some(form));
    });
    settle_dom(&mut dom);
    (dom, probe)
}

fn relayed(reviews: Vec<ClientReviewWire>) -> ResultRelayWire {
    ResultRelayWire {
        result_relay: 1,
        official_version: 1,
        wording_version: 1,
        official_topic_version: 6,
        agreement: None,
        currency: ResultRelayCurrencyWire::Current,
        wording: "Ship the pilot".into(),
        conditions: None,
        uncertainty: None,
        channel: ClientChannelWire::Email,
        relayed_on_micros: RELAYED,
        relayer: "consultant".into(),
        topic_version: 7,
        recorded_at_micros: RELAYED,
        reviews,
    }
}

/// The client's later response to response 1, marking the decision and
/// citing evidence: every part a retry must keep.
fn change_request(quote: &str) -> RecordClientReviewWire {
    RecordClientReviewWire {
        command_id: Uuid::nil(),
        topic_id: topic(),
        result_relay: 1,
        outcome: ClientReviewOutcomeWire::ChangeRequested,
        conditions: None,
        quote: quote.into(),
        speaker: "Ms. Han".into(),
        channel: ClientChannelWire::Meeting,
        source_time_micros: RELAYED,
        evidence: Some(MaterialCitationWire {
            material_id: Uuid::from_u128(30),
            version: 2,
        }),
        replaces: Some(ClientReviewReplacesRequestWire::LaterResponse { review: 1 }),
        changes: vec![ClientContextMarkWire::Decision { wording_version: 1 }],
    }
}

fn offline() -> ServerFnError {
    ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()))
}

/// Dispatches the actual form's registered DOM listener, rather than
/// bypassing the form by calling Retry::submit or its pin helper.
fn review_form_event(dom: &VirtualDom, probe: ReviewProbe, name: &str) {
    use dioxus::html::{PlatformEventData, SerializedFormData, SerializedHtmlEventConverter};
    use std::rc::Rc;
    dioxus::html::set_event_converter(Box::new(SerializedHtmlEventConverter));
    let id = dom
        .in_runtime(|| *probe.form.peek())
        .expect("the review form");
    let data = PlatformEventData::new(Box::new(SerializedFormData::new(String::new(), Vec::new())));
    dom.runtime()
        .handle_event(name, Event::new(Rc::new(data), true).into_any(), id);
}

#[test]
fn the_form_pins_its_first_edit_including_no_response_through_live_reads_and_reload() {
    for original in [0, 1] {
        let reviews = if original == 0 {
            Vec::new()
        } else {
            vec![response(original, ClientReviewOutcomeWire::Accepted)]
        };
        let (mut dom, probe) = relay_dom(relayed(reviews.clone()));
        let review = dom.in_runtime(|| *probe.review.peek()).expect("mounted");
        dom.in_runtime(|| {
            let mut draft = review.fields;
            draft.set(fields(&[
                (OUTCOME, "accepted"),
                (QUOTE, "We accept the original scope."),
                (SPEAKER, "Ms. Han"),
                (CHANNEL, "meeting"),
                (SAID_ON, "1970-01-13"),
            ]));
            if original != 0 {
                draft
                    .write()
                    .insert(relates_name(original), "later_response".into());
            }
        });
        review_form_event(&dom, probe, "input");
        settle_dom(&mut dom);
        dom.in_runtime(|| {
            assert_eq!(
                review.retry.read().draft,
                Some(original),
                "the first edit pins even none"
            );
            assert_eq!(review.retry.read().request, None, "not submitted yet");
            let mut live_reviews = reviews;
            live_reviews.push(response(original + 1, ClientReviewOutcomeWire::NotAccepted));
            let mut live = probe.live;
            live.set(Some(relayed(live_reviews)));
            let mut reload = probe.reload;
            reload += 1;
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(
            html.contains(&format!("<li id=\"client-review-{}\"", original + 1)),
            "{html}"
        );
        assert!(
            !html.contains(&format!("{}<select", relates_name(original + 1))),
            "{html}"
        );
        if original != 0 {
            assert!(
                html.contains(&format!("{}<select", relates_name(original))),
                "{html}"
            );
        }
        // A later change event and submission use the edited draft, not
        // the response that just arrived on the live read.
        review_form_event(&dom, probe, "change");
        review_form_event(&dom, probe, "submit");
        let sent = dom
            .in_runtime(|| probe.sent.read().clone())
            .expect("submitted by the form");
        let expected = (original != 0)
            .then_some(ClientReviewReplacesRequestWire::LaterResponse { review: original });
        assert_eq!(sent.replaces, expected);
        dom.in_runtime(|| {
            assert_eq!(review.retry.read().draft, Some(original));
            assert_eq!(
                review.settle::<ClientReviewResultWire>(
                    Err(ServerFnError::new(crate::command::CONFLICT)),
                    REVIEW_CONFLICT_TEXT
                ),
                None
            );
        });
        settle_dom(&mut dom);
        assert!(dioxus_ssr::render(&dom).contains(REVIEW_CONFLICT_TEXT));
        dom.in_runtime(|| {
            assert_eq!(
                review.retry.read().draft,
                Some(original),
                "Conflict alone keeps it"
            );
            let mut reload = probe.reload;
            reload += 1;
        });
        settle_dom(&mut dom);
        assert!(
            dioxus_ssr::render(&dom).contains(&format!("{}<select", relates_name(original + 1)))
        );
        dom.in_runtime(|| {
            assert_eq!(
                review.retry.read().draft,
                None,
                "only Conflict plus Reload clears it"
            );
            let mut draft = review.fields;
            draft
                .write()
                .insert(relates_name(original + 1), "later_response".into());
        });
        review_form_event(&dom, probe, "change");
        review_form_event(&dom, probe, "submit");
        let fresh = dom
            .in_runtime(|| probe.sent.read().clone())
            .expect("fresh form request");
        assert_ne!(fresh.command_id, sent.command_id);
        assert_eq!(
            fresh.replaces,
            Some(ClientReviewReplacesRequestWire::LaterResponse {
                review: original + 1
            })
        );
        let bytes = serde_json::to_string(&fresh).expect("request bytes");
        dom.in_runtime(|| {
            assert_eq!(
                review.settle::<ClientReviewResultWire>(Err(offline()), REVIEW_CONFLICT_TEXT),
                None
            );
            let mut live = probe.live;
            live.set(Some(relayed(vec![response(
                original + 2,
                ClientReviewOutcomeWire::Accepted,
            )])));
            let mut reload = probe.reload;
            reload += 1;
        });
        settle_dom(&mut dom);
        dom.in_runtime(|| {
            let retried = review.recover().expect("unknown form request retained");
            assert_eq!(serde_json::to_string(&retried).expect("retry bytes"), bytes);
        });
    }
}

#[test]
fn an_unknown_response_survives_a_live_update_and_a_reload_and_resends_the_exact_request() {
    let (mut dom, probe) = relay_dom(relayed(vec![response(
        1,
        ClientReviewOutcomeWire::Accepted,
    )]));
    let review = dom.in_runtime(|| *probe.review.peek()).expect("mounted");
    let sent = dom.in_runtime(|| {
        let mut retry = review.retry;
        let sent = retry
            .write()
            .submit(1, |_| change_request("Change the scope."));
        review.sending();
        assert_eq!(
            review.settle::<ClientReviewResultWire>(Err(offline()), REVIEW_CONFLICT_TEXT),
            None
        );
        // The lost request was committed: a live re-read shows its
        // response, now the relay's current one, then the viewer
        // reloads.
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
        let mut live = probe.live;
        live.set(Some(relayed(vec![earlier, later])));
        let mut reload = probe.reload;
        reload += 1;
        sent
    });
    let sent = sent.expect("sent");
    assert_eq!(
        (sent.replaces.clone(), sent.changes.clone()),
        (
            Some(ClientReviewReplacesRequestWire::LaterResponse { review: 1 }),
            vec![ClientContextMarkWire::Decision { wording_version: 1 }]
        )
    );
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert_in_order(
            &html,
            &[
                "<li id=\"client-result-relay-1\" data-record-kind=\"result_relayed\"",
                "<ol id=\"client-result-relay-1-reviews\"",
                "<li id=\"client-review-1\"",
                "<li id=\"client-review-2\"",
                "</ol>",
                &format!("<p id=\"client-result-relay-1-review-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"),
                &format!(
                    "<p id=\"client-result-relay-1-review-recovery-reason\">{}</p>",
                    REVIEW_RECOVERY.reason
                ),
                "<button id=\"client-result-relay-1-review-recovery\" type=\"button\"",
                "aria-describedby=\"client-result-relay-1-review-recovery-reason\"",
                "Record client response again to confirm</button>",
                "</li></ol>",
            ],
        );
    // No response form meanwhile: not its fields, its marks or its
    // replacement choice of the live current response.
    for absent in [
        "<summary>Record the client",
        "<form",
        "client-result-relay-1-review-help",
        "client-result-relay-1-review-changes",
        "How this response relates",
    ] {
        assert!(
            !html.contains(absent),
            "the form is hidden meanwhile: {absent}: {html}"
        );
    }
    dom.in_runtime(|| {
        assert_eq!(
            review.retry.read().request.as_ref(),
            Some(&sent),
            "a live update and a reload keep the exact request"
        );
        assert_eq!(
            review.recover(),
            Some(sent.clone()),
            "the exact retained request"
        );
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(
        html.contains("Confirming client response…</button>"),
        "{html}"
    );
    assert!(!html.contains("<form"), "{html}");
    dom.in_runtime(|| {
        let confirmed = review
            .settle::<ClientReviewResultWire>(
                Ok(ClientReviewResultWire {
                    review: 2,
                    result_relay: 1,
                    official_version: 1,
                    context_topic_version: Some(9),
                    cursor: "c".into(),
                }),
                REVIEW_CONFLICT_TEXT,
            )
            .expect("confirmed");
        review.report(true, review_result_text(&confirmed, 1));
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(!html.contains("-recovery"), "{html}");
    assert!(
        !html.contains("client-result-relay-1-review-error"),
        "{html}"
    );
    assert!(html.contains("<p id=\"client-result-relay-1-review-result\" role=\"status\" tabindex=\"-1\">Client response recorded for relay 1 as response 2. It changed the existing context at Topic v9.</p></li>"), "{html}");
    // The form is offered again, against the live current response.
    assert!(
        html.contains("<summary>Record the client&#39;s response to relay 1</summary>"),
        "{html}"
    );
    assert!(
        html.contains("How this response relates to response 2<select"),
        "{html}"
    );
}

#[test]
fn only_a_reload_after_a_conflict_starts_a_new_response_command() {
    let (mut dom, probe) = relay_dom(relayed(vec![response(
        1,
        ClientReviewOutcomeWire::Accepted,
    )]));
    let review = dom.in_runtime(|| *probe.review.peek()).expect("mounted");
    let first = dom.in_runtime(|| {
        let mut retry = review.retry;
        let first = retry
            .write()
            .submit(1, |_| change_request("Change the scope."))
            .expect("sent");
        assert_eq!(
            review.settle::<ClientReviewResultWire>(Err(offline()), REVIEW_CONFLICT_TEXT),
            None
        );
        // While the outcome is unknown no other request can be sent.
        assert_eq!(retry.write().submit(1, |_| change_request("Other.")), None);
        let mut reload = probe.reload;
        reload += 1;
        first
    });
    settle_dom(&mut dom);
    dom.in_runtime(|| {
        assert_eq!(review.retry.read().request, Some(first.clone()));
        assert_eq!(review.recover(), Some(first.clone()));
        assert_eq!(
            review.settle::<ClientReviewResultWire>(
                Err(ServerFnError::new(crate::command::CONFLICT)),
                REVIEW_CONFLICT_TEXT
            ),
            None
        );
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(
            html.contains(&format!("<p id=\"client-result-relay-1-review-error\" role=\"alert\">{REVIEW_CONFLICT_TEXT}</p>")),
            "{html}"
        );
    assert!(!html.contains("-recovery"), "{html}");
    dom.in_runtime(|| {
        let mut retry = review.retry;
        // Without a reload the same input keeps its command id.
        let again = retry
            .write()
            .submit(1, |_| change_request("Change the scope."))
            .expect("sent");
        assert_eq!(again.command_id, first.command_id);
        assert_eq!(
            review.settle::<ClientReviewResultWire>(
                Err(ServerFnError::new(crate::command::CONFLICT)),
                REVIEW_CONFLICT_TEXT
            ),
            None
        );
        let mut reload = probe.reload;
        reload += 1;
    });
    settle_dom(&mut dom);
    dom.in_runtime(|| {
        let mut retry = review.retry;
        assert_eq!(
            retry.read().request,
            None,
            "the reload forgot the conflicted command"
        );
        let fresh = retry
            .write()
            .submit(1, |_| change_request("Change the scope."))
            .expect("sent");
        assert_ne!(fresh.command_id, first.command_id);
    });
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
