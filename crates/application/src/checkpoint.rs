// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Signed stream checkpoint, file format v1.
//!
//! A checkpoint lists, for one ledger and one commit boundary, the last stored
//! chain-end hash of every stream. It carries stream identifiers, versions and
//! chain-end hashes only: never event bodies, body digests, payloads, metadata,
//! titles, actors or content references. Verification proves that a trusted key
//! signed exactly this ledger id, day, position and stream list; it does not
//! compare against any database.

use crate::ports::signing_key::{SignatureBytes, SigningKeyPort, VerifyingKeyBytes};
use ideapot_kernel::{
    canonical::{CanonicalBytes, CanonicalEncode, CanonicalEncoder},
    hashchain::genesis_prev_hash,
    sha2::{Digest, Sha256},
    Uuid,
};
use serde::{Deserialize, Serialize};

/// Literal `format` value of the v1 file. A new version needs a new literal and decoder.
pub const CHECKPOINT_FORMAT_V1: &str = "ideapot.stream-checkpoint.v1";

/// Positions and versions come from `i64` database columns.
const MAX_DB_NUMBER: u64 = i64::MAX as u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckpointError {
    Malformed,
    UnsupportedFormat,
    InvalidLedgerId,
    InvalidDay,
    InvalidCutoff,
    InvalidStreamId,
    InvalidVersion,
    InvalidTail,
    DuplicateStream,
    StreamOrder,
    InvalidKeyId,
    InvalidSignature,
    LedgerMismatch,
    UntrustedKey,
    SignatureRejected,
    SigningFailed,
}

impl core::fmt::Display for CheckpointError {
    // Fixed text only: file contents are never echoed into diagnostics.
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Malformed => "checkpoint file is malformed",
            Self::UnsupportedFormat => "checkpoint format is not supported",
            Self::InvalidLedgerId => "checkpoint ledger id is invalid",
            Self::InvalidDay => "checkpoint day is invalid",
            Self::InvalidCutoff => "checkpoint cutoff is out of range",
            Self::InvalidStreamId => "checkpoint stream id is invalid",
            Self::InvalidVersion => "checkpoint stream version is out of range",
            Self::InvalidTail => "checkpoint stream tail is invalid",
            Self::DuplicateStream => "checkpoint lists a stream twice",
            Self::StreamOrder => "checkpoint streams are not in ascending order",
            Self::InvalidKeyId => "checkpoint key id is invalid",
            Self::InvalidSignature => "checkpoint signature encoding is invalid",
            Self::LedgerMismatch => "checkpoint belongs to a different ledger",
            Self::UntrustedKey => "checkpoint key is not trusted",
            Self::SignatureRejected => "checkpoint signature does not verify",
            Self::SigningFailed => "checkpoint could not be signed",
        })
    }
}

impl std::error::Error for CheckpointError {}

/// UTC publication slot, `YYYY-MM-DD`, a real calendar date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckpointDay(String);

impl CheckpointDay {
    pub fn parse(text: &str) -> Result<Self, CheckpointError> {
        let bytes = text.as_bytes();
        let shape_ok = bytes.len() == 10
            && bytes[4] == b'-'
            && bytes[7] == b'-'
            && bytes
                .iter()
                .enumerate()
                .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit());
        if !shape_ok {
            return Err(CheckpointError::InvalidDay);
        }
        let number = |range: core::ops::Range<usize>| -> Result<u32, CheckpointError> {
            text[range].parse().map_err(|_| CheckpointError::InvalidDay)
        };
        let year = number(0..4)?;
        let month = number(5..7)?;
        let day = number(8..10)?;
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let days_in_month = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => return Err(CheckpointError::InvalidDay),
        };
        if day == 0 || day > days_in_month {
            return Err(CheckpointError::InvalidDay);
        }
        Ok(Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Fingerprint of a raw Ed25519 public key: SHA-256 of the 32 key bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyId([u8; 32]);

impl KeyId {
    pub fn of(public_key: &VerifyingKeyBytes) -> Self {
        let digest = Sha256::digest(public_key.0);
        let mut out = [0u8; 32];
        out.copy_from_slice(&digest);
        Self(out)
    }

    pub fn parse(text: &str) -> Result<Self, CheckpointError> {
        from_hex::<32>(text)
            .map(Self)
            .ok_or(CheckpointError::InvalidKeyId)
    }

    pub fn to_hex(&self) -> String {
        to_hex(&self.0)
    }
}

/// Last stored row of one stream at the checkpoint boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamTail {
    pub stream_id: Uuid,
    pub version: u64,
    pub tail: [u8; 32],
}

