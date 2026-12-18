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
//! `removal_after_request` is not a command: `admin workbench` runs it once
//! after it commits a `RequestMaterialDeletion` and prints its one
//! `deletion-removal: stage=...` line on stderr (8.19), closed codes only.
//!
//! `deletion-copy register` and `gone` take `--topic <uuid>` like `attest` and
//! check that the topic holds the request before they write, so a mistyped
//! request id never creates a row.
//!
//! `deletion-store bind [--confirm-original-store]` is the only command that
//! writes the binding of the ledger to one blob store (8.30); `deletion-store
//! check` is its read-only probe. Every other command here reads "key absent"
//! only from the store whose marker equals the ledger's binding, and creates
//! or changes no marker: `<command>: ok bind store=<uuid>`,
//! `<command>: ok check state=bound`, or a refusal with the closed classes
//! `needs-confirmation`, `foreign-marker`, `ledger-bound` and `empty-store`
//! (bind) or `unbound`, `mismatch` and `unreadable` (check), all exit 22.
//!
//! Exit codes: 2 usage; 11 no such request or copy (shared with the recovery
//! gate's "missing"; the class field tells `no-such-request` and
//! `no-such-copy` from `missing`); 15 a store could not be read or written;
//! 19 incomplete; 20 a retention-elapsed statement refused (end not known or
//! not yet passed); 21 an inventory statement refused (the request's text or
//! files are not confirmed removed); 22 `deletion-store` refused (the bind is
//! refused, or the store is not the one the ledger is bound to). Gate failures
//! of the recovery record keep their codes (10, 12-14).

use std::future::Future;
use std::sync::Arc;

use ideapot_adapters::blob_backend::blob_identity_store_from_env;
use ideapot_adapters::determinism::{SystemClock, UuidV7Id};
use ideapot_adapters::recovery_s3::{record_from_env, RecoveryS3Config, S3RecoveryRecord};
use ideapot_application::recovery::RecordHead;
use ideapot_application::recovery_erasure::RestoredErasurePorts;
use ideapot_application::recovery_replay::{gate, VerifiedRecord};
use ideapot_application::{
    assess, attest_inventory, bind_blob_store, confirm_copy_gone, ensure_request, register_copy,
    retry_removal, AssessError, BindError, BindingState, BlobEraserPort, BlobStoreIdentityPort,
    Blocker, BoundBlobEraser, CopyError, CopyKind, DeletionProgressPorts, DeletionStatus,
    GoneEvidence, IdPort, RecordState, Remaining, TopicWorkbenchService, TraceStatus,
    WorkbenchError, REMOVAL_PASS_LIMIT,
};
use ideapot_kernel::Uuid;
use ideapot_wire::workbench::{DeletionProgressWire, DeletionReasonWire, DeletionStageWire};

use crate::civil::{civil_from_days, days_from_civil};
use crate::recovery::{db_fail, erasure_ports, parse_head, replay_ports, Fail, Flags};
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

/// The exit code of a `deletion-store` refusal.
const STORE_REFUSED_EXIT: i32 = 22;

