// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::super::observe;
use super::super::topic_command::{member_snapshot, person, topic_command_key};
use super::super::workbench::WorkbenchError;
use super::digest::{delivery_digest, export_digest};
use super::read::{judge_handoff, Judgement};
use super::redelivery::{redelivery_error, same_target};
use super::{
    fold_delivery, invalid, purpose, selection_changed, selections, target,
    ConfirmHandoffDeliveryRequest, ExportHandoffRequest, HandoffDeliveryReceipt,
    HandoffExportReceipt, HandoffPorts, Refusal, NOT_HUMAN_DELIVERY, NOT_HUMAN_EXPORT, SERVICE,
};
use crate::{
    AccessReadPort, AccessService, CommitBatch, CommitReceipt, ContentRef, ContentWrite,
    DomainEvent, ExpectedStreamVersion, IdempotencyRecord, Principal, RecordedDomainEvent,
    TopicSnapshotGuard, Uuid, WorkbenchSnapshot,
};
use ideapot_domain::access::TopicAccessFacts;
use ideapot_domain::delivery::{
    self, decide_confirm_delivery, decide_export, decide_redelivery_link, delivery_stream_id,
    is_sha256_hex, ConfirmDelivery, DeliveryError, DeliveryEvent, ExportHandoff, LinkRedelivery,
    RedeliveryError, MAX_EXPORT_INPUTS, MICROS_PER_DAY,
};
use ideapot_kernel::hashchain::EventHeader;
use ideapot_wire::{
    HANDOFF_ALREADY_DELIVERED, HANDOFF_BUNDLE_CHANGED, HANDOFF_CONFIRM_EVERY_ITEM,
    HANDOFF_CONFIRM_FILE, HANDOFF_DELIVERED_BEFORE_EXPORT, HANDOFF_DELIVERED_IN_FUTURE,
    HANDOFF_ENTER_DELIVERY_DATE, HANDOFF_EXPORT_CHANGED, HANDOFF_NOT_ALL_INCLUDED,
    HANDOFF_PREVIEW_AGAIN, HANDOFF_TOO_LARGE,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const EXPORT_COMMAND_TYPE: &str = "ExportHandoff";
const DELIVERY_COMMAND_TYPE: &str = "ConfirmHandoffDelivery";

/// What the export receipt stores: the number and the digest, never the
/// bundle bytes; the cursor comes from the commit.
#[derive(Serialize, Deserialize)]
struct StoredExport {
    export: u64,
    bundle_sha256: String,
}

#[derive(Serialize, Deserialize)]
struct StoredDelivery {
    delivery: u64,
}

fn latest_cursor(cursor_tokens: Vec<String>) -> Result<String, WorkbenchError> {
    cursor_tokens
        .into_iter()
        .last()
        .ok_or(WorkbenchError::Unavailable)
}

/// The domain refusal of an export in the member's words. Only a refusal the
/// application's own checks cannot already have caught reaches here, so
/// anything but the limits is a fault of the judgement, never of the member.
fn export_error(error: DeliveryError) -> WorkbenchError {
    match error {
        DeliveryError::NotMember => WorkbenchError::NotFound,
        DeliveryError::TooManyInputs => invalid(HANDOFF_TOO_LARGE),
        _ => WorkbenchError::Unavailable,
    }
}

/// The domain refusal of a delivery statement in the member's words;
/// `previous` is the export the delivered one re-delivers, when it does.
fn delivery_error(error: DeliveryError, previous: Option<u64>) -> WorkbenchError {
    match error {
        DeliveryError::NotMember => WorkbenchError::NotFound,
        DeliveryError::UnknownExport => invalid(HANDOFF_EXPORT_CHANGED),
        DeliveryError::AlreadyDelivered => invalid(HANDOFF_ALREADY_DELIVERED),
        DeliveryError::DeliveredInFuture => invalid(HANDOFF_DELIVERED_IN_FUTURE),
        DeliveryError::DeliveredBeforeExport => invalid(HANDOFF_DELIVERED_BEFORE_EXPORT),
        DeliveryError::InvalidDate => invalid(HANDOFF_ENTER_DELIVERY_DATE),
        DeliveryError::Redelivery(RedeliveryError::AlreadyRedelivered) => previous
            .map_or(WorkbenchError::Unavailable, |previous| {
                redelivery_error(previous, error)
            }),
        _ => WorkbenchError::Unavailable,
    }
}

/// One event of the delivery stream, recorded by `principal` at `recorded_at`
/// under the command's key.
fn recorded_event(
    ports: &HandoffPorts<'_>,
    principal: &Principal,
    key: Uuid,
    recorded_at: i64,
    event: DeliveryEvent,
) -> RecordedDomainEvent {
    let stream_id = delivery_stream_id(event.topic_id());
    let event = DomainEvent::Delivery(event);
    RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: ports.ids.next_event_id(),
            causation_id: key,
            correlation_id: key,
            actor: principal.actor.clone(),
            recorded_at,
            stream_id,
            payload: crate::canonicalize(&event),
        },
        event,
    }
}

