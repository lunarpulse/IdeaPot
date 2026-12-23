//! Exporting the shown preview, the retained requests of both recording
//! commands and the export records (story 7.9).
use super::attempt::*;
use super::export::*;
use super::records::*;
use super::*;
use crate::form::{FormStatus, Issues};
use crate::handoff_area::{ExportArea, ExportResult, ExportResultProps, RecordsSection};
use crate::handoff_forms::{delivery_day, delivery_issues, DeliveryField, Shown};
use crate::i18n::{Msg, Text};
use crate::test_support::has_uuid;
use ideapot_wire::MessageCodeWire;

/// The screen's sentences, as `export_and_delivery_wording_is_the_plans`
/// pins the catalog's English to them.
const EXPORT_NOTICE: &str = "Exporting records the target, purpose, items and SHA-256 of this bundle for every topic member to see. IdeaPot never sends it anywhere; you give it to the recipient yourself.";
const EXPORT: &str = "Export bundle";
const EXPORTING: &str = "Exporting…";
const CONFIRM_AND_PREVIEW: &str = "Confirm every chosen item and preview again before exporting.";
const EXPORTED: &str = "Exported";
const DOWNLOAD: &str = "Download JSON";
const COPY: &str = "Copy JSON";
const COPIED: &str = "Copied.";
const COPY_FAILED: &str = "Copy failed. The JSON is selected; copy it with your keyboard.";
const COPY_FAILED_UNSELECTED: &str = "Copy failed. Select the JSON and copy it with your keyboard.";
const NOT_DELIVERED: &str = "Exported is not delivered. After you give this file to the recipient, record the delivery below.";
const NO_EXPORTS: &str = "No bundle has been exported yet.";
const RECORDS_BOUNDARY: &str = "A delivered bundle grants no permission to write to or execute anything in this product, and delivered copies cannot be recalled.";
const RECORDS_UNAVAILABLE: &str = "The handoff records could not be read.";
const DELIVERY_HELP: &str =
    "IdeaPot records only what you state. It does not send, track or confirm delivery itself.";

/// `message` in English.
fn en(message: Msg) -> String {
    Text::english().get(message).into_owned()
}

/// The catalog's words of the refusal of `code`.
fn said(code: MessageCodeWire) -> Msg {
    Msg::Refused(crate::test_support::refusal(code))
}

fn exported_line(export: u64, sha: &str) -> String {
    en(Msg::ExportedLine {
        export,
        sha: sha.to_owned(),
    })
}

fn recorded_line(export: u64) -> String {
    en(Msg::RecordedEarlierLine { export })
}

const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const OTHER_SHA: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
/// 2026-11-10 00:00:00 UTC, computed independently of the code under test.
const NOV_10: i64 = 1_794_268_800_000_000;
/// 2026-11-09 23:59:30 UTC.
const NOV_9_LATE: i64 = 1_794_268_770_000_000;

fn topic() -> Uuid {
    Uuid::from_u128(7)
}

fn previewed(exportable: bool, sha: Option<&str>) -> HandoffPreviewWire {
    HandoffPreviewWire {
        schema_version: 1,
        topic_version: 9,
        read_at_micros: 1,
        included: vec![HandoffIncludedWire {
            title: "Official record v2".into(),
        }],
        excluded: Vec::new(),
        bundle_json: sha.map(|_| "{\n  schema_version: 1\n}".into()),
        bundle_sha256: sha.map(str::to_owned),
        exportable,
        redelivery: None,
    }
}

fn preview_request_of() -> HandoffPreviewRequestWire {
    HandoffPreviewRequestWire {
        topic_id: topic(),
        target: " Implementation agent ".into(),
        purpose: "Plan\nthe pilot".into(),
        items: vec![
            HandoffSelectionWire {
                item: HandoffItemWire::OfficialRecord {
                    official_version: 2,
                },
                confirmed: true,
            },
            HandoffSelectionWire {
                item: HandoffItemWire::Concept {
                    concept: 1,
                    meanings: vec![HandoffMeaningWire {
                        meaning: 1,
                        version: 3,
                    }],
                },
                confirmed: true,
            },
        ],
        redelivers: None,
    }
}

fn shown(exportable: bool, sha: Option<&str>) -> Shown {
    Shown {
        preview: previewed(exportable, sha),
        request: preview_request_of(),
        under: None,
    }
}

fn transport() -> ServerFnError {
    ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()))
}

fn receipt(export: u64, json: Option<&str>) -> HandoffExportReceiptWire {
    HandoffExportReceiptWire {
        export,
        bundle_sha256: SHA.into(),
        bundle_json: json.map(str::to_owned),
        cursor: "cursor".into(),
    }
}

/// An export whose response was lost.
fn unknown_export() -> (ExportState, HandoffExportRequestWire) {
    let mut state = ExportState::default();
    let (request, generation) = state
        .start(Some(&shown(true, Some(SHA))))
        .expect("an exportable preview is sent");
    assert_eq!(state.settle(generation, Err(transport())), Settled::Unknown);
    (state, request)
}

fn record(export: u64, delivery: Option<HandoffDeliveryRecordWire>) -> HandoffExportRecordWire {
    HandoffExportRecordWire {
        export,
        context_version: 12,
        item_count: 3,
        exported_by: "mina".into(),
        exported_at_micros: NOV_9_LATE,
        target: "Implementation agent".into(),
        purpose: "Plan the pilot".into(),
        items: vec![
            "Official record v2".into(),
            "PRD draft v1".into(),
            "Concept 1 (2 meanings)".into(),
        ],
        bundle_sha256: SHA.into(),
        // The server compares every delivered export (here: no change).
        comparison: delivery.as_ref().map(|_| HandoffComparisonWire {
            changes: Vec::new(),
            withdrawn_sources: false,
            unavailable: false,
        }),
        delivery,
        item_refs: Vec::new(),
        redelivers: None,
        redelivered_as: Vec::new(),
    }
}

fn delivered(delivery: u64) -> HandoffDeliveryRecordWire {
    HandoffDeliveryRecordWire {
        delivery,
        confirmed_by: "jun".into(),
        delivered_on_micros: NOV_10,
    }
}

// ── Fixed wording ──────────────────────────────────────────────────────────

