// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! ATDD red-phase scaffold — Story 1.8 domain-level scenarios.
//!
//! Gated by `atdd_red` feature. These scenarios were expected to fail (RED)
//! before implementation and pass (GREEN) once the artifact aggregate landed.

#![cfg(feature = "atdd_red")]

use std::collections::BTreeMap;

use ideapot_domain::artifact::{
    compute_span_anchors, decide_import, decide_reimport, evolve, initial_state, ImportArtifact,
    ReimportArtifact, SourceKind, SourceRef,
};
use ideapot_domain::DomainEvent;
use ideapot_kernel::canonical::{sha256, CanonicalBytes, Hash};
use ideapot_kernel::Uuid;

fn hash_of_bytes(bytes: &[u8]) -> Hash {
    sha256(&CanonicalBytes::from_bytes_unchecked(bytes.to_vec()))
}

fn source_ref(uri: &str, content: &[u8]) -> SourceRef {
    SourceRef {
        kind: SourceKind::LocalFile,
        uri: uri.to_owned(),
        content_hash: hash_of_bytes(content),
    }
}

fn import_cmd(stream_id: Uuid, body: &str, uri: &str, content: &[u8]) -> ImportArtifact {
    ImportArtifact {
        stream_id,
        command_id: Uuid::from_u128(1001),
        artifact_id: stream_id,
        markdown_body: body.to_owned(),
        metadata: BTreeMap::from([("title".to_owned(), "Test Artifact".to_owned())]),
        source_ref: source_ref(uri, content),
    }
}

fn reimport_cmd(stream_id: Uuid, body: &str, uri: &str, content: &[u8]) -> ReimportArtifact {
    ReimportArtifact {
        stream_id,
        command_id: Uuid::from_u128(1002),
        artifact_id: stream_id,
        markdown_body: body.to_owned(),
        metadata: BTreeMap::from([("title".to_owned(), "Test Artifact v2".to_owned())]),
        source_ref: source_ref(uri, content),
    }
}

/// P1-D01: Import produces a renderable artifact with stable span anchors.
#[test]
fn p1_d01_import_produces_renderable_artifact_with_stable_span_anchors() {
    let id = Uuid::from_u128(42);
    let body = "# Title\n\nFirst paragraph.\n\nSecond paragraph.";
    let cmd = import_cmd(id, body, "/tmp/doc.md", body.as_bytes());

    let events = decide_import(&initial_state(), cmd).expect("import should succeed");
    assert_eq!(events.len(), 1, "import emits exactly one event");

    let DomainEvent::ArtifactImported(evt) = &events[0] else {
        panic!("expected ArtifactImported");
    };
    assert!(!evt.markdown_body.is_empty(), "markdown body is retained");
    assert_eq!(evt.title.as_deref(), Some("Test Artifact"));
    assert!(
        !evt.span_anchors.is_empty(),
        "structural blocks receive stable span anchors"
    );

    // Stability: same markdown yields identical anchors.
    let anchors_again = compute_span_anchors(body);
    assert_eq!(evt.span_anchors, anchors_again);
}

/// P1-D02: Source reference is retained on the imported artifact event.
#[test]
fn p1_d02_source_reference_retained_on_imported_event() {
    let id = Uuid::from_u128(43);
    let body = "# Title\n\nBody.";
    let cmd = import_cmd(id, body, "/tmp/source.md", body.as_bytes());

    let events = decide_import(&initial_state(), cmd).expect("import should succeed");
    let DomainEvent::ArtifactImported(evt) = &events[0] else {
        panic!("expected ArtifactImported");
    };

    assert_eq!(evt.source_ref.kind, SourceKind::LocalFile);
    assert_eq!(evt.source_ref.uri, "/tmp/source.md");
    assert_eq!(evt.source_ref.content_hash, hash_of_bytes(body.as_bytes()));
}

/// P1-D03: Re-import creates a new version, never overwrites.
#[test]
fn p1_d03_reimport_creates_new_version_never_overwrites() {
    let id = Uuid::from_u128(44);
    let body_v1 = "# Version 1\n\nOriginal.";
    let body_v2 = "# Version 2\n\nUpdated.";

    let mut state = initial_state();
    let import = decide_import(
        &state,
        import_cmd(id, body_v1, "/tmp/v.md", body_v1.as_bytes()),
    )
    .expect("import should succeed");
    evolve(&mut state, &import[0]);
    assert_eq!(state.current_version_number, 1);

    let reimport = decide_reimport(
        &state,
        reimport_cmd(id, body_v2, "/tmp/v.md", body_v2.as_bytes()),
    )
    .expect("reimport should succeed");
    evolve(&mut state, &reimport[0]);
    assert_eq!(state.current_version_number, 2);

    // Original version is still in the history.
    let DomainEvent::ArtifactImported(_) = &import[0] else {
        panic!("first event must be ArtifactImported");
    };
    let DomainEvent::ArtifactVersionCreated(v2) = &reimport[0] else {
        panic!("reimport must emit ArtifactVersionCreated");
    };
    assert_eq!(v2.version_number, 2);
}

/// P1-D04: Import of identical content is rejected (no silent duplicate).
#[test]
fn p1_d04_import_of_identical_content_is_rejected() {
    let id = Uuid::from_u128(45);
    let body = "# Same\n\nSame.";
    let mut state = initial_state();

    let import = decide_import(
        &state,
        import_cmd(id, body, "/tmp/same.md", body.as_bytes()),
    )
    .expect("import should succeed");
    evolve(&mut state, &import[0]);

    let result = decide_reimport(
        &state,
        reimport_cmd(id, body, "/tmp/same.md", body.as_bytes()),
    );
    assert!(
        matches!(result, Err(ideapot_domain::DomainError::NoChange)),
        "identical content must be rejected with NoChange, got {result:?}"
    );
}
