//! Recovery record (13.18): the content-free, versioned schema of the
//! restriction effects kept outside the database, its canonical byte codec and
//! the continuity proof over a chain of segments.
//!
//! This module owns the effect schema (AD-3). The source modules keep owning
//! their events; [`effects_of`] is a pure projection from the recorded events
//! to effects and never grants anything.
//!
//! # What an effect copies, and why it discloses nothing
//!
//! Every effect carries only identifiers (uuids), the cause event's id, the
//! event header's `recorded_at` stamp and, for one kind, two short operator
//! labels. No `reason`, [`ContentRef`](crate::topic::ContentRef), title, body
//! or any text the person wrote is ever copied: the ids are the same ones that
//! restored data already contains, and the record only says "this restriction
//! was applied", never why or about what content.
//!
//! | Kind | Copied from | Fields |
//! |---|---|---|
//! | `ShareStopped` | `ShareStopped` | `share_id`, `topic_id`, `stopped_by` (actor) |
//! | `TopicMemberRemoved` | `TopicMemberRemoved` | `topic_id`, `member_id`; the actor is the event header's actor when it is a person (a human account id), else absent |
//! | `MaterialWithdrawn` | `MaterialWithdrawn` | `material_id`, `topic_id`, `withdrawn_by` (actor); `reason` is NOT copied |
//! | `MaterialAccessLost` | `MaterialAccessLost` | `material_id`, `topic_id`, `reported_by` (actor); `reason` is NOT copied |
//! | `MaterialDeletionRequested` | `MaterialDeletionRequested` | `material_id`, `topic_id`, `requested_by` (actor). It restricts every version of the material's original text, so no version is copied: the version stays in the event |
//! | `SharingAdminRevoked` | `SharingAdminRevoked` | `account` (revoked account), `revoked_by` (actor) |
//! | `DataProcessingApprovalRevoked` | `DataProcessingApprovalRevoked` | `topic_id`, `provider`, `purpose` (operator configuration labels, the approval's key, never user text), `revoked_by` (actor) |
//! | `DataProcessingApprovalReplaced` | `DataProcessingApprovalSet` | `topic_id`, `provider`, `purpose` (the approval's key), `approver_id` (actor); the model, criteria and flags are NOT copied. It says "the approval of this key was replaced": a replay revokes what is active for the key and never grants |
//! | `ConnectorScopeRevoked` | `ConnectorScopeRevoked` | `topic_id`, `grant_id`, `revoked_by` (actor); the connection name and the scope body and hash are NOT copied (they are not even in the revocation event). A `ConnectorScopeGranted` produces no effect: a grant is not a reduction, and a replay never grants |
//! | `ScopeReduced` | reserved: no event produces it | `topic_id`, `member_id`, actor (shape only) |
//! | `RequestAccepted` | not an event: the confirmed outcome of a deletion request's ledger commit | the cause event id of the request and its `recorded_at` only; no topic, material, actor or any other field. It says "this request's commit succeeded" and restricts nothing by itself |
//! | `RequestRejected` | not an event: the confirmed refusal of a deletion request's ledger commit | the same two fields. It says "this request's commit was refused and applied nothing" |
//!
//! Every effect also carries the cause event id (`header.event_id`), the cause
//! ledger position when the caller knows it (`None` from [`effects_of`], which
//! sees no positions) and the header's `recorded_at`.
//!
//! # Codec
//!
//! Hand written, canonical and versioned (`codec_version` 1): fixed field
//! order, big-endian integers, `u32` length-prefixed vectors and strings,
//! one-byte option tags (`0` none, `1` some, anything else is rejected), no
//! maps, no self-describing format. The digest is SHA-256 (the kernel's single
//! hashing entry point) over a domain separation tag followed by every byte of
//! the encoding except the trailing digest.
//!
//! Codec v1 was extended in place for `ConnectorScopeRevoked` (kind tag 9 and
//! the `grant_id` option after `account_id`), for `MaterialDeletionRequested`
//! (kind tag 10, no new field) and for the two commit outcomes of a deletion
//! request (`RequestAccepted` and `RequestRejected`, kind tags 11 and 12, no
//! new field). A reader of an earlier build rejects tags 10, 11 and 12 as an
//! unknown kind instead of skipping it. In-place extension is valid only
//! until a real installation's record exists; once one does, any further
//! addition needs a new codec version.

use crate::connector::ConnectorScopeEvent;
use crate::{DomainEvent, RecordedDomainEvent};
use ideapot_kernel::canonical::{sha256, CanonicalBytes};
use ideapot_kernel::hashchain::ActorKind;
use ideapot_kernel::Uuid;

/// The only codec version this build writes and reads.
pub const CODEC_VERSION: u32 = 1;

const MAGIC: &[u8; 4] = b"IPRR";
const DIGEST_TAG: &[u8] = b"ideapot.recovery-record.segment.v1\0";

/// Byte offset of the effect count in an encoded segment (effects follow it by 4).
const HEADER_LEN: usize = 4 + 4 + 16 + 8 + 32;

/// Kind of a restriction effect, with a stable numeric tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum EffectKind {
    ShareStopped = 1,
    TopicMemberRemoved = 2,
    MaterialWithdrawn = 3,
    MaterialAccessLost = 4,
    SharingAdminRevoked = 5,
    DataProcessingApprovalRevoked = 6,
    /// Reserved: nothing produces it yet, but it encodes and decodes.
    ScopeReduced = 7,
    /// A `DataProcessingApprovalSet` replaced (or first set) the approval of a
    /// key: an older dump would still hold the previous approval.
    DataProcessingApprovalReplaced = 8,
    /// A `ConnectorScopeRevoked` withdrew a connector scope grant: an older
    /// dump would still hold the grant active.
    ConnectorScopeRevoked = 9,
    /// A `MaterialDeletionRequested` stopped any use of a material's original
    /// text: an older dump would still hold the text readable.
    MaterialDeletionRequested = 10,
    /// The ledger commit of the deletion request this effect's cause names
    /// succeeded. Written AFTER the commit, never restricts by itself and is
    /// the only proof that a request the restored ledger lacks was accepted.
    RequestAccepted = 11,
    /// The ledger commit of the deletion request this effect's cause names was
    /// refused and applied nothing (a conflict, a missing target, a denial).
    RequestRejected = 12,
}

impl EffectKind {
    pub const fn tag(self) -> u8 {
        self as u8
    }