#[test]
fn export_and_delivery_wording_is_the_plans() {
    for (message, english) in [
        (Msg::ExportNotice, EXPORT_NOTICE),
        (Msg::ExportSubmit, EXPORT),
        (Msg::ExportWorking, EXPORTING),
        (Msg::PreviewFirst, "Preview the bundle before exporting."),
        (Msg::ConfirmAndPreview, CONFIRM_AND_PREVIEW),
        (Msg::ExportedHeading, EXPORTED),
        (Msg::DownloadJson, DOWNLOAD),
        (Msg::CopyJson, COPY),
        (Msg::JsonCopied, COPIED),
        (Msg::CopyFailedSelected, COPY_FAILED),
        (Msg::ExportedNotDelivered, NOT_DELIVERED),
        (
            Msg::ExportConflict,
            "Not exported: the topic changed while exporting. Preview again.",
        ),
        (Msg::RecordsHeading, "Exports and deliveries"),
        (Msg::NoExports, NO_EXPORTS),
        (Msg::RecordsBoundary, RECORDS_BOUNDARY),
        (Msg::NotRecordedDelivered, "Not recorded as delivered."),
        (Msg::DeliveredOnLabel, "Delivered on"),
        (Msg::DeliveryHelp, DELIVERY_HELP),
        (Msg::DeliverySubmit, "Record delivery"),
        (Msg::HandoffRecordsUnreadable, RECORDS_UNAVAILABLE),
        (Msg::CopyFailedUnselected, COPY_FAILED_UNSELECTED),
    ] {
        assert_eq!(en(message), english);
    }
    for (code, english) in [
        (
            MessageCodeWire::HandoffBundleChanged,
            "Not exported: the bundle changed since your preview. Preview again before exporting.",
        ),
        (
            MessageCodeWire::HandoffNotAllIncluded,
            "Not exported: some chosen items can no longer be included. Preview again to see why.",
        ),
        (
            MessageCodeWire::HandoffConfirmItems,
            "Confirm external sharing of every chosen item before exporting.",
        ),
        (
            MessageCodeWire::HandoffPreviewAgain,
            "Preview the bundle again before exporting.",
        ),
    ] {
        assert_eq!(en(said(code)), english, "{code:?}");
    }
    assert_eq!(
        exported_line(4, SHA),
        format!("Exported as export 4. Bundle SHA-256: {SHA}")
    );
    assert_eq!(recorded_line(4), "Recorded as export 4 earlier. The topic has changed since, so the bundle is not shown again. Preview again to export the current version.");
    assert_eq!(download_name(4), "ideapot-handoff-export-4.json");
    assert_eq!(en(delivery_summary(3)), "Record the delivery of export 3");
    assert_eq!(
        en(acknowledgement(SHA)),
        "I gave exactly this exported file (SHA-256 0123456789ab…) to the recipient named in its target."
    );
}

// ── Live updates ───────────────────────────────────────────────────────────

#[test]
fn a_delivery_rereads_the_records_but_never_marks_a_preview_stale() {
    let ours = topic().to_string();
    let notification = |kind: ChangeKind, topic_id: Option<Uuid>| ChangeNotificationWire {
        schema_version: 1,
        kind,
        topic_id,
        cursor: "c".into(),
    };
    let delivery = notification(ChangeKind::Delivery, Some(topic()));
    assert!(relevant(&delivery, &ours, REFRESH_KINDS));
    assert!(!relevant(&delivery, &ours, HANDOFF_KINDS));
    for kind in HANDOFF_KINDS {
        let change = notification(kind.clone(), Some(topic()));
        assert!(relevant(&change, &ours, REFRESH_KINDS), "{kind:?}");
        assert!(relevant(&change, &ours, HANDOFF_KINDS), "{kind:?}");
    }
    // Another topic's delivery wakes nothing here.
    let elsewhere = notification(ChangeKind::Delivery, Some(Uuid::from_u128(8)));
    assert!(!relevant(&elsewhere, &ours, REFRESH_KINDS));
    assert!(!relevant(
        &notification(ChangeKind::Delivery, None),
        &ours,
        REFRESH_KINDS
    ));
    let mut expected = HANDOFF_KINDS.to_vec();
    expected.push(ChangeKind::Delivery);
    assert_eq!(REFRESH_KINDS, expected.as_slice());
}

// ── Export gating and the request ──────────────────────────────────────────

#[test]
fn only_an_exportable_preview_with_a_digest_can_be_exported() {
    assert_eq!(export_gate(None), Err(Msg::PreviewFirst));
    assert_eq!(
        export_gate(Some(&previewed(false, Some(SHA)))),
        Err(Msg::ConfirmAndPreview)
    );
    assert_eq!(
        export_gate(Some(&previewed(false, None))),
        Err(Msg::ConfirmAndPreview)
    );
    assert_eq!(
        export_gate(Some(&previewed(true, None))),
        Err(Msg::ConfirmAndPreview)
    );
    assert_eq!(export_gate(Some(&previewed(true, Some(SHA)))), Ok(SHA));
}

#[test]
fn a_preview_that_cannot_be_exported_is_never_sent() {
    let mut state = ExportState::default();
    assert_eq!(state.start(None), None);
    assert_eq!(
        state.outcome,
        Some(ExportOutcome::Refused(Msg::PreviewFirst))
    );
    assert!(state.attempt.is_clear());
    assert_eq!(state.start(Some(&shown(false, Some(SHA)))), None);
    assert_eq!(
        state.outcome,
        Some(ExportOutcome::Refused(Msg::ConfirmAndPreview))
    );
    assert!(state.attempt.is_clear());
}

#[test]
fn the_export_request_is_exactly_the_previewed_request_and_its_digest() {
    let mut state = ExportState::default();
    let shown = shown(true, Some(SHA));
    let (request, generation) = state.start(Some(&shown)).expect("sent");
    let preview = preview_request_of();
    assert_eq!(
        request,
        HandoffExportRequestWire {
            topic_id: preview.topic_id,
            command_id: request.command_id,
            target: preview.target,
            purpose: preview.purpose,
            items: preview.items,
            bundle_sha256: SHA.into(),
            redelivers: None,
        }
    );
    // The text goes as typed, untrimmed, exactly as previewed.
    assert_eq!(request.target, " Implementation agent ");
    assert!(!request.command_id.is_nil());
    assert_ne!(request.command_id, topic());
    assert_eq!(state.attempt.retained.as_ref(), Some(&request));
    assert!(state.attempt.pending);
    assert_eq!(generation, 0);
    // Nothing more starts while it is on its way.
    assert_eq!(state.start(Some(&shown)), None);
    assert_eq!(state.recover(), None);
}