/// Runs one `deletion-*` command and returns its exit code.
pub async fn run(command: &str, args: &[String]) -> i32 {
    let outcome = match command {
        "deletion-status" => status(args).await,
        "deletion-copy" => copy(args).await.map(Done::Ok),
        "deletion-store" => store_command(args).await.map(Done::Ok),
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
            "the request's text or files are not confirmed removed by reading (a blob store that is not the one the ledger is bound to confirms nothing: deletion-store check)",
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

/// The blob store of the environment behind the ledger's binding (8.30): an
/// absence read from it counts only when its marker equals the binding, so a
/// store that is not the ledger's own confirms nothing. A binding that cannot
/// be read counts as no binding.
pub(crate) async fn bound_eraser(
    backend: &Backend,
    store: Arc<dyn BlobStoreIdentityPort>,
) -> BoundBlobEraser {
    let binding = backend.retention.blob_store_binding().await.ok().flatten();
    BoundBlobEraser::new(store, binding)
}

/// The blob store in its deleting role behind the ledger's binding, when it
/// can be opened. Without it a file original cannot be confirmed removed,
/// which the judgment reports.
async fn bound_blob_store(backend: &Backend) -> Option<Arc<dyn BlobEraserPort>> {
    let store = blob_identity_store_from_env().await.ok()?;
    let bound: Arc<dyn BlobEraserPort> = Arc::new(bound_eraser(backend, store).await);
    Some(bound)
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
        RecordState::NotAccepted => "not-accepted".to_owned(),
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
    let backend = Backend::open_undecorated().await.map_err(db_fail)?;
    let blobs = bound_blob_store(&backend).await;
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

const fn stage_code(stage: DeletionStageWire) -> &'static str {
    match stage {
        DeletionStageWire::Removing => "removing",
        DeletionStageWire::Remaining => "remaining",
        DeletionStageWire::Confirmed => "confirmed",
    }
}

const fn reason_code(reason: DeletionReasonWire) -> &'static str {
    match reason {
        DeletionReasonWire::TextsNotRemoved => "texts-not-removed",
        DeletionReasonWire::BlobsNotRemoved => "blobs-not-removed",
        DeletionReasonWire::TraceIncomplete => "trace-incomplete",
        DeletionReasonWire::RecordNotDurable => "record-not-durable",
        DeletionReasonWire::CopyRetained => "copy-retained",
        DeletionReasonWire::InventoryUnattested => "inventory-unattested",
    }
}

/// The reasons in the one fixed order the line lists them (the declaration
/// order of `DeletionReasonWire`).
const REASON_ORDER: [DeletionReasonWire; 6] = [
    DeletionReasonWire::TextsNotRemoved,
    DeletionReasonWire::BlobsNotRemoved,
    DeletionReasonWire::TraceIncomplete,
    DeletionReasonWire::RecordNotDurable,
    DeletionReasonWire::CopyRetained,
    DeletionReasonWire::InventoryUnattested,
];

/// The one stderr line after an accepted deletion request: the judged stage
/// and its closed reason codes, or `unreadable` when the stage could not be
/// read (`None`). Closed codes only: never an id, a title, a label or a store
/// message.
fn removal_line(outcome: Option<&DeletionProgressWire>) -> String {
    let Some(progress) = outcome else {
        return "deletion-removal: stage=unreadable".to_owned();
    };
    let codes: Vec<&str> = REASON_ORDER
        .iter()
        .filter(|reason| progress.reasons.contains(reason))
        .map(|reason| reason_code(*reason))
        .collect();
    let reasons = if codes.is_empty() {
        "none".to_owned()
    } else {
        codes.join(",")
    };
    format!(
        "deletion-removal: stage={} reasons={reasons}",
        stage_code(progress.stage)
    )
}

/// The removal pass and judgment for a request that was just committed, read
/// as `principal` (the same gate as the server: the requester or a persisted
/// administrator). Anything that fails, times out or cannot be read is `None`.
/// A recovery-record setting that cannot be opened does not stop the removal:
/// the judgment then reports `record-not-durable`, as on the server.
async fn removal_outcome(
    backend: &Backend,
    blobs: Option<&dyn BlobEraserPort>,
    principal: Uuid,
    topic_id: Uuid,
    material_id: Uuid,
) -> Option<DeletionProgressWire> {
    // The removal never depends on the record; a record that cannot be opened
    // is judged `record-not-durable`.
    let record = record_from_env().unwrap_or(None);
    let service = TopicWorkbenchService::new(
        backend.workbench.clone(),
        backend.access.clone(),
        backend.content.clone(),
        Arc::new(SystemClock::default()),
    );
    let clock = SystemClock::default();
    let ports = DeletionProgressPorts {
        erasure: erasure_ports(backend, replay_ports(backend, &clock), blobs),
        tracker: backend.retention.as_ref(),
        record: record.as_deref(),
    };
    bounded_outcome(
        REMOVAL_PASS_LIMIT,
        retry_removal(&service, ports, principal, topic_id, material_id),
    )
    .await
}

/// The judgment `pass` returns, or `None` when it errs or does not finish
/// within `limit`: a stage that was not read is never guessed.
async fn bounded_outcome<F>(limit: std::time::Duration, pass: F) -> Option<DeletionProgressWire>
where
    F: Future<Output = Result<DeletionProgressWire, WorkbenchError>>,
{
    tokio::time::timeout(limit, pass).await.ok()?.ok()
}

/// Runs the removal once for a deletion request `admin workbench` committed
/// and returns the line to print on stderr. It never decides the command's
/// outcome: the request stands whatever the removal did.
pub(crate) async fn removal_after_request(
    backend: &Backend,
    blobs: Option<&dyn BlobEraserPort>,
    principal: Uuid,
    topic_id: Uuid,
    material_id: Uuid,
) -> String {
    let outcome = removal_outcome(backend, blobs, principal, topic_id, material_id).await;
    removal_line(outcome.as_ref())
}

const DAY_MICROS: i64 = 86_400_000_000;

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

/// Opens the store and checks that the topic holds the request, so a mistyped
/// request id never creates a row. The store is closed again when the request
/// is not there.
async fn open_with_request(
    topic_id: Uuid,
    request_event_id: Uuid,
) -> Result<(Backend, SystemClock), Fail> {
    let backend = Backend::open_undecorated().await.map_err(db_fail)?;
    let clock = SystemClock::default();
    let present = ensure_request(
        &erasure_ports(&backend, replay_ports(&backend, &clock), None),
        topic_id,
        request_event_id,
    )
    .await;
    if let Err(error) = present {
        let _ = backend.finish().await;
        return Err(copy_fail(error));
    }
    Ok((backend, clock))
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
    let (backend, clock) = open_with_request(topic_id, request_event_id).await?;
    let stored = register_copy(
        backend.retention.as_ref(),
        &clock,
        request_event_id,
        kind,
        label,
        retain_until,
    )
    .await;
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
    let (backend, clock) = open_with_request(topic_id, request_event_id).await?;
    let stored = confirm_copy_gone(
        backend.retention.as_ref(),
        &clock,
        request_event_id,
        kind,
        label,
        evidence,
    )
    .await;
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
    let backend = Backend::open_undecorated().await.map_err(db_fail)?;
    let blobs = bound_blob_store(&backend).await;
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

async fn store_command(args: &[String]) -> Result<String, Fail> {
    const USAGE: &str = "expected: deletion-store bind [--confirm-original-store] | check";
    let Some((action, rest)) = args.split_first() else {
        return Err(Fail::usage(USAGE));
    };
    match action.as_str() {
        "bind" => bind(rest).await,
        "check" => check(rest).await,
        _ => Err(Fail::usage(USAGE)),
    }
}

fn bind_fail(error: BindError) -> Fail {
    let code = match error {
        BindError::Unavailable => 15,
        BindError::NeedsConfirmation
        | BindError::ForeignMarker
        | BindError::LedgerBound
        | BindError::EmptyStore => STORE_REFUSED_EXIT,
    };
    Fail::new(code, error.class(), error.detail())
}

/// The configured blob store with its marker. The setting's own error text is
/// never printed: it may name an endpoint.
async fn open_identity_store() -> Result<Arc<dyn BlobStoreIdentityPort>, Fail> {
    blob_identity_store_from_env().await.map_err(|_| {
        Fail::new(
            15,
            "unavailable",
            "the blob store could not be opened; check IDEAPOT_BLOB_BACKEND and its settings",
        )
    })
}

/// Binds the ledger and the configured store to one id (see
/// [`bind_blob_store`]); the only write of the binding.
async fn bind(args: &[String]) -> Result<String, Fail> {
    let flags = Flags::parse(args, &[], &["--confirm-original-store"])?;
    let confirm = flags.switch("--confirm-original-store");
    let store = open_identity_store().await?;
    let backend = Backend::open_undecorated().await.map_err(db_fail)?;
    let bound = bind_blob_store(
        backend.retention.as_ref(),
        store.as_ref(),
        confirm,
        IdPort::next_uuid(&UuidV7Id),
    )
    .await;
    let _ = backend.finish().await;
    let id = bound.map_err(bind_fail)?;
    Ok(format!("bind store={id}"))
}

/// The read-only probe of the verdict every absence read gets: `ok` only when
/// the configured store's marker equals the ledger's binding.
async fn check(args: &[String]) -> Result<String, Fail> {
    Flags::parse(args, &[], &[])?;
    let store = open_identity_store().await?;
    let backend = Backend::open_undecorated().await.map_err(db_fail)?;
    // A ledger that cannot be read is not "unbound": telling the operator to
    // bind then would be wrong, so it is a failure of the read itself.
    let binding = backend.retention.blob_store_binding().await;
    let _ = backend.finish().await;
    let binding = binding
        .map_err(|_| Fail::new(15, "unavailable", "the ledger's binding could not be read"))?;
    let state = BoundBlobEraser::new(store, binding).state().await;
    let detail = match state {
        BindingState::Bound => return Ok("check state=bound".to_owned()),
        BindingState::Unbound => {
            "the ledger or the store has no binding; connect them with deletion-store bind"
        }
        BindingState::Mismatch => "the store is bound to another ledger",
        BindingState::Unreadable => "the identity of the store could not be read",
    };
    Err(Fail::new(STORE_REFUSED_EXIT, state.as_str(), detail))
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
    fn the_status_line_prints_the_exact_record_token_of_every_record_state() {
        for (record, token) in [
            (RecordState::Durable { sequence: 7 }, "durable:7"),
            (RecordState::NotInRecord, "not-in-record"),
            (RecordState::NotChecked, "unchecked"),
            (RecordState::NotReflected, "not-reflected"),
            (RecordState::NotAccepted, "not-accepted"),
        ] {
            let status = DeletionStatus {
                record,
                ..deletion_status(Vec::new())
            };
            let line = status_line(&status);
            assert!(
                line.contains(&format!(" record={token} copies=")),
                "{record:?}: {line}"
            );
        }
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

    fn progress(stage: DeletionStageWire, reasons: &[DeletionReasonWire]) -> DeletionProgressWire {
        DeletionProgressWire {
            material_id: Uuid::from_u128(2),
            stage,
            reasons: reasons.to_vec(),
            outside_copy: false,
            remote_original: false,
        }
    }

    #[test]
    fn every_stage_has_its_closed_code() {
        for (stage, code) in [
            (DeletionStageWire::Removing, "removing"),
            (DeletionStageWire::Remaining, "remaining"),
            (DeletionStageWire::Confirmed, "confirmed"),
        ] {
            let line = removal_line(Some(&progress(stage, &[])));
            assert_eq!(line, format!("deletion-removal: stage={code} reasons=none"));
        }
    }

    #[test]
    fn every_reason_has_its_closed_code() {
        for (reason, code) in [
            (DeletionReasonWire::TextsNotRemoved, "texts-not-removed"),
            (DeletionReasonWire::BlobsNotRemoved, "blobs-not-removed"),
            (DeletionReasonWire::TraceIncomplete, "trace-incomplete"),
            (DeletionReasonWire::RecordNotDurable, "record-not-durable"),
            (DeletionReasonWire::CopyRetained, "copy-retained"),
            (
                DeletionReasonWire::InventoryUnattested,
                "inventory-unattested",
            ),
        ] {
            assert_eq!(
                removal_line(Some(&progress(DeletionStageWire::Remaining, &[reason]))),
                format!("deletion-removal: stage=remaining reasons={code}")
            );
        }
    }

    #[test]
    fn reasons_are_comma_joined_in_the_fixed_wire_order_without_repeats() {
        let line = removal_line(Some(&progress(
            DeletionStageWire::Removing,
            &[
                DeletionReasonWire::InventoryUnattested,
                DeletionReasonWire::BlobsNotRemoved,
                DeletionReasonWire::TextsNotRemoved,
                DeletionReasonWire::BlobsNotRemoved,
                DeletionReasonWire::RecordNotDurable,
            ],
        )));
        assert_eq!(
            line,
            "deletion-removal: stage=removing reasons=texts-not-removed,blobs-not-removed,\
             record-not-durable,inventory-unattested"
        );
    }

    #[tokio::test]
    async fn a_pass_that_errs_or_overruns_is_not_a_stage_and_a_judgment_is_kept() {
        let limit = std::time::Duration::from_millis(50);
        let judged = progress(
            DeletionStageWire::Removing,
            &[DeletionReasonWire::TextsNotRemoved],
        );
        let kept = bounded_outcome(limit, async { Ok(judged.clone()) }).await;
        assert_eq!(kept, Some(judged));
        let failed = bounded_outcome(limit, async { Err(WorkbenchError::Unavailable) }).await;
        assert_eq!(failed, None, "a store error is not a stage");
        let denied = bounded_outcome(limit, async { Err(WorkbenchError::NotFound) }).await;
        assert_eq!(denied, None, "a gate refusal is not a stage");
        let hung = bounded_outcome(limit, std::future::pending()).await;
        assert_eq!(hung, None, "a pass over the limit is not a stage");
        assert_eq!(
            removal_line(failed.as_ref()),
            "deletion-removal: stage=unreadable"
        );
    }

    #[test]
    fn a_stage_that_could_not_be_read_is_unreadable_and_has_no_reasons() {
        assert_eq!(removal_line(None), "deletion-removal: stage=unreadable");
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
