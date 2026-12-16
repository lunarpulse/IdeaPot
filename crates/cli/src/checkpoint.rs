// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! `checkpoint prepare|sign|public-key|verify|publish`: signed stream
//! checkpoints kept outside the database (D57).
//!
//! Output contract: one `checkpoint <command>: ok ...` line on stdout, or one
//! `checkpoint <command>: FAIL <class>: <detail>` line on stderr with a stable
//! exit code. Only `prepare` touches a database; every other command runs with
//! no DB URL, server or Git credential. Details are fixed text: file contents,
//! remote output, key bytes and paths are never echoed.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use ideapot_adapters::{
    determinism::SystemClock,
    signing_key::{verify_stream_checkpoint, DeterministicSigningKey},
};
use ideapot_application::{
    checkpoint::{
        sign_checkpoint, CheckpointDay, CheckpointError, KeyId, LedgerMismatchReason,
        SignedStreamCheckpoint, StreamCheckpoint,
    },
    ports::{
        signing_key::{SigningKeyPort, VerifyingKeyBytes},
        ClockPort, LedgerVerificationReadPort, LedgerVerifyError, StreamCheckpointReadPort,
    },
};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

use crate::checkpoint_store::{create_only, sync_dir, Created, RemoteCopy, Slot, StoreConfig};

const USAGE: &str =
    "usage: checkpoint prepare --ledger-id UUID --day YYYY-MM-DD [--cutoff N] --out FILE | \
sign --input FILE --key-file PATH --out FILE | public-key --key-file PATH --out FILE | \
verify --input FILE --ledger-id UUID --trust-dir DIR | \
verify-ledger --input FILE --ledger-id UUID --trust-dir DIR [--previous FILE] | \
publish --input FILE --ledger-id UUID --trust-dir DIR --store-config FILE --record-dir DIR | \
prune --ledger-id UUID --store-config FILE --record-dir DIR [--as-of UTC] [--apply]";

struct Fail {
    code: i32,
    class: &'static str,
    detail: &'static str,
}

impl Fail {
    const fn usage(detail: &'static str) -> Self {
        Self {
            code: 2,
            class: "usage",
            detail,
        }
    }
    const fn invalid(detail: &'static str) -> Self {
        Self {
            code: 1,
            class: "invalid",
            detail,
        }
    }
    /// The remote copy could not be confirmed; nothing was recorded.
    const fn unverified(detail: &'static str) -> Self {
        Self {
            code: 3,
            class: "unverified",
            detail,
        }
    }
    /// Two different truths for one slot: an operational incident.
    const fn conflict(detail: &'static str) -> Self {
        Self {
            code: 4,
            class: "conflict",
            detail,
        }
    }
}

impl From<CheckpointError> for Fail {
    fn from(error: CheckpointError) -> Self {
        // Display text is fixed per variant and carries no file content.
        Self::invalid(match error {
            CheckpointError::Malformed => "file is malformed",
            CheckpointError::UnsupportedFormat => "format is not supported",
            CheckpointError::InvalidLedgerId
            | CheckpointError::InvalidDay
            | CheckpointError::InvalidCutoff
            | CheckpointError::InvalidStreamId
            | CheckpointError::InvalidVersion
            | CheckpointError::InvalidTail
            | CheckpointError::DuplicateStream
            | CheckpointError::StreamOrder
            | CheckpointError::InvalidKeyId
            | CheckpointError::InvalidSignature => "file content is invalid",
            CheckpointError::LedgerMismatch => "file belongs to a different ledger",
            CheckpointError::UntrustedKey => "signing key is not trusted",
            CheckpointError::SignatureRejected => "signature does not verify",
            CheckpointError::SigningFailed => "signing failed",
        })
    }
}

/// Runs one `checkpoint` command and returns its exit code.
pub async fn run(args: &[String]) -> i32 {
    let Some((command, rest)) = args.split_first() else {
        eprintln!("checkpoint: FAIL usage: {USAGE}");
        return 2;
    };
    if command == "verify-ledger" {
        return verify_ledger_command(rest).await;
    }
    let outcome = match command.as_str() {
        "prepare" => prepare(rest).await,
        "sign" => sign(rest).await,
        "public-key" => public_key(rest).await,
        "verify" => verify(rest).await,
        "publish" => publish(rest).await,
        "prune" => prune(rest).await,
        _ => Err(Fail::usage(USAGE)),
    };
    match outcome {
        Ok(line) => {
            println!("checkpoint {command}: ok {line}");
            0
        }
        Err(fail) => {
            eprintln!("checkpoint {command}: FAIL {}: {}", fail.class, fail.detail);
            fail.code
        }
    }
}

/// `--flag value` pairs only: unknown, repeated or valueless flags are usage errors.
fn flags(args: &[String], allowed: &[&str]) -> Result<BTreeMap<String, String>, Fail> {
    let mut found = BTreeMap::new();
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let name = flag
            .strip_prefix("--")
            .filter(|name| allowed.contains(name))
            .ok_or(Fail::usage("unknown or misplaced argument"))?;
        let value = iter
            .next()
            .ok_or(Fail::usage("flag is missing its value"))?;
        if found.insert(name.to_owned(), value.clone()).is_some() {
            return Err(Fail::usage("flag given twice"));
        }
    }
    Ok(found)
}