/// Unsigned checkpoint. Streams are always ascending by raw UUID bytes, unique.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamCheckpoint {
    ledger_id: Uuid,
    day: CheckpointDay,
    cutoff: u64,
    streams: Vec<StreamTail>,
}

impl StreamCheckpoint {
    /// Normalizes input order, so callers may pass streams in any order.
    pub fn new(
        ledger_id: Uuid,
        day: CheckpointDay,
        cutoff: u64,
        mut streams: Vec<StreamTail>,
    ) -> Result<Self, CheckpointError> {
        streams.sort_by_key(|row| *row.stream_id.as_bytes());
        if streams
            .windows(2)
            .any(|pair| pair[0].stream_id == pair[1].stream_id)
        {
            return Err(CheckpointError::DuplicateStream);
        }
        Self::validated(ledger_id, day, cutoff, streams)
    }

    fn validated(
        ledger_id: Uuid,
        day: CheckpointDay,
        cutoff: u64,
        streams: Vec<StreamTail>,
    ) -> Result<Self, CheckpointError> {
        if cutoff > MAX_DB_NUMBER {
            return Err(CheckpointError::InvalidCutoff);
        }
        if streams
            .iter()
            .any(|row| row.version == 0 || row.version > MAX_DB_NUMBER)
        {
            return Err(CheckpointError::InvalidVersion);
        }
        Ok(Self {
            ledger_id,
            day,
            cutoff,
            streams,
        })
    }

    pub fn ledger_id(&self) -> Uuid {
        self.ledger_id
    }

    pub fn day(&self) -> &CheckpointDay {
        &self.day
    }

    pub fn cutoff(&self) -> u64 {
        self.cutoff
    }

    pub fn streams(&self) -> &[StreamTail] {
        &self.streams
    }

    /// Bytes the signature covers: every field except `signature`, in the frozen
    /// canonical encoding, independent of JSON layout.
    pub fn signing_bytes(&self, key_id: &KeyId) -> CanonicalBytes {
        let rows: Vec<TailRow<'_>> = self.streams.iter().map(TailRow).collect();
        let mut enc = CanonicalEncoder::new();
        enc.begin_map();
        enc.field("format", CHECKPOINT_FORMAT_V1);
        enc.field("ledger_id", &self.ledger_id.hyphenated().to_string());
        enc.field("day", self.day.as_str());
        enc.field("cutoff", &self.cutoff);
        enc.field("streams", &rows);
        enc.field("key_id", &key_id.to_hex());
        enc.finish_map();
        enc.finish()
    }

    /// Unsigned file bytes: compact JSON plus LF.
    pub fn encode(&self) -> Result<Vec<u8>, CheckpointError> {
        let rows = self.rows();
        finish_line(&UnsignedOut {
            format: CHECKPOINT_FORMAT_V1,
            ledger_id: self.ledger_id.hyphenated().to_string(),
            day: self.day.as_str(),
            cutoff: self.cutoff,
            streams: &rows,
        })
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, CheckpointError> {
        check_format(bytes)?;
        let wire: UnsignedIn =
            serde_json::from_slice(bytes).map_err(|_| CheckpointError::Malformed)?;
        Self::from_wire(
            &wire.format,
            &wire.ledger_id,
            &wire.day,
            wire.cutoff,
            &wire.streams,
        )
    }

    fn rows(&self) -> Vec<RowOut> {
        self.streams
            .iter()
            .map(|row| RowOut {
                id: row.stream_id.hyphenated().to_string(),
                version: row.version,
                tail: to_hex(&row.tail),
            })
            .collect()
    }

    fn from_wire(
        format: &str,
        ledger_id: &str,
        day: &str,
        cutoff: u64,
        rows: &[RowIn],
    ) -> Result<Self, CheckpointError> {
        if format != CHECKPOINT_FORMAT_V1 {
            return Err(CheckpointError::UnsupportedFormat);
        }
        let ledger_id = parse_uuid(ledger_id).ok_or(CheckpointError::InvalidLedgerId)?;
        let day = CheckpointDay::parse(day)?;
        let mut streams = Vec::with_capacity(rows.len());
        for row in rows {
            let stream_id = parse_uuid(&row.id).ok_or(CheckpointError::InvalidStreamId)?;
            let tail = from_hex::<32>(&row.tail).ok_or(CheckpointError::InvalidTail)?;
            streams.push(StreamTail {
                stream_id,
                version: row.version,
                tail,
            });
        }
        for pair in streams.windows(2) {
            let (left, right) = (pair[0].stream_id.as_bytes(), pair[1].stream_id.as_bytes());
            match left.cmp(right) {
                core::cmp::Ordering::Less => {}
                core::cmp::Ordering::Equal => return Err(CheckpointError::DuplicateStream),
                core::cmp::Ordering::Greater => return Err(CheckpointError::StreamOrder),
            }
        }
        Self::validated(ledger_id, day, cutoff, streams)
    }
}

/// Checkpoint plus the key fingerprint and signature the file carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedStreamCheckpoint {
    checkpoint: StreamCheckpoint,
    key_id: KeyId,
    signature: SignatureBytes,
}

