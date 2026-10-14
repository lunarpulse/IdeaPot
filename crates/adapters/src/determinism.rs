// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Production edge adapters for deterministic application ports.

#![allow(clippy::disallowed_methods, clippy::disallowed_types)]
// Wall-clock access is isolated here at the imperative edge. Values are minted
// before application/domain operations and never read during replay.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use ideapot_application::ports::ClockPort;

#[derive(Debug, Default)]
pub struct SystemClock {
    frozen: AtomicBool,
}

impl ClockPort for SystemClock {
    fn now_millis(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|duration| i64::try_from(duration.as_millis()).ok())
            .unwrap_or(i64::MAX)
    }

    fn freeze(&self) {
        self.frozen.store(true, Ordering::SeqCst);
    }

    fn unfreeze(&self) {
        self.frozen.store(false, Ordering::SeqCst);
    }

    fn is_frozen(&self) -> bool {
        self.frozen.load(Ordering::SeqCst)
    }

    fn has_window_elapsed(&self, start_millis: i64, duration_ms: i64) -> bool {
        !self.is_frozen() && self.now_millis() >= start_millis.saturating_add(duration_ms)
    }
}
