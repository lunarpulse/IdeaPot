//! `deletion-*` commands (8.8): the derived completion of one deletion
//! request and the operator's statements about backup and provider copies.
//! Output contract as in `recovery`: `<command>: ok ...` on stdout and exit 0,
//! or `<command>: FAIL <class>: <detail>` on stderr and a stable exit code.
//! `deletion-status` alone has a third outcome: `<command>: incomplete ...`
//! on stdout and exit 19, with the closed codes of what remains.
//!
//! Output carries ids, counts and closed codes only: never a copy label, a
//! body or a store message. The one exception is a gate or configuration
//! failure of the recovery record: it prints the recovery commands' own
//! redacted `<class>: <detail>`, exactly as `recovery-check` does.
//!
//! `deletion-copy register` and `gone` take `--topic <uuid>` like `attest` and
//! check that the topic holds the request before they write, so a mistyped
//! request id never creates a row.
//!
//! Exit codes: 2 usage; 11 no such request or copy (shared with the recovery
//! gate's "missing"; the class field tells `no-such-request` and
//! `no-such-copy` from `missing`); 15 a store could not be read or written;
//! 19 incomplete; 20 a retention-elapsed statement refused (end not known or
//! not yet passed); 21 an inventory statement refused (the request's text or
//! files are not confirmed removed). Gate failures of the recovery record keep
//! their codes (10, 12-14).

use std::sync::Arc;

use ideapot_adapters::blob_backend::blob_eraser_from_env;
use ideapot_adapters::determinism::{SystemClock, UuidV7Id};
use ideapot_adapters::recovery_s3::{RecoveryS3Config, S3RecoveryRecord};
use ideapot_application::recovery::RecordHead;
use ideapot_application::recovery_erasure::RestoredErasurePorts;
use ideapot_application::recovery_replay::{gate, ReplayPorts, VerifiedRecord};
use ideapot_application::{
    assess, attest_inventory, confirm_copy_gone, ensure_request, register_copy, AssessError,
    BlobEraserPort, Blocker, CopyError, CopyKind, DeletionStatus, GoneEvidence, RecordState,
    Remaining, TraceStatus,
};
use ideapot_kernel::Uuid;

use crate::recovery::{db_fail, erasure_ports, parse_head, Fail, Flags};
use crate::Backend;

/// A finished command: the line it prints and whether the request is
/// complete (only `deletion-status` can be incomplete).
enum Done {
    Ok(String),
    Incomplete(String),
}

impl Done {
    /// `Ok` when nothing remains, `Incomplete` otherwise.
    fn of(deletion: &DeletionStatus) -> Self {
        let line = status_line(deletion);
        if deletion.complete() {
            Self::Ok(line)
        } else {
            Self::Incomplete(line)
        }
    }

    const fn exit_code(&self) -> i32 {
        match self {
            Self::Ok(_) => 0,
            Self::Incomplete(_) => INCOMPLETE_EXIT,
        }
    }
}

const INCOMPLETE_EXIT: i32 = 19;

/// Runs one `deletion-*` command and returns its exit code.
pub async fn run(command: &str, args: &[String]) -> i32 {
    let outcome = match command {
        "deletion-status" => status(args).await,
        "deletion-copy" => copy(args).await.map(Done::Ok),
        _ => Err(Fail::usage("unknown deletion command")),
    };
    match outcome {
        Ok(done) => {
            match &done {
                Done::Ok(line) => println!("{command}: ok {line}"),
                Done::Incomplete(line) => println!("{command}: incomplete {line}"),
            }
            done.exit_code()
        }
        Err(fail) => {
            eprintln!("{command}: FAIL {}: {}", fail.class, fail.detail);
            fail.code
        }
    }
}

fn uuid_flag(flags: &Flags, name: &str) -> Result<Uuid, Fail> {
    let text = flags
        .value(name)
        .ok_or_else(|| Fail::usage(format!("{name} <uuid> is required")))?;
    Uuid::parse_str(text).map_err(|_| Fail::usage(format!("{name} must be a UUID")))
}