impl SignedStreamCheckpoint {
    pub fn checkpoint(&self) -> &StreamCheckpoint {
        &self.checkpoint
    }

    pub fn key_id(&self) -> KeyId {
        self.key_id
    }

    pub fn signature(&self) -> SignatureBytes {
        self.signature
    }

    pub fn signing_bytes(&self) -> CanonicalBytes {
        self.checkpoint.signing_bytes(&self.key_id)
    }

    /// Signed file bytes: the unsigned fields in order, then `key_id`, `signature`.
    pub fn encode(&self) -> Result<Vec<u8>, CheckpointError> {
        let cp = &self.checkpoint;
        let rows = cp.rows();
        finish_line(&SignedOut {
            format: CHECKPOINT_FORMAT_V1,
            ledger_id: cp.ledger_id.hyphenated().to_string(),
            day: cp.day.as_str(),
            cutoff: cp.cutoff,
            streams: &rows,
            key_id: self.key_id.to_hex(),
            signature: to_hex(&self.signature.0),
        })
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, CheckpointError> {
        check_format(bytes)?;
        let wire: SignedIn =
            serde_json::from_slice(bytes).map_err(|_| CheckpointError::Malformed)?;
        let checkpoint = StreamCheckpoint::from_wire(
            &wire.format,
            &wire.ledger_id,
            &wire.day,
            wire.cutoff,
            &wire.streams,
        )?;
        let key_id = KeyId::parse(&wire.key_id)?;
        let signature = from_hex::<64>(&wire.signature)
            .map(SignatureBytes)
            .ok_or(CheckpointError::InvalidSignature)?;
        Ok(Self {
            checkpoint,
            key_id,
            signature,
        })
    }
}

/// What a successful verification states; deliberately no stream contents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckpointSummary {
    pub format: &'static str,
    pub day: CheckpointDay,
    pub cutoff: u64,
    pub stream_count: usize,
    pub key_id: KeyId,
}

impl CheckpointSummary {
    pub fn of(signed: &SignedStreamCheckpoint) -> Self {
        Self {
            format: CHECKPOINT_FORMAT_V1,
            day: signed.checkpoint.day.clone(),
            cutoff: signed.checkpoint.cutoff,
            stream_count: signed.checkpoint.streams.len(),
            key_id: signed.key_id,
        }
    }
}

/// Signs with the key behind `key`; the file records that key's fingerprint.
pub async fn sign_checkpoint(
    key: &dyn SigningKeyPort,
    checkpoint: StreamCheckpoint,
) -> Result<SignedStreamCheckpoint, CheckpointError> {
    let public_key = key
        .verifying_key()
        .await
        .map_err(|_| CheckpointError::SigningFailed)?;
    let key_id = KeyId::of(&public_key);
    let signature = key
        .sign(&checkpoint.signing_bytes(&key_id))
        .await
        .map_err(|_| CheckpointError::SigningFailed)?;
    Ok(SignedStreamCheckpoint {
        checkpoint,
        key_id,
        signature,
    })
}