fn required<'a>(found: &'a BTreeMap<String, String>, name: &'static str) -> Result<&'a str, Fail> {
    found
        .get(name)
        .map(String::as_str)
        .ok_or(Fail::usage("a required flag is missing"))
}

/// Canonical lowercase hyphenated UUID, the only form the file format uses.
fn ledger_id(text: &str) -> Result<Uuid, Fail> {
    Uuid::parse_str(text)
        .ok()
        .filter(|id| id.hyphenated().to_string() == text)
        .ok_or(Fail::usage("ledger id is not a canonical UUID"))
}

async fn read_file(path: &str) -> Result<Vec<u8>, Fail> {
    tokio::fs::read(path)
        .await
        .map_err(|_| Fail::invalid("file could not be read"))
}

async fn write_output(path: &str, bytes: &[u8]) -> Result<Created, Fail> {
    match create_only(Path::new(path), bytes, 0o644).await {
        Ok(Created::New) => Ok(Created::New),
        Ok(Created::Existing) => match tokio::fs::read(path).await {
            Ok(existing) if existing == bytes => Ok(Created::Existing),
            _ => Err(Fail::conflict("output exists with different content")),
        },
        Err(_) => Err(Fail::invalid("output could not be written")),
    }
}

// ── prepare ───────────────────────────────────────────────────────────────────

async fn prepare(args: &[String]) -> Result<String, Fail> {
    let found = flags(args, &["ledger-id", "day", "cutoff", "out"])?;
    let ledger = ledger_id(required(&found, "ledger-id")?)?;
    let day = CheckpointDay::parse(required(&found, "day")?)?;
    let cutoff = found
        .get("cutoff")
        .map(|raw| raw.parse::<u64>())
        .transpose()
        .map_err(|_| Fail::usage("cutoff is not a non-negative integer"))?;
    let out = required(&found, "out")?;

    let read = read_tails(cutoff).await?;
    let checkpoint = StreamCheckpoint::new(ledger, day, read.position, read.tails)?;
    write_output(out, &checkpoint.encode()?).await?;
    Ok(format!(
        "cutoff={} streams={}",
        checkpoint.cutoff(),
        checkpoint.streams().len()
    ))
}

/// An existing, already migrated database opened for reading: never creates a
/// file, migrates or seeds. The backend named by `IDEAPOT_BACKEND` must be valid.
enum OpenLedger {
    Turso(ideapot_adapters::turso::TursoLedger),
    Postgres(
        ideapot_adapters::pg::ledger::PgLedgerReader,
        sqlx::postgres::PgPool,
    ),
}

impl OpenLedger {
    async fn open() -> Result<Self, Fail> {
        let backend = match std::env::var("IDEAPOT_BACKEND") {
            Ok(value) => Some(value),
            Err(std::env::VarError::NotPresent) => None,
            Err(std::env::VarError::NotUnicode(_)) => {
                return Err(Fail::usage("IDEAPOT_BACKEND must be postgres or turso"))
            }
        };
        match backend.as_deref() {
            Some("turso") => {
                let path = std::env::var("IDEAPOT_TURSO_DB_PATH")
                    .map_err(|_| Fail::usage("IDEAPOT_TURSO_DB_PATH is not set"))?;
                // A missing file gets its own message; the read-only open below
                // is what guarantees nothing is ever created.
                match tokio::fs::metadata(&path).await {
                    Ok(meta) if meta.is_file() => {}
                    _ => return Err(Fail::invalid("database file does not exist")),
                }
                let database = ideapot_adapters::turso::open_existing_database_read_only(&path)
                    .await
                    .map_err(|_| Fail::invalid("database could not be opened"))?;
                let commit = ideapot_adapters::turso::TursoCommit::new(database);
                Ok(Self::Turso(ideapot_adapters::turso::TursoLedger::new(
                    &commit,
                )))
            }
            None | Some("postgres") => {
                let pool = crate::database_pool()
                    .await
                    .map_err(|_| Fail::invalid("database could not be opened"))?;
                Ok(Self::Postgres(
                    ideapot_adapters::pg::ledger::PgLedgerReader::new(pool.clone()),
                    pool,
                ))
            }
            Some(_) => Err(Fail::usage("IDEAPOT_BACKEND must be postgres or turso")),
        }
    }

    async fn close(self) {
        if let Self::Postgres(_, pool) = self {
            pool.close().await;
        }
    }
}

async fn read_tails(
    cutoff: Option<u64>,
) -> Result<ideapot_application::ports::StreamCheckpointRead, Fail> {
    let ledger = OpenLedger::open().await?;
    let outcome = match &ledger {
        OpenLedger::Turso(reader) => reader.read_stream_tails(cutoff).await,
        OpenLedger::Postgres(reader, _) => reader.read_stream_tails(cutoff).await,
    };
    ledger.close().await;
    outcome.map_err(|error| match error {
        ideapot_application::ports::StreamCheckpointReadError::NotACommitBoundary => {
            Fail::invalid("cutoff is not a commit boundary")
        }
        ideapot_application::ports::StreamCheckpointReadError::Storage(_) => {
            Fail::invalid("ledger could not be read")
        }
    })
}

