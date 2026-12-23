//! The external handoff's state on the topic frame (12.17 A4): the choice is
//! checked at once, a preview answer belongs to its request, nothing is
//! exported without a shown preview, the preview names who receives the
//! bundle and what it allows, an unknown export outlives a remount in the
//! execution area, and a refusal, a lost command and a delivery reach the
//! frame's state and read.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::task::{Poll, Waker};
use std::thread::LocalKey;

use super::*;
use crate::artifacts::handoff::attempt::HandoffCommands;
use crate::artifacts::handoff::export::ExportOutcome;
use crate::handoff_area::{
    ChoiceForm, DeliveryView, ExecutionArea, PreviewResult, PreviewResultProps, RecordsSection,
};
use crate::i18n::Text;
use crate::topic_frame::{FrameLatch, ReadTriggers};
use ideapot_wire::ChangeKind;
use ideapot_wire::MessageCodeWire;

const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn topic() -> Uuid {
    Uuid::from_u128(7)
}

fn en(message: Msg) -> String {
    Text::english().get(message).into_owned()
}

fn official(version: u64) -> HandoffItemWire {
    HandoffItemWire::OfficialRecord {
        official_version: version,
    }
}

/// One candidate (the official record v2) and no export yet.
fn candidates_read() -> HandoffCandidatesWire {
    HandoffCandidatesWire {
        schema_version: 1,
        topic_version: 9,
        read_at_micros: 1,
        items: vec![HandoffCandidateWire {
            item: official(2),
            title: "Official record v2".into(),
            lineage: "Lineage: 2 premise claims".into(),
            note: None,
        }],
        records: Vec::new(),
        records_total: 0,
        records_unavailable: false,
    }
}

fn preview_of(exportable: bool) -> HandoffPreviewWire {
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
        exportable,
        redelivery: None,
    }
}

fn request_of() -> HandoffPreviewRequestWire {
    preview_request(
        topic(),
        "Implementation agent".into(),
        "Plan the pilot".into(),
        vec![HandoffSelectionWire {
            item: official(2),
            confirmed: true,
        }],
        None,
    )
}

fn shown_of(exportable: bool) -> Shown {
    Shown {
        preview: preview_of(exportable),
        request: request_of(),
        under: None,
    }
}

// ── The server, as the tests answer it ─────────────────────────────────────

/// The requests one server function was sent and the answers the test has
/// let through, in order.
struct Calls<Q, A> {
    sent: Vec<Q>,
    answers: VecDeque<Result<A, ServerFnError>>,
    waiting: Vec<Waker>,
}

impl<Q, A> Calls<Q, A> {
    const fn new() -> Self {
        Self {
            sent: Vec::new(),
            answers: VecDeque::new(),
            waiting: Vec::new(),
        }
    }
}

type Key<Q, A> = &'static LocalKey<RefCell<Calls<Q, A>>>;

thread_local! {
    static PREVIEWS: RefCell<Calls<HandoffPreviewRequestWire, HandoffPreviewWire>> =
        const { RefCell::new(Calls::new()) };
    static EXPORTS: RefCell<Calls<HandoffExportRequestWire, HandoffExportReceiptWire>> =
        const { RefCell::new(Calls::new()) };
    static DELIVERIES: RefCell<Calls<HandoffDeliveryRequestWire, HandoffDeliveryReceiptWire>> =
        const { RefCell::new(Calls::new()) };
}

/// Records the request and waits for the next answer the test lets through.
fn call<Q: 'static, A: 'static>(
    key: Key<Q, A>,
    request: Q,
) -> impl Future<Output = Result<A, ServerFnError>> {
    key.with(|calls| calls.borrow_mut().sent.push(request));
    std::future::poll_fn(move |context| {
        key.with(|calls| {
            let mut calls = calls.borrow_mut();
            match calls.answers.pop_front() {
                Some(answer) => Poll::Ready(answer),
                None => {
                    calls.waiting.push(context.waker().clone());
                    Poll::Pending
                }
            }
        })
    })
}

fn answer<Q, A>(key: Key<Q, A>, result: Result<A, ServerFnError>) {
    let waiting = key.with(|calls| {
        let mut calls = calls.borrow_mut();
        calls.answers.push_back(result);
        std::mem::take(&mut calls.waiting)
    });
    for waker in waiting {
        waker.wake();
    }
}

fn sent<Q: Clone, A>(key: Key<Q, A>) -> Vec<Q> {
    key.with(|calls| calls.borrow().sent.clone())
}

fn fake_preview(
    request: HandoffPreviewRequestWire,
) -> impl Future<Output = Result<HandoffPreviewWire, ServerFnError>> {
    call(&PREVIEWS, request)
}

fn fake_export(
    request: HandoffExportRequestWire,
) -> impl Future<Output = Result<HandoffExportReceiptWire, ServerFnError>> {
    call(&EXPORTS, request)
}

fn fake_delivery(
    request: HandoffDeliveryRequestWire,
) -> impl Future<Output = Result<HandoffDeliveryReceiptWire, ServerFnError>> {
    call(&DELIVERIES, request)
}

fn receipt(export: u64) -> HandoffExportReceiptWire {
    HandoffExportReceiptWire {
        export,
        bundle_sha256: SHA.into(),
        bundle_json: Some("{}".into()),
        cursor: "c9".into(),
    }
}

fn transport() -> ServerFnError {
    ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()))
}

// ── A frame of the handoff ─────────────────────────────────────────────────

/// What the tests drive: the frame's remount (`moves`, as a move to another
/// topic remounts the frame under the app layout's store), its
/// handoff revision and read again, whether the topic is gone for the
/// member, and what the frame made.
#[derive(Clone, Copy)]
struct Probe {
    moves: Signal<u64>,
    revision: Signal<u64>,
    reload: Signal<u64>,
    active: Signal<bool>,
    latch: Signal<FrameLatch>,
    gone: Signal<bool>,
    reads: Signal<u64>,
    state: Signal<Option<HandoffState>>,
    read: Signal<Option<PanelRead<HandoffSnapshot>>>,
    commands: Signal<Option<HandoffCommands>>,
    live: crate::live_updates::LiveState,
    /// The handoff read the records section is drawn from.
    data: Signal<HandoffCandidatesWire>,
}

/// The app layout: the store of kept requests, above the frame it remounts.
#[component]
fn LayoutHarness() -> Element {
    crate::artifacts::handoff::use_handoff_commands_provider();
    let probe = use_context::<Probe>();
    let commands = use_context::<HandoffCommands>();
    use_hook(|| {
        let mut kept = probe.commands;
        kept.set(Some(commands));
    });
    let moves = (probe.moves)();
    rsx! {
        for moves in [moves] {
            FrameHarness { key: "{moves}" }
        }
    }
}

/// The frame's handoff read and state, as `FrameTopic` makes them, and the
/// execution area drawn from that state.
#[component]
fn FrameHarness() -> Element {
    let probe = use_context::<Probe>();
    let read = crate::topic_frame::use_handoff_read_from(
        topic().to_string(),
        ReadTriggers {
            revision: probe.revision,
            reload: probe.reload,
            active: Some(probe.active),
        },
        probe.latch,
        move |_topic: String, _minimum: Option<String>| {
            let mut reads = probe.reads;
            reads += 1;
            let gone = *probe.gone.peek();
            async move {
                if gone {
                    Err(crate::test_support::coded(
                        ideapot_wire::MessageCodeWire::NotFound,
                    ))
                } else {
                    Ok(ideapot_wire::ReflectedReadWire::Ready {
                        value: candidates_read(),
                        cursor: "c1".into(),
                    })
                }
            }
        },
    );
    let state = use_handoff_state_from(
        topic().to_string(),
        probe.revision,
        fake_preview,
        fake_export,
        fake_delivery,
    );
    use_handoff_reload(state, read);
    use_hook(|| {
        let (mut kept, mut made) = (probe.state, probe.read);
        kept.set(Some(state));
        made.set(Some(read));
    });
    rsx! {
        p { "refused={read.refusal().is_some()}" }
        ExecutionArea { state }
        RecordsSection { data: Rc::new((probe.data)()), state, onprepare: move |_| {} }
    }
}

fn live() -> crate::live_updates::LiveState {
    crate::live_updates::LiveState {
        notification: Signal::new(None),
        epoch: Signal::new(0),
        applied: Signal::new(None),
    }
}

fn frame_dom() -> (VirtualDom, Probe) {
    let mut dom = VirtualDom::new(LayoutHarness);
    let probe = dom.in_scope(ScopeId::ROOT, || Probe {
        moves: Signal::new(0),
        revision: Signal::new(0),
        reload: Signal::new(0),
        active: Signal::new(true),
        latch: Signal::new(FrameLatch::default()),
        gone: Signal::new(false),
        reads: Signal::new(0),
        state: Signal::new(None),
        read: Signal::new(None),
        commands: Signal::new(None),
        live: live(),
        data: Signal::new(candidates_read()),
    });
    dom.provide_root_context(probe);
    dom.provide_root_context(probe.live);
    dom.rebuild_in_place();
    (dom, probe)
}

async fn settled(dom: &mut VirtualDom) -> String {
    // Drives the requests' tasks; `wait_for_work` alone never returns once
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

fn state_of(dom: &VirtualDom, probe: Probe) -> HandoffState {
    dom.in_runtime(|| *probe.state.peek())
        .expect("the frame made its state")
}

fn notify(dom: &mut VirtualDom, probe: Probe, kind: ChangeKind, cursor: &str) {
    dom.in_runtime(|| {
        let mut notification = probe.live.notification;
        notification.set(Some(ideapot_wire::ChangeNotificationWire {
            schema_version: 1,
            kind,
            topic_id: Some(topic()),
            cursor: cursor.to_owned(),
        }));
    });
}

/// The tag of the element `id`, up to its `>`.
fn tag_of<'a>(html: &'a str, id: &str) -> &'a str {
    let at = html
        .find(&format!("id=\"{id}\""))
        .unwrap_or_else(|| panic!("{id} in {html}"));
    let start = html[..at].rfind('<').expect("an element");
    let rest = &html[start..];
    &rest[..rest.find('>').unwrap_or(rest.len())]
}

