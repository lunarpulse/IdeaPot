// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! ATDD red-phase scaffold — Story 1.8 application-level scenarios.
//!
//! Gated by `atdd_red` feature. These scenarios were expected to fail (RED)
//! before implementation and pass (GREEN) once the artifact handler and ports
//! were wired.

#![cfg(feature = "atdd_red")]

use ideapot_application::{
    ports::acquisition::AcquisitionRequest,
    ports::ledger::LedgerReaderPort,
    services::artifact_handler::{
        handle_import_artifact, handle_reimport_artifact, ArtifactCommandInput,
    },
    testkit::{
        acquisition_stub::AcquisitionStub,
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
    },
};
use ideapot_domain::DomainEvent;
use ideapot_kernel::hashchain::{Actor, ActorKind};
use ideapot_kernel::Uuid;

fn cmd_input(stream_id: u128, command_id: u128, uri: &str, _body: &str) -> ArtifactCommandInput {
    ArtifactCommandInput {
        stream_id: Uuid::from_u128(stream_id),
        command_id: Uuid::from_u128(command_id),
        artifact_id: Uuid::from_u128(stream_id),
        actor: Actor {
            kind: ActorKind::Human,
            id: "member".to_owned(),
        },
        event_id_start: 1,
        recorded_at: 0,
        source: AcquisitionRequest {
            source_kind: ideapot_domain::artifact::SourceKind::LocalFile,
            uri: uri.to_owned(),
        },
    }
}

fn make_fakes(
    body: &str,
) -> (
    ideapot_application::testkit::fakes::InMemoryLedgerWriter,
    ideapot_application::testkit::fakes::InMemoryLedgerReader,
    AcquisitionStub,
    FakeId,
    FakeClock,
) {
    let (writer, reader) = make_in_memory_ledger();
    let content = ideapot_application::ports::acquisition::AcquiredContent {
        raw_bytes: body.as_bytes().to_vec(),
        content_hash: ideapot_kernel::canonical::Hash::from_bytes([0; 32]),
        metadata: std::collections::BTreeMap::new(),
        markdown_body: body.to_owned(),
    };
    let acquisition = AcquisitionStub::new(content);
    let id_port = FakeId::new(1, 1);
    let clock_port = FakeClock::new(0);
    (writer, reader, acquisition, id_port, clock_port)
}

/// P1-A01: Full import flow (acquire → decide → append) produces artifact in ledger.
#[tokio::test]
async fn p1_a01_full_import_flow_produces_artifact_in_ledger() {
    let body = "# Title\n\nBody.";
    let (writer, reader, acquisition, _id, _clock) = make_fakes(body);

    let input = cmd_input(201, 2001, "/tmp/doc.md", "/tmp/doc.md");
    let result = handle_import_artifact(&writer, &reader, &acquisition, input)
        .await
        .expect("import handler should succeed");
    assert!(
        !result.sequence_numbers.is_empty(),
        "event appended to ledger"
    );

    let stream_id = Uuid::from_u128(201);
    let events = reader.load_events(stream_id).await.expect("read events");
    assert_eq!(events.len(), 1, "exactly one artifact event in ledger");
    assert!(
        matches!(events[0].event, DomainEvent::ArtifactImported(_)),
        "first event must be ArtifactImported"
    );
}

/// P1-A02: Re-import with different content creates version 2 in ledger.
#[tokio::test]
async fn p1_a02_reimport_with_different_content_creates_version_2() {
    let body_v1 = "# Version 1\n\nOriginal.";
    let (writer, reader, acquisition, _id, _clock) = make_fakes(body_v1);
    let stream_id = Uuid::from_u128(202);

    let import = cmd_input(202, 2001, "/tmp/doc.md", "/tmp/doc.md");
    handle_import_artifact(&writer, &reader, &acquisition, import)
        .await
        .expect("import should succeed");

    // Provide different content for the reimport.
    let body_v2 = "# Version 2\n\nUpdated.";
    let content_v2 = ideapot_application::ports::acquisition::AcquiredContent {
        raw_bytes: body_v2.as_bytes().to_vec(),
        content_hash: ideapot_kernel::canonical::Hash::from_bytes([1; 32]),
        metadata: std::collections::BTreeMap::new(),
        markdown_body: body_v2.to_owned(),
    };
    let acquisition_v2 = AcquisitionStub::new(content_v2);
    let reimport = cmd_input(202, 2002, "/tmp/doc.md", "/tmp/doc.md");
    handle_reimport_artifact(&writer, &reader, &acquisition_v2, reimport)
        .await
        .expect("reimport should succeed");

    let events = reader.load_events(stream_id).await.expect("read events");
    assert_eq!(events.len(), 2, "ledger contains import + version events");
    assert!(
        matches!(events[0].event, DomainEvent::ArtifactImported(_)),
        "first event is ArtifactImported"
    );
    assert!(
        matches!(events[1].event, DomainEvent::ArtifactVersionCreated(_)),
        "second event is ArtifactVersionCreated"
    );
}

/// P1-A03: Idempotency — same command_id returns first outcome without new event.
#[tokio::test]
async fn p1_a03_idempotent_same_command_id_returns_first_outcome() {
    let body = "# Title\n\nBody.";
    let (writer, reader, acquisition, _id, _clock) = make_fakes(body);
    let stream_id = Uuid::from_u128(203);

    let input = cmd_input(203, 3001, "/tmp/doc.md", "/tmp/doc.md");
    let first = handle_import_artifact(&writer, &reader, &acquisition, input.clone())
        .await
        .expect("first import should succeed");

    let second = handle_import_artifact(&writer, &reader, &acquisition, input)
        .await
        .expect("duplicate command should return first outcome");
    assert_eq!(first, second, "idempotent replay returns identical outcome");

    let events = reader.load_events(stream_id).await.expect("read events");
    assert_eq!(
        events.len(),
        1,
        "duplicate command must not append a new event"
    );
}