// ── keys ──────────────────────────────────────────────────────────────────────

/// The operator's offline key: a private regular file of exactly 32 raw seed
/// bytes. A link or a file readable by group or others is refused. The file
/// is read through the descriptor that was checked: its identity must equal
/// what `lstat` saw (no link was followed or swapped in) and its mode is taken
/// from that descriptor, not from a second lookup of the path.
async fn load_signing_key(path: &str) -> Result<DeterministicSigningKey, Fail> {
    let path = path.to_owned();
    let seed = tokio::task::spawn_blocking(move || read_private_seed(&path))
        .await
        .map_err(|_| refuse_copy())??;
    Ok(DeterministicSigningKey::from_seed(seed))
}

fn read_private_seed(path: &str) -> Result<[u8; 32], Fail> {
    use std::io::Read;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let named = std::fs::symlink_metadata(path).map_err(|_| refuse_copy())?;
    if !named.file_type().is_file() {
        return Err(refuse_copy());
    }
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .open(path)
        .map_err(|_| refuse_copy())?;
    let opened = file.metadata().map_err(|_| refuse_copy())?;
    if !opened.file_type().is_file()
        || opened.dev() != named.dev()
        || opened.ino() != named.ino()
        || opened.permissions().mode() & 0o077 != 0
    {
        return Err(refuse_copy());
    }
    let mut bytes = Vec::with_capacity(33);
    file.by_ref()
        .take(33)
        .read_to_end(&mut bytes)
        .map_err(|_| refuse_copy())?;
    bytes.try_into().map_err(|_| refuse_copy())
}

fn refuse_copy() -> Fail {
    Fail::invalid("key file is not a private 32-byte regular file")
}

async fn sign(args: &[String]) -> Result<String, Fail> {
    let found = flags(args, &["input", "key-file", "out"])?;
    let key = load_signing_key(required(&found, "key-file")?).await?;
    let unsigned = StreamCheckpoint::decode(&read_file(required(&found, "input")?).await?)?;
    let signed = sign_checkpoint(&key, unsigned).await?;
    write_output(required(&found, "out")?, &signed.encode()?).await?;
    Ok(format!(
        "day={} cutoff={} key_id={}",
        signed.checkpoint().day().as_str(),
        signed.checkpoint().cutoff(),
        signed.key_id().to_hex()
    ))
}

async fn public_key(args: &[String]) -> Result<String, Fail> {
    let found = flags(args, &["key-file", "out"])?;
    let key = load_signing_key(required(&found, "key-file")?).await?;
    let public = key
        .verifying_key()
        .await
        .map_err(|_| Fail::invalid("public key could not be derived"))?;
    write_output(required(&found, "out")?, &public.0).await?;
    Ok(format!("key_id={}", KeyId::of(&public).to_hex()))
}

// ── trust ─────────────────────────────────────────────────────────────────────

/// Keys the operator distributed out of band: `<key_id>.pub` (raw 32 bytes)
/// and an optional `<key_id>.window` with `from=YYYY-MM-DD` and `to=YYYY-MM-DD`
/// lines (`to` optional) limiting the days a key may sign.
struct Trust {
    keys: Vec<VerifyingKeyBytes>,
    windows: BTreeMap<String, (String, Option<String>)>,
}

impl Trust {
    async fn load(dir: &str) -> Result<Self, Fail> {
        let bad = || Fail::invalid("trust directory is not usable");
        let mut entries = tokio::fs::read_dir(dir).await.map_err(|_| bad())?;
        let mut keys = Vec::new();
        let mut windows = BTreeMap::new();
        while let Some(entry) = entries.next_entry().await.map_err(|_| bad())? {
            let path = entry.path();
            let (Some(stem), Some(ext)) = (
                path.file_stem().and_then(|s| s.to_str()).map(str::to_owned),
                path.extension().and_then(|e| e.to_str()).map(str::to_owned),
            ) else {
                continue;
            };
            match ext.as_str() {
                "pub" => {
                    let raw: [u8; 32] = tokio::fs::read(&path)
                        .await
                        .ok()
                        .and_then(|bytes| bytes.try_into().ok())
                        .ok_or_else(bad)?;
                    let key = VerifyingKeyBytes(raw);
                    // A key file filed under another key's id would let a
                    // renamed file stand in for a trusted one.
                    if KeyId::of(&key).to_hex() != stem {
                        return Err(bad());
                    }
                    keys.push(key);
                }
                "window" => {
                    let text = tokio::fs::read_to_string(&path).await.map_err(|_| bad())?;
                    windows.insert(stem, parse_window(&text).ok_or_else(bad)?);
                }
                _ => {}
            }
        }
        // A window belongs to a key that is installed under its own canonical
        // fingerprint, and a range that ends before it starts permits no day.
        let installed: std::collections::BTreeSet<String> =
            keys.iter().map(|key| KeyId::of(key).to_hex()).collect();
        for (stem, (from, to)) in &windows {
            if !installed.contains(stem) || to.as_deref().is_some_and(|to| to < from.as_str()) {
                return Err(bad());
            }
        }
        Ok(Self { keys, windows })
    }

