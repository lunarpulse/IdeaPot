// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Backend-neutral reconstruction of hash-bound ledger payloads.

// Stored ledger metadata is open JSON decoded field-by-field; mirrors the pre-move pg/ledger.rs allow.
#![allow(clippy::disallowed_types)]

use ideapot_application::{
    AnchorReceiptRecorded, ApprovalPolicy, ArtifactImported, ArtifactVersionCreated, CommentAdded,
    CommentAnchored, Constitution, ConstitutionAmended, ConstitutionGenesis, DomainEvent,
    FrozenPolicyInputs, GroundingFormula, LazyConsensusPolicy, PolicySlice, RoundOpened,
    TopicMemberAdmitted, TopicMemberRelated, TopicMemberRemoved, TopicOpened, VoteBudgetPolicy,
    WeightFormula,
};
use ideapot_kernel::{canonical::CanonicalBytes, Decimal, Uuid};
use std::str::FromStr;
/// The highest event `schema_version` this build writes and reads. Every
/// event the application records carries version 1; a ledger holding a higher
/// version was written by a newer build, so a rollback target whose supported
/// maximum is lower must refuse it (see `cli db-state`).
pub const SUPPORTED_EVENT_SCHEMA_VERSION_MAX: u32 = 1;
const MAX_ANCHOR_RECEIPT_HEX_CHARS: usize = 16 * 1024;
fn anchor_receipt_recorded_from_json(
    value: &serde_json::Value,
) -> Result<AnchorReceiptRecorded, String> {
    Ok(AnchorReceiptRecorded {
        anchor_kind: parse_string_field(value, "anchor_kind")?,
        receipt: parse_bounded_bytes_field(value, "receipt", MAX_ANCHOR_RECEIPT_HEX_CHARS)?,
        target_hash: parse_hash_field(value, "target_hash")?,
    })
}

fn constitution_genesis_from_json(
    value: &serde_json::Value,
) -> Result<ConstitutionGenesis, String> {
    Ok(ConstitutionGenesis {
        constitution_hash: parse_hash_field(value, "constitution_hash")?,
        min_reducer_version: parse_u32_field(value, "min_reducer_version")?,
        public_key: parse_fixed_bytes_field(value, "public_key")?,
        signature: parse_fixed_bytes_field(value, "signature")?,
    })
}

fn constitution_amended_from_json(
    value: &serde_json::Value,
) -> Result<ConstitutionAmended, String> {
    Ok(ConstitutionAmended {
        constitution: constitution_from_json(required_field(value, "constitution")?)?,
        min_reducer_version: parse_u32_field(value, "min_reducer_version")?,
        new_constitution_hash: parse_hash_field(value, "new_constitution_hash")?,
        parent_constitution_hash: parse_hash_field(value, "parent_constitution_hash")?,
    })
}

fn round_opened_from_json(value: &serde_json::Value) -> Result<RoundOpened, String> {
    Ok(RoundOpened {
        constitution_version: parse_hash_field(value, "constitution_version")?,
        frozen_inputs: frozen_policy_inputs_from_json(required_field(value, "frozen_inputs")?)?,
        policy_slice: policy_slice_from_json(required_field(value, "policy_slice")?)?,
        round_id: parse_uuid_field(value, "round_id")?,
    })
}

fn policy_slice_from_json(value: &serde_json::Value) -> Result<PolicySlice, String> {
    Ok(PolicySlice {
        constitution: constitution_from_json(required_field(value, "constitution")?)?,
        interpreter_version: parse_u32_field(value, "interpreter_version")?,
    })
}

fn frozen_policy_inputs_from_json(value: &serde_json::Value) -> Result<FrozenPolicyInputs, String> {
    Ok(FrozenPolicyInputs {
        blast_radius: parse_decimal_field(value, "blast_radius")?,
    })
}

fn constitution_from_json(value: &serde_json::Value) -> Result<Constitution, String> {
    Ok(Constitution {
        approval_policy: approval_policy_from_json(required_field(value, "approval_policy")?)?,
        grounding_formula: grounding_formula_from_json(required_field(
            value,
            "grounding_formula",
        )?)?,
        lazy_consensus_policy: lazy_consensus_policy_from_json(required_field(
            value,
            "lazy_consensus_policy",
        )?)?,
        vote_budget_policy: vote_budget_policy_from_json(required_field(
            value,
            "vote_budget_policy",
        )?)?,
        weight_formula: weight_formula_from_json(required_field(value, "weight_formula")?)?,
    })
}

fn weight_formula_from_json(value: &serde_json::Value) -> Result<WeightFormula, String> {
    let fields = required_field(value, "LinearV1")?;
    Ok(WeightFormula::LinearV1 {
        w_evidence: parse_decimal_field(fields, "w_evidence")?,
        w_expertise: parse_decimal_field(fields, "w_expertise")?,
        w_intensity: parse_decimal_field(fields, "w_intensity")?,
        w_relevance: parse_decimal_field(fields, "w_relevance")?,
    })
}

fn grounding_formula_from_json(value: &serde_json::Value) -> Result<GroundingFormula, String> {
    let fields = required_field(value, "StepV1")?;
    Ok(GroundingFormula::StepV1 {
        required_strength: parse_decimal_field(fields, "required_strength")?,
    })
}

