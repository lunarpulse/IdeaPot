//! S-03 AI breadth and depth check: the opener, the optional-areas form and the
//! owner's stored results. A result is a `section`, never an `article`, so it
//! is not counted as a Q&A turn.

use dioxus::prelude::*;
use ideapot_wire::{
    AiSessionWire, AreaImportanceWire, BreadthDepthCheckRequestWire, BreadthDepthCheckWire,
    CheckAreaRequestWire, CheckAreaWire, CoverageLevelWire,
};

const MAX_AREAS: usize = 5;
const MAX_AREA_CHARS: usize = 80;
const OPENER_ID: &str = "breadth-depth-opener";

#[derive(Debug, Clone, PartialEq, Eq)]
struct AreaDraft {
    uid: u32,
    label: String,
    high: bool,
}

/// The first problem a request would be refused for, using the server's rules
/// so a mistake never costs a question. `None` means the draft can be sent.
fn draft_problem(areas: &[AreaDraft]) -> Option<String> {
    let mut seen = std::collections::BTreeSet::new();
    for (index, area) in areas.iter().enumerate() {
        let label = area.label.trim();
        if label.is_empty() {
            return Some(format!("Name area {} or remove it.", index + 1));
        }
        if label.chars().count() > MAX_AREA_CHARS {
            return Some("Keep each area name to 80 characters or fewer.".to_owned());
        }
        if !seen.insert(ideapot_wire::normalize_reuse_question(label)) {
            return Some("Area names must be different.".to_owned());
        }
    }
    None
}

fn draft_request(areas: &[AreaDraft]) -> Vec<CheckAreaRequestWire> {
    areas
        .iter()
        .map(|area| CheckAreaRequestWire {
            label: area.label.trim().to_owned(),
            importance: if area.high {
                AreaImportanceWire::High
            } else {
                AreaImportanceWire::Normal
            },
        })
        .collect()
}

fn coverage_key(level: Option<CoverageLevelWire>) -> &'static str {
    match level {
        Some(CoverageLevelWire::Covered) => "covered",
        Some(CoverageLevelWire::Shallow) => "shallow",
        Some(CoverageLevelWire::Missing) => "missing",
        None => "unassessed",
    }
}

fn coverage_text(level: Option<CoverageLevelWire>) -> &'static str {
    match level {
        Some(CoverageLevelWire::Covered) => "Coverage: Covered in depth",
        Some(CoverageLevelWire::Shallow) => "Coverage: Covered only briefly",
        Some(CoverageLevelWire::Missing) => "Coverage: Missing from the records you can access",
        None => "Coverage: Not assessed by the AI",
    }
}

fn importance_text(area: &CheckAreaWire) -> &'static str {
    match (area.requested, area.importance) {
        (false, _) => "Importance: Normal (default — the AI does not rate importance)",
        (true, AreaImportanceWire::High) => "Importance: High",
        (true, AreaImportanceWire::Normal) => "Importance: Normal",
    }
}

