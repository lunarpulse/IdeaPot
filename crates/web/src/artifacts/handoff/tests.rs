use super::*;

use crate::handoff_area::{ItemChoices, PreviewResult, PreviewResultProps};
use crate::handoff_forms::*;
use crate::i18n::Msg;
use crate::test_support::has_uuid;

fn topic() -> Uuid {
    Uuid::from_u128(7)
}

fn official(version: u64) -> HandoffItemWire {
    HandoffItemWire::OfficialRecord {
        official_version: version,
    }
}

fn prd(version: u64) -> HandoffItemWire {
    HandoffItemWire::ArtifactDraft {
        artifact_kind: BundleArtifactKindV1::Prd,
        version,
    }
}

fn concept(number: u64, meanings: &[(u64, u64)]) -> HandoffItemWire {
    HandoffItemWire::Concept {
        concept: number,
        meanings: meanings
            .iter()
            .map(|&(meaning, version)| HandoffMeaningWire { meaning, version })
            .collect(),
    }
}

fn relation(number: u64, version: u64) -> HandoffItemWire {
    HandoffItemWire::Relation {
        relation: number,
        version,
    }
}

fn candidate(item: HandoffItemWire, title: &str, lineage: &str) -> HandoffCandidateWire {
    HandoffCandidateWire {
        item,
        title: title.into(),
        lineage: lineage.into(),
        note: None,
    }
}

fn candidates() -> Vec<HandoffCandidateWire> {
    vec![
        candidate(
            official(2),
            "Official record v2",
            "Lineage: 2 premise claims, 1 evidence materials, 1 open points",
        ),
        HandoffCandidateWire {
            note: Some("Review needed".into()),
            ..candidate(
                prd(1),
                "PRD draft v1",
                "Lineage: official record v2, 4 recorded inputs",
            )
        },
        candidate(
            concept(1, &[(1, 1)]),
            "Concept 1: Pilot",
            "Lineage: 1 sources every member can see",
        ),
        candidate(
            concept(2, &[(2, 1), (3, 2)]),
            "Concept 2: Archive",
            "Lineage: 0 sources every member can see",
        ),
        candidate(
            relation(1, 1),
            "Relation 1: Concept 1 meaning 1 depends on Concept 2 meaning 2",
            "Lineage: concepts 1 and 2",
        ),
    ]
}

/// Every candidate selected and confirmed through the boxes.
fn all_confirmed(list: &[HandoffCandidateWire]) -> Picks {
    list.iter().fold(Picks::new(), |picks, candidate| {
        let picks = toggled(&picks, &candidate.item, Toggle::Select, true);
        toggled(&picks, &candidate.item, Toggle::Confirm, true)
    })
}

fn selection(item: HandoffItemWire, confirmed: bool) -> HandoffSelectionWire {
    HandoffSelectionWire { item, confirmed }
}

// ── Fixed wording ──────────────────────────────────────────────────────────

