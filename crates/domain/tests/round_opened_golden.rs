use ideapot_domain::{
    canonicalize, reference_recorded_round_opened, reference_round_opened_event_hash,
    reference_round_opened_sha256, DomainEvent, RecordedDomainEvent, RoundOpened,
};
use ideapot_kernel::canonical::{sha256, CanonicalBytes};
use ideapot_kernel::hashchain::{event_hash, genesis_prev_hash};

const BYTE_HASH_MISMATCH: &str = "golden byte/hash mismatch";

struct GoldenVector {
    canonical_hex: &'static str,
    sha256_hex: &'static str,
    event_hash_hex: &'static str,
}

fn round_opened_vector() -> GoldenVector {
    GoldenVector {
        canonical_hex: include_str!("golden/round_opened.canonical.hex"),
        sha256_hex: include_str!("golden/round_opened.sha256.hex"),
        event_hash_hex: include_str!("golden/round_opened.event_hash.hex"),
    }
}

#[test]
fn round_opened_reference_golden_replays_byte_for_byte() {
    assert_golden_replays(round_opened_vector(), reference_recorded_round_opened())
        .expect("RoundOpened golden must replay");
}

#[test]
fn round_opened_reverse_field_order_mutant_is_rejected() {
    let record = reference_recorded_round_opened();
    let mutant = mutant_recorded_event_bytes(&record);
    let golden = decode_hex(round_opened_vector().canonical_hex.trim()).expect("valid golden hex");
    assert_ne!(
        mutant, golden,
        "reverse-field-order mutant unexpectedly matched RoundOpened golden bytes"
    );
}

fn assert_golden_replays(vector: GoldenVector, record: RecordedDomainEvent) -> Result<(), String> {
    let canonical = canonicalize(&record);
    let expected_bytes = decode_hex(vector.canonical_hex.trim())?;
    if canonical.as_bytes() != expected_bytes.as_slice() {
        return Err(format!(
            "{BYTE_HASH_MISMATCH}: expected {} bytes, got {}",
            expected_bytes.len(),
            canonical.as_bytes().len()
        ));
    }
    let digest = sha256(&canonical);
    if digest.to_string() != vector.sha256_hex.trim() {
        return Err(format!("sha256 mismatch: got {digest}"));
    }
    let event_digest = event_hash(&genesis_prev_hash(), &record.header);
    if event_digest.to_string() != vector.event_hash_hex.trim() {
        return Err(format!("event hash mismatch: got {event_digest}"));
    }
    assert_eq!(
        reference_round_opened_sha256().to_string(),
        vector.sha256_hex.trim()
    );
    assert_eq!(
        reference_round_opened_event_hash().to_string(),
        vector.event_hash_hex.trim()
    );
    Ok(())
}

fn mutant_recorded_event_bytes(record: &RecordedDomainEvent) -> Vec<u8> {
    let header_bytes = canonical_root(canonicalize(&record.header));
    let event_bytes = mutant_event_bytes(&record.event);
    versioned(map_bytes_in_given_order(vec![
        ("header", header_bytes),
        ("event", event_bytes),
    ]))
}

