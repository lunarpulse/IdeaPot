use ideapot_domain::{
    reference_artifact_imported_canonical_bytes, reference_artifact_imported_event_hash,
    reference_artifact_imported_sha256, reference_artifact_version_created_canonical_bytes,
    reference_artifact_version_created_event_hash, reference_artifact_version_created_sha256,
    reference_recorded_artifact_imported, reference_recorded_artifact_version_created,
    ArtifactImported, ArtifactVersionCreated, BlockType, DomainEvent, SourceKind, SourceRef,
    SpanAnchor,
};
use ideapot_kernel::canonical::{CanonicalBytes, Hash, CANONICAL_VERSION};
use ideapot_kernel::hashchain::{ActorKind, EventHeader};

const BYTE_HASH_MISMATCH: &str = "golden byte/hash mismatch";

pub struct GoldenVector {
    pub canonical_hex: &'static str,
    pub sha256_hex: &'static str,
    pub event_hash_hex: &'static str,
}

pub fn artifact_imported_vector() -> GoldenVector {
    GoldenVector {
        canonical_hex: include_str!("golden/artifact_imported.canonical.hex"),
        sha256_hex: include_str!("golden/artifact_imported.sha256.hex"),
        event_hash_hex: include_str!("golden/artifact_imported.event_hash.hex"),
    }
}

pub fn artifact_version_created_vector() -> GoldenVector {
    GoldenVector {
        canonical_hex: include_str!("golden/artifact_version_created.canonical.hex"),
        sha256_hex: include_str!("golden/artifact_version_created.sha256.hex"),
        event_hash_hex: include_str!("golden/artifact_version_created.event_hash.hex"),
    }
}

pub fn assert_artifact_imported_golden_replays() -> Result<(), String> {
    assert_golden_replays(
        artifact_imported_vector(),
        reference_artifact_imported_canonical_bytes(),
        reference_artifact_imported_sha256(),
        reference_artifact_imported_event_hash(),
    )
}

pub fn assert_artifact_version_created_golden_replays() -> Result<(), String> {
    assert_golden_replays(
        artifact_version_created_vector(),
        reference_artifact_version_created_canonical_bytes(),
        reference_artifact_version_created_sha256(),
        reference_artifact_version_created_event_hash(),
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
            "{BYTE_HASH_MISMATCH}: canonical bytes differ for artifact reference"
        ));
    }

    let expected_sha256 = vector.sha256_hex.trim();
    if actual_sha256.to_string() != expected_sha256 {
        return Err(format!(
            "{BYTE_HASH_MISMATCH}: sha256 differs for artifact reference"
        ));
    }

    let expected_event_hash = vector.event_hash_hex.trim();
    if actual_event_hash.to_string() != expected_event_hash {
        return Err(format!(
            "{BYTE_HASH_MISMATCH}: event_hash differs for artifact reference"
        ));
    }
    Ok(())
}

pub fn assert_artifact_imported_mutant_is_rejected() -> Result<(), String> {
    match compare_imported_mutant_to_golden() {
        Ok(()) => Err("mutant encoder was NOT rejected by the goldens".to_owned()),
        Err(e) if e.contains(BYTE_HASH_MISMATCH) => Ok(()),
        Err(e) => Err(format!("mutant failed for an unrelated reason: {e}")),
    }
}

pub fn assert_artifact_version_created_mutant_is_rejected() -> Result<(), String> {
    match compare_version_created_mutant_to_golden() {
        Ok(()) => Err("mutant encoder was NOT rejected by the goldens".to_owned()),
        Err(e) if e.contains(BYTE_HASH_MISMATCH) => Ok(()),
        Err(e) => Err(format!("mutant failed for an unrelated reason: {e}")),
    }
}

fn compare_imported_mutant_to_golden() -> Result<(), String> {
    let vector = artifact_imported_vector();
    let expected_bytes = decode_hex(vector.canonical_hex)?;
    let record = reference_recorded_artifact_imported();
    let mutant = mutant_recorded_event_bytes(&record.header, &record.event)?;
    if mutant != expected_bytes {
        return Err(format!(
            "{BYTE_HASH_MISMATCH}: mutant canonical bytes differ as required"
        ));
    }
    Ok(())
}

fn compare_version_created_mutant_to_golden() -> Result<(), String> {
    let vector = artifact_version_created_vector();
    let expected_bytes = decode_hex(vector.canonical_hex)?;
    let record = reference_recorded_artifact_version_created();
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
        DomainEvent::ArtifactImported(artifact) => Ok(map_bytes_in_given_order(vec![(
            "ArtifactImported",
            mutant_artifact_imported_bytes(artifact),
        )])),
        DomainEvent::ArtifactVersionCreated(artifact) => Ok(map_bytes_in_given_order(vec![(
            "ArtifactVersionCreated",
            mutant_artifact_version_created_bytes(artifact),
        )])),
        _ => Err("mutant supports only artifact events".to_owned()),
    }
}

