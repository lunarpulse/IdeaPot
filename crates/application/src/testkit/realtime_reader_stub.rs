use crate::{ports::LedgerReaderPort, PortError};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use async_trait::async_trait;
use ideapot_kernel::Uuid;

use crate::ports::realtime::{EventScope, ReplayBatch, SequencedEvent};

#[derive(Debug, Clone)]
pub struct ScriptedRealtimeEventReader {
    events: Vec<SequencedEvent>,
    watermark: Arc<AtomicU64>,
    omitted_cursors: BTreeSet<u64>,
}

impl ScriptedRealtimeEventReader {
    pub fn new(mut events: Vec<SequencedEvent>, watermark: u64) -> Self {
        events.sort_by_key(|event| event.cursor);
        Self {
            events,
            watermark: Arc::new(AtomicU64::new(watermark)),
            omitted_cursors: BTreeSet::new(),
        }
    }

    pub fn with_omitted_cursor(mut self, cursor: u64) -> Self {
        self.omitted_cursors.insert(cursor);
        self
    }

    pub fn set_watermark(&self, watermark: u64) {
        self.watermark.store(watermark, Ordering::Release);
    }

    fn stream_heads(
        &self,
        through_cursor: crate::LedgerPosition,
        scope: &EventScope,
    ) -> BTreeMap<Uuid, u64> {
        let mut heads = BTreeMap::new();
        for event in self.events.iter().filter(|event| {
            event.cursor <= through_cursor && scope.includes(event.recorded.header.stream_id)
        }) {
            heads
                .entry(event.recorded.header.stream_id)
                .and_modify(|version: &mut u64| *version = (*version).max(event.stream_version))
                .or_insert(event.stream_version);
        }
        heads
    }
}

#[async_trait]
impl LedgerReaderPort for ScriptedRealtimeEventReader {
    async fn load_events(
        &self,
        stream_id: Uuid,
    ) -> Result<Vec<crate::RecordedDomainEvent>, PortError> {
        self.load_events_from(stream_id, 0).await
    }
    async fn load_events_from(
        &self,
        stream_id: Uuid,
        after_version: u64,
    ) -> Result<Vec<crate::RecordedDomainEvent>, PortError> {
        let watermark = crate::LedgerPosition(self.watermark.load(Ordering::Acquire));
        let mut events: Vec<_> = self
            .events
            .iter()
            .filter(|event| {
                event.recorded.header.stream_id == stream_id
                    && event.stream_version > after_version
                    && event.cursor <= watermark
            })
            .collect();
        events.sort_by_key(|event| event.stream_version);
        Ok(events
            .into_iter()
            .map(|event| event.recorded.clone())
            .collect())
    }
    async fn load_events_after_global(
        &self,
        after_cursor: crate::LedgerPosition,
        scope: &EventScope,
    ) -> Result<ReplayBatch, PortError> {
        let watermark = crate::LedgerPosition(self.watermark.load(Ordering::Acquire));
        let events: Vec<_> = self
            .events
            .iter()
            .filter(|event| {
                event.cursor > after_cursor
                    && event.cursor <= watermark
                    && scope.includes(event.recorded.header.stream_id)
                    && !self.omitted_cursors.contains(&event.cursor.get())
            })
            .take(crate::ports::realtime::REPLAY_PAGE_LIMIT)
            .cloned()
            .collect();
        let watermark = if events.len() == crate::ports::realtime::REPLAY_PAGE_LIMIT {
            events.last().expect("full page").cursor
        } else {
            watermark
        };

        Ok(ReplayBatch {
            after_cursor,
            watermark,
            events,
            stream_versions_before: self.stream_heads(after_cursor.min(watermark), scope),
            stream_versions_at_watermark: self.stream_heads(watermark, scope),
        })
    }
}