/// The owner's panel for breadth and depth checks: the stored results, then
/// the opener and form. The form is not in the DOM until the opener is used.
#[component]
pub(crate) fn BreadthDepthChecks(
    session: Signal<Option<AiSessionWire>>,
    pending: Signal<bool>,
    onchanged: EventHandler<()>,
    onfollow: EventHandler<String>,
) -> Element {
    let mut session = session;
    let mut pending = pending;
    let mut open = use_signal(|| false);
    let mut areas = use_signal(Vec::<AreaDraft>::new);
    let mut next_uid = use_signal(|| 0_u32);
    let mut problem = use_signal(|| None::<String>);
    let mut running = use_signal(|| false);
    // The same (areas, importance) list keeps one command id until it succeeds,
    // so a retry after a lost response cannot spend a second question.
    let mut retry = use_signal(|| None::<(Vec<(String, bool)>, String)>);
    let mut focus_target = use_signal(|| None::<String>);
    // Runs after the new result renders; the heading does not exist before.
    use_effect(move || {
        let _ = session();
        if let Some(target) = focus_target() {
            crate::workbench::restore_focus(&target);
            focus_target.set(None);
        }
    });
    let current = session();
    let Some(current) = current else {
        return rsx! {};
    };
    let disabled =
        crate::private_facilitator::private_question_input_disabled(Some(&current), pending());
    let busy = running();
    rsx! {
        for (index, check) in current.breadth_depth_checks.iter().enumerate() {
            BreadthDepthResult {
                key: "{check.check_id}",
                number: index + 1,
                check: check.clone(),
                session_id: current.session_id.clone(),
                onadopted: move |updated: AiSessionWire| {
                    // A late answer for another topic's session is dropped.
                    if session.peek().as_ref().map(|s| s.session_id.as_str())
                        != Some(updated.session_id.as_str())
                    {
                        return;
                    }
                    session.set(Some(updated));
                    onchanged.call(());
                },
                onfollow,
            }
        }
        button {
            r#type: "button",
            id: OPENER_ID,
            disabled,
            class: "mt-4 w-fit rounded border border-border-default px-4 py-3 text-ink",
            onclick: move |_| {
                problem.set(None);
                open.set(true);
            },
            "Check breadth and depth"
        }
        if open() {
            form {
                "aria-label": "Breadth and depth check",
                class: "mt-3 flex flex-col gap-3 rounded border border-rule p-4",
                onsubmit: {
                    let session_id = current.session_id.clone();
                    move |event| {
                        event.prevent_default();
                        if pending() || running() {
                            return;
                        }
                        let drafts = areas();
                        if let Some(message) = draft_problem(&drafts) {
                            problem.set(Some(message));
                            return;
                        }
                        let signature: Vec<(String, bool)> = drafts
                            .iter()
                            .map(|area| (area.label.trim().to_owned(), area.high))
                            .collect();
                        let command_id = retry()
                            .filter(|(previous, _)| previous == &signature)
                            .map(|(_, command_id)| command_id)
                            .unwrap_or_else(|| {
                                let command_id = ideapot_kernel::Uuid::now_v7().to_string();
                                retry.set(Some((signature.clone(), command_id.clone())));
                                command_id
                            });
                        pending.set(true);
                        running.set(true);
                        problem.set(None);
                        let session_id = session_id.clone();
                        spawn(async move {
                            let result = crate::routes::check_topic_breadth_depth(
                                BreadthDepthCheckRequestWire {
                                    session_id: session_id.clone(),
                                    command_id,
                                    areas: draft_request(&drafts),
                                },
                            )
                            .await;
                            pending.set(false);
                            running.set(false);
                            // A late answer for another topic's session is dropped.
                            if session.peek().as_ref().map(|s| s.session_id.as_str())
                                != Some(session_id.as_str())
                            {
                                return;
                            }
                            match result {
                                Ok(updated) => {
                                    retry.set(None);
                                    let number = updated.breadth_depth_checks.len();
                                    session.set(Some(updated));
                                    areas.set(Vec::new());
                                    open.set(false);
                                    focus_target
                                        .set(Some(format!("breadth-depth-heading-{number}")));
                                    onchanged.call(());
                                }
                                Err(_) => problem.set(Some(
                                    "The check could not be run. Your areas are kept; try again."
                                        .to_owned(),
                                )),
                            }
                        });
                    }
                },
                p { class: "text-ui text-ink-soft",
                    "The AI checks which areas the records you can access cover, how deeply, and what is missing. Only you see the result, and it uses one question from this session."
                }
                fieldset { class: "flex flex-col gap-3",
                    legend { class: "text-doc-body text-ink", "Areas to weigh (optional)" }
                    AreaFields {
                        areas: areas(),
                        disabled: busy,
                        onlabel: move |(uid, label): (u32, String)| {
                            areas.with_mut(|rows| {
                                if let Some(row) = rows.iter_mut().find(|row| row.uid == uid) {
                                    row.label = label;
                                }
                            });
                            problem.set(None);
                        },
                        onhigh: move |(uid, high): (u32, bool)| {
                            areas.with_mut(|rows| {
                                if let Some(row) = rows.iter_mut().find(|row| row.uid == uid) {
                                    row.high = high;
                                }
                            });
                        },
                        onremove: move |uid: u32| {
                            areas.with_mut(|rows| rows.retain(|row| row.uid != uid));
                            problem.set(None);
                        },
                    }
                    if areas().len() < MAX_AREAS {
                        button {
                            r#type: "button",
                            disabled: busy,
                            class: "w-fit rounded border border-border-default px-4 py-3 text-ink",
                            onclick: move |_| {
                                let uid = next_uid();
                                next_uid.set(uid + 1);
                                areas.with_mut(|rows| {
                                    rows.push(AreaDraft { uid, label: String::new(), high: false })
                                });
                                problem.set(None);
                            },
                            "Add area"
                        }
                    }
                }
                p { class: "text-ui-meta text-ink-faint",
                    "Areas you do not mark count as Normal. The AI does not rate importance."
                }
                if busy {
                    p { role: "status", class: "text-doc-body text-ink-soft", "Checking breadth and depth…" }
                }
                if let Some(message) = problem() {
                    p { role: "alert", class: "text-doc-body text-danger", "{message}" }
                }
                div { class: "flex gap-3",
                    button {
                        r#type: "submit",
                        disabled: busy || disabled,
                        class: "rounded bg-accent-primary px-4 py-3 text-on-accent",
                        "Run check"
                    }
                    button {
                        r#type: "button",
                        disabled: busy,
                        class: "rounded border border-border-default px-4 py-3 text-ink",
                        onclick: move |_| {
                            open.set(false);
                            areas.set(Vec::new());
                            problem.set(None);
                            retry.set(None);
                            crate::workbench::restore_focus(OPENER_ID);
                        },
                        "Cancel"
                    }
                }
            }
        }
    }
}

