//! `recovery-*` commands (13.18): the offline gate and replay over the
//! recovery record. Output contract: one `<command>: ok ...` line on stdout,
//! or one `<command>: FAIL <class>: <detail>` line on stderr, and a stable
//! exit code (see `ideapot_application::recovery_replay`). Nothing printed
//! here carries a credential: store details are redacted by the adapter and
//! database failures name only the class.

use std::path::Path;
use std::sync::Arc;

use ideapot_adapters::blob_backend::blob_identity_store_from_env;
use ideapot_adapters::determinism::{SystemClock, UuidV7Id};
use ideapot_adapters::recovery_s3::{RecoveryS3Config, S3RecoveryRecord};
use ideapot_application::ports::{RecoveryRecordError, RecoveryRecordPort};
use ideapot_application::recovery::{EffectKind, RecordHead, RecoveryEffect};
use ideapot_application::recovery_erasure::{pending_total, restore_apply, RestoredErasurePorts};
use ideapot_application::recovery_replay::{
    chain_from_files, count_unproven, gate, import_chain, segment_file_name, GateError,
    ImportError, ReplayError, ReplayPorts, VerifiedRecord,
};
use ideapot_application::recovery_resolve::{resolve_unproven, Resolution, ResolveError};
use ideapot_application::{BindingState, BlobEraserPort};

use crate::bytes::hex;
use crate::deletion::bound_eraser;
use crate::Backend;

pub(crate) struct Fail {
    pub(crate) code: i32,
    pub(crate) class: &'static str,
    pub(crate) detail: String,
}

impl Fail {
    pub(crate) fn new(code: i32, class: &'static str, detail: impl Into<String>) -> Self {
        Self {
            code,
            class,
            detail: detail.into(),
        }
    }

    pub(crate) fn usage(detail: impl Into<String>) -> Self {
        Self::new(2, "usage", detail)
    }
}

impl From<GateError> for Fail {
    fn from(error: GateError) -> Self {
        Self::new(error.exit_code(), error.class(), error.detail())
    }
}

impl From<ImportError> for Fail {
    fn from(error: ImportError) -> Self {
        Self::new(error.exit_code(), error.class(), error.detail())
    }
}

impl From<ReplayError> for Fail {
    fn from(error: ReplayError) -> Self {
        Self::new(error.exit_code(), error.class(), error.detail())
    }
}

impl From<ResolveError> for Fail {
    fn from(error: ResolveError) -> Self {
        Self::new(error.exit_code(), error.class(), error.detail())
    }
}

/// Runs one `recovery-*` command and returns its exit code.
pub async fn run(command: &str, args: &[String]) -> i32 {
    let outcome = match command {
        "recovery-init" => init(args).await,
        "recovery-check" => check(args).await,
        "recovery-apply" => apply(args).await,
        "recovery-resolve" => resolve(args).await,
        "recovery-export" => export(args).await,
        "recovery-import" => import(args).await,
        _ => Err(Fail::usage("unknown recovery command")),
    };
    match outcome {
        Ok(line) => {
            println!("{command}: ok {line}");
            0
        }
        Err(fail) => {
            eprintln!("{command}: FAIL {}: {}", fail.class, fail.detail);
            fail.code
        }
    }
}

fn format_head(head: &RecordHead) -> String {
    format!("{}:{}", head.sequence, hex(&head.digest))
}

/// `<sequence>:<hex64>` of the newest segment that holds a deletion effect, or
/// `none`: the value to give `--expected-head` to require that effect.
fn format_deletion_head(head: Option<RecordHead>) -> String {
    head.map_or_else(|| "none".to_owned(), |head| format_head(&head))
}

pub(crate) fn parse_head(text: &str) -> Result<RecordHead, Fail> {
    let bad = || Fail::usage("--expected-head must be <sequence>:<64 hex digits>");
    let (sequence, digest) = text.split_once(':').ok_or_else(bad)?;
    let sequence = sequence.parse::<u64>().map_err(|_| bad())?;
    if digest.len() != 64 || !digest.is_ascii() {
        return Err(bad());
    }
    let mut bytes = [0u8; 32];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&digest[index * 2..index * 2 + 2], 16).map_err(|_| bad())?;
    }
    Ok(RecordHead {
        sequence,
        digest: bytes,
    })
}

