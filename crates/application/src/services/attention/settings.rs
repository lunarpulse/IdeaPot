// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The viewer's own notification settings and read marks, written to their own stream.

use std::collections::BTreeSet;

use ideapot_domain::notification::{
    decide_mark_read, decide_set_delivery, notification_preferences_stream_id, AttentionItemKey,
    NotificationDelivery,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{NotificationDeliveryWire, NotificationSettingsWire};

use super::{
    human_id, load_preferences, settings_wire, AttentionCommandPorts, AttentionError,
    AttentionReadPorts, AttentionService,
};
use crate::{
    CommitBatch, DomainEvent, EventHeader, ExpectedStreamVersion, IdempotencyKey,
    IdempotencyRecord, LedgerReaderPort, Principal, RecordedDomainEvent, Uuid,
};
use ideapot_domain::notification::NotificationEvent;

pub(super) fn delivery_wire(delivery: NotificationDelivery) -> NotificationDeliveryWire {
    match delivery {
        NotificationDelivery::Immediate => NotificationDeliveryWire::Immediate,
        NotificationDelivery::DailySummary => NotificationDeliveryWire::DailySummary,
    }
}

fn delivery_domain(delivery: NotificationDeliveryWire) -> NotificationDelivery {
    match delivery {
        NotificationDeliveryWire::Immediate => NotificationDelivery::Immediate,
        NotificationDeliveryWire::DailySummary => NotificationDelivery::DailySummary,
    }
}

/// The viewer's own settings; defaults when nothing was ever saved.
pub async fn read_notification_settings(
    ledger: &dyn LedgerReaderPort,
    principal: &Principal,
) -> Result<NotificationSettingsWire, AttentionError> {
    let person = human_id(principal)?;
    let (preferences, _) = load_preferences(ledger, person).await?;
    Ok(settings_wire(&preferences))
}

fn command_key(person: Uuid, command_type: &str, command_id: Uuid) -> IdempotencyKey {
    IdempotencyKey {
        principal_id: person,
        command_type: command_type.into(),
        scope_marker: "personal-notification-preferences".into(),
        key: command_id,
    }
}

fn record(
    ports: AttentionCommandPorts<'_>,
    principal: &Principal,
    stream_id: Uuid,
    command_id: Uuid,
    event: NotificationEvent,
) -> RecordedDomainEvent {
    let event = DomainEvent::Notification(event);
    RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: ports.ids.next_event_id(),
            causation_id: command_id,
            correlation_id: command_id,
            actor: principal.actor.clone(),
            recorded_at: ports.clock.now_micros(),
            stream_id,
            payload: crate::canonicalize(&event),
        },
        event,
    }
}

fn delivery_tag(delivery: NotificationDeliveryWire) -> u8 {
    match delivery {
        NotificationDeliveryWire::Immediate => 0,
        NotificationDeliveryWire::DailySummary => 1,
    }
}

/// Saves the viewer's own delivery choices. They apply to every topic and are
/// never a topic fact; an unchanged value records nothing.
pub async fn set_notification_settings(
    ports: AttentionCommandPorts<'_>,
    principal: &Principal,
    expert_requests: NotificationDeliveryWire,
    changes_affecting_me: NotificationDeliveryWire,
    command_id: Uuid,
) -> Result<NotificationSettingsWire, AttentionError> {
    let person = human_id(principal)?;
    let key = command_key(person, "SetNotificationSettings", command_id);
    let mut hasher = Sha256::new();
    hasher.update(b"notification-settings-v1");
    hasher.update([
        delivery_tag(expert_requests),
        delivery_tag(changes_affecting_me),
    ]);
    let digest: [u8; 32] = hasher.finalize().into();
    let _guard = ports.commit.acquire_command_guard(&key).await?;
    if ports
        .commit
        .lookup_idempotent(&key, digest)
        .await?
        .is_some()
    {
        return read_notification_settings(ports.ledger, principal).await;
    }
    let stream_id = notification_preferences_stream_id(person);
    let (preferences, version) = load_preferences(ports.ledger, person).await?;
    let event = decide_set_delivery(
        &preferences,
        person,
        delivery_domain(expert_requests),
        delivery_domain(changes_affecting_me),
    );
    ports
        .commit
        .commit(CommitBatch {
            expected_versions: vec![ExpectedStreamVersion { stream_id, version }],
            topic_guard: None,
            events: event
                .into_iter()
                .map(|event| record(ports, principal, stream_id, command_id, event))
                .collect(),
            content_writes: Vec::new(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes: Vec::new(),
            },
        })
        .await?;
    read_notification_settings(ports.ledger, principal).await
}

/// Marks items of the viewer's current list as read. Reading never removes an
/// item. A key that is not in the list the viewer would get now (another
/// member's, unknown, or no longer present) is `NotFound`, all alike, and
/// nothing is written. The topics read only filter keys: their versions are not
/// declared, but the viewer's own stream version is.
pub async fn mark_attention_read(
    ports: AttentionCommandPorts<'_>,
    reads: AttentionReadPorts<'_>,
    principal: &Principal,
    scope: Option<Uuid>,
    keys: Vec<String>,
    command_id: Uuid,
) -> Result<(), AttentionError> {
    let person = human_id(principal)?;
    let invalid = || {
        AttentionError::Invalid(ideapot_wire::MessageCodeWire::Choose {
            field: ideapot_wire::RefusalFieldWire::AttentionItem,
        })
    };
    let mut requested = BTreeSet::new();
    for text in &keys {
        requested.insert(AttentionItemKey::parse_hex(text).ok_or_else(invalid)?);
    }
    if requested.is_empty() {
        return Err(invalid());
    }
    let key = command_key(person, "MarkAttentionRead", command_id);
    let mut hasher = Sha256::new();
    hasher.update(b"attention-read-v1");
    match scope {
        None => hasher.update([0u8]),
        Some(topic) => {
            hasher.update([1u8]);
            hasher.update(topic.as_bytes());
        }
    }
    for requested_key in &requested {
        hasher.update(requested_key.0);
    }
    let digest: [u8; 32] = hasher.finalize().into();
    let _guard = ports.commit.acquire_command_guard(&key).await?;
    if ports
        .commit
        .lookup_idempotent(&key, digest)
        .await?
        .is_some()
    {
        return Ok(());
    }
    let (list, _) = AttentionService { ports: reads }
        .read_reflected(principal, scope)
        .await?;
    let present: BTreeSet<&str> = list
        .items
        .iter()
        .map(|item| item.item_key.as_str())
        .collect();
    if !requested
        .iter()
        .all(|requested_key| present.contains(requested_key.to_hex().as_str()))
    {
        return Err(AttentionError::NotFound);
    }
    let stream_id = notification_preferences_stream_id(person);
    let (preferences, version) = load_preferences(ports.ledger, person).await?;
    let event = decide_mark_read(&preferences, person, &requested);
    ports
        .commit
        .commit(CommitBatch {
            expected_versions: vec![ExpectedStreamVersion { stream_id, version }],
            topic_guard: None,
            events: event
                .into_iter()
                .map(|event| record(ports, principal, stream_id, command_id, event))
                .collect(),
            content_writes: Vec::new(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes: Vec::new(),
            },
        })
        .await?;
    Ok(())
}