#[test]
fn fixed_wording_is_the_plans() {
    // The screen's sentences are the catalog's (and name no surface).
    let en = crate::i18n::Text::english();
    for (message, english) in [
        (Msg::PrepareHandoff, "Prepare an external handoff"),
        (Msg::BackToDrafts, "Back to the artifact drafts"),
        (Msg::HandoffHeading, "External handoff"),
        (Msg::HandoffScope, "Choose what an external agent receives for its planning, implementation or review. Only items you select and confirm are included. Being visible to topic members never makes anything shareable outside."),
        (Msg::HandoffBoundary, "A handoff grants no permission to write to or execute anything in this product. Copies given outside cannot be recalled."),
        (Msg::HandoffPreviewOnly, "Preview only. Nothing is exported, sent or recorded."),
        (Msg::ChooseFormName, "Choose the handoff"),
        (Msg::TargetLabel, "External target"),
        (Msg::TargetHelp, "Who will receive the bundle, for example an implementation agent."),
        (Msg::HandoffPurposeLabel, "Purpose"),
        (Msg::ItemsLabel, "Items"),
        (Msg::ItemConfirm, "Allow external sharing of this item and the lineage listed with it"),
        (Msg::NoCandidates, "No items can be handed off yet."),
        (Msg::PreviewSubmit, "Preview bundle"),
        (Msg::IncludedHeading, "Included"),
        (Msg::ExcludedHeading, "Excluded and why"),
        (Msg::BundleJsonHeading, "Bundle JSON (schema version 1)"),
        (Msg::NothingIncluded, "Nothing would be included. See the reasons below."),
        (Msg::PreviewStale, "The topic changed after this preview. Preview again before relying on it."),
        (Msg::HandoffLoading, "Loading handoff…"),
        (Msg::HandoffLoadFailed, "The handoff could not be loaded."),
        (Msg::PreviewConflict, "Not previewed: the topic changed while preparing the preview. Preview again."),
        (Msg::PreviewFailed, "Not previewed: the preview could not be completed. Preview again."),
    ] {
        assert_eq!(en.get(message), english);
    }
    // The server's refusals of the choice are the codes of its three fields.
    use ideapot_wire::{MessageCodeWire as C, RefusalFieldWire as F};
    for code in [
        C::Required {
            field: F::HandoffTarget,
        },
        C::OneLine {
            field: F::HandoffTarget,
        },
        C::TooLong {
            field: F::HandoffTarget,
            limit: 200,
        },
        C::Required {
            field: F::HandoffPurpose,
        },
        C::ControlCharacters {
            field: F::HandoffPurpose,
        },
        C::TooLong {
            field: F::HandoffPurpose,
            limit: 2000,
        },
        C::Required {
            field: F::HandoffItems,
        },
        C::TooManyHandoffItems,
        C::DuplicateHandoffItem,
        C::HandoffSelectionChanged,
        C::HandoffTooLarge,
    ] {
        assert!(preview_refusal(code), "{code:?}");
    }
    for code in [
        C::Required {
            field: F::DeliveryDate,
        },
        C::ConfirmDelivery,
        C::HandoffBundleChanged,
        C::AlreadyDelivered,
        C::NotFound,
    ] {
        assert!(!preview_refusal(code), "{code:?}");
    }
    assert_eq!(
        HANDOFF_KINDS,
        &[
            ChangeKind::Topic,
            ChangeKind::Agreement,
            ChangeKind::Claim,
            ChangeKind::Material,
            ChangeKind::Share,
            ChangeKind::ClientRelay,
            ChangeKind::Artifact,
            ChangeKind::Concept,
        ]
    );
}

#[test]
fn the_route_is_under_the_topic() {
    assert_eq!(
        crate::Route::Handoff {
            topic_id: topic().to_string()
        }
        .to_string(),
        format!("/topics/{}/handoff", topic())
    );
}

// ── Pre-check ──────────────────────────────────────────────────────────────

#[test]
fn target_is_one_line_checked_before_trimming() {
    assert_eq!(check_target(""), Err(Msg::HandoffTargetRequired));
    assert_eq!(check_target("   "), Err(Msg::HandoffTargetRequired));
    assert_eq!(check_target("agent\nnext"), Err(Msg::HandoffTargetOneLine));
    assert_eq!(check_target("agent\t"), Err(Msg::HandoffTargetOneLine));
    // A trailing line break is a control character in what was typed, even
    // though trimming would remove it.
    assert_eq!(check_target("agent\n"), Err(Msg::HandoffTargetOneLine));
    assert_eq!(
        check_target(&"a".repeat(201)),
        Err(Msg::HandoffTargetTooLong)
    );
    assert_eq!(check_target(&format!("  {}  ", "é".repeat(200))), Ok(()));
    assert_eq!(check_target("Implementation agent"), Ok(()));
}

#[test]
fn purpose_keeps_line_breaks_and_counts_characters() {
    assert_eq!(check_purpose(" \n "), Err(Msg::HandoffPurposeRequired));
    assert_eq!(check_purpose("Plan\nthe pilot"), Ok(()));
    assert_eq!(
        check_purpose("Plan\r\nthe pilot"),
        Err(Msg::HandoffPurposeControl)
    );
    assert_eq!(check_purpose("Plan\u{7}"), Err(Msg::HandoffPurposeControl));
    assert_eq!(check_purpose(&"ü".repeat(2000)), Ok(()));
    assert_eq!(
        check_purpose(&"ü".repeat(2001)),
        Err(Msg::HandoffPurposeTooLong)
    );
}