/// Parsed flags: value flags and boolean flags, each at most once.
pub(crate) struct Flags {
    values: Vec<(&'static str, String)>,
    switches: Vec<&'static str>,
}

impl Flags {
    pub(crate) fn parse(
        args: &[String],
        value_flags: &[&'static str],
        switch_flags: &[&'static str],
    ) -> Result<Self, Fail> {
        let mut flags = Self {
            values: Vec::new(),
            switches: Vec::new(),
        };
        let mut iter = args.iter();
        while let Some(arg) = iter.next() {
            let arg = arg.as_str();
            if let Some(name) = switch_flags.iter().find(|name| **name == arg) {
                if flags.switches.contains(name) {
                    return Err(Fail::usage(format!("{name} given twice")));
                }
                flags.switches.push(*name);
            } else if let Some(name) = value_flags.iter().find(|name| **name == arg) {
                if flags.values.iter().any(|(n, _)| n == name) {
                    return Err(Fail::usage(format!("{name} given twice")));
                }
                let value = iter
                    .next()
                    .ok_or_else(|| Fail::usage(format!("{name} needs a value")))?;
                flags.values.push((*name, value.clone()));
            } else {
                return Err(Fail::usage("unknown argument"));
            }
        }
        Ok(flags)
    }

    pub(crate) fn value(&self, name: &str) -> Option<&str> {
        self.values
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v.as_str())
    }

    pub(crate) fn switch(&self, name: &str) -> bool {
        self.switches.contains(&name)
    }
}

fn open_record() -> Result<S3RecoveryRecord, Fail> {
    let config = RecoveryS3Config::from_env()
        .map_err(|detail| Fail::new(10, "not-configured", detail))?
        .ok_or_else(|| Fail::from(GateError::NotConfigured))?;
    S3RecoveryRecord::connect(config).map_err(|detail| Fail::new(10, "not-configured", detail))
}

fn store_fail(error: RecoveryRecordError) -> Fail {
    match error {
        RecoveryRecordError::Unavailable(detail) => Fail::new(15, "unavailable", detail),
        RecoveryRecordError::Corrupt(detail) => Fail::new(12, "corrupt", detail),
        RecoveryRecordError::Rejected(detail) => Fail::new(11, "exists", detail),
    }
}

async fn init(args: &[String]) -> Result<String, Fail> {
    Flags::parse(args, &[], &[])?;
    let record = open_record()?;
    let installation = ideapot_application::IdPort::next_uuid(&UuidV7Id);
    let head = record.init(installation).await.map_err(store_fail)?;
    Ok(format!(
        "installation={installation} head={}",
        format_head(&head)
    ))
}

pub(crate) fn db_fail(error: impl std::fmt::Display) -> Fail {
    // The text of a connection error may carry the database URL; only the
    // class is reported.
    let _ = error;
    Fail::new(15, "unavailable", "the database could not be opened")
}

/// The blob store of the installation in its deleting role behind the ledger's
/// binding (8.30), tried only when the record holds a deletion effect. A store
/// that cannot be opened is `None`: no file original is then confirmed
/// removed; a store that is not the one the ledger is bound to is opened but
/// confirms no absence. The second value is the fixed hint a failure appends
/// when the store was needed and failed to open or is not the bound one
/// (empty otherwise); it carries no error text, key, path or endpoint.
async fn blob_eraser_for(
    backend: &Backend,
    effects: &[RecoveryEffect],
) -> (Option<Arc<dyn BlobEraserPort>>, &'static str) {
    if !effects
        .iter()
        .any(|effect| effect.kind == EffectKind::MaterialDeletionRequested)
    {
        return (None, "");
    }
    match blob_identity_store_from_env().await {
        Ok(store) => {
            let bound = bound_eraser(backend, store).await;
            let hint = if bound.state().await == BindingState::Bound {
                ""
            } else {
                BLOB_UNBOUND_HINT
            };
            let eraser: Arc<dyn BlobEraserPort> = Arc::new(bound);
            (Some(eraser), hint)
        }
        Err(_) => (None, BLOB_OPEN_HINT),
    }
}

const BLOB_OPEN_HINT: &str =
    " (the blob store could not be opened; check IDEAPOT_BLOB_BACKEND and its settings)";

const BLOB_UNBOUND_HINT: &str = " (the blob store is not the one this ledger is bound to: no removal is confirmed; check it with deletion-store check, or bind the original store with deletion-store bind --confirm-original-store)";

pub(crate) fn replay_ports<'a>(backend: &'a Backend, clock: &'a SystemClock) -> ReplayPorts<'a> {
    ReplayPorts {
        commit: backend.commit.as_ref(),
        ledger: backend.ledger_reader.as_ref(),
        approvals: backend.data_processing.as_ref(),
        ids: &UuidV7Id,
        clock,
    }
}

pub(crate) fn erasure_ports<'a>(
    backend: &'a Backend,
    replay: ReplayPorts<'a>,
    blobs: Option<&'a dyn BlobEraserPort>,
) -> RestoredErasurePorts<'a> {
    RestoredErasurePorts {
        replay,
        workbench: backend.workbench.as_ref(),
        sessions: backend.ai_session.as_ref(),
        text: backend.eraser.as_ref(),
        blobs,
    }
}

