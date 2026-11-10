// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! External handoff of topic context (S-10): the closed set of items a
//! current topic member may choose for an external agent, why an item is left
//! out of a bundle, the limits of one preview, and the two facts a delivery
//! records.
//!
//! A preview records nothing: external sharing is a derived judgement of one
//! request (see `access::external_share_decision`), never a recorded fact.
//! Seeing an item inside the topic is a necessary condition, never a
//! sufficient one.
//!
//! Exporting and delivering are two separate facts on the topic's own
//! delivery stream (`delivery_stream_id`), never on the topic stream:
//! recording either never moves the topic version, the agreement, the
//! official content or any concept. `HandoffExported` says a bundle passed
//! the judgement again and its bytes were returned to the exporting member;
//! `HandoffDeliveryConfirmed` is a member's later statement that they gave
//! that exact export to the recipient. The product never sends a bundle and
//! never learns whether it arrived. The event holds the digest of the bytes,
//! the items and versions, the recorded inputs and `ContentRef`s of the
//! target, the purpose and the bundle text (AD-4), never a text.
mod decide;
mod events;
mod model;
mod state;

pub use decide::*;
pub use events::*;
pub use model::*;
pub use state::*;
