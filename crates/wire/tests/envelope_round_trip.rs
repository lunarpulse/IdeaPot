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
    CostAttribution, ProvenanceCausation, RecordedEventWire, SourceCapability, WireEnvelope,
    MAX_CAUSE_EVENT_IDS, WIRE_SCHEMA_VERSION,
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
            cause_event_ids: vec![Uuid::from_u128(1), Uuid::from_u128(2)],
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
        event_id: Uuid::from_u128(9),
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
    let json = r#"{"cause_event_ids":["00000000-0000-0000-0000-000000000001","00000000-0000-0000-0000-000000000002"],"originator":{"kind":"Human","id":"u1"},"future_dag_node":["x"],"another_unknown_key":42}"#;
    let back: ProvenanceCausation = serde_json::from_str(json).unwrap();
    assert_eq!(
        back.cause_event_ids,
        vec![Uuid::from_u128(1), Uuid::from_u128(2)]
    );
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
    let json = r#"{"event_id":"00000000-0000-0000-0000-000000000001","stream_id":"00000000-0000-0000-0000-000000000000","schema_version":1,"actor":{"kind":"Human","id":"u1"},"recorded_at":1,"kind":"CommentAdded","payload":{},"future_field":true}"#;
    let back: RecordedEventWire = serde_json::from_str(json).unwrap();
    assert_eq!(back.event_id, Uuid::from_u128(1));
}

#[test]
fn unknown_fields_silently_ignored_in_envelope() {
    let json = r#"{"schema_version":1,"command_id":null,"kind":"CommentAdded","payload":{"comment_id":7,"author_id":"u1","body":"hi","reputation_score":"1.5","parent_id":null,"visibility":"Public"},"future_envelope_field":[]}"#;
    let back: WireEnvelope<CommentAddedWire> = serde_json::from_str(json).unwrap();
    assert_eq!(back.schema_version, 1);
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
    let json = r#"{"event_id":123,"stream_id":"00000000-0000-0000-0000-000000000000","schema_version":1,"actor":{"kind":"Human","id":"u1"},"recorded_at":1,"kind":"CommentAdded","payload":{}}"#;
    let result: Result<RecordedEventWire, _> = serde_json::from_str(json);
    assert!(
        result.is_err(),
        "wrong field type (event_id as number) must error cleanly"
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
fn nested_type_mismatch_returns_error() {
    let json = r#"{"event_id":"00000000-0000-0000-0000-000000000001","stream_id":"00000000-0000-0000-0000-000000000000","schema_version":1,"actor":{"kind":123,"id":"u1"},"recorded_at":1,"kind":"CommentAdded","payload":{}}"#;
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
            cause_event_ids: vec![Uuid::from_u128(u128::MAX), Uuid::from_u128(u128::MAX - 1)],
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
        event_id: Uuid::from_u128(u128::MAX),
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
    let ok = ProvenanceCausation::try_new(vec![Uuid::nil(); MAX_CAUSE_EVENT_IDS], None);
    assert!(ok.is_some());
    let too_long = ProvenanceCausation::try_new(vec![Uuid::nil(); MAX_CAUSE_EVENT_IDS + 1], None);
    assert!(too_long.is_none());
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
fn change_notification_contract_and_unknown_kind() {
    use ideapot_wire::{ChangeKind, ChangeNotificationWire, ReflectedReadWire};
    let notification = ChangeNotificationWire {
        schema_version: 1,
        kind: ChangeKind::AccessRecheck,
        topic_id: None,
        cursor: "opaque-token".into(),
    };
    let json = serde_json::to_value(&notification).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "schema_version": 1, "kind": "access_recheck", "topic_id": null,
            "cursor": "opaque-token"
        })
    );
    assert_eq!(
        serde_json::to_value(ChangeKind::ExpertRequest).unwrap(),
        serde_json::json!("expert_request")
    );
    assert_eq!(
        serde_json::to_value(ChangeKind::Execution).unwrap(),
        serde_json::json!("execution")
    );
    assert_eq!(
        serde_json::to_value(ChangeKind::ParticipationScope).unwrap(),
        serde_json::json!("participation_scope")
    );
    assert_eq!(
        serde_json::from_value::<ChangeKind>(serde_json::json!("participation_scope")).unwrap(),
        ChangeKind::ParticipationScope
    );
    assert_eq!(
        serde_json::to_value(ChangeKind::ClientRelay).unwrap(),
        serde_json::json!("client_relay")
    );
    assert_eq!(
        serde_json::from_value::<ChangeKind>(serde_json::json!("client_relay")).unwrap(),
        ChangeKind::ClientRelay
    );
    let relay: ChangeNotificationWire = serde_json::from_value(serde_json::json!({
        "schema_version": 1, "kind": "client_relay",
        "topic_id": "00000000-0000-0000-0000-000000000002", "cursor": "opaque"
    }))
    .unwrap();
    assert_eq!(relay.kind, ChangeKind::ClientRelay);
    assert_eq!(relay.topic_id, Some(Uuid::from_u128(2)));
    assert_eq!(
        keys(&relay),
        ["cursor", "kind", "schema_version", "topic_id"]
    );
    assert_eq!(
        serde_json::from_value::<ChangeKind>(serde_json::json!("execution")).unwrap(),
        ChangeKind::Execution
    );
    let unknown: ChangeNotificationWire = serde_json::from_value(serde_json::json!({
        "schema_version": 2, "kind": "future_kind", "topic_id": null, "cursor": "opaque"
    }))
    .unwrap();
    assert_eq!(unknown.kind, ChangeKind::Unknown);
    let pending = serde_json::to_value(ReflectedReadWire::<String>::Pending).unwrap();
    assert_eq!(pending, serde_json::json!({"status": "pending"}));
    assert!(serde_json::from_str::<ChangeNotificationWire>("{}").is_err());
}

fn keys<T: serde::Serialize>(value: &T) -> Vec<String> {
    let mut keys: Vec<String> = serde_json::to_value(value)
        .unwrap()
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    keys.sort();
    keys
}

#[test]
fn open_expert_requests_keep_the_4_5_key_sets() {
    use ideapot_wire::{ExpertRequestWire, IncomingExpertRequestWire};
    let incoming: IncomingExpertRequestWire = serde_json::from_value(serde_json::json!({
        "request_id": "r", "requester": "junho", "question": "Q", "reason": "R",
        "context_topic_version": 3, "sent_at_micros": 7
    }))
    .unwrap();
    assert_eq!(incoming.response, None);
    assert_eq!(
        keys(&incoming),
        [
            "context_topic_version",
            "question",
            "reason",
            "request_id",
            "requester",
            "sent_at_micros"
        ]
    );
    let sent: ExpertRequestWire = serde_json::from_value(serde_json::json!({
        "request_id": "r", "session_id": "s", "topic_id": "t", "recipient_id": "p",
        "question": "Q", "reason": "R", "scope": "recipient", "context_topic_version": 3,
        "source_turn_id": "u", "status": "pending", "remaining": 1,
        "recipient_can_see": true
    }))
    .unwrap();
    assert_eq!(sent.response, None);
    assert!(!keys(&sent).contains(&"response".to_owned()));
}

#[test]
fn expert_response_dtos_round_trip_with_exact_keys() {
    use ideapot_wire::{
        ExpertAnswerCandidateWire, ExpertAnswerSourceWire, ExpertAnswerWire, ExpertDeclineWire,
        ExpertExchangeCommandWire, ExpertResponseStateWire, ExpertResponseWire,
        IncomingExpertRequestWire, ReuseContextChangeWire,
    };
    let answered = ExpertResponseWire {
        state: ExpertResponseStateWire::Answered,
        answer: Some("A".into()),
        note: None,
        responded_at_micros: Some(9),
        context_topic_version: Some(4),
        available: true,
    };
    assert_eq!(
        keys(&answered),
        [
            "answer",
            "available",
            "context_topic_version",
            "responded_at_micros",
            "state"
        ]
    );
    let text = serde_json::to_string(&answered).unwrap();
    assert!(text.contains("\"state\":\"answered\""), "{text}");
    assert_eq!(
        serde_json::from_str::<ExpertResponseWire>(&text).unwrap(),
        answered
    );
    for (state, name) in [
        (ExpertResponseStateWire::Declined, "declined"),
        (ExpertResponseStateWire::AnswerWithdrawn, "answer_withdrawn"),
        (
            ExpertResponseStateWire::RequestWithdrawn,
            "request_withdrawn",
        ),
    ] {
        assert_eq!(
            serde_json::to_value(state).unwrap(),
            serde_json::json!(name)
        );
    }
    let bare = ExpertResponseWire {
        state: ExpertResponseStateWire::AnswerWithdrawn,
        answer: None,
        note: None,
        responded_at_micros: None,
        context_topic_version: None,
        available: false,
    };
    assert_eq!(keys(&bare), ["available", "state"]);

    let incoming = IncomingExpertRequestWire {
        request_id: "r".into(),
        requester: "junho".into(),
        question: "Q".into(),
        reason: "R".into(),
        context_topic_version: 3,
        sent_at_micros: 7,
        response: Some(answered),
    };
    assert!(keys(&incoming).contains(&"response".to_owned()));
    let text = serde_json::to_string(&incoming).unwrap();
    assert_eq!(
        serde_json::from_str::<IncomingExpertRequestWire>(&text).unwrap(),
        incoming
    );

    let answer = ExpertAnswerWire {
        topic_id: "t".into(),
        request_id: "r".into(),
        command_id: "c".into(),
        answer: "A".into(),
    };
    assert_eq!(
        keys(&answer),
        ["answer", "command_id", "request_id", "topic_id"]
    );
    let text = serde_json::to_string(&answer).unwrap();
    assert_eq!(
        serde_json::from_str::<ExpertAnswerWire>(&text).unwrap(),
        answer
    );

    let decline = ExpertDeclineWire {
        topic_id: "t".into(),
        request_id: "r".into(),
        command_id: "c".into(),
        note: None,
    };
    assert_eq!(keys(&decline), ["command_id", "request_id", "topic_id"]);
    let missing_note: ExpertDeclineWire = serde_json::from_value(serde_json::json!({
        "topic_id": "t", "request_id": "r", "command_id": "c"
    }))
    .unwrap();
    assert_eq!(missing_note, decline);
    let noted = ExpertDeclineWire {
        note: Some("N".into()),
        ..decline
    };
    let text = serde_json::to_string(&noted).unwrap();
    assert_eq!(
        serde_json::from_str::<ExpertDeclineWire>(&text).unwrap(),
        noted
    );

    let command = ExpertExchangeCommandWire {
        topic_id: "t".into(),
        request_id: "r".into(),
        command_id: "c".into(),
    };
    assert_eq!(keys(&command), ["command_id", "request_id", "topic_id"]);
    let text = serde_json::to_string(&command).unwrap();
    assert_eq!(
        serde_json::from_str::<ExpertExchangeCommandWire>(&text).unwrap(),
        command
    );

    let candidate = ExpertAnswerCandidateWire {
        request_id: "r".into(),
        source: ExpertAnswerSourceWire::AnswerToYou,
        author: "jimin".into(),
        requester: "You".into(),
        question: "Q".into(),
        answer: "A".into(),
        context_topic_version: 4,
        changed_context: vec![ReuseContextChangeWire::Material],
    };
    assert_eq!(
        keys(&candidate),
        [
            "answer",
            "author",
            "changed_context",
            "context_topic_version",
            "question",
            "request_id",
            "requester",
            "source"
        ]
    );
    let text = serde_json::to_string(&candidate).unwrap();
    assert!(text.contains("\"source\":\"answer_to_you\""), "{text}");
    assert_eq!(
        serde_json::from_str::<ExpertAnswerCandidateWire>(&text).unwrap(),
        candidate
    );
    assert_eq!(
        serde_json::to_value(ExpertAnswerSourceWire::YourAnswer).unwrap(),
        serde_json::json!("your_answer")
    );
}

// ============================================================================
// Story 4.8 — breadth and depth check DTOs
// ============================================================================

fn check_answer() -> ideapot_wire::AiAnswerWire {
    ideapot_wire::AiAnswerWire {
        evidence: vec!["E".into()],
        hypotheses: vec!["H".into()],
        unknowns: Vec::new(),
        inaccessible_evidence_count: 1,
        follow_up: None,
        partial_perspective: ideapot_wire::PartialPerspectiveWire::default(),
        stale: Vec::new(),
    }
}

fn breadth_depth_check() -> ideapot_wire::BreadthDepthCheckWire {
    use ideapot_wire::{
        AreaImportanceWire, BreadthDepthCheckWire, CheckAreaWire, CoverageLevelWire,
        MissingMemberPerspectiveWire, RecordsUsedWire,
    };
    BreadthDepthCheckWire {
        check_id: "c".into(),
        areas: vec![
            CheckAreaWire {
                label: "Pilot evidence".into(),
                importance: AreaImportanceWire::High,
                requested: true,
                level: Some(CoverageLevelWire::Missing),
                note: Some("N".into()),
            },
            CheckAreaWire {
                label: "Rollout timeline".into(),
                importance: AreaImportanceWire::Normal,
                requested: true,
                level: None,
                note: None,
            },
            CheckAreaWire {
                label: "Operating cost".into(),
                importance: AreaImportanceWire::Normal,
                requested: false,
                level: Some(CoverageLevelWire::Shallow),
                note: Some("M".into()),
            },
        ],
        answer: check_answer(),
        missing_members: vec![MissingMemberPerspectiveWire {
            handle: "minseo".into(),
        }],
        members_changed: true,
        records_used: RecordsUsedWire {
            perspective_records: 3,
            materials: 1,
            related_reasons: 2,
        },
        proposals: None,
    }
}

fn ai_session(checks: Vec<ideapot_wire::BreadthDepthCheckWire>) -> ideapot_wire::AiSessionWire {
    ideapot_wire::AiSessionWire {
        session_id: "s".into(),
        topic_id: "t".into(),
        question_limit: 3,
        questions_used: 1,
        remaining: 2,
        exhausted: false,
        resumed: false,
        turns: vec![ideapot_wire::AiSessionTurnWire {
            turn_id: "u".into(),
            question: "Q".into(),
            answer: check_answer(),
            facilitation_mode: None,
        }],
        insights: Vec::new(),
        summaries: Vec::new(),
        breadth_depth_checks: checks,
        wording_clarifications: Vec::new(),
        claim_drafts: Vec::new(),
        automatic_runs: Vec::new(),
    }
}