/// Counts pending effects through the UNDECORATED commit port (never written):
/// the effects a replay would still apply (an unproven deletion request
/// included) plus the restored deletion requests whose removal reading does
/// not confirm. The second count is the unproven deletion requests alone.
async fn pending_of(effects: &[RecoveryEffect]) -> Result<(usize, usize, &'static str), Fail> {
    let backend = Backend::open_undecorated().await.map_err(db_fail)?;
    let (blob_store, blob_hint) = blob_eraser_for(&backend, effects).await;
    let clock = SystemClock::default();
    let ports = replay_ports(&backend, &clock);
    let erasure = erasure_ports(&backend, ports, blob_store.as_deref());
    let counted = match pending_total(ports, erasure, effects).await {
        Ok(pending) => count_unproven(ports, effects)
            .await
            .map(|unproven| (pending, unproven)),
        Err(error) => Err(error),
    };
    let _ = backend.finish().await;
    counted
        .map(|(pending, unproven)| (pending, unproven, blob_hint))
        .map_err(|error| match error {
            ReplayError::Database(_) => {
                Fail::new(15, "unavailable", "the database could not be read")
            }
            other => other.into(),
        })
}

async fn check(args: &[String]) -> Result<String, Fail> {
    let flags = Flags::parse(
        args,
        &["--expected-head"],
        &["--with-db", "--require-applied"],
    )?;
    let with_db = flags.switch("--with-db");
    let require_applied = flags.switch("--require-applied");
    if require_applied && !with_db {
        return Err(Fail::new(
            16,
            "unapplied",
            "--require-applied needs --with-db to prove the effects are applied",
        ));
    }
    let expected = flags.value("--expected-head").map(parse_head).transpose()?;
    let record = open_record()?;
    let verified = gate(&record, expected.as_ref()).await?;
    let (pending, unproven) = if with_db {
        let (pending, unproven, blob_hint) = pending_of(&verified.effects()).await?;
        if require_applied && pending > 0 {
            let unproven_hint = if unproven > 0 {
                format!("; {unproven} deletion request(s) are unproven (settle them with recovery-resolve)")
            } else {
                String::new()
            };
            return Err(Fail::new(
                16,
                "unapplied",
                format!(
                    "{pending} effect(s) are not applied in the database{unproven_hint}{blob_hint}"
                ),
            ));
        }
        (pending.to_string(), unproven.to_string())
    } else {
        ("na".to_owned(), "na".to_owned())
    };
    Ok(format!(
        "head={} segments={} effects={} pending={pending} unproven={unproven} deletions={} deletion_head={}",
        format_head(&verified.head),
        verified.segments.len(),
        verified.effect_count(),
        verified.deletion_positions().len(),
        format_deletion_head(verified.deletion_head()),
    ))
}

async fn apply(args: &[String]) -> Result<String, Fail> {
    let flags = Flags::parse(args, &["--expected-head"], &[])?;
    let expected = parse_head(
        flags
            .value("--expected-head")
            .ok_or_else(|| Fail::usage("--expected-head <sequence>:<hex64> is required"))?,
    )?;
    let record = open_record()?;
    let verified = gate(&record, Some(&expected)).await?;
    let effects = verified.effects();
    // Replay writes through the undecorated commit port: replayed events are
    // consequences of effects the record already holds.
    let backend = Backend::open_undecorated().await.map_err(db_fail)?;
    let (blob_store, blob_hint) = blob_eraser_for(&backend, &effects).await;
    let clock = SystemClock::default();
    let ports = replay_ports(&backend, &clock);
    let erasure = erasure_ports(&backend, ports, blob_store.as_deref());
    let outcome = restore_apply(ports, erasure, &effects).await;
    let _ = backend.finish().await;
    let applied = outcome.map_err(|error| {
        let names_unproven = matches!(error, ReplayError::Unproven(_));
        let mut fail = Fail::from(error);
        if names_unproven {
            fail.detail
                .push_str(" (settle them with recovery-resolve against the live database)");
        }
        fail.detail.push_str(blob_hint);
        fail
    })?;
    Ok(format!(
        "head={} applied={} skipped={} noop={} deletions={} erased={} deletion_head={}",
        format_head(&verified.head),
        applied.report.applied,
        applied.report.skipped,
        applied.report.noop,
        verified.deletion_positions().len(),
        applied.erased,
        format_deletion_head(verified.deletion_head()),
    ))
}