fn mutant_event_bytes(event: &DomainEvent) -> Vec<u8> {
    match event {
        DomainEvent::RoundOpened(round) => versioned(map_bytes_in_given_order(vec![(
            "RoundOpened",
            mutant_round_opened_bytes(round),
        )])),
        DomainEvent::AiSession(_)
        | DomainEvent::ExpertExchange(_)
        | DomainEvent::Notification(_)
        | DomainEvent::Execution(_)
        | DomainEvent::AlignmentRecorded(_)
        | DomainEvent::StanceRecorded(_)
        | DomainEvent::DecisionProposed(_)
        | DomainEvent::DecisionRevised(_)
        | DomainEvent::DecisionStatementRecorded(_)
        | DomainEvent::DecisionOfficialized(_)
        | DomainEvent::Reconsideration(_)
        | DomainEvent::ScopeObjection(_)
        | DomainEvent::ClientRelay(_)
        | DomainEvent::GeneratedArtifact(_)
        | DomainEvent::Concept(_)
        | DomainEvent::Delivery(_)
        | DomainEvent::ConnectorScope(_)
        | DomainEvent::TopicKeyQuestionPosed(_)
        | DomainEvent::DataProcessingApproved(_)
        | DomainEvent::DataProcessingApprovalSet(_)
        | DomainEvent::DataProcessingApprovalRevoked(_)
        | DomainEvent::AnchorReceiptRecorded(_)
        | DomainEvent::ArtifactImported(_)
        | DomainEvent::ArtifactVersionCreated(_)
        | DomainEvent::ArtifactLinkedToTopic(_)
        | DomainEvent::ArtifactImpactRecorded(_)
        | DomainEvent::CommentAdded(_)
        | DomainEvent::CommentAnchored(_)
        | DomainEvent::ConstitutionAmended(_)
        | DomainEvent::ConstitutionGenesis(_)
        | DomainEvent::TopicMemberAdmitted(_)
        | DomainEvent::TopicMemberRemoved(_)
        | DomainEvent::TopicMemberRelated(_)
        | DomainEvent::TopicPurposeRevised(_)
        | DomainEvent::TopicProfileRevised(_)
        | DomainEvent::TopicInvariantProposed(_)
        | DomainEvent::TopicInvariantRevised(_)
        | DomainEvent::MaterialRegistered(_)
        | DomainEvent::MaterialRevised(_)
        | DomainEvent::MaterialWithdrawn(_)
        | DomainEvent::MaterialDeletionRequested(_)
        | DomainEvent::MaterialAccessLost(_)
        | DomainEvent::MaterialUpstreamChanged(_)
        | DomainEvent::MaterialAccessRestored(_)
        | DomainEvent::TopicContextAdvanced(_)
        | DomainEvent::AlignmentInvalidated(_)
        | DomainEvent::ClaimRecorded(_)
        | DomainEvent::ClaimReviewed(_)
        | DomainEvent::ClaimRelated(_)
        | DomainEvent::ObjectionRaised(_)
        | DomainEvent::ObjectionPositionMaintained(_)
        | DomainEvent::ObjectionResolved(_)
        | DomainEvent::ItemShared(_)
        | DomainEvent::ShareStopped(_)
        | DomainEvent::SharingAdminDesignated(_)
        | DomainEvent::SharingAdminRevoked(_)
        | DomainEvent::SharingDefaultSet(_)
        | DomainEvent::TopicOpened(_) => canonical_root(canonicalize(event)),
    }
}

fn mutant_round_opened_bytes(round: &RoundOpened) -> Vec<u8> {
    // Deliberately reverse the real field order. The production codec's map
    // backing sorts fields, so this raw mutant proves the checked-in golden
    // catches a non-canonical encoder that emits insertion order.
    map_bytes_in_given_order(vec![
        ("round_id", canonical_root(canonicalize(&round.round_id))),
        (
            "policy_slice",
            canonical_root(canonicalize(&round.policy_slice)),
        ),
        (
            "frozen_inputs",
            canonical_root(canonicalize(&round.frozen_inputs)),
        ),
        (
            "constitution_version",
            canonical_root(canonicalize(&round.constitution_version)),
        ),
    ])
}

fn canonical_root(bytes: CanonicalBytes) -> Vec<u8> {
    bytes.as_bytes()[1..].to_vec()
}

fn versioned(mut root: Vec<u8>) -> Vec<u8> {
    let mut out = Vec::with_capacity(root.len() + 1);
    out.push(1);
    out.append(&mut root);
    out
}

fn map_bytes_in_given_order(fields: Vec<(&str, Vec<u8>)>) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(b'm');
    append_len(&mut out, fields.len());
    for (key, value) in fields {
        append_len(&mut out, key.len());
        out.extend_from_slice(key.as_bytes());
        append_len(&mut out, value.len());
        out.extend_from_slice(&value);
    }
    out
}

fn append_len(out: &mut Vec<u8>, len: usize) {
    out.extend_from_slice(&(len as u64).to_be_bytes());
}

fn decode_hex(input: &str) -> Result<Vec<u8>, String> {
    if !input.len().is_multiple_of(2) {
        return Err(format!("hex length must be even, got {}", input.len()));
    }
    let mut out = Vec::with_capacity(input.len() / 2);
    for pair in input.as_bytes().as_chunks::<2>().0 {
        let high = hex_value(pair[0])?;
        let low = hex_value(pair[1])?;
        out.push((high << 4) | low);
    }
    Ok(out)
}

fn hex_value(byte: u8) -> Result<u8, String> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(format!("invalid hex byte: {byte}")),
    }
}