/// The checks between the judgement and the decision, in their order: every
/// chosen item allowed and a bundle built, the recorded inputs within the
/// limit, then the rebuilt digest equal to the one the member previewed.
fn exportable(judged: &Judgement, submitted_sha256: &str) -> Result<(), WorkbenchError> {
    match &judged.bundle {
        Some(_) if judged.all_allowed => {}
        _ => return Err(invalid(HANDOFF_NOT_ALL_INCLUDED)),
    }
    if judged.inputs.len() > MAX_EXPORT_INPUTS {
        return Err(invalid(HANDOFF_TOO_LARGE));
    }
    if judged
        .bundle
        .as_ref()
        .is_some_and(|bundle| bundle.sha256 != submitted_sha256)
    {
        return Err(invalid(HANDOFF_BUNDLE_CHANGED));
    }
    Ok(())
}

/// Whether a retried export may hand back its bytes: one light access
/// recheck after the judgement. A member removed meanwhile is `not found`;
/// a topic or ledger that moved since the snapshot, or a recheck that could
/// not be read, withholds the bytes (the recorded receipt still comes back).
async fn bytes_still_current(
    ports: &HandoffPorts<'_>,
    principal_id: Uuid,
    snapshot: &WorkbenchSnapshot,
) -> Result<bool, WorkbenchError> {
    let Ok(recheck) = ports
        .access
        .topic_access_snapshot(snapshot.access.facts.topic_id)
        .await
    else {
        return Ok(false);
    };
    let recheck = recheck.ok_or(WorkbenchError::NotFound)?;
    let decision = AccessService::<dyn AccessReadPort>::topic_decision(principal_id, &recheck);
    if !decision.allowed {
        return Err(WorkbenchError::NotFound);
    }
    Ok(decision.topic_version == snapshot.access.facts.version
        && decision.authorization_position == snapshot.access.authorization_position)
}

/// Exports one previewed bundle and returns its exact bytes.
///
/// Order: person check, the raw input checks (target, purpose and items as the
/// preview words them, then the bundle digest's shape, then the confirmation
/// of every item, then an earlier export number of zero; no port call),
/// `topic_command_key` and the request digest (extended by the earlier export
/// number of a re-delivery, so the same command id with another value is a
/// `Conflict`),
/// the command guard with the one member snapshot (`not found` for a
/// non-member, a removed member and a missing topic), and only then an
/// idempotent replay, so a retry by a removed member is refused. On a replay
/// the stored number and digest come back, with the bytes only when the same
/// judgement on today's snapshot builds exactly the recorded bytes and one
/// light access recheck finds nothing changed since; a refusal or a failed
/// read of that judgement only withholds the bytes. Otherwise,
/// on the same snapshot, the one judgement the preview uses
/// ([`judge_handoff`]): a chosen item that is not allowed or an empty bundle
/// is `NotAllIncluded` with nothing recorded, a bundle over the limits is the
/// one `Invalid`, a rebuilt digest unlike the submitted one is `Changed`; then
/// for a re-delivery the target text is read from the earlier export and
/// compared byte for byte with the request's own (untrimmed) target, then the
/// domain decisions ([`decide_export`], and [`decide_redelivery_link`]: the
/// earlier export is delivered, no export linked to it is delivered yet, the
/// target matches) and one atomic batch: the target, the purpose and the
/// bundle text (`ContentWrite`), one `HandoffExported` on the delivery stream,
/// for a re-delivery one `HandoffRedeliveryLinked` right after it, and the
/// receipt. The batch declares the topic, delivery and every stream
/// the judgement read, and the topic-wide snapshot guard, so a share, a
/// withdrawal, a member change or any other record of the topic after the
/// judgement is a `Conflict` and nothing is recorded or returned.
pub async fn export_handoff(
    ports: &HandoffPorts<'_>,
    principal: &Principal,
    request: ExportHandoffRequest,
) -> Result<HandoffExportReceipt, WorkbenchError> {
    let topic_id = request.topic_id;
    observe::command(
        SERVICE,
        EXPORT_COMMAND_TYPE,
        topic_id,
        export_inner(ports, principal, request),
    )
    .await
}

