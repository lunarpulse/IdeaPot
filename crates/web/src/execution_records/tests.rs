// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::*;

fn statement(judge: &str, judgment: ExecutionJudgmentWire) -> JudgeStatementWire {
    JudgeStatementWire {
        judge: judge.into(),
        judgment,
        reason: format!("Reason of {judge}"),
        conditions: None,
        review_condition: format!("Review of {judge}"),
        topic_version: 7,
        stated_at_micros: 0,
    }
}

fn judge(handle: &str, owner: bool, related: bool) -> RequiredJudgeWire {
    RequiredJudgeWire {
        handle: handle.into(),
        owner,
        related,
        statement: None,
    }
}

fn execution(number: u64) -> ExecutionWire {
    ExecutionWire {
        number,
        version: 1,
        name: format!("Pilot {number}"),
        description: "Roll out\nto one team".into(),
        assignee: "tracer_observer".into(),
        registered_by: "tracer_observer".into(),
        registered_at_micros: 0,
        official_version: 1,
        reversibility: ReversibilityWire::Reversible,
        treated_as_irreversible: false,
        state: ExecutionStateWire::NotJudged,
        completed: false,
        progress: vec![],
        round: 1,
        round_status: RoundStatusWire::NotStated,
        pending_reason: None,
        judges: vec![
            judge("tracer_owner", true, true),
            judge("tracer_observer", false, true),
        ],
        held: vec![],
        viewer_may_record_progress: true,
        allowed_judgments: vec![
            ExecutionJudgmentWire::Maintain,
            ExecutionJudgmentWire::Restrict,
            ExecutionJudgmentWire::Stop,
        ],
        judgment_request: None,
    }
}

fn executions(list: Vec<ExecutionWire>) -> ExecutionsWire {
    ExecutionsWire {
        schema_version: 1,
        topic_version: 7,
        read_at_micros: 0,
        current_official_version: Some(1),
        viewer_may_register: true,
        assignable: vec!["tracer_observer".into(), "tracer_owner".into()],
        executions: list,
    }
}

#[component]
fn Harness(data: ExecutionsWire) -> Element {
    crate::test_support::provide_frame(&crate::form::tests::fixtures::topic_data(vec![]));
    let data = Rc::new(data);
    let reads = crate::impact_forms::execution_reads(None, data.clone());
    rsx! { ExecutionList { topic_id: Uuid::from_u128(1), data, reads, reload_generation: 0 } }
}

