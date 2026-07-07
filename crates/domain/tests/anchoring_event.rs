use ideapot_domain::{canonicalize, AnchorReceiptRecorded, DomainEvent};
use ideapot_kernel::canonical::{Hash, CANONICAL_VERSION};

#[test]
fn anchor_receipt_recorded_is_domain_event_with_canonical_encoding() {
    let fact = reference_anchor_receipt_recorded();

    let bare = canonicalize(&fact);
    assert_eq!(
        bare.as_bytes(),
        anchor_receipt_recorded_bytes(&fact).as_slice(),
        "AnchorReceiptRecorded canonical bytes must include target hash, chain/kind, and receipt bytes in map-key order"
    );

    let wrapped = canonicalize(&DomainEvent::AnchorReceiptRecorded(fact.clone()));
    assert_eq!(
        wrapped.as_bytes(),
        domain_event_bytes("AnchorReceiptRecorded", bare.as_bytes()).as_slice(),
        "AnchorReceiptRecorded must be part of DomainEvent and encode as an externally tagged event"
    );

    let reverse_field_order_mutant = mutant_anchor_receipt_recorded_bytes(&fact);
    assert_ne!(
        bare.as_bytes(),
        reverse_field_order_mutant.as_slice(),
        "a hand-rolled encoder that changes AnchorReceiptRecorded field order must not match canonical bytes"
    );
}

fn reference_anchor_receipt_recorded() -> AnchorReceiptRecorded {
    AnchorReceiptRecorded {
        target_hash: Hash::from_bytes([0xAB; 32]),
        anchor_kind: "rekor:testnet".to_owned(),
        receipt: b"rekor-log-index:42;integrated-time:1719400000".to_vec(),
    }
}

fn anchor_receipt_recorded_bytes(fact: &AnchorReceiptRecorded) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(CANONICAL_VERSION);
    out.extend_from_slice(&map_bytes_in_given_order(vec![
        ("anchor_kind", str_bytes(&fact.anchor_kind)),
        ("receipt", byte_vec_bytes(&fact.receipt)),
        ("target_hash", str_bytes(&fact.target_hash.to_string())),
    ]));
    out
}

fn mutant_anchor_receipt_recorded_bytes(fact: &AnchorReceiptRecorded) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(CANONICAL_VERSION);
    out.extend_from_slice(&map_bytes_in_given_order(vec![
        ("target_hash", str_bytes(&fact.target_hash.to_string())),
        ("receipt", byte_vec_bytes(&fact.receipt)),
        ("anchor_kind", str_bytes(&fact.anchor_kind)),
    ]));
    out
}

fn domain_event_bytes(tag: &str, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(CANONICAL_VERSION);
    out.extend_from_slice(&map_bytes_in_given_order(vec![(tag, payload.to_vec())]));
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

fn str_bytes(value: &str) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(CANONICAL_VERSION);
    out.push(b's');
    append_len(&mut out, value.len());
    out.extend_from_slice(value.as_bytes());
    out
}

fn byte_vec_bytes(value: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(CANONICAL_VERSION);
    out.push(b'a');
    append_len(&mut out, value.len());
    for byte in value {
        let encoded = u64_bytes(u64::from(*byte));
        append_len(&mut out, encoded.len());
        out.extend_from_slice(&encoded);
    }
    out
}

fn u64_bytes(value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(CANONICAL_VERSION);
    out.push(b'u');
    let ascii = value.to_string();
    append_len(&mut out, ascii.len());
    out.extend_from_slice(ascii.as_bytes());
    out
}

fn append_len(out: &mut Vec<u8>, len: usize) {
    out.extend_from_slice(&(len as u64).to_be_bytes());
}