async fn export_inner(
    ports: &HandoffPorts<'_>,
    principal: &Principal,
    request: ExportHandoffRequest,
) -> Result<(HandoffExportReceipt, bool), WorkbenchError> {
    let principal_id = person(principal, NOT_HUMAN_EXPORT)?;
    let target = target(&request.target)?;
    let purpose = purpose(&request.purpose)?;
    let selections = selections(&request.items)?;
    if !is_sha256_hex(&request.bundle_sha256) {
        return Err(invalid(HANDOFF_PREVIEW_AGAIN));
    }
    if selections.iter().any(|selection| !selection.confirmed) {
        return Err(invalid(HANDOFF_CONFIRM_EVERY_ITEM));
    }
    if request.redelivers == Some(0) {
        return Err(selection_changed());
    }
    let topic_id = request.topic_id;
    let key = topic_command_key(
        principal_id,
        EXPORT_COMMAND_TYPE,
        topic_id,
        request.command_id,
    );
    let digest = export_digest(
        topic_id,
        &target,
        &purpose,
        &selections,
        &request.bundle_sha256,
        request.redelivers,
    );
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    // Authorized above, so a replay is served only to a current member.
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        let stored_export: StoredExport = serde_json::from_slice(&stored.result_bytes)
            .map_err(|_| WorkbenchError::Unavailable)?;
        let cursor = latest_cursor(stored.cursor_tokens)?;
        // The bytes come back only when today's judgement reproduces them
        // and nothing changed before they leave. A refusal of the judgement
        // or a failed read only withholds them: the export is recorded and
        // its receipt is what the member is owed.
        let rebuilt = match judge_handoff(
            principal_id,
            &snapshot,
            ports.content,
            target,
            purpose,
            &selections,
        )
        .await
        {
            Ok(judged) => judged
                .bundle
                .filter(|bundle| judged.all_allowed && bundle.sha256 == stored_export.bundle_sha256)
                .map(|bundle| bundle.json),
            Err(_) => None,
        };
        let bundle_json = match rebuilt {
            Some(json) => bytes_still_current(ports, principal_id, &snapshot)
                .await?
                .then_some(json),
            None => None,
        };
        return Ok((
            HandoffExportReceipt {
                export: stored_export.export,
                bundle_sha256: stored_export.bundle_sha256,
                bundle_json,
                cursor,
            },
            true,
        ));
    }
    let facts: &TopicAccessFacts = &snapshot.access.facts;
    let state = fold_delivery(&snapshot)?;
    let judged = judge_handoff(
        principal_id,
        &snapshot,
        ports.content,
        target.clone(),
        purpose.clone(),
        &selections,
    )
    .await
    .map_err(|refusal| match refusal {
        // An item that no longer names anything and one resting on a source
        // not written for every member are the same refusal.
        Refusal::SelectionChanged => invalid(HANDOFF_NOT_ALL_INCLUDED),
        Refusal::Failed(error) => error,
    })?;
    exportable(&judged, &request.bundle_sha256)?;
    let bundle = judged.bundle.ok_or(WorkbenchError::Unavailable)?;

    let bundle_ref = ContentRef {
        content_id: ports.ids.next_uuid(),
        version: 1,
    };
    let target_ref = ContentRef {
        content_id: ports.ids.next_uuid(),
        version: 1,
    };
    let purpose_ref = ContentRef {
        content_id: ports.ids.next_uuid(),
        version: 1,
    };
    let target_matches = match request.redelivers {
        Some(previous) => same_target(ports.content, &state, previous, &request.target).await?,
        None => false,
    };
    let exported = decide_export(
        facts,
        &state,
        ExportHandoff {
            topic_id,
            exported_by: principal_id,
            schema_version: delivery::EXPORT_SCHEMA_VERSION,
            bundle_sha256: bundle.sha256.clone(),
            bundle: bundle_ref.clone(),
            target: target_ref.clone(),
            purpose: purpose_ref.clone(),
            items: judged.items,
            inputs: judged.inputs,
        },
    )
    .map_err(export_error)?;
    let number = exported.export;
    let linked = match request.redelivers {
        Some(previous) => Some(
            decide_redelivery_link(
                facts,
                &state,
                LinkRedelivery {
                    topic_id,
                    linked_by: principal_id,
                    previous_export: previous,
                    export: number,
                    target_matches,
                },
            )
            .map_err(|error| redelivery_error(previous, error))?,
        ),
        None => None,
    };

    let delivery_stream = delivery_stream_id(topic_id);
    let mut expected = BTreeMap::new();
    expected.insert(topic_id, facts.version);
    expected.insert(delivery_stream, state.version);
    for (stream, version) in &judged.streams {
        expected.entry(*stream).or_insert(*version);
    }
    let recorded_at = ports.clock.now_micros();
    let mut events = vec![recorded_event(
        ports,
        principal,
        key.key,
        recorded_at,
        DeliveryEvent::HandoffExported(exported),
    )];
    // The link follows its export in the same atomic batch, so an export
    // that re-delivers can never be recorded without it, or the reverse.
    if let Some(linked) = linked {
        events.push(recorded_event(
            ports,
            principal,
            key.key,
            recorded_at,
            DeliveryEvent::HandoffRedeliveryLinked(linked),
        ));
    }
    let result_bytes = serde_json::to_vec(&StoredExport {
        export: number,
        bundle_sha256: bundle.sha256.clone(),
    })
    .map_err(|_| WorkbenchError::Unavailable)?;
    let committed: CommitReceipt = ports
        .commit
        .commit(CommitBatch {
            topic_guard: Some(TopicSnapshotGuard::for_topic(
                topic_id,
                snapshot.access.authorization_position,
            )),
            expected_versions: expected
                .into_iter()
                .map(|(stream_id, version)| ExpectedStreamVersion { stream_id, version })
                .collect(),
            events,
            content_writes: vec![
                ContentWrite {
                    reference: target_ref,
                    body: target,
                },
                ContentWrite {
                    reference: purpose_ref,
                    body: purpose,
                },
                ContentWrite {
                    reference: bundle_ref,
                    body: bundle.json.clone(),
                },
            ],
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes,
            },
        })
        .await?;
    let cursor = latest_cursor(committed.cursor_tokens)?;
    Ok((
        HandoffExportReceipt {
            export: number,
            bundle_sha256: bundle.sha256,
            bundle_json: Some(bundle.json),
            cursor,
        },
        false,
    ))
}

