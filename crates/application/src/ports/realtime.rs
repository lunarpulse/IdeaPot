use std::collections::{BTreeMap, BTreeSet};

use ideapot_kernel::{LedgerPosition, Uuid};

use crate::RecordedDomainEvent;

/// Maximum number of events returned by one commit-safe replay read.
pub const REPLAY_PAGE_LIMIT: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventScope {
    All,
    Streams(BTreeSet<Uuid>),
}

impl EventScope {
    pub fn includes(&self, stream_id: Uuid) -> bool {
        match self {
            Self::All => true,
            Self::Streams(stream_ids) => stream_ids.contains(&stream_id),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SequencedEvent {
    pub cursor: LedgerPosition,
    pub stream_version: u64,
    pub recorded: RecordedDomainEvent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayBatch {
    pub after_cursor: LedgerPosition,
    pub watermark: LedgerPosition,
    pub events: Vec<SequencedEvent>,
    pub stream_versions_before: BTreeMap<Uuid, u64>,
    pub stream_versions_at_watermark: BTreeMap<Uuid, u64>,
}

impl ReplayBatch {
    pub fn validate_gap_free(&self) -> Result<(), ReplayGapError> {
        if self.watermark < self.after_cursor && !self.events.is_empty() {
            return Err(ReplayGapError::InvalidBounds {
                after_cursor: self.after_cursor,
                watermark: self.watermark,
            });
        }

        let mut previous_cursor = self.after_cursor;
        let mut stream_versions = self.stream_versions_before.clone();
        for event in &self.events {
            if event.cursor <= previous_cursor || event.cursor > self.watermark {
                return Err(ReplayGapError::CursorOutOfBounds {
                    previous: previous_cursor,
                    cursor: event.cursor,
                    watermark: self.watermark,
                });
            }
            previous_cursor = event.cursor;

            let prior = stream_versions
                .get(&event.recorded.header.stream_id)
                .copied()
                .unwrap_or(0);
            let expected = prior
                .checked_add(1)
                .ok_or(ReplayGapError::StreamVersionOverflow {
                    stream_id: event.recorded.header.stream_id,
                })?;
            if event.stream_version != expected {
                return Err(ReplayGapError::StreamVersionGap {
                    stream_id: event.recorded.header.stream_id,
                    expected,
                    actual: event.stream_version,
                });
            }
            stream_versions.insert(event.recorded.header.stream_id, event.stream_version);
        }

        let stream_ids: BTreeSet<Uuid> = stream_versions
            .keys()
            .chain(self.stream_versions_at_watermark.keys())
            .copied()
            .collect();
        for stream_id in stream_ids {
            let actual = stream_versions.get(&stream_id).copied().unwrap_or(0);
            let expected = self
                .stream_versions_at_watermark
                .get(&stream_id)
                .copied()
                .unwrap_or(0);
            if actual != expected {
                return Err(ReplayGapError::StreamHeadMismatch {
                    stream_id,
                    expected,
                    actual,
                });
            }
        }

        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplayGapError {
    InvalidBounds {
        after_cursor: LedgerPosition,
        watermark: LedgerPosition,
    },
    CursorOutOfBounds {
        previous: LedgerPosition,
        cursor: LedgerPosition,
        watermark: LedgerPosition,
    },
    StreamVersionGap {
        stream_id: Uuid,
        expected: u64,
        actual: u64,
    },
    StreamHeadMismatch {
        stream_id: Uuid,
        expected: u64,
        actual: u64,
    },
    StreamVersionOverflow {
        stream_id: Uuid,
    },
}

impl core::fmt::Display for ReplayGapError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidBounds {
                after_cursor,
                watermark,
            } => write!(
                f,
                "replay watermark {watermark} precedes cursor {after_cursor}"
            ),
            Self::CursorOutOfBounds {
                previous,
                cursor,
                watermark,
            } => write!(
                f,
                "replay cursor {cursor} is not in ({previous}, {watermark}]"
            ),
            Self::StreamVersionGap {
                stream_id,
                expected,
                actual,
            } => write!(
                f,
                "stream {stream_id} replay gap: expected version {expected}, got {actual}"
            ),
            Self::StreamHeadMismatch {
                stream_id,
                expected,
                actual,
            } => write!(
                f,
                "stream {stream_id} replay ended at version {actual}, expected {expected}"
            ),
            Self::StreamVersionOverflow { stream_id } => {
                write!(f, "stream {stream_id} version overflow during replay")
            }
        }
    }
}

impl std::error::Error for ReplayGapError {}