#[test]
fn items_are_one_to_thirty_two_each_once() {
    assert_eq!(check_items(&[]), Err(Msg::HandoffNoItems));
    let many: Vec<_> = (1..=33)
        .map(|n| selection(concept(n, &[(n, 1)]), true))
        .collect();
    assert_eq!(check_items(&many), Err(Msg::HandoffTooManyItems));
    assert_eq!(check_items(&many[..32]), Ok(()));
    assert_eq!(
        check_items(&[
            selection(concept(1, &[(1, 1)]), true),
            selection(concept(1, &[(1, 2)]), false),
        ]),
        Err(Msg::HandoffDuplicateItem)
    );
    assert_eq!(
        check_items(&[selection(official(1), true), selection(official(2), true)]),
        Err(Msg::HandoffDuplicateItem)
    );
    assert_eq!(
        check_items(&[selection(prd(1), true), selection(prd(2), true)]),
        Err(Msg::HandoffDuplicateItem),
        "a draft is keyed by its kind, as the server keys it"
    );
}

#[test]
fn the_request_carries_the_text_as_typed_and_the_topic_only() {
    let items = vec![selection(official(2), true)];
    let request = preview_request(
        topic(),
        " agent ".into(),
        "plan\n".into(),
        items.clone(),
        None,
    );
    assert_eq!(
        request,
        HandoffPreviewRequestWire {
            topic_id: topic(),
            target: " agent ".into(),
            purpose: "plan\n".into(),
            items,
            redelivers: None,
        }
    );
}

// ── Selection ──────────────────────────────────────────────────────────────

#[test]
fn selections_follow_candidate_order_and_skip_unselected() {
    let list = candidates();
    let picks = all_confirmed(&list);
    let picks = toggled(&picks, &list[3].item, Toggle::Confirm, false);
    let picks = toggled(&picks, &list[1].item, Toggle::Select, false);
    assert_eq!(
        selections(&picks, &list),
        vec![
            selection(official(2), true),
            selection(concept(1, &[(1, 1)]), true),
            selection(concept(2, &[(2, 1), (3, 2)]), false),
            selection(relation(1, 1), true),
        ]
    );
}

#[test]
fn a_box_left_unchecked_on_both_sides_forgets_the_item() {
    let list = candidates();
    let picks = toggled(&Picks::new(), &list[0].item, Toggle::Confirm, true);
    assert!(
        selections(&picks, &list).is_empty(),
        "confirming alone selects nothing"
    );
    let picks = toggled(&picks, &list[0].item, Toggle::Confirm, false);
    assert!(picks.is_empty());
}

#[test]
fn a_refresh_drops_gone_items_and_keeps_moved_ones_chosen_but_unconfirmed() {
    let list = candidates();
    let picks = all_confirmed(&list);
    let mut next = list.clone();
    next[0].item = official(3);
    next[4].item = relation(1, 2);
    next.remove(1);
    let reconciled = reconcile(&picks, &next);
    assert_eq!(
        selections(&reconciled, &next),
        vec![
            // Moved on: still chosen as it was, never confirmed for the
            // member, so the server's definite row shows.
            selection(official(2), false),
            selection(concept(1, &[(1, 1)]), true),
            selection(concept(2, &[(2, 1), (3, 2)]), true),
            selection(relation(1, 1), false),
        ]
    );
    // An item that is gone from the candidates is dropped.
    assert!(reconciled.keys().all(|key| next
        .iter()
        .any(|candidate| item_key(&candidate.item) == *key)));
}

#[test]
fn a_moved_concept_keeps_its_chosen_meanings_but_not_its_confirmation() {
    let list = candidates();
    let picks = all_confirmed(&list);
    let mut next = list.clone();
    next[2].item = concept(1, &[(1, 2)]);
    let reconciled = reconcile(&picks, &next);
    let sent = selections(&reconciled, &next);
    // Never re-based silently, never confirmed for the member.
    assert_eq!(sent[2], selection(concept(1, &[(1, 1)]), false));
    // An unchanged item keeps its confirmation.
    assert_eq!(sent[0], selection(official(2), true));
    // Confirming again takes the current meanings.
    let confirmed = toggled(&reconciled, &next[2].item, Toggle::Confirm, true);
    assert_eq!(
        selections(&confirmed, &next)[2],
        selection(concept(1, &[(1, 2)]), true)
    );
}

