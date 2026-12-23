// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::*;
use crate::artifacts::tests::{
    artifacts, asks, assert_in_order, draft, draft_of, official, superseded, topic, DISSENT,
    PREMISES,
};
use crate::form::tests::fixtures;
use crate::form::{FormModel, FormSlot, Submission};
use crate::i18n::Text;
use crate::test_support::FrameReads;
use crate::topic_frame::{FrameLatch, PanelSnapshot, ReadTriggers};
use ideapot_wire::agreement::TopicAgreementWire;
use ideapot_wire::MessageCodeWire;
use std::future::Future;
use std::pin::Pin;

fn en(msg: Msg) -> String {
    Text::english().get(msg).into_owned()
}

fn lost() -> ServerFnError {
    ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()))
}

fn conflict() -> ServerFnError {
    crate::test_support::coded(ideapot_wire::MessageCodeWire::ContextChanged)
}

fn sent<F, R>(submission: Submission<F, R>) -> R {
    match submission {
        Submission::Send(request) => *request,
        _ => panic!("nothing sent"),
    }
}

fn found<F: Copy + Ord>(issues: Issues<F>) -> Vec<(F, Msg)> {
    issues
        .into_vec()
        .into_iter()
        .map(|issue| (issue.field, issue.message))
        .collect()
}

fn receipt(kind: &str, version: u64) -> ArtifactReceipt {
    ArtifactReceipt {
        kind: kind.into(),
        version,
    }
}

fn settle(dom: &mut VirtualDom) {
    for _ in 0..8 {
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
    }
}

async fn settled(dom: &mut VirtualDom) -> String {
    // Drives the read's task; `wait_for_work` alone never returns once
    // nothing is left to do.
    for _ in 0..12 {
        tokio::select! {
            biased;
            () = dom.wait_for_work() => {}
            () = tokio::task::yield_now() => {}
        }
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
    }
    dioxus_ssr::render(dom)
}

fn html(dom: &mut VirtualDom) -> String {
    settle(dom);
    dioxus_ssr::render(dom)
}

/// The text from `start` up to and including the next `end`.
fn between<'a>(html: &'a str, start: &str, end: &str) -> &'a str {
    let at = html
        .find(start)
        .unwrap_or_else(|| panic!("{start} missing in {html}"));
    let rest = &html[at..];
    &rest[..rest.find(end).map_or(rest.len(), |to| to + end.len())]
}

/// The form region `{base}-form` in `html`, up to its close button.
fn region<'a>(html: &'a str, base: &str) -> &'a str {
    between(
        html,
        &format!("id=\"{base}-form\""),
        &format!("id=\"{base}-close\""),
    )
}

/// The newest draft of a kind the current input asks something of.
fn asking(label: &str, version: u64) -> ArtifactDraftWire {
    let mut newest = draft_of(label, version, DraftStandingWire::ReviewNeeded);
    newest.pending = Some(asks(&[(DISSENT, "A new objection")], false));
    newest
}

// ── The rules ──────────────────────────────────────────────────────────────

#[test]
fn the_request_declares_exactly_the_versions_that_were_read_and_only_the_five_kinds_are_valid() {
    let data = artifacts(Some(official()), vec![draft(1, DraftStandingWire::Current)]);
    let source = Source::of(&data);
    assert_eq!(
        source,
        Source {
            topic_version: 6,
            official_version: 1,
            generated_version: 1,
        }
    );
    let mut model = FormModel::<GenerateSpec>::default();
    model.pin(&source);
    model.edit("prd".into());
    let built = sent(model.submit(topic()));
    assert_eq!(built.topic_id, topic());
    assert_ne!(built.command_id, Uuid::nil());
    assert_eq!(
        (
            built.kind.as_str(),
            built.topic_version,
            built.official_version,
            built.generated_version
        ),
        ("prd", 6, 1, 1)
    );
    // The request is the wire contract's exact key set.
    let json = serde_json::to_string(&built).expect("serializes");
    for key in [
        "command_id",
        "generated_version",
        "kind",
        "official_version",
        "topic_id",
        "topic_version",
    ] {
        assert!(json.contains(&format!("\"{key}\":")), "{key}: {json}");
    }
    assert_eq!(json.matches("\":").count(), 6, "{json}");
    assert_eq!(
        Source::of(&artifacts(None, vec![])),
        Source {
            topic_version: 6,
            official_version: 0,
            generated_version: 0,
        }
    );
    for (value, _) in ARTIFACT_KINDS {
        let chosen = GenerateDraft {
            source,
            kind: value.to_owned(),
        };
        assert!(GenerateSpec::validate(&chosen).is_empty(), "{value}");
        assert_eq!(GenerateSpec::request(topic(), &chosen).kind, value);
    }
    assert_eq!(
        kind_options(),
        [
            ("prd".to_owned(), "PRD".to_owned()),
            ("ux".to_owned(), "UX".to_owned()),
            ("architecture".to_owned(), "Architecture".to_owned()),
            ("epic".to_owned(), "Epic".to_owned()),
            ("story".to_owned(), "Story".to_owned()),
        ]
    );
    for other in ["", "PRD", "UX", "prd ", "design", "ux,prd"] {
        let typed = GenerateDraft {
            source,
            kind: other.to_owned(),
        };
        assert_eq!(
            found(GenerateSpec::validate(&typed)),
            vec![(GenerateField::Kind, Msg::ChooseDraftKind)],
            "{other:?}"
        );
    }
}

#[test]
fn a_generation_requires_an_explicit_kind() {
    let source = Source::of(&artifacts(Some(official()), vec![]));
    // An untouched generation has no kind: nothing is chosen in advance.
    assert_eq!(GenerateSpec::initial(&source).kind, "");
    assert_eq!(
        found(GenerateSpec::validate(&GenerateSpec::initial(&source))),
        vec![(GenerateField::Kind, Msg::ChooseDraftKind)]
    );
    // Submitting it reports the one problem on the kind, focuses it and
    // sends nothing.
    let mut model = FormModel::<GenerateSpec>::default();
    model.pin(&source);
    assert_eq!(
        model.submit(topic()),
        Submission::Invalid(GenerateField::Kind)
    );
    assert_eq!(model.status, Some(FormStatus::Invalid(1)));
    assert_eq!(model.retry.request, None);
    assert_eq!(
        GenerateSpec::field_id(GenerateField::Kind, GENERATE_BASE),
        "artifact-generate-kind"
    );
    assert_eq!(en(Msg::ChooseDraftKind), "Choose the draft kind.");
    // A chosen kind clears the problem and is sent.
    model.edit("ux".into());
    assert!(model.issues.is_empty());
    assert_eq!(sent(model.submit(topic())).kind, "ux");
}

#[test]
fn the_fixed_labels_are_exact() {
    let said =
        |form, kind: &str, version| en(artifact_outcome(form, Some(&receipt(kind, version))));
    assert_eq!(
        said(ArtifactFormKind::Generate, "PRD", 3),
        "PRD draft v3 generated."
    );
    assert_eq!(
        said(ArtifactFormKind::Generate, "UX", 1),
        "UX draft v1 generated."
    );
    assert_eq!(
        said(ArtifactFormKind::Generate, "Architecture", 2),
        "Architecture draft v2 generated."
    );
    assert_eq!(
        said(ArtifactFormKind::Generate, "Epic", 2),
        "Epic draft v2 generated."
    );
    assert_eq!(
        said(ArtifactFormKind::Generate, "Story", 4),
        "Story draft v4 generated."
    );
    assert_eq!(
        said(ArtifactFormKind::Update, "UX", 2),
        "UX draft v2 created by the update."
    );
    assert_eq!(
        said(ArtifactFormKind::Mark, "Story", 1),
        "Story draft v1 marked as an official artifact."
    );
    assert_eq!(
        en(Msg::NoOfficialReason),
        "Official content is required before generating an artifact draft."
    );
    assert_eq!(en(Msg::GenerateOpen), "Generate a draft");
    assert_eq!(en(Msg::GenerateFormName), "Generate an artifact draft");
    assert_eq!(en(Msg::GenerateSubmit), "Generate draft");
    assert_eq!(en(Msg::UpdateOpen), "Update the affected parts");
    assert_eq!(en(Msg::UpdateFormName), "Update affected parts");
    assert_eq!(
        en(Msg::MarkOpen),
        "Mark this version as an official artifact"
    );
    assert_eq!(en(Msg::MarkFormName), "Mark as official artifact");
    assert_eq!(
        en(Msg::MarkNotRelated),
        "Only related members can mark an artifact version as official."
    );
    // The receipt names the request's kind by its label, whatever the
    // request text.
    assert_eq!(label_of("architecture"), "Architecture");
    assert_eq!(label_of("design"), "");
}

#[test]
fn failures_map_to_the_forms_status_line_in_the_servers_wording() {
    let source = Source::of(&artifacts(Some(official()), vec![]));
    let status = |error: ServerFnError| {
        let mut model = FormModel::<GenerateSpec>::default();
        model.pin(&source);
        model.edit("prd".into());
        let _ = sent(model.submit(topic()));
        let generation = model.generation;
        let _ = model.settle(generation, Err(error));
        model.status
    };
    // A lost answer is an unknown outcome, said in the form.
    assert_eq!(status(lost()), Some(FormStatus::Unknown));
    // A conflict is the shared conflict sentence.
    assert_eq!(status(conflict()), Some(FormStatus::Conflict));
    // The server's own kind-specific refusal is passed on as its code.
    let needs_official = MessageCodeWire::DraftNeedsOfficial {
        kind: ideapot_wire::DraftKindWire::Ux,
    };
    assert_eq!(
        status(crate::test_support::coded(needs_official)),
        Some(FormStatus::Rejected(crate::test_support::refusal(
            needs_official
        )))
    );
    assert_eq!(
        status(crate::test_support::coded(MessageCodeWire::NotFound)),
        Some(FormStatus::Rejected(crate::test_support::refusal(
            MessageCodeWire::NotFound
        )))
    );
}

#[test]
fn update_and_mark_requests_declare_exactly_the_versions_read_and_the_reviewed_draft() {
    let data = artifacts(Some(official()), vec![draft(3, DraftStandingWire::Current)]);
    let ux = draft_of("UX", 3, DraftStandingWire::Current);
    let update = UpdateSpec::request(topic(), &Reviewed::of(&data, &ux));
    assert_eq!(
        update,
        UpdateArtifactWire {
            command_id: Uuid::nil(),
            topic_id: topic(),
            kind: "ux".into(),
            base_version: 3,
            topic_version: 6,
            official_version: 1,
            generated_version: 1,
        }
    );
    let story = draft_of("Story", 3, DraftStandingWire::Current);
    let mark = MarkSpec::request(
        topic(),
        &MarkDraft {
            confirmed: true,
            ..MarkDraft::of(&data, &story)
        },
    );
    assert_eq!(
        mark,
        MarkArtifactWire {
            command_id: Uuid::nil(),
            topic_id: topic(),
            kind: "story".into(),
            version: 3,
            topic_version: 6,
            official_version: 1,
            generated_version: 1,
        }
    );
    // Each request is the wire contract's exact key set: no part, cause or
    // text is sent; the server judges them on its own snapshot.
    for (json, named) in [
        (
            serde_json::to_string(&update).expect("serializes"),
            "base_version",
        ),
        (serde_json::to_string(&mark).expect("serializes"), "version"),
    ] {
        for key in [
            "command_id",
            "generated_version",
            "kind",
            named,
            "official_version",
            "topic_id",
            "topic_version",
        ] {
            assert!(json.contains(&format!("\"{key}\":")), "{key}: {json}");
        }
        assert_eq!(json.matches("\":").count(), 7, "{json}");
    }
    // The newest draft of each kind is the one of it that is not superseded:
    // a newer draft of another kind supersedes none.
    let listed = artifacts(
        Some(official()),
        vec![
            draft_of("UX", 2, DraftStandingWire::Current),
            draft(2, DraftStandingWire::Current),
            ArtifactDraftWire {
                superseded: true,
                ..draft_of("UX", 1, DraftStandingWire::Current)
            },
            superseded(1),
        ],
    );
    assert_eq!(
        newest_drafts(&listed)
            .iter()
            .map(|draft| (draft.kind.as_str(), draft.version))
            .collect::<Vec<_>>(),
        [("UX", 2), ("PRD", 2)]
    );
    assert_eq!(
        newest_drafts(&listed)
            .iter()
            .map(|draft| value_of(&draft.kind))
            .collect::<Vec<_>>(),
        ["ux", "prd"]
    );
    let none = artifacts(Some(official()), vec![superseded(1)]);
    assert!(newest_drafts(&none).is_empty());
    assert!(newest_drafts(&artifacts(Some(official()), vec![])).is_empty());
    // A label no choice names is never aimed at another kind.
    let odd = artifacts(
        Some(official()),
        vec![draft_of("Task", 1, DraftStandingWire::Current)],
    );
    assert!(newest_drafts(&odd).is_empty());
    assert_eq!(value_of(&odd.drafts[0].kind), "");
    // Each kind keeps its forms under its own key, by its label or its text.
    for (place, (value, label)) in ARTIFACT_KINDS.iter().enumerate() {
        assert_eq!(kind_key(value), number_key(place as u64));
        assert_eq!(kind_key(label), kind_key(value));
        assert_eq!(label_of_key(kind_key(label)), Some(*label));
    }
    assert_eq!(label_of_key(kind_key("Task")), None);
}