fn kind_flag(flags: &Flags) -> Result<CopyKind, Fail> {
    let text = flags
        .value("--kind")
        .ok_or_else(|| Fail::usage("--kind backup|provider is required"))?;
    CopyKind::parse(text).ok_or_else(|| Fail::usage("--kind must be backup or provider"))
}

fn label_flag(flags: &Flags) -> Result<&str, Fail> {
    flags
        .value("--label")
        .ok_or_else(|| Fail::usage("--label <label> is required"))
}

fn copy_fail(error: CopyError) -> Fail {
    match error {
        CopyError::BadLabel => {
            Fail::usage("the label must be 1 to 80 characters of letters, digits and . _ : -")
        }
        CopyError::NoSuchCopy => Fail::new(
            11,
            "no-such-copy",
            "no such copy is registered for the request",
        ),
        CopyError::NoSuchRequest => Fail::new(
            11,
            "no-such-request",
            "the topic holds no such deletion request",
        ),
        CopyError::NotElapsed { .. } => Fail::new(
            20,
            "not-elapsed",
            "the retention end of the copy has not passed",
        ),
        CopyError::UnknownRetention => Fail::new(
            20,
            "unknown-retention",
            "the retention end of the copy is not known",
        ),
        CopyError::NotRemoved => Fail::new(
            21,
            "not-removed",
            "the request's text or files are not confirmed removed by reading",
        ),
        CopyError::Unavailable => {
            Fail::new(15, "unavailable", "a store could not be read or written")
        }
    }
}

fn assess_fail(error: AssessError) -> Fail {
    match error {
        AssessError::NoSuchRequest => Fail::new(
            11,
            "no-such-request",
            "the topic holds no such deletion request",
        ),
        AssessError::Unavailable => Fail::new(15, "unavailable", "a store could not be read"),
    }
}

/// The blob store in its deleting role, when it can be opened. Without it a
/// file original cannot be confirmed removed, which the judgment reports.
async fn blob_store() -> Option<Arc<dyn BlobEraserPort>> {
    blob_eraser_from_env().await.ok()
}

/// The verified recovery record, or `None` when none is configured. A
/// configured record that cannot be read or fails the gate stops the command
/// with the gate's own exit code.
async fn read_record(expected: Option<&RecordHead>) -> Result<Option<VerifiedRecord>, Fail> {
    let config =
        RecoveryS3Config::from_env().map_err(|detail| Fail::new(10, "not-configured", detail))?;
    let Some(config) = config else {
        if expected.is_some() {
            return Err(Fail::usage(
                "--expected-head needs the recovery record to be configured",
            ));
        }
        return Ok(None);
    };
    let record = S3RecoveryRecord::connect(config)
        .map_err(|detail| Fail::new(10, "not-configured", detail))?;
    Ok(Some(gate(&record, expected).await?))
}

fn replay_ports<'a>(backend: &'a Backend, clock: &'a SystemClock) -> ReplayPorts<'a> {
    ReplayPorts {
        commit: backend.commit.as_ref(),
        ledger: backend.ledger_reader.as_ref(),
        approvals: backend.data_processing.as_ref(),
        ids: &UuidV7Id,
        clock,
    }
}

fn blocker_code(blocker: &Blocker) -> String {
    match blocker {
        Blocker::TraceIncomplete { untraced } => format!("{}:{untraced}", blocker.code()),
        Blocker::CopyRetained {
            kind, remaining, ..
        } => {
            let remaining = match remaining {
                Remaining::Until { .. } => "until",
                Remaining::Elapsed => "elapsed",
                Remaining::Unknown => "unknown",
            };
            format!("{}:{}:{remaining}", blocker.code(), kind.as_str())
        }
        Blocker::InventoryUnattested { kind } => format!("{}:{}", blocker.code(), kind.as_str()),
        Blocker::TextsNotRemoved | Blocker::BlobsNotRemoved | Blocker::RecordNotDurable => {
            blocker.code().to_owned()
        }
    }
}

