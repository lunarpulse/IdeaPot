use ideapot_domain::{
    reference_comment_added_canonical_bytes, reference_comment_added_event_hash,
    reference_comment_added_sha256, reference_recorded_comment_added, CommentVisibility,
    DomainEvent,
};
use ideapot_kernel::canonical::{sha256, CanonicalBytes, CANONICAL_VERSION};
use ideapot_kernel::hashchain::{ActorKind, EventHeader};
use ideapot_kernel::Decimal;

const BYTE_HASH_MISMATCH: &str = "golden byte/hash mismatch";
pub struct GoldenVector {
    pub input: &'static str,
    pub canonical_hex: &'static str,
    pub sha256_hex: &'static str,
    pub event_hash_hex: &'static str,
}

pub fn comment_added_vector() -> GoldenVector {
    GoldenVector {
        input: include_str!("golden/comment_added.input"),
        canonical_hex: include_str!("golden/comment_added.canonical.hex"),
        sha256_hex: include_str!("golden/comment_added.sha256.hex"),
        event_hash_hex: include_str!("golden/comment_added.event_hash.hex"),
    }
}

pub fn assert_comment_added_golden_replays() -> Result<(), String> {
    let vector = comment_added_vector();
    if !vector
        .input
        .contains("source of truth for the reference event")
    {
        return Err("golden input is missing the source-of-truth note".to_owned());
    }
    if !vector.input.contains("Strings in this file must stay NFC") {
        return Err("golden input is missing the NFC checkout-drift note".to_owned());
    }
    let expected_bytes = decode_hex(vector.canonical_hex)?;
    let actual_bytes = reference_comment_added_canonical_bytes();
    if actual_bytes.as_bytes() != expected_bytes.as_slice() {
        return Err(format!(
            "{BYTE_HASH_MISMATCH}: canonical bytes differ for comment_added_reference"
        ));
    }
    let expected_hash = vector.sha256_hex.trim();
    let canonical_bytes = CanonicalBytes::from_bytes_unchecked(decode_hex(vector.canonical_hex)?);
    let derived_hash = sha256(&canonical_bytes).to_string();
    if derived_hash != expected_hash {
        return Err(format!(
            "{BYTE_HASH_MISMATCH}: checked-in sha256 does not match canonical bytes"
        ));
    }

    let actual_hash = reference_comment_added_sha256().to_string();
    if actual_hash != expected_hash {
        return Err(format!(
            "{BYTE_HASH_MISMATCH}: sha256 differs for comment_added_reference"
        ));
    }

    let expected_event_hash = vector.event_hash_hex.trim();
    let actual_event_hash = reference_comment_added_event_hash().to_string();
    if actual_event_hash != expected_event_hash {
        return Err(format!(
            "{BYTE_HASH_MISMATCH}: event_hash differs for comment_added_reference"
        ));
    }
    Ok(())
}

pub fn assert_comment_added_mutant_is_rejected() -> Result<(), String> {
    match compare_mutant_to_golden() {
        Ok(()) => Err("mutant encoder was NOT rejected by the goldens".to_owned()),
        Err(e) if e.contains(BYTE_HASH_MISMATCH) => Ok(()),
        Err(e) => Err(format!("mutant failed for an unrelated reason: {e}")),
    }
}

fn compare_mutant_to_golden() -> Result<(), String> {
    let vector = comment_added_vector();
    let expected_bytes = decode_hex(vector.canonical_hex)?;
    let record = reference_recorded_comment_added();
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

/// Local trait so the mutant encoder can derive the enum tag from the real
/// `CommentVisibility` value rather than hardcoding it.
trait VisibilityTag {
    fn to_tag(&self) -> &'static str;
}

impl VisibilityTag for CommentVisibility {
    fn to_tag(&self) -> &'static str {
        match self {
            CommentVisibility::Public => "Public",
            CommentVisibility::ModeratorsOnly => "ModeratorsOnly",
        }
    }
}

/// Mutant encoder for the reference event. It derives the field set from the real
/// `CanonicalEncode` impls but deliberately emits map entries in a fixed
/// (non-lexicographic) order and writes `None` fields as explicit nulls. This
/// proves the golden vectors catch ordering and None-omission drift.
fn mutant_event_bytes(event: &DomainEvent) -> Result<Vec<u8>, String> {
    let comment = match event {
        DomainEvent::CommentAdded(c) => c,
        _ => panic!("expected CommentAdded"),
    };
    let fields = vec![
        ("visibility", enum_bytes(comment.visibility.to_tag())),
        ("parent_id", null_bytes()),
        ("reputation_score", decimal_bytes(&comment.reputation_score)),
        ("comment_id", u64_bytes(comment.comment_id)),
        ("body", str_bytes(&comment.body)),
        ("author_id", str_bytes(&comment.author_id)),
    ];
    Ok(map_bytes_in_given_order(vec![(
        "CommentAdded",
        map_bytes_in_given_order(fields),
    )]))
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
    let uuid_bytes = |value: &ideapot_kernel::Uuid| str_bytes(&value.hyphenated().to_string());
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

fn decimal_bytes(value: &Decimal) -> Vec<u8> {
    ascii_number_bytes(b'd', &value.normalize().to_string())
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