    /// Whether this kind records the outcome of a commit (a receipt) instead
    /// of a restriction.
    pub const fn is_outcome(self) -> bool {
        matches!(self, Self::RequestAccepted | Self::RequestRejected)
    }

    pub const fn from_tag(tag: u8) -> Option<Self> {
        Some(match tag {
            1 => Self::ShareStopped,
            2 => Self::TopicMemberRemoved,
            3 => Self::MaterialWithdrawn,
            4 => Self::MaterialAccessLost,
            5 => Self::SharingAdminRevoked,
            6 => Self::DataProcessingApprovalRevoked,
            7 => Self::ScopeReduced,
            8 => Self::DataProcessingApprovalReplaced,
            9 => Self::ConnectorScopeRevoked,
            10 => Self::MaterialDeletionRequested,
            11 => Self::RequestAccepted,
            12 => Self::RequestRejected,
            _ => return None,
        })
    }
}

/// One content-free restriction effect. See the module docs for what each kind
/// copies. Which optional fields are present is fixed by the kind; decoding
/// rejects any other shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryEffect {
    pub kind: EffectKind,
    pub topic_id: Option<Uuid>,
    pub share_id: Option<Uuid>,
    pub member_id: Option<Uuid>,
    pub material_id: Option<Uuid>,
    /// The account whose sharing administration was revoked.
    pub account_id: Option<Uuid>,
    /// The scope grant a [`EffectKind::ConnectorScopeRevoked`] withdrew.
    pub grant_id: Option<Uuid>,
    pub provider: Option<String>,
    pub purpose: Option<String>,
    /// The acting account named by the cause event.
    pub actor_id: Option<Uuid>,
    /// `header.event_id` of the cause event.
    pub cause_event_id: Uuid,
    /// Ledger position of the cause when the input carries it.
    pub cause_position: Option<u64>,
    /// `header.recorded_at` of the cause event.
    pub recorded_at: i64,
}

/// Which optional fields a kind requires (all others must be absent).
struct Shape {
    topic: bool,
    share: bool,
    member: bool,
    material: bool,
    account: bool,
    grant: bool,
    label: bool,
    actor: bool,
    /// The actor may be present for a kind that does not require it.
    actor_optional: bool,
}

const fn shape_of(kind: EffectKind) -> Shape {
    let none = Shape {
        topic: false,
        share: false,
        member: false,
        material: false,
        account: false,
        grant: false,
        label: false,
        actor: false,
        actor_optional: false,
    };
    match kind {
        EffectKind::ShareStopped => Shape {
            topic: true,
            share: true,
            actor: true,
            ..none
        },
        EffectKind::TopicMemberRemoved => Shape {
            topic: true,
            member: true,
            actor_optional: true,
            ..none
        },
        EffectKind::MaterialWithdrawn
        | EffectKind::MaterialAccessLost
        | EffectKind::MaterialDeletionRequested => Shape {
            topic: true,
            material: true,
            actor: true,
            ..none
        },
        EffectKind::SharingAdminRevoked => Shape {
            account: true,
            actor: true,
            ..none
        },
        EffectKind::DataProcessingApprovalRevoked => Shape {
            topic: true,
            label: true,
            actor: true,
            ..none
        },
        EffectKind::ScopeReduced => Shape {
            topic: true,
            member: true,
            actor: true,
            ..none
        },
        EffectKind::DataProcessingApprovalReplaced => Shape {
            topic: true,
            label: true,
            actor: true,
            ..none
        },
        EffectKind::ConnectorScopeRevoked => Shape {
            topic: true,
            grant: true,
            actor: true,
            ..none
        },
        EffectKind::RequestAccepted | EffectKind::RequestRejected => none,
    }
}

impl RecoveryEffect {
    fn shape_ok(&self) -> bool {
        let s = shape_of(self.kind);
        self.topic_id.is_some() == s.topic
            && self.share_id.is_some() == s.share
            && self.member_id.is_some() == s.member
            && self.material_id.is_some() == s.material
            && self.account_id.is_some() == s.account
            && self.grant_id.is_some() == s.grant
            && self.provider.is_some() == s.label
            && self.purpose.is_some() == s.label
            && (s.actor_optional || self.actor_id.is_some() == s.actor)
            // An outcome carries its cause id and stamp only; every other
            // kind may carry the cause's ledger position.
            && !(self.kind.is_outcome() && self.cause_position.is_some())
    }

    fn base(kind: EffectKind, event: &RecordedDomainEvent) -> Self {
        Self::bare(kind, event.header.event_id, event.header.recorded_at)
    }

    fn bare(kind: EffectKind, cause_event_id: Uuid, recorded_at: i64) -> Self {
        Self {
            kind,
            topic_id: None,
            share_id: None,
            member_id: None,
            material_id: None,
            account_id: None,
            grant_id: None,
            provider: None,
            purpose: None,
            actor_id: None,
            cause_event_id,
            cause_position: None,
            recorded_at,
        }
    }

    /// The receipt that the ledger commit of `intent` (a
    /// [`EffectKind::MaterialDeletionRequested`] effect) succeeded. It copies
    /// the cause event id and the stamp and nothing else.
    pub fn accepted_for(intent: &RecoveryEffect) -> Self {
        Self::bare(
            EffectKind::RequestAccepted,
            intent.cause_event_id,
            intent.recorded_at,
        )
    }

    /// The receipt that the ledger commit of `intent` was refused and applied
    /// nothing. It copies the cause event id and the stamp and nothing else.
    pub fn rejected_for(intent: &RecoveryEffect) -> Self {
        Self::bare(
            EffectKind::RequestRejected,
            intent.cause_event_id,
            intent.recorded_at,
        )
    }
}

/// Pure, deterministic projection of the restricting events among `events`,
/// in input order. Events that are not restrictions are ignored.
pub fn effects_of(events: &[RecordedDomainEvent]) -> Vec<RecoveryEffect> {
    events.iter().filter_map(effect_of).collect()
}

