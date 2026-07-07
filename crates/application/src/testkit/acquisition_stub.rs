// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! In-memory fake for `AcquisitionPort`.
//!
//! Returns pre-configured content for tests, avoiding filesystem I/O.

use std::collections::BTreeMap;

use async_trait::async_trait;

use crate::ports::acquisition::{
    AcquiredContent, AcquisitionError, AcquisitionPort, AcquisitionRequest,
};
use ideapot_kernel::canonical::Hash;

/// In-memory fake acquisition port.
#[derive(Debug, Clone)]
pub struct AcquisitionStub {
    content: Result<AcquiredContent, AcquisitionError>,
}

impl AcquisitionStub {
    /// Create a stub that always returns the given content.
    pub fn new(content: AcquiredContent) -> Self {
        Self {
            content: Ok(content),
        }
    }

    /// Create a stub that always returns the given error.
    pub fn with_error(error: AcquisitionError) -> Self {
        Self {
            content: Err(error),
        }
    }

    /// Convenience factory for a successful acquisition with the given body.
    pub fn with_body_and_hash(body: &str, content_hash: Hash) -> Self {
        Self::new(AcquiredContent {
            raw_bytes: body.as_bytes().to_vec(),
            content_hash,
            metadata: BTreeMap::new(),
            markdown_body: body.to_owned(),
        })
    }
}

#[async_trait]
impl AcquisitionPort for AcquisitionStub {
    async fn acquire(
        &self,
        _source: AcquisitionRequest,
    ) -> Result<AcquiredContent, AcquisitionError> {
        self.content.clone()
    }
}
