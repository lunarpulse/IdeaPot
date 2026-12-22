// `RecordedEventWire` owns the explicit JSON DTO boundary. Canonical bytes
// remain the event-store representation; this translator creates its separate
// browser/SSE payload required by the wire contract.
#![allow(clippy::disallowed_types)]

use ideapot_application::{
    AnchorReceiptRecorded, ApprovalPolicy, Constitution, ConstitutionAmended, ConstitutionGenesis,
    DomainEvent, FrozenPolicyInputs, GroundingFormula, LazyConsensusPolicy, PolicySlice,
    RecordedDomainEvent, RoundOpened, VoteBudgetPolicy, WeightFormula,
};
use ideapot_kernel::{hashchain::ActorKind, Decimal};
use ideapot_wire::{ActorKindWire, ActorWire, RecordedEventWire};

pub fn recorded_event_to_wire(recorded: &RecordedDomainEvent) -> Result<RecordedEventWire, String> {
    Ok(RecordedEventWire {
        event_id: recorded.header.event_id,
        stream_id: recorded.header.stream_id,
        schema_version: recorded.header.schema_version,
        actor: ActorWire {
            kind: actor_kind_to_wire(&recorded.header.actor.kind),
            id: recorded.header.actor.id.clone(),
        },
        recorded_at: recorded.header.recorded_at,
        kind: event_type_name(&recorded.event).to_owned(),
        payload: domain_event_payload(&recorded.event)?,
        provenance_causation: None,
        cost: None,
        source_capability: None,
    })
}

/// Ledger `event_type` names of the only events notification policy reads:
/// registrations and share transitions. The SQL filters bind this list.
#[cfg(any(feature = "pg", feature = "turso"))]
pub(crate) const NOTIFICATION_POLICY_EVENT_TYPES: [&str; 3] =
    ["MaterialRegistered", "ItemShared", "ShareStopped"];

pub(crate) fn event_type_name(event: &DomainEvent) -> &'static str {
    match event {
        DomainEvent::AiSession(_) => "AiSession",
        DomainEvent::ExpertExchange(_) => "ExpertExchange",
        DomainEvent::Notification(_) => "Notification",
        DomainEvent::Execution(_) => "Execution",
        DomainEvent::Reconsideration(_) => "Reconsideration",
        DomainEvent::ScopeObjection(_) => "ScopeObjection",
        DomainEvent::ClientRelay(_) => "ClientRelay",
        DomainEvent::GeneratedArtifact(_) => "GeneratedArtifact",
        DomainEvent::Concept(_) => "Concept",
        DomainEvent::Delivery(_) => "Delivery",
        DomainEvent::ConnectorScope(_) => "ConnectorScope",
        DomainEvent::AnchorReceiptRecorded(_) => "AnchorReceiptRecorded",
        DomainEvent::ArtifactImported(_) => "ArtifactImported",
        DomainEvent::ArtifactVersionCreated(_) => "ArtifactVersionCreated",
        DomainEvent::ArtifactLinkedToTopic(_) => "ArtifactLinkedToTopic",
        DomainEvent::ArtifactImpactRecorded(_) => "ArtifactImpactRecorded",
        DomainEvent::CommentAdded(_) => "CommentAdded",
        DomainEvent::CommentAnchored(_) => "CommentAnchored",
        DomainEvent::ConstitutionAmended(_) => "ConstitutionAmended",
        DomainEvent::ConstitutionGenesis(_) => "ConstitutionGenesis",
        DomainEvent::DataProcessingApproved(_) => "DataProcessingApproved",
        DomainEvent::DataProcessingApprovalSet(_) => "DataProcessingApprovalSet",
        DomainEvent::DataProcessingApprovalRevoked(_) => "DataProcessingApprovalRevoked",
        DomainEvent::SharingAdminDesignated(_) => "SharingAdminDesignated",
        DomainEvent::SharingAdminRevoked(_) => "SharingAdminRevoked",
        DomainEvent::SharingDefaultSet(_) => "SharingDefaultSet",
        DomainEvent::RoundOpened(_) => "RoundOpened",
        DomainEvent::TopicPurposeRevised(_) => "TopicPurposeRevised",
        DomainEvent::TopicProfileRevised(_) => "TopicProfileRevised",
        DomainEvent::TopicKeyQuestionPosed(_) => "TopicKeyQuestionPosed",
        DomainEvent::AlignmentRecorded(_) => "AlignmentRecorded",
        DomainEvent::AlignmentInvalidated(_) => "AlignmentInvalidated",
        DomainEvent::TopicContextAdvanced(_) => "TopicContextAdvanced",
        DomainEvent::MaterialRevised(_) => "MaterialRevised",
        DomainEvent::MaterialWithdrawn(_) => "MaterialWithdrawn",
        DomainEvent::MaterialDeletionRequested(_) => "MaterialDeletionRequested",
        DomainEvent::MaterialAccessLost(_) => "MaterialAccessLost",
        DomainEvent::MaterialUpstreamChanged(_) => "MaterialUpstreamChanged",
        DomainEvent::MaterialAccessRestored(_) => "MaterialAccessRestored",
        DomainEvent::StanceRecorded(_) => "StanceRecorded",
        DomainEvent::DecisionProposed(_) => "DecisionProposed",
        DomainEvent::DecisionRevised(_) => "DecisionRevised",
        DomainEvent::DecisionStatementRecorded(_) => "DecisionStatementRecorded",
        DomainEvent::DecisionOfficialized(_) => "DecisionOfficialized",
        DomainEvent::TopicInvariantProposed(_) => "TopicInvariantProposed",
        DomainEvent::TopicInvariantRevised(_) => "TopicInvariantRevised",
        DomainEvent::MaterialRegistered(_) => "MaterialRegistered",
        DomainEvent::ItemShared(_) => "ItemShared",
        DomainEvent::ShareStopped(_) => "ShareStopped",
        DomainEvent::ClaimRecorded(_) => "ClaimRecorded",
        DomainEvent::ClaimReviewed(_) => "ClaimReviewed",
        DomainEvent::ClaimRelated(_) => "ClaimRelated",
        DomainEvent::ObjectionRaised(_) => "ObjectionRaised",
        DomainEvent::ObjectionPositionMaintained(_) => "ObjectionPositionMaintained",
        DomainEvent::ObjectionResolved(_) => "ObjectionResolved",
        DomainEvent::TopicMemberAdmitted(_) => "TopicMemberAdmitted",
        DomainEvent::TopicMemberRemoved(_) => "TopicMemberRemoved",
        DomainEvent::TopicMemberRelated(_) => "TopicMemberRelated",
        DomainEvent::TopicOpened(_) => "TopicOpened",
    }
}