// ── The choice ─────────────────────────────────────────────────────────────

#[test]
fn a_preview_reports_target_purpose_and_items_at_once() {
    let messages = |issues: Issues<HandoffField>| -> Vec<(HandoffField, Msg)> {
        issues
            .into_vec()
            .into_iter()
            .map(|issue| (issue.field, issue.message))
            .collect()
    };
    // Nothing given: all three at once, in field order, in the catalog's
    // words of the server's sentences.
    assert_eq!(
        messages(preview_issues("", "", &[])),
        [
            (HandoffField::Target, Msg::HandoffTargetRequired),
            (HandoffField::Purpose, Msg::HandoffPurposeRequired),
            (HandoffField::Items, Msg::HandoffNoItems),
        ]
    );
    // Each problem is its field's own: a broken target and purpose with too
    // many items.
    let many: Vec<_> = (1..=33)
        .map(|n| HandoffSelectionWire {
            item: HandoffItemWire::Concept {
                concept: n,
                meanings: Vec::new(),
            },
            confirmed: true,
        })
        .collect();
    assert_eq!(
        messages(preview_issues("agent\nnext", "Plan\u{7}", &many)),
        [
            (HandoffField::Target, Msg::HandoffTargetOneLine),
            (HandoffField::Purpose, Msg::HandoffPurposeControl),
            (HandoffField::Items, Msg::HandoffTooManyItems),
        ]
    );
    // Only what is wrong is reported, and a valid choice has no problem.
    assert_eq!(
        messages(preview_issues("agent", "", &many[..1])),
        [(HandoffField::Purpose, Msg::HandoffPurposeRequired)]
    );
    assert!(preview_issues("agent", "plan", &many[..1]).is_empty());
    // The first one is where the focus goes.
    assert_eq!(
        preview_issues("agent", "", &[])
            .first()
            .map(|issue| issue.field),
        Some(HandoffField::Purpose)
    );
}

#[tokio::test(flavor = "current_thread")]
async fn a_preview_answer_after_an_edit_is_discarded() {
    let (mut dom, probe) = frame_dom();
    let _ = settled(&mut dom).await;
    let state = state_of(&dom, probe);
    let data = candidates_read();
    // An invalid choice sends nothing and says how many problems it has.
    let first = dom.in_runtime(|| state.preview(&data));
    assert_eq!(first, Some(HandoffField::Target));
    assert!(sent(&PREVIEWS).is_empty());
    dom.in_runtime(|| assert_eq!(*state.preview_in_flight.peek(), 0));
    dom.in_runtime(|| {
        assert_eq!(
            *state.status.peek(),
            Some(ChoiceStatus::Form(FormStatus::Invalid(3)))
        );
    });
    // A valid choice is previewed; the member edits the purpose before the
    // answer arrives.
    dom.in_runtime(|| {
        state.set_target("Implementation agent".into());
        state.set_purpose("Plan the pilot".into());
        state.toggle(&official(2), Toggle::Select, true);
        state.toggle(&official(2), Toggle::Confirm, true);
        assert_eq!(state.preview(&data), None);
        assert!(*state.pending.peek());
        assert_eq!(*state.preview_in_flight.peek(), 1);
        assert_eq!(
            *state.status.peek(),
            None,
            "the count goes once nothing is wrong"
        );
    });
    let _ = settled(&mut dom).await;
    assert_eq!(sent(&PREVIEWS), [request_of()]);
    dom.in_runtime(|| {
        state.set_purpose("Plan the rollout".into());
        assert!(!*state.pending.peek(), "editing cancels only the display");
        assert_eq!(
            *state.preview_in_flight.peek(),
            1,
            "the answer is still held"
        );
    });
    answer(&PREVIEWS, Ok(preview_of(true)));
    let _ = settled(&mut dom).await;
    dom.in_runtime(|| {
        assert_eq!(*state.shown.peek(), None, "the answer of an edited choice");
        assert!(!*state.pending.peek());
        assert_eq!(
            *state.preview_in_flight.peek(),
            0,
            "the stale answer was consumed"
        );
    });
    // Positive control: the newest request of an unchanged choice shows its
    // answer.
    dom.in_runtime(|| assert_eq!(state.preview(&data), None));
    let _ = settled(&mut dom).await;
    answer(&PREVIEWS, Ok(preview_of(true)));
    let _ = settled(&mut dom).await;
    dom.in_runtime(|| {
        let shown = state.shown.peek().clone().expect("shown");
        assert_eq!(shown.request.purpose, "Plan the rollout");
        assert_eq!(shown.preview, preview_of(true));
        assert_eq!(*state.preview_in_flight.peek(), 0);
    });
}

#[tokio::test(flavor = "current_thread")]
async fn nothing_is_exported_without_a_shown_preview() {
    let (mut dom, probe) = frame_dom();
    let html = settled(&mut dom).await;
    let state = state_of(&dom, probe);
    // No preview: no execution area at all.
    assert!(!html.contains("handoff-export"), "{html}");
    // A preview with an item not confirmed: `Export bundle` is there but
    // blocked, with its reason beside it, and starting it sends nothing.
    dom.in_runtime(|| {
        let mut shown = state.shown;
        shown.set(Some(shown_of(false)));
    });
    let html = settled(&mut dom).await;
    let button = tag_of(&html, "handoff-export-button");
    assert!(button.contains("aria-disabled=\"true\""), "{button}");
    assert!(
        button.contains("aria-describedby=\"handoff-export-button-reason handoff-export-notice\""),
        "{button}"
    );
    assert!(
        html.contains(&format!(
            "<p id=\"handoff-export-button-reason\" class=\"action-reason\">{}</p>",
            en(Msg::ConfirmAndPreview)
        )),
        "{html}"
    );
    let mut export = dom.in_runtime(|| state.export.peek().clone());
    assert_eq!(export.start(Some(&shown_of(false))), None);
    assert!(sent(&EXPORTS).is_empty());
    // An exportable preview: the button can be used.
    dom.in_runtime(|| {
        let mut shown = state.shown;
        shown.set(Some(shown_of(true)));
    });
    let html = settled(&mut dom).await;
    let button = tag_of(&html, "handoff-export-button");
    assert!(!button.contains("aria-disabled"), "{button}");
    // Any edit takes the preview and the execution area away.
    dom.in_runtime(|| state.set_purpose("Plan the pilot.".into()));
    let html = settled(&mut dom).await;
    assert!(!html.contains("handoff-export"), "{html}");
    dom.in_runtime(|| assert_eq!(*state.shown.peek(), None));
    assert!(sent(&EXPORTS).is_empty());
}

#[test]
fn the_preview_names_recipient_purpose_and_effect_in_a_permission_panel() {
    let mut request = request_of();
    request.target = "Review agent".into();
    request.purpose = "Check the rollout plan".into();
    let mut dom = VirtualDom::new_with_props(
        PreviewResult,
        PreviewResultProps {
            preview: preview_of(true),
            request,
            stale: false,
        },
    );
    dom.rebuild_in_place();
    let html = dioxus_ssr::render(&dom);
    let panel = &html[html
        .find("id=\"handoff-permission\"")
        .unwrap_or_else(|| panic!("{html}"))..];
    assert!(
        panel.contains(&format!(">{}</h3>", en(Msg::HandoffPermissionHeading))),
        "{panel}"
    );
    // Who receives it and what for are the request's own words; what is
    // included, what it allows and what becomes of copies are fixed.
    for (label, value) in [
        ("Recipient", "Review agent"),
        ("Purpose", "Check the rollout plan"),
        (
            "What is included",
            "Only the items you selected and confirmed",
        ),
        (
            "What it allows",
            "Reading only; it grants no permission to write to or execute anything in IdeaPot",
        ),
        ("Copies", "Copies given outside cannot be recalled"),
    ] {
        assert!(
            panel.contains(&format!("<dt>{label}</dt><dd>{value}</dd>")),
            "{label}: {panel}"
        );
    }
    assert_eq!(panel.matches("<dt>").count(), 5, "{panel}");
}

// ── The export ─────────────────────────────────────────────────────────────

#[tokio::test(flavor = "current_thread")]
async fn an_unknown_export_stays_in_the_export_area_without_a_preview() {
    let (mut dom, probe) = frame_dom();
    let _ = settled(&mut dom).await;
    let state = state_of(&dom, probe);
    // An export of the shown preview is on its way.
    dom.in_runtime(|| {
        let mut shown = state.shown;
        shown.set(Some(shown_of(true)));
        state.export();
    });
    let _ = settled(&mut dom).await;
    let first = sent(&EXPORTS);
    assert_eq!(first.len(), 1);
    let commands = dom
        .in_runtime(|| *probe.commands.peek())
        .expect("the layout's store");
    dom.in_runtime(|| {
        let kept = commands.of(topic()).expect("kept at once");
        assert!(kept.export.pending);
        assert_eq!(kept.export.retained.as_ref(), Some(&first[0]));
    });
    // A move to another topic remounts the frame: the new frame has no preview,
    // and the request on its way is unknown now.
    dom.in_runtime(|| {
        let mut moves = probe.moves;
        moves += 1;
    });
    let html = settled(&mut dom).await;
    let remounted = state_of(&dom, probe);
    assert!(remounted != state, "a new frame");
    dom.in_runtime(|| {
        assert_eq!(*remounted.shown.peek(), None);
        assert!(remounted.export.peek().attempt.unknown);
    });
    // The execution area stays with the unknown line and the same `Export
    // bundle`, usable.
    assert!(html.contains("id=\"handoff-export\""), "{html}");
    assert!(!html.contains("handoff-result"), "{html}");
    let status = tag_of(&html, "handoff-export-status");
    assert!(status.contains("role=\"alert\""), "{status}");
    assert!(html.contains(&en(Msg::FormUnknown)), "{html}");
    let button = tag_of(&html, "handoff-export-button");
    assert!(!button.contains("disabled"), "{button}");
    assert!(
        html.contains(&format!(">{}</button>", en(Msg::ExportSubmit))),
        "{html}"
    );
    // Pressing it sends exactly the kept request: the same command id.
    dom.in_runtime(|| remounted.export());
    let _ = settled(&mut dom).await;
    let again = sent(&EXPORTS);
    assert_eq!(again.len(), 2);
    assert_eq!(again[1], first[0]);
    // The server confirms it: the area goes, the store keeps nothing and the
    // records are read again.
    let revision = dom.in_runtime(|| *probe.revision.peek());
    answer(&EXPORTS, Ok(receipt(1)));
    let html = settled(&mut dom).await;
    assert!(!html.contains("handoff-export-status"), "{html}");
    dom.in_runtime(|| {
        assert!(remounted.export.peek().attempt.is_clear());
        assert_eq!(commands.of(topic()), None);
        assert!(*probe.revision.peek() > revision);
    });
}