    /// Decodes and verifies `bytes` against the trusted keys, the expected
    /// ledger and the signing key's day window.
    fn verify(&self, bytes: &[u8], ledger: Uuid) -> Result<SignedStreamCheckpoint, Fail> {
        self.check(bytes, ledger).map_err(Fail::from)
    }

    fn check(&self, bytes: &[u8], ledger: Uuid) -> Result<SignedStreamCheckpoint, Rejection> {
        let signed = SignedStreamCheckpoint::decode(bytes).map_err(Rejection::Content)?;
        verify_stream_checkpoint(&signed, ledger, &self.keys).map_err(Rejection::Trust)?;
        if let Some((from, to)) = self.windows.get(&signed.key_id().to_hex()) {
            let day = signed.checkpoint().day().as_str();
            if day < from.as_str() || to.as_deref().is_some_and(|to| day > to) {
                return Err(Rejection::InactiveKey);
            }
        }
        Ok(signed)
    }
}

/// Why a file failed authentication, kept apart from its display text so
/// callers classify by variant.
enum Rejection {
    /// Not a well-formed v1 file.
    Content(CheckpointError),
    /// Ledger binding, key trust or signature.
    Trust(CheckpointError),
    InactiveKey,
}

impl From<Rejection> for Fail {
    fn from(rejection: Rejection) -> Self {
        match rejection {
            Rejection::Content(error) | Rejection::Trust(error) => error.into(),
            Rejection::InactiveKey => Fail::invalid("signing key was not active on the file's day"),
        }
    }
}

impl Rejection {
    fn reason(&self) -> &'static str {
        match self {
            Self::Content(_) | Self::Trust(CheckpointError::LedgerMismatch) => "input",
            Self::Trust(_) | Self::InactiveKey => "signature",
        }
    }
}

fn parse_window(text: &str) -> Option<(String, Option<String>)> {
    let (mut from, mut to) = (None, None);
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let (key, value) = line.split_once('=')?;
        let day = CheckpointDay::parse(value.trim()).ok()?.as_str().to_owned();
        let slot = match key.trim() {
            "from" => &mut from,
            "to" => &mut to,
            _ => return None,
        };
        if slot.replace(day).is_some() {
            return None;
        }
    }
    Some((from?, to))
}

async fn verify(args: &[String]) -> Result<String, Fail> {
    let found = flags(args, &["input", "ledger-id", "trust-dir"])?;
    let ledger = ledger_id(required(&found, "ledger-id")?)?;
    let trust = Trust::load(required(&found, "trust-dir")?).await?;
    let signed = trust.verify(&read_file(required(&found, "input")?).await?, ledger)?;
    Ok(summary(&signed))
}

fn summary(signed: &SignedStreamCheckpoint) -> String {
    let s = ideapot_application::checkpoint::CheckpointSummary::of(signed);
    format!(
        "format={} day={} cutoff={} streams={} key_id={}",
        s.format,
        s.day.as_str(),
        s.cutoff,
        s.stream_count,
        s.key_id.to_hex()
    )
}

// ── verify-ledger ─────────────────────────────────────────────────────────────

/// A failed `verify-ledger`: the stable reason and, for a located mismatch,
/// the diagnostic stream and version. Nothing else reaches the output.
enum LedgerFail {
    Usage,
    Invalid {
        reason: &'static str,
        at: Option<ideapot_application::checkpoint::LedgerMismatchAt>,
    },
}

impl LedgerFail {
    const fn reason(reason: &'static str) -> Self {
        Self::Invalid { reason, at: None }
    }
}

async fn verify_ledger_command(args: &[String]) -> i32 {
    match verify_ledger(args).await {
        Ok(line) => {
            println!("checkpoint verify-ledger: ok {line}");
            0
        }
        Err(LedgerFail::Usage) => {
            eprintln!("checkpoint verify-ledger: FAIL usage: reason=usage");
            2
        }
        Err(LedgerFail::Invalid { reason, at }) => {
            let location = at.map_or_else(String::new, |at| {
                format!(
                    " stream={} version={}",
                    at.stream_id.hyphenated(),
                    at.version
                )
            });
            eprintln!("checkpoint verify-ledger: FAIL invalid: reason={reason}{location}");
            1
        }
    }
}