fn effect_of(recorded: &RecordedDomainEvent) -> Option<RecoveryEffect> {
    Some(match &recorded.event {
        DomainEvent::ShareStopped(e) => RecoveryEffect {
            topic_id: Some(e.topic_id),
            share_id: Some(e.share_id),
            actor_id: Some(e.stopped_by),
            ..RecoveryEffect::base(EffectKind::ShareStopped, recorded)
        },
        DomainEvent::TopicMemberRemoved(e) => RecoveryEffect {
            topic_id: Some(e.topic_id),
            member_id: Some(e.member_id),
            // The event names no actor; a person who removed the member is
            // kept from the header so a replay can attribute the removal.
            actor_id: person_actor(recorded),
            ..RecoveryEffect::base(EffectKind::TopicMemberRemoved, recorded)
        },
        DomainEvent::MaterialWithdrawn(e) => RecoveryEffect {
            topic_id: Some(e.topic_id),
            material_id: Some(e.material_id),
            actor_id: Some(e.withdrawn_by),
            ..RecoveryEffect::base(EffectKind::MaterialWithdrawn, recorded)
        },
        DomainEvent::MaterialDeletionRequested(e) => RecoveryEffect {
            topic_id: Some(e.topic_id),
            material_id: Some(e.material_id),
            actor_id: Some(e.requested_by),
            ..RecoveryEffect::base(EffectKind::MaterialDeletionRequested, recorded)
        },
        DomainEvent::MaterialAccessLost(e) => RecoveryEffect {
            topic_id: Some(e.topic_id),
            material_id: Some(e.material_id),
            actor_id: Some(e.reported_by),
            ..RecoveryEffect::base(EffectKind::MaterialAccessLost, recorded)
        },
        DomainEvent::SharingAdminRevoked(e) => RecoveryEffect {
            account_id: Some(e.account),
            actor_id: Some(e.revoked_by),
            ..RecoveryEffect::base(EffectKind::SharingAdminRevoked, recorded)
        },
        DomainEvent::DataProcessingApprovalRevoked(e) => RecoveryEffect {
            topic_id: Some(e.topic_id),
            provider: Some(e.provider.clone()),
            purpose: Some(e.purpose.clone()),
            actor_id: Some(e.revoked_by),
            ..RecoveryEffect::base(EffectKind::DataProcessingApprovalRevoked, recorded)
        },
        DomainEvent::DataProcessingApprovalSet(e) => RecoveryEffect {
            topic_id: Some(e.topic_id),
            provider: Some(e.provider.clone()),
            purpose: Some(e.purpose.clone()),
            actor_id: Some(e.approver_id),
            ..RecoveryEffect::base(EffectKind::DataProcessingApprovalReplaced, recorded)
        },
        DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeRevoked(e)) => {
            RecoveryEffect {
                topic_id: Some(e.topic_id),
                grant_id: Some(e.grant_id),
                actor_id: Some(e.revoked_by),
                ..RecoveryEffect::base(EffectKind::ConnectorScopeRevoked, recorded)
            }
        }
        _ => return None,
    })
}

/// The header actor when it is a person (a human account id).
fn person_actor(recorded: &RecordedDomainEvent) -> Option<Uuid> {
    let actor = &recorded.header.actor;
    (actor.kind == ActorKind::Human)
        .then(|| Uuid::parse_str(&actor.id).ok())
        .flatten()
}

/// Last sequence and digest of a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordHead {
    pub sequence: u64,
    pub digest: [u8; 32],
}

/// One immutable, chained segment of the recovery record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub codec_version: u32,
    pub installation_id: Uuid,
    pub sequence: u64,
    pub prev_digest: [u8; 32],
    pub effects: Vec<RecoveryEffect>,
    pub digest: [u8; 32],
}

/// Why a byte string is not a valid segment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    BadMagic,
    UnknownVersion(u32),
    UnknownKind(u8),
    /// An option tag other than 0 or 1.
    BadOptionTag(u8),
    /// The present/absent fields do not match the effect's kind.
    BadShape,
    BadUtf8,
    Truncated,
    Trailing,
    BadDigest,
}

/// Why a chain of segments is not proven continuous.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChainError {
    Empty,
    NotGenesis,
    InstallationChanged,
    SequenceGap {
        expected: u64,
        found: u64,
    },
    PrevDigestMismatch {
        sequence: u64,
    },
    BadDigest {
        sequence: u64,
    },
    UnknownVersion {
        sequence: u64,
    },
    /// The record is older than, or forked from, the head the caller expects.
    Stale {
        expected_sequence: u64,
        found_sequence: u64,
    },
}

impl Segment {
    /// The sequence-0 segment of an installation: no effects, zero previous digest.
    pub fn genesis(installation_id: Uuid) -> Self {
        Self::seal(installation_id, 0, [0u8; 32], Vec::new())
    }

    /// Builds a segment of the current codec version and computes its digest.
    pub fn seal(
        installation_id: Uuid,
        sequence: u64,
        prev_digest: [u8; 32],
        effects: Vec<RecoveryEffect>,
    ) -> Self {
        let mut segment = Self {
            codec_version: CODEC_VERSION,
            installation_id,
            sequence,
            prev_digest,
            effects,
            digest: [0u8; 32],
        };
        segment.digest = segment.compute_digest();
        segment
    }

    /// The segment that follows this one.
    pub fn next(&self, effects: Vec<RecoveryEffect>) -> Self {
        Self::seal(
            self.installation_id,
            self.sequence + 1,
            self.digest,
            effects,
        )
    }

    pub fn head(&self) -> RecordHead {
        RecordHead {
            sequence: self.sequence,
            digest: self.digest,
        }
    }

    /// Canonical bytes of everything but the digest.
    fn encode_body(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(HEADER_LEN + 4 + self.effects.len() * 128);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&self.codec_version.to_be_bytes());
        out.extend_from_slice(self.installation_id.as_bytes());
        out.extend_from_slice(&self.sequence.to_be_bytes());
        out.extend_from_slice(&self.prev_digest);
        out.extend_from_slice(&(self.effects.len() as u32).to_be_bytes());
        for effect in &self.effects {
            encode_effect(&mut out, effect);
        }
        out
    }

    fn compute_digest(&self) -> [u8; 32] {
        let body = self.encode_body();
        let mut preimage = Vec::with_capacity(DIGEST_TAG.len() + body.len());
        preimage.extend_from_slice(DIGEST_TAG);
        preimage.extend_from_slice(&body);
        *sha256(&CanonicalBytes::from_storage(preimage)).as_bytes()
    }

    /// True when the stored digest matches the content.
    pub fn digest_is_valid(&self) -> bool {
        self.digest == self.compute_digest()
    }

    /// Canonical encoding: the body followed by the digest.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = self.encode_body();
        out.extend_from_slice(&self.digest);
        out
    }

    /// Fails closed on anything but exactly one canonical, digest-valid segment
    /// of a known codec version.
    pub fn decode(bytes: &[u8]) -> Result<Self, DecodeError> {
        let mut r = Reader { bytes };
        if r.take(4)? != MAGIC {
            return Err(DecodeError::BadMagic);
        }
        let codec_version = r.u32()?;
        if codec_version != CODEC_VERSION {
            return Err(DecodeError::UnknownVersion(codec_version));
        }
        let installation_id = r.uuid()?;
        let sequence = r.u64()?;
        let prev_digest = r.array32()?;
        let count = r.u32()?;
        let mut effects = Vec::new();
        for _ in 0..count {
            effects.push(decode_effect(&mut r)?);
        }
        let digest = r.array32()?;
        if !r.bytes.is_empty() {
            return Err(DecodeError::Trailing);
        }
        let segment = Self {
            codec_version,
            installation_id,
            sequence,
            prev_digest,
            effects,
            digest,
        };
        if !segment.digest_is_valid() {
            return Err(DecodeError::BadDigest);
        }
        Ok(segment)
    }
}