#[tokio::test(flavor = "current_thread")]
async fn a_choice_edited_after_a_refused_export_blocks_export_with_the_refusal_kept() {
    let (mut dom, probe) = frame_dom();
    let _ = settled(&mut dom).await;
    let state = state_of(&dom, probe);
    // An export of the shown preview is refused: the bundle changed.
    dom.in_runtime(|| {
        let mut shown = state.shown;
        shown.set(Some(shown_of(true)));
        state.export();
    });
    let _ = settled(&mut dom).await;
    assert_eq!(sent(&EXPORTS).len(), 1);
    answer(
        &EXPORTS,
        Err(crate::test_support::coded(
            MessageCodeWire::HandoffBundleChanged,
        )),
    );
    let _ = settled(&mut dom).await;
    // The member edits the choice: the preview goes, the refusal stays in
    // the execution area, and `Export bundle` is blocked with the way
    // forward beside it.
    dom.in_runtime(|| state.set_purpose("Plan the rollout".into()));
    let html = settled(&mut dom).await;
    dom.in_runtime(|| assert_eq!(*state.shown.peek(), None));
    let button = tag_of(&html, "handoff-export-button");
    assert!(button.contains("aria-disabled=\"true\""), "{button}");
    assert!(
        html.contains(&format!(
            "<p id=\"handoff-export-button-reason\" class=\"action-reason\">{}</p>",
            en(Msg::PreviewFirst)
        )),
        "{html}"
    );
    let status = &html[html
        .find("id=\"handoff-export-status\"")
        .unwrap_or_else(|| panic!("{html}"))..];
    assert!(
        status.contains(
            &crate::test_support::said(MessageCodeWire::HandoffBundleChanged)
                .replace('\'', "&#39;")
        ),
        "{status}"
    );
    assert_eq!(sent(&EXPORTS).len(), 1);
}

#[tokio::test(flavor = "current_thread")]
async fn an_export_found_recorded_earlier_lands_on_its_result() {
    let (mut dom, probe) = frame_dom();
    let _ = settled(&mut dom).await;
    let state = state_of(&dom, probe);
    // The handoff screen is shown; an export of the shown preview is sent.
    dom.in_runtime(|| {
        let mut screen = state.screen;
        screen.set(true);
        let mut shown = state.shown;
        shown.set(Some(shown_of(true)));
        state.export();
    });
    let _ = settled(&mut dom).await;
    assert_eq!(sent(&EXPORTS).len(), 1);
    // The server answers with the record found earlier, without its bytes.
    answer(
        &EXPORTS,
        Ok(HandoffExportReceiptWire {
            bundle_json: None,
            ..receipt(3)
        }),
    );
    let _ = settled(&mut dom).await;
    dom.in_runtime(|| {
        assert_eq!(
            state.export.peek().outcome,
            Some(ExportOutcome::Recorded { export: 3 })
        );
        assert_eq!(*state.focus.peek(), Some(HandoffFocus::Export));
    });
    assert_eq!(HandoffFocus::Export.element_id(), "handoff-export-result");
}

#[tokio::test(flavor = "current_thread")]
async fn a_changed_choice_never_resends_a_lost_export() {
    let (mut dom, probe) = frame_dom();
    let _ = settled(&mut dom).await;
    let state = state_of(&dom, probe);
    let data = candidates_read();
    // The member chooses, previews and exports; the answer is lost.
    dom.in_runtime(|| {
        state.set_target("Implementation agent".into());
        state.set_purpose("Plan the pilot".into());
        state.toggle(&official(2), Toggle::Select, true);
        state.toggle(&official(2), Toggle::Confirm, true);
        let mut shown = state.shown;
        shown.set(Some(shown_of(true)));
        state.export();
    });
    let _ = settled(&mut dom).await;
    let first = sent(&EXPORTS);
    assert_eq!(first.len(), 1);
    answer(&EXPORTS, Err(transport()));
    let _ = settled(&mut dom).await;
    dom.in_runtime(|| assert!(state.export.peek().attempt.unknown));
    let edited = en(Msg::FormUnconfirmedEdited);
    type Change = fn(HandoffState);
    let changes: [(&str, Change, Change); 3] = [
        (
            "recipient",
            |state| state.set_target("Review agent".into()),
            |state| state.set_target("Implementation agent".into()),
        ),
        (
            "purpose",
            |state| state.set_purpose("Plan the rollout".into()),
            |state| state.set_purpose("Plan the pilot".into()),
        ),
        (
            "selection",
            |state| state.toggle(&official(2), Toggle::Confirm, false),
            |state| state.toggle(&official(2), Toggle::Confirm, true),
        ),
    ];
    for (name, change, restore) in changes {
        let before = sent(&EXPORTS).len();
        // A changed choice: nothing is sent, and the status line says why.
        dom.in_runtime(|| {
            change(state);
            state.export();
        });
        let html = settled(&mut dom).await;
        assert_eq!(sent(&EXPORTS).len(), before, "{name}");
        let status = &html[html
            .find("id=\"handoff-export-status\"")
            .unwrap_or_else(|| panic!("{name}: {html}"))..];
        assert!(status.contains(&edited), "{name}: {status}");
        // The choice as it was: the same request, the same command id.
        dom.in_runtime(|| {
            restore(state);
            state.export();
        });
        let html = settled(&mut dom).await;
        let again = sent(&EXPORTS);
        assert_eq!(again.len(), before + 1, "{name}");
        assert_eq!(again[before], first[0], "{name}");
        assert!(!html.contains(&edited), "{name}: {html}");
        answer(&EXPORTS, Err(transport()));
        let _ = settled(&mut dom).await;
    }
    // Another bundle previewed: still nothing is sent.
    let before = sent(&EXPORTS).len();
    dom.in_runtime(|| {
        state.set_purpose("Plan the rollout".into());
        assert_eq!(state.preview(&data), None);
    });
    let _ = settled(&mut dom).await;
    answer(&PREVIEWS, Ok(preview_of(true)));
    let _ = settled(&mut dom).await;
    dom.in_runtime(|| {
        assert!(state.shown.peek().is_some(), "the other bundle is shown");
        state.export();
    });
    let html = settled(&mut dom).await;
    assert_eq!(sent(&EXPORTS).len(), before);
    assert!(html.contains(&edited), "{html}");
    dom.in_runtime(|| assert!(state.export.peek().attempt.unknown));
}

/// The member chooses, previews and exports the official record v2; the
/// export's answer is lost. The frame's state and the request sent.
async fn lost_export(
    dom: &mut VirtualDom,
    probe: Probe,
) -> (HandoffState, HandoffExportRequestWire) {
    let _ = settled(dom).await;
    let state = state_of(dom, probe);
    dom.in_runtime(|| {
        state.set_target("Implementation agent".into());
        state.set_purpose("Plan the pilot".into());
        state.toggle(&official(2), Toggle::Select, true);
        state.toggle(&official(2), Toggle::Confirm, true);
        let mut shown = state.shown;
        shown.set(Some(shown_of(true)));
        state.export();
    });
    let _ = settled(dom).await;
    let first = sent(&EXPORTS);
    assert_eq!(first.len(), 1);
    answer(&EXPORTS, Err(transport()));
    let _ = settled(dom).await;
    dom.in_runtime(|| assert!(state.export.peek().attempt.unknown));
    (state, first[0].clone())
}

#[tokio::test(flavor = "current_thread")]
async fn a_read_that_moves_the_choice_on_never_blocks_resending_a_lost_export() {
    let (mut dom, probe) = frame_dom();
    let (state, first) = lost_export(&mut dom, probe).await;
    // A candidate read finds the official record at v3: the choice keeps v2
    // with its confirmation withdrawn. The member changed nothing.
    let mut moved = candidates_read();
    moved.items[0].item = official(3);
    dom.in_runtime(|| {
        state.after_read(&moved.items);
        let picks = state.picks.peek();
        let pick = picks.values().next().expect("still chosen");
        assert_eq!(pick.item, official(2));
        assert!(!pick.confirmed, "the read withdrew the confirmation");
    });
    // `Export bundle` resends exactly the retained request: the server
    // judges it again.
    dom.in_runtime(|| state.export());
    let html = settled(&mut dom).await;
    let again = sent(&EXPORTS);
    assert_eq!(again.len(), 2);
    assert_eq!(again[1], first);
    assert!(!html.contains(&en(Msg::FormUnconfirmedEdited)), "{html}");
}

#[tokio::test(flavor = "current_thread")]
async fn a_reverted_edit_then_a_reconciling_read_still_resends_a_lost_export() {
    let (mut dom, probe) = frame_dom();
    let (state, first) = lost_export(&mut dom, probe).await;
    // The member names another recipient, then puts the first one back.
    dom.in_runtime(|| {
        state.set_target("Review agent".into());
        state.set_target("Implementation agent".into());
    });
    // A live candidate read moves the official record on: the choice keeps
    // v2 with its confirmation withdrawn, which the member did not do.
    let mut moved = candidates_read();
    moved.items[0].item = official(3);
    dom.in_runtime(|| {
        state.after_read(&moved.items);
        let picks = state.picks.peek();
        assert!(!picks.values().next().expect("still chosen").confirmed);
    });
    // Nothing the member changed differs: the same request, the same command.
    dom.in_runtime(|| state.export());
    let html = settled(&mut dom).await;
    let again = sent(&EXPORTS);
    assert_eq!(again.len(), 2);
    assert_eq!(again[1], first);
    assert!(!html.contains(&en(Msg::FormUnconfirmedEdited)), "{html}");
}