fn status_line(status: &DeletionStatus) -> String {
    let removed = |removed: bool| if removed { "removed" } else { "present" };
    let trace = match status.trace {
        TraceStatus::Complete => "complete".to_owned(),
        TraceStatus::Incomplete { untraced } => format!("incomplete:{untraced}"),
    };
    let record = match status.record {
        RecordState::Durable { sequence } => format!("durable:{sequence}"),
        RecordState::NotInRecord => "not-in-record".to_owned(),
        RecordState::NotChecked => "unchecked".to_owned(),
        RecordState::NotReflected => "not-reflected".to_owned(),
    };
    let mut line = format!(
        "complete={} topic={} request={} material={} texts={} blobs={} trace={trace} \
         record={record} copies={} gone={} outside_copies={}",
        status.complete(),
        status.topic_id,
        status.request_event_id,
        status.material_id,
        removed(status.texts_removed),
        removed(status.blobs_removed),
        status.copies.len(),
        status
            .copies
            .iter()
            .filter(|copy| copy.gone.is_some())
            .count(),
        status.outside_copies.len(),
    );
    if !status.blockers.is_empty() {
        let codes: Vec<String> = status.blockers.iter().map(blocker_code).collect();
        line.push_str(&format!(" blockers={}", codes.join(",")));
    }
    line
}

async fn status(args: &[String]) -> Result<Done, Fail> {
    let flags = Flags::parse(args, &["--topic", "--request", "--expected-head"], &[])?;
    let topic_id = uuid_flag(&flags, "--topic")?;
    let request_event_id = uuid_flag(&flags, "--request")?;
    let expected = flags.value("--expected-head").map(parse_head).transpose()?;
    let record = read_record(expected.as_ref()).await?;
    let blobs = blob_store().await;
    let backend = Backend::open_undecorated().await.map_err(db_fail)?;
    let clock = SystemClock::default();
    let ports = replay_ports(&backend, &clock);
    let erasure = erasure_ports(&backend, ports, blobs.as_deref());
    let assessed = assess(
        erasure,
        backend.retention.as_ref(),
        record.as_ref(),
        topic_id,
        request_event_id,
    )
    .await;
    let _ = backend.finish().await;
    let assessed = assessed.map_err(assess_fail)?;
    Ok(Done::of(&assessed))
}

const DAY_MICROS: i64 = 86_400_000_000;

/// `(year, month, day)` of the UTC day `days` after 1970-01-01.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `--retain-until`: `unknown`, or a UTC date `YYYY-MM-DD` that names the
/// last day of retention. The retention ends when that day ends, so the
/// stored end is the start of the next day: a copy is never called elapsed
/// on the day it is still retained.
fn parse_retain_until(text: &str) -> Result<Option<i64>, Fail> {
    if text == "unknown" {
        return Ok(None);
    }
    let bad = || Fail::usage("--retain-until must be YYYY-MM-DD or unknown");
    let mut parts = text.split('-');
    let (Some(year), Some(month), Some(day), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(bad());
    };
    if year.len() != 4 || month.len() != 2 || day.len() != 2 {
        return Err(bad());
    }
    let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    if !(digits(year) && digits(month) && digits(day)) {
        return Err(bad());
    }
    let (year, month, day) = (
        year.parse::<i64>().map_err(|_| bad())?,
        month.parse::<i64>().map_err(|_| bad())?,
        day.parse::<i64>().map_err(|_| bad())?,
    );
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return Err(bad());
    }
    let days = days_from_civil(year, month, day);
    if civil_from_days(days) != (year, month, day) {
        return Err(bad());
    }
    Ok(Some((days + 1) * DAY_MICROS))
}

fn evidence_flag(flags: &Flags) -> Result<GoneEvidence, Fail> {
    match flags.value("--evidence") {
        Some("retention-elapsed") => Ok(GoneEvidence::RetentionElapsed),
        Some("operator-removed") => Ok(GoneEvidence::RemovedByOperator),
        Some(_) => Err(Fail::usage(
            "--evidence must be retention-elapsed or operator-removed",
        )),
        None => Err(Fail::usage(
            "--evidence retention-elapsed|operator-removed is required",
        )),
    }
}

async fn copy(args: &[String]) -> Result<String, Fail> {
    let Some((action, rest)) = args.split_first() else {
        return Err(Fail::usage(
            "expected: deletion-copy register|gone|attest ...",
        ));
    };
    match action.as_str() {
        "register" => register(rest).await,
        "gone" => gone(rest).await,
        "attest" => attest(rest).await,
        _ => Err(Fail::usage(
            "expected: deletion-copy register|gone|attest ...",
        )),
    }
}

