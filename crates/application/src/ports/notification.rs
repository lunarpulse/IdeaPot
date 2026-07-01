// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! NotificationPort — the data-driven notification payload contract.
//!
//! Defined once in E1 (1.5b) as a seam. The payload is data-driven
//! (`kind` + structured body): new notification kinds are additive DATA,
//! never code changes to this port. E3/E8/E11 notify without re-opening
//! the port.
//!
//! Scope: this story defines the PAYLOAD CONTRACT only — `NotificationKind`,
//! `NotificationBody`, `FieldValue`, `NotificationPayload`, the `DeliveryStatus`
//! states (as types), the `NotificationPort` trait, and the error type.
//! The delivery-status FSM, the real adapter (`adapters/notify`), the
//! `DeliveryFaultPort`, and the conformance suite are built at the first
//! consumer (Story 3.5).
//!
//! NounPort shorthand per CONVENTIONS.md Pattern-6.

use std::collections::BTreeMap;

use async_trait::async_trait;

/// Notification kind identifier — an opaque string discriminator.
///
/// New kinds are additive data, NOT enum variants. Any epic can construct
/// a `NotificationKind` without editing this file. Examples of kinds that
/// later epics will define:
/// - E3: `"item_awaiting_response"`, `"delivery_receipt"`
/// - E8: `"lazy_consensus_pending"`, `"lazy_consensus_passed"`
/// - E11: `"session_config_changed"`, `"cost_ceiling_reached"`
///
/// This is the key design: the port is agnostic to the kind value.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NotificationKind(String);

impl NotificationKind {
    pub fn new(kind: impl Into<String>) -> Self {
        Self(kind.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for NotificationKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// A typed value in a notification body.
///
/// Covers the primitive types needed for structured notification data.
/// Adapters translate these to their transport format (JSON, protobuf, etc.).
///
/// Composite types (List, Map) are excluded by design: notifications are
/// atomic per-recipient events. Aggregation of multiple notifications is a
/// read-side concern (Story 3.6 inbox / "While You Slept" recap).
/// Timestamps are `Integer(epoch_ms)` per D3/D9/D36. Float is excluded
/// per D11. Adding a variant later is a compatible change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldValue {
    Text(String),
    Integer(i64),
    Bool(bool),
}

impl From<&str> for FieldValue {
    fn from(value: &str) -> Self {
        Self::Text(value.to_string())
    }
}

impl From<String> for FieldValue {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<i64> for FieldValue {
    fn from(value: i64) -> Self {
        Self::Integer(value)
    }
}

impl From<bool> for FieldValue {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

/// Structured notification body — a map of string keys to typed values.
///
/// The body content is defined per-kind by the producing epic, not by the port.
/// The port (and its adapters) treat the body as opaque structured data.
///
/// `BTreeMap` gives deterministic iteration order (keys sorted) per Pattern-1,
/// preventing test flakiness and consistent with the project's determinism
/// discipline.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NotificationBody {
    fields: BTreeMap<String, FieldValue>,
}

impl NotificationBody {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_field(mut self, key: impl Into<String>, value: FieldValue) -> Self {
        self.fields.insert(key.into(), value);
        self
    }

    pub fn get(&self, key: &str) -> Option<&FieldValue> {
        self.fields.get(key)
    }

    pub fn fields(&self) -> &BTreeMap<String, FieldValue> {
        &self.fields
    }

    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }
}

/// Data-driven notification payload.
///
/// The combination of `kind` + `body` expresses any notification type
/// without editing the port trait. The port is agnostic to the kind value
/// and body content — it routes and delivers the payload as-is.
///
/// Architecture D55: the delivery-status FSM (`Queued → Sent → Delivered →
/// Confirmed → Failed`) is the adapter's concern (Story 3.5). This story
/// defines only the payload contract and the status types.
///
/// `recipient_id` is a stable actor identifier as returned by `IdentityPort`
/// (not an email address, display name, or push token). The adapter resolves
/// this ID to a delivery target. Singular (not `Vec`) because D9 requires
/// per-member delivery tracking — broadcast is the caller's loop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationPayload {
    pub kind: NotificationKind,
    pub body: NotificationBody,
    pub recipient_id: String,
}

/// Delivery status FSM states.
///
/// Architecture D55 + Port-Signature Discipline: `Ok(())` ≠ delivered.
/// Only `Confirmed` (an inbound positive ack from the recipient)
/// satisfies the D9 "silence ≠ yes" consent gate for lazy-consensus.
///
/// The FSM transitions and fault injection are built in Story 3.5.
/// This story defines the states as types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeliveryStatus {
    Queued,
    Sent,
    Delivered,
    Confirmed,
    Failed,
}

impl std::fmt::Display for DeliveryStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let label = match self {
            Self::Queued => "queued",
            Self::Sent => "sent",
            Self::Delivered => "delivered",
            Self::Confirmed => "confirmed",
            Self::Failed => "failed",
        };
        f.write_str(label)
    }
}

/// Error type for notification operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotificationError {
    /// The notification could not be queued (transport failure, etc.).
    QueueFailed(String),
}

impl std::fmt::Display for NotificationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::QueueFailed(reason) => write!(f, "notification queue failed: {reason}"),
        }
    }
}

impl std::error::Error for NotificationError {}

/// Port for delivering notifications with delivery tracking.
///
/// The port is agnostic to notification kinds — it accepts any
/// `NotificationPayload` and returns the **initial** `DeliveryStatus`
/// (typically `Queued`). Delivery progression (`Queued → Sent →
/// Delivered → Confirmed`) is tracked by the adapter and surfaced as
/// domain events (`DeliveryConfirmed` / `DeliveryFailed`) to the ledger
/// (Pattern 3 — never live state). The lazy-consensus fold reads those
/// events; it never re-queries this port for current status. Do NOT add
/// a `check_status()` method — that would violate Pattern 3.
///
/// Architecture D55: the delivery-status FSM is the adapter's concern.
/// Story 3.5 builds the real adapter with the FSM, `DeliveryFaultPort`,
/// and the conformance suite. Until then, the testkit stub records calls.
///
/// Port-Signature Discipline: the return type is `DeliveryStatus`, NOT
/// `Ok(())`. The adapter must surface whether the notification was queued,
/// sent, or failed — `Ok(())` would hide the delivery semantics that D9
/// lazy-consensus depends on.
#[async_trait]
pub trait NotificationPort: Send + Sync {
    async fn notify(
        &self,
        payload: NotificationPayload,
    ) -> Result<DeliveryStatus, NotificationError>;
}
