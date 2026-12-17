// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_domain::source::{
    decide, decide_request_deletion, decide_withdraw_material, evolve, ConnectorKind,
    ConnectorSource, ConnectorVersion, ConversationSource, ConversationUnit, ExtractionState,
    InputChannel, MaterialAttachment, MaterialAudience, MaterialDeletionRequested, MaterialState,
    OfflineKind, OfflineRecord, OnlineFormat, RegisterMaterial, RequestMaterialDeletion,
    SourceBoundary, SourceError, WithdrawMaterial, PDF_MEDIA_TYPE,
};
use ideapot_domain::topic::ContentRef;
use ideapot_domain::DomainEvent;
use ideapot_kernel::blob::{BlobKey, BlobRef, ContentDigest};
use ideapot_kernel::Uuid;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn content(n: u128) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version: 1,
    }
}

fn register_command() -> RegisterMaterial {
    RegisterMaterial {
        material_id: id(3),
        topic_id: id(1),
        title: content(4),
        body: content(5),
        original_location: None,
        source_revision: None,
        authored_at_micros: None,
        audience: MaterialAudience::TopicMembers,
        registered_by: id(2),
        attachment: None,
        offline: None,
        connector: None,
    }
}

fn registered(command: RegisterMaterial) -> MaterialState {
    let event = decide(&MaterialState::default(), command).expect("registers");
    let mut state = MaterialState::default();
    evolve(&mut state, &DomainEvent::MaterialRegistered(event));
    state
}

fn request(by: u128) -> RequestMaterialDeletion {
    RequestMaterialDeletion {
        material_id: id(3),
        topic_id: id(1),
        requested_by: id(by),
    }
}

#[test]
fn a_request_names_the_current_version_and_is_not_a_revision() {
    let mut state = registered(register_command());
    let revised = ideapot_domain::source::decide_revise_material(
        &state,
        ideapot_domain::source::ReviseMaterial {
            material_id: id(3),
            topic_id: id(1),
            version: 1,
            body: content(7),
            reason: content(8),
            revised_by: id(2),
            attachment: None,
            connector: None,
        },
    )
    .expect("revises");
    evolve(&mut state, &DomainEvent::MaterialRevised(revised));
    assert_eq!(state.version, 2);

    let requested = decide_request_deletion(&state, request(9)).expect("accepted");
    assert_eq!(
        requested,
        MaterialDeletionRequested {
            schema_version: 1,
            topic_id: id(1),
            material_id: id(3),
            material_version: 2,
            requested_by: id(9),
        }
    );
    let body = state.body.clone();
    evolve(
        &mut state,
        &DomainEvent::MaterialDeletionRequested(requested),
    );
    assert_eq!((state.version, state.body.clone()), (2, body));
    assert_eq!(
        state.deletion_requested.as_ref().map(|e| e.requested_by),
        Some(id(9))
    );
}

#[test]
fn only_the_first_request_counts_and_a_second_is_refused() {
    let mut state = registered(register_command());
    let first = decide_request_deletion(&state, request(2)).expect("accepted");
    evolve(&mut state, &DomainEvent::MaterialDeletionRequested(first));
    assert_eq!(
        decide_request_deletion(&state, request(9)),
        Err(SourceError::DeletionAlreadyRequested)
    );
    // A stored duplicate (a replayed ledger) keeps the first requester.
    let duplicate = MaterialDeletionRequested {
        schema_version: 1,
        topic_id: id(1),
        material_id: id(3),
        material_version: 1,
        requested_by: id(9),
    };
    evolve(
        &mut state,
        &DomainEvent::MaterialDeletionRequested(duplicate),
    );
    assert_eq!(
        state.deletion_requested.as_ref().map(|e| e.requested_by),
        Some(id(2))
    );
}