// ── Retained request ───────────────────────────────────────────────────────

#[test]
fn an_unknown_export_keeps_its_exact_request_through_reads_reloads_and_live_updates() {
    let (mut state, request) = unknown_export();
    assert!(state.attempt.unknown);
    // The execution area keeps it, with or without a preview.
    assert!(crate::handoff_area::export_area_shown(false, &state));
    // A reload, a refetch, a live update and a failed read leave it alone.
    for read in [
        ReadState::Loading,
        ReadState::Ready,
        ReadState::Failed,
        ReadState::Ready,
    ] {
        assert!(!state.affected_by(read), "{read:?}");
        state.after_read(read);
        assert_eq!(state.attempt.retained.as_ref(), Some(&request));
        assert!(state.attempt.unknown);
    }
    // A new export cannot replace it, not even of another preview.
    assert_eq!(state.start(Some(&shown(true, Some(OTHER_SHA)))), None);
    assert_eq!(state.attempt.retained.as_ref(), Some(&request));
    // Recovery sends the byte-identical request: same command id and digest.
    let (again, generation) = state.recover().expect("recoverable");
    assert_eq!(again, request);
    assert_eq!(again.bundle_sha256, SHA);
    assert_eq!(state.recover(), None, "not twice at once");
    // Still lost: the same request again.
    assert_eq!(state.settle(generation, Err(transport())), Settled::Unknown);
    let (third, generation) = state.recover().expect("still recoverable");
    assert_eq!(third, request);
    // The retry confirms the original export.
    assert_eq!(
        state.settle(generation, Ok(receipt(1, Some("{}")))),
        Settled::Definite { refresh: true }
    );
    assert!(state.attempt.is_clear());
}

#[test]
fn only_a_definite_answer_ends_the_command_and_the_next_one_has_a_new_id() {
    for (answer, outcome) in [
        (
            crate::test_support::coded(MessageCodeWire::HandoffBundleChanged),
            ExportOutcome::Refused(said(MessageCodeWire::HandoffBundleChanged)),
        ),
        (
            crate::test_support::coded(ideapot_wire::MessageCodeWire::ContextChanged),
            ExportOutcome::Refused(Msg::ExportConflict),
        ),
    ] {
        let (mut state, request) = unknown_export();
        let (_, generation) = state.recover().expect("recoverable");
        assert_eq!(
            state.settle(generation, Err(answer)),
            Settled::Definite { refresh: false }
        );
        assert_eq!(state.outcome, Some(outcome));
        assert!(state.attempt.is_clear());
        let (next, _) = state
            .start(Some(&shown(true, Some(SHA))))
            .expect("a new command");
        assert_ne!(next.command_id, request.command_id);
        assert_eq!(next.clone().bundle_sha256, request.bundle_sha256);
        assert_eq!(
            HandoffExportRequestWire {
                command_id: request.command_id,
                ..next
            },
            request,
            "only the command id differs"
        );
    }
    // A success ends it too.
    let mut state = ExportState::default();
    let (first, generation) = state.start(Some(&shown(true, Some(SHA)))).expect("sent");
    state.settle(generation, Ok(receipt(1, Some("{}"))));
    let (second, _) = state.start(Some(&shown(true, Some(SHA)))).expect("sent");
    assert_ne!(first.command_id, second.command_id);
}

#[test]
fn a_receipt_shows_the_exact_bytes_and_a_replay_without_bytes_says_so() {
    let json = "{\n  \"schema_version\": 1\n}";
    let mut state = ExportState::default();
    let (_, generation) = state.start(Some(&shown(true, Some(SHA)))).expect("sent");
    assert_eq!(
        state.settle(generation, Ok(receipt(3, Some(json)))),
        Settled::Definite { refresh: true }
    );
    assert_eq!(
        state.outcome,
        Some(ExportOutcome::Exported {
            export: 3,
            bundle_sha256: SHA.into(),
            bundle_json: json.into(),
        })
    );
    let (mut state, _) = unknown_export();
    let (_, generation) = state.recover().expect("recoverable");
    assert_eq!(
        state.settle(generation, Ok(receipt(1, None))),
        Settled::Definite { refresh: true }
    );
    assert_eq!(state.outcome, Some(ExportOutcome::Recorded { export: 1 }));
}

#[test]
fn lost_access_drops_the_request_the_bytes_and_any_late_answer() {
    // A read that finds the topic gone.
    let (mut state, _) = unknown_export();
    let (_, generation) = state.recover().expect("recoverable");
    assert!(state.affected_by(ReadState::Denied));
    state.after_read(ReadState::Denied);
    assert!(state.attempt.is_clear());
    assert_eq!(state.outcome, None);
    assert!(!state.affected_by(ReadState::Denied), "settles in one step");
    // The answer of the dropped request shows nothing.
    assert_eq!(
        state.settle(generation, Ok(receipt(1, Some("{}")))),
        Settled::Ignored
    );
    assert_eq!(state.outcome, None);
    // Exported bytes go with access.
    let mut state = ExportState::default();
    let (_, generation) = state.start(Some(&shown(true, Some(SHA)))).expect("sent");
    state.settle(generation, Ok(receipt(1, Some("{}"))));
    state.after_read(ReadState::Denied);
    assert_eq!(
        state,
        ExportState {
            attempt: Attempt {
                generation: 0,
                ..Attempt::default()
            },
            outcome: None,
            edited: false,
        }
    );
    // The command itself finding the topic gone.
    let (mut state, _) = unknown_export();
    let (_, generation) = state.recover().expect("recoverable");
    assert_eq!(
        state.settle(
            generation,
            Err(crate::test_support::coded(MessageCodeWire::NotFound))
        ),
        Settled::Lost
    );
    assert!(state.attempt.is_clear());
    assert_eq!(state.outcome, None);
    assert_eq!(state.recover(), None);
}

