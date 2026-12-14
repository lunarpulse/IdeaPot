// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::*;
use crate::form::tests::fixtures;
use crate::form::{FormModel, Submission};
use crate::i18n::Text;
use crate::topic_frame::{FrameLatch, ReadTriggers};
use ideapot_wire::agreement::TopicAgreementWire;
use std::future::Future;
use std::pin::Pin;

const TOPIC: u128 = 7;

fn topic() -> Uuid {
    Uuid::from_u128(TOPIC)
}

fn en() -> Text {
    Text::english()
}

fn lost() -> ServerFnError {
    ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()))
}

fn conflict() -> ServerFnError {
    ServerFnError::new(crate::machine_text::CONFLICT)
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

fn raise_draft(impact: &str, reason: &str) -> RaiseDraft {
    RaiseDraft {
        impact: impact.into(),
        reason: reason.into(),
    }
}

fn judge_draft(judgment: Option<ScopeJudgmentWire>, reason: &str) -> JudgeDraft {
    JudgeDraft {
        objection: 1,
        version: 2,
        judgment,
        reason: reason.into(),
    }
}

fn result(
    objection: u64,
    version: u64,
    outcome: Option<ScopeOutcomeWire>,
) -> ScopeObjectionResultWire {
    ScopeObjectionResultWire {
        objection,
        version,
        outcome,
        cursor: "c".into(),
    }
}

/// An open objection of `objector` at `version` the viewer may judge.
fn objection(number: u64, version: u64, objector: &str) -> ScopeObjectionWire {
    ScopeObjectionWire {
        objection: number,
        version,
        objector: objector.into(),
        raised_topic_version: 4,
        raised_at_micros: 0,
        impact: "Runs the rollout".into(),
        reason: "Operates the scripts".into(),
        status: ScopeObjectionStatusWire::Reviewing,
        pending: None,
        stated: 1,
        required: 3,
        parties: vec![],
        resolution: None,
        viewer_may_judge: true,
    }
}

/// The impact read with this participation scope.
fn scope_read(
    may_raise: bool,
    open: Option<u64>,
    objections: Vec<ScopeObjectionWire>,
) -> ImpactReviewWire {
    let mut read = crate::form::tests::impact_read();
    read.scope.viewer_may_raise = may_raise;
    read.scope.viewer_open_objection = open;
    read.scope.objections = objections;
    read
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

/// The text from `start` up to and including the next `end`.
fn between<'a>(html: &'a str, start: &str, end: &str) -> &'a str {
    let at = html
        .find(start)
        .unwrap_or_else(|| panic!("{start} missing in {html}"));
    let rest = &html[at..];
    &rest[..rest.find(end).map_or(rest.len(), |to| to + end.len())]
}

// ── The rules ──────────────────────────────────────────────────────────────

#[test]
fn a_raise_reports_impact_and_reason_at_once() {
    use RaiseField::{Impact, Reason};
    // Nothing typed: both problems at once, in field order, with the
    // server's sentences.
    assert_eq!(
        found(RaiseObjectionSpec::validate(&RaiseDraft::default())),
        vec![
            (Impact, Msg::ScopeImpactRequired),
            (Reason, Msg::ScopeReasonRequired),
        ]
    );
    assert_eq!(
        en().get(Msg::ScopeImpactRequired),
        "Describe how the decision affects you."
    );
    assert_eq!(
        en().get(Msg::ScopeReasonRequired),
        "Explain why you should take part in the decision."
    );
    let long = "x".repeat(1001);
    for (draft, expected) in [
        (
            raise_draft(" ", &long),
            vec![
                (Impact, Msg::ScopeImpactRequired),
                (Reason, Msg::ReasonTooLong),
            ],
        ),
        (
            raise_draft("Bell\u{7}", ""),
            vec![
                (Impact, Msg::ScopeImpactControl),
                (Reason, Msg::ScopeReasonRequired),
            ],
        ),
        (
            raise_draft(&long, "Tab\tinside"),
            vec![
                (Impact, Msg::ScopeImpactTooLong),
                (Reason, Msg::ReasonControl),
            ],
        ),
        (
            raise_draft("Runs", "\u{1b}"),
            vec![(Reason, Msg::ReasonControl)],
        ),
        (raise_draft(&"x".repeat(1000), &"y".repeat(1000)), vec![]),
    ] {
        assert_eq!(
            found(RaiseObjectionSpec::validate(&draft)),
            expected,
            "{draft:?}"
        );
    }
    // The texts are sent trimmed; a block keeps its inner line breaks.
    let mut model = FormModel::<RaiseObjectionSpec>::default();
    model.pin(&());
    model.edit(RaiseEdit::Impact("  Runs\nthe rollout ".into()));
    model.edit(RaiseEdit::Reason(" Operates ".into()));
    let request = sent(model.submit(topic()));
    assert_eq!(
        (
            request.topic_id,
            request.impact.as_str(),
            request.reason.as_str()
        ),
        (topic(), "Runs\nthe rollout", "Operates")
    );
    // Nothing is sent of a draft with a problem.
    let mut model = FormModel::<RaiseObjectionSpec>::default();
    model.pin(&());
    model.edit(RaiseEdit::Reason("Operates".into()));
    assert_eq!(model.submit(topic()), Submission::Invalid(Impact));
    assert_eq!(model.status, Some(FormStatus::Invalid(1)));
    assert_eq!(model.retry.request, None);
}

#[test]
fn a_judgment_on_an_objection_reports_choice_and_reason_at_once() {
    use JudgeField::{Judgment, Reason};
    assert_eq!(
        found(JudgeObjectionSpec::validate(&judge_draft(None, ""))),
        vec![
            (Judgment, Msg::ScopeChooseJudgment),
            (Reason, Msg::JudgmentReasonRequired),
        ]
    );
    assert_eq!(
        en().get(Msg::ScopeChooseJudgment),
        "Choose Accept or Reject."
    );
    assert_eq!(
        en().get(Msg::JudgmentReasonRequired),
        "Give a reason for your judgment."
    );
    let long = "x".repeat(1001);
    for (draft, expected) in [
        (
            judge_draft(None, "\u{1b}"),
            vec![
                (Judgment, Msg::ScopeChooseJudgment),
                (Reason, Msg::ReasonControl),
            ],
        ),
        (
            judge_draft(Some(ScopeJudgmentWire::Accept), &long),
            vec![(Reason, Msg::ReasonTooLong)],
        ),
        (
            judge_draft(Some(ScopeJudgmentWire::Reject), " Too wide\nalready "),
            vec![],
        ),
    ] {
        assert_eq!(
            found(JudgeObjectionSpec::validate(&draft)),
            expected,
            "{draft:?}"
        );
    }
    let request = JudgeObjectionSpec::request(
        topic(),
        &judge_draft(Some(ScopeJudgmentWire::Reject), " Too wide\nalready "),
    );
    assert_eq!(
        (
            request.objection,
            request.version,
            request.judgment,
            request.reason.as_str()
        ),
        (1, 2, ScopeJudgmentWire::Reject, "Too wide\nalready")
    );
}

#[test]
fn a_judgment_is_pinned_to_the_objection_version_it_was_drafted_against() {
    let at = |version| JudgeCtx {
        objection: 1,
        version,
    };
    let mut model = FormModel::<JudgeObjectionSpec>::default();
    // Untouched, the draft is the read: it follows the objection's version.
    assert_eq!(model.shown(&at(2)).version, 2);
    assert_eq!(model.shown(&at(3)).version, 3);
    // The first touch pins the version it was drafted against; a later read
    // does not move it.
    model.pin(&at(2));
    model.edit(JudgeEdit::Judgment(ScopeJudgmentWire::Accept));
    model.edit(JudgeEdit::Reason("Pilot needs operators".into()));
    let shown = model.shown(&at(3));
    assert_eq!((shown.objection, shown.version), (1, 2));
    assert_eq!(shown.judgment, Some(ScopeJudgmentWire::Accept));
    model.pin(&at(3));
    let request = sent(model.submit(topic()));
    assert_eq!(
        (request.objection, request.version, request.judgment),
        (1, 2, ScopeJudgmentWire::Accept)
    );
}

#[test]
fn confirmed_objection_commands_say_what_they_recorded() {
    let read = scope_read(false, Some(3), vec![objection(3, 2, "consultant")]);
    let said = |kind, receipt: Option<ImpactReceipt>| {
        en().get(impact_outcome(en(), kind, receipt.as_ref(), Some(&read)))
            .into_owned()
    };
    assert_eq!(
        said(
            ImpactFormKind::Raise,
            Some(ImpactReceipt::Objection(result(3, 1, None)))
        ),
        "Participation objection 3 recorded. The participation scope is unchanged until the topic owner, you and every related member state the same judgment."
    );
    assert_eq!(
        said(
            ImpactFormKind::Judge,
            Some(ImpactReceipt::Objection(result(3, 3, None)))
        ),
        "Judgment recorded. The objection stays unresolved until every required party states the same judgment."
    );
    assert_eq!(
        said(
            ImpactFormKind::Judge,
            Some(ImpactReceipt::Objection(result(
                3,
                3,
                Some(ScopeOutcomeWire::Accepted)
            )))
        ),
        "Judgment recorded. The objection is accepted: consultant is now a related member."
    );
    assert_eq!(
        said(
            ImpactFormKind::Judge,
            Some(ImpactReceipt::Objection(result(
                3,
                3,
                Some(ScopeOutcomeWire::Rejected)
            )))
        ),
        "Judgment recorded. The objection is rejected; the participation scope is unchanged."
    );
}

// ── The frame's state ──────────────────────────────────────────────────────