#[tokio::test(flavor = "current_thread")]
async fn a_member_edit_still_blocks_a_lost_export_after_a_failed_read() {
    let (mut dom, probe) = frame_dom();
    let (state, first) = lost_export(&mut dom, probe).await;
    // The member names another recipient; then a handoff read fails (the
    // choice's items and preview go, the typed recipient stays) and the
    // next read succeeds.
    let data = candidates_read();
    dom.in_runtime(|| {
        state.set_target("Review agent".into());
        state.after_failed_read();
        state.after_read(&data.items);
        assert_eq!(*state.target.peek(), "Review agent");
        state.export();
    });
    let html = settled(&mut dom).await;
    // Nothing is sent: the screen shows another recipient than the request.
    assert_eq!(sent(&EXPORTS).len(), 1);
    let status = &html[html
        .find("id=\"handoff-export-status\"")
        .unwrap_or_else(|| panic!("{html}"))..];
    assert!(status.contains(&en(Msg::FormUnconfirmedEdited)), "{status}");
    // The choice made exactly as the request again: the same command.
    dom.in_runtime(|| {
        state.set_target("Implementation agent".into());
        state.toggle(&official(2), Toggle::Select, true);
        state.toggle(&official(2), Toggle::Confirm, true);
        state.export();
    });
    let _ = settled(&mut dom).await;
    let again = sent(&EXPORTS);
    assert_eq!(again.len(), 2);
    assert_eq!(again[1], first);
}

#[tokio::test(flavor = "current_thread")]
async fn a_lost_command_refuses_the_frame_through_the_handoff_read() {
    let (mut dom, probe) = frame_dom();
    let html = settled(&mut dom).await;
    assert!(html.contains("refused=false"), "{html}");
    let state = state_of(&dom, probe);
    let reads = dom.in_runtime(|| *probe.reads.peek());
    assert!(reads >= 1);
    // The member is removed; nothing has read the topic since.
    dom.in_runtime(|| {
        let mut gone = probe.gone;
        gone.set(true);
        let mut shown = state.shown;
        shown.set(Some(shown_of(true)));
        state.export();
    });
    let _ = settled(&mut dom).await;
    // The export finds the topic gone: the request is dropped, and the
    // handoff read runs again and is refused, so the frame is refused.
    answer(
        &EXPORTS,
        Err(crate::test_support::coded(
            ideapot_wire::MessageCodeWire::NotFound,
        )),
    );
    let html = settled(&mut dom).await;
    assert!(dom.in_runtime(|| *probe.reads.peek()) > reads);
    assert!(html.contains("refused=true"), "{html}");
    dom.in_runtime(|| assert!(state.export.peek().attempt.is_clear()));
}

#[tokio::test(flavor = "current_thread")]
async fn a_frame_refusal_clears_the_handoff_and_its_kept_requests() {
    let (mut dom, probe) = refusal_dom();
    let _ = settled(&mut dom).await;
    let state = state_of(&dom, probe);
    let commands = dom
        .in_runtime(|| *probe.commands.peek())
        .expect("the layout's store");
    // An export whose answer was lost, a delivery statement on its way, a
    // chosen item and a shown preview.
    dom.in_runtime(|| {
        state.set_target("Implementation agent".into());
        state.toggle(&official(2), Toggle::Select, true);
        let mut shown = state.shown;
        shown.set(Some(shown_of(true)));
        state.export();
    });
    let _ = settled(&mut dom).await;
    answer(&EXPORTS, Err(transport()));
    let _ = settled(&mut dom).await;
    dom.in_runtime(|| {
        assert!(state.export.peek().attempt.unknown);
        state.set_delivery_date(1, "2026-11-10".into());
        state.set_delivery_acknowledged(1, true);
        assert_eq!(state.submit_delivery(1, 0, TODAY), None);
    });
    let _ = settled(&mut dom).await;
    assert_eq!(sent(&DELIVERIES).len(), 1);
    // Positive control: the frame holds all of it, and so does the app
    // layout's store.
    let html = settled(&mut dom).await;
    assert!(html.contains("refusal=None"), "{html}");
    dom.in_runtime(|| {
        let kept = commands.of(topic()).expect("kept");
        assert!(kept.export.unknown && kept.delivery.pending);
        assert!(!state.picks.peek().is_empty());
    });
    // A coded refusal of the topic: the frame's one reaction clears the
    // handoff and the store's entry of the topic.
    dom.in_runtime(|| {
        let mut reload = probe.reload;
        reload += 1;
    });
    let html = settled(&mut dom).await;
    assert!(html.contains("refusal=Some(TopicUnavailable)"), "{html}");
    let revision = dom.in_runtime(|| {
        assert_eq!(commands.of(topic()), None);
        assert!(state.export.peek().attempt.is_clear());
        assert_eq!(state.export.peek().outcome, None);
        assert!(state.delivery.peek().attempt.is_clear());
        assert!(state.picks.peek().is_empty());
        assert_eq!(*state.target.peek(), "");
        assert_eq!(*state.shown.peek(), None);
        *probe.revision.peek()
    });
    // The late answer of the statement sent before the refusal settles
    // nothing: no request comes back to the store, nothing is read again.
    answer(
        &DELIVERIES,
        Ok(HandoffDeliveryReceiptWire {
            delivery: 1,
            cursor: "c9".into(),
        }),
    );
    let _ = settled(&mut dom).await;
    dom.in_runtime(|| {
        assert_eq!(commands.of(topic()), None);
        assert!(state.delivery.peek().attempt.is_clear());
        assert_eq!(*probe.revision.peek(), revision);
    });
}

#[tokio::test(flavor = "current_thread")]
async fn a_delivery_notification_reads_the_handoff_again() {
    let (mut dom, probe) = frame_dom();
    let _ = settled(&mut dom).await;
    let state = state_of(&dom, probe);
    let reads = dom.in_runtime(|| *probe.reads.peek());
    dom.in_runtime(|| {
        let read = probe.read.peek().expect("the frame's read");
        assert_eq!(read.snapshot().expect("initial read").minimum, None);
    });
    dom.in_runtime(|| {
        let mut shown = state.shown;
        shown.set(Some(shown_of(true)));
    });
    // A delivery of this topic, with no screen to ask for it: the records
    // are read again, and the preview is not stale (a delivery changes
    // nothing it was judged on).
    notify(&mut dom, probe, ChangeKind::Delivery, "delivery-1");
    dom.in_runtime(|| {
        let read = probe.read.peek().expect("the frame's read");
        assert_eq!(
            read.snapshot().expect("retained read").minimum,
            None,
            "a notification cannot relabel the old snapshot before its read answers"
        );
    });
    let _ = settled(&mut dom).await;
    let after = dom.in_runtime(|| *probe.reads.peek());
    assert!(after > reads, "{after} after {reads}");
    dom.in_runtime(|| {
        assert_eq!(*state.last_relevant.peek(), None);
        assert!(state.shown.peek().is_some());
        let read = probe.read.peek().expect("the frame's read");
        let snapshot = read.snapshot().expect("notification read");
        assert_eq!(snapshot.cursor, "c1", "the returned cursor need not change");
        assert_eq!(snapshot.minimum.as_deref(), Some("delivery-1"));
    });
    // Positive control: a change of what the preview was judged on marks
    // it stale (its cursor is newer than the one it was made under).
    notify(&mut dom, probe, ChangeKind::Concept, "concept-1");
    let _ = settled(&mut dom).await;
    dom.in_runtime(|| {
        assert_eq!(*state.last_relevant.peek(), Some("concept-1".to_owned()));
        let shown = state.shown.peek().clone().expect("kept");
        assert_ne!(shown.under, *state.last_relevant.peek(), "stale");
    });
}

// ── The frame's refusal ────────────────────────────────────────────────────

fn unanswered<W>(
    _topic: String,
    _minimum: Option<String>,
) -> std::future::Pending<Result<ideapot_wire::ReflectedReadWire<W>, ServerFnError>> {
    std::future::pending()
}

/// The app layout's store above a frame whose reads never answer and whose
/// read again (`reload`) is answered with a coded refusal of the topic: the
/// frame's one reaction, wired as the frame wires it.
#[component]
fn RefusalLayout() -> Element {
    crate::artifacts::handoff::use_handoff_commands_provider();
    let probe = use_context::<Probe>();
    let commands = use_context::<HandoffCommands>();
    use_hook(|| {
        let mut kept = probe.commands;
        kept.set(Some(commands));
    });
    rsx! { RefusalFrame {} }
}