/// Why a ledger snapshot disagrees with an authenticated checkpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedgerMismatchReason {
    /// Stored payload does not re-derive from its stored metadata.
    Payload,
    /// Version repeated, predecessor link or stored hash does not recompute.
    Chain,
    /// An expected version is absent: a gap, a shortened or absent stream, or
    /// a signed stream whose rows cross the cutoff too early.
    Missing,
    /// Prefix row the checkpoint does not account for.
    Unexpected,
    /// Locally consistent prefix whose chain end differs from the signed one.
    Tail,
    /// The cutoff is not a commit boundary of this snapshot.
    Boundary,
}

/// Stream and version of a located mismatch; the only identifiers a report carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LedgerMismatchAt {
    pub stream_id: Uuid,
    pub version: u64,
}

/// First detectable disagreement. Never carries hashes, payloads or row data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LedgerMismatch {
    pub reason: LedgerMismatchReason,
    /// Absent only for [`LedgerMismatchReason::Boundary`].
    pub at: Option<LedgerMismatchAt>,
}

impl LedgerMismatch {
    fn located(reason: LedgerMismatchReason, stream_id: Uuid, version: u64) -> Self {
        Self {
            reason,
            at: Some(LedgerMismatchAt { stream_id, version }),
        }
    }
}

/// Positions of a ledger snapshot that matched the checkpoint.
/// The range `(signed_through, observed_through]` is unattested.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LedgerVerified {
    pub signed_through: u64,
    pub observed_through: u64,
}

/// Facts of the one read snapshot the rows came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LedgerSnapshotFacts {
    /// Maximum global sequence, zero for an empty ledger.
    pub observed_through: u64,
    /// The cutoff is zero or the last event of a committed batch.
    pub cutoff_is_boundary: bool,
}

/// One stored row as an adapter decoded it; hash material only for comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LedgerRowFacts {
    pub global_seq: u64,
    pub stream_id: Uuid,
    pub version: u64,
    /// Canonical payload re-derives from the stored typed metadata.
    pub payload_valid: bool,
    /// Stored predecessor hash.
    pub prev_hash: [u8; 32],
    pub stored_hash: [u8; 32],
    /// `event_hash(prev_hash, as_written_header)` recomputed by the adapter.
    pub computed_hash: [u8; 32],
}

struct StreamWalk {
    id: Uuid,
    signed: Option<StreamTail>,
    expected: u64,
    tail: [u8; 32],
    prefix_rows: u64,
    suffix_failed: bool,
}

/// Ordered comparison of ledger rows with a signed checkpoint, shared by every
/// adapter so both backends report the same location.
///
/// Rows arrive ascending by raw stream UUID bytes, then ascending by global
/// sequence. A prefix disagreement (`seq <= cutoff`) ends the walk at once; a
/// suffix one is held back so that any prefix disagreement of a later stream
/// still wins. Suffix rows are checked for local integrity only.
pub struct LedgerRowComparison<'a> {
    checkpoint: &'a StreamCheckpoint,
    next_signed: usize,
    current: Option<StreamWalk>,
    suffix_failure: Option<LedgerMismatch>,
}

impl<'a> LedgerRowComparison<'a> {
    pub fn new(checkpoint: &'a StreamCheckpoint) -> Self {
        Self {
            checkpoint,
            next_signed: 0,
            current: None,
            suffix_failure: None,
        }
    }

    pub fn push(&mut self, row: &LedgerRowFacts) -> Result<(), LedgerMismatch> {
        if self.current.as_ref().map(|walk| walk.id) != Some(row.stream_id) {
            self.close_current()?;
            self.open(row.stream_id)?;
        }
        let cutoff = self.checkpoint.cutoff;
        let Some(walk) = self.current.as_mut() else {
            return Ok(());
        };
        if row.global_seq > cutoff {
            if let Some(signed) = walk.signed {
                if walk.prefix_rows < signed.version {
                    return Err(LedgerMismatch::located(
                        LedgerMismatchReason::Missing,
                        walk.id,
                        walk.prefix_rows + 1,
                    ));
                }
            }
            if !walk.suffix_failed {
                if let Err(failure) = walk.advance(row) {
                    walk.suffix_failed = true;
                    self.suffix_failure.get_or_insert(failure);
                }
            }
            return Ok(());
        }
        walk.advance(row)?;
        walk.prefix_rows += 1;
        match walk.signed {
            Some(signed) if row.version < signed.version => Ok(()),
            Some(signed) if row.version == signed.version => {
                if walk.tail == signed.tail {
                    Ok(())
                } else {
                    Err(LedgerMismatch::located(
                        LedgerMismatchReason::Tail,
                        walk.id,
                        row.version,
                    ))
                }
            }
            _ => Err(LedgerMismatch::located(
                LedgerMismatchReason::Unexpected,
                walk.id,
                row.version,
            )),
        }
    }

