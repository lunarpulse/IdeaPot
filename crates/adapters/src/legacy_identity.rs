// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Legacy event-identity planning shared by the PostgreSQL and Turso upgrade
//! paths.
//!
//! Pre-2.2 writers stamped events with a process-local `u64` counter that
//! restarted at zero, so a legacy id is only meaningful together with the
//! row that carried it. The planner maps every pending row to its durable
//! UUID and resolves embedded legacy references (`used_event_ids`) against
//! the ORIGINAL event's stream, never the referencing stream. A reference is
//! rewritten only when exactly one pending row can be its source; anything
//! else is rejected so the caller rolls the whole upgrade back.

// Stored ledger metadata is open JSON shared with ledger_codec; same scoped
// allow as there.
#![allow(clippy::disallowed_types)]

use std::collections::HashMap;

use ideapot_application::MembershipResult;
use ideapot_kernel::Uuid;
use serde_json::Value;

/// Dedicated v5 namespace for the legacy u64 → UUID mapping so mapped ids can
/// never collide with `Uuid::now_v7()` production ids or other namespaces.
const LEGACY_EVENT_ID_NAMESPACE: Uuid = Uuid::from_u128(0x6f9c_21d4_3b87_4e15_9a30_5c62_8e0f_1a7d);

/// Deterministic v5 mapping for a legacy u64 event id: never collides with
/// production UUIDv7 ids and is stable across reruns.
pub fn legacy_event_uuid(stream_id: Uuid, legacy: u64) -> Uuid {
    Uuid::new_v5(
        &LEGACY_EVENT_ID_NAMESPACE,
        format!("{stream_id}:{legacy}").as_bytes(),
    )
}

/// Disambiguated mapping for legacy ids that repeat within one stream (possible
/// pre-patch: the old schema only enforced uniqueness of (stream_id,
/// stream_version)). The row's authoritative stream position is folded into the
/// v5 input so every row still gets a distinct, deterministic, restart-stable
/// UUID instead of failing at unique-index creation.
pub fn legacy_event_uuid_at_position(stream_id: Uuid, legacy: u64, stream_version: u64) -> Uuid {
    Uuid::new_v5(
        &LEGACY_EVENT_ID_NAMESPACE,
        format!("{stream_id}:{legacy}:{stream_version}").as_bytes(),
    )
}

/// One stored event row as the upgrade sees it. `event_id == None` marks a
/// pending (legacy) row; the envelope ids are the authoritative columns when
/// the backend has them.
pub(crate) struct LegacyEventRow {
    pub sequence_number: i64,
    pub stream_id: Uuid,
    pub stream_version: u64,
    pub command_id: Uuid,
    pub metadata: Value,
    pub event_id: Option<Uuid>,
    pub causation_id: Option<Uuid>,
    pub correlation_id: Option<Uuid>,
}

/// The planned identity of one row; `metadata` carries the text ids and the
/// rewritten references. `legacy_id` is set only for rows that were pending.
pub(crate) struct PlannedEvent {
    pub sequence_number: i64,
    pub event_id: Uuid,
    pub causation_id: Uuid,
    pub correlation_id: Uuid,
    pub metadata: Value,
    pub legacy_id: Option<u64>,
}

/// A committed event a stored receipt points at.
pub(crate) struct ReceiptEvent {
    pub event_id: Uuid,
    pub stream_id: Uuid,
    pub stream_version: u64,
    /// The row's legacy id when this upgrade run planned it.
    pub legacy_id: Option<u64>,
}

fn legacy_id_of(row: &LegacyEventRow) -> Result<u64, String> {
    match row.metadata.get("event_id") {
        None | Some(Value::Null) => Ok(row.stream_version),
        Some(value) => value.as_u64().ok_or_else(|| {
            format!(
                "metadata event_id is not numeric at sequence {}: {value}",
                row.sequence_number
            )
        }),
    }
}

fn envelope_id(row: &LegacyEventRow, column: Option<Uuid>, field: &str) -> Result<Uuid, String> {
    if let Some(id) = column {
        return Ok(id);
    }
    match row.metadata.get(field) {
        Some(Value::String(raw)) => raw.parse().map_err(|_| {
            format!(
                "malformed {field} at sequence {}: {raw}",
                row.sequence_number
            )
        }),
        _ => Ok(row.command_id),
    }
}

