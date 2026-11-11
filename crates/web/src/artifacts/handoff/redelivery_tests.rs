//! The delivered-version comparison, the re-delivery chain and re-delivery
//! mode of the handoff screen (story 7.10): fixed wording, what each part
//! shows and hides, and that a re-delivery request keeps its earlier export
//! number through every retry.
use super::attempt::*;
use super::compare::*;
use super::export::*;
use super::records::*;
use super::redelivery::*;
use super::*;

const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
/// 2026-11-10 00:00:00 UTC.
const NOV_10: i64 = 1_794_268_800_000_000;

fn topic() -> Uuid {
    Uuid::from_u128(7)
}

fn official_ref(version: u64) -> HandoffItemWire {
    HandoffItemWire::OfficialRecord {
        official_version: version,
    }
}

fn prd_ref(version: u64) -> HandoffItemWire {
    HandoffItemWire::ArtifactDraft {
        artifact_kind: BundleArtifactKindV1::Prd,
        version,
    }
}

fn relation_ref(relation: u64, version: u64) -> HandoffItemWire {
    HandoffItemWire::Relation { relation, version }
}

fn candidate(item: HandoffItemWire, title: &str) -> HandoffCandidateWire {
    HandoffCandidateWire {
        item,
        title: title.into(),
        lineage: "Lineage: 1 premise claims".into(),
        note: None,
    }
}

fn delivered(delivery: u64) -> HandoffDeliveryRecordWire {
    HandoffDeliveryRecordWire {
        delivery,
        confirmed_by: "jun".into(),
        delivered_on_micros: NOV_10,
    }
}

fn change(item: &str, text: &str, part: Option<&str>) -> HandoffChangeWire {
    HandoffChangeWire {
        item_title: item.into(),
        text: text.into(),
        part: part.map(str::to_owned),
    }
}

/// An export carrying the official record v2, PRD draft v1 and relation 1 v1.
fn record(export: u64, delivery: Option<HandoffDeliveryRecordWire>) -> HandoffExportRecordWire {
    HandoffExportRecordWire {
        export,
        context_version: 12,
        item_count: 3,
        exported_by: "mina".into(),
        exported_at_micros: NOV_10,
        target: "Implementation agent".into(),
        purpose: "Plan the pilot".into(),
        items: vec![
            "Official record v2".into(),
            "PRD draft v1".into(),
            "Relation 1 v1".into(),
        ],
        bundle_sha256: SHA.into(),
        delivery,
        item_refs: Vec::new(),
        redelivers: None,
        redelivered_as: Vec::new(),
        comparison: None,
    }
}

/// A delivered export that a re-delivery can start from.
fn head(export: u64) -> HandoffExportRecordWire {
    HandoffExportRecordWire {
        item_refs: vec![official_ref(2), prd_ref(1), relation_ref(1, 1)],
        comparison: Some(HandoffComparisonWire {
            changes: Vec::new(),
            withdrawn_sources: false,
            unavailable: false,
        }),
        ..record(export, Some(delivered(1)))
    }
}

#[component]
fn RecordsHarness(records: Vec<HandoffExportRecordWire>, told: Option<(u64, String)>) -> Element {
    let total = records.len() as u64;
    rsx! { RecordsSection { records, total, unavailable: false, busy: false, refusal: None, told, ondeliver: move |_| {}, onprepare: move |_| {} } }
}

fn render_records(records: Vec<HandoffExportRecordWire>) -> String {
    render_told(records, None)
}

