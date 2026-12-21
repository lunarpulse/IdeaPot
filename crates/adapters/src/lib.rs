// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! IdeaPot adapters — ONE feature-gated crate.
//!
//! Dependencies: `application`(ports) + `kernel` + `wire` (NOT `domain`).
//! Each adapter family is a feature-gated module.

pub mod auth;
pub mod cursor;
pub mod determinism;
pub mod event_wire;
pub mod input_budget_file;
pub mod ledger_codec;

#[cfg(any(feature = "pg", feature = "turso"))]
pub mod legacy_identity;

#[cfg(any(feature = "turso", feature = "s3"))]
mod offload;

#[cfg(feature = "turso")]
pub mod turso;

#[cfg(feature = "pg")]
pub mod changefeed;

#[cfg(feature = "anchoring")]
pub mod anchoring;

#[cfg(feature = "signing_key")]
pub mod signing_key;

#[cfg(feature = "llm")]
pub mod llm;

#[cfg(feature = "sandbox")]
pub mod sandbox;

#[cfg(feature = "local_fs")]
pub mod local_file;

#[cfg(feature = "local_fs")]
pub mod local_blob;

#[cfg(feature = "s3")]
pub mod s3_blob;

#[cfg(feature = "s3")]
pub mod recovery_s3;

#[cfg(all(test, feature = "turso", feature = "s3"))]
mod serve_thread_independence;

#[cfg(all(feature = "local_fs", feature = "s3"))]
pub mod blob_backend;

#[cfg(feature = "pg")]
pub mod pg;

#[cfg(feature = "pg")]
pub mod presence;

#[cfg(feature = "render")]
pub mod render;

#[cfg(feature = "extract")]
pub mod extraction;

#[cfg(feature = "connector")]
pub mod connector;
