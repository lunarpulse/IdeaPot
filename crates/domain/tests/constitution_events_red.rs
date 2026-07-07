use ideapot_domain::{
    canonicalize, constitution_version, default_constitution_0, Constitution, ConstitutionAmended,
    ConstitutionGenesis, DomainEvent, WeightFormula,
};
use ideapot_kernel::canonical::{
    CanonicalBytes, CanonicalEncode, CanonicalEncoder, CANONICAL_VERSION,
};
use ideapot_kernel::Decimal;

#[test]
fn constitution_genesis_payload_canonical_bytes_are_deterministic_and_field_order_independent() {
    let genesis = reference_genesis_event();

    let first = canonicalize(&genesis);
    let second = canonicalize(&genesis);
    assert_eq!(
        first.as_bytes(),
        second.as_bytes(),
        "ConstitutionGenesis canonical bytes must be stable across repeated encodes"
    );

    let reverse_inserted = canonicalize(&GenesisFieldsInReverseOrder(&genesis));
    assert_eq!(
        first.as_bytes(),
        reverse_inserted.as_bytes(),
        "ConstitutionGenesis encoding must be independent of field insertion order"
    );

    let manual_reverse_order_mutant = mutant_constitution_genesis_bytes(&genesis);
    assert_ne!(
        first.as_bytes(),
        manual_reverse_order_mutant.as_slice(),
        "a hand-rolled reverse-order ConstitutionGenesis encoder must not match canonical bytes"
    );
}

#[test]
fn constitution_amended_payload_canonical_bytes_are_deterministic_and_field_order_independent() {
    let amended = reference_amended_event();

    let first = canonicalize(&amended);
    let second = canonicalize(&amended);
    assert_eq!(
        first.as_bytes(),
        second.as_bytes(),
        "ConstitutionAmended canonical bytes must be stable across repeated encodes"
    );

    let reverse_inserted = canonicalize(&AmendedFieldsInReverseOrder(&amended));
    assert_eq!(
        first.as_bytes(),
        reverse_inserted.as_bytes(),
        "ConstitutionAmended encoding must be independent of field insertion order"
    );

    let manual_reverse_order_mutant = mutant_constitution_amended_bytes(&amended);
    assert_ne!(
        first.as_bytes(),
        manual_reverse_order_mutant.as_slice(),
        "a hand-rolled reverse-order ConstitutionAmended encoder must not match canonical bytes"
    );
}

#[test]
fn constitution_domain_event_wrapping_uses_the_external_event_tag() {
    let genesis = reference_genesis_event();
    let amended = reference_amended_event();

    let wrapped_genesis = canonicalize(&DomainEvent::ConstitutionGenesis(genesis.clone()));
    let bare_genesis = canonicalize(&genesis);
    assert_ne!(
        wrapped_genesis.as_bytes(),
        bare_genesis.as_bytes(),
        "DomainEvent::ConstitutionGenesis must add the external event tag around the payload"
    );
    assert_eq!(
        wrapped_genesis.as_bytes(),
        domain_event_bytes("ConstitutionGenesis", bare_genesis.as_bytes()).as_slice(),
        "DomainEvent::ConstitutionGenesis must encode as an externally tagged map entry"
    );

    let wrapped_amended = canonicalize(&DomainEvent::ConstitutionAmended(amended.clone()));
    let bare_amended = canonicalize(&amended);
    assert_ne!(
        wrapped_amended.as_bytes(),
        bare_amended.as_bytes(),
        "DomainEvent::ConstitutionAmended must add the external event tag around the payload"
    );
    assert_eq!(
        wrapped_amended.as_bytes(),
        domain_event_bytes("ConstitutionAmended", bare_amended.as_bytes()).as_slice(),
        "DomainEvent::ConstitutionAmended must encode as an externally tagged map entry"
    );

    assert_ne!(
        wrapped_genesis.as_bytes(),
        wrapped_amended.as_bytes(),
        "constitution event variants must not collapse to the same DomainEvent tag"
    );
}

fn reference_genesis_event() -> ConstitutionGenesis {
    let genesis_constitution = default_constitution_0();
    ConstitutionGenesis {
        constitution_hash: constitution_version(&genesis_constitution),
        public_key: [0x37; 32],
        signature: [0x53; 64],
        min_reducer_version: 1,
    }
}

fn reference_amended_event() -> ConstitutionAmended {
    let parent = default_constitution_0();
    let amended = amended_real_seed_constitution();
    ConstitutionAmended {
        parent_constitution_hash: constitution_version(&parent),
        new_constitution_hash: constitution_version(&amended),
        constitution: amended,
        min_reducer_version: 1,
    }
}