#[test]
fn the_mark_needs_the_confirmation_of_the_exact_version_on_screen() {
    let data = artifacts(Some(official()), vec![draft(2, DraftStandingWire::Current)]);
    let prd = MarkDraft::of(&data, &data.drafts[0]);
    assert_eq!(
        found(MarkSpec::validate(&prd)),
        vec![(MarkField::Confirm, Msg::MarkConfirmMissing)]
    );
    assert!(MarkSpec::validate(&MarkDraft {
        confirmed: true,
        ..prd.clone()
    })
    .is_empty());
    assert_eq!(
        en(Msg::MarkConfirmLabel {
            kind: "PRD".into(),
            version: 2
        }),
        "I reviewed PRD draft v2 as shown and mark this exact version"
    );
    assert_eq!(
        en(Msg::MarkConfirmLabel {
            kind: "Architecture".into(),
            version: 1
        }),
        "I reviewed Architecture draft v1 as shown and mark this exact version"
    );
    assert_eq!(
        en(Msg::MarkSubmit {
            kind: "PRD".into(),
            version: 2
        }),
        "Mark PRD draft v2 as an official artifact"
    );
    assert_eq!(
        en(Msg::MarkSubmit {
            kind: "Story".into(),
            version: 2
        }),
        "Mark Story draft v2 as an official artifact"
    );
    assert_eq!(
        en(Msg::UpdateSubmit {
            kind: "PRD".into(),
            version: 2
        }),
        "Update PRD draft v2"
    );
    assert_eq!(
        en(Msg::UpdateSubmit {
            kind: "Epic".into(),
            version: 3
        }),
        "Update Epic draft v3"
    );
    assert_eq!(
        en(Msg::MarkConfirmMissing),
        "Confirm that you reviewed this exact version before marking it."
    );
}

#[test]
fn a_mark_requires_the_confirmation_of_that_exact_version() {
    let first = artifacts(Some(official()), vec![draft(2, DraftStandingWire::Current)]);
    let ctx = MarkDraft::of(&first, &first.drafts[0]);
    let mut model = FormModel::<MarkSpec>::default();
    model.pin(&ctx);
    // Unconfirmed: the one problem on the confirmation, nothing sent.
    assert_eq!(
        model.submit(topic()),
        Submission::Invalid(MarkField::Confirm)
    );
    assert_eq!(model.status, Some(FormStatus::Invalid(1)));
    assert_eq!(model.retry.request, None);
    // A newer newest draft read since does not move the confirmation: it is
    // of the version the first touch pinned.
    model.edit(true);
    let mut later = artifacts(
        Some(official()),
        vec![draft(3, DraftStandingWire::Current), superseded(2)],
    );
    later.topic_version = 8;
    let now = MarkDraft::of(&later, &later.drafts[0]);
    assert_eq!(model.shown(&now).version, 2);
    model.pin(&now);
    let request = sent(model.submit(topic()));
    assert_eq!((request.kind.as_str(), request.version), ("prd", 2));
    assert_eq!(request.topic_version, 6);
    // Drawn with its problem, the confirmation itself is invalid and
    // described by it.
    let html = render(
        MarkViewHarness,
        MarkViewHarnessProps {
            issues: vec![Issue {
                field: MarkField::Confirm,
                message: Msg::MarkConfirmMissing,
            }],
            status: Some(FormStatus::Invalid(1)),
        },
    );
    assert!(
        linked(
            &html,
            "artifact-mark-prd-confirm",
            "Confirm that you reviewed this exact version before marking it."
        ),
        "{html}"
    );
    assert!(html.contains("type=\"checkbox\""), "{html}");
}

#[test]
fn an_update_is_pinned_to_the_draft_and_parts_it_was_reviewed_against() {
    let mut first = draft(1, DraftStandingWire::ReviewNeeded);
    first.pending = Some(asks(&[(DISSENT, "Objection 1 was raised.")], false));
    let data = artifacts(Some(official()), vec![first.clone()]);
    let (mut dom, probe) = panel_dom(data.clone(), None);
    let forms = frame_of(&dom, probe).artifact_forms;
    let slot = dom.in_runtime(|| forms.update.slot(kind_key("PRD")));
    let request = dom.in_runtime(|| {
        let mut model = slot.model;
        let mut model = model.write();
        model.pin(&Reviewed::of(&data, &first));
        sent(model.submit(topic()))
    });
    assert_eq!(request.base_version, 1);
    // A later read: the update created v2, which nothing is asked of.
    let mut next = artifacts(
        Some(official()),
        vec![
            draft(2, DraftStandingWire::Current),
            ArtifactDraftWire {
                superseded: true,
                ..first.clone()
            },
        ],
    );
    next.topic_version = 8;
    apply_read(&mut dom, probe, next.clone(), false);
    dom.in_runtime(|| {
        let model = slot.model.peek();
        let now = Reviewed::of(&next, &next.drafts[0]);
        let shown = model.shown(&now);
        assert_eq!(
            (shown.label.as_str(), shown.version),
            ("PRD", 1),
            "the pin holds"
        );
        assert_eq!(shown.parts, first.pending.clone().expect("asked").parts);
        assert_eq!(shown.source.topic_version, 6);
        assert_eq!(UpdateSpec::request(topic(), &shown).base_version, 1);
    });
    let html = html(&mut dom);
    let update = region(&html, "artifact-update-prd");
    assert_in_order(
        update,
        &[
            "Your request is for PRD draft v1 as you reviewed it.",
            "Affected part: Open dissent and unresolved points",
            "Cause: Objection 1 was raised.",
            // Still in flight: the submit says it is working.
            "Updating…",
        ],
    );
}

// ── The forms in their places ──────────────────────────────────────────────

#[derive(Clone, Copy)]
struct Probe {
    shown: Signal<bool>,
    frame: Signal<Option<crate::topic_frame::TopicFrameState>>,
}

/// The artifacts screen (while [`Probe::shown`]) inside a frame whose
/// artifacts read is `data` and whose agreement read is `agreement`.
#[component]
fn PanelHarness(data: ArtifactsWire, agreement: Option<TopicAgreementWire>) -> Element {
    let probe = use_context::<Probe>();
    let frame = crate::test_support::provide_frame_artifacts(
        &fixtures::topic_data(vec![]),
        FrameReads {
            artifacts: Some(data),
            agreement,
            ..FrameReads::default()
        },
    );
    use_hook(|| {
        let mut handed = probe.frame;
        handed.set(Some(frame.clone()));
    });
    rsx! {
        if (probe.shown)() {
            crate::artifact_panel::ArtifactsArea { topic_id: topic().to_string() }
        }
    }
}

/// The artifacts screen of `data`, and the element of the generation's form.
fn panel_dom_with_form(
    data: ArtifactsWire,
    agreement: Option<TopicAgreementWire>,
) -> (VirtualDom, Probe, Option<dioxus::dioxus_core::ElementId>) {
    let mut dom = VirtualDom::new_with_props(PanelHarness, PanelHarnessProps { data, agreement });
    crate::test_support::provide_frame_roots(&mut dom);
    let probe = dom.in_scope(ScopeId::ROOT, || Probe {
        shown: Signal::new(true),
        frame: Signal::new(None),
    });
    dom.provide_root_context(probe);
    let mutations = dom.rebuild_to_vec();
    let form = mutations.edits.iter().find_map(|edit| match edit {
        dioxus::dioxus_core::Mutation::SetAttribute {
            name: "id",
            value: dioxus::dioxus_core::AttributeValue::Text(value),
            id,
            ..
        } if value == "artifact-generate-form-element" => Some(*id),
        _ => None,
    });
    settle(&mut dom);
    (dom, probe, form)
}

fn panel_dom(data: ArtifactsWire, agreement: Option<TopicAgreementWire>) -> (VirtualDom, Probe) {
    let (dom, probe, _) = panel_dom_with_form(data, agreement);
    (dom, probe)
}

fn frame_of(dom: &VirtualDom, probe: Probe) -> crate::topic_frame::TopicFrameState {
    dom.in_runtime(|| probe.frame.peek().clone())
        .expect("the frame")
}

/// The frame's artifacts read now says `data` (a live update applied; with
/// `reload`, an explicit read again).
fn apply_read(dom: &mut VirtualDom, probe: Probe, data: ArtifactsWire, reload: bool) {
    let frame = frame_of(dom, probe);
    dom.in_runtime(|| {
        let mut state = frame.artifacts.state;
        let generation = state
            .peek()
            .last
            .as_ref()
            .map_or(0, |snapshot| snapshot.reload);
        state.write().last = Some(Rc::new(PanelSnapshot {
            data: Rc::new(data),
            cursor: "c9".into(),
            minimum: None,
            reload: generation + u64::from(reload),
        }));
    });
    settle(dom);
}

fn render_panel(data: ArtifactsWire) -> String {
    let (mut dom, _) = panel_dom(data, None);
    html(&mut dom)
}

/// Pins `ctx` in `slot`'s model, applies `edits` and submits it, then loses
/// the answer: the request whose outcome is unknown.
fn lose<S: FormSpec>(
    dom: &mut VirtualDom,
    slot: FormSlot<S>,
    ctx: &S::Ctx,
    edits: Vec<S::Edit>,
) -> S::Request {
    let request = dom.in_runtime(|| {
        let mut model = slot.model;
        let mut model = model.write();
        model.pin(ctx);
        for edit in edits {
            model.edit(edit);
        }
        let request = sent(model.submit(topic()));
        let generation = model.generation;
        let _ = model.settle(generation, Err(lost()));
        assert!(model.retry.unknown);
        request
    });
    settle(dom);
    request
}

#[test]
fn without_official_content_the_reason_shows_and_generation_is_disabled() {
    let html = render_panel(artifacts(None, vec![]));
    assert_in_order(
        &html,
        &[
            "id=\"artifact-generate-toggle\"",
            "aria-disabled=\"true\"",
            "aria-describedby=\"artifact-generate-toggle-reason\"",
            "Generate a draft",
            "<p id=\"artifact-generate-toggle-reason\" class=\"action-reason\">Official content is required before generating an artifact draft.</p>",
            "<h3 id=\"artifact-official-heading\"",
            "No official content yet",
            "Official content is required before generating an artifact draft.",
            ">Open the official content</a>",
            "No artifact drafts yet",
        ],
    );
    // The form stays closed: it opens on demand only.
    assert!(
        between(&html, "id=\"artifact-generate-form\"", ">").contains("hidden"),
        "{html}"
    );
    assert!(!html.contains("<details open"), "{html}");
    assert!(!html.contains("<article"), "{html}");
    // With official content the primary action is not blocked.
    let html = render_panel(artifacts(Some(official()), vec![]));
    assert!(!html.contains("artifact-generate-toggle-reason"), "{html}");
}

