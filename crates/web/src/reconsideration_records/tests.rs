// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::*;

const ONLY_RELATED_TEXT: &str = "Only related members can confirm that no change is needed.";

fn cause(topic_version: u64, opened: bool) -> ReconsiderationCauseWire {
    ReconsiderationCauseWire {
        topic_version,
        text: format!("“Pilot log” changed at Topic v{topic_version}."),
        opened,
    }
}

fn confirmation(member: &str, topic_version: u64, counts: bool) -> NoChangeConfirmationWire {
    NoChangeConfirmationWire {
        member: member.into(),
        reason: format!("Mirrored elsewhere by {member}"),
        topic_version,
        confirmed_at_micros: 3_000_000,
        counts,
    }
}

fn open(number: u64) -> ReconsiderationWire {
    ReconsiderationWire {
        reconsideration: number,
        official_version: 1,
        agreed_topic_version: 6,
        opened_topic_version: 7,
        opened_at_micros: 2_000_000,
        status: ReconsiderationStatusWire::Open,
        closed_topic_version: None,
        closed_at_micros: None,
        reofficialized_as: None,
        causes: vec![cause(7, true), cause(8, false)],
        confirmations: vec![],
        confirmed: 0,
        required: 2,
        too_few: false,
        viewer_may_confirm: true,
        viewer_confirmed: false,
    }
}

