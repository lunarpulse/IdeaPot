//! Pattern-2 per-aggregate-stream hash-chain primitive.
//!
//! Hashes are computed once over the as-written event bytes. Verification must
//! re-read the stored bytes and compare the stored hash; upcasters apply only to
//! in-memory projections after verification and must never re-serialize/re-hash
//! an upcast form.

use crate::canonical::{
    CanonicalBytes, CanonicalEncode, CanonicalEncoder, Hash, CANONICAL_VERSION,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

const EVENT_HASH_DOMAIN_TAG: &[u8] = b"ideapot:event-hash:v1";

pub type ActorId = String;
pub type EventId = Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActorKind {
    Agent,
    Human,
    System,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Actor {
    pub kind: ActorKind,
    pub id: ActorId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventHeader {
    pub schema_version: u32,
    pub event_id: EventId,
    /// AD-7 causation envelope: the id of the directly causing event or
    /// command. Today the only emitters are command handlers, so this is the
    /// command id (= idempotency key).
    pub causation_id: Uuid,
    /// AD-7 correlation envelope: the id that ties a request's whole reaction
    /// chain together. Equal to the originating command id.
    pub correlation_id: Uuid,
    pub actor: Actor,
    pub recorded_at: i64,
    pub stream_id: Uuid,
    pub payload: CanonicalBytes,
}

/// Reference stream ID for golden vectors and tests.
pub const REFERENCE_STREAM_ID: Uuid = Uuid::from_u128(0x0001_0002_0003_0004_0005_0006_0007_0008);

pub const fn genesis_prev_hash() -> Hash {
    Hash::from_bytes([0u8; 32])
}

/// Compute one event hash for one aggregate stream.
///
/// Preimage:
/// `canonical_version || domain_separation_tag || prev_hash || canonical(header)`.
/// The header includes `schema_version`, durable `event_id`, the AD-7 causation
/// envelope (`causation_id`, `correlation_id`), `actor`, `recorded_at`,
/// `stream_id`, and canonical payload bytes; it excludes the event's own hash.
/// The `stream_id` binds the event to a single aggregate stream, so a byte-identical
/// event in a different stream yields a different hash. Compute this once over the
/// as-written bytes. Verification re-reads stored bytes; upcasters apply only after
/// verification and never trigger re-hashing.
pub fn event_hash(prev_hash: &Hash, header: &EventHeader) -> Hash {
    let mut enc = CanonicalEncoder::new();
    header.encode(&mut enc);
    let header_bytes = enc.finish();

    let mut hasher = Sha256::new();
    hasher.update([CANONICAL_VERSION]);
    hasher.update(EVENT_HASH_DOMAIN_TAG);
    hasher.update(prev_hash.as_bytes());
    hasher.update(header_bytes.as_bytes());
    let digest = hasher.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    Hash::from_bytes(out)
}

impl CanonicalEncode for ActorKind {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        match self {
            Self::Agent => enc.encode_enum_tag("Agent"),
            Self::Human => enc.encode_enum_tag("Human"),
            Self::System => enc.encode_enum_tag("System"),
        }
    }
}

impl CanonicalEncode for Actor {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("id", &self.id);
        enc.field("kind", &self.kind);
        enc.finish_map();
    }
}

impl CanonicalEncode for EventHeader {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("actor", &self.actor);
        enc.field("causation_id", &self.causation_id);
        enc.field("correlation_id", &self.correlation_id);
        enc.field("event_id", &self.event_id);
        enc.field("payload", &self.payload);
        enc.field("recorded_at", &self.recorded_at);
        enc.field("schema_version", &self.schema_version);
        enc.field("stream_id", &self.stream_id);
        enc.finish_map();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(body: &str) -> CanonicalBytes {
        let mut enc = CanonicalEncoder::new();
        enc.encode_str(body);
        enc.finish()
    }

    fn header() -> EventHeader {
        EventHeader {
            schema_version: 1,
            event_id: Uuid::from_u128(42),
            causation_id: Uuid::from_u128(7),
            correlation_id: Uuid::from_u128(7),
            actor: Actor {
                kind: ActorKind::Human,
                id: "user-123".to_owned(),
            },
            recorded_at: 1_719_400_000_000,
            stream_id: REFERENCE_STREAM_ID,
            payload: payload("hello"),
        }
    }

    #[test]
    fn changing_actor_alone_changes_event_hash() {
        let prev = genesis_prev_hash();
        let base = header();
        let mut tampered = base.clone();
        tampered.actor = Actor {
            kind: ActorKind::System,
            id: "system".to_owned(),
        };

        assert_ne!(event_hash(&prev, &base), event_hash(&prev, &tampered));
    }

    #[test]
    fn changing_each_header_field_changes_event_hash() {
        let prev = genesis_prev_hash();
        let base = header();
        let base_hash = event_hash(&prev, &base);

        assert_ne!(
            base_hash,
            event_hash(
                &prev,
                &EventHeader {
                    schema_version: 2,
                    ..base.clone()
                }
            )
        );
        assert_ne!(
            base_hash,
            event_hash(
                &prev,
                &EventHeader {
                    event_id: Uuid::from_u128(43),
                    ..base.clone()
                }
            )
        );
        assert_ne!(
            base_hash,
            event_hash(
                &prev,
                &EventHeader {
                    causation_id: Uuid::from_u128(8),
                    ..base.clone()
                }
            )
        );
        assert_ne!(
            base_hash,
            event_hash(
                &prev,
                &EventHeader {
                    correlation_id: Uuid::from_u128(9),
                    ..base.clone()
                }
            )
        );
        assert_ne!(
            base_hash,
            event_hash(
                &prev,
                &EventHeader {
                    recorded_at: 1_719_400_000_001,
                    ..base.clone()
                }
            )
        );
        assert_ne!(
            base_hash,
            event_hash(
                &prev,
                &EventHeader {
                    stream_id: Uuid::nil(),
                    ..base.clone()
                }
            )
        );
        assert_ne!(
            base_hash,
            event_hash(
                &prev,
                &EventHeader {
                    payload: payload("different"),
                    ..base
                }
            )
        );
    }

    #[test]
    fn genesis_prev_hash_is_thirty_two_zero_bytes() {
        assert_eq!(genesis_prev_hash(), Hash::from_bytes([0u8; 32]));
        assert_eq!(
            genesis_prev_hash().to_string(),
            "0000000000000000000000000000000000000000000000000000000000000000"
        );
    }

    #[test]
    fn two_event_chain_links_and_tampered_link_is_detectable() {
        let first = header();
        let first_hash = event_hash(&genesis_prev_hash(), &first);
        let second = EventHeader {
            event_id: Uuid::from_u128(43),
            recorded_at: 1_719_400_000_010,
            payload: payload("second"),
            ..first
        };
        let second_hash = event_hash(&first_hash, &second);
        let rechained_hash = event_hash(&genesis_prev_hash(), &second);

        assert_ne!(first_hash, second_hash);
        assert_ne!(second_hash, rechained_hash);
    }

    #[test]
    fn two_streams_with_identical_events_have_different_hashes() {
        let header_a = header();
        let mut header_b = header_a.clone();
        header_b.stream_id = Uuid::from_u128(0x0001_0002_0003_0004_0005_0006_0007_0009);
        let prev = genesis_prev_hash();
        assert_ne!(event_hash(&prev, &header_a), event_hash(&prev, &header_b));
    }

    #[test]
    fn same_header_yields_same_hash_without_rehashing_upcast_form() {
        let prev = genesis_prev_hash();
        let header = header();
        assert_eq!(event_hash(&prev, &header), event_hash(&prev, &header));
    }
}