/// The editable rows: one name input and one importance choice per area.
#[component]
fn AreaFields(
    areas: Vec<AreaDraft>,
    disabled: bool,
    onlabel: EventHandler<(u32, String)>,
    onhigh: EventHandler<(u32, bool)>,
    onremove: EventHandler<u32>,
) -> Element {
    rsx! {
        for (index, area) in areas.iter().enumerate() {
            div { key: "{area.uid}", class: "flex flex-col gap-2 rounded border border-rule p-3",
                label { r#for: "breadth-depth-area-{area.uid}", class: "text-doc-body text-ink", "Area {index + 1}" }
                input {
                    r#type: "text",
                    id: "breadth-depth-area-{area.uid}",
                    value: "{area.label}",
                    disabled,
                    class: "rounded border border-border-default bg-surface-base p-3 text-ink",
                    oninput: {
                        let uid = area.uid;
                        move |event| onlabel.call((uid, event.value()))
                    },
                }
                fieldset { class: "flex gap-4",
                    legend { class: "text-ui text-ink-soft", "Importance of area {index + 1}" }
                    div {
                        input {
                            r#type: "radio",
                            id: "breadth-depth-importance-normal-{area.uid}",
                            name: "breadth-depth-importance-{area.uid}",
                            checked: !area.high,
                            disabled,
                            onchange: {
                                let uid = area.uid;
                                move |_| onhigh.call((uid, false))
                            },
                        }
                        label { r#for: "breadth-depth-importance-normal-{area.uid}", class: "ml-2 text-doc-body text-ink", "Normal" }
                    }
                    div {
                        input {
                            r#type: "radio",
                            id: "breadth-depth-importance-high-{area.uid}",
                            name: "breadth-depth-importance-{area.uid}",
                            checked: area.high,
                            disabled,
                            onchange: {
                                let uid = area.uid;
                                move |_| onhigh.call((uid, true))
                            },
                        }
                        label { r#for: "breadth-depth-importance-high-{area.uid}", class: "ml-2 text-doc-body text-ink", "High" }
                    }
                }
                button {
                    r#type: "button",
                    disabled,
                    class: "w-fit rounded border border-border-default px-4 py-3 text-ink",
                    onclick: {
                        let uid = area.uid;
                        move |_| onremove.call(uid)
                    },
                    "Remove area {index + 1}"
                }
            }
        }
    }
}

/// One stored check. Nothing here is shared, and nothing is anyone's
/// understanding check.
#[component]
pub(crate) fn BreadthDepthResult(
    number: usize,
    check: BreadthDepthCheckWire,
    session_id: String,
    onadopted: EventHandler<AiSessionWire>,
    onfollow: EventHandler<String>,
) -> Element {
    let missing_areas = check
        .areas
        .iter()
        .filter(|area| area.level == Some(CoverageLevelWire::Missing))
        .count();
    let high_missing = check
        .areas
        .iter()
        .filter(|area| {
            area.level == Some(CoverageLevelWire::Missing)
                && area.requested
                && area.importance == AreaImportanceWire::High
        })
        .count();
    let missing_members = check.missing_members.len();
    let scope = try_use_context::<crate::topic_links::AnchorScope>();
    // The related member's reason is on the overview.
    let related_member_href = move |anchor: &str| match &scope {
        Some(scope) => scope.href(anchor),
        None => format!("#{anchor}"),
    };
    rsx! {
        section {
            "aria-labelledby": "breadth-depth-heading-{number}",
            "data-component": "breadth-depth-check",
            class: "mt-4 rounded border border-rule p-4",
            h3 {
                id: "breadth-depth-heading-{number}",
                tabindex: "-1",
                class: "text-ui-meta font-semibold text-ink-soft",
                "Breadth and depth check {number}"
            }
            p { class: "mt-1 text-ui text-ink-soft", "Private to you. Not shared, and not anyone's understanding check." }
            crate::ai_output::SharingAnswer { answer: check.answer.clone(), onfollow }
            h4 { class: "mt-3", "Areas" }
            ul {
                for (index, area) in check.areas.iter().enumerate() {
                    li { key: "{index}", "data-coverage": coverage_key(area.level), class: "mt-2",
                        p { class: "whitespace-pre-wrap", "{area.label}" }
                        p { "{coverage_text(area.level)}" }
                        p { "{importance_text(area)}" }
                        p { if area.requested { "Source: Your area" } else { "Source: Designated by the AI" } }
                        if let Some(note) = &area.note {
                            p { class: "whitespace-pre-wrap", "AI note: {note}" }
                        }
                    }
                }
            }
            p { class: "mt-2", "Missing areas: {missing_areas} ({high_missing} marked High by you)." }
            div { "data-component": "missing-member-perspectives", class: "mt-3 rounded border border-rule p-3",
                if missing_members > 0 {
                    p { span { "aria-hidden": "true", "◐" } " Some related members' perspectives are missing." }
                    p { "Related members whose perspective is not in the records you can access: {missing_members}." }
                    for member in check.missing_members.iter() {
                        a {
                            key: "{member.handle}",
                            class: "mr-3 inline-block underline",
                            href: "{related_member_href(&ideapot_wire::workbench::related_member_anchor(&member.handle, &[]))}",
                            onclick: {
                                let target = ideapot_wire::workbench::related_member_anchor(&member.handle, &[]);
                                let moves_screen = !related_member_href(&target).starts_with('#');
                                move |event: MouseEvent| {
                                    if !event.modifiers().is_empty() {
                                        return;
                                    }
                                    // A link to another screen moves through the frame, not the document.
                                    if moves_screen {
                                        event.prevent_default();
                                    }
                                    onfollow.call(target.clone())
                                }
                            },
                            "View {member.handle}'s participation reason"
                        }
                    }
                } else if check.records_used.related_reasons > 0 {
                    p { "Every related member's perspective appears in the records you can access." }
                } else {
                    p { "No related members are recorded for this topic." }
                }
                p { "This check uses only records you can access. It is not a complete analysis." }
                if check.members_changed {
                    p { "Related members changed since this check. Run a new check for a current view." }
                }
            }
            p { class: "mt-2 text-ui text-ink-soft",
                "Records used — perspective records: {check.records_used.perspective_records}, materials: {check.records_used.materials}, related-member reasons: {check.records_used.related_reasons}."
            }
            crate::key_questions::KeyQuestionProposals {
                number,
                session_id,
                check_id: check.check_id.clone(),
                proposals: check.proposals.clone(),
                onadopted,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ideapot_wire::{
        AiAnswerWire, MissingMemberPerspectiveWire, PartialPerspectiveWire, RecordsUsedWire,
    };

    fn render<P: Clone + 'static>(root: fn(P) -> Element, props: P) -> String {
        let mut vdom = VirtualDom::new_with_props(root, props);
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn area(
        label: &str,
        requested: bool,
        high: bool,
        level: Option<CoverageLevelWire>,
    ) -> CheckAreaWire {
        CheckAreaWire {
            label: label.into(),
            importance: if high {
                AreaImportanceWire::High
            } else {
                AreaImportanceWire::Normal
            },
            requested,
            level,
            note: level.map(|_| "A note".to_owned()),
        }
    }

    fn check(
        missing: Vec<MissingMemberPerspectiveWire>,
        changed: bool,
        reasons: u32,
    ) -> BreadthDepthCheckWire {
        BreadthDepthCheckWire {
            check_id: "check".into(),
            areas: vec![
                area(
                    "Pilot evidence",
                    true,
                    true,
                    Some(CoverageLevelWire::Missing),
                ),
                area("Rollout", true, false, None),
                area(
                    "Operating cost",
                    false,
                    false,
                    Some(CoverageLevelWire::Shallow),
                ),
                area(
                    "Accessibility",
                    false,
                    false,
                    Some(CoverageLevelWire::Covered),
                ),
            ],
            answer: AiAnswerWire {
                evidence: vec!["e".into()],
                hypotheses: vec![],
                unknowns: vec![],
                inaccessible_evidence_count: 0,
                stale: vec![],
                partial_perspective: PartialPerspectiveWire {
                    input_budget: Some(100),
                    missing: vec![],
                },
                follow_up: None,
            },
            missing_members: missing,
            members_changed: changed,
            records_used: RecordsUsedWire {
                perspective_records: 2,
                materials: 1,
                related_reasons: reasons,
            },
            proposals: None,
        }
    }

    #[derive(Clone, PartialEq, Props)]
    struct ResultHarnessProps {
        check: BreadthDepthCheckWire,
    }

    #[component]
    fn ResultHarness(props: ResultHarnessProps) -> Element {
        rsx! { BreadthDepthResult { number: 1, check: props.check, session_id: "session", onadopted: move |_| {}, onfollow: move |_| {} } }
    }

    fn render_result(check: BreadthDepthCheckWire) -> String {
        render(ResultHarness, ResultHarnessProps { check })
    }

    #[test]
    fn result_orders_its_parts_and_uses_a_section_not_an_article() {
        let html = render_result(check(
            vec![MissingMemberPerspectiveWire {
                handle: "consultant".into(),
            }],
            false,
            2,
        ));
        assert!(!html.contains("<article"), "{html}");
        assert!(html.contains("data-component=\"breadth-depth-check\""));
        assert!(html.contains("aria-labelledby=\"breadth-depth-heading-1\""));
        assert!(html.contains("id=\"breadth-depth-heading-1\" tabindex=\"-1\""));
        let positions: Vec<usize> = [
            "Breadth and depth check 1",
            "Private to you. Not shared, and not anyone&#39;s understanding check.",
            "생성된 내용(검증 아님)",
            "<h4",
            "Missing areas: 1 (1 marked High by you).",
            "Some related members&#39; perspectives are missing.",
            "Related members whose perspective is not in the records you can access: 1.",
            "href=\"#related-member-consultant\"",
            "View consultant&#39;s participation reason",
            "This check uses only records you can access. It is not a complete analysis.",
            "Records used — perspective records: 2, materials: 1, related-member reasons: 2.",
        ]
        .iter()
        .map(|text| html.find(text).unwrap_or_else(|| panic!("{text}\n{html}")))
        .collect();
        assert!(
            positions.windows(2).all(|pair| pair[0] < pair[1]),
            "{positions:?}"
        );
        assert!(
            !html.contains("role="),
            "no live region without a user action"
        );
        assert!(!html.contains("Related members changed"));
    }

    #[test]
    fn areas_show_coverage_importance_source_and_unassessed() {
        let html = render_result(check(Vec::new(), false, 2));
        for text in [
            "data-coverage=\"missing\"",
            "data-coverage=\"unassessed\"",
            "data-coverage=\"shallow\"",
            "data-coverage=\"covered\"",
            "Coverage: Missing from the records you can access",
            "Coverage: Not assessed by the AI",
            "Coverage: Covered only briefly",
            "Coverage: Covered in depth",
            "Importance: High",
            "Importance: Normal",
            "Importance: Normal (default — the AI does not rate importance)",
            "Source: Your area",
            "Source: Designated by the AI",
            "AI note: A note",
        ] {
            assert!(html.contains(text), "{text}\n{html}");
        }
        // The unassessed requested area carries no note.
        assert_eq!(html.matches("AI note:").count(), 3);
    }

    #[test]
    fn no_missing_members_distinguishes_everyone_represented_from_no_related_members() {
        let everyone = render_result(check(Vec::new(), false, 2));
        assert!(everyone.contains(
            "Every related member&#39;s perspective appears in the records you can access."
        ));
        assert!(!everyone.contains("href=\"#related-member-"));
        assert!(!everyone.contains("Some related members"));
        let nobody = render_result(check(Vec::new(), false, 0));
        assert!(nobody.contains("No related members are recorded for this topic."));
        assert!(nobody.contains("This check uses only records you can access."));
    }

    #[test]
    fn changed_members_line_appears_only_when_members_changed() {
        let changed = render_result(check(Vec::new(), true, 2));
        assert!(changed.contains(
            "Related members changed since this check. Run a new check for a current view."
        ));
        assert!(!render_result(check(Vec::new(), false, 2)).contains("Related members changed"));
    }

    #[derive(Clone, PartialEq, Props)]
    struct FieldsHarnessProps {
        areas: Vec<AreaDraft>,
    }

    #[component]
    fn FieldsHarness(props: FieldsHarnessProps) -> Element {
        rsx! {
            AreaFields {
                areas: props.areas,
                disabled: false,
                onlabel: move |_| {},
                onhigh: move |_| {},
                onremove: move |_| {},
            }
        }
    }

    #[test]
    fn area_rows_default_to_normal_and_are_numbered() {
        let html = render(
            FieldsHarness,
            FieldsHarnessProps {
                areas: vec![
                    AreaDraft {
                        uid: 4,
                        label: "Cost".into(),
                        high: false,
                    },
                    AreaDraft {
                        uid: 9,
                        label: "Risk".into(),
                        high: true,
                    },
                ],
            },
        );
        for text in [
            "Area 1",
            "Area 2",
            "Importance of area 1",
            "Importance of area 2",
            "Remove area 1",
            "Remove area 2",
        ] {
            assert!(html.contains(text), "{text}\n{html}");
        }
        assert_eq!(html.matches("type=\"radio\"").count(), 4);
        // Exactly one radio per row is checked: Normal for row 1, High for row 2.
        assert_eq!(html.matches("checked").count(), 2, "{html}");
        let first = html.split("Importance of area 2").next().unwrap();
        assert!(first.contains("id=\"breadth-depth-importance-normal-4\""));
        assert!(!html.contains("role="));
    }

    #[derive(Clone, PartialEq, Props)]
    struct PanelProps {
        session: AiSessionWire,
    }

    #[component]
    fn PanelHarness(props: PanelProps) -> Element {
        let session = use_signal(|| Some(props.session.clone()));
        let pending = use_signal(|| false);
        rsx! {
            BreadthDepthChecks {
                session,
                pending,
                onchanged: move |_| {},
                onfollow: move |_| {},
            }
        }
    }

    fn session(checks: Vec<BreadthDepthCheckWire>, remaining: u32) -> AiSessionWire {
        AiSessionWire {
            session_id: "session".into(),
            topic_id: "topic".into(),
            question_limit: 3,
            questions_used: 3 - remaining,
            remaining,
            exhausted: remaining == 0,
            resumed: false,
            turns: vec![],
            insights: vec![],
            summaries: vec![],
            breadth_depth_checks: checks,
            wording_clarifications: vec![],
        }
    }

    #[test]
    fn panel_has_only_the_opener_until_it_is_used() {
        let html = render(
            PanelHarness,
            PanelProps {
                session: session(vec![], 2),
            },
        );
        assert!(html.contains("id=\"breadth-depth-opener\""));
        assert!(html.contains("Check breadth and depth"));
        assert!(!html.contains("<form"), "{html}");
        assert!(!html.contains("role="));
        assert!(!html.contains("<article"));
        assert!(!html.contains("disabled"));
    }

    #[test]
    fn panel_lists_results_in_ledger_order_and_disables_the_opener_when_spent() {
        let html = render(
            PanelHarness,
            PanelProps {
                session: session(vec![check(vec![], false, 1), check(vec![], false, 1)], 0),
            },
        );
        let first = html.find("Breadth and depth check 1").unwrap();
        let second = html.find("Breadth and depth check 2").unwrap();
        assert!(first < second);
        assert!(html.contains("id=\"breadth-depth-opener\""));
        assert!(html.contains("disabled"));
        assert!(!html.contains("<article"));
    }

    fn drafts(labels: &[&str]) -> Vec<AreaDraft> {
        labels
            .iter()
            .enumerate()
            .map(|(uid, label)| AreaDraft {
                uid: uid as u32,
                label: (*label).into(),
                high: false,
            })
            .collect()
    }

    #[test]
    fn client_validation_matches_the_server_rules_and_names_the_first_problem() {
        assert_eq!(draft_problem(&[]), None);
        assert_eq!(
            draft_problem(&drafts(&["Cost", "  "])),
            Some("Name area 2 or remove it.".into())
        );
        assert_eq!(
            draft_problem(&drafts(&["Cost", " cost. "])),
            Some("Area names must be different.".into())
        );
        let long = "x".repeat(81);
        assert_eq!(
            draft_problem(&drafts(&[&long])),
            Some("Keep each area name to 80 characters or fewer.".into())
        );
        assert_eq!(draft_problem(&drafts(&[&"x".repeat(80)])), None);
    }

    #[test]
    fn request_trims_names_and_maps_importance() {
        let mut rows = drafts(&[" Cost ", "Risk"]);
        rows[1].high = true;
        assert_eq!(
            draft_request(&rows),
            vec![
                CheckAreaRequestWire {
                    label: "Cost".into(),
                    importance: AreaImportanceWire::Normal
                },
                CheckAreaRequestWire {
                    label: "Risk".into(),
                    importance: AreaImportanceWire::High
                },
            ]
        );
    }
}