#[test]
fn a_failed_read_leaves_only_the_record_number_and_keeps_the_retained_request() {
    let mut state = ExportState::default();
    let (_, generation) = state.start(Some(&shown(true, Some(SHA)))).expect("sent");
    state.settle(generation, Ok(receipt(1, Some("{}"))));
    assert!(state.affected_by(ReadState::Failed));
    assert!(!state.affected_by(ReadState::Ready));
    state.after_read(ReadState::Failed);
    assert_eq!(state.outcome, Some(ExportOutcome::Recorded { export: 1 }));
    assert!(!state.affected_by(ReadState::Failed), "settles in one step");
    // An unknown request survives a failed read untouched.
    let (mut unknown, request) = unknown_export();
    unknown.after_read(ReadState::Failed);
    assert_eq!(unknown.attempt.retained, Some(request));
    assert!(unknown.attempt.unknown);
    // A refusal holds no protected text and stays.
    let mut refused = ExportState {
        outcome: Some(ExportOutcome::Refused(said(
            MessageCodeWire::HandoffNotAllIncluded,
        ))),
        ..ExportState::default()
    };
    assert!(!refused.affected_by(ReadState::Failed));
    refused.after_read(ReadState::Failed);
    assert_eq!(
        refused.outcome,
        Some(ExportOutcome::Refused(said(
            MessageCodeWire::HandoffNotAllIncluded
        )))
    );
}

// ── Failure classification ─────────────────────────────────────────────────

#[test]
fn export_failures_are_lost_refused_in_catalog_words_or_unknown() {
    use ideapot_wire::{MessageCodeWire as C, RefusalFieldWire as F};
    let coded = crate::test_support::coded;
    assert_eq!(export_failure(&coded(C::NotFound)), CommandFailure::Lost);
    assert_eq!(
        export_failure(&coded(C::ContextChanged)),
        CommandFailure::Refused(Msg::ExportConflict)
    );
    let refusals = [
        C::HandoffPreviewAgain,
        C::HandoffConfirmItems,
        C::HandoffNotAllIncluded,
        C::HandoffBundleChanged,
        // The choice's own.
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
        // A re-delivery's, with the export numbers.
        C::RedeliveryNotDelivered { export: 1 },
        C::RedeliveredAs { export: 1, by: 2 },
        C::RedeliveryTargetDiffers { export: 1 },
        C::RedeliveryBranch { export: 1 },
    ];
    for code in refusals {
        assert_eq!(
            export_failure(&coded(code)),
            CommandFailure::Refused(said(code)),
            "{code:?}"
        );
    }
    for other in [
        coded(C::Unavailable),
        coded(C::PersonRequired),
        // The delivery's own refusal is no export's.
        coded(C::AlreadyDelivered),
        // A bare message is never read as a refusal.
        ServerFnError::new("not found"),
        ServerFnError::new("request failed"),
    ] {
        assert_eq!(export_failure(&other), CommandFailure::Unknown, "{other:?}");
    }
    assert_eq!(export_failure(&transport()), CommandFailure::Unknown);
}

#[test]
fn a_versioned_refusal_with_an_unknown_code_is_a_definite_generic_refusal() {
    let versioned = |raw: &str| ServerFnError::ServerError {
        message: "SomethingNew".into(),
        code: 500,
        details: Some(serde_json::from_str(raw).expect("json")),
    };
    let generic = CommandFailure::Refused(crate::i18n::Msg::Refused(
        crate::refusal::Rejection::unknown(),
    ));
    for raw in [
        r#"{"schema_version":1,"code":"SomethingNew"}"#,
        r#"{"schema_version":1,"code":{"SomethingNew":{"export":1}}}"#,
        r#"{"schema_version":2,"code":"NotFound"}"#,
    ] {
        assert_eq!(export_failure(&versioned(raw)), generic, "{raw}");
        assert_eq!(delivery_failure(&versioned(raw)), generic, "{raw}");
    }
    // A server error with no versioned details says nothing definite.
    assert_eq!(
        export_failure(&ServerFnError::new("SomethingNew")),
        CommandFailure::Unknown
    );
}

#[test]
fn delivery_failures_are_lost_refused_in_catalog_words_or_unknown() {
    use ideapot_wire::{MessageCodeWire as C, RefusalFieldWire as F};
    let coded = crate::test_support::coded;
    assert_eq!(delivery_failure(&coded(C::NotFound)), CommandFailure::Lost);
    assert_eq!(
        delivery_failure(&coded(C::ContextChanged)),
        CommandFailure::Refused(said(C::HandoffExportChanged))
    );
    for code in [
        C::Required {
            field: F::DeliveryDate,
        },
        C::DeliveryInFuture,
        C::DeliveryBeforeExport,
        C::ConfirmDelivery,
        C::AlreadyDelivered,
        C::HandoffExportChanged,
        C::RedeliveryBranch { export: 3 },
    ] {
        assert_eq!(
            delivery_failure(&coded(code)),
            CommandFailure::Refused(said(code)),
            "{code:?}"
        );
    }
    for other in [
        coded(C::Unavailable),
        // The export's own refusal is no delivery's.
        coded(C::HandoffBundleChanged),
        coded(C::PersonRequired),
        ServerFnError::new("already delivered"),
    ] {
        assert_eq!(
            delivery_failure(&other),
            CommandFailure::Unknown,
            "{other:?}"
        );
    }
    assert_eq!(delivery_failure(&transport()), CommandFailure::Unknown);
}

// ── Reads ──────────────────────────────────────────────────────────────────

#[test]
fn a_failed_read_never_shows_the_last_records_or_an_empty_list() {
    // The frame's handoff read: nothing answered yet, an applied read, a
    // failed one (whatever it held before), and the frame's refusal (the
    // read's own coded refusal latches it), which wins over everything.
    assert_eq!(read_state(false, false, false), ReadState::Loading);
    assert_eq!(read_state(false, false, true), ReadState::Ready);
    assert_eq!(read_state(true, true, false), ReadState::Denied);
    assert_eq!(read_state(false, true, true), ReadState::Failed);
    assert_eq!(read_state(false, true, false), ReadState::Failed);
    assert_eq!(read_state(true, false, true), ReadState::Denied);
    let last = Some("records");
    assert_eq!(visible(ReadState::Failed, last), None);
    assert_eq!(visible(ReadState::Denied, last), None);
    assert_eq!(visible(ReadState::Ready, last), last);
    assert_eq!(
        visible(ReadState::Loading, last),
        last,
        "a reload keeps the screen"
    );
}

// ── Delivery statement ─────────────────────────────────────────────────────

/// The problems of a statement, field by field, in the server's words.
fn problems(issues: Issues<DeliveryField>) -> Vec<(DeliveryField, Msg)> {
    issues
        .into_vec()
        .into_iter()
        .map(|issue| (issue.field, issue.message))
        .collect()
}