fn closed(number: u64, status: ReconsiderationStatusWire) -> ReconsiderationWire {
    ReconsiderationWire {
        status,
        closed_topic_version: Some(8),
        closed_at_micros: Some(4_000_000),
        reofficialized_as: (status == ReconsiderationStatusWire::Reofficialized).then_some(2),
        confirmations: if status == ReconsiderationStatusWire::NoChangeNeeded {
            vec![
                confirmation("observer", 8, true),
                confirmation("owner", 8, true),
            ]
        } else {
            vec![]
        },
        confirmed: 2,
        viewer_may_confirm: false,
        ..open(number)
    }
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

fn assert_quiet(html: &str) {
    for absent in ["<article", "role=\"status\"", "role=\"alert\"", "00000000-"] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

#[component]
fn RecordsHarness(items: Vec<ReconsiderationWire>) -> Element {
    rsx! { ReconsiderationRecords { prefix: "official", items, topic_version: 9 } }
}

fn render_records(items: Vec<ReconsiderationWire>) -> String {
    let mut dom = VirtualDom::new_with_props(RecordsHarness, RecordsHarnessProps { items });
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

#[test]
fn records_show_each_state_with_causes_and_confirmations() {
    let mut current = open(3);
    current.confirmations = vec![
        confirmation("owner", 8, false),
        confirmation("observer", 9, true),
    ];
    let html = render_records(vec![
        current,
        closed(2, ReconsiderationStatusWire::NoChangeNeeded),
        closed(1, ReconsiderationStatusWire::Reofficialized),
    ]);
    assert_in_order(
        &html,
        &[
            "<ol id=\"official-reconsiderations\"",
            "<li id=\"official-reconsideration-3\" data-reconsideration-state=\"open\">",
            "Reconsideration 3 of official version 1 — open since Topic v7",
            "<p>Agreed at Topic v6. Opened at Topic v7 · 1970-01-01 00:00:02 UTC</p>",
            "Causes</h4>",
            "<li data-opened=\"true\">Opened reconsideration — Topic v7: “Pilot log” changed at Topic v7.</li>",
            "<li data-opened=\"false\">Added while open — Topic v8: “Pilot log” changed at Topic v8.</li>",
            "No change needed</h4>",
            "<li>owner: Mirrored elsewhere by owner · Topic v8 · 1970-01-01 00:00:03 UTC — does not count at Topic v9</li>",
            "<li>observer: Mirrored elsewhere by observer · Topic v9 · 1970-01-01 00:00:03 UTC</li>",
            "<li id=\"official-reconsideration-2\" data-reconsideration-state=\"no_change_needed\">",
            "Reconsideration 2 of official version 1 — closed at Topic v8: no change needed",
            "<li>observer: Mirrored elsewhere by observer · Topic v8 · 1970-01-01 00:00:03 UTC</li>",
            "<li>owner: Mirrored elsewhere by owner · Topic v8 · 1970-01-01 00:00:03 UTC</li>",
            "<li id=\"official-reconsideration-1\" data-reconsideration-state=\"reofficialized\">",
            "Reconsideration 1 of official version 1 — closed by official version 2 at Topic v8",
        ],
    );
    assert_eq!(html.matches("does not count").count(), 1, "{html}");
    // A reofficialized reconsideration without confirmations has no heading for them.
    let tail = &html[html.find("official-reconsideration-1").unwrap()..];
    assert!(!tail.contains("No change needed"), "{tail}");
    assert_quiet(&html);
}

#[test]
fn the_panel_states_the_reconsideration_causes_closing_rule_and_tally() {
    let mut item = open(1);
    item.confirmations = vec![confirmation("owner", 9, true)];
    item.confirmed = 1;
    let html = render_panel(item);
    assert_in_order(
        &html,
        &[
            "<section id=\"decision-reconsideration\" aria-labelledby=\"decision-reconsideration-heading\"",
            "<h3 id=\"decision-reconsideration-heading\" class=\"type-label\">Reconsideration 1 is open for official version 1</h3>",
            "<p id=\"decision-reconsideration-status\">A recorded change reached the topic context that official version 1 was agreed in (Topic v6). Official version 1 stays recorded as the past agreement and is not deleted; it is not the current agreement while reconsideration is open.</p>",
            "Causes</h4>",
            "<ol id=\"decision-reconsideration-causes\"><li data-opened=\"true\">Opened reconsideration — Topic v7: “Pilot log” changed at Topic v7.</li><li data-opened=\"false\">Added while open — Topic v8: “Pilot log” changed at Topic v8.</li></ol>",
            "<p id=\"decision-reconsideration-closes\">Reconsideration closes only when every related member explicitly agrees again and the decision is officialized as a new official version, or when every related member confirms at Topic v9 that no change is needed.</p>",
            "No change needed</h4>",
            "<p id=\"decision-no-change-tally\">1 of 2 related members confirmed at Topic v9 that no change is needed.</p>",
            "<ul id=\"decision-no-change-confirmations\"><li>owner: Mirrored elsewhere by owner · Topic v9 · 1970-01-01 00:00:03 UTC</li></ul></section>",
        ],
    );
    // The confirmation is not the panel's: it follows the section on the
    // frame's state, so it outlives the reconsideration.
    for absent in [
        "<form",
        "<details",
        "<button",
        "confirm-no-change",
        "id=\"no-change",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    assert!(!html.contains(ONLY_RELATED_TEXT), "{html}");
    assert_quiet(&html);
}

#[test]
fn the_viewer_line_replaces_the_form_when_confirmed_or_not_related() {
    let mut confirmed = open(1);
    confirmed.viewer_confirmed = true;
    confirmed.viewer_may_confirm = false;
    let html = render_panel(confirmed);
    assert!(
        html.contains("<p>You confirmed at Topic v9 that no change is needed.</p>"),
        "{html}"
    );
    assert!(!html.contains("<details"), "{html}");
    assert!(!html.contains(ONLY_RELATED_TEXT), "{html}");
    let mut unrelated = open(1);
    unrelated.viewer_may_confirm = false;
    let html = render_panel(unrelated);
    assert!(
        html.contains(&format!("<p>{ONLY_RELATED_TEXT}</p>")),
        "{html}"
    );
    assert!(!html.contains("<details"), "{html}");
    assert!(!html.contains("<form"), "{html}");
    assert!(html.contains("decision-no-change-tally"), "{html}");
    assert_quiet(&html);
}

#[test]
fn too_few_related_members_replace_the_tally_and_no_confirmations_render_no_list() {
    let mut item = open(1);
    item.too_few = true;
    item.required = 1;
    let html = render_panel(item);
    assert!(html.contains("<p id=\"decision-no-change-tally\">Confirming that no change is needed needs at least two related members.</p>"), "{html}");
    assert!(!html.contains("related members confirmed at"), "{html}");
    assert!(!html.contains("decision-no-change-confirmations"), "{html}");
}

#[component]
fn PanelHarness(item: ReconsiderationWire) -> Element {
    rsx! {
        ReconsiderationPanel { topic_version: 9, item }
    }
}

fn render_panel(item: ReconsiderationWire) -> String {
    let mut dom = VirtualDom::new_with_props(PanelHarness, PanelHarnessProps { item });
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}