    /// Every signed stream absent from the rows is a mismatch even at end of
    /// input, and a cutoff above the observed maximum never verifies.
    pub fn finish(
        mut self,
        snapshot: LedgerSnapshotFacts,
    ) -> Result<LedgerVerified, LedgerMismatch> {
        self.close_current()?;
        if let Some(absent) = self.checkpoint.streams.get(self.next_signed) {
            return Err(LedgerMismatch::located(
                LedgerMismatchReason::Missing,
                absent.stream_id,
                1,
            ));
        }
        if let Some(failure) = self.suffix_failure {
            return Err(failure);
        }
        let cutoff = self.checkpoint.cutoff;
        if !snapshot.cutoff_is_boundary || snapshot.observed_through < cutoff {
            return Err(LedgerMismatch {
                reason: LedgerMismatchReason::Boundary,
                at: None,
            });
        }
        Ok(LedgerVerified {
            signed_through: cutoff,
            observed_through: snapshot.observed_through,
        })
    }

    fn open(&mut self, id: Uuid) -> Result<(), LedgerMismatch> {
        let streams = &self.checkpoint.streams;
        let next = streams.get(self.next_signed).copied();
        if let Some(absent) = next {
            if absent.stream_id.as_bytes() < id.as_bytes() {
                return Err(LedgerMismatch::located(
                    LedgerMismatchReason::Missing,
                    absent.stream_id,
                    1,
                ));
            }
        }
        let signed = next.filter(|row| row.stream_id == id);
        if signed.is_some() {
            self.next_signed += 1;
        }
        self.current = Some(StreamWalk {
            id,
            signed,
            expected: 1,
            tail: *genesis_prev_hash().as_bytes(),
            prefix_rows: 0,
            suffix_failed: false,
        });
        Ok(())
    }

    fn close_current(&mut self) -> Result<(), LedgerMismatch> {
        if let Some(walk) = self.current.take() {
            if let Some(signed) = walk.signed {
                if walk.prefix_rows < signed.version {
                    return Err(LedgerMismatch::located(
                        LedgerMismatchReason::Missing,
                        walk.id,
                        walk.prefix_rows + 1,
                    ));
                }
            }
        }
        Ok(())
    }
}

impl StreamWalk {
    /// Local integrity of the next row: gap before duplicate, then payload, then link.
    fn advance(&mut self, row: &LedgerRowFacts) -> Result<(), LedgerMismatch> {
        let fail = |reason, version| LedgerMismatch::located(reason, row.stream_id, version);
        if row.version > self.expected {
            return Err(fail(LedgerMismatchReason::Missing, self.expected));
        }
        if row.version < self.expected {
            return Err(fail(LedgerMismatchReason::Chain, row.version));
        }
        if !row.payload_valid {
            return Err(fail(LedgerMismatchReason::Payload, row.version));
        }
        if row.prev_hash != self.tail || row.stored_hash != row.computed_hash {
            return Err(fail(LedgerMismatchReason::Chain, row.version));
        }
        self.tail = row.computed_hash;
        self.expected += 1;
        Ok(())
    }
}

/// Compares `rows` (ordered as [`LedgerRowComparison`] requires) with `checkpoint`.
pub fn compare_ledger_rows<'r>(
    checkpoint: &StreamCheckpoint,
    rows: impl IntoIterator<Item = &'r LedgerRowFacts>,
    snapshot: LedgerSnapshotFacts,
) -> Result<LedgerVerified, LedgerMismatch> {
    let mut comparison = LedgerRowComparison::new(checkpoint);
    for row in rows {
        comparison.push(row)?;
    }
    comparison.finish(snapshot)
}