fn approval_policy_from_json(value: &serde_json::Value) -> Result<ApprovalPolicy, String> {
    let fields = required_field(value, "ConsentV1")?;
    Ok(ApprovalPolicy::ConsentV1 {
        quorum: parse_decimal_field(fields, "quorum")?,
        supermajority_fallback: parse_decimal_field(fields, "supermajority_fallback")?,
        threshold: parse_decimal_field(fields, "threshold")?,
    })
}

fn lazy_consensus_policy_from_json(
    value: &serde_json::Value,
) -> Result<LazyConsensusPolicy, String> {
    let fields = required_field(value, "OpportunityBasedV1")?;
    Ok(LazyConsensusPolicy::OpportunityBasedV1 {
        active_window_ms: parse_decimal_field(fields, "active_window_ms")?,
        backstop_window_ms: parse_decimal_field(fields, "backstop_window_ms")?,
    })
}

fn vote_budget_policy_from_json(value: &serde_json::Value) -> Result<VoteBudgetPolicy, String> {
    let fields = required_field(value, "FixedPerRoundV1")?;
    Ok(VoteBudgetPolicy::FixedPerRoundV1 {
        budget: parse_decimal_field(fields, "budget")?,
    })
}

fn required_field<'a>(
    value: &'a serde_json::Value,
    field: &str,
) -> Result<&'a serde_json::Value, String> {
    value
        .get(field)
        .ok_or_else(|| format!("metadata missing '{field}' field"))
}

fn parse_string_field(value: &serde_json::Value, field: &str) -> Result<String, String> {
    required_field(value, field)?
        .as_str()
        .map(ToOwned::to_owned)
        .ok_or_else(|| format!("{field} must be string"))
}

fn parse_bounded_bytes_field(
    value: &serde_json::Value,
    field: &str,
    max_hex_chars: usize,
) -> Result<Vec<u8>, String> {
    let raw = required_field(value, field)?
        .as_str()
        .ok_or_else(|| format!("{field} must be hex string"))?;
    bytes_from_hex(raw, max_hex_chars)
}

fn parse_hash_field(
    value: &serde_json::Value,
    field: &str,
) -> Result<ideapot_kernel::canonical::Hash, String> {
    serde_json::from_value(required_field(value, field)?.clone())
        .map_err(|e| format!("{field} hash deserialize: {e}"))
}

fn parse_uuid_field(value: &serde_json::Value, field: &str) -> Result<Uuid, String> {
    serde_json::from_value(required_field(value, field)?.clone())
        .map_err(|e| format!("{field} uuid deserialize: {e}"))
}

fn parse_u32_field(value: &serde_json::Value, field: &str) -> Result<u32, String> {
    let raw = required_field(value, field)?
        .as_u64()
        .ok_or_else(|| format!("{field} must be u32"))?;
    u32::try_from(raw).map_err(|_| format!("{field} exceeds u32"))
}

fn parse_decimal_field(value: &serde_json::Value, field: &str) -> Result<Decimal, String> {
    let raw = required_field(value, field)?
        .as_str()
        .ok_or_else(|| format!("{field} must be decimal string"))?;
    Decimal::from_str(raw).map_err(|e| format!("{field} decimal parse: {e}"))
}

fn parse_fixed_bytes_field<const N: usize>(
    value: &serde_json::Value,
    field: &str,
) -> Result<[u8; N], String> {
    let raw = required_field(value, field)?
        .as_str()
        .ok_or_else(|| format!("{field} must be hex string"))?;
    fixed_bytes_from_hex(raw)
}