async fn register(args: &[String]) -> Result<String, Fail> {
    let flags = Flags::parse(
        args,
        &[
            "--topic",
            "--request",
            "--kind",
            "--label",
            "--retain-until",
        ],
        &[],
    )?;
    let topic_id = uuid_flag(&flags, "--topic")?;
    let request_event_id = uuid_flag(&flags, "--request")?;
    let kind = kind_flag(&flags)?;
    let label = label_flag(&flags)?;
    let retain_until = flags
        .value("--retain-until")
        .map(parse_retain_until)
        .transpose()?
        .flatten();
    let backend = Backend::open_undecorated().await.map_err(db_fail)?;
    let clock = SystemClock::default();
    let present = ensure_request(
        &erasure_ports(&backend, replay_ports(&backend, &clock), None),
        topic_id,
        request_event_id,
    )
    .await;
    let stored = match present {
        Ok(()) => {
            register_copy(
                backend.retention.as_ref(),
                &clock,
                request_event_id,
                kind,
                label,
                retain_until,
            )
            .await
        }
        Err(error) => Err(error),
    };
    let _ = backend.finish().await;
    let stored = stored.map_err(copy_fail)?;
    Ok(format!(
        "register request={request_event_id} kind={} retain_until_micros={} gone={}",
        kind.as_str(),
        stored
            .retain_until_micros
            .map_or_else(|| "unknown".to_owned(), |micros| micros.to_string()),
        stored.gone.is_some(),
    ))
}

async fn gone(args: &[String]) -> Result<String, Fail> {
    let flags = Flags::parse(
        args,
        &["--topic", "--request", "--kind", "--label", "--evidence"],
        &[],
    )?;
    let topic_id = uuid_flag(&flags, "--topic")?;
    let request_event_id = uuid_flag(&flags, "--request")?;
    let kind = kind_flag(&flags)?;
    let label = label_flag(&flags)?;
    let evidence = evidence_flag(&flags)?;
    let backend = Backend::open_undecorated().await.map_err(db_fail)?;
    let clock = SystemClock::default();
    let present = ensure_request(
        &erasure_ports(&backend, replay_ports(&backend, &clock), None),
        topic_id,
        request_event_id,
    )
    .await;
    let stored = match present {
        Ok(()) => {
            confirm_copy_gone(
                backend.retention.as_ref(),
                &clock,
                request_event_id,
                kind,
                label,
                evidence,
            )
            .await
        }
        Err(error) => Err(error),
    };
    let _ = backend.finish().await;
    let stored = stored.map_err(copy_fail)?;
    let recorded = stored.gone.map_or("none", |gone| gone.evidence.as_str());
    Ok(format!(
        "gone request={request_event_id} kind={} evidence={recorded}",
        kind.as_str()
    ))
}