#[derive(Clone, Copy)]
struct FrameProbe {
    reload: Signal<u64>,
    revision: Signal<u64>,
    forms: Signal<Option<ImpactForms>>,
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

/// The frame's impact read (answering the impact read of
/// [`crate::form::tests::impact_read`]), the impact stores and the frame's
/// watch on read again; no screen draws a form.
#[component]
fn ReloadHarness() -> Element {
    let probe = use_context::<FrameProbe>();
    let latch = use_signal(FrameLatch::default);
    let triggers = ReadTriggers {
        revision: probe.revision,
        reload: probe.reload,
        active: Some(use_signal(|| true)),
    };
    let impact = crate::topic_frame::use_impact_read_from(
        "topic".into(),
        triggers,
        latch,
        |_topic: String, _minimum: Option<String>| async move {
            Ok(ideapot_wire::ReflectedReadWire::Ready {
                value: crate::form::tests::impact_read(),
                cursor: "c1".into(),
            })
        },
    );
    let agreement_revision = use_signal(|| 0_u64);
    let agreement = crate::topic_frame::use_panel_read(
        crate::topic_frame::FrameRead::Agreement,
        &[],
        "topic".into(),
        agreement_revision,
        probe.reload,
        latch,
        |_topic: String, _minimum: Option<String>| async move {
            Ok(ideapot_wire::ReflectedReadWire::Ready {
                value: decision_read(Some(open_reconsideration(1))),
                cursor: "a1".into(),
            })
        },
    );
    let forms = use_impact_forms(probe.revision, agreement_revision);
    use_impact_reload(forms, impact, agreement);
    use_hook(|| {
        // The judgment of objection 1 and the confirmation of reconsideration
        // 1 have been opened before.
        forms.judge.slot(number_key(1));
        forms.no_change.slot(number_key(1));
        let mut handed = probe.forms;
        handed.set(Some(forms));
    });
    let reload = impact.snapshot().map(|snapshot| snapshot.reload);
    let agreement_reload = agreement.snapshot().map(|snapshot| snapshot.reload);
    rsx! {
        p { "reload={reload:?} agreement={agreement_reload:?}" }
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_conflicted_judgment_is_discarded_on_read_again_while_the_screen_is_away() {
    let (mut dom, probe) = frame_dom(ReloadHarness, ());
    let first = settled(&mut dom).await;
    assert!(first.contains("reload=Some(0)"), "{first}");
    let forms = dom.in_runtime(|| *probe.forms.peek()).expect("the stores");
    let ctx = JudgeCtx {
        objection: 1,
        version: 2,
    };
    let model = dom.in_runtime(|| {
        let mut model = forms.judge.slot(number_key(1)).model;
        {
            let mut model = model.write();
            model.pin(&ctx);
            model.edit(JudgeEdit::Judgment(ScopeJudgmentWire::Reject));
            model.edit(JudgeEdit::Reason("Typed".into()));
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
        assert_eq!(model.peek().draft.reason, "Typed");
        assert!(model.peek().retry.conflicted);
    });
    // The header's read again, with no screen drawing the form: the frame
    // discards the conflicted judgment; the next touch starts from the read.
    dom.in_runtime(|| {
        let mut reload = probe.reload;
        reload += 1;
    });
    let after = settled(&mut dom).await;
    assert!(after.contains("reload=Some(1)"), "{after}");
    dom.in_runtime(|| {
        let model = model.peek();
        assert_eq!(model.draft, JudgeDraft::default());
        assert!(model.following);
        assert_eq!(model.status, None);
        assert_eq!(model.retry.request, None);
        assert_eq!(model.shown(&ctx).version, 2);
    });
}

/// A read of the frame that never answers (the stores alone are tested).
fn unanswered<W>(
    _topic: String,
    _minimum: Option<String>,
) -> std::future::Pending<Result<ideapot_wire::ReflectedReadWire<W>, ServerFnError>> {
    std::future::pending()
}

/// The impact stores among the frame's others and the frame's one reaction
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
    let forms = use_impact_forms(probe.revision, agreement_revision);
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
        impact_forms: forms,
        artifact_forms: crate::artifact_forms::use_artifact_forms(probe.revision),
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
fn a_coded_refusal_clears_every_impact_draft() {
    let (mut dom, probe) = frame_dom(StoresHarness, ());
    settle(&mut dom);
    let forms = dom.in_runtime(|| *probe.forms.peek()).expect("the stores");
    let (raise, judge) = dom.in_runtime(|| {
        (
            forms.raise.slot(Uuid::nil()),
            forms.judge.slot(number_key(1)),
        )
    });
    let (register, progress, judgment) = dom.in_runtime(|| {
        (
            forms.register.slot(Uuid::nil()),
            forms.progress.slot(progress_key(1, true)),
            forms.judgment.slot(number_key(1)),
        )
    });
    let no_change = dom.in_runtime(|| forms.no_change.slot(number_key(1)));
    let generations = dom.in_runtime(|| {
        // A typed objection whose outcome is unknown; an open judgment in
        // flight; a confirmed objection's sentence; the screen was left.
        let (mut raised, mut judged) = (raise.model, judge.model);
        raised.write().pin(&());
        raised
            .write()
            .edit(RaiseEdit::Impact("Runs the rollout".into()));
        raised.write().edit(RaiseEdit::Reason("Operates".into()));
        let _ = sent(raised.write().submit(topic()));
        let generation = raised.peek().generation;
        let _ = raised.write().settle(generation, Err(lost()));
        assert!(raised.peek().unsettled());
        let ctx = JudgeCtx {
            objection: 1,
            version: 2,
        };
        judged.write().pin(&ctx);
        judged
            .write()
            .edit(JudgeEdit::Judgment(ScopeJudgmentWire::Accept));
        judged.write().edit(JudgeEdit::Reason("Why".into()));
        let _ = sent(judged.write().submit(topic()));
        let mut open = judge.on_demand;
        open.write().opened();
        record_receipt(
            forms.receipts,
            ImpactFormKind::Raise,
            Uuid::nil(),
            ImpactReceipt::Objection(result(1, 1, None)),
        );
        let mut away = raise.on_demand;
        away.write().left();
        // A typed registration, a completion note in flight and a judgment
        // on an execution whose outcome is unknown.
        let (mut registered, mut noted, mut stated) =
            (register.model, progress.model, judgment.model);
        registered.write().pin(&RegisterCtx {
            official_version: 1,
        });
        registered.write().edit(RegisterEdit::Name("Pilot".into()));
        noted.write().pin(&ProgressCtx {
            number: 1,
            version: 2,
            completes: true,
        });
        noted.write().edit("Done".into());
        let _ = sent(noted.write().submit(topic()));
        let ctx = judgment_ctx(2, &all_judgments());
        stated.write().pin(&ctx);
        for edit in judgment_edits(ExecutionJudgmentWire::Stop) {
            stated.write().edit(edit);
        }
        let _ = sent(stated.write().submit(topic()));
        let generation = stated.peek().generation;
        let _ = stated.write().settle(generation, Err(lost()));
        record_receipt(
            forms.receipts,
            ImpactFormKind::Judgment,
            number_key(1),
            ImpactReceipt::Execution(execution_result(1, 3, None)),
        );
        // A no-change confirmation whose outcome is unknown, and the
        // receipt of an earlier one.
        let mut confirming = no_change.model;
        confirming.write().pin(&no_change_ctx(1, 9));
        confirming.write().edit("Mirrored elsewhere".into());
        let _ = sent(confirming.write().submit(topic()));
        let generation = confirming.peek().generation;
        let _ = confirming.write().settle(generation, Err(lost()));
        record_receipt(
            forms.receipts,
            ImpactFormKind::NoChange,
            number_key(1),
            ImpactReceipt::NoChange(no_change_result(1, false)),
        );
        let generations = (
            raised.peek().generation,
            judged.peek().generation,
            noted.peek().generation,
        );
        generations
    });
    // Positive control: nothing is refused yet, the drafts are there.
    assert!(dioxus_ssr::render(&dom).contains("refusal=None"));
    dom.in_runtime(|| {
        assert_eq!(raise.model.peek().draft.impact, "Runs the rollout");
        assert_eq!(judge.model.peek().draft.reason, "Why");
        assert_eq!(register.model.peek().draft.name, "Pilot");
        assert_eq!(progress.model.peek().draft.note, "Done");
        assert!(judgment.model.peek().unsettled());
        assert!(no_change.model.peek().unsettled());
        assert_eq!(forms.receipts.peek().len(), 3);
    });
    // The frame's read again is answered with a coded refusal of the topic:
    // the frame's one reaction clears every impact store.
    dom.in_runtime(|| {
        let mut reload = probe.reload;
        reload += 1;
    });
    settle(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(html.contains("refusal=Some(TopicUnavailable)"), "{html}");
    dom.in_runtime(|| {
        let raised = raise.model.peek().clone();
        assert_eq!(raised.draft, RaiseDraft::default());
        assert_eq!(raised.retry.request, None);
        assert_eq!(raised.status, None);
        assert!(!raised.unsettled());
        let judged = judge.model.peek().clone();
        assert_eq!(judged.draft, JudgeDraft::default());
        assert_eq!(judged.retry.request, None);
        assert!(!judged.unsettled());
        assert!(!judge.on_demand.peek().open);
        assert_eq!(register.model.peek().draft, RegisterDraft::default());
        assert_eq!(progress.model.peek().draft, ProgressDraft::default());
        assert_eq!(progress.model.peek().retry.request, None);
        assert_eq!(judgment.model.peek().draft, JudgmentDraft::default());
        assert!(!judgment.model.peek().unsettled());
        assert_eq!(no_change.model.peek().draft, NoChangeDraft::default());
        assert!(!no_change.model.peek().unsettled());
        assert!(forms.receipts.peek().is_empty());
        // Leaving the screen is not forgotten by the refusal.
        assert!(raise.on_demand.peek().away);
        // A late answer of a request sent before the refusal settles nothing.
        let mut raised = raise.model;
        assert!(raised
            .write()
            .settle(generations.0, Ok(result(1, 1, None)))
            .is_none());
        let mut judged = judge.model;
        assert!(judged
            .write()
            .settle(generations.1, Ok(result(1, 3, None)))
            .is_none());
        let mut noted = progress.model;
        assert!(noted
            .write()
            .settle(generations.2, Ok(execution_result(1, 3, None)))
            .is_none());
    });
}

// ── The forms in their places ──────────────────────────────────────────────

#[derive(Clone, Copy)]
struct Reading(Signal<ImpactReviewWire>);

/// The participation scope section on the frame's state, drawn from the read
/// in [`Reading`].
#[component]
fn ScopeHarness() -> Element {
    let probe = use_context::<FrameProbe>();
    let reading = use_context::<Reading>().0;
    let frame = crate::test_support::provide_frame(&fixtures::topic_data(vec![]));
    use_hook(|| {
        let mut handed = probe.forms;
        handed.set(Some(frame.impact_forms));
    });
    let data = Rc::new(reading());
    rsx! {
        crate::participation_scope::ScopeSection {
            topic_id: topic(),
            scope: data.scope.clone(),
            reads: impact_reads(data.clone(), None),
            reload_generation: 0,
        }
    }
}

#[test]
fn an_unconfirmed_raise_stays_offered_after_the_read_shows_the_open_objection() {
    let mut dom = VirtualDom::new(ScopeHarness);
    crate::test_support::provide_frame_roots(&mut dom);
    let probe = dom.in_scope(ScopeId::ROOT, || FrameProbe {
        reload: Signal::new(0),
        revision: Signal::new(0),
        forms: Signal::new(None),
    });
    dom.provide_root_context(probe);
    let reading = dom.in_scope(ScopeId::ROOT, || {
        Reading(Signal::new(scope_read(true, None, vec![])))
    });
    dom.provide_root_context(reading);
    dom.rebuild_in_place();
    settle(&mut dom);
    let forms = dom.in_runtime(|| *probe.forms.peek()).expect("the stores");
    let base = "raise-scope-objection";
    let html = dioxus_ssr::render(&dom);
    assert!(html.contains(&format!("id=\"{base}-toggle\"")), "{html}");
    assert!(!html.contains("scope-objection-open"), "{html}");
    // The member objects; the answer is lost.
    let raise = dom.in_runtime(|| forms.raise.slot(Uuid::nil()));
    let first = dom.in_runtime(|| {
        let (mut model, mut open) = (raise.model, raise.on_demand);
        open.write().opened();
        model.write().pin(&());
        model
            .write()
            .edit(RaiseEdit::Impact("Runs the rollout".into()));
        model.write().edit(RaiseEdit::Reason("Operates".into()));
        let first = sent(model.write().submit(topic()));
        let generation = model.peek().generation;
        let _ = model.write().settle(generation, Err(lost()));
        first
    });
    // It was recorded: the next read shows the member's open objection and
    // no longer lets them object.
    let recorded = scope_read(false, Some(1), vec![objection(1, 1, "consultant")]);
    dom.in_runtime(|| {
        let mut reading = reading.0;
        reading.set(recorded.clone());
    });
    settle(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(
        html.contains("<p id=\"scope-objection-open\">Your participation objection 1 is open.</p>"),
        "{html}"
    );
    // The opening button, the open form, its inputs and its unknown line stay.
    let opener = between(&html, &format!("id=\"{base}-toggle\""), ">");
    assert!(opener.contains("aria-expanded=\"true\""), "{opener}");
    let status = between(&html, &format!("id=\"{base}-status\""), "</p>");
    assert!(status.contains(&*en().get(Msg::FormUnknown)), "{status}");
    assert!(
        html.contains("id=\"raise-scope-objection-impact\" class=\"input-control__field\" value=\"Runs the rollout\""),
        "{html}"
    );
    // A changed input is not sent; restored, the same request goes again.
    let again = dom.in_runtime(|| {
        let mut model = raise.model;
        model
            .write()
            .edit(RaiseEdit::Impact("Runs the pilot".into()));
        assert_eq!(model.write().submit(topic()), Submission::Edited);
        assert_eq!(model.peek().status, Some(FormStatus::UnconfirmedEdited));
        model
            .write()
            .edit(RaiseEdit::Impact("Runs the rollout".into()));
        let again = sent(model.write().submit(topic()));
        again
    });
    assert_eq!(again, first);
    // The frame settles the answer: confirmed, the opening button goes and
    // the success sentence says what the server recorded.
    dom.in_scope(ScopeId::ROOT, || {
        let generation = raise.model.peek().generation;
        forms.raise.answered(
            Uuid::nil(),
            generation,
            base,
            &again,
            Ok(result(1, 1, None)),
        );
    });
    settle(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert_eq!(
        dom.in_runtime(|| forms
            .receipts
            .peek()
            .get(&(ImpactFormKind::Raise, Uuid::nil()))
            .cloned()),
        Some(ImpactReceipt::Objection(result(1, 1, None)))
    );
    assert!(!html.contains(&format!("id=\"{base}-toggle\"")), "{html}");
    assert!(
        html.contains("Participation objection 1 recorded. The participation scope is unchanged until the topic owner, you and every related member state the same judgment."),
        "{html}"
    );
}

// ── The server's sentences ─────────────────────────────────────────────────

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

#[component]
fn RaiseViewHarness(issues: Vec<Issue<RaiseField>>, status: Option<FormStatus>) -> Element {
    rsx! {
        RaiseObjectionView {
            base: "raise-scope-objection",
            draft: RaiseDraft::default(),
            issues: Issues::new(issues),
            status,
            busy: false,
        }
    }
}

#[component]
fn JudgeViewHarness(issues: Vec<Issue<JudgeField>>, status: Option<FormStatus>) -> Element {
    rsx! {
        JudgeObjectionView {
            base: "judge-scope-objection-1",
            number: 1,
            draft: JudgeDraft::default(),
            issues: Issues::new(issues),
            status,
            busy: false,
        }
    }
}

#[component]
fn RegisterViewHarness(issues: Vec<Issue<RegisterField>>, status: Option<FormStatus>) -> Element {
    rsx! {
        RegisterExecutionView {
            base: "register-execution",
            assignable: vec!["tracer_observer".to_owned(), "tracer_owner".to_owned()],
            draft: RegisterDraft {
                official_version: 1,
                ..RegisterDraft::default()
            },
            issues: Issues::new(issues),
            status,
            busy: false,
        }
    }
}

#[component]
fn ProgressViewHarness(
    completes: bool,
    issues: Vec<Issue<ProgressField>>,
    status: Option<FormStatus>,
) -> Element {
    let base = if completes {
        "record-completion-1"
    } else {
        "record-progress-1"
    };
    rsx! {
        ProgressView {
            base,
            draft: note_draft(completes, ""),
            issues: Issues::new(issues),
            status,
            busy: false,
        }
    }
}

#[component]
fn JudgmentViewHarness(issues: Vec<Issue<JudgmentField>>, status: Option<FormStatus>) -> Element {
    rsx! {
        ExecutionJudgmentView {
            base: "state-judgment-1",
            draft: judgment_draft(&all_judgments(), None, "", "", ""),
            issues: Issues::new(issues),
            status,
            busy: false,
        }
    }
}

fn render<P: Clone + 'static, M: 'static>(
    root: impl dioxus::dioxus_core::ComponentFunction<P, M>,
    props: P,
) -> String {
    let mut dom = VirtualDom::new_with_props(root, props);
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

/// The objection form drawn with the server's `message` on `field`.
fn linked_on_raise(field: RaiseField, message: &str) -> bool {
    let html = render(
        RaiseViewHarness,
        RaiseViewHarnessProps {
            issues: vec![Issue {
                field,
                message: Msg::ServerSentence(message.into()),
            }],
            status: Some(FormStatus::Rejected(message.into())),
        },
    );
    linked(&html, &field.id("raise-scope-objection"), message)
}

/// The judgment form drawn with the server's `message` on `field`.
fn linked_on_judge(field: JudgeField, message: &str) -> bool {
    let html = render(
        JudgeViewHarness,
        JudgeViewHarnessProps {
            issues: vec![Issue {
                field,
                message: Msg::ServerSentence(message.into()),
            }],
            status: Some(FormStatus::Rejected(message.into())),
        },
    );
    linked(&html, &field.id("judge-scope-objection-1"), message)
}

/// The registration drawn with the server's `message` on `field`.
fn linked_on_register(field: RegisterField, message: &str) -> bool {
    let html = render(
        RegisterViewHarness,
        RegisterViewHarnessProps {
            issues: vec![Issue {
                field,
                message: Msg::ServerSentence(message.into()),
            }],
            status: Some(FormStatus::Rejected(message.into())),
        },
    );
    linked(&html, &field.id("register-execution"), message)
}

/// The progress (`completes = false`) or completion note drawn with the
/// server's `message` on its note.
fn linked_on_note(completes: bool, message: &str) -> bool {
    let base = if completes {
        "record-completion-1"
    } else {
        "record-progress-1"
    };
    let html = render(
        ProgressViewHarness,
        ProgressViewHarnessProps {
            completes,
            issues: vec![Issue {
                field: ProgressField::Note,
                message: Msg::ServerSentence(message.into()),
            }],
            status: Some(FormStatus::Rejected(message.into())),
        },
    );
    linked(
        &html,
        &ProgressSpec::field_id(ProgressField::Note, base),
        message,
    )
}

/// The judgment on an execution drawn with the server's `message` on
/// `field`.
fn linked_on_judgment(field: JudgmentField, message: &str) -> bool {
    let html = render(
        JudgmentViewHarness,
        JudgmentViewHarnessProps {
            issues: vec![Issue {
                field,
                message: Msg::ServerSentence(message.into()),
            }],
            status: Some(FormStatus::Rejected(message.into())),
        },
    );
    linked(&html, &field.id("state-judgment-1"), message)
}

/// The no-change confirmation of reconsideration 1 drawn with the server's
/// `message` on its reason.
fn linked_on_no_change(message: &str) -> bool {
    let html = render(
        NoChangeViewHarness,
        NoChangeViewHarnessProps {
            issues: vec![Issue {
                field: NoChangeField::Reason,
                message: Msg::ServerSentence(message.into()),
            }],
            status: Some(FormStatus::Rejected(message.into())),
        },
    );
    linked(
        &html,
        &NoChangeSpec::field_id(NoChangeField::Reason, "confirm-no-change-1"),
        message,
    )
}

#[component]
fn NoChangeViewHarness(issues: Vec<Issue<NoChangeField>>, status: Option<FormStatus>) -> Element {
    rsx! {
        NoChangeView {
            base: "confirm-no-change-1",
            draft: NoChangeDraft {
                reconsideration: 1,
                topic_version: 9,
                reason: String::new(),
            },
            issues: Issues::new(issues),
            status,
            busy: false,
        }
    }
}

/// A drafted note of execution 1 (`completes`: the completion's).
fn note_draft(completes: bool, note: &str) -> ProgressDraft {
    ProgressDraft {
        number: 1,
        version: 2,
        completes,
        note: note.into(),
    }
}

/// The control each S-09 form ties the server's `message` to, in the order
/// objection, objection judgment, registration, progress note, completion
/// note, execution judgment, no-change confirmation; `None` where the form
/// does not map it.
fn mapped_controls(message: &str) -> [Option<String>; 7] {
    [
        RaiseObjectionSpec::server_field(message).map(|field| field.id("raise-scope-objection")),
        JudgeObjectionSpec::server_field(message).map(|field| field.id("judge-scope-objection-1")),
        RegisterExecutionSpec::server_field(message).map(|field| field.id("register-execution")),
        ProgressSpec::server_field_in(&note_draft(false, ""), message)
            .map(|field| ProgressSpec::field_id(field, "record-progress-1")),
        ProgressSpec::server_field_in(&note_draft(true, ""), message)
            .map(|field| ProgressSpec::field_id(field, "record-completion-1")),
        ExecutionJudgmentSpec::server_field(message).map(|field| field.id("state-judgment-1")),
        NoChangeSpec::server_field(message)
            .map(|field| NoChangeSpec::field_id(field, "confirm-no-change-1")),
    ]
}

/// For each S-09 form that maps `message` (in [`mapped_controls`]' order):
/// whether it shows it on the field's control. `None` where the form does
/// not map it.
fn linked_per_form(message: &str) -> [Option<bool>; 7] {
    [
        RaiseObjectionSpec::server_field(message).map(|field| linked_on_raise(field, message)),
        JudgeObjectionSpec::server_field(message).map(|field| linked_on_judge(field, message)),
        RegisterExecutionSpec::server_field(message)
            .map(|field| linked_on_register(field, message)),
        ProgressSpec::server_field_in(&note_draft(false, ""), message)
            .map(|_| linked_on_note(false, message)),
        ProgressSpec::server_field_in(&note_draft(true, ""), message)
            .map(|_| linked_on_note(true, message)),
        ExecutionJudgmentSpec::server_field(message)
            .map(|field| linked_on_judgment(field, message)),
        NoChangeSpec::server_field(message).map(|_| linked_on_no_change(message)),
    ]
}

/// Whether the server's `message` shows on every S-09 form that maps it, and
/// on at least one.
pub(crate) fn server_message_is_linked(message: &str) -> bool {
    let found = linked_per_form(message);
    found.iter().flatten().any(|linked| *linked) && found.iter().flatten().all(|linked| *linked)
}

/// Every S-09 server sentence a form maps, written out form by form (in
/// [`mapped_controls`]' order): the control it is shown on.
fn expected_mappings() -> Vec<(&'static str, [Option<&'static str>; 7])> {
    let raise = |control| [Some(control), None, None, None, None, None, None];
    let register = |control| [None, None, Some(control), None, None, None, None];
    let judgment = |control| [None, None, None, None, None, Some(control), None];
    let no_change = |control| [None, None, None, None, None, None, Some(control)];
    // A reason sentence: the objection's (when it maps it), the objection
    // judgment's, the execution judgment's and the no-change
    // confirmation's (when it maps it).
    let reason = |raise, confirmation| {
        [
            raise,
            Some("judge-scope-objection-1-reason"),
            None,
            None,
            None,
            Some("state-judgment-1-reason"),
            confirmation,
        ]
    };
    let notes = [
        None,
        None,
        None,
        Some("record-progress-1-note"),
        Some("record-completion-1-note"),
        None,
        None,
    ];
    vec![
        (
            "Describe how the decision affects you.",
            raise("raise-scope-objection-impact"),
        ),
        (
            "Remove control characters from the impact.",
            raise("raise-scope-objection-impact"),
        ),
        (
            "Keep the impact to 1000 characters or fewer.",
            raise("raise-scope-objection-impact"),
        ),
        (
            "Explain why you should take part in the decision.",
            raise("raise-scope-objection-reason"),
        ),
        (
            "Remove control characters from the reason.",
            reason(
                Some("raise-scope-objection-reason"),
                Some("confirm-no-change-1-reason"),
            ),
        ),
        (
            "Keep the reason to 1000 characters or fewer.",
            reason(
                Some("raise-scope-objection-reason"),
                Some("confirm-no-change-1-reason"),
            ),
        ),
        ("Give a reason for your judgment.", reason(None, None)),
        ("Name the execution.", register("register-execution-name")),
        (
            "Keep the execution name on one line.",
            register("register-execution-name"),
        ),
        (
            "Keep the execution name to 120 characters or fewer.",
            register("register-execution-name"),
        ),
        (
            "Describe the execution.",
            register("register-execution-description"),
        ),
        (
            "Remove control characters from the description.",
            register("register-execution-description"),
        ),
        (
            "Keep the description to 2000 characters or fewer.",
            register("register-execution-description"),
        ),
        (
            "Choose a related member as the assignee.",
            register("register-execution-assignee"),
        ),
        (
            "Write a progress note.",
            [
                None,
                None,
                None,
                Some("record-progress-1-note"),
                None,
                None,
                None,
            ],
        ),
        (
            "Write a completion note.",
            [
                None,
                None,
                None,
                None,
                Some("record-completion-1-note"),
                None,
                None,
            ],
        ),
        ("Remove control characters from the note.", notes),
        ("Keep the note to 1000 characters or fewer.", notes),
        (
            "State the risk and conditions for this judgment.",
            judgment("state-judgment-1-conditions"),
        ),
        (
            "Remove control characters from the risk and conditions.",
            judgment("state-judgment-1-conditions"),
        ),
        (
            "Keep the risk and conditions to 1000 characters or fewer.",
            judgment("state-judgment-1-conditions"),
        ),
        (
            "State when this judgment should be reviewed.",
            judgment("state-judgment-1-review-condition"),
        ),
        (
            "Remove control characters from the review condition.",
            judgment("state-judgment-1-review-condition"),
        ),
        (
            "Keep the review condition to 500 characters or fewer.",
            judgment("state-judgment-1-review-condition"),
        ),
        (
            "A halted execution can only be stopped or resumed.",
            judgment("state-judgment-1-judgment"),
        ),
        (
            "A stopped execution can only be kept stopped or resumed.",
            judgment("state-judgment-1-judgment"),
        ),
        (
            "Only a stopped execution can be resumed.",
            judgment("state-judgment-1-judgment"),
        ),
        (
            "Give a reason why no change is needed.",
            no_change("confirm-no-change-1-reason"),
        ),
    ]
}

/// The table's S-09 rows, written out in its order: a reason sentence once
/// for an objection's reason, once for its judgment's and once for an
/// execution judgment's (and once for a no-change confirmation's, with its
/// own sentence); a note sentence once for each note.
fn expected_rows() -> Vec<(&'static str, &'static str)> {
    vec![
        (
            "Describe how the decision affects you.",
            crate::machine_text::SCOPE_OBJECTION_IMPACT,
        ),
        (
            "Remove control characters from the impact.",
            crate::machine_text::SCOPE_OBJECTION_IMPACT,
        ),
        (
            "Keep the impact to 1000 characters or fewer.",
            crate::machine_text::SCOPE_OBJECTION_IMPACT,
        ),
        (
            "Explain why you should take part in the decision.",
            crate::machine_text::SCOPE_OBJECTION_REASON,
        ),
        (
            "Remove control characters from the reason.",
            crate::machine_text::SCOPE_OBJECTION_REASON,
        ),
        (
            "Keep the reason to 1000 characters or fewer.",
            crate::machine_text::SCOPE_OBJECTION_REASON,
        ),
        (
            "Give a reason for your judgment.",
            crate::machine_text::SCOPE_OBJECTION_JUDGE_REASON,
        ),
        (
            "Remove control characters from the reason.",
            crate::machine_text::SCOPE_OBJECTION_JUDGE_REASON,
        ),
        (
            "Keep the reason to 1000 characters or fewer.",
            crate::machine_text::SCOPE_OBJECTION_JUDGE_REASON,
        ),
        ("Name the execution.", crate::machine_text::EXECUTION_NAME),
        (
            "Keep the execution name on one line.",
            crate::machine_text::EXECUTION_NAME,
        ),
        (
            "Keep the execution name to 120 characters or fewer.",
            crate::machine_text::EXECUTION_NAME,
        ),
        (
            "Describe the execution.",
            crate::machine_text::EXECUTION_DESCRIPTION,
        ),
        (
            "Remove control characters from the description.",
            crate::machine_text::EXECUTION_DESCRIPTION,
        ),
        (
            "Keep the description to 2000 characters or fewer.",
            crate::machine_text::EXECUTION_DESCRIPTION,
        ),
        (
            "Choose a related member as the assignee.",
            crate::machine_text::EXECUTION_ASSIGNEE,
        ),
        (
            "Write a progress note.",
            crate::machine_text::EXECUTION_PROGRESS_NOTE,
        ),
        (
            "Write a completion note.",
            crate::machine_text::EXECUTION_COMPLETION_NOTE,
        ),
        (
            "Remove control characters from the note.",
            crate::machine_text::EXECUTION_PROGRESS_NOTE,
        ),
        (
            "Remove control characters from the note.",
            crate::machine_text::EXECUTION_COMPLETION_NOTE,
        ),
        (
            "Keep the note to 1000 characters or fewer.",
            crate::machine_text::EXECUTION_PROGRESS_NOTE,
        ),
        (
            "Keep the note to 1000 characters or fewer.",
            crate::machine_text::EXECUTION_COMPLETION_NOTE,
        ),
        (
            "Give a reason for your judgment.",
            crate::machine_text::EXECUTION_REASON,
        ),
        (
            "Remove control characters from the reason.",
            crate::machine_text::EXECUTION_REASON,
        ),
        (
            "Keep the reason to 1000 characters or fewer.",
            crate::machine_text::EXECUTION_REASON,
        ),
        (
            "State the risk and conditions for this judgment.",
            crate::machine_text::EXECUTION_CONDITIONS,
        ),
        (
            "Remove control characters from the risk and conditions.",
            crate::machine_text::EXECUTION_CONDITIONS,
        ),
        (
            "Keep the risk and conditions to 1000 characters or fewer.",
            crate::machine_text::EXECUTION_CONDITIONS,
        ),
        (
            "State when this judgment should be reviewed.",
            crate::machine_text::EXECUTION_REVIEW_CONDITION,
        ),
        (
            "Remove control characters from the review condition.",
            crate::machine_text::EXECUTION_REVIEW_CONDITION,
        ),
        (
            "Keep the review condition to 500 characters or fewer.",
            crate::machine_text::EXECUTION_REVIEW_CONDITION,
        ),
        (
            "A halted execution can only be stopped or resumed.",
            crate::machine_text::EXECUTION_JUDGMENT,
        ),
        (
            "A stopped execution can only be kept stopped or resumed.",
            crate::machine_text::EXECUTION_JUDGMENT,
        ),
        (
            "Only a stopped execution can be resumed.",
            crate::machine_text::EXECUTION_JUDGMENT,
        ),
        (
            "Give a reason why no change is needed.",
            crate::machine_text::RECONSIDERATION_REASON,
        ),
        (
            "Remove control characters from the reason.",
            crate::machine_text::RECONSIDERATION_REASON,
        ),
        (
            "Keep the reason to 1000 characters or fewer.",
            crate::machine_text::RECONSIDERATION_REASON,
        ),
    ]
}

#[test]
fn every_s09_server_sentence_has_its_explicit_form_and_field() {
    // The client's rules say what the server says.
    for (rule, sentence) in [
        (
            Msg::ScopeImpactRequired,
            "Describe how the decision affects you.",
        ),
        (
            Msg::ScopeImpactControl,
            "Remove control characters from the impact.",
        ),
        (
            Msg::ScopeImpactTooLong,
            "Keep the impact to 1000 characters or fewer.",
        ),
        (
            Msg::ScopeReasonRequired,
            "Explain why you should take part in the decision.",
        ),
        (
            Msg::ReasonControl,
            "Remove control characters from the reason.",
        ),
        (
            Msg::ReasonTooLong,
            "Keep the reason to 1000 characters or fewer.",
        ),
        (
            Msg::JudgmentReasonRequired,
            "Give a reason for your judgment.",
        ),
        (Msg::ExecutionNameRequired, "Name the execution."),
        (
            Msg::ExecutionNameOneLine,
            "Keep the execution name on one line.",
        ),
        (
            Msg::ExecutionNameTooLong,
            "Keep the execution name to 120 characters or fewer.",
        ),
        (Msg::ExecutionDescriptionRequired, "Describe the execution."),
        (
            Msg::ExecutionDescriptionControl,
            "Remove control characters from the description.",
        ),
        (
            Msg::ExecutionDescriptionTooLong,
            "Keep the description to 2000 characters or fewer.",
        ),
        (
            Msg::AssigneeRequired,
            "Choose a related member as the assignee.",
        ),
        (Msg::ProgressNoteRequired, "Write a progress note."),
        (Msg::CompletionNoteRequired, "Write a completion note."),
        (Msg::NoteControl, "Remove control characters from the note."),
        (
            Msg::NoteTooLong,
            "Keep the note to 1000 characters or fewer.",
        ),
        (
            Msg::ConditionsRequired,
            "State the risk and conditions for this judgment.",
        ),
        (
            Msg::ConditionsControl,
            "Remove control characters from the risk and conditions.",
        ),
        (
            Msg::ConditionsTooLong,
            "Keep the risk and conditions to 1000 characters or fewer.",
        ),
        (
            Msg::ReviewConditionRequired,
            "State when this judgment should be reviewed.",
        ),
        (
            Msg::ReviewConditionControl,
            "Remove control characters from the review condition.",
        ),
        (
            Msg::ReviewConditionTooLong,
            "Keep the review condition to 500 characters or fewer.",
        ),
        (
            Msg::NoChangeReasonRequired,
            "Give a reason why no change is needed.",
        ),
    ] {
        assert_eq!(en().get(rule), sentence);
    }
    for (message, controls) in expected_mappings() {
        assert_eq!(
            mapped_controls(message),
            controls.map(|control| control.map(str::to_owned)),
            "{message}"
        );
        // And the drawn control of each mapping form shows it.
        assert_eq!(
            linked_per_form(message),
            controls.map(|control| control.map(|_| true)),
            "{message}"
        );
    }
    // The table's S-09 rows are exactly these, no more and no fewer.
    let names = [
        crate::machine_text::SCOPE_OBJECTION_IMPACT,
        crate::machine_text::SCOPE_OBJECTION_REASON,
        crate::machine_text::SCOPE_OBJECTION_JUDGMENT,
        crate::machine_text::SCOPE_OBJECTION_JUDGE_REASON,
        crate::machine_text::EXECUTION_NAME,
        crate::machine_text::EXECUTION_DESCRIPTION,
        crate::machine_text::EXECUTION_ASSIGNEE,
        crate::machine_text::EXECUTION_REVERSIBILITY,
        crate::machine_text::EXECUTION_PROGRESS_NOTE,
        crate::machine_text::EXECUTION_COMPLETION_NOTE,
        crate::machine_text::EXECUTION_JUDGMENT,
        crate::machine_text::EXECUTION_REASON,
        crate::machine_text::EXECUTION_CONDITIONS,
        crate::machine_text::EXECUTION_REVIEW_CONDITION,
        crate::machine_text::RECONSIDERATION_REASON,
    ];
    let rows: Vec<(&str, &str)> = crate::machine_text::SERVER_FIELD_ERRORS
        .iter()
        .filter(|(_, name)| names.contains(name))
        .copied()
        .collect();
    assert_eq!(rows, expected_rows());
    // No other sentence of the table is mapped by any of the forms (the
    // S-02, S-06 and other reasons among them: their names are not these
    // forms').
    let mapped: Vec<&str> = expected_mappings()
        .iter()
        .map(|(message, _)| *message)
        .collect();
    for (message, _) in crate::machine_text::SERVER_FIELD_ERRORS {
        if mapped.contains(message) {
            continue;
        }
        assert_eq!(linked_per_form(message), [None; 7], "{message}");
    }
    // A refusal without a field (a permission, a decided objection, an
    // execution's completion or state) is the status line's.
    for refusal in [
        "Only the topic owner, the objector and the related members judge a participation objection.",
        "You already have an open participation objection on this topic.",
        "This participation objection is already decided.",
        "Choose Accept or Reject.",
        "Only related members can register executions.",
        "Register executions after the decision is official.",
        "Only related members and the assignee can record progress.",
        "Only the topic owner and related members can state a judgment on an execution.",
        "This execution is complete.",
        "This execution is stopped. Progress and completion are recorded again only after every required judge states Resume.",
        "This execution is halted pending a joint judgment. Progress and completion are recorded again only after every required judge states Resume.",
        "Choose a judgment.",
        "Choose whether the execution can be reversed.",
        "Only a person can confirm that no change is needed.",
        "Only related members can confirm that no change is needed.",
        "There is no open reconsideration to confirm.",
        "You already confirmed at this topic version that no change is needed.",
    ] {
        assert_eq!(linked_per_form(refusal), [None; 7], "{refusal}");
    }
    // Negative controls: sentences that are not exactly the server's are tied
    // to nothing, and the check finds a control without the sentence.
    for near in [
        "Describe how the decision affects you",
        "Give a reason for your judgment",
        "A reason is required",
        "Reason is required",
        "Write a progress note",
        "Name the execution",
        "Give a reason why no change is needed",
    ] {
        assert_eq!(linked_per_form(near), [None; 7], "{near}");
        assert!(!server_message_is_linked(near), "{near}");
    }
    let without = render(
        RaiseViewHarness,
        RaiseViewHarnessProps {
            issues: vec![],
            status: None,
        },
    );
    assert!(!linked(
        &without,
        "raise-scope-objection-impact",
        "Describe how the decision affects you."
    ));
}

// ── The forms as drawn ─────────────────────────────────────────────────────

#[test]
fn the_forms_are_named_described_and_report_their_problems_on_their_controls() {
    let html = render(
        RaiseViewHarness,
        RaiseViewHarnessProps {
            issues: vec![
                Issue {
                    field: RaiseField::Impact,
                    message: Msg::ScopeImpactRequired,
                },
                Issue {
                    field: RaiseField::Reason,
                    message: Msg::ScopeReasonRequired,
                },
            ],
            status: Some(FormStatus::Invalid(2)),
        },
    );
    let base = "raise-scope-objection";
    for (expected, in_html) in [
        (
            format!("<form id=\"{base}-form-element\" aria-label=\"Object to the participation scope\" aria-describedby=\"{base}-status\" novalidate"),
            true,
        ),
        (format!("id=\"{base}-impact\""), true),
        (format!("id=\"{base}-reason\""), true),
        (format!("<p id=\"{base}-note\" class=\"form-note\">{}</p>", en().get(Msg::RaiseScopeObjectionHelp)), true),
        ("Submit objection".to_owned(), true),
        ("Not submitted: 2 fields need attention.".to_owned(), true),
    ] {
        assert_eq!(html.contains(&expected), in_html, "{expected}: {html}");
    }
    assert!(linked(
        &html,
        &format!("{base}-impact"),
        "Describe how the decision affects you."
    ));
    assert!(linked(
        &html,
        &format!("{base}-reason"),
        "Explain why you should take part in the decision."
    ));

    let html = render(
        JudgeViewHarness,
        JudgeViewHarnessProps {
            issues: vec![
                Issue {
                    field: JudgeField::Judgment,
                    message: Msg::ScopeChooseJudgment,
                },
                Issue {
                    field: JudgeField::Reason,
                    message: Msg::JudgmentReasonRequired,
                },
            ],
            status: Some(FormStatus::Invalid(2)),
        },
    );
    let base = "judge-scope-objection-1";
    assert!(
        html.contains(&format!(
            "<form id=\"{base}-form-element\" aria-label=\"Judge objection 1\""
        )),
        "{html}"
    );
    // The group carries its problem; its radios are Accept and Reject, none
    // chosen in advance; the reason follows.
    assert!(linked(
        &html,
        &format!("{base}-judgment"),
        "Choose Accept or Reject."
    ));
    assert!(linked(
        &html,
        &format!("{base}-reason"),
        "Give a reason for your judgment."
    ));
    let group = between(
        &html,
        &format!("<fieldset id=\"{base}-judgment\""),
        "</fieldset>",
    );
    assert!(
        group.contains(&format!("id=\"{base}-judgment-accept\"")),
        "{group}"
    );
    assert!(
        group.contains(&format!("name=\"{base}-judgment\" value=\"accept\"")),
        "{group}"
    );
    assert!(
        group.contains(&format!("name=\"{base}-judgment\" value=\"reject\"")),
        "{group}"
    );
    assert!(!group.contains("checked"), "{group}");
    assert!(html.contains(&*en().get(Msg::JudgeObjectionHelp)), "{html}");
    assert!(!crate::test_support::has_uuid(&html), "{html}");
}

// ── Executions ─────────────────────────────────────────────────────────────

fn all_judgments() -> Vec<ExecutionJudgmentWire> {
    vec![
        ExecutionJudgmentWire::Maintain,
        ExecutionJudgmentWire::Restrict,
        ExecutionJudgmentWire::Stop,
        ExecutionJudgmentWire::Resume,
    ]
}

/// What a judgment on execution 1 at `version` reads, allowing `allowed`.
fn judgment_ctx(version: u64, allowed: &[ExecutionJudgmentWire]) -> JudgmentCtx {
    JudgmentCtx {
        number: 1,
        version,
        allowed: allowed.to_vec(),
    }
}

fn judgment_draft(
    allowed: &[ExecutionJudgmentWire],
    judgment: Option<ExecutionJudgmentWire>,
    reason: &str,
    conditions: &str,
    review_condition: &str,
) -> JudgmentDraft {
    JudgmentDraft {
        number: 1,
        version: 2,
        allowed: allowed.to_vec(),
        judgment,
        reason: reason.into(),
        conditions: conditions.into(),
        review_condition: review_condition.into(),
    }
}

/// A complete judgment `judgment` with its reason, conditions and review.
fn judgment_edits(judgment: ExecutionJudgmentWire) -> Vec<JudgmentEdit> {
    vec![
        JudgmentEdit::Judgment(judgment),
        JudgmentEdit::Reason("Keeps the pilot safe".into()),
        JudgmentEdit::Conditions("One team only".into()),
        JudgmentEdit::ReviewCondition("Monthly".into()),
    ]
}

fn execution_result(
    number: u64,
    version: u64,
    held: Option<ExecutionJudgmentWire>,
) -> ExecutionResultWire {
    ExecutionResultWire {
        number,
        version,
        held,
        cursor: "c".into(),
    }
}

fn register_draft(name: &str, description: &str, assignee: &str) -> RegisterDraft {
    RegisterDraft {
        official_version: 1,
        name: name.into(),
        description: description.into(),
        assignee: assignee.into(),
        reversibility: Some(ReversibilityWire::Reversible),
    }
}

#[test]
fn a_registration_reports_all_four_fields_at_once() {
    use RegisterField::{Assignee, Description, Name, Reversibility};
    // Nothing typed or chosen: the four problems at once, in field order,
    // with the server's sentences.
    assert_eq!(
        found(RegisterExecutionSpec::validate(&RegisterDraft::default())),
        vec![
            (Name, Msg::ExecutionNameRequired),
            (Description, Msg::ExecutionDescriptionRequired),
            (Assignee, Msg::AssigneeRequired),
            (Reversibility, Msg::ReversibilityRequired),
        ]
    );
    assert_eq!(en().get(Msg::ExecutionNameRequired), "Name the execution.");
    assert_eq!(
        en().get(Msg::ReversibilityRequired),
        "Choose whether the execution can be reversed."
    );
    let long_name = "n".repeat(121);
    let long_description = "d".repeat(2001);
    let exact_name = "n".repeat(120);
    let exact_description = format!("{}\n{}", "d".repeat(1000), "d".repeat(999));
    for (draft, expected) in [
        (
            register_draft(&long_name, &long_description, "tracer_owner"),
            vec![
                (Name, Msg::ExecutionNameTooLong),
                (Description, Msg::ExecutionDescriptionTooLong),
            ],
        ),
        (
            register_draft("Pilot\nrollout", "Bell\u{7}", "  "),
            vec![
                (Name, Msg::ExecutionNameOneLine),
                (Description, Msg::ExecutionDescriptionControl),
                (Assignee, Msg::AssigneeRequired),
            ],
        ),
        (
            register_draft(
                &format!("  {exact_name}  "),
                &exact_description,
                " tracer_owner ",
            ),
            vec![],
        ),
    ] {
        assert_eq!(
            found(RegisterExecutionSpec::validate(&draft)),
            expected,
            "{draft:?}"
        );
    }
    // The texts and the handle are sent trimmed, with the pinned official
    // version and the chosen reversibility.
    let ctx = RegisterCtx {
        official_version: 2,
    };
    let mut model = FormModel::<RegisterExecutionSpec>::default();
    model.pin(&ctx);
    for edit in [
        RegisterEdit::Name(format!("  {exact_name}  ")),
        RegisterEdit::Description(exact_description.clone()),
        RegisterEdit::Assignee(" tracer_owner ".into()),
        RegisterEdit::Reversibility("irreversible".into()),
    ] {
        model.edit(edit);
    }
    let request = sent(model.submit(topic()));
    assert_eq!(
        (
            request.official_version,
            request.name.as_str(),
            request.description.as_str(),
            request.assignee.as_str(),
            request.reversibility
        ),
        (
            2,
            exact_name.as_str(),
            exact_description.as_str(),
            "tracer_owner",
            ReversibilityWire::Irreversible
        )
    );
    // A value that is not one of the choices is no choice; nothing is sent
    // of a draft with problems, all of them counted.
    let mut model = FormModel::<RegisterExecutionSpec>::default();
    model.pin(&ctx);
    model.edit(RegisterEdit::Reversibility("sometimes".into()));
    assert_eq!(model.draft.reversibility, None);
    assert_eq!(model.submit(topic()), Submission::Invalid(Name));
    assert_eq!(model.status, Some(FormStatus::Invalid(4)));
    assert_eq!(model.retry.request, None);
}

#[test]
fn a_note_is_required_for_progress_and_completion() {
    use ProgressField::Note;
    assert_eq!(
        found(ProgressSpec::validate(&note_draft(false, " "))),
        vec![(Note, Msg::ProgressNoteRequired)]
    );
    assert_eq!(
        found(ProgressSpec::validate(&note_draft(true, ""))),
        vec![(Note, Msg::CompletionNoteRequired)]
    );
    assert_eq!(
        en().get(Msg::ProgressNoteRequired),
        "Write a progress note."
    );
    assert_eq!(
        en().get(Msg::CompletionNoteRequired),
        "Write a completion note."
    );
    let long = "x".repeat(1001);
    for (draft, expected) in [
        (
            note_draft(false, "tab\there"),
            vec![(Note, Msg::NoteControl)],
        ),
        (note_draft(true, &long), vec![(Note, Msg::NoteTooLong)]),
        (note_draft(false, &"x".repeat(1000)), vec![]),
    ] {
        assert_eq!(found(ProgressSpec::validate(&draft)), expected, "{draft:?}");
    }
    // A completion is a note that says so, against the pinned version.
    let mut model = FormModel::<ProgressSpec>::default();
    model.pin(&ProgressCtx {
        number: 1,
        version: 3,
        completes: true,
    });
    model.edit(" line\nline ".into());
    let request = sent(model.submit(topic()));
    assert_eq!(
        (
            request.number,
            request.version,
            request.completes,
            request.note.as_str()
        ),
        (1, 3, true, "line\nline")
    );
    // Each note takes only its own server sentences.
    let progress = note_draft(false, "");
    let completion = note_draft(true, "");
    assert_eq!(
        ProgressSpec::server_field_in(&progress, "Write a completion note."),
        None
    );
    assert_eq!(
        ProgressSpec::server_field_in(&completion, "Write a completion note."),
        Some(Note)
    );
    assert_eq!(
        ProgressSpec::server_field_in(&completion, "Write a progress note."),
        None
    );
    // The two forms of an execution never share a key, nor with another's.
    assert_ne!(progress_key(1, false), progress_key(1, true));
    assert_ne!(progress_key(1, true), progress_key(2, false));
    assert!(!completes_key(progress_key(3, false)));
    assert!(completes_key(progress_key(3, true)));
}

#[test]
fn conditions_are_required_except_for_stop() {
    use JudgmentField::{Conditions, Judgment, Reason, ReviewCondition};
    let all = all_judgments();
    // A Stop needs no risk and conditions; every other judgment does.
    assert_eq!(
        found(ExecutionJudgmentSpec::validate(&judgment_draft(
            &all,
            Some(ExecutionJudgmentWire::Stop),
            "r",
            " ",
            "w"
        ))),
        vec![]
    );
    for judgment in [
        ExecutionJudgmentWire::Maintain,
        ExecutionJudgmentWire::Restrict,
        ExecutionJudgmentWire::Resume,
    ] {
        assert_eq!(
            found(ExecutionJudgmentSpec::validate(&judgment_draft(
                &all,
                Some(judgment),
                "r",
                "",
                "w"
            ))),
            vec![(Conditions, Msg::ConditionsRequired)],
            "{judgment:?}"
        );
    }
    // Nothing chosen: the judgment, reason and review condition, at once.
    assert_eq!(
        found(ExecutionJudgmentSpec::validate(&judgment_draft(
            &all, None, "", "", ""
        ))),
        vec![
            (Judgment, Msg::ChooseJudgment),
            (Reason, Msg::JudgmentReasonRequired),
            (ReviewCondition, Msg::ReviewConditionRequired),
        ]
    );
    let (long_reason, long_conditions, long_review) =
        ("r".repeat(1001), "c".repeat(1001), "w".repeat(501));
    assert_eq!(
        found(ExecutionJudgmentSpec::validate(&judgment_draft(
            &all,
            Some(ExecutionJudgmentWire::Maintain),
            &long_reason,
            &long_conditions,
            &long_review
        ))),
        vec![
            (Reason, Msg::ReasonTooLong),
            (Conditions, Msg::ConditionsTooLong),
            (ReviewCondition, Msg::ReviewConditionTooLong),
        ]
    );
    assert_eq!(
        found(ExecutionJudgmentSpec::validate(&judgment_draft(
            &all,
            Some(ExecutionJudgmentWire::Maintain),
            "a\u{1b}",
            "b\u{0}",
            "c\rd"
        ))),
        vec![
            (Reason, Msg::ReasonControl),
            (Conditions, Msg::ConditionsControl),
            (ReviewCondition, Msg::ReviewConditionControl),
        ]
    );
    // Changing the judgment to Stop takes the conditions' problem away.
    let mut model = FormModel::<ExecutionJudgmentSpec>::default();
    model.pin(&judgment_ctx(2, &all));
    model.edit(JudgmentEdit::Judgment(ExecutionJudgmentWire::Maintain));
    model.edit(JudgmentEdit::Reason(" r ".into()));
    model.edit(JudgmentEdit::ReviewCondition("w".into()));
    assert_eq!(model.submit(topic()), Submission::Invalid(Conditions));
    model.edit(JudgmentEdit::Judgment(ExecutionJudgmentWire::Stop));
    assert_eq!(model.issues.message_of(Conditions), None);
    assert_eq!(model.status, None);
    // A Stop without conditions sends none; a Maintain sends them trimmed.
    let request = sent(model.submit(topic()));
    assert_eq!(
        (
            request.judgment,
            request.conditions,
            request.reason.as_str()
        ),
        (ExecutionJudgmentWire::Stop, None, "r")
    );
    let request = ExecutionJudgmentSpec::request(
        topic(),
        &judgment_draft(&all, Some(ExecutionJudgmentWire::Maintain), "r", " c ", "w"),
    );
    assert_eq!(request.conditions.as_deref(), Some("c"));
}

#[test]
fn a_judgment_keeps_the_allowed_choices_it_was_drafted_with() {
    use ExecutionJudgmentWire::{Maintain, Restrict, Resume, Stop};
    let before = judgment_ctx(2, &[Maintain, Restrict, Stop]);
    // A halt since: only Stop or Resume, at a later version.
    let after = judgment_ctx(3, &[Stop, Resume]);
    let mut model = FormModel::<ExecutionJudgmentSpec>::default();
    // Untouched, the draft is the read: it follows the allowed judgments.
    assert_eq!(model.shown(&before).allowed, vec![Maintain, Restrict, Stop]);
    assert_eq!(model.shown(&after).allowed, vec![Stop, Resume]);
    // The first touch pins the version and the choices drawn then; a later
    // read moves neither.
    model.pin(&before);
    for edit in judgment_edits(Maintain) {
        model.edit(edit);
    }
    let shown = model.shown(&after);
    assert_eq!(
        (shown.version, shown.allowed.clone(), shown.judgment),
        (2, vec![Maintain, Restrict, Stop], Some(Maintain))
    );
    let html = render(
        JudgmentDrawnHarness,
        JudgmentDrawnHarnessProps { draft: shown },
    );
    for value in ["maintain", "restrict", "stop"] {
        assert!(
            html.contains(&format!("id=\"state-judgment-1-judgment-{value}\"")),
            "{value}: {html}"
        );
    }
    assert!(!html.contains("judgment-resume"), "{html}");
    model.pin(&after);
    let request = sent(model.submit(topic()));
    assert_eq!(
        (request.version, request.judgment),
        (2, Maintain),
        "the pinned draft is sent; the server decides on the conflict"
    );
    // A judgment the pinned choices do not hold is no judgment.
    assert_eq!(
        found(ExecutionJudgmentSpec::validate(&judgment_draft(
            &[Stop, Resume],
            Some(Maintain),
            "r",
            "c",
            "w"
        ))),
        vec![(JudgmentField::Judgment, Msg::ChooseJudgment)]
    );
}

#[component]
fn JudgmentDrawnHarness(draft: JudgmentDraft) -> Element {
    rsx! {
        ExecutionJudgmentView {
            base: "state-judgment-1",
            draft,
            issues: Issues::none(),
            status: None,
            busy: false,
        }
    }
}

/// Sends `S` once from `typed` under `ctx` and loses the answer; then the
/// draft that `clear` makes (a choice cleared) sends nothing and says the
/// input changed, and restoring it sends the retained request again, byte
/// for byte.
fn cleared_is_an_edit<S: FormSpec>(
    ctx: &S::Ctx,
    typed: Vec<S::Edit>,
    clear: impl Fn(&mut FormModel<S>),
    restore: impl Fn(&mut FormModel<S>),
) where
    S::Request: PartialEq,
{
    let mut model = FormModel::<S>::default();
    model.pin(ctx);
    for edit in typed {
        model.edit(edit);
    }
    let first = sent(model.submit(topic()));
    let generation = model.generation;
    let _ = model.settle(generation, Err(lost()));
    assert_eq!(model.status, Some(FormStatus::Unknown));
    clear(&mut model);
    assert_eq!(model.submit(topic()), Submission::Edited, "{first:?}");
    assert_eq!(
        model.status,
        Some(FormStatus::UnconfirmedEdited),
        "{first:?}"
    );
    assert!(!model.retry.pending, "{first:?}: nothing is sent");
    restore(&mut model);
    let again = sent(model.submit(topic()));
    assert_eq!(again, first);
}

#[test]
fn a_cleared_choice_after_a_lost_answer_is_an_edit_not_the_same_request() {
    // Every value of each choice is sent once, so whatever a cleared choice
    // could be taken for is among them.
    let ctx = RegisterCtx {
        official_version: 1,
    };
    for reversibility in [
        ReversibilityWire::Reversible,
        ReversibilityWire::Irreversible,
        ReversibilityWire::Unclassified,
    ] {
        for assignee in ["tracer_observer", "tracer_owner"] {
            let typed = || {
                vec![
                    RegisterEdit::Name("Pilot".into()),
                    RegisterEdit::Description("Roll out".into()),
                    RegisterEdit::Assignee(assignee.into()),
                    RegisterEdit::Reversibility(reversibility_value(reversibility).into()),
                ]
            };
            cleared_is_an_edit::<RegisterExecutionSpec>(
                &ctx,
                typed(),
                |model| model.edit(RegisterEdit::Reversibility(String::new())),
                |model| {
                    model.edit(RegisterEdit::Reversibility(
                        reversibility_value(reversibility).into(),
                    ));
                },
            );
            cleared_is_an_edit::<RegisterExecutionSpec>(
                &ctx,
                typed(),
                |model| model.edit(RegisterEdit::Assignee(String::new())),
                |model| model.edit(RegisterEdit::Assignee(assignee.into())),
            );
        }
    }
    let all = all_judgments();
    for judgment in all.clone() {
        cleared_is_an_edit::<ExecutionJudgmentSpec>(
            &judgment_ctx(2, &all),
            judgment_edits(judgment),
            |model| model.draft.judgment = None,
            |model| model.edit(JudgmentEdit::Judgment(judgment)),
        );
    }
}

#[test]
fn confirmed_execution_commands_say_what_they_recorded() {
    let said = |kind, receipt: Option<ImpactReceipt>| {
        en().get(impact_outcome(en(), kind, receipt.as_ref(), None))
            .into_owned()
    };
    let receipt = |held| Some(ImpactReceipt::Execution(execution_result(4, 1, held)));
    assert_eq!(
        said(ImpactFormKind::Register, receipt(None)),
        "Execution 4 registered."
    );
    assert_eq!(
        said(ImpactFormKind::Progress, receipt(None)),
        "Progress recorded."
    );
    assert_eq!(
        said(ImpactFormKind::Completion, receipt(None)),
        "Completion recorded."
    );
    assert_eq!(
        said(ImpactFormKind::Judgment, receipt(None)),
        "Judgment recorded. It holds only when every required judge states the same judgment."
    );
    assert_eq!(
        said(
            ImpactFormKind::Judgment,
            receipt(Some(ExecutionJudgmentWire::Resume))
        ),
        "Judgment recorded. The judgment now holds: Resume."
    );
}

// ── The executions' forms in their places ──────────────────────────────────

#[derive(Clone, Copy)]
struct Running(Signal<ExecutionsWire>);

/// Whether the executions section is drawn (the impact screen is shown).
#[derive(Clone, Copy)]
struct Shown(Signal<bool>);

/// The executions of the read in [`Running`] on the frame's state, while
/// [`Shown`].
#[component]
fn ExecutionsHarness() -> Element {
    let probe = use_context::<FrameProbe>();
    let running = use_context::<Running>().0;
    let shown = use_context::<Shown>().0;
    let frame = crate::test_support::provide_frame(&fixtures::topic_data(vec![]));
    use_hook(|| {
        let mut handed = probe.forms;
        handed.set(Some(frame.impact_forms));
    });
    let data = Rc::new(running());
    rsx! {
        if shown() {
            crate::execution_records::ExecutionList {
                topic_id: topic(),
                data: data.clone(),
                reads: execution_reads(None, data),
                reload_generation: 0,
            }
        }
    }
}

/// The executions read with execution 1 at `version`, allowing `allowed`.
fn running(version: u64, allowed: &[ExecutionJudgmentWire]) -> ExecutionsWire {
    let mut read = crate::form::tests::executions_read();
    read.executions.truncate(1);
    read.executions[0].version = version;
    read.executions[0].allowed_judgments = allowed.to_vec();
    read
}

fn executions_dom(read: ExecutionsWire) -> (VirtualDom, FrameProbe, Running, Shown) {
    let mut dom = VirtualDom::new(ExecutionsHarness);
    crate::test_support::provide_frame_roots(&mut dom);
    let probe = dom.in_scope(ScopeId::ROOT, || FrameProbe {
        reload: Signal::new(0),
        revision: Signal::new(0),
        forms: Signal::new(None),
    });
    dom.provide_root_context(probe);
    let running = dom.in_scope(ScopeId::ROOT, || Running(Signal::new(read)));
    dom.provide_root_context(running);
    let shown = dom.in_scope(ScopeId::ROOT, || Shown(Signal::new(true)));
    dom.provide_root_context(shown);
    dom.rebuild_in_place();
    settle(&mut dom);
    (dom, probe, running, shown)
}

/// Opens the judgment form of execution 1, types `judgment` under `ctx` and
/// submits it: the request and the generation it was sent at.
fn state_judgment(
    dom: &mut VirtualDom,
    slot: crate::form::FormSlot<ExecutionJudgmentSpec>,
    ctx: &JudgmentCtx,
    judgment: ExecutionJudgmentWire,
) -> (StateExecutionJudgmentWire, u64) {
    dom.in_runtime(|| {
        let (mut model, mut open) = (slot.model, slot.on_demand);
        open.write().opened();
        model.write().pin(ctx);
        for edit in judgment_edits(judgment) {
            model.write().edit(edit);
        }
        let request = sent(model.write().submit(topic()));
        let generation = model.peek().generation;
        (request, generation)
    })
}

#[test]
fn an_unconfirmed_judgment_stays_offered_after_the_judgment_holds() {
    use ExecutionJudgmentWire::{Maintain, Restrict, Stop};
    let allowed = [Maintain, Restrict, Stop];
    let (mut dom, probe, reading, _) = executions_dom(running(3, &allowed));
    let forms = dom.in_runtime(|| *probe.forms.peek()).expect("the stores");
    let base = "state-judgment-1";
    let html = dioxus_ssr::render(&dom);
    assert!(html.contains(&format!("id=\"{base}-toggle\"")), "{html}");
    // The judge states Maintain; the answer is lost.
    let slot = dom.in_runtime(|| forms.judgment.slot(number_key(1)));
    let (first, _) = state_judgment(&mut dom, slot, &judgment_ctx(3, &allowed), Maintain);
    dom.in_runtime(|| {
        let mut model = slot.model;
        let generation = model.peek().generation;
        let _ = model.write().settle(generation, Err(lost()));
    });
    // It was recorded and the judgment holds: the next read allows no
    // judgment any more.
    dom.in_runtime(|| {
        let mut reading = reading.0;
        let mut held = running(4, &[]);
        held.executions[0].state = ideapot_wire::execution::ExecutionStateWire::Maintained;
        reading.set(held);
    });
    settle(&mut dom);
    let html = dioxus_ssr::render(&dom);
    // The opening button, the open form, its pinned choices and inputs and its
    // unknown line stay.
    let opener = between(&html, &format!("id=\"{base}-toggle\""), ">");
    assert!(opener.contains("aria-expanded=\"true\""), "{opener}");
    let status = between(&html, &format!("id=\"{base}-status\""), "</p>");
    assert!(status.contains(&*en().get(Msg::FormUnknown)), "{status}");
    let maintain = between(&html, &format!("id=\"{base}-judgment-maintain\""), ">");
    assert!(maintain.contains("checked"), "{maintain}");
    assert!(
        html.contains(&format!(
            "id=\"{base}-reason\" class=\"input-control__field\" value=\"Keeps the pilot safe\""
        )),
        "{html}"
    );
    // A changed input is not sent; restored, the same request goes again.
    let again = dom.in_runtime(|| {
        let mut model = slot.model;
        model.write().edit(JudgmentEdit::Reason("Other".into()));
        assert_eq!(model.write().submit(topic()), Submission::Edited);
        model
            .write()
            .edit(JudgmentEdit::Reason("Keeps the pilot safe".into()));
        let again = sent(model.write().submit(topic()));
        again
    });
    assert_eq!(again, first);
    // The frame settles the answer: confirmed, the opening button goes and
    // the sentence says the judgment holds.
    dom.in_scope(ScopeId::ROOT, || {
        let generation = slot.model.peek().generation;
        forms.judgment.answered(
            number_key(1),
            generation,
            base,
            &again,
            Ok(execution_result(1, 4, Some(Maintain))),
        );
    });
    settle(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(!html.contains(&format!("id=\"{base}-toggle\"")), "{html}");
    assert!(
        html.contains("Judgment recorded. The judgment now holds: Maintain."),
        "{html}"
    );
}

#[test]
fn a_confirmed_judgment_says_whether_it_holds() {
    use ExecutionJudgmentWire::{Maintain, Restrict, Stop};
    let allowed = [Maintain, Restrict, Stop];
    let (mut dom, probe, _, _) = executions_dom(running(3, &allowed));
    let forms = dom.in_runtime(|| *probe.forms.peek()).expect("the stores");
    let base = "state-judgment-1";
    let slot = dom.in_runtime(|| forms.judgment.slot(number_key(1)));
    let ctx = judgment_ctx(3, &allowed);
    // The first judgment of the round: recorded, not holding.
    let (request, generation) = state_judgment(&mut dom, slot, &ctx, Maintain);
    dom.in_scope(ScopeId::ROOT, || {
        forms.judgment.answered(
            number_key(1),
            generation,
            base,
            &request,
            Ok(execution_result(1, 4, None)),
        );
    });
    settle(&mut dom);
    let outcome = between(
        &dioxus_ssr::render(&dom),
        &format!("id=\"{base}-outcome\""),
        "</p>",
    )
    .to_owned();
    assert!(
        outcome.contains(
            "Judgment recorded. It holds only when every required judge states the same judgment."
        ),
        "{outcome}"
    );
    // The last required judge's: the server answers that Stop now holds, and
    // the sentence says so through the frame's record of the receipt.
    let (request, generation) = state_judgment(&mut dom, slot, &ctx, Stop);
    dom.in_scope(ScopeId::ROOT, || {
        forms.judgment.answered(
            number_key(1),
            generation,
            base,
            &request,
            Ok(execution_result(1, 5, Some(Stop))),
        );
    });
    settle(&mut dom);
    assert_eq!(
        dom.in_runtime(|| forms
            .receipts
            .peek()
            .get(&(ImpactFormKind::Judgment, number_key(1)))
            .cloned()),
        Some(ImpactReceipt::Execution(execution_result(1, 5, Some(Stop))))
    );
    let outcome = between(
        &dioxus_ssr::render(&dom),
        &format!("id=\"{base}-outcome\""),
        "</p>",
    )
    .to_owned();
    assert!(
        outcome.contains("Judgment recorded. The judgment now holds: Stop."),
        "{outcome}"
    );
    // The receipt of execution 1's judgment tells no other form.
    assert_eq!(dom.in_runtime(|| forms.receipts.peek().len()), 1);
}

#[test]
fn a_confirmation_after_leaving_the_impact_screen_lands_nowhere() {
    let (mut dom, probe, _, shown) = executions_dom(running(3, &[]));
    let forms = dom.in_runtime(|| *probe.forms.peek()).expect("the stores");
    let base = "record-progress-1";
    let key = progress_key(1, false);
    let slot = dom.in_runtime(|| forms.progress.slot(key));
    let ctx = ProgressCtx {
        number: 1,
        version: 3,
        completes: false,
    };
    let note = |dom: &mut VirtualDom, text: &str| {
        dom.in_runtime(|| {
            let (mut model, mut open) = (slot.model, slot.on_demand);
            open.write().opened();
            model.write().pin(&ctx);
            model.write().edit(text.into());
            let request = sent(model.write().submit(topic()));
            let generation = model.peek().generation;
            (request, generation)
        })
    };
    // Positive control: with the screen here, a confirmation schedules the
    // landing on the execution once the read holds its new version.
    let (request, generation) = note(&mut dom, "First team onboarded");
    dom.in_scope(ScopeId::ROOT, || {
        forms.progress.answered(
            key,
            generation,
            base,
            &request,
            Ok(execution_result(1, 9, None)),
        );
    });
    settle(&mut dom);
    assert_eq!(
        dom.in_runtime(|| slot.on_demand.peek().focus_pending.clone()),
        Some(Landing::Execution {
            number: 1,
            version: 9
        })
    );
    // A second note is sent, the screen is left, and only then is it
    // confirmed: the sentence is not told, no landing is scheduled, and
    // coming back pulls no focus.
    let (request, generation) = note(&mut dom, "Second team onboarded");
    dom.in_runtime(|| {
        let mut shown = shown.0;
        shown.set(false);
    });
    settle(&mut dom);
    dom.in_scope(ScopeId::ROOT, || {
        forms.progress.answered(
            key,
            generation,
            base,
            &request,
            Ok(execution_result(1, 10, None)),
        );
    });
    dom.in_runtime(|| {
        let on_demand = slot.on_demand.peek();
        assert!(!on_demand.recorded);
        assert!(!on_demand.open);
        assert_eq!(on_demand.focus_pending, None);
        assert!(!slot.model.peek().unsettled());
    });
    dom.in_runtime(|| {
        let mut shown = shown.0;
        shown.set(true);
    });
    settle(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(!html.contains(&format!("id=\"{base}-outcome\"")), "{html}");
    assert!(!html.contains("Progress recorded."), "{html}");
    assert_eq!(
        dom.in_runtime(|| slot.on_demand.peek().focus_pending.clone()),
        None
    );
}

// ── A reconsideration's "no change needed" ─────────────────────────────────

fn no_change_ctx(reconsideration: u64, topic_version: u64) -> NoChangeCtx {
    NoChangeCtx {
        reconsideration,
        topic_version,
    }
}

fn no_change_result(reconsideration: u64, closed: bool) -> NoChangeResultWire {
    NoChangeResultWire {
        reconsideration,
        closed,
        cursor: "c".into(),
    }
}

/// Reconsideration `number` of official version 1, open since Topic v7; the
/// viewer is a related member who has not confirmed.
fn open_reconsideration(number: u64) -> ReconsiderationWire {
    ReconsiderationWire {
        reconsideration: number,
        official_version: 1,
        agreed_topic_version: 6,
        opened_topic_version: 7,
        opened_at_micros: 2_000_000,
        status: ideapot_wire::agreement::ReconsiderationStatusWire::Open,
        closed_topic_version: None,
        closed_at_micros: None,
        reofficialized_as: None,
        causes: vec![ideapot_wire::agreement::ReconsiderationCauseWire {
            topic_version: 7,
            text: "“Pilot log” changed at Topic v7.".into(),
            opened: true,
        }],
        confirmations: vec![],
        confirmed: 0,
        required: 2,
        too_few: false,
        viewer_may_confirm: true,
        viewer_confirmed: false,
    }
}

/// The same reconsideration closed at Topic v9: every related member,
/// the viewer among them, confirmed that no change is needed.
fn closed_reconsideration(number: u64) -> ReconsiderationWire {
    ReconsiderationWire {
        status: ideapot_wire::agreement::ReconsiderationStatusWire::NoChangeNeeded,
        closed_topic_version: Some(9),
        closed_at_micros: Some(4_000_000),
        confirmed: 2,
        viewer_may_confirm: false,
        viewer_confirmed: true,
        ..open_reconsideration(number)
    }
}

/// The decision area's read at Topic v9: a decision officialized as
/// official version 1 and `reconsideration` of it (open: the official
/// version is under reconsideration).
fn decision_read(reconsideration: Option<ReconsiderationWire>) -> TopicAgreementWire {
    use crate::member_states::tests::{agreement, decision, member};
    use ideapot_wire::agreement::{OfficialAgreementStateWire, OfficialStatusWire};
    let mut read = agreement(vec![member("owner", true), member("observer", false)]);
    read.topic_id = topic();
    read.topic_version = 9;
    read.decision = Some(decision());
    let open = reconsideration
        .as_ref()
        .filter(|item| crate::reconsideration::is_open(item));
    read.official = Some(OfficialStatusWire {
        official_version: 1,
        wording_version: 1,
        topic_version: 6,
        agreement: open.map(|item| OfficialAgreementStateWire::UnderReconsideration {
            reconsideration: item.reconsideration,
            since_topic_version: item.opened_topic_version,
        }),
    });
    read.reconsideration = reconsideration;
    read
}

#[test]
fn a_no_change_confirmation_requires_a_reason() {
    use NoChangeField::Reason;
    let draft = |reason: &str| NoChangeDraft {
        reconsideration: 1,
        topic_version: 9,
        reason: reason.into(),
    };
    // Nothing typed: the reason is asked for, with the server's sentence.
    assert_eq!(
        found(NoChangeSpec::validate(&NoChangeDraft::default())),
        vec![(Reason, Msg::NoChangeReasonRequired)]
    );
    assert_eq!(
        en().get(Msg::NoChangeReasonRequired),
        "Give a reason why no change is needed."
    );
    let long = "x".repeat(1001);
    for (reason, expected) in [
        ("   ", vec![(Reason, Msg::NoChangeReasonRequired)]),
        ("Tab\tinside", vec![(Reason, Msg::ReasonControl)]),
        (long.as_str(), vec![(Reason, Msg::ReasonTooLong)]),
        ("Mirrored\nelsewhere", vec![]),
    ] {
        assert_eq!(
            found(NoChangeSpec::validate(&draft(reason))),
            expected,
            "{reason:?}"
        );
    }
    assert_eq!(
        found(NoChangeSpec::validate(&draft(&"x".repeat(1000)))),
        vec![]
    );
    // The first touch pins the topic version; the reason is sent trimmed.
    let mut model = FormModel::<NoChangeSpec>::default();
    assert_eq!(model.shown(&no_change_ctx(1, 9)).topic_version, 9);
    model.pin(&no_change_ctx(1, 9));
    model.edit("  Mirrored\nelsewhere  ".into());
    model.pin(&no_change_ctx(1, 10));
    let request = sent(model.submit(topic()));
    assert_eq!(
        (
            request.topic_id,
            request.reconsideration,
            request.topic_version,
            request.reason.as_str()
        ),
        (topic(), 1, 9, "Mirrored\nelsewhere")
    );
    // Nothing is sent of a draft without a reason; the field takes the
    // focus.
    let mut model = FormModel::<NoChangeSpec>::default();
    model.pin(&no_change_ctx(1, 9));
    model.edit(" ".into());
    assert_eq!(model.submit(topic()), Submission::Invalid(Reason));
    assert_eq!(model.status, Some(FormStatus::Invalid(1)));
    assert_eq!(model.retry.request, None);
    assert_eq!(
        NoChangeSpec::field_id(Reason, "confirm-no-change-1"),
        "confirm-no-change-1-reason"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn a_conflicted_no_change_is_discarded_on_read_again_while_the_decision_area_is_away() {
    let (mut dom, probe) = frame_dom(ReloadHarness, ());
    let first = settled(&mut dom).await;
    assert!(first.contains("agreement=Some(0)"), "{first}");
    let forms = dom.in_runtime(|| *probe.forms.peek()).expect("the stores");
    let model = dom.in_runtime(|| {
        let mut model = forms.no_change.slot(number_key(1)).model;
        {
            let mut model = model.write();
            model.pin(&no_change_ctx(1, 9));
            model.edit("Typed".into());
            let _ = sent(model.submit(topic()));
            let generation = model.generation;
            let _ = model.settle(generation, Err(conflict()));
            assert!(model.retry.conflicted);
        }
        model
    });
    // Positive control: a confirmed S-09 command reads the impact again and
    // keeps the conflicted confirmation.
    dom.in_runtime(|| {
        let mut revision = probe.revision;
        revision += 1;
    });
    let _ = settled(&mut dom).await;
    dom.in_runtime(|| {
        assert_eq!(model.peek().draft.reason, "Typed");
        assert!(model.peek().retry.conflicted);
    });
    // The header's read again, with no decision area drawing the form: the
    // frame sees the agreement read applied again and discards it.
    dom.in_runtime(|| {
        let mut reload = probe.reload;
        reload += 1;
    });
    let after = settled(&mut dom).await;
    assert!(after.contains("agreement=Some(1)"), "{after}");
    dom.in_runtime(|| {
        let model = model.peek();
        assert_eq!(model.draft, NoChangeDraft::default());
        assert!(model.following);
        assert_eq!(model.retry.request, None);
        assert_eq!(model.shown(&no_change_ctx(1, 10)).topic_version, 10);
    });
}

/// The decision area's state the tests drive: whether the decision area is
/// drawn, and the frame's impact stores and agreement read.
#[derive(Clone, Copy)]
struct Deciding {
    shown: Signal<bool>,
    forms: Signal<Option<ImpactForms>>,
    agreement: Signal<Option<PanelRead<AgreementSnapshot>>>,
}

/// The frame with `read` applied as its agreement read, and the decision
/// area while [`Deciding::shown`].
#[component]
fn DecisionHarness(read: TopicAgreementWire) -> Element {
    let probe = use_context::<Deciding>();
    let frame =
        crate::test_support::provide_frame_reads(&fixtures::topic_data(vec![]), None, Some(read));
    use_hook(|| {
        let (mut forms, mut agreement) = (probe.forms, probe.agreement);
        forms.set(Some(frame.impact_forms));
        agreement.set(Some(frame.agreement));
    });
    rsx! {
        if (probe.shown)() {
            crate::agreement::TopicAgreement {}
        }
    }
}

/// The decision area drawn from `read`, and the element of the no-change
/// confirmation's form of reconsideration 1, when it is drawn.
fn decision_dom(
    read: TopicAgreementWire,
) -> (VirtualDom, Deciding, Option<dioxus::dioxus_core::ElementId>) {
    let mut dom = VirtualDom::new_with_props(DecisionHarness, DecisionHarnessProps { read });
    crate::test_support::provide_frame_roots(&mut dom);
    let probe = dom.in_scope(ScopeId::ROOT, || Deciding {
        shown: Signal::new(true),
        forms: Signal::new(None),
        agreement: Signal::new(None),
    });
    dom.provide_root_context(probe);
    let mutations = dom.rebuild_to_vec();
    let form = mutations.edits.iter().find_map(|edit| match edit {
        dioxus::dioxus_core::Mutation::SetAttribute {
            name: "id",
            value: dioxus::dioxus_core::AttributeValue::Text(value),
            id,
            ..
        } if value == "confirm-no-change-1-form-element" => Some(*id),
        _ => None,
    });
    settle(&mut dom);
    (dom, probe, form)
}

/// The frame's agreement read now says `read` (a live update applied).
fn read_agreement(dom: &VirtualDom, probe: Deciding, read: TopicAgreementWire) {
    dom.in_runtime(|| {
        let agreement = probe.agreement.peek().expect("the frame's agreement read");
        let mut state = agreement.state;
        let reload = state
            .peek()
            .last
            .as_ref()
            .map_or(0, |snapshot| snapshot.reload);
        state.write().last = Some(Rc::new(crate::topic_frame::PanelSnapshot {
            data: Rc::new(read),
            cursor: "c2".into(),
            minimum: None,
            reload,
        }));
    });
}

/// What the decision area's reads are, for a landing in it.
fn decision_reads(read: TopicAgreementWire) -> LandingReads {
    LandingReads {
        workbench: None,
        understanding: None,
        agreement: Some(Rc::new(read)),
        session: None,
        sent: None,
        incoming: None,
        concepts: None,
        impact: None,
        executions: None,
        artifacts: None,
        handoff: None,
        client_relay: None,
        sharing_policy: None,
        notifications: None,
    }
}

#[test]
fn an_unconfirmed_no_change_stays_after_the_reconsideration_closes() {
    let (mut dom, probe, _) = decision_dom(decision_read(Some(open_reconsideration(1))));
    let forms = dom.in_runtime(|| *probe.forms.peek()).expect("the stores");
    let base = "confirm-no-change-1";
    let html = dioxus_ssr::render(&dom);
    // Offered right after the open reconsideration's section.
    let section = html
        .find("<section id=\"decision-reconsideration\"")
        .unwrap_or_else(|| panic!("{html}"));
    let opener = html
        .find(&format!("id=\"{base}-toggle\""))
        .unwrap_or_else(|| panic!("{html}"));
    assert!(section < opener, "{html}");
    // The related member confirms; the answer is lost.
    let slot = dom.in_runtime(|| forms.no_change.slot(number_key(1)));
    let first = dom.in_runtime(|| {
        let (mut model, mut open) = (slot.model, slot.on_demand);
        open.write().opened();
        model.write().pin(&no_change_ctx(1, 9));
        model.write().edit("Mirrored elsewhere".into());
        let first = sent(model.write().submit(topic()));
        let generation = model.peek().generation;
        let _ = model.write().settle(generation, Err(lost()));
        first
    });
    // It was the last one: the next read shows the reconsideration closed,
    // and the open reconsideration's section is gone.
    let closed = decision_read(Some(closed_reconsideration(1)));
    read_agreement(&dom, probe, closed.clone());
    settle(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(
        !html.contains("<section id=\"decision-reconsideration\""),
        "{html}"
    );
    assert!(
        html.contains("id=\"decision-reconsideration-closed\""),
        "{html}"
    );
    // The opening button, the open form, its input and its unknown line stay.
    let opener = between(&html, &format!("id=\"{base}-toggle\""), ">");
    assert!(opener.contains("aria-expanded=\"true\""), "{opener}");
    let status = between(&html, &format!("id=\"{base}-status\""), "</p>");
    assert!(status.contains(&*en().get(Msg::FormUnknown)), "{status}");
    assert!(
        html.contains(&format!(
            "id=\"{base}-reason\" class=\"input-control__field\" value=\"Mirrored elsewhere\""
        )),
        "{html}"
    );
    // A changed input is not sent; restored, the same request goes again.
    let again = dom.in_runtime(|| {
        let mut model = slot.model;
        model.write().edit("Mirrored somewhere".into());
        assert_eq!(model.write().submit(topic()), Submission::Edited);
        assert_eq!(model.peek().status, Some(FormStatus::UnconfirmedEdited));
        model.write().edit("Mirrored elsewhere".into());
        let again = sent(model.write().submit(topic()));
        again
    });
    assert_eq!(again, first);
    // The frame settles the answer: confirmed, the opening button goes, the
    // sentence says the reconsideration closed and the focus is to land on
    // its closed line.
    dom.in_scope(ScopeId::ROOT, || {
        let generation = slot.model.peek().generation;
        forms.no_change.answered(
            number_key(1),
            generation,
            base,
            &again,
            Ok(no_change_result(1, true)),
        );
    });
    settle(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(!html.contains(&format!("id=\"{base}-toggle\"")), "{html}");
    assert!(
        html.contains("No change needed recorded. Reconsideration 1 is closed: every related member confirmed that no change is needed."),
        "{html}"
    );
    let landing = dom.in_runtime(|| slot.on_demand.peek().focus_pending.clone());
    assert_eq!(landing, Some(Landing::NoChange { reconsideration: 1 }));
    assert_eq!(
        landing
            .expect("a landing")
            .resolve(&decision_reads(closed))
            .as_deref(),
        Some("decision-reconsideration-closed")
    );
}

#[test]
fn a_confirmed_no_change_says_whether_it_closed() {
    let said = |receipt: Option<ImpactReceipt>| {
        en().get(impact_outcome(
            en(),
            ImpactFormKind::NoChange,
            receipt.as_ref(),
            None,
        ))
        .into_owned()
    };
    assert_eq!(
        said(Some(ImpactReceipt::NoChange(no_change_result(2, true)))),
        "No change needed recorded. Reconsideration 2 is closed: every related member confirmed that no change is needed."
    );
    assert_eq!(
        said(Some(ImpactReceipt::NoChange(no_change_result(2, false)))),
        "No change needed recorded. Reconsideration 2 stays open until every related member confirms."
    );
    // Through the frame: a confirmation that leaves the reconsideration open
    // says so, by the receipt the frame recorded for that form alone, and is
    // to land on the open reconsideration's section once it shows it.
    let (mut dom, probe, _) = decision_dom(decision_read(Some(open_reconsideration(1))));
    let forms = dom.in_runtime(|| *probe.forms.peek()).expect("the stores");
    let base = "confirm-no-change-1";
    let slot = dom.in_runtime(|| forms.no_change.slot(number_key(1)));
    let (request, generation) = dom.in_runtime(|| {
        let (mut model, mut open) = (slot.model, slot.on_demand);
        open.write().opened();
        model.write().pin(&no_change_ctx(1, 9));
        model.write().edit("Mirrored elsewhere".into());
        let request = sent(model.write().submit(topic()));
        let generation = model.peek().generation;
        (request, generation)
    });
    dom.in_scope(ScopeId::ROOT, || {
        forms.no_change.answered(
            number_key(1),
            generation,
            base,
            &request,
            Ok(no_change_result(1, false)),
        );
    });
    settle(&mut dom);
    assert_eq!(
        dom.in_runtime(|| forms.receipts.peek().clone()),
        BTreeMap::from([(
            (ImpactFormKind::NoChange, number_key(1)),
            ImpactReceipt::NoChange(no_change_result(1, false))
        )])
    );
    let outcome = between(
        &dioxus_ssr::render(&dom),
        &format!("id=\"{base}-outcome\""),
        "</p>",
    )
    .to_owned();
    assert!(
        outcome.contains(
            "No change needed recorded. Reconsideration 1 stays open until every related member confirms."
        ),
        "{outcome}"
    );
    let mut confirmed = open_reconsideration(1);
    confirmed.viewer_confirmed = true;
    confirmed.viewer_may_confirm = false;
    confirmed.confirmed = 1;
    assert_eq!(
        Landing::NoChange { reconsideration: 1 }
            .resolve(&decision_reads(decision_read(Some(confirmed))))
            .as_deref(),
        Some("decision-reconsideration")
    );
}

// ── Holding the no-change answer back ──────────────────────────────────────

/// The answer the next no-change requests wait for, and who waits.
#[derive(Default)]
struct HeldNoChange {
    answer: Option<NoChangeResultWire>,
    waiting: Vec<std::task::Waker>,
}

thread_local! {
    static HELD_NO_CHANGE: std::cell::RefCell<Option<Rc<std::cell::RefCell<HeldNoChange>>>> =
        const { std::cell::RefCell::new(None) };
}

/// A no-change request's answer as the tests hand it back.
type HeldAnswer = Pin<Box<dyn Future<Output = Result<NoChangeResultWire, ServerFnError>>>>;

/// The answer a no-change request waits for instead of the server's, while
/// a test holds it back ([`hold_no_change_answers`]).
pub(super) fn held_no_change_answer() -> Option<HeldAnswer> {
    let held = HELD_NO_CHANGE.with(|held| held.borrow().clone())?;
    Some(Box::pin(std::future::poll_fn(move |context| {
        let mut held = held.borrow_mut();
        match held.answer.clone() {
            Some(answer) => std::task::Poll::Ready(Ok(answer)),
            None => {
                held.waiting.push(context.waker().clone());
                std::task::Poll::Pending
            }
        }
    })))
}

/// Holds back the answer of every no-change request sent on this thread
/// until [`release_no_change_answer`].
fn hold_no_change_answers() -> Rc<std::cell::RefCell<HeldNoChange>> {
    let held = Rc::new(std::cell::RefCell::new(HeldNoChange::default()));
    HELD_NO_CHANGE.with(|slot| *slot.borrow_mut() = Some(held.clone()));
    held
}

fn release_no_change_answer(
    held: &Rc<std::cell::RefCell<HeldNoChange>>,
    answer: NoChangeResultWire,
) {
    let waiting = {
        let mut held = held.borrow_mut();
        held.answer = Some(answer);
        std::mem::take(&mut held.waiting)
    };
    for waker in waiting {
        waker.wake();
    }
}

/// Submits reconsideration 1's confirmation through the decision area's
/// form (its registered listener, as the browser would), then, with the
/// decision area gone when `leave`, lets the server's answer through: the
/// frame's state of the form and the generation it was sent at.
async fn confirm_through_the_decision_area(
    leave: bool,
) -> (
    VirtualDom,
    Deciding,
    crate::form::FormSlot<NoChangeSpec>,
    u64,
) {
    use dioxus::html::{PlatformEventData, SerializedFormData, SerializedHtmlEventConverter};
    let held = hold_no_change_answers();
    let (mut dom, probe, form) = decision_dom(decision_read(Some(open_reconsideration(1))));
    let form = form.expect("the confirmation's form is drawn");
    let forms = dom.in_runtime(|| *probe.forms.peek()).expect("the stores");
    let slot = dom.in_runtime(|| forms.no_change.slot(number_key(1)));
    dom.in_runtime(|| {
        let (mut model, mut open) = (slot.model, slot.on_demand);
        open.write().opened();
        model.write().pin(&no_change_ctx(1, 9));
        model.write().edit("Mirrored elsewhere".into());
    });
    settle(&mut dom);
    dioxus::html::set_event_converter(Box::new(SerializedHtmlEventConverter));
    let data = PlatformEventData::new(Box::new(SerializedFormData::new(String::new(), Vec::new())));
    dom.runtime()
        .handle_event("submit", Event::new(Rc::new(data), true).into_any(), form);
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
        assert!(!dioxus_ssr::render(&dom).contains("id=\"decision\""));
    }
    release_no_change_answer(&held, no_change_result(1, true));
    let _ = settled(&mut dom).await;
    HELD_NO_CHANGE.with(|slot| *slot.borrow_mut() = None);
    (dom, probe, slot, generation)
}

#[tokio::test(flavor = "current_thread")]
async fn a_no_change_answer_after_the_decision_area_is_gone_settles_the_frame_state() {
    let closed = "No change needed recorded. Reconsideration 1 is closed: every related member confirmed that no change is needed.";
    for leave in [false, true] {
        let (mut dom, probe, slot, sent_at) = confirm_through_the_decision_area(leave).await;
        let forms = dom.in_runtime(|| *probe.forms.peek()).expect("the stores");
        dom.in_runtime(|| {
            let model = slot.model.peek();
            assert!(!model.busy(), "leave={leave}: the answer settled the form");
            assert!(!model.unsettled(), "leave={leave}");
            assert!(
                model.generation > sent_at,
                "leave={leave}: a later answer lands nowhere"
            );
            assert_eq!(model.draft, NoChangeDraft::default(), "leave={leave}");
            let on_demand = slot.on_demand.peek();
            assert_eq!(on_demand.recorded, !leave, "leave={leave}");
            assert!(!on_demand.open, "leave={leave}");
            // Only with the decision area here is the focus to land.
            assert_eq!(
                on_demand.focus_pending,
                (!leave).then_some(Landing::NoChange { reconsideration: 1 }),
                "leave={leave}"
            );
            assert_eq!(
                forms
                    .receipts
                    .peek()
                    .get(&(ImpactFormKind::NoChange, number_key(1)))
                    .cloned(),
                Some(ImpactReceipt::NoChange(no_change_result(1, true))),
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
        let html = dioxus_ssr::render(&dom);
        // The sentence is told only when the screen was here for the answer.
        assert_eq!(html.contains(closed), !leave, "leave={leave}: {html}");
    }
}

// ── The seven forms in Korean ──────────────────────────────────────────────

/// A form opened in place: its opening button (open) and its region.
#[component]
fn OpenedForm(base: String, label: Msg, children: Element) -> Element {
    let on_demand = use_signal(|| crate::form::OnDemand {
        open: true,
        ..crate::form::OnDemand::default()
    });
    rsx! {
        crate::form::FormToggle { base: base.clone(), label: label.clone(), outcome: label, on_demand, offered: true }
        crate::form::FormRegion { base, on_demand, {children} }
    }
}

/// The seven S-09 forms open with every problem of an empty submit, in
/// `text`'s locale.
#[component]
fn FormsHarness(text: Text) -> Element {
    use_context_provider(|| text.locale());
    let issue = |field, message| Issue { field, message };
    rsx! {
        OpenedForm { base: "raise-scope-objection", label: Msg::RaiseScopeObjectionOpen,
            RaiseObjectionView {
                base: "raise-scope-objection",
                draft: RaiseDraft::default(),
                issues: Issues::new(vec![
                    issue(RaiseField::Impact, Msg::ScopeImpactRequired),
                    issue(RaiseField::Reason, Msg::ScopeReasonRequired),
                ]),
                status: Some(FormStatus::Invalid(2)),
                busy: false,
            }
        }
        OpenedForm { base: "judge-scope-objection-1", label: Msg::JudgeObjectionOpen,
            JudgeObjectionView {
                base: "judge-scope-objection-1",
                number: 1,
                draft: JudgeDraft::default(),
                issues: Issues::new(vec![
                    Issue { field: JudgeField::Judgment, message: Msg::ScopeChooseJudgment },
                    Issue { field: JudgeField::Reason, message: Msg::JudgmentReasonRequired },
                ]),
                status: Some(FormStatus::Invalid(2)),
                busy: false,
            }
        }
        OpenedForm { base: "register-execution", label: Msg::RegisterExecutionOpen,
            RegisterExecutionView {
                base: "register-execution",
                assignable: vec!["tracer_observer".to_owned()],
                draft: RegisterDraft { official_version: 1, ..RegisterDraft::default() },
                issues: Issues::new(vec![
                    Issue { field: RegisterField::Name, message: Msg::ExecutionNameRequired },
                    Issue { field: RegisterField::Description, message: Msg::ExecutionDescriptionRequired },
                    Issue { field: RegisterField::Assignee, message: Msg::AssigneeRequired },
                    Issue { field: RegisterField::Reversibility, message: Msg::ReversibilityRequired },
                ]),
                status: Some(FormStatus::Invalid(4)),
                busy: false,
            }
        }
        OpenedForm { base: "record-progress-1", label: Msg::ProgressOpen,
            ProgressView {
                base: "record-progress-1",
                draft: note_draft(false, ""),
                issues: Issues::new(vec![Issue { field: ProgressField::Note, message: Msg::ProgressNoteRequired }]),
                status: Some(FormStatus::Invalid(1)),
                busy: false,
            }
        }
        OpenedForm { base: "record-completion-1", label: Msg::CompletionOpen,
            ProgressView {
                base: "record-completion-1",
                draft: note_draft(true, ""),
                issues: Issues::new(vec![Issue { field: ProgressField::Note, message: Msg::CompletionNoteRequired }]),
                status: Some(FormStatus::Invalid(1)),
                busy: false,
            }
        }
        OpenedForm { base: "state-judgment-1", label: Msg::ExecutionJudgmentOpen,
            ExecutionJudgmentView {
                base: "state-judgment-1",
                draft: judgment_draft(&all_judgments(), None, "", "", ""),
                issues: Issues::new(vec![
                    Issue { field: JudgmentField::Judgment, message: Msg::ChooseJudgment },
                    Issue { field: JudgmentField::Reason, message: Msg::JudgmentReasonRequired },
                    Issue { field: JudgmentField::ReviewCondition, message: Msg::ReviewConditionRequired },
                ]),
                status: Some(FormStatus::Invalid(3)),
                busy: false,
            }
        }
        OpenedForm { base: "confirm-no-change-1", label: Msg::NoChangeOpen,
            NoChangeView {
                base: "confirm-no-change-1",
                draft: NoChangeDraft { reconsideration: 1, topic_version: 9, reason: String::new() },
                issues: Issues::new(vec![Issue { field: NoChangeField::Reason, message: Msg::NoChangeReasonRequired }]),
                status: Some(FormStatus::Invalid(1)),
                busy: false,
            }
        }
    }
}

/// The seven S-09 forms open in their error state, in `text`'s locale.
pub(crate) fn render_forms_in(text: Text) -> String {
    render(FormsHarness, FormsHarnessProps { text })
}

/// The decision area with reconsideration 1 open and its confirmation
/// offered, in `text`'s locale.
#[component]
fn DecisionLocaleHarness(text: Text) -> Element {
    use_context_provider(|| text.locale());
    crate::test_support::provide_frame_reads(
        &fixtures::topic_data(vec![]),
        None,
        Some(decision_read(Some(open_reconsideration(1)))),
    );
    rsx! { crate::agreement::TopicAgreement {} }
}

/// The decision area's open reconsideration and its confirmation, in
/// `text`'s locale.
pub(crate) fn render_decision_in(text: Text) -> String {
    let mut dom =
        VirtualDom::new_with_props(DecisionLocaleHarness, DecisionLocaleHarnessProps { text });
    crate::test_support::provide_frame_roots(&mut dom);
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

// ── Opening a judgment ─────────────────────────────────────────────────────

/// The first control of `html` in document order (`<input`, `<textarea` or
/// `<select`), up to its tag's end.
fn first_control(html: &str) -> &str {
    let at = ["<input", "<textarea", "<select"]
        .iter()
        .filter_map(|tag| html.find(tag))
        .min()
        .unwrap_or_else(|| panic!("no control in {html}"));
    &html[at..at + html[at..].find('>').unwrap_or(html.len() - at)]
}

#[test]
fn opening_either_judgment_enters_its_unchosen_judgment_group_first() {
    // Opening a form focuses its first field, and a radio group with none
    // chosen is entered at its first radio (the opening focus script,
    // `section_scroll::focus_first_field_script`). Both judgments draw the
    // judgment group first, none chosen in advance, so the first radio takes
    // the focus rather than the reason.
    for (html, base) in [
        (
            render(
                JudgeViewHarness,
                JudgeViewHarnessProps {
                    issues: vec![],
                    status: None,
                },
            ),
            "judge-scope-objection-1",
        ),
        (
            render(
                JudgmentViewHarness,
                JudgmentViewHarnessProps {
                    issues: vec![],
                    status: None,
                },
            ),
            "state-judgment-1",
        ),
    ] {
        let first = first_control(&html);
        assert!(first.contains("type=\"radio\""), "{base}: {first}");
        assert!(
            first.contains(&format!("name=\"{base}-judgment\"")),
            "{base}: {first}"
        );
        assert!(!first.contains("disabled"), "{base}: {first}");
        assert!(!html.contains("checked"), "{base}: {html}");
    }
}

// ── An earlier reconsideration's confirmation ──────────────────────────────

/// The no-change confirmations drawn in `html`, in order, by their forms.
fn no_change_forms(html: &str) -> Vec<&str> {
    html.match_indices("id=\"confirm-no-change-")
        .filter_map(|(at, _)| {
            let id = &html[at + 4..];
            let id = &id[..id.find('"')?];
            id.strip_suffix("-form-element")
        })
        .collect()
}

#[test]
fn an_unconfirmed_no_change_of_an_earlier_reconsideration_stays_until_confirmed() {
    let (mut dom, probe, _) = decision_dom(decision_read(Some(open_reconsideration(1))));
    let forms = dom.in_runtime(|| *probe.forms.peek()).expect("the stores");
    // Control: a confirmation of reconsideration 3 that was opened and never
    // touched, and one of reconsideration 4 that was confirmed.
    dom.in_runtime(|| {
        forms.no_change.slot(number_key(3));
        let mut confirmed = forms.no_change.slot(number_key(4)).model;
        confirmed.write().pin(&no_change_ctx(4, 5));
        confirmed.write().edit("Done before".into());
        let _ = sent(confirmed.write().submit(topic()));
    });
    dom.in_scope(ScopeId::ROOT, || {
        let confirmed = forms.no_change.slot(number_key(4)).model;
        let generation = confirmed.peek().generation;
        let request = confirmed.peek().retry.request.clone().expect("sent");
        forms.no_change.answered(
            number_key(4),
            generation,
            "confirm-no-change-4",
            &request,
            Ok(no_change_result(4, true)),
        );
        assert!(!confirmed.peek().unsettled());
    });
    // The last confirmation of reconsideration 1; its answer is lost.
    let slot = dom.in_runtime(|| forms.no_change.slot(number_key(1)));
    let first = dom.in_runtime(|| {
        let (mut model, mut open) = (slot.model, slot.on_demand);
        open.write().opened();
        model.write().pin(&no_change_ctx(1, 9));
        model.write().edit("Mirrored elsewhere".into());
        let first = sent(model.write().submit(topic()));
        let generation = model.peek().generation;
        let _ = model.write().settle(generation, Err(lost()));
        first
    });
    // It closed reconsideration 1 and a later change opened reconsideration
    // 2: the read holds only reconsideration 2.
    let mut later = decision_read(Some(open_reconsideration(2)));
    later.topic_version = 11;
    read_agreement(&dom, probe, later);
    settle(&mut dom);
    let html = dioxus_ssr::render(&dom);
    // Reconsideration 2's confirmation is offered after its section, and
    // reconsideration 1's follows it: open, its input kept, its outcome
    // unknown.
    let section = html
        .find("<section id=\"decision-reconsideration\"")
        .unwrap_or_else(|| panic!("{html}"));
    let current = html
        .find("id=\"confirm-no-change-2-toggle\"")
        .unwrap_or_else(|| panic!("{html}"));
    let earlier = html
        .find("id=\"confirm-no-change-1-toggle\"")
        .unwrap_or_else(|| panic!("{html}"));
    assert!(section < current && current < earlier, "{html}");
    let opener = between(&html, "id=\"confirm-no-change-1-toggle\"", ">");
    assert!(opener.contains("aria-expanded=\"true\""), "{opener}");
    let status = between(&html, "id=\"confirm-no-change-1-status\"", "</p>");
    assert!(status.contains(&*en().get(Msg::FormUnknown)), "{status}");
    assert!(
        html.contains(
            "id=\"confirm-no-change-1-reason\" class=\"input-control__field\" value=\"Mirrored elsewhere\""
        ),
        "{html}"
    );
    // Each form once: no id is drawn twice, and the untouched and the
    // confirmed earlier ones are not drawn.
    assert_eq!(
        html.matches("id=\"confirm-no-change-1-form-element\"")
            .count(),
        1,
        "{html}"
    );
    assert_eq!(
        no_change_forms(&html),
        ["confirm-no-change-2", "confirm-no-change-1"]
    );
    for gone in ["confirm-no-change-3", "confirm-no-change-4"] {
        assert!(!html.contains(gone), "{gone}: {html}");
    }
    let mut ids = Vec::new();
    let mut rest = html.as_str();
    while let Some(at) = rest.find(" id=\"") {
        rest = &rest[at + 5..];
        let end = rest.find('"').expect("closed attribute");
        ids.push(rest[..end].to_owned());
        rest = &rest[end..];
    }
    let mut unique = ids.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), ids.len(), "duplicate ids in {ids:?}");
    // The same input sends the same request again; the frame confirms it and
    // the earlier confirmation goes.
    let again = dom.in_runtime(|| {
        let mut model = slot.model;
        let again = sent(model.write().submit(topic()));
        again
    });
    assert_eq!(again, first);
    dom.in_scope(ScopeId::ROOT, || {
        let generation = slot.model.peek().generation;
        forms.no_change.answered(
            number_key(1),
            generation,
            "confirm-no-change-1",
            &again,
            Ok(no_change_result(1, true)),
        );
    });
    settle(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert_eq!(no_change_forms(&html), ["confirm-no-change-2"]);
    assert!(!html.contains("confirm-no-change-1"), "{html}");
    assert_eq!(
        dom.in_runtime(|| forms
            .receipts
            .peek()
            .get(&(ImpactFormKind::NoChange, number_key(1)))
            .cloned()),
        Some(ImpactReceipt::NoChange(no_change_result(1, true)))
    );
}