/// States that a member gave one exported file to its recipient.
///
/// Order: person check, the raw input checks (an export number, a delivery
/// date that is a UTC midnight, the acknowledgement; no port call),
/// `topic_command_key` and the request digest, the command guard with one
/// member snapshot (`not found` for a non-member), an idempotent replay
/// served only after that authorization, the delivery stream folded from the
/// same snapshot, the domain decision (the export, no earlier delivery of it,
/// the date against today and against the day of the export) and one batch:
/// one `HandoffDeliveryConfirmed` and the receipt. The items are not judged
/// again: the bytes left when they were exported, and refusing the statement
/// of an earlier delivery because something was withdrawn since would hide a
/// real disclosure. The batch declares the topic and delivery streams; the
/// topic stream version also catches a member removed meanwhile.
pub async fn confirm_handoff_delivery(
    ports: &HandoffPorts<'_>,
    principal: &Principal,
    request: ConfirmHandoffDeliveryRequest,
) -> Result<HandoffDeliveryReceipt, WorkbenchError> {
    let topic_id = request.topic_id;
    observe::command(
        SERVICE,
        DELIVERY_COMMAND_TYPE,
        topic_id,
        confirm_inner(ports, principal, request),
    )
    .await
}

async fn confirm_inner(
    ports: &HandoffPorts<'_>,
    principal: &Principal,
    request: ConfirmHandoffDeliveryRequest,
) -> Result<(HandoffDeliveryReceipt, bool), WorkbenchError> {
    let principal_id = person(principal, NOT_HUMAN_DELIVERY)?;
    if request.export == 0 {
        return Err(invalid(HANDOFF_EXPORT_CHANGED));
    }
    if request.delivered_on_micros <= 0 || request.delivered_on_micros % MICROS_PER_DAY != 0 {
        return Err(invalid(HANDOFF_ENTER_DELIVERY_DATE));
    }
    if !request.acknowledged {
        return Err(invalid(HANDOFF_CONFIRM_FILE));
    }
    let topic_id = request.topic_id;
    let key = topic_command_key(
        principal_id,
        DELIVERY_COMMAND_TYPE,
        topic_id,
        request.command_id,
    );
    let digest = delivery_digest(
        topic_id,
        request.export,
        request.delivered_on_micros,
        request.acknowledged,
    );
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        let stored_delivery: StoredDelivery = serde_json::from_slice(&stored.result_bytes)
            .map_err(|_| WorkbenchError::Unavailable)?;
        return Ok((
            HandoffDeliveryReceipt {
                delivery: stored_delivery.delivery,
                cursor: latest_cursor(stored.cursor_tokens)?,
            },
            true,
        ));
    }
    let facts = &snapshot.access.facts;
    let state = fold_delivery(&snapshot)?;
    let now = ports.clock.now_micros();
    let earlier = state
        .export(request.export)
        .and_then(|record| record.previous_export);
    let confirmed = decide_confirm_delivery(
        facts,
        &state,
        ConfirmDelivery {
            topic_id,
            confirmed_by: principal_id,
            export: request.export,
            delivered_on_micros: request.delivered_on_micros,
            recorded_at_micros: now,
        },
    )
    .map_err(|error| delivery_error(error, earlier))?;
    let number = confirmed.delivery;

    let delivery_stream = delivery_stream_id(topic_id);
    let event = DomainEvent::Delivery(DeliveryEvent::HandoffDeliveryConfirmed(confirmed));
    let recorded = RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: ports.ids.next_event_id(),
            causation_id: key.key,
            correlation_id: key.key,
            actor: principal.actor.clone(),
            recorded_at: now,
            stream_id: delivery_stream,
            payload: crate::canonicalize(&event),
        },
        event,
    };
    let result_bytes = serde_json::to_vec(&StoredDelivery { delivery: number })
        .map_err(|_| WorkbenchError::Unavailable)?;
    let committed: CommitReceipt = ports
        .commit
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: [(topic_id, facts.version), (delivery_stream, state.version)]
                .into_iter()
                .map(|(stream_id, version)| ExpectedStreamVersion { stream_id, version })
                .collect(),
            events: vec![recorded],
            content_writes: Vec::new(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes,
            },
        })
        .await?;
    Ok((
        HandoffDeliveryReceipt {
            delivery: number,
            cursor: latest_cursor(committed.cursor_tokens)?,
        },
        false,
    ))
}

