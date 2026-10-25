use ideapot_domain::{
    canonicalize, constitution_version, default_constitution_0, Constitution, ConstitutionAmended,
    ConstitutionGenesis, DomainEvent, RecordedDomainEvent, WeightFormula,
};
use ideapot_kernel::canonical::{sha256, CanonicalBytes, CANONICAL_VERSION};
use ideapot_kernel::hashchain::{event_hash, genesis_prev_hash, Actor, ActorKind, EventHeader};
use ideapot_kernel::{Decimal, Uuid};

const BYTE_HASH_MISMATCH: &str = "golden byte/hash mismatch";

/// Deterministic v7-shaped fixture ids: fixed 48-bit timestamp, counter in the
/// low bits so lexicographic order follows the legacy counter.
fn fixture_event_id(legacy: u64) -> Uuid {
    Uuid::from_u128(0x018f_1cd1_5f65_7000_8000_0000_0000_0000 | u128::from(legacy))
}

const FIXTURE_COMMAND_ID: Uuid = Uuid::from_u128(0x018f_1cd1_5f5f_7000_8000_0000_0bad_c0de);

struct GoldenVector {
    canonical_hex: &'static str,
    sha256_hex: &'static str,
    event_hash_hex: &'static str,
}

fn constitution_genesis_vector() -> GoldenVector {
    GoldenVector {
        canonical_hex: include_str!("golden/constitution_genesis.canonical.hex"),
        sha256_hex: include_str!("golden/constitution_genesis.sha256.hex"),
        event_hash_hex: include_str!("golden/constitution_genesis.event_hash.hex"),
    }
}

fn constitution_amended_vector() -> GoldenVector {
    GoldenVector {
        canonical_hex: include_str!("golden/constitution_amended.canonical.hex"),
        sha256_hex: include_str!("golden/constitution_amended.sha256.hex"),
        event_hash_hex: include_str!("golden/constitution_amended.event_hash.hex"),
    }
}

#[test]
fn constitution_genesis_reference_golden_replays_byte_for_byte() {
    assert_golden_replays(
        constitution_genesis_vector(),
        "constitution_genesis",
        reference_recorded_constitution_genesis(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn constitution_amended_reference_golden_replays_byte_for_byte() {
    assert_golden_replays(
        constitution_amended_vector(),
        "constitution_amended",
        reference_recorded_constitution_amended(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn constitution_event_mutant_encoders_fail_golden_vectors() {
    assert_mutant_is_rejected(
        constitution_genesis_vector(),
        reference_recorded_constitution_genesis(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_mutant_is_rejected(
        constitution_amended_vector(),
        reference_recorded_constitution_amended(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
}

// Test-local golden regeneration (kept out of `cargo xtask regen-golden`):
// fs::write is otherwise disallowed repo-wide.
#[allow(clippy::disallowed_methods)]
fn assert_golden_replays(
    vector: GoldenVector,
    name: &str,
    record: RecordedDomainEvent,
) -> Result<(), String> {
    let actual_bytes = canonicalize(&record);
    if std::env::var_os("IDEAPOT_REGEN_GOLDEN").is_some() {
        let hex = actual_bytes
            .as_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        std::fs::write(
            format!("tests/golden/{name}.canonical.hex"),
            format!("{hex}\n"),
        )
        .expect("regen write");
        std::fs::write(
            format!("tests/golden/{name}.sha256.hex"),
            format!("{}\n", sha256(&actual_bytes)),
        )
        .expect("regen write");
        std::fs::write(
            format!("tests/golden/{name}.event_hash.hex"),
            format!("{}\n", event_hash(&genesis_prev_hash(), &record.header)),
        )
        .expect("regen write");
        return Ok(());
    }
    let expected_bytes = decode_hex(vector.canonical_hex)?;
    if actual_bytes.as_bytes() != expected_bytes.as_slice() {
        return Err(format!("{BYTE_HASH_MISMATCH}: canonical bytes differ"));
    }

    if sha256(&actual_bytes).to_string() != vector.sha256_hex.trim() {
        return Err(format!("{BYTE_HASH_MISMATCH}: sha256 differs"));
    }

    if event_hash(&genesis_prev_hash(), &record.header).to_string() != vector.event_hash_hex.trim()
    {
        return Err(format!("{BYTE_HASH_MISMATCH}: event_hash differs"));
    }
    Ok(())
}

fn assert_mutant_is_rejected(
    vector: GoldenVector,
    record: RecordedDomainEvent,
) -> Result<(), String> {
    let expected = decode_hex(vector.canonical_hex)?;
    let mutant = mutant_recorded_event_bytes(&record);
    if mutant == expected {
        return Err("mutant encoder was NOT rejected by the goldens".to_owned());
    }
    Ok(())
}

fn reference_recorded_constitution_genesis() -> RecordedDomainEvent {
    record(
        DomainEvent::ConstitutionGenesis(reference_genesis_event()),
        2_300_001,
    )
}

fn reference_recorded_constitution_amended() -> RecordedDomainEvent {
    record(
        DomainEvent::ConstitutionAmended(reference_amended_event()),
        2_300_002,
    )
}

fn record(event: DomainEvent, legacy: u64) -> RecordedDomainEvent {
    let payload = canonicalize(&event);
    RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: fixture_event_id(legacy),
            causation_id: FIXTURE_COMMAND_ID,
            correlation_id: FIXTURE_COMMAND_ID,
            stream_id: Uuid::from_u128(0x2300_0000_0000_0000_0000_0000_0000_0001),
            actor: Actor {
                kind: ActorKind::System,
                id: "constitution-bootstrap".to_owned(),
            },
            recorded_at: 1_720_003_000 + i64::try_from(legacy).unwrap(),
            payload,
        },
        event,
    }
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

fn mutant_recorded_event_bytes(record: &RecordedDomainEvent) -> Vec<u8> {
    let mut root = Vec::new();
    root.push(CANONICAL_VERSION);
    root.extend_from_slice(&map_bytes_in_given_order(vec![
        ("header", canonical_root(canonicalize(&record.header))),
        ("event", mutant_event_bytes(&record.event)),
    ]));
    root
}

fn mutant_event_bytes(event: &DomainEvent) -> Vec<u8> {
    match event {
        DomainEvent::ConstitutionGenesis(genesis) => {
            map_bytes_in_given_order(vec![("ConstitutionGenesis", mutant_genesis_bytes(genesis))])
        }
        DomainEvent::ConstitutionAmended(amended) => {
            map_bytes_in_given_order(vec![("ConstitutionAmended", mutant_amended_bytes(amended))])
        }
        _ => Vec::new(),
    }
}

fn mutant_genesis_bytes(genesis: &ConstitutionGenesis) -> Vec<u8> {
    map_bytes_in_given_order(vec![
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
    ])
}

fn mutant_amended_bytes(amended: &ConstitutionAmended) -> Vec<u8> {
    map_bytes_in_given_order(vec![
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
            canonical_root(canonicalize(&amended.constitution)),
        ),
    ])
}

fn canonical_root(bytes: CanonicalBytes) -> Vec<u8> {
    bytes.as_bytes()[1..].to_vec()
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

fn decode_hex(input: &str) -> Result<Vec<u8>, String> {
    let trimmed = input.trim();
    if !trimmed.len().is_multiple_of(2) {
        return Err("hex length must be even".to_owned());
    }
    let mut out = Vec::with_capacity(trimmed.len() / 2);
    let bytes = trimmed.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let hi = hex_value(bytes[i])?;
        let lo = hex_value(bytes[i + 1])?;
        out.push((hi << 4) | lo);
        i += 2;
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