#[test]
fn a_date_is_the_utc_midnight_of_the_chosen_calendar_day() {
    assert_eq!(delivery_day("2026-11-10"), Some(NOV_10));
    assert!(delivery_issues("2026-11-10", "2026-11-10", NOV_9_LATE, true).is_empty());
    // The export's own day is allowed even though the export was late in it.
    assert_eq!(delivery_day("2026-11-09"), Some(NOV_10 - 86_400_000_000));
    assert!(delivery_issues("2026-11-09", "2026-11-10", NOV_9_LATE, true).is_empty());
}

#[test]
fn delivery_prechecks_come_in_order_with_the_servers_words() {
    use DeliveryField::{Confirm, Date};
    // No date first, then the acknowledgement: both at once.
    assert_eq!(
        problems(delivery_issues("", "2026-11-10", NOV_9_LATE, false)),
        [
            (Date, Msg::DeliveryDateRequired),
            (Confirm, Msg::DeliveryConfirmFile),
        ]
    );
    assert_eq!(
        problems(delivery_issues(
            "not a date",
            "2026-11-10",
            NOV_9_LATE,
            true
        )),
        [(Date, Msg::DeliveryDateRequired)]
    );
    // A day later than the browser's today.
    assert_eq!(
        problems(delivery_issues(
            "2026-11-11",
            "2026-11-10",
            NOV_9_LATE,
            false
        )),
        [
            (Date, Msg::DeliveredInFuture),
            (Confirm, Msg::DeliveryConfirmFile),
        ]
    );
    // A day before the export's day.
    assert_eq!(
        problems(delivery_issues(
            "2026-11-08",
            "2026-11-10",
            NOV_9_LATE,
            false
        )),
        [
            (Date, Msg::DeliveredBeforeExport),
            (Confirm, Msg::DeliveryConfirmFile),
        ]
    );
    // The acknowledgement alone.
    assert_eq!(
        problems(delivery_issues(
            "2026-11-10",
            "2026-11-10",
            NOV_9_LATE,
            false
        )),
        [(Confirm, Msg::DeliveryConfirmFile)]
    );
}

#[test]
fn an_unknown_delivery_keeps_its_exact_request_until_a_definite_answer() {
    let mut state = DeliveryState::default();
    let (request, generation) = state.start(topic(), 2, NOV_10).expect("sent");
    assert_eq!(
        request,
        HandoffDeliveryRequestWire {
            topic_id: topic(),
            command_id: request.command_id,
            export: 2,
            delivered_on_micros: NOV_10,
            acknowledged: true,
        }
    );
    assert!(!request.command_id.is_nil());
    assert_eq!(state.settle(generation, Err(transport())), Settled::Unknown);
    for read in [ReadState::Loading, ReadState::Ready, ReadState::Failed] {
        assert!(!state.affected_by(read));
        state.after_read(read);
    }
    // Another export's statement waits for this one.
    assert_eq!(state.start(topic(), 3, NOV_10), None);
    let (again, generation) = state.recover().expect("recoverable");
    assert_eq!(again, request);
    // A definite refusal ends it and names the export it was about.
    assert_eq!(
        state.settle(
            generation,
            Err(crate::test_support::coded(
                MessageCodeWire::AlreadyDelivered
            ))
        ),
        Settled::Definite { refresh: true }
    );
    assert_eq!(
        state.refusal,
        Some((2, said(MessageCodeWire::AlreadyDelivered)))
    );
    assert!(state.attempt.is_clear());
    let (next, generation) = state.start(topic(), 2, NOV_10).expect("a new command");
    assert_ne!(next.command_id, request.command_id);
    assert_eq!(state.refusal, None, "a new statement clears the refusal");
    assert_eq!(
        state.settle(
            generation,
            Ok(HandoffDeliveryReceiptWire {
                delivery: 1,
                cursor: "c".into()
            })
        ),
        Settled::Definite { refresh: true }
    );
    assert!(state.attempt.is_clear());
}

#[test]
fn lost_access_drops_a_retained_delivery_and_its_late_answer() {
    let mut state = DeliveryState::default();
    let (_, generation) = state.start(topic(), 2, NOV_10).expect("sent");
    assert!(state.affected_by(ReadState::Denied));
    state.after_read(ReadState::Denied);
    assert!(state.attempt.is_clear());
    assert_eq!(
        state.settle(
            generation,
            Err(crate::test_support::coded(
                MessageCodeWire::AlreadyDelivered
            ))
        ),
        Settled::Ignored
    );
    assert_eq!(state.refusal, None);
    let mut state = DeliveryState::default();
    let (_, generation) = state.start(topic(), 2, NOV_10).expect("sent");
    assert_eq!(
        state.settle(
            generation,
            Err(crate::test_support::coded(MessageCodeWire::NotFound))
        ),
        Settled::Lost
    );
    assert!(state.attempt.is_clear());
    assert_eq!(state.recover(), None);
}

// ── Records ────────────────────────────────────────────────────────────────

#[test]
fn record_rows_read_as_the_plan_words_them() {
    let t = crate::i18n::Text::english();
    let open = record(4, None);
    assert_eq!(
        en(record_title(&open, &t)),
        "Export 4 — Topic v12 — 3 items — exported by mina at 2026-11-09 23:59 UTC"
    );
    assert_eq!(
        en(record_items(&open)),
        "Items: Official record v2, PRD draft v1, Concept 1 (2 meanings)"
    );
    assert_eq!(en(record_status(&open)), "Not recorded as delivered.");
    assert_eq!(
        en(record_status(&record(4, Some(delivered(1))))),
        "Delivered on 2026-11-10 (recorded by jun as delivery 1)."
    );
    assert_eq!(minute_utc(NOV_10, &t), "2026-11-10 00:00 UTC");
    assert_eq!(day_utc(NOV_9_LATE), "2026-11-09");
    assert_eq!(more_note(20, 20), None);
    assert_eq!(more_note(0, 0), None);
    assert_eq!(
        more_note(20, 21).map(en).as_deref(),
        Some("Showing the latest 20 of 21 exports.")
    );
    assert_eq!(
        more_note(3, 21).map(en).as_deref(),
        Some("Showing the latest 3 of 21 exports."),
        "the note counts the rows actually shown"
    );
}

#[component]
fn RecordsHarness(
    records: Vec<HandoffExportRecordWire>,
    total: u64,
    unavailable: bool,
    refusal: Option<(u64, MessageCodeWire)>,
) -> Element {
    let state = crate::handoff_forms::use_idle_handoff(topic().to_string());
    use_hook(|| {
        if let Some((export, text)) = refusal {
            let mut delivery = state.delivery;
            delivery.write().refusal = Some((export, said(text)));
        }
    });
    let data = std::rc::Rc::new(HandoffCandidatesWire {
        schema_version: 1,
        topic_version: 12,
        read_at_micros: 1,
        items: Vec::new(),
        records,
        records_total: total,
        records_unavailable: unavailable,
    });
    rsx! { RecordsSection { data, state, onprepare: move |_| {} } }
}