/// Authenticates every supplied file before the database is opened.
async fn verify_ledger(args: &[String]) -> Result<String, LedgerFail> {
    let found = flags(args, &["input", "ledger-id", "trust-dir", "previous"])
        .map_err(|_| LedgerFail::Usage)?;
    let required = |name| required(&found, name).map_err(|_| LedgerFail::Usage);
    let ledger = ledger_id(required("ledger-id")?).map_err(|_| LedgerFail::Usage)?;
    let (input, trust_dir) = (required("input")?, required("trust-dir")?);
    let input_error = |_| LedgerFail::reason("input");
    let trust = Trust::load(trust_dir).await.map_err(input_error)?;
    let authenticate = |bytes: Vec<u8>| {
        trust
            .check(&bytes, ledger)
            .map_err(|rejection| LedgerFail::reason(rejection.reason()))
    };
    let current = authenticate(read_file(input).await.map_err(input_error)?)?;
    let previous = match found.get("previous") {
        Some(path) => Some(authenticate(read_file(path).await.map_err(input_error)?)?),
        None => None,
    };
    if let Some(previous) = &previous {
        let (before, now) = (previous.checkpoint(), current.checkpoint());
        if before.day().as_str() >= now.day().as_str() || before.cutoff() > now.cutoff() {
            return Err(LedgerFail::reason("regression"));
        }
    }

    let ledger = OpenLedger::open().await.map_err(|fail| {
        if fail.code == 2 {
            LedgerFail::Usage
        } else {
            LedgerFail::reason("ledger")
        }
    })?;
    let outcome = match &ledger {
        OpenLedger::Turso(reader) => reader.verify_against_checkpoint(current.checkpoint()).await,
        OpenLedger::Postgres(reader, _) => {
            reader.verify_against_checkpoint(current.checkpoint()).await
        }
    };
    ledger.close().await;
    match outcome {
        Ok(verified) => Ok(format!(
            "signed_through={} observed_through={} unattested_after={} unattested_through={} previous={}",
            verified.signed_through,
            verified.observed_through,
            verified.signed_through,
            verified.observed_through,
            if previous.is_some() { "checked" } else { "not_supplied" },
        )),
        Err(LedgerVerifyError::Unreadable) => Err(LedgerFail::reason("ledger")),
        Err(LedgerVerifyError::Mismatch(mismatch)) => Err(LedgerFail::Invalid {
            reason: match mismatch.reason {
                LedgerMismatchReason::Payload => "payload",
                LedgerMismatchReason::Chain => "chain",
                LedgerMismatchReason::Missing => "missing",
                LedgerMismatchReason::Unexpected => "unexpected",
                LedgerMismatchReason::Tail => "tail",
                LedgerMismatchReason::Boundary => "boundary",
            },
            at: mismatch.at,
        }),
    }
}

// ── publish ───────────────────────────────────────────────────────────────────