fn mutant_artifact_imported_bytes(artifact: &ArtifactImported) -> Vec<u8> {
    // Reverse alphabetical field order, and emit title as explicit null even when present.
    map_bytes_in_given_order(vec![
        ("version_number", u32_bytes(artifact.version_number)),
        ("title", null_bytes()),
        (
            "span_anchors",
            mutant_span_anchors_bytes(&artifact.span_anchors),
        ),
        ("source_ref", mutant_source_ref_bytes(&artifact.source_ref)),
        ("metadata", mutant_metadata_bytes(&artifact.metadata)),
        ("markdown_body", str_bytes(&artifact.markdown_body)),
        ("content_hash", hash_bytes(&artifact.content_hash)),
        ("artifact_id", uuid_bytes(&artifact.artifact_id)),
    ])
}

fn mutant_artifact_version_created_bytes(artifact: &ArtifactVersionCreated) -> Vec<u8> {
    map_bytes_in_given_order(vec![
        ("version_number", u32_bytes(artifact.version_number)),
        ("title", null_bytes()),
        (
            "span_anchors",
            mutant_span_anchors_bytes(&artifact.span_anchors),
        ),
        ("source_ref", mutant_source_ref_bytes(&artifact.source_ref)),
        ("metadata", mutant_metadata_bytes(&artifact.metadata)),
        ("markdown_body", str_bytes(&artifact.markdown_body)),
        ("content_hash", hash_bytes(&artifact.content_hash)),
        ("artifact_id", uuid_bytes(&artifact.artifact_id)),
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
    let uuid_text = |value: &ideapot_kernel::Uuid| str_bytes(&value.hyphenated().to_string());
    Ok(map_bytes_in_given_order(vec![
        (
            "schema_version",
            u64_bytes(u64::from(header.schema_version)),
        ),
        ("recorded_at", i64_bytes(header.recorded_at)),
        ("payload", canonical_bytes_value(header.payload.as_bytes())),
        ("event_id", uuid_text(&header.event_id)),
        ("causation_id", uuid_text(&header.causation_id)),
        ("correlation_id", uuid_text(&header.correlation_id)),
        ("stream_id", uuid_text(&header.stream_id)),
        ("actor", actor),
    ]))
}

fn mutant_source_ref_bytes(source_ref: &SourceRef) -> Vec<u8> {
    map_bytes_in_given_order(vec![
        ("uri", str_bytes(&source_ref.uri)),
        (
            "kind",
            enum_bytes(match source_ref.kind {
                SourceKind::LocalFile => "LocalFile",
            }),
        ),
        ("content_hash", hash_bytes(&source_ref.content_hash)),
    ])
}

fn mutant_span_anchors_bytes(anchors: &[SpanAnchor]) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(b'a');
    append_len(&mut out, anchors.len());
    for anchor in anchors {
        let encoded = map_bytes_in_given_order(vec![
            ("offset", u64_bytes(anchor.offset as u64)),
            ("content_preview", str_bytes(&anchor.content_preview)),
            ("block_type", mutant_block_type_bytes(&anchor.block_type)),
            ("anchor_id", str_bytes(&anchor.anchor_id)),
        ]);
        append_len(&mut out, encoded.len());
        out.extend_from_slice(&encoded);
    }
    out
}

fn mutant_block_type_bytes(block_type: &BlockType) -> Vec<u8> {
    match block_type {
        BlockType::Heading { level } => {
            let mut inner = Vec::new();
            inner.push(b'm');
            append_len(&mut inner, 1);
            append_len(&mut inner, 7);
            inner.extend_from_slice(b"Heading");
            let level_bytes = u64_bytes(u64::from(*level));
            append_len(&mut inner, level_bytes.len());
            inner.extend_from_slice(&level_bytes);
            inner
        }
        _ => enum_bytes(match block_type {
            BlockType::Paragraph => "Paragraph",
            BlockType::ListItem => "ListItem",
            BlockType::CodeFence => "CodeFence",
            BlockType::Blockquote => "Blockquote",
            BlockType::Table => "Table",
            BlockType::ThematicBreak => "ThematicBreak",
            BlockType::Heading { .. } => unreachable!(),
        }),
    }
}

fn mutant_metadata_bytes(metadata: &std::collections::BTreeMap<String, String>) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(b'a');
    append_len(&mut out, metadata.len());
    for (k, v) in metadata {
        let pair = map_bytes_in_given_order(vec![("0", str_bytes(k)), ("1", str_bytes(v))]);
        append_len(&mut out, pair.len());
        out.extend_from_slice(&pair);
    }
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

fn u32_bytes(value: u32) -> Vec<u8> {
    ascii_number_bytes(b'u', &value.to_string())
}

fn u64_bytes(value: u64) -> Vec<u8> {
    ascii_number_bytes(b'u', &value.to_string())
}

fn hash_bytes(value: &Hash) -> Vec<u8> {
    str_bytes(&value.to_string())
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