struct TailRow<'a>(&'a StreamTail);

impl CanonicalEncode for TailRow<'_> {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("id", &self.0.stream_id.hyphenated().to_string());
        enc.field("version", &self.0.version);
        enc.field("tail", &to_hex(&self.0.tail));
        enc.finish_map();
    }
}

#[derive(Serialize)]
struct RowOut {
    id: String,
    version: u64,
    tail: String,
}

#[derive(Serialize)]
struct UnsignedOut<'a> {
    format: &'a str,
    ledger_id: String,
    day: &'a str,
    cutoff: u64,
    streams: &'a [RowOut],
}

#[derive(Serialize)]
struct SignedOut<'a> {
    format: &'a str,
    ledger_id: String,
    day: &'a str,
    cutoff: u64,
    streams: &'a [RowOut],
    key_id: String,
    signature: String,
}

// Unknown and duplicate fields fail the decode, so nothing but the allowlist
// can ride along in a file that verifies. A row is an object only: serde's
// derived struct decoding would also take a positional array, a second
// spelling of the same list.
struct RowIn {
    id: String,
    version: u64,
    tail: String,
}

impl<'de> Deserialize<'de> for RowIn {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct RowVisitor;

        impl<'de> serde::de::Visitor<'de> for RowVisitor {
            type Value = RowIn;

            fn expecting(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                f.write_str("a stream row object")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<RowIn, A::Error> {
                use serde::de::Error;
                let (mut id, mut version, mut tail) = (None, None, None);
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "id" => {
                            if id.replace(map.next_value::<String>()?).is_some() {
                                return Err(A::Error::duplicate_field("id"));
                            }
                        }
                        "version" => {
                            if version.replace(map.next_value::<u64>()?).is_some() {
                                return Err(A::Error::duplicate_field("version"));
                            }
                        }
                        "tail" => {
                            if tail.replace(map.next_value::<String>()?).is_some() {
                                return Err(A::Error::duplicate_field("tail"));
                            }
                        }
                        _ => return Err(A::Error::custom("unknown stream row field")),
                    }
                }
                Ok(RowIn {
                    id: id.ok_or_else(|| A::Error::missing_field("id"))?,
                    version: version.ok_or_else(|| A::Error::missing_field("version"))?,
                    tail: tail.ok_or_else(|| A::Error::missing_field("tail"))?,
                })
            }
        }

        deserializer.deserialize_map(RowVisitor)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnsignedIn {
    format: String,
    ledger_id: String,
    day: String,
    cutoff: u64,
    streams: Vec<RowIn>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SignedIn {
    format: String,
    ledger_id: String,
    day: String,
    cutoff: u64,
    streams: Vec<RowIn>,
    key_id: String,
    signature: String,
}

#[derive(Deserialize)]
struct FormatProbe {
    format: String,
}

// A future format may add fields, so the version is judged before the strict decode.
fn check_format(bytes: &[u8]) -> Result<(), CheckpointError> {
    let probe: FormatProbe =
        serde_json::from_slice(bytes).map_err(|_| CheckpointError::Malformed)?;
    if probe.format == CHECKPOINT_FORMAT_V1 {
        Ok(())
    } else {
        Err(CheckpointError::UnsupportedFormat)
    }
}

fn finish_line<T: Serialize>(value: &T) -> Result<Vec<u8>, CheckpointError> {
    let mut out = serde_json::to_vec(value).map_err(|_| CheckpointError::Malformed)?;
    out.push(b'\n');
    Ok(out)
}

fn parse_uuid(text: &str) -> Option<Uuid> {
    let uuid = Uuid::parse_str(text).ok()?;
    (uuid.hyphenated().to_string() == text).then_some(uuid)
}

fn to_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from(DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    out
}

/// Lowercase hex of exactly `N` bytes.
fn from_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let raw = text.as_bytes();
    if raw.len() != N * 2 {
        return None;
    }
    let nibble = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    };
    let mut out = [0u8; N];
    for (slot, [high, low]) in out.iter_mut().zip(raw.as_chunks::<2>().0) {
        *slot = (nibble(*high)? << 4) | nibble(*low)?;
    }
    Some(out)
}
