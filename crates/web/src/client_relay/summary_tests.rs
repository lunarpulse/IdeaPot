use super::summary::{ClientRelaySummaryDisplay, ClientRelaySummaryDisplayProps};
use super::*;

fn data() -> ClientRelaySummaryWire {
    ClientRelaySummaryWire {
        schema_version: 1,
        topic_version: 4,
        read_at_micros: 0,
        questions: 0,
        unconfirmed_questions: 0,
        no_response_questions: 0,
        statements: 0,
        official: None,
    }
}

#[derive(Clone, Routable, PartialEq)]
enum SummaryTestRoute {
    #[route("/")]
    SummaryRoot {},
}

#[component]
fn SummaryRoot() -> Element {
    let props = use_context::<ClientRelaySummaryDisplayProps>();
    ClientRelaySummaryDisplay(props)
}

fn render_state(value: Option<ClientRelaySummaryWire>, failed: bool, denied: bool) -> String {
    let mut dom = VirtualDom::new(|| rsx! { Router::<SummaryTestRoute> {} });
    let props = dom.in_scope(ScopeId::ROOT, || ClientRelaySummaryDisplayProps {
        topic_id: Uuid::from_u128(7).to_string(),
        snapshot: value.map(|value| (value, "cursor".into())),
        failed,
        denied,
        onretry: EventHandler::default(),
    });
    dom.provide_root_context(props);
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

fn render(value: Option<ClientRelaySummaryWire>, failed: bool) -> String {
    render_state(value, failed, false)
}

#[test]
fn summary_empty_counts_loading_error_and_retained_values_are_distinct() {
    let empty = render(Some(data()), false);
    assert!(empty.contains("No client questions or client statements are recorded yet."));
    assert!(empty.contains("data-reflected-cursor=\"cursor\""));
    assert!(!empty.contains("client-relay-summary-review"));
    let counts = ClientRelaySummaryWire {
        questions: 2,
        unconfirmed_questions: 2,
        no_response_questions: 1,
        statements: 3,
        ..data()
    };
    let loaded = render(Some(counts.clone()), false);
    assert!(loaded.contains("Client questions: 2 kept · 2 unconfirmed by client · 1 with no response recorded (not an answer, agreement or acceptance). Client statements recorded: 3."));
    assert_eq!(render(Some(counts), true), loaded);
    let loading = render(None, false);
    assert!(loading.contains("id=\"client-relay-summary-loading\""));
    assert!(loading.contains("Loading client relay summary…"));
    let failed = render(None, true);
    assert!(failed.contains("id=\"client-relay-summary-error\" role=\"alert\""));
    assert!(failed.contains("Retry client relay summary"));
    for html in [empty, loaded, loading, failed] {
        assert!(html.contains("id=\"client-relay-summary\""));
        assert!(html.contains("data-component=\"client-relay-summary\""));
        assert!(html.contains("aria-label=\"Client relay summary\""));
        assert!(html.contains("id=\"client-relay-link\""));
        assert!(html.contains("href=\"/topics/00000000-0000-0000-0000-000000000007/client-relay\""));
        assert!(html.contains(">Client relay (S-11)</a>"));
        assert!(!html.contains("<article"));
        assert!(!html.contains("role=\"status\""));
    }
}

#[test]
fn summary_review_reuses_current_and_past_official_view_sentences() {
    for review in [
        None,
        Some(ideapot_wire::LatestClientReviewWire {
            review: 1,
            result_relay: 1,
            official_version: 1,
            outcome: ClientReviewOutcomeWire::Accepted,
            source_time_micros: 0,
            currency: ResultRelayCurrencyWire::Current,
        }),
        Some(ideapot_wire::LatestClientReviewWire {
            review: 2,
            result_relay: 1,
            official_version: 1,
            outcome: ClientReviewOutcomeWire::ChangeRequested,
            source_time_micros: 0,
            currency: ResultRelayCurrencyWire::Replaced {
                current_official_version: 2,
            },
        }),
    ] {
        let version = if review.as_ref().is_some_and(|review| {
            matches!(review.currency, ResultRelayCurrencyWire::Replaced { .. })
        }) {
            2
        } else {
            1
        };
        let (status, past, line) = client_review_status(version, None, review.as_ref());
        let html = render(
            Some(ClientRelaySummaryWire {
                official: Some(ClientRelaySummaryOfficialWire {
                    official_version: version,
                    latest_client_relay: None,
                    latest_client_review: review,
                }),
                ..data()
            }),
            false,
        );
        assert!(html.contains("id=\"client-relay-summary-review\""));
        assert!(html.contains(&format!("data-client-review=\"{status}\"")));
        assert!(html.contains(&line.replace('\'', "&#x27;")), "{html}");
        if let Some(past) = past {
            assert!(html.contains(&format!("data-past-client-review=\"{past}\"")));
        }
        assert!(!html.contains("id=\"official-client-review\""));
    }
}

#[test]
fn only_relay_and_agreement_refresh_the_summary() {
    assert_eq!(
        CLIENT_RELAY_SUMMARY_KINDS,
        &[ChangeKind::ClientRelay, ChangeKind::Agreement]
    );
}

#[test]
fn denied_summary_renders_nothing_even_with_a_previous_value() {
    let html = render_state(Some(data()), true, true);
    assert!(!html.contains("<section"), "{html}");
    assert!(!html.contains("client-relay-link"), "{html}");
}