/// The operator's record of one verified publication. It is trusted only as a
/// whole: `parse` refuses a record whose fields disagree with each other, the
/// ledger or the file name, and `describes` ties it to a checkpoint file.
struct Receipt {
    ledger: Uuid,
    day: CheckpointDay,
    cutoff: u64,
    key_id: KeyId,
    remote_oid: String,
    verified_at: i64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReceiptFile {
    ledger_id: String,
    day: String,
    cutoff: u64,
    key_id: String,
    #[serde(rename = "ref")]
    reference: String,
    remote_oid: String,
    verified_at_utc: String,
}

fn damaged() -> Fail {
    Fail::conflict("a publication record is damaged")
}

/// A Git commit id (SHA-1 or SHA-256) or the directory store's SHA-256.
fn is_object_id(text: &str) -> bool {
    matches!(text.len(), 40 | 64) && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

impl Receipt {
    fn slot(&self) -> Slot {
        Slot {
            ledger_id: self.ledger,
            day: self.day.as_str().to_owned(),
        }
    }

    fn verified_at_utc(&self) -> String {
        utc_from_unix(self.verified_at)
    }

    /// `file_day` is the day named by the record's file.
    fn parse(bytes: &[u8], ledger: Uuid, file_day: &str) -> Result<Self, Fail> {
        let file: ReceiptFile = serde_json::from_slice(bytes).map_err(|_| damaged())?;
        let receipt = Self {
            ledger: Uuid::parse_str(&file.ledger_id)
                .ok()
                .filter(|id| id.hyphenated().to_string() == file.ledger_id)
                .ok_or_else(damaged)?,
            day: CheckpointDay::parse(&file.day).map_err(|_| damaged())?,
            cutoff: file.cutoff,
            key_id: KeyId::parse(&file.key_id).map_err(|_| damaged())?,
            remote_oid: file.remote_oid,
            verified_at: unix_from_utc(&file.verified_at_utc).ok_or_else(damaged)?,
        };
        let day_start =
            unix_from_utc(&format!("{}T00:00:00Z", receipt.day.as_str())).ok_or_else(damaged)?;
        let consistent = receipt.ledger == ledger
            && receipt.day.as_str() == file_day
            && file.reference == receipt.slot().ref_name()
            && i64::try_from(receipt.cutoff).is_ok()
            && is_object_id(&receipt.remote_oid)
            && receipt.verified_at >= day_start;
        if consistent {
            Ok(receipt)
        } else {
            Err(damaged())
        }
    }

    /// Whether the record's ledger, day, cutoff and key are those of `signed`.
    fn describes(&self, signed: &SignedStreamCheckpoint) -> bool {
        let checkpoint = signed.checkpoint();
        self.ledger == checkpoint.ledger_id()
            && self.day == *checkpoint.day()
            && self.cutoff == checkpoint.cutoff()
            && self.key_id == signed.key_id()
    }

    fn encode(&self) -> Result<Vec<u8>, Fail> {
        let mut text = serde_json::to_vec(&ReceiptFile {
            ledger_id: self.ledger.hyphenated().to_string(),
            day: self.day.as_str().to_owned(),
            cutoff: self.cutoff,
            key_id: self.key_id.to_hex(),
            reference: self.slot().ref_name(),
            remote_oid: self.remote_oid.clone(),
            verified_at_utc: self.verified_at_utc(),
        })
        .map_err(|_| Fail::invalid("publication record could not be encoded"))?;
        text.push(b'\n');
        Ok(text)
    }

    fn report(&self) -> String {
        format!(
            "published {} remote_oid={} verified_at_utc={}",
            self.slot().ref_name(),
            self.remote_oid,
            self.verified_at_utc()
        )
    }
}

/// The record root is provisioned by the operator and must already exist;
/// only the per-ledger directory is created beneath it.
async fn record_root(path: &str) -> Result<PathBuf, Fail> {
    match tokio::fs::metadata(path).await {
        Ok(meta) if meta.is_dir() => Ok(PathBuf::from(path)),
        _ => Err(Fail::invalid("record directory is not provisioned")),
    }
}

/// Creates the per-ledger directory and syncs its entry into the root, so a
/// record written there is not lost to a crash that forgets the directory.
async fn ensure_ledger_dir(root: &Path, dir: &Path) -> Result<(), Fail> {
    let failed = || Fail::unverified("publication record could not be written");
    match tokio::fs::create_dir(dir).await {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(_) => return Err(failed()),
    }
    sync_dir(root).await.map_err(|_| failed())
}

fn confirm_copy(copy: &RemoteCopy, bytes: &[u8], trust: &Trust, ledger: Uuid) -> Result<(), Fail> {
    if copy.bytes != bytes {
        return Err(Fail::conflict("store holds a different file for this slot"));
    }
    // The fetched copy is verified on its own, not assumed from the local file.
    trust.verify(&copy.bytes, ledger)?;
    Ok(())
}

async fn publish(args: &[String]) -> Result<String, Fail> {
    let found = flags(
        args,
        &[
            "input",
            "ledger-id",
            "trust-dir",
            "store-config",
            "record-dir",
        ],
    )?;
    let ledger = ledger_id(required(&found, "ledger-id")?)?;
    let bytes = read_file(required(&found, "input")?).await?;
    let trust = Trust::load(required(&found, "trust-dir")?).await?;
    // Wrong slot, key or format is refused before anything leaves this machine.
    let signed = trust.verify(&bytes, ledger)?;

    let now = now_seconds();
    let today = utc_from_unix(now)[..10].to_owned();
    let day = signed.checkpoint().day().as_str().to_owned();
    if day > today {
        return Err(Fail::invalid("checkpoint day is in the future"));
    }

    let config_text = tokio::fs::read_to_string(required(&found, "store-config")?)
        .await
        .map_err(|_| Fail::invalid("store config could not be read"))?;
    let config = StoreConfig::parse(&config_text).map_err(Fail::invalid)?;
    if config.ledger_id != ledger {
        return Err(Fail::invalid("store config is for a different ledger"));
    }
    let store = config.open();
    let root = record_root(required(&found, "record-dir")?).await?;
    let ledger_dir = root.join(ledger.hyphenated().to_string());
    let record_path = ledger_dir.join(format!("{day}.json"));
    let slot = Slot {
        ledger_id: ledger,
        day: day.clone(),
    };

    let existing = match tokio::fs::read(&record_path).await {
        Ok(text) => {
            let recorded = Receipt::parse(&text, ledger, &day)?;
            if !recorded.describes(&signed) {
                return Err(Fail::conflict("publication record does not match the file"));
            }
            Some(recorded)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return Err(Fail::conflict("publication record could not be read")),
    };
    // Only today's slot is ever created. A past slot can be confirmed when it
    // already holds this exact file, so a missed day stays visible as missed;
    // a recorded slot is only re-read.
    if existing.is_none() && day == today {
        // A failed push is not an answer: the slot may exist from an earlier
        // attempt whose reply was lost, so the store is read back regardless.
        let _ = store.create_if_absent(&slot, &bytes).await;
    }
    let copy = store.read_back(&slot).await;

    if let Some(recorded) = existing {
        let copy = match copy {
            Ok(Some(copy)) => copy,
            // The store answered and the slot is not there: record and store disagree.
            Ok(None) => return Err(Fail::conflict("recorded slot is absent from the store")),
            Err(_) => return Err(Fail::unverified("store copy could not be confirmed")),
        };
        confirm_copy(&copy, &bytes, &trust, ledger)?;
        if copy.oid != recorded.remote_oid {
            return Err(Fail::conflict(
                "publication record does not match the store",
            ));
        }
        return Ok(format!("{} (already recorded)", recorded.report()));
    }
    let copy = match copy {
        Ok(Some(copy)) => copy,
        Ok(None) if day < today => {
            return Err(Fail::invalid(
                "a past day cannot be newly published; only a slot that already holds this exact file is reconciled",
            ))
        }
        Ok(None) | Err(_) => return Err(Fail::unverified("store copy could not be confirmed")),
    };
    confirm_copy(&copy, &bytes, &trust, ledger)?;

    let receipt = Receipt {
        ledger,
        day: signed.checkpoint().day().clone(),
        cutoff: signed.checkpoint().cutoff(),
        key_id: signed.key_id(),
        remote_oid: copy.oid.clone(),
        verified_at: now,
    };
    ensure_ledger_dir(&root, &ledger_dir).await?;
    let persisted = match create_only(&record_path, &receipt.encode()?, 0o600).await {
        Ok(Created::New) => receipt,
        // A concurrent publish recorded the slot first: its record is the one
        // that stands, and it is what is reported.
        Ok(Created::Existing) => {
            let stored = tokio::fs::read(&record_path)
                .await
                .map_err(|_| Fail::conflict("publication record could not be read"))?;
            let stored = Receipt::parse(&stored, ledger, &day)?;
            if !stored.describes(&signed) || stored.remote_oid != copy.oid {
                return Err(Fail::conflict(
                    "publication record does not match the store",
                ));
            }
            stored
        }
        Err(_) => return Err(Fail::unverified("publication record could not be written")),
    };
    Ok(persisted.report())
}

/// Slots are kept for 365 days from the first verified publication.
const RETENTION_SECONDS: i64 = 365 * 24 * 3_600;

/// Written next to a receipt once its slot was observed gone from the store.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpiryFile {
    #[serde(rename = "ref")]
    reference: String,
    remote_oid: String,
    verified_at_utc: String,
    expired_observed_at_utc: String,
}

/// An expiry observation counts only if it names this receipt's slot, commit
/// and verification time and was made after the retention had run out.
fn check_expiry(bytes: &[u8], receipt: &Receipt) -> Result<(), Fail> {
    let bad = || Fail::conflict("an expiry record is damaged");
    let file: ExpiryFile = serde_json::from_slice(bytes).map_err(|_| bad())?;
    let observed = unix_from_utc(&file.expired_observed_at_utc).ok_or_else(bad)?;
    let consistent = file.reference == receipt.slot().ref_name()
        && file.remote_oid == receipt.remote_oid
        && file.verified_at_utc == receipt.verified_at_utc()
        && observed >= receipt.verified_at + RETENTION_SECONDS;
    if consistent {
        Ok(())
    } else {
        Err(bad())
    }
}

/// How an expired slot's removal was observed by this run.
enum Expired {
    Removed,
    Absent,
}

/// Expiry of published slots. Dry-run unless `--apply`, which always uses the
/// real clock; `--as-of` places the clock for a dry-run rehearsal only. Only
/// slots whose receipt is at least 365 days old are touched, and only after
/// the whole receipt validates and a fresh read returns a checkpoint that the
/// receipt describes at the commit it names. Receipts, public keys and every
/// other ref stay; nothing is removed on a clock, record or store doubt.
async fn prune(args: &[String]) -> Result<String, Fail> {
    let apply = args.iter().any(|arg| arg == "--apply");
    let rest: Vec<String> = args
        .iter()
        .filter(|arg| *arg != "--apply")
        .cloned()
        .collect();
    let found = flags(&rest, &["ledger-id", "store-config", "record-dir", "as-of"])?;
    if apply && found.contains_key("as-of") {
        return Err(Fail::usage(
            "--as-of is for dry runs; --apply uses the clock",
        ));
    }
    let ledger = ledger_id(required(&found, "ledger-id")?)?;
    let now = match found.get("as-of") {
        Some(text) => unix_from_utc(text).ok_or(Fail::usage("as-of is not a UTC timestamp"))?,
        None => now_seconds(),
    };
    let config_text = tokio::fs::read_to_string(required(&found, "store-config")?)
        .await
        .map_err(|_| Fail::invalid("store config could not be read"))?;
    let config = StoreConfig::parse(&config_text).map_err(Fail::invalid)?;
    if config.ledger_id != ledger {
        return Err(Fail::invalid("store config is for a different ledger"));
    }
    let store = config.open();
    let root = record_root(required(&found, "record-dir")?).await?;
    let dir = root.join(ledger.hyphenated().to_string());

    // Every record is read first: one damaged record stops the run before any removal.
    let mut receipts: Vec<Receipt> = Vec::new();
    match tokio::fs::read_dir(&dir).await {
        Ok(mut entries) => {
            while let Some(entry) = entries.next_entry().await.map_err(|_| damaged())? {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.ends_with(".expired.json") {
                    continue;
                }
                let Some(day) = name.strip_suffix(".json").filter(|d| !d.starts_with('.')) else {
                    continue;
                };
                let bytes = tokio::fs::read(entry.path()).await.map_err(|_| damaged())?;
                receipts.push(Receipt::parse(&bytes, ledger, day)?);
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(damaged()),
    }
    receipts.sort_by(|a, b| a.day.as_str().cmp(b.day.as_str()));

    let mut keys: BTreeMap<String, i64> = BTreeMap::new();
    for receipt in &receipts {
        let last = keys
            .entry(receipt.key_id.to_hex())
            .or_insert(receipt.verified_at);
        *last = (*last).max(receipt.verified_at);
    }
    let mut lines = Vec::new();
    let (mut expired, mut removed, mut absent, mut already) = (0usize, 0usize, 0usize, 0usize);
    let (mut unconfirmed, mut mismatched) = (0usize, 0usize);
    for receipt in &receipts {
        if now < receipt.verified_at + RETENTION_SECONDS {
            continue;
        }
        expired += 1;
        lines.push(format!(
            "expired {} verified_at_utc={}",
            receipt.slot().ref_name(),
            receipt.verified_at_utc()
        ));
        if !apply {
            continue;
        }
        let marker = dir.join(format!("{}.expired.json", receipt.day.as_str()));
        match tokio::fs::read(&marker).await {
            Ok(done) => {
                check_expiry(&done, receipt)?;
                already += 1;
                continue;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(Fail::conflict("an expiry record could not be read")),
        }
        let slot = receipt.slot();
        let outcome = match store.read_back(&slot).await {
            Err(_) => {
                unconfirmed += 1;
                continue;
            }
            Ok(None) => Expired::Absent,
            Ok(Some(copy)) => {
                let describes = SignedStreamCheckpoint::decode(&copy.bytes)
                    .is_ok_and(|signed| receipt.describes(&signed));
                if copy.oid != receipt.remote_oid || !describes {
                    mismatched += 1;
                    continue;
                }
                let gone = store.remove(&slot, &copy.oid).await.is_ok()
                    && matches!(store.read_back(&slot).await, Ok(None));
                if !gone {
                    unconfirmed += 1;
                    continue;
                }
                Expired::Removed
            }
        };
        let observed = ExpiryFile {
            reference: slot.ref_name(),
            remote_oid: receipt.remote_oid.clone(),
            verified_at_utc: receipt.verified_at_utc(),
            expired_observed_at_utc: utc_from_unix(now),
        };
        let mut text = serde_json::to_vec(&observed)
            .map_err(|_| Fail::invalid("expiry record could not be encoded"))?;
        text.push(b'\n');
        match create_only(&marker, &text, 0o600).await {
            Ok(Created::New) => match outcome {
                Expired::Removed => removed += 1,
                Expired::Absent => absent += 1,
            },
            // Another run recorded it first; its observation stands.
            Ok(Created::Existing) => {
                let stored = tokio::fs::read(&marker)
                    .await
                    .map_err(|_| Fail::conflict("an expiry record could not be read"))?;
                check_expiry(&stored, receipt)?;
                already += 1;
            }
            Err(_) => unconfirmed += 1,
        }
    }
    if mismatched > 0 {
        return Err(Fail::conflict(
            "a store slot does not match its publication record",
        ));
    }
    if unconfirmed > 0 {
        return Err(Fail::unverified("a slot's removal could not be confirmed"));
    }
    // A key may be dropped from the trust directory only after its last file expires.
    for (key, last) in &keys {
        lines.push(format!(
            "key {key} keep-until {}",
            utc_from_unix(last + RETENTION_SECONDS)
        ));
    }
    let mode = if apply { "apply" } else { "dry-run" };
    let kept = receipts.len() - expired;
    let mut out = format!(
        "{mode} expired={expired} removed={removed} absent={absent} already={already} kept={kept}"
    );
    for line in lines {
        out.push('\n');
        out.push_str(&line);
    }
    Ok(out)
}

/// Seconds since the epoch. A debug build (the one the tests run) takes
/// `IDEAPOT_CHECKPOINT_TEST_NOW` to place the clock; a release build has no
/// such input.
fn now_seconds() -> i64 {
    clock_override().unwrap_or_else(|| SystemClock::default().now_millis() / 1000)
}

#[cfg(debug_assertions)]
fn clock_override() -> Option<i64> {
    std::env::var("IDEAPOT_CHECKPOINT_TEST_NOW")
        .ok()
        .and_then(|text| unix_from_utc(&text))
}

#[cfg(not(debug_assertions))]
fn clock_override() -> Option<i64> {
    None
}

fn utc_from_unix(seconds: i64) -> String {
    let (days, rest) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // Civil-from-days (proleptic Gregorian), shifted to a March-based year.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3_600,
        rest % 3_600 / 60,
        rest % 60
    )
}

/// Inverse of `utc_from_unix` for `YYYY-MM-DDTHH:MM:SSZ`.
fn unix_from_utc(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    let separators = [
        (4, b'-'),
        (7, b'-'),
        (10, b'T'),
        (13, b':'),
        (16, b':'),
        (19, b'Z'),
    ];
    let shape_ok = bytes.len() == 20
        && separators.iter().all(|(at, c)| bytes[*at] == *c)
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| separators.iter().any(|(at, _)| *at == i) || b.is_ascii_digit());
    if !shape_ok {
        return None;
    }
    let number = |range: core::ops::Range<usize>| text[range].parse::<i64>().ok();
    CheckpointDay::parse(&text[..10]).ok()?;
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hour * 3_600 + minute * 60 + second)
}

#[cfg(test)]
mod tests {
    use super::{unix_from_utc, utc_from_unix};

    #[test]
    fn unix_seconds_render_as_utc() {
        assert_eq!(utc_from_unix(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc_from_unix(1_700_000_000), "2023-11-14T22:13:20Z");
        assert_eq!(utc_from_unix(1_709_164_799), "2024-02-28T23:59:59Z");
        assert_eq!(utc_from_unix(1_709_164_800), "2024-02-29T00:00:00Z");
        assert_eq!(unix_from_utc("2023-11-14T22:13:20Z"), Some(1_700_000_000));
        assert_eq!(unix_from_utc("2024-02-29T00:00:00Z"), Some(1_709_164_800));
        assert_eq!(unix_from_utc("2024-02-30T00:00:00Z"), None);
        assert_eq!(unix_from_utc("2024-02-29 00:00:00Z"), None);
    }
}