/// `recovery-resolve [--writers-stopped]`: settles the deletion requests the
/// record holds without an outcome against the LIVE database (the record from
/// the environment, the undecorated backend, read only on the database side):
/// a request whose event is in the ledger gets `RequestAccepted`; one that is
/// absent gets `RequestRejected` only when the operator states with
/// `--writers-stopped` that no commit is in flight. A request left unresolved
/// is exit 16.
async fn resolve(args: &[String]) -> Result<String, Fail> {
    let flags = Flags::parse(args, &[], &["--writers-stopped"])?;
    let writers_stopped = flags.switch("--writers-stopped");
    let record = open_record()?;
    let verified = gate(&record, None).await?;
    let backend = Backend::open_undecorated().await.map_err(db_fail)?;
    let outcome = resolve_unproven(
        &record,
        backend.ledger_reader.as_ref(),
        &verified.effects(),
        writers_stopped,
    )
    .await;
    let _ = backend.finish().await;
    resolution_line(outcome?)
}

/// The ok line of a resolution, or exit 16 while a request is unresolved
/// (the counts are in the failure detail: the run's outcomes were written).
fn resolution_line(resolution: Resolution) -> Result<String, Fail> {
    if resolution.unresolved > 0 {
        return Err(Fail::new(
            16,
            "unapplied",
            format!(
                "accepted={} rejected={} unresolved={}: a request absent from the live ledger is settled as refused only with --writers-stopped (no commit may be in flight)",
                resolution.accepted, resolution.rejected, resolution.unresolved
            ),
        ));
    }
    Ok(format!(
        "accepted={} rejected={} unresolved={}",
        resolution.accepted, resolution.rejected, resolution.unresolved
    ))
}

fn io_fail(what: &str, error: std::io::Error) -> Fail {
    Fail::new(18, "import-rejected", format!("{what}: {}", error.kind()))
}

async fn export(args: &[String]) -> Result<String, Fail> {
    let flags = Flags::parse(args, &["--out"], &[])?;
    let out = Path::new(
        flags
            .value("--out")
            .ok_or_else(|| Fail::usage("--out <dir> is required"))?,
    );
    let record = open_record()?;
    let verified: VerifiedRecord = gate(&record, None).await?;
    tokio::fs::create_dir_all(out)
        .await
        .map_err(|e| Fail::usage(format!("output directory: {}", e.kind())))?;
    let mut entries = tokio::fs::read_dir(out)
        .await
        .map_err(|e| Fail::usage(format!("output directory: {}", e.kind())))?;
    if entries
        .next_entry()
        .await
        .map_err(|e| Fail::usage(format!("output directory: {}", e.kind())))?
        .is_some()
    {
        return Err(Fail::usage("the output directory must be empty"));
    }
    for segment in &verified.segments {
        tokio::fs::write(
            out.join(segment_file_name(segment.sequence)),
            segment.encode(),
        )
        .await
        .map_err(|e| Fail::usage(format!("writing a segment: {}", e.kind())))?;
    }
    Ok(format!(
        "head={} segments={}",
        format_head(&verified.head),
        verified.segments.len()
    ))
}

async fn import(args: &[String]) -> Result<String, Fail> {
    let flags = Flags::parse(args, &["--from"], &[])?;
    let from = Path::new(
        flags
            .value("--from")
            .ok_or_else(|| Fail::usage("--from <dir> is required"))?,
    );
    let mut files = Vec::new();
    let mut entries = tokio::fs::read_dir(from)
        .await
        .map_err(|e| io_fail("input directory", e))?;
    while let Some(entry) = entries
        .next_entry()
        .await
        .map_err(|e| io_fail("input directory", e))?
    {
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| Fail::new(18, "import-rejected", "a file name is not valid text"))?;
        let bytes = tokio::fs::read(entry.path())
            .await
            .map_err(|e| io_fail("reading a segment file", e))?;
        files.push((name, bytes));
    }
    let chain = chain_from_files(&files)?;
    let record = open_record()?;
    let head = import_chain(&record, &chain).await?;
    Ok(format!("head={}", format_head(&head)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_settled_resolution_prints_its_counts_and_succeeds() {
        let line = resolution_line(Resolution {
            accepted: 2,
            rejected: 1,
            unresolved: 0,
        });
        assert_eq!(
            line.map_err(|fail| fail.code),
            Ok("accepted=2 rejected=1 unresolved=0".to_owned())
        );
    }

    #[test]
    fn an_unresolved_request_is_exit_16_and_the_detail_names_the_counts_and_the_flag() {
        let fail = resolution_line(Resolution {
            accepted: 1,
            rejected: 0,
            unresolved: 3,
        })
        .expect_err("an unresolved request must not succeed");
        assert_eq!((fail.code, fail.class), (16, "unapplied"));
        assert!(fail.detail.contains("accepted=1 rejected=0 unresolved=3"));
        assert!(fail.detail.contains("--writers-stopped"));
    }
}