#[test]
fn official_content_and_drafts_show_under_separate_labels_with_their_lineage() {
    let html = render_panel(artifacts(
        Some(official()),
        vec![
            draft(2, DraftStandingWire::Current),
            draft(1, DraftStandingWire::ReviewNeeded),
        ],
    ));
    assert_in_order(
        &html,
        &[
            "id=\"artifact-generate-toggle\"",
            "<form id=\"artifact-generate-form-element\"",
            "Official decision content",
            "Official wording",
            "Archive folders monthly.\nKeep the pilot.",
            "Official conditions",
            "Only for the pilot team",
            "Official uncertainty",
            "None stated",
            "href=\"/topic/00000000-0000-0000-0000-000000000007#official-content-heading\"",
            "<h3 id=\"artifact-drafts-heading\"",
            "<ol id=\"artifact-drafts\"",
            "PRD draft v2",
            "Draft — not official content",
            "Based on official decision content: Official version 1",
            "Draft text (generated, not the official wording)",
            "# PRD draft\n\nBody 2",
            "Lineage",
            "Official decision",
            "Agreed to the official wording · v2 · owner",
            "Premises and evidence",
            "Premise claim · Conditional assumption · v1",
            "Evidence · Verified fact · v3",
            "Unconfirmed",
            "Partial perspectives omitted · Partial perspectives omitted: objection (2)",
            "PRD draft v1",
            "Review needed — sources changed since generation.",
            "not the current decision",
        ],
    );
    assert!(!html.contains("No artifact drafts yet"), "{html}");
    assert!(!html.contains("<article"), "{html}");
    // A current draft carries no standing line; the review-needed one does.
    assert_eq!(
        html.matches("data-record-kind=\"draft_standing\"").count(),
        1
    );
    assert!(html.contains("data-draft-standing=\"current\""), "{html}");
    assert!(
        html.contains("data-draft-standing=\"review_needed\""),
        "{html}"
    );
}

#[test]
fn the_generation_form_offers_exactly_the_five_kinds_and_no_default_choice() {
    let html = render_panel(artifacts(Some(official()), vec![]));
    let form = region(&html, GENERATE_BASE);
    assert_in_order(
        form,
        &[
            "aria-label=\"Generate an artifact draft\"",
            "novalidate",
            "Draft kind",
            "Choose explicitly</option>",
            "<option value=\"prd\">PRD</option>",
            "<option value=\"ux\">UX</option>",
            "<option value=\"architecture\">Architecture</option>",
            "<option value=\"epic\">Epic</option>",
            "<option value=\"story\">Story</option>",
            en(Msg::GenerateHelp).as_str(),
            "Generate draft",
        ],
    );
    assert_eq!(form.matches("<option").count(), 6, "{form}");
    // Only the empty choice is selected: no kind is chosen implicitly.
    assert_eq!(form.matches("selected").count(), 1, "{form}");
    assert!(
        between(form, "<option", "</option>").contains("selected"),
        "{form}"
    );
    assert!(en(Msg::ArtifactsScope).starts_with("PRD, UX, Architecture, Epic and Story drafts"));
}

#[test]
fn status_badges_are_independent_facts_beside_the_mark_boundary() {
    let mut newest = draft(3, DraftStandingWire::ReviewNeeded);
    newest.status = ArtifactStatusWire::OfficialMarked;
    newest.mark = Some(ArtifactMarkWire {
        marked_by: "observer".into(),
        marked_topic_version: 8,
    });
    newest.pending = Some(asks(&[(DISSENT, "A new objection")], true));
    let mut marked_before = superseded(2);
    marked_before.status = ArtifactStatusWire::OfficialMarked;
    marked_before.mark = Some(ArtifactMarkWire {
        marked_by: "a former member".into(),
        marked_topic_version: 7,
    });
    let plain = superseded(1);
    let label = |draft: &ArtifactDraftWire| {
        crate::artifact_panel::badges(draft)
            .into_iter()
            .map(|(_, text)| en(text))
            .collect::<Vec<_>>()
    };
    const STATUS_DRAFT: &str = "Artifact status: Draft";
    const STATUS_MARKED: &str = "Artifact status: Official-marked artifact";
    const STATUS_SUPERSEDED: &str = "Artifact status: Superseded";
    const REVIEW_BADGE: &str = "Review needed";
    const UNDETERMINED_BADGE: &str = "Affected part: undetermined";
    assert_eq!(
        label(&newest),
        [STATUS_MARKED, REVIEW_BADGE, UNDETERMINED_BADGE]
    );
    assert_eq!(label(&marked_before), [STATUS_MARKED, STATUS_SUPERSEDED]);
    assert_eq!(label(&plain), [STATUS_DRAFT, STATUS_SUPERSEDED]);
    assert_eq!(label(&draft(1, DraftStandingWire::Current)), [STATUS_DRAFT]);
    // Input that asks for an update needs review even when the recorded
    // sources are unchanged.
    let mut asked = draft(1, DraftStandingWire::Current);
    asked.pending = Some(asks(&[(DISSENT, "A new objection")], false));
    assert_eq!(label(&asked), [STATUS_DRAFT, REVIEW_BADGE]);
    assert_eq!(en(Msg::AffectedPart { part: None }), UNDETERMINED_BADGE);
    assert_eq!(
        en(Msg::MarkBoundary),
        "Official-marked artifact is a member's artifact label, not an official decision, agreement, or fact verification."
    );
    assert_eq!(
        en(crate::artifact_panel::mark_text(
            newest.mark.as_ref().expect("marked")
        )),
        "Marked as an official artifact by observer at Topic v8."
    );

    let html = render_panel(artifacts(
        Some(official()),
        vec![newest, marked_before, plain],
    ));
    // The boundary sits beside every draft's status.
    assert_eq!(
        html.matches("data-record-kind=\"mark_boundary\"").count(),
        3
    );
    assert_in_order(
        &html,
        &[
            "<li id=\"artifact-draft-3\"",
            "PRD draft v3",
            "<ul id=\"artifact-draft-3-status\"",
            "data-badge=\"official_marked\"",
            "Artifact status: Official-marked artifact",
            "data-badge=\"review_needed\"",
            "Review needed</li>",
            "data-badge=\"undetermined\"",
            "Affected part: undetermined</li>",
            "artifact label, not an official decision, agreement, or fact verification.",
            "Marked as an official artifact by observer at Topic v8.",
            "Draft — not official content",
            "the artifact status above is recorded separately.",
            "Review needed — sources changed since generation.",
            "<section id=\"artifact-draft-3-pending\"",
            &en(Msg::PendingUndetermined),
            "Affected part: Open dissent and unresolved points",
            "Cause: A new objection",
            "PRD draft v2",
            "Artifact status: Official-marked artifact",
            "Artifact status: Superseded",
            "Marked as an official artifact by a former member at Topic v7.",
            "PRD draft v1",
            "Artifact status: Draft",
            "Artifact status: Superseded",
        ],
    );
    // Only the newest draft says what the current input asks of it.
    assert_eq!(html.matches("data-record-kind=\"pending_part\"").count(), 1);
    assert!(!html.contains("artifact-draft-2-pending"), "{html}");
    // A marked newest draft offers no mark; its update stays.
    assert!(!html.contains("artifact-mark-prd-toggle"), "{html}");
    assert!(html.contains("id=\"artifact-update-prd-toggle\""), "{html}");
}

#[test]
fn the_newest_draft_offers_closed_update_and_mark_forms_that_name_its_exact_version() {
    let mut newest = draft(2, DraftStandingWire::ReviewNeeded);
    newest.pending = Some(asks(&[(DISSENT, "A new objection")], false));
    let html = render_panel(artifacts(Some(official()), vec![newest, superseded(1)]));
    let record = between(
        &html,
        "<li id=\"artifact-draft-2\"",
        "<li id=\"artifact-draft-1\"",
    );
    assert_in_order(
        record,
        &[
            "id=\"artifact-update-prd-toggle\"",
            "aria-expanded=\"false\"",
            "Update the affected parts",
            "id=\"artifact-update-prd-form\"",
            "aria-label=\"Update affected parts\"",
            "Your request is for PRD draft v2 as you reviewed it.",
            "Affected part: Open dissent and unresolved points",
            "Cause: A new objection",
            en(Msg::UpdateHelp).as_str(),
            "Update PRD draft v2",
            "id=\"artifact-mark-prd-toggle\"",
            "aria-expanded=\"false\"",
            "Mark this version as an official artifact",
            "id=\"artifact-mark-prd-form\"",
            "aria-label=\"Mark as official artifact\"",
            "Confirm review",
            "type=\"checkbox\"",
            "I reviewed PRD draft v2 as shown and mark this exact version",
            en(Msg::MarkHelp).as_str(),
            "Mark PRD draft v2 as an official artifact",
        ],
    );
    // Both open on demand; the superseded draft has neither.
    assert!(
        between(&html, "id=\"artifact-update-prd-form\"", ">").contains("hidden"),
        "{html}"
    );
    assert!(
        between(&html, "id=\"artifact-mark-prd-form\"", ">").contains("hidden"),
        "{html}"
    );
    assert_eq!(html.matches("id=\"artifact-update-prd-toggle\"").count(), 1);
    assert_eq!(html.matches("id=\"artifact-mark-prd-toggle\"").count(), 1);
    // A newest draft nothing asks of has no update form; one whose text
    // cannot be shown has no mark form.
    let html = render_panel(artifacts(
        Some(official()),
        vec![draft(1, DraftStandingWire::Current)],
    ));
    assert!(!html.contains("artifact-update-prd-toggle"), "{html}");
    assert!(html.contains("id=\"artifact-mark-prd-toggle\""), "{html}");
    let html = render_panel(artifacts(
        Some(official()),
        vec![draft(1, DraftStandingWire::SourceUnavailable)],
    ));
    assert!(!html.contains("artifact-mark-prd-toggle"), "{html}");
    assert!(!html.contains("artifact-update-prd-toggle"), "{html}");
    // An undetermined scope still offers both forms: the server refuses
    // them in its own wording.
    let mut undetermined = draft(1, DraftStandingWire::ReviewNeeded);
    undetermined.pending = Some(asks(&[], true));
    let html = render_panel(artifacts(Some(official()), vec![undetermined]));
    assert!(html.contains("id=\"artifact-update-prd-toggle\""), "{html}");
    assert!(html.contains(&en(Msg::PendingUndetermined)), "{html}");
    assert!(!html.contains("artifact-draft-1-pending-parts"), "{html}");
}

#[test]
fn a_topic_without_a_draft_says_so_instead_of_naming_a_newest_draft() {
    let html = render_panel(artifacts(Some(official()), vec![]));
    assert!(html.contains("No artifact drafts yet"), "{html}");
    assert!(html.contains("id=\"artifact-drafts-none\""), "{html}");
    for absent in ["artifact-update-", "artifact-mark-", "artifact-kept-forms"] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    // The generation is there all the same.
    assert!(html.contains("id=\"artifact-generate-toggle\""), "{html}");
}