#[cfg(test)]
mod tests {
    use super::super::read::Bundled;
    use super::*;
    use ideapot_domain::delivery::ExportInput;

    const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn judged(all_allowed: bool, bundle: bool, inputs: usize) -> Judgement {
        Judgement {
            topic_version: 3,
            included: Vec::new(),
            excluded: Vec::new(),
            all_allowed,
            bundle: bundle.then(|| Bundled {
                json: "{}".into(),
                sha256: SHA.into(),
            }),
            items: Vec::new(),
            inputs: (0..inputs)
                .map(|n| ExportInput {
                    event_id: Uuid::from_u128(n as u128 + 1),
                    content: None,
                })
                .collect(),
            streams: BTreeMap::new(),
        }
    }

    #[test]
    fn the_export_checks_refuse_in_their_order() {
        assert_eq!(exportable(&judged(true, true, 1), SHA), Ok(()));
        assert_eq!(
            exportable(&judged(true, true, MAX_EXPORT_INPUTS), SHA),
            Ok(()),
            "the limit itself is allowed"
        );
        assert_eq!(
            exportable(&judged(true, true, MAX_EXPORT_INPUTS + 1), SHA),
            Err(invalid(HANDOFF_TOO_LARGE))
        );
        // A refused item comes first, then the limit, then the digest.
        assert_eq!(
            exportable(&judged(false, true, MAX_EXPORT_INPUTS + 1), "x"),
            Err(invalid(HANDOFF_NOT_ALL_INCLUDED))
        );
        assert_eq!(
            exportable(&judged(true, false, 0), SHA),
            Err(invalid(HANDOFF_NOT_ALL_INCLUDED))
        );
        assert_eq!(
            exportable(&judged(true, true, MAX_EXPORT_INPUTS + 1), "x"),
            Err(invalid(HANDOFF_TOO_LARGE))
        );
        assert_eq!(
            exportable(&judged(true, true, 1), &SHA.replace('0', "f")),
            Err(invalid(HANDOFF_BUNDLE_CHANGED))
        );
        assert_eq!(
            HANDOFF_TOO_LARGE,
            "The bundle is too large. Choose fewer items."
        );
    }
}
