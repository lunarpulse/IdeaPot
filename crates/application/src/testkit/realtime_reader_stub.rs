use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use async_trait::async_trait;
use ideapot_kernel::Uuid;

use crate::ports::realtime::{
    EventScope, RealtimeEventReaderPort, RealtimeReadError, ReplayBatch, SequencedEvent,
};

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

    fn stream_heads(&self, through_cursor: u64, scope: &EventScope) -> BTreeMap<Uuid, u64> {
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
impl RealtimeEventReaderPort for ScriptedRealtimeEventReader {
    async fn load_events_after_global(
        &self,
        after_cursor: u64,
        scope: &EventScope,
    ) -> Result<ReplayBatch, RealtimeReadError> {
        let watermark = self.watermark.load(Ordering::Acquire);
        let events = self
            .events
            .iter()
            .filter(|event| {
                event.cursor > after_cursor
                    && event.cursor <= watermark
                    && scope.includes(event.recorded.header.stream_id)
                    && !self.omitted_cursors.contains(&event.cursor)
            })
            .cloned()
            .collect();

        Ok(ReplayBatch {
            after_cursor,
            watermark,
            events,
            stream_versions_before: self.stream_heads(after_cursor, scope),
            stream_versions_at_watermark: self.stream_heads(watermark, scope),
        })
    }
}