fn amended_real_seed_constitution() -> Constitution {
    let mut constitution = default_constitution_0();
    match &mut constitution.weight_formula {
        WeightFormula::LinearV1 { w_evidence, .. } => {
            *w_evidence = Decimal::new(26, 2);
        }
    }
    constitution
}

struct GenesisFieldsInReverseOrder<'a>(&'a ConstitutionGenesis);

impl CanonicalEncode for GenesisFieldsInReverseOrder<'_> {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("signature", &FixedBytes(&self.0.signature));
        enc.field("public_key", &FixedBytes(&self.0.public_key));
        enc.field("min_reducer_version", &self.0.min_reducer_version);
        enc.field("constitution_hash", &self.0.constitution_hash);
        enc.finish_map();
    }
}

struct AmendedFieldsInReverseOrder<'a>(&'a ConstitutionAmended);

impl CanonicalEncode for AmendedFieldsInReverseOrder<'_> {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("parent_constitution_hash", &self.0.parent_constitution_hash);
        enc.field("new_constitution_hash", &self.0.new_constitution_hash);
        enc.field("min_reducer_version", &self.0.min_reducer_version);
        enc.field("constitution", &self.0.constitution);
        enc.finish_map();
    }
}

struct FixedBytes<'a>(&'a [u8]);

impl CanonicalEncode for FixedBytes<'_> {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_array();
        for byte in self.0 {
            enc.element(byte);
        }
        enc.finish_array();
    }
}

fn mutant_constitution_genesis_bytes(genesis: &ConstitutionGenesis) -> Vec<u8> {
    let mut root = Vec::new();
    root.push(CANONICAL_VERSION);
    let fields = vec![
        ("signature", fixed_bytes_array_bytes(&genesis.signature)),
        ("public_key", fixed_bytes_array_bytes(&genesis.public_key)),
        (
            "min_reducer_version",
            u64_bytes(u64::from(genesis.min_reducer_version)),
        ),
        (
            "constitution_hash",
            str_bytes(&genesis.constitution_hash.to_string()),
        ),
    ];
    root.extend_from_slice(&map_bytes_in_given_order(fields));
    root
}

fn mutant_constitution_amended_bytes(amended: &ConstitutionAmended) -> Vec<u8> {
    let mut root = Vec::new();
    root.push(CANONICAL_VERSION);
    let fields = vec![
        (
            "parent_constitution_hash",
            str_bytes(&amended.parent_constitution_hash.to_string()),
        ),
        (
            "new_constitution_hash",
            str_bytes(&amended.new_constitution_hash.to_string()),
        ),
        (
            "min_reducer_version",
            u64_bytes(u64::from(amended.min_reducer_version)),
        ),
        (
            "constitution",
            canonical_root_bytes(canonicalize(&amended.constitution)),
        ),
    ];
    root.extend_from_slice(&map_bytes_in_given_order(fields));
    root
}

fn domain_event_bytes(tag: &str, payload_canonical_bytes: &[u8]) -> Vec<u8> {
    let mut root = Vec::new();
    root.push(CANONICAL_VERSION);
    root.extend_from_slice(&map_bytes_in_given_order(vec![(
        tag,
        payload_canonical_bytes.to_vec(),
    )]));
    root
}

fn canonical_root_bytes(bytes: CanonicalBytes) -> Vec<u8> {
    canonical_root_bytes_from_slice(bytes.as_bytes())
}

fn canonical_root_bytes_from_slice(bytes: &[u8]) -> Vec<u8> {
    assert_eq!(
        bytes.first(),
        Some(&CANONICAL_VERSION),
        "canonical bytes must start with the version byte"
    );
    bytes[1..].to_vec()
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

fn fixed_bytes_array_bytes(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(b'a');
    append_len(&mut out, bytes.len());
    for byte in bytes {
        let encoded = u64_bytes(u64::from(*byte));
        append_len(&mut out, encoded.len());
        out.extend_from_slice(&encoded);
    }
    out
}

fn str_bytes(value: &str) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(b's');
    append_len(&mut out, value.len());
    out.extend_from_slice(value.as_bytes());
    out
}

fn u64_bytes(value: u64) -> Vec<u8> {
    let ascii = value.to_string();
    let mut out = Vec::new();
    out.push(b'u');
    append_len(&mut out, ascii.len());
    out.extend_from_slice(ascii.as_bytes());
    out
}

fn append_len(out: &mut Vec<u8>, len: usize) {
    out.extend_from_slice(&(len as u64).to_be_bytes());
}