pub(crate) fn domain_event_payload(event: &DomainEvent) -> Result<serde_json::Value, String> {
    let payload = match event {
        DomainEvent::AiSession(event) => serde_json::to_value(event),
        DomainEvent::ExpertExchange(event) => serde_json::to_value(event),
        DomainEvent::Notification(event) => serde_json::to_value(event),
        DomainEvent::Execution(event) => serde_json::to_value(event),
        DomainEvent::Reconsideration(event) => serde_json::to_value(event),
        DomainEvent::ScopeObjection(event) => serde_json::to_value(event),
        DomainEvent::ClientRelay(event) => serde_json::to_value(event),
        DomainEvent::GeneratedArtifact(event) => serde_json::to_value(event),
        DomainEvent::Concept(event) => serde_json::to_value(event),
        DomainEvent::Delivery(event) => serde_json::to_value(event),
        DomainEvent::ConnectorScope(event) => serde_json::to_value(event),
        DomainEvent::AnchorReceiptRecorded(event) => Ok(anchor_receipt_recorded_to_json(event)),
        DomainEvent::ArtifactImported(event) => serde_json::to_value(event),
        DomainEvent::ArtifactVersionCreated(event) => serde_json::to_value(event),
        DomainEvent::ArtifactLinkedToTopic(event) => serde_json::to_value(event),
        DomainEvent::ArtifactImpactRecorded(event) => serde_json::to_value(event),
        DomainEvent::CommentAdded(event) => serde_json::to_value(event),
        DomainEvent::CommentAnchored(event) => serde_json::to_value(event),
        DomainEvent::ConstitutionAmended(event) => Ok(constitution_amended_to_json(event)),
        DomainEvent::ConstitutionGenesis(event) => Ok(constitution_genesis_to_json(event)),
        DomainEvent::DataProcessingApproved(event) => serde_json::to_value(event),
        DomainEvent::DataProcessingApprovalSet(event) => serde_json::to_value(event),
        DomainEvent::DataProcessingApprovalRevoked(event) => serde_json::to_value(event),
        DomainEvent::SharingAdminDesignated(event) => serde_json::to_value(event),
        DomainEvent::SharingAdminRevoked(event) => serde_json::to_value(event),
        DomainEvent::SharingDefaultSet(event) => serde_json::to_value(event),
        DomainEvent::RoundOpened(event) => Ok(round_opened_to_json(event)),
        DomainEvent::TopicPurposeRevised(event) => serde_json::to_value(event),
        DomainEvent::TopicProfileRevised(event) => serde_json::to_value(event),
        DomainEvent::TopicKeyQuestionPosed(event) => serde_json::to_value(event),
        DomainEvent::AlignmentRecorded(event) => serde_json::to_value(event),
        DomainEvent::AlignmentInvalidated(event) => serde_json::to_value(event),
        DomainEvent::TopicContextAdvanced(event) => serde_json::to_value(event),
        DomainEvent::MaterialRevised(event) => serde_json::to_value(event),
        DomainEvent::MaterialWithdrawn(event) => serde_json::to_value(event),
        DomainEvent::MaterialDeletionRequested(event) => serde_json::to_value(event),
        DomainEvent::MaterialAccessLost(event) => serde_json::to_value(event),
        DomainEvent::MaterialUpstreamChanged(event) => serde_json::to_value(event),
        DomainEvent::MaterialAccessRestored(event) => serde_json::to_value(event),
        DomainEvent::StanceRecorded(event) => serde_json::to_value(event),
        DomainEvent::DecisionProposed(event) => serde_json::to_value(event),
        DomainEvent::DecisionRevised(event) => serde_json::to_value(event),
        DomainEvent::DecisionStatementRecorded(event) => serde_json::to_value(event),
        DomainEvent::DecisionOfficialized(event) => serde_json::to_value(event),
        DomainEvent::TopicInvariantProposed(event) => serde_json::to_value(event),
        DomainEvent::TopicInvariantRevised(event) => serde_json::to_value(event),
        DomainEvent::MaterialRegistered(event) => serde_json::to_value(event),
        DomainEvent::ItemShared(event) => serde_json::to_value(event),
        DomainEvent::ShareStopped(event) => serde_json::to_value(event),
        DomainEvent::ClaimRecorded(event) => serde_json::to_value(event),
        DomainEvent::ClaimReviewed(event) => serde_json::to_value(event),
        DomainEvent::ClaimRelated(event) => serde_json::to_value(event),
        DomainEvent::ObjectionRaised(event) => serde_json::to_value(event),
        DomainEvent::ObjectionPositionMaintained(event) => serde_json::to_value(event),
        DomainEvent::ObjectionResolved(event) => serde_json::to_value(event),
        DomainEvent::TopicOpened(event) => serde_json::to_value(event),
        DomainEvent::TopicMemberAdmitted(event) => serde_json::to_value(event),
        DomainEvent::TopicMemberRemoved(event) => serde_json::to_value(event),
        DomainEvent::TopicMemberRelated(event) => serde_json::to_value(event),
    };
    payload.map_err(|error| format!("serialize {} event: {error}", event_type_name(event)))
}