#[test]
fn drafts_of_the_same_number_have_their_own_kind_ids_labels_and_status() {
    let mut marked_ux = draft_of("UX", 2, DraftStandingWire::Current);
    marked_ux.status = ArtifactStatusWire::OfficialMarked;
    marked_ux.mark = Some(ArtifactMarkWire {
        marked_by: "observer".into(),
        marked_topic_version: 8,
    });
    let html = render_panel(artifacts(
        Some(official()),
        vec![
            draft_of("Story", 1, DraftStandingWire::Current),
            marked_ux,
            draft(2, DraftStandingWire::Current),
            draft_of("Architecture", 1, DraftStandingWire::Current),
            ArtifactDraftWire {
                superseded: true,
                ..draft_of("UX", 1, DraftStandingWire::Current)
            },
            superseded(1),
        ],
    ));
    // The PRD keeps its earlier anchors; every other kind has its own.
    for id in [
        "artifact-draft-1",
        "artifact-draft-2",
        "artifact-draft-story-1",
        "artifact-draft-ux-1",
        "artifact-draft-ux-2",
        "artifact-draft-architecture-1",
    ] {
        assert_eq!(
            html.matches(&format!("<li id=\"{id}\"")).count(),
            1,
            "{id}: {html}"
        );
        assert_eq!(
            html.matches(&format!("<ul id=\"{id}-status\"")).count(),
            1,
            "{id}: {html}"
        );
    }
    assert_eq!(html.matches("data-draft-kind=").count(), 6);
    assert_in_order(
        &html,
        &[
            "<ol id=\"artifact-drafts\"",
            "Story draft v1",
            "UX draft v2",
            "Marked as an official artifact by observer at Topic v8.",
            "PRD draft v2",
            "Architecture draft v1",
            "UX draft v1",
            "PRD draft v1",
        ],
    );
    // The mark is UX v2's alone: PRD v2 of the same number is unmarked.
    assert_eq!(html.matches("data-record-kind=\"draft_mark\"").count(), 1);
    assert!(html.contains("id=\"artifact-draft-ux-2-mark\""), "{html}");
    assert!(!html.contains("id=\"artifact-draft-2-mark\""), "{html}");
    // Each newest draft is its own, and a superseded one is only its kind's.
    assert_eq!(html.matches("data-badge=\"superseded\"").count(), 2);
    assert_eq!(html.matches("data-draft-standing=\"current\"").count(), 6);
    // Each unmarked newest draft has its own mark form, named by its kind
    // and number, in its own record.
    for (record, label) in [
        ("artifact-draft-story-1", "Story draft v1"),
        ("artifact-draft-2", "PRD draft v2"),
        ("artifact-draft-architecture-1", "Architecture draft v1"),
    ] {
        let at = html
            .find(&format!("<li id=\"{record}\""))
            .expect("the record");
        let rest = &html[at..];
        assert!(
            rest.contains(&format!(
                "I reviewed {label} as shown and mark this exact version"
            )),
            "{label}: {html}"
        );
        assert!(
            rest.contains(&format!("Mark {label} as an official artifact")),
            "{label}: {html}"
        );
    }
    assert_eq!(
        html.matches("aria-label=\"Mark as official artifact\"")
            .count(),
        3
    );
    assert!(
        !html.contains("I reviewed UX draft"),
        "a marked version is not offered: {html}"
    );
    // The same number of two kinds does not share a control.
    for id in [
        "artifact-mark-prd-confirm",
        "artifact-mark-story-confirm",
        "artifact-mark-architecture-confirm",
    ] {
        assert_eq!(html.matches(&format!("id=\"{id}\"")).count(), 1, "{id}");
    }
}

#[test]
fn each_kind_with_something_to_update_has_its_own_update_form() {
    let html = render_panel(artifacts(
        Some(official()),
        vec![
            asking("UX", 2),
            draft_of("Epic", 1, DraftStandingWire::Current),
            asking("PRD", 2),
            ArtifactDraftWire {
                superseded: true,
                ..draft_of("UX", 1, DraftStandingWire::Current)
            },
            superseded(1),
        ],
    ));
    assert_eq!(
        html.matches("aria-label=\"Update affected parts\"").count(),
        2
    );
    assert_in_order(
        &html,
        &[
            "<li id=\"artifact-draft-ux-2\"",
            "id=\"artifact-update-ux-form\"",
            "Update UX draft v2",
            "<li id=\"artifact-draft-2\"",
            "id=\"artifact-update-prd-form\"",
            "Update PRD draft v2",
        ],
    );
    assert!(!html.contains("Update Epic draft"), "{html}");
    assert!(!html.contains("artifact-update-epic"), "{html}");
    assert!(!html.contains("Update UX draft v1"), "{html}");
    assert!(!html.contains("Update PRD draft v1"), "{html}");
    // What each kind's current input asks stays with its own draft.
    assert_eq!(
        html.matches("id=\"artifact-draft-ux-2-pending\"").count(),
        1
    );
    assert_eq!(html.matches("id=\"artifact-draft-2-pending\"").count(), 1);
    assert!(!html.contains("id=\"artifact-draft-epic-1-pending\""));
}

#[test]
fn a_confirmation_of_one_kind_never_confirms_the_same_number_of_another() {
    let data = artifacts(
        Some(official()),
        vec![
            draft_of("UX", 2, DraftStandingWire::Current),
            draft(2, DraftStandingWire::Current),
        ],
    );
    let (mut dom, probe) = panel_dom(data.clone(), None);
    let forms = frame_of(&dom, probe).artifact_forms;
    let prd = dom.in_runtime(|| forms.mark.slot(kind_key("PRD")));
    dom.in_runtime(|| {
        let mut model = prd.model;
        model.write().pin(&MarkDraft::of(&data, &data.drafts[1]));
        model.write().edit(true);
    });
    let html = html(&mut dom);
    let checked = |id: &str| between(&html, &format!("id=\"{id}\""), ">").contains("checked");
    assert!(checked("artifact-mark-prd-confirm"), "{html}");
    assert!(!checked("artifact-mark-ux-confirm"), "{html}");
    dom.in_runtime(|| {
        assert!(MarkSpec::validate(&prd.model.peek().draft).is_empty());
        let ux = forms.mark.slot(kind_key("UX"));
        assert_ne!(ux.model, prd.model);
        assert!(!MarkSpec::validate(
            &ux.model
                .peek()
                .shown(&MarkDraft::of(&data, &data.drafts[0]))
        )
        .is_empty());
    });
}

#[test]
fn a_mark_is_blocked_for_a_member_who_is_not_related() {
    use crate::member_states::tests::{agreement, member};
    let data = artifacts(Some(official()), vec![asking("PRD", 1)]);
    let reason = "Only related members can mark an artifact version as official.";
    // Not related: the opener says why beside it and does not open.
    let (mut dom, probe) = panel_dom(data.clone(), Some(agreement(vec![member("owner", false)])));
    let page = html(&mut dom);
    let opener = between(&page, "id=\"artifact-mark-prd-toggle\"", ">");
    assert!(opener.contains("aria-disabled=\"true\""), "{page}");
    assert!(
        opener.contains("aria-describedby=\"artifact-mark-prd-toggle-reason\""),
        "{page}"
    );
    assert!(
        page.contains(&format!(
            "<p id=\"artifact-mark-prd-toggle-reason\" class=\"action-reason\">{reason}</p>"
        )),
        "{page}"
    );
    assert!(opener.contains("aria-expanded=\"false\""), "{page}");
    assert!(
        between(&page, "id=\"artifact-mark-prd-form\"", ">").contains("hidden"),
        "{page}"
    );
    let forms = frame_of(&dom, probe).artifact_forms;
    dom.in_runtime(|| {
        let slot = forms.mark.slot(kind_key("PRD"));
        assert_eq!(slot.model.peek().retry.request, None, "nothing sent");
    });
    // The update and the generation are not blocked.
    assert!(
        !between(&page, "id=\"artifact-update-prd-toggle\"", ">").contains("aria-disabled"),
        "{page}"
    );
    assert!(!page.contains("artifact-generate-toggle-reason"), "{page}");
    // A related member, and a frame whose agreement read has not answered
    // (the server judges), are not blocked.
    for read in [Some(agreement(vec![member("owner", true)])), None] {
        let (mut dom, _) = panel_dom(data.clone(), read.clone());
        let page = html(&mut dom);
        assert!(
            !between(&page, "id=\"artifact-mark-prd-toggle\"", ">").contains("aria-disabled"),
            "{read:?}: {page}"
        );
        assert!(!page.contains("artifact-mark-prd-toggle-reason"), "{page}");
    }
}

#[test]
fn an_unconfirmed_mark_stays_offered_after_the_read_shows_it_marked() {
    let data = artifacts(Some(official()), vec![draft(2, DraftStandingWire::Current)]);
    let (mut dom, probe) = panel_dom(data.clone(), None);
    let forms = frame_of(&dom, probe).artifact_forms;
    let slot = dom.in_runtime(|| forms.mark.slot(kind_key("PRD")));
    dom.in_runtime(|| {
        let mut open = slot.on_demand;
        open.write().opened();
    });
    let request = lose(
        &mut dom,
        slot,
        &MarkDraft::of(&data, &data.drafts[0]),
        vec![true],
    );
    // The lost mark was recorded: the next read shows the draft marked.
    let mut marked = draft(2, DraftStandingWire::Current);
    marked.status = ArtifactStatusWire::OfficialMarked;
    marked.mark = Some(ArtifactMarkWire {
        marked_by: "owner".into(),
        marked_topic_version: 7,
    });
    let next = artifacts(Some(official()), vec![marked]);
    apply_read(&mut dom, probe, next.clone(), false);
    let page = html(&mut dom);
    assert!(
        between(&page, "id=\"artifact-mark-prd-toggle\"", ">").contains("aria-expanded=\"true\""),
        "{page}"
    );
    let form = region(&page, "artifact-mark-prd");
    assert!(form.contains(&en(Msg::FormUnknown)), "{form}");
    assert!(
        form.contains("Mark PRD draft v2 as an official artifact"),
        "{form}"
    );
    // The same submission is the same request.
    let again = dom.in_runtime(|| {
        let mut model = slot.model;
        let mut model = model.write();
        model.pin(&MarkDraft::of(&next, &next.drafts[0]));
        sent(model.submit(topic()))
    });
    assert_eq!(
        serde_json::to_string(&again).unwrap(),
        serde_json::to_string(&request).unwrap()
    );
    // Its confirmation removes the opener and says what was recorded.
    let generation = dom.in_runtime(|| slot.model.peek().generation);
    dom.in_scope(ScopeId::ROOT, || {
        forms.mark.answered(
            kind_key("PRD"),
            generation,
            "artifact-mark-prd",
            &again,
            Ok(receipt("PRD", 2)),
        );
    });
    let page = html(&mut dom);
    assert!(!page.contains("artifact-mark-prd-toggle"), "{page}");
    assert!(
        page.contains("PRD draft v2 marked as an official artifact."),
        "{page}"
    );
}

#[test]
fn an_unconfirmed_update_stays_offered_after_the_newest_draft_has_no_parts() {
    let mut first = draft(1, DraftStandingWire::ReviewNeeded);
    first.pending = Some(asks(&[(DISSENT, "Objection 1 was raised.")], false));
    let data = artifacts(Some(official()), vec![first.clone()]);
    let (mut dom, probe) = panel_dom(data.clone(), None);
    let forms = frame_of(&dom, probe).artifact_forms;
    let slot = dom.in_runtime(|| forms.update.slot(kind_key("PRD")));
    let request = lose(&mut dom, slot, &Reviewed::of(&data, &first), vec![]);
    // The lost update was recorded: v2 is the newest, nothing is asked of it.
    let next = artifacts(
        Some(official()),
        vec![
            draft(2, DraftStandingWire::Current),
            ArtifactDraftWire {
                superseded: true,
                ..first.clone()
            },
        ],
    );
    apply_read(&mut dom, probe, next.clone(), false);
    let page = html(&mut dom);
    let record = between(
        &page,
        "<li id=\"artifact-draft-2\"",
        "<li id=\"artifact-draft-1\"",
    );
    assert!(
        record.contains("id=\"artifact-update-prd-toggle\""),
        "{page}"
    );
    let form = region(&page, "artifact-update-prd");
    assert_in_order(
        form,
        &[
            "Your request is for PRD draft v1 as you reviewed it.",
            "Update PRD draft v1",
            &en(Msg::FormUnknown),
        ],
    );
    let again = dom.in_runtime(|| {
        let mut model = slot.model;
        let mut model = model.write();
        model.pin(&Reviewed::of(&next, &next.drafts[0]));
        sent(model.submit(topic()))
    });
    assert_eq!(
        serde_json::to_string(&again).unwrap(),
        serde_json::to_string(&request).unwrap()
    );
    // Positive control: once confirmed, nothing asks anything of v2.
    let generation = dom.in_runtime(|| slot.model.peek().generation);
    dom.in_scope(ScopeId::ROOT, || {
        forms.update.answered(
            kind_key("PRD"),
            generation,
            "artifact-update-prd",
            &again,
            Ok(receipt("PRD", 2)),
        );
    });
    let page = html(&mut dom);
    assert!(!page.contains("artifact-update-prd-toggle"), "{page}");
    assert!(
        page.contains("PRD draft v2 created by the update."),
        "{page}"
    );
}