fn bytes_from_hex(raw: &str, max_hex_chars: usize) -> Result<Vec<u8>, String> {
    let bytes = raw.as_bytes();
    if bytes.len() > max_hex_chars {
        return Err(format!(
            "hex string too long: got {} chars, max {max_hex_chars}",
            bytes.len()
        ));
    }
    if !bytes.len().is_multiple_of(2) {
        return Err(format!("expected even hex chars, got {}", bytes.len()));
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.as_chunks::<2>().0 {
        let high = hex_nibble(pair[0])?;
        let low = hex_nibble(pair[1])?;
        out.push((high << 4) | low);
    }
    Ok(out)
}

fn fixed_bytes_from_hex<const N: usize>(raw: &str) -> Result<[u8; N], String> {
    let bytes = raw.as_bytes();
    if bytes.len() != N * 2 {
        return Err(format!("expected {} hex chars, got {}", N * 2, bytes.len()));
    }
    let mut out = [0_u8; N];
    for index in 0..N {
        let high = hex_nibble(bytes[index * 2])?;
        let low = hex_nibble(bytes[index * 2 + 1])?;
        out[index] = (high << 4) | low;
    }
    Ok(out)
}

fn hex_nibble(byte: u8) -> Result<u8, String> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(format!("invalid hex byte: {byte}")),
    }
}
/// Reconstruct a `DomainEvent` from the stored event_type and metadata JSON.
pub fn reconstruct_event(
    event_type: &str,
    metadata: &serde_json::Value,
) -> Result<DomainEvent, String> {
    let event_json = metadata
        .get("event")
        .ok_or("metadata missing 'event' field")?;
    match event_type {
        "SharingAdminDesignated" => serde_json::from_value(event_json.clone())
            .map(DomainEvent::SharingAdminDesignated)
            .map_err(|error| format!("SharingAdminDesignated deserialize: {error}")),
        "SharingAdminRevoked" => serde_json::from_value(event_json.clone())
            .map(DomainEvent::SharingAdminRevoked)
            .map_err(|error| format!("SharingAdminRevoked deserialize: {error}")),
        "SharingDefaultSet" => serde_json::from_value(event_json.clone())
            .map(DomainEvent::SharingDefaultSet)
            .map_err(|error| format!("SharingDefaultSet deserialize: {error}")),
        "AiSession" => {
            let event: ideapot_application::AiSessionEvent =
                serde_json::from_value(event_json.clone())
                    .map_err(|e| format!("AiSession deserialize: {e}"))?;
            Ok(DomainEvent::AiSession(event))
        }
        "ExpertExchange" => {
            let event: ideapot_application::ExpertExchangeEvent =
                serde_json::from_value(event_json.clone())
                    .map_err(|e| format!("ExpertExchange deserialize: {e}"))?;
            Ok(DomainEvent::ExpertExchange(event))
        }
        "Notification" => {
            let event: ideapot_application::NotificationEvent =
                serde_json::from_value(event_json.clone())
                    .map_err(|e| format!("Notification deserialize: {e}"))?;
            Ok(DomainEvent::Notification(event))
        }
        "Execution" => {
            let event: ideapot_application::ExecutionEvent =
                serde_json::from_value(event_json.clone())
                    .map_err(|e| format!("Execution deserialize: {e}"))?;
            Ok(DomainEvent::Execution(event))
        }
        "Reconsideration" => {
            let event: ideapot_application::ReconsiderationEvent =
                serde_json::from_value(event_json.clone())
                    .map_err(|e| format!("Reconsideration deserialize: {e}"))?;
            Ok(DomainEvent::Reconsideration(event))
        }
        "ScopeObjection" => {
            let event: ideapot_application::ScopeObjectionEvent =
                serde_json::from_value(event_json.clone())
                    .map_err(|e| format!("ScopeObjection deserialize: {e}"))?;
            Ok(DomainEvent::ScopeObjection(event))
        }
        "ClientRelay" => {
            let event: ideapot_application::ClientRelayEvent =
                serde_json::from_value(event_json.clone())
                    .map_err(|e| format!("ClientRelay deserialize: {e}"))?;
            Ok(DomainEvent::ClientRelay(event))
        }
        "GeneratedArtifact" => {
            let event: ideapot_application::GeneratedArtifactEvent =
                serde_json::from_value(event_json.clone())
                    .map_err(|e| format!("GeneratedArtifact deserialize: {e}"))?;
            Ok(DomainEvent::GeneratedArtifact(event))
        }
        "Concept" => {
            let event: ideapot_application::ConceptEvent =
                serde_json::from_value(event_json.clone())
                    .map_err(|e| format!("Concept deserialize: {e}"))?;
            Ok(DomainEvent::Concept(event))
        }
        "Delivery" => {
            let event: ideapot_application::DeliveryEvent =
                serde_json::from_value(event_json.clone())
                    .map_err(|e| format!("Delivery deserialize: {e}"))?;
            Ok(DomainEvent::Delivery(event))
        }
        "ConnectorScope" => {
            let event: ideapot_application::ConnectorScopeEvent =
                serde_json::from_value(event_json.clone())
                    .map_err(|e| format!("ConnectorScope deserialize: {e}"))?;
            Ok(DomainEvent::ConnectorScope(event))
        }
        "AnchorReceiptRecorded" => Ok(DomainEvent::AnchorReceiptRecorded(
            anchor_receipt_recorded_from_json(event_json)?,
        )),
        "CommentAdded" => {
            let ca: CommentAdded = serde_json::from_value(event_json.clone())
                .map_err(|e| format!("CommentAdded deserialize: {e}"))?;
            Ok(DomainEvent::CommentAdded(ca))
        }
        "ArtifactImported" => {
            let ai: ArtifactImported = serde_json::from_value(event_json.clone())
                .map_err(|e| format!("ArtifactImported deserialize: {e}"))?;
            Ok(DomainEvent::ArtifactImported(ai))
        }
        "ArtifactVersionCreated" => {
            let av: ArtifactVersionCreated = serde_json::from_value(event_json.clone())
                .map_err(|e| format!("ArtifactVersionCreated deserialize: {e}"))?;
            Ok(DomainEvent::ArtifactVersionCreated(av))
        }
        "ArtifactLinkedToTopic" => serde_json::from_value(event_json.clone())
            .map(DomainEvent::ArtifactLinkedToTopic)
            .map_err(|error| format!("ArtifactLinkedToTopic deserialize: {error}")),
        "ArtifactImpactRecorded" => serde_json::from_value(event_json.clone())
            .map(DomainEvent::ArtifactImpactRecorded)
            .map_err(|error| format!("ArtifactImpactRecorded deserialize: {error}")),
        "CommentAnchored" => {
            let ca: CommentAnchored = serde_json::from_value(event_json.clone())
                .map_err(|e| format!("CommentAnchored deserialize: {e}"))?;
            Ok(DomainEvent::CommentAnchored(ca))
        }
        "ConstitutionAmended" => Ok(DomainEvent::ConstitutionAmended(
            constitution_amended_from_json(event_json)?,
        )),
        "ConstitutionGenesis" => Ok(DomainEvent::ConstitutionGenesis(
            constitution_genesis_from_json(event_json)?,
        )),
        "DataProcessingApproved" => {
            let approval: ideapot_application::DataProcessingApproved =
                serde_json::from_value(event_json.clone())
                    .map_err(|e| format!("DataProcessingApproved deserialize: {e}"))?;
            Ok(DomainEvent::DataProcessingApproved(approval))
        }
        "DataProcessingApprovalSet" => serde_json::from_value(event_json.clone())
            .map(DomainEvent::DataProcessingApprovalSet)
            .map_err(|error| format!("DataProcessingApprovalSet deserialize: {error}")),
        "DataProcessingApprovalRevoked" => serde_json::from_value(event_json.clone())
            .map(DomainEvent::DataProcessingApprovalRevoked)
            .map_err(|error| format!("DataProcessingApprovalRevoked deserialize: {error}")),
        "RoundOpened" => Ok(DomainEvent::RoundOpened(round_opened_from_json(
            event_json,
        )?)),
        "TopicOpened" => serde_json::from_value::<TopicOpened>(event_json.clone())
            .map(DomainEvent::TopicOpened)
            .map_err(|error| format!("TopicOpened deserialize: {error}")),
        "TopicMemberAdmitted" => serde_json::from_value::<TopicMemberAdmitted>(event_json.clone())
            .map(DomainEvent::TopicMemberAdmitted)
            .map_err(|error| format!("TopicMemberAdmitted deserialize: {error}")),
        "TopicMemberRemoved" => serde_json::from_value::<TopicMemberRemoved>(event_json.clone())
            .map(DomainEvent::TopicMemberRemoved)
            .map_err(|error| format!("TopicMemberRemoved deserialize: {error}")),
        "TopicMemberRelated" => serde_json::from_value::<TopicMemberRelated>(event_json.clone())
            .map(DomainEvent::TopicMemberRelated)
            .map_err(|error| format!("TopicMemberRelated deserialize: {error}")),
        "TopicKeyQuestionPosed" => {
            serde_json::from_value::<ideapot_application::TopicKeyQuestionPosed>(event_json.clone())
                .map(DomainEvent::TopicKeyQuestionPosed)
                .map_err(|error| error.to_string())
        }
        "AlignmentRecorded" => {
            serde_json::from_value::<ideapot_application::AlignmentRecorded>(event_json.clone())
                .map(DomainEvent::AlignmentRecorded)
                .map_err(|error| error.to_string())
        }
        "AlignmentInvalidated" => {
            serde_json::from_value::<ideapot_application::AlignmentInvalidated>(event_json.clone())
                .map(DomainEvent::AlignmentInvalidated)
                .map_err(|error| error.to_string())
        }
        "TopicContextAdvanced" => {
            serde_json::from_value::<ideapot_application::TopicContextAdvanced>(event_json.clone())
                .map(DomainEvent::TopicContextAdvanced)
                .map_err(|error| error.to_string())
        }
        "MaterialRevised" => {
            serde_json::from_value::<ideapot_application::MaterialRevised>(event_json.clone())
                .map(DomainEvent::MaterialRevised)
                .map_err(|error| error.to_string())
        }
        "MaterialWithdrawn" => {
            serde_json::from_value::<ideapot_application::MaterialWithdrawn>(event_json.clone())
                .map(DomainEvent::MaterialWithdrawn)
                .map_err(|error| error.to_string())
        }
        "MaterialDeletionRequested" => serde_json::from_value::<
            ideapot_application::MaterialDeletionRequested,
        >(event_json.clone())
        .map(DomainEvent::MaterialDeletionRequested)
        .map_err(|error| error.to_string()),
        "MaterialAccessLost" => {
            serde_json::from_value::<ideapot_application::MaterialAccessLost>(event_json.clone())
                .map(DomainEvent::MaterialAccessLost)
                .map_err(|error| error.to_string())
        }
        "MaterialUpstreamChanged" => serde_json::from_value::<
            ideapot_application::MaterialUpstreamChanged,
        >(event_json.clone())
        .map(DomainEvent::MaterialUpstreamChanged)
        .map_err(|error| error.to_string()),
        "MaterialAccessRestored" => serde_json::from_value::<
            ideapot_application::MaterialAccessRestored,
        >(event_json.clone())
        .map(DomainEvent::MaterialAccessRestored)
        .map_err(|error| error.to_string()),
        "StanceRecorded" => {
            serde_json::from_value::<ideapot_application::StanceRecorded>(event_json.clone())
                .map(DomainEvent::StanceRecorded)
                .map_err(|error| error.to_string())
        }
        "DecisionProposed" => {
            serde_json::from_value::<ideapot_application::DecisionProposed>(event_json.clone())
                .map(DomainEvent::DecisionProposed)
                .map_err(|error| error.to_string())
        }
        "DecisionRevised" => {
            serde_json::from_value::<ideapot_application::DecisionRevised>(event_json.clone())
                .map(DomainEvent::DecisionRevised)
                .map_err(|error| error.to_string())
        }
        "DecisionStatementRecorded" => serde_json::from_value::<
            ideapot_application::DecisionStatementRecorded,
        >(event_json.clone())
        .map(DomainEvent::DecisionStatementRecorded)
        .map_err(|error| error.to_string()),
        "DecisionOfficialized" => {
            serde_json::from_value::<ideapot_application::DecisionOfficialized>(event_json.clone())
                .map(DomainEvent::DecisionOfficialized)
                .map_err(|error| error.to_string())
        }
        "TopicPurposeRevised" => {
            serde_json::from_value::<ideapot_application::TopicPurposeRevised>(event_json.clone())
                .map(DomainEvent::TopicPurposeRevised)
                .map_err(|error| error.to_string())
        }
        "TopicProfileRevised" => {
            serde_json::from_value::<ideapot_application::TopicProfileRevised>(event_json.clone())
                .map(DomainEvent::TopicProfileRevised)
                .map_err(|error| error.to_string())
        }
        "TopicInvariantProposed" => serde_json::from_value::<
            ideapot_application::TopicInvariantProposed,
        >(event_json.clone())
        .map(DomainEvent::TopicInvariantProposed)
        .map_err(|error| error.to_string()),
        "TopicInvariantRevised" => {
            serde_json::from_value::<ideapot_application::TopicInvariantRevised>(event_json.clone())
                .map(DomainEvent::TopicInvariantRevised)
                .map_err(|error| error.to_string())
        }
        "MaterialRegistered" => {
            serde_json::from_value::<ideapot_application::MaterialRegistered>(event_json.clone())
                .map(DomainEvent::MaterialRegistered)
                .map_err(|error| error.to_string())
        }
        "ItemShared" => {
            serde_json::from_value::<ideapot_application::ItemShared>(event_json.clone())
                .map(DomainEvent::ItemShared)
                .map_err(|error| error.to_string())
        }
        "ShareStopped" => {
            serde_json::from_value::<ideapot_application::ShareStopped>(event_json.clone())
                .map(DomainEvent::ShareStopped)
                .map_err(|error| error.to_string())
        }
        "ClaimRecorded" => {
            serde_json::from_value::<ideapot_application::ClaimRecorded>(event_json.clone())
                .map(DomainEvent::ClaimRecorded)
                .map_err(|error| error.to_string())
        }
        "ClaimReviewed" => {
            serde_json::from_value::<ideapot_application::ClaimReviewed>(event_json.clone())
                .map(DomainEvent::ClaimReviewed)
                .map_err(|error| error.to_string())
        }
        "ClaimRelated" => {
            serde_json::from_value::<ideapot_application::ClaimRelated>(event_json.clone())
                .map(DomainEvent::ClaimRelated)
                .map_err(|error| error.to_string())
        }
        "ObjectionRaised" => {
            serde_json::from_value::<ideapot_application::ObjectionRaised>(event_json.clone())
                .map(DomainEvent::ObjectionRaised)
                .map_err(|error| error.to_string())
        }
        "ObjectionPositionMaintained" => serde_json::from_value::<
            ideapot_application::ObjectionPositionMaintained,
        >(event_json.clone())
        .map(DomainEvent::ObjectionPositionMaintained)
        .map_err(|error| error.to_string()),
        "ObjectionResolved" => {
            serde_json::from_value::<ideapot_application::ObjectionResolved>(event_json.clone())
                .map(DomainEvent::ObjectionResolved)
                .map_err(|error| error.to_string())
        }
        other => Err(format!("unknown event_type: {other}")),
    }
}