async fn attest(args: &[String]) -> Result<String, Fail> {
    let flags = Flags::parse(args, &["--topic", "--request", "--kind"], &[])?;
    let topic_id = uuid_flag(&flags, "--topic")?;
    let request_event_id = uuid_flag(&flags, "--request")?;
    let kind = kind_flag(&flags)?;
    let blobs = blob_store().await;
    let backend = Backend::open_undecorated().await.map_err(db_fail)?;
    let clock = SystemClock::default();
    let ports: RestoredErasurePorts<'_> =
        erasure_ports(&backend, replay_ports(&backend, &clock), blobs.as_deref());
    let attested = attest_inventory(
        ports,
        backend.retention.as_ref(),
        topic_id,
        request_event_id,
        kind,
    )
    .await;
    let _ = backend.finish().await;
    attested.map_err(copy_fail)?;
    Ok(format!(
        "attest request={request_event_id} kind={}",
        kind.as_str()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn micros(text: &str) -> Option<i64> {
        parse_retain_until(text).ok().flatten()
    }

    #[test]
    fn a_date_ends_retention_when_that_utc_day_ends() {
        assert_eq!(micros("1970-01-01"), Some(DAY_MICROS));
        assert_eq!(
            micros("2026-12-31"),
            micros("2027-01-01").map(|m| m - DAY_MICROS)
        );
        assert_eq!(parse_retain_until("unknown").ok(), Some(None));
    }

    #[test]
    fn a_date_that_is_not_a_calendar_day_is_a_usage_error() {
        for text in [
            "2026-02-29",
            "2026-13-01",
            "2026-00-10",
            "2026-04-31",
            "1969-12-31",
            "2026-1-01",
            "26-01-01",
            "2026-01-01-01",
            "2026/01/01",
            "+026-01-01",
            "",
            "soon",
        ] {
            let error = parse_retain_until(text).expect_err(text);
            assert_eq!(error.code, 2, "{text}");
        }
        assert!(parse_retain_until("2028-02-29").is_ok());
    }

    fn deletion_status(blockers: Vec<Blocker>) -> DeletionStatus {
        DeletionStatus {
            request_event_id: Uuid::from_u128(1),
            material_id: Uuid::from_u128(2),
            topic_id: Uuid::from_u128(3),
            texts_removed: true,
            blobs_removed: true,
            trace: TraceStatus::Complete,
            record: RecordState::Durable { sequence: 1 },
            copies: Vec::new(),
            outside_copies: Vec::new(),
            blockers,
        }
    }

    #[test]
    fn the_status_line_names_the_blocker_code_and_never_the_label() {
        let line = status_line(&deletion_status(vec![Blocker::CopyRetained {
            kind: CopyKind::Backup,
            label: "distinctive-label".into(),
            remaining: Remaining::Until { micros_left: 5 },
        }]));
        assert!(line.contains("copy-retained:backup:until"), "{line}");
        assert!(!line.contains("distinctive-label"), "{line}");
        assert!(line.contains("complete=false"), "{line}");
    }

    #[test]
    fn copy_refusals_map_to_their_exit_codes() {
        let code = |error| copy_fail(error).code;
        assert_eq!(
            code(CopyError::NotElapsed {
                retain_until_micros: 2,
                now_micros: 1
            }),
            20
        );
        assert_eq!(code(CopyError::UnknownRetention), 20);
        assert_eq!(code(CopyError::NotRemoved), 21);
        assert_eq!(code(CopyError::NoSuchCopy), 11);
        assert_eq!(code(CopyError::NoSuchRequest), 11);
        assert_eq!(code(CopyError::Unavailable), 15);
    }

    #[test]
    fn a_complete_status_exits_0_and_an_incomplete_one_19() {
        let complete = Done::of(&deletion_status(Vec::new()));
        assert!(matches!(complete, Done::Ok(_)));
        assert_eq!(complete.exit_code(), 0);
        let incomplete = Done::of(&deletion_status(vec![Blocker::RecordNotDurable]));
        assert!(matches!(incomplete, Done::Incomplete(_)));
        assert_eq!(incomplete.exit_code(), 19);
    }

    #[test]
    fn the_epoch_and_a_leap_day_are_dates_and_a_non_leap_february_29_is_not() {
        assert_eq!(micros("1970-01-01"), Some(DAY_MICROS));
        let leap = micros("2024-02-29").expect("2024 is a leap year");
        assert_eq!(micros("2024-02-28"), Some(leap - DAY_MICROS));
        assert_eq!(micros("2024-03-01"), Some(leap + DAY_MICROS));
        assert_eq!(
            parse_retain_until("2023-02-29")
                .expect_err("2023 is not a leap year")
                .code,
            2
        );
    }

    #[test]
    fn blocker_codes_carry_kind_and_remaining_but_never_a_label() {
        let code = blocker_code(&Blocker::CopyRetained {
            kind: CopyKind::Backup,
            label: "secret-label".into(),
            remaining: Remaining::Elapsed,
        });
        assert_eq!(code, "copy-retained:backup:elapsed");
        assert_eq!(
            blocker_code(&Blocker::TraceIncomplete { untraced: 3 }),
            "trace-incomplete:3"
        );
        assert_eq!(
            blocker_code(&Blocker::InventoryUnattested {
                kind: CopyKind::Provider
            }),
            "inventory-unattested:provider"
        );
    }
}
