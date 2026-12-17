// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! In-memory test-kit fakes for port traits (D32).
//!
//! Feature-gated under `test-kit`. These fakes are used by unit/integration
//! tests that don't need a real Postgres database.
//!
//! The hash-chain is NOT computed in fakes; the port interface does not expose
//! `event_hash`/`prev_hash`. Hash-chain correctness is a Pg-only integration concern.

pub mod acquisition_stub;
pub mod authorization_filter_stub;
pub mod blob_memory;
pub mod change_feed_stub;
pub mod commit_memory;
pub mod conformance;
pub mod connector_stub;
pub mod delivery_fault_stub;
pub mod determinism_fakes;
pub mod extraction_stub;
pub mod fakes;
pub mod identity_stub;
pub mod inspection;
pub mod log_capture;
pub mod model_input;
pub mod notification_reads;
pub mod notification_stub;
pub mod panic_adapters;
pub mod presence_stub;
pub mod projection_fakes;
pub mod realtime_reader_stub;
pub mod recovery_memory;
pub mod recovery_replay_scenario;
pub mod relation_fixture;
pub mod render_stub;
pub mod retention_memory;