pub fn verify_reconstructed_event_payload(
    event_type: &str,
    event: &DomainEvent,
    payload: &CanonicalBytes,
) -> Result<(), String> {
    let reconstructed_payload = ideapot_application::canonicalize(event);
    if reconstructed_payload.as_bytes() == payload.as_bytes() {
        Ok(())
    } else {
        Err(format!(
            "{event_type} metadata diverges from stored canonical payload"
        ))
    }
}

/// Typed checkpoint row from stored columns; a row the schema constraints
/// should have prevented is corruption, reported without echoing its contents.
pub(crate) fn checkpoint_stream_tail(
    stream_id: Uuid,
    version: i64,
    hash: &[u8],
) -> Result<ideapot_application::checkpoint::StreamTail, ideapot_application::ports::PortError> {
    let corrupt =
        || ideapot_application::ports::PortError::Unavailable("corrupt stream tail row".to_owned());
    Ok(ideapot_application::checkpoint::StreamTail {
        stream_id,
        version: u64::try_from(version)
            .ok()
            .filter(|version| *version > 0)
            .ok_or_else(corrupt)?,
        tail: hash.try_into().map_err(|_| corrupt())?,
    })
}

/// Rows fetched per keyset page of a ledger verification read; the only row
/// buffer such a read holds, whatever the event count.
pub(crate) const VERIFY_PAGE_ROWS: usize = 256;

