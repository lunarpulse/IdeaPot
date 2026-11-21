// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::*;
use crate::context_header::ContentView;
use ideapot_wire::{
    AttentionCategoryWire, AttentionItemWire, AttentionLinkWire, AttentionListWire,
    AttentionScreenWire, ExecutionJudgmentWire, ExecutionStateWire, ReversibilityWire,
};

const TOPIC: u128 = 7;

fn topic() -> Uuid {
    Uuid::from_u128(TOPIC)
}

fn agreement(outcome: ImpactAgreementOutcomeWire, topic_version: u64) -> ImpactAgreementWire {
    ImpactAgreementWire {
        wording_version: 1,
        topic_version,
        outcome,
        related: 2,
        agree: if outcome == ImpactAgreementOutcomeWire::Agreement {
            2
        } else {
            1
        },
        agreed_by: if outcome == ImpactAgreementOutcomeWire::Agreement {
            vec!["observer".into(), "owner".into()]
        } else {
            vec![]
        },
    }
}

fn bare(topic_version: u64, kind: ImpactCauseKindWire, cause: &str) -> ImpactChangeWire {
    ImpactChangeWire {
        topic_version,
        topic_versions: vec![topic_version],
        recorded_at_micros: 2_000_000,
        kinds: vec![kind],
        causes: vec![cause.into()],
        reason: None,
        changed_by: None,
        material_id: None,
        claims: vec![],
        objections: vec![],
        my_understanding: None,
        decision: None,
        official: None,
        executions: vec![],
        artifacts: vec![],
        generated_drafts: vec![],
        people: vec![],
        scope_objection: None,
        client_statement: None,
        client_review: None,
        concept_correction: None,
    }
}

fn claim(id: u128, role: ImpactClaimRoleWire, review: ImpactClaimReviewWire) -> ImpactClaimWire {
    ImpactClaimWire {
        claim_id: Uuid::from_u128(id),
        claim: format!("Claim {id}"),
        state: "Verified fact".into(),
        previous_state: (role == ImpactClaimRoleWire::Corrected)
            .then(|| "Conditional assumption".into()),
        role,
        review,
    }
}

fn objection(
    status: ImpactObjectionStatusWire,
    resolution: Option<(ImpactObjectionStatusWire, Option<&str>)>,
    made_this_change: bool,
) -> ImpactObjectionWire {
    ImpactObjectionWire {
        claim_id: Uuid::from_u128(20),
        claim: "Claim 20".into(),
        raised_by: "a former member".into(),
        reason: format!("Reason {}", status_attr(status)),
        status,
        resolution: resolution.map(|(status, reason)| ImpactResolutionWire {
            status,
            resolved_by: "owner".into(),
            reason: reason.map(Into::into),
        }),
        made_this_change,
    }
}

fn execution(
    number: u64,
    state: ExecutionStateWire,
    reversibility: ReversibilityWire,
    round_status: RoundStatusWire,
    held: Option<ExecutionJudgmentWire>,
    completed: bool,
) -> ImpactExecutionWire {
    ImpactExecutionWire {
        number,
        name: format!("Rollout {number}"),
        assignee: "observer".into(),
        state,
        reversibility,
        treated_as_irreversible: reversibility != ReversibilityWire::Reversible,
        round_status,
        held,
        completed,
        judgment_request: None,
    }
}

fn person(handle: &str, owner: bool, related: bool, assignee_of: Vec<u64>) -> ImpactPersonWire {
    ImpactPersonWire {
        handle: handle.into(),
        owner,
        related,
        assignee_of,
    }
}

/// Every part of a row is present.
pub(crate) fn full(topic_version: u64) -> ImpactChangeWire {
    let mut change = bare(
        topic_version,
        ImpactCauseKindWire::MaterialRevised,
        "“Pilot log” changed from v1 to v2.",
    );
    change.topic_versions = vec![topic_version, topic_version + 1];
    change.kinds = vec![
        ImpactCauseKindWire::MaterialRevised,
        ImpactCauseKindWire::PremiseChanged,
    ];
    change
        .causes
        .push("Premise changed — review needed: “Pilot log” changed.".into());
    change.reason = Some("Second team dropped".into());
    change.changed_by = Some("owner".into());
    change.material_id = Some(Uuid::from_u128(30));
    change.claims = vec![
        claim(
            10,
            ImpactClaimRoleWire::CitesSource,
            ImpactClaimReviewWire::ReviewNeeded,
        ),
        claim(
            11,
            ImpactClaimRoleWire::Corrected,
            ImpactClaimReviewWire::NotApplicable,
        ),
        claim(
            12,
            ImpactClaimRoleWire::DependsOnCorrected,
            ImpactClaimReviewWire::ReviewedSince,
        ),
        claim(
            13,
            ImpactClaimRoleWire::Premise,
            ImpactClaimReviewWire::ReviewNeeded,
        ),
        claim(
            14,
            ImpactClaimRoleWire::PremiseChain,
            ImpactClaimReviewWire::ReviewNeeded,
        ),
    ];
    change.objections = vec![
        objection(ImpactObjectionStatusWire::Reviewing, None, false),
        objection(
            ImpactObjectionStatusWire::Accepted,
            Some((ImpactObjectionStatusWire::Accepted, Some("Audit found it"))),
            true,
        ),
        objection(
            ImpactObjectionStatusWire::Unresolved,
            Some((ImpactObjectionStatusWire::Unresolved, None)),
            false,
        ),
        objection(
            ImpactObjectionStatusWire::Rejected,
            Some((ImpactObjectionStatusWire::Rejected, Some("Not supported"))),
            false,
        ),
    ];
    change.my_understanding = Some(ImpactUnderstandingWire {
        checked_at_topic_version: topic_version - 1,
        checked_again_at_topic_version: None,
    });
    change.decision = Some(ImpactDecisionWire {
        wording_version: 1,
        determined: true,
        premise_changes: vec!["Premise changed — review needed: “Pilot log” changed.".into()],
        chain: vec![
            "Most decisions are written down".into(),
            "Teams keep notes".into(),
        ],
        before: agreement(ImpactAgreementOutcomeWire::Agreement, topic_version - 1),
    });
    change.official = Some(ImpactOfficialWire {
        official_version: 1,
        wording_version: 1,
        topic_version: topic_version - 1,
        current: true,
        replaced_by: None,
        determined: true,
        reconsideration: None,
    });
    change.executions = vec![
        execution(
            1,
            ExecutionStateWire::NotJudged,
            ReversibilityWire::Irreversible,
            RoundStatusWire::NotStated,
            None,
            false,
        ),
        execution(
            2,
            ExecutionStateWire::Maintained,
            ReversibilityWire::Reversible,
            RoundStatusWire::NotStated,
            Some(ExecutionJudgmentWire::Maintain),
            true,
        ),
        execution(
            3,
            ExecutionStateWire::NotJudged,
            ReversibilityWire::Unclassified,
            RoundStatusWire::Pending,
            None,
            false,
        ),
    ];
    change.artifacts = vec![ImpactArtifactWire {
        number: 1,
        artifact_version: 1,
    }];
    change.people = vec![
        person("observer", false, true, vec![1, 3]),
        person("owner", true, true, vec![]),
        person("solo", false, false, vec![2]),
    ];
    change
}

pub(crate) fn review(
    current: Option<ImpactCurrentWire>,
    changes: Vec<ImpactChangeWire>,
) -> ImpactReviewWire {
    ImpactReviewWire {
        schema_version: 1,
        topic_version: 9,
        read_at_micros: 1_000_000,
        current,
        changes,
        reconsiderations: vec![],
        scope: empty_scope(),
        generated_drafts_unavailable: false,
    }
}

#[component]
fn RecordsHarness(data: ImpactReviewWire) -> Element {
    let snapshot = Rc::new(ImpactSnapshot {
        data: Rc::new(data),
        cursor: "c1".into(),
        minimum: None,
        reload: 0,
    });
    crate::test_support::provide_frame_attention(
        &crate::form::tests::fixtures::topic_data(vec![]),
        None,
        None,
        None,
        None,
        None,
        Some(served_list(Vec::new())),
    );
    rsx! { ImpactReviewBody { topic_id: topic(), snapshot, workbench: None, executions: None } }
}