#[test]
fn breadth_depth_check_request_defaults_areas_and_importance() {
    use ideapot_wire::{AreaImportanceWire, BreadthDepthCheckRequestWire, CheckAreaRequestWire};
    let bare: BreadthDepthCheckRequestWire =
        serde_json::from_str(r#"{"session_id":"s","command_id":"c"}"#).unwrap();
    assert_eq!(
        bare,
        BreadthDepthCheckRequestWire {
            session_id: "s".into(),
            command_id: "c".into(),
            areas: Vec::new(),
        }
    );
    let unmarked: BreadthDepthCheckRequestWire = serde_json::from_str(
        r#"{"session_id":"s","command_id":"c","areas":[{"label":"A"},{"label":"B","importance":"high"}]}"#,
    )
    .unwrap();
    assert_eq!(
        unmarked.areas,
        vec![
            CheckAreaRequestWire {
                label: "A".into(),
                importance: AreaImportanceWire::Normal,
            },
            CheckAreaRequestWire {
                label: "B".into(),
                importance: AreaImportanceWire::High,
            },
        ]
    );
    assert_eq!(AreaImportanceWire::default(), AreaImportanceWire::Normal);
    assert_eq!(keys(&unmarked), ["areas", "command_id", "session_id"]);
    assert_eq!(keys(&unmarked.areas[0]), ["importance", "label"]);
    let text = serde_json::to_string(&unmarked).unwrap();
    assert!(
        text.contains(r#"{"label":"A","importance":"normal"}"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<BreadthDepthCheckRequestWire>(&text).unwrap(),
        unmarked
    );
    assert!(
        serde_json::from_str::<CheckAreaRequestWire>(r#"{"label":"A","importance":"critical"}"#)
            .is_err(),
        "only the requester's two importance choices exist"
    );
    assert!(
        serde_json::from_str::<CheckAreaRequestWire>(r#"{"importance":"high"}"#).is_err(),
        "an area must be named"
    );
}

#[test]
fn area_importance_and_coverage_level_are_snake_case() {
    use ideapot_wire::{AreaImportanceWire, CoverageLevelWire};
    for (importance, name) in [
        (AreaImportanceWire::Normal, r#""normal""#),
        (AreaImportanceWire::High, r#""high""#),
    ] {
        assert_eq!(serde_json::to_string(&importance).unwrap(), name);
        assert_eq!(
            serde_json::from_str::<AreaImportanceWire>(name).unwrap(),
            importance
        );
    }
    for (level, name) in [
        (CoverageLevelWire::Covered, r#""covered""#),
        (CoverageLevelWire::Shallow, r#""shallow""#),
        (CoverageLevelWire::Missing, r#""missing""#),
    ] {
        assert_eq!(serde_json::to_string(&level).unwrap(), name);
        assert_eq!(
            serde_json::from_str::<CoverageLevelWire>(name).unwrap(),
            level
        );
    }
    assert!(serde_json::from_str::<AreaImportanceWire>(r#""High""#).is_err());
    assert!(serde_json::from_str::<CoverageLevelWire>(r#""Covered""#).is_err());
}

#[test]
fn check_area_omits_level_and_note_when_absent() {
    use ideapot_wire::{AreaImportanceWire, CheckAreaWire, CoverageLevelWire};
    let unassessed = CheckAreaWire {
        label: "A".into(),
        importance: AreaImportanceWire::High,
        requested: true,
        level: None,
        note: None,
    };
    assert_eq!(keys(&unassessed), ["importance", "label", "requested"]);
    let text = serde_json::to_string(&unassessed).unwrap();
    assert_eq!(
        text,
        r#"{"label":"A","importance":"high","requested":true}"#
    );
    assert_eq!(
        serde_json::from_str::<CheckAreaWire>(&text).unwrap(),
        unassessed
    );
    let assessed = CheckAreaWire {
        level: Some(CoverageLevelWire::Shallow),
        note: Some("N".into()),
        ..unassessed
    };
    assert_eq!(
        keys(&assessed),
        ["importance", "label", "level", "note", "requested"]
    );
    let text = serde_json::to_string(&assessed).unwrap();
    assert!(text.contains(r#""level":"shallow""#), "{text}");
    assert_eq!(
        serde_json::from_str::<CheckAreaWire>(&text).unwrap(),
        assessed
    );
}

#[test]
fn breadth_depth_check_round_trips_with_exact_keys() {
    use ideapot_wire::BreadthDepthCheckWire;
    let check = breadth_depth_check();
    assert_eq!(
        keys(&check),
        [
            "answer",
            "areas",
            "check_id",
            "members_changed",
            "missing_members",
            "records_used"
        ]
    );
    assert_eq!(keys(&check.missing_members[0]), ["handle"]);
    assert_eq!(
        keys(&check.records_used),
        ["materials", "perspective_records", "related_reasons"]
    );
    let text = serde_json::to_string(&check).unwrap();
    assert!(
        text.contains(
            r#""records_used":{"perspective_records":3,"materials":1,"related_reasons":2}"#
        ),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<BreadthDepthCheckWire>(&text).unwrap(),
        check
    );
}

#[test]
fn ai_session_omits_empty_breadth_depth_checks_and_keeps_its_key_set() {
    use ideapot_wire::AiSessionWire;
    let session_keys = [
        "exhausted",
        "insights",
        "question_limit",
        "questions_used",
        "remaining",
        "resumed",
        "session_id",
        "summaries",
        "topic_id",
        "turns",
    ];
    let without = ai_session(Vec::new());
    assert_eq!(keys(&without), session_keys);
    let text = serde_json::to_string(&without).unwrap();
    assert!(!text.contains("breadth_depth_checks"), "{text}");
    // A payload written before checks existed reads back as no checks.
    assert_eq!(
        serde_json::from_str::<AiSessionWire>(&text).unwrap(),
        without
    );

    let with = ai_session(vec![breadth_depth_check()]);
    let mut expected: Vec<&str> = session_keys.to_vec();
    expected.push("breadth_depth_checks");
    expected.sort_unstable();
    assert_eq!(keys(&with), expected);
    let text = serde_json::to_string(&with).unwrap();
    assert_eq!(serde_json::from_str::<AiSessionWire>(&text).unwrap(), with);
    // The check never becomes a Q&A turn on the wire.
    assert_eq!(with.turns, without.turns);
}

// ============================================================================
// Story 5.6 — AI wording clarification DTOs
// ============================================================================

fn wording_clarification() -> ideapot_wire::WordingClarificationWire {
    use ideapot_wire::{ClarifiedFieldWire, MeaningChangePointWire, WordingClarificationWire};
    WordingClarificationWire {
        number: 1,
        topic_version: 7,
        wording_version: 2,
        unchanged: false,
        wording: "Adopt a pilot\nfor one quarter".into(),
        conditions: Some("Reversible only".into()),
        uncertainty: None,
        change_points: vec![MeaningChangePointWire {
            field: ClarifiedFieldWire::Conditions,
            point: "May narrow when it applies.".into(),
        }],
        premises_used: 1,
        premises_omitted: 2,
        perspective_omissions: None,
        stale: Vec::new(),
    }
}

#[test]
fn wording_clarification_request_has_exactly_the_owner_ids_and_two_versions() {
    use ideapot_wire::WordingClarificationRequestWire;
    let request: WordingClarificationRequestWire = serde_json::from_str(
        r#"{"session_id":"s","command_id":"c","topic_version":7,"wording_version":2}"#,
    )
    .unwrap();
    assert_eq!(
        request,
        WordingClarificationRequestWire {
            session_id: "s".into(),
            command_id: "c".into(),
            topic_version: 7,
            wording_version: 2,
        }
    );
    assert_eq!(
        keys(&request),
        [
            "command_id",
            "session_id",
            "topic_version",
            "wording_version"
        ]
    );
    let text = serde_json::to_string(&request).unwrap();
    assert_eq!(
        serde_json::from_str::<WordingClarificationRequestWire>(&text).unwrap(),
        request
    );
    assert!(
        serde_json::from_str::<WordingClarificationRequestWire>(
            r#"{"session_id":"s","command_id":"c","topic_version":7}"#
        )
        .is_err(),
        "the wording version the requester saw is required"
    );
}

#[test]
fn wording_clarification_round_trips_with_exact_keys_and_snake_case_fields() {
    use ideapot_wire::{AiStaleReasonWire, ClarifiedFieldWire, WordingClarificationWire};
    let clarification = wording_clarification();
    assert_eq!(
        keys(&clarification),
        [
            "change_points",
            "conditions",
            "number",
            "premises_omitted",
            "premises_used",
            "topic_version",
            "uncertainty",
            "unchanged",
            "wording",
            "wording_version"
        ]
    );
    assert_eq!(keys(&clarification.change_points[0]), ["field", "point"]);
    let text = serde_json::to_string(&clarification).unwrap();
    assert!(!text.contains("\"stale\""), "{text}");
    assert!(text.contains("\"uncertainty\":null"), "{text}");
    assert!(text.contains("\"field\":\"conditions\""), "{text}");
    assert_eq!(
        serde_json::from_str::<WordingClarificationWire>(&text).unwrap(),
        clarification
    );
    for (field, name) in [
        (ClarifiedFieldWire::Wording, "wording"),
        (ClarifiedFieldWire::Conditions, "conditions"),
        (ClarifiedFieldWire::Uncertainty, "uncertainty"),
    ] {
        assert_eq!(
            serde_json::to_value(field).unwrap(),
            serde_json::json!(name)
        );
        assert_eq!(
            serde_json::from_value::<ClarifiedFieldWire>(serde_json::json!(name)).unwrap(),
            field
        );
    }
    assert!(serde_json::from_value::<ClarifiedFieldWire>(serde_json::json!("Wording")).is_err());

    let stale = WordingClarificationWire {
        stale: vec![AiStaleReasonWire::ClaimCorrected],
        ..wording_clarification()
    };
    let mut expected = keys(&clarification);
    expected.push("stale".into());
    expected.sort_unstable();
    assert_eq!(keys(&stale), expected);
    let text = serde_json::to_string(&stale).unwrap();
    assert!(text.contains("\"stale\":[\"claim_corrected\"]"), "{text}");
    assert_eq!(
        serde_json::from_str::<WordingClarificationWire>(&text).unwrap(),
        stale
    );
}

#[test]
fn wording_perspective_omissions_are_optional_typed_counts_without_ids() {
    use ideapot_wire::{PerspectiveOmissionsWire, WordingClarificationWire};
    // A legacy payload has no such key and still decodes, without a backfill.
    let legacy = serde_json::to_string(&wording_clarification()).unwrap();
    assert!(!legacy.contains("perspective_omissions"), "{legacy}");
    assert_eq!(
        serde_json::from_str::<WordingClarificationWire>(&legacy)
            .unwrap()
            .perspective_omissions,
        None
    );
    let captured = WordingClarificationWire {
        perspective_omissions: Some(PerspectiveOmissionsWire {
            unresolved_dissent: 1,
            condition: 0,
            uncertainty: 2,
            objection: 0,
        }),
        ..wording_clarification()
    };
    let text = serde_json::to_string(&captured).unwrap();
    assert!(
        text.contains(
            "\"perspective_omissions\":{\"unresolved_dissent\":1,\"condition\":0,\"uncertainty\":2,\"objection\":0}"
        ),
        "{text}"
    );
    assert_eq!(
        keys(&captured.perspective_omissions.unwrap()),
        [
            "condition",
            "objection",
            "uncertainty",
            "unresolved_dissent"
        ]
    );
    assert_eq!(
        serde_json::from_str::<WordingClarificationWire>(&text).unwrap(),
        captured
    );
}

#[test]
fn ai_session_omits_empty_wording_clarifications_and_keeps_its_key_set() {
    use ideapot_wire::AiSessionWire;
    let without = ai_session(Vec::new());
    let text = serde_json::to_string(&without).unwrap();
    assert!(!text.contains("wording_clarifications"), "{text}");
    // A payload written before suggestions existed reads back as none.
    let parsed = serde_json::from_str::<AiSessionWire>(&text).unwrap();
    assert!(parsed.wording_clarifications.is_empty());
    assert_eq!(parsed, without);

    let with = AiSessionWire {
        wording_clarifications: vec![wording_clarification()],
        ..ai_session(Vec::new())
    };
    let mut expected = keys(&without);
    expected.push("wording_clarifications".into());
    expected.sort_unstable();
    assert_eq!(keys(&with), expected);
    let text = serde_json::to_string(&with).unwrap();
    assert_eq!(serde_json::from_str::<AiSessionWire>(&text).unwrap(), with);
    // A suggestion never becomes a Q&A turn or a check on the wire.
    assert_eq!(with.turns, without.turns);
    assert!(with.breadth_depth_checks.is_empty());
}

#[test]
fn related_member_exposes_only_handle_and_reason_and_anchors_by_handle() {
    use ideapot_wire::workbench::related_member_anchor;
    use ideapot_wire::RelatedMemberWire;
    let member = RelatedMemberWire {
        handle: "jimin".into(),
        reason: "Reviews pilot evidence".into(),
    };
    assert_eq!(keys(&member), ["handle", "reason"]);
    let text = serde_json::to_string(&member).unwrap();
    assert_eq!(
        serde_json::from_str::<RelatedMemberWire>(&text).unwrap(),
        member
    );
    let first = related_member_anchor("jimin kim!", &[]);
    assert_eq!(first, "related-member-jimin-kim-");
    assert_eq!(
        related_member_anchor("jimin kim!", std::slice::from_ref(&first)),
        "related-member-jimin-kim--2"
    );
}

// ============================================================================
// Story 4.9 — private key questions DTOs
// ============================================================================

fn record_alignment(
    personal: Option<ideapot_wire::understanding::PersonalAnswersInputWire>,
) -> ideapot_wire::understanding::UnderstandingCommandWire {
    use ideapot_wire::understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    };
    UnderstandingCommandWire {
        command_id: Uuid::from_u128(1),
        topic_id: Uuid::from_u128(2),
        action: UnderstandingActionWire::RecordAlignment {
            topic_version: 7,
            answers: vec![KeyQuestionAnswerInputWire {
                question_id: Uuid::from_u128(3),
                answer: "A".into(),
                meaning_unclear: false,
            }],
            reason: "R".into(),
            personal,
        },
    }
}

/// The exact request bytes a check without a private set sent before 4.9.
const LEGACY_RECORD_ALIGNMENT: &str = r#"{"command_id":"00000000-0000-0000-0000-000000000001","topic_id":"00000000-0000-0000-0000-000000000002","action":{"RecordAlignment":{"topic_version":7,"answers":[{"question_id":"00000000-0000-0000-0000-000000000003","answer":"A","meaning_unclear":false}],"reason":"R"}}}"#;

#[test]
fn record_alignment_without_private_answers_keeps_its_legacy_bytes() {
    use ideapot_wire::understanding::UnderstandingCommandWire;
    let without = record_alignment(None);
    assert_eq!(
        serde_json::to_string(&without).unwrap(),
        LEGACY_RECORD_ALIGNMENT
    );
    // A request written before private sets existed decodes as no set.
    assert_eq!(
        serde_json::from_str::<UnderstandingCommandWire>(LEGACY_RECORD_ALIGNMENT).unwrap(),
        without
    );
}

#[test]
fn record_alignment_with_private_answers_round_trips_every_mark() {
    use ideapot_wire::understanding::{
        MisunderstandingMarkWire, PersonalAnswerInputWire, PersonalAnswersInputWire,
        UnderstandingCommandWire,
    };
    let personal = PersonalAnswersInputWire {
        set_id: Uuid::from_u128(4),
        answers: vec![PersonalAnswerInputWire {
            question_id: Uuid::from_u128(5),
            answer: String::new(),
            marks: vec![
                MisunderstandingMarkWire::Unmarked,
                MisunderstandingMarkWire::Understood,
                MisunderstandingMarkWire::Disagree,
            ],
        }],
    };
    assert_eq!(keys(&personal), ["answers", "set_id"]);
    assert_eq!(
        keys(&personal.answers[0]),
        ["answer", "marks", "question_id"]
    );
    let with = record_alignment(Some(personal));
    let text = serde_json::to_string(&with).unwrap();
    assert_eq!(
        text,
        LEGACY_RECORD_ALIGNMENT.replace(
            r#""reason":"R"}"#,
            r#""reason":"R","personal":{"set_id":"00000000-0000-0000-0000-000000000004","answers":[{"question_id":"00000000-0000-0000-0000-000000000005","answer":"","marks":["unmarked","understood","disagree"]}]}}"#
        )
    );
    assert_eq!(
        serde_json::from_str::<UnderstandingCommandWire>(&text).unwrap(),
        with
    );
}

#[test]
fn private_key_question_enums_are_snake_case() {
    use ideapot_wire::understanding::{MisunderstandingMarkWire, PersonalSetStatusWire};
    use ideapot_wire::ProposalStatusWire;
    for (mark, name) in [
        (MisunderstandingMarkWire::Unmarked, r#""unmarked""#),
        (MisunderstandingMarkWire::Understood, r#""understood""#),
        (MisunderstandingMarkWire::Disagree, r#""disagree""#),
    ] {
        assert_eq!(serde_json::to_string(&mark).unwrap(), name);
        assert_eq!(
            serde_json::from_str::<MisunderstandingMarkWire>(name).unwrap(),
            mark
        );
    }
    for (status, name) in [
        (PersonalSetStatusWire::Current, r#""current""#),
        (PersonalSetStatusWire::Superseded, r#""superseded""#),
        (PersonalSetStatusWire::Stale, r#""stale""#),
        (PersonalSetStatusWire::Revoked, r#""revoked""#),
    ] {
        assert_eq!(serde_json::to_string(&status).unwrap(), name);
        assert_eq!(
            serde_json::from_str::<PersonalSetStatusWire>(name).unwrap(),
            status
        );
    }
    for (status, name) in [
        (ProposalStatusWire::Current, r#""current""#),
        (ProposalStatusWire::Stale, r#""stale""#),
        (ProposalStatusWire::Revoked, r#""revoked""#),
    ] {
        assert_eq!(serde_json::to_string(&status).unwrap(), name);
        assert_eq!(
            serde_json::from_str::<ProposalStatusWire>(name).unwrap(),
            status
        );
    }
    assert!(serde_json::from_str::<MisunderstandingMarkWire>(r#""Understood""#).is_err());
    assert!(serde_json::from_str::<PersonalSetStatusWire>(r#""Current""#).is_err());
    assert!(serde_json::from_str::<ProposalStatusWire>(r#""Revoked""#).is_err());
    assert!(
        serde_json::from_str::<ProposalStatusWire>(r#""superseded""#).is_err(),
        "a proposal is never superseded; only a set is"
    );
}

fn understanding(
    my_key_questions: Option<ideapot_wire::understanding::PersonalKeyQuestionSetWire>,
) -> ideapot_wire::understanding::TopicUnderstandingWire {
    ideapot_wire::understanding::TopicUnderstandingWire {
        schema_version: 1,
        topic_id: Uuid::from_u128(2),
        topic_version: 7,
        read_at_micros: 9,
        key_questions: Vec::new(),
        my_checks: Vec::new(),
        my_stances: Vec::new(),
        shared_stances: Vec::new(),
        my_key_questions,
    }
}

#[test]
fn topic_understanding_omits_an_absent_private_set_and_keeps_its_key_set() {
    use ideapot_wire::understanding::{
        PersonalKeyQuestionSetWire, PersonalKeyQuestionWire, PersonalSetStatusWire,
        TopicUnderstandingWire,
    };
    let legacy_keys = [
        "key_questions",
        "my_checks",
        "my_stances",
        "read_at_micros",
        "schema_version",
        "shared_stances",
        "topic_id",
        "topic_version",
    ];
    let without = understanding(None);
    assert_eq!(keys(&without), legacy_keys);
    let text = serde_json::to_string(&without).unwrap();
    assert!(!text.contains("my_key_questions"), "{text}");
    assert_eq!(
        serde_json::from_str::<TopicUnderstandingWire>(&text).unwrap(),
        without
    );

    let set = PersonalKeyQuestionSetWire {
        set_id: Uuid::from_u128(4),
        topic_version: 7,
        status: PersonalSetStatusWire::Current,
        source_check: 1,
        adopted_at_micros: 8,
        included_in_latest_check: false,
        questions: vec![PersonalKeyQuestionWire {
            question_id: Uuid::from_u128(5),
            question: "Q".into(),
            edited: true,
            misunderstandings: vec!["M".into()],
        }],
    };
    assert_eq!(
        keys(&set),
        [
            "adopted_at_micros",
            "included_in_latest_check",
            "questions",
            "set_id",
            "source_check",
            "status",
            "topic_version"
        ]
    );
    assert_eq!(
        keys(&set.questions[0]),
        ["edited", "misunderstandings", "question", "question_id"]
    );
    let with = understanding(Some(set));
    let mut expected = legacy_keys.to_vec();
    expected.push("my_key_questions");
    expected.sort_unstable();
    assert_eq!(keys(&with), expected);
    let text = serde_json::to_string(&with).unwrap();
    assert!(text.contains(r#""status":"current""#), "{text}");
    assert_eq!(
        serde_json::from_str::<TopicUnderstandingWire>(&text).unwrap(),
        with
    );
}

#[test]
fn alignment_check_omits_empty_private_answers_and_decodes_legacy_records() {
    use ideapot_wire::understanding::{
        AlignmentCheckWire, MisunderstandingMarkWire, PersonalKeyQuestionAnswerWire,
        PersonalMarkWire,
    };
    let legacy = r#"{"alignment_id":"00000000-0000-0000-0000-000000000001","topic_version":7,"answers":[],"reason":"R","outcome":"Held","recorded_at_micros":9,"invalidation":null}"#;
    let decoded: AlignmentCheckWire = serde_json::from_str(legacy).unwrap();
    assert!(decoded.personal_answers.is_empty());
    assert!(decoded.invalidation_reasons.is_empty());
    assert!(!decoded.context_changed);
    let legacy_keys = [
        "alignment_id",
        "answers",
        "context_changed",
        "invalidation",
        "outcome",
        "reason",
        "recorded_at_micros",
        "topic_version",
    ];
    assert_eq!(keys(&decoded), legacy_keys);
    assert!(!serde_json::to_string(&decoded)
        .unwrap()
        .contains("personal_answers"));

    let with = AlignmentCheckWire {
        personal_answers: vec![
            PersonalKeyQuestionAnswerWire {
                question: Some("Q".into()),
                answer: Some("A".into()),
                marks: vec![PersonalMarkWire {
                    misunderstanding: "M".into(),
                    mark: MisunderstandingMarkWire::Disagree,
                }],
            },
            PersonalKeyQuestionAnswerWire {
                question: None,
                answer: None,
                marks: Vec::new(),
            },
        ],
        ..decoded
    };
    let mut expected = legacy_keys.to_vec();
    expected.push("personal_answers");
    expected.sort_unstable();
    assert_eq!(keys(&with), expected);
    assert_eq!(
        keys(&with.personal_answers[0]),
        ["answer", "marks", "question"]
    );
    assert_eq!(
        keys(&with.personal_answers[0].marks[0]),
        ["mark", "misunderstanding"]
    );
    let text = serde_json::to_string(&with).unwrap();
    assert!(
        text.contains(r#"{"question":null,"answer":null,"marks":[]}"#),
        "a revoked question keeps the member's own answer slot: {text}"
    );
    assert_eq!(
        serde_json::from_str::<AlignmentCheckWire>(&text).unwrap(),
        with
    );
}

#[test]
fn breadth_depth_check_proposals_are_optional_with_exact_keys() {
    use ideapot_wire::{
        BreadthDepthCheckWire, KeyQuestionProposalsWire, ProposalStatusWire,
        ProposedKeyQuestionWire,
    };
    // A 4.8 check without proposals omits the key and decodes back as none.
    let without = breadth_depth_check();
    let text = serde_json::to_string(&without).unwrap();
    assert!(!text.contains("proposals"), "{text}");
    assert_eq!(
        serde_json::from_str::<BreadthDepthCheckWire>(&text)
            .unwrap()
            .proposals,
        None
    );

    let proposals = KeyQuestionProposalsWire {
        status: ProposalStatusWire::Current,
        questions: vec![ProposedKeyQuestionWire {
            proposal: 1,
            question: "Q".into(),
            misunderstandings: vec!["M".into()],
        }],
        adopted_for_topic_version: None,
        replaces_current: false,
    };
    assert_eq!(
        keys(&proposals),
        ["questions", "replaces_current", "status"]
    );
    assert_eq!(
        keys(&proposals.questions[0]),
        ["misunderstandings", "proposal", "question"]
    );
    let adopted = KeyQuestionProposalsWire {
        adopted_for_topic_version: Some(7),
        replaces_current: true,
        ..proposals.clone()
    };
    assert_eq!(
        keys(&adopted),
        [
            "adopted_for_topic_version",
            "questions",
            "replaces_current",
            "status"
        ]
    );
    let revoked = KeyQuestionProposalsWire {
        status: ProposalStatusWire::Revoked,
        questions: Vec::new(),
        adopted_for_topic_version: None,
        replaces_current: false,
    };
    assert_eq!(
        serde_json::to_string(&revoked).unwrap(),
        r#"{"status":"revoked","questions":[],"replaces_current":false}"#
    );
    for proposals in [proposals, adopted, revoked] {
        let with = BreadthDepthCheckWire {
            proposals: Some(proposals),
            ..breadth_depth_check()
        };
        assert_eq!(
            keys(&with),
            [
                "answer",
                "areas",
                "check_id",
                "members_changed",
                "missing_members",
                "proposals",
                "records_used"
            ]
        );
        let text = serde_json::to_string(&with).unwrap();
        assert_eq!(
            serde_json::from_str::<BreadthDepthCheckWire>(&text).unwrap(),
            with
        );
    }
}

#[test]
fn adopt_key_questions_request_round_trips_with_exact_keys() {
    use ideapot_wire::{AdoptKeyQuestionInputWire, AdoptKeyQuestionsWire};
    let request = AdoptKeyQuestionsWire {
        session_id: "s".into(),
        command_id: "c".into(),
        check_id: "k".into(),
        questions: vec![AdoptKeyQuestionInputWire {
            proposal: 2,
            question: "Edited".into(),
        }],
    };
    assert_eq!(
        keys(&request),
        ["check_id", "command_id", "questions", "session_id"]
    );
    assert_eq!(keys(&request.questions[0]), ["proposal", "question"]);
    let text = serde_json::to_string(&request).unwrap();
    assert_eq!(
        text,
        r#"{"session_id":"s","command_id":"c","check_id":"k","questions":[{"proposal":2,"question":"Edited"}]}"#
    );
    assert_eq!(
        serde_json::from_str::<AdoptKeyQuestionsWire>(&text).unwrap(),
        request
    );
}

fn topic_agreement(
    official: Option<ideapot_wire::OfficialStatusWire>,
) -> ideapot_wire::TopicAgreementWire {
    ideapot_wire::TopicAgreementWire {
        schema_version: 1,
        topic_id: Uuid::from_u128(2),
        topic_version: 7,
        read_at_micros: 9,
        viewer_related: true,
        decision: None,
        related_members: Vec::new(),
        consensus: ideapot_wire::ConsensusWire {
            outcome: "NotConsensus".into(),
            block_reason: Some("NoDecision".into()),
            related: 0,
            agree: 0,
            dissent: 0,
            hold: 0,
            not_stated: 0,
        },
        history: Vec::new(),
        context_change: None,
        official,
        premise_candidates: Vec::new(),
        reconsideration: None,
    }
}

#[test]
fn topic_agreement_omits_an_absent_official_status_and_keeps_its_bytes() {
    use ideapot_wire::{OfficialStatusWire, TopicAgreementWire};
    let legacy_keys = [
        "consensus",
        "context_change",
        "decision",
        "history",
        "read_at_micros",
        "related_members",
        "schema_version",
        "topic_id",
        "topic_version",
        "viewer_related",
    ];
    let without = topic_agreement(None);
    assert_eq!(keys(&without), legacy_keys);
    let legacy = r#"{"schema_version":1,"topic_id":"00000000-0000-0000-0000-000000000002","topic_version":7,"read_at_micros":9,"viewer_related":true,"decision":null,"related_members":[],"consensus":{"outcome":"NotConsensus","block_reason":"NoDecision","related":0,"agree":0,"dissent":0,"hold":0,"not_stated":0},"history":[],"context_change":null}"#;
    assert_eq!(serde_json::to_string(&without).unwrap(), legacy);
    assert_eq!(
        serde_json::from_str::<TopicAgreementWire>(legacy).unwrap(),
        without
    );

    let status = OfficialStatusWire {
        official_version: 2,
        wording_version: 3,
        topic_version: 7,
        agreement: None,
    };
    assert_eq!(
        keys(&status),
        ["official_version", "topic_version", "wording_version"]
    );
    let with = topic_agreement(Some(status));
    let mut expected = legacy_keys.to_vec();
    expected.push("official");
    expected.sort_unstable();
    assert_eq!(keys(&with), expected);
    let text = serde_json::to_string(&with).unwrap();
    assert!(
        text.ends_with(
            r#","context_change":null,"official":{"official_version":2,"wording_version":3,"topic_version":7}}"#
        ),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<TopicAgreementWire>(&text).unwrap(),
        with
    );
}

#[test]
fn officialization_request_and_result_round_trip_with_exact_keys() {
    use ideapot_wire::{OfficializationResultWire, OfficializeDecisionWire};
    let request = OfficializeDecisionWire {
        command_id: Uuid::from_u128(1),
        topic_id: Uuid::from_u128(2),
        topic_version: 7,
        wording_version: 3,
    };
    assert_eq!(
        keys(&request),
        ["command_id", "topic_id", "topic_version", "wording_version"]
    );
    let text = serde_json::to_string(&request).unwrap();
    assert_eq!(
        text,
        r#"{"command_id":"00000000-0000-0000-0000-000000000001","topic_id":"00000000-0000-0000-0000-000000000002","topic_version":7,"wording_version":3}"#
    );
    assert_eq!(
        serde_json::from_str::<OfficializeDecisionWire>(&text).unwrap(),
        request
    );
    let result = OfficializationResultWire {
        official_version: 1,
        cursor: "c".into(),
    };
    assert_eq!(keys(&result), ["cursor", "official_version"]);
    let text = serde_json::to_string(&result).unwrap();
    assert_eq!(text, r#"{"official_version":1,"cursor":"c"}"#);
    assert_eq!(
        serde_json::from_str::<OfficializationResultWire>(&text).unwrap(),
        result
    );
}

#[test]
fn officialization_request_rejects_any_unknown_key_such_as_wording() {
    use ideapot_wire::OfficializeDecisionWire;
    let base = r#""command_id":"00000000-0000-0000-0000-000000000001","topic_id":"00000000-0000-0000-0000-000000000002","topic_version":7,"wording_version":3"#;
    let exact = format!("{{{base}}}");
    let parsed = serde_json::from_str::<OfficializeDecisionWire>(&exact).unwrap();
    assert_eq!(serde_json::to_string(&parsed).unwrap(), exact);
    for extra in [
        r#""wording":"Injected official text""#,
        r#""conditions":"Injected conditions""#,
        r#""uncertainty":null"#,
        r#""premises":[]"#,
        r#""reason":"r""#,
    ] {
        let text = format!("{{{base},{extra}}}");
        let error = serde_json::from_str::<OfficializeDecisionWire>(&text)
            .expect_err("an officialization request carries no wording or other keys");
        assert!(error.to_string().contains("unknown field"), "{error}");
        let leading = format!("{{{extra},{base}}}");
        assert!(serde_json::from_str::<OfficializeDecisionWire>(&leading).is_err());
    }
}

fn official_record(official_version: u64) -> ideapot_wire::OfficialRecordWire {
    ideapot_wire::OfficialRecordWire {
        official_version,
        wording_version: official_version,
        topic_version: 7,
        wording: "W".into(),
        conditions: Some("C".into()),
        uncertainty: None,
        agreed_by: vec!["a former member".into(), "junho".into()],
        officialized_by: "junho".into(),
        officialized_at_micros: 8,
        premises: Vec::new(),
        closed_reconsideration: None,
    }
}

#[test]
fn official_content_always_carries_current_and_past_with_exact_keys() {
    use ideapot_wire::OfficialContentWire;
    let content_keys = [
        "current",
        "current_wording_version",
        "past",
        "read_at_micros",
        "schema_version",
        "topic_version",
    ];
    let empty = OfficialContentWire {
        schema_version: 1,
        topic_version: 7,
        read_at_micros: 9,
        current_wording_version: None,
        current: None,
        past: Vec::new(),
        agreement: None,
        reconsiderations: Vec::new(),
        latest_client_relay: None,
        latest_client_review: None,
    };
    assert_eq!(keys(&empty), content_keys);
    let text = serde_json::to_string(&empty).unwrap();
    assert_eq!(
        text,
        r#"{"schema_version":1,"topic_version":7,"read_at_micros":9,"current_wording_version":null,"current":null,"past":[]}"#
    );
    assert_eq!(
        serde_json::from_str::<OfficialContentWire>(&text).unwrap(),
        empty
    );

    let full = OfficialContentWire {
        schema_version: 1,
        topic_version: 8,
        read_at_micros: 9,
        current_wording_version: Some(2),
        current: Some(official_record(2)),
        past: vec![official_record(1)],
        agreement: None,
        reconsiderations: Vec::new(),
        latest_client_relay: None,
        latest_client_review: None,
    };
    assert_eq!(keys(&full), content_keys);
    assert_eq!(
        keys(&official_record(1)),
        [
            "agreed_by",
            "conditions",
            "official_version",
            "officialized_at_micros",
            "officialized_by",
            "topic_version",
            "uncertainty",
            "wording",
            "wording_version",
        ]
    );
    let text = serde_json::to_string(&full).unwrap();
    assert!(text.contains(r#""uncertainty":null"#), "{text}");
    assert_eq!(
        serde_json::from_str::<OfficialContentWire>(&text).unwrap(),
        full
    );
}

fn decision_wording() -> ideapot_wire::DecisionWordingWire {
    ideapot_wire::DecisionWordingWire {
        wording_version: 2,
        topic_version: 7,
        wording: "W".into(),
        conditions: None,
        uncertainty: None,
        recorded_by: "junho".into(),
        recorded_at_micros: 8,
        revision_reason: Some("R".into()),
        earlier_versions: vec![ideapot_wire::EarlierDecisionWordingWire {
            wording_version: 1,
            topic_version: 6,
            wording: "V".into(),
            conditions: None,
            uncertainty: None,
            recorded_by: "junho".into(),
            recorded_at_micros: 7,
            revision_reason: None,
            premises: Vec::new(),
        }],
        premises: Vec::new(),
        premise_review: None,
        premise_chain_truncated: false,
    }
}

#[test]
fn premise_free_agreement_requests_keep_their_bytes_and_premises_round_trip() {
    use ideapot_wire::AgreementActionWire;
    let propose = AgreementActionWire::ProposeDecision {
        topic_version: 3,
        wording: "W".into(),
        conditions: String::new(),
        uncertainty: String::new(),
        premises: Vec::new(),
    };
    let legacy =
        r#"{"ProposeDecision":{"topic_version":3,"wording":"W","conditions":"","uncertainty":""}}"#;
    assert_eq!(serde_json::to_string(&propose).unwrap(), legacy);
    assert_eq!(
        serde_json::from_str::<AgreementActionWire>(legacy).unwrap(),
        propose
    );
    let revise = AgreementActionWire::ReviseDecision {
        topic_version: 3,
        wording_version: 1,
        wording: "W".into(),
        conditions: String::new(),
        uncertainty: String::new(),
        reason: "R".into(),
        premises: Vec::new(),
    };
    let legacy = r#"{"ReviseDecision":{"topic_version":3,"wording_version":1,"wording":"W","conditions":"","uncertainty":"","reason":"R"}}"#;
    assert_eq!(serde_json::to_string(&revise).unwrap(), legacy);
    assert_eq!(
        serde_json::from_str::<AgreementActionWire>(legacy).unwrap(),
        revise
    );

    let linked = AgreementActionWire::ReviseDecision {
        topic_version: 3,
        wording_version: 1,
        wording: "W".into(),
        conditions: String::new(),
        uncertainty: String::new(),
        reason: "R".into(),
        premises: vec![Uuid::from_u128(5), Uuid::from_u128(4)],
    };
    let text = serde_json::to_string(&linked).unwrap();
    assert!(
        text.ends_with(r#","reason":"R","premises":["00000000-0000-0000-0000-000000000005","00000000-0000-0000-0000-000000000004"]}}"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<AgreementActionWire>(&text).unwrap(),
        linked
    );
}

#[test]
fn premise_dtos_are_absent_without_premises_and_round_trip_with_exact_keys() {
    use ideapot_wire::{
        DecisionPremiseWire, DecisionWordingWire, OfficialRecordWire, PremiseCandidateWire,
        PremiseChangeWire, PremiseReviewWire, TopicAgreementWire,
    };
    let legacy_wording_keys = [
        "conditions",
        "earlier_versions",
        "recorded_at_micros",
        "recorded_by",
        "revision_reason",
        "topic_version",
        "uncertainty",
        "wording",
        "wording_version",
    ];
    let without = decision_wording();
    assert_eq!(keys(&without), legacy_wording_keys);
    assert_eq!(
        keys(&without.earlier_versions[0]),
        [
            "conditions",
            "recorded_at_micros",
            "recorded_by",
            "revision_reason",
            "topic_version",
            "uncertainty",
            "wording",
            "wording_version",
        ]
    );
    let text = serde_json::to_string(&without).unwrap();
    assert!(!text.contains("premise"), "{text}");
    assert_eq!(
        serde_json::from_str::<DecisionWordingWire>(&text).unwrap(),
        without
    );
    assert_eq!(keys(&topic_agreement(None)).len(), 10);
    assert_eq!(keys(&official_record(1)).len(), 9);

    let premise = DecisionPremiseWire {
        claim_id: Uuid::from_u128(5),
        claim: "P".into(),
        state: "Conditional assumption".into(),
        condition: None,
    };
    assert_eq!(keys(&premise), ["claim", "claim_id", "condition", "state"]);
    let change = PremiseChangeWire {
        topic_version: 9,
        premise_claim_id: Uuid::from_u128(5),
        text: "T".into(),
        path: vec!["P".into(), "Q".into()],
    };
    assert_eq!(
        keys(&change),
        ["path", "premise_claim_id", "text", "topic_version"]
    );
    let review = PremiseReviewWire {
        review_needed: true,
        changes: vec![change],
    };
    assert_eq!(keys(&review), ["changes", "review_needed"]);
    let candidate = PremiseCandidateWire {
        claim_id: Uuid::from_u128(5),
        claim: "P".into(),
        state: "Uncertainty".into(),
    };
    assert_eq!(keys(&candidate), ["claim", "claim_id", "state"]);

    let mut with = decision_wording();
    with.premises = vec![premise.clone()];
    with.premise_review = Some(review);
    with.premise_chain_truncated = true;
    with.earlier_versions[0].premises = vec![premise.clone()];
    let mut expected = legacy_wording_keys.to_vec();
    expected.extend(["premise_chain_truncated", "premise_review", "premises"]);
    expected.sort_unstable();
    assert_eq!(keys(&with), expected);
    assert!(keys(&with.earlier_versions[0]).contains(&"premises".to_string()));
    let text = serde_json::to_string(&with).unwrap();
    assert_eq!(
        serde_json::from_str::<DecisionWordingWire>(&text).unwrap(),
        with
    );

    let mut agreement = topic_agreement(None);
    agreement.decision = Some(with);
    agreement.premise_candidates = vec![candidate];
    assert!(keys(&agreement).contains(&"premise_candidates".to_string()));
    let text = serde_json::to_string(&agreement).unwrap();
    assert_eq!(
        serde_json::from_str::<TopicAgreementWire>(&text).unwrap(),
        agreement
    );

    let mut record = official_record(2);
    record.premises = vec![premise];
    let mut record_keys = keys(&official_record(2));
    record_keys.push("premises".to_string());
    record_keys.sort_unstable();
    assert_eq!(keys(&record), record_keys);
    // The premise changes after a record now read as reconsideration causes.
    let text = serde_json::to_string(&record).unwrap();
    assert!(!text.contains("premise_changes"), "{text}");
    assert_eq!(
        serde_json::from_str::<OfficialRecordWire>(&text).unwrap(),
        record
    );
}

#[test]
fn decision_change_target_keeps_the_external_tag_shape() {
    use ideapot_wire::workbench::{ChangeCauseWire, ChangeTargetWire};
    let cause = ChangeCauseWire {
        kind: "PremiseChanged".into(),
        target: ChangeTargetWire::Decision {
            id: Uuid::from_u128(3),
        },
        event_id: Uuid::from_u128(4),
    };
    let text = serde_json::to_string(&cause).unwrap();
    assert_eq!(
        text,
        r#"{"kind":"PremiseChanged","target":{"Decision":{"id":"00000000-0000-0000-0000-000000000003"}},"event_id":"00000000-0000-0000-0000-000000000004"}"#
    );
    assert_eq!(
        serde_json::from_str::<ChangeCauseWire>(&text).unwrap(),
        cause
    );
}

#[test]
fn scope_objection_change_target_keeps_the_external_tag_shape() {
    use ideapot_wire::workbench::{ChangeCauseWire, ChangeTargetWire};
    let cause = ChangeCauseWire {
        kind: "ParticipationScopeAccepted".into(),
        target: ChangeTargetWire::ScopeObjection {
            id: Uuid::from_u128(3),
        },
        event_id: Uuid::from_u128(4),
    };
    let text = serde_json::to_string(&cause).unwrap();
    assert_eq!(
        text,
        r#"{"kind":"ParticipationScopeAccepted","target":{"ScopeObjection":{"id":"00000000-0000-0000-0000-000000000003"}},"event_id":"00000000-0000-0000-0000-000000000004"}"#
    );
    assert_eq!(
        serde_json::from_str::<ChangeCauseWire>(&text).unwrap(),
        cause
    );
}

#[test]
fn client_statement_change_target_keeps_the_external_tag_shape() {
    use ideapot_wire::workbench::{ChangeCauseWire, ChangeTargetWire};
    let cause = ChangeCauseWire {
        kind: "ClientStatementRecorded".into(),
        target: ChangeTargetWire::ClientStatement {
            id: Uuid::from_u128(3),
        },
        event_id: Uuid::from_u128(4),
    };
    let text = serde_json::to_string(&cause).unwrap();
    assert_eq!(
        text,
        r#"{"kind":"ClientStatementRecorded","target":{"ClientStatement":{"id":"00000000-0000-0000-0000-000000000003"}},"event_id":"00000000-0000-0000-0000-000000000004"}"#
    );
    assert_eq!(
        serde_json::from_str::<ChangeCauseWire>(&text).unwrap(),
        cause
    );
}

fn judge_statement(
    judgment: ideapot_wire::ExecutionJudgmentWire,
) -> ideapot_wire::JudgeStatementWire {
    ideapot_wire::JudgeStatementWire {
        judge: "tracer_owner".into(),
        judgment,
        reason: "Vendor contract unsigned".into(),
        conditions: None,
        review_condition: "When the contract is signed".into(),
        topic_version: 7,
        stated_at_micros: 9,
    }
}

fn execution_record() -> ideapot_wire::ExecutionWire {
    use ideapot_wire::{
        ExecutionJudgmentWire, ExecutionProgressWire, ExecutionStateWire, ExecutionWire,
        HeldJudgmentWire, PendingReasonWire, RequiredJudgeWire, ReversibilityWire, RoundStatusWire,
    };
    ExecutionWire {
        number: 1,
        version: 4,
        name: "Pilot rollout".into(),
        description: "Roll out to one team".into(),
        assignee: "tracer_observer".into(),
        registered_by: "a former member".into(),
        registered_at_micros: 3,
        official_version: 1,
        reversibility: ReversibilityWire::Unclassified,
        treated_as_irreversible: true,
        state: ExecutionStateWire::Stopped,
        completed: false,
        progress: vec![ExecutionProgressWire {
            note: "First team onboarded".into(),
            recorded_by: "tracer_observer".into(),
            recorded_at_micros: 4,
            completes: false,
        }],
        round: 2,
        round_status: RoundStatusWire::Pending,
        pending_reason: Some(PendingReasonWire::Missing),
        judges: vec![
            RequiredJudgeWire {
                handle: "tracer_owner".into(),
                owner: true,
                related: true,
                statement: Some(judge_statement(ExecutionJudgmentWire::Resume)),
            },
            RequiredJudgeWire {
                handle: "tracer_observer".into(),
                owner: false,
                related: true,
                statement: None,
            },
        ],
        held: vec![HeldJudgmentWire {
            round: 1,
            judgment: ExecutionJudgmentWire::Stop,
            topic_version: 7,
            held_at_micros: 8,
            statements: vec![judge_statement(ExecutionJudgmentWire::Stop)],
        }],
        viewer_may_record_progress: true,
        allowed_judgments: vec![ExecutionJudgmentWire::Stop, ExecutionJudgmentWire::Resume],
        judgment_request: None,
    }
}

#[test]
fn execution_requests_and_result_round_trip_with_exact_keys() {
    use ideapot_wire::{
        ExecutionJudgmentWire, ExecutionResultWire, RecordExecutionProgressWire,
        RegisterExecutionWire, ReversibilityWire, StateExecutionJudgmentWire,
    };
    let register = RegisterExecutionWire {
        command_id: Uuid::from_u128(1),
        topic_id: Uuid::from_u128(2),
        official_version: 1,
        name: "Pilot rollout".into(),
        description: "Roll out to one team".into(),
        assignee: "tracer_owner".into(),
        reversibility: ReversibilityWire::Reversible,
    };
    assert_eq!(
        keys(&register),
        [
            "assignee",
            "command_id",
            "description",
            "name",
            "official_version",
            "reversibility",
            "topic_id"
        ]
    );
    let text = serde_json::to_string(&register).unwrap();
    assert!(text.contains(r#""reversibility":"reversible""#), "{text}");
    assert_eq!(
        serde_json::from_str::<RegisterExecutionWire>(&text).unwrap(),
        register
    );

    let progress = RecordExecutionProgressWire {
        command_id: Uuid::from_u128(1),
        topic_id: Uuid::from_u128(2),
        number: 1,
        version: 2,
        note: "First team onboarded".into(),
        completes: false,
    };
    assert_eq!(
        keys(&progress),
        [
            "command_id",
            "completes",
            "note",
            "number",
            "topic_id",
            "version"
        ]
    );
    let text = serde_json::to_string(&progress).unwrap();
    assert_eq!(
        serde_json::from_str::<RecordExecutionProgressWire>(&text).unwrap(),
        progress
    );

    let judgment = StateExecutionJudgmentWire {
        command_id: Uuid::from_u128(1),
        topic_id: Uuid::from_u128(2),
        number: 1,
        version: 2,
        judgment: ExecutionJudgmentWire::Stop,
        reason: "Vendor contract unsigned".into(),
        conditions: None,
        review_condition: "When the contract is signed".into(),
    };
    assert_eq!(
        keys(&judgment),
        [
            "command_id",
            "conditions",
            "judgment",
            "number",
            "reason",
            "review_condition",
            "topic_id",
            "version"
        ]
    );
    let text = serde_json::to_string(&judgment).unwrap();
    assert!(text.contains(r#""conditions":null"#), "{text}");
    assert!(text.contains(r#""judgment":"stop""#), "{text}");
    assert_eq!(
        serde_json::from_str::<StateExecutionJudgmentWire>(&text).unwrap(),
        judgment
    );

    for held in [None, Some(ExecutionJudgmentWire::Stop)] {
        let result = ExecutionResultWire {
            number: 1,
            version: 3,
            held,
            cursor: "c".into(),
        };
        assert_eq!(keys(&result), ["cursor", "held", "number", "version"]);
        let text = serde_json::to_string(&result).unwrap();
        assert_eq!(
            serde_json::from_str::<ExecutionResultWire>(&text).unwrap(),
            result
        );
    }
    let none = ExecutionResultWire {
        number: 1,
        version: 3,
        held: None,
        cursor: "c".into(),
    };
    assert_eq!(
        serde_json::to_string(&none).unwrap(),
        r#"{"number":1,"version":3,"held":null,"cursor":"c"}"#
    );
}

#[test]
fn executions_read_keeps_fixed_key_sets_without_identifiers() {
    use ideapot_wire::ExecutionsWire;
    let empty = ExecutionsWire {
        schema_version: 1,
        topic_version: 7,
        read_at_micros: 9,
        current_official_version: None,
        viewer_may_register: false,
        assignable: vec![],
        executions: vec![],
    };
    let read_keys = [
        "assignable",
        "current_official_version",
        "executions",
        "read_at_micros",
        "schema_version",
        "topic_version",
        "viewer_may_register",
    ];
    assert_eq!(keys(&empty), read_keys);
    assert_eq!(
        serde_json::to_string(&empty).unwrap(),
        r#"{"schema_version":1,"topic_version":7,"read_at_micros":9,"current_official_version":null,"viewer_may_register":false,"assignable":[],"executions":[]}"#
    );

    let record = execution_record();
    let full = ExecutionsWire {
        current_official_version: Some(2),
        viewer_may_register: true,
        assignable: vec!["tracer_observer".into(), "tracer_owner".into()],
        executions: vec![record.clone()],
        ..empty
    };
    assert_eq!(keys(&full), read_keys);
    assert_eq!(
        keys(&record),
        [
            "allowed_judgments",
            "assignee",
            "completed",
            "description",
            "held",
            "judges",
            "name",
            "number",
            "official_version",
            "pending_reason",
            "progress",
            "registered_at_micros",
            "registered_by",
            "reversibility",
            "round",
            "round_status",
            "state",
            "treated_as_irreversible",
            "version",
            "viewer_may_record_progress"
        ]
    );
    assert_eq!(
        keys(&record.progress[0]),
        ["completes", "note", "recorded_at_micros", "recorded_by"]
    );
    assert_eq!(
        keys(&record.judges[1]),
        ["handle", "owner", "related", "statement"]
    );
    assert_eq!(
        keys(&record.held[0]),
        [
            "held_at_micros",
            "judgment",
            "round",
            "statements",
            "topic_version"
        ]
    );
    assert_eq!(
        keys(&record.held[0].statements[0]),
        [
            "conditions",
            "judge",
            "judgment",
            "reason",
            "review_condition",
            "stated_at_micros",
            "topic_version"
        ]
    );
    let text = serde_json::to_string(&full).unwrap();
    assert!(text.contains(r#""statement":null"#), "{text}");
    assert!(text.contains(r#""conditions":null"#), "{text}");
    // No member, execution, event or content identifier is on the read.
    assert!(
        !text.contains("00000000-0000-"),
        "the read must carry no UUID: {text}"
    );
    assert_eq!(serde_json::from_str::<ExecutionsWire>(&text).unwrap(), full);
}

#[test]
fn execution_judgment_request_is_omitted_when_absent_and_keeps_fixed_keys() {
    use ideapot_wire::{
        ExecutionJudgmentRequestWire, ExecutionJudgmentWire, ExecutionStateWire, ExecutionWire,
        JudgmentRequestEffectWire,
    };
    // Without a request the record keeps its earlier bytes: no key, not `null`.
    let plain = execution_record();
    let plain_text = serde_json::to_string(&plain).unwrap();
    assert!(!plain_text.contains("judgment_request"), "{plain_text}");
    // An earlier read without the key still decodes.
    assert_eq!(
        serde_json::from_str::<ExecutionWire>(&plain_text).unwrap(),
        plain
    );

    let request = ExecutionJudgmentRequestWire {
        reconsideration: 1,
        official_version: 1,
        effect: JudgmentRequestEffectWire::Halted,
        topic_version: 8,
        requested_at_micros: 12,
        reconsideration_open: true,
    };
    assert_eq!(
        keys(&request),
        [
            "effect",
            "official_version",
            "reconsideration",
            "reconsideration_open",
            "requested_at_micros",
            "topic_version"
        ]
    );
    assert_eq!(
        serde_json::to_string(&request).unwrap(),
        r#"{"reconsideration":1,"official_version":1,"effect":"halted","topic_version":8,"requested_at_micros":12,"reconsideration_open":true}"#
    );
    let halted = ExecutionWire {
        state: ExecutionStateWire::Halted,
        allowed_judgments: vec![ExecutionJudgmentWire::Stop, ExecutionJudgmentWire::Resume],
        judgment_request: Some(request),
        ..execution_record()
    };
    let mut expected = keys(&plain);
    expected.push("judgment_request".into());
    expected.sort();
    assert_eq!(keys(&halted), expected);
    let text = serde_json::to_string(&halted).unwrap();
    assert!(text.contains(r#""state":"halted""#), "{text}");
    assert!(
        text.ends_with(
            r#","judgment_request":{"reconsideration":1,"official_version":1,"effect":"halted","topic_version":8,"requested_at_micros":12,"reconsideration_open":true}}"#
        ),
        "{text}"
    );
    assert!(
        !text.contains("00000000-0000-"),
        "the request must carry no UUID: {text}"
    );
    assert_eq!(
        serde_json::from_str::<ExecutionWire>(&text).unwrap(),
        halted
    );

    let needed = ExecutionJudgmentRequestWire {
        effect: JudgmentRequestEffectWire::JudgmentNeeded,
        reconsideration_open: false,
        ..request
    };
    assert_eq!(keys(&needed), keys(&request));
    assert_eq!(
        serde_json::to_string(&needed).unwrap(),
        r#"{"reconsideration":1,"official_version":1,"effect":"judgment_needed","topic_version":8,"requested_at_micros":12,"reconsideration_open":false}"#
    );
}

#[test]
fn execution_enums_are_snake_case() {
    use ideapot_wire::{
        ExecutionJudgmentWire, ExecutionStateWire, JudgmentRequestEffectWire, PendingReasonWire,
        ReversibilityWire, RoundStatusWire,
    };
    fn name<T: serde::Serialize>(value: T) -> String {
        serde_json::to_string(&value).unwrap()
    }
    for (value, text) in [
        (ReversibilityWire::Reversible, r#""reversible""#),
        (ReversibilityWire::Irreversible, r#""irreversible""#),
        (ReversibilityWire::Unclassified, r#""unclassified""#),
    ] {
        assert_eq!(name(value), text);
        assert_eq!(
            serde_json::from_str::<ReversibilityWire>(text).unwrap(),
            value
        );
    }
    for (value, text) in [
        (ExecutionJudgmentWire::Maintain, r#""maintain""#),
        (ExecutionJudgmentWire::Restrict, r#""restrict""#),
        (ExecutionJudgmentWire::Stop, r#""stop""#),
        (ExecutionJudgmentWire::Resume, r#""resume""#),
    ] {
        assert_eq!(name(value), text);
        assert_eq!(
            serde_json::from_str::<ExecutionJudgmentWire>(text).unwrap(),
            value
        );
    }
    assert!(serde_json::from_str::<ExecutionJudgmentWire>(r#""Stop""#).is_err());
    for (value, text) in [
        (ExecutionStateWire::NotJudged, r#""not_judged""#),
        (ExecutionStateWire::Maintained, r#""maintained""#),
        (ExecutionStateWire::Restricted, r#""restricted""#),
        (ExecutionStateWire::Stopped, r#""stopped""#),
        (ExecutionStateWire::Resumed, r#""resumed""#),
        (ExecutionStateWire::Halted, r#""halted""#),
    ] {
        assert_eq!(name(value), text);
        assert_eq!(
            serde_json::from_str::<ExecutionStateWire>(text).unwrap(),
            value
        );
    }
    for (value, text) in [
        (RoundStatusWire::NotStated, r#""not_stated""#),
        (RoundStatusWire::Pending, r#""pending""#),
    ] {
        assert_eq!(name(value), text);
        assert_eq!(
            serde_json::from_str::<RoundStatusWire>(text).unwrap(),
            value
        );
    }
    for (value, text) in [
        (PendingReasonWire::OwnerNotMember, r#""owner_not_member""#),
        (PendingReasonWire::TooFewJudges, r#""too_few_judges""#),
        (PendingReasonWire::Differ, r#""differ""#),
        (PendingReasonWire::Missing, r#""missing""#),
        (PendingReasonWire::JudgesChanged, r#""judges_changed""#),
    ] {
        assert_eq!(name(value), text);
        assert_eq!(
            serde_json::from_str::<PendingReasonWire>(text).unwrap(),
            value
        );
    }
    for (value, text) in [
        (JudgmentRequestEffectWire::Halted, r#""halted""#),
        (
            JudgmentRequestEffectWire::JudgmentNeeded,
            r#""judgment_needed""#,
        ),
    ] {
        assert_eq!(name(value), text);
        assert_eq!(
            serde_json::from_str::<JudgmentRequestEffectWire>(text).unwrap(),
            value
        );
    }
}

#[test]
fn attention_link_keeps_its_bytes_on_the_topic_screen() {
    use ideapot_wire::{AttentionLinkWire, AttentionScreenWire};
    assert_eq!(AttentionScreenWire::default(), AttentionScreenWire::Topic);
    assert!(AttentionScreenWire::Topic.is_topic());
    assert!(!AttentionScreenWire::Impact.is_topic());
    for (screen, text) in [
        (AttentionScreenWire::Artifacts, "\"artifacts\""),
        (AttentionScreenWire::Handoff, "\"handoff\""),
    ] {
        assert!(!screen.is_topic());
        assert_eq!(serde_json::to_string(&screen).unwrap(), text);
        assert_eq!(
            serde_json::from_str::<AttentionScreenWire>(text).unwrap(),
            screen
        );
    }

    // A link written before S-09 parses as a topic link and re-serializes to
    // exactly the same bytes.
    let legacy = r#"{"label":"Open decision and consensus","anchor":"decision"}"#;
    let topic = serde_json::from_str::<AttentionLinkWire>(legacy).unwrap();
    assert_eq!(
        topic,
        AttentionLinkWire {
            label: "Open decision and consensus".into(),
            anchor: "decision".into(),
            screen: AttentionScreenWire::Topic,
        }
    );
    assert_eq!(serde_json::to_string(&topic).unwrap(), legacy);
    assert_eq!(keys(&topic), ["anchor", "label"]);

    let impact = AttentionLinkWire {
        label: "Review the impact (S-09)".into(),
        anchor: "impact-change-v3".into(),
        screen: AttentionScreenWire::Impact,
    };
    let text = serde_json::to_string(&impact).unwrap();
    assert_eq!(
        text,
        r#"{"label":"Review the impact (S-09)","anchor":"impact-change-v3","screen":"impact"}"#
    );
    assert_eq!(keys(&impact), ["anchor", "label", "screen"]);
    assert_eq!(
        serde_json::from_str::<AttentionLinkWire>(&text).unwrap(),
        impact
    );
    // An explicit topic screen is accepted and still serializes without it.
    let explicit =
        r#"{"label":"Open decision and consensus","anchor":"decision","screen":"topic"}"#;
    let parsed = serde_json::from_str::<AttentionLinkWire>(explicit).unwrap();
    assert_eq!(parsed, topic);
    assert_eq!(serde_json::to_string(&parsed).unwrap(), legacy);
    for unknown in [r#""Impact""#, r#""official""#] {
        let text = format!(r#"{{"label":"L","anchor":"a","screen":{unknown}}}"#);
        assert!(serde_json::from_str::<AttentionLinkWire>(&text).is_err());
    }
}

fn impact_agreement(
    outcome: ideapot_wire::ImpactAgreementOutcomeWire,
) -> ideapot_wire::ImpactAgreementWire {
    ideapot_wire::ImpactAgreementWire {
        wording_version: 1,
        topic_version: 4,
        outcome,
        related: 2,
        agree: 2,
        agreed_by: vec!["tracer_observer".into(), "tracer_owner".into()],
    }
}

/// A row whose optional fields are all absent and whose lists are all empty.
fn sparse_impact_change() -> ideapot_wire::ImpactChangeWire {
    use ideapot_wire::{ImpactCauseKindWire, ImpactChangeWire};
    ImpactChangeWire {
        topic_version: 6,
        topic_versions: vec![6],
        recorded_at_micros: 11,
        kinds: vec![ImpactCauseKindWire::Unverified],
        causes: vec!["The topic context changed at Topic v6.".into()],
        reason: None,
        changed_by: None,
        material_id: None,
        claims: vec![],
        objections: vec![],
        my_understanding: None,
        decision: None,
        official: None,
        executions: vec![],
        artifacts: vec![],
        people: vec![],
        scope_objection: None,
        client_statement: None,
        client_review: None,
        concept_correction: None,
        generated_drafts: vec![],
    }
}

const IMPACT_CLAIM: Uuid = Uuid::from_u128(0xc1);
const IMPACT_MATERIAL: Uuid = Uuid::from_u128(0xa1);

/// A row with every section present.
fn full_impact_change() -> ideapot_wire::ImpactChangeWire {
    use ideapot_wire::{
        ExecutionJudgmentWire, ExecutionStateWire, ImpactAgreementOutcomeWire, ImpactArtifactWire,
        ImpactCauseKindWire, ImpactChangeWire, ImpactClaimReviewWire, ImpactClaimRoleWire,
        ImpactClaimWire, ImpactDecisionWire, ImpactExecutionWire, ImpactObjectionStatusWire,
        ImpactObjectionWire, ImpactOfficialWire, ImpactPersonWire, ImpactResolutionWire,
        ImpactUnderstandingWire, ReversibilityWire, RoundStatusWire,
    };
    ImpactChangeWire {
        topic_version: 5,
        topic_versions: vec![5, 6],
        recorded_at_micros: 10,
        kinds: vec![
            ImpactCauseKindWire::MaterialRevised,
            ImpactCauseKindWire::PremiseChanged,
        ],
        causes: vec![
            "“Pilot log” changed from v1 to v2.".into(),
            "Premise changed — review needed: …".into(),
        ],
        reason: Some("Second team dropped".into()),
        changed_by: Some("tracer_owner".into()),
        material_id: Some(IMPACT_MATERIAL),
        claims: vec![ImpactClaimWire {
            claim_id: IMPACT_CLAIM,
            claim: "Pilot covers two teams".into(),
            state: "Verified fact".into(),
            previous_state: Some("Conditional assumption".into()),
            role: ImpactClaimRoleWire::CitesSource,
            review: ImpactClaimReviewWire::ReviewNeeded,
        }],
        objections: vec![ImpactObjectionWire {
            claim_id: IMPACT_CLAIM,
            claim: "Pilot covers two teams".into(),
            raised_by: "a former member".into(),
            reason: "Only one team signed up".into(),
            status: ImpactObjectionStatusWire::Accepted,
            resolution: Some(ImpactResolutionWire {
                status: ImpactObjectionStatusWire::Accepted,
                resolved_by: "tracer_owner".into(),
                reason: Some("Audit found it".into()),
            }),
            made_this_change: true,
        }],
        my_understanding: Some(ImpactUnderstandingWire {
            checked_at_topic_version: 4,
            checked_again_at_topic_version: Some(6),
        }),
        decision: Some(ImpactDecisionWire {
            wording_version: 1,
            determined: true,
            premise_changes: vec!["Premise changed — review needed: …".into()],
            chain: vec![
                "Most decisions are written down".into(),
                "Teams keep notes".into(),
            ],
            before: impact_agreement(ImpactAgreementOutcomeWire::Agreement),
        }),
        official: Some(ImpactOfficialWire {
            official_version: 1,
            wording_version: 1,
            topic_version: 3,
            current: false,
            replaced_by: Some(2),
            determined: true,
            reconsideration: None,
        }),
        executions: vec![ImpactExecutionWire {
            number: 1,
            name: "Pilot rollout".into(),
            assignee: "tracer_observer".into(),
            state: ExecutionStateWire::NotJudged,
            reversibility: ReversibilityWire::Unclassified,
            treated_as_irreversible: true,
            round_status: RoundStatusWire::Pending,
            held: Some(ExecutionJudgmentWire::Maintain),
            completed: false,
            judgment_request: None,
        }],
        artifacts: vec![ImpactArtifactWire {
            number: 1,
            artifact_version: 1,
        }],
        people: vec![ImpactPersonWire {
            handle: "tracer_observer".into(),
            owner: false,
            related: true,
            assignee_of: vec![1],
        }],
        scope_objection: None,
        client_statement: None,
        client_review: None,
        concept_correction: None,
        generated_drafts: vec![],
    }
}

const IMPACT_CHANGE_KEYS: [&str; 16] = [
    "artifacts",
    "causes",
    "changed_by",
    "claims",
    "decision",
    "executions",
    "kinds",
    "material_id",
    "my_understanding",
    "objections",
    "official",
    "people",
    "reason",
    "recorded_at_micros",
    "topic_version",
    "topic_versions",
];

#[test]
fn impact_review_without_changes_keeps_its_exact_bytes() {
    use ideapot_wire::ImpactReviewWire;
    let empty = ImpactReviewWire {
        schema_version: 1,
        topic_version: 7,
        read_at_micros: 9,
        current: None,
        changes: vec![],
        reconsiderations: vec![],
        scope: empty_scope(),
        generated_drafts_unavailable: false,
    };
    let text = serde_json::to_string(&empty).unwrap();
    assert_eq!(
        text,
        r#"{"schema_version":1,"topic_version":7,"read_at_micros":9,"current":null,"changes":[],"scope":{"related":[],"viewer_may_raise":false,"viewer_open_objection":null,"objections":[]}}"#
    );
    assert_eq!(
        keys(&empty),
        [
            "changes",
            "current",
            "read_at_micros",
            "schema_version",
            "scope",
            "topic_version"
        ]
    );
    assert_eq!(
        serde_json::from_str::<ImpactReviewWire>(&text).unwrap(),
        empty
    );
}

#[test]
fn impact_review_rows_keep_fixed_key_sets_with_null_optional_fields() {
    use ideapot_wire::{
        ImpactAgreementOutcomeWire, ImpactChangeWire, ImpactCurrentWire, ImpactOfficialRecordWire,
        ImpactReviewWire,
    };
    let sparse = sparse_impact_change();
    let full = full_impact_change();
    // Absent sections serialize as `null` / `[]`: both rows have one key set.
    assert_eq!(keys(&sparse), IMPACT_CHANGE_KEYS);
    assert_eq!(keys(&full), IMPACT_CHANGE_KEYS);
    let sparse_text = serde_json::to_string(&sparse).unwrap();
    for null in [
        r#""reason":null"#,
        r#""changed_by":null"#,
        r#""material_id":null"#,
        r#""my_understanding":null"#,
        r#""decision":null"#,
        r#""official":null"#,
    ] {
        assert!(sparse_text.contains(null), "{null} missing: {sparse_text}");
    }
    assert_eq!(
        sparse_text,
        r#"{"topic_version":6,"topic_versions":[6],"recorded_at_micros":11,"kinds":["unverified"],"causes":["The topic context changed at Topic v6."],"reason":null,"changed_by":null,"material_id":null,"claims":[],"objections":[],"my_understanding":null,"decision":null,"official":null,"executions":[],"artifacts":[],"people":[]}"#
    );

    assert_eq!(
        keys(&full.claims[0]),
        [
            "claim",
            "claim_id",
            "previous_state",
            "review",
            "role",
            "state"
        ]
    );
    let mut claim = full.claims[0].clone();
    claim.previous_state = None;
    assert_eq!(keys(&claim), keys(&full.claims[0]));
    assert!(serde_json::to_string(&claim)
        .unwrap()
        .contains(r#""previous_state":null"#));

    assert_eq!(
        keys(&full.objections[0]),
        [
            "claim",
            "claim_id",
            "made_this_change",
            "raised_by",
            "reason",
            "resolution",
            "status"
        ]
    );
    let resolution = full.objections[0].resolution.clone().unwrap();
    assert_eq!(keys(&resolution), ["reason", "resolved_by", "status"]);
    let mut objection = full.objections[0].clone();
    objection.resolution = None;
    assert_eq!(keys(&objection), keys(&full.objections[0]));
    let mut unreasoned = resolution;
    unreasoned.reason = None;
    assert_eq!(
        serde_json::to_string(&unreasoned).unwrap(),
        r#"{"status":"accepted","resolved_by":"tracer_owner","reason":null}"#
    );

    let understanding = full.my_understanding.unwrap();
    assert_eq!(
        keys(&understanding),
        ["checked_again_at_topic_version", "checked_at_topic_version"]
    );
    let mut unchecked = understanding;
    unchecked.checked_again_at_topic_version = None;
    assert_eq!(
        serde_json::to_string(&unchecked).unwrap(),
        r#"{"checked_at_topic_version":4,"checked_again_at_topic_version":null}"#
    );

    let decision = full.decision.clone().unwrap();
    assert_eq!(
        keys(&decision),
        [
            "before",
            "chain",
            "determined",
            "premise_changes",
            "wording_version"
        ]
    );
    assert_eq!(
        keys(&decision.before),
        [
            "agree",
            "agreed_by",
            "outcome",
            "related",
            "topic_version",
            "wording_version"
        ]
    );
    assert_eq!(
        serde_json::to_string(&decision.before).unwrap(),
        r#"{"wording_version":1,"topic_version":4,"outcome":"agreement","related":2,"agree":2,"agreed_by":["tracer_observer","tracer_owner"]}"#
    );

    let official = full.official.unwrap();
    assert_eq!(
        keys(&official),
        [
            "current",
            "determined",
            "official_version",
            "replaced_by",
            "topic_version",
            "wording_version"
        ]
    );
    let mut still_current = official;
    still_current.current = true;
    still_current.replaced_by = None;
    assert_eq!(
        serde_json::to_string(&still_current).unwrap(),
        r#"{"official_version":1,"wording_version":1,"topic_version":3,"current":true,"replaced_by":null,"determined":true}"#
    );

    assert_eq!(
        keys(&full.executions[0]),
        [
            "assignee",
            "completed",
            "held",
            "name",
            "number",
            "reversibility",
            "round_status",
            "state",
            "treated_as_irreversible"
        ]
    );
    let mut unheld = full.executions[0].clone();
    unheld.held = None;
    assert_eq!(keys(&unheld), keys(&full.executions[0]));
    assert!(serde_json::to_string(&unheld)
        .unwrap()
        .contains(r#""held":null"#));
    // An open judgment request adds exactly one key; without one the row
    // keeps its earlier bytes.
    assert!(!serde_json::to_string(&full.executions[0])
        .unwrap()
        .contains("judgment_request"));
    let mut halted = full.executions[0].clone();
    halted.state = ideapot_wire::ExecutionStateWire::Halted;
    halted.judgment_request = Some(ideapot_wire::ExecutionJudgmentRequestWire {
        reconsideration: 1,
        official_version: 1,
        effect: ideapot_wire::JudgmentRequestEffectWire::Halted,
        topic_version: 6,
        requested_at_micros: 11,
        reconsideration_open: true,
    });
    let mut halted_keys = keys(&full.executions[0]);
    halted_keys.push("judgment_request".into());
    halted_keys.sort();
    assert_eq!(keys(&halted), halted_keys);
    let halted_text = serde_json::to_string(&halted).unwrap();
    assert!(
        halted_text.ends_with(
            r#""state":"halted","reversibility":"unclassified","treated_as_irreversible":true,"round_status":"pending","held":"maintain","completed":false,"judgment_request":{"reconsideration":1,"official_version":1,"effect":"halted","topic_version":6,"requested_at_micros":11,"reconsideration_open":true}}"#
        ),
        "{halted_text}"
    );
    assert_eq!(
        serde_json::from_str::<ideapot_wire::ImpactExecutionWire>(&halted_text).unwrap(),
        halted
    );
    assert_eq!(
        serde_json::to_string(&full.artifacts[0]).unwrap(),
        r#"{"number":1,"artifact_version":1}"#
    );
    assert_eq!(
        serde_json::to_string(&full.people[0]).unwrap(),
        r#"{"handle":"tracer_observer","owner":false,"related":true,"assignee_of":[1]}"#
    );

    let current = ImpactCurrentWire {
        agreement: Some(impact_agreement(ImpactAgreementOutcomeWire::Agreement)),
        official: Some(ImpactOfficialRecordWire {
            official_version: 2,
            wording_version: 1,
            topic_version: 6,
        }),
    };
    assert_eq!(keys(&current), ["agreement", "official"]);
    assert_eq!(
        keys(&current.official.unwrap()),
        ["official_version", "topic_version", "wording_version"]
    );
    let undecided = ImpactCurrentWire {
        agreement: None,
        official: None,
    };
    assert_eq!(
        serde_json::to_string(&undecided).unwrap(),
        r#"{"agreement":null,"official":null}"#
    );

    let review = ImpactReviewWire {
        schema_version: 1,
        topic_version: 7,
        read_at_micros: 9,
        current: Some(current),
        changes: vec![sparse.clone(), full.clone()],
        reconsiderations: vec![],
        scope: empty_scope(),
        generated_drafts_unavailable: false,
    };
    let text = serde_json::to_string(&review).unwrap();
    assert_eq!(
        serde_json::from_str::<ImpactReviewWire>(&text).unwrap(),
        review
    );
    assert_eq!(
        serde_json::from_str::<ImpactChangeWire>(&sparse_text).unwrap(),
        sparse
    );

    // The only identifiers on the read are the claim id and the visible
    // material id; no member, event, decision or content id exists.
    let uuids: std::collections::BTreeSet<&str> = text
        .match_indices("00000000-0000-0000-0000-")
        .map(|(at, _)| &text[at..at + 36])
        .collect();
    let allowed = [IMPACT_CLAIM.to_string(), IMPACT_MATERIAL.to_string()];
    let allowed: std::collections::BTreeSet<&str> = allowed.iter().map(String::as_str).collect();
    assert_eq!(uuids, allowed, "{text}");
}

#[test]
fn impact_enums_are_snake_case() {
    use ideapot_wire::{
        AttentionScreenWire, ImpactAgreementOutcomeWire, ImpactCauseKindWire,
        ImpactClaimReviewWire, ImpactClaimRoleWire, ImpactObjectionStatusWire,
    };
    fn check<T>(cases: &[(T, &str)])
    where
        T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug + Copy,
    {
        for (value, text) in cases {
            assert_eq!(serde_json::to_string(value).unwrap(), *text);
            assert_eq!(serde_json::from_str::<T>(text).unwrap(), *value);
        }
    }
    check(&[
        (
            ImpactCauseKindWire::MaterialRevised,
            r#""material_revised""#,
        ),
        (
            ImpactCauseKindWire::MaterialWithdrawn,
            r#""material_withdrawn""#,
        ),
        (
            ImpactCauseKindWire::MaterialAccessLost,
            r#""material_access_lost""#,
        ),
        (ImpactCauseKindWire::ClaimCorrected, r#""claim_corrected""#),
        (
            ImpactCauseKindWire::InvariantRevised,
            r#""invariant_revised""#,
        ),
        (ImpactCauseKindWire::PremiseChanged, r#""premise_changed""#),
        (
            ImpactCauseKindWire::ParticipationScopeAccepted,
            r#""participation_scope_accepted""#,
        ),
        (
            ImpactCauseKindWire::ClientStatementRecorded,
            r#""client_statement_recorded""#,
        ),
        (ImpactCauseKindWire::Unverified, r#""unverified""#),
    ]);
    check(&[
        (ImpactClaimRoleWire::CitesSource, r#""cites_source""#),
        (ImpactClaimRoleWire::Corrected, r#""corrected""#),
        (
            ImpactClaimRoleWire::DependsOnCorrected,
            r#""depends_on_corrected""#,
        ),
        (ImpactClaimRoleWire::Premise, r#""premise""#),
        (ImpactClaimRoleWire::PremiseChain, r#""premise_chain""#),
        (
            ImpactClaimRoleWire::ChangedByClientStatement,
            r#""changed_by_client_statement""#,
        ),
        (
            ImpactClaimRoleWire::InterpretsClientStatement,
            r#""interprets_client_statement""#,
        ),
    ]);
    check(&[
        (ImpactClaimReviewWire::ReviewNeeded, r#""review_needed""#),
        (ImpactClaimReviewWire::ReviewedSince, r#""reviewed_since""#),
        (ImpactClaimReviewWire::NotApplicable, r#""not_applicable""#),
    ]);
    check(&[
        (ImpactObjectionStatusWire::Reviewing, r#""reviewing""#),
        (ImpactObjectionStatusWire::Accepted, r#""accepted""#),
        (ImpactObjectionStatusWire::Unresolved, r#""unresolved""#),
        (ImpactObjectionStatusWire::Rejected, r#""rejected""#),
    ]);
    check(&[
        (ImpactAgreementOutcomeWire::Agreement, r#""agreement""#),
        (ImpactAgreementOutcomeWire::NoAgreement, r#""no_agreement""#),
        (
            ImpactAgreementOutcomeWire::TooFewRelatedMembers,
            r#""too_few_related_members""#,
        ),
    ]);
    check(&[
        (AttentionScreenWire::Topic, r#""topic""#),
        (AttentionScreenWire::Impact, r#""impact""#),
    ]);
    assert!(serde_json::from_str::<ImpactCauseKindWire>(r#""MaterialRevised""#).is_err());
}

fn open_reconsideration() -> ideapot_wire::ReconsiderationWire {
    use ideapot_wire::{
        NoChangeConfirmationWire, ReconsiderationCauseWire, ReconsiderationStatusWire,
        ReconsiderationWire,
    };
    ReconsiderationWire {
        reconsideration: 1,
        official_version: 1,
        agreed_topic_version: 6,
        opened_topic_version: 7,
        opened_at_micros: 10,
        status: ReconsiderationStatusWire::Open,
        closed_topic_version: None,
        closed_at_micros: None,
        reofficialized_as: None,
        causes: vec![
            ReconsiderationCauseWire {
                topic_version: 7,
                text: "“Pilot log” changed.".into(),
                opened: true,
            },
            ReconsiderationCauseWire {
                topic_version: 8,
                text: "Invariant revised.".into(),
                opened: false,
            },
        ],
        confirmations: vec![NoChangeConfirmationWire {
            member: "a former member".into(),
            reason: "Mirrored elsewhere".into(),
            topic_version: 7,
            confirmed_at_micros: 11,
            counts: false,
        }],
        confirmed: 0,
        required: 2,
        too_few: false,
        viewer_may_confirm: true,
        viewer_confirmed: false,
    }
}

#[test]
fn reconsideration_dtos_keep_fixed_key_sets_with_null_optional_fields() {
    use ideapot_wire::{ReconsiderationStatusWire, ReconsiderationWire};
    let open = open_reconsideration();
    let reconsideration_keys = [
        "agreed_topic_version",
        "causes",
        "closed_at_micros",
        "closed_topic_version",
        "confirmations",
        "confirmed",
        "official_version",
        "opened_at_micros",
        "opened_topic_version",
        "reconsideration",
        "reofficialized_as",
        "required",
        "status",
        "too_few",
        "viewer_confirmed",
        "viewer_may_confirm",
    ];
    assert_eq!(keys(&open), reconsideration_keys);
    assert_eq!(keys(&open.causes[0]), ["opened", "text", "topic_version"]);
    assert_eq!(
        keys(&open.confirmations[0]),
        [
            "confirmed_at_micros",
            "counts",
            "member",
            "reason",
            "topic_version"
        ]
    );
    let text = serde_json::to_string(&open).unwrap();
    assert_eq!(
        text,
        r#"{"reconsideration":1,"official_version":1,"agreed_topic_version":6,"opened_topic_version":7,"opened_at_micros":10,"status":"open","closed_topic_version":null,"closed_at_micros":null,"reofficialized_as":null,"causes":[{"topic_version":7,"text":"“Pilot log” changed.","opened":true},{"topic_version":8,"text":"Invariant revised.","opened":false}],"confirmations":[{"member":"a former member","reason":"Mirrored elsewhere","topic_version":7,"confirmed_at_micros":11,"counts":false}],"confirmed":0,"required":2,"too_few":false,"viewer_may_confirm":true,"viewer_confirmed":false}"#
    );
    assert_eq!(
        serde_json::from_str::<ReconsiderationWire>(&text).unwrap(),
        open
    );
    // No identifier of any kind is carried.
    assert!(!text.contains("00000000-"), "{text}");

    let reofficialized = ReconsiderationWire {
        status: ReconsiderationStatusWire::Reofficialized,
        closed_topic_version: Some(9),
        closed_at_micros: Some(12),
        reofficialized_as: Some(2),
        confirmations: Vec::new(),
        viewer_may_confirm: false,
        ..open
    };
    assert_eq!(keys(&reofficialized), reconsideration_keys);
    let text = serde_json::to_string(&reofficialized).unwrap();
    assert!(
        text.contains(r#""status":"reofficialized","closed_topic_version":9,"closed_at_micros":12,"reofficialized_as":2"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<ReconsiderationWire>(&text).unwrap(),
        reofficialized
    );
}

#[test]
fn reconsideration_enums_are_snake_case_and_externally_tagged() {
    use ideapot_wire::{OfficialAgreementStateWire, ReconsiderationStatusWire};
    for (value, text) in [
        (ReconsiderationStatusWire::Open, r#""open""#),
        (
            ReconsiderationStatusWire::NoChangeNeeded,
            r#""no_change_needed""#,
        ),
        (
            ReconsiderationStatusWire::Reofficialized,
            r#""reofficialized""#,
        ),
    ] {
        assert_eq!(serde_json::to_string(&value).unwrap(), text);
        assert_eq!(
            serde_json::from_str::<ReconsiderationStatusWire>(text).unwrap(),
            value
        );
    }
    for (value, text) in [
        (
            OfficialAgreementStateWire::UnderReconsideration {
                reconsideration: 2,
                since_topic_version: 9,
            },
            r#"{"under_reconsideration":{"reconsideration":2,"since_topic_version":9}}"#,
        ),
        (
            OfficialAgreementStateWire::NotCurrent {
                agreed_topic_version: 6,
            },
            r#"{"not_current":{"agreed_topic_version":6}}"#,
        ),
    ] {
        assert_eq!(serde_json::to_string(&value).unwrap(), text);
        assert_eq!(
            serde_json::from_str::<OfficialAgreementStateWire>(text).unwrap(),
            value
        );
    }
}

#[test]
fn confirm_no_change_request_and_result_round_trip_with_exact_keys() {
    use ideapot_wire::{ConfirmNoChangeNeededWire, NoChangeResultWire};
    let request = ConfirmNoChangeNeededWire {
        command_id: Uuid::from_u128(1),
        topic_id: Uuid::from_u128(2),
        reconsideration: 1,
        topic_version: 8,
        reason: "R".into(),
    };
    assert_eq!(
        keys(&request),
        [
            "command_id",
            "reason",
            "reconsideration",
            "topic_id",
            "topic_version"
        ]
    );
    let text = serde_json::to_string(&request).unwrap();
    assert_eq!(
        text,
        r#"{"command_id":"00000000-0000-0000-0000-000000000001","topic_id":"00000000-0000-0000-0000-000000000002","reconsideration":1,"topic_version":8,"reason":"R"}"#
    );
    assert_eq!(
        serde_json::from_str::<ConfirmNoChangeNeededWire>(&text).unwrap(),
        request
    );
    let extra = text.replace(r#""reason":"R""#, r#""reason":"R","member":"m""#);
    assert!(serde_json::from_str::<ConfirmNoChangeNeededWire>(&extra).is_err());

    let result = NoChangeResultWire {
        reconsideration: 1,
        closed: true,
        cursor: "c".into(),
    };
    assert_eq!(keys(&result), ["closed", "cursor", "reconsideration"]);
    let text = serde_json::to_string(&result).unwrap();
    assert_eq!(text, r#"{"reconsideration":1,"closed":true,"cursor":"c"}"#);
    assert_eq!(
        serde_json::from_str::<NoChangeResultWire>(&text).unwrap(),
        result
    );
}

#[test]
fn reconsideration_fields_are_absent_when_current_and_present_otherwise() {
    use ideapot_wire::{
        ImpactReconsiderationWire, ImpactReviewWire, OfficialAgreementStateWire,
        OfficialContentWire, OfficialStatusWire, TopicAgreementWire,
    };
    let status = OfficialStatusWire {
        official_version: 1,
        wording_version: 1,
        topic_version: 6,
        agreement: Some(OfficialAgreementStateWire::NotCurrent {
            agreed_topic_version: 6,
        }),
    };
    assert_eq!(
        serde_json::to_string(&status).unwrap(),
        r#"{"official_version":1,"wording_version":1,"topic_version":6,"agreement":{"not_current":{"agreed_topic_version":6}}}"#
    );
    let mut agreement = topic_agreement(Some(status));
    agreement.reconsideration = Some(open_reconsideration());
    let mut expected = keys(&topic_agreement(None));
    expected.extend(["official".to_string(), "reconsideration".to_string()]);
    expected.sort_unstable();
    assert_eq!(keys(&agreement), expected);
    let text = serde_json::to_string(&agreement).unwrap();
    assert_eq!(
        serde_json::from_str::<TopicAgreementWire>(&text).unwrap(),
        agreement
    );

    let mut current = official_record(2);
    current.closed_reconsideration = Some(1);
    let mut record_keys = keys(&official_record(2));
    record_keys.push("closed_reconsideration".to_string());
    record_keys.sort_unstable();
    assert_eq!(keys(&current), record_keys);
    let content = OfficialContentWire {
        schema_version: 1,
        topic_version: 9,
        read_at_micros: 9,
        current_wording_version: Some(2),
        current: Some(current),
        past: vec![official_record(1)],
        agreement: Some(OfficialAgreementStateWire::UnderReconsideration {
            reconsideration: 2,
            since_topic_version: 9,
        }),
        reconsiderations: vec![open_reconsideration()],
        latest_client_relay: None,
        latest_client_review: None,
    };
    assert_eq!(
        keys(&content),
        [
            "agreement",
            "current",
            "current_wording_version",
            "past",
            "read_at_micros",
            "reconsiderations",
            "schema_version",
            "topic_version",
        ]
    );
    let text = serde_json::to_string(&content).unwrap();
    assert_eq!(
        serde_json::from_str::<OfficialContentWire>(&text).unwrap(),
        content
    );

    let mut change = full_impact_change();
    let mut official = change.official.unwrap();
    let legacy = serde_json::to_string(&official).unwrap();
    assert!(!legacy.contains("reconsideration"), "{legacy}");
    official.reconsideration = Some(ImpactReconsiderationWire {
        reconsideration: 1,
        opened_by_this_change: true,
    });
    assert_eq!(
        keys(&official.reconsideration.unwrap()),
        ["opened_by_this_change", "reconsideration"]
    );
    let text = serde_json::to_string(&official).unwrap();
    assert!(
        text.ends_with(
            r#","determined":true,"reconsideration":{"reconsideration":1,"opened_by_this_change":true}}"#
        ),
        "{text}"
    );
    change.official = Some(official);
    let review = ImpactReviewWire {
        schema_version: 1,
        topic_version: 9,
        read_at_micros: 9,
        current: None,
        changes: vec![change],
        reconsiderations: vec![open_reconsideration()],
        scope: empty_scope(),
        generated_drafts_unavailable: false,
    };
    assert_eq!(
        keys(&review),
        [
            "changes",
            "current",
            "read_at_micros",
            "reconsiderations",
            "schema_version",
            "scope",
            "topic_version"
        ]
    );
    let text = serde_json::to_string(&review).unwrap();
    assert_eq!(
        serde_json::from_str::<ImpactReviewWire>(&text).unwrap(),
        review
    );
}

/// A topic without participation objections: the scope every earlier read
/// now carries.
fn empty_scope() -> ideapot_wire::ParticipationScopeWire {
    ideapot_wire::ParticipationScopeWire {
        related: vec![],
        viewer_may_raise: false,
        viewer_open_objection: None,
        objections: vec![],
    }
}

fn scope_statement(
    party: &str,
    judgment: ideapot_wire::ScopeJudgmentWire,
) -> ideapot_wire::ScopeStatementWire {
    ideapot_wire::ScopeStatementWire {
        party: party.into(),
        judgment,
        reason: format!("{party} reason"),
        topic_version: 4,
        stated_at_micros: 12,
    }
}

/// An open objection with one stated and one missing judgment.
fn open_scope_objection() -> ideapot_wire::ScopeObjectionWire {
    use ideapot_wire::{
        ScopeJudgmentWire, ScopeObjectionStatusWire, ScopeObjectionWire, ScopePartyWire,
        ScopePendingWire,
    };
    ScopeObjectionWire {
        objection: 1,
        version: 3,
        objector: "tracer_consultant".into(),
        raised_topic_version: 4,
        raised_at_micros: 11,
        impact: "My team runs the rollout".into(),
        reason: "I operate the scripts".into(),
        status: ScopeObjectionStatusWire::Unresolved,
        pending: Some(ScopePendingWire::Missing),
        stated: 2,
        required: 3,
        parties: vec![
            ScopePartyWire {
                handle: "tracer_owner".into(),
                owner: true,
                objector: false,
                related: true,
                judgment: Some(scope_statement("tracer_owner", ScopeJudgmentWire::Accept)),
            },
            ScopePartyWire {
                handle: "tracer_consultant".into(),
                owner: false,
                objector: true,
                related: false,
                judgment: Some(scope_statement(
                    "tracer_consultant",
                    ScopeJudgmentWire::Accept,
                )),
            },
            ScopePartyWire {
                handle: "tracer_observer".into(),
                owner: false,
                objector: false,
                related: true,
                judgment: None,
            },
        ],
        resolution: None,
        viewer_may_judge: true,
    }
}

const SCOPE_OBJECTION_KEYS: [&str; 14] = [
    "impact",
    "objection",
    "objector",
    "parties",
    "pending",
    "raised_at_micros",
    "raised_topic_version",
    "reason",
    "required",
    "resolution",
    "stated",
    "status",
    "version",
    "viewer_may_judge",
];

#[test]
fn participation_scope_dtos_keep_fixed_key_sets_with_null_optional_fields() {
    use ideapot_wire::{
        ParticipationScopeWire, RelatedMemberWire, ScopeJudgmentWire, ScopeObjectionStatusWire,
        ScopeObjectionWire, ScopeOutcomeWire, ScopeResolutionWire,
    };
    let open = open_scope_objection();
    assert_eq!(keys(&open), SCOPE_OBJECTION_KEYS);
    assert_eq!(
        keys(&open.parties[0]),
        ["handle", "judgment", "objector", "owner", "related"]
    );
    assert_eq!(
        keys(open.parties[0].judgment.as_ref().unwrap()),
        [
            "judgment",
            "party",
            "reason",
            "stated_at_micros",
            "topic_version"
        ]
    );
    // An unstated party keeps its key set with `null`.
    assert_eq!(keys(&open.parties[2]), keys(&open.parties[0]));
    assert_eq!(
        serde_json::to_string(&open.parties[2]).unwrap(),
        r#"{"handle":"tracer_observer","owner":false,"objector":false,"related":true,"judgment":null}"#
    );
    let text = serde_json::to_string(&open).unwrap();
    assert!(
        text.contains(r#""status":"unresolved","pending":"missing","stated":2,"required":3,"#),
        "{text}"
    );
    assert!(
        text.ends_with(r#""resolution":null,"viewer_may_judge":true}"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<ScopeObjectionWire>(&text).unwrap(),
        open
    );

    let accepted = ScopeObjectionWire {
        version: 4,
        status: ScopeObjectionStatusWire::Accepted,
        pending: None,
        stated: 0,
        required: 0,
        resolution: Some(ScopeResolutionWire {
            outcome: ScopeOutcomeWire::Accepted,
            topic_version: 4,
            related_from_topic_version: Some(6),
            resolved_at_micros: 13,
            judgments: vec![
                scope_statement("tracer_owner", ScopeJudgmentWire::Accept),
                scope_statement("tracer_consultant", ScopeJudgmentWire::Accept),
                scope_statement("tracer_observer", ScopeJudgmentWire::Accept),
            ],
        }),
        viewer_may_judge: false,
        ..open.clone()
    };
    assert_eq!(keys(&accepted), SCOPE_OBJECTION_KEYS);
    let resolution = accepted.resolution.clone().unwrap();
    assert_eq!(
        keys(&resolution),
        [
            "judgments",
            "outcome",
            "related_from_topic_version",
            "resolved_at_micros",
            "topic_version"
        ]
    );
    let rejected = ScopeResolutionWire {
        outcome: ScopeOutcomeWire::Rejected,
        related_from_topic_version: None,
        judgments: vec![],
        ..resolution
    };
    assert_eq!(
        serde_json::to_string(&rejected).unwrap(),
        r#"{"outcome":"rejected","topic_version":4,"related_from_topic_version":null,"resolved_at_micros":13,"judgments":[]}"#
    );

    let scope = ParticipationScopeWire {
        related: vec![RelatedMemberWire {
            handle: "tracer_owner".into(),
            reason: "Owns the pilot scope".into(),
        }],
        viewer_may_raise: false,
        viewer_open_objection: Some(2),
        objections: vec![accepted, open],
    };
    assert_eq!(
        keys(&scope),
        [
            "objections",
            "related",
            "viewer_may_raise",
            "viewer_open_objection"
        ]
    );
    assert_eq!(
        serde_json::to_string(&empty_scope()).unwrap(),
        r#"{"related":[],"viewer_may_raise":false,"viewer_open_objection":null,"objections":[]}"#
    );
    let text = serde_json::to_string(&scope).unwrap();
    assert_eq!(
        serde_json::from_str::<ParticipationScopeWire>(&text).unwrap(),
        scope
    );
    // No member, account, event, objection or content id is carried.
    assert!(!text.contains("00000000-"), "{text}");
}

#[test]
fn scope_objection_requests_and_result_round_trip_with_exact_keys() {
    use ideapot_wire::{
        JudgeScopeObjectionWire, RaiseScopeObjectionWire, ScopeJudgmentWire,
        ScopeObjectionResultWire, ScopeOutcomeWire,
    };
    let raise = RaiseScopeObjectionWire {
        command_id: Uuid::from_u128(1),
        topic_id: Uuid::from_u128(2),
        impact: "I".into(),
        reason: "R".into(),
    };
    assert_eq!(keys(&raise), ["command_id", "impact", "reason", "topic_id"]);
    let text = serde_json::to_string(&raise).unwrap();
    assert_eq!(
        text,
        r#"{"command_id":"00000000-0000-0000-0000-000000000001","topic_id":"00000000-0000-0000-0000-000000000002","impact":"I","reason":"R"}"#
    );
    assert_eq!(
        serde_json::from_str::<RaiseScopeObjectionWire>(&text).unwrap(),
        raise
    );
    let extra = text.replace(r#""reason":"R""#, r#""reason":"R","objector":"m""#);
    assert!(serde_json::from_str::<RaiseScopeObjectionWire>(&extra).is_err());

    let judge = JudgeScopeObjectionWire {
        command_id: Uuid::from_u128(1),
        topic_id: Uuid::from_u128(2),
        objection: 1,
        version: 3,
        judgment: ScopeJudgmentWire::Reject,
        reason: "R".into(),
    };
    assert_eq!(
        keys(&judge),
        [
            "command_id",
            "judgment",
            "objection",
            "reason",
            "topic_id",
            "version"
        ]
    );
    let text = serde_json::to_string(&judge).unwrap();
    assert_eq!(
        text,
        r#"{"command_id":"00000000-0000-0000-0000-000000000001","topic_id":"00000000-0000-0000-0000-000000000002","objection":1,"version":3,"judgment":"reject","reason":"R"}"#
    );
    assert_eq!(
        serde_json::from_str::<JudgeScopeObjectionWire>(&text).unwrap(),
        judge
    );
    let extra = text.replace(r#""reason":"R""#, r#""reason":"R","party":"m""#);
    assert!(serde_json::from_str::<JudgeScopeObjectionWire>(&extra).is_err());

    let open = ScopeObjectionResultWire {
        objection: 1,
        version: 2,
        outcome: None,
        cursor: "c".into(),
    };
    assert_eq!(keys(&open), ["cursor", "objection", "outcome", "version"]);
    assert_eq!(
        serde_json::to_string(&open).unwrap(),
        r#"{"objection":1,"version":2,"outcome":null,"cursor":"c"}"#
    );
    let accepted = ScopeObjectionResultWire {
        outcome: Some(ScopeOutcomeWire::Accepted),
        ..open
    };
    let text = serde_json::to_string(&accepted).unwrap();
    assert_eq!(
        text,
        r#"{"objection":1,"version":2,"outcome":"accepted","cursor":"c"}"#
    );
    assert_eq!(
        serde_json::from_str::<ScopeObjectionResultWire>(&text).unwrap(),
        accepted
    );
}

#[test]
fn scope_objection_enums_are_snake_case() {
    use ideapot_wire::{
        ScopeJudgmentWire, ScopeObjectionStatusWire, ScopeOutcomeWire, ScopePendingWire,
    };
    fn check<T>(cases: &[(T, &str)])
    where
        T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug + Copy,
    {
        for (value, text) in cases {
            assert_eq!(serde_json::to_string(value).unwrap(), *text);
            assert_eq!(serde_json::from_str::<T>(text).unwrap(), *value);
        }
    }
    check(&[
        (ScopeJudgmentWire::Accept, r#""accept""#),
        (ScopeJudgmentWire::Reject, r#""reject""#),
    ]);
    check(&[
        (ScopeOutcomeWire::Accepted, r#""accepted""#),
        (ScopeOutcomeWire::Rejected, r#""rejected""#),
    ]);
    check(&[
        (ScopeObjectionStatusWire::Reviewing, r#""reviewing""#),
        (ScopeObjectionStatusWire::Unresolved, r#""unresolved""#),
        (ScopeObjectionStatusWire::Accepted, r#""accepted""#),
        (ScopeObjectionStatusWire::Rejected, r#""rejected""#),
        (ScopeObjectionStatusWire::Superseded, r#""superseded""#),
    ]);
    check(&[
        (ScopePendingWire::OwnerNotMember, r#""owner_not_member""#),
        (
            ScopePendingWire::ObjectorNotMember,
            r#""objector_not_member""#,
        ),
        (ScopePendingWire::TooFewParties, r#""too_few_parties""#),
        (ScopePendingWire::Differ, r#""differ""#),
        (ScopePendingWire::Missing, r#""missing""#),
        (ScopePendingWire::PartiesChanged, r#""parties_changed""#),
    ]);
    assert!(serde_json::from_str::<ScopeJudgmentWire>(r#""Accept""#).is_err());
}

#[test]
fn impact_row_names_its_participation_objection_only_when_it_is_the_cause() {
    use ideapot_wire::{ImpactCauseKindWire, ImpactChangeWire};
    let plain = sparse_impact_change();
    assert!(!serde_json::to_string(&plain)
        .unwrap()
        .contains("scope_objection"));
    let accepted = ImpactChangeWire {
        kinds: vec![ImpactCauseKindWire::ParticipationScopeAccepted],
        causes: vec![
            "tracer_consultant became a related member after participation objection 1 was accepted by every required party.".into(),
        ],
        reason: Some("I operate the scripts".into()),
        scope_objection: Some(1),
        ..plain
    };
    let mut expected = IMPACT_CHANGE_KEYS.map(String::from).to_vec();
    expected.push("scope_objection".into());
    expected.sort();
    assert_eq!(keys(&accepted), expected);
    let text = serde_json::to_string(&accepted).unwrap();
    assert!(
        text.ends_with(r#""people":[],"scope_objection":1}"#),
        "{text}"
    );
    assert!(
        text.contains(r#""kinds":["participation_scope_accepted"]"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<ImpactChangeWire>(&text).unwrap(),
        accepted
    );
}

#[test]
fn impact_row_carries_its_client_statement_only_when_it_is_the_cause() {
    use ideapot_wire::{
        ClientChannelWire, ClientContextTargetKindWire, ClientContextTargetWire,
        ClientStatementKindWire, ImpactCauseKindWire, ImpactChangeWire, ImpactClientStatementWire,
    };
    let plain = sparse_impact_change();
    assert!(!serde_json::to_string(&plain)
        .unwrap()
        .contains("client_statement"));
    assert!(!serde_json::to_string(&full_impact_change())
        .unwrap()
        .contains("client_statement"));
    let statement = ImpactClientStatementWire {
        statement: 1,
        kind: ClientStatementKindWire::Answer,
        question: Some(1),
        quote: "We need the pilot by March.".into(),
        speaker: "Ms. Han, client PM".into(),
        channel: ClientChannelWire::Meeting,
        source_time_micros: 1_762_128_000_000_000,
        recorder: "tracer_consultant".into(),
        topic_version: 4,
        recorded_at_micros: 1_762_200_000_000_000,
        targets: vec![
            ClientContextTargetWire {
                kind: ClientContextTargetKindWire::Claim,
                version: 1,
                text: "The pilot runs in March.".into(),
            },
            ClientContextTargetWire {
                kind: ClientContextTargetKindWire::Decision,
                version: 1,
                text: "Ship the pilot.".into(),
            },
        ],
        revision: None,
    };
    assert_eq!(
        keys(&statement),
        [
            "channel",
            "kind",
            "question",
            "quote",
            "recorded_at_micros",
            "recorder",
            "source_time_micros",
            "speaker",
            "statement",
            "targets",
            "topic_version"
        ]
    );
    assert_eq!(keys(&statement.targets[0]), ["kind", "text", "version"]);
    let marked = ImpactChangeWire {
        kinds: vec![ImpactCauseKindWire::ClientStatementRecorded],
        causes: vec![
            "Client statement 1 (an answer to question 1) changes the existing context.".into(),
        ],
        client_statement: Some(statement),
        ..plain
    };
    let mut expected = IMPACT_CHANGE_KEYS.map(String::from).to_vec();
    expected.push("client_statement".into());
    expected.sort();
    assert_eq!(keys(&marked), expected);
    let text = serde_json::to_string(&marked).unwrap();
    assert!(
        text.contains(r#""kinds":["client_statement_recorded"]"#),
        "{text}"
    );
    assert!(
        text.contains(r#""targets":[{"kind":"claim","version":1,"#),
        "{text}"
    );
    assert!(text.contains(r#""channel":"meeting""#), "{text}");
    // An answer keeps its question number as a plain number.
    assert!(
        text.contains(r#""statement":1,"kind":"answer","question":1,"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<ImpactChangeWire>(&text).unwrap(),
        marked
    );
    // The statement block carries no statement, event or account id.
    assert!(!text.contains("00000000-"), "{text}");

    // An opinion row: the same keys, `kind` opinion and a `null` question.
    let opinion = ImpactClientStatementWire {
        statement: 2,
        kind: ClientStatementKindWire::Opinion,
        question: None,
        ..marked.client_statement.clone().unwrap()
    };
    assert_eq!(
        keys(&opinion),
        keys(marked.client_statement.as_ref().unwrap())
    );
    let text = serde_json::to_string(&opinion).unwrap();
    assert!(
        text.starts_with(r#"{"statement":2,"kind":"opinion","question":null,"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<ImpactClientStatementWire>(&text).unwrap(),
        opinion
    );
    assert!(!text.contains("00000000-"), "{text}");
}

#[test]
fn client_relay_requests_and_result_round_trip_with_exact_keys() {
    use ideapot_wire::{
        ClientChannelWire, ClientRelayResultWire, PoseClientQuestionWire, RecordClientAnswerWire,
    };
    let pose = PoseClientQuestionWire {
        command_id: Uuid::from_u128(1),
        topic_id: Uuid::from_u128(2),
        question: "Q".into(),
    };
    assert_eq!(keys(&pose), ["command_id", "question", "topic_id"]);
    let text = serde_json::to_string(&pose).unwrap();
    assert_eq!(
        text,
        r#"{"command_id":"00000000-0000-0000-0000-000000000001","topic_id":"00000000-0000-0000-0000-000000000002","question":"Q"}"#
    );
    assert_eq!(
        serde_json::from_str::<PoseClientQuestionWire>(&text).unwrap(),
        pose
    );
    let extra = text.replace(r#""question":"Q""#, r#""question":"Q","author":"m""#);
    assert!(serde_json::from_str::<PoseClientQuestionWire>(&extra).is_err());

    let answer = RecordClientAnswerWire {
        command_id: Uuid::from_u128(1),
        topic_id: Uuid::from_u128(2),
        question: 1,
        quote: "W".into(),
        speaker: "S".into(),
        channel: ClientChannelWire::Email,
        source_time_micros: 1_762_128_000_000_000,
        changes: vec![],
    };
    assert_eq!(
        keys(&answer),
        [
            "channel",
            "command_id",
            "question",
            "quote",
            "source_time_micros",
            "speaker",
            "topic_id"
        ]
    );
    let text = serde_json::to_string(&answer).unwrap();
    assert_eq!(
        text,
        r#"{"command_id":"00000000-0000-0000-0000-000000000001","topic_id":"00000000-0000-0000-0000-000000000002","question":1,"quote":"W","speaker":"S","channel":"email","source_time_micros":1762128000000000}"#
    );
    assert_eq!(
        serde_json::from_str::<RecordClientAnswerWire>(&text).unwrap(),
        answer
    );
    let extra = text.replace(r#""speaker":"S""#, r#""speaker":"S","recorder":"m""#);
    assert!(serde_json::from_str::<RecordClientAnswerWire>(&extra).is_err());
    let free_channel = text.replace(r#""channel":"email""#, r#""channel":"fax""#);
    assert!(serde_json::from_str::<RecordClientAnswerWire>(&free_channel).is_err());

    let question = ClientRelayResultWire {
        question: 1,
        statement: None,
        cursor: "c".into(),
        context_topic_version: None,
    };
    assert_eq!(keys(&question), ["cursor", "question", "statement"]);
    assert_eq!(
        serde_json::to_string(&question).unwrap(),
        r#"{"question":1,"statement":null,"cursor":"c"}"#
    );
    let recorded = ClientRelayResultWire {
        statement: Some(1),
        ..question
    };
    let text = serde_json::to_string(&recorded).unwrap();
    assert_eq!(text, r#"{"question":1,"statement":1,"cursor":"c"}"#);
    assert_eq!(
        serde_json::from_str::<ClientRelayResultWire>(&text).unwrap(),
        recorded
    );
}

#[test]
fn a_marked_answer_request_and_result_add_only_their_context_keys() {
    use ideapot_wire::{
        ClientChannelWire, ClientContextMarkWire, ClientRelayResultWire, RecordClientAnswerWire,
    };
    let answer = RecordClientAnswerWire {
        command_id: Uuid::from_u128(1),
        topic_id: Uuid::from_u128(2),
        question: 1,
        quote: "W".into(),
        speaker: "S".into(),
        channel: ClientChannelWire::Email,
        source_time_micros: 1_762_128_000_000_000,
        changes: vec![
            ClientContextMarkWire::Claim {
                claim_id: Uuid::from_u128(3),
                version: 1,
            },
            ClientContextMarkWire::Invariant {
                invariant_id: Uuid::from_u128(4),
                version: 2,
            },
            ClientContextMarkWire::Decision { wording_version: 1 },
        ],
    };
    assert_eq!(
        keys(&answer),
        [
            "changes",
            "channel",
            "command_id",
            "question",
            "quote",
            "source_time_micros",
            "speaker",
            "topic_id"
        ]
    );
    let text = serde_json::to_string(&answer).unwrap();
    assert!(
        text.ends_with(r#""source_time_micros":1762128000000000,"changes":[{"claim":{"claim_id":"00000000-0000-0000-0000-000000000003","version":1}},{"invariant":{"invariant_id":"00000000-0000-0000-0000-000000000004","version":2}},{"decision":{"wording_version":1}}]}"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<RecordClientAnswerWire>(&text).unwrap(),
        answer
    );
    // An explicit empty list reads as unmarked; unknown kinds and fields fail.
    let unmarked = RecordClientAnswerWire {
        changes: vec![],
        ..answer.clone()
    };
    let empty = serde_json::to_string(&unmarked)
        .unwrap()
        .replace('}', r#","changes":[]}"#);
    assert_eq!(
        serde_json::from_str::<RecordClientAnswerWire>(&empty).unwrap(),
        unmarked
    );
    for bad in [
        r#"{"material":{"material_id":"00000000-0000-0000-0000-000000000003","version":1}}"#,
        r#"{"Claim":{"claim_id":"00000000-0000-0000-0000-000000000003","version":1}}"#,
        r#"{"claim":{"claim_id":"00000000-0000-0000-0000-000000000003","version":1,"topic_id":"x"}}"#,
        r#"{"decision":{"wording_version":1,"id":"00000000-0000-0000-0000-000000000003"}}"#,
    ] {
        assert!(
            serde_json::from_str::<ClientContextMarkWire>(bad).is_err(),
            "{bad}"
        );
    }

    let recorded = ClientRelayResultWire {
        question: 1,
        statement: Some(1),
        cursor: "c".into(),
        context_topic_version: Some(5),
    };
    assert_eq!(
        keys(&recorded),
        ["context_topic_version", "cursor", "question", "statement"]
    );
    let text = serde_json::to_string(&recorded).unwrap();
    assert_eq!(
        text,
        r#"{"question":1,"statement":1,"cursor":"c","context_topic_version":5}"#
    );
    assert_eq!(
        serde_json::from_str::<ClientRelayResultWire>(&text).unwrap(),
        recorded
    );
    // An entry 1 result (no key) still reads, unmarked.
    assert_eq!(
        serde_json::from_str::<ClientRelayResultWire>(
            r#"{"question":1,"statement":1,"cursor":"c"}"#
        )
        .unwrap(),
        ClientRelayResultWire {
            context_topic_version: None,
            ..recorded
        }
    );
}

const CLIENT_RELAY_KEYS: [&str; 4] = [
    "questions",
    "read_at_micros",
    "schema_version",
    "topic_version",
];

const CLIENT_QUESTION_KEYS: [&str; 7] = [
    "answers",
    "author",
    "posed_at_micros",
    "question",
    "status",
    "text",
    "topic_version",
];

const CLIENT_ANSWER_KEYS: [&str; 8] = [
    "channel",
    "quote",
    "recorded_at_micros",
    "recorder",
    "source_time_micros",
    "speaker",
    "statement",
    "topic_version",
];

#[test]
fn client_relay_read_keeps_fixed_key_sets_without_identifiers() {
    use ideapot_wire::{
        ClientAnswerWire, ClientChannelWire, ClientContextCandidatesWire, ClientQuestionStatusWire,
        ClientQuestionWire, ClientRelayWire,
    };
    let empty = ClientRelayWire {
        schema_version: 1,
        topic_version: 3,
        read_at_micros: 5,
        questions: vec![],
        context_targets: ClientContextCandidatesWire::default(),
        opinions: vec![],
        official: None,
        result_relays: vec![],
        latest_client_review: None,
        review_evidence_candidates: vec![],
    };
    assert_eq!(keys(&empty), CLIENT_RELAY_KEYS);
    assert_eq!(
        serde_json::to_string(&empty).unwrap(),
        r#"{"schema_version":1,"topic_version":3,"read_at_micros":5,"questions":[]}"#
    );
    let answer = ClientAnswerWire {
        statement: 1,
        quote: "We need the pilot by March.".into(),
        speaker: "Ms. Han, client PM".into(),
        channel: ClientChannelWire::Meeting,
        source_time_micros: 1_762_128_000_000_000,
        recorder: "tracer_owner".into(),
        topic_version: 3,
        recorded_at_micros: 1_762_200_000_000_000,
        context_change: None,
        interpretations: vec![],
        corrections: vec![],
        superseded_by: None,
        supersedes: None,
    };
    let relay = ClientRelayWire {
        questions: vec![
            ClientQuestionWire {
                question: 2,
                text: "Who signs off?".into(),
                author: "a former member".into(),
                topic_version: 3,
                posed_at_micros: 2,
                status: ClientQuestionStatusWire::NoAnswerRecorded,
                answers: vec![],
                relays: vec![],
                no_responses: vec![],
            },
            ClientQuestionWire {
                question: 1,
                text: "When is the pilot due?".into(),
                author: "tracer_consultant".into(),
                topic_version: 2,
                posed_at_micros: 1,
                status: ClientQuestionStatusWire::AnswerRecorded,
                answers: vec![answer],
                relays: vec![],
                no_responses: vec![],
            },
        ],
        ..empty
    };
    assert_eq!(keys(&relay), CLIENT_RELAY_KEYS);
    for question in &relay.questions {
        assert_eq!(keys(question), CLIENT_QUESTION_KEYS);
    }
    assert_eq!(keys(&relay.questions[1].answers[0]), CLIENT_ANSWER_KEYS);
    let text = serde_json::to_string(&relay).unwrap();
    assert!(
        text.contains(r#""status":"no_answer_recorded","answers":[]"#),
        "{text}"
    );
    assert!(text.contains(r#""channel":"meeting""#), "{text}");
    assert_eq!(
        serde_json::from_str::<ClientRelayWire>(&text).unwrap(),
        relay
    );
    // No member, account, event, question, statement or content id is carried.
    assert!(!text.contains("00000000-"), "{text}");
    assert!(!text.contains("_id"), "{text}");
}

#[test]
fn context_candidates_and_a_marked_answer_add_only_their_keys() {
    use ideapot_wire::{
        ClientAnswerWire, ClientChannelWire, ClientClaimCandidateWire, ClientContextCandidatesWire,
        ClientContextChangeWire, ClientContextTargetKindWire, ClientContextTargetWire,
        ClientDecisionCandidateWire, ClientInvariantCandidateWire, ClientRelayWire,
    };
    let none = ClientContextCandidatesWire::default();
    assert!(none.is_empty());
    let claims_only = ClientContextCandidatesWire {
        claims: vec![ClientClaimCandidateWire {
            claim_id: Uuid::from_u128(3),
            version: 1,
            text: "The pilot runs in March.".into(),
            state: "Conditional assumption".into(),
        }],
        ..ClientContextCandidatesWire::default()
    };
    assert!(!claims_only.is_empty());
    let decision_only = ClientContextCandidatesWire {
        decision: Some(ClientDecisionCandidateWire {
            wording_version: 1,
            text: "Ship the pilot.".into(),
        }),
        ..ClientContextCandidatesWire::default()
    };
    assert!(!decision_only.is_empty());
    let candidates = ClientContextCandidatesWire {
        invariants: vec![ClientInvariantCandidateWire {
            invariant_id: Uuid::from_u128(4),
            version: 2,
            text: "No customer data leaves the region.".into(),
        }],
        decision: decision_only.decision.clone(),
        ..claims_only
    };
    assert_eq!(keys(&candidates), ["claims", "decision", "invariants"]);
    assert_eq!(
        keys(&candidates.claims[0]),
        ["claim_id", "state", "text", "version"]
    );
    assert_eq!(
        keys(&candidates.invariants[0]),
        ["invariant_id", "text", "version"]
    );
    assert_eq!(
        keys(candidates.decision.as_ref().unwrap()),
        ["text", "wording_version"]
    );
    let relay = ClientRelayWire {
        schema_version: 1,
        topic_version: 3,
        read_at_micros: 5,
        questions: vec![],
        context_targets: candidates,
        opinions: vec![],
        official: None,
        result_relays: vec![],
        latest_client_review: None,
        review_evidence_candidates: vec![],
    };
    let mut expected = CLIENT_RELAY_KEYS.map(String::from).to_vec();
    expected.push("context_targets".into());
    expected.sort();
    assert_eq!(keys(&relay), expected);
    let text = serde_json::to_string(&relay).unwrap();
    assert_eq!(
        serde_json::from_str::<ClientRelayWire>(&text).unwrap(),
        relay
    );
    // An entry 1 read (no key) still reads, with no candidates.
    let old: ClientRelayWire = serde_json::from_str(
        r#"{"schema_version":1,"topic_version":3,"read_at_micros":5,"questions":[]}"#,
    )
    .unwrap();
    assert!(old.context_targets.is_empty());
    // The only ids are the candidates' claim and invariant ids.
    let ids: Vec<&str> = text
        .match_indices("00000000-")
        .map(|(at, _)| &text[at..at + 36])
        .collect();
    assert_eq!(
        ids,
        [
            "00000000-0000-0000-0000-000000000003",
            "00000000-0000-0000-0000-000000000004"
        ]
    );

    let answer = ClientAnswerWire {
        statement: 1,
        quote: "We need the pilot by March.".into(),
        speaker: "Ms. Han, client PM".into(),
        channel: ClientChannelWire::Meeting,
        source_time_micros: 1_762_128_000_000_000,
        recorder: "tracer_owner".into(),
        topic_version: 3,
        recorded_at_micros: 1_762_200_000_000_000,
        context_change: Some(ClientContextChangeWire {
            topic_version: 4,
            targets: vec![
                ClientContextTargetWire {
                    kind: ClientContextTargetKindWire::Invariant,
                    version: 1,
                    text: "No customer data leaves the region.".into(),
                },
                ClientContextTargetWire {
                    kind: ClientContextTargetKindWire::Decision,
                    version: 1,
                    text: "Ship the pilot.".into(),
                },
            ],
        }),
        interpretations: vec![],
        corrections: vec![],
        superseded_by: None,
        supersedes: None,
    };
    let mut expected = CLIENT_ANSWER_KEYS.map(String::from).to_vec();
    expected.push("context_change".into());
    expected.sort();
    assert_eq!(keys(&answer), expected);
    assert_eq!(
        keys(answer.context_change.as_ref().unwrap()),
        ["targets", "topic_version"]
    );
    let text = serde_json::to_string(&answer).unwrap();
    assert!(
        text.ends_with(r#""context_change":{"topic_version":4,"targets":[{"kind":"invariant","version":1,"text":"No customer data leaves the region."},{"kind":"decision","version":1,"text":"Ship the pilot."}]}}"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<ClientAnswerWire>(&text).unwrap(),
        answer
    );
    assert!(!text.contains("00000000-"), "{text}");
    assert!(!text.contains("_id"), "{text}");
}

#[test]
fn client_relay_enums_are_snake_case() {
    use ideapot_wire::{
        ClientChannelWire, ClientContextTargetKindWire, ClientQuestionStatusWire,
        ClientStatementKindWire,
    };
    fn check<T>(cases: &[(T, &str)])
    where
        T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug + Copy,
    {
        for (value, text) in cases {
            assert_eq!(serde_json::to_string(value).unwrap(), *text);
            assert_eq!(serde_json::from_str::<T>(text).unwrap(), *value);
        }
    }
    check(&[
        (ClientChannelWire::Meeting, r#""meeting""#),
        (ClientChannelWire::Call, r#""call""#),
        (ClientChannelWire::Email, r#""email""#),
        (ClientChannelWire::Message, r#""message""#),
        (ClientChannelWire::Other, r#""other""#),
    ]);
    check(&[
        (
            ClientQuestionStatusWire::NoAnswerRecorded,
            r#""no_answer_recorded""#,
        ),
        (ClientQuestionStatusWire::Relayed, r#""relayed""#),
        (
            ClientQuestionStatusWire::NoResponseRecorded,
            r#""no_response_recorded""#,
        ),
        (
            ClientQuestionStatusWire::AnswerRecorded,
            r#""answer_recorded""#,
        ),
    ]);
    check(&[
        (ClientContextTargetKindWire::Claim, r#""claim""#),
        (ClientContextTargetKindWire::Invariant, r#""invariant""#),
        (ClientContextTargetKindWire::Decision, r#""decision""#),
    ]);
    check(&[
        (ClientStatementKindWire::Answer, r#""answer""#),
        (ClientStatementKindWire::Opinion, r#""opinion""#),
    ]);
    assert!(serde_json::from_str::<ClientStatementKindWire>(r#""Opinion""#).is_err());
    assert!(serde_json::from_str::<ClientChannelWire>(r#""Email""#).is_err());
}

#[test]
fn client_opinion_request_and_result_round_trip_with_exact_keys() {
    use ideapot_wire::{
        ClientChannelWire, ClientContextMarkWire, ClientOpinionResultWire, RecordClientAnswerWire,
        RecordClientOpinionWire,
    };
    let opinion = RecordClientOpinionWire {
        command_id: Uuid::from_u128(1),
        topic_id: Uuid::from_u128(2),
        quote: "W".into(),
        speaker: "S".into(),
        channel: ClientChannelWire::Meeting,
        source_time_micros: 1_762_128_000_000_000,
        changes: vec![],
    };
    assert_eq!(
        keys(&opinion),
        [
            "channel",
            "command_id",
            "quote",
            "source_time_micros",
            "speaker",
            "topic_id"
        ]
    );
    // The answer request's keys without `question`.
    let answer = RecordClientAnswerWire {
        command_id: opinion.command_id,
        topic_id: opinion.topic_id,
        question: 1,
        quote: opinion.quote.clone(),
        speaker: opinion.speaker.clone(),
        channel: opinion.channel,
        source_time_micros: opinion.source_time_micros,
        changes: vec![],
    };
    let mut answer_keys = keys(&answer);
    answer_keys.retain(|key| key != "question");
    assert_eq!(keys(&opinion), answer_keys);
    let text = serde_json::to_string(&opinion).unwrap();
    assert_eq!(
        text,
        r#"{"command_id":"00000000-0000-0000-0000-000000000001","topic_id":"00000000-0000-0000-0000-000000000002","quote":"W","speaker":"S","channel":"meeting","source_time_micros":1762128000000000}"#
    );
    assert_eq!(
        serde_json::from_str::<RecordClientOpinionWire>(&text).unwrap(),
        opinion
    );
    // Unknown fields fail, a question among them; an explicit empty list
    // reads as unmarked.
    for extra in [
        text.replace(r#""quote":"W""#, r#""question":1,"quote":"W""#),
        text.replace(r#""speaker":"S""#, r#""speaker":"S","recorder":"m""#),
        text.replace(r#""speaker":"S""#, r#""speaker":"S","kind":"opinion""#),
    ] {
        assert!(
            serde_json::from_str::<RecordClientOpinionWire>(&extra).is_err(),
            "{extra}"
        );
    }
    let empty = text.replace('}', r#","changes":[]}"#);
    assert_eq!(
        serde_json::from_str::<RecordClientOpinionWire>(&empty).unwrap(),
        opinion
    );
    let marked = RecordClientOpinionWire {
        changes: vec![ClientContextMarkWire::Claim {
            claim_id: Uuid::from_u128(3),
            version: 1,
        }],
        ..opinion.clone()
    };
    let mut expected = keys(&opinion);
    expected.push("changes".into());
    expected.sort();
    assert_eq!(keys(&marked), expected);
    let text = serde_json::to_string(&marked).unwrap();
    assert!(
        text.ends_with(r#""source_time_micros":1762128000000000,"changes":[{"claim":{"claim_id":"00000000-0000-0000-0000-000000000003","version":1}}]}"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<RecordClientOpinionWire>(&text).unwrap(),
        marked
    );

    let recorded = ClientOpinionResultWire {
        statement: 2,
        cursor: "c".into(),
        context_topic_version: None,
    };
    assert_eq!(keys(&recorded), ["cursor", "statement"]);
    let text = serde_json::to_string(&recorded).unwrap();
    assert_eq!(text, r#"{"statement":2,"cursor":"c"}"#);
    assert_eq!(
        serde_json::from_str::<ClientOpinionResultWire>(&text).unwrap(),
        recorded
    );
    let advanced = ClientOpinionResultWire {
        context_topic_version: Some(5),
        ..recorded
    };
    assert_eq!(
        keys(&advanced),
        ["context_topic_version", "cursor", "statement"]
    );
    let text = serde_json::to_string(&advanced).unwrap();
    assert_eq!(
        text,
        r#"{"statement":2,"cursor":"c","context_topic_version":5}"#
    );
    assert_eq!(
        serde_json::from_str::<ClientOpinionResultWire>(&text).unwrap(),
        advanced
    );
}

const CLIENT_INTERPRETATION_KEYS: [&str; 5] = ["author", "claim_id", "state", "text", "version"];

#[test]
fn opinions_and_interpretations_add_only_their_keys() {
    use ideapot_wire::{
        ClientAnswerWire, ClientChannelWire, ClientContextCandidatesWire, ClientInterpretationWire,
        ClientOpinionWire, ClientQuestionStatusWire, ClientQuestionWire, ClientRelayWire,
    };
    let interpretation = ClientInterpretationWire {
        claim_id: Uuid::from_u128(7),
        version: 2,
        text: "The pilot slips to April.".into(),
        state: "Uncertainty".into(),
        author: "tracer_observer".into(),
        cited_version: None,
    };
    assert_eq!(keys(&interpretation), CLIENT_INTERPRETATION_KEYS);
    let opinion = ClientOpinionWire {
        statement: 2,
        quote: "Two teams are enough.".into(),
        speaker: "Ms. Han, client PM".into(),
        channel: ClientChannelWire::Email,
        source_time_micros: 1_762_128_000_000_000,
        recorder: "a former member".into(),
        topic_version: 3,
        recorded_at_micros: 1_762_200_000_000_000,
        context_change: None,
        interpretations: vec![],
        corrections: vec![],
        superseded_by: None,
        supersedes: None,
    };
    // An opinion has exactly an answer's keys.
    assert_eq!(keys(&opinion), CLIENT_ANSWER_KEYS);
    let answer = ClientAnswerWire {
        statement: 1,
        quote: "We need the pilot by March.".into(),
        speaker: "Ms. Han, client PM".into(),
        channel: ClientChannelWire::Meeting,
        source_time_micros: 1_762_128_000_000_000,
        recorder: "tracer_owner".into(),
        topic_version: 3,
        recorded_at_micros: 1_762_200_000_000_000,
        context_change: None,
        interpretations: vec![interpretation.clone()],
        corrections: vec![],
        superseded_by: None,
        supersedes: None,
    };
    let mut expected = CLIENT_ANSWER_KEYS.map(String::from).to_vec();
    expected.push("interpretations".into());
    expected.sort();
    assert_eq!(keys(&answer), expected);
    let text = serde_json::to_string(&answer).unwrap();
    assert!(
        text.ends_with(r#""recorded_at_micros":1762200000000000,"interpretations":[{"claim_id":"00000000-0000-0000-0000-000000000007","version":2,"text":"The pilot slips to April.","state":"Uncertainty","author":"tracer_observer"}]}"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<ClientAnswerWire>(&text).unwrap(),
        answer
    );
    let interpreted = ClientOpinionWire {
        interpretations: vec![interpretation],
        ..opinion.clone()
    };
    assert_eq!(keys(&interpreted), expected);

    let relay = ClientRelayWire {
        schema_version: 1,
        topic_version: 3,
        read_at_micros: 5,
        questions: vec![ClientQuestionWire {
            question: 1,
            text: "When is the pilot due?".into(),
            author: "tracer_consultant".into(),
            topic_version: 2,
            posed_at_micros: 1,
            status: ClientQuestionStatusWire::AnswerRecorded,
            answers: vec![answer.clone()],
            relays: vec![],
            no_responses: vec![],
        }],
        context_targets: ClientContextCandidatesWire::default(),
        opinions: vec![interpreted, opinion],
        official: None,
        result_relays: vec![],
        latest_client_review: None,
        review_evidence_candidates: vec![],
    };
    let mut expected = CLIENT_RELAY_KEYS.map(String::from).to_vec();
    expected.push("opinions".into());
    expected.sort();
    assert_eq!(keys(&relay), expected);
    let text = serde_json::to_string(&relay).unwrap();
    assert!(
        text.contains(r#""opinions":[{"statement":2,"quote":"Two teams are enough.","#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<ClientRelayWire>(&text).unwrap(),
        relay
    );
    // The only ids are the interpretations' claim ids.
    let ids: Vec<&str> = text
        .match_indices("00000000-")
        .map(|(at, _)| &text[at..at + 36])
        .collect();
    assert_eq!(
        ids,
        [
            "00000000-0000-0000-0000-000000000007",
            "00000000-0000-0000-0000-000000000007"
        ]
    );
    // Entry 1 and 3 reads (no keys) still read, with no opinions and no
    // interpretations.
    let old: ClientRelayWire = serde_json::from_str(
        r#"{"schema_version":1,"topic_version":3,"read_at_micros":5,"questions":[]}"#,
    )
    .unwrap();
    assert!(old.opinions.is_empty());
    let plain = ClientAnswerWire {
        interpretations: vec![],
        ..answer
    };
    let old: ClientAnswerWire =
        serde_json::from_str(&serde_json::to_string(&plain).unwrap()).unwrap();
    assert!(old.interpretations.is_empty());
    assert_eq!(keys(&old), CLIENT_ANSWER_KEYS);
}

#[test]
fn claim_citations_are_statement_numbers_and_omitted_when_absent() {
    use ideapot_wire::{
        ClaimWire, ClientStatementCandidateWire, ClientStatementCitationWire,
        ClientStatementKindWire, TopicWorkbenchWire, WorkbenchActionWire,
    };
    let cite = |statement: u64| ClientStatementCitationWire {
        statement,
        version: 1,
    };
    assert_eq!(keys(&cite(1)), ["statement", "version"]);

    // Record: no citations keep the earlier request bytes.
    let record = |interprets: Vec<ClientStatementCitationWire>| WorkbenchActionWire::RecordClaim {
        body: "B".into(),
        form: "Claim".into(),
        state: "Conditional assumption".into(),
        evidence: vec![],
        condition: Some("C".into()),
        scope: None,
        review_result: None,
        interprets,
    };
    let uncited = record(vec![]);
    let earlier = r#"{"RecordClaim":{"body":"B","form":"Claim","state":"Conditional assumption","evidence":[],"condition":"C","scope":null,"review_result":null}}"#;
    assert_eq!(serde_json::to_string(&uncited).unwrap(), earlier);
    assert_eq!(
        serde_json::from_str::<WorkbenchActionWire>(earlier).unwrap(),
        uncited
    );
    let cited = record(vec![cite(1), cite(2)]);
    let text = serde_json::to_string(&cited).unwrap();
    assert!(
        text.ends_with(r#""review_result":null,"interprets":[{"statement":1,"version":1},{"statement":2,"version":1}]}}"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<WorkbenchActionWire>(&text).unwrap(),
        cited
    );
    assert!(!text.contains("00000000-"), "{text}");

    // Review: no key keeps the citations, an empty list clears them, a list
    // replaces them.
    let review =
        |interprets: Option<Vec<ClientStatementCitationWire>>| WorkbenchActionWire::ReviewClaim {
            claim_id: Uuid::from_u128(3),
            version: 1,
            condition: None,
            state: "Uncertainty".into(),
            evidence: vec![],
            result: "R".into(),
            interprets,
        };
    let keep = review(None);
    let earlier = r#"{"ReviewClaim":{"claim_id":"00000000-0000-0000-0000-000000000003","version":1,"condition":null,"state":"Uncertainty","evidence":[],"result":"R"}}"#;
    assert_eq!(serde_json::to_string(&keep).unwrap(), earlier);
    assert_eq!(
        serde_json::from_str::<WorkbenchActionWire>(earlier).unwrap(),
        keep
    );
    for (interprets, tail) in [
        (Some(vec![]), r#""result":"R","interprets":[]}}"#),
        (
            Some(vec![cite(1)]),
            r#""result":"R","interprets":[{"statement":1,"version":1}]}}"#,
        ),
    ] {
        let action = review(interprets);
        let text = serde_json::to_string(&action).unwrap();
        assert!(text.ends_with(tail), "{text}");
        assert_eq!(
            serde_json::from_str::<WorkbenchActionWire>(&text).unwrap(),
            action
        );
    }

    // A claim read: the citations are numbers, omitted when there are none.
    let legacy = r#"{"claim_id":"00000000-0000-0000-0000-000000000001","version":1,"body":"Claim","form":"Claim","state":"Uncertainty","contributor":"owner","evidence":[],"inaccessible_evidence_count":0,"condition":null,"scope":null,"review_history":[],"evidence_unavailable_count":0}"#;
    let claim: ClaimWire = serde_json::from_str(legacy).unwrap();
    assert!(claim.interprets.is_empty());
    assert_eq!(serde_json::to_string(&claim).unwrap(), legacy);
    let interpreting = ClaimWire {
        interprets: vec![cite(2)],
        ..claim.clone()
    };
    let mut expected = keys(&claim);
    expected.push("interprets".into());
    expected.sort();
    assert_eq!(keys(&interpreting), expected);
    let text = serde_json::to_string(&interpreting).unwrap();
    assert!(
        text.ends_with(
            r#""evidence_unavailable_count":0,"interprets":[{"statement":2,"version":1}]}"#
        ),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<ClaimWire>(&text).unwrap(),
        interpreting
    );

    // The workbench read: the statements a claim may cite, omitted when the
    // topic has none.
    let workbench = TopicWorkbenchWire {
        schema_version: ideapot_wire::workbench::WORKBENCH_SCHEMA_VERSION,
        topic_id: Uuid::from_u128(1),
        title: "Topic".into(),
        purpose: "Purpose".into(),
        purpose_version: 1,
        purpose_change: None,
        profile: Default::default(),
        topic_version: 3,
        read_at_micros: 5,
        related_members: vec![],
        invariants: vec![],
        materials: vec![],
        claims: vec![],
        relations: vec![],
        summary: vec![],
        inaccessible_evidence_count: 0,
        client_statements: vec![],
        pending_deletions: vec![],
    };
    let plain = serde_json::to_string(&workbench).unwrap();
    assert!(!plain.contains("client_statements"), "{plain}");
    assert_eq!(
        serde_json::from_str::<TopicWorkbenchWire>(&plain).unwrap(),
        workbench
    );
    let candidates = vec![
        ClientStatementCandidateWire {
            statement: 1,
            version: 1,
            kind: ClientStatementKindWire::Answer,
            question: Some(1),
            recorder: "tracer_consultant".into(),
            source_time_micros: 1_762_128_000_000_000,
            superseded_by: None,
        },
        ClientStatementCandidateWire {
            statement: 2,
            version: 1,
            kind: ClientStatementKindWire::Opinion,
            question: None,
            recorder: "a former member".into(),
            source_time_micros: 1_762_128_000_000_000,
            superseded_by: None,
        },
    ];
    for candidate in &candidates {
        assert_eq!(
            keys(candidate),
            [
                "kind",
                "question",
                "recorder",
                "source_time_micros",
                "statement",
                "version"
            ]
        );
    }
    assert_eq!(
        serde_json::to_string(&candidates).unwrap(),
        r#"[{"statement":1,"version":1,"kind":"answer","question":1,"recorder":"tracer_consultant","source_time_micros":1762128000000000},{"statement":2,"version":1,"kind":"opinion","question":null,"recorder":"a former member","source_time_micros":1762128000000000}]"#
    );
    let with = TopicWorkbenchWire {
        client_statements: candidates,
        ..workbench.clone()
    };
    let mut expected = keys(&workbench);
    expected.push("client_statements".into());
    expected.sort();
    assert_eq!(keys(&with), expected);
    let text = serde_json::to_string(&with).unwrap();
    assert_eq!(
        serde_json::from_str::<TopicWorkbenchWire>(&text).unwrap(),
        with
    );
    // Only the topic id is an id; statements carry none.
    assert_eq!(text.matches("00000000-").count(), 1, "{text}");
}

#[test]
fn correction_and_supersession_requests_and_results_round_trip_with_exact_keys() {
    use ideapot_wire::{
        ClientChannelWire, ClientContextMarkWire, ClientCorrectionResultWire,
        ClientSupersessionResultWire, CorrectClientStatementWire, SupersedeClientStatementWire,
    };
    let correct = CorrectClientStatementWire {
        command_id: Uuid::from_u128(1),
        topic_id: Uuid::from_u128(2),
        statement: 1,
        version: 1,
        quote: "W".into(),
        speaker: "S".into(),
        channel: ClientChannelWire::Email,
        source_time_micros: 1_762_128_000_000_000,
        reason: "Typo".into(),
    };
    assert_eq!(
        keys(&correct),
        [
            "channel",
            "command_id",
            "quote",
            "reason",
            "source_time_micros",
            "speaker",
            "statement",
            "topic_id",
            "version"
        ]
    );
    let text = serde_json::to_string(&correct).unwrap();
    assert_eq!(
        text,
        r#"{"command_id":"00000000-0000-0000-0000-000000000001","topic_id":"00000000-0000-0000-0000-000000000002","statement":1,"version":1,"quote":"W","speaker":"S","channel":"email","source_time_micros":1762128000000000,"reason":"Typo"}"#
    );
    assert_eq!(
        serde_json::from_str::<CorrectClientStatementWire>(&text).unwrap(),
        correct
    );
    // Unknown fields fail: a correction never changes the kind, the question
    // or the marks, and names no corrector.
    for extra in [
        text.replace(r#""speaker":"S""#, r#""speaker":"S","question":2"#),
        text.replace(r#""speaker":"S""#, r#""speaker":"S","changes":[]"#),
        text.replace(r#""speaker":"S""#, r#""speaker":"S","corrected_by":"m""#),
    ] {
        assert!(
            serde_json::from_str::<CorrectClientStatementWire>(&extra).is_err(),
            "{extra}"
        );
    }
    let missing = text.replace(r#","reason":"Typo""#, "");
    assert!(serde_json::from_str::<CorrectClientStatementWire>(&missing).is_err());

    let supersede = SupersedeClientStatementWire {
        command_id: Uuid::from_u128(1),
        topic_id: Uuid::from_u128(2),
        supersedes: 1,
        quote: "W".into(),
        speaker: "S".into(),
        channel: ClientChannelWire::Meeting,
        source_time_micros: 1_762_128_000_000_000,
        changes: vec![],
    };
    assert_eq!(
        keys(&supersede),
        [
            "channel",
            "command_id",
            "quote",
            "source_time_micros",
            "speaker",
            "supersedes",
            "topic_id"
        ]
    );
    let text = serde_json::to_string(&supersede).unwrap();
    assert_eq!(
        serde_json::from_str::<SupersedeClientStatementWire>(&text).unwrap(),
        supersede
    );
    let empty = text.replace('}', r#","changes":[]}"#);
    assert_eq!(
        serde_json::from_str::<SupersedeClientStatementWire>(&empty).unwrap(),
        supersede
    );
    for extra in [
        text.replace(r#""speaker":"S""#, r#""speaker":"S","question":1"#),
        text.replace(r#""speaker":"S""#, r#""speaker":"S","recorder":"m""#),
    ] {
        assert!(
            serde_json::from_str::<SupersedeClientStatementWire>(&extra).is_err(),
            "{extra}"
        );
    }
    let marked = SupersedeClientStatementWire {
        changes: vec![ClientContextMarkWire::Decision { wording_version: 1 }],
        ..supersede.clone()
    };
    let mut expected = keys(&supersede);
    expected.push("changes".into());
    expected.sort();
    assert_eq!(keys(&marked), expected);
    let text = serde_json::to_string(&marked).unwrap();
    assert!(
        text.ends_with(r#""changes":[{"decision":{"wording_version":1}}]}"#),
        "{text}"
    );

    let corrected = ClientCorrectionResultWire {
        statement: 1,
        version: 2,
        cursor: "c".into(),
        context_topic_version: None,
    };
    assert_eq!(keys(&corrected), ["cursor", "statement", "version"]);
    let advanced = ClientCorrectionResultWire {
        context_topic_version: Some(5),
        ..corrected.clone()
    };
    assert_eq!(
        keys(&advanced),
        ["context_topic_version", "cursor", "statement", "version"]
    );
    for result in [corrected, advanced] {
        let text = serde_json::to_string(&result).unwrap();
        assert_eq!(
            serde_json::from_str::<ClientCorrectionResultWire>(&text).unwrap(),
            result
        );
    }
    let recorded = ClientSupersessionResultWire {
        statement: 3,
        supersedes: 1,
        cursor: "c".into(),
        context_topic_version: None,
    };
    assert_eq!(keys(&recorded), ["cursor", "statement", "supersedes"]);
    let advanced = ClientSupersessionResultWire {
        context_topic_version: Some(5),
        ..recorded.clone()
    };
    assert_eq!(
        serde_json::to_string(&advanced).unwrap(),
        r#"{"statement":3,"supersedes":1,"cursor":"c","context_topic_version":5}"#
    );
    assert_eq!(
        serde_json::from_str::<ClientSupersessionResultWire>(
            &serde_json::to_string(&recorded).unwrap()
        )
        .unwrap(),
        recorded
    );
}

#[test]
fn corrections_and_supersession_add_only_their_keys_to_a_statement() {
    use ideapot_wire::{
        ClientAnswerWire, ClientChannelWire, ClientCorrectionWire, ClientInterpretationWire,
        ClientOpinionWire, ClientSupersedesWire, ClientWordingWire,
    };
    let answer = ClientAnswerWire {
        statement: 1,
        quote: "We need the pilot by April.".into(),
        speaker: "Ms. Han, client PM".into(),
        channel: ClientChannelWire::Meeting,
        source_time_micros: 1_762_128_000_000_000,
        recorder: "tracer_consultant".into(),
        topic_version: 3,
        recorded_at_micros: 1_762_200_000_000_000,
        context_change: None,
        interpretations: vec![],
        corrections: vec![],
        superseded_by: None,
        supersedes: None,
    };
    assert_eq!(keys(&answer), CLIENT_ANSWER_KEYS);
    assert_eq!(answer.version(), 1);
    let previous = ClientWordingWire {
        version: 1,
        quote: "We need the pilot by March.".into(),
        speaker: "Ms. Han".into(),
        channel: ClientChannelWire::Email,
        source_time_micros: 1_762_041_600_000_000,
    };
    assert_eq!(
        keys(&previous),
        [
            "channel",
            "quote",
            "source_time_micros",
            "speaker",
            "version"
        ]
    );
    let correction = ClientCorrectionWire {
        version: 2,
        reason: "Misheard the month.".into(),
        corrected_by: "tracer_consultant".into(),
        corrected_at_micros: 1_762_300_000_000_000,
        context_topic_version: None,
        previous,
    };
    assert_eq!(
        keys(&correction),
        [
            "corrected_at_micros",
            "corrected_by",
            "previous",
            "reason",
            "version"
        ]
    );
    let advanced = ClientCorrectionWire {
        context_topic_version: Some(4),
        ..correction.clone()
    };
    assert_eq!(
        serde_json::to_string(&advanced).unwrap(),
        r#"{"version":2,"reason":"Misheard the month.","corrected_by":"tracer_consultant","corrected_at_micros":1762300000000000,"context_topic_version":4,"previous":{"version":1,"quote":"We need the pilot by March.","speaker":"Ms. Han","channel":"email","source_time_micros":1762041600000000}}"#
    );
    let corrected = ClientAnswerWire {
        corrections: vec![advanced],
        superseded_by: Some(3),
        ..answer.clone()
    };
    assert_eq!(corrected.version(), 2);
    let mut expected = CLIENT_ANSWER_KEYS.map(String::from).to_vec();
    expected.extend(["corrections".into(), "superseded_by".into()]);
    expected.sort();
    assert_eq!(keys(&corrected), expected);
    let text = serde_json::to_string(&corrected).unwrap();
    assert!(
        text.ends_with(r#""source_time_micros":1762041600000000}}],"superseded_by":3}"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<ClientAnswerWire>(&text).unwrap(),
        corrected
    );
    assert!(!text.contains("00000000-"), "{text}");

    let superseding = ClientOpinionWire {
        statement: 3,
        quote: "Two teams are enough.".into(),
        speaker: "Ms. Han, client PM".into(),
        channel: ClientChannelWire::Email,
        source_time_micros: 1_762_128_000_000_000,
        recorder: "tracer_observer".into(),
        topic_version: 4,
        recorded_at_micros: 1_762_400_000_000_000,
        context_change: None,
        interpretations: vec![],
        corrections: vec![],
        superseded_by: None,
        supersedes: Some(ClientSupersedesWire {
            statement: 1,
            context_topic_version: None,
        }),
    };
    assert_eq!(superseding.version(), 1);
    let text = serde_json::to_string(&superseding).unwrap();
    assert!(
        text.ends_with(r#""recorded_at_micros":1762400000000000,"supersedes":{"statement":1}}"#),
        "{text}"
    );
    let advanced = ClientSupersedesWire {
        statement: 1,
        context_topic_version: Some(5),
    };
    assert_eq!(
        serde_json::to_string(&advanced).unwrap(),
        r#"{"statement":1,"context_topic_version":5}"#
    );

    // An interpretation names the wording it cites only when it is not the
    // current one.
    let interpretation = ClientInterpretationWire {
        claim_id: Uuid::from_u128(7),
        version: 2,
        text: "The pilot slips.".into(),
        state: "Uncertainty".into(),
        author: "tracer_owner".into(),
        cited_version: None,
    };
    assert_eq!(keys(&interpretation), CLIENT_INTERPRETATION_KEYS);
    let stale = ClientInterpretationWire {
        cited_version: Some(1),
        ..interpretation
    };
    let text = serde_json::to_string(&stale).unwrap();
    assert!(
        text.ends_with(r#""author":"tracer_owner","cited_version":1}"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<ClientInterpretationWire>(&text).unwrap(),
        stale
    );
}

#[test]
fn an_impact_client_revision_is_externally_tagged_and_omitted_when_absent() {
    use ideapot_wire::{ClientChannelWire, ClientWordingWire, ImpactClientRevisionWire};
    let previous = ClientWordingWire {
        version: 1,
        quote: "W1".into(),
        speaker: "S".into(),
        channel: ClientChannelWire::Email,
        source_time_micros: 0,
    };
    let corrected = ImpactClientRevisionWire::Corrected {
        version: 2,
        reason: "R".into(),
        corrected_by: "tracer_consultant".into(),
        corrected_at_micros: 5,
        previous: previous.clone(),
    };
    let text = serde_json::to_string(&corrected).unwrap();
    assert_eq!(
        text,
        r#"{"corrected":{"version":2,"reason":"R","corrected_by":"tracer_consultant","corrected_at_micros":5,"previous":{"version":1,"quote":"W1","speaker":"S","channel":"email","source_time_micros":0}}}"#
    );
    assert_eq!(
        serde_json::from_str::<ImpactClientRevisionWire>(&text).unwrap(),
        corrected
    );
    let supersedes = ImpactClientRevisionWire::Supersedes {
        statement: 1,
        previous,
    };
    let text = serde_json::to_string(&supersedes).unwrap();
    assert!(
        text.starts_with(r#"{"supersedes":{"statement":1,"previous":{"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<ImpactClientRevisionWire>(&text).unwrap(),
        supersedes
    );
    assert!(!text.contains("00000000-"), "{text}");
}

#[test]
fn relay_and_no_response_requests_and_results_round_trip_with_exact_keys() {
    use ideapot_wire::{
        ClientChannelWire, ClientNoResponseResultWire, ClientQuestionRelayedResultWire,
        RecordClientNoResponseWire, RecordClientQuestionRelayedWire,
    };
    let relay = RecordClientQuestionRelayedWire {
        command_id: Uuid::from_u128(1),
        topic_id: Uuid::from_u128(2),
        question: 1,
        channel: ClientChannelWire::Email,
        relayed_on_micros: 1_762_128_000_000_000,
    };
    assert_eq!(
        keys(&relay),
        [
            "channel",
            "command_id",
            "question",
            "relayed_on_micros",
            "topic_id"
        ]
    );
    let text = serde_json::to_string(&relay).unwrap();
    assert_eq!(
        text,
        r#"{"command_id":"00000000-0000-0000-0000-000000000001","topic_id":"00000000-0000-0000-0000-000000000002","question":1,"channel":"email","relayed_on_micros":1762128000000000}"#
    );
    assert_eq!(
        serde_json::from_str::<RecordClientQuestionRelayedWire>(&text).unwrap(),
        relay
    );
    // Unknown fields fail: the relayer is always the signed-in member, and
    // nothing about a deadline or a reminder is accepted.
    for extra in [
        text.replace(r#""question":1"#, r#""question":1,"relayer":"m""#),
        text.replace(r#""question":1"#, r#""question":1,"due_on_micros":0"#),
        text.replace(r#""question":1"#, r#""question":1,"note":"n""#),
    ] {
        assert!(
            serde_json::from_str::<RecordClientQuestionRelayedWire>(&extra).is_err(),
            "{extra}"
        );
    }

    let no_response = RecordClientNoResponseWire {
        command_id: Uuid::from_u128(1),
        topic_id: Uuid::from_u128(2),
        question: 1,
        relay: 2,
        checked_on_micros: 1_762_732_800_000_000,
        reason: "No reply after two weeks.".into(),
    };
    assert_eq!(
        keys(&no_response),
        [
            "checked_on_micros",
            "command_id",
            "question",
            "reason",
            "relay",
            "topic_id"
        ]
    );
    let text = serde_json::to_string(&no_response).unwrap();
    assert_eq!(
        text,
        r#"{"command_id":"00000000-0000-0000-0000-000000000001","topic_id":"00000000-0000-0000-0000-000000000002","question":1,"relay":2,"checked_on_micros":1762732800000000,"reason":"No reply after two weeks."}"#
    );
    assert_eq!(
        serde_json::from_str::<RecordClientNoResponseWire>(&text).unwrap(),
        no_response
    );
    for extra in [
        text.replace(r#""relay":2"#, r#""relay":2,"recorder":"m""#),
        text.replace(r#""relay":2"#, r#""relay":2,"no_response":1"#),
        text.replace(r#""relay":2"#, r#""relay":2,"channel":"email""#),
    ] {
        assert!(
            serde_json::from_str::<RecordClientNoResponseWire>(&extra).is_err(),
            "{extra}"
        );
    }
    // The relay number is required: no default picks the latest one.
    assert!(
        serde_json::from_str::<RecordClientNoResponseWire>(&text.replace(r#""relay":2,"#, ""))
            .is_err()
    );

    let relayed = ClientQuestionRelayedResultWire {
        question: 1,
        relay: 2,
        cursor: "c".into(),
    };
    assert_eq!(keys(&relayed), ["cursor", "question", "relay"]);
    let text = serde_json::to_string(&relayed).unwrap();
    assert_eq!(text, r#"{"question":1,"relay":2,"cursor":"c"}"#);
    assert_eq!(
        serde_json::from_str::<ClientQuestionRelayedResultWire>(&text).unwrap(),
        relayed
    );
    let recorded = ClientNoResponseResultWire {
        question: 1,
        no_response: 1,
        cursor: "c".into(),
    };
    assert_eq!(keys(&recorded), ["cursor", "no_response", "question"]);
    let text = serde_json::to_string(&recorded).unwrap();
    assert_eq!(text, r#"{"question":1,"no_response":1,"cursor":"c"}"#);
    assert_eq!(
        serde_json::from_str::<ClientNoResponseResultWire>(&text).unwrap(),
        recorded
    );
}

#[test]
fn relays_and_no_responses_add_only_their_keys_to_a_question() {
    use ideapot_wire::{
        ClientChannelWire, ClientNoResponseWire, ClientQuestionRelayWire, ClientQuestionStatusWire,
        ClientQuestionWire, ClientRelayWire,
    };
    let kept = ClientQuestionWire {
        question: 3,
        text: "Who signs off?".into(),
        author: "tracer_consultant".into(),
        topic_version: 2,
        posed_at_micros: 1,
        status: ClientQuestionStatusWire::NoAnswerRecorded,
        answers: vec![],
        relays: vec![],
        no_responses: vec![],
    };
    // Without relays or no responses the entry 1 key set and bytes stay.
    assert_eq!(keys(&kept), CLIENT_QUESTION_KEYS);
    let text = serde_json::to_string(&kept).unwrap();
    assert_eq!(
        text,
        r#"{"question":3,"text":"Who signs off?","author":"tracer_consultant","topic_version":2,"posed_at_micros":1,"status":"no_answer_recorded","answers":[]}"#
    );
    assert_eq!(
        serde_json::from_str::<ClientQuestionWire>(&text).unwrap(),
        kept
    );

    let first = ClientQuestionRelayWire {
        relay: 1,
        channel: ClientChannelWire::Email,
        relayed_on_micros: 1_727_568_000_000_000,
        relayer: "tracer_owner".into(),
        topic_version: 2,
        recorded_at_micros: 1_762_200_000_000_000,
    };
    assert_eq!(
        keys(&first),
        [
            "channel",
            "recorded_at_micros",
            "relay",
            "relayed_on_micros",
            "relayer",
            "topic_version"
        ]
    );
    let relayed = ClientQuestionWire {
        question: 2,
        status: ClientQuestionStatusWire::Relayed,
        relays: vec![first.clone()],
        ..kept.clone()
    };
    let mut expected = CLIENT_QUESTION_KEYS.map(String::from).to_vec();
    expected.push("relays".into());
    expected.sort();
    assert_eq!(keys(&relayed), expected);
    let text = serde_json::to_string(&relayed).unwrap();
    assert!(
        text.ends_with(r#""status":"relayed","answers":[],"relays":[{"relay":1,"channel":"email","relayed_on_micros":1727568000000000,"relayer":"tracer_owner","topic_version":2,"recorded_at_micros":1762200000000000}]}"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<ClientQuestionWire>(&text).unwrap(),
        relayed
    );

    let no_response = ClientNoResponseWire {
        no_response: 1,
        relay: 2,
        checked_on_micros: 1_762_732_800_000_000,
        reason: "No reply after two weeks.".into(),
        recorder: "a former member".into(),
        topic_version: 2,
        recorded_at_micros: 1_762_800_000_000_000,
    };
    assert_eq!(
        keys(&no_response),
        [
            "checked_on_micros",
            "no_response",
            "reason",
            "recorded_at_micros",
            "recorder",
            "relay",
            "topic_version"
        ]
    );
    let unanswered = ClientQuestionWire {
        question: 1,
        status: ClientQuestionStatusWire::NoResponseRecorded,
        relays: vec![
            first,
            ClientQuestionRelayWire {
                relay: 2,
                channel: ClientChannelWire::Meeting,
                relayed_on_micros: 1_762_128_000_000_000,
                relayer: "tracer_consultant".into(),
                topic_version: 2,
                recorded_at_micros: 1_762_300_000_000_000,
            },
        ],
        no_responses: vec![no_response],
        ..kept.clone()
    };
    let mut expected = CLIENT_QUESTION_KEYS.map(String::from).to_vec();
    expected.push("no_responses".into());
    expected.push("relays".into());
    expected.sort();
    assert_eq!(keys(&unanswered), expected);
    let text = serde_json::to_string(&unanswered).unwrap();
    assert!(
        text.contains(r#""status":"no_response_recorded","answers":[],"relays":[{"relay":1,"#),
        "{text}"
    );
    assert!(
        text.ends_with(r#""no_responses":[{"no_response":1,"relay":2,"checked_on_micros":1762732800000000,"reason":"No reply after two weeks.","recorder":"a former member","topic_version":2,"recorded_at_micros":1762800000000000}]}"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<ClientQuestionWire>(&text).unwrap(),
        unanswered
    );

    let relay = ClientRelayWire {
        schema_version: 1,
        topic_version: 3,
        read_at_micros: 5,
        questions: vec![kept, relayed, unanswered],
        context_targets: Default::default(),
        opinions: vec![],
        official: None,
        result_relays: vec![],
        latest_client_review: None,
        review_evidence_candidates: vec![],
    };
    assert_eq!(keys(&relay), CLIENT_RELAY_KEYS);
    let text = serde_json::to_string(&relay).unwrap();
    assert_eq!(
        serde_json::from_str::<ClientRelayWire>(&text).unwrap(),
        relay
    );
    // No member, account, event, relay or content id is carried, and no
    // elapsed-time, deadline or reading field exists.
    assert!(!text.contains("00000000-"), "{text}");
    assert!(!text.contains("_id"), "{text}");
    for word in [
        "due", "deadline", "overdue", "elapsed", "days", "read_by", "seen",
    ] {
        assert!(!text.contains(&format!(r#""{word}"#)), "{word}: {text}");
    }
}

#[test]
fn result_relay_request_result_and_currency_round_trip_with_exact_keys() {
    use ideapot_wire::{
        ClientChannelWire, OfficialAgreementStateWire, RecordResultReviewRelayWire,
        ResultRelayCurrencyWire, ResultReviewRelayResultWire,
    };
    let request = RecordResultReviewRelayWire {
        command_id: Uuid::from_u128(1),
        topic_id: Uuid::from_u128(2),
        official_version: 1,
        agreement: None,
        channel: ClientChannelWire::Email,
        relayed_on_micros: 1_762_128_000_000_000,
    };
    assert_eq!(
        keys(&request),
        [
            "agreement",
            "channel",
            "command_id",
            "official_version",
            "relayed_on_micros",
            "topic_id"
        ]
    );
    let text = serde_json::to_string(&request).unwrap();
    assert_eq!(
        text,
        r#"{"command_id":"00000000-0000-0000-0000-000000000001","topic_id":"00000000-0000-0000-0000-000000000002","official_version":1,"agreement":null,"channel":"email","relayed_on_micros":1762128000000000}"#
    );
    assert_eq!(
        serde_json::from_str::<RecordResultReviewRelayWire>(&text).unwrap(),
        request
    );
    let under = RecordResultReviewRelayWire {
        agreement: Some(OfficialAgreementStateWire::UnderReconsideration {
            reconsideration: 1,
            since_topic_version: 8,
        }),
        channel: ClientChannelWire::Call,
        ..request.clone()
    };
    let text = serde_json::to_string(&under).unwrap();
    assert!(
        text.contains(
            r#""agreement":{"under_reconsideration":{"reconsideration":1,"since_topic_version":8}},"channel":"call""#
        ),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<RecordResultReviewRelayWire>(&text).unwrap(),
        under
    );
    // Unknown request fields are refused, an official record id included.
    for extra in [r#""relayer":"x""#, r#""official_event_id":"x""#] {
        let text = format!(
            r#"{{"command_id":"00000000-0000-0000-0000-000000000001","topic_id":"00000000-0000-0000-0000-000000000002","official_version":1,"agreement":null,"channel":"email","relayed_on_micros":0,{extra}}}"#
        );
        assert!(serde_json::from_str::<RecordResultReviewRelayWire>(&text).is_err());
    }

    let result = ResultReviewRelayResultWire {
        result_relay: 1,
        official_version: 1,
        cursor: "c".into(),
    };
    assert_eq!(
        keys(&result),
        ["cursor", "official_version", "result_relay"]
    );
    let text = serde_json::to_string(&result).unwrap();
    assert_eq!(
        text,
        r#"{"result_relay":1,"official_version":1,"cursor":"c"}"#
    );
    assert_eq!(
        serde_json::from_str::<ResultReviewRelayResultWire>(&text).unwrap(),
        result
    );

    for (currency, text) in [
        (ResultRelayCurrencyWire::Current, r#""current""#),
        (
            ResultRelayCurrencyWire::ReconsideredSince {
                reconsideration: 1,
                since_topic_version: 8,
            },
            r#"{"reconsidered_since":{"reconsideration":1,"since_topic_version":8}}"#,
        ),
        (
            ResultRelayCurrencyWire::Replaced {
                current_official_version: 2,
            },
            r#"{"replaced":{"current_official_version":2}}"#,
        ),
    ] {
        assert_eq!(serde_json::to_string(&currency).unwrap(), text);
        assert_eq!(
            serde_json::from_str::<ResultRelayCurrencyWire>(text).unwrap(),
            currency
        );
    }
}

#[test]
fn the_result_review_adds_only_its_keys_to_the_client_relay_read() {
    use ideapot_wire::{
        ClientChannelWire, ClientRelayOfficialWire, ClientRelayWire, OfficialAgreementStateWire,
        ResultRelayCurrencyWire, ResultRelayWire,
    };
    let empty = ClientRelayWire {
        schema_version: 1,
        topic_version: 3,
        read_at_micros: 5,
        questions: vec![],
        context_targets: Default::default(),
        opinions: vec![],
        official: None,
        result_relays: vec![],
        latest_client_review: None,
        review_evidence_candidates: vec![],
    };
    // Without official content or result relays the entry 1 key set and
    // bytes stay.
    assert_eq!(keys(&empty), CLIENT_RELAY_KEYS);
    assert_eq!(
        serde_json::to_string(&empty).unwrap(),
        r#"{"schema_version":1,"topic_version":3,"read_at_micros":5,"questions":[]}"#
    );

    let official = ClientRelayOfficialWire {
        official_version: 2,
        wording_version: 2,
        topic_version: 8,
        wording: "Pilot ships in March.".into(),
        conditions: None,
        uncertainty: Some("Vendor lead time.".into()),
        agreement: None,
        officialized_at_micros: 1_762_100_000_000_000,
    };
    assert_eq!(
        keys(&official),
        [
            "agreement",
            "conditions",
            "official_version",
            "officialized_at_micros",
            "topic_version",
            "uncertainty",
            "wording",
            "wording_version"
        ]
    );
    let text = serde_json::to_string(&official).unwrap();
    assert!(text.contains(r#""conditions":null"#), "{text}");
    assert!(text.contains(r#""agreement":null"#), "{text}");

    let replaced = ResultRelayWire {
        result_relay: 1,
        official_version: 1,
        wording_version: 1,
        official_topic_version: 7,
        agreement: None,
        currency: ResultRelayCurrencyWire::Replaced {
            current_official_version: 2,
        },
        wording: "Pilot ships in February.".into(),
        conditions: None,
        uncertainty: None,
        channel: ClientChannelWire::Email,
        relayed_on_micros: 1_762_128_000_000_000,
        relayer: "a former member".into(),
        topic_version: 7,
        recorded_at_micros: 1_762_200_000_000_000,
        reviews: vec![],
    };
    assert_eq!(
        keys(&replaced),
        [
            "agreement",
            "channel",
            "conditions",
            "currency",
            "official_topic_version",
            "official_version",
            "recorded_at_micros",
            "relayed_on_micros",
            "relayer",
            "result_relay",
            "topic_version",
            "uncertainty",
            "wording",
            "wording_version"
        ]
    );
    let under = ResultRelayWire {
        result_relay: 2,
        agreement: Some(OfficialAgreementStateWire::UnderReconsideration {
            reconsideration: 1,
            since_topic_version: 8,
        }),
        relayer: "tracer_observer".into(),
        channel: ClientChannelWire::Call,
        ..replaced.clone()
    };
    assert_eq!(keys(&under), keys(&replaced));

    let relay = ClientRelayWire {
        official: Some(official.clone()),
        result_relays: vec![under, replaced],
        ..empty.clone()
    };
    let mut expected = CLIENT_RELAY_KEYS.map(String::from).to_vec();
    expected.push("official".into());
    expected.push("result_relays".into());
    expected.sort();
    assert_eq!(keys(&relay), expected);
    let text = serde_json::to_string(&relay).unwrap();
    assert!(
        text.contains(r#""currency":{"replaced":{"current_official_version":2}}"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<ClientRelayWire>(&text).unwrap(),
        relay
    );
    // Official content alone adds only `official`.
    let previewable = ClientRelayWire {
        official: Some(official),
        ..empty.clone()
    };
    let mut expected = CLIENT_RELAY_KEYS.map(String::from).to_vec();
    expected.push("official".into());
    expected.sort();
    assert_eq!(keys(&previewable), expected);
    // An entry 1 read (no new keys) still reads.
    assert_eq!(
        serde_json::from_str::<ClientRelayWire>(
            r#"{"schema_version":1,"topic_version":3,"read_at_micros":5,"questions":[]}"#
        )
        .unwrap(),
        empty
    );
    // No member, account, event or content id, and no response, acceptance
    // or execution field.
    assert!(!text.contains("00000000-"), "{text}");
    assert!(!text.contains("_id"), "{text}");
    for word in [
        "accepted",
        "response",
        "execution",
        "halted",
        "agreed_by",
        "officialized_by",
        "premises",
    ] {
        assert!(!text.contains(&format!(r#""{word}"#)), "{word}: {text}");
    }
}

#[test]
fn the_latest_client_relay_adds_only_its_key_to_the_official_content() {
    use ideapot_wire::{
        OfficialAgreementStateWire, OfficialClientRelayWire, OfficialContentWire,
        ResultRelayCurrencyWire,
    };
    let content = OfficialContentWire {
        schema_version: 1,
        topic_version: 8,
        read_at_micros: 9,
        current_wording_version: Some(1),
        current: Some(official_record(1)),
        past: Vec::new(),
        agreement: None,
        reconsiderations: Vec::new(),
        latest_client_relay: None,
        latest_client_review: None,
    };
    // Without a result relay the 5.1 key set and bytes stay.
    let before = keys(&content);
    assert_eq!(
        before,
        [
            "current",
            "current_wording_version",
            "past",
            "read_at_micros",
            "schema_version",
            "topic_version"
        ]
    );
    let legacy = serde_json::to_string(&content).unwrap();
    assert!(!legacy.contains("latest_client_relay"), "{legacy}");
    assert_eq!(
        serde_json::from_str::<OfficialContentWire>(&legacy).unwrap(),
        content
    );

    let latest = OfficialClientRelayWire {
        result_relay: 2,
        official_version: 1,
        relayed_on_micros: 1_762_214_400_000_000,
        agreement: None,
        currency: ResultRelayCurrencyWire::ReconsideredSince {
            reconsideration: 1,
            since_topic_version: 8,
        },
    };
    assert_eq!(
        keys(&latest),
        [
            "agreement",
            "currency",
            "official_version",
            "relayed_on_micros",
            "result_relay"
        ]
    );
    let text = serde_json::to_string(&latest).unwrap();
    assert_eq!(
        text,
        r#"{"result_relay":2,"official_version":1,"relayed_on_micros":1762214400000000,"agreement":null,"currency":{"reconsidered_since":{"reconsideration":1,"since_topic_version":8}}}"#
    );
    let relayed = OfficialContentWire {
        latest_client_relay: Some(OfficialClientRelayWire {
            agreement: Some(OfficialAgreementStateWire::NotCurrent {
                agreed_topic_version: 7,
            }),
            currency: ResultRelayCurrencyWire::Current,
            ..latest
        }),
        ..content
    };
    let mut expected = before;
    expected.push("latest_client_relay".into());
    expected.sort();
    assert_eq!(keys(&relayed), expected);
    let text = serde_json::to_string(&relayed).unwrap();
    assert!(
        text.ends_with(r#""latest_client_relay":{"result_relay":2,"official_version":1,"relayed_on_micros":1762214400000000,"agreement":{"not_current":{"agreed_topic_version":7}},"currency":"current"}}"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<OfficialContentWire>(&text).unwrap(),
        relayed
    );
}

#[test]
fn client_review_request_result_and_enums_round_trip_with_exact_keys() {
    use ideapot_wire::{
        ClientChannelWire, ClientContextMarkWire, ClientReviewOutcomeWire,
        ClientReviewReplacementKindWire, ClientReviewReplacesRequestWire, ClientReviewResultWire,
        MaterialCitationWire, RecordClientReviewWire,
    };
    let request = RecordClientReviewWire {
        command_id: Uuid::from_u128(1),
        topic_id: Uuid::from_u128(2),
        result_relay: 1,
        outcome: ClientReviewOutcomeWire::Accepted,
        conditions: None,
        quote: "We accept v1.".into(),
        speaker: "Ms. Han".into(),
        channel: ClientChannelWire::Meeting,
        source_time_micros: 1_762_128_000_000_000,
        evidence: Some(MaterialCitationWire {
            material_id: Uuid::from_u128(3),
            version: 1,
        }),
        replaces: None,
        changes: vec![],
    };
    // Every option always; the marks only when marked.
    assert_eq!(
        keys(&request),
        [
            "channel",
            "command_id",
            "conditions",
            "evidence",
            "outcome",
            "quote",
            "replaces",
            "result_relay",
            "source_time_micros",
            "speaker",
            "topic_id"
        ]
    );
    let text = serde_json::to_string(&request).unwrap();
    assert_eq!(
        text,
        r#"{"command_id":"00000000-0000-0000-0000-000000000001","topic_id":"00000000-0000-0000-0000-000000000002","result_relay":1,"outcome":"accepted","conditions":null,"quote":"We accept v1.","speaker":"Ms. Han","channel":"meeting","source_time_micros":1762128000000000,"evidence":{"material_id":"00000000-0000-0000-0000-000000000003","version":1},"replaces":null}"#
    );
    assert_eq!(
        serde_json::from_str::<RecordClientReviewWire>(&text).unwrap(),
        request
    );
    let marked = RecordClientReviewWire {
        outcome: ClientReviewOutcomeWire::ChangeRequested,
        evidence: None,
        replaces: Some(ClientReviewReplacesRequestWire::LaterResponse { review: 1 }),
        changes: vec![ClientContextMarkWire::Decision { wording_version: 1 }],
        ..request.clone()
    };
    let mut expected = keys(&request);
    expected.push("changes".into());
    expected.sort();
    assert_eq!(keys(&marked), expected);
    let text = serde_json::to_string(&marked).unwrap();
    assert!(
        text.contains(r#""replaces":{"later_response":{"review":1}},"changes":[{"decision":{"wording_version":1}}]"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<RecordClientReviewWire>(&text).unwrap(),
        marked
    );
    let corrected = RecordClientReviewWire {
        outcome: ClientReviewOutcomeWire::ConditionallyAccepted,
        conditions: Some("After the audit.".into()),
        replaces: Some(ClientReviewReplacesRequestWire::Correction {
            review: 1,
            reason: "Misheard the date.".into(),
        }),
        ..request.clone()
    };
    let text = serde_json::to_string(&corrected).unwrap();
    assert!(
        text.contains(r#""outcome":"conditionally_accepted","conditions":"After the audit.""#),
        "{text}"
    );
    assert!(
        text.contains(r#""replaces":{"correction":{"review":1,"reason":"Misheard the date."}}"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<RecordClientReviewWire>(&text).unwrap(),
        corrected
    );
    // Unknown request fields are refused, a recorder or a review id
    // included; so is a request without an outcome (there is no default).
    let base = r#""command_id":"00000000-0000-0000-0000-000000000001","topic_id":"00000000-0000-0000-0000-000000000002","result_relay":1,"conditions":null,"quote":"q","speaker":"s","channel":"email","source_time_micros":0,"evidence":null,"replaces":null"#;
    for extra in [r#""recorder":"x""#, r#""review_id":"x""#] {
        let text = format!(r#"{{{base},"outcome":"accepted",{extra}}}"#);
        assert!(serde_json::from_str::<RecordClientReviewWire>(&text).is_err());
    }
    assert!(serde_json::from_str::<RecordClientReviewWire>(&format!("{{{base}}}")).is_err());
    let unknown_replacement = format!(
        r#"{{{},"outcome":"accepted","replaces":{{"later_response":{{"review":1,"reason":"x"}}}}}}"#,
        base.replace(r#","replaces":null"#, "")
    );
    assert!(serde_json::from_str::<RecordClientReviewWire>(&unknown_replacement).is_err());

    for (outcome, text) in [
        (ClientReviewOutcomeWire::Accepted, r#""accepted""#),
        (
            ClientReviewOutcomeWire::ConditionallyAccepted,
            r#""conditionally_accepted""#,
        ),
        (ClientReviewOutcomeWire::NotAccepted, r#""not_accepted""#),
        (
            ClientReviewOutcomeWire::ChangeRequested,
            r#""change_requested""#,
        ),
    ] {
        assert_eq!(serde_json::to_string(&outcome).unwrap(), text);
        assert_eq!(
            serde_json::from_str::<ClientReviewOutcomeWire>(text).unwrap(),
            outcome
        );
    }
    for (kind, text) in [
        (
            ClientReviewReplacementKindWire::LaterResponse,
            r#""later_response""#,
        ),
        (
            ClientReviewReplacementKindWire::Correction,
            r#""correction""#,
        ),
    ] {
        assert_eq!(serde_json::to_string(&kind).unwrap(), text);
    }

    let result = ClientReviewResultWire {
        review: 1,
        result_relay: 1,
        official_version: 1,
        context_topic_version: None,
        cursor: "c".into(),
    };
    assert_eq!(
        keys(&result),
        ["cursor", "official_version", "result_relay", "review"]
    );
    let marked_result = ClientReviewResultWire {
        context_topic_version: Some(8),
        ..result.clone()
    };
    assert_eq!(
        keys(&marked_result),
        [
            "context_topic_version",
            "cursor",
            "official_version",
            "result_relay",
            "review"
        ]
    );
    for value in [result, marked_result] {
        let text = serde_json::to_string(&value).unwrap();
        assert_eq!(
            serde_json::from_str::<ClientReviewResultWire>(&text).unwrap(),
            value
        );
    }
}

#[test]
fn client_reviews_add_only_their_keys_to_the_client_relay_and_official_reads() {
    use ideapot_wire::{
        ClientChannelWire, ClientContextChangeWire, ClientContextTargetKindWire,
        ClientContextTargetWire, ClientRelayWire, ClientReviewEvidenceCandidateWire,
        ClientReviewEvidenceWire, ClientReviewOutcomeWire, ClientReviewReplacedByWire,
        ClientReviewReplacementKindWire, ClientReviewReplacesWire, ClientReviewWire,
        LatestClientReviewWire, OfficialContentWire, ResultRelayCurrencyWire, ResultRelayWire,
    };
    let accepted = ClientReviewWire {
        review: 1,
        outcome: ClientReviewOutcomeWire::Accepted,
        conditions: None,
        quote: "We accept v1.".into(),
        speaker: "Ms. Han".into(),
        channel: ClientChannelWire::Meeting,
        source_time_micros: 1_762_128_000_000_000,
        recorder: "tracer_consultant".into(),
        topic_version: 7,
        recorded_at_micros: 1_762_200_000_000_000,
        evidence: None,
        replaces: None,
        replaced_by: Some(ClientReviewReplacedByWire {
            review: 2,
            kind: ClientReviewReplacementKindWire::Correction,
        }),
        context_change: None,
    };
    // Every option always serializes, `null` included.
    assert_eq!(
        keys(&accepted),
        [
            "channel",
            "conditions",
            "context_change",
            "evidence",
            "outcome",
            "quote",
            "recorded_at_micros",
            "recorder",
            "replaced_by",
            "replaces",
            "review",
            "source_time_micros",
            "speaker",
            "topic_version"
        ]
    );
    let corrected = ClientReviewWire {
        review: 2,
        outcome: ClientReviewOutcomeWire::ChangeRequested,
        evidence: Some(ClientReviewEvidenceWire {
            title: "Client mail".into(),
            version: 1,
            current_version: 2,
            available: true,
        }),
        replaces: Some(ClientReviewReplacesWire {
            review: 1,
            kind: ClientReviewReplacementKindWire::Correction,
            reason: Some("Misheard.".into()),
        }),
        replaced_by: None,
        context_change: Some(ClientContextChangeWire {
            topic_version: 8,
            targets: vec![ClientContextTargetWire {
                kind: ClientContextTargetKindWire::Decision,
                version: 1,
                text: "Pilot ships in March.".into(),
            }],
        }),
        ..accepted.clone()
    };
    assert_eq!(keys(&corrected), keys(&accepted));
    let evidence = corrected.evidence.clone().unwrap();
    assert_eq!(
        keys(&evidence),
        ["available", "current_version", "title", "version"]
    );
    assert_eq!(
        keys(&corrected.replaces.clone().unwrap()),
        ["kind", "reason", "review"]
    );
    assert_eq!(keys(&accepted.replaced_by.unwrap()), ["kind", "review"]);
    let text = serde_json::to_string(&corrected).unwrap();
    assert!(
        text.contains(r#""replaces":{"review":1,"kind":"correction","reason":"Misheard."}"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<ClientReviewWire>(&text).unwrap(),
        corrected
    );

    let relay = ResultRelayWire {
        result_relay: 1,
        official_version: 1,
        wording_version: 1,
        official_topic_version: 7,
        agreement: None,
        currency: ResultRelayCurrencyWire::Current,
        wording: "Pilot ships in March.".into(),
        conditions: None,
        uncertainty: None,
        channel: ClientChannelWire::Email,
        relayed_on_micros: 1_762_128_000_000_000,
        relayer: "tracer_consultant".into(),
        topic_version: 7,
        recorded_at_micros: 1_762_200_000_000_000,
        reviews: vec![],
    };
    let without = keys(&relay);
    assert!(!without.contains(&"reviews".to_string()));
    let reviewed = ResultRelayWire {
        reviews: vec![accepted.clone(), corrected],
        ..relay.clone()
    };
    let mut expected = without.clone();
    expected.push("reviews".into());
    expected.sort();
    assert_eq!(keys(&reviewed), expected);

    let latest = LatestClientReviewWire {
        review: 1,
        result_relay: 1,
        official_version: 1,
        outcome: ClientReviewOutcomeWire::Accepted,
        source_time_micros: 1_762_128_000_000_000,
        currency: ResultRelayCurrencyWire::Current,
    };
    assert_eq!(
        keys(&latest),
        [
            "currency",
            "official_version",
            "outcome",
            "result_relay",
            "review",
            "source_time_micros"
        ]
    );
    let candidate = ClientReviewEvidenceCandidateWire {
        material_id: Uuid::from_u128(3),
        version: 2,
        title: "Client mail".into(),
    };
    assert_eq!(keys(&candidate), ["material_id", "title", "version"]);

    let empty = ClientRelayWire {
        schema_version: 1,
        topic_version: 3,
        read_at_micros: 5,
        questions: vec![],
        context_targets: Default::default(),
        opinions: vec![],
        official: None,
        result_relays: vec![relay],
        latest_client_review: None,
        review_evidence_candidates: vec![],
    };
    // Without a response or a citable material the entry 7 key set stays.
    let mut entry7 = CLIENT_RELAY_KEYS.map(String::from).to_vec();
    entry7.push("result_relays".into());
    entry7.sort();
    assert_eq!(keys(&empty), entry7);
    let full = ClientRelayWire {
        result_relays: vec![reviewed],
        latest_client_review: Some(latest),
        review_evidence_candidates: vec![candidate],
        ..empty.clone()
    };
    let mut expected = entry7.clone();
    expected.push("latest_client_review".into());
    expected.push("review_evidence_candidates".into());
    expected.sort();
    assert_eq!(keys(&full), expected);
    let text = serde_json::to_string(&full).unwrap();
    assert_eq!(
        serde_json::from_str::<ClientRelayWire>(&text).unwrap(),
        full
    );
    // The only id is the evidence candidate's material id; no response,
    // member, account, event or content id.
    assert_eq!(text.matches("00000000-").count(), 1, "{text}");
    for word in ["review_id", "recorder_id", "event_id", "content_id"] {
        assert!(!text.contains(word), "{word}: {text}");
    }

    let content = OfficialContentWire {
        schema_version: 1,
        topic_version: 8,
        read_at_micros: 9,
        current_wording_version: Some(1),
        current: Some(official_record(1)),
        past: Vec::new(),
        agreement: None,
        reconsiderations: Vec::new(),
        latest_client_relay: None,
        latest_client_review: None,
    };
    let before = keys(&content);
    let legacy = serde_json::to_string(&content).unwrap();
    assert!(!legacy.contains("latest_client_review"), "{legacy}");
    let reviewed = OfficialContentWire {
        latest_client_review: Some(latest),
        ..content
    };
    let mut expected = before;
    expected.push("latest_client_review".into());
    expected.sort();
    assert_eq!(keys(&reviewed), expected);
    let text = serde_json::to_string(&reviewed).unwrap();
    assert!(
        text.ends_with(r#""latest_client_review":{"review":1,"result_relay":1,"official_version":1,"outcome":"accepted","source_time_micros":1762128000000000,"currency":"current"}}"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<OfficialContentWire>(&text).unwrap(),
        reviewed
    );
}

#[test]
fn a_client_review_row_adds_only_its_key_to_an_impact_change() {
    use ideapot_wire::{
        workbench::ChangeTargetWire, ClientChannelWire, ClientReviewOutcomeWire,
        ImpactCauseKindWire, ImpactClaimRoleWire, ImpactClientReviewWire,
    };
    let sparse = sparse_impact_change();
    let before = keys(&sparse);
    assert!(!before.contains(&"client_review".to_string()));
    let review = ImpactClientReviewWire {
        review: 2,
        result_relay: 1,
        official_version: 1,
        outcome: ClientReviewOutcomeWire::ChangeRequested,
        quote: "Change the date.".into(),
        speaker: "Ms. Han".into(),
        channel: ClientChannelWire::Email,
        source_time_micros: 1_762_128_000_000_000,
        recorder: "tracer_consultant".into(),
        topic_version: 7,
        recorded_at_micros: 1_762_200_000_000_000,
        targets: vec![],
    };
    assert_eq!(
        keys(&review),
        [
            "channel",
            "official_version",
            "outcome",
            "quote",
            "recorded_at_micros",
            "recorder",
            "result_relay",
            "review",
            "source_time_micros",
            "speaker",
            "targets",
            "topic_version"
        ]
    );
    let row = ideapot_wire::ImpactChangeWire {
        kinds: vec![ImpactCauseKindWire::ClientReviewRecorded],
        client_review: Some(review),
        ..sparse
    };
    let mut expected = before;
    expected.push("client_review".into());
    expected.sort();
    assert_eq!(keys(&row), expected);
    let text = serde_json::to_string(&row).unwrap();
    assert!(
        text.contains(r#""kinds":["client_review_recorded"]"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<ideapot_wire::ImpactChangeWire>(&text).unwrap(),
        row
    );
    assert_eq!(
        serde_json::to_string(&ImpactClaimRoleWire::ChangedByClientReview).unwrap(),
        r#""changed_by_client_review""#
    );
    let target = ChangeTargetWire::ClientReview {
        id: Uuid::from_u128(4),
    };
    let text = serde_json::to_string(&target).unwrap();
    assert_eq!(
        text,
        r#"{"ClientReview":{"id":"00000000-0000-0000-0000-000000000004"}}"#
    );
    assert_eq!(
        serde_json::from_str::<ChangeTargetWire>(&text).unwrap(),
        target
    );
}

#[test]
fn client_relay_summary_has_fixed_keys_and_null_options() {
    use ideapot_wire::{ClientRelaySummaryOfficialWire, ClientRelaySummaryWire};
    let mut summary = ClientRelaySummaryWire {
        schema_version: 1,
        topic_version: 4,
        read_at_micros: 5,
        questions: 2,
        unconfirmed_questions: 2,
        no_response_questions: 1,
        statements: 0,
        official: None,
    };
    let text = serde_json::to_string(&summary).unwrap();
    assert_eq!(
        text,
        r#"{"schema_version":1,"topic_version":4,"read_at_micros":5,"questions":2,"unconfirmed_questions":2,"no_response_questions":1,"statements":0,"official":null}"#
    );
    assert_eq!(
        serde_json::from_str::<ClientRelaySummaryWire>(&text).unwrap(),
        summary
    );
    summary.official = Some(ClientRelaySummaryOfficialWire {
        official_version: 1,
        latest_client_relay: None,
        latest_client_review: None,
    });
    let text = serde_json::to_string(&summary).unwrap();
    assert!(text.ends_with(
        r#""official":{"official_version":1,"latest_client_relay":null,"latest_client_review":null}}"#
    ));
    assert_eq!(
        serde_json::from_str::<ClientRelaySummaryWire>(&text).unwrap(),
        summary
    );
}

#[test]
fn client_relay_attention_screen_round_trips_without_being_a_topic_anchor() {
    use ideapot_wire::AttentionScreenWire;
    assert!(!AttentionScreenWire::ClientRelay.is_topic());
    assert_eq!(
        serde_json::to_string(&AttentionScreenWire::ClientRelay).unwrap(),
        r#""client_relay""#
    );
    assert_eq!(
        serde_json::from_str::<AttentionScreenWire>(r#""client_relay""#).unwrap(),
        AttentionScreenWire::ClientRelay
    );
}

#[test]
fn artifact_impacts_are_omitted_when_empty_and_keep_a_fixed_key_set_when_present() {
    use ideapot_wire::artifact::{
        ArtifactDraftWire, ArtifactImpactReconsiderationStatusWire,
        ArtifactImpactReconsiderationWire, ArtifactImpactWire, DraftStandingWire,
    };
    let draft = ArtifactDraftWire {
        kind: "PRD".into(),
        version: 2,
        generated_topic_version: 6,
        official_version: 1,
        wording_version: 1,
        official_topic_version: 5,
        generated_by: "owner".into(),
        standing: DraftStandingWire::ReviewNeeded,
        status: ideapot_wire::artifact::ArtifactStatusWire::Draft,
        superseded: false,
        mark: None,
        update: None,
        pending: None,
        body: Some("# PRD draft".into()),
        sections: vec![],
        impacts: vec![],
        impacts_unavailable: false,
    };
    let plain = serde_json::to_string(&draft).unwrap();
    assert!(!plain.contains("impacts"), "{plain}");
    assert_eq!(
        serde_json::from_str::<ArtifactDraftWire>(&plain).unwrap(),
        draft,
        "an earlier body without the key still reads"
    );
    let impact = ArtifactImpactWire {
        kind: "UX".into(),
        draft_version: 2,
        official_version: 1,
        generated_topic_version: 6,
        current_topic_version: 9,
        part: None,
        reconsideration: Some(ArtifactImpactReconsiderationWire {
            number: 1,
            status: ArtifactImpactReconsiderationStatusWire::NoChangeNeeded,
        }),
        cause: "Invariant 1 was revised: version 1 → 2.".into(),
        change_topic_version: None,
    };
    let keys_of_impact = [
        "cause",
        "change_topic_version",
        "current_topic_version",
        "draft_version",
        "generated_topic_version",
        "kind",
        "official_version",
        "part",
        "reconsideration",
    ];
    assert_eq!(keys(&impact), keys_of_impact);
    let with = ArtifactDraftWire {
        impacts: vec![impact.clone()],
        ..draft
    };
    let text = serde_json::to_string(&with).unwrap();
    assert!(
        text.contains(
            r#""impacts":[{"kind":"UX","draft_version":2,"official_version":1,"generated_topic_version":6,"current_topic_version":9,"part":null,"reconsideration":{"number":1,"status":"no_change_needed"},"cause":"Invariant 1 was revised: version 1 → 2.","change_topic_version":null}]"#
        ),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<ArtifactDraftWire>(&text).unwrap(),
        with
    );

    // A failed assessment is its own flag, omitted when false.
    let failed = ArtifactDraftWire {
        impacts_unavailable: true,
        ..with.clone()
    };
    let failed_text = serde_json::to_string(&failed).unwrap();
    assert!(
        failed_text.contains(r#""impacts_unavailable":true"#),
        "{failed_text}"
    );
    assert!(!text.contains("impacts_unavailable"));
    assert_eq!(
        serde_json::from_str::<ArtifactDraftWire>(&failed_text).unwrap(),
        failed
    );

    // The S-09 row omits the list when empty, so earlier rows keep their bytes.
    let mut row = sparse_impact_change();
    assert!(!serde_json::to_string(&row)
        .unwrap()
        .contains("generated_drafts"));
    row.generated_drafts = vec![impact];
    let text = serde_json::to_string(&row).unwrap();
    assert!(
        text.contains(r#""generated_drafts":[{"kind":"UX","draft_version":2"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<ideapot_wire::ImpactChangeWire>(&text).unwrap(),
        row
    );
}

#[test]
fn artifact_update_and_mark_requests_and_results_round_trip_with_exact_keys() {
    use ideapot_wire::artifact::{
        MarkArtifactResultWire, MarkArtifactWire, UpdateArtifactResultWire, UpdateArtifactWire,
    };
    let update = UpdateArtifactWire {
        command_id: Uuid::from_u128(1),
        topic_id: Uuid::from_u128(2),
        kind: "architecture".into(),
        base_version: 3,
        topic_version: 9,
        official_version: 2,
        generated_version: 4,
    };
    assert_eq!(
        keys(&update),
        [
            "base_version",
            "command_id",
            "generated_version",
            "kind",
            "official_version",
            "topic_id",
            "topic_version"
        ]
    );
    let text = serde_json::to_string(&update).unwrap();
    assert_eq!(
        text,
        r#"{"command_id":"00000000-0000-0000-0000-000000000001","topic_id":"00000000-0000-0000-0000-000000000002","kind":"architecture","base_version":3,"topic_version":9,"official_version":2,"generated_version":4}"#
    );
    assert_eq!(
        serde_json::from_str::<UpdateArtifactWire>(&text).unwrap(),
        update
    );
    let mark = MarkArtifactWire {
        command_id: Uuid::from_u128(1),
        topic_id: Uuid::from_u128(2),
        kind: "story".into(),
        version: 3,
        topic_version: 9,
        official_version: 2,
        generated_version: 4,
    };
    assert_eq!(
        keys(&mark),
        [
            "command_id",
            "generated_version",
            "kind",
            "official_version",
            "topic_id",
            "topic_version",
            "version"
        ]
    );
    let text = serde_json::to_string(&mark).unwrap();
    assert_eq!(
        text,
        r#"{"command_id":"00000000-0000-0000-0000-000000000001","topic_id":"00000000-0000-0000-0000-000000000002","kind":"story","version":3,"topic_version":9,"official_version":2,"generated_version":4}"#
    );
    assert_eq!(
        serde_json::from_str::<MarkArtifactWire>(&text).unwrap(),
        mark
    );

    let updated = UpdateArtifactResultWire {
        version: 4,
        cursor: "c".into(),
    };
    assert_eq!(keys(&updated), ["cursor", "version"]);
    let text = serde_json::to_string(&updated).unwrap();
    assert_eq!(text, r#"{"version":4,"cursor":"c"}"#);
    assert_eq!(
        serde_json::from_str::<UpdateArtifactResultWire>(&text).unwrap(),
        updated
    );
    let marked = MarkArtifactResultWire {
        version: 4,
        cursor: "c".into(),
    };
    assert_eq!(keys(&marked), ["cursor", "version"]);
    let text = serde_json::to_string(&marked).unwrap();
    assert_eq!(text, r#"{"version":4,"cursor":"c"}"#);
    assert_eq!(
        serde_json::from_str::<MarkArtifactResultWire>(&text).unwrap(),
        marked
    );
}

#[test]
fn artifact_update_and_mark_requests_reject_any_unknown_key_such_as_a_part_or_a_cause() {
    use ideapot_wire::artifact::{MarkArtifactWire, UpdateArtifactWire};
    let update = r#""command_id":"00000000-0000-0000-0000-000000000001","topic_id":"00000000-0000-0000-0000-000000000002","kind":"ux","base_version":3,"topic_version":9,"official_version":2,"generated_version":4"#;
    let mark = r#""command_id":"00000000-0000-0000-0000-000000000001","topic_id":"00000000-0000-0000-0000-000000000002","kind":"epic","version":3,"topic_version":9,"official_version":2,"generated_version":4"#;
    let exact = format!("{{{update}}}");
    let parsed = serde_json::from_str::<UpdateArtifactWire>(&exact).unwrap();
    assert_eq!(serde_json::to_string(&parsed).unwrap(), exact);
    let exact = format!("{{{mark}}}");
    let parsed = serde_json::from_str::<MarkArtifactWire>(&exact).unwrap();
    assert_eq!(serde_json::to_string(&parsed).unwrap(), exact);
    for extra in [
        r#""parts":["Official decision"]"#,
        r#""causes":["Injected cause"]"#,
        r#""body":"Injected text""#,
        r#""status":"official_marked""#,
        r#""draft_kind":"prd""#,
    ] {
        for (base, name) in [(update, "update"), (mark, "mark")] {
            let text = format!("{{{base},{extra}}}");
            let parsed = if name == "update" {
                serde_json::from_str::<UpdateArtifactWire>(&text).map(|_| ())
            } else {
                serde_json::from_str::<MarkArtifactWire>(&text).map(|_| ())
            };
            let error = parsed.expect_err("the request names no part, cause or text");
            assert!(
                error.to_string().contains("unknown field"),
                "{name}: {error}"
            );
        }
    }
    // The kind is required and nothing infers it: a PRD request is not a
    // request without a kind.
    let update_text = format!("{{{}}}", update.replace("\"kind\":\"ux\",", ""));
    let mark_text = format!("{{{}}}", mark.replace("\"kind\":\"epic\",", ""));
    for error in [
        serde_json::from_str::<UpdateArtifactWire>(&update_text).unwrap_err(),
        serde_json::from_str::<MarkArtifactWire>(&mark_text).unwrap_err(),
    ] {
        assert!(
            error.to_string().contains("missing field `kind`"),
            "{error}"
        );
    }
    // The update names its base and the mark its version: neither reads the other's.
    assert!(serde_json::from_str::<UpdateArtifactWire>(&format!("{{{mark}}}")).is_err());
    assert!(serde_json::from_str::<MarkArtifactWire>(&format!("{{{update}}}")).is_err());
}

#[test]
fn artifact_status_mark_update_and_pending_have_fixed_keys_and_are_omitted_when_absent() {
    use ideapot_wire::artifact::{
        ArtifactDraftWire, ArtifactMarkWire, ArtifactPartBasisWire, ArtifactPartDiffWire,
        ArtifactPendingPartWire, ArtifactPendingWire, ArtifactSectionWire, ArtifactStatusWire,
        ArtifactUpdateWire, DraftStandingWire,
    };
    let basis = ArtifactPartBasisWire {
        rendered_version: 2,
        topic_version: 9,
        official_version: 1,
        wording_version: 1,
        official_topic_version: 5,
    };
    assert_eq!(
        keys(&basis),
        [
            "official_topic_version",
            "official_version",
            "rendered_version",
            "topic_version",
            "wording_version"
        ]
    );
    let section = ArtifactSectionWire {
        heading: "Official decision".into(),
        basis,
        lineage: vec![],
    };
    assert_eq!(keys(&section), ["basis", "heading", "lineage"]);
    let draft = ArtifactDraftWire {
        kind: "PRD".into(),
        version: 2,
        generated_topic_version: 9,
        official_version: 1,
        wording_version: 1,
        official_topic_version: 5,
        generated_by: "owner".into(),
        standing: DraftStandingWire::Current,
        status: ArtifactStatusWire::Draft,
        superseded: false,
        mark: None,
        update: None,
        pending: None,
        body: Some("# PRD draft".into()),
        sections: vec![section],
        impacts: vec![],
        impacts_unavailable: false,
    };
    // Without a mark, an update or anything pending the three keys are omitted;
    // the status and the superseded flag are always there.
    assert_eq!(
        keys(&draft),
        [
            "body",
            "generated_by",
            "generated_topic_version",
            "kind",
            "official_topic_version",
            "official_version",
            "sections",
            "standing",
            "status",
            "superseded",
            "version",
            "wording_version"
        ]
    );
    let plain = serde_json::to_string(&draft).unwrap();
    assert!(
        plain.contains(r#""standing":"current","status":"draft","superseded":false,"body":"#),
        "{plain}"
    );
    for absent in ["\"mark\"", "\"update\"", "\"pending\""] {
        assert!(!plain.contains(absent), "{absent}: {plain}");
    }
    assert_eq!(
        serde_json::from_str::<ArtifactDraftWire>(&plain).unwrap(),
        draft
    );

    let mark = ArtifactMarkWire {
        marked_by: "observer".into(),
        marked_topic_version: 9,
    };
    assert_eq!(keys(&mark), ["marked_by", "marked_topic_version"]);
    let part = ArtifactPartDiffWire {
        heading: "Open dissent and unresolved points".into(),
        regenerated: true,
        changed: true,
        causes: vec!["Objection 1 was raised.".into()],
        before: Some("## Open dissent and unresolved points\n\nBefore\n".into()),
        after: Some("## Open dissent and unresolved points\n\nAfter\n".into()),
    };
    assert_eq!(
        keys(&part),
        [
            "after",
            "before",
            "causes",
            "changed",
            "heading",
            "regenerated"
        ]
    );
    let kept = ArtifactPartDiffWire {
        heading: "Official decision".into(),
        regenerated: false,
        changed: false,
        causes: vec![],
        before: None,
        after: None,
    };
    // A part that was not rendered again keeps its fixed keys, as null.
    assert_eq!(
        serde_json::to_string(&kept).unwrap(),
        r#"{"heading":"Official decision","regenerated":false,"changed":false,"causes":[],"before":null,"after":null}"#
    );
    let update = ArtifactUpdateWire {
        base_version: 1,
        diff_hidden: false,
        parts: vec![kept, part],
    };
    assert_eq!(keys(&update), ["base_version", "diff_hidden", "parts"]);
    let pending = ArtifactPendingWire {
        parts: vec![ArtifactPendingPartWire {
            heading: "Premises and evidence".into(),
            causes: vec!["Material 2 was registered.".into()],
        }],
        undetermined: false,
    };
    assert_eq!(keys(&pending), ["parts", "undetermined"]);
    assert_eq!(keys(&pending.parts[0]), ["causes", "heading"]);
    let full = ArtifactDraftWire {
        status: ArtifactStatusWire::OfficialMarked,
        superseded: true,
        mark: Some(mark),
        update: Some(update),
        pending: Some(pending),
        ..draft
    };
    let text = serde_json::to_string(&full).unwrap();
    assert!(
        text.contains(
            r#""status":"official_marked","superseded":true,"mark":{"marked_by":"observer","marked_topic_version":9},"update":{"base_version":1,"diff_hidden":false,"parts":["#
        ),
        "{text}"
    );
    assert!(
        text.contains(
            r#""pending":{"parts":[{"heading":"Premises and evidence","causes":["Material 2 was registered."]}],"undetermined":false},"body":"#
        ),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<ArtifactDraftWire>(&text).unwrap(),
        full
    );
    assert!(!text.contains("-0000-"), "no identifier in a draft: {text}");
    for (status, wire) in [
        (ArtifactStatusWire::Draft, r#""draft""#),
        (ArtifactStatusWire::OfficialMarked, r#""official_marked""#),
    ] {
        assert_eq!(serde_json::to_string(&status).unwrap(), wire);
        assert_eq!(
            serde_json::from_str::<ArtifactStatusWire>(wire).unwrap(),
            status
        );
    }
}

#[test]
fn the_artifact_kind_choices_are_exactly_five_in_screen_order_and_labels_map_back() {
    use ideapot_wire::artifact::{artifact_kind_label, artifact_kind_value, ARTIFACT_KINDS};
    assert_eq!(
        ARTIFACT_KINDS,
        [
            ("prd", "PRD"),
            ("ux", "UX"),
            ("architecture", "Architecture"),
            ("epic", "Epic"),
            ("story", "Story"),
        ]
    );
    for (value, label) in ARTIFACT_KINDS {
        assert_eq!(artifact_kind_value(label), Some(value));
        assert_eq!(artifact_kind_label(value), Some(label));
    }
    assert_eq!(artifact_kind_label("PRD"), None);
    for other in ["prd", "Ux", "", "Design"] {
        assert_eq!(artifact_kind_value(other), None, "{other:?}");
    }
}

#[test]
fn concept_requests_round_trip_with_exact_keys_and_reject_any_unknown_key() {
    use ideapot_wire::concept::{
        AddMeaningWire, ConceptSourceChoiceWire, ConceptSourceKindWire, CorrectMeaningWire,
        CreateConceptWire,
    };
    let sources = vec![
        ConceptSourceChoiceWire {
            kind: ConceptSourceKindWire::Statement,
            handle: 3,
            version: 2,
        },
        ConceptSourceChoiceWire {
            kind: ConceptSourceKindWire::Material,
            handle: 1,
            version: 4,
        },
    ];
    let create = CreateConceptWire {
        command_id: Uuid::from_u128(1),
        topic_id: Uuid::from_u128(2),
        term: "Account".into(),
        text: "A billing entity".into(),
        candidate_snapshot: 77,
        sources: sources.clone(),
    };
    assert_eq!(
        keys(&create),
        [
            "candidate_snapshot",
            "command_id",
            "sources",
            "term",
            "text",
            "topic_id"
        ]
    );
    let text = serde_json::to_string(&create).unwrap();
    assert_eq!(
        text,
        r#"{"command_id":"00000000-0000-0000-0000-000000000001","topic_id":"00000000-0000-0000-0000-000000000002","term":"Account","text":"A billing entity","candidate_snapshot":77,"sources":[{"kind":"statement","handle":3,"version":2},{"kind":"material","handle":1,"version":4}]}"#
    );
    assert_eq!(
        serde_json::from_str::<CreateConceptWire>(&text).unwrap(),
        create
    );
    let add = AddMeaningWire {
        command_id: Uuid::from_u128(1),
        topic_id: Uuid::from_u128(2),
        concept: 1,
        text: "A login identity".into(),
        candidate_snapshot: 0,
        sources: Vec::new(),
    };
    assert_eq!(
        keys(&add),
        [
            "candidate_snapshot",
            "command_id",
            "concept",
            "sources",
            "text",
            "topic_id"
        ]
    );
    let correct = CorrectMeaningWire {
        command_id: Uuid::from_u128(1),
        topic_id: Uuid::from_u128(2),
        concept: 1,
        meaning: 2,
        version: 3,
        text: "New".into(),
        reason: "Why".into(),
        candidate_snapshot: 9,
        sources,
    };
    assert_eq!(
        keys(&correct),
        [
            "candidate_snapshot",
            "command_id",
            "concept",
            "meaning",
            "reason",
            "sources",
            "text",
            "topic_id",
            "version"
        ]
    );
    for original in [
        serde_json::to_string(&create).unwrap(),
        serde_json::to_string(&add).unwrap(),
        serde_json::to_string(&correct).unwrap(),
    ] {
        // Any extra key, such as an id of a member, a material or a content, is
        // refused, on the request and on each chosen source.
        let with_extra = original.replacen('{', r#"{"material_id":"x","#, 1);
        assert!(serde_json::from_str::<CreateConceptWire>(&with_extra).is_err());
        assert!(serde_json::from_str::<AddMeaningWire>(&with_extra).is_err());
        assert!(serde_json::from_str::<CorrectMeaningWire>(&with_extra).is_err());
    }
    assert!(serde_json::from_str::<ConceptSourceChoiceWire>(
        r#"{"kind":"material","handle":1,"version":1,"material_id":"x"}"#
    )
    .is_err());
    assert!(serde_json::from_str::<ConceptSourceChoiceWire>(
        r#"{"kind":"claim","handle":1,"version":1}"#
    )
    .is_err());
    assert!(
        serde_json::from_str::<ConceptSourceChoiceWire>(r#"{"kind":"material","handle":1}"#)
            .is_err()
    );
}

#[test]
fn the_concept_read_has_a_fixed_key_set_with_null_for_what_is_absent_and_no_ids() {
    use ideapot_wire::concept::{
        ConceptMaterialCandidateWire, ConceptResultWire, ConceptSourceKindWire, ConceptSourceWire,
        ConceptStatementCandidateWire, ConceptWire, ConceptsWire, MeaningVersionWire, MeaningWire,
    };
    let version = |number, reason: Option<&str>, sources| MeaningVersionWire {
        version: number,
        text: "A billing entity".into(),
        recorded_by: "mina".into(),
        reason: reason.map(Into::into),
        sources,
        correction_impact: None,
    };
    let read = ConceptsWire {
        schema_version: 1,
        topic_version: 5,
        read_at_micros: 7,
        candidate_snapshot: 11,
        concepts: vec![ConceptWire {
            concept: 1,
            term: "Account".into(),
            recorded_by: "zara".into(),
            meanings: vec![MeaningWire {
                meaning: 1,
                current: version(
                    2,
                    Some("Billing"),
                    vec![
                        ConceptSourceWire {
                            kind: ConceptSourceKindWire::Material,
                            handle: 1,
                            title: Some("Pilot log".into()),
                            version: 1,
                            current_version: 2,
                            connector: false,
                        },
                        ConceptSourceWire {
                            kind: ConceptSourceKindWire::Statement,
                            handle: 3,
                            title: None,
                            version: 1,
                            current_version: 1,
                            connector: false,
                        },
                    ],
                ),
                previous: vec![version(1, None, Vec::new())],
            }],
        }],
        material_candidates: vec![ConceptMaterialCandidateWire {
            handle: 1,
            title: "Pilot log".into(),
            version: 2,
        }],
        statement_candidates: vec![ConceptStatementCandidateWire {
            statement: 3,
            version: 1,
        }],
        relations: Vec::new(),
        links: Vec::new(),
        link_snapshot: 0,
        target_snapshot: 0,
        target_candidates: Vec::new(),
    };
    assert_eq!(
        keys(&read),
        [
            "candidate_snapshot",
            "concepts",
            "link_snapshot",
            "links",
            "material_candidates",
            "read_at_micros",
            "relations",
            "schema_version",
            "statement_candidates",
            "target_candidates",
            "target_snapshot",
            "topic_version"
        ]
    );
    let text = serde_json::to_string(&read).unwrap();
    assert_eq!(serde_json::from_str::<ConceptsWire>(&text).unwrap(), read);
    // Absent fields serialize as null; the key set never varies.
    assert!(text.contains(r#""reason":null"#));
    assert!(text.contains(r#""title":null"#));
    assert!(text.contains(r#""kind":"material""#) && text.contains(r#""kind":"statement""#));
    assert!(!text.contains("uuid") && !text.contains("_id"), "{text}");
    let result = ConceptResultWire {
        concept: 1,
        meaning: 2,
        version: 3,
        cursor: "c".into(),
    };
    assert_eq!(keys(&result), ["concept", "cursor", "meaning", "version"]);
}

#[test]
fn the_concept_change_kind_is_snake_case_and_the_limits_are_the_plans() {
    use ideapot_wire::{
        ChangeKind, CONCEPT_CANDIDATE_SNAPSHOT_MAX, CONCEPT_MAX_SOURCES, CONCEPT_MEANING_MAX_CHARS,
        CONCEPT_REASON_MAX_CHARS, CONCEPT_TERM_MAX_CHARS,
    };
    assert_eq!(CONCEPT_CANDIDATE_SNAPSHOT_MAX, 9_007_199_254_740_991);
    assert_eq!(
        serde_json::to_string(&ChangeKind::Concept).unwrap(),
        r#""concept""#
    );
    assert_eq!(
        serde_json::from_str::<ChangeKind>(r#""concept""#).unwrap(),
        ChangeKind::Concept
    );
    assert_eq!(
        (
            CONCEPT_TERM_MAX_CHARS,
            CONCEPT_MEANING_MAX_CHARS,
            CONCEPT_REASON_MAX_CHARS,
            CONCEPT_MAX_SOURCES
        ),
        (120, 4000, 1000, 10)
    );
}

#[test]
fn the_delivery_change_kind_is_snake_case_and_distinct_from_the_concept_kind() {
    use ideapot_wire::{ChangeKind, ChangeNotificationWire};
    assert_eq!(
        serde_json::to_string(&ChangeKind::Delivery).unwrap(),
        r#""delivery""#
    );
    assert_eq!(
        serde_json::from_str::<ChangeKind>(r#""delivery""#).unwrap(),
        ChangeKind::Delivery
    );
    assert_ne!(ChangeKind::Delivery, ChangeKind::Concept);
    assert_ne!(ChangeKind::Delivery, ChangeKind::Unknown);
    // Other spellings are unknown kinds, never the delivery kind.
    for other in [r#""Delivery""#, r#""handoff""#, r#""deliveries""#] {
        assert_eq!(
            serde_json::from_str::<ChangeKind>(other).unwrap(),
            ChangeKind::Unknown,
            "{other}"
        );
    }
    let notification: ChangeNotificationWire = serde_json::from_value(serde_json::json!({
        "schema_version": 1, "kind": "delivery",
        "topic_id": Uuid::from_u128(2), "cursor": "opaque"
    }))
    .unwrap();
    assert_eq!(notification.kind, ChangeKind::Delivery);
    assert_eq!(notification.topic_id, Some(Uuid::from_u128(2)));
    assert_eq!(
        keys(&notification),
        ["cursor", "kind", "schema_version", "topic_id"]
    );
}

#[test]
fn the_relation_and_link_wires_have_fixed_key_sets_deny_unknown_fields_and_carry_no_ids() {
    use ideapot_wire::concept::{
        ConceptSourceChoiceWire, ConceptSourceKindWire, CorrectLinkWire, CorrectRelationWire,
        LinkResultWire, LinkTargetCandidateWire, LinkTargetChoiceWire, LinkTargetKindWire,
        LinkVersionWire, LinkedTargetWire, MeaningEndWire, MeaningLinkWire, RecordLinkWire,
        RecordRelationWire, RelationResultWire, RelationTypeWire, RelationVersionWire,
        RelationWire, RetractLinkWire, RetractRelationWire, RetractionWire,
        CONCEPT_CONDITION_MAX_CHARS,
    };
    assert_eq!(CONCEPT_CONDITION_MAX_CHARS, 4000);
    let end = |meaning| MeaningEndWire {
        concept: 1,
        meaning,
        version: 1,
    };
    let source = ConceptSourceChoiceWire {
        kind: ConceptSourceKindWire::Statement,
        handle: 3,
        version: 1,
    };
    let target = LinkTargetChoiceWire {
        kind: LinkTargetKindWire::Official,
        handle: 0,
        version: 2,
    };
    // The enums are snake case.
    assert_eq!(
        serde_json::to_string(&RelationTypeWire::DependsOn).unwrap(),
        r#""depends_on""#
    );
    assert_eq!(
        serde_json::to_string(&RelationTypeWire::RelatedTo).unwrap(),
        r#""related_to""#
    );
    assert_eq!(
        serde_json::to_string(&LinkTargetKindWire::Claim).unwrap(),
        r#""claim""#
    );

    // Every request round-trips, has exactly its keys and refuses an unknown
    // one.
    macro_rules! request {
        ($value:expr, $type:ty, $keys:expr) => {{
            let value: $type = $value;
            assert_eq!(keys(&value), $keys);
            let text = serde_json::to_string(&value).unwrap();
            assert_eq!(serde_json::from_str::<$type>(&text).unwrap(), value);
            let extra = text.replacen('{', r#"{"extra":1,"#, 1);
            assert!(serde_json::from_str::<$type>(&extra).is_err(), "{extra}");
        }};
    }
    let topic = Uuid::from_u128(1);
    let command = Uuid::from_u128(2);
    request!(
        RecordRelationWire {
            command_id: command,
            topic_id: topic,
            from: end(1),
            to: end(2),
            relation_type: RelationTypeWire::Disputes,
            condition: "c".into(),
            candidate_snapshot: 5,
            sources: vec![source],
        },
        RecordRelationWire,
        [
            "candidate_snapshot",
            "command_id",
            "condition",
            "from",
            "relation_type",
            "sources",
            "to",
            "topic_id"
        ]
    );
    request!(
        CorrectRelationWire {
            command_id: command,
            topic_id: topic,
            relation: 1,
            version: 1,
            from: end(1),
            to: end(2),
            relation_type: RelationTypeWire::RelatedTo,
            condition: String::new(),
            reason: "r".into(),
            candidate_snapshot: 0,
            sources: Vec::new(),
        },
        CorrectRelationWire,
        [
            "candidate_snapshot",
            "command_id",
            "condition",
            "from",
            "reason",
            "relation",
            "relation_type",
            "sources",
            "to",
            "topic_id",
            "version"
        ]
    );
    request!(
        RetractRelationWire {
            command_id: command,
            topic_id: topic,
            relation: 1,
            version: 2,
            reason: "r".into(),
        },
        RetractRelationWire,
        ["command_id", "reason", "relation", "topic_id", "version"]
    );
    request!(
        RecordLinkWire {
            command_id: command,
            topic_id: topic,
            meaning: end(1),
            target,
            target_snapshot: 9,
            condition: String::new(),
            candidate_snapshot: 0,
            sources: Vec::new(),
        },
        RecordLinkWire,
        [
            "candidate_snapshot",
            "command_id",
            "condition",
            "meaning",
            "sources",
            "target",
            "target_snapshot",
            "topic_id"
        ]
    );
    request!(
        CorrectLinkWire {
            command_id: command,
            topic_id: topic,
            link: 2,
            link_snapshot: 7,
            version: 1,
            meaning: end(1),
            target,
            target_snapshot: 9,
            condition: "c".into(),
            reason: "r".into(),
            candidate_snapshot: 0,
            sources: Vec::new(),
        },
        CorrectLinkWire,
        [
            "candidate_snapshot",
            "command_id",
            "condition",
            "link",
            "link_snapshot",
            "meaning",
            "reason",
            "sources",
            "target",
            "target_snapshot",
            "topic_id",
            "version"
        ]
    );
    request!(
        RetractLinkWire {
            command_id: command,
            topic_id: topic,
            link: 2,
            link_snapshot: 7,
            version: 1,
            reason: "r".into(),
        },
        RetractLinkWire,
        [
            "command_id",
            "link",
            "link_snapshot",
            "reason",
            "topic_id",
            "version"
        ]
    );
    // The nested choices refuse an unknown key too.
    assert!(serde_json::from_str::<MeaningEndWire>(
        r#"{"concept":1,"meaning":1,"version":1,"extra":1}"#
    )
    .is_err());
    assert!(serde_json::from_str::<LinkTargetChoiceWire>(
        r#"{"kind":"claim","handle":1,"version":1,"extra":1}"#
    )
    .is_err());
    // The receipts name no link id: a link has no number outside one read.
    assert_eq!(
        keys(&RelationResultWire {
            relation: 1,
            version: 1,
            cursor: "c".into()
        }),
        ["cursor", "relation", "version"]
    );
    assert_eq!(
        keys(&LinkResultWire {
            version: 1,
            cursor: "c".into()
        }),
        ["cursor", "version"]
    );

    // The read shapes: a fixed key set with null for what is absent, and no
    // id of any kind.
    let linked = LinkedTargetWire {
        kind: LinkTargetKindWire::Claim,
        handle: 2,
        recorded_version: 1,
        current_version: 2,
        changed: true,
        text: Some("Accounts bill".into()),
        epistemic_state: Some("Conditional assumption".into()),
        condition: None,
        uncertainty: None,
        standing: None,
        superseded: false,
    };
    assert_eq!(
        keys(&linked),
        [
            "changed",
            "condition",
            "current_version",
            "epistemic_state",
            "handle",
            "kind",
            "recorded_version",
            "standing",
            "superseded",
            "text",
            "uncertainty"
        ]
    );
    let link = MeaningLinkWire {
        link: 1,
        recorded_by: "zara".into(),
        current: LinkVersionWire {
            version: 1,
            meaning: end(1),
            target: linked,
            condition: None,
            recorded_by: "zara".into(),
            reason: None,
            sources: Vec::new(),
        },
        previous: Vec::new(),
        retracted: Some(RetractionWire {
            version: 1,
            recorded_by: "mina".into(),
            reason: "Closed".into(),
        }),
    };
    assert_eq!(
        keys(&link),
        ["current", "link", "previous", "recorded_by", "retracted"]
    );
    let relation = RelationWire {
        relation: 1,
        recorded_by: "zara".into(),
        current: RelationVersionWire {
            version: 1,
            from: end(1),
            to: end(2),
            relation_type: RelationTypeWire::DependsOn,
            condition: None,
            recorded_by: "zara".into(),
            reason: None,
            sources: Vec::new(),
        },
        previous: Vec::new(),
        retracted: None,
    };
    assert_eq!(
        keys(&relation),
        [
            "current",
            "previous",
            "recorded_by",
            "relation",
            "retracted"
        ]
    );
    let candidate = LinkTargetCandidateWire {
        kind: LinkTargetKindWire::Decision,
        handle: 0,
        version: 1,
        text: Some("Pilot".into()),
        epistemic_state: None,
        condition: None,
        uncertainty: None,
        standing: None,
    };
    assert_eq!(
        keys(&candidate),
        [
            "condition",
            "epistemic_state",
            "handle",
            "kind",
            "standing",
            "text",
            "uncertainty",
            "version"
        ]
    );
    for text in [
        serde_json::to_string(&link).unwrap(),
        serde_json::to_string(&relation).unwrap(),
        serde_json::to_string(&candidate).unwrap(),
    ] {
        assert!(!text.contains("uuid") && !text.contains("_id"), "{text}");
        assert!(text.contains(":null"), "{text}");
    }
}

#[test]
fn a_concept_correction_row_adds_only_its_key_to_an_impact_change() {
    use ideapot_wire::{
        workbench::ChangeTargetWire, ImpactCauseKindWire, ImpactClaimRoleWire,
        ImpactConceptCorrectionWire, ImpactCorrectedStatementWire, ImpactDependentMeaningWire,
    };
    let sparse = sparse_impact_change();
    let before = keys(&sparse);
    assert!(!before.contains(&"concept_correction".to_string()));
    let correction = ImpactConceptCorrectionWire {
        concept: 1,
        meaning: 2,
        previous_version: 1,
        version: 2,
        statements: vec![ImpactCorrectedStatementWire {
            statement: 3,
            version: 1,
        }],
        dependent_meanings: vec![ImpactDependentMeaningWire {
            concept: 2,
            meaning: 4,
        }],
    };
    assert_eq!(
        keys(&correction),
        [
            "concept",
            "dependent_meanings",
            "meaning",
            "previous_version",
            "statements",
            "version"
        ]
    );
    let row = ideapot_wire::ImpactChangeWire {
        kinds: vec![ImpactCauseKindWire::ConceptCorrected],
        concept_correction: Some(correction),
        ..sparse
    };
    let mut expected = before;
    expected.push("concept_correction".into());
    expected.sort();
    assert_eq!(keys(&row), expected);
    let text = serde_json::to_string(&row).unwrap();
    assert!(text.contains(r#""kinds":["concept_corrected"]"#), "{text}");
    assert!(
        text.contains(r#""concept_correction":{"concept":1,"meaning":2,"previous_version":1,"version":2,"statements":[{"statement":3,"version":1}],"dependent_meanings":[{"concept":2,"meaning":4}]}"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<ideapot_wire::ImpactChangeWire>(&text).unwrap(),
        row
    );
    assert_eq!(
        serde_json::to_string(&ImpactClaimRoleWire::LinkedToCorrectedMeaning).unwrap(),
        r#""linked_to_corrected_meaning""#
    );
    let target = ChangeTargetWire::ConceptMeaning {
        concept: 1,
        meaning: 2,
    };
    let text = serde_json::to_string(&target).unwrap();
    assert_eq!(text, r#"{"ConceptMeaning":{"concept":1,"meaning":2}}"#);
    assert_eq!(
        serde_json::from_str::<ChangeTargetWire>(&text).unwrap(),
        target
    );
}

#[test]
fn a_claim_with_a_linked_meaning_correction_adds_only_its_key_and_ranks_last() {
    use ideapot_wire::{ClaimMeaningCorrectionWire, ClaimWire};
    let claim = ClaimWire {
        claim_id: Uuid::from_u128(5),
        version: 1,
        body: "Accounts are billing entities".into(),
        form: "Claim".into(),
        state: "Uncertainty".into(),
        contributor: "zara".into(),
        evidence: Vec::new(),
        inaccessible_evidence_count: 0,
        condition: None,
        scope: None,
        review_history: Vec::new(),
        evidence_unavailable_count: 0,
        private_material_revisions: Vec::new(),
        objections: Vec::new(),
        interprets: Vec::new(),
        meaning_corrections: Vec::new(),
        ai_proposed: false,
    };
    let before = keys(&claim);
    assert!(!before.contains(&"meaning_corrections".to_string()));
    let corrected = ClaimWire {
        meaning_corrections: vec![ClaimMeaningCorrectionWire {
            concept: 1,
            meaning: 2,
            linked_version: 1,
            current_version: 3,
        }],
        ..claim
    };
    let mut expected = before;
    expected.push("meaning_corrections".into());
    expected.sort();
    assert_eq!(keys(&corrected), expected);
    let text = serde_json::to_string(&corrected).unwrap();
    assert!(
        text.ends_with(r#""meaning_corrections":[{"concept":1,"meaning":2,"linked_version":1,"current_version":3}]}"#),
        "{text}"
    );
    assert_eq!(serde_json::from_str::<ClaimWire>(&text).unwrap(), corrected);
}

#[test]
fn claim_drafts_and_ai_origin_add_only_their_keys_and_expose_no_private_reference() {
    use ideapot_wire::{
        AiSessionWire, ClaimDraftCitationWire, ClaimDraftProposalWire, ClaimDraftRequestWire,
        ClaimDraftReviewWire, ClaimWire, MaterialCitationWire, ProposalStatusWire,
        WorkbenchActionWire,
    };
    let cite = MaterialCitationWire {
        material_id: Uuid::from_u128(7),
        version: 2,
    };

    // A session with no drafts keeps its earlier bytes and reads old payloads.
    let without = ai_session(Vec::new());
    let text = serde_json::to_string(&without).unwrap();
    assert!(!text.contains("claim_drafts"), "{text}");
    assert_eq!(
        serde_json::from_str::<AiSessionWire>(&text).unwrap(),
        without
    );

    let draft = ClaimDraftProposalWire {
        proposal_id: Uuid::from_u128(9),
        status: ProposalStatusWire::Current,
        text: Some("Pilots reduce rework".into()),
        citations: vec![ClaimDraftCitationWire {
            material: cite.clone(),
            start_byte: 4,
            end_byte: 11,
            excerpt: "reduce ".into(),
        }],
        inputs_used: 1,
        perspective_omissions: None,
        topic_recordable: true,
    };
    assert_eq!(
        keys(&draft),
        [
            "citations",
            "inputs_used",
            "proposal_id",
            "status",
            "text",
            "topic_recordable"
        ]
    );
    let with = AiSessionWire {
        claim_drafts: vec![draft.clone()],
        ..ai_session(Vec::new())
    };
    let mut expected = keys(&without);
    expected.push("claim_drafts".into());
    expected.sort_unstable();
    assert_eq!(keys(&with), expected);
    let text = serde_json::to_string(&with).unwrap();
    assert_eq!(serde_json::from_str::<AiSessionWire>(&text).unwrap(), with);

    // Automatic runs add only their key; an empty list keeps the old bytes.
    let run = ideapot_wire::AutomaticRunWire {
        run_id: Uuid::from_u128(5),
        status: ideapot_wire::AutomaticRunStatusWire::WaitingForAnswer,
        topic_version: 3,
        questions: vec![ideapot_wire::AutomaticQuestionWire {
            question_id: Uuid::from_u128(6),
            question: Some("Why?".into()),
            reason: None,
            answer: None,
            reused: false,
            covered_by: Vec::new(),
            answerable: true,
            steps: Vec::new(),
        }],
        next_check: None,
        continued: None,
    };
    let with_run = AiSessionWire {
        automatic_runs: vec![run],
        ..ai_session(Vec::new())
    };
    let mut expected = keys(&without);
    expected.push("automatic_runs".into());
    expected.sort_unstable();
    assert_eq!(keys(&with_run), expected);
    let text = serde_json::to_string(&with_run).unwrap();
    assert!(text.contains(r#""status":"waiting_for_answer""#), "{text}");
    assert_eq!(
        serde_json::from_str::<AiSessionWire>(&text).unwrap(),
        with_run
    );
    for (status, name) in [
        (
            ideapot_wire::AutomaticRunStatusWire::Generating,
            "generating",
        ),
        (ideapot_wire::AutomaticRunStatusWire::Exhausted, "exhausted"),
        (ideapot_wire::AutomaticRunStatusWire::Stopped, "stopped"),
        (
            ideapot_wire::AutomaticRunStatusWire::Interrupted,
            "interrupted",
        ),
        (ideapot_wire::AutomaticRunStatusWire::Completed, "completed"),
    ] {
        assert_eq!(
            serde_json::to_string(&status).unwrap(),
            format!("\"{name}\"")
        );
    }

    // Step fields are omitted while empty, so a run without steps keeps its
    // old bytes; once present they are closed snake_case codes and round trip.
    for absent in ["steps", "next_check", "continued"] {
        assert!(!text.contains(absent), "{absent} in {text}");
    }
    let stepped = ideapot_wire::AutomaticRunWire {
        run_id: Uuid::from_u128(7),
        status: ideapot_wire::AutomaticRunStatusWire::Exhausted,
        topic_version: 3,
        questions: vec![ideapot_wire::AutomaticQuestionWire {
            question_id: Uuid::from_u128(8),
            question: Some("Why?".into()),
            reason: None,
            answer: Some("Because".into()),
            reused: false,
            covered_by: Vec::new(),
            answerable: false,
            steps: vec![
                ideapot_wire::CheckStepWire::AnswerReview,
                ideapot_wire::CheckStepWire::ContextCheck,
            ],
        }],
        next_check: Some(ideapot_wire::CheckStepWire::NextQuestion),
        continued: Some(ideapot_wire::CheckStepWire::ContextCheck),
    };
    let stepped_text = serde_json::to_string(&stepped).unwrap();
    assert!(
        stepped_text.contains(r#""steps":["answer_review","context_check"]"#),
        "{stepped_text}"
    );
    assert!(
        stepped_text.contains(r#""next_check":"next_question""#),
        "{stepped_text}"
    );
    assert!(
        stepped_text.contains(r#""continued":"context_check""#),
        "{stepped_text}"
    );
    assert_eq!(
        serde_json::from_str::<ideapot_wire::AutomaticRunWire>(&stepped_text).unwrap(),
        stepped
    );
    // A payload written before the step fields still reads, with them empty.
    let older = r#"{"run_id":"00000000-0000-0000-0000-000000000007","status":"exhausted","topic_version":3,"questions":[{"question_id":"00000000-0000-0000-0000-000000000008","question":null,"reason":null,"answer":null,"reused":false,"answerable":false}]}"#;
    let read = serde_json::from_str::<ideapot_wire::AutomaticRunWire>(older).unwrap();
    assert_eq!(read.next_check, None);
    assert_eq!(read.continued, None);
    assert!(read.questions[0].steps.is_empty());

    // A revoked draft keeps no protected text or citation.
    let revoked = ClaimDraftProposalWire {
        status: ProposalStatusWire::Revoked,
        text: None,
        citations: Vec::new(),
        ..draft
    };
    let text = serde_json::to_string(&revoked).unwrap();
    assert!(
        text.contains(r#""text":null"#) && text.contains(r#""citations":[]"#),
        "{text}"
    );
    assert!(
        !text.contains("Pilots") && !text.contains("excerpt"),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<ClaimDraftProposalWire>(&text).unwrap(),
        revoked
    );

    let request = ClaimDraftRequestWire {
        session_id: Uuid::from_u128(1),
        command_id: Uuid::from_u128(2),
        materials: vec![cite.clone()],
    };
    assert_eq!(keys(&request), ["command_id", "materials", "session_id"]);

    // The ordinary RecordClaim bytes are untouched; adoption is its own action
    // and its claim payload omits empty citations.
    let adopt = WorkbenchActionWire::AdoptClaimDraft {
        session_id: Uuid::from_u128(1),
        proposal_id: Uuid::from_u128(9),
        claim: ClaimDraftReviewWire {
            body: "B".into(),
            form: "Claim".into(),
            state: "Uncertainty".into(),
            evidence: vec![cite],
            condition: None,
            scope: None,
            review_result: None,
            interprets: Vec::new(),
        },
    };
    let text = serde_json::to_string(&adopt).unwrap();
    assert!(
        text.starts_with(r#"{"AdoptClaimDraft":{"session_id":""#),
        "{text}"
    );
    assert!(!text.contains("interprets"), "{text}");
    assert_eq!(
        serde_json::from_str::<WorkbenchActionWire>(&text).unwrap(),
        adopt
    );

    // A shared claim read: ai_proposed is a bare marker, omitted when false.
    let legacy = r#"{"claim_id":"00000000-0000-0000-0000-000000000001","version":1,"body":"Claim","form":"Claim","state":"Uncertainty","contributor":"owner","evidence":[],"inaccessible_evidence_count":0,"condition":null,"scope":null,"review_history":[],"evidence_unavailable_count":0}"#;
    let claim: ClaimWire = serde_json::from_str(legacy).unwrap();
    assert!(!claim.ai_proposed);
    assert_eq!(serde_json::to_string(&claim).unwrap(), legacy);
    let proposed = ClaimWire {
        ai_proposed: true,
        ..claim
    };
    let text = serde_json::to_string(&proposed).unwrap();
    assert!(
        text.ends_with(r#""evidence_unavailable_count":0,"ai_proposed":true}"#),
        "{text}"
    );
    for private in ["session", "proposal", "origin", "content"] {
        assert!(!text.contains(private), "{text}");
    }
    assert_eq!(serde_json::from_str::<ClaimWire>(&text).unwrap(), proposed);
}

#[test]
fn a_corrected_meaning_version_adds_only_its_impact_key_and_a_first_version_keeps_its_bytes() {
    use ideapot_wire::concept::{
        CorrectionClaimWire, CorrectionDecisionWire, CorrectionDependentWire, CorrectionImpactWire,
        CorrectionStatementWire, MeaningVersionWire,
    };
    use ideapot_wire::{ArtifactImpactWire, ImpactClaimReviewWire, ImpactReconsiderationWire};
    let first = MeaningVersionWire {
        version: 1,
        text: "A billing entity".into(),
        recorded_by: "mina".into(),
        reason: None,
        sources: Vec::new(),
        correction_impact: None,
    };
    let before = keys(&first);
    assert_eq!(
        before,
        ["reason", "recorded_by", "sources", "text", "version"]
    );
    let sparse = CorrectionImpactWire {
        decision: CorrectionDecisionWire::NotReached,
        claims: Vec::new(),
        wordings: Vec::new(),
        officials: Vec::new(),
        statements: Vec::new(),
        dependent_meanings: Vec::new(),
        generated_drafts: Vec::new(),
        generated_drafts_unavailable: false,
        reconsideration: None,
        change_anchor: None,
    };
    // Optional parts that are absent are omitted; the rest is fixed.
    assert_eq!(
        keys(&sparse),
        [
            "claims",
            "decision",
            "dependent_meanings",
            "officials",
            "statements",
            "wordings"
        ]
    );
    let full = CorrectionImpactWire {
        decision: CorrectionDecisionWire::Reached,
        claims: vec![CorrectionClaimWire {
            claim: 2,
            linked_version: 1,
            text: "Accounts are billing entities".into(),
            epistemic_state: Some("Conditional assumption".into()),
            condition: Some("Only for paying customers".into()),
            review: ImpactClaimReviewWire::ReviewNeeded,
        }],
        wordings: vec![1],
        officials: vec![1],
        statements: vec![CorrectionStatementWire {
            statement: 3,
            version: 1,
        }],
        dependent_meanings: vec![CorrectionDependentWire {
            concept: 2,
            meaning: 4,
        }],
        generated_drafts: vec![ArtifactImpactWire {
            kind: "PRD".into(),
            draft_version: 1,
            official_version: 1,
            generated_topic_version: 4,
            current_topic_version: 9,
            part: None,
            reconsideration: None,
            cause: "Concept 1, meaning 2 corrected (v1 → v2).".into(),
            change_topic_version: Some(8),
        }],
        generated_drafts_unavailable: true,
        reconsideration: Some(ImpactReconsiderationWire {
            reconsideration: 1,
            opened_by_this_change: true,
        }),
        change_anchor: Some("impact-change-v8".into()),
    };
    assert_eq!(
        keys(&full),
        [
            "change_anchor",
            "claims",
            "decision",
            "dependent_meanings",
            "generated_drafts",
            "generated_drafts_unavailable",
            "officials",
            "reconsideration",
            "statements",
            "wordings"
        ]
    );
    let second = MeaningVersionWire {
        version: 2,
        reason: Some("Billing is per customer".into()),
        correction_impact: Some(sparse),
        ..first
    };
    let mut expected = before;
    expected.push("correction_impact".into());
    expected.sort();
    assert_eq!(keys(&second), expected);
    let text = serde_json::to_string(&second).unwrap();
    assert!(
        text.ends_with(r#""correction_impact":{"decision":"not_reached","claims":[],"wordings":[],"officials":[],"statements":[],"dependent_meanings":[]}}"#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<MeaningVersionWire>(&text).unwrap(),
        second
    );
    for decision in [
        (CorrectionDecisionWire::Reached, r#""reached""#),
        (CorrectionDecisionWire::Undetermined, r#""undetermined""#),
        (CorrectionDecisionWire::NotReached, r#""not_reached""#),
    ] {
        assert_eq!(serde_json::to_string(&decision.0).unwrap(), decision.1);
    }
}

#[test]
fn automation_limit_policy_round_trips_a_value_and_null() {
    use ideapot_wire::AutomationLimitPolicyWire;
    for (policy, text) in [
        (
            AutomationLimitPolicyWire {
                question_limit: Some(7),
            },
            r#"{"question_limit":7}"#,
        ),
        (
            AutomationLimitPolicyWire {
                question_limit: None,
            },
            r#"{"question_limit":null}"#,
        ),
    ] {
        assert_eq!(serde_json::to_string(&policy).unwrap(), text);
        assert_eq!(
            serde_json::from_str::<AutomationLimitPolicyWire>(text).unwrap(),
            policy
        );
    }
}

#[test]
fn a_withheld_record_is_marked_with_its_own_kind_and_the_other_kinds_keep_their_names() {
    use ideapot_wire::{
        MissingPerspectiveWire, PartialPerspectiveWire, PerspectiveKindWire, PerspectiveTargetWire,
    };
    let kinds = [
        (PerspectiveKindWire::UnresolvedDissent, "unresolved_dissent"),
        (PerspectiveKindWire::Condition, "condition"),
        (PerspectiveKindWire::Uncertainty, "uncertainty"),
        (PerspectiveKindWire::Objection, "objection"),
        (PerspectiveKindWire::SourceNotSent, "source_not_sent"),
    ];
    let partial = PartialPerspectiveWire {
        input_budget: Some(10),
        missing: kinds
            .iter()
            .map(|(kind, _)| MissingPerspectiveWire {
                kind: *kind,
                target: PerspectiveTargetWire::Claim { id: "c".into() },
            })
            .collect(),
    };
    let text = serde_json::to_string(&partial).unwrap();
    for (_, name) in kinds {
        assert!(
            text.contains(&format!("\"kind\":\"{name}\"")),
            "{name}: {text}"
        );
    }
    assert_eq!(
        serde_json::from_str::<PartialPerspectiveWire>(&text).unwrap(),
        partial
    );
}
