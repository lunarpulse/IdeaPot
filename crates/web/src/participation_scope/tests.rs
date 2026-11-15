// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::*;
use ideapot_wire::RelatedMemberWire;

const RAISE_HELP_TEXT: &str = "You are not a related member of this topic. Object if the decision affects you and you should take part in it. Your objection, its reasons and your handle are visible to every topic member, and it counts as your own Accept judgment. Objecting gives you no access to anything new; you become a related member only if the topic owner and every related member also accept.";
const JUDGE_HELP_TEXT: &str = "Your judgment, its reason and your handle are visible to every topic member. The objection is decided only when every required party states the same judgment; until then you can state a different judgment.";
const NOT_PARTY_TEXT: &str =
    "Only the topic owner, the objector and the related members judge a participation objection.";

const TOPIC: u128 = 7;

fn topic() -> Uuid {
    Uuid::from_u128(TOPIC)
}

fn statement(party: &str, judgment: ScopeJudgmentWire) -> ScopeStatementWire {
    ScopeStatementWire {
        party: party.into(),
        judgment,
        reason: format!("{party} reason"),
        topic_version: 4,
        stated_at_micros: 3_000_000,
    }
}

fn party(
    handle: &str,
    roles: (bool, bool, bool),
    judgment: Option<ScopeJudgmentWire>,
) -> ScopePartyWire {
    ScopePartyWire {
        handle: handle.into(),
        owner: roles.0,
        objector: roles.1,
        related: roles.2,
        judgment: judgment.map(|judgment| statement(handle, judgment)),
    }
}

/// Owner and observer related, consultant the objector; only the
/// objector stated.
fn reviewing(n: u64) -> ScopeObjectionWire {
    ScopeObjectionWire {
        objection: n,
        version: 2,
        objector: "consultant".into(),
        raised_topic_version: 4,
        raised_at_micros: 2_000_000,
        impact: "My team runs the rollout".into(),
        reason: "I operate the scripts".into(),
        status: ScopeObjectionStatusWire::Reviewing,
        pending: None,
        stated: 1,
        required: 3,
        parties: vec![
            party("owner", (true, false, true), None),
            party(
                "consultant",
                (false, true, false),
                Some(ScopeJudgmentWire::Accept),
            ),
            party("observer", (false, false, true), None),
        ],
        resolution: None,
        viewer_may_judge: true,
    }
}

fn unresolved(n: u64, pending: ScopePendingWire) -> ScopeObjectionWire {
    ScopeObjectionWire {
        status: ScopeObjectionStatusWire::Unresolved,
        pending: Some(pending),
        stated: 2,
        ..reviewing(n)
    }
}

fn decided(n: u64, outcome: ScopeOutcomeWire) -> ScopeObjectionWire {
    let judgment = match outcome {
        ScopeOutcomeWire::Accepted => ScopeJudgmentWire::Accept,
        ScopeOutcomeWire::Rejected => ScopeJudgmentWire::Reject,
    };
    ScopeObjectionWire {
        status: match outcome {
            ScopeOutcomeWire::Accepted => ScopeObjectionStatusWire::Accepted,
            ScopeOutcomeWire::Rejected => ScopeObjectionStatusWire::Rejected,
        },
        stated: 0,
        required: 0,
        resolution: Some(ScopeResolutionWire {
            outcome,
            topic_version: 5,
            related_from_topic_version: (outcome == ScopeOutcomeWire::Accepted).then_some(7),
            resolved_at_micros: 4_000_000,
            judgments: vec![
                statement("owner", judgment),
                statement("consultant", judgment),
                statement("observer", judgment),
            ],
        }),
        viewer_may_judge: false,
        ..reviewing(n)
    }
}