#[test]
fn reselecting_a_moved_concept_takes_the_current_meanings_unconfirmed() {
    let list = candidates();
    let picks = all_confirmed(&list);
    let mut next = list.clone();
    next[2].item = concept(1, &[(1, 2)]);
    let reconciled = reconcile(&picks, &next);
    let unselected = toggled(&reconciled, &next[2].item, Toggle::Select, false);
    assert!(!unselected.contains_key(&ItemKey::Concept(1)));
    let reselected = toggled(&unselected, &next[2].item, Toggle::Select, true);
    assert_eq!(
        selections(&reselected, &next)[2],
        selection(concept(1, &[(1, 2)]), false)
    );
}

#[test]
fn an_unchanged_read_keeps_the_selection() {
    let list = candidates();
    let picks = all_confirmed(&list);
    assert_eq!(reconcile(&picks, &list), picks);
    assert!(reconcile(&picks, &[]).is_empty());
}

// ── Failures ───────────────────────────────────────────────────────────────

#[test]
fn preview_failures_are_told_by_their_codes() {
    use ideapot_wire::{MessageCodeWire as C, RefusalFieldWire as F};
    assert_eq!(
        preview_failure(&crate::test_support::coded(C::NotFound)),
        PreviewFailure::Lost
    );
    assert_eq!(
        preview_failure(&crate::test_support::coded(C::ContextChanged)),
        PreviewFailure::Conflict
    );
    // The server's refusals of the choice, each on its own field.
    for (code, field) in [
        (
            C::Required {
                field: F::HandoffTarget,
            },
            HandoffField::Target,
        ),
        (
            C::OneLine {
                field: F::HandoffTarget,
            },
            HandoffField::Target,
        ),
        (
            C::TooLong {
                field: F::HandoffTarget,
                limit: 200,
            },
            HandoffField::Target,
        ),
        (
            C::Required {
                field: F::HandoffPurpose,
            },
            HandoffField::Purpose,
        ),
        (
            C::ControlCharacters {
                field: F::HandoffPurpose,
            },
            HandoffField::Purpose,
        ),
        (
            C::TooLong {
                field: F::HandoffPurpose,
                limit: 2000,
            },
            HandoffField::Purpose,
        ),
        (
            C::Required {
                field: F::HandoffItems,
            },
            HandoffField::Items,
        ),
        (C::TooManyHandoffItems, HandoffField::Items),
        (C::DuplicateHandoffItem, HandoffField::Items),
        (C::HandoffSelectionChanged, HandoffField::Items),
        (C::HandoffTooLarge, HandoffField::Items),
    ] {
        assert_eq!(
            preview_failure(&crate::test_support::coded(code)),
            PreviewFailure::Refused {
                field,
                refusal: crate::test_support::refusal(code)
            },
            "{code:?}"
        );
    }
    // A re-delivery refusal names an export number the catalog words.
    let redelivery = C::RedeliveredAs { export: 1, by: 2 };
    assert_eq!(
        preview_failure(&crate::test_support::coded(redelivery)),
        PreviewFailure::Redelivery(crate::test_support::refusal(redelivery))
    );
    for other in [
        crate::test_support::coded(C::Unavailable),
        // Another form's refusal is no refusal of the choice.
        crate::test_support::coded(C::Required {
            field: F::DeliveryDate,
        }),
        // A bare message is never read as a refusal.
        ServerFnError::new("not found"),
        ServerFnError::new("request failed"),
    ] {
        assert_eq!(preview_failure(&other), PreviewFailure::Failed, "{other:?}");
    }
    assert_eq!(
        preview_failure(&ServerFnError::Request(
            dioxus::fullstack::RequestError::Request("offline".into())
        )),
        PreviewFailure::Failed
    );
}

// ── Rendering ──────────────────────────────────────────────────────────────

