// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Stub NotificationPort that records all calls for test assertion.
//!
//! Seam reserved in E1 (1.5b). The real delivery adapter with the FSM,
//! `DeliveryFaultPort`, and conformance suite lands at the first consumer
//! (Story 3.5). Until then this stub records payloads and returns a
//! configurable `DeliveryStatus` (default: `Queued`).
//!
//! Follows the same `Arc<Mutex<Vec<...>>>` recording pattern as the other
//! testkit fakes (1.3b/1.4).

use std::sync::Arc;

use async_trait::async_trait;
use parking_lot::Mutex;

use crate::ports::notification::{
    DeliveryStatus, NotificationError, NotificationPayload, NotificationPort,
};

/// Stub NotificationPort that records all calls for test assertion.
///
/// Returns a configurable `DeliveryStatus` (default: `Queued`).
/// Tests inspect `calls()` to verify notification payloads.
pub struct StubNotificationPort {
    calls: Arc<Mutex<Vec<NotificationPayload>>>,
    status: DeliveryStatus,
}

impl StubNotificationPort {
    pub fn new() -> Self {
        Self {
            calls: Arc::new(Mutex::new(Vec::new())),
            status: DeliveryStatus::Queued,
        }
    }

    pub fn with_status(mut self, status: DeliveryStatus) -> Self {
        self.status = status;
        self
    }

    pub fn calls(&self) -> Vec<NotificationPayload> {
        self.calls.lock().clone()
    }
}

impl Default for StubNotificationPort {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl NotificationPort for StubNotificationPort {
    async fn notify(
        &self,
        payload: NotificationPayload,
    ) -> Result<DeliveryStatus, NotificationError> {
        self.calls.lock().push(payload);
        Ok(self.status)
    }
}