fn scope(objections: Vec<ScopeObjectionWire>) -> ParticipationScopeWire {
    ParticipationScopeWire {
        related: vec![
            RelatedMemberWire {
                handle: "observer".into(),
                reason: "Reviews the pilot evidence".into(),
            },
            RelatedMemberWire {
                handle: "owner".into(),
                reason: "Owns the pilot scope".into(),
            },
        ],
        viewer_may_raise: false,
        viewer_open_objection: None,
        objections,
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

/// No article, no identifier and no status or alert before any action.
fn assert_quiet(html: &str) {
    for absent in ["<article", "role=\"status\"", "role=\"alert\"", "00000000-"] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

/// The forms' landing reads, with the frame they keep their state in.
fn frame_reads() -> LandingReads {
    crate::test_support::provide_frame(&crate::form::tests::fixtures::topic_data(vec![]));
    crate::impact_forms::impact_reads(std::rc::Rc::new(crate::form::tests::impact_read()), None)
}

#[component]
fn SectionHarness(scope: ParticipationScopeWire) -> Element {
    let reads = frame_reads();
    rsx! { ScopeSection { topic_id: topic(), scope, reads, reload_generation: 0 } }
}

#[component]
fn ObjectionHarness(objection: ScopeObjectionWire) -> Element {
    let reads = frame_reads();
    rsx! { ol { ObjectionRecord { topic_id: topic(), objection, reads, reload_generation: 0 } } }
}

fn render_section(data: ParticipationScopeWire) -> String {
    let mut dom = VirtualDom::new_with_props(SectionHarness, SectionHarnessProps { scope: data });
    crate::test_support::provide_frame_roots(&mut dom);
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

fn render_objection(objection: ScopeObjectionWire) -> String {
    let mut dom = VirtualDom::new_with_props(ObjectionHarness, ObjectionHarnessProps { objection });
    crate::test_support::provide_frame_roots(&mut dom);
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

#[test]
fn the_section_states_the_rule_the_related_members_and_the_empty_list() {
    let html = render_section(scope(vec![]));
    assert_in_order(
        &html,
        &[
            "<section id=\"impact-scope\" aria-labelledby=\"impact-scope-heading\"",
            "<h2 id=\"impact-scope-heading\" class=\"type-heading\">Participation scope</h2>",
            &format!(
                "<p id=\"impact-scope-rule\">{}</p>",
                Text::english().get(Msg::ScopeRule)
            ),
            "Related members and participation reasons</h3>",
            "<ul id=\"impact-scope-related\">",
            "<li class=\"pre-wrap\">observer: Reviews the pilot evidence</li>",
            "<li class=\"pre-wrap\">owner: Owns the pilot scope</li></ul>",
            "Participation objections</h3>",
            "<p id=\"impact-scope-none\">No participation objections in this topic.</p></section>",
        ],
    );
    for absent in [
        "No related members yet.",
        "Raise a participation objection",
        "Object to the participation scope",
        "scope-objection-open",
        "<form",
        "<ol",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    assert_quiet(&html);

    let mut nobody = scope(vec![]);
    nobody.related.clear();
    let html = render_section(nobody);
    assert!(
        html.contains(
            "Related members and participation reasons</h3><p>No related members yet.</p>"
        ),
        "{html}"
    );
    assert!(!html.contains("impact-scope-related"), "{html}");
    assert_eq!(
        crate::scope_objection::scope_href(topic()),
        "/topics/00000000-0000-0000-0000-000000000007/impact#impact-scope"
    );
}

#[test]
fn the_objection_form_shows_only_to_a_member_who_may_raise_and_the_open_line_replaces_it() {
    let mut data = scope(vec![]);
    data.viewer_may_raise = true;
    let html = render_section(data.clone());
    assert_in_order(
        &html,
        &[
            "<ul id=\"impact-scope-related\">",
            "id=\"raise-scope-objection-toggle\"",
            "aria-expanded=\"false\"",
            "Raise a participation objection",
            "<div id=\"raise-scope-objection-form\"",
            "<form id=\"raise-scope-objection-form-element\" aria-label=\"Object to the participation scope\" novalidate",
            "How the decision affects you</label><textarea id=\"raise-scope-objection-impact\"",
            "Why you should take part</label><textarea id=\"raise-scope-objection-reason\"",
            &format!("<p id=\"raise-scope-objection-note\" class=\"form-note\">{RAISE_HELP_TEXT}</p>"),
            "Submit objection",
            "Participation objections</h3>",
        ],
    );
    assert_quiet(&html);

    data.viewer_may_raise = false;
    data.viewer_open_objection = Some(2);
    data.objections = vec![reviewing(2), decided(1, ScopeOutcomeWire::Rejected)];
    let html = render_section(data);
    assert!(
        html.contains("<p id=\"scope-objection-open\">Your participation objection 2 is open.</p>"),
        "{html}"
    );
    for absent in [
        "raise-scope-objection-toggle",
        "Object to the participation scope",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    // Newest first, as read.
    assert_in_order(
        &html,
        &[
            "<ol id=\"impact-scope-objections\"",
            "<li id=\"impact-scope-objection-2\" data-objection-status=\"reviewing\"",
            "<li id=\"impact-scope-objection-1\" data-objection-status=\"rejected\"",
        ],
    );
    assert_quiet(&html);
}

#[test]
fn an_open_objection_lists_its_parties_and_the_judgment_form() {
    let html = render_objection(reviewing(1));
    let id = "impact-scope-objection-1";
    assert_in_order(
        &html,
        &[
            &format!("<li id=\"{id}\" data-objection-status=\"reviewing\""),
            "<h4 class=\"type-label\">Participation objection 1 by consultant</h4>",
            "<p>Raised at Topic v4 · 1970-01-01 00:00:02 UTC</p>",
            &format!("<p id=\"{id}-impact\" class=\"pre-wrap\">How the decision affects consultant: My team runs the rollout</p>"),
            &format!("<p id=\"{id}-reason\" class=\"pre-wrap\">Why consultant should take part: I operate the scripts</p>"),
            &format!("<p id=\"{id}-status\">Under review: only consultant has stated a judgment. The participation scope is unchanged until the topic owner, consultant and every related member state the same judgment.</p>"),
            "Required parties</h5>",
            &format!("<ul id=\"{id}-parties\">"),
            "<li class=\"pre-wrap\">owner (topic owner, related member) — not stated</li>",
            "<li class=\"pre-wrap\">consultant (objector) — Accept: consultant reason · Topic v4 · 1970-01-01 00:00:03 UTC</li>",
            "<li class=\"pre-wrap\">observer (related member) — not stated</li></ul>",
            "id=\"judge-scope-objection-1-toggle\"",
            "Judge this objection",
            "<form id=\"judge-scope-objection-1-form-element\" aria-label=\"Judge objection 1\" novalidate",
            "<fieldset id=\"judge-scope-objection-1-judgment\"",
            "Judgment</legend>",
            "name=\"judge-scope-objection-1-judgment\" value=\"accept\"",
            "Accept</label>",
            "name=\"judge-scope-objection-1-judgment\" value=\"reject\"",
            "Reject</label>",
            "Reason for your judgment</label><textarea id=\"judge-scope-objection-1-reason\"",
            &format!("<p id=\"judge-scope-objection-1-note\" class=\"form-note\">{JUDGE_HELP_TEXT}</p>"),
            "Submit judgment",
            "</li>",
        ],
    );
    assert!(!html.contains("resolution"), "{html}");
    assert!(!html.contains(NOT_PARTY_TEXT), "{html}");
    // No judgment is chosen in advance.
    assert!(!html.contains("checked"), "{html}");
    assert_quiet(&html);

    let mut outsider = reviewing(1);
    outsider.viewer_may_judge = false;
    let html = render_objection(outsider);
    assert!(
        html.contains(&format!("<p id=\"{id}-not-party\">{NOT_PARTY_TEXT}</p>")),
        "{html}"
    );
    assert!(!html.contains("<form"), "{html}");
    assert!(!html.contains("judge-scope-objection-1-toggle"), "{html}");
    assert_quiet(&html);
}

#[test]
fn every_status_and_pending_reason_has_its_line() {
    let cases = [
        (unresolved(1, ScopePendingWire::Missing), "unresolved", "Unresolved: 2 of 3 required parties stated a judgment. The participation scope is unchanged until every required party states the same judgment."),
        (unresolved(1, ScopePendingWire::Differ), "unresolved", "Unresolved: the required parties stated different judgments. The participation scope is unchanged."),
        (unresolved(1, ScopePendingWire::OwnerNotMember), "unresolved", "Unresolved: the topic owner is not a current member, so this objection cannot be decided. The participation scope is unchanged."),
        (unresolved(1, ScopePendingWire::ObjectorNotMember), "unresolved", "Unresolved: the objector is not a current member, so this objection cannot be decided. The participation scope is unchanged."),
        (unresolved(1, ScopePendingWire::TooFewParties), "unresolved", "Unresolved: deciding a participation objection needs at least two required parties. The participation scope is unchanged."),
        (unresolved(1, ScopePendingWire::PartiesChanged), "unresolved", "Unresolved: the required parties changed. A required party must state a judgment again for the objection to be decided."),
        (decided(1, ScopeOutcomeWire::Accepted), "accepted", "Accepted at Topic v5: every required party accepted it. consultant is a related member from Topic v7."),
        (decided(1, ScopeOutcomeWire::Rejected), "rejected", "Rejected at Topic v5: every required party rejected it. The participation scope is unchanged."),
        (
            ScopeObjectionWire { status: ScopeObjectionStatusWire::Superseded, viewer_may_judge: false, ..reviewing(1) },
            "superseded",
            "consultant became a related member through another change. This objection no longer changes the participation scope.",
        ),
    ];
    for (objection, attr, line) in cases {
        let html = render_objection(objection);
        assert!(
            html.contains(&format!(
                "<li id=\"impact-scope-objection-1\" data-objection-status=\"{attr}\""
            )),
            "{attr}: {html}"
        );
        assert!(
            html.contains(&format!(
                "<p id=\"impact-scope-objection-1-status\">{line}</p>"
            )),
            "{line}: {html}"
        );
        assert_quiet(&html);
    }
}

#[test]
fn a_decided_objection_lists_the_judgments_that_decided_it_and_has_no_form() {
    for outcome in [ScopeOutcomeWire::Accepted, ScopeOutcomeWire::Rejected] {
        let word = match outcome {
            ScopeOutcomeWire::Accepted => "Accept",
            ScopeOutcomeWire::Rejected => "Reject",
        };
        let html = render_objection(decided(1, outcome));
        let id = "impact-scope-objection-1";
        assert_in_order(
            &html,
            &[
                &format!("<p id=\"{id}-status\">"),
                &format!("<div id=\"{id}-resolution\"><h5 class=\"type-label\">Judgments that decided it</h5><ul>"),
                &format!("<li class=\"pre-wrap\">owner: {word} — owner reason · Topic v4 · 1970-01-01 00:00:03 UTC</li>"),
                &format!("<li class=\"pre-wrap\">consultant: {word} — consultant reason · Topic v4 · 1970-01-01 00:00:03 UTC</li>"),
                &format!("<li class=\"pre-wrap\">observer: {word} — observer reason · Topic v4 · 1970-01-01 00:00:03 UTC</li></ul></div>"),
            ],
        );
        for absent in [
            "Required parties",
            "-parties",
            "<form",
            "judge-scope-objection-1-toggle",
            NOT_PARTY_TEXT,
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        assert_quiet(&html);
    }
    // A superseded objection keeps its parties but takes no judgment,
    // even from a party.
    let html = render_objection(ScopeObjectionWire {
        status: ScopeObjectionStatusWire::Superseded,
        ..reviewing(1)
    });
    assert!(html.contains("impact-scope-objection-1-parties"), "{html}");
    for absent in ["<form", NOT_PARTY_TEXT, "resolution"] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

#[test]
fn party_roles_join_in_order_and_statements_show_judgment_reason_and_version() {
    assert_eq!(
        party_line(
            Text::english(),
            &party(
                "owner",
                (true, true, false),
                Some(ScopeJudgmentWire::Reject)
            )
        ),
        "owner (topic owner, objector) — Reject: owner reason · Topic v4 · 1970-01-01 00:00:03 UTC"
    );
    assert_eq!(
        party_line(Text::english(), &party("owner", (true, false, false), None)),
        "owner (topic owner) — not stated"
    );
    assert_eq!(
        party_line(
            Text::english(),
            &party("a former member", (true, true, true), None)
        ),
        "a former member (topic owner, objector, related member) — not stated"
    );
}
