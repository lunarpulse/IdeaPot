// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Stub ContentRenderPort that records calls and returns a configurable response.
//!
//! Does NOT actually render markdown or sanitize — that's the real adapter's job.
//! This stub is for testing consumers of the port, not the port itself.
//! Response is immutable after construction (matches StubNotificationPort pattern).

use std::sync::Arc;

use parking_lot::Mutex;

use crate::ports::render::{ContentRenderPort, RenderError, RenderInput, RenderedOutput};

/// Stub ContentRenderPort that records calls and returns a configurable response.
///
/// Returns a configurable `Result<RenderedOutput, RenderError>` (default: empty HTML, no errors).
/// Tests inspect `calls()` to verify render inputs.
pub struct StubContentRenderPort {
    calls: Arc<Mutex<Vec<RenderInput>>>,
    response: Result<RenderedOutput, RenderError>,
}

impl StubContentRenderPort {
    pub fn new() -> Self {
        Self {
            calls: Arc::new(Mutex::new(Vec::new())),
            response: Ok(RenderedOutput {
                html: String::new(),
                degraded_blocks: Vec::new(),
            }),
        }
    }

    pub fn with_response(response: Result<RenderedOutput, RenderError>) -> Self {
        Self {
            calls: Arc::new(Mutex::new(Vec::new())),
            response,
        }
    }

    pub fn calls(&self) -> Vec<RenderInput> {
        self.calls.lock().clone()
    }
}

impl Default for StubContentRenderPort {
    fn default() -> Self {
        Self::new()
    }
}

impl ContentRenderPort for StubContentRenderPort {
    fn render(&self, input: RenderInput) -> Result<RenderedOutput, RenderError> {
        self.calls.lock().push(input);
        self.response.clone()
    }
}