fn render_told(records: Vec<HandoffExportRecordWire>, told: Option<(u64, String)>) -> String {
    let mut dom = VirtualDom::new_with_props(RecordsHarness, RecordsHarnessProps { records, told });
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

fn has_uuid(text: &str) -> bool {
    let bytes = text.as_bytes();
    let hex = |byte: u8| byte.is_ascii_hexdigit();
    (0..bytes.len().saturating_sub(35)).any(|start| {
        let window = &bytes[start..start + 36];
        window.iter().enumerate().all(|(at, byte)| match at {
            8 | 13 | 18 | 23 => *byte == b'-',
            _ => hex(*byte),
        })
    })
}

// ── Fixed wording ──────────────────────────────────────────────────────────

#[test]
fn the_fixed_sentences_are_the_plans() {
    assert_eq!(COMPARE_HEADING, "Delivered version vs current");
    assert_eq!(
        COMPARE_SCOPE,
        "Only recorded changes to the delivered items are compared."
    );
    assert_eq!(
        NO_CHANGE,
        "No recorded change to the delivered items since export."
    );
    assert_eq!(
        CHANGED,
        "Changed since delivery. The recipient still has the delivered version."
    );
    assert_eq!(
        NO_RECALL,
        "IdeaPot did not notify anyone outside and cannot recall, change or delete copies already given outside. A re-delivery adds a new copy; it does not replace earlier ones."
    );
    assert_eq!(
        COPIES_KEPT,
        "Withdrawing or deleting something here does not remove it from copies already given outside. How long records are kept and how they are deleted is not decided yet."
    );
    assert_eq!(PREPARE_REDELIVERY, "Prepare a re-delivery");
    assert_eq!(CANCEL_REDELIVERY, "Cancel re-delivery");
    assert_eq!(
        redelivery_notice(1),
        "Re-delivery of Export 1 to the same external target. Choose and confirm every item again; nothing carries over from the earlier confirmation."
    );
    assert_eq!(
        not_available_line("PRD draft v1"),
        "Delivered before but not available now: PRD draft v1"
    );
    assert_eq!(compared_heading(1), "Compared with Export 1");
    assert_eq!(
        identical_line(1),
        "This bundle is identical to the one delivered as Export 1."
    );
    assert_eq!(redelivers_line(1), "Re-delivers Export 1.");
    assert_eq!(
        redelivered_as_line(
            &HandoffSuccessorWire {
                export: 2,
                delivered: true
            },
            None
        ),
        "Re-delivered as Export 2."
    );
    assert_eq!(
        redelivered_as_line(
            &HandoffSuccessorWire {
                export: 3,
                delivered: false
            },
            None
        ),
        "A re-delivery was exported as Export 3; its delivery is not recorded yet."
    );
    assert_eq!(
        redelivered_as_line(
            &HandoffSuccessorWire {
                export: 3,
                delivered: false
            },
            Some(2)
        ),
        "A re-delivery was exported as Export 3; its delivery cannot be recorded because Export 2 was recorded as delivered."
    );
    assert_eq!(
        blocked_line(2),
        "Its delivery cannot be recorded because Export 2 was recorded as delivered."
    );
    assert_eq!(
        part_line("Official decision"),
        "Affected part: Official decision"
    );
    assert_eq!(part_line("undetermined"), "Affected part: undetermined");
}

// ── The server's re-delivery refusals ──────────────────────────────────────

#[test]
fn only_the_four_server_sentences_with_numbers_are_accepted_as_they_are() {
    for text in [
        "Export 1 can't be re-delivered because its delivery was never recorded.",
        "Export 12 was already re-delivered as Export 3. Start from the latest delivery.",
        "A re-delivery goes to the same external target as Export 2. Start a new handoff for a different target.",
        "Export 1 was already re-delivered by another export. Reload the handoff.",
    ] {
        assert_eq!(redelivery_message(text).as_deref(), Some(text), "{text}");
    }
    for text in [
        "",
        "Export  can't be re-delivered because its delivery was never recorded.",
        "Export x can't be re-delivered because its delivery was never recorded.",
        "Export 1 can't be re-delivered because its delivery was never recorded. Extra",
        "Export -1 was already re-delivered as Export 3. Start from the latest delivery.",
        "Export 1 was already re-delivered as Export . Start from the latest delivery.",
        "Export 1 was already re-delivered as Export 2x. Start from the latest delivery.",
        "A re-delivery goes to the same external target as Export 2.",
        "Topic workbench unavailable",
        "<b>Export 1 can't be re-delivered because its delivery was never recorded.</b>",
    ] {
        assert_eq!(redelivery_message(text), None, "{text:?}");
    }
    assert!(is_branch_refusal(
        "Export 3 was already re-delivered by another export. Reload the handoff."
    ));
    assert!(!is_branch_refusal(
        "Export 3 can't be re-delivered because its delivery was never recorded."
    ));
}

#[test]
fn a_preview_shows_a_redelivery_refusal_and_nothing_else_the_server_says() {
    let text = "Export 1 was already re-delivered as Export 2. Start from the latest delivery.";
    assert_eq!(
        preview_failure(&ServerFnError::new(text)),
        PreviewFailure::Redelivery(text.to_owned())
    );
    assert_eq!(
        preview_failure(&ServerFnError::new("Export 1 vanished")),
        PreviewFailure::Text(PREVIEW_FAILED)
    );
}

// ── Preparing a re-delivery ────────────────────────────────────────────────

#[test]
fn preparing_chooses_the_earlier_items_at_their_current_versions_with_nothing_confirmed() {
    let candidates = [
        candidate(official_ref(3), "Official record v3"),
        candidate(prd_ref(2), "PRD draft v2"),
        candidate(relation_ref(1, 2), "Relation 1"),
        candidate(
            HandoffItemWire::ArtifactDraft {
                artifact_kind: BundleArtifactKindV1::Ux,
                version: 1,
            },
            "UX draft v1",
        ),
    ];
    let prepared = prepare(&head(1), &candidates).expect("a delivered head");
    assert_eq!(prepared.redelivery.previous, 1);
    assert!(prepared.redelivery.missing(&candidates).is_empty());
    assert_eq!(prepared.target, "Implementation agent");
    assert_eq!(prepared.purpose, "Plan the pilot");
    let chosen: Vec<_> = prepared
        .picks
        .values()
        .map(|pick| (pick.item.clone(), pick.selected, pick.confirmed))
        .collect();
    assert_eq!(
        chosen,
        [
            (official_ref(3), true, false),
            (prd_ref(2), true, false),
            (relation_ref(1, 2), true, false),
        ],
        "the current version, chosen, and no confirmation carried over; the UX draft is not chosen"
    );
    // The request that results sends every item unconfirmed.
    assert!(selections(&prepared.picks, &candidates)
        .iter()
        .all(|selection| !selection.confirmed));
}

#[test]
fn an_earlier_item_that_is_no_candidate_any_more_is_named_not_chosen() {
    let candidates = [candidate(official_ref(2), "Official record v2")];
    let prepared = prepare(&head(1), &candidates).expect("prepared");
    assert_eq!(
        prepared.redelivery.missing(&candidates),
        ["PRD draft v1", "Relation 1 v1"],
        "the earlier labels, in the earlier order"
    );
    assert_eq!(prepared.picks.len(), 1);
}

#[test]
fn only_a_delivered_chain_head_can_be_prepared() {
    let candidates = [candidate(official_ref(2), "Official record v2")];
    // Not delivered.
    let undelivered = HandoffExportRecordWire {
        item_refs: vec![official_ref(2)],
        ..record(1, None)
    };
    assert!(prepare(&undelivered, &candidates).is_none());
    // Delivered, but the server sent no items: a later export was delivered.
    assert!(prepare(&record(1, Some(delivered(1))), &candidates).is_none());
    assert!(!can_redeliver(&record(1, Some(delivered(1)))));
    assert!(can_redeliver(&head(1)));
    assert!(!can_redeliver(&HandoffExportRecordWire {
        item_refs: vec![official_ref(2)],
        ..record(1, None)
    }));
}

// ── The chain lines ────────────────────────────────────────────────────────

#[test]
fn the_chain_lines_say_what_a_record_re_delivers_and_how_it_was_re_delivered() {
    let linked = HandoffExportRecordWire {
        redelivers: Some(1),
        redelivered_as: vec![
            HandoffSuccessorWire {
                export: 3,
                delivered: false,
            },
            HandoffSuccessorWire {
                export: 4,
                delivered: true,
            },
        ],
        ..record(2, Some(delivered(2)))
    };
    assert_eq!(
        chain_lines(&linked),
        [
            "Re-delivers Export 1.",
            "A re-delivery was exported as Export 3; its delivery cannot be recorded because Export 4 was recorded as delivered.",
            "Re-delivered as Export 4.",
        ]
    );
    assert!(chain_lines(&record(1, None)).is_empty());
}

// ── Rendering ──────────────────────────────────────────────────────────────

#[test]
fn a_delivered_record_always_shows_its_comparison_and_the_no_recall_notice() {
    let html = render_records(vec![head(1)]);
    assert!(html.contains("Delivered version vs current"), "{html}");
    assert!(html.contains(COMPARE_SCOPE), "{html}");
    assert!(html.contains(NO_CHANGE), "{html}");
    assert!(html.contains(NO_RECALL), "{html}");
    assert!(!html.contains(CHANGED), "{html}");
    assert!(
        !html.contains(COPIES_KEPT),
        "no withdrawal, no retention notice"
    );
    assert!(html.contains("class=\"handoff-compare-scope\""), "{html}");
    assert!(html.contains("class=\"handoff-no-recall\""), "{html}");
    // The block is under the record's own row.
    assert!(html.contains("id=\"handoff-record-1-compare\""), "{html}");
}

#[test]
fn an_undelivered_record_has_no_comparison_and_no_prepare_button() {
    let html = render_records(vec![HandoffExportRecordWire {
        item_refs: vec![official_ref(2)],
        ..record(1, None)
    }]);
    assert!(!html.contains(COMPARE_HEADING), "{html}");
    assert!(!html.contains(NO_RECALL), "{html}");
    assert!(!html.contains(PREPARE_REDELIVERY), "{html}");
    assert!(html.contains(NOT_RECORDED_DELIVERED), "{html}");
}

#[test]
fn changes_are_a_list_with_their_part_and_the_retention_notice_only_with_a_withdrawal() {
    let compared = HandoffExportRecordWire {
        comparison: Some(HandoffComparisonWire {
            changes: vec![
                change("Official record v2", "Official record v2 is under reconsideration.", None),
                change(
                    "PRD draft v1",
                    "PRD draft v1 needs review: Invariant 1 was revised: version 1 → 2.",
                    Some("Official decision"),
                ),
                change(
                    "PRD draft v1",
                    "PRD draft v1 needs review: A recorded change reached this part during reconsideration 1.",
                    Some("undetermined"),
                ),
                change(
                    "PRD draft v1",
                    "Sources used by PRD draft v1 were withdrawn or can no longer be read here: 1.",
                    None,
                ),
            ],
            withdrawn_sources: true,
            unavailable: false,
        }),
        ..head(1)
    };
    let html = render_records(vec![compared]);
    assert!(html.contains(CHANGED), "{html}");
    assert!(!html.contains(NO_CHANGE), "{html}");
    assert!(
        html.contains("<ul id=\"handoff-record-1-changes\">"),
        "{html}"
    );
    assert_eq!(
        html.matches("<li").count(),
        4 + 1,
        "four changes in the list: {html}"
    );
    assert!(
        html.contains("Official record v2 is under reconsideration."),
        "{html}"
    );
    assert!(html.contains("Affected part: Official decision"), "{html}");
    assert!(html.contains("Affected part: undetermined"), "{html}");
    assert!(
        html.contains(
            "Sources used by PRD draft v1 were withdrawn or can no longer be read here: 1."
        ),
        "{html}"
    );
    assert!(html.contains(COPIES_KEPT), "{html}");
    assert!(html.contains(NO_RECALL), "{html}");
}

#[test]
fn a_comparison_that_could_not_be_assessed_says_so_and_never_reads_as_no_change() {
    let unavailable = HandoffExportRecordWire {
        comparison: Some(HandoffComparisonWire {
            changes: Vec::new(),
            withdrawn_sources: false,
            unavailable: true,
        }),
        ..head(1)
    };
    let html = render_records(vec![unavailable]);
    assert!(html.contains(COMPARE_UNAVAILABLE), "{html}");
    assert!(!html.contains(NO_CHANGE), "{html}");
    assert!(!html.contains(CHANGED), "{html}");
    assert!(html.contains(NO_RECALL), "{html}");
    // A delivered record with no comparison at all is the same, not "none".
    let missing = HandoffExportRecordWire {
        comparison: None,
        ..head(1)
    };
    let html = render_records(vec![missing]);
    assert!(html.contains(COMPARE_UNAVAILABLE), "{html}");
    assert!(!html.contains(NO_CHANGE), "{html}");
}

#[test]
fn the_prepare_button_and_the_chain_show_only_where_they_apply() {
    let first = HandoffExportRecordWire {
        redelivered_as: vec![HandoffSuccessorWire {
            export: 2,
            delivered: true,
        }],
        ..record(1, Some(delivered(1)))
    };
    let second = HandoffExportRecordWire {
        redelivers: Some(1),
        ..head(2)
    };
    let html = render_records(vec![second, first]);
    assert_eq!(html.matches(PREPARE_REDELIVERY).count(), 1, "{html}");
    let button = html
        .find("id=\"handoff-record-2-redeliver\"")
        .expect("export 2 offers it");
    assert!(
        html.find("id=\"handoff-record-1-redeliver\"").is_none(),
        "{html}"
    );
    assert!(button > html.find("id=\"handoff-record-2\"").unwrap());
    assert!(html.contains("Re-delivers Export 1."), "{html}");
    assert!(html.contains("Re-delivered as Export 2."), "{html}");
    // The earlier record's own lines are unchanged next to the chain.
    for line in [
        "Export 1 — Topic v12 — 3 items — exported by mina at ",
        "Target: Implementation agent",
        "Purpose: Plan the pilot",
        "Items: Official record v2, PRD draft v1, Relation 1 v1",
        &format!("SHA-256: {SHA}"),
        "Delivered on ",
    ] {
        assert!(html.contains(line), "{line}: {html}");
    }
}

#[test]
fn a_branch_refusal_shows_under_its_export_in_the_servers_words() {
    let sentence = "Export 1 was already re-delivered by another export. Reload the handoff.";
    let html = render_told(
        vec![record(3, None), record(2, None)],
        Some((3, sentence.to_owned())),
    );
    assert_eq!(html.matches(sentence).count(), 1, "{html}");
    let start = html.find("id=\"handoff-record-3\"").unwrap();
    let end = html.find("id=\"handoff-record-2\"").unwrap();
    let (first, second) = if start < end {
        (&html[start..end], &html[end..])
    } else {
        (&html[end..start], &html[start..])
    };
    let (three, two) = if start < end {
        (first, second)
    } else {
        (second, first)
    };
    assert!(three.contains(sentence));
    assert!(!two.contains(sentence));
}

#[test]
fn the_chain_and_the_comparison_render_no_uuid_or_url() {
    let compared = HandoffExportRecordWire {
        redelivers: Some(1),
        redelivered_as: vec![HandoffSuccessorWire {
            export: 3,
            delivered: false,
        }],
        comparison: Some(HandoffComparisonWire {
            changes: vec![change("Relation 1 v1", "Relation 1 was retracted.", None)],
            withdrawn_sources: false,
            unavailable: false,
        }),
        ..head(2)
    };
    let html = render_records(vec![compared]);
    assert!(!has_uuid(&html), "{html}");
    assert!(!html.contains("http"), "{html}");
}

// ── Re-delivery mode in the form and the result ────────────────────────────

#[component]
fn FormHarness(redelivery: Option<Redelivery>) -> Element {
    let draft = Draft {
        picks: use_signal(Picks::new),
        target: use_signal(|| "Implementation agent".to_owned()),
        purpose: use_signal(|| "Plan the pilot".to_owned()),
        shown: use_signal(|| None::<Shown>),
        error: use_signal(|| None::<String>),
        sequence: use_signal(|| 0_u64),
        pending: use_signal(|| false),
        redelivery: use_signal(|| None::<Redelivery>),
    };
    rsx! { HandoffForm { draft, candidates: Vec::new(), redelivery, onpreview: move |()| {}, oncancel: move |()| {} } }
}

fn render_form(redelivery: Option<Redelivery>) -> String {
    let mut dom = VirtualDom::new_with_props(FormHarness, FormHarnessProps { redelivery });
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

#[test]
fn the_plain_form_is_closed_with_an_editable_target_and_has_no_redelivery_notice() {
    let html = render_form(None);
    assert!(
        !html.contains("<details class=\"mt-4 rounded border border-rule p-4\" open"),
        "{html}"
    );
    assert!(!html.contains("readonly"), "{html}");
    assert!(!html.contains("handoff-redelivery"), "{html}");
    assert!(!html.contains(CANCEL_REDELIVERY), "{html}");
}

#[test]
fn a_redelivery_form_is_open_with_the_earlier_target_locked_and_a_way_out() {
    let html = render_form(Some(Redelivery {
        previous: 1,
        earlier: vec![(prd_ref(1), "PRD draft v1".into())],
    }));
    assert!(html.contains(" open"), "{html}");
    assert!(html.contains("readonly"), "{html}");
    assert!(html.contains("value=\"Implementation agent\""), "{html}");
    assert!(html.contains("id=\"handoff-redelivery\""), "{html}");
    assert!(html.contains(&redelivery_notice(1)), "{html}");
    assert!(
        html.contains("Delivered before but not available now: PRD draft v1"),
        "{html}"
    );
    assert!(html.contains(CANCEL_REDELIVERY), "{html}");
}

fn preview_of(redelivery: Option<HandoffRedeliveryPreviewWire>) -> HandoffPreviewWire {
    HandoffPreviewWire {
        schema_version: 1,
        topic_version: 9,
        read_at_micros: 1,
        included: vec![HandoffIncludedWire {
            title: "Official record v2".into(),
        }],
        excluded: Vec::new(),
        bundle_json: Some("{}".into()),
        bundle_sha256: Some(SHA.into()),
        exportable: true,
        redelivery,
    }
}

fn render_result(preview: HandoffPreviewWire) -> String {
    let mut dom = VirtualDom::new_with_props(
        ResultView,
        ResultViewProps {
            preview,
            stale: false,
        },
    );
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

#[test]
fn a_redelivery_preview_compares_with_the_earlier_export_and_says_when_identical() {
    let html = render_result(preview_of(Some(HandoffRedeliveryPreviewWire {
        previous_export: 1,
        rows: vec![
            "Unchanged: Official record v2".into(),
            "Delivered: PRD draft v1 → Now: PRD draft v2".into(),
            "Delivered: Relation 1 v1 → Not included".into(),
            "New: UX draft v1".into(),
        ],
        identical: true,
    })));
    assert!(html.contains("Compared with Export 1"), "{html}");
    for row in [
        "Unchanged: Official record v2",
        "Delivered: PRD draft v1 → Now: PRD draft v2",
        "Delivered: Relation 1 v1 → Not included",
        "New: UX draft v1",
    ] {
        assert!(html.contains(row), "{row}: {html}");
    }
    assert!(
        html.contains("This bundle is identical to the one delivered as Export 1."),
        "{html}"
    );
    let plain = render_result(preview_of(None));
    assert!(!plain.contains("Compared with"), "{plain}");
    assert!(!plain.contains("identical"), "{plain}");
    let different = render_result(preview_of(Some(HandoffRedeliveryPreviewWire {
        previous_export: 1,
        rows: Vec::new(),
        identical: false,
    })));
    assert!(different.contains("Compared with Export 1"), "{different}");
    assert!(!different.contains("identical"), "{different}");
}

// ── The retained request ───────────────────────────────────────────────────

fn redelivery_shown() -> Shown {
    let request = preview_request(
        topic(),
        "Implementation agent".into(),
        "Plan the pilot".into(),
        vec![HandoffSelectionWire {
            item: official_ref(2),
            confirmed: true,
        }],
        Some(1),
    );
    Shown {
        preview: preview_of(Some(HandoffRedeliveryPreviewWire {
            previous_export: 1,
            rows: Vec::new(),
            identical: false,
        })),
        request,
        under: None,
    }
}

fn transport() -> ServerFnError {
    ServerFnError::Request(dioxus::fullstack::RequestError::Connect("closed".into()))
}

#[test]
fn the_preview_and_the_export_request_name_the_earlier_export() {
    let plain = preview_request(topic(), "t".into(), "p".into(), Vec::new(), None);
    assert_eq!(plain.redelivers, None);
    let shown = redelivery_shown();
    assert_eq!(shown.request.redelivers, Some(1));
    let mut state = ExportState::default();
    let (request, _) = state.start(Some(&shown)).expect("sent");
    assert_eq!(request.redelivers, Some(1));
    assert_eq!(request.bundle_sha256, SHA);
    // An export of a preview that is no re-delivery names none.
    let mut plain_state = ExportState::default();
    let plain_shown = Shown {
        request: plain,
        preview: preview_of(None),
        under: None,
    };
    let (sent, _) = plain_state.start(Some(&plain_shown)).expect("sent");
    assert_eq!(sent.redelivers, None);
}

#[test]
fn a_lost_response_retries_the_exact_request_with_the_earlier_export() {
    let shown = redelivery_shown();
    let mut state = ExportState::default();
    let (request, generation) = state.start(Some(&shown)).expect("sent");
    assert_eq!(state.settle(generation, Err(transport())), Settled::Unknown);
    // Reads, reloads and a new preview never change it.
    state.after_read(ReadState::Ready);
    assert_eq!(state.attempt.retained.as_ref(), Some(&request));
    // A remount keeps it unknown with the same body and command id.
    let mut entries = BTreeMap::new();
    kept(
        &mut entries,
        topic(),
        Unresolved {
            export: state.attempt.clone(),
            delivery: Attempt::default(),
        },
    );
    let back = restored(&mut entries, topic());
    let mut screen = ExportState {
        attempt: back.export,
        outcome: None,
    };
    let (again, _) = screen.recover().expect("recoverable");
    assert_eq!(again, request);
    assert_eq!(again.redelivers, Some(1));
    assert_eq!(again.command_id, request.command_id);
    // A new attempt is not allowed while it is unknown.
    assert!(screen.start(Some(&shown)).is_none());
}

#[test]
fn a_redelivery_refusal_of_an_export_is_definite_and_ends_the_request() {
    let shown = redelivery_shown();
    let mut state = ExportState::default();
    let (_, generation) = state.start(Some(&shown)).expect("sent");
    let text = "Export 1 was already re-delivered as Export 2. Start from the latest delivery.";
    assert_eq!(
        state.settle(generation, Err(ServerFnError::new(text))),
        Settled::Definite { refresh: false }
    );
    assert_eq!(
        state.outcome,
        Some(ExportOutcome::Declined(text.to_owned()))
    );
    assert!(
        !state.attempt.unknown,
        "not an unknown outcome: no retry button"
    );
    assert!(state.attempt.retained.is_none());
    // Any other sentence naming an export is still an unknown outcome.
    let (_, generation) = state.start(Some(&shown)).expect("sent again");
    assert_eq!(
        state.settle(generation, Err(ServerFnError::new("Export 1 exploded"))),
        Settled::Unknown
    );
}

#[test]
fn a_branch_refusal_of_a_delivery_is_definite_and_names_its_export() {
    let mut state = DeliveryState::default();
    let (_, generation) = state.start(topic(), 3, NOV_10).expect("sent");
    let text = "Export 1 was already re-delivered by another export. Reload the handoff.";
    assert_eq!(
        state.settle(generation, Err(ServerFnError::new(text))),
        Settled::Definite { refresh: true }
    );
    assert_eq!(state.told, Some((3, text.to_owned())));
    assert!(!state.attempt.unknown);
    assert!(state.attempt.retained.is_none());
    // A new statement clears it; lost access drops it with the rest.
    let (_, generation) = state.start(topic(), 3, NOV_10).expect("sent");
    assert_eq!(state.told, None);
    assert_eq!(
        state.settle(generation, Err(ServerFnError::new("not found"))),
        Settled::Lost
    );
    let mut told = DeliveryState {
        told: Some((3, text.to_owned())),
        ..DeliveryState::default()
    };
    assert!(told.affected_by(ReadState::Denied));
    told.after_read(ReadState::Denied);
    assert_eq!(told.told, None);
}

// ── Review fixes ───────────────────────────────────────────────────────────

#[component]
fn ForgetHarness() -> Element {
    let draft = Draft {
        picks: use_signal(Picks::new),
        target: use_signal(|| "Implementation agent".to_owned()),
        purpose: use_signal(|| "Plan the pilot".to_owned()),
        shown: use_signal(|| None::<Shown>),
        error: use_signal(|| None::<String>),
        sequence: use_signal(|| 0_u64),
        pending: use_signal(|| false),
        redelivery: use_signal(|| {
            Some(Redelivery {
                previous: 1,
                earlier: vec![(official_ref(2), "Official record v2".into())],
            })
        }),
    };
    // A failed read: the mode and everything it filled in go together.
    draft.forget();
    rsx! { HandoffForm { draft, candidates: Vec::new(), redelivery: (draft.redelivery)(), onpreview: move |()| {}, oncancel: move |()| {} } }
}

#[test]
fn a_failed_read_resets_the_whole_redelivery_form_so_no_unlinked_handoff_can_follow() {
    let mut dom = VirtualDom::new(ForgetHarness);
    dom.rebuild_in_place();
    let html = dioxus_ssr::render(&dom);
    assert!(!html.contains("handoff-redelivery"), "{html}");
    assert!(!html.contains("readonly"), "{html}");
    assert!(
        !html.contains("Implementation agent"),
        "the earlier target is gone: {html}"
    );
    assert!(
        !html.contains("Plan the pilot"),
        "the earlier purpose is gone: {html}"
    );
}

#[test]
fn the_missing_notice_follows_the_candidates_of_the_moment() {
    let mode = Redelivery {
        previous: 1,
        earlier: vec![
            (official_ref(2), "Official record v2".into()),
            (prd_ref(1), "PRD draft v1".into()),
        ],
    };
    let both = [
        candidate(official_ref(3), "Official record v3"),
        candidate(prd_ref(2), "PRD draft v2"),
    ];
    assert!(mode.missing(&both).is_empty());
    // The PRD draft stops being offered after the form opened.
    assert_eq!(mode.missing(&both[..1]), ["PRD draft v1"]);
    assert_eq!(mode.missing(&[]), ["Official record v2", "PRD draft v1"]);
    let html = {
        let mut dom = VirtualDom::new_with_props(
            NoticeHarness,
            NoticeHarnessProps {
                redelivery: mode.clone(),
                missing: mode.missing(&both[..1]),
            },
        );
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    };
    assert!(
        html.contains("Delivered before but not available now: PRD draft v1"),
        "{html}"
    );
    assert!(!html.contains("Official record v2"), "{html}");
    assert!(!PREPARE_STALE.is_empty());
}

#[component]
fn NoticeHarness(redelivery: Redelivery, missing: Vec<String>) -> Element {
    rsx! { RedeliveryNotice { redelivery, missing, oncancel: move |()| {} } }
}

#[test]
fn a_sibling_of_a_delivered_re_delivery_says_it_cannot_be_delivered_and_offers_no_form() {
    let first = HandoffExportRecordWire {
        redelivered_as: vec![
            HandoffSuccessorWire {
                export: 2,
                delivered: true,
            },
            HandoffSuccessorWire {
                export: 3,
                delivered: false,
            },
        ],
        ..record(1, Some(delivered(1)))
    };
    let delivered_sibling_record = HandoffExportRecordWire {
        redelivers: Some(1),
        ..record(2, Some(delivered(2)))
    };
    let blocked = HandoffExportRecordWire {
        redelivers: Some(1),
        ..record(3, None)
    };
    let records = vec![
        blocked.clone(),
        delivered_sibling_record.clone(),
        first.clone(),
    ];
    assert_eq!(delivered_sibling(&blocked, &records), Some(2));
    assert_eq!(delivered_sibling(&delivered_sibling_record, &records), None);
    assert_eq!(delivered_sibling(&first, &records), None);
    // An earlier export the list does not hold is unknown: no claim is made.
    assert_eq!(delivered_sibling(&blocked, &records[..2]), None);
    let html = render_records(records);
    assert!(
        html.contains(
            "Its delivery cannot be recorded because Export 2 was recorded as delivered."
        ),
        "{html}"
    );
    assert!(
        html.contains("A re-delivery was exported as Export 3; its delivery cannot be recorded because Export 2 was recorded as delivered."),
        "{html}"
    );
    assert!(!html.contains("its delivery is not recorded yet"), "{html}");
    assert!(!html.contains("Record the delivery of export 3"), "{html}");
    assert!(html.contains("Re-delivered as Export 2."), "{html}");
}

#[test]
fn a_refusal_and_a_server_sentence_never_share_one_dom_id() {
    let html = render_told(
        vec![record(3, None)],
        Some((
            3,
            "Export 1 was already re-delivered by another export. Reload the handoff.".to_owned(),
        )),
    );
    assert_eq!(
        html.matches("id=\"handoff-record-3-delivery-error\"")
            .count(),
        1,
        "{html}"
    );
}
