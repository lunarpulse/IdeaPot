//! IdeaPot domain — pure deterministic logic. Dependencies: `kernel` only.
//!
//! Pattern-0 enforcement: clippy.toml forbids I/O types; crate-level denials below
//! forbid unwrap/expect/panic/todo/unimplemented/unreachable.

#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::todo)]
#![deny(clippy::unimplemented)]
#![deny(clippy::unreachable)]


pub mod substrate;
pub use ideapot_kernel;

use ideapot_kernel::canonical::{sha256, CanonicalBytes, CanonicalEncode, CanonicalEncoder, Hash};
use ideapot_kernel::hashchain::{event_hash, genesis_prev_hash, Actor, ActorKind, EventHeader};
use ideapot_kernel::Decimal;
use serde::{Deserialize, Serialize};

/// Domain error — pure, no I/O.
#[derive(Debug)]
pub enum DomainError {
    /// The command is invalid for the current aggregate state.
    InvalidCommand(String),
    /// A comment with this ID already exists in the stream.
    DuplicateCommentId(u64),
}

impl core::fmt::Display for DomainError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidCommand(msg) => write!(f, "invalid command: {msg}"),
            Self::DuplicateCommentId(id) => {
                write!(f, "duplicate comment id: {id}")
            }
        }
    }
}

impl std::error::Error for DomainError {}

/// Visibility marker for the Story 1.2 reference comment event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommentVisibility {
    Public,
    ModeratorsOnly,
}

/// Reference event payload for the canonical codec golden vectors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommentAdded {
    pub comment_id: u64,
    pub author_id: String,
    pub body: String,
    pub reputation_score: Decimal,
    pub parent_id: Option<u64>,
    pub visibility: CommentVisibility,
}

/// Domain event vocabulary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DomainEvent {
    CommentAdded(CommentAdded),
}

/// Recorded reference event used only as a canonical/hash-chain golden subject.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedDomainEvent {
    pub header: EventHeader,
    pub event: DomainEvent,
}

impl CanonicalEncode for CommentVisibility {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        match self {
            Self::Public => enc.encode_enum_tag("Public"),
            Self::ModeratorsOnly => enc.encode_enum_tag("ModeratorsOnly"),
        }
    }
}

impl CanonicalEncode for CommentAdded {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("author_id", &self.author_id);
        enc.field("body", &self.body);
        enc.field("comment_id", &self.comment_id);
        enc.field("parent_id", &self.parent_id);
        enc.field("reputation_score", &self.reputation_score);
        enc.field("visibility", &self.visibility);
        enc.finish_map();
    }
}

impl CanonicalEncode for DomainEvent {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        match self {
            Self::CommentAdded(event) => enc.field("CommentAdded", event),
        }
        enc.finish_map();
    }
}

impl CanonicalEncode for RecordedDomainEvent {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("event", &self.event);
        enc.field("header", &self.header);
        enc.finish_map();
    }
}

pub fn canonicalize<T: CanonicalEncode>(value: &T) -> CanonicalBytes {
    let mut enc = CanonicalEncoder::new();
    value.encode(&mut enc);
    enc.finish()
}

pub fn comment_added_record_from_body(body: &str) -> Result<RecordedDomainEvent, DomainError> {
    if body.is_empty() {
        return Err(DomainError::InvalidCommand(
            "comment body must not be empty".into(),
        ));
    }
    Ok(build_comment_added_record(body.to_owned()))
}

pub fn reference_comment_added_payload() -> DomainEvent {
    DomainEvent::CommentAdded(reference_comment_added())
}

pub fn reference_comment_added() -> CommentAdded {
    CommentAdded {
        comment_id: 42,
        author_id: "human-7".to_owned(),
        body: "NFC café comment".to_owned(),
        reputation_score: Decimal::new(150, 2),
        parent_id: None,
        visibility: CommentVisibility::Public,
    }
}

pub fn reference_recorded_comment_added() -> RecordedDomainEvent {
    build_comment_added_record("NFC café comment".to_owned())
}

fn build_comment_added_record(body: String) -> RecordedDomainEvent {
    let event = DomainEvent::CommentAdded(CommentAdded {
        body,
        ..reference_comment_added()
    });
    let payload = canonicalize(&event);
    RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: 1_000_001,
            actor: Actor {
                kind: ActorKind::Human,
                id: "human-7".to_owned(),
            },
            recorded_at: 1_719_400_000_000,
            stream_id: ideapot_kernel::hashchain::REFERENCE_STREAM_ID,
            payload,
        },
        event,
    }
}

pub fn reference_comment_added_canonical_bytes() -> CanonicalBytes {
    canonicalize(&reference_recorded_comment_added())
}

pub fn reference_comment_added_sha256() -> Hash {
    sha256(&reference_comment_added_canonical_bytes())
}

pub fn reference_comment_added_event_hash() -> Hash {
    event_hash(
        &genesis_prev_hash(),
        &reference_recorded_comment_added().header,
    )
}