fn actor_kind_to_wire(kind: &ActorKind) -> ActorKindWire {
    match kind {
        ActorKind::Agent => ActorKindWire::Agent,
        ActorKind::Human => ActorKindWire::Human,
        ActorKind::System => ActorKindWire::System,
    }
}

fn anchor_receipt_recorded_to_json(event: &AnchorReceiptRecorded) -> serde_json::Value {
    serde_json::json!({
        "anchor_kind": event.anchor_kind,
        "receipt": fixed_bytes_to_hex(&event.receipt),
        "target_hash": event.target_hash.to_string(),
    })
}

fn constitution_genesis_to_json(event: &ConstitutionGenesis) -> serde_json::Value {
    serde_json::json!({
        "constitution_hash": event.constitution_hash.to_string(),
        "min_reducer_version": event.min_reducer_version,
        "public_key": fixed_bytes_to_hex(&event.public_key),
        "signature": fixed_bytes_to_hex(&event.signature),
    })
}

fn constitution_amended_to_json(event: &ConstitutionAmended) -> serde_json::Value {
    serde_json::json!({
        "constitution": constitution_to_json(&event.constitution),
        "min_reducer_version": event.min_reducer_version,
        "new_constitution_hash": event.new_constitution_hash.to_string(),
        "parent_constitution_hash": event.parent_constitution_hash.to_string(),
    })
}

fn constitution_to_json(constitution: &Constitution) -> serde_json::Value {
    serde_json::json!({
        "approval_policy": approval_policy_to_json(&constitution.approval_policy),
        "grounding_formula": grounding_formula_to_json(&constitution.grounding_formula),
        "lazy_consensus_policy": lazy_consensus_policy_to_json(&constitution.lazy_consensus_policy),
        "vote_budget_policy": vote_budget_policy_to_json(&constitution.vote_budget_policy),
        "weight_formula": weight_formula_to_json(&constitution.weight_formula),
    })
}