fn render(data: ImpactReviewWire) -> String {
    let mut dom = VirtualDom::new_with_props(RecordsHarness, RecordsHarnessProps { data });
    crate::test_support::provide_frame_roots(&mut dom);
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

fn en(msg: Msg) -> String {
    Text::english().get(msg).into_owned()
}

pub(crate) fn current(official: bool) -> ImpactCurrentWire {
    ImpactCurrentWire {
        agreement: Some(agreement(ImpactAgreementOutcomeWire::NoAgreement, 9)),
        official: official.then_some(ImpactOfficialRecordWire {
            official_version: 2,
            wording_version: 1,
            topic_version: 8,
        }),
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
    for absent in [
        "<article",
        "role=\"status\"",
        "role=\"alert\"",
        "Reconsideration",
        "Stopped pending",
        "id=\"impact-scope-objection-",
        "<form",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

#[test]
fn empty_review_shows_only_the_head_lines() {
    let html = render(review(None, vec![]));
    assert_in_order(
        &html,
        &[
            "data-reflected-cursor=\"c1\" data-topic-version=\"9\"",
            "<div id=\"impact-summary\" class=\"impact-review__summary\"><section id=\"impact-actions\"",
            "<p id=\"impact-no-actions\">Nothing here needs your action.</p></section></div>",
            &format!("<p id=\"impact-review-uncaused\">{}</p>", en(Msg::ImpactUncaused)),
            "<section id=\"impact-scope\" aria-labelledby=\"impact-scope-heading\"",
            "<p id=\"impact-scope-none\">No participation objections in this topic.</p></section>",
            "<div id=\"impact-review-empty\"><div class=\"empty-state\" data-component=\"empty-state\" role=\"status\">",
            &format!("<p class=\"empty-state__text\">{}</p>", en(Msg::ImpactEmpty)),
        ],
    );
    for absent in [
        "impact-current",
        "impact-changes",
        "<li",
        "impact-summary-lines",
        "What changed",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    // Only the participation scope section has a section heading; the
    // summary has its one label.
    assert_eq!(html.matches("<h2").count(), 1, "{html}");
    assert!(html.contains("<h2 id=\"impact-scope-heading\""), "{html}");
    assert_eq!(html.matches("<h3").count(), 3, "{html}");
    // The empty state is the one status; nothing else speaks.
    assert_eq!(html.matches("role=\"status\"").count(), 1, "{html}");
    assert_quiet(&html.replace("role=\"status\"", ""));
}

#[test]
fn current_decision_state_shows_new_agreement_and_current_official_version() {
    let mut state = current(true);
    state.agreement = Some(agreement(ImpactAgreementOutcomeWire::Agreement, 9));
    let html = render(review(Some(state), vec![full(5)]));
    assert_in_order(
        &html,
        &[
            "<section id=\"impact-current\" aria-labelledby=\"impact-current-heading\"",
            "<h2 id=\"impact-current-heading\"",
            "Current decision state",
            "<p id=\"impact-current-agreement\">New agreement: every related member agreed on decision wording v1 at Topic v9.</p>",
            "<p>Agreed by: observer, owner</p>",
            "<p id=\"impact-current-official\">Current official version 2: decision wording v1, officialized at Topic v8.</p>",
            "href=\"/topics/00000000-0000-0000-0000-000000000007/decision\"",
            "Open decision and consensus",
            "<ol id=\"impact-changes\"",
        ],
    );
    assert!(!html.contains("impact-review-empty"), "{html}");
}

#[test]
fn current_decision_state_covers_no_agreement_too_few_no_wording_and_no_official() {
    let html = render(review(Some(current(false)), vec![full(5)]));
    assert!(
        html.contains(
            "No agreement at Topic v9 yet: 1 of 2 related members agreed on decision wording v1."
        ),
        "{html}"
    );
    assert!(
        html.contains("<p id=\"impact-current-official\">No official content yet.</p>"),
        "{html}"
    );
    assert_eq!(
        en(new_agreement_text(&agreement(
            ImpactAgreementOutcomeWire::TooFewRelatedMembers,
            4
        ))),
        "No agreement at Topic v4 yet: a decision needs at least two related members."
    );
    let html = render(review(
        Some(ImpactCurrentWire {
            agreement: None,
            official: None,
        }),
        vec![bare(
            3,
            ImpactCauseKindWire::Unverified,
            "The topic context changed at Topic v3.",
        )],
    ));
    assert!(
        html.contains("<p id=\"impact-current-agreement\">No decision wording yet.</p>"),
        "{html}"
    );
    assert!(!html.contains("Agreed by"), "{html}");
}

#[test]
fn a_full_row_renders_cause_then_every_affected_part_in_order() {
    let html = render(review(Some(current(true)), vec![full(5)]));
    let row = "impact-change-v5";
    assert_in_order(
        &html,
        &[
            &format!("<li id=\"{row}\" data-change-kinds=\"material_revised premise_changed\""),
            "Change at Topic v5–v6",
            &format!("<ul id=\"{row}-causes\" class=\"impact-review__causes\"><li>“Pilot log” changed from v1 to v2.</li><li>Premise changed — review needed: “Pilot log” changed.</li></ul>"),
            &format!("<p id=\"{row}-reason\""),
            "Reason: Second team dropped",
            &format!("<p id=\"{row}-by\">Changed by owner · 1970-01-01 00:00:02 UTC</p>"),
            "href=\"/topics/00000000-0000-0000-0000-000000000007/evidence#material-00000000001e\"",
            "Open the source in the topic workbench",
            "Affected claims",
            &format!("<ul id=\"{row}-claims\">"),
            "data-claim-role=\"cites_source\"",
            "“Claim 10” — Verified fact. Cites the changed source. Review needed. ",
            "#claim-00000000000a\"",
            "Open claim",
            "data-claim-role=\"corrected\"",
            "“Claim 11” — corrected from Conditional assumption to Verified fact. ",
            "data-claim-role=\"depends_on_corrected\"",
            "“Claim 12” — Verified fact. Depends on the corrected claim. Reviewed since this change. ",
            "data-claim-role=\"premise\"",
            "“Claim 13” — Verified fact. Decision premise. Review needed. ",
            "data-claim-role=\"premise_chain\"",
            "“Claim 14” — Verified fact. In the premise chain of the decision. Review needed. ",
            "Objections on these claims",
            &format!("<ul id=\"{row}-objections\">"),
            "data-objection-status=\"reviewing\"",
            "Objection by a former member to “Claim 20”: Reason reviewing — under review.",
            "data-objection-status=\"accepted\"",
            "— accepted.",
            "<p>Accepted by owner: Audit found it.</p>",
            "<p>Accepting this objection made this change.</p>",
            "data-objection-status=\"unresolved\"",
            "— unresolved.",
            "<p>Unresolved by owner. No reason recorded.</p>",
            "data-objection-status=\"rejected\"",
            "— rejected.",
            "<p>Rejected by owner: Not supported.</p>",
            "Your understanding",
            &format!("<p id=\"{row}-my-understanding\">Your understanding check at Topic v4 no longer counts after this change. Check your understanding again at Topic v9.</p>"),
            "/topics/00000000-0000-0000-0000-000000000007/understanding\"",
            "Open understanding and stance",
            "<h3",
            "Decision",
            &format!("<div id=\"{row}-decision\">"),
            &format!("<p id=\"{row}-decision-impact\">Determined: this change reaches a premise of decision wording v1.</p>"),
            "<ul><li>Premise changed — review needed: “Pilot log” changed.</li></ul>",
            "<p>Chain: “Most decisions are written down” → “Teams keep notes”</p>",
            &format!("<p id=\"{row}-past-agreement\">Past agreement: every related member agreed on decision wording v1 at Topic v4. It does not count after this change.</p>"),
            "<p>Agreed by: observer, owner</p>",
            "Official content",
            &format!("<ul id=\"{row}-official\"><li id=\"{row}-official-1\" data-official-state=\"current\">"),
            "Official version 1 was the current official content when this change happened: decision wording v1, officialized at Topic v4.",
            "It is still the current official version.",
            "Determined: this change reaches a premise of its decision wording.",
            "Executions",
            "<p>Execution states are separate from agreement and official content.</p>",
            &format!("<ul id=\"{row}-executions\">"),
            &format!("id=\"{row}-execution-1\" data-execution-state=\"not_judged\""),
            "<p>Execution 1: Rollout 1</p>",
            "<p>Execution state: Not judged</p>",
            "<p>Irreversible</p>",
            "<p>No judgment recorded.</p>",
            "<p>Assignee: observer</p>",
            "#execution-1\"",
            "Open the execution",
            &format!("id=\"{row}-execution-2\" data-execution-state=\"maintained\""),
            "<p>Execution state: Maintained</p>",
            "<p>Reversible</p>",
            "<p>Judgment holds: Maintain.</p>",
            "<p>Progress: Completed</p>",
            &format!("id=\"{row}-execution-3\""),
            "<p>Unclassified — treated as irreversible</p>",
            "<p>Judgment pending.</p>",
            "Linked artifacts",
            &format!("<ul id=\"{row}-artifacts\"><li><span>Recorded artifact impact</span> <span>Linked artifact 1, version 1: marked affected by this change. The artifact itself is unchanged.</span> <span>Affected part: undetermined</span></li></ul>"),
            "Affected people",
            &format!("<ul id=\"{row}-people\">"),
            "<li>observer — related member: statements and understanding checks before Topic v5 do not count; assignee of Executions 1, 3</li>",
            "<li>owner — topic owner and required judge for the affected executions; related member: statements and understanding checks before Topic v5 do not count</li>",
            "<li>solo — assignee of Execution 2</li>",
        ],
    );
    assert_eq!(html.matches("Progress: Completed").count(), 1, "{html}");
    assert_quiet(&html);
}

#[test]
fn an_open_judgment_request_has_its_own_line_under_the_state() {
    use ideapot_wire::ExecutionJudgmentRequestWire;
    let request = |effect| {
        Some(ExecutionJudgmentRequestWire {
            reconsideration: 2,
            official_version: 1,
            effect,
            topic_version: 5,
            requested_at_micros: 0,
            reconsideration_open: true,
        })
    };
    let mut change = full(5);
    change.executions[0].state = ExecutionStateWire::Halted;
    change.executions[0].judgment_request = request(JudgmentRequestEffectWire::Halted);
    // A completed execution shows no request, whatever the read says.
    change.executions[1].judgment_request = request(JudgmentRequestEffectWire::Halted);
    change.executions[2].reversibility = ReversibilityWire::Reversible;
    change.executions[2].treated_as_irreversible = false;
    change.executions[2].judgment_request = request(JudgmentRequestEffectWire::JudgmentNeeded);
    let html = render(review(Some(current(true)), vec![change]));
    let row = "impact-change-v5";
    assert_in_order(
        &html,
        &[
            &format!("id=\"{row}-execution-1\" data-execution-state=\"halted\""),
            "<p>Execution 1: Rollout 1</p>",
            "<p>Execution state: Halted pending judgment. Progress and completion are refused until every required judge states the same judgment: Stop or Resume.</p>",
            &format!("<p id=\"{row}-execution-1-request\">Halted pending judgment since reconsideration 2 of official version 1.</p>"),
            "<p>Irreversible</p>",
            &format!("id=\"{row}-execution-2\" data-execution-state=\"maintained\""),
            "<p>Progress: Completed</p>",
            &format!("id=\"{row}-execution-3\" data-execution-state=\"not_judged\""),
            "<p>Execution state: Not judged</p>",
            &format!("<p id=\"{row}-execution-3-request\">Judgment needed since reconsideration 2 of official version 1; reversible, so it may continue.</p>"),
            "<p>Reversible</p>",
        ],
    );
    assert!(
        !html.contains(&format!("{row}-execution-2-request")),
        "{html}"
    );
    assert_eq!(html.matches("-request\"").count(), 2, "{html}");
    for word in ["Agree", "Consensus", "Officialized"] {
        for number in [1, 3] {
            let at = html
                .find(&format!("id=\"{row}-execution-{number}-request\">"))
                .expect("request line");
            let line = &html[at..at + html[at..].find("</p>").expect("line end")];
            assert!(!line.contains(word), "{word} in {line}");
        }
    }
    assert_quiet(&html);

    // Without a request the row renders as before.
    let html = render(review(Some(current(true)), vec![full(5)]));
    assert!(!html.contains("-request\""), "{html}");
    assert!(!html.contains("Halted pending"), "{html}");
}

#[test]
fn a_row_lists_the_generated_draft_parts_it_reaches_apart_from_imports() {
    let mut row = bare(
        4,
        ImpactCauseKindWire::InvariantRevised,
        "Invariant “Budget cap” was revised to v2",
    );
    row.artifacts = vec![ImpactArtifactWire {
        number: 1,
        artifact_version: 1,
    }];
    let reached = |part: Option<&str>| ideapot_wire::artifact::ArtifactImpactWire {
        kind: "PRD".into(),
        draft_version: 2,
        official_version: 1,
        generated_topic_version: 3,
        current_topic_version: 4,
        part: part.map(Into::into),
        reconsideration: None,
        cause: "Invariant 1 was revised: version 1 → 2.".into(),
        change_topic_version: Some(4),
    };
    row.generated_drafts = vec![reached(Some("Premises and evidence")), reached(None)];
    let html = render(review(Some(current(false)), vec![row]));
    assert_in_order(
        &html,
        &[
            "Linked artifacts",
            "Recorded artifact impact",
            "Linked artifact 1, version 1: marked affected by this change. The artifact itself is unchanged.",
            "Affected part: undetermined",
            "Generated artifact drafts",
            "<ul id=\"impact-change-v4-generated-drafts\">",
            "PRD draft v2",
            "Affected part: Premises and evidence",
            "Cause: Invariant 1 was revised: version 1 → 2.",
            "href=\"/topics/00000000-0000-0000-0000-000000000007/artifacts#artifact-draft-2\"",
            "Open the artifact draft",
            "PRD draft v2",
            "Affected part: undetermined",
        ],
    );
    // Without any generated draft the row has no such section.
    let plain = render(review(
        Some(current(false)),
        vec![bare(3, ImpactCauseKindWire::Unverified, "Changed.")],
    ));
    assert!(!plain.contains("Generated artifact drafts"), "{plain}");
    assert!(!plain.contains("Recorded artifact impact"), "{plain}");
}

#[test]
fn one_change_reaching_two_parts_has_unique_ids_and_a_failed_assessment_says_so() {
    let mut row = bare(
        4,
        ImpactCauseKindWire::InvariantRevised,
        "Invariant revised",
    );
    let reached = |part: Option<&str>| ideapot_wire::artifact::ArtifactImpactWire {
        kind: "PRD".into(),
        draft_version: 2,
        official_version: 1,
        generated_topic_version: 3,
        current_topic_version: 4,
        part: part.map(Into::into),
        reconsideration: None,
        cause: "Cause".into(),
        change_topic_version: Some(4),
    };
    let ux = |part: Option<&str>| ideapot_wire::artifact::ArtifactImpactWire {
        kind: "UX".into(),
        ..reached(part)
    };
    row.generated_drafts = vec![
        reached(Some("Premises and evidence")),
        reached(Some("Open dissent and unresolved points")),
        reached(None),
        ux(Some("Premises and evidence")),
        ux(None),
    ];
    let html = render(review(Some(current(false)), vec![row]));
    let ids: Vec<&str> = html
        .match_indices("id=\"impact-change-v4-generated-draft-")
        .map(|(at, _)| {
            let rest = &html[at + 4..];
            &rest[..rest.find('"').unwrap()]
        })
        .collect();
    assert_eq!(
        ids,
        [
            "impact-change-v4-generated-draft-2-premises-and-evidence",
            "impact-change-v4-generated-draft-2-open-dissent-and-unresolved-points",
            "impact-change-v4-generated-draft-2-undetermined",
            "impact-change-v4-generated-draft-ux-2-premises-and-evidence",
            "impact-change-v4-generated-draft-ux-2-undetermined",
        ],
        "the same number of two kinds is two drafts with two ids"
    );
    // Each row names its own kind and links to its own draft.
    assert_in_order(
        &html,
        &[
            "PRD draft v2",
            "artifacts#artifact-draft-2\"",
            "UX draft v2",
            "artifacts#artifact-draft-ux-2\"",
        ],
    );
    assert!(!html.contains("impact-generated-drafts-unavailable"));
    let mut failed = review(Some(current(false)), vec![]);
    failed.generated_drafts_unavailable = true;
    let html = render(failed);
    assert!(
        html.contains("Impact assessment is unavailable for generated artifact drafts."),
        "{html}"
    );
}

#[test]
fn a_minimal_row_has_no_empty_sections_or_headings() {
    let html = render(review(
        Some(current(false)),
        vec![bare(
            3,
            ImpactCauseKindWire::Unverified,
            "The topic context changed at Topic v3.",
        )],
    ));
    assert!(
        html.contains("<li id=\"impact-change-v3\" data-change-kinds=\"unverified\""),
        "{html}"
    );
    assert!(
        html.contains("<h2 class=\"type-heading\">Change at Topic v3</h2>"),
        "{html}"
    );
    assert!(
        html.contains("<li>The topic context changed at Topic v3.</li>"),
        "{html}"
    );
    // The participation scope section has its own headings; the row has none.
    let row = &html[html.find("<li id=\"impact-change-v3\"").expect("row")..];
    assert!(!row.contains("<h3"), "{row}");
    for absent in [
        "#impact-scope-objection-",
        "-reason",
        "-by\"",
        "#material-",
        "-claims",
        "-objections",
        "-my-understanding",
        "-decision",
        "v3-official",
        "data-official-state",
        "-executions",
        "-artifacts",
        "-people",
        "Changed by",
        "Open the source",
        "Agreed by",
    ] {
        assert!(!row.contains(absent), "{absent}: {row}");
    }
    assert_quiet(&html);
}

#[test]
fn rows_keep_their_order_and_every_cause_kind_has_its_attribute() {
    let kinds = [
        (ImpactCauseKindWire::MaterialRevised, "material_revised"),
        (ImpactCauseKindWire::MaterialWithdrawn, "material_withdrawn"),
        (
            ImpactCauseKindWire::MaterialAccessLost,
            "material_access_lost",
        ),
        (ImpactCauseKindWire::ClaimCorrected, "claim_corrected"),
        (ImpactCauseKindWire::InvariantRevised, "invariant_revised"),
        (ImpactCauseKindWire::PremiseChanged, "premise_changed"),
        (
            ImpactCauseKindWire::ParticipationScopeAccepted,
            "participation_scope_accepted",
        ),
        (
            ImpactCauseKindWire::ClientStatementRecorded,
            "client_statement_recorded",
        ),
        (
            ImpactCauseKindWire::ClientReviewRecorded,
            "client_review_recorded",
        ),
        (ImpactCauseKindWire::ConceptCorrected, "concept_corrected"),
        (ImpactCauseKindWire::Unverified, "unverified"),
    ];
    let causes = [
        "“Pilot log” changed from v1 to v2.",
        "“Pilot log” was withdrawn.",
        "“Pilot log” has an unavailable original location.",
        "“Claim” was corrected after an objection: Verified fact → Uncertainty.",
        "Invariant “Keep an audit trail” was revised to v2.",
        "Premise changed — review needed: “Q”, on which decision premise “P” depends, changed from Conditional assumption to Uncertainty at Topic v3.",
        "consultant became a related member after participation objection 1 was accepted by every required party.",
        "Client statement 1 (an answer to question 1) changes the existing context.",
        "Client review response 2 (the client requested changes to official version 1, relay 1) changes the existing context.",
        "Concept 1, meaning 2 was corrected from v1 to v2.",
        "The topic context changed at Topic v1.",
    ];
    let changes = kinds
        .iter()
        .zip(causes)
        .enumerate()
        .map(|(index, ((kind, _), cause))| bare(10 - index as u64, *kind, cause))
        .collect();
    let html = render(review(Some(current(false)), changes));
    let mut expected = Vec::new();
    for (index, ((_, attr), cause)) in kinds.iter().zip(causes).enumerate() {
        expected.push(format!(
            "<li id=\"impact-change-v{}\" data-change-kinds=\"{attr}\"",
            10 - index
        ));
        expected.push(format!("<li>{cause}</li>"));
    }
    let expected: Vec<&str> = expected.iter().map(String::as_str).collect();
    assert_in_order(&html, &expected);
}

#[test]
fn undetermined_decisions_past_and_replaced_official_versions_and_checked_again() {
    let mut change = full(5);
    if let Some(decision) = &mut change.decision {
        decision.determined = false;
        decision.before = agreement(ImpactAgreementOutcomeWire::NoAgreement, 4);
    }
    if let Some(official) = &mut change.official {
        official.current = false;
        official.replaced_by = Some(2);
        official.determined = false;
    }
    change.my_understanding = Some(ImpactUnderstandingWire {
        checked_at_topic_version: 4,
        checked_again_at_topic_version: Some(7),
    });
    let html = render(review(Some(current(true)), vec![change]));
    let row = "impact-change-v5";
    for text in [
        format!("<p id=\"{row}-decision-impact\">Undetermined: no premise of decision wording v1 is linked to this change. Statements and understanding checks from before Topic v5 no longer count because the topic context changed.</p>"),
        format!("<p id=\"{row}-past-agreement\">Before this change there was no agreement on decision wording v1 at Topic v4: 1 of 2 related members agreed.</p>"),
        format!("<li id=\"{row}-official-1\" data-official-state=\"past\">"),
        "It is a past official version now; official version 2 replaced it.".into(),
        "Undetermined: no premise of its decision wording is linked to this change.".into(),
        "Your understanding check at Topic v4 no longer counts after this change. You checked again at Topic v7.".into(),
    ] {
        assert!(html.contains(&text), "missing {text}: {html}");
    }
    for absent in [
        "Chain:",
        "Determined:",
        "Agreed by",
        "Check your understanding again",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    assert_eq!(
        en(past_agreement_text(&agreement(ImpactAgreementOutcomeWire::TooFewRelatedMembers, 4))),
        "Before this change there was no agreement on decision wording v1 at Topic v4: a decision needs at least two related members."
    );
}

#[test]
fn a_determined_decision_with_a_one_claim_chain_shows_no_chain_line() {
    let mut change = full(5);
    if let Some(decision) = &mut change.decision {
        decision.chain.truncate(1);
    }
    let html = render(review(Some(current(true)), vec![change]));
    assert!(html.contains("Determined: this change reaches a premise of decision wording v1."));
    assert!(!html.contains("Chain:"), "{html}");
}

#[test]
fn judgment_lines_follow_the_execution_rule() {
    let held_and_pending = execution(
        1,
        ExecutionStateWire::Stopped,
        ReversibilityWire::Reversible,
        RoundStatusWire::Pending,
        Some(ExecutionJudgmentWire::Stop),
        false,
    );
    assert_eq!(
        judgment_lines(Text::english(), &held_and_pending)
            .into_iter()
            .map(en)
            .collect::<Vec<_>>(),
        ["Judgment holds: Stop.", "Judgment pending."]
    );
    for (judgment, text) in [
        (ExecutionJudgmentWire::Restrict, "Judgment holds: Restrict."),
        (ExecutionJudgmentWire::Resume, "Judgment holds: Resume."),
    ] {
        let mut held = held_and_pending.clone();
        held.round_status = RoundStatusWire::NotStated;
        held.held = Some(judgment);
        assert_eq!(
            judgment_lines(Text::english(), &held)
                .into_iter()
                .map(en)
                .collect::<Vec<_>>(),
            [text]
        );
    }
}

pub(crate) fn reconsideration(number: u64) -> ideapot_wire::agreement::ReconsiderationWire {
    use ideapot_wire::agreement::*;
    ReconsiderationWire {
        reconsideration: number,
        official_version: 1,
        agreed_topic_version: 4,
        opened_topic_version: 5,
        opened_at_micros: 2_000_000,
        status: ReconsiderationStatusWire::Open,
        closed_topic_version: None,
        closed_at_micros: None,
        reofficialized_as: None,
        causes: vec![
            ReconsiderationCauseWire {
                topic_version: 5,
                text: "“Pilot log” changed from v1 to v2.".into(),
                opened: true,
            },
            ReconsiderationCauseWire {
                topic_version: 7,
                text: "“Pilot log” was withdrawn.".into(),
                opened: false,
            },
        ],
        confirmations: vec![],
        confirmed: 0,
        required: 2,
        too_few: false,
        viewer_may_confirm: true,
        viewer_confirmed: false,
    }
}

#[test]
fn rows_say_whether_they_opened_the_reconsideration_and_the_section_lists_it() {
    let mut opened = full(5);
    if let Some(official) = &mut opened.official {
        official.reconsideration = Some(ImpactReconsiderationWire {
            reconsideration: 1,
            opened_by_this_change: true,
        });
    }
    let mut added = bare(
        7,
        ImpactCauseKindWire::MaterialWithdrawn,
        "“Pilot log” was withdrawn.",
    );
    added.official = opened.official.map(|official| ImpactOfficialWire {
        reconsideration: Some(ImpactReconsiderationWire {
            reconsideration: 1,
            opened_by_this_change: false,
        }),
        ..official
    });
    let mut data = review(Some(current(true)), vec![added, opened]);
    data.reconsiderations = vec![reconsideration(1)];
    let html = render(data);
    assert_in_order(
        &html,
        &[
            "<li id=\"impact-change-v7-official-1\"",
            "It is still the current official version.",
            "<p id=\"impact-change-v7-official-1-reconsideration\">Reconsideration 1 was already open; this change was added to its causes.</p></li>",
            "<li id=\"impact-change-v5-official-1\"",
            "Determined: this change reaches a premise of its decision wording.</p>",
            "<p id=\"impact-change-v5-official-1-reconsideration\">This change opened reconsideration 1.</p></li>",
            "</ol><section id=\"impact-reconsideration\" aria-labelledby=\"impact-reconsideration-heading\"",
            "<h2 id=\"impact-reconsideration-heading\" class=\"type-heading\">Reconsideration</h2>",
            "<ol id=\"impact-reconsiderations\"",
            "<li id=\"impact-reconsideration-1\" data-reconsideration-state=\"open\">Reconsideration 1 of official version 1 — open since Topic v5",
            "<li data-opened=\"true\">Opened reconsideration — Topic v5: “Pilot log” changed from v1 to v2.</li>",
            "<li data-opened=\"false\">Added while open — Topic v7: “Pilot log” was withdrawn.</li>",
            "href=\"/topics/00000000-0000-0000-0000-000000000007/decision\"",
            "Open decision and consensus</a></section>",
        ],
    );
    for absent in ["<article", "role=\"status\"", "role=\"alert\"", "<form"] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

#[test]
fn without_reconsiderations_there_is_no_reconsideration_section_or_line() {
    let html = render(review(Some(current(true)), vec![full(5)]));
    assert!(!html.contains("impact-reconsideration"), "{html}");
    assert!(!html.contains("-reconsideration\""), "{html}");
}

#[test]
fn the_only_identifiers_are_the_topic_claims_and_the_visible_material() {
    let html = render(review(Some(current(true)), vec![full(5)]));
    let allowed: Vec<String> = [TOPIC, 10, 11, 12, 13, 14, 30]
        .into_iter()
        .map(|id| Uuid::from_u128(id).to_string())
        .collect();
    let mut rest = html.as_str();
    while let Some(at) = rest.find("00000000-0000-0000-0000-") {
        let id = &rest[at..at + 36];
        assert!(allowed.iter().any(|allowed| allowed == id), "{id}: {html}");
        rest = &rest[at + 36..];
    }
    // An objection's claim is addressed by text, never its id.
    assert!(!html.contains(&Uuid::from_u128(20).to_string()), "{html}");
}

/// A client statement marked as changing claim 10 and the decision; it
/// opened reconsideration 1. Claim 12 stands in for a second marked
/// claim reviewed since.
pub(crate) fn client_statement_row(topic_version: u64) -> ImpactChangeWire {
    use ideapot_wire::client_relay::{
        ClientChannelWire, ClientContextTargetKindWire, ClientContextTargetWire,
        ClientStatementKindWire,
    };
    let mut change = bare(
        topic_version,
        ImpactCauseKindWire::ClientStatementRecorded,
        "Client statement 1 (an answer to question 2) changes the existing context.",
    );
    change.client_statement = Some(ImpactClientStatementWire {
        statement: 1,
        kind: ClientStatementKindWire::Answer,
        question: Some(2),
        quote: "We dropped the second team.\nOnly one team now.".into(),
        speaker: "Ms. Han, client PM".into(),
        channel: ClientChannelWire::Meeting,
        source_time_micros: 86_400_000_000,
        recorder: "consultant".into(),
        topic_version: topic_version - 1,
        recorded_at_micros: 3_000_000,
        targets: vec![
            ClientContextTargetWire {
                kind: ClientContextTargetKindWire::Claim,
                version: 1,
                text: "Claim 10".into(),
            },
            ClientContextTargetWire {
                kind: ClientContextTargetKindWire::Decision,
                version: 1,
                text: "Archive every folder".into(),
            },
        ],
        revision: None,
    });
    change.claims = vec![
        claim(
            10,
            ImpactClaimRoleWire::ChangedByClientStatement,
            ImpactClaimReviewWire::ReviewNeeded,
        ),
        claim(
            12,
            ImpactClaimRoleWire::ChangedByClientStatement,
            ImpactClaimReviewWire::ReviewedSince,
        ),
    ];
    change.decision = Some(ImpactDecisionWire {
        wording_version: 1,
        determined: false,
        premise_changes: vec![],
        chain: vec![],
        before: agreement(ImpactAgreementOutcomeWire::Agreement, topic_version - 1),
    });
    change.official = Some(ImpactOfficialWire {
        official_version: 1,
        wording_version: 1,
        topic_version: topic_version - 1,
        current: true,
        replaced_by: None,
        determined: false,
        reconsideration: Some(ImpactReconsiderationWire {
            reconsideration: 1,
            opened_by_this_change: true,
        }),
    });
    change
}

#[test]
fn a_client_statement_row_shows_the_statement_and_its_marks_and_links_to_the_client_relay() {
    let html = render(review(Some(current(true)), vec![client_statement_row(6)]));
    let row = "impact-change-v6";
    assert_in_order(
        &html,
        &[
            &format!("<li id=\"{row}\" data-change-kinds=\"client_statement_recorded\""),
            "<h2 class=\"type-heading\">Change at Topic v6</h2>",
            &format!("<ul id=\"{row}-causes\" class=\"impact-review__causes\"><li>Client statement 1 (an answer to question 2) changes the existing context.</li></ul>"),
            &format!("<div id=\"{row}-client-statement\"><p>Client answer (client statement, verbatim)</p>"),
            &format!("<blockquote id=\"{row}-client-quote\" class=\"pre-wrap\">We dropped the second team.\nOnly one team now.</blockquote>"),
            &format!("<p id=\"{row}-client-source\">Said by Ms. Han, client PM · Meeting · said on 1970-01-02 UTC</p>"),
            &format!("<p id=\"{row}-client-recorder\">Recorded by consultant at Topic v5 · 1970-01-01 00:00:03 UTC</p>"),
            "<h3 class=\"impact-review__part\">Marked as changed</h3>",
            &format!("<ul id=\"{row}-client-targets\"><li>Claim: “Claim 10” (v1)</li><li>Decision wording v1: “Archive every folder”</li></ul>"),
            "<a class=\"link-control\" href=\"/topics/00000000-0000-0000-0000-000000000007/client-relay#client-statement-1\">Open the client statement</a></p></div>",
            "Affected claims",
            "data-claim-role=\"changed_by_client_statement\"",
            "“Claim 10” — Verified fact. Marked as changed by the client statement. Review needed. ",
            "data-claim-role=\"changed_by_client_statement\"",
            "“Claim 12” — Verified fact. Marked as changed by the client statement. Reviewed since this change. ",
            &format!("<p id=\"{row}-decision-impact\">Undetermined: no premise of decision wording v1 is linked to this change."),
            "Official content",
            &format!("<p id=\"{row}-official-1-reconsideration\">This change opened reconsideration 1.</p>"),
        ],
    );
    // The recorder did not change anything: no reason, no changed-by line.
    for absent in [
        format!("{row}-reason"),
        format!("{row}-by\""),
        "Changed by".into(),
        "#material-".into(),
    ] {
        assert!(!html.contains(&absent), "{absent}: {html}");
    }
    assert_eq!(html.matches("Open the client statement").count(), 1);
    // The only identifiers are the topic's and the marked claims'.
    let allowed: Vec<String> = [TOPIC, 10, 12]
        .into_iter()
        .map(|id| Uuid::from_u128(id).to_string())
        .collect();
    let mut rest = html.as_str();
    while let Some(at) = rest.find("00000000-0000-0000-0000-") {
        let id = &rest[at..at + 36];
        assert!(allowed.iter().any(|allowed| allowed == id), "{id}: {html}");
        rest = &rest[at + 36..];
    }
    assert_eq!(
        claim_text(
            Text::english(),
            &claim(
                10,
                ImpactClaimRoleWire::ChangedByClientStatement,
                ImpactClaimReviewWire::NotApplicable
            )
        ),
        "“Claim 10” — Verified fact. Marked as changed by the client statement."
    );

    // Other rows have no client statement block.
    let html = render(review(Some(current(true)), vec![full(5)]));
    assert!(!html.contains("-client-statement"), "{html}");
    assert!(!html.contains("Open the client statement"), "{html}");
}

#[test]
fn a_client_opinion_row_says_so_and_carries_the_opinion_label() {
    let mut change = client_statement_row(7);
    change.causes =
        vec!["Client statement 2 (a client opinion) changes the existing context.".into()];
    let statement = change
        .client_statement
        .as_mut()
        .expect("a client statement row");
    statement.statement = 2;
    statement.kind = ideapot_wire::client_relay::ClientStatementKindWire::Opinion;
    statement.question = None;
    let html = render(review(Some(current(true)), vec![change]));
    let row = "impact-change-v7";
    assert_in_order(
        &html,
        &[
            &format!("<ul id=\"{row}-causes\" class=\"impact-review__causes\"><li>Client statement 2 (a client opinion) changes the existing context.</li></ul>"),
            &format!("<div id=\"{row}-client-statement\"><p>Client opinion (client statement, verbatim)</p>"),
            &format!("<blockquote id=\"{row}-client-quote\" class=\"pre-wrap\">"),
            "<a class=\"link-control\" href=\"/topics/00000000-0000-0000-0000-000000000007/client-relay#client-statement-2\">Open the client statement</a></p></div>",
        ],
    );
    assert!(
        !html.contains("Client answer (client statement, verbatim)"),
        "{html}"
    );
}

fn earlier_wording(version: u64) -> ideapot_wire::client_relay::ClientWordingWire {
    ideapot_wire::client_relay::ClientWordingWire {
        version,
        quote: "We keep both teams.".into(),
        speaker: "Ms. Han".into(),
        channel: ideapot_wire::client_relay::ClientChannelWire::Email,
        source_time_micros: 0,
    }
}

#[test]
fn a_correction_row_shows_the_earlier_wording_the_reason_and_the_interpreting_claims() {
    let mut change = client_statement_row(8);
    change.causes =
        vec!["Client statement 1 (an answer to question 2) was corrected to wording v2.".into()];
    let statement = change
        .client_statement
        .as_mut()
        .expect("a client statement row");
    statement.revision = Some(ImpactClientRevisionWire::Corrected {
        version: 2,
        reason: "Misheard the team count.".into(),
        corrected_by: "consultant".into(),
        corrected_at_micros: 7_000_000,
        previous: earlier_wording(1),
    });
    // The corrected statement was never marked.
    statement.targets.clear();
    change.claims = vec![
        claim(
            10,
            ImpactClaimRoleWire::InterpretsClientStatement,
            ImpactClaimReviewWire::ReviewNeeded,
        ),
        claim(
            12,
            ImpactClaimRoleWire::InterpretsClientStatement,
            ImpactClaimReviewWire::ReviewedSince,
        ),
    ];
    let html = render(review(Some(current(true)), vec![change]));
    let row = "impact-change-v8";
    assert_in_order(
        &html,
        &[
            &format!("<li id=\"{row}\" data-change-kinds=\"client_statement_recorded\""),
            &format!("<ul id=\"{row}-causes\" class=\"impact-review__causes\"><li>Client statement 1 (an answer to question 2) was corrected to wording v2.</li></ul>"),
            &format!("<div id=\"{row}-client-statement\"><p>Client answer (client statement, verbatim)</p>"),
            &format!("<blockquote id=\"{row}-client-quote\" class=\"pre-wrap\">We dropped the second team.\nOnly one team now.</blockquote>"),
            &format!("<p id=\"{row}-client-recorder\">"),
            &format!("<p id=\"{row}-client-correction\">Corrected by consultant · 1970-01-01 00:00:07 UTC. Reason: Misheard the team count.</p>"),
            "<p>Earlier wording (v1):</p>",
            &format!("<blockquote id=\"{row}-client-previous-quote\" class=\"pre-wrap\">We keep both teams.</blockquote>"),
            &format!("<p id=\"{row}-client-previous-source\">Said by Ms. Han · Email · said on 1970-01-01 UTC</p>"),
            "<a class=\"link-control\" href=\"/topics/00000000-0000-0000-0000-000000000007/client-relay#client-statement-1\">Open the client statement</a></p></div>",
            "Affected claims",
            "data-claim-role=\"interprets_client_statement\"",
            "“Claim 10” — Verified fact. Interprets the changed client statement. Review needed. ",
            "data-claim-role=\"interprets_client_statement\"",
            "“Claim 12” — Verified fact. Interprets the changed client statement. Reviewed since this change. ",
        ],
    );
    // No marks: no "Marked as changed" heading or list, and no
    // supersession block.
    for absent in [
        "Marked as changed".to_owned(),
        format!("{row}-client-targets"),
        format!("{row}-client-supersedes"),
    ] {
        assert!(!html.contains(&absent), "{absent}: {html}");
    }
}

#[test]
fn a_supersession_row_shows_what_the_client_said_earlier_and_links_both_statements() {
    let mut change = client_statement_row(9);
    change.causes =
        vec!["Client statement 3 (an answer to question 2) supersedes client statement 1.".into()];
    let statement = change
        .client_statement
        .as_mut()
        .expect("a client statement row");
    statement.statement = 3;
    statement.revision = Some(ImpactClientRevisionWire::Supersedes {
        statement: 1,
        previous: earlier_wording(2),
    });
    let html = render(review(Some(current(true)), vec![change]));
    let row = "impact-change-v9";
    let relay = "/topics/00000000-0000-0000-0000-000000000007/client-relay";
    assert_in_order(
        &html,
        &[
            &format!("<div id=\"{row}-client-statement\"><p>Client answer (client statement, verbatim)</p>"),
            &format!("<p id=\"{row}-client-recorder\">"),
            &format!("<p id=\"{row}-client-supersedes\">Supersedes client statement 1. What the client said earlier:</p>"),
            &format!("<blockquote id=\"{row}-client-previous-quote\" class=\"pre-wrap\">We keep both teams.</blockquote>"),
            &format!("<p id=\"{row}-client-previous-source\">Said by Ms. Han · Email · said on 1970-01-01 UTC</p>"),
            &format!("<a class=\"link-control\" href=\"{relay}#client-statement-1\">Open statement 1</a>"),
            // The new statement's own marks follow.
            "<h3 class=\"impact-review__part\">Marked as changed</h3>",
            &format!("<ul id=\"{row}-client-targets\">"),
            &format!("<a class=\"link-control\" href=\"{relay}#client-statement-3\">Open the client statement</a></p></div>"),
        ],
    );
    assert!(
        !html.contains(&format!("{row}-client-correction")),
        "{html}"
    );
    assert_eq!(
        claim_text(
            Text::english(),
            &claim(
                10,
                ImpactClaimRoleWire::InterpretsClientStatement,
                ImpactClaimReviewWire::NotApplicable
            )
        ),
        "“Claim 10” — Verified fact. Interprets the changed client statement."
    );
    assert_eq!(
        role_attr(ImpactClaimRoleWire::InterpretsClientStatement),
        "interprets_client_statement"
    );
}

/// A change request recorded as client review response 2 to relay 1
/// about official version 1, marked as changing claim 10 and the
/// decision; it opened reconsideration 1.
pub(crate) fn client_review_row(topic_version: u64) -> ImpactChangeWire {
    use ideapot_wire::client_relay::{
        ClientChannelWire, ClientContextTargetKindWire, ClientContextTargetWire,
        ClientReviewOutcomeWire,
    };
    let mut change = client_statement_row(topic_version);
    change.kinds = vec![ImpactCauseKindWire::ClientReviewRecorded];
    change.causes = vec!["Client review response 2 (the client requested changes to official version 1, relay 1) changes the existing context.".into()];
    change.client_statement = None;
    change.client_review = Some(ImpactClientReviewWire {
        review: 2,
        result_relay: 1,
        official_version: 1,
        outcome: ClientReviewOutcomeWire::ChangeRequested,
        quote: "Keep the second team.\nWe need both.".into(),
        speaker: "Ms. Han, client PM".into(),
        channel: ClientChannelWire::Meeting,
        source_time_micros: 86_400_000_000,
        recorder: "consultant".into(),
        topic_version: topic_version - 1,
        recorded_at_micros: 3_000_000,
        targets: vec![
            ClientContextTargetWire {
                kind: ClientContextTargetKindWire::Claim,
                version: 1,
                text: "Claim 10".into(),
            },
            ClientContextTargetWire {
                kind: ClientContextTargetKindWire::Decision,
                version: 1,
                text: "Archive every folder".into(),
            },
        ],
    });
    change.claims = vec![
        claim(
            10,
            ImpactClaimRoleWire::ChangedByClientReview,
            ImpactClaimReviewWire::ReviewNeeded,
        ),
        claim(
            12,
            ImpactClaimRoleWire::ChangedByClientReview,
            ImpactClaimReviewWire::ReviewedSince,
        ),
    ];
    change
}

#[test]
fn a_client_review_row_shows_the_response_and_its_marks_and_links_to_the_client_relay() {
    let html = render(review(Some(current(true)), vec![client_review_row(6)]));
    let row = "impact-change-v6";
    assert_in_order(
        &html,
        &[
            &format!("<li id=\"{row}\" data-change-kinds=\"client_review_recorded\""),
            "<h2 class=\"type-heading\">Change at Topic v6</h2>",
            &format!("<ul id=\"{row}-causes\" class=\"impact-review__causes\"><li>Client review response 2 (the client requested changes to official version 1, relay 1) changes the existing context.</li></ul>"),
            &format!("<div id=\"{row}-client-review\"><p>Client review response (the client&#39;s words, verbatim)</p>"),
            &format!("<p id=\"{row}-client-review-outcome\">Client requested changes to official version 1</p>"),
            &format!("<blockquote id=\"{row}-client-review-quote\" class=\"pre-wrap\">Keep the second team.\nWe need both.</blockquote>"),
            &format!("<p id=\"{row}-client-review-source\">Said by Ms. Han, client PM · Meeting · said on 1970-01-02 UTC</p>"),
            &format!("<p id=\"{row}-client-review-recorder\">Recorded by consultant at Topic v5 · 1970-01-01 00:00:03 UTC</p>"),
            "<h3 class=\"impact-review__part\">Marked as changed</h3>",
            &format!("<ul id=\"{row}-client-review-targets\"><li>Claim: “Claim 10” (v1)</li><li>Decision wording v1: “Archive every folder”</li></ul>"),
            "<a class=\"link-control\" href=\"/topics/00000000-0000-0000-0000-000000000007/client-relay#client-review-2\">Open the client response</a></p></div>",
            "Affected claims",
            "data-claim-role=\"changed_by_client_review\"",
            "“Claim 10” — Verified fact. Marked as changed by the client&#39;s review response. Review needed. ",
            "data-claim-role=\"changed_by_client_review\"",
            "“Claim 12” — Verified fact. Marked as changed by the client&#39;s review response. Reviewed since this change. ",
            &format!("<p id=\"{row}-decision-impact\">Undetermined: no premise of decision wording v1 is linked to this change."),
            "Official content",
            &format!("<p id=\"{row}-official-1-reconsideration\">This change opened reconsideration 1.</p>"),
        ],
    );
    // The recorder changed nothing themselves, and the row is not a
    // client statement's.
    for absent in [
        format!("{row}-reason"),
        format!("{row}-by\""),
        "Changed by".into(),
        format!("{row}-client-statement"),
        "Open the client statement".into(),
    ] {
        assert!(!html.contains(&absent), "{absent}: {html}");
    }
    assert_eq!(html.matches("Open the client response").count(), 1);
    // The only identifiers are the topic's and the marked claims'.
    let allowed: Vec<String> = [TOPIC, 10, 12]
        .into_iter()
        .map(|id| Uuid::from_u128(id).to_string())
        .collect();
    let mut rest = html.as_str();
    while let Some(at) = rest.find("00000000-0000-0000-0000-") {
        let id = &rest[at..at + 36];
        assert!(allowed.iter().any(|allowed| allowed == id), "{id}: {html}");
        rest = &rest[at + 36..];
    }
    assert_eq!(
        claim_text(
            Text::english(),
            &claim(
                10,
                ImpactClaimRoleWire::ChangedByClientReview,
                ImpactClaimReviewWire::NotApplicable
            )
        ),
        "“Claim 10” — Verified fact. Marked as changed by the client's review response."
    );
    assert_eq!(
        role_attr(ImpactClaimRoleWire::ChangedByClientReview),
        "changed_by_client_review"
    );
    // A non-acceptance reads as such; other rows have no response block.
    let mut not_accepted = client_review_row(7);
    if let Some(review) = &mut not_accepted.client_review {
        review.outcome = ideapot_wire::client_relay::ClientReviewOutcomeWire::NotAccepted;
    }
    let html = render(review(Some(current(true)), vec![not_accepted]));
    assert!(html.contains("<p id=\"impact-change-v7-client-review-outcome\">Client did not accept official version 1</p>"), "{html}");
    let html = render(review(Some(current(true)), vec![full(5)]));
    assert!(!html.contains("-client-review"), "{html}");
    assert!(!html.contains("Open the client response"), "{html}");
}

fn empty_scope() -> ideapot_wire::ParticipationScopeWire {
    ideapot_wire::ParticipationScopeWire {
        related: vec![],
        viewer_may_raise: false,
        viewer_open_objection: None,
        objections: vec![],
    }
}

#[test]
fn the_scope_section_sits_after_the_current_state_and_before_the_rows() {
    let html = render(review(Some(current(true)), vec![full(5)]));
    assert_in_order(
        &html,
        &[
            "<p id=\"impact-review-uncaused\"",
            "<section id=\"impact-current\"",
            "</section><section id=\"impact-scope\" aria-labelledby=\"impact-scope-heading\"",
            "<h2 id=\"impact-scope-heading\" class=\"type-heading\">Participation scope</h2>",
            "</section><ol id=\"impact-changes\"",
        ],
    );
    let html = render(review(None, vec![]));
    assert_in_order(
        &html,
        &[
            "<p id=\"impact-review-uncaused\"",
            "</p><section id=\"impact-scope\"",
            "</section><div id=\"impact-review-empty\"",
        ],
    );
}

#[test]
fn an_accepted_participation_objection_row_links_to_the_objection() {
    let mut change = bare(
        8,
        ImpactCauseKindWire::ParticipationScopeAccepted,
        "consultant became a related member after participation objection 2 was accepted by every required party.",
    );
    change.topic_versions = vec![7, 8];
    change.topic_version = 7;
    change.reason = Some("I operate the rollout scripts".into());
    change.scope_objection = Some(2);
    let html = render(review(Some(current(true)), vec![change]));
    let row = "impact-change-v7";
    assert_in_order(
        &html,
        &[
            &format!("<li id=\"{row}\" data-change-kinds=\"participation_scope_accepted\""),
            "<li>consultant became a related member after participation objection 2 was accepted by every required party.</li>",
            &format!("<p id=\"{row}-reason\" class=\"impact-review__reason\">Reason: I operate the rollout scripts</p>"),
            "<a class=\"link-control\" href=\"#impact-scope-objection-2\">Open the participation objection</a>",
        ],
    );
    assert!(!html.contains(&format!("{row}-by")), "{html}");
    // Other rows have no such link.
    let html = render(review(Some(current(true)), vec![full(5)]));
    assert!(!html.contains("Open the participation objection"), "{html}");
}

/// A correction of concept 1, meaning 2 from v1 to v2 whose earlier
/// version was linked to claim 10 (review needed) and client statement 3,
/// with meaning 4.5 depending on it.
fn concept_correction_row(topic_version: u64) -> ImpactChangeWire {
    let mut change = bare(
        topic_version,
        ImpactCauseKindWire::ConceptCorrected,
        "Concept 1, meaning 2 was corrected from v1 to v2.",
    );
    change.reason = Some("The first wording missed invoices".into());
    change.changed_by = Some("observer".into());
    change.concept_correction = Some(ImpactConceptCorrectionWire {
        concept: 1,
        meaning: 2,
        previous_version: 1,
        version: 2,
        statements: vec![ImpactCorrectedStatementWire {
            statement: 3,
            version: 1,
        }],
        dependent_meanings: vec![ImpactDependentMeaningWire {
            concept: 4,
            meaning: 5,
        }],
    });
    change.claims = vec![claim(
        10,
        ImpactClaimRoleWire::LinkedToCorrectedMeaning,
        ImpactClaimReviewWire::ReviewNeeded,
    )];
    change
}

#[test]
fn a_concept_correction_row_shows_the_meaning_versions_what_it_reached_and_links_to_the_concepts_screen(
) {
    let html = render(review(Some(current(true)), vec![concept_correction_row(6)]));
    let row = "impact-change-v6";
    assert_in_order(
        &html,
        &[
            &format!("<li id=\"{row}\" data-change-kinds=\"concept_corrected\""),
            &format!("<ul id=\"{row}-causes\" class=\"impact-review__causes\"><li>Concept 1, meaning 2 was corrected from v1 to v2.</li></ul>"),
            &format!("<p id=\"{row}-reason\" class=\"impact-review__reason\">Reason: The first wording missed invoices</p>"),
            &format!("<p id=\"{row}-by\">Changed by observer · "),
            &format!("<div id=\"{row}-concept-correction\"><p>Concept correction</p>"),
            &format!("<p id=\"{row}-concept-correction-meaning\">Concept 1, meaning 2: v1 → v2</p>"),
            &format!("<ul id=\"{row}-concept-correction-statements\"><li>Client statement 3 v1</li></ul>"),
            &format!("<ul id=\"{row}-concept-correction-dependents\"><li>Dependent meaning 4.5</li></ul>"),
            &format!("<a id=\"{row}-concept-correction-open\" class=\"link-control\" href=\"/topics/00000000-0000-0000-0000-000000000007/concepts#meaning-2\">Open concept</a></div>"),
            "Affected claims",
            "data-claim-role=\"linked_to_corrected_meaning\"",
            "“Claim 10” — Verified fact. Linked to the corrected meaning. Review needed. ",
        ],
    );
    assert_eq!(html.matches("Open concept").count(), 1);
    // The only identifiers are the topic's and the linked claim's.
    let allowed: Vec<String> = [TOPIC, 10]
        .into_iter()
        .map(|id| Uuid::from_u128(id).to_string())
        .collect();
    let mut rest = html.clone();
    for id in &allowed {
        rest = rest.replace(id.as_str(), "");
    }
    assert!(
        !rest.contains("00000000-0000-0000-0000-"),
        "an unexpected identifier: {rest}"
    );
    assert_eq!(
        claim_text(
            Text::english(),
            &claim(
                10,
                ImpactClaimRoleWire::LinkedToCorrectedMeaning,
                ImpactClaimReviewWire::NotApplicable
            )
        ),
        "“Claim 10” — Verified fact. Linked to the corrected meaning."
    );
    assert_eq!(
        role_attr(ImpactClaimRoleWire::LinkedToCorrectedMeaning),
        "linked_to_corrected_meaning"
    );
    // Without statements or dependent meanings only the versions and the
    // link show; other rows have no correction block.
    let mut plain = concept_correction_row(7);
    if let Some(correction) = &mut plain.concept_correction {
        correction.statements.clear();
        correction.dependent_meanings.clear();
    }
    let html = render(review(Some(current(true)), vec![plain]));
    assert!(!html.contains("-concept-correction-statements"), "{html}");
    assert!(!html.contains("-concept-correction-dependents"), "{html}");
    assert!(html.contains("Concept 1, meaning 2: v1 → v2"), "{html}");
    let other = render(review(
        Some(current(false)),
        vec![bare(3, ImpactCauseKindWire::Unverified, "Changed.")],
    ));
    assert!(!other.contains("Concept correction"), "{other}");
    assert!(!other.contains("Open concept"), "{other}");
}

// ── The summary, the claim rows and the area (12.16) ───────────────────────

fn scope_objection(
    number: u64,
    open: bool,
    viewer_may_judge: bool,
) -> ideapot_wire::ScopeObjectionWire {
    use ideapot_wire::ScopeObjectionStatusWire;
    ideapot_wire::ScopeObjectionWire {
        objection: number,
        version: 1,
        objector: "consultant".into(),
        raised_topic_version: 4,
        raised_at_micros: 0,
        impact: "My team runs the rollout".into(),
        reason: "I operate the scripts".into(),
        status: if open {
            ScopeObjectionStatusWire::Reviewing
        } else {
            ScopeObjectionStatusWire::Rejected
        },
        pending: None,
        stated: 1,
        required: 3,
        parties: vec![],
        resolution: None,
        viewer_may_judge,
    }
}

fn judgment_request(
    effect: JudgmentRequestEffectWire,
) -> ideapot_wire::ExecutionJudgmentRequestWire {
    ideapot_wire::ExecutionJudgmentRequestWire {
        reconsideration: 1,
        official_version: 1,
        effect,
        topic_version: 9,
        requested_at_micros: 0,
        reconsideration_open: true,
    }
}

/// Execution 1 halted and waiting for the viewer's judgment; execution 2 a
/// reversible one that needs a judgment the viewer may not state.
pub(crate) fn executions_waiting() -> ExecutionsWire {
    let mut read = crate::form::tests::executions_read();
    read.executions[0].state = ExecutionStateWire::Halted;
    read.executions[0].judgment_request = Some(judgment_request(JudgmentRequestEffectWire::Halted));
    read.executions[0].allowed_judgments =
        vec![ExecutionJudgmentWire::Stop, ExecutionJudgmentWire::Resume];
    read.executions[1].reversibility = ReversibilityWire::Reversible;
    read.executions[1].judgment_request =
        Some(judgment_request(JudgmentRequestEffectWire::JudgmentNeeded));
    read
}

/// A read with something of every kind to do: the viewer's understanding
/// check no longer counts (row v5), reconsideration 1 waits for the viewer,
/// and participation objection 2 is open with the viewer a required party.
pub(crate) fn busy_review() -> ImpactReviewWire {
    let mut data = review(Some(current(true)), vec![full(5)]);
    data.reconsiderations = vec![reconsideration(1)];
    data.scope.objections = vec![scope_objection(2, true, true)];
    data
}

/// The impact read rendered with the executions and workbench reads.
#[derive(Clone, PartialEq, Props)]
struct ReadsProps {
    data: ImpactReviewWire,
    executions: Option<ExecutionsWire>,
    workbench: Option<TopicWorkbenchWire>,
    attention: Option<AttentionListWire>,
}

#[component]
fn ReadsHarness(props: ReadsProps) -> Element {
    let snapshot = Rc::new(ImpactSnapshot {
        data: Rc::new(props.data),
        cursor: "c1".into(),
        minimum: None,
        reload: 0,
    });
    crate::test_support::provide_frame_attention(
        &crate::form::tests::fixtures::topic_data(vec![]),
        None,
        None,
        None,
        None,
        None,
        props.attention,
    );
    rsx! {
        ImpactReviewBody {
            topic_id: topic(),
            snapshot,
            workbench: props.workbench.map(Rc::new),
            executions: props.executions.map(Rc::new),
        }
    }
}

/// The reads rendered in a frame whose attention list holds nothing.
fn render_reads(
    data: ImpactReviewWire,
    executions: Option<ExecutionsWire>,
    workbench: Option<TopicWorkbenchWire>,
) -> String {
    render_reads_with_attention(data, executions, workbench, Some(served_list(Vec::new())))
}

fn render_reads_with_attention(
    data: ImpactReviewWire,
    executions: Option<ExecutionsWire>,
    workbench: Option<TopicWorkbenchWire>,
    attention: Option<AttentionListWire>,
) -> String {
    let mut dom = VirtualDom::new_with_props(
        ReadsHarness,
        ReadsProps {
            data,
            executions,
            workbench,
            attention,
        },
    );
    crate::test_support::provide_frame_roots(&mut dom);
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

// ── What the member needs to do: the attention items that reach the area ──

/// The server's items the way the application builds them for the impact
/// review's cases: each with the reason and action as the server words them,
/// the links it names, and a key of its own.
struct Served;

impl Served {
    const TOPIC: u128 = 7;

    fn item(
        key: &str,
        category: AttentionCategoryWire,
        reason: &str,
        action: &str,
        links: &[(&str, &str, AttentionScreenWire)],
    ) -> AttentionItemWire {
        let mut served = crate::attention::fixtures::item(key, category, 1);
        served.reason = reason.to_owned();
        served.action = action.to_owned();
        served.topic_id = Uuid::from_u128(Self::TOPIC);
        served.links = links
            .iter()
            .map(|(label, anchor, screen)| AttentionLinkWire {
                label: (*label).to_owned(),
                anchor: (*anchor).to_owned(),
                screen: *screen,
            })
            .collect();
        served
    }

    /// An understanding that no longer counts: the way to check again and to
    /// the change.
    fn understanding() -> AttentionItemWire {
        Self::item(
            "u",
            AttentionCategoryWire::ChangesAffectingMe,
            "Your understanding check no longer counts.",
            "Check your understanding again at Topic v9.",
            &[
                (
                    "Open understanding and stance",
                    "understanding",
                    AttentionScreenWire::Topic,
                ),
                (
                    "Review the impact",
                    "impact-change-v9",
                    AttentionScreenWire::Impact,
                ),
            ],
        )
    }

    /// An open reconsideration the viewer may confirm.
    fn reconsideration() -> AttentionItemWire {
        Self::item(
            "r",
            AttentionCategoryWire::DissentAndPremises,
            "Reconsideration 1 is open.",
            "Review the causes, then confirm that no change is needed or state your position on the decision again.",
            &[
                (
                    "Open decision and consensus",
                    "decision",
                    AttentionScreenWire::Topic,
                ),
                (
                    "Review the impact",
                    "impact-change-v9",
                    AttentionScreenWire::Impact,
                ),
            ],
        )
    }

    /// An execution waiting for a judgment the viewer may state.
    fn execution() -> AttentionItemWire {
        Self::item(
            "e",
            AttentionCategoryWire::ChangesAffectingMe,
            "Execution 1 is waiting for a judgment.",
            "State your judgment on Execution 1.",
            &[
                ("Open execution", "execution-1", AttentionScreenWire::Topic),
                (
                    "Review the impact",
                    "impact-review",
                    AttentionScreenWire::Impact,
                ),
            ],
        )
    }

    /// An open participation objection the viewer is a required party of.
    fn objection() -> AttentionItemWire {
        Self::item(
            "o",
            AttentionCategoryWire::DissentAndPremises,
            "Participation objection 2 is open.",
            "State your judgment on participation objection 2.",
            &[(
                "Open the participation objection",
                "impact-scope-objection-2",
                AttentionScreenWire::Impact,
            )],
        )
    }

    /// An expert's request: a record of the overview, nothing of this area.
    fn expert_request() -> AttentionItemWire {
        Self::item(
            "x",
            AttentionCategoryWire::ExpertRequests,
            "An expert request is waiting.",
            "Answer or decline the request.",
            &[(
                "Open the request",
                "incoming-expert-question-r1",
                AttentionScreenWire::Topic,
            )],
        )
    }

    /// A dissent on a claim: a record of the evidence area, nothing of this
    /// area.
    fn dispute() -> AttentionItemWire {
        Self::item(
            "d",
            AttentionCategoryWire::DissentAndPremises,
            "Two of your claims are disputed.",
            "Review the disputing claims.",
            &[("Open claim", "claim-0001", AttentionScreenWire::Topic)],
        )
    }
}

fn served_list(items: Vec<AttentionItemWire>) -> AttentionListWire {
    crate::attention::fixtures::list(
        Some(Uuid::from_u128(Served::TOPIC)),
        crate::attention::fixtures::immediate(),
        items,
    )
}

fn key_of(letter: &str) -> String {
    letter.repeat(64)
}

#[test]
fn the_impact_area_lists_the_attention_items_that_reach_it() {
    let topic = topic();
    let items = vec![
        Served::expert_request(),
        Served::understanding(),
        Served::dispute(),
        Served::reconsideration(),
        Served::execution(),
        Served::objection(),
    ];
    let html = render_reads_with_attention(
        busy_review(),
        Some(executions_waiting()),
        None,
        Some(served_list(items.clone())),
    );
    // Only the items with a link that reaches the area, in the server's
    // order.
    let shown: Vec<usize> = ["u", "r", "e", "o"]
        .iter()
        .map(|letter| {
            html.find(&format!("data-item-key=\"{}\"", key_of(letter)))
                .unwrap_or_else(|| panic!("{letter} is listed: {html}"))
        })
        .collect();
    assert!(shown.windows(2).all(|pair| pair[0] < pair[1]), "{html}");
    // Positive control: the same list holds the two that do not.
    assert_eq!(items.len(), 6);
    for letter in ["x", "d"] {
        assert!(
            !html.contains(&format!("data-item-key=\"{}\"", key_of(letter))),
            "{letter}: {html}"
        );
    }
    for absent in [
        "An expert request is waiting.",
        "Two of your claims are disputed.",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    // The server's sentences, and the way to where each is done.
    assert_in_order(
        &html,
        &[
            "Needed action: Check your understanding again at Topic v9.",
            &format!("href=\"/topics/{topic}/understanding\""),
            "Open understanding and stance",
            "href=\"#impact-change-v9\"",
            "Review the impact",
            "Needed action: Review the causes, then confirm that no change is needed or state your position on the decision again.",
            &format!("href=\"/topics/{topic}/decision\""),
            "Open decision and consensus",
            "Needed action: State your judgment on Execution 1.",
            "href=\"#execution-1\"",
            "Open execution",
            "href=\"#impact-review\"",
            "Needed action: State your judgment on participation objection 2.",
            "href=\"#impact-scope-objection-2\"",
            "Open the participation objection",
        ],
    );
    // The area's own list is not the 12.16 one: no client-computed action
    // list, no link into a heading of the decision area.
    for absent in [
        "What you need to do",
        "class=\"impact-review__action\"",
        "#decision-reconsideration",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

#[test]
fn the_attention_part_leads_the_impact_summary() {
    let items = vec![Served::understanding(), Served::reconsideration()];
    let html = render_reads_with_attention(
        busy_review(),
        Some(executions_waiting()),
        None,
        Some(served_list(items)),
    );
    assert_in_order(
        &html,
        &[
            // The summary is the review's first part, the attention items
            // first.
            "data-topic-version=\"9\"><div id=\"impact-summary\" class=\"impact-review__summary\"><section id=\"impact-actions\" class=\"attention-list\" aria-labelledby=\"impact-actions-heading\" data-component=\"attention-list\">",
            "<h3 id=\"impact-actions-heading\" class=\"type-label\">Needs your attention</h3>",
            "<ul class=\"item-list\" aria-label=\"Attention items\">",
            "<li class=\"attention-item\"",
            "</ul></section>",
            // Then what changed.
            "<h3 id=\"impact-summary-heading\" class=\"type-label\">What changed</h3>",
            "<ul id=\"impact-summary-lines\"",
            "<a class=\"link-control\" href=\"#impact-change-v5\">1 recorded change; the newest is at Topic v5.</a>",
            "5 affected claims; 3 need review.",
            "1 change reaches a premise of the decision.",
            "<a class=\"link-control\" href=\"#impact-reconsideration\">Reconsideration 1 of official version 1 is open.</a>",
            "<a class=\"link-control\" href=\"#impact-executions\">1 execution is halted pending judgment; 1 needs a judgment.</a>",
            "1 linked artifact is marked affected.",
            "3 members are affected.",
            "<a class=\"link-control\" href=\"#impact-scope\">1 participation objection is open.</a>",
            "</ul></div><p id=\"impact-review-uncaused\"",
            "<ol id=\"impact-changes\"",
        ],
    );
}

#[test]
fn nothing_reaching_the_impact_area_says_so_here() {
    // Only items of other areas: the area's own sentence, not the
    // overview's; what changed is the same (positive control).
    let mut calm = review(Some(current(true)), vec![full(5)]);
    calm.changes[0].my_understanding = None;
    for items in [
        vec![Served::expert_request(), Served::dispute()],
        Vec::new(),
    ] {
        let html =
            render_reads_with_attention(calm.clone(), None, None, Some(served_list(items.clone())));
        assert!(
            html.contains("<p id=\"impact-no-actions\">Nothing here needs your action.</p>"),
            "{items:?}: {html}"
        );
        assert!(
            !html.contains("Nothing needs your attention right now."),
            "{html}"
        );
        assert!(!html.contains("data-item-key"), "{html}");
        assert!(
            html.contains("1 recorded change; the newest is at Topic v5."),
            "{html}"
        );
    }
    // Before the attention read answered the part says it is loading and
    // claims nothing.
    let html = render_reads_with_attention(calm, None, None, None);
    assert!(html.contains("Loading attention items…"), "{html}");
    assert!(!html.contains("impact-no-actions"), "{html}");
}

#[test]
fn the_summary_counts_only_what_the_reads_hold() {
    // Two rows naming the same claims: each claim counts once.
    let mut later = full(7);
    later.claims.truncate(2);
    later.people = vec![person("owner", true, true, vec![])];
    later.artifacts.clear();
    later.decision = None;
    let data = review(Some(current(true)), vec![later, full(5)]);
    let summary = summary_of(&data, None, None);
    assert_eq!(
        summary.lines,
        [
            SummaryLine::Changes {
                changes: 2,
                newest: 7
            },
            SummaryLine::Claims {
                affected: 5,
                review: 3
            },
            SummaryLine::Decision {
                determined: 1,
                undetermined: 0
            },
            SummaryLine::Artifacts {
                linked: 1,
                drafts: 0
            },
            SummaryLine::People(3),
        ]
    );
    // A minimal row: only the change line; nothing of nothing.
    let minimal = review(
        None,
        vec![bare(3, ImpactCauseKindWire::MaterialRevised, "Changed.")],
    );
    assert_eq!(
        summary_of(&minimal, None, None).lines,
        [SummaryLine::Changes {
            changes: 1,
            newest: 3
        }]
    );
    // The executions line needs the executions read.
    let with_executions = summary_of(&minimal, Some(&executions_waiting()), None);
    assert_eq!(
        with_executions.lines.last(),
        Some(&SummaryLine::Executions {
            halted: 1,
            needed: 1
        })
    );
    // No recorded change: no line at all (the empty state says so).
    assert_eq!(
        summary_of(&review(None, vec![]), Some(&executions_waiting()), None),
        Summary::default()
    );
}

#[test]
fn a_source_the_viewer_cannot_open_is_only_counted() {
    use crate::form::tests::fixtures;
    let mut cites = fixtures::claim(10, 1);
    cites.inaccessible_evidence_count = 1;
    let workbench = fixtures::topic_data(vec![cites, fixtures::claim(11, 1)]);
    let data = review(Some(current(true)), vec![full(5)]);
    assert_eq!(
        summary_of(&data, None, Some(&workbench)).lines[2],
        SummaryLine::HiddenEvidence(1)
    );
    let html = render_reads(data.clone(), None, Some(workbench.clone()));
    assert_in_order(
        &html,
        &[
            "<a class=\"link-control\" href=\"#impact-changes\">Affected claims cite 1 source you cannot open; it is counted, not shown.</a>",
            "data-claim-role=\"cites_source\"",
            "“Claim 10” — Verified fact. Cites the changed source. Review needed. ",
            "<p class=\"claim-record__row\">1 cited source you cannot open.</p></li>",
            "data-claim-role=\"corrected\"",
        ],
    );
    assert_eq!(
        html.matches("cited source you cannot open").count(),
        1,
        "{html}"
    );
    // The only identifiers are the topic's, the affected claims' and the
    // visible material's, as before.
    let allowed: Vec<String> = [TOPIC, 10, 11, 12, 13, 14, 30]
        .into_iter()
        .map(|id| Uuid::from_u128(id).to_string())
        .collect();
    let mut rest = html.clone();
    for id in &allowed {
        rest = rest.replace(id.as_str(), "");
    }
    assert!(!crate::test_support::has_uuid(&rest), "{rest}");
    // Nothing hidden: neither line (positive control above).
    let mut open = workbench;
    open.claims[0].inaccessible_evidence_count = 0;
    let html = render_reads(data.clone(), None, Some(open));
    assert!(!html.contains("cannot open"), "{html}");
    // A claim the change did not reach is not counted.
    let mut elsewhere = fixtures::claim(40, 1);
    elsewhere.inaccessible_evidence_count = 2;
    let html = render_reads(data, None, Some(fixtures::topic_data(vec![elsewhere])));
    assert!(!html.contains("cannot open"), "{html}");
}

#[test]
fn an_unverified_cause_is_counted_without_detail() {
    let data = review(
        None,
        vec![
            bare(
                6,
                ImpactCauseKindWire::Unverified,
                "The topic context changed at Topic v6.",
            ),
            bare(
                4,
                ImpactCauseKindWire::MaterialRevised,
                "“Pilot log” changed from v1 to v2.",
            ),
        ],
    );
    assert_eq!(
        summary_of(&data, None, None).lines[1],
        SummaryLine::Unverified(1)
    );
    let html = render_reads(data, None, None);
    assert_in_order(
        &html,
        &[
            "<a class=\"link-control\" href=\"#impact-changes\">1 change has a cause you cannot verify; only its topic version is shown.</a>",
            "<li id=\"impact-change-v6\" data-change-kinds=\"unverified\"",
            "<li>The topic context changed at Topic v6.</li>",
        ],
    );
    // Positive control: without such a cause there is no such line.
    let plain = review(
        None,
        vec![bare(4, ImpactCauseKindWire::MaterialRevised, "Changed.")],
    );
    assert!(!render_reads(plain, None, None).contains("cannot verify"));
}

#[test]
fn links_carry_no_surface_code() {
    let mut data = busy_review();
    data.changes = vec![
        full(5),
        client_statement_row(6),
        client_review_row(7),
        concept_correction_row(8),
    ];
    let mut supersession = client_statement_row(9);
    if let Some(statement) = &mut supersession.client_statement {
        statement.revision = Some(ImpactClientRevisionWire::Supersedes {
            statement: 1,
            previous: earlier_wording(2),
        });
    }
    data.changes.push(supersession);
    let html = render_reads(data, Some(executions_waiting()), None);
    for link in [
        "Open decision and consensus</a>",
        "Open understanding and stance</a>",
        "Open the execution</a>",
        "Open the client statement</a>",
        "Open statement 1</a>",
        "Open the client response</a>",
        "Open concept</a>",
        "Open claim</a>",
    ] {
        assert!(html.contains(link), "{link}: {html}");
    }
    assert!(!html.contains("(S-"), "{html}");
    // Positive control: this check would catch the old server link.
    assert!("Review the impact (S-09)".contains("(S-"));
    assert!(!include_str!("../impact.rs").contains("const REVIEW_IMPACT"));
}

#[test]
fn the_execution_link_stays_on_the_impact_screen() {
    let html = render(review(Some(current(true)), vec![full(5)]));
    assert!(
        html.contains("<a class=\"link-control\" href=\"#execution-1\">Open the execution</a>"),
        "{html}"
    );
    assert!(!html.contains("href=\"/topic/"), "{html}");
    assert!(!html.contains("#execution-1\">Open execution"), "{html}");
}

#[test]
fn affected_claims_are_claim_records_with_their_sentence() {
    let html = render(review(Some(current(true)), vec![full(5)]));
    let claim = crate::form::record_anchor("claim", &Uuid::from_u128(10));
    assert!(
        html.contains(&format!("<li class=\"claim-record\" data-component=\"claim-record\" data-claim-role=\"cites_source\"><p class=\"claim-record__row\">“Claim 10” — Verified fact. Cites the changed source. Review needed. <a class=\"link-control\" href=\"/topics/{}/evidence#{claim}\">Open claim</a></p></li>", topic())),
        "{html}"
    );
    assert_eq!(
        html.matches("data-component=\"claim-record\"").count(),
        5,
        "{html}"
    );
    // Without the workbench read no claim says it cites a hidden source.
    assert!(!html.contains("cannot open"), "{html}");
}

#[test]
fn objection_and_change_records_take_the_focus() {
    let html = render(busy_review());
    assert!(
        html.contains("<li id=\"impact-change-v5\" data-change-kinds=\"material_revised premise_changed\" class=\"impact-review__change\" tabindex=\"-1\">"),
        "{html}"
    );
    assert!(
        html.contains("<li id=\"impact-scope-objection-2\" data-objection-status=\"reviewing\" class=\"objection-record\" tabindex=\"-1\">"),
        "{html}"
    );
}

// ── The area ───────────────────────────────────────────────────────────────

#[derive(Clone, PartialEq, Props)]
struct AreaProps {
    impact: Option<ImpactReviewWire>,
    executions: Option<ExecutionsWire>,
    attention: Option<AttentionListWire>,
    text: Text,
}

/// The impact area inside a frame whose impact, executions and attention
/// reads are applied as given.
#[component]
fn AreaHarness(props: AreaProps) -> Element {
    use_context_provider(|| props.text.locale());
    crate::test_support::provide_frame_attention(
        &crate::form::tests::fixtures::topic_data(vec![]),
        None,
        None,
        None,
        props.impact,
        props.executions,
        props.attention,
    );
    rsx! { ImpactArea { topic_id: topic().to_string() } }
}

fn render_area(impact: Option<ImpactReviewWire>, executions: Option<ExecutionsWire>) -> String {
    render_area_in(Text::english(), impact, executions)
}

/// The impact area in `t`'s locale with the reads applied as given (the
/// attention read has not answered).
pub(crate) fn render_area_in(
    t: Text,
    impact: Option<ImpactReviewWire>,
    executions: Option<ExecutionsWire>,
) -> String {
    render_area_with_attention(t, impact, executions, None)
}

/// [`render_area_in`] with the attention list's read applied too.
pub(crate) fn render_area_with_attention(
    t: Text,
    impact: Option<ImpactReviewWire>,
    executions: Option<ExecutionsWire>,
    attention: Option<AttentionListWire>,
) -> String {
    let mut dom = VirtualDom::new_with_props(
        AreaHarness,
        AreaProps {
            impact,
            executions,
            attention,
            text: t,
        },
    );
    crate::test_support::provide_frame_roots(&mut dom);
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

/// Where the `div` that opens at `start` closes (just after its end tag).
fn div_end(html: &str, start: usize) -> usize {
    let mut depth = 0usize;
    let mut at = start;
    loop {
        let open = html[at..].find("<div").map(|offset| at + offset);
        let close = html[at..].find("</div>").map(|offset| at + offset);
        match (open, close) {
            (Some(open), Some(close)) if open < close => {
                depth += 1;
                at = open + "<div".len();
            }
            (_, Some(close)) => {
                depth -= 1;
                at = close + "</div>".len();
                if depth == 0 {
                    return at;
                }
            }
            _ => panic!("unclosed div at {start}: {html}"),
        }
    }
}

#[test]
fn the_impact_review_holds_exactly_one_reflected_cursor() {
    let html = render_area(
        Some(review(Some(current(true)), vec![full(5)])),
        Some(executions_waiting()),
    );
    assert!(
        html.starts_with("<section id=\"impact\" class=\"section stack\" data-area=\"impact\""),
        "{html}"
    );
    let review = html
        .find("<div id=\"impact-review\" class=\"impact-review\" data-component=\"impact-review\"")
        .expect("the impact review");
    let review_end = div_end(&html, review);
    let inside = &html[review..review_end];
    // Exactly one reflected read inside the review: its own.
    assert_eq!(
        inside.matches("data-reflected-cursor").count(),
        1,
        "{inside}"
    );
    assert!(
        inside.contains("data-reflected-cursor=\"c1\" data-topic-version=\"9\""),
        "{inside}"
    );
    assert!(
        !inside.contains("data-component=\"executions\""),
        "{inside}"
    );
    // The executions section is the review's next sibling, with its own.
    let executions = &html[review_end..];
    assert!(
        executions.starts_with(
            "<section id=\"impact-executions\" class=\"section stack\" data-component=\"executions\""
        ),
        "{html}"
    );
    assert_eq!(
        executions.matches("data-reflected-cursor").count(),
        1,
        "{executions}"
    );
    assert!(
        executions.contains("data-reflected-cursor=\"c2\""),
        "{executions}"
    );
    assert!(
        executions.contains("<li id=\"execution-1\""),
        "{executions}"
    );
}

#[test]
fn before_the_first_reads_the_area_says_it_is_loading() {
    let html = render_area(None, None);
    assert!(
        html.contains("<p role=\"status\" class=\"type-meta\">Loading impact review…</p>"),
        "{html}"
    );
    assert!(
        html.contains("<p role=\"status\" class=\"type-meta\">Loading executions…</p>"),
        "{html}"
    );
    assert!(!html.contains("data-reflected-cursor"), "{html}");
    assert!(!html.contains("Reload"), "{html}");
}

// ── Links that reveal the exploration view ─────────────────────────────────

#[derive(Routable, Clone, PartialEq)]
enum WayRoute {
    #[route("/")]
    ReviewRows {},
    #[route("/topics/:topic_id/evidence")]
    EvidenceArrival { topic_id: String },
    #[route("/topics/:topic_id/understanding")]
    UnderstandingArrival { topic_id: String },
}

#[component]
fn ReviewRows() -> Element {
    let snapshot = Rc::new(ImpactSnapshot {
        data: Rc::new(review(Some(current(true)), vec![full(5)])),
        cursor: "c1".into(),
        minimum: None,
        reload: 0,
    });
    crate::test_support::provide_frame(&crate::form::tests::fixtures::topic_data(vec![]));
    rsx! { ImpactReviewBody { topic_id: topic(), snapshot, workbench: None, executions: None } }
}

#[component]
fn EvidenceArrival(topic_id: String) -> Element {
    rsx! { p { "arrived=evidence of {topic_id}" } }
}

#[component]
fn UnderstandingArrival(topic_id: String) -> Element {
    rsx! { p { "arrived=understanding of {topic_id}" } }
}

#[component]
fn WayRoot() -> Element {
    use_hook(|| {
        dioxus::history::provide_history_context(Rc::new(
            dioxus::history::MemoryHistory::with_initial_path("/"),
        ))
    });
    rsx! { Router::<WayRoute> {} }
}

fn settle(dom: &mut VirtualDom) {
    for _ in 0..8 {
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
    }
}

/// Clicks the link to `href` (its registered listener, as the browser would)
/// with the topic's content view at `view`; the view after the click and
/// where the router went.
fn follow(href: &str, view: ContentView) -> (ContentView, String) {
    use dioxus::html::{PlatformEventData, SerializedHtmlEventConverter, SerializedMouseData};
    dioxus::html::set_event_converter(Box::new(SerializedHtmlEventConverter));
    let mut dom = VirtualDom::new(WayRoot);
    crate::test_support::provide_frame_roots(&mut dom);
    let context = dom.in_scope(ScopeId::ROOT, consume_context::<TopicContext>);
    dom.in_runtime(|| {
        let mut shown = context.view;
        shown.set(view);
    });
    let mutations = dom.rebuild_to_vec();
    let element = mutations
        .edits
        .iter()
        .find_map(|edit| match edit {
            dioxus::dioxus_core::Mutation::SetAttribute {
                name: "href",
                value: dioxus::dioxus_core::AttributeValue::Text(value),
                id: element,
                ..
            } if value == href => Some(*element),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{href} is drawn"));
    settle(&mut dom);
    let data = PlatformEventData::new(Box::new(SerializedMouseData::default()));
    dom.runtime()
        .handle_event("click", Event::new(Rc::new(data), true).into_any(), element);
    settle(&mut dom);
    let shown = dom.in_runtime(|| *context.view.peek());
    (shown, dioxus_ssr::render(&dom))
}

#[test]
fn claim_and_material_links_reveal_exploration() {
    let topic = topic();
    let claim = format!(
        "/topics/{topic}/evidence#{}",
        crate::form::record_anchor("claim", &Uuid::from_u128(10))
    );
    let material = format!(
        "/topics/{topic}/evidence#{}",
        crate::form::record_anchor("material", &Uuid::from_u128(30))
    );
    for href in [&claim, &material] {
        // From the official view the evidence area is reached in the
        // exploration view, which shows the record.
        let (view, html) = follow(href, ContentView::Official);
        assert!(html.contains("arrived=evidence"), "{href}: {html}");
        assert_eq!(view, ContentView::Exploration, "{href}");
    }
    // Positive control: the understanding area shows the same in both
    // views, so its link moves without changing the view.
    let (view, html) = follow(
        &format!("/topics/{topic}/understanding"),
        ContentView::Official,
    );
    assert!(html.contains("arrived=understanding"), "{html}");
    assert_eq!(view, ContentView::Official);
}

#[test]
fn every_summary_line_leads_to_its_part_of_the_screen() {
    // Written out line by line: the newest change, the change rows, the
    // current decision state, the reconsiderations, the executions and the
    // participation scope.
    assert_eq!(
        SummaryLine::Changes {
            changes: 2,
            newest: 9
        }
        .target(),
        "#impact-change-v9"
    );
    assert_eq!(SummaryLine::Unverified(1).target(), "#impact-changes");
    assert_eq!(
        SummaryLine::Claims {
            affected: 2,
            review: 1
        }
        .target(),
        "#impact-changes"
    );
    assert_eq!(SummaryLine::HiddenEvidence(1).target(), "#impact-changes");
    assert_eq!(
        SummaryLine::Decision {
            determined: 1,
            undetermined: 1
        }
        .target(),
        "#impact-current"
    );
    assert_eq!(
        SummaryLine::Reconsideration {
            reconsideration: 1,
            official_version: 1
        }
        .target(),
        "#impact-reconsideration"
    );
    assert_eq!(
        SummaryLine::Executions {
            halted: 1,
            needed: 1
        }
        .target(),
        "#impact-executions"
    );
    assert_eq!(
        SummaryLine::Artifacts {
            linked: 1,
            drafts: 1
        }
        .target(),
        "#impact-changes"
    );
    assert_eq!(SummaryLine::People(2).target(), "#impact-changes");
    assert_eq!(SummaryLine::Objections(1).target(), "#impact-scope");
}

#[derive(Clone, PartialEq, Props)]
struct DraftListProps {
    text: Text,
}

/// The generated draft parts of one change row, in `text`'s locale.
#[component]
fn DraftListHarness(props: DraftListProps) -> Element {
    use_context_provider(|| props.text.locale());
    let reached = |part: Option<&str>| ideapot_wire::artifact::ArtifactImpactWire {
        kind: "PRD".into(),
        draft_version: 2,
        official_version: 1,
        generated_topic_version: 3,
        current_topic_version: 4,
        part: part.map(Into::into),
        reconsideration: None,
        cause: "Invariant 1 was revised: version 1 → 2.".into(),
        change_topic_version: Some(4),
    };
    rsx! {
        GeneratedDraftList {
            topic_id: topic(),
            id: "impact-change-v4".to_owned(),
            drafts: vec![reached(Some("Premises and evidence")), reached(None)],
        }
    }
}

/// The generated draft parts of one change row in `text`'s locale (the
/// Korean rendering is `locale_ssr_tests`'s).
pub(crate) fn render_draft_list(text: Text) -> String {
    let mut dom = VirtualDom::new_with_props(DraftListHarness, DraftListProps { text });
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

#[test]
fn generated_draft_lines_come_from_the_catalog() {
    let html = render_draft_list(Text::english());
    assert_in_order(
        &html,
        &[
            "PRD draft v2",
            "<p>Affected part: Premises and evidence</p>",
            "<p>Cause: Invariant 1 was revised: version 1 → 2.</p>",
            "href=\"/topics/00000000-0000-0000-0000-000000000007/artifacts#artifact-draft-2\"",
            "Open the artifact draft</a>",
            "PRD draft v2",
            "<p>Affected part: undetermined</p>",
        ],
    );
    // The link is the in-app link of the frame (its class and address kept).
    assert!(
        html.contains("<a class=\"link-control\" href=\"/topics/00000000-0000-0000-0000-000000000007/artifacts#artifact-draft-2\">"),
        "{html}"
    );
    // Every line but the server's cause and the part's heading is the
    // catalog's (the Korean list: `locale_ssr_tests`).
    for line in [
        en(Msg::AffectedPart {
            part: Some("Premises and evidence".into()),
        }),
        en(Msg::ImpactCause {
            cause: "Invariant 1 was revised: version 1 → 2.".into(),
        }),
        en(Msg::AffectedPart { part: None }),
    ] {
        assert!(html.contains(&format!("<p>{line}</p>")), "{line}: {html}");
    }
    assert!(html.contains(&en(Msg::OpenTheArtifactDraft)), "{html}");
}