#[test]
fn another_topic_or_material_is_not_registered_and_a_withdrawal_does_not_block() {
    let mut state = registered(register_command());
    let mut other_topic = request(2);
    other_topic.topic_id = id(99);
    assert_eq!(
        decide_request_deletion(&state, other_topic),
        Err(SourceError::NotRegistered)
    );
    let mut other_material = request(2);
    other_material.material_id = id(98);
    assert_eq!(
        decide_request_deletion(&state, other_material),
        Err(SourceError::NotRegistered)
    );
    assert_eq!(
        decide_request_deletion(&MaterialState::default(), request(2)),
        Err(SourceError::NotRegistered)
    );

    let withdrawn = decide_withdraw_material(
        &state,
        WithdrawMaterial {
            material_id: id(3),
            topic_id: id(1),
            withdrawn_by: id(2),
            reason: content(6),
        },
    )
    .expect("withdraws");
    evolve(&mut state, &DomainEvent::MaterialWithdrawn(withdrawn));
    assert!(state.withdrawn);
    assert!(decide_request_deletion(&state, request(2)).is_ok());
}

#[test]
fn a_file_an_offline_record_and_a_connector_material_can_all_be_requested() {
    let offline = registered(RegisterMaterial {
        offline: Some(OfflineRecord {
            kind: OfflineKind::Record,
            participation_context: content(6),
        }),
        ..register_command()
    });
    let requested = decide_request_deletion(&offline, request(2)).expect("offline accepted");
    assert_eq!(requested.material_version, 1);
    let pdf = registered(RegisterMaterial {
        attachment: Some(MaterialAttachment {
            channel: InputChannel::Pdf,
            blob: BlobRef::of(BlobKey(id(9)), b"%PDF-1.4"),
            media_type: PDF_MEDIA_TYPE.into(),
            extraction: ExtractionState::Extracted,
            extraction_issue: None,
        }),
        ..register_command()
    });
    let requested = decide_request_deletion(&pdf, request(2)).expect("a file is accepted");
    assert_eq!(requested.material_id, id(3));
    let slack = registered(RegisterMaterial {
        original_location: Some(content(6)),
        source_revision: Some(content(7)),
        audience: MaterialAudience::Registrant,
        connector: Some(ConnectorSource {
            kind: ConnectorKind::Slack,
            connection: "fake-slack".into(),
            provider: content(10),
            boundary: SourceBoundary::PrivateChannel,
            collected_at_micros: 1_700_000_000_000_000,
            version: Some(ConnectorVersion::ContentDigest),
            format: Some(OnlineFormat::Conversation),
            body_sha256: Some(ContentDigest::of(b"transcript")),
            issue: None,
            revision: None,
            grant: Some(id(60)),
            git: None,
            conversation: Some(ConversationSource {
                unit: ConversationUnit::Thread,
                scope: content(11),
                label: content(12),
                messages: 4,
                speakers: 3,
            }),
        }),
        ..register_command()
    });
    let requested = decide_request_deletion(&slack, request(2)).expect("a connector is accepted");
    assert_eq!(requested.material_id, id(3));
    assert_eq!(requested.material_version, 1);
}

#[test]
fn the_stored_event_is_identifiers_only_and_unknown_fields_do_not_decode_into_it() {
    let event =
        decide_request_deletion(&registered(register_command()), request(2)).expect("accepted");
    let json = serde_json::to_value(&event).expect("serializes");
    let mut keys: Vec<&str> = json
        .as_object()
        .expect("object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "material_id",
            "material_version",
            "requested_by",
            "schema_version",
            "topic_id"
        ]
    );
    let stored = serde_json::to_string(&event).expect("serializes");
    assert_eq!(
        serde_json::from_str::<MaterialDeletionRequested>(&stored).expect("decodes"),
        event
    );
    let missing_version = format!(
        r#"{{"schema_version":1,"topic_id":"{}","material_id":"{}","requested_by":"{}"}}"#,
        id(1),
        id(3),
        id(2)
    );
    assert!(serde_json::from_str::<MaterialDeletionRequested>(&missing_version).is_err());
}