#[test]
fn an_unknown_update_stays_resendable_when_its_kind_has_no_newest_row() {
    let mut first = draft(1, DraftStandingWire::ReviewNeeded);
    first.pending = Some(asks(&[(DISSENT, "Objection 1 was raised.")], false));
    let ux = draft_of("UX", 1, DraftStandingWire::Current);
    let data = artifacts(Some(official()), vec![ux.clone(), first.clone()]);
    let (mut dom, probe) = panel_dom(data.clone(), None);
    let forms = frame_of(&dom, probe).artifact_forms;
    let slot = dom.in_runtime(|| forms.update.slot(kind_key("PRD")));
    let request = lose(&mut dom, slot, &Reviewed::of(&data, &first), vec![]);
    // The read no longer shows a PRD draft at all.
    let next = artifacts(Some(official()), vec![ux]);
    apply_read(&mut dom, probe, next, false);
    let page = html(&mut dom);
    let kept = between(
        &page,
        "<div id=\"artifact-kept-forms\"",
        "<ol id=\"artifact-drafts\"",
    );
    assert_in_order(
        kept,
        &[
            "id=\"artifact-update-prd-toggle\"",
            "id=\"artifact-update-prd-form\"",
            "Your request is for PRD draft v1 as you reviewed it.",
            "Update PRD draft v1",
            &en(Msg::FormUnknown),
        ],
    );
    // Nothing protected of a draft the read does not show.
    assert!(!kept.contains("Objection 1 was raised."), "{kept}");
    assert!(!page.contains("artifact-draft-1\""), "{page}");
    // The same submission is the same request, byte for byte.
    let again = dom.in_runtime(|| {
        let mut model = slot.model;
        let mut model = model.write();
        let pinned = model.draft.clone();
        model.pin(&pinned);
        sent(model.submit(topic()))
    });
    assert_eq!(
        serde_json::to_string(&again).unwrap(),
        serde_json::to_string(&request).unwrap()
    );
    // Positive control: a definite refusal releases it, and the kept form
    // goes.
    dom.in_runtime(|| {
        let mut model = slot.model;
        let generation = model.peek().generation;
        let _ = model.write().settle(
            generation,
            Err(ServerFnError::new(
                "Only the newest artifact version can be changed or marked.",
            )),
        );
    });
    let page = html(&mut dom);
    assert!(!page.contains("artifact-kept-forms"), "{page}");
    assert!(!page.contains("artifact-update-prd"), "{page}");
}

/// The artifacts screen of a PRD v1 the current input asks something of,
/// whose update is confirmed (as PRD v2) before the read that holds v2 is
/// applied: the frame's update form of the PRD and the old read.
fn confirmed_update() -> (VirtualDom, Probe, FormSlot<UpdateSpec>, ArtifactsWire) {
    let data = artifacts(Some(official()), vec![asking("PRD", 1)]);
    let (mut dom, probe) = panel_dom(data.clone(), None);
    let forms = frame_of(&dom, probe).artifact_forms;
    let slot = dom.in_runtime(|| forms.update.slot(kind_key("PRD")));
    let (request, generation) = dom.in_runtime(|| {
        let mut open = slot.on_demand;
        open.write().opened();
        let mut model = slot.model;
        let mut model = model.write();
        model.pin(&Reviewed::of(&data, &data.drafts[0]));
        (sent(model.submit(topic())), model.generation)
    });
    settle(&mut dom);
    dom.in_scope(ScopeId::ROOT, || {
        forms.update.answered(
            kind_key("PRD"),
            generation,
            "artifact-update-prd",
            &request,
            Ok(receipt("PRD", 2)),
        );
    });
    settle(&mut dom);
    (dom, probe, slot, data)
}

#[test]
fn a_confirmed_update_lands_on_the_new_draft_that_replaces_its_record() {
    let (mut dom, probe, slot, _) = confirmed_update();
    let landing = Landing::ArtifactDraft {
        kind: "PRD".into(),
        version: 2,
    };
    dom.in_runtime(|| assert_eq!(slot.on_demand.peek().focus_pending, Some(landing.clone())));
    // The read that holds v2 replaces v1 as the PRD's newest draft: the form
    // is drawn on v2's record now, and the landing still waits for it.
    let mut older = draft_of("PRD", 1, DraftStandingWire::Current);
    older.superseded = true;
    let read = artifacts(
        Some(official()),
        vec![draft_of("PRD", 2, DraftStandingWire::Current), older],
    );
    apply_read(&mut dom, probe, read.clone(), false);
    dom.in_runtime(|| {
        let on_demand = slot.on_demand.peek();
        assert_eq!(on_demand.focus_pending, Some(landing.clone()));
        assert!(!on_demand.away);
    });
    assert_eq!(
        landing.resolve(&artifact_reads(Rc::new(read))).as_deref(),
        Some("artifact-draft-2")
    );
    let page = html(&mut dom);
    let record = between(
        &page,
        "<li id=\"artifact-draft-2\"",
        "<li id=\"artifact-draft-1\"",
    );
    assert!(
        record.contains("PRD draft v2 created by the update."),
        "{page}"
    );
}

#[test]
fn leaving_the_artifacts_screen_ends_a_confirmed_updates_wait() {
    let (mut dom, probe, slot, _) = confirmed_update();
    dom.in_runtime(|| assert!(slot.on_demand.peek().focus_pending.is_some()));
    dom.in_runtime(|| {
        let mut shown = probe.shown;
        shown.set(false);
    });
    settle(&mut dom);
    assert!(!dioxus_ssr::render(&dom).contains("id=\"artifact-panel\""));
    dom.in_runtime(|| {
        let on_demand = slot.on_demand.peek();
        assert_eq!(on_demand.focus_pending, None);
        assert!(on_demand.away);
    });
}

#[test]
fn a_late_confirmation_tells_only_its_own_kind() {
    let data = artifacts(
        Some(official()),
        vec![
            draft_of("UX", 1, DraftStandingWire::Current),
            asking("PRD", 1),
        ],
    );
    let (mut dom, probe) = panel_dom(data.clone(), None);
    let forms = frame_of(&dom, probe).artifact_forms;
    let (prd, ux) = dom.in_runtime(|| {
        (
            forms.mark.slot(kind_key("PRD")),
            forms.mark.slot(kind_key("UX")),
        )
    });
    let prd_update = dom.in_runtime(|| forms.update.slot(kind_key("PRD")));
    // The PRD's mark was confirmed earlier and says so.
    let marked = lose(
        &mut dom,
        prd,
        &MarkDraft::of(&data, &data.drafts[1]),
        vec![true],
    );
    let generation = dom.in_runtime(|| prd.model.peek().generation);
    dom.in_scope(ScopeId::ROOT, || {
        forms.mark.answered(
            kind_key("PRD"),
            generation,
            "artifact-mark-prd",
            &marked,
            Ok(receipt("PRD", 1)),
        );
    });
    // The UX mark is sent, the PRD's update form is open; then the UX
    // mark's answer arrives.
    let request = dom.in_runtime(|| {
        let mut open = prd_update.on_demand;
        open.write().opened();
        let mut opening = ux.on_demand;
        opening.write().opened();
        let mut model = ux.model;
        let mut model = model.write();
        model.pin(&MarkDraft::of(&data, &data.drafts[0]));
        model.edit(true);
        sent(model.submit(topic()))
    });
    let generation = dom.in_runtime(|| ux.model.peek().generation);
    dom.in_scope(ScopeId::ROOT, || {
        forms.mark.answered(
            kind_key("UX"),
            generation,
            "artifact-mark-ux",
            &request,
            Ok(receipt("UX", 1)),
        );
    });
    let page = html(&mut dom);
    assert!(
        page.contains("PRD draft v1 marked as an official artifact."),
        "{page}"
    );
    assert!(
        page.contains("UX draft v1 marked as an official artifact."),
        "{page}"
    );
    assert_eq!(
        page.matches("draft v1 marked as an official artifact.")
            .count(),
        2
    );
    dom.in_runtime(|| {
        assert_eq!(
            forms
                .receipts
                .peek()
                .get(&(ArtifactFormKind::Mark, kind_key("PRD"))),
            Some(&receipt("PRD", 1))
        );
        assert!(
            prd_update.on_demand.peek().open,
            "the PRD's update stays open"
        );
        assert!(!ux.on_demand.peek().open);
        assert!(prd.on_demand.peek().recorded);
    });
}

#[test]
fn an_unknown_generation_keeps_the_exact_request_in_its_form_through_live_reads_and_a_reload() {
    let data = artifacts(Some(official()), vec![]);
    let (mut dom, probe) = panel_dom(data.clone(), None);
    let forms = frame_of(&dom, probe).artifact_forms;
    let slot = dom.in_runtime(|| forms.generate.slot(Uuid::nil()));
    dom.in_runtime(|| {
        let mut open = slot.on_demand;
        open.write().opened();
    });
    let request = lose(&mut dom, slot, &Source::of(&data), vec!["prd".into()]);
    let page = html(&mut dom);
    let form = region(&page, GENERATE_BASE);
    assert!(form.contains(&en(Msg::FormUnknown)), "{form}");
    assert!(
        between(form, "<option value=\"prd\"", "</option>").contains("selected"),
        "{form}"
    );
    // The lost request was committed: a live read shows the draft and new
    // versions, and a read again follows. The retained request, the open
    // form and its kind do not move.
    let mut next = artifacts(Some(official()), vec![draft(1, DraftStandingWire::Current)]);
    next.topic_version = 7;
    apply_read(&mut dom, probe, next.clone(), false);
    apply_read(&mut dom, probe, next.clone(), true);
    let page = html(&mut dom);
    assert!(page.contains("PRD draft v1"), "{page}");
    assert!(
        between(&page, "id=\"artifact-generate-toggle\"", ">").contains("aria-expanded=\"true\""),
        "{page}"
    );
    let form = region(&page, GENERATE_BASE);
    assert!(form.contains(&en(Msg::FormUnknown)), "{form}");
    dom.in_runtime(|| {
        let model = slot.model.peek();
        assert_eq!(model.retry.request.as_ref(), Some(&request));
        assert!(model.retry.unknown);
        assert_eq!(model.shown(&Source::of(&next)).source.topic_version, 6);
    });
    // The same submission is the exact request.
    let again = dom.in_runtime(|| {
        let mut model = slot.model;
        let mut model = model.write();
        model.pin(&Source::of(&next));
        sent(model.submit(topic()))
    });
    assert_eq!(again, request, "the exact retained request");
    // A conflict says the shared sentence and the next read again discards
    // the draft.
    dom.in_runtime(|| {
        let mut model = slot.model;
        let generation = model.peek().generation;
        let _ = model.write().settle(generation, Err(conflict()));
        assert!(model.peek().retry.conflicted);
    });
    let page = html(&mut dom);
    assert!(
        region(&page, GENERATE_BASE)
            .contains(&crate::test_support::said(MessageCodeWire::ContextChanged)),
        "{page}"
    );
    apply_read(&mut dom, probe, next, true);
    dom.in_runtime(|| {
        let model = slot.model.peek();
        assert_eq!(model.retry.request, None);
        assert!(model.following);
        assert_eq!(model.draft, GenerateDraft::default());
    });
}

