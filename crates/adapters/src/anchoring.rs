// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Deterministic anchoring adapters for tests and replay guards.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use ideapot_application::ports::anchoring::{
    AnchorReceipt, AnchorRequest, AnchoringError, AnchoringPort,
};
pub use ideapot_application::testkit::panic_adapters::PanicAnchoring;

#[derive(Clone, Debug, Default)]
pub struct DeterministicAnchoring {
    requests: Arc<Mutex<Vec<AnchorRequest>>>,
}

impl DeterministicAnchoring {
    pub fn requests(&self) -> Vec<AnchorRequest> {
        self.requests
            .lock()
            .expect("deterministic anchoring requests mutex poisoned")
            .clone()
    }
}

#[async_trait]
impl AnchoringPort for DeterministicAnchoring {
    async fn anchor(&self, request: AnchorRequest) -> Result<AnchorReceipt, AnchoringError> {
        self.requests
            .lock()
            .expect("deterministic anchoring requests mutex poisoned")
            .push(request.clone());
        let mut receipt = Vec::with_capacity(request.anchor_kind.len() + 1 + 64);
        receipt.extend_from_slice(request.anchor_kind.as_bytes());
        receipt.push(b':');
        receipt.extend_from_slice(request.target_hash.to_string().as_bytes());
        Ok(AnchorReceipt {
            target_hash: request.target_hash,
            anchor_kind: request.anchor_kind,
            receipt,
        })
    }
}

#[derive(Clone, Debug)]
pub struct FailingAnchoring {
    message: String,
}

impl FailingAnchoring {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

#[async_trait]
impl AnchoringPort for FailingAnchoring {
    async fn anchor(&self, _request: AnchorRequest) -> Result<AnchorReceipt, AnchoringError> {
        Err(AnchoringError::Unavailable(self.message.clone()))
    }
}