/// Where a stored row sits, read from the identity columns before any content
/// column is decoded.
#[derive(Clone, Copy)]
pub(crate) struct LedgerRowCoordinates {
    pub(crate) global_seq: u64,
    pub(crate) stream_id: Uuid,
    pub(crate) version: u64,
}

impl LedgerRowCoordinates {
    /// `None` for a row no schema constraint allows: only the canonical
    /// lowercase hyphenated stream spelling, a positive sequence and a
    /// positive version identify a row. Such a row cannot be located.
    pub(crate) fn parse(global_seq: i64, stream_id: &str, version: i64) -> Option<Self> {
        let stream: Uuid = stream_id.parse().ok()?;
        if stream.hyphenated().to_string() != stream_id {
            return None;
        }
        Some(Self {
            global_seq: u64::try_from(global_seq).ok().filter(|seq| *seq > 0)?,
            stream_id: stream,
            version: u64::try_from(version).ok().filter(|version| *version > 0)?,
        })
    }
}

/// Comparison facts of one stored row. `header` is `None` when the content
/// columns do not reconstruct the hash-bound payload. A hash column that is
/// not 32 bytes can never link, so it is reported as a stored hash that
/// differs from its recomputation.
pub(crate) fn ledger_row_facts(
    at: LedgerRowCoordinates,
    header: Option<&ideapot_kernel::hashchain::EventHeader>,
    prev_hash: &[u8],
    stored_hash: &[u8],
) -> ideapot_application::checkpoint::LedgerRowFacts {
    let facts =
        |prev_hash, stored_hash, computed_hash| ideapot_application::checkpoint::LedgerRowFacts {
            global_seq: at.global_seq,
            stream_id: at.stream_id,
            version: at.version,
            payload_valid: header.is_some(),
            prev_hash,
            stored_hash,
            computed_hash,
        };
    let (Ok(prev), Ok(stored)) = (
        <[u8; 32]>::try_from(prev_hash),
        <[u8; 32]>::try_from(stored_hash),
    ) else {
        return facts([0; 32], [0; 32], [0xff; 32]);
    };
    let computed = header.map_or(stored, |header| {
        *ideapot_kernel::hashchain::event_hash(
            &ideapot_kernel::canonical::Hash::from_bytes(prev),
            header,
        )
        .as_bytes()
    });
    facts(prev, stored, computed)
}