#[test]
fn an_unknown_generation_keeps_its_kind_and_an_edited_kind_is_not_sent() {
    let data = artifacts(Some(official()), vec![]);
    let source = Source::of(&data);
    let mut model = FormModel::<GenerateSpec>::default();
    model.pin(&source);
    model.edit("architecture".into());
    let first = sent(model.submit(topic()));
    let generation = model.generation;
    let _ = model.settle(generation, Err(lost()));
    assert_eq!(model.status, Some(FormStatus::Unknown));
    assert_eq!(model.draft.kind, "architecture");
    // Another kind is another request: nothing is sent while this outcome
    // is unknown.
    model.edit("prd".into());
    assert_eq!(model.submit(topic()), Submission::Edited);
    assert_eq!(model.status, Some(FormStatus::UnconfirmedEdited));
    // Back to the kind it was: the same request, the same command.
    model.edit("architecture".into());
    let again = sent(model.submit(topic()));
    assert_eq!(again, first);
    assert_eq!(again.kind, "architecture");
}

#[test]
fn a_confirmed_retry_clears_the_request_and_a_conflict_alone_starts_a_new_identity() {
    let data = artifacts(Some(official()), vec![]);
    let source = Source::of(&data);
    let mut model = FormModel::<GenerateSpec>::default();
    model.pin(&source);
    model.edit("prd".into());
    let first = sent(model.submit(topic()));
    let generation = model.generation;
    let _ = model.settle(generation, Err(conflict()));
    // A resubmission of the unchanged input keeps its identity until a
    // read again forgets the conflicted command.
    let again = sent(model.submit(topic()));
    assert_eq!(again, first);
    let generation = model.generation;
    let _ = model.settle(generation, Err(conflict()));
    model.observe_reload(0);
    model.observe_reload(1);
    assert_eq!(model.retry.request, None, "a conflict is forgotten");
    model.pin(&source);
    model.edit("prd".into());
    let second = sent(model.submit(topic()));
    assert_ne!(second.command_id, first.command_id);
    let generation = model.generation;
    assert!(model
        .settle(generation, Ok(receipt("PRD", 1)))
        .is_some_and(|(result, _)| result == Ok(receipt("PRD", 1))));
    assert_eq!(model.retry.request, None);
}

#[test]
fn another_kind_after_a_confirmed_result_is_a_new_command() {
    let source = Source::of(&artifacts(Some(official()), vec![]));
    let mut model = FormModel::<GenerateSpec>::default();
    model.pin(&source);
    model.edit("ux".into());
    let ux = sent(model.submit(topic()));
    // A conflict keeps the exact request for the same input and kind.
    let generation = model.generation;
    let _ = model.settle(generation, Err(conflict()));
    let again = sent(model.submit(topic()));
    assert_eq!(again, ux);
    let generation = model.generation;
    let _ = model.settle(generation, Ok(receipt("UX", 1)));
    // The next draft starts empty from the read.
    assert_eq!(model.shown(&source), GenerateSpec::initial(&source));
    model.pin(&source);
    model.edit("story".into());
    let story = sent(model.submit(topic()));
    assert_ne!(story.command_id, ux.command_id);
    assert_eq!(story.kind, "story");
}

#[test]
fn an_unknown_update_keeps_its_byte_identical_request_and_reviewed_baseline_through_live_reads_and_a_reload(
) {
    let mut first = draft(1, DraftStandingWire::ReviewNeeded);
    first.pending = Some(asks(&[(DISSENT, "Objection 1 was raised.")], false));
    let data = artifacts(Some(official()), vec![first.clone()]);
    let (mut dom, probe) = panel_dom(data.clone(), None);
    let forms = frame_of(&dom, probe).artifact_forms;
    let slot = dom.in_runtime(|| forms.update.slot(kind_key("PRD")));
    let sent_request = lose(&mut dom, slot, &Reviewed::of(&data, &first), vec![]);
    assert_ne!(sent_request.command_id, Uuid::nil());
    let bytes = serde_json::to_string(&sent_request).expect("serializes");
    let page = html(&mut dom);
    let form = region(&page, "artifact-update-prd");
    assert_in_order(
        form,
        &[
            "Your request is for PRD draft v1 as you reviewed it.",
            "Affected part: Open dissent and unresolved points",
            "Cause: Objection 1 was raised.",
            "Update PRD draft v1",
            &en(Msg::FormUnknown),
        ],
    );
    assert!(
        !page.contains(&sent_request.command_id.to_string()),
        "no identifier in the DOM"
    );
    // The lost update was committed and another change landed: the live read
    // replaces the newest draft and what it asks; a read again follows.
    // Neither the request nor its baseline moves.
    let mut second = draft(2, DraftStandingWire::ReviewNeeded);
    second.pending = Some(asks(&[(PREMISES, "Material 2 was registered.")], false));
    let mut next = artifacts(Some(official()), vec![second.clone(), superseded(1)]);
    next.topic_version = 8;
    apply_read(&mut dom, probe, next.clone(), true);
    let page = html(&mut dom);
    assert_in_order(
        &page,
        &[
            "<section id=\"artifact-draft-2-pending\"",
            "Affected part: Premises and evidence",
            "Cause: Material 2 was registered.",
            "id=\"artifact-update-prd-form\"",
            "Your request is for PRD draft v1 as you reviewed it.",
            "Cause: Objection 1 was raised.",
            "Update PRD draft v1",
        ],
    );
    dom.in_runtime(|| {
        let model = slot.model.peek();
        assert_eq!(model.retry.request.as_ref(), Some(&sent_request));
        assert_eq!(
            model.draft,
            Reviewed::of(&data, &first),
            "the baseline stays"
        );
    });
    let again = dom.in_runtime(|| {
        let mut model = slot.model;
        let mut model = model.write();
        model.pin(&Reviewed::of(&next, &second));
        sent(model.submit(topic()))
    });
    assert_eq!(
        serde_json::to_string(&again).expect("serializes"),
        bytes,
        "byte-identical"
    );
    // Only a definite conflict forgets the identity and its baseline, at the
    // next read again; the newest draft is then reviewed again.
    dom.in_runtime(|| {
        let mut model = slot.model;
        let generation = model.peek().generation;
        let _ = model.write().settle(generation, Err(conflict()));
    });
    apply_read(&mut dom, probe, next.clone(), true);
    let renewed = dom.in_runtime(|| {
        let mut model = slot.model;
        let mut model = model.write();
        assert_eq!(model.retry.request, None);
        model.pin(&Reviewed::of(&next, &second));
        sent(model.submit(topic()))
    });
    assert_ne!(renewed.command_id, sent_request.command_id);
    assert_eq!(renewed.base_version, 2);
    let page = html(&mut dom);
    assert!(
        region(&page, "artifact-update-prd").contains("Your request is for PRD draft v2"),
        "{page}"
    );
}

#[test]
fn update_and_mark_failures_keep_the_servers_refusals_and_the_shared_conflict_line() {
    let data = artifacts(Some(official()), vec![draft(1, DraftStandingWire::Current)]);
    let ctx = MarkDraft::of(&data, &data.drafts[0]);
    let not_related = MessageCodeWire::ArtifactNotRelated;
    let mut model = FormModel::<MarkSpec>::default();
    model.pin(&ctx);
    model.edit(true);
    let first = sent(model.submit(topic()));
    let generation = model.generation;
    let _ = model.settle(generation, Err(crate::test_support::coded(not_related)));
    // The refusal is the form's status line: it names no field.
    assert_eq!(
        model.status,
        Some(FormStatus::Rejected(crate::test_support::refusal(
            not_related
        )))
    );
    assert!(model.issues.is_empty());
    assert!(!model.unsettled());
    // A refusal keeps the request: the same input sends the same command.
    let again = sent(model.submit(topic()));
    assert_eq!(again, first);
    let generation = model.generation;
    let _ = model.settle(generation, Err(conflict()));
    assert_eq!(model.status, Some(FormStatus::Conflict));
    assert_ne!(first.command_id, Uuid::nil());
    // No refusal of an update or a mark is tied to a field.
    for code in [
        not_related,
        MessageCodeWire::ArtifactVersionMissing,
        MessageCodeWire::Required {
            field: ideapot_wire::RefusalFieldWire::DraftKind,
        },
    ] {
        let refusal = crate::test_support::refusal(code);
        assert_eq!(UpdateSpec::server_field(refusal), None);
        assert_eq!(MarkSpec::server_field(refusal), None);
    }
}

#[test]
fn a_retained_baseline_shows_nothing_protected_once_its_draft_is_unavailable() {
    let mut first = draft(1, DraftStandingWire::ReviewNeeded);
    first.pending = Some(asks(&[(DISSENT, "Objection 1 was raised.")], true));
    let data = artifacts(Some(official()), vec![first.clone()]);
    let (mut dom, probe) = panel_dom(data.clone(), None);
    let forms = frame_of(&dom, probe).artifact_forms;
    let slot = dom.in_runtime(|| forms.update.slot(kind_key("PRD")));
    let request = lose(&mut dom, slot, &Reviewed::of(&data, &first), vec![]);
    let page = html(&mut dom);
    let form = region(&page, "artifact-update-prd");
    assert!(form.contains("Cause: Objection 1 was raised."), "{form}");
    assert!(form.contains("Affected part: undetermined"), "{form}");
    // The source is withdrawn: the reviewed draft reads unavailable.
    let mut gone = draft(1, DraftStandingWire::SourceUnavailable);
    gone.body = None;
    gone.sections = Vec::new();
    apply_read(
        &mut dom,
        probe,
        artifacts(Some(official()), vec![gone]),
        false,
    );
    let page = html(&mut dom);
    for protected in [
        "Cause: Objection 1 was raised.",
        "Affected part: Open dissent and unresolved points",
        "Objection 1 was raised.",
    ] {
        assert!(!page.contains(protected), "{protected}: {page}");
    }
    let form = region(&page, "artifact-update-prd");
    assert_in_order(
        form,
        &[
            "Your request is for PRD draft v1 as you reviewed it.",
            "data-record-kind=\"reviewed_unavailable\"",
            "Source unavailable; draft cannot be displayed.",
            &en(Msg::FormUnknown),
        ],
    );
    // The request and its baseline are still kept for the exact retry.
    dom.in_runtime(|| {
        let model = slot.model.peek();
        assert_eq!(model.retry.request.as_ref(), Some(&request));
        assert_eq!(model.draft.parts.len(), 1);
    });
}

#[test]
fn an_unknown_ux_update_keeps_its_exact_kind_through_live_reads_and_names_it_in_every_line() {
    let ux = asking("UX", 1);
    let prd = asking("PRD", 1);
    let data = artifacts(Some(official()), vec![ux.clone(), prd.clone()]);
    let (mut dom, probe) = panel_dom(data.clone(), None);
    let forms = frame_of(&dom, probe).artifact_forms;
    let slot = dom.in_runtime(|| forms.update.slot(kind_key("UX")));
    let request = lose(&mut dom, slot, &Reviewed::of(&data, &ux), vec![]);
    assert_eq!(request.kind, "ux");
    let bytes = serde_json::to_string(&request).expect("serializes");
    assert!(bytes.contains("\"kind\":\"ux\""), "{bytes}");
    let page = html(&mut dom);
    assert_in_order(
        region(&page, "artifact-update-ux"),
        &[
            "Your request is for UX draft v1 as you reviewed it.",
            "Update UX draft v1",
            &en(Msg::FormUnknown),
        ],
    );
    // The PRD's update is its own form, untouched by the UX's request.
    let prd_form = region(&page, "artifact-update-prd");
    assert!(prd_form.contains("Update PRD draft v1"), "{prd_form}");
    assert!(!prd_form.contains(&en(Msg::FormUnknown)), "{prd_form}");
    // A live read and a read again keep the exact request and its baseline.
    let mut next = artifacts(
        Some(official()),
        vec![
            draft_of("UX", 2, DraftStandingWire::Current),
            ArtifactDraftWire {
                superseded: true,
                ..ux.clone()
            },
            prd.clone(),
        ],
    );
    next.topic_version = 9;
    apply_read(&mut dom, probe, next.clone(), true);
    let again = dom.in_runtime(|| {
        let mut model = slot.model;
        let mut model = model.write();
        model.pin(&Reviewed::of(&next, &next.drafts[0]));
        assert_eq!(model.draft.label, "UX");
        sent(model.submit(topic()))
    });
    assert_eq!(
        serde_json::to_string(&again).unwrap(),
        bytes,
        "byte-identical, kind included"
    );
    let page = html(&mut dom);
    assert!(
        region(&page, "artifact-update-ux").contains("Your request is for UX draft v1"),
        "{page}"
    );
}

