use ideapot_domain::{
    reference_comment_anchored_canonical_bytes, reference_comment_anchored_event_hash,
    reference_comment_anchored_sha256, reference_recorded_comment_anchored, CommentAnchored,
    DomainEvent, Span, TextPositionSelector, TextQuoteSelector,
};
use ideapot_kernel::canonical::{CanonicalBytes, Hash, CANONICAL_VERSION};
use ideapot_kernel::hashchain::{ActorKind, EventHeader};

const BYTE_HASH_MISMATCH: &str = "golden byte/hash mismatch";

pub struct GoldenVector {
    pub canonical_hex: &'static str,
    pub sha256_hex: &'static str,
    pub event_hash_hex: &'static str,
}

pub fn comment_anchored_vector() -> GoldenVector {
    GoldenVector {
        canonical_hex: include_str!("golden/comment_anchored.canonical.hex"),
        sha256_hex: include_str!("golden/comment_anchored.sha256.hex"),
        event_hash_hex: include_str!("golden/comment_anchored.event_hash.hex"),
    }
}

pub fn assert_comment_anchored_golden_replays() -> Result<(), String> {
    assert_golden_replays(
        comment_anchored_vector(),
        reference_comment_anchored_canonical_bytes(),
        reference_comment_anchored_sha256(),
        reference_comment_anchored_event_hash(),
    )
}

fn assert_golden_replays(
    vector: GoldenVector,
    actual_bytes: CanonicalBytes,
    actual_sha256: Hash,
    actual_event_hash: Hash,
) -> Result<(), String> {
    let expected_bytes = decode_hex(vector.canonical_hex)?;
    if actual_bytes.as_bytes() != expected_bytes.as_slice() {
        return Err(format!(
            "{BYTE_HASH_MISMATCH}: canonical bytes differ for comment reference"
        ));
    }

    let expected_sha256 = vector.sha256_hex.trim();
    if actual_sha256.to_string() != expected_sha256 {
        return Err(format!(
            "{BYTE_HASH_MISMATCH}: sha256 differs for comment reference"
        ));
    }

    let expected_event_hash = vector.event_hash_hex.trim();
    if actual_event_hash.to_string() != expected_event_hash {
        return Err(format!(
            "{BYTE_HASH_MISMATCH}: event_hash differs for comment reference"
        ));
    }
    Ok(())
}

pub fn assert_comment_anchored_mutant_is_rejected() -> Result<(), String> {
    match compare_mutant_to_golden() {
        Ok(()) => Err("mutant encoder was NOT rejected by the goldens".to_owned()),
        Err(e) if e.contains(BYTE_HASH_MISMATCH) => Ok(()),
        Err(e) => Err(format!("mutant failed for an unrelated reason: {e}")),
    }
}

fn compare_mutant_to_golden() -> Result<(), String> {
    let vector = comment_anchored_vector();
    let expected_bytes = decode_hex(vector.canonical_hex)?;
    let record = reference_recorded_comment_anchored();
    let mutant = mutant_recorded_event_bytes(&record.header, &record.event)?;
    if mutant != expected_bytes {
        return Err(format!(
            "{BYTE_HASH_MISMATCH}: mutant canonical bytes differ as required"
        ));
    }
    Ok(())
}

fn mutant_recorded_event_bytes(
    header: &EventHeader,
    event: &DomainEvent,
) -> Result<Vec<u8>, String> {
    let mut root = Vec::new();
    root.push(CANONICAL_VERSION);
    let fields = vec![
        ("header", mutant_header_bytes(header)?),
        ("event", mutant_event_bytes(event)?),
    ];
    root.extend_from_slice(&map_bytes_in_given_order(fields));
    Ok(root)
}

fn mutant_event_bytes(event: &DomainEvent) -> Result<Vec<u8>, String> {
    match event {
        DomainEvent::CommentAnchored(comment) => Ok(map_bytes_in_given_order(vec![(
            "CommentAnchored",
            mutant_comment_anchored_bytes(comment),
        )])),
        _ => Err("mutant supports only CommentAnchored events".to_owned()),
    }
}

