// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Wire envelope serialization tests — round-trip, negative, tag pinning,
//! forward-compat, golden vectors.
//!
//! Story 1.5a (AC1 + AC2). Lifted from ATDD red-phase scaffolds into the
//! always-on suite.

#![allow(clippy::unwrap_used)]
#![allow(clippy::disallowed_types)]

use ideapot_wire::{
    ActorKindWire, ActorWire, CommandWire, CommentAddedWire, CommentVisibilityWire,
    ConflictNoticeWire, CostAttribution, DurableFrame, EphemeralFrame, GenerationTokenWire,
    PresenceStateWire, PresenceWire, ProvenanceCausation, RecordedEventWire, SourceCapability,
    SseFrame, WireEnvelope, MAX_CAUSE_EVENT_IDS, WIRE_SCHEMA_VERSION,
};
use uuid::Uuid;

/// Fixed, zero UUID so golden vectors are byte-stable across runs.
const FIXED_UUID: Uuid = Uuid::nil();

fn comment_payload() -> CommentAddedWire {
    CommentAddedWire {
        comment_id: 7,
        author_id: "u1".to_string(),
        body: "hi".to_string(),
        // Decimal travels as a STRING on the wire (no float) — architecture D11.
        reputation_score: "1.5".to_string(),
        parent_id: None,
        visibility: CommentVisibilityWire::Public,
    }
}

fn full_envelope() -> WireEnvelope<CommentAddedWire> {
    WireEnvelope {
        schema_version: WIRE_SCHEMA_VERSION,
        command_id: Some(FIXED_UUID),
        kind: "CommentAdded".to_string(),
        payload: comment_payload(),
        provenance_causation: Some(ProvenanceCausation {
            cause_event_ids: vec![1, 2],
            originator: Some(ActorWire {
                kind: ActorKindWire::Human,
                id: "u1".to_string(),
            }),
        }),
        cost: Some(CostAttribution {
            model_id: Some("gpt-x".to_string()),
            token_count: Some(42),
        }),
        source_capability: Some(SourceCapability {
            source_ref: Some("https://example.test".to_string()),
        }),
    }
}