/// Plan durable identities for `rows` (any order) and return them in input
/// order. Only pending rows receive new ids and reference rewrites; current
/// rows pass through with their stored ids.
pub(crate) fn plan_legacy_identity(rows: Vec<LegacyEventRow>) -> Result<Vec<PlannedEvent>, String> {
    let legacy_ids = rows
        .iter()
        .map(|row| {
            row.event_id
                .is_none()
                .then(|| legacy_id_of(row))
                .transpose()
        })
        .collect::<Result<Vec<Option<u64>>, String>>()?;

    let mut per_stream: HashMap<(Uuid, u64), usize> = HashMap::new();
    for (row, legacy) in rows.iter().zip(&legacy_ids) {
        if let Some(legacy) = legacy {
            *per_stream.entry((row.stream_id, *legacy)).or_default() += 1;
        }
    }
    let event_ids: Vec<Uuid> = rows
        .iter()
        .zip(&legacy_ids)
        .map(|(row, legacy)| match (row.event_id, legacy) {
            (Some(id), _) => id,
            (None, Some(legacy)) if per_stream[&(row.stream_id, *legacy)] > 1 => {
                legacy_event_uuid_at_position(row.stream_id, *legacy, row.stream_version)
            }
            (None, Some(legacy)) => legacy_event_uuid(row.stream_id, *legacy),
            (None, None) => unreachable!("pending rows always carry a legacy id"),
        })
        .collect();

    // Source candidates by legacy id: (sequence, command, row index).
    let mut sources: HashMap<u64, Vec<(i64, Uuid, usize)>> = HashMap::new();
    for (index, (row, legacy)) in rows.iter().zip(&legacy_ids).enumerate() {
        if let Some(legacy) = legacy {
            sources
                .entry(*legacy)
                .or_default()
                .push((row.sequence_number, row.command_id, index));
        }
    }

    let mut planned = Vec::with_capacity(rows.len());
    for (index, row) in rows.into_iter().enumerate() {
        let causation_id = envelope_id(&row, row.causation_id, "causation_id")?;
        let correlation_id = envelope_id(&row, row.correlation_id, "correlation_id")?;
        let event_id = event_ids[index];
        let mut metadata = row.metadata;
        if legacy_ids[index].is_some() {
            if let Some(event) = metadata.get_mut("event") {
                rewrite_references(event, &mut |legacy| {
                    let matches: Vec<&(i64, Uuid, usize)> = sources
                        .get(&legacy)
                        .map(|candidates| {
                            candidates
                                .iter()
                                // The referencing row is never its own source.
                                .filter(|(sequence, command, source)| {
                                    *source != index
                                        && (*sequence < row.sequence_number
                                            || *command == row.command_id)
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    match matches.as_slice() {
                        [(_, _, source)] => Ok(event_ids[*source]),
                        [] => Err(format!(
                            "unresolvable legacy event reference {legacy} in stream {} at sequence {}: no candidate source event",
                            row.stream_id, row.sequence_number
                        )),
                        many => Err(format!(
                            "ambiguous legacy event reference {legacy} in stream {} at sequence {}: candidate sequences {:?}",
                            row.stream_id,
                            row.sequence_number,
                            many.iter().map(|(sequence, _, _)| *sequence).collect::<Vec<_>>()
                        )),
                    }
                })?;
            }
        }
        metadata["event_id"] = Value::String(event_id.to_string());
        metadata["causation_id"] = Value::String(causation_id.to_string());
        metadata["correlation_id"] = Value::String(correlation_id.to_string());
        planned.push(PlannedEvent {
            sequence_number: row.sequence_number,
            event_id,
            causation_id,
            correlation_id,
            metadata,
            legacy_id: legacy_ids[index],
        });
    }
    Ok(planned)
}

/// Rewrite numeric `used_event_ids` items (pre-patch `EventId = u64`) anywhere
/// in the stored event JSON (`AiSessionEvent::EvidenceUsed`, nested
/// `ComposeSummary.generation`).
/// Objection review links, claim-correction causes, invariant-revision causes,
/// artifact link/impact facts, sharing policy facts, reconsideration facts
/// (official record, cause and confirmation event ids), participation scope
/// objection facts (objection, party and judgment event ids), client relay
/// facts (question, statement, author and recorder ids, marked context
/// targets and their client statement cause, statement corrections with
/// their wording versions and corrector, superseded statement numbers,
/// result relays with their official record event id, versions and
/// standing) and claim interpretation citations (client statement ids and
/// wording versions) were introduced after durable UUID identities; they
/// have no historical numeric representation.
/// Only used_event_ids require legacy rewriting; embedded cause.event_id
/// references and sharing policy account identifiers remain unchanged.
fn rewrite_references(
    value: &mut Value,
    resolve: &mut dyn FnMut(u64) -> Result<Uuid, String>,
) -> Result<(), String> {
    match value {
        Value::Object(fields) => {
            for (key, value) in fields.iter_mut() {
                if key == "used_event_ids" {
                    if let Value::Array(items) = value {
                        for item in items.iter_mut() {
                            if let Some(legacy) = item.as_u64() {
                                *item = Value::String(resolve(legacy)?.to_string());
                            }
                        }
                    }
                } else {
                    rewrite_references(value, resolve)?;
                }
            }
            Ok(())
        }
        Value::Array(items) => items
            .iter_mut()
            .try_for_each(|item| rewrite_references(item, resolve)),
        _ => Ok(()),
    }
}

/// The numeric `event_id` of a pre-patch `TopicMember` receipt, or `None`
/// when the receipt already carries a UUID.
pub(crate) fn legacy_membership_receipt_id(bytes: &[u8]) -> Result<Option<u64>, String> {
    let receipt: Value = serde_json::from_slice(bytes)
        .map_err(|error| format!("malformed TopicMember receipt: {error}"))?;
    match receipt.get("event_id") {
        Some(Value::String(_)) => Ok(None),
        Some(value) => value
            .as_u64()
            .map(Some)
            .ok_or_else(|| format!("TopicMember receipt event_id is not an id: {value}")),
        None => Err("TopicMember receipt has no event_id".to_owned()),
    }
}

/// Re-encode a pre-patch `TopicMember` receipt with the durable id of the one
/// event it committed, byte-identical to the current `MembershipResult`
/// serialization. `Ok(None)` means the receipt is already current.
pub(crate) fn migrate_membership_receipt(
    bytes: &[u8],
    committed: &[ReceiptEvent],
) -> Result<Option<Vec<u8>>, String> {
    let Some(legacy) = legacy_membership_receipt_id(bytes)? else {
        return Ok(None);
    };
    let [event] = committed else {
        return Err(format!(
            "TopicMember receipt must reference exactly one committed event, found {}",
            committed.len()
        ));
    };
    let matches = match event.legacy_id {
        Some(planned) => planned == legacy,
        None => {
            event.event_id == legacy_event_uuid(event.stream_id, legacy)
                || event.event_id
                    == legacy_event_uuid_at_position(event.stream_id, legacy, event.stream_version)
        }
    };
    if !matches {
        return Err(format!(
            "TopicMember receipt event_id {legacy} does not match committed event {} in stream {}",
            event.event_id, event.stream_id
        ));
    }
    let mut receipt: Value = serde_json::from_slice(bytes)
        .map_err(|error| format!("malformed TopicMember receipt: {error}"))?;
    receipt["event_id"] = Value::String(event.event_id.to_string());
    let result: MembershipResult = serde_json::from_value(receipt)
        .map_err(|error| format!("malformed TopicMember receipt: {error}"))?;
    serde_json::to_vec(&result)
        .map(Some)
        .map_err(|error| format!("TopicMember receipt encoding failed: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(
        sequence: i64,
        stream: Uuid,
        version: u64,
        command: Uuid,
        metadata: Value,
    ) -> LegacyEventRow {
        LegacyEventRow {
            sequence_number: sequence,
            stream_id: stream,
            stream_version: version,
            command_id: command,
            metadata,
            event_id: None,
            causation_id: None,
            correlation_id: None,
        }
    }

    fn evidence(ids: Value, legacy: u64) -> Value {
        json!({ "event": { "EvidenceUsed": { "used_event_ids": ids } }, "event_id": legacy })
    }

    #[test]
    fn cross_stream_reference_maps_to_source_stream() {
        let (topic, session) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let planned = plan_legacy_identity(vec![
            row(1, topic, 1, Uuid::from_u128(10), json!({ "event_id": 5 })),
            row(2, session, 1, Uuid::from_u128(11), evidence(json!([5]), 7)),
        ])
        .unwrap();
        assert_eq!(planned[0].event_id, legacy_event_uuid(topic, 5));
        assert_eq!(
            planned[1].metadata["event"]["EvidenceUsed"]["used_event_ids"],
            json!([legacy_event_uuid(topic, 5).to_string()])
        );
        assert_eq!(planned[1].legacy_id, Some(7));
    }

    #[test]
    fn current_objection_review_and_correction_references_remain_unchanged() {
        let review = Uuid::from_u128(100);
        let event_id = Uuid::from_u128(101);
        let command = Uuid::from_u128(102);
        let payload = json!({
            "review_event_id": review,
            "cause": { "kind": "ClaimCorrected", "event_id": review }
        });
        let mut current = row(
            1,
            Uuid::from_u128(103),
            1,
            command,
            json!({
                "event": payload,
                "event_id": event_id,
                "causation_id": command,
                "correlation_id": command
            }),
        );
        current.event_id = Some(event_id);
        current.causation_id = Some(command);
        current.correlation_id = Some(command);
        let planned = plan_legacy_identity(vec![
            current,
            row(
                2,
                Uuid::from_u128(104),
                1,
                command,
                json!({
                    "event_id": 7,
                    "event": payload,
                }),
            ),
        ])
        .unwrap();
        assert_eq!(planned[0].event_id, event_id);
        assert_eq!(planned[0].metadata["event"], payload);
        assert_eq!(planned[0].legacy_id, None);
        assert_eq!(planned[1].metadata["event"], payload);
        assert_eq!(planned[1].legacy_id, Some(7));
    }

    #[test]
    fn same_batch_later_row_and_later_batch_rules() {
        let stream = Uuid::from_u128(3);
        let (batch, later) = (Uuid::from_u128(20), Uuid::from_u128(21));
        let planned = plan_legacy_identity(vec![
            row(1, stream, 1, batch, evidence(json!([9]), 8)),
            row(2, stream, 2, batch, json!({ "event_id": 9 })),
            row(3, stream, 3, later, json!({ "event_id": 9 })),
        ])
        .unwrap();
        assert_eq!(
            planned[0].metadata["event"]["EvidenceUsed"]["used_event_ids"],
            json!([planned[1].event_id.to_string()])
        );
    }

    #[test]
    fn ambiguous_and_unresolvable_references_fail() {
        let (a, b, s) = (Uuid::from_u128(4), Uuid::from_u128(5), Uuid::from_u128(6));
        let ambiguous = plan_legacy_identity(vec![
            row(1, a, 1, Uuid::from_u128(30), json!({ "event_id": 5 })),
            row(2, b, 1, Uuid::from_u128(31), json!({ "event_id": 5 })),
            row(3, s, 1, Uuid::from_u128(32), evidence(json!([5]), 7)),
        ]);
        let error = ambiguous.err().unwrap();
        assert!(
            error.contains("ambiguous") && error.contains("[1, 2]"),
            "{error}"
        );
        let missing = plan_legacy_identity(vec![row(
            1,
            s,
            1,
            Uuid::from_u128(33),
            evidence(json!([6]), 7),
        )]);
        assert!(missing.err().unwrap().contains("unresolvable"));
    }

    #[test]
    fn membership_receipt_rewrites_and_validates() {
        let (topic, member, stream) = (Uuid::from_u128(7), Uuid::from_u128(8), Uuid::from_u128(9));
        let legacy =
            serde_json::to_vec(&json!({ "topic_id": topic, "member_id": member, "event_id": 5 }))
                .unwrap();
        let event_id = legacy_event_uuid(stream, 5);
        let committed = [ReceiptEvent {
            event_id,
            stream_id: stream,
            stream_version: 1,
            legacy_id: None,
        }];
        let rewritten = migrate_membership_receipt(&legacy, &committed)
            .unwrap()
            .unwrap();
        let expected = serde_json::to_vec(&MembershipResult {
            topic_id: topic,
            member_id: member,
            event_id,
        })
        .unwrap();
        assert_eq!(rewritten, expected);
        assert_eq!(
            migrate_membership_receipt(&rewritten, &committed).unwrap(),
            None
        );
        let wrong = [ReceiptEvent {
            legacy_id: Some(6),
            ..committed[0]
        }];
        assert!(migrate_membership_receipt(&legacy, &wrong).is_err());
        assert!(migrate_membership_receipt(&legacy, &[]).is_err());
    }

    #[test]
    fn referencing_row_with_the_same_legacy_id_is_not_its_own_source() {
        // A counter restart gave the referencing row the same legacy id (5)
        // as the earlier source it references in another stream.
        let (topic, session) = (Uuid::from_u128(40), Uuid::from_u128(41));
        let planned = plan_legacy_identity(vec![
            row(1, topic, 1, Uuid::from_u128(42), json!({ "event_id": 5 })),
            row(2, session, 1, Uuid::from_u128(43), evidence(json!([5]), 5)),
        ])
        .unwrap();
        assert_eq!(
            planned[1].metadata["event"]["EvidenceUsed"]["used_event_ids"],
            json!([legacy_event_uuid(topic, 5).to_string()])
        );
    }

    fn receipt(event_id: Value) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "topic_id": Uuid::from_u128(50),
            "member_id": Uuid::from_u128(51),
            "event_id": event_id,
        }))
        .unwrap()
    }

    #[test]
    fn migrated_receipt_event_at_position_is_accepted() {
        let stream = Uuid::from_u128(52);
        let event_id = legacy_event_uuid_at_position(stream, 5, 3);
        let committed = [ReceiptEvent {
            event_id,
            stream_id: stream,
            stream_version: 3,
            legacy_id: None,
        }];
        let rewritten = migrate_membership_receipt(&receipt(json!(5)), &committed)
            .unwrap()
            .unwrap();
        let result: MembershipResult = serde_json::from_slice(&rewritten).unwrap();
        assert_eq!(result.event_id, event_id);
    }

    #[test]
    fn receipt_without_committed_event_fails() {
        let error = migrate_membership_receipt(&receipt(json!(5)), &[]).unwrap_err();
        assert!(error.contains("exactly one committed event"), "{error}");
    }

    #[test]
    fn receipt_with_missing_or_invalid_event_id_fails() {
        let missing = serde_json::to_vec(&json!({
            "topic_id": Uuid::from_u128(50),
            "member_id": Uuid::from_u128(51),
        }))
        .unwrap();
        let committed = [ReceiptEvent {
            event_id: Uuid::from_u128(53),
            stream_id: Uuid::from_u128(54),
            stream_version: 1,
            legacy_id: None,
        }];
        for bytes in [
            missing,
            receipt(json!(-1)),
            receipt(json!(1.5)),
            receipt(json!(true)),
            receipt(Value::Null),
        ] {
            assert!(
                migrate_membership_receipt(&bytes, &committed).is_err(),
                "{}",
                String::from_utf8_lossy(&bytes)
            );
        }
    }

    #[test]
    fn invariant_and_artifact_references_do_not_acquire_legacy_rewrites() {
        let source = Uuid::from_u128(80);
        let cause = json!({
            "kind": "InvariantRevised",
            "target": { "Invariant": { "id": Uuid::from_u128(81) } },
            "event_id": source
        });
        let link = json!({
            "artifact_id": Uuid::from_u128(82),
            "artifact_version": 1,
            "topic_id": Uuid::from_u128(83),
            "invariant_ids": [Uuid::from_u128(81)],
            "linked_by": Uuid::from_u128(84)
        });
        let impact = json!({
            "artifact_id": Uuid::from_u128(82),
            "artifact_version": 1,
            "topic_id": Uuid::from_u128(83),
            "invariant_id": Uuid::from_u128(81),
            "cause": cause
        });
        for original in [link, impact, json!({ "cause": cause })] {
            let mut payload = original.clone();
            rewrite_references(&mut payload, &mut |legacy| {
                Err(format!("unexpected legacy reference {legacy}"))
            })
            .unwrap();
            assert_eq!(payload, original);
        }
    }

    #[test]
    fn reconsideration_references_do_not_acquire_legacy_rewrites() {
        let cause = json!({
            "kind": "MaterialRevised",
            "target": { "Material": { "id": Uuid::from_u128(91) } },
            "event_id": Uuid::from_u128(92)
        });
        let opened = json!({ "ReconsiderationOpened": {
            "reconsideration": 1,
            "topic_id": Uuid::from_u128(90),
            "decision_id": Uuid::from_u128(93),
            "official_version": 1,
            "official_event_id": Uuid::from_u128(94),
            "agreed_topic_version": 5,
            "topic_version": 6,
            "causes": [cause]
        }});
        let closed = json!({ "ReconsiderationClosed": {
            "reconsideration": 1,
            "topic_id": Uuid::from_u128(90),
            "topic_version": 6,
            "confirmations": [
                { "member": Uuid::from_u128(95), "confirmation_id": Uuid::from_u128(96) }
            ]
        }});
        for original in [opened, closed] {
            let mut payload = json!({ "Reconsideration": original.clone() });
            rewrite_references(&mut payload, &mut |legacy| {
                Err(format!("unexpected legacy reference {legacy}"))
            })
            .unwrap();
            assert_eq!(payload, json!({ "Reconsideration": original }));
        }
    }

    #[test]
    fn scope_objection_references_do_not_acquire_legacy_rewrites() {
        let reason = json!({ "content_id": Uuid::from_u128(97), "version": 1 });
        let raised = json!({ "ScopeObjectionRaised": {
            "objection": 1,
            "objection_id": Uuid::from_u128(98),
            "topic_id": Uuid::from_u128(90),
            "topic_version": 6,
            "objector": Uuid::from_u128(95),
            "impact": reason,
            "reason": reason
        }});
        let judged = json!({ "ScopeObjectionJudged": {
            "objection": 1,
            "topic_id": Uuid::from_u128(90),
            "topic_version": 6,
            "party": Uuid::from_u128(95),
            "judgment": "Accept",
            "reason": reason
        }});
        let resolved = json!({ "ScopeObjectionResolved": {
            "objection": 1,
            "topic_id": Uuid::from_u128(90),
            "topic_version": 6,
            "outcome": "Accepted",
            "judgments": [
                { "party": Uuid::from_u128(95), "judgment_id": Uuid::from_u128(96) }
            ]
        }});
        let advanced = json!({
            "schema_version": 1,
            "topic_id": Uuid::from_u128(90),
            "cause": {
                "kind": "ParticipationScopeAccepted",
                "target": { "ScopeObjection": { "id": Uuid::from_u128(98) } },
                "event_id": Uuid::from_u128(99)
            },
            "advanced_by": Uuid::from_u128(95)
        });
        for original in [raised, judged, resolved] {
            let mut payload = json!({ "ScopeObjection": original.clone() });
            rewrite_references(&mut payload, &mut |legacy| {
                Err(format!("unexpected legacy reference {legacy}"))
            })
            .unwrap();
            assert_eq!(payload, json!({ "ScopeObjection": original }));
        }
        let mut payload = advanced.clone();
        rewrite_references(&mut payload, &mut |legacy| {
            Err(format!("unexpected legacy reference {legacy}"))
        })
        .unwrap();
        assert_eq!(payload, advanced);
    }

    #[test]
    fn concept_correction_numbers_do_not_acquire_legacy_rewrites() {
        // The cause names a concept and a meaning by number, an event by its
        // header id; the reconsideration and the regenerated part carry the
        // same numbers. None of them is a legacy event reference.
        let cause = json!({
            "kind": "ConceptCorrected",
            "target": { "ConceptMeaning": { "concept": 3, "meaning": 5 } },
            "event_id": Uuid::from_u128(99)
        });
        let advanced = json!({
            "schema_version": 1,
            "topic_id": Uuid::from_u128(90),
            "cause": cause,
            "advanced_by": Uuid::from_u128(95)
        });
        let opened = json!({ "ReconsiderationOpened": {
            "reconsideration": 1,
            "topic_id": Uuid::from_u128(90),
            "decision_id": Uuid::from_u128(97),
            "official_version": 1,
            "official_event_id": Uuid::from_u128(96),
            "agreed_topic_version": 6,
            "topic_version": 7,
            "causes": [cause]
        }});
        let regenerated_cause = json!({
            "section": "OpenDissent",
            "event_id": Uuid::from_u128(99),
            "kind": { "ConceptCorrected": {
                "concept": 3,
                "meaning": 5,
                "from_version": 1,
                "to_version": 2
            } }
        });
        for original in [
            advanced,
            json!({ "Reconsideration": opened }),
            regenerated_cause,
        ] {
            let mut payload = original.clone();
            rewrite_references(&mut payload, &mut |legacy| {
                Err(format!("unexpected legacy reference {legacy}"))
            })
            .unwrap();
            assert_eq!(payload, original);
        }
    }

    #[test]
    fn client_relay_references_do_not_acquire_legacy_rewrites() {
        let body = json!({ "content_id": Uuid::from_u128(97), "version": 1 });
        let quote = json!({ "content_id": Uuid::from_u128(98), "version": 1 });
        let speaker = json!({ "content_id": Uuid::from_u128(99), "version": 1 });
        let posed = json!({ "ClientQuestionPosed": {
            "question": 1,
            "topic_id": Uuid::from_u128(90),
            "topic_version": 6,
            "author": Uuid::from_u128(95),
            "body": body
        }});
        let recorded = json!({ "ClientStatementRecorded": {
            "statement": 1,
            "statement_id": Uuid::from_u128(96),
            "topic_id": Uuid::from_u128(90),
            "topic_version": 6,
            "kind": { "Answer": { "question": 1 } },
            "quote": quote,
            "speaker": speaker,
            "channel": "Email",
            "source_time_micros": 1_762_128_000_000_000_i64,
            "recorder": Uuid::from_u128(94)
        }});
        // A correction: a wording version, three content references and the
        // corrector, none of them a legacy event reference.
        let corrected = json!({ "ClientStatementCorrected": {
            "statement": 1,
            "statement_id": Uuid::from_u128(96),
            "topic_id": Uuid::from_u128(90),
            "topic_version": 7,
            "version": 2,
            "quote": { "content_id": Uuid::from_u128(91), "version": 1 },
            "speaker": { "content_id": Uuid::from_u128(92), "version": 1 },
            "channel": "Meeting",
            "source_time_micros": 1_762_128_000_000_000_i64,
            "reason": { "content_id": Uuid::from_u128(93), "version": 1 },
            "corrected_by": Uuid::from_u128(94)
        }});
        // What the client said later: a statement number, not an event id.
        let superseding = json!({ "ClientStatementRecorded": {
            "statement": 2,
            "statement_id": Uuid::from_u128(89),
            "topic_id": Uuid::from_u128(90),
            "topic_version": 7,
            "kind": { "Answer": { "question": 1 } },
            "quote": { "content_id": Uuid::from_u128(88), "version": 1 },
            "speaker": { "content_id": Uuid::from_u128(87), "version": 1 },
            "channel": "Call",
            "source_time_micros": 1_762_128_000_000_000_i64,
            "recorder": Uuid::from_u128(95),
            "supersedes": 1
        }});
        for original in [posed, recorded, corrected, superseding] {
            let mut payload = json!({ "ClientRelay": original.clone() });
            rewrite_references(&mut payload, &mut |legacy| {
                Err(format!("unexpected legacy reference {legacy}"))
            })
            .unwrap();
            assert_eq!(payload, json!({ "ClientRelay": original }));
        }
    }

    #[test]
    fn client_question_relay_records_do_not_acquire_legacy_rewrites() {
        // A relay and a no response carry question, relay and no response
        // numbers, UTC dates, account ids and one content reference; none of
        // them is a legacy event reference.
        let relayed = json!({ "ClientQuestionRelayed": {
            "relay": 1,
            "question": 1,
            "topic_id": Uuid::from_u128(90),
            "topic_version": 7,
            "channel": "Email",
            "relayed_on_micros": 1_762_128_000_000_000_i64,
            "relayer": Uuid::from_u128(94)
        }});
        let no_response = json!({ "ClientNoResponseRecorded": {
            "no_response": 1,
            "question": 1,
            "relay": 1,
            "topic_id": Uuid::from_u128(90),
            "topic_version": 7,
            "checked_on_micros": 1_762_732_800_000_000_i64,
            "reason": { "content_id": Uuid::from_u128(98), "version": 1 },
            "recorder": Uuid::from_u128(95)
        }});
        for original in [relayed, no_response] {
            let mut payload = json!({ "ClientRelay": original.clone() });
            rewrite_references(&mut payload, &mut |legacy| {
                Err(format!("unexpected legacy reference {legacy}"))
            })
            .unwrap();
            assert_eq!(payload, json!({ "ClientRelay": original }));
        }
    }

    #[test]
    fn client_result_relays_do_not_acquire_legacy_rewrites() {
        // A result relay carries the relayed official record's event id, its
        // versions, a standing (a bare tag or a map of numbers), a UTC date
        // and an account id; none of them is a legacy event reference.
        let current = json!({ "ResultReviewRelayed": {
            "result_relay": 1,
            "topic_id": Uuid::from_u128(90),
            "topic_version": 9,
            "official_event_id": Uuid::from_u128(94),
            "official_version": 1,
            "wording_version": 1,
            "official_topic_version": 7,
            "standing": "Current",
            "channel": "Email",
            "relayed_on_micros": 1_762_128_000_000_000_i64,
            "relayer": Uuid::from_u128(95)
        }});
        let under_reconsideration = json!({ "ResultReviewRelayed": {
            "result_relay": 2,
            "topic_id": Uuid::from_u128(90),
            "topic_version": 10,
            "official_event_id": Uuid::from_u128(94),
            "official_version": 1,
            "wording_version": 1,
            "official_topic_version": 7,
            "standing": { "UnderReconsideration": {
                "reconsideration": 1,
                "since_topic_version": 8
            } },
            "channel": "Call",
            "relayed_on_micros": 1_762_214_400_000_000_i64,
            "relayer": Uuid::from_u128(96)
        }});
        let not_current = json!({ "ResultReviewRelayed": {
            "result_relay": 3,
            "topic_id": Uuid::from_u128(90),
            "topic_version": 11,
            "official_event_id": Uuid::from_u128(94),
            "official_version": 1,
            "wording_version": 1,
            "official_topic_version": 7,
            "standing": { "NotCurrent": { "agreed_topic_version": 7 } },
            "channel": "Meeting",
            "relayed_on_micros": 1_762_214_400_000_000_i64,
            "relayer": Uuid::from_u128(95)
        }});
        for original in [current, under_reconsideration, not_current] {
            let mut payload = json!({ "ClientRelay": original.clone() });
            rewrite_references(&mut payload, &mut |legacy| {
                Err(format!("unexpected legacy reference {legacy}"))
            })
            .unwrap();
            assert_eq!(payload, json!({ "ClientRelay": original }));
        }
    }

    #[test]
    fn client_reviews_do_not_acquire_legacy_rewrites() {
        let topic = Uuid::from_u128(90);
        let review_id = Uuid::from_u128(96);
        let review_event = Uuid::from_u128(93);
        // A response carries review, relay and official version numbers,
        // content references, an optional evidence material at a small
        // version, an optional replacement by number, account ids and, when
        // marked, entity ids with small versions; none of them is a legacy
        // event reference.
        let accepted = json!({ "ClientReviewRecorded": {
            "review": 1,
            "review_id": Uuid::from_u128(89),
            "topic_id": topic,
            "topic_version": 9,
            "result_relay": 1,
            "official_version": 1,
            "outcome": "Accepted",
            "quote": { "content_id": Uuid::from_u128(91), "version": 1 },
            "speaker": { "content_id": Uuid::from_u128(92), "version": 1 },
            "channel": "Meeting",
            "source_time_micros": 1_762_128_000_000_000_i64,
            "evidence": { "material_id": Uuid::from_u128(98), "version": 2 },
            "replaces": null,
            "changes": null,
            "recorder": Uuid::from_u128(94)
        }});
        let corrected = json!({ "ClientReviewRecorded": {
            "review": 2,
            "review_id": Uuid::from_u128(88),
            "topic_id": topic,
            "topic_version": 9,
            "result_relay": 1,
            "official_version": 1,
            "outcome": { "ConditionallyAccepted": {
                "conditions": { "content_id": Uuid::from_u128(87), "version": 1 }
            } },
            "quote": { "content_id": Uuid::from_u128(86), "version": 1 },
            "speaker": { "content_id": Uuid::from_u128(85), "version": 1 },
            "channel": "Email",
            "source_time_micros": 1_762_128_000_000_000_i64,
            "evidence": null,
            "replaces": { "Correction": {
                "review": 1,
                "reason": { "content_id": Uuid::from_u128(84), "version": 1 }
            } },
            "changes": null,
            "recorder": Uuid::from_u128(94)
        }});
        let marked = json!({ "ClientReviewRecorded": {
            "review": 3,
            "review_id": review_id,
            "topic_id": topic,
            "topic_version": 9,
            "result_relay": 1,
            "official_version": 1,
            "outcome": "ChangeRequested",
            "quote": { "content_id": Uuid::from_u128(83), "version": 1 },
            "speaker": { "content_id": Uuid::from_u128(82), "version": 1 },
            "channel": "Call",
            "source_time_micros": 1_762_214_400_000_000_i64,
            "evidence": null,
            "replaces": { "LaterResponse": { "review": 2 } },
            "changes": [
                { "Claim": { "id": Uuid::from_u128(81), "version": 1 } },
                { "Decision": { "id": Uuid::from_u128(97), "version": 1 } }
            ],
            "recorder": Uuid::from_u128(95)
        }});
        let advanced = json!({
            "schema_version": 1,
            "topic_id": topic,
            "cause": {
                "kind": "ClientReviewRecorded",
                "target": { "ClientReview": { "id": review_id } },
                "event_id": review_event
            },
            "advanced_by": Uuid::from_u128(95)
        });
        let payloads = [
            json!({ "ClientRelay": accepted }),
            json!({ "ClientRelay": corrected }),
            json!({ "ClientRelay": marked }),
            advanced,
        ];
        for original in &payloads {
            let mut payload = original.clone();
            rewrite_references(&mut payload, &mut |legacy| {
                Err(format!("unexpected legacy reference {legacy}"))
            })
            .unwrap();
            assert_eq!(&payload, original);
        }
    }

    #[test]
    fn client_statement_context_references_do_not_acquire_legacy_rewrites() {
        let topic = Uuid::from_u128(90);
        let statement_id = Uuid::from_u128(96);
        let statement_event = Uuid::from_u128(93);
        // A marked statement: its targets carry entity ids and small numeric
        // versions, neither of which is a legacy event reference.
        let recorded = json!({ "ClientStatementRecorded": {
            "statement": 1,
            "statement_id": statement_id,
            "topic_id": topic,
            "topic_version": 6,
            "kind": { "Answer": { "question": 1 } },
            "quote": { "content_id": Uuid::from_u128(98), "version": 1 },
            "speaker": { "content_id": Uuid::from_u128(99), "version": 1 },
            "channel": "Meeting",
            "source_time_micros": 1_762_128_000_000_000_i64,
            "recorder": Uuid::from_u128(94),
            "changes": [
                { "Claim": { "id": Uuid::from_u128(91), "version": 1 } },
                { "Invariant": { "id": Uuid::from_u128(92), "version": 2 } },
                { "Decision": { "id": Uuid::from_u128(97), "version": 1 } }
            ]
        }});
        let cause = json!({
            "kind": "ClientStatementRecorded",
            "target": { "ClientStatement": { "id": statement_id } },
            "event_id": statement_event
        });
        let advanced = json!({
            "schema_version": 1,
            "topic_id": topic,
            "cause": cause,
            "advanced_by": Uuid::from_u128(94)
        });
        let opened = json!({ "ReconsiderationOpened": {
            "reconsideration": 1,
            "topic_id": topic,
            "decision_id": Uuid::from_u128(97),
            "official_version": 1,
            "official_event_id": Uuid::from_u128(95),
            "agreed_topic_version": 6,
            "topic_version": 7,
            "causes": [cause]
        }});
        let payloads = [
            json!({ "ClientRelay": recorded }),
            advanced,
            json!({ "Reconsideration": opened }),
        ];
        for original in &payloads {
            let mut payload = original.clone();
            rewrite_references(&mut payload, &mut |legacy| {
                Err(format!("unexpected legacy reference {legacy}"))
            })
            .unwrap();
            assert_eq!(&payload, original);
        }
        // Planned as pending rows of one batch on their own streams, every
        // payload keeps its current UUID references verbatim.
        let command = Uuid::from_u128(110);
        let rows = payloads
            .iter()
            .zip([Uuid::from_u128(111), topic, Uuid::from_u128(112)])
            .zip(1i64..)
            .map(|((payload, stream), sequence)| {
                row(
                    sequence,
                    stream,
                    1,
                    command,
                    json!({ "event": payload, "event_id": sequence }),
                )
            })
            .collect();
        let planned = plan_legacy_identity(rows).unwrap();
        assert_eq!(planned.len(), payloads.len());
        for (planned, original) in planned.iter().zip(&payloads) {
            assert_eq!(&planned.metadata["event"], original);
        }
    }

    #[test]
    fn claim_interpretation_references_do_not_acquire_legacy_rewrites() {
        let topic = Uuid::from_u128(90);
        let claim = Uuid::from_u128(91);
        let citations = json!([
            { "statement_id": Uuid::from_u128(96), "version": 1 },
            { "statement_id": Uuid::from_u128(97), "version": 1 }
        ]);
        // A client opinion: the entry 1 statement shape with a bare kind.
        let opinion = json!({ "ClientRelay": { "ClientStatementRecorded": {
            "statement": 2,
            "statement_id": Uuid::from_u128(97),
            "topic_id": topic,
            "topic_version": 6,
            "kind": "Opinion",
            "quote": { "content_id": Uuid::from_u128(98), "version": 1 },
            "speaker": { "content_id": Uuid::from_u128(99), "version": 1 },
            "channel": "Meeting",
            "source_time_micros": 1_762_128_000_000_000_i64,
            "recorder": Uuid::from_u128(94)
        }}});
        // Citing claims carry statement entity ids and small numeric
        // versions, neither of which is a legacy event reference; a
        // clearing review carries a present-empty list.
        let recorded = json!({
            "schema_version": 1,
            "claim_id": claim,
            "topic_id": topic,
            "body": { "content_id": Uuid::from_u128(92), "version": 1 },
            "form": "Claim",
            "state": "Uncertainty",
            "evidence": [],
            "condition": null,
            "scope": null,
            "review_result": null,
            "contributor": Uuid::from_u128(94),
            "interprets": citations
        });
        let replaced = json!({
            "schema_version": 1,
            "claim_id": claim,
            "topic_id": topic,
            "state": "Uncertainty",
            "evidence": [],
            "condition": null,
            "result": { "content_id": Uuid::from_u128(93), "version": 1 },
            "reviewer": Uuid::from_u128(94),
            "interprets": [{ "statement_id": Uuid::from_u128(96), "version": 1 }]
        });
        let mut cleared = replaced.clone();
        cleared["interprets"] = json!([]);
        let payloads = [opinion, recorded, replaced, cleared];
        for original in &payloads {
            let mut payload = original.clone();
            rewrite_references(&mut payload, &mut |legacy| {
                Err(format!("unexpected legacy reference {legacy}"))
            })
            .unwrap();
            assert_eq!(&payload, original);
        }
        // Planned as pending rows on their own streams, every payload keeps
        // its current UUID references verbatim.
        let command = Uuid::from_u128(110);
        let rows = payloads
            .iter()
            .zip([
                (Uuid::from_u128(111), 1),
                (claim, 1),
                (claim, 2),
                (claim, 3),
            ])
            .zip(1i64..)
            .map(|((payload, (stream, version)), sequence)| {
                row(
                    sequence,
                    stream,
                    version,
                    command,
                    json!({ "event": payload, "event_id": sequence }),
                )
            })
            .collect();
        let planned = plan_legacy_identity(rows).unwrap();
        assert_eq!(planned.len(), payloads.len());
        for (planned, original) in planned.iter().zip(&payloads) {
            assert_eq!(&planned.metadata["event"], original);
        }
    }
    #[test]
    fn an_artifact_update_and_mark_carry_no_legacy_event_reference() {
        let basis = json!({
            "rendered_version": 2,
            "topic_version": 11,
            "official_event_id": Uuid::from_u128(92),
            "official_version": 1,
            "wording_version": 1,
            "official_topic_version": 7
        });
        let update = json!({ "GeneratedArtifact": { "DraftPartsRegenerated": {
            "topic_id": Uuid::from_u128(90),
            "version": 2,
            "base_version": 1,
            "kind": "Prd",
            "regenerated_by": Uuid::from_u128(91),
            "generated_topic_version": 11,
            "body": { "content_id": Uuid::from_u128(93), "version": 1 },
            "parts": [{
                "section": "OpenDissent",
                "basis": basis,
                "lineage": [{
                    "section": "OpenDissent",
                    "source": "Objection",
                    "event_id": Uuid::from_u128(94),
                    "content": { "content_id": Uuid::from_u128(95), "version": 1 },
                    "source_id": Uuid::from_u128(96),
                    "related_id": null,
                    "version": null,
                    "state": { "Objection": "Unresolved" },
                    "member": null,
                    "statement": null
                }]
            }],
            "causes": [
                { "section": "OpenDissent", "event_id": Uuid::from_u128(97), "kind": { "InvariantRevised": { "ordinal": 1, "from_version": 1, "to_version": 2 } } },
                { "section": "OpenDissent", "event_id": null, "kind": "InputsChanged" }
            ]
        }}});
        let mark = json!({ "GeneratedArtifact": { "ArtifactVersionOfficialMarked": {
            "topic_id": Uuid::from_u128(90),
            "kind": "Prd",
            "version": 2,
            "marked_by": Uuid::from_u128(91),
            "marked_topic_version": 13
        }}});
        for original in [update, mark] {
            let mut payload = original.clone();
            rewrite_references(&mut payload, &mut |legacy| {
                Err(format!("unexpected legacy reference {legacy}"))
            })
            .unwrap();
            assert_eq!(payload, original);
        }
    }
    #[test]
    fn a_generated_artifact_draft_carries_no_legacy_event_reference() {
        let draft = json!({ "GeneratedArtifact": { "DraftGenerated": {
            "topic_id": Uuid::from_u128(90),
            "version": 1,
            "kind": "Prd",
            "generated_by": Uuid::from_u128(91),
            "generated_topic_version": 9,
            "official_event_id": Uuid::from_u128(92),
            "official_version": 1,
            "wording_version": 1,
            "official_topic_version": 7,
            "body": { "content_id": Uuid::from_u128(93), "version": 1 },
            "lineage": [{
                "section": "PremisesAndEvidence",
                "source": "Evidence",
                "event_id": Uuid::from_u128(94),
                "content": { "content_id": Uuid::from_u128(95), "version": 1 },
                "source_id": Uuid::from_u128(96),
                "related_id": null,
                "version": 2,
                "state": { "Epistemic": "IfPremise" },
                "member": null,
                "statement": null
            }]
        }}});
        let mut payload = draft.clone();
        rewrite_references(&mut payload, &mut |legacy| {
            Err(format!("unexpected legacy reference {legacy}"))
        })
        .unwrap();
        assert_eq!(payload, draft);
    }
    #[test]
    fn a_generated_artifact_of_every_kind_carries_no_legacy_event_reference() {
        for kind in ["Prd", "Ux", "Architecture", "Epic", "Story"] {
            let draft = json!({ "GeneratedArtifact": { "DraftGenerated": {
                "topic_id": Uuid::from_u128(90),
                "version": 1,
                "kind": kind,
                "generated_by": Uuid::from_u128(91),
                "generated_topic_version": 9,
                "official_event_id": Uuid::from_u128(92),
                "official_version": 1,
                "wording_version": 1,
                "official_topic_version": 7,
                "body": { "content_id": Uuid::from_u128(93), "version": 1 },
                "lineage": []
            }}});
            let mark = json!({ "GeneratedArtifact": { "ArtifactVersionOfficialMarked": {
                "topic_id": Uuid::from_u128(90),
                "kind": kind,
                "version": 2,
                "marked_by": Uuid::from_u128(91),
                "marked_topic_version": 13
            }}});
            for original in [draft, mark] {
                let mut payload = original.clone();
                rewrite_references(&mut payload, &mut |legacy| {
                    Err(format!("unexpected legacy reference {legacy}"))
                })
                .unwrap();
                assert_eq!(payload, original, "{kind}");
            }
        }
    }
    #[test]
    fn a_concept_event_carries_no_legacy_event_reference() {
        let sources = json!([
            { "ClientStatement": { "statement": 3, "version": 2 } },
            { "Material": { "material_id": Uuid::from_u128(96), "version": 1 } }
        ]);
        for event in [
            json!({ "ConceptCreated": {
                "topic_id": Uuid::from_u128(90),
                "topic_version": 4,
                "concept": 1,
                "meaning": 1,
                "version": 1,
                "term": { "content_id": Uuid::from_u128(91), "version": 1 },
                "text": { "content_id": Uuid::from_u128(92), "version": 1 },
                "author": Uuid::from_u128(93),
                "sources": sources.clone()
            }}),
            json!({ "MeaningAdded": {
                "topic_id": Uuid::from_u128(90),
                "topic_version": 4,
                "concept": 1,
                "meaning": 2,
                "version": 1,
                "text": { "content_id": Uuid::from_u128(92), "version": 1 },
                "author": Uuid::from_u128(93),
                "sources": []
            }}),
            json!({ "MeaningCorrected": {
                "topic_id": Uuid::from_u128(90),
                "topic_version": 4,
                "concept": 1,
                "meaning": 1,
                "previous_version": 1,
                "version": 2,
                "text": { "content_id": Uuid::from_u128(92), "version": 1 },
                "reason": { "content_id": Uuid::from_u128(94), "version": 1 },
                "author": Uuid::from_u128(93),
                "sources": sources.clone()
            }}),
        ] {
            let original = json!({ "Concept": event });
            let mut payload = original.clone();
            rewrite_references(&mut payload, &mut |legacy| {
                Err(format!("unexpected legacy reference {legacy}"))
            })
            .unwrap();
            assert_eq!(payload, original);
        }
    }
    #[test]
    fn a_relation_or_link_event_carries_no_legacy_event_reference() {
        let sources = json!([{ "ClientStatement": { "statement": 3, "version": 2 } }]);
        let end = |meaning: u64| json!({ "concept": 1, "meaning": meaning, "version": 1 });
        let reason = json!({ "content_id": Uuid::from_u128(94), "version": 1 });
        let link_id = Uuid::from_u128(97);
        let target = json!({ "Claim": { "claim_id": Uuid::from_u128(98), "version": 2 } });
        for event in [
            json!({ "RelationRecorded": {
                "topic_id": Uuid::from_u128(90), "topic_version": 4, "relation": 1,
                "version": 1, "from": end(1), "to": end(2), "relation_type": "DependsOn",
                "condition": reason.clone(), "author": Uuid::from_u128(93),
                "sources": sources.clone()
            }}),
            json!({ "RelationCorrected": {
                "topic_id": Uuid::from_u128(90), "topic_version": 4, "relation": 1,
                "previous_version": 1, "version": 2, "from": end(1), "to": end(2),
                "relation_type": "Disputes", "condition": null, "reason": reason.clone(),
                "author": Uuid::from_u128(93), "sources": []
            }}),
            json!({ "RelationRetracted": {
                "topic_id": Uuid::from_u128(90), "topic_version": 4, "relation": 1,
                "previous_version": 2, "reason": reason.clone(), "author": Uuid::from_u128(93)
            }}),
            json!({ "MeaningLinkRecorded": {
                "topic_id": Uuid::from_u128(90), "topic_version": 4, "link_id": link_id,
                "version": 1, "meaning": end(1), "target": target.clone(),
                "condition": null, "author": Uuid::from_u128(93), "sources": sources.clone()
            }}),
            json!({ "MeaningLinkCorrected": {
                "topic_id": Uuid::from_u128(90), "topic_version": 4, "link_id": link_id,
                "previous_version": 1, "version": 2, "meaning": end(1), "target": target.clone(),
                "condition": reason.clone(), "reason": reason.clone(),
                "author": Uuid::from_u128(93), "sources": []
            }}),
            json!({ "MeaningLinkRetracted": {
                "topic_id": Uuid::from_u128(90), "topic_version": 4, "link_id": link_id,
                "previous_version": 2, "reason": reason.clone(), "author": Uuid::from_u128(93)
            }}),
        ] {
            let original = json!({ "Concept": event });
            let mut payload = original.clone();
            rewrite_references(&mut payload, &mut |legacy| {
                Err(format!("unexpected legacy reference {legacy}"))
            })
            .unwrap();
            assert_eq!(payload, original);
        }
    }
    #[test]
    fn a_connector_scope_grant_and_revocation_carry_no_legacy_event_reference() {
        use ideapot_application::{
            ConnectorKind, ConnectorScopeEvent, ConnectorScopeGranted, ConnectorScopeRevoked,
            ContentRef, WebScope,
        };
        let granted = ConnectorScopeEvent::ConnectorScopeGranted(ConnectorScopeGranted {
            topic_id: Uuid::from_u128(90),
            grant_id: Uuid::from_u128(91),
            connection: "fake-docs".to_owned(),
            kind: ConnectorKind::Web,
            scope: ContentRef {
                content_id: Uuid::from_u128(92),
                version: 1,
            },
            scope_sha256: WebScope::new("http://connector-fake:8090", None)
                .unwrap()
                .digest(),
            granted_by: Uuid::from_u128(93),
        });
        let revoked = ConnectorScopeEvent::ConnectorScopeRevoked(ConnectorScopeRevoked {
            topic_id: Uuid::from_u128(90),
            grant_id: Uuid::from_u128(91),
            revoked_by: Uuid::from_u128(93),
        });
        for event in [granted, revoked] {
            let original = json!({ "ConnectorScope": serde_json::to_value(&event).unwrap() });
            let mut payload = original.clone();
            rewrite_references(&mut payload, &mut |legacy| {
                Err(format!("unexpected legacy reference {legacy}"))
            })
            .unwrap();
            assert_eq!(payload, original);
        }
    }
    #[test]
    fn a_handoff_export_delivery_and_link_carry_no_legacy_event_reference() {
        use ideapot_application::{
            ContentRef, DeliveryEvent, ExportInput, ExportedItem, ExportedMeaning,
            GeneratedArtifactKind, HandoffDeliveryConfirmed, HandoffExported,
            HandoffRedeliveryLinked,
        };
        let reference = |n: u128| ContentRef {
            content_id: Uuid::from_u128(n),
            version: 1,
        };
        let sha = "b28f5d30a1c94e7766d0f3c82e1b45a9d7f06c3e8a512b94c0d7e3f1a6b8e1d6";
        // Item and input event ids, the export's header event id, numbers,
        // versions, a digest, a UTC date and content references: none of them
        // is a legacy event reference.
        let exported = DeliveryEvent::HandoffExported(HandoffExported {
            export: 1,
            topic_id: Uuid::from_u128(90),
            exported_by: Uuid::from_u128(93),
            topic_version: 4,
            schema_version: 1,
            bundle_sha256: sha.to_owned(),
            bundle: reference(91),
            target: reference(92),
            purpose: reference(94),
            items: vec![
                ExportedItem::OfficialRecord {
                    official_version: 2,
                    official_event_id: Uuid::from_u128(95),
                },
                ExportedItem::ArtifactDraft {
                    kind: GeneratedArtifactKind::Story,
                    version: 3,
                    draft_event_id: Uuid::from_u128(96),
                },
                ExportedItem::Concept {
                    concept: 4,
                    meanings: vec![ExportedMeaning {
                        meaning: 5,
                        version: 1,
                    }],
                },
                ExportedItem::Relation {
                    relation: 6,
                    version: 1,
                },
            ],
            inputs: vec![
                ExportInput {
                    event_id: Uuid::from_u128(95),
                    content: Some(reference(97)),
                },
                ExportInput {
                    event_id: Uuid::from_u128(96),
                    content: None,
                },
            ],
        });
        let delivered = DeliveryEvent::HandoffDeliveryConfirmed(HandoffDeliveryConfirmed {
            delivery: 1,
            export: 1,
            export_event_id: Uuid::from_u128(98),
            topic_id: Uuid::from_u128(90),
            bundle_sha256: sha.to_owned(),
            confirmed_by: Uuid::from_u128(99),
            delivered_on_micros: 1_719_360_000_000_000,
            topic_version: 4,
        });
        let linked = DeliveryEvent::HandoffRedeliveryLinked(HandoffRedeliveryLinked {
            topic_id: Uuid::from_u128(90),
            topic_version: 4,
            export: 2,
            previous_export: 1,
            previous_bundle_sha256: sha.to_owned(),
            linked_by: Uuid::from_u128(93),
        });
        for event in [exported, delivered, linked] {
            let original = json!({ "Delivery": serde_json::to_value(&event).unwrap() });
            let mut payload = original.clone();
            rewrite_references(&mut payload, &mut |legacy| {
                Err(format!("unexpected legacy reference {legacy}"))
            })
            .unwrap();
            assert_eq!(payload, original);
        }
    }
}
