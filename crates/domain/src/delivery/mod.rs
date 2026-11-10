// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! External handoff of topic context (S-10): the closed set of items a
//! current topic member may choose for an external agent, why an item is left
//! out of a bundle, and the limits of one preview.
//!
//! This module has no events, no state and no stream: external sharing is a
//! derived judgement of one request (see `access::external_share_decision`),
//! never a recorded fact. Seeing an item inside the topic is a necessary
//! condition, never a sufficient one. A later story that records an export
//! adds its events here.
mod model;

pub use model::*;