#[component]
fn RefusalFrame() -> Element {
    use crate::topic_frame::{use_frame_refusal, use_panel_read, FrameRead, PanelFrame};
    let probe = use_context::<Probe>();
    let latch = probe.latch;
    let revision = use_signal(|| 0_u64);
    let understanding = use_panel_read(
        FrameRead::Understanding,
        &[],
        "topic".into(),
        revision,
        probe.reload,
        latch,
        unanswered,
    );
    let agreement = use_panel_read(
        FrameRead::Agreement,
        &[],
        "topic".into(),
        revision,
        probe.reload,
        latch,
        unanswered,
    );
    let concepts = crate::relation_list::use_concepts_read_from(
        "topic".into(),
        revision,
        probe.reload,
        latch,
        use_signal(|| false),
        unanswered,
    );
    let triggers = ReadTriggers {
        revision,
        reload: probe.reload,
        active: Some(use_signal(|| false)),
    };
    let impact =
        crate::topic_frame::use_impact_read_from("topic".into(), triggers, latch, unanswered);
    let executions =
        crate::topic_frame::use_executions_read_from("topic".into(), triggers, latch, unanswered);
    let artifacts =
        crate::topic_frame::use_artifacts_read_from("topic".into(), triggers, latch, unanswered);
    let handoff_read =
        crate::topic_frame::use_handoff_read_from("topic".into(), triggers, latch, unanswered);
    let handoff = use_handoff_state_from(
        topic().to_string(),
        probe.revision,
        fake_preview,
        fake_export,
        fake_delivery,
    );
    use_hook(|| {
        let mut kept = probe.state;
        kept.set(Some(handoff));
    });
    let assistant = crate::private_facilitator::use_assistant_state();
    let unstarted = crate::topic_frame::use_unstarted_reads(latch);
    let panels = PanelFrame {
        understanding,
        agreement,
        concepts,
        impact,
        executions,
        artifacts,
        handoff_read,
        client_relay: unstarted.client_relay,
        client_relay_summary: unstarted.client_relay_summary,
        sharing_policy: unstarted.sharing_policy,
        connector_scopes: unstarted.connector_scopes,
        understanding_forms: crate::understanding_forms::use_understanding_forms(revision),
        agreement_forms: crate::agreement_forms::use_agreement_forms(revision),
        concept_forms: crate::concept_forms::use_concept_forms(revision),
        impact_forms: crate::impact_forms::use_impact_forms(revision, revision),
        artifact_forms: crate::artifact_forms::use_artifact_forms(revision),
        client_relay_forms: crate::client_relay_forms::use_client_relay_forms(revision),
        settings_forms: crate::settings_forms::use_settings_forms(revision),
        handoff,
        assistant,
        sharing: crate::sharing_preview::use_sharing_state(assistant.session, revision),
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
    rsx! {
        p { "refusal={refusal:?}" }
    }
}

fn refusal_dom() -> (VirtualDom, Probe) {
    let mut dom = VirtualDom::new(RefusalLayout);
    let probe = dom.in_scope(ScopeId::ROOT, || Probe {
        moves: Signal::new(0),
        revision: Signal::new(0),
        reload: Signal::new(0),
        active: Signal::new(false),
        latch: Signal::new(FrameLatch::default()),
        gone: Signal::new(false),
        reads: Signal::new(0),
        state: Signal::new(None),
        read: Signal::new(None),
        commands: Signal::new(None),
        live: live(),
        data: Signal::new(candidates_read()),
    });
    dom.provide_root_context(probe);
    dom.provide_root_context(probe.live);
    dom.rebuild_in_place();
    (dom, probe)
}

// ── The server's sentences on the drawn fields ─────────────────────────────

/// The choice form drawn with the refusal of `code` on `field`.
#[component]
fn ChoiceHarness(field: HandoffField, code: MessageCodeWire) -> Element {
    let state = use_idle_handoff(topic().to_string());
    use_hook(|| {
        let (mut issues, mut status) = (state.issues, state.status);
        let refusal = crate::test_support::refusal(code);
        issues.set(Issues::new(vec![Issue {
            field,
            message: Msg::Refused(refusal),
        }]));
        status.set(Some(ChoiceStatus::Form(FormStatus::Rejected(refusal))));
    });
    rsx! { ChoiceForm { state, data: Rc::new(candidates_read()) } }
}

/// Whether the control `id` is invalid and described by its error line, in
/// `html`.
fn linked(html: &str, id: &str, message: &str) -> bool {
    let Some(at) = html.find(&format!("id=\"{id}\"")) else {
        return false;
    };
    let control = &html[at..];
    let control = &control[..control.find('>').unwrap_or(control.len())];
    control.contains("aria-invalid=\"true\"")
        && control.contains(&format!("{id}-error"))
        && html.contains(&format!("id=\"{id}-error\""))
        // The renderer escapes an apostrophe (`can't`).
        && html.contains(&message.replace('\'', "&#39;"))
}

/// Whether the choice form maps the refusal of `code` to one of its fields
/// and shows it on that field's control (the target, the purpose or the
/// items' group).
pub(crate) fn server_code_is_linked(code: MessageCodeWire) -> bool {
    let PreviewFailure::Refused { field, .. } = preview_failure(&crate::test_support::coded(code))
    else {
        return false;
    };
    let mut dom = VirtualDom::new_with_props(ChoiceHarness, ChoiceHarnessProps { field, code });
    dom.rebuild_in_place();
    let html = dioxus_ssr::render(&dom);
    linked(&html, field.id(), &crate::test_support::said(code))
}

#[test]
fn the_choice_ties_the_servers_refusals_to_its_three_fields() {
    use ideapot_wire::RefusalFieldWire as F;
    for (code, field) in [
        (
            MessageCodeWire::Required {
                field: F::HandoffTarget,
            },
            HandoffField::Target,
        ),
        (
            MessageCodeWire::TooLong {
                field: F::HandoffPurpose,
                limit: 2000,
            },
            HandoffField::Purpose,
        ),
        (
            MessageCodeWire::HandoffSelectionChanged,
            HandoffField::Items,
        ),
        (MessageCodeWire::HandoffTooLarge, HandoffField::Items),
    ] {
        assert!(server_code_is_linked(code), "{code:?}");
        assert_eq!(
            preview_failure(&crate::test_support::coded(code)),
            PreviewFailure::Refused {
                field,
                refusal: crate::test_support::refusal(code)
            }
        );
    }
    // The delivery's and the export's refusals are not the choice's.
    for code in [
        MessageCodeWire::DateFormat {
            field: F::DeliveryDate,
        },
        MessageCodeWire::ConfirmDelivery,
        MessageCodeWire::HandoffBundleChanged,
        MessageCodeWire::NotFound,
    ] {
        assert!(!server_code_is_linked(code), "{code:?}");
    }
}

// ── The delivery statement ─────────────────────────────────────────────────

/// Nothing is later than this day (the browser's UTC date in the tests).
const TODAY: &str = "9999-12-31";
/// 2026-11-10 00:00:00 UTC.
const NOV_10: i64 = 1_794_268_800_000_000;

fn delivered_on(delivery: u64) -> HandoffDeliveryRecordWire {
    HandoffDeliveryRecordWire {
        delivery,
        confirmed_by: "jun".into(),
        delivered_on_micros: NOV_10,
    }
}

/// Export `export` of the official record, exported on 2026-11-10.
fn export_record(
    export: u64,
    delivery: Option<HandoffDeliveryRecordWire>,
) -> HandoffExportRecordWire {
    HandoffExportRecordWire {
        export,
        context_version: 9,
        item_count: 1,
        exported_by: "mina".into(),
        exported_at_micros: NOV_10,
        target: "Implementation agent".into(),
        purpose: "Plan the pilot".into(),
        items: vec!["Official record v2".into()],
        bundle_sha256: SHA.into(),
        delivery,
        item_refs: Vec::new(),
        redelivers: None,
        redelivered_as: Vec::new(),
        comparison: None,
    }
}

/// The handoff read holding `records` of `total` exports.
fn holding(dom: &VirtualDom, probe: Probe, records: Vec<HandoffExportRecordWire>, total: u64) {
    dom.in_runtime(|| {
        let mut data = probe.data;
        data.set(HandoffCandidatesWire {
            records,
            records_total: total,
            ..candidates_read()
        });
    });
}

fn delivery_receipt() -> HandoffDeliveryReceiptWire {
    HandoffDeliveryReceiptWire {
        delivery: 1,
        cursor: "c9".into(),
    }
}

/// Opens the delivery statement form of export 1, states the delivery on
/// 2026-11-10 and lets its answer be lost: the statement's outcome is
/// unknown.
async fn unknown_statement(dom: &mut VirtualDom, state: HandoffState) {
    dom.in_runtime(|| {
        let mut on_demand = state.delivery_slot(1).on_demand;
        on_demand.write().opened();
        state.set_delivery_date(1, "2026-11-10".into());
        state.set_delivery_acknowledged(1, true);
        assert_eq!(state.submit_delivery(1, NOV_10, TODAY), None);
    });
    let _ = settled(dom).await;
    assert_eq!(sent(&DELIVERIES).len(), 1);
    answer(&DELIVERIES, Err(transport()));
    let _ = settled(dom).await;
    dom.in_runtime(|| assert!(state.delivery.peek().unknown_for(1)));
}

#[tokio::test(flavor = "current_thread")]
async fn a_delivery_reports_date_and_confirmation_at_once() {
    use DeliveryField::{Confirm, Date};
    let messages = |issues: Issues<DeliveryField>| -> Vec<(DeliveryField, Msg)> {
        issues
            .into_vec()
            .into_iter()
            .map(|issue| (issue.field, issue.message))
            .collect()
    };
    // Nothing given: both at once, in field order, in the catalog's words of
    // the server's sentences.
    assert_eq!(
        messages(delivery_issues("", TODAY, NOV_10, false)),
        [
            (Date, Msg::DeliveryDateRequired),
            (Confirm, Msg::DeliveryConfirmFile)
        ]
    );
    assert_eq!(
        messages(delivery_issues("2026-11-11", "2026-11-10", NOV_10, false)),
        [
            (Date, Msg::DeliveredInFuture),
            (Confirm, Msg::DeliveryConfirmFile)
        ]
    );
    assert_eq!(
        messages(delivery_issues("2026-11-09", "2026-11-10", NOV_10, true)),
        [(Date, Msg::DeliveredBeforeExport)]
    );
    assert!(delivery_issues("2026-11-10", "2026-11-10", NOV_10, true).is_empty());
    // The form on its row: nothing is sent, the count is said, both controls
    // are invalid and described, and the first takes the focus.
    let (mut dom, probe) = frame_dom();
    holding(&dom, probe, vec![export_record(1, None)], 1);
    let _ = settled(&mut dom).await;
    let state = state_of(&dom, probe);
    let first = dom.in_runtime(|| state.submit_delivery(1, NOV_10, "2026-11-10"));
    assert_eq!(first, Some(Date));
    let html = settled(&mut dom).await;
    assert!(sent(&DELIVERIES).is_empty());
    assert!(html.contains(&en(Msg::FormInvalid(2))), "{html}");
    assert!(
        linked(&html, &Date.id(1), &en(Msg::DeliveryDateRequired)),
        "{html}"
    );
    assert!(
        linked(&html, &Confirm.id(1), &en(Msg::DeliveryConfirmFile)),
        "{html}"
    );
    // Correcting one: its problem goes and the count follows.
    dom.in_runtime(|| state.set_delivery_acknowledged(1, true));
    let html = settled(&mut dom).await;
    assert!(html.contains(&en(Msg::FormInvalid(1))), "{html}");
    assert!(!html.contains(&en(Msg::DeliveryConfirmFile)), "{html}");
    assert!(sent(&DELIVERIES).is_empty());
}

#[tokio::test(flavor = "current_thread")]
async fn a_kept_delivery_reopens_its_row_with_the_retained_inputs() {
    let (mut dom, probe) = frame_dom();
    holding(&dom, probe, vec![export_record(1, None)], 1);
    let _ = settled(&mut dom).await;
    let state = state_of(&dom, probe);
    let commands = dom
        .in_runtime(|| *probe.commands.peek())
        .expect("the layout's store");
    // The statement is on its way when a move to another topic remounts the frame.
    dom.in_runtime(|| {
        state.set_delivery_date(1, "2026-11-10".into());
        state.set_delivery_acknowledged(1, true);
        assert_eq!(state.submit_delivery(1, NOV_10, TODAY), None);
    });
    let _ = settled(&mut dom).await;
    let first = sent(&DELIVERIES);
    assert_eq!(first.len(), 1);
    dom.in_runtime(|| {
        let mut moves = probe.moves;
        moves += 1;
    });
    let html = settled(&mut dom).await;
    let remounted = state_of(&dom, probe);
    assert!(remounted != state, "a new frame");
    // The row's form is open again with the date and the confirmation of the
    // kept request, and says its outcome is unknown.
    dom.in_runtime(|| {
        assert!(remounted.delivery.peek().unknown_for(1));
        let slot = remounted.kept_delivery_slot(1).expect("restored");
        assert_eq!(slot.draft.peek().date, "2026-11-10");
        assert!(slot.draft.peek().acknowledged);
        assert!(slot.on_demand.peek().open);
    });
    assert!(
        tag_of(&html, "handoff-delivery-1-toggle").contains("aria-expanded=\"true\""),
        "{html}"
    );
    assert!(
        !tag_of(&html, "handoff-delivery-1-form").contains("hidden"),
        "{html}"
    );
    assert!(
        tag_of(&html, "handoff-delivery-1-date").contains("value=\"2026-11-10\""),
        "{html}"
    );
    assert!(
        tag_of(&html, "handoff-delivery-1-ack").contains("checked"),
        "{html}"
    );
    assert!(
        tag_of(&html, "handoff-delivery-1-status").contains("role=\"alert\""),
        "{html}"
    );
    assert!(html.contains(&en(Msg::FormUnknown)), "{html}");
    // The same submit sends exactly the kept request: the same command id.
    dom.in_runtime(|| assert_eq!(remounted.submit_delivery(1, NOV_10, TODAY), None));
    let _ = settled(&mut dom).await;
    let again = sent(&DELIVERIES);
    assert_eq!(again.len(), 2);
    assert_eq!(again[1], first[0]);
    // Confirmed: the store keeps nothing, the form closes and says so.
    holding(
        &dom,
        probe,
        vec![export_record(1, Some(delivered_on(1)))],
        1,
    );
    answer(&DELIVERIES, Ok(delivery_receipt()));
    let html = settled(&mut dom).await;
    dom.in_runtime(|| assert_eq!(commands.of(topic()), None));
    assert!(!html.contains("handoff-delivery-1-toggle"), "{html}");
    assert!(
        html.contains(&en(Msg::DeliveryRecorded { export: 1 })),
        "{html}"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn an_edited_delivery_is_not_sent_while_the_earlier_one_is_unknown() {
    let (mut dom, probe) = frame_dom();
    holding(&dom, probe, vec![export_record(1, None)], 1);
    let _ = settled(&mut dom).await;
    let state = state_of(&dom, probe);
    unknown_statement(&mut dom, state).await;
    let first = sent(&DELIVERIES);
    // Another date: nothing is sent and the form says why.
    dom.in_runtime(|| {
        state.set_delivery_date(1, "2026-11-11".into());
        assert_eq!(state.submit_delivery(1, NOV_10, TODAY), None);
    });
    let html = settled(&mut dom).await;
    assert_eq!(sent(&DELIVERIES).len(), 1);
    assert!(html.contains(&en(Msg::FormUnconfirmedEdited)), "{html}");
    assert!(!html.contains(&en(Msg::FormUnknown)), "{html}");
    // The date back, the confirmation withdrawn: still not the same input.
    dom.in_runtime(|| {
        state.set_delivery_date(1, "2026-11-10".into());
        state.set_delivery_acknowledged(1, false);
        assert_eq!(state.submit_delivery(1, NOV_10, TODAY), None);
    });
    let _ = settled(&mut dom).await;
    assert_eq!(sent(&DELIVERIES).len(), 1);
    // The same input again: exactly the kept request.
    dom.in_runtime(|| {
        state.set_delivery_acknowledged(1, true);
        assert_eq!(state.submit_delivery(1, NOV_10, TODAY), None);
    });
    let html = settled(&mut dom).await;
    let again = sent(&DELIVERIES);
    assert_eq!(again.len(), 2);
    assert_eq!(again[1], first[0]);
    assert!(!html.contains(&en(Msg::FormUnconfirmedEdited)), "{html}");
}

#[tokio::test(flavor = "current_thread")]
async fn an_unconfirmed_delivery_stays_offered_after_the_row_shows_it_delivered() {
    let (mut dom, probe) = frame_dom();
    holding(&dom, probe, vec![export_record(1, None)], 1);
    let _ = settled(&mut dom).await;
    let state = state_of(&dom, probe);
    unknown_statement(&mut dom, state).await;
    let first = sent(&DELIVERIES);
    // The read shows the delivery (the lost answer recorded it); a row
    // delivered without a statement of the member's is the control.
    holding(
        &dom,
        probe,
        vec![
            export_record(2, Some(delivered_on(2))),
            export_record(1, Some(delivered_on(1))),
        ],
        2,
    );
    let html = settled(&mut dom).await;
    assert!(
        tag_of(&html, "handoff-delivery-1-toggle").contains("aria-expanded=\"true\""),
        "{html}"
    );
    assert!(
        !tag_of(&html, "handoff-delivery-1-form").contains("hidden"),
        "{html}"
    );
    assert!(
        html.contains("aria-label=\"Record the delivery of export 1\""),
        "{html}"
    );
    assert!(html.contains(&en(Msg::FormUnknown)), "{html}");
    assert!(!html.contains("handoff-delivery-2-"), "{html}");
    // The same submit confirms it; only then does the opener go.
    dom.in_runtime(|| assert_eq!(state.submit_delivery(1, NOV_10, TODAY), None));
    let _ = settled(&mut dom).await;
    assert_eq!(sent(&DELIVERIES)[1], first[0]);
    answer(&DELIVERIES, Ok(delivery_receipt()));
    let html = settled(&mut dom).await;
    assert!(!html.contains("handoff-delivery-1-toggle"), "{html}");
    assert!(
        !html.contains("aria-label=\"Record the delivery of export 1\""),
        "{html}"
    );
    assert!(
        tag_of(&html, "handoff-delivery-1-outcome").contains("role=\"status\""),
        "{html}"
    );
    assert!(
        html.contains(&en(Msg::DeliveryRecorded { export: 1 })),
        "{html}"
    );
    // The form closed on the confirmation, and its landing is the row.
    dom.in_runtime(|| {
        let slot = state.kept_delivery_slot(1).expect("kept");
        let on_demand = slot.on_demand.peek().clone();
        assert!(!on_demand.open && on_demand.recorded);
        assert_eq!(
            Landing::HandoffDelivered { export: 1 }.element_id(),
            "handoff-record-1"
        );
    });
}

#[tokio::test(flavor = "current_thread")]
async fn an_unknown_delivery_stays_resendable_outside_the_window() {
    let (mut dom, probe) = frame_dom();
    holding(&dom, probe, vec![export_record(1, None)], 1);
    let _ = settled(&mut dom).await;
    let state = state_of(&dom, probe);
    unknown_statement(&mut dom, state).await;
    let first = sent(&DELIVERIES);
    // Twenty later exports push export 1 out of the read's window.
    let rows: Vec<_> = (2..=21).rev().map(|n| export_record(n, None)).collect();
    holding(&dom, probe, rows, 21);
    let html = settled(&mut dom).await;
    assert!(!html.contains("id=\"handoff-record-1\""), "{html}");
    // Its form stands at the end of the records, naming the export by its
    // number, with its kept inputs and its unknown outcome.
    let more = html.find("id=\"handoff-records-more\"").expect("the note");
    let form = html
        .find("aria-label=\"Record the delivery of export 1\"")
        .unwrap_or_else(|| panic!("{html}"));
    assert!(form > more, "{html}");
    assert!(
        html.contains(&en(Msg::DeliveryAcknowledgementOfExport { export: 1 })),
        "{html}"
    );
    assert!(
        tag_of(&html, "handoff-delivery-1-date").contains("value=\"2026-11-10\""),
        "{html}"
    );
    assert!(html.contains(&en(Msg::FormUnknown)), "{html}");
    // The same submit sends exactly the kept request.
    dom.in_runtime(|| assert_eq!(state.submit_delivery(1, 0, TODAY), None));
    let _ = settled(&mut dom).await;
    let again = sent(&DELIVERIES);
    assert_eq!(again.len(), 2);
    assert_eq!(again[1], first[0]);
    // Positive control: a definite refusal releases it, and the form goes.
    answer(
        &DELIVERIES,
        Err(crate::test_support::coded(
            MessageCodeWire::AlreadyDelivered,
        )),
    );
    let html = settled(&mut dom).await;
    assert!(
        !html.contains("aria-label=\"Record the delivery of export 1\""),
        "{html}"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn every_other_delivery_form_waits_while_a_statement_is_on_its_way() {
    let (mut dom, probe) = frame_dom();
    holding(
        &dom,
        probe,
        vec![export_record(2, None), export_record(1, None)],
        2,
    );
    let _ = settled(&mut dom).await;
    let state = state_of(&dom, probe);
    // Both forms are open; the statement of export 1 is sent.
    dom.in_runtime(|| {
        for export in [1, 2] {
            let mut on_demand = state.delivery_slot(export).on_demand;
            on_demand.write().opened();
        }
        state.set_delivery_date(1, "2026-11-10".into());
        state.set_delivery_acknowledged(1, true);
        assert_eq!(state.submit_delivery(1, NOV_10, TODAY), None);
    });
    let html = settled(&mut dom).await;
    assert_eq!(sent(&DELIVERIES).len(), 1);
    // Export 2's submit says why it waits; export 1's is the one at work.
    let other = tag_of(&html, "handoff-delivery-2-submit");
    assert!(other.contains("aria-disabled=\"true\""), "{other}");
    assert!(
        html.contains(&format!(
            "<p id=\"handoff-delivery-2-submit-reason\" class=\"action-reason\">{}</p>",
            en(Msg::DeliveryOtherPending { export: 1 })
        )),
        "{html}"
    );
    assert!(!html.contains("handoff-delivery-1-submit-reason"), "{html}");
    // Once it is answered, export 2's form can be used again.
    answer(&DELIVERIES, Ok(delivery_receipt()));
    let html = settled(&mut dom).await;
    let other = tag_of(&html, "handoff-delivery-2-submit");
    assert!(!other.contains("aria-disabled"), "{other}");
    assert!(!html.contains("handoff-delivery-2-submit-reason"), "{html}");
}

#[tokio::test(flavor = "current_thread")]
async fn every_other_delivery_form_waits_while_a_statement_is_unconfirmed() {
    let (mut dom, probe) = frame_dom();
    holding(
        &dom,
        probe,
        vec![export_record(2, None), export_record(1, None)],
        2,
    );
    let _ = settled(&mut dom).await;
    let state = state_of(&dom, probe);
    unknown_statement(&mut dom, state).await;
    // Export 2's form is open and filled in; export 1's statement is unknown.
    dom.in_runtime(|| {
        let mut on_demand = state.delivery_slot(2).on_demand;
        on_demand.write().opened();
        state.set_delivery_date(2, "2026-11-10".into());
        state.set_delivery_acknowledged(2, true);
    });
    let html = settled(&mut dom).await;
    // Export 2's submit says which export needs confirming first.
    let other = tag_of(&html, "handoff-delivery-2-submit");
    assert!(other.contains("aria-disabled=\"true\""), "{other}");
    assert!(
        html.contains(&format!(
            "<p id=\"handoff-delivery-2-submit-reason\" class=\"action-reason\">{}</p>",
            en(Msg::DeliveryOtherUnknown { export: 1 })
        )),
        "{html}"
    );
    // Export 1's own submit confirms it.
    let own = tag_of(&html, "handoff-delivery-1-submit");
    assert!(!own.contains("aria-disabled"), "{own}");
    assert!(!html.contains("handoff-delivery-1-submit-reason"), "{html}");
    // Submitting export 2 anyway sends nothing and blames nothing on it.
    dom.in_runtime(|| assert_eq!(state.submit_delivery(2, NOV_10, TODAY), None));
    let html = settled(&mut dom).await;
    assert_eq!(sent(&DELIVERIES).len(), 1);
    assert!(!html.contains(&en(Msg::FormUnconfirmedEdited)), "{html}");
    dom.in_runtime(|| assert_eq!(state.delivery_slot(2).draft.peek().status, None));
}

/// A delivery statement form drawn with the refusal of `code` on `field`.
#[component]
fn DeliveryHarness(field: DeliveryField, code: MessageCodeWire) -> Element {
    let refusal = crate::test_support::refusal(code);
    rsx! {
        DeliveryView {
            export: 1,
            date: String::new(),
            acknowledged: false,
            acknowledgement: Msg::DeliveryAcknowledgement { prefix: "0123456789ab".into() },
            issues: Issues::new(vec![Issue {
                field,
                message: Msg::Refused(refusal),
            }]),
            status: Some(FormStatus::Rejected(refusal)),
            busy: false,
        }
    }
}

/// Whether the delivery statement form maps the refusal of `code` to one of
/// its fields and shows it on that field's control (the date or the
/// confirmation).
pub(crate) fn delivery_code_is_linked(code: MessageCodeWire) -> bool {
    let Some(field) = delivery_refusal_field(crate::test_support::refusal(code)) else {
        return false;
    };
    let mut dom = VirtualDom::new_with_props(DeliveryHarness, DeliveryHarnessProps { field, code });
    dom.rebuild_in_place();
    let html = dioxus_ssr::render(&dom);
    linked(&html, &field.id(1), &crate::test_support::said(code))
}

#[test]
fn the_delivery_ties_the_servers_refusals_to_its_two_fields() {
    use ideapot_wire::RefusalFieldWire as F;
    for (code, field) in [
        (
            MessageCodeWire::Required {
                field: F::DeliveryDate,
            },
            DeliveryField::Date,
        ),
        (MessageCodeWire::DeliveryInFuture, DeliveryField::Date),
        (MessageCodeWire::DeliveryBeforeExport, DeliveryField::Date),
        (MessageCodeWire::ConfirmDelivery, DeliveryField::Confirm),
    ] {
        assert_eq!(
            delivery_refusal_field(crate::test_support::refusal(code)),
            Some(field),
            "{code:?}"
        );
        assert!(delivery_code_is_linked(code), "{code:?}");
    }
    // The choice's and the statement's own refusals name no field of it.
    for code in [
        MessageCodeWire::AlreadyDelivered,
        MessageCodeWire::HandoffExportChanged,
        MessageCodeWire::Required {
            field: F::HandoffTarget,
        },
        MessageCodeWire::NotFound,
    ] {
        assert!(!delivery_code_is_linked(code), "{code:?}");
    }
}

/// The external handoff screen in a frame, in the locale the harness
/// provides: the choice open with its three problems, a shown preview with
/// its permission panel and execution area, and the delivery statement of
/// export 2 open with its two problems (export 1 is delivered).
#[component]
fn ScreenHarness(text: Text) -> Element {
    use_context_provider(|| text.locale());
    let data = crate::form::tests::fixtures::topic_data(vec![]);
    let topic_id = data.topic_id.to_string();
    let read = HandoffCandidatesWire {
        items: candidates_read().items,
        ..crate::form::tests::handoff_read()
    };
    let frame = crate::test_support::provide_frame_artifacts(
        &data,
        crate::test_support::FrameReads {
            handoff: Some(read),
            ..Default::default()
        },
    );
    let state = frame.handoff;
    use_hook(|| {
        let (mut choose, mut issues, mut status, mut shown) =
            (state.choose, state.issues, state.status, state.shown);
        choose.write().opened();
        issues.set(preview_issues("", "", &[]));
        status.set(Some(ChoiceStatus::Form(FormStatus::Invalid(3))));
        shown.set(Some(shown_of(true)));
        let slot = state.delivery_slot(2);
        let (mut draft, mut on_demand) = (slot.draft, slot.on_demand);
        draft.set(DeliveryDraft {
            issues: delivery_issues("", TODAY, 0, false),
            status: Some(FormStatus::Invalid(2)),
            ..DeliveryDraft::default()
        });
        on_demand.write().opened();
    });
    rsx! { crate::handoff_area::HandoffArea { topic_id } }
}

/// The external handoff screen with its two forms open with their problems
/// and a preview shown, in `text`'s locale.
pub(crate) fn render_screen_in(text: Text) -> String {
    let mut dom = VirtualDom::new_with_props(ScreenHarness, ScreenHarnessProps { text });
    crate::test_support::provide_frame_roots(&mut dom);
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

/// Whether the failed-read harness shows the handoff screen.
#[derive(Clone, Copy)]
struct ScreenShown(Signal<bool>);

/// The external handoff screen (while [`ScreenShown`]) whose handoff read
/// failed after a read that held export 2, while the statement of export 2
/// is unknown.
#[component]
fn FailedReadHarness() -> Element {
    let data = crate::form::tests::fixtures::topic_data(vec![]);
    let topic_id = data.topic_id;
    let frame = crate::test_support::provide_frame_artifacts(
        &data,
        crate::test_support::FrameReads {
            handoff: Some(crate::form::tests::handoff_read()),
            handoff_failed: true,
            ..Default::default()
        },
    );
    let state = frame.handoff;
    let mut made = use_context::<Signal<Option<HandoffState>>>();
    let shown = use_context::<ScreenShown>().0;
    use_hook(|| {
        made.set(Some(state));
        let mut delivery = state.delivery;
        let started = delivery.write().start(topic_id, 2, NOV_10);
        assert!(started.is_some());
        delivery.write().attempt.orphaned();
        let slot = state.delivery_slot(2);
        let (mut draft, mut on_demand) = (slot.draft, slot.on_demand);
        draft.set(DeliveryDraft {
            date: "2026-11-10".into(),
            acknowledged: true,
            ..DeliveryDraft::default()
        });
        on_demand.write().opened();
    });
    rsx! {
        if shown() {
            crate::handoff_area::HandoffArea { topic_id: topic_id.to_string() }
        }
    }
}

/// The failed-read harness, settled, with the frame's handoff state and the
/// screen's switch.
async fn failed_read_dom() -> (VirtualDom, HandoffState, Signal<bool>, String) {
    let mut dom = VirtualDom::new(FailedReadHarness);
    let made = dom.in_scope(ScopeId::ROOT, || Signal::new(None::<HandoffState>));
    let shown = dom.in_scope(ScopeId::ROOT, || Signal::new(true));
    dom.provide_root_context(made);
    dom.provide_root_context(ScreenShown(shown));
    crate::test_support::provide_frame_roots(&mut dom);
    dom.rebuild_in_place();
    let html = settled(&mut dom).await;
    let state = dom.in_runtime(|| *made.peek()).expect("the frame's state");
    (dom, state, shown, html)
}

/// The handoff read of [`crate::form::tests::handoff_read`] once it shows
/// export 2 delivered.
fn delivered_read() -> HandoffCandidatesWire {
    let mut read = crate::form::tests::handoff_read();
    for record in &mut read.records {
        if record.export == 2 {
            record.delivery = Some(delivered_on(2));
        }
    }
    read
}

#[tokio::test(flavor = "current_thread")]
async fn an_unknown_delivery_keeps_its_form_while_the_read_has_failed() {
    let (mut dom, state, shown, html) = failed_read_dom().await;
    // The read failed: it says so, and no record of the earlier read shows.
    assert!(html.contains("id=\"handoff-load-error\""), "{html}");
    assert!(!html.contains("handoff-records"), "{html}");
    assert!(!html.contains("id=\"handoff-record-2\""), "{html}");
    assert!(!html.contains("id=\"handoff-record-1\""), "{html}");
    // The unknown statement keeps its numbered form, its unknown line and
    // its submit, which sends the kept request again.
    assert!(
        html.contains("aria-label=\"Record the delivery of export 2\""),
        "{html}"
    );
    assert!(
        html.contains(&en(Msg::DeliveryAcknowledgementOfExport { export: 2 })),
        "{html}"
    );
    assert!(
        tag_of(&html, "handoff-delivery-2-status").contains("role=\"alert\""),
        "{html}"
    );
    assert!(html.contains(&en(Msg::FormUnknown)), "{html}");
    let submit = tag_of(&html, "handoff-delivery-2-submit");
    assert!(!submit.contains("disabled"), "{submit}");
    let generation = dom.in_runtime(|| {
        let kept = state.delivery.peek().attempt.retained.clone();
        assert_eq!(state.submit_delivery(2, 0, TODAY), None);
        let delivery = state.delivery.peek();
        assert!(delivery.attempt.pending);
        assert_eq!(delivery.attempt.retained, kept);
        delivery.attempt.generation
    });
    let _ = settled(&mut dom).await;
    // The server confirms it while the read is still unavailable: the form
    // drawn without a read goes, and the landing on the row still waits for
    // the read that shows the delivery.
    dom.in_runtime(|| {
        let mut delivery = state.delivery;
        let answered = delivery.write().settle(generation, Ok(delivery_receipt()));
        state.delivery_settled(2, answered, true);
        state.settled(answered);
    });
    let html = settled(&mut dom).await;
    assert!(
        !html.contains("aria-label=\"Record the delivery of export 2\""),
        "{html}"
    );
    let landing = Landing::HandoffDelivered { export: 2 };
    dom.in_runtime(|| {
        let waiting = state.delivery_landing.peek();
        assert_eq!(waiting.focus_pending, Some(landing.clone()));
        assert!(!waiting.away);
    });
    // Once the read shows the delivery, the landing reaches its row.
    let recovered = crate::handoff_area::handoff_reads(Some(Rc::new(delivered_read())));
    assert_eq!(
        landing.resolve(&recovered).as_deref(),
        Some("handoff-record-2")
    );
    // Leaving the screen ends the wait.
    dom.in_runtime(|| {
        let mut shown = shown;
        shown.set(false);
    });
    let html = settled(&mut dom).await;
    assert!(!html.contains("id=\"handoff\""), "{html}");
    dom.in_runtime(|| {
        let waiting = state.delivery_landing.peek();
        assert_eq!(waiting.focus_pending, None);
        assert!(waiting.away);
    });
}

#[tokio::test(flavor = "current_thread")]
async fn an_export_result_focus_waits_until_the_result_is_drawn() {
    let (mut dom, state, _, _) = failed_read_dom().await;
    // A retained export was confirmed while the read stays unavailable: its
    // result is not drawn, so the focus request is kept, not spent.
    dom.in_runtime(|| {
        assert!(*state.screen.peek(), "the screen is shown");
        let mut export = state.export;
        export.write().outcome = Some(ExportOutcome::Recorded { export: 3 });
        state.land(HandoffFocus::Export);
    });
    let html = settled(&mut dom).await;
    assert!(!html.contains("handoff-export-result"), "{html}");
    dom.in_runtime(|| assert_eq!(*state.focus.peek(), Some(HandoffFocus::Export)));
    // The result is drawable only with a read and the export's answer; a
    // request ends only once the focus landed on it.
    let recorded = ExportOutcome::Recorded { export: 3 };
    assert!(!crate::handoff_area::focus_drawable(
        HandoffFocus::Export,
        false,
        true,
        Some(&recorded)
    ));
    assert!(crate::handoff_area::focus_drawable(
        HandoffFocus::Export,
        true,
        false,
        Some(&recorded)
    ));
    assert!(!crate::handoff_area::focus_drawable(
        HandoffFocus::Export,
        true,
        true,
        None
    ));
    assert!(crate::handoff_area::focus_drawable(
        HandoffFocus::Preview,
        true,
        true,
        None
    ));
    use crate::handoff_area::focus_ends;
    assert!(!focus_ends(
        Some(HandoffFocus::Export),
        HandoffFocus::Export,
        false
    ));
    assert!(focus_ends(
        Some(HandoffFocus::Export),
        HandoffFocus::Export,
        true
    ));
    assert!(!focus_ends(
        Some(HandoffFocus::Preview),
        HandoffFocus::Export,
        true
    ));
}

/// The declarations of the stylesheet rule whose selector line is exactly
/// `selector` (two spaces in, as the component classes are written).
fn css_rule(selector: &str) -> &'static str {
    let css = include_str!("../../../../style/tailwind.css");
    let head = format!("\n  {selector} {{\n");
    let start = css
        .find(&head)
        .unwrap_or_else(|| panic!("{selector} in the stylesheet"))
        + head.len();
    let end = start + css[start..].find("\n  }").expect("the rule's end");
    &css[start..end]
}

#[test]
fn the_handoff_screen_wraps_long_text_and_scrolls_only_the_bundle_json() {
    // A digest, a target or a title without spaces wraps inside the screen
    // (at 390 px wide the preview's `Bundle SHA-256: …` line is wider than
    // the screen), so nothing widens it sideways.
    let screen = css_rule(".handoff");
    assert!(screen.contains("overflow-wrap: anywhere;"), "{screen}");
    assert!(screen.contains("min-width: 0;"), "{screen}");
    // The bundle JSON keeps its lines and scrolls inside its own box.
    let json = css_rule(".handoff__json");
    assert!(json.contains("white-space: pre;"), "{json}");
    assert!(json.contains("overflow-x: auto;"), "{json}");
    assert!(json.contains("max-width: 100%;"), "{json}");
}

#[tokio::test(flavor = "current_thread")]
async fn held_handoff_counts_member_edits_delivery_drafts_and_unconfirmed_commands() {
    use crate::work_mode::Held;
    let (mut dom, probe) = frame_dom();
    let _ = settled(&mut dom).await;
    let state = state_of(&dom, probe);
    dom.in_runtime(|| {
        assert_eq!(state.held(), Held::default());
        state.set_purpose("Member change".into());
        assert_eq!(
            state.held(),
            Held {
                unsent: 1,
                unconfirmed: 0
            }
        );
        let mut edits = state.member_edits;
        edits.set(MemberEdits::default());
        assert_eq!(state.held(), Held::default());
        let slot = state.delivery_slot(1);
        let mut draft = slot.draft;
        draft.write().date = "2026-11-18".into();
        assert_eq!(state.held().unsent, 1);
        draft.write().date.clear();
        draft.write().acknowledged = true;
        assert_eq!(state.held().unsent, 1);
        let mut export = state.export;
        export.write().attempt.pending = true;
        assert_eq!(
            state.held(),
            Held {
                unsent: 0,
                unconfirmed: 1
            }
        );
        export.write().attempt.pending = false;
        export.write().attempt.unknown = true;
        assert_eq!(
            state.held(),
            Held {
                unsent: 0,
                unconfirmed: 1
            }
        );
        let mut delivery = state.delivery;
        delivery.write().attempt.unknown = true;
        assert_eq!(
            state.held(),
            Held {
                unsent: 0,
                unconfirmed: 2
            }
        );
    });
}

#[test]
fn the_handoff_preview_and_export_are_hidden_but_the_exported_bytes_stay() {
    use crate::work_mode::WorkMode;
    for mode in [WorkMode::Full, WorkMode::Simple] {
        let mut dom = VirtualDom::new_with_props(
            ScreenHarness,
            ScreenHarnessProps {
                text: Text::english(),
            },
        );
        crate::test_support::provide_frame_roots(&mut dom);
        crate::test_support::provide_mode_root(&mut dom, mode);
        dom.rebuild_in_place();
        let html = dioxus_ssr::render(&dom);
        assert!(
            tag_of(&html, "handoff").contains("data-preview-reads-pending=\"0\""),
            "{html}"
        );
        assert!(!html.contains("data-notification-minimum="), "{html}");
        let at = html
            .find("id=\"handoff-result\"")
            .expect("preview stays mounted");
        let prefix = &html[..at];
        let write = &prefix[prefix
            .rfind("class=\"write-region\"")
            .expect("preview write region")..];
        assert_eq!(
            write.contains("data-work-mode-hidden=\"true\""),
            mode == WorkMode::Simple,
            "{html}"
        );
        assert_eq!(
            html.contains("id=\"handoff-export-button\""),
            mode == WorkMode::Full,
            "{html}"
        );
        // A confirmed export's bytes are independent of the write preview.
        let bytes = dioxus_ssr::render_element(rsx! {
            crate::test_support::ModeHarness { mode,
                crate::handoff_area::ExportResult {
                    outcome: ExportOutcome::Exported { export: 1, bundle_sha256: SHA.into(), bundle_json: r#"{"kept":true}"#.into() },
                    delivered: false,
                }
            }
        });
        for id in ["handoff-export-download", "handoff-export-copy"] {
            assert!(bytes.contains(&format!("id=\"{id}\"")), "{bytes}");
        }
        assert!(bytes.contains("kept"), "{bytes}");
        assert!(!bytes.contains("data-work-mode-hidden"), "{bytes}");
    }
}