// ── The frame's state ──────────────────────────────────────────────────────

#[derive(Clone, Copy)]
struct FrameProbe {
    reload: Signal<u64>,
    revision: Signal<u64>,
    forms: Signal<Option<ArtifactForms>>,
}

fn frame_dom<P: Clone + 'static, M: 'static>(
    root: impl dioxus::dioxus_core::ComponentFunction<P, M>,
    props: P,
) -> (VirtualDom, FrameProbe) {
    let mut dom = VirtualDom::new_with_props(root, props);
    crate::test_support::provide_frame_roots(&mut dom);
    let probe = dom.in_scope(ScopeId::ROOT, || FrameProbe {
        reload: Signal::new(0),
        revision: Signal::new(0),
        forms: Signal::new(None),
    });
    dom.provide_root_context(probe);
    dom.rebuild_in_place();
    (dom, probe)
}

/// The frame's artifacts read (answering a draft-less read with official
/// content), the draft stores and the frame's watch on read again; no
/// screen draws a form.
#[component]
fn ReloadHarness() -> Element {
    let probe = use_context::<FrameProbe>();
    let latch = use_signal(FrameLatch::default);
    let triggers = ReadTriggers {
        revision: probe.revision,
        reload: probe.reload,
        active: Some(use_signal(|| true)),
    };
    let artifacts_read = crate::topic_frame::use_artifacts_read_from(
        "topic".into(),
        triggers,
        latch,
        |_topic: String, _minimum: Option<String>| async move {
            Ok(ideapot_wire::ReflectedReadWire::Ready {
                value: artifacts(Some(official()), vec![]),
                cursor: "c1".into(),
            })
        },
    );
    let forms = use_artifact_forms(probe.revision);
    use_artifact_reload(forms, artifacts_read);
    use_hook(|| {
        // The generation has been opened before.
        forms.generate.slot(Uuid::nil());
        let mut handed = probe.forms;
        handed.set(Some(forms));
    });
    let reload = artifacts_read.snapshot().map(|snapshot| snapshot.reload);
    rsx! {
        p { "reload={reload:?}" }
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_conflicted_generation_is_discarded_on_read_again_while_the_screen_is_away() {
    let (mut dom, probe) = frame_dom(ReloadHarness, ());
    let first = settled(&mut dom).await;
    assert!(first.contains("reload=Some(0)"), "{first}");
    let forms = dom.in_runtime(|| *probe.forms.peek()).expect("the stores");
    let source = Source::of(&artifacts(Some(official()), vec![]));
    let model = dom.in_runtime(|| {
        let mut model = forms.generate.slot(Uuid::nil()).model;
        {
            let mut model = model.write();
            model.pin(&source);
            model.edit("ux".into());
            let _ = sent(model.submit(topic()));
            let generation = model.generation;
            let _ = model.settle(generation, Err(conflict()));
            assert!(model.retry.conflicted);
        }
        model
    });
    // Positive control: a refresh after a confirmed command (no read again)
    // keeps the conflicted draft.
    dom.in_runtime(|| {
        let mut revision = probe.revision;
        revision += 1;
    });
    let _ = settled(&mut dom).await;
    dom.in_runtime(|| {
        assert_eq!(model.peek().draft.kind, "ux");
        assert!(model.peek().retry.conflicted);
    });
    // The header's read again, with no screen drawing the form: the frame
    // discards the conflicted generation; the next touch starts from the read.
    dom.in_runtime(|| {
        let mut reload = probe.reload;
        reload += 1;
    });
    let after = settled(&mut dom).await;
    assert!(after.contains("reload=Some(1)"), "{after}");
    dom.in_runtime(|| {
        let model = model.peek();
        assert_eq!(model.draft, GenerateDraft::default());
        assert!(model.following);
        assert_eq!(model.status, None);
        assert_eq!(model.retry.request, None);
        assert_eq!(model.shown(&source).kind, "");
    });
}

/// A read of the frame that never answers (the stores alone are tested).
fn unanswered<W>(
    _topic: String,
    _minimum: Option<String>,
) -> std::future::Pending<Result<ideapot_wire::ReflectedReadWire<W>, ServerFnError>> {
    std::future::pending()
}

/// The draft stores among the frame's others and the frame's one reaction
/// to a coded refusal, wired as the frame wires them: the read again that
/// `reload` counts is answered with a coded refusal of the topic. No screen
/// draws a form.
#[component]
fn StoresHarness() -> Element {
    use crate::topic_frame::{use_frame_refusal, use_panel_read, FrameRead, PanelFrame};
    let probe = use_context::<FrameProbe>();
    let latch = use_signal(FrameLatch::default);
    let (understanding_revision, agreement_revision) = (use_signal(|| 0_u64), use_signal(|| 0_u64));
    let understanding = use_panel_read(
        FrameRead::Understanding,
        &[],
        "topic".into(),
        understanding_revision,
        probe.reload,
        latch,
        unanswered,
    );
    let agreement = use_panel_read(
        FrameRead::Agreement,
        &[],
        "topic".into(),
        agreement_revision,
        probe.reload,
        latch,
        unanswered,
    );
    let concepts = crate::relation_list::use_concepts_read_from(
        "topic".into(),
        probe.revision,
        probe.reload,
        latch,
        use_signal(|| false),
        unanswered,
    );
    let triggers = ReadTriggers {
        revision: probe.revision,
        reload: probe.reload,
        active: Some(use_signal(|| false)),
    };
    let impact =
        crate::topic_frame::use_impact_read_from("topic".into(), triggers, latch, unanswered);
    let executions =
        crate::topic_frame::use_executions_read_from("topic".into(), triggers, latch, unanswered);
    let forms = use_artifact_forms(probe.revision);
    let assistant = crate::private_facilitator::use_assistant_state();
    let unstarted = crate::topic_frame::use_unstarted_reads(latch);
    let panels = PanelFrame {
        understanding,
        agreement,
        concepts,
        impact,
        executions,
        artifacts: crate::topic_frame::use_artifacts_read_from(
            "topic".into(),
            triggers,
            latch,
            unanswered,
        ),
        handoff_read: crate::topic_frame::use_handoff_read_from(
            "topic".into(),
            triggers,
            latch,
            unanswered,
        ),
        client_relay: unstarted.client_relay,
        client_relay_summary: unstarted.client_relay_summary,
        sharing_policy: unstarted.sharing_policy,
        connector_scopes: unstarted.connector_scopes,
        understanding_forms: crate::understanding_forms::use_understanding_forms(
            understanding_revision,
        ),
        agreement_forms: crate::agreement_forms::use_agreement_forms(agreement_revision),
        concept_forms: crate::concept_forms::use_concept_forms(probe.revision),
        impact_forms: crate::impact_forms::use_impact_forms(probe.revision, agreement_revision),
        artifact_forms: forms,
        client_relay_forms: crate::client_relay_forms::use_client_relay_forms(probe.revision),
        settings_forms: crate::settings_forms::use_settings_forms(probe.revision),
        handoff: crate::handoff_forms::use_idle_handoff("topic".into()),
        assistant,
        sharing: crate::sharing_preview::use_sharing_state(assistant.session, use_signal(|| 0_u64)),
        expert: crate::expert_records::use_expert_state(assistant.session_revision),
        suggestions: crate::wording_suggestions::use_suggestion_state(assistant.session),
        open: use_signal(|| false),
        attention: crate::attention::use_topic_attention_from(
            "topic".into(),
            probe.reload,
            latch,
            use_signal(|| false),
            crate::attention::fixtures::unanswered_list,
        ),
    };
    let refused = ((probe.reload)() > 0).then_some(crate::refusal::Refusal::TopicUnavailable);
    let purge = use_callback(|_: crate::refusal::Refusal| {});
    let refusal = use_frame_refusal(refused, None, panels, latch, purge);
    use_hook(|| {
        let mut handed = probe.forms;
        handed.set(Some(forms));
    });
    rsx! {
        p { "refusal={refusal:?}" }
    }
}

#[test]
fn a_coded_refusal_clears_every_artifact_draft() {
    let (mut dom, probe) = frame_dom(StoresHarness, ());
    settle(&mut dom);
    let forms = dom.in_runtime(|| *probe.forms.peek()).expect("the stores");
    let data = artifacts(Some(official()), vec![asking("PRD", 1)]);
    let (generate, update, mark) = dom.in_runtime(|| {
        (
            forms.generate.slot(Uuid::nil()),
            forms.update.slot(kind_key("PRD")),
            forms.mark.slot(kind_key("PRD")),
        )
    });
    let generations = dom.in_runtime(|| {
        // A generation whose outcome is unknown, its form open; an update in
        // flight; a typed mark and a confirmed mark's sentence; the screen
        // was left.
        let (mut generating, mut updating, mut marking) =
            (generate.model, update.model, mark.model);
        generating.write().pin(&Source::of(&data));
        generating.write().edit("ux".into());
        let _ = sent(generating.write().submit(topic()));
        let generation = generating.peek().generation;
        let _ = generating.write().settle(generation, Err(lost()));
        assert!(generating.peek().unsettled());
        let mut open = generate.on_demand;
        open.write().opened();
        updating.write().pin(&Reviewed::of(&data, &data.drafts[0]));
        let _ = sent(updating.write().submit(topic()));
        marking.write().pin(&MarkDraft::of(&data, &data.drafts[0]));
        marking.write().edit(true);
        record_receipt(
            forms.receipts,
            ArtifactFormKind::Mark,
            kind_key("UX"),
            receipt("UX", 2),
        );
        let mut away = mark.on_demand;
        away.write().left();
        let generations = (generating.peek().generation, updating.peek().generation);
        generations
    });
    // Positive control: nothing is refused yet, the drafts are there.
    assert!(dioxus_ssr::render(&dom).contains("refusal=None"));
    dom.in_runtime(|| {
        assert_eq!(generate.model.peek().draft.kind, "ux");
        assert!(update.model.peek().busy());
        assert!(mark.model.peek().draft.confirmed);
        assert_eq!(forms.receipts.peek().len(), 1);
    });
    // The frame's read again is answered with a coded refusal of the topic:
    // the frame's one reaction clears every draft store.
    dom.in_runtime(|| {
        let mut reload = probe.reload;
        reload += 1;
    });
    settle(&mut dom);
    let page = dioxus_ssr::render(&dom);
    assert!(page.contains("refusal=Some(TopicUnavailable)"), "{page}");
    dom.in_runtime(|| {
        let generating = generate.model.peek().clone();
        assert_eq!(generating.draft, GenerateDraft::default());
        assert_eq!(generating.retry.request, None);
        assert_eq!(generating.status, None);
        assert!(!generating.unsettled());
        assert!(!generate.on_demand.peek().open);
        let updating = update.model.peek().clone();
        assert_eq!(updating.draft, Reviewed::default());
        assert!(!updating.unsettled());
        assert_eq!(mark.model.peek().draft, MarkDraft::default());
        assert!(forms.receipts.peek().is_empty());
        // Leaving the screen is not forgotten by the refusal.
        assert!(mark.on_demand.peek().away);
        // A late answer of a request sent before the refusal settles nothing.
        let mut generating = generate.model;
        assert!(generating
            .write()
            .settle(generations.0, Ok(receipt("UX", 1)))
            .is_none());
        let mut updating = update.model;
        assert!(updating
            .write()
            .settle(generations.1, Ok(receipt("PRD", 2)))
            .is_none());
    });
}

// ── Holding the generation's answer back ──────────────────────────────────

/// The answer the next generations wait for (the generated draft's number),
/// and who waits.
#[derive(Default)]
struct HeldGeneration {
    answer: Option<u64>,
    waiting: Vec<std::task::Waker>,
}

thread_local! {
    static HELD_GENERATION: std::cell::RefCell<Option<Rc<std::cell::RefCell<HeldGeneration>>>> =
        const { std::cell::RefCell::new(None) };
}

/// A generation's answer as the tests hand it back.
type HeldAnswer = Pin<Box<dyn Future<Output = Result<u64, ServerFnError>>>>;

/// The answer a generation waits for instead of the server's, while a test
/// holds it back ([`hold_generation_answers`]).
pub(super) fn held_generation_answer() -> Option<HeldAnswer> {
    let held = HELD_GENERATION.with(|held| held.borrow().clone())?;
    Some(Box::pin(std::future::poll_fn(move |context| {
        let mut held = held.borrow_mut();
        match held.answer {
            Some(answer) => std::task::Poll::Ready(Ok(answer)),
            None => {
                held.waiting.push(context.waker().clone());
                std::task::Poll::Pending
            }
        }
    })))
}

/// Holds back the answer of every generation sent on this thread until
/// [`release_generation_answer`].
fn hold_generation_answers() -> Rc<std::cell::RefCell<HeldGeneration>> {
    let held = Rc::new(std::cell::RefCell::new(HeldGeneration::default()));
    HELD_GENERATION.with(|slot| *slot.borrow_mut() = Some(held.clone()));
    held
}

fn release_generation_answer(held: &Rc<std::cell::RefCell<HeldGeneration>>, version: u64) {
    let waiting = {
        let mut held = held.borrow_mut();
        held.answer = Some(version);
        std::mem::take(&mut held.waiting)
    };
    for waker in waiting {
        waker.wake();
    }
}

/// Submits a PRD generation through the artifacts screen's form (its
/// registered listener, as the browser would), then, with the screen gone
/// when `leave`, lets the server's answer through: the frame's state of the
/// form and the generation it was sent at.
async fn generate_through_the_artifacts_screen(
    leave: bool,
) -> (VirtualDom, Probe, FormSlot<GenerateSpec>, u64) {
    use dioxus::html::{PlatformEventData, SerializedFormData, SerializedHtmlEventConverter};
    let held = hold_generation_answers();
    let data = artifacts(Some(official()), vec![]);
    let (mut dom, probe, form) = panel_dom_with_form(data.clone(), None);
    let form = form.expect("the generation's form is drawn");
    let forms = frame_of(&dom, probe).artifact_forms;
    let slot = dom.in_runtime(|| forms.generate.slot(Uuid::nil()));
    dom.in_runtime(|| {
        let (mut model, mut open) = (slot.model, slot.on_demand);
        open.write().opened();
        model.write().pin(&Source::of(&data));
        model.write().edit("prd".into());
    });
    settle(&mut dom);
    dioxus::html::set_event_converter(Box::new(SerializedHtmlEventConverter));
    let event =
        PlatformEventData::new(Box::new(SerializedFormData::new(String::new(), Vec::new())));
    dom.runtime()
        .handle_event("submit", Event::new(Rc::new(event), true).into_any(), form);
    settle(&mut dom);
    let generation = dom.in_runtime(|| {
        let model = slot.model.peek();
        assert!(model.busy(), "the request is under way");
        model.generation
    });
    if leave {
        dom.in_runtime(|| {
            let mut shown = probe.shown;
            shown.set(false);
        });
        settle(&mut dom);
        assert!(!dioxus_ssr::render(&dom).contains("id=\"artifact-panel\""));
    }
    release_generation_answer(&held, 1);
    let _ = settled(&mut dom).await;
    HELD_GENERATION.with(|slot| *slot.borrow_mut() = None);
    (dom, probe, slot, generation)
}

#[tokio::test(flavor = "current_thread")]
async fn a_generation_answer_after_the_artifacts_screen_is_gone_settles_the_frame_state() {
    for leave in [false, true] {
        let (mut dom, probe, slot, sent_at) = generate_through_the_artifacts_screen(leave).await;
        let forms = frame_of(&dom, probe).artifact_forms;
        dom.in_runtime(|| {
            let model = slot.model.peek();
            assert!(!model.busy(), "leave={leave}: the answer settled the form");
            assert!(!model.unsettled(), "leave={leave}");
            assert!(
                model.generation > sent_at,
                "leave={leave}: a later answer lands nowhere"
            );
            assert_eq!(model.draft, GenerateDraft::default(), "leave={leave}");
            let on_demand = slot.on_demand.peek();
            // Only with the artifacts screen here is the success told.
            assert_eq!(on_demand.recorded, !leave, "leave={leave}");
            assert!(!on_demand.open, "leave={leave}");
            // Only with the artifacts screen here is the focus to land.
            assert_eq!(
                on_demand.focus_pending,
                (!leave).then_some(Landing::ArtifactDraft {
                    kind: "PRD".into(),
                    version: 1
                }),
                "leave={leave}"
            );
            assert_eq!(
                forms
                    .receipts
                    .peek()
                    .get(&(ArtifactFormKind::Generate, Uuid::nil()))
                    .cloned(),
                Some(receipt("PRD", 1)),
                "leave={leave}"
            );
        });
        if leave {
            dom.in_runtime(|| {
                let mut shown = probe.shown;
                shown.set(true);
            });
            settle(&mut dom);
        }
        let page = dioxus_ssr::render(&dom);
        // The sentence is told only when the screen was here for the answer.
        assert_eq!(
            page.contains("PRD draft v1 generated."),
            !leave,
            "leave={leave}: {page}"
        );
    }
}

// ── The server's sentences on the drawn fields ─────────────────────────────

/// Whether the control `id` is described by its error line, in `html`.
fn linked(html: &str, id: &str, message: &str) -> bool {
    let Some(at) = html.find(&format!("id=\"{id}\"")) else {
        return false;
    };
    let control = &html[at..];
    let control = &control[..control.find('>').unwrap_or(control.len())];
    control.contains("aria-invalid=\"true\"")
        && control.contains(&format!("{id}-error"))
        && html.contains(&format!("id=\"{id}-error\""))
        && html.contains(message)
}

fn render<P: Clone + 'static, M: 'static>(
    root: impl dioxus::dioxus_core::ComponentFunction<P, M>,
    props: P,
) -> String {
    let mut dom = VirtualDom::new_with_props(root, props);
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

#[component]
fn GenerateViewHarness(issues: Vec<Issue<GenerateField>>, status: Option<FormStatus>) -> Element {
    rsx! {
        GenerateView {
            base: GENERATE_BASE,
            draft: GenerateDraft::default(),
            issues: Issues::new(issues),
            status,
            busy: false,
        }
    }
}

#[component]
fn MarkViewHarness(issues: Vec<Issue<MarkField>>, status: Option<FormStatus>) -> Element {
    rsx! {
        MarkView {
            base: "artifact-mark-prd",
            draft: MarkDraft {
                label: "PRD".into(),
                version: 2,
                ..MarkDraft::default()
            },
            issues: Issues::new(issues),
            status,
            busy: false,
        }
    }
}

/// The generation drawn with the refusal of `code` on `field`.
fn linked_on_generate(field: GenerateField, code: MessageCodeWire) -> bool {
    let refusal = crate::test_support::refusal(code);
    let html = render(
        GenerateViewHarness,
        GenerateViewHarnessProps {
            issues: vec![Issue {
                field,
                message: Msg::Refused(refusal),
            }],
            status: Some(FormStatus::Rejected(refusal)),
        },
    );
    linked(
        &html,
        &GenerateSpec::field_id(field, GENERATE_BASE),
        &crate::test_support::said(code),
    )
}

/// Whether every S-10 draft form that maps the refusal of `code` to a field
/// shows it on that field's control, and at least one does (the update and
/// the mark map none).
pub(crate) fn server_code_is_linked(code: MessageCodeWire) -> bool {
    let refusal = crate::test_support::refusal(code);
    assert_eq!(UpdateSpec::server_field(refusal), None);
    assert_eq!(MarkSpec::server_field(refusal), None);
    GenerateSpec::server_field(refusal).is_some_and(|field| linked_on_generate(field, code))
}

#[test]
fn the_generation_ties_the_servers_kind_refusals_to_its_kind() {
    use ideapot_wire::RefusalFieldWire::DraftKind;
    for code in [
        MessageCodeWire::Required { field: DraftKind },
        MessageCodeWire::ControlCharacters { field: DraftKind },
        MessageCodeWire::UnknownDraftKind,
    ] {
        assert_eq!(
            GenerateSpec::server_field(crate::test_support::refusal(code)),
            Some(GenerateField::Kind),
            "{code:?}"
        );
        assert!(server_code_is_linked(code), "{code:?}");
    }
    // The refusals that name no field reach no S-10 draft form's field.
    for code in [
        MessageCodeWire::ArtifactNotRelated,
        MessageCodeWire::ArtifactVersionMissing,
        MessageCodeWire::DraftNeedsOfficial {
            kind: ideapot_wire::DraftKindWire::Ux,
        },
        MessageCodeWire::Required {
            field: ideapot_wire::RefusalFieldWire::HandoffTarget,
        },
        MessageCodeWire::NotFound,
    ] {
        assert!(!server_code_is_linked(code), "{code:?}");
    }
}

/// The three artifact forms open in their error state, in the locale the
/// harness provides: the generation with no kind chosen, an update whose
/// outcome is unknown and a mark without its confirmation.
#[component]
fn OpenFormsHarness(text: Text) -> Element {
    use_context_provider(|| text.locale());
    let open = || {
        let mut on_demand = crate::form::OnDemand::default();
        on_demand.opened();
        on_demand
    };
    let (generate, update, mark) = (use_signal(open), use_signal(open), use_signal(open));
    let data = Rc::new(crate::form::tests::artifacts_read());
    rsx! {
        FormDisclosure { base: GENERATE_BASE, label: Msg::GenerateOpen, outcome: Msg::GenerateOpen, offered: true, on_demand: generate, data: artifact_reads(data.clone()),
            GenerateView {
                base: GENERATE_BASE,
                draft: GenerateDraft::default(),
                issues: Issues::new(vec![Issue { field: GenerateField::Kind, message: Msg::ChooseDraftKind }]),
                status: Some(FormStatus::Invalid(1)),
                busy: false,
            }
        }
        FormDisclosure { base: "artifact-update-prd", label: Msg::UpdateOpen, outcome: Msg::UpdateOpen, offered: true, on_demand: update, data: artifact_reads(data.clone()),
            UpdateView {
                base: "artifact-update-prd",
                draft: Reviewed {
                    label: "PRD".into(),
                    version: 2,
                    parts: vec![ArtifactPendingPartWire {
                        heading: PREMISES.into(),
                        causes: vec!["Invariant 1 was revised.".into()],
                    }],
                    ..Reviewed::default()
                },
                displayable: true,
                status: Some(FormStatus::Unknown),
                busy: false,
            }
        }
        FormDisclosure { base: "artifact-mark-prd", label: Msg::MarkOpen, outcome: Msg::MarkOpen, offered: true, on_demand: mark, data: artifact_reads(data),
            MarkView {
                base: "artifact-mark-prd",
                draft: MarkDraft {
                    label: "PRD".into(),
                    version: 2,
                    ..MarkDraft::default()
                },
                issues: Issues::new(vec![Issue { field: MarkField::Confirm, message: Msg::MarkConfirmMissing }]),
                status: Some(FormStatus::Invalid(1)),
                busy: false,
            }
        }
    }
}

/// The three artifact forms open with their problems, in `text`'s locale.
pub(crate) fn render_open_forms_in(text: Text) -> String {
    render(OpenFormsHarness, OpenFormsHarnessProps { text })
}