fn render(data: ExecutionsWire) -> String {
    let mut dom = VirtualDom::new_with_props(Harness, HarnessProps { data });
    crate::test_support::provide_frame_roots(&mut dom);
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

/// Whether the form with id base `base` is offered: its opening button.
fn offers(html: &str, base: &str) -> bool {
    html.contains(&format!("id=\"{base}-toggle\""))
}

fn assert_quiet(html: &str) {
    assert!(!html.contains("<article"), "{html}");
    assert!(!html.contains("role=\"status\""), "{html}");
    assert!(!html.contains("role=\"alert\""), "{html}");
    for word in ["Agree", "Consensus", "Official content", "Officialized"] {
        assert!(!html.contains(word), "{word} in {html}");
    }
}

#[test]
fn empty_state_offers_registration_only_to_related_members() {
    let html = render(executions(vec![]));
    assert!(html.contains("No executions recorded."));
    assert!(offers(&html, "register-execution"), "{html}");
    assert!(html.contains(">Register an execution<"), "{html}");
    assert!(html.contains("Links to official version 1."));
    assert!(html.contains("Unclassified (treated as irreversible)"));
    assert!(html.contains(">tracer_owner</option>"));
    assert_quiet(&html);

    let mut unofficial = executions(vec![]);
    unofficial.current_official_version = None;
    let html = render(unofficial);
    assert!(html.contains("Register executions after the decision is official."));
    assert!(!offers(&html, "register-execution"), "{html}");
    assert!(!html.contains("register-execution-form"), "{html}");

    let mut unrelated = executions(vec![]);
    unrelated.viewer_may_register = false;
    unrelated.assignable = vec![];
    let html = render(unrelated);
    assert!(html.contains("Only related members can register executions."));
    assert!(!offers(&html, "register-execution"), "{html}");
    assert!(!html.contains("<select"));
    assert_quiet(&html);
}

#[test]
fn each_state_progress_and_reversibility_has_its_own_line() {
    for (state, attr, text) in [
        (ExecutionStateWire::NotJudged, "not_judged", "Execution state: Not judged"),
        (ExecutionStateWire::Maintained, "maintained", "Execution state: Maintained"),
        (ExecutionStateWire::Restricted, "restricted", "Execution state: Restricted. The conditions are in the judgment that holds."),
        (ExecutionStateWire::Stopped, "stopped", "Execution state: Stopped. Progress and completion are refused until every required judge states Resume."),
        (ExecutionStateWire::Resumed, "resumed", "Execution state: Resumed"),
        (ExecutionStateWire::Halted, "halted", "Execution state: Halted pending judgment. Progress and completion are refused until every required judge states the same judgment: Stop or Resume."),
    ] {
        let mut record = execution(1);
        record.state = state;
        let html = render(executions(vec![record]));
        assert!(html.contains(&format!("id=\"execution-1\" data-execution-state=\"{attr}\"")), "{html}");
        assert!(html.contains(&format!("<p id=\"execution-1-state\">{text}</p>")), "{html}");
        assert_quiet(&html);
    }
    for (reversibility, text) in [
        (ReversibilityWire::Reversible, "Reversible"),
        (ReversibilityWire::Irreversible, "Irreversible"),
        (
            ReversibilityWire::Unclassified,
            "Unclassified — treated as irreversible",
        ),
    ] {
        let mut record = execution(1);
        record.reversibility = reversibility;
        let html = render(executions(vec![record]));
        assert!(
            html.contains(&format!("<p id=\"execution-1-reversibility\">{text}</p>")),
            "{html}"
        );
    }
    let mut record = execution(2);
    let html = render(executions(vec![record.clone()]));
    assert!(html.contains("<h3 class=\"type-heading\">Execution 2: Pilot 2</h3>"));
    assert!(html.contains("Assignee: tracer_observer · Registered by tracer_observer · "));
    assert!(html.contains("<p id=\"execution-2-progress\">Progress: Not started</p>"));
    assert!(html.contains("<p id=\"execution-2-link\">Linked to official version 1.</p>"));
    record.progress.push(ExecutionProgressWire {
        note: "First team onboarded".into(),
        recorded_by: "tracer_owner".into(),
        recorded_at_micros: 0,
        completes: false,
    });
    let html = render(executions(vec![record.clone()]));
    assert!(html.contains("Progress: In progress"));
    assert!(
        html.contains("tracer_owner · 1970-01-01 00:00:00 UTC: First team onboarded"),
        "{html}"
    );
    record.progress.push(ExecutionProgressWire {
        note: "All teams onboarded".into(),
        recorded_by: "a former member".into(),
        recorded_at_micros: 0,
        completes: true,
    });
    record.completed = true;
    record.allowed_judgments = vec![];
    let html = render(executions(vec![record]));
    assert!(html.contains("Progress: Completed"));
    assert!(
        html.contains("a former member · 1970-01-01 00:00:00 UTC: Completed — All teams onboarded"),
        "{html}"
    );
    assert!(!offers(&html, "record-progress-2"), "{html}");
    assert!(!offers(&html, "record-completion-2"), "{html}");
    assert!(!offers(&html, "state-judgment-2"), "{html}");
    assert!(!html.contains("Only the topic owner and related members state judgments"));
}

#[test]
fn a_changed_official_version_is_stated_beside_the_link() {
    let mut data = executions(vec![execution(1)]);
    data.current_official_version = Some(2);
    let html = render(data);
    assert!(html.contains("Linked to official version 1. The current official version is 2."));
}

#[test]
fn judges_and_every_pending_reason_render_their_wording() {
    let mut record = execution(1);
    let html = render(executions(vec![record.clone()]));
    assert!(html.contains("<p id=\"execution-1-judgment\">No judgment recorded.</p>"));
    assert!(
        html.contains(
            "<li>tracer_owner (topic owner, related member) — not stated in this round</li>"
        ),
        "{html}"
    );
    assert!(html.contains("<li>tracer_observer (related member) — not stated in this round</li>"));

    record.round_status = RoundStatusWire::Pending;
    record.judges[0].statement = Some(statement("tracer_owner", ExecutionJudgmentWire::Stop));
    for (reason, text) in [
        (Some(PendingReasonWire::Missing), "Judgment pending: 1 of 2 required judges stated. A judgment holds only when every required judge states the same judgment."),
        (Some(PendingReasonWire::Differ), "Judgment pending: the required judges stated different judgments. A judgment holds only when every required judge states the same judgment."),
        (Some(PendingReasonWire::OwnerNotMember), "Judgment pending: the topic owner is not a current member, so no judgment can hold."),
        (Some(PendingReasonWire::TooFewJudges), "Judgment pending: a judgment needs the topic owner and at least one related member."),
        (Some(PendingReasonWire::JudgesChanged), "Judgment pending: the required judges changed. A required judge must state again for the judgment to hold."),
    ] {
        record.pending_reason = reason;
        let html = render(executions(vec![record.clone()]));
        assert!(html.contains(&format!("<p id=\"execution-1-judgment\">{text}</p>")), "{html}");
        assert!(html.contains("tracer_owner (topic owner, related member) — Stop: Reason of tracer_owner · Risk and conditions: None stated · Review when: Review of tracer_owner"), "{html}");
        assert_quiet(&html);
    }
    let mut owner_only = judge("tracer_owner", true, false);
    owner_only.statement = None;
    assert_eq!(
        judge_line(Text::english(), &owner_only),
        "tracer_owner (topic owner) — not stated in this round"
    );
}

#[test]
fn a_holding_judgment_and_earlier_ones_render_with_their_statements() {
    let mut record = execution(1);
    record.state = ExecutionStateWire::Resumed;
    record.round = 3;
    let mut resumed = statement("tracer_owner", ExecutionJudgmentWire::Resume);
    resumed.conditions = Some("Only one team".into());
    record.held = vec![
        HeldJudgmentWire {
            round: 2,
            judgment: ExecutionJudgmentWire::Resume,
            topic_version: 9,
            held_at_micros: 0,
            statements: vec![
                resumed,
                statement("a former member", ExecutionJudgmentWire::Resume),
            ],
        },
        HeldJudgmentWire {
            round: 1,
            judgment: ExecutionJudgmentWire::Stop,
            topic_version: 8,
            held_at_micros: 0,
            statements: vec![],
        },
    ];
    let html = render(executions(vec![record.clone()]));
    assert!(!html.contains("id=\"execution-1-judgment\""), "{html}");
    assert!(html.contains("<div id=\"execution-1-held\"><p>Judgment holds: Resume. Every required judge stated Resume in round 2 at Topic v9.</p>"), "{html}");
    assert!(html.contains("<li>tracer_owner: Reason of tracer_owner · Risk and conditions: Only one team · Review when: Review of tracer_owner</li>"), "{html}");
    assert!(html.contains("<li>a former member: Reason of a former member"));
    assert!(
        html.contains("<details id=\"execution-1-earlier\" class=\"detail-disclosure\""),
        "{html}"
    );
    assert!(
        html.contains("<span class=\"detail-disclosure__text\">Earlier judgments</span>"),
        "{html}"
    );
    assert!(html.contains("<li>Round 1: Stop at Topic v8</li>"));
    assert_quiet(&html);

    record.held.truncate(1);
    let html = render(executions(vec![record]));
    assert!(!html.contains("Earlier judgments"));
}

#[test]
fn forms_follow_the_server_flags() {
    let html = render(executions(vec![execution(1)]));
    for (base, opener) in [
        ("record-progress-1", "Add a progress note"),
        ("record-completion-1", "Record the completion"),
        ("state-judgment-1", "State your judgment"),
    ] {
        assert!(offers(&html, base), "{base}: {html}");
        assert!(html.contains(&format!(">{opener}<")), "{opener}: {html}");
    }
    assert!(html.contains("Your judgment is visible to every topic member. It holds only when every required judge states the same judgment in this round."));
    assert!(html.contains("aria-describedby=\"state-judgment-1-conditions-hint\""));
    assert!(html.contains("<p id=\"state-judgment-1-conditions-hint\" class=\"input-control__hint\">Required for Maintain, Restrict and Resume.</p>"));
    for value in ["maintain", "restrict", "stop"] {
        assert!(html.contains(&format!("value=\"{value}\"")), "{value}");
    }
    assert!(!html.contains("value=\"resume\""));
    assert!(!html.contains("checked"), "no judgment is preselected");

    let mut stopped = execution(1);
    stopped.state = ExecutionStateWire::Stopped;
    stopped.allowed_judgments = vec![ExecutionJudgmentWire::Stop, ExecutionJudgmentWire::Resume];
    let html = render(executions(vec![stopped]));
    assert!(!offers(&html, "record-progress-1"), "{html}");
    assert!(!offers(&html, "record-completion-1"), "{html}");
    assert!(offers(&html, "state-judgment-1"), "{html}");
    assert!(html.contains("value=\"stop\"") && html.contains("value=\"resume\""));
    assert!(!html.contains("value=\"maintain\"") && !html.contains("value=\"restrict\""));

    let mut observer = execution(1);
    observer.viewer_may_record_progress = false;
    observer.allowed_judgments = vec![];
    let html = render(executions(vec![observer]));
    assert!(
        html.contains("Only the topic owner and related members state judgments on executions.")
    );
    assert!(!offers(&html, "state-judgment-1"), "{html}");
    assert!(!offers(&html, "record-progress-1"), "{html}");
    assert!(!html.contains("type=\"radio\""));
    assert_quiet(&html);
}

fn request(effect: JudgmentRequestEffectWire, open: bool) -> ExecutionJudgmentRequestWire {
    ExecutionJudgmentRequestWire {
        reconsideration: 2,
        official_version: 1,
        effect,
        topic_version: 9,
        requested_at_micros: 0,
        reconsideration_open: open,
    }
}

fn halted(number: u64) -> ExecutionWire {
    let mut record = execution(number);
    record.reversibility = ReversibilityWire::Irreversible;
    record.treated_as_irreversible = true;
    record.state = ExecutionStateWire::Halted;
    record.round = 2;
    record.allowed_judgments = vec![ExecutionJudgmentWire::Stop, ExecutionJudgmentWire::Resume];
    record.judgment_request = Some(request(JudgmentRequestEffectWire::Halted, true));
    record
}

#[test]
fn a_halted_execution_hides_progress_and_offers_only_stop_or_resume() {
    let html = render(executions(vec![halted(1)]));
    assert!(
        html.contains(
            "id=\"execution-1\" data-execution-state=\"halted\" data-judgment-request=\"halted\""
        ),
        "{html}"
    );
    assert!(html.contains("<p id=\"execution-1-state\">Execution state: Halted pending judgment. Progress and completion are refused until every required judge states the same judgment: Stop or Resume.</p>"), "{html}");
    assert!(html.contains("<p id=\"execution-1-request\">Judgment requested at Topic v9: official version 1 is under reconsideration (reconsideration 2). This execution is treated as irreversible, so it is halted until every required judge states the same judgment.</p>"), "{html}");
    // The request line follows the reversibility line, apart from the state line.
    let at = |id: &str| {
        html.find(&format!("id=\"{id}\""))
            .unwrap_or_else(|| panic!("{id} in {html}"))
    };
    assert!(at("execution-1-reversibility") < at("execution-1-request"));
    assert!(at("execution-1-request") < at("execution-1-state"));
    assert!(!offers(&html, "record-progress-1"), "{html}");
    assert!(!offers(&html, "record-completion-1"), "{html}");
    assert!(offers(&html, "state-judgment-1"), "{html}");
    assert!(html.contains("value=\"stop\"") && html.contains("value=\"resume\""));
    assert!(!html.contains("value=\"maintain\"") && !html.contains("value=\"restrict\""));
    assert!(!html.contains("checked"), "no judgment is preselected");
    // The previous round's statements do not carry over.
    assert!(
        html.contains(
            "<li>tracer_owner (topic owner, related member) — not stated in this round</li>"
        ),
        "{html}"
    );
    assert!(
        html.contains("<p id=\"execution-1-judgment\">No judgment recorded.</p>"),
        "{html}"
    );
    assert_quiet(&html);
}

#[test]
fn each_request_effect_and_reconsideration_state_has_its_own_line() {
    for (effect, open, attr, text) in [
        (JudgmentRequestEffectWire::Halted, true, "halted", "Judgment requested at Topic v9: official version 1 is under reconsideration (reconsideration 2). This execution is treated as irreversible, so it is halted until every required judge states the same judgment."),
        (JudgmentRequestEffectWire::Halted, false, "halted", "Judgment requested at Topic v9 for reconsideration 2 of official version 1. The reconsideration is closed, but this execution stays halted until every required judge states the same judgment."),
        (JudgmentRequestEffectWire::JudgmentNeeded, true, "judgment_needed", "Judgment needed since Topic v9: official version 1 is under reconsideration (reconsideration 2). This execution is reversible, so it may continue while every required judge states a judgment with its risk and conditions."),
        (JudgmentRequestEffectWire::JudgmentNeeded, false, "judgment_needed", "Judgment needed since Topic v9 for reconsideration 2 of official version 1. The reconsideration is closed; the judgment is still needed."),
    ] {
        let mut record = if effect == JudgmentRequestEffectWire::Halted {
            halted(1)
        } else {
            // A reversible execution keeps its state and may continue.
            let mut record = execution(1);
            record.state = ExecutionStateWire::Maintained;
            record.round = 2;
            record
        };
        record.judgment_request = Some(request(effect, open));
        let html = render(executions(vec![record]));
        assert!(html.contains(&format!("data-judgment-request=\"{attr}\"")), "{html}");
        assert!(html.contains(&format!("<p id=\"execution-1-request\">{text}</p>")), "{html}");
        assert_eq!(html.matches("id=\"execution-1-request\"").count(), 1, "{html}");
        let continues = effect == JudgmentRequestEffectWire::JudgmentNeeded;
        assert_eq!(offers(&html, "record-progress-1"), continues, "{html}");
        assert_eq!(offers(&html, "record-completion-1"), continues, "{html}");
        if continues {
            assert!(html.contains("<p id=\"execution-1-state\">Execution state: Maintained</p>"), "{html}");
            assert!(html.contains("data-execution-state=\"maintained\""), "{html}");
        }
        assert_quiet(&html);
    }
}

#[test]
fn without_an_open_request_the_record_renders_as_before() {
    let html = render(executions(vec![execution(1)]));
    assert!(!html.contains("data-judgment-request"), "{html}");
    assert!(!html.contains("id=\"execution-1-request\""), "{html}");
    assert!(!html.contains("Judgment requested") && !html.contains("Judgment needed"));

    // A completed execution never shows a request, whatever the read says.
    let mut completed = halted(1);
    completed.state = ExecutionStateWire::NotJudged;
    completed.completed = true;
    completed.allowed_judgments = vec![];
    completed.progress.push(ExecutionProgressWire {
        note: "All teams onboarded".into(),
        recorded_by: "tracer_observer".into(),
        recorded_at_micros: 0,
        completes: true,
    });
    let html = render(executions(vec![completed, execution(2)]));
    assert!(
        html.contains("<p id=\"execution-1-progress\">Progress: Completed</p>"),
        "{html}"
    );
    assert!(!html.contains("data-judgment-request"), "{html}");
    assert!(!html.contains("id=\"execution-1-request\""), "{html}");
    assert!(!html.contains("Judgment requested"), "{html}");
    assert_quiet(&html);
}

#[component]
fn ObjectionHarness(objection: ideapot_wire::ScopeObjectionWire) -> Element {
    crate::test_support::provide_frame(&crate::form::tests::fixtures::topic_data(vec![]));
    let reads = crate::impact_forms::impact_reads(Rc::new(crate::form::tests::impact_read()), None);
    rsx! { ol { crate::participation_scope::ObjectionRecord { topic_id: Uuid::from_u128(1), objection, reads, reload_generation: 0 } } }
}

#[component]
fn PanelHarness(item: ideapot_wire::agreement::ReconsiderationWire) -> Element {
    rsx! { crate::reconsideration_records::ReconsiderationPanel { topic_version: 9, item } }
}

#[test]
fn objection_and_execution_records_take_the_focus() {
    // A confirmed command lands on the record it changed: each takes the
    // focus without entering the tab order.
    let html = render(executions(vec![execution(1), halted(2)]));
    for (number, state) in [(1, "not_judged"), (2, "halted")] {
        let request = if number == 2 {
            " data-judgment-request=\"halted\""
        } else {
            ""
        };
        assert!(
            html.contains(&format!("<li id=\"execution-{number}\" data-execution-state=\"{state}\"{request} class=\"execution-record\" tabindex=\"-1\">")),
            "{html}"
        );
    }
    let objection = ideapot_wire::ScopeObjectionWire {
        objection: 3,
        version: 1,
        objector: "consultant".into(),
        raised_topic_version: 4,
        raised_at_micros: 0,
        impact: "Runs the rollout".into(),
        reason: "Operates the scripts".into(),
        status: ideapot_wire::ScopeObjectionStatusWire::Reviewing,
        pending: None,
        stated: 1,
        required: 3,
        parties: vec![],
        resolution: None,
        viewer_may_judge: false,
    };
    let mut dom = VirtualDom::new_with_props(ObjectionHarness, ObjectionHarnessProps { objection });
    crate::test_support::provide_frame_roots(&mut dom);
    dom.rebuild_in_place();
    let html = dioxus_ssr::render(&dom);
    assert!(
        html.contains("<li id=\"impact-scope-objection-3\" data-objection-status=\"reviewing\" class=\"objection-record\" tabindex=\"-1\">"),
        "{html}"
    );
    // The decision area's open reconsideration takes it too.
    let item = ideapot_wire::agreement::ReconsiderationWire {
        reconsideration: 1,
        official_version: 1,
        agreed_topic_version: 6,
        opened_topic_version: 7,
        opened_at_micros: 0,
        status: ideapot_wire::agreement::ReconsiderationStatusWire::Open,
        closed_topic_version: None,
        closed_at_micros: None,
        reofficialized_as: None,
        causes: vec![],
        confirmations: vec![],
        confirmed: 0,
        required: 2,
        too_few: false,
        viewer_may_confirm: false,
        viewer_confirmed: false,
    };
    let mut dom = VirtualDom::new_with_props(PanelHarness, PanelHarnessProps { item });
    dom.rebuild_in_place();
    let html = dioxus_ssr::render(&dom);
    assert!(
        html.contains("<section id=\"decision-reconsideration\" aria-labelledby=\"decision-reconsideration-heading\" class=\"stack focus-target\" tabindex=\"-1\">"),
        "{html}"
    );
}