fn render_records_read(
    records: Vec<HandoffExportRecordWire>,
    total: u64,
    unavailable: bool,
    refusal: Option<(u64, MessageCodeWire)>,
) -> String {
    let mut dom = VirtualDom::new_with_props(
        RecordsHarness,
        RecordsHarnessProps {
            records,
            total,
            unavailable,
            refusal,
        },
    );
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

fn render_records(
    records: Vec<HandoffExportRecordWire>,
    total: u64,
    refusal: Option<(u64, MessageCodeWire)>,
) -> String {
    render_records_read(records, total, false, refusal)
}

#[test]
fn records_render_as_rows_with_a_closed_delivery_form_for_undelivered_exports() {
    let html = render_records(
        vec![record(2, None), record(1, Some(delivered(1)))],
        2,
        None,
    );
    let order = [
        "data-component=\"handoff-records\"",
        ">Exports and deliveries</h3>",
        RECORDS_BOUNDARY,
        "id=\"handoff-record-2\"",
        "Export 2 — Topic v12 — 3 items — exported by mina at 2026-11-09 23:59 UTC",
        "Target: Implementation agent",
        "Purpose: Plan the pilot",
        "Items: Official record v2, PRD draft v1, Concept 1 (2 meanings)",
        "SHA-256: 0123456789abcdef",
        "Not recorded as delivered.",
        "id=\"handoff-delivery-2-toggle\"",
        ">Record the delivery<",
        "id=\"handoff-delivery-2-form\"",
        "aria-label=\"Record the delivery of export 2\"",
        ">Delivered on</label>",
        "id=\"handoff-delivery-2-date\"",
        "id=\"handoff-delivery-2-ack\"",
        "I gave exactly this exported file (SHA-256 0123456789ab…) to the recipient named in its target.",
        DELIVERY_HELP,
        ">Record delivery</button>",
        "id=\"handoff-record-1\"",
        "Delivered on 2026-11-10 (recorded by jun as delivery 1).",
    ];
    let mut from = 0;
    for part in order {
        let found = html[from..]
            .find(part)
            .unwrap_or_else(|| panic!("{part} after {from} in {html}"));
        from += found + part.len();
    }
    assert!(!html.contains("<article"), "{html}");
    assert!(!html.contains("<details open"), "{html}");
    assert!(!html.contains("Record the delivery of export 1"), "{html}");
    assert!(!html.contains(NO_EXPORTS), "{html}");
    assert!(!html.contains("handoff-records-more"), "{html}");
    assert!(!html.contains("role=\"alert\""), "{html}");
    assert!(!has_uuid(&html), "{html}");
    // The form is closed: its opener says so and its region is hidden.
    let toggle = html
        .split("<button")
        .find(|tag| tag.contains("id=\"handoff-delivery-2-toggle\""))
        .and_then(|tag| tag.split('>').next())
        .expect("the opener");
    assert!(toggle.contains("aria-expanded=\"false\""), "{toggle}");
    let region = html
        .split("<div")
        .find(|tag| tag.contains("id=\"handoff-delivery-2-form\""))
        .and_then(|tag| tag.split('>').next())
        .expect("the region");
    assert!(region.contains("hidden"), "{region}");
    assert!(!html.contains("handoff-delivery-1-"), "{html}");
    // The date starts empty.
    let date = html
        .split("<input")
        .find(|tag| tag.contains("id=\"handoff-delivery-2-date\""))
        .expect("date input");
    assert!(date.contains("type=\"date\""), "{date}");
    assert!(!date.contains("value=\"2"), "{date}");
}

#[test]
fn records_say_when_none_exist_and_when_more_exist_than_shown() {
    let empty = render_records(Vec::new(), 0, None);
    assert!(
        empty.contains(&format!("<p id=\"handoff-records-empty\">{NO_EXPORTS}</p>")),
        "{empty}"
    );
    assert!(empty.contains("id=\"handoff-records-boundary\""), "{empty}");
    let rows: Vec<_> = (5..=24).rev().map(|n| record(n, None)).collect();
    let many = render_records(rows, 24, None);
    assert!(
        many.contains("<p id=\"handoff-records-more\">Showing the latest 20 of 24 exports.</p>"),
        "{many}"
    );
    assert!(!many.contains(NO_EXPORTS), "{many}");
}

#[test]
fn a_definite_delivery_refusal_shows_on_its_own_row_outside_the_form() {
    let html = render_records(
        vec![record(2, Some(delivered(1))), record(1, None)],
        2,
        Some((2, MessageCodeWire::AlreadyDelivered)),
    );
    let row = html
        .split("id=\"handoff-record-1\"")
        .next()
        .expect("row 2 first");
    assert!(
        row.contains(&format!(
            "<p id=\"handoff-record-2-delivery-error\" role=\"alert\">{}</p>",
            en(said(MessageCodeWire::AlreadyDelivered))
        )),
        "{html}"
    );
    assert_eq!(
        html.matches(&en(said(MessageCodeWire::AlreadyDelivered)))
            .count(),
        1,
        "{html}"
    );
}

// ── Export views ───────────────────────────────────────────────────────────

#[component]
fn AreaHarness(guidance: Option<Msg>, pending: bool, status: Option<FormStatus>) -> Element {
    rsx! { ExportArea { guidance, pending, status, onexport: move |_| {} } }
}

fn render_area(guidance: Option<Msg>, pending: bool, status: Option<FormStatus>) -> String {
    let mut dom = VirtualDom::new_with_props(
        AreaHarness,
        AreaHarnessProps {
            guidance,
            pending,
            status,
        },
    );
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

fn button_tag(html: &str, id: &str) -> String {
    html.split("<button")
        .find(|tag| tag.contains(&format!("id=\"{id}\"")))
        .and_then(|tag| tag.split('>').next())
        .unwrap_or_else(|| panic!("{id} in {html}"))
        .to_owned()
}

/// The text from `from` up to the next `to`.
fn between<'a>(html: &'a str, from: &str, to: &str) -> &'a str {
    let start = html
        .find(from)
        .unwrap_or_else(|| panic!("{from} in {html}"));
    let rest = &html[start..];
    &rest[..rest.find(to).map_or(rest.len(), |end| end + to.len())]
}