/// Whether a ledger position is a commit boundary, given the `command_id` of
/// the row at the position (`own`, `None` when no row is there) and of the row
/// after it (`next`, `None` when the position is the head). A batch shares one
/// command id, so equal ids cannot be told apart from a batch: the position is
/// proven to be a boundary only when its row exists and the next row, if any,
/// carries another command id.
pub(crate) fn is_commit_boundary(own: Option<&str>, next: Option<&str>) -> bool {
    own.is_some_and(|own| next != Some(own))
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commit_boundary_needs_an_own_row_and_a_different_or_absent_next_command() {
        // No row at the position: never a boundary, with or without a successor.
        assert!(!is_commit_boundary(None, None));
        assert!(!is_commit_boundary(None, Some("a")));
        // The head: its own row has no successor.
        assert!(is_commit_boundary(Some("a"), None));
        // The next row belongs to another command.
        assert!(is_commit_boundary(Some("a"), Some("b")));
        // The next row shares the command id: a batch spans the position.
        assert!(!is_commit_boundary(Some("a"), Some("a")));
    }

    #[test]
    fn sharing_policy_payloads_round_trip_without_changing_canonical_bytes() {
        use ideapot_application::sharing_policy::{
            SharingAdminDesignated, SharingAdminRevoked, SharingAudience, SharingDefaultSet,
            SharingScope,
        };

        let id = Uuid::from_u128;
        let events = [
            (
                DomainEvent::SharingAdminDesignated(SharingAdminDesignated {
                    account: id(2),
                    designated_by: id(3),
                }),
                include_str!("../../domain/tests/golden/sharing_admin_designated.canonical.hex"),
            ),
            (
                DomainEvent::SharingAdminRevoked(SharingAdminRevoked {
                    account: id(2),
                    revoked_by: id(3),
                }),
                include_str!("../../domain/tests/golden/sharing_admin_revoked.canonical.hex"),
            ),
            (
                DomainEvent::SharingDefaultSet(SharingDefaultSet {
                    scope: SharingScope::Workspace,
                    audience: SharingAudience::OnlyMe,
                    set_by: id(3),
                }),
                include_str!("../../domain/tests/golden/sharing_default_workspace_only_me.canonical.hex"),
            ),
            (
                DomainEvent::SharingDefaultSet(SharingDefaultSet {
                    scope: SharingScope::Workspace,
                    audience: SharingAudience::TopicMembers,
                    set_by: id(3),
                }),
                include_str!("../../domain/tests/golden/sharing_default_workspace_topic_members.canonical.hex"),
            ),
            (
                DomainEvent::SharingDefaultSet(SharingDefaultSet {
                    scope: SharingScope::Topic { topic_id: id(1) },
                    audience: SharingAudience::OnlyMe,
                    set_by: id(3),
                }),
                include_str!("../../domain/tests/golden/sharing_default_topic_only_me.canonical.hex"),
            ),
            (
                DomainEvent::SharingDefaultSet(SharingDefaultSet {
                    scope: SharingScope::Topic { topic_id: id(1) },
                    audience: SharingAudience::TopicMembers,
                    set_by: id(3),
                }),
                include_str!("../../domain/tests/golden/sharing_default_topic_topic_members.canonical.hex"),
            ),
        ];
        for (event, golden) in events {
            let kind = crate::event_wire::event_type_name(&event);
            let payload = crate::event_wire::domain_event_payload(&event).unwrap();
            let metadata = serde_json::json!({ "event": payload });
            let stored =
                CanonicalBytes::from_storage(bytes_from_hex(golden.trim(), 16 * 1024).unwrap());
            let decoded = reconstruct_event(kind, &metadata).unwrap();
            assert_eq!(decoded, event);
            verify_reconstructed_event_payload(kind, &decoded, &stored).unwrap();
            assert_eq!(
                crate::event_wire::domain_event_payload(&decoded).unwrap(),
                metadata["event"]
            );
        }
    }

    #[test]
    fn connector_scope_payloads_round_trip_without_changing_canonical_bytes() {
        use ideapot_application::{
            ConnectorKind, ConnectorScopeEvent, ConnectorScopeGranted, ConnectorScopeRevoked,
            WebScope,
        };

        let id = Uuid::from_u128;
        let events = [
            (
                DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeGranted(
                    ConnectorScopeGranted {
                        topic_id: id(1),
                        grant_id: id(2),
                        connection: "fake-docs".to_owned(),
                        kind: ConnectorKind::Web,
                        scope: ideapot_application::ContentRef {
                            content_id: id(3),
                            version: 1,
                        },
                        scope_sha256: WebScope::new(
                            "http://connector-fake:8090",
                            Some("/docs/scoped/"),
                        )
                        .unwrap()
                        .digest(),
                        granted_by: id(4),
                    },
                )),
                include_str!("../../domain/tests/golden/connector_scope_granted.canonical.hex"),
            ),
            (
                DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeRevoked(
                    ConnectorScopeRevoked {
                        topic_id: id(1),
                        grant_id: id(2),
                        revoked_by: id(4),
                    },
                )),
                include_str!("../../domain/tests/golden/connector_scope_revoked.canonical.hex"),
            ),
        ];
        for (event, golden) in events {
            let kind = crate::event_wire::event_type_name(&event);
            let payload = crate::event_wire::domain_event_payload(&event).unwrap();
            let metadata = serde_json::json!({ "event": payload });
            let stored =
                CanonicalBytes::from_storage(bytes_from_hex(golden.trim(), 16 * 1024).unwrap());
            let decoded = reconstruct_event(kind, &metadata).unwrap();
            assert_eq!(decoded, event);
            verify_reconstructed_event_payload(kind, &decoded, &stored).unwrap();
            assert_eq!(
                crate::event_wire::domain_event_payload(&decoded).unwrap(),
                metadata["event"]
            );
        }
    }

    #[test]
    fn data_processing_payloads_round_trip_through_wire_and_canonical_bytes() {
        use ideapot_application::{
            ApprovalCriteria, DataProcessingApprovalRevoked, DataProcessingApprovalSet,
        };
        let id = Uuid::from_u128;
        let set = |criteria: ApprovalCriteria| DataProcessingApprovalSet {
            topic_id: id(2),
            provider: "openai".into(),
            model_id: "gpt-6-luna".into(),
            purpose: "demo".into(),
            store_responses: false,
            hosted_tools: vec![],
            approver_id: id(3),
            criteria,
        };
        let events = [
            DomainEvent::DataProcessingApprovalSet(set(ApprovalCriteria::default())),
            DomainEvent::DataProcessingApprovalSet(set(ApprovalCriteria {
                training_use_excluded: Some(true),
                abuse_log_retention_accepted: Some(true),
                abuse_log_note: Some("Reviewed provider terms.".into()),
                subprocessors_reviewed_on: Some("2026-12-07".into()),
            })),
            DomainEvent::DataProcessingApprovalRevoked(DataProcessingApprovalRevoked {
                topic_id: id(2),
                provider: "openai".into(),
                purpose: "demo".into(),
                revoked_by: id(3),
            }),
        ];
        for event in events {
            let kind = crate::event_wire::event_type_name(&event);
            let payload = crate::event_wire::domain_event_payload(&event).unwrap();
            let metadata = serde_json::json!({ "event": payload });
            let stored = ideapot_application::canonicalize(&event);
            let decoded = reconstruct_event(kind, &metadata).unwrap();
            assert_eq!(decoded, event);
            verify_reconstructed_event_payload(kind, &decoded, &stored).unwrap();
            assert_eq!(
                crate::event_wire::domain_event_payload(&decoded).unwrap(),
                metadata["event"]
            );
        }
    }

    #[test]
    fn anchor_receipt_hex_decode_is_bounded() {
        let too_long_receipt = "00".repeat((MAX_ANCHOR_RECEIPT_HEX_CHARS / 2) + 1);
        let metadata = serde_json::json!({
            "event": {
                "anchor_kind": "rekor",
                "receipt": too_long_receipt,
                "target_hash": ideapot_kernel::canonical::Hash::from_bytes([0x11; 32]),
            }
        });

        let error = reconstruct_event("AnchorReceiptRecorded", &metadata)
            .expect_err("oversized anchor receipt hex must be rejected before allocation");
        assert!(
            error.contains("hex string too long"),
            "unexpected oversized receipt error: {error}"
        );
    }

    #[test]
    fn reconstructed_event_must_match_stored_payload() {
        let event = DomainEvent::AnchorReceiptRecorded(AnchorReceiptRecorded {
            anchor_kind: "rekor".to_owned(),
            receipt: vec![0x01, 0x02],
            target_hash: ideapot_kernel::canonical::Hash::from_bytes([0x22; 32]),
        });
        let mismatched_payload = CanonicalBytes::from_storage(vec![0x00]);

        let error = verify_reconstructed_event_payload(
            "AnchorReceiptRecorded",
            &event,
            &mismatched_payload,
        )
        .expect_err("metadata-derived event must not diverge from stored payload");
        assert!(
            error.contains("metadata diverges from stored canonical payload"),
            "unexpected payload mismatch error: {error}"
        );
    }

    #[test]
    fn artifact_reaction_payloads_round_trip_through_wire_and_hash_bound_ledger() {
        use ideapot_application::{
            ArtifactImpactRecorded, ArtifactLinkedToTopic, ChangeCause, ChangeCauseKind,
            ChangeTarget,
        };
        let id = Uuid::from_u128;
        let events = [
            (
                DomainEvent::ArtifactLinkedToTopic(ArtifactLinkedToTopic {
                    artifact_id: id(3),
                    artifact_version: 1,
                    topic_id: id(1),
                    invariant_ids: vec![id(2), id(4)],
                    linked_by: id(8),
                }),
                include_str!("../../domain/tests/golden/artifact_linked_to_topic.canonical.hex"),
            ),
            (
                DomainEvent::ArtifactImpactRecorded(ArtifactImpactRecorded {
                    artifact_id: id(3),
                    artifact_version: 1,
                    topic_id: id(1),
                    invariant_id: id(2),
                    cause: ChangeCause {
                        kind: ChangeCauseKind::InvariantRevised,
                        target: ChangeTarget::Invariant { id: id(2) },
                        event_id: id(9),
                    },
                }),
                include_str!("../../domain/tests/golden/artifact_impact_recorded.canonical.hex"),
            ),
        ];
        for (event, golden) in events {
            let kind = crate::event_wire::event_type_name(&event);
            let payload = crate::event_wire::domain_event_payload(&event).unwrap();
            let metadata = serde_json::json!({ "event": payload });
            let decoded = reconstruct_event(kind, &metadata).unwrap();
            assert_eq!(decoded, event);
            let canonical = ideapot_application::canonicalize(&decoded);
            let stored =
                CanonicalBytes::from_storage(bytes_from_hex(golden.trim(), 16 * 1024).unwrap());
            verify_reconstructed_event_payload(kind, &decoded, &stored).unwrap();
            assert_eq!(canonical, stored);
        }
    }

    #[test]
    fn decision_officialized_round_trips_through_wire_and_hash_bound_ledger() {
        use ideapot_application::{ContentRef, DecisionOfficialized, OfficialAgreement};
        let id = Uuid::from_u128;
        let event = DomainEvent::DecisionOfficialized(DecisionOfficialized {
            schema_version: 1,
            official_version: 1,
            decision_id: id(2),
            topic_id: id(1),
            wording_version: 2,
            topic_version: 8,
            wording: ContentRef {
                content_id: id(6),
                version: 1,
            },
            conditions: Some(ContentRef {
                content_id: id(4),
                version: 2,
            }),
            uncertainty: None,
            agreements: vec![
                OfficialAgreement {
                    member: id(5),
                    statement_id: id(9),
                },
                OfficialAgreement {
                    member: id(11),
                    statement_id: id(12),
                },
            ],
            officialized_by: id(11),
        });
        let kind = crate::event_wire::event_type_name(&event);
        assert_eq!(kind, "DecisionOfficialized");
        let payload = crate::event_wire::domain_event_payload(&event).unwrap();
        let metadata = serde_json::json!({ "event": payload });
        let decoded = reconstruct_event(kind, &metadata).unwrap();
        assert_eq!(decoded, event);
        let stored = CanonicalBytes::from_storage(
            bytes_from_hex(
                include_str!(
                    "../../domain/tests/golden/agreement_decision_officialized.canonical.hex"
                )
                .trim(),
                16 * 1024,
            )
            .unwrap(),
        );
        verify_reconstructed_event_payload(kind, &decoded, &stored).unwrap();
        assert_eq!(ideapot_application::canonicalize(&decoded), stored);
    }

    #[test]
    fn legacy_material_and_claim_causes_still_decode_to_frozen_bytes() {
        let id = Uuid::from_u128;
        let cases = [
            (
                serde_json::json!({
                    "event": {
                        "schema_version": 1,
                        "alignment_id": id(6),
                        "topic_id": id(1),
                        "member": id(5),
                        "topic_version": 8,
                        "material_id": id(2),
                        "material_version": 4
                    }
                }),
                include_str!("../../domain/tests/golden/alignment_invalidated.canonical.hex"),
            ),
            (
                serde_json::json!({
                    "event": {
                        "schema_version": 1,
                        "alignment_id": id(11),
                        "topic_id": id(1),
                        "member": id(8),
                        "topic_version": 4,
                        "cause": {
                            "kind": "ClaimCorrected",
                            "target": { "Claim": { "id": id(2) } },
                            "event_id": id(9)
                        }
                    }
                }),
                include_str!("../../domain/tests/golden/claim_corrected_alignment.canonical.hex"),
            ),
        ];
        for (metadata, golden) in cases {
            let event = reconstruct_event("AlignmentInvalidated", &metadata).unwrap();
            let stored =
                CanonicalBytes::from_storage(bytes_from_hex(golden.trim(), 16 * 1024).unwrap());
            verify_reconstructed_event_payload("AlignmentInvalidated", &event, &stored).unwrap();
        }
    }
}