fn mutant_comment_anchored_bytes(ca: &CommentAnchored) -> Vec<u8> {
    // Reverse alphabetical field order, and emit parent_id as explicit null
    // even though the reference value is None (mutant proves None-omission
    // and field-order drift are both caught by the golden vectors).
    map_bytes_in_given_order(vec![
        ("parent_id", null_bytes()),
        ("comment_id", uuid_bytes(&ca.comment_id)),
        ("body", str_bytes(&ca.body)),
        ("author_id", str_bytes(&ca.author_id)),
        ("artifact_id", uuid_bytes(&ca.artifact_id)),
        ("anchor", mutant_span_bytes(&ca.anchor)),
    ])
}

fn mutant_span_bytes(span: &Span) -> Vec<u8> {
    map_bytes_in_given_order(vec![
        ("text_quote", mutant_text_quote_bytes(&span.text_quote)),
        (
            "text_position",
            mutant_text_position_bytes(&span.text_position),
        ),
        ("anchor_id", str_bytes(&span.anchor_id)),
    ])
}

fn mutant_text_quote_bytes(tq: &TextQuoteSelector) -> Vec<u8> {
    map_bytes_in_given_order(vec![
        ("suffix", str_bytes(&tq.suffix)),
        ("prefix", str_bytes(&tq.prefix)),
        ("exact", str_bytes(&tq.exact)),
    ])
}

fn mutant_text_position_bytes(tp: &TextPositionSelector) -> Vec<u8> {
    map_bytes_in_given_order(vec![
        ("start", u64_bytes(u64::from(tp.start))),
        ("end", u64_bytes(u64::from(tp.end))),
    ])
}

fn mutant_header_bytes(header: &EventHeader) -> Result<Vec<u8>, String> {
    let actor_kind = match header.actor.kind {
        ActorKind::Agent => "Agent",
        ActorKind::Human => "Human",
        ActorKind::System => "System",
    };
    let actor = map_bytes_in_given_order(vec![
        ("kind", enum_bytes(actor_kind)),
        ("id", str_bytes(&header.actor.id)),
    ]);
    Ok(map_bytes_in_given_order(vec![
        (
            "schema_version",
            u64_bytes(u64::from(header.schema_version)),
        ),
        ("recorded_at", i64_bytes(header.recorded_at)),
        ("payload", canonical_bytes_value(header.payload.as_bytes())),
        ("event_id", uuid_bytes(&header.event_id)),
        ("causation_id", uuid_bytes(&header.causation_id)),
        ("correlation_id", uuid_bytes(&header.correlation_id)),
        ("stream_id", uuid_bytes(&header.stream_id)),
        ("actor", actor),
    ]))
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
    out.push(b's');
    append_len(&mut out, value.len());
    out.extend_from_slice(value.as_bytes());
    out
}

fn enum_bytes(value: &str) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(b'e');
    append_len(&mut out, value.len());
    out.extend_from_slice(value.as_bytes());
    out
}

fn i64_bytes(value: i64) -> Vec<u8> {
    ascii_number_bytes(b'i', &value.to_string())
}

fn u64_bytes(value: u64) -> Vec<u8> {
    ascii_number_bytes(b'u', &value.to_string())
}

fn uuid_bytes(value: &ideapot_kernel::Uuid) -> Vec<u8> {
    str_bytes(&value.hyphenated().to_string())
}

fn null_bytes() -> Vec<u8> {
    vec![b'n']
}

fn canonical_bytes_value(value: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(b'c');
    append_len(&mut out, value.len());
    out.extend_from_slice(value);
    out
}

fn ascii_number_bytes(tag: u8, value: &str) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(tag);
    append_len(&mut out, value.len());
    out.extend_from_slice(value.as_bytes());
    out
}

fn append_len(out: &mut Vec<u8>, len: usize) {
    out.extend_from_slice(&(len as u64).to_be_bytes());
}

fn decode_hex(input: &str) -> Result<Vec<u8>, String> {
    let trimmed = input.trim();
    if !trimmed.len().is_multiple_of(2) {
        return Err("hex input has odd length".to_owned());
    }
    let mut out = Vec::with_capacity(trimmed.len() / 2);
    let bytes = trimmed.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let high = hex_value(bytes[index])?;
        let low = hex_value(bytes[index + 1])?;
        out.push((high << 4) | low);
        index += 2;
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