#[test]
fn the_export_button_explains_why_it_is_disabled() {
    let ready = render_area(None, false, None);
    assert!(ready.contains(EXPORT_NOTICE), "{ready}");
    assert!(ready.contains(&format!(">{EXPORT}</button>")), "{ready}");
    let tag = button_tag(&ready, "handoff-export-button");
    assert!(!tag.contains("disabled"), "{tag}");
    assert!(!ready.contains("handoff-export-button-reason"), "{ready}");
    assert!(!ready.contains("handoff-export-status"), "{ready}");
    // A preview that cannot be exported: the button stays focusable, says
    // it cannot be used, and gives the reason beside it.
    let unconfirmed = render_area(Some(Msg::ConfirmAndPreview), false, None);
    let tag = button_tag(&unconfirmed, "handoff-export-button");
    assert!(tag.contains("aria-disabled=\"true\""), "{tag}");
    assert!(
        unconfirmed.contains(&format!(
            "<p id=\"handoff-export-button-reason\" class=\"action-reason\">{CONFIRM_AND_PREVIEW}</p>"
        )),
        "{unconfirmed}"
    );
    assert!(
        tag.contains("aria-describedby=\"handoff-export-button-reason handoff-export-notice\""),
        "{tag}"
    );
    let pending = render_area(None, true, None);
    assert!(button_tag(&pending, "handoff-export-button").contains("disabled"));
    assert!(
        pending.contains(&format!(">{EXPORTING}</button>")),
        "{pending}"
    );
    // An unknown outcome: the same button sends the kept request again; the
    // status line says the outcome is unknown.
    let unknown = render_area(None, false, Some(FormStatus::Unknown));
    let tag = button_tag(&unknown, "handoff-export-button");
    assert!(!tag.contains("disabled"), "{tag}");
    let status = between(&unknown, "id=\"handoff-export-status\"", "</p>");
    assert!(status.contains("role=\"alert\""), "{unknown}");
    assert!(
        status.contains(&*Text::english().get(Msg::FormUnknown)),
        "{unknown}"
    );
}