fn policy_slice_to_json(slice: &PolicySlice) -> serde_json::Value {
    serde_json::json!({
        "constitution": constitution_to_json(&slice.constitution),
        "interpreter_version": slice.interpreter_version,
    })
}

fn frozen_policy_inputs_to_json(inputs: &FrozenPolicyInputs) -> serde_json::Value {
    serde_json::json!({
        "blast_radius": decimal_to_json(&inputs.blast_radius),
    })
}

fn round_opened_to_json(round: &RoundOpened) -> serde_json::Value {
    serde_json::json!({
        "constitution_version": round.constitution_version.to_string(),
        "frozen_inputs": frozen_policy_inputs_to_json(&round.frozen_inputs),
        "policy_slice": policy_slice_to_json(&round.policy_slice),
        "round_id": round.round_id,
    })
}

fn weight_formula_to_json(formula: &WeightFormula) -> serde_json::Value {
    match formula {
        WeightFormula::LinearV1 {
            w_evidence,
            w_intensity,
            w_relevance,
            w_expertise,
        } => serde_json::json!({
            "LinearV1": {
                "w_evidence": decimal_to_json(w_evidence),
                "w_expertise": decimal_to_json(w_expertise),
                "w_intensity": decimal_to_json(w_intensity),
                "w_relevance": decimal_to_json(w_relevance),
            }
        }),
    }
}

fn grounding_formula_to_json(formula: &GroundingFormula) -> serde_json::Value {
    match formula {
        GroundingFormula::StepV1 { required_strength } => serde_json::json!({
            "StepV1": { "required_strength": decimal_to_json(required_strength) }
        }),
    }
}

fn approval_policy_to_json(policy: &ApprovalPolicy) -> serde_json::Value {
    match policy {
        ApprovalPolicy::ConsentV1 {
            threshold,
            quorum,
            supermajority_fallback,
        } => serde_json::json!({
            "ConsentV1": {
                "quorum": decimal_to_json(quorum),
                "supermajority_fallback": decimal_to_json(supermajority_fallback),
                "threshold": decimal_to_json(threshold),
            }
        }),
    }
}

fn lazy_consensus_policy_to_json(policy: &LazyConsensusPolicy) -> serde_json::Value {
    match policy {
        LazyConsensusPolicy::OpportunityBasedV1 {
            active_window_ms,
            backstop_window_ms,
        } => serde_json::json!({
            "OpportunityBasedV1": {
                "active_window_ms": decimal_to_json(active_window_ms),
                "backstop_window_ms": decimal_to_json(backstop_window_ms),
            }
        }),
    }
}

fn vote_budget_policy_to_json(policy: &VoteBudgetPolicy) -> serde_json::Value {
    match policy {
        VoteBudgetPolicy::FixedPerRoundV1 { budget } => serde_json::json!({
            "FixedPerRoundV1": { "budget": decimal_to_json(budget) }
        }),
    }
}

fn decimal_to_json(value: &Decimal) -> serde_json::Value {
    serde_json::Value::String(value.normalize().to_string())
}

fn fixed_bytes_to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    output
}

#[cfg(all(test, any(feature = "pg", feature = "turso")))]
mod tests {
    use super::*;
    use ideapot_application::{
        ContentRef, ItemShared, MaterialAudience, MaterialRegistered, ShareStopped, SharedItem,
    };
    use ideapot_kernel::Uuid;

    #[test]
    fn notification_policy_event_types_match_the_ledger_event_type_names() {
        let id = Uuid::from_u128(1);
        let reference = ContentRef {
            content_id: id,
            version: 1,
        };
        let events = [
            DomainEvent::MaterialRegistered(MaterialRegistered {
                schema_version: 1,
                material_id: id,
                topic_id: id,
                title: reference.clone(),
                body: reference,
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                audience: MaterialAudience::TopicMembers,
                registered_by: id,
                attachment: None,
                offline: None,
                connector: None,
            }),
            DomainEvent::ItemShared(ItemShared {
                schema_version: 1,
                share_id: id,
                topic_id: id,
                sharer: id,
                recipients: vec![id],
                item: SharedItem::Material { material_id: id },
            }),
            DomainEvent::ShareStopped(ShareStopped {
                schema_version: 1,
                share_id: id,
                topic_id: id,
                stopped_by: id,
            }),
        ];
        let names: Vec<&str> = events.iter().map(event_type_name).collect();
        assert_eq!(names, NOTIFICATION_POLICY_EVENT_TYPES);
    }
}