#[component]
fn ChoicesHarness(candidates: Vec<HandoffCandidateWire>, picks: Picks) -> Element {
    rsx! { ItemChoices { candidates, picks, ontoggle: move |_| {} } }
}

fn render_choices(candidates: Vec<HandoffCandidateWire>, picks: Picks) -> String {
    let mut dom =
        VirtualDom::new_with_props(ChoicesHarness, ChoicesHarnessProps { candidates, picks });
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

fn render_result(preview: HandoffPreviewWire, stale: bool) -> String {
    let request = preview_request(
        topic(),
        "Implementation agent".into(),
        "Plan the pilot".into(),
        Vec::new(),
        None,
    );
    let mut dom = VirtualDom::new_with_props(
        PreviewResult,
        PreviewResultProps {
            preview,
            request,
            stale,
        },
    );
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

/// Every `id="…"` of a rendered fragment.
fn ids(html: &str) -> Vec<String> {
    html.split(" id=\"")
        .skip(1)
        .filter_map(|rest| rest.split_once('"').map(|(id, _)| id.to_owned()))
        .collect()
}

#[test]
fn candidates_render_with_public_handle_ids_and_described_confirmations() {
    let list = candidates();
    let picks = toggled(&Picks::new(), &list[3].item, Toggle::Select, true);
    let html = render_choices(list, picks);
    assert_eq!(
        ids(&html),
        [
            "handoff-items",
            "handoff-item-official-2",
            "handoff-select-official-2",
            "handoff-item-official-2-title",
            "handoff-item-official-2-lineage",
            "handoff-confirm-official-2",
            "handoff-item-prd-1",
            "handoff-select-prd-1",
            "handoff-item-prd-1-title",
            "handoff-item-prd-1-lineage",
            "handoff-item-prd-1-note",
            "handoff-confirm-prd-1",
            "handoff-item-concept-1",
            "handoff-select-concept-1",
            "handoff-item-concept-1-title",
            "handoff-item-concept-1-lineage",
            "handoff-confirm-concept-1",
            "handoff-item-concept-2",
            "handoff-select-concept-2",
            "handoff-item-concept-2-title",
            "handoff-item-concept-2-lineage",
            "handoff-confirm-concept-2",
            "handoff-item-relation-1",
            "handoff-select-relation-1",
            "handoff-item-relation-1-title",
            "handoff-item-relation-1-lineage",
            "handoff-confirm-relation-1",
        ]
    );
    assert!(
        html.contains("aria-describedby=\"handoff-item-prd-1-title handoff-item-prd-1-lineage handoff-item-prd-1-note\""),
        "{html}"
    );
    assert!(
        html.contains(
            "aria-describedby=\"handoff-item-relation-1-title handoff-item-relation-1-lineage\""
        ),
        "{html}"
    );
    assert!(
        html.contains("aria-labelledby=\"handoff-item-concept-2-title\""),
        "{html}"
    );
    for text in [
        "Official record v2",
        "Lineage: official record v2, 4 recorded inputs",
        "Review needed",
        "Relation 1: Concept 1 meaning 1 depends on Concept 2 meaning 2",
        CONFIRM,
    ] {
        assert!(html.contains(text), "{text} in {html}");
    }
    assert!(!has_uuid(&html), "{html}");
}

#[test]
fn the_confirm_box_is_disabled_until_the_item_is_selected_and_unselecting_withdraws_it() {
    let list = candidates();
    let none = render_choices(list.clone(), Picks::new());
    assert!(none.contains("id=\"handoff-confirm-official-2\""));
    let confirm_tags = |html: &str| -> Vec<String> {
        html.split("<input")
            .filter(|tag| tag.contains("id=\"handoff-confirm-"))
            .map(|tag| tag.split('>').next().unwrap_or_default().to_owned())
            .collect()
    };
    assert!(confirm_tags(&none)
        .iter()
        .all(|tag| tag.contains("disabled")));
    let picked = toggled(&Picks::new(), &list[0].item, Toggle::Select, true);
    let tags = confirm_tags(&render_choices(list.clone(), picked.clone()));
    assert!(!tags[0].contains("disabled"), "{}", tags[0]);
    assert!(tags[1..].iter().all(|tag| tag.contains("disabled")));
    let confirmed = toggled(&picked, &list[0].item, Toggle::Confirm, true);
    let unselected = toggled(&confirmed, &list[0].item, Toggle::Select, false);
    assert!(unselected.is_empty(), "nothing stays confirmed unselected");
}

#[test]
fn no_candidates_render_no_list() {
    assert!(!render_choices(Vec::new(), Picks::new()).contains("handoff-items"));
}

fn preview(included: &[&str], excluded: &[(&str, &str)], bundle: bool) -> HandoffPreviewWire {
    HandoffPreviewWire {
        schema_version: 1,
        topic_version: 9,
        read_at_micros: 1,
        included: included
            .iter()
            .map(|title| HandoffIncludedWire {
                title: (*title).into(),
            })
            .collect(),
        excluded: excluded
            .iter()
            .map(|(title, reason)| HandoffExcludedWire {
                title: (*title).into(),
                reason: (*reason).into(),
            })
            .collect(),
        bundle_json: bundle.then(|| "{\n  schema_version: 1\n}".into()),
        bundle_sha256: bundle.then(|| "ab".repeat(32)),
        // The server's rule: every chosen item included and a bundle built.
        exportable: bundle && excluded.is_empty(),
        redelivery: None,
    }
}

const NOT_CONFIRMED: &str = "Not included: external sharing was not confirmed for this item.";
/// The screen's sentences as `fixed_wording_is_the_plans` pins them.
const CONFIRM: &str = "Allow external sharing of this item and the lineage listed with it";
const STALE: &str = "The topic changed after this preview. Preview again before relying on it.";
const NOTHING_INCLUDED: &str = "Nothing would be included. See the reasons below.";
const BUNDLE_JSON: &str = "Bundle JSON (schema version 1)";

#[test]
fn a_result_shows_included_excluded_and_the_bundle_in_order() {
    let html = render_result(
        preview(
            &["Official record v2", "Concept 1: Pilot"],
            &[("Concept 2: Archive", NOT_CONFIRMED)],
            true,
        ),
        false,
    );
    let sha = format!("Bundle SHA-256: {}", "ab".repeat(32));
    let order: [&str; 12] = [
        "id=\"handoff-result\"",
        "Context version: Topic v9",
        ">Included</h3>",
        "<li>Official record v2</li>",
        "<li>Concept 1: Pilot</li>",
        ">Excluded and why</h3>",
        "Concept 2: Archive",
        NOT_CONFIRMED,
        sha.as_str(),
        ">Bundle JSON (schema version 1)</h3>",
        "<pre id=\"handoff-bundle-json\"",
        "schema_version: 1",
    ];
    let mut from = 0;
    for part in order {
        let found = html[from..]
            .find(part)
            .unwrap_or_else(|| panic!("{part} after {from} in {html}"));
        from += found + part.len();
    }
    assert!(!html.contains(STALE), "{html}");
    assert!(!html.contains(NOTHING_INCLUDED), "{html}");
    // The title and its reason are one row with a separator between them.
    assert!(
        html.contains(&format!(
            "<span class=\"type-label\">Concept 2: Archive</span> — <span>{NOT_CONFIRMED}</span>"
        )),
        "{html}"
    );
}

#[test]
fn nothing_included_has_no_bundle() {
    let html = render_result(
        preview(
            &[],
            &[(
                "PRD draft v1",
                "Not included: also select and confirm the official record it is based on.",
            )],
            false,
        ),
        false,
    );
    assert!(html.contains(NOTHING_INCLUDED), "{html}");
    assert!(!html.contains("handoff-bundle-json"), "{html}");
    assert!(!html.contains("Bundle SHA-256"), "{html}");
    assert!(!html.contains(BUNDLE_JSON), "{html}");
}

#[test]
fn a_stale_result_keeps_its_bundle_under_the_banner() {
    let html = render_result(preview(&["Official record v2"], &[], true), true);
    assert!(
        html.contains(&format!(
            "<p id=\"handoff-stale\" role=\"status\">{STALE}</p>"
        )),
        "{html}"
    );
    assert!(html.contains("handoff-bundle-json"), "{html}");
}