fn render_outcome_of(outcome: ExportOutcome, delivered: bool) -> String {
    let mut dom =
        VirtualDom::new_with_props(ExportResult, ExportResultProps { outcome, delivered });
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

fn render_outcome(outcome: ExportOutcome) -> String {
    render_outcome_of(outcome, false)
}

#[test]
fn an_export_shows_its_number_digest_actions_and_bytes() {
    let html = render_outcome(ExportOutcome::Exported {
        export: 3,
        bundle_sha256: SHA.into(),
        bundle_json: "{\n  schema_version: 1\n}".into(),
    });
    let summary = format!("Exported as export 3. Bundle SHA-256: {SHA}");
    let order = [
        "id=\"handoff-export-result\"",
        ">Exported</h3>",
        summary.as_str(),
        ">Download JSON</button>",
        ">Copy JSON</button>",
        NOT_DELIVERED,
        "<pre id=\"handoff-export-json\"",
        "{\n  schema_version: 1\n}</pre>",
    ];
    let mut from = 0;
    for part in order {
        let found = html[from..]
            .find(part)
            .unwrap_or_else(|| panic!("{part} after {from} in {html}"));
        from += found + part.len();
    }
    assert!(
        !html.contains("handoff-copy-status"),
        "no status before a copy"
    );
    assert!(!has_uuid(&html), "{html}");
}

#[test]
fn a_replay_without_bytes_offers_nothing_to_download_or_copy() {
    let html = render_outcome(ExportOutcome::Recorded { export: 1 });
    assert!(html.contains(">Exported</h3>"), "{html}");
    assert!(html.contains(&recorded_line(1)), "{html}");
    for absent in [
        DOWNLOAD,
        COPY,
        "handoff-export-json",
        NOT_DELIVERED,
        "Bundle SHA-256",
    ] {
        assert!(!html.contains(absent), "{absent} in {html}");
    }
    // A refusal draws no result: the execution area's status line says it.
    let refused = render_outcome(ExportOutcome::Refused(said(
        MessageCodeWire::HandoffBundleChanged,
    )));
    for absent in [
        EXPORTED,
        DOWNLOAD,
        COPY,
        "handoff-export-json",
        "handoff-export-result",
    ] {
        assert!(!refused.contains(absent), "{absent} in {refused}");
    }
    let area = render_area(
        None,
        false,
        Some(FormStatus::Rejected(crate::test_support::refusal(
            MessageCodeWire::HandoffBundleChanged,
        ))),
    );
    let status = between(&area, "id=\"handoff-export-status\"", "</p>");
    assert!(status.contains("role=\"alert\""), "{area}");
    assert!(
        status.contains(
            &*Text::english().get(Msg::FormRejected(crate::test_support::refusal(
                MessageCodeWire::HandoffBundleChanged
            )))
        ),
        "{area}"
    );
}

// ── Review fixes ───────────────────────────────────────────────────────────

#[test]
fn new_fixed_wording() {
    assert_eq!(
        RECORDS_UNAVAILABLE,
        "The handoff records could not be read."
    );
    assert_eq!(
        COPY_FAILED_UNSELECTED,
        "Copy failed. Select the JSON and copy it with your keyboard."
    );
    assert_eq!(en(copy_status(true, false)), COPIED);
    assert_eq!(en(copy_status(false, true)), COPY_FAILED);
    // "The JSON is selected" only when a selection was really made.
    assert_eq!(en(copy_status(false, false)), COPY_FAILED_UNSELECTED);
    assert!(!COPY_FAILED_UNSELECTED.contains("is selected"));
}

#[test]
fn a_topic_change_replaces_the_exported_bytes_with_the_record_number() {
    let mut state = ExportState::default();
    let (_, generation) = state.start(Some(&shown(true, Some(SHA)))).expect("sent");
    state.settle(generation, Ok(receipt(5, Some("{}"))));
    assert!(state.shows_bytes());
    state.topic_changed();
    assert!(!state.shows_bytes());
    assert_eq!(state.outcome, Some(ExportOutcome::Recorded { export: 5 }));
    let html = render_outcome(state.outcome.clone().expect("recorded"));
    assert!(html.contains(&recorded_line(5)), "{html}");
    for absent in [DOWNLOAD, COPY, "handoff-export-json", "{}"] {
        assert!(!html.contains(absent), "{absent} in {html}");
    }
    // A refusal stays as it is.
    let mut refused = ExportState {
        outcome: Some(ExportOutcome::Refused(said(
            MessageCodeWire::HandoffBundleChanged,
        ))),
        ..ExportState::default()
    };
    refused.topic_changed();
    assert_eq!(
        refused.outcome,
        Some(ExportOutcome::Refused(said(
            MessageCodeWire::HandoffBundleChanged
        )))
    );
    // The retained unknown request is untouched by a topic change.
    let (mut unknown, request) = unknown_export();
    unknown.topic_changed();
    assert_eq!(unknown.attempt.retained, Some(request));
    assert!(unknown.attempt.unknown);
}

#[test]
fn the_not_delivered_notice_goes_once_the_export_is_delivered() {
    let outcome = ExportOutcome::Exported {
        export: 3,
        bundle_sha256: SHA.into(),
        bundle_json: "{}".into(),
    };
    let open = render_outcome_of(outcome.clone(), false);
    assert!(open.contains("id=\"handoff-not-delivered\""), "{open}");
    let done = render_outcome_of(outcome, true);
    assert!(!done.contains("handoff-not-delivered"), "{done}");
    assert!(!done.contains(NOT_DELIVERED), "{done}");
    assert!(done.contains("id=\"handoff-export-json\""), "{done}");
}

#[test]
fn unavailable_records_never_read_as_nothing_exported() {
    let html = render_records_read(Vec::new(), 0, true, None);
    assert!(
        html.contains(&format!(
            "<p id=\"handoff-records-unavailable\" role=\"alert\">{RECORDS_UNAVAILABLE}</p>"
        )),
        "{html}"
    );
    assert!(!html.contains(NO_EXPORTS), "{html}");
    assert!(!html.contains("handoff-records-empty"), "{html}");
    let available = render_records_read(Vec::new(), 0, false, None);
    assert!(!available.contains(RECORDS_UNAVAILABLE), "{available}");
    assert!(available.contains(NO_EXPORTS), "{available}");
}

#[test]
fn records_keep_whatever_name_the_read_gives_the_exporter() {
    let t = crate::i18n::Text::english();
    for name in ["a member", "a former member"] {
        let row = HandoffExportRecordWire {
            exported_by: name.into(),
            ..record(1, None)
        };
        assert!(en(record_title(&row, &t)).contains(&format!("exported by {name} at ")));
    }
}

fn export_request_of(command: u128) -> HandoffExportRequestWire {
    export_request(&preview_request_of(), SHA, Uuid::from_u128(command))
}

#[test]
fn the_store_keeps_only_unresolved_requests_per_topic() {
    let mut entries = std::collections::BTreeMap::new();
    let other = Uuid::from_u128(8);
    let unresolved = Unresolved {
        export: Attempt {
            retained: Some(export_request_of(1)),
            pending: false,
            unknown: true,
            generation: 2,
        },
        delivery: Attempt::default(),
    };
    kept(&mut entries, topic(), unresolved.clone());
    kept(&mut entries, other, Unresolved::default());
    assert_eq!(
        entries.len(),
        1,
        "a topic with nothing unresolved leaves no entry"
    );
    assert_eq!(entries.get(&topic()), Some(&unresolved));
    // A remount restores exactly the retained request, the same command id.
    let restored_value = restored(&mut entries, topic());
    assert_eq!(restored_value, unresolved);
    assert_eq!(
        restored_value
            .export
            .retained
            .as_ref()
            .map(|request| request.command_id),
        Some(Uuid::from_u128(1))
    );
    assert_eq!(
        entries.get(&topic()),
        Some(&unresolved),
        "still kept after a restore"
    );
    // Another topic's screen restores nothing of it.
    assert_eq!(restored(&mut entries, other), Unresolved::default());
    // A definite answer (a cleared attempt) removes the entry.
    kept(&mut entries, topic(), Unresolved::default());
    assert!(entries.is_empty());
}

#[test]
fn a_request_on_its_way_when_the_screen_went_is_restored_as_unknown() {
    let mut entries = std::collections::BTreeMap::new();
    let mut export = ExportState::default();
    let (request, generation) = export.start(Some(&shown(true, Some(SHA)))).expect("sent");
    let mut delivery = DeliveryState::default();
    let (statement, _) = delivery.start(topic(), 2, NOV_10).expect("sent");
    kept(
        &mut entries,
        topic(),
        Unresolved {
            export: export.attempt.clone(),
            delivery: delivery.attempt.clone(),
        },
    );
    // The frame's remount (a move to another topic): the old screen and its tasks are gone.
    let back = restored(&mut entries, topic());
    assert!(back.export.unknown && !back.export.pending);
    assert!(back.delivery.unknown && !back.delivery.pending);
    assert_eq!(back.export.retained, Some(request.clone()));
    assert_eq!(back.delivery.retained, Some(statement.clone()));
    assert_ne!(
        back.export.generation, generation,
        "no late answer can land"
    );
    // The restored screen recovers with the byte-identical request.
    let mut screen = ExportState {
        attempt: back.export.clone(),
        outcome: None,
        edited: false,
    };
    let (again, generation) = screen.recover().expect("recoverable");
    assert_eq!(again, request);
    let mut statement_screen = DeliveryState {
        attempt: back.delivery.clone(),
        refusal: None,
    };
    assert_eq!(
        statement_screen.recover().map(|(sent, _)| sent),
        Some(statement)
    );
    // A second remount keeps it unknown and retained.
    let twice = restored(&mut entries, topic());
    assert_eq!(twice.export.retained, Some(request));
    assert!(twice.export.unknown);
    // Lost access ("not found") on the restored screen drops it everywhere.
    assert_eq!(
        screen.settle(
            generation,
            Err(crate::test_support::coded(MessageCodeWire::NotFound))
        ),
        Settled::Lost
    );
    kept(
        &mut entries,
        topic(),
        Unresolved {
            export: screen.attempt.clone(),
            delivery: Attempt::default(),
        },
    );
    assert!(entries.is_empty());
}

#[test]
fn orphaning_leaves_an_idle_or_unknown_attempt_alone() {
    let mut idle = Attempt::<HandoffExportRequestWire>::default();
    idle.orphaned();
    assert_eq!(idle, Attempt::default());
    let (mut unknown, _) = unknown_export();
    let before = unknown.attempt.clone();
    unknown.attempt.orphaned();
    assert_eq!(unknown.attempt, before);
}
