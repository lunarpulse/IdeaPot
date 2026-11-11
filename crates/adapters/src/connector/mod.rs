// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Online-source adapters (epic 11): the guarded web fetcher and, for the
//! test-kit and adapter tests only, an in-process fake source.
//!
//! Nothing here logs, traces or formats an address, header, status or body.

pub mod address;
pub mod web;

#[cfg(feature = "connector-fake")]
pub mod fake;

pub use web::WebFetcher;