fn put_opt_uuid(out: &mut Vec<u8>, v: &Option<Uuid>) {
    match v {
        None => out.push(0),
        Some(id) => {
            out.push(1);
            out.extend_from_slice(id.as_bytes());
        }
    }
}

fn put_opt_str(out: &mut Vec<u8>, v: &Option<String>) {
    match v {
        None => out.push(0),
        Some(s) => {
            out.push(1);
            out.extend_from_slice(&(s.len() as u32).to_be_bytes());
            out.extend_from_slice(s.as_bytes());
        }
    }
}

fn encode_effect(out: &mut Vec<u8>, e: &RecoveryEffect) {
    out.push(e.kind.tag());
    put_opt_uuid(out, &e.topic_id);
    put_opt_uuid(out, &e.share_id);
    put_opt_uuid(out, &e.member_id);
    put_opt_uuid(out, &e.material_id);
    put_opt_uuid(out, &e.account_id);
    put_opt_uuid(out, &e.grant_id);
    put_opt_str(out, &e.provider);
    put_opt_str(out, &e.purpose);
    put_opt_uuid(out, &e.actor_id);
    out.extend_from_slice(e.cause_event_id.as_bytes());
    match e.cause_position {
        None => out.push(0),
        Some(p) => {
            out.push(1);
            out.extend_from_slice(&p.to_be_bytes());
        }
    }
    out.extend_from_slice(&e.recorded_at.to_be_bytes());
}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], DecodeError> {
        if self.bytes.len() < n {
            return Err(DecodeError::Truncated);
        }
        let (head, rest) = self.bytes.split_at(n);
        self.bytes = rest;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], DecodeError> {
        let mut out = [0u8; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    fn array32(&mut self) -> Result<[u8; 32], DecodeError> {
        self.array::<32>()
    }

    fn u32(&mut self) -> Result<u32, DecodeError> {
        Ok(u32::from_be_bytes(self.array::<4>()?))
    }

    fn u64(&mut self) -> Result<u64, DecodeError> {
        Ok(u64::from_be_bytes(self.array::<8>()?))
    }

    fn i64(&mut self) -> Result<i64, DecodeError> {
        Ok(i64::from_be_bytes(self.array::<8>()?))
    }

    fn uuid(&mut self) -> Result<Uuid, DecodeError> {
        Ok(Uuid::from_bytes(self.array::<16>()?))
    }

    fn tag(&mut self) -> Result<bool, DecodeError> {
        match self.take(1)?[0] {
            0 => Ok(false),
            1 => Ok(true),
            other => Err(DecodeError::BadOptionTag(other)),
        }
    }

    fn opt_uuid(&mut self) -> Result<Option<Uuid>, DecodeError> {
        if self.tag()? {
            Ok(Some(self.uuid()?))
        } else {
            Ok(None)
        }
    }

    fn opt_str(&mut self) -> Result<Option<String>, DecodeError> {
        if !self.tag()? {
            return Ok(None);
        }
        let len = self.u32()? as usize;
        let raw = self.take(len)?;
        std::str::from_utf8(raw)
            .map(|s| Some(s.to_owned()))
            .map_err(|_| DecodeError::BadUtf8)
    }
}

fn decode_effect(r: &mut Reader<'_>) -> Result<RecoveryEffect, DecodeError> {
    let tag = r.take(1)?[0];
    let kind = EffectKind::from_tag(tag).ok_or(DecodeError::UnknownKind(tag))?;
    let topic_id = r.opt_uuid()?;
    let share_id = r.opt_uuid()?;
    let member_id = r.opt_uuid()?;
    let material_id = r.opt_uuid()?;
    let account_id = r.opt_uuid()?;
    let grant_id = r.opt_uuid()?;
    let provider = r.opt_str()?;
    let purpose = r.opt_str()?;
    let actor_id = r.opt_uuid()?;
    let cause_event_id = r.uuid()?;
    let cause_position = if r.tag()? { Some(r.u64()?) } else { None };
    let recorded_at = r.i64()?;
    let effect = RecoveryEffect {
        kind,
        topic_id,
        share_id,
        member_id,
        material_id,
        account_id,
        grant_id,
        provider,
        purpose,
        actor_id,
        cause_event_id,
        cause_position,
        recorded_at,
    };
    if !effect.shape_ok() {
        return Err(DecodeError::BadShape);
    }
    Ok(effect)
}

/// Proves the segments are one unbroken chain from a genesis segment and
/// returns its head. Checks, per segment in order: known codec version, valid
/// digest, then (after the first) same installation, `+1` sequence and the
/// previous segment's digest as `prev_digest`.
pub fn verify_chain(segments: &[Segment]) -> Result<RecordHead, ChainError> {
    let mut prev: Option<&Segment> = None;
    for segment in segments {
        if segment.codec_version != CODEC_VERSION {
            return Err(ChainError::UnknownVersion {
                sequence: segment.sequence,
            });
        }
        if !segment.digest_is_valid() {
            return Err(ChainError::BadDigest {
                sequence: segment.sequence,
            });
        }
        match prev {
            None => {
                if segment.sequence != 0
                    || segment.prev_digest != [0u8; 32]
                    || !segment.effects.is_empty()
                {
                    return Err(ChainError::NotGenesis);
                }
            }
            Some(p) => {
                if segment.installation_id != p.installation_id {
                    return Err(ChainError::InstallationChanged);
                }
                let expected = p.sequence.wrapping_add(1);
                if segment.sequence != expected || p.sequence == u64::MAX {
                    return Err(ChainError::SequenceGap {
                        expected,
                        found: segment.sequence,
                    });
                }
                if segment.prev_digest != p.digest {
                    return Err(ChainError::PrevDigestMismatch {
                        sequence: segment.sequence,
                    });
                }
            }
        }
        prev = Some(segment);
    }
    prev.map(Segment::head).ok_or(ChainError::Empty)
}

/// A head with a lower sequence, or the same sequence with another digest, is
/// stale or forked relative to `expected_min`.
pub fn verify_head_not_older(
    chain_head: &RecordHead,
    expected_min: &RecordHead,
) -> Result<(), ChainError> {
    let stale = chain_head.sequence < expected_min.sequence
        || (chain_head.sequence == expected_min.sequence
            && chain_head.digest != expected_min.digest);
    if stale {
        Err(ChainError::Stale {
            expected_sequence: expected_min.sequence,
            found_sequence: chain_head.sequence,
        })
    } else {
        Ok(())
    }
}

/// [`verify_chain`], then requires the chain to contain `expected_min` at its
/// sequence (a chain that reaches that sequence with another digest, or stops
/// before it, is stale or forked). Returns the verified head.
pub fn verify_chain_not_older(
    segments: &[Segment],
    expected_min: &RecordHead,
) -> Result<RecordHead, ChainError> {
    let head = verify_chain(segments)?;
    verify_head_not_older(&head, expected_min)?;
    let contains = segments
        .iter()
        .any(|s| s.sequence == expected_min.sequence && s.digest == expected_min.digest);
    if contains {
        Ok(head)
    } else {
        Err(ChainError::Stale {
            expected_sequence: expected_min.sequence,
            found_sequence: head.sequence,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connector::{ConnectorScopeGranted, ConnectorScopeRevoked};
    use crate::data_processing::{DataProcessingApprovalRevoked, DataProcessingApprovalSet};
    use crate::sharing::ShareStopped;
    use crate::sharing_policy::SharingAdminRevoked;
    use crate::source::{ConnectorKind, MaterialAccessLost, MaterialWithdrawn};
    use crate::topic::{ContentRef, TopicMemberAdmitted, TopicMemberRemoved};
    use ideapot_kernel::blob::ContentDigest;
    use ideapot_kernel::hashchain::{Actor, ActorKind, EventHeader};

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn reason() -> ContentRef {
        ContentRef {
            content_id: id(0xdead),
            version: 3,
        }
    }

    fn recorded(n: u128, event: DomainEvent) -> RecordedDomainEvent {
        RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id: id(n),
                causation_id: id(900),
                correlation_id: id(901),
                actor: Actor {
                    kind: ActorKind::Human,
                    id: "someone".to_owned(),
                },
                recorded_at: 1_000 + n as i64,
                stream_id: id(902),
                payload: CanonicalBytes::from_storage(Vec::new()),
            },
            event,
        }
    }

    fn restricting() -> Vec<RecordedDomainEvent> {
        vec![
            recorded(
                1,
                DomainEvent::ShareStopped(ShareStopped {
                    schema_version: 1,
                    share_id: id(11),
                    topic_id: id(12),
                    stopped_by: id(13),
                }),
            ),
            recorded(
                2,
                DomainEvent::TopicMemberRemoved(TopicMemberRemoved {
                    schema_version: 1,
                    topic_id: id(21),
                    member_id: id(22),
                }),
            ),
            recorded(
                3,
                DomainEvent::MaterialWithdrawn(MaterialWithdrawn {
                    schema_version: 1,
                    material_id: id(31),
                    topic_id: id(32),
                    withdrawn_by: id(33),
                    reason: reason(),
                }),
            ),
            recorded(
                4,
                DomainEvent::MaterialAccessLost(MaterialAccessLost {
                    schema_version: 1,
                    material_id: id(41),
                    topic_id: id(42),
                    reported_by: id(43),
                    reason: reason(),
                }),
            ),
            recorded(
                5,
                DomainEvent::SharingAdminRevoked(SharingAdminRevoked {
                    account: id(51),
                    revoked_by: id(52),
                }),
            ),
            recorded(
                6,
                DomainEvent::DataProcessingApprovalRevoked(DataProcessingApprovalRevoked {
                    topic_id: id(61),
                    provider: "provider-a".to_owned(),
                    purpose: "summaries".to_owned(),
                    revoked_by: id(62),
                }),
            ),
        ]
    }

    fn scope_reduced() -> RecoveryEffect {
        RecoveryEffect {
            kind: EffectKind::ScopeReduced,
            topic_id: Some(id(71)),
            share_id: None,
            member_id: Some(id(72)),
            material_id: None,
            account_id: None,
            grant_id: None,
            provider: None,
            purpose: None,
            actor_id: Some(id(73)),
            cause_event_id: id(7),
            cause_position: Some(99),
            recorded_at: -5,
        }
    }

    fn all_effects() -> Vec<RecoveryEffect> {
        let mut effects = effects_of(&restricting());
        effects.extend(effects_of(&[scope_revoked_event(9)]));
        effects.push(scope_reduced());
        effects
    }

    #[test]
    fn effects_copy_exactly_the_documented_fields() {
        let effects = effects_of(&restricting());
        assert_eq!(effects.len(), 6);
        let e = &effects[0];
        assert_eq!(e.kind, EffectKind::ShareStopped);
        assert_eq!(
            (e.topic_id, e.share_id, e.actor_id),
            (Some(id(12)), Some(id(11)), Some(id(13)))
        );
        assert_eq!((e.cause_event_id, e.recorded_at), (id(1), 1_001));
        assert_eq!(e.cause_position, None);
        let e = &effects[1];
        assert_eq!(e.kind, EffectKind::TopicMemberRemoved);
        assert_eq!(
            (e.topic_id, e.member_id, e.actor_id),
            (Some(id(21)), Some(id(22)), None)
        );
        let e = &effects[2];
        assert_eq!(e.kind, EffectKind::MaterialWithdrawn);
        assert_eq!(
            (e.topic_id, e.material_id, e.actor_id),
            (Some(id(32)), Some(id(31)), Some(id(33)))
        );
        let e = &effects[3];
        assert_eq!(e.kind, EffectKind::MaterialAccessLost);
        assert_eq!(
            (e.topic_id, e.material_id, e.actor_id),
            (Some(id(42)), Some(id(41)), Some(id(43)))
        );
        let e = &effects[4];
        assert_eq!(e.kind, EffectKind::SharingAdminRevoked);
        assert_eq!(
            (e.topic_id, e.account_id, e.actor_id),
            (None, Some(id(51)), Some(id(52)))
        );
        let e = &effects[5];
        assert_eq!(e.kind, EffectKind::DataProcessingApprovalRevoked);
        assert_eq!(e.topic_id, Some(id(61)));
        assert_eq!(e.provider.as_deref(), Some("provider-a"));
        assert_eq!(e.purpose.as_deref(), Some("summaries"));
        assert_eq!(e.actor_id, Some(id(62)));
        assert!(effects.iter().all(RecoveryEffect::shape_ok));
    }

    #[test]
    fn member_removal_keeps_a_person_actor_from_the_header_only() {
        let removal = |kind, actor: &str| {
            let mut event = recorded(
                2,
                DomainEvent::TopicMemberRemoved(TopicMemberRemoved {
                    schema_version: 1,
                    topic_id: id(21),
                    member_id: id(22),
                }),
            );
            event.header.actor = Actor {
                kind,
                id: actor.to_owned(),
            };
            effects_of(&[event]).remove(0)
        };
        let person = removal(ActorKind::Human, &id(77).to_string());
        assert_eq!(person.actor_id, Some(id(77)));
        assert!(person.shape_ok());
        assert_eq!(removal(ActorKind::Human, "not-a-uuid").actor_id, None);
        assert_eq!(
            removal(ActorKind::System, &id(77).to_string()).actor_id,
            None
        );
        assert!(removal(ActorKind::System, "x").shape_ok());
    }

    #[test]
    fn an_approval_set_becomes_a_content_free_replaced_effect() {
        let set = DataProcessingApprovalSet {
            topic_id: id(81),
            provider: "provider-a".to_owned(),
            model_id: "secret-model-v9".to_owned(),
            purpose: "summaries".to_owned(),
            store_responses: true,
            hosted_tools: vec!["tool-x".to_owned()],
            approver_id: id(82),
            criteria: Default::default(),
        };
        let effects = effects_of(&[recorded(8, DomainEvent::DataProcessingApprovalSet(set))]);
        assert_eq!(effects.len(), 1);
        let e = &effects[0];
        assert_eq!(e.kind, EffectKind::DataProcessingApprovalReplaced);
        assert_eq!(
            (e.topic_id, e.actor_id, e.cause_event_id),
            (Some(id(81)), Some(id(82)), id(8))
        );
        assert_eq!(e.provider.as_deref(), Some("provider-a"));
        assert_eq!(e.purpose.as_deref(), Some("summaries"));
        assert!(e.shape_ok());
        let bytes = Segment::genesis(id(1)).next(effects).encode();
        for secret in [&b"secret-model-v9"[..], b"tool-x"] {
            assert!(!bytes.windows(secret.len()).any(|w| w == secret));
        }
    }

    #[test]
    fn reason_content_never_reaches_the_encoding() {
        let segment = Segment::genesis(id(1)).next(effects_of(&restricting()));
        let bytes = segment.encode();
        let needle = id(0xdead);
        assert!(!bytes.windows(16).any(|w| w == needle.as_bytes().as_slice()));
    }

    #[test]
    fn non_restrictions_are_ignored_and_order_is_input_order() {
        let mut events = vec![recorded(
            90,
            DomainEvent::TopicMemberAdmitted(TopicMemberAdmitted {
                schema_version: 1,
                topic_id: id(1),
                member_id: id(2),
            }),
        )];
        assert!(effects_of(&events).is_empty());
        let mut restricting = restricting();
        restricting.reverse();
        events.extend(restricting);
        let first = effects_of(&events);
        assert_eq!(first, effects_of(&events));
        let kinds: Vec<_> = first.iter().map(|e| e.kind.tag()).collect();
        assert_eq!(kinds, vec![6, 5, 4, 3, 2, 1]);
    }

    #[test]
    fn kind_tags_are_stable() {
        for tag in 1..=12u8 {
            assert_eq!(EffectKind::from_tag(tag).map(EffectKind::tag), Some(tag));
        }
        assert_eq!(EffectKind::from_tag(0), None);
        assert_eq!(EffectKind::from_tag(13), None);
    }

    #[test]
    fn round_trips_every_kind() {
        let genesis = Segment::genesis(id(1));
        let segment = genesis.next(all_effects());
        let bytes = segment.encode();
        assert_eq!(Segment::decode(&bytes), Ok(segment.clone()));
        assert_eq!(segment.encode(), bytes);
        assert_eq!(Segment::decode(&genesis.encode()), Ok(genesis.clone()));
        assert_eq!(genesis.prev_digest, [0u8; 32]);
        assert!(genesis.effects.is_empty());
    }

    fn sample_bytes() -> Vec<u8> {
        Segment::genesis(id(1)).next(all_effects()).encode()
    }

    #[test]
    fn decode_fails_closed() {
        let good = sample_bytes();

        let mut bad_magic = good.clone();
        bad_magic[0] ^= 1;
        assert_eq!(Segment::decode(&bad_magic), Err(DecodeError::BadMagic));

        let mut version = good.clone();
        version[7] = 2;
        assert_eq!(
            Segment::decode(&version),
            Err(DecodeError::UnknownVersion(2))
        );

        let mut kind = good.clone();
        kind[HEADER_LEN + 4] = 99;
        assert_eq!(Segment::decode(&kind), Err(DecodeError::UnknownKind(99)));

        let mut opt = good.clone();
        opt[HEADER_LEN + 4 + 1] = 2;
        assert_eq!(Segment::decode(&opt), Err(DecodeError::BadOptionTag(2)));

        assert_eq!(
            Segment::decode(&good[..good.len() - 1]),
            Err(DecodeError::Truncated)
        );
        assert_eq!(Segment::decode(&[]), Err(DecodeError::Truncated));

        let mut trailing = good.clone();
        trailing.push(0);
        assert_eq!(Segment::decode(&trailing), Err(DecodeError::Trailing));

        let mut digest = good.clone();
        let last = digest.len() - 1;
        digest[last] ^= 1;
        assert_eq!(Segment::decode(&digest), Err(DecodeError::BadDigest));

        let mut content = good;
        let at = content.len() - 33;
        content[at] ^= 1;
        assert_eq!(Segment::decode(&content), Err(DecodeError::BadDigest));
    }

    #[test]
    fn decode_rejects_shape_that_does_not_fit_the_kind() {
        let mut effect = effects_of(&restricting()).remove(0);
        effect.member_id = Some(id(1));
        let bytes = Segment::seal(id(1), 1, [1u8; 32], vec![effect]).encode();
        assert_eq!(Segment::decode(&bytes), Err(DecodeError::BadShape));
    }

    fn deletion_requested_event(n: u128) -> RecordedDomainEvent {
        recorded(
            n,
            DomainEvent::MaterialDeletionRequested(crate::source::MaterialDeletionRequested {
                schema_version: 1,
                topic_id: id(81),
                material_id: id(82),
                material_version: 4,
                requested_by: id(83),
            }),
        )
    }

    #[test]
    fn a_deletion_request_copies_ids_and_its_own_cause_only() {
        let effects = effects_of(&[deletion_requested_event(8)]);
        assert_eq!(effects.len(), 1);
        let e = &effects[0];
        assert_eq!(e.kind, EffectKind::MaterialDeletionRequested);
        assert_eq!(e.kind.tag(), 10);
        assert_eq!(
            (e.topic_id, e.material_id, e.actor_id, e.cause_event_id),
            (Some(id(81)), Some(id(82)), Some(id(83)), id(8))
        );
        assert_eq!(
            (e.share_id, e.member_id, e.account_id, e.grant_id),
            (None, None, None, None)
        );
        assert_eq!((e.provider.as_ref(), e.purpose.as_ref()), (None, None));
        assert_eq!((e.cause_position, e.recorded_at), (None, 1_008));
        assert!(e.shape_ok());

        let bytes = Segment::genesis(id(1)).next(effects.clone()).encode();
        assert_eq!(Segment::decode(&bytes).map(|s| s.effects), Ok(effects));
    }

    #[test]
    fn a_deletion_request_is_never_read_as_a_withdrawal_or_an_unknown_tag() {
        let withdrawn = effects_of(&restricting()).remove(2);
        assert_eq!(withdrawn.kind, EffectKind::MaterialWithdrawn);
        let deletion = effects_of(&[deletion_requested_event(8)]).remove(0);
        assert_ne!(deletion.kind, withdrawn.kind);
        assert_eq!(EffectKind::from_tag(10), Some(deletion.kind));
        assert_eq!(EffectKind::from_tag(13), None);

        let mut shaped = deletion;
        shaped.member_id = Some(id(1));
        let bytes = Segment::seal(id(1), 1, [1u8; 32], vec![shaped]).encode();
        assert_eq!(Segment::decode(&bytes), Err(DecodeError::BadShape));
    }

    #[test]
    fn a_commit_outcome_copies_the_cause_id_and_the_stamp_only() {
        let intent = effects_of(&[deletion_requested_event(8)]).remove(0);
        for (marker, kind, tag) in [
            (
                RecoveryEffect::accepted_for(&intent),
                EffectKind::RequestAccepted,
                11,
            ),
            (
                RecoveryEffect::rejected_for(&intent),
                EffectKind::RequestRejected,
                12,
            ),
        ] {
            assert_eq!(marker.kind, kind);
            assert_eq!(marker.kind.tag(), tag);
            assert!(marker.kind.is_outcome());
            assert_eq!(
                (
                    marker.cause_event_id,
                    marker.recorded_at,
                    marker.cause_position
                ),
                (intent.cause_event_id, intent.recorded_at, None)
            );
            assert_eq!(
                (
                    marker.topic_id,
                    marker.share_id,
                    marker.member_id,
                    marker.material_id
                ),
                (None, None, None, None)
            );
            assert_eq!(
                (marker.account_id, marker.grant_id, marker.actor_id),
                (None, None, None)
            );
            assert_eq!((&marker.provider, &marker.purpose), (&None, &None));
            assert!(marker.shape_ok());

            let bytes = Segment::genesis(id(1))
                .next(vec![intent.clone(), marker.clone()])
                .encode();
            assert_eq!(
                Segment::decode(&bytes).map(|s| s.effects),
                Ok(vec![intent.clone(), marker.clone()])
            );
        }
        assert!(!intent.kind.is_outcome());
    }

    #[test]
    fn a_commit_outcome_with_any_other_field_does_not_decode() {
        let intent = effects_of(&[deletion_requested_event(8)]).remove(0);
        for marker in [
            RecoveryEffect::accepted_for(&intent),
            RecoveryEffect::rejected_for(&intent),
        ] {
            for shaped in [
                RecoveryEffect {
                    material_id: intent.material_id,
                    ..marker.clone()
                },
                RecoveryEffect {
                    topic_id: intent.topic_id,
                    ..marker.clone()
                },
                RecoveryEffect {
                    actor_id: intent.actor_id,
                    ..marker.clone()
                },
                RecoveryEffect {
                    provider: Some("provider-a".to_owned()),
                    purpose: Some("summaries".to_owned()),
                    ..marker.clone()
                },
            ] {
                assert!(!shaped.shape_ok());
                let bytes = Segment::seal(id(1), 1, [1u8; 32], vec![shaped]).encode();
                assert_eq!(Segment::decode(&bytes), Err(DecodeError::BadShape));
            }
        }
    }

    #[test]
    fn recovery_outcome_with_a_cause_position_does_not_decode() {
        let intent = effects_of(&[deletion_requested_event(8)]).remove(0);
        for marker in [
            RecoveryEffect::accepted_for(&intent),
            RecoveryEffect::rejected_for(&intent),
        ] {
            let positioned = RecoveryEffect {
                cause_position: Some(1),
                ..marker
            };
            assert!(!positioned.shape_ok());
            let bytes = Segment::seal(id(1), 1, [1u8; 32], vec![positioned]).encode();
            assert_eq!(Segment::decode(&bytes), Err(DecodeError::BadShape));
        }
    }

    #[test]
    fn recovery_outcome_a_deletion_effect_keeps_its_cause_position() {
        let intent = effects_of(&[deletion_requested_event(8)]).remove(0);
        let positioned = RecoveryEffect {
            cause_position: Some(1),
            ..intent
        };
        assert!(positioned.shape_ok());
        let bytes = Segment::genesis(id(1))
            .next(vec![positioned.clone()])
            .encode();
        assert_eq!(
            Segment::decode(&bytes).map(|s| s.effects),
            Ok(vec![positioned])
        );
    }

    fn scope_revoked_event(n: u128) -> RecordedDomainEvent {
        recorded(
            n,
            DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeRevoked(
                ConnectorScopeRevoked {
                    topic_id: id(91),
                    grant_id: id(92),
                    revoked_by: id(93),
                },
            )),
        )
    }

    #[test]
    fn a_scope_revocation_copies_only_ids_and_a_grant_is_not_a_reduction() {
        let effects = effects_of(&[scope_revoked_event(9)]);
        assert_eq!(effects.len(), 1);
        let e = &effects[0];
        assert_eq!(e.kind, EffectKind::ConnectorScopeRevoked);
        assert_eq!(
            (e.topic_id, e.grant_id, e.actor_id, e.cause_event_id),
            (Some(id(91)), Some(id(92)), Some(id(93)), id(9))
        );
        assert_eq!(
            (e.share_id, e.member_id, e.material_id, e.account_id),
            (None, None, None, None)
        );
        assert_eq!(
            (&e.provider, &e.purpose, e.cause_position),
            (&None, &None, None)
        );
        assert!(e.shape_ok());

        let granted = recorded(
            10,
            DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeGranted(
                ConnectorScopeGranted {
                    topic_id: id(91),
                    grant_id: id(94),
                    connection: "secret-connection-name".to_owned(),
                    kind: ConnectorKind::Web,
                    scope: reason(),
                    scope_sha256: ContentDigest::of(b"scope"),
                    granted_by: id(93),
                },
            )),
        );
        assert!(effects_of(&[granted]).is_empty());
    }

    #[test]
    fn a_scope_revocation_encodes_no_connection_or_scope_content() {
        let bytes = Segment::genesis(id(1))
            .next(effects_of(&[scope_revoked_event(9)]))
            .encode();
        for needle in [&b"secret-connection-name"[..], b"web-scope-v1", b"http"] {
            assert!(!bytes.windows(needle.len()).any(|w| w == needle));
        }
        assert!(Segment::decode(&bytes).is_ok());
    }

    #[test]
    fn grant_id_is_required_for_and_only_for_a_scope_revocation() {
        let mut missing = effects_of(&[scope_revoked_event(9)]).remove(0);
        missing.grant_id = None;
        assert!(!missing.shape_ok());
        let bytes = Segment::seal(id(1), 1, [1u8; 32], vec![missing]).encode();
        assert_eq!(Segment::decode(&bytes), Err(DecodeError::BadShape));

        let mut extra = effects_of(&restricting()).remove(0);
        extra.grant_id = Some(id(1));
        assert!(!extra.shape_ok());
        let bytes = Segment::seal(id(1), 1, [1u8; 32], vec![extra]).encode();
        assert_eq!(Segment::decode(&bytes), Err(DecodeError::BadShape));

        let mut no_topic = effects_of(&[scope_revoked_event(9)]).remove(0);
        no_topic.topic_id = None;
        assert!(!no_topic.shape_ok());
        let mut no_actor = effects_of(&[scope_revoked_event(9)]).remove(0);
        no_actor.actor_id = None;
        assert!(!no_actor.shape_ok());
    }

    #[test]
    fn chain_verification() {
        let g = Segment::genesis(id(1));
        let s1 = g.next(effects_of(&restricting()));
        let s2 = s1.next(Vec::new());
        assert_eq!(verify_chain(&[]), Err(ChainError::Empty));
        assert_eq!(verify_chain(std::slice::from_ref(&g)), Ok(g.head()));
        assert_eq!(
            verify_chain(&[g.clone(), s1.clone(), s2.clone()]),
            Ok(s2.head())
        );
        assert_eq!(
            verify_chain(std::slice::from_ref(&s1)),
            Err(ChainError::NotGenesis)
        );

        let gapped = Segment::seal(id(1), 2, g.digest, Vec::new());
        assert_eq!(
            verify_chain(&[g.clone(), gapped]),
            Err(ChainError::SequenceGap {
                expected: 1,
                found: 2
            })
        );
        let reordered = [g.clone(), s2.clone(), s1.clone()];
        assert_eq!(
            verify_chain(&reordered),
            Err(ChainError::SequenceGap {
                expected: 1,
                found: 2
            })
        );
        let forked = Segment::seal(id(1), 1, [9u8; 32], Vec::new());
        assert_eq!(
            verify_chain(&[g.clone(), forked]),
            Err(ChainError::PrevDigestMismatch { sequence: 1 })
        );
        let other = Segment::seal(id(2), 1, g.digest, Vec::new());
        assert_eq!(
            verify_chain(&[g.clone(), other]),
            Err(ChainError::InstallationChanged)
        );
        let mut tampered = s1.clone();
        tampered.effects.clear();
        assert_eq!(
            verify_chain(&[g.clone(), tampered]),
            Err(ChainError::BadDigest { sequence: 1 })
        );
        let mut old = s1.clone();
        old.codec_version = 2;
        assert_eq!(
            verify_chain(&[g.clone(), old]),
            Err(ChainError::UnknownVersion { sequence: 1 })
        );
        let mut loud_genesis = Segment::seal(id(1), 0, [0u8; 32], all_effects());
        assert_eq!(
            verify_chain(&[loud_genesis.clone()]),
            Err(ChainError::NotGenesis)
        );
        loud_genesis.effects.clear();
        assert_eq!(
            verify_chain(&[loud_genesis]),
            Err(ChainError::BadDigest { sequence: 0 })
        );
    }

    #[test]
    fn stale_heads() {
        let g = Segment::genesis(id(1));
        let s1 = g.next(effects_of(&restricting()));
        let s2 = s1.next(Vec::new());
        fn stale<T>(e: u64, f: u64) -> Result<T, ChainError> {
            Err(ChainError::Stale {
                expected_sequence: e,
                found_sequence: f,
            })
        }
        assert_eq!(verify_head_not_older(&s2.head(), &s1.head()), Ok(()));
        assert_eq!(verify_head_not_older(&s1.head(), &s1.head()), Ok(()));
        assert_eq!(verify_head_not_older(&s1.head(), &s2.head()), stale(2, 1));
        let forked = RecordHead {
            sequence: 1,
            digest: [7u8; 32],
        };
        assert_eq!(verify_head_not_older(&s1.head(), &forked), stale(1, 1));

        assert_eq!(
            verify_chain_not_older(&[g.clone(), s1.clone(), s2.clone()], &s1.head()),
            Ok(s2.head())
        );
        assert_eq!(
            verify_chain_not_older(&[g.clone(), s1.clone()], &s2.head()),
            stale(2, 1)
        );
        // Same length, different history: the expected head is not in the chain.
        let other_s1 = g.next(Vec::new());
        let other_s2 = other_s1.next(Vec::new());
        assert_eq!(
            verify_chain_not_older(&[g, other_s1, other_s2.clone()], &s1.head()),
            stale(1, 2)
        );
    }
}