fn recorded_event() -> RecordedEventWire {
    RecordedEventWire {
        event_id: 9,
        stream_id: FIXED_UUID,
        schema_version: WIRE_SCHEMA_VERSION,
        actor: ActorWire {
            kind: ActorKindWire::Human,
            id: "u1".to_string(),
        },
        recorded_at: 1_700_000_000,
        kind: "CommentAdded".to_string(),
        payload: serde_json::from_str(r#"{"body":"hi","comment_id":7}"#).unwrap(),
        provenance_causation: None,
        cost: None,
        source_capability: None,
    }
}

// ============================================================================
// AC2 — round-trip is lossless for the defined reserved fields
// ============================================================================

#[test]
fn envelope_round_trip_with_all_reserved_fields() {
    let env = full_envelope();
    let json = serde_json::to_string(&env).unwrap();
    let back: WireEnvelope<CommentAddedWire> = serde_json::from_str(&json).unwrap();
    // All defined reserved fields round-trip losslessly (Eq holds: no Value here).
    assert_eq!(back, env);
}

#[test]
fn envelope_round_trip_with_no_reserved_fields() {
    let env = WireEnvelope {
        schema_version: WIRE_SCHEMA_VERSION,
        command_id: None,
        kind: "CommentAdded".to_string(),
        payload: comment_payload(),
        provenance_causation: None,
        cost: None,
        source_capability: None,
    };
    let json = serde_json::to_string(&env).unwrap();
    let back: WireEnvelope<CommentAddedWire> = serde_json::from_str(&json).unwrap();
    assert_eq!(back, env);
    // AC2 "initially empty": skip_serializing_if omits None/empty reserved fields.
    assert!(
        !json.contains("\"provenance_causation\""),
        "None reserved field leaked onto the wire: {json}"
    );
    assert!(!json.contains("\"cost\""), "None cost leaked: {json}");
    assert!(
        !json.contains("\"source_capability\""),
        "None source_capability leaked: {json}"
    );
    // command_id: None is serialized as explicit null (mixed convention, documented).
    assert!(
        json.contains("\"command_id\":null"),
        "command_id: None should serialize as null: {json}"
    );
}

#[test]
fn empty_reserved_structs_are_omitted() {
    // Some(default_inner) with all-default fields must not leak empty objects.
    let env = WireEnvelope {
        schema_version: WIRE_SCHEMA_VERSION,
        command_id: None,
        kind: "CommentAdded".to_string(),
        payload: comment_payload(),
        provenance_causation: Some(ProvenanceCausation::default()),
        cost: Some(CostAttribution::default()),
        source_capability: Some(SourceCapability::default()),
    };
    let json = serde_json::to_string(&env).unwrap();
    assert!(
        !json.contains("\"provenance_causation\""),
        "empty provenance leaked: {json}"
    );
    assert!(!json.contains("\"cost\""), "empty cost leaked: {json}");
    assert!(
        !json.contains("\"source_capability\""),
        "empty source_capability leaked: {json}"
    );
}

#[test]
fn sse_frame_durable_round_trip() {
    let frame = SseFrame::Durable(DurableFrame::new(9, recorded_event()));
    let json = serde_json::to_string(&frame).unwrap();
    let back: SseFrame = serde_json::from_str(&json).unwrap();
    assert_eq!(back, frame);
}

#[test]
fn sse_frame_ephemeral_all_variants() {
    let variants = [
        EphemeralFrame::Presence(PresenceWire {
            actor: ActorWire {
                kind: ActorKindWire::Human,
                id: "u1".to_string(),
            },
            actor_name: "User One".to_string(),
            state: PresenceStateWire::Viewing,
            region_id: None,
        }),
        EphemeralFrame::GenerationToken(GenerationTokenWire {
            token: "tok".to_string(),
            generation_id: "gen-1".to_string(),
        }),
        EphemeralFrame::ConflictNotice(ConflictNoticeWire {
            block_id: "b1".to_string(),
            expected_version: 3,
            actual_version: 4,
        }),
    ];
    for variant in &variants {
        let frame = SseFrame::Ephemeral(variant.clone());
        let json = serde_json::to_string(&frame).unwrap();
        let back: SseFrame = serde_json::from_str(&json).unwrap();
        assert_eq!(back, frame, "ephemeral variant did not round-trip: {json}");
    }
}

#[test]
fn recorded_event_wire_round_trip() {
    let ev = recorded_event();
    let json = serde_json::to_string(&ev).unwrap();
    let back: RecordedEventWire = serde_json::from_str(&json).unwrap();
    // Value: !Eq -> RecordedEventWire derives PartialEq only; `==` is PartialEq.
    assert_eq!(back, ev);
}

#[test]
fn command_wire_round_trip() {
    // command_id lives on WireEnvelope ONLY (preflight consensus) — CommandWire
    // must not carry it. This round-trip + the command_id-absence assertion pin
    // single ownership.
    let cmd = CommandWire {
        schema_version: WIRE_SCHEMA_VERSION,
        kind: "AddComment".to_string(),
        payload: serde_json::json!({"body": "hi"}),
    };
    let json = serde_json::to_string(&cmd).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert!(
        !parsed.as_object().unwrap().contains_key("command_id"),
        "CommandWire serialized a command_id — envelope owns it: {json}"
    );
    let back: CommandWire = serde_json::from_value(parsed).unwrap();
    assert_eq!(back, cmd);
}

#[test]
fn wire_envelope_with_value_payload_round_trip() {
    // Envelope carrying a raw Value payload is PartialEq only (no Eq).
    let env = WireEnvelope {
        schema_version: WIRE_SCHEMA_VERSION,
        command_id: Some(FIXED_UUID),
        kind: "Raw".to_string(),
        payload: serde_json::json!({"a": 1, "b": 2}),
        provenance_causation: None,
        cost: None,
        source_capability: None,
    };
    let json = serde_json::to_string(&env).unwrap();
    let back: WireEnvelope<serde_json::Value> = serde_json::from_str(&json).unwrap();
    assert_eq!(back, env);
}

// ============================================================================
// AC2 — forward compatibility: additive #[serde(default)], NO deny_unknown_fields
// ============================================================================

#[test]
fn unknown_fields_silently_ignored_in_provenance() {
    let json = r#"{"cause_event_ids":[1,2],"originator":{"kind":"Human","id":"u1"},"future_dag_node":["x"],"another_unknown_key":42}"#;
    let back: ProvenanceCausation = serde_json::from_str(json).unwrap();
    assert_eq!(back.cause_event_ids, vec![1, 2]);
    assert_eq!(back.originator.unwrap().id, "u1");
}

#[test]
fn unknown_fields_silently_ignored_in_cost() {
    let json = r#"{"model_id":"gpt-x","future_price_usd":"0.01"}"#;
    let back: CostAttribution = serde_json::from_str(json).unwrap();
    assert_eq!(back.model_id.as_deref(), Some("gpt-x"));
}

#[test]
fn unknown_fields_silently_ignored_in_source_capability() {
    let json = r#"{"source_ref":"https://x.test","future_acl":["read"]}"#;
    let back: SourceCapability = serde_json::from_str(json).unwrap();
    assert_eq!(back.source_ref.as_deref(), Some("https://x.test"));
}

#[test]
fn unknown_fields_silently_ignored_in_recorded_event() {
    let json = r#"{"event_id":1,"stream_id":"00000000-0000-0000-0000-000000000000","schema_version":1,"actor":{"kind":"Human","id":"u1"},"recorded_at":1,"kind":"CommentAdded","payload":{},"future_field":true}"#;
    let back: RecordedEventWire = serde_json::from_str(json).unwrap();
    assert_eq!(back.event_id, 1);
}

#[test]
fn unknown_fields_silently_ignored_in_envelope() {
    let json = r#"{"schema_version":1,"command_id":null,"kind":"CommentAdded","payload":{"comment_id":7,"author_id":"u1","body":"hi","reputation_score":"1.5","parent_id":null,"visibility":"Public"},"future_envelope_field":[]}"#;
    let back: WireEnvelope<CommentAddedWire> = serde_json::from_str(json).unwrap();
    assert_eq!(back.schema_version, 1);
}

// ============================================================================
// AC1 — SSE tag pinning: serde(rename) decouples the wire tag from the Rust name
// ============================================================================

#[test]
fn sse_frame_tag_values_pinned() {
    let mut ev = recorded_event();
    ev.event_id = 1;
    let durable = serde_json::to_string(&SseFrame::Durable(DurableFrame::new(1, ev))).unwrap();
    assert!(
        durable.contains(r#""frame_type":"durable""#),
        "wire tag drifted from Rust variant name: {durable}"
    );

    let ephemeral = serde_json::to_string(&SseFrame::Ephemeral(EphemeralFrame::Presence(
        PresenceWire {
            actor: ActorWire {
                kind: ActorKindWire::Human,
                id: "u1".into(),
            },
            actor_name: "User One".into(),
            state: PresenceStateWire::Viewing,
            region_id: None,
        },
    )))
    .unwrap();
    assert!(
        ephemeral.contains(r#""frame_type":"ephemeral""#),
        "wire tag drifted: {ephemeral}"
    );
}

#[test]
fn ephemeral_frame_tag_values_pinned() {
    let presence = serde_json::to_string(&EphemeralFrame::Presence(PresenceWire {
        actor: ActorWire {
            kind: ActorKindWire::Human,
            id: "u1".into(),
        },
        actor_name: "User One".into(),
        state: PresenceStateWire::Viewing,
        region_id: None,
    }))
    .unwrap();
    assert!(
        presence.contains(r#""ephemeral_kind":"presence""#),
        "{presence}"
    );

    let generation = serde_json::to_string(&EphemeralFrame::GenerationToken(GenerationTokenWire {
        token: "t".into(),
        generation_id: "g".into(),
    }))
    .unwrap();
    assert!(
        generation.contains(r#""ephemeral_kind":"generation_token""#),
        "{generation}"
    );

    let conflict = serde_json::to_string(&EphemeralFrame::ConflictNotice(ConflictNoticeWire {
        block_id: "b".into(),
        expected_version: 1,
        actual_version: 2,
    }))
    .unwrap();
    assert!(
        conflict.contains(r#""ephemeral_kind":"conflict_notice""#),
        "{conflict}"
    );
}

// ============================================================================
// Negative deserialization — malformed input must Err, never panic
// ============================================================================

#[test]
fn malformed_json_returns_error() {
    let result: Result<WireEnvelope<CommentAddedWire>, _> =
        serde_json::from_str("{ this is not valid json ");
    assert!(result.is_err(), "malformed JSON must error, not panic");
}

#[test]
fn missing_required_field_returns_error() {
    // schema_version and kind have no #[serde(default)] -> they are required.
    let json = r#"{"command_id":null,"payload":{"comment_id":7,"author_id":"u1","body":"hi","reputation_score":"1.5","parent_id":null,"visibility":"Public"}}"#;
    let result: Result<WireEnvelope<CommentAddedWire>, _> = serde_json::from_str(json);
    assert!(
        result.is_err(),
        "missing required schema_version/kind must error cleanly"
    );
}

#[test]
fn missing_schema_version_returns_error() {
    let json = r#"{"command_id":null,"kind":"CommentAdded","payload":{"comment_id":7,"author_id":"u1","body":"hi","reputation_score":"1.5","parent_id":null,"visibility":"Public"}}"#;
    let result: Result<WireEnvelope<CommentAddedWire>, _> = serde_json::from_str(json);
    assert!(result.is_err(), "missing schema_version must error cleanly");
}

#[test]
fn missing_kind_returns_error() {
    let json = r#"{"schema_version":1,"command_id":null,"payload":{"comment_id":7,"author_id":"u1","body":"hi","reputation_score":"1.5","parent_id":null,"visibility":"Public"}}"#;
    let result: Result<WireEnvelope<CommentAddedWire>, _> = serde_json::from_str(json);
    assert!(result.is_err(), "missing kind must error cleanly");
}

#[test]
fn wrong_field_type_returns_error() {
    let json = r#"{"event_id":"not_a_number","stream_id":"00000000-0000-0000-0000-000000000000","schema_version":1,"actor":{"kind":"Human","id":"u1"},"recorded_at":1,"kind":"CommentAdded","payload":{}}"#;
    let result: Result<RecordedEventWire, _> = serde_json::from_str(json);
    assert!(
        result.is_err(),
        "wrong field type (event_id as string) must error cleanly"
    );
}

#[test]
fn unknown_actor_kind_returns_error() {
    let json = r#"{"kind":"Robot","id":"u1"}"#;
    let result: Result<ActorWire, _> = serde_json::from_str(json);
    assert!(result.is_err(), "unknown actor kind must error cleanly");
}

#[test]
fn unknown_visibility_returns_error() {
    let json = r#"{"comment_id":7,"author_id":"u1","body":"hi","reputation_score":"1.5","parent_id":null,"visibility":"Pwned"}"#;
    let result: Result<CommentAddedWire, _> = serde_json::from_str(json);
    assert!(result.is_err(), "unknown visibility must error cleanly");
}

#[test]
fn unknown_sse_discriminant_returns_error() {
    let json = r#"{"frame_type":"future_thing","event_id":1,"event":{"event_id":1,"stream_id":"00000000-0000-0000-0000-000000000000","schema_version":1,"actor":{"kind":"Human","id":"u1"},"recorded_at":1,"kind":"CommentAdded","payload":{}}}"#;
    let result: Result<SseFrame, _> = serde_json::from_str(json);
    assert!(
        result.is_err(),
        "unknown SSE discriminant must error (reject, don't misread)"
    );
}

#[test]
fn missing_frame_type_returns_error() {
    let json = r#"{"event_id":1,"event":{"event_id":1,"stream_id":"00000000-0000-0000-0000-000000000000","schema_version":1,"actor":{"kind":"Human","id":"u1"},"recorded_at":1,"kind":"CommentAdded","payload":{}}}"#;
    let result: Result<SseFrame, _> = serde_json::from_str(json);
    assert!(result.is_err(), "missing frame_type must error cleanly");
}

#[test]
fn missing_ephemeral_kind_returns_error() {
    let json = r#"{"frame_type":"ephemeral","actor":{"kind":"Human","id":"u1"},"state":"viewing"}"#;
    let result: Result<SseFrame, _> = serde_json::from_str(json);
    assert!(result.is_err(), "missing ephemeral_kind must error cleanly");
}

#[test]
fn unknown_ephemeral_kind_returns_error() {
    let json = r#"{"frame_type":"ephemeral","ephemeral_kind":"future_kind","data":1}"#;
    let result: Result<SseFrame, _> = serde_json::from_str(json);
    assert!(result.is_err(), "unknown ephemeral_kind must error cleanly");
}

#[test]
fn nested_type_mismatch_returns_error() {
    let json = r#"{"event_id":1,"stream_id":"00000000-0000-0000-0000-000000000000","schema_version":1,"actor":{"kind":123,"id":"u1"},"recorded_at":1,"kind":"CommentAdded","payload":{}}"#;
    let result: Result<RecordedEventWire, _> = serde_json::from_str(json);
    assert!(
        result.is_err(),
        "nested type mismatch (kind as number) must error cleanly"
    );
}

#[test]
fn truncated_json_returns_error() {
    let json = r#"{"schema_version":1,"kind":"CommentAdded""#;
    let result: Result<WireEnvelope<CommentAddedWire>, _> = serde_json::from_str(json);
    assert!(result.is_err(), "truncated JSON must error cleanly");
}

// ============================================================================
// Boundary values — wire layer must not truncate valid extremes
// ============================================================================

#[test]
fn numeric_boundary_round_trips() {
    let env = WireEnvelope {
        schema_version: u32::MAX,
        command_id: None,
        kind: "Boundary".to_string(),
        payload: CommentAddedWire {
            comment_id: u64::MAX,
            author_id: "u1".to_string(),
            body: String::new(),
            reputation_score: "0".to_string(),
            parent_id: Some(u64::MAX),
            visibility: CommentVisibilityWire::Public,
        },
        provenance_causation: Some(ProvenanceCausation {
            cause_event_ids: vec![u64::MAX, u64::MAX - 1],
            originator: None,
        }),
        cost: Some(CostAttribution {
            model_id: Some("m".to_string()),
            token_count: Some(u64::MAX),
        }),
        source_capability: None,
    };
    let json = serde_json::to_string(&env).unwrap();
    let back: WireEnvelope<CommentAddedWire> = serde_json::from_str(&json).unwrap();
    assert_eq!(back, env);
}

#[test]
fn recorded_event_numeric_boundaries() {
    let ev = RecordedEventWire {
        event_id: u64::MAX,
        stream_id: FIXED_UUID,
        schema_version: u32::MAX,
        actor: ActorWire {
            kind: ActorKindWire::System,
            id: String::new(),
        },
        recorded_at: i64::MIN,
        kind: "Boundary".to_string(),
        payload: serde_json::Value::Null,
        provenance_causation: None,
        cost: None,
        source_capability: None,
    };
    let json = serde_json::to_string(&ev).unwrap();
    let back: RecordedEventWire = serde_json::from_str(&json).unwrap();
    assert_eq!(back, ev);
}

#[test]
fn cause_event_ids_length_bound() {
    // At the wire boundary we only expose the limit; serde deserialization does
    // not enforce it. The try_new constructor proves the intended bound.
    let ok = ProvenanceCausation::try_new(vec![1; MAX_CAUSE_EVENT_IDS], None);
    assert!(ok.is_some());
    let too_long = ProvenanceCausation::try_new(vec![1; MAX_CAUSE_EVENT_IDS + 1], None);
    assert!(too_long.is_none());
}

// ============================================================================
// Invariants
// ============================================================================

#[test]
fn durable_frame_cursor_is_independent_from_domain_event_id() {
    let event = recorded_event();
    let frame = DurableFrame::new(41, event);

    assert_eq!(frame.cursor, 41);
    assert_eq!(frame.event.event_id, 9);
    let json = serde_json::to_string(&frame).unwrap();
    assert!(json.contains(r#""cursor":41"#), "{json}");
}

// ============================================================================
// Golden vectors — byte-exact wire-format stability (catches field rename /
// reorder / serde-attribute drift).
// ============================================================================

#[test]
fn golden_wire_envelope() {
    let env = full_envelope();
    let json = serde_json::to_string(&env).unwrap();
    assert_eq!(
        json,
        include_str!("golden/wire_envelope.json").trim_end(),
        "wire envelope golden drift — field rename/reorder/serde-attr change"
    );
}

#[test]
fn golden_durable_frame() {
    let frame = SseFrame::Durable(DurableFrame::new(41, recorded_event()));
    let json = serde_json::to_string(&frame).unwrap();
    assert_eq!(
        json,
        include_str!("golden/durable_frame.json").trim_end(),
        "durable frame golden drift"
    );
}
