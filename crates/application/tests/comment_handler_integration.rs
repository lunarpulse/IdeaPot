// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Story 1.9 application-layer integration tests — comment handler + projection.
//!
use ideapot_application::{
    ports::ledger::{LedgerReaderPort, LedgerWriterPort},
    projections::comment::CommentProjection,
    services::comment_handler::{handle_anchor_comment, CommentCommandError, CommentCommandInput},
    testkit::fakes::make_in_memory_ledger,
    testkit::render_stub::StubContentRenderPort,
    EventWithMeta,
};
use ideapot_domain::artifact::{
    compute_span_anchors, initial_state as initial_artifact_state, ImportArtifact, SourceKind,
    SourceRef,
};
use ideapot_domain::value::{Span, TextPositionSelector, TextQuoteSelector};
use ideapot_domain::{DomainEvent, RecordedDomainEvent};
use ideapot_kernel::canonical::{sha256, CanonicalBytes, Hash};
use ideapot_kernel::hashchain::{Actor, ActorKind, EventHeader};
use ideapot_kernel::Uuid;

// ── Helpers ───────────────────────────────────────────────────────────────────

fn hash_of_bytes(bytes: &[u8]) -> Hash {
    sha256(&CanonicalBytes::from_storage(bytes.to_vec()))
}

/// Fixture event id of the seeded artifact event, derived (not hardcoded at
/// each assert site) so id-representation drift stays visible in one place.
fn seed_event_id() -> Uuid {
    Uuid::from_u128(1)
}

fn test_span(anchor_id: &str) -> Span {
    Span {
        anchor_id: anchor_id.to_owned(),
        text_quote: TextQuoteSelector {
            exact: "Reference body paragraph".to_owned(),
            prefix: "# Reference Artifact\n\n".to_owned(),
            suffix: "".to_owned(),
        },
        text_position: TextPositionSelector { start: 0, end: 24 },
    }
}

/// Seed the ledger with an ArtifactImported event and return the artifact
/// stream_id + the first span_anchor's anchor_id.
async fn seed_artifact(
    writer: &ideapot_application::testkit::fakes::InMemoryLedgerWriter,
    _reader: &dyn LedgerReaderPort,
) -> (Uuid, String) {
    let artifact_stream_id = Uuid::from_u128(0xAAAA_0001);
    let markdown = "# Reference Artifact\n\nReference body paragraph.";
    let content_hash = hash_of_bytes(markdown.as_bytes());
    let source_ref = SourceRef {
        uri: "file:///test/artifact.md".to_owned(),
        kind: SourceKind::LocalFile,
        content_hash,
    };
    let anchors = compute_span_anchors(markdown);
    let artifact_id = Uuid::from_u128(0xBBBB_0001);

    let import_cmd = ImportArtifact {
        stream_id: artifact_stream_id,
        command_id: Uuid::from_u128(0xDDDD_0001),
        artifact_id,
        markdown_body: markdown.to_owned(),
        metadata: Default::default(),
        source_ref: source_ref.clone(),
    };
    let events = ideapot_domain::artifact::decide_import(&initial_artifact_state(), import_cmd)
        .expect("decide_import should succeed");
    let event = events.into_iter().next().expect("one event emitted");
    let payload = ideapot_domain::canonicalize(&event);
    let recorded = RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: seed_event_id(),
            causation_id: Uuid::from_u128(0xdead),
            correlation_id: Uuid::from_u128(0xdead),
            actor: Actor {
                kind: ActorKind::Human,
                id: "dev-stub".to_owned(),
            },
            recorded_at: 1_000_000,
            stream_id: artifact_stream_id,
            payload,
        },
        event,
    };

    writer
        .append(
            artifact_stream_id,
            Uuid::from_u128(0xDDDD_0001),
            0,
            vec![EventWithMeta::from(recorded)],
        )
        .await
        .expect("seed artifact append should succeed");

    let first_anchor_id = anchors[0].anchor_id.clone();
    (artifact_stream_id, first_anchor_id)
}

fn make_comment_input(
    artifact_stream_id: Uuid,
    comment_stream_id: Uuid,
    comment_id: Uuid,
    command_id: Uuid,
) -> CommentCommandInput {
    CommentCommandInput {
        artifact_stream_id,
        comment_stream_id,
        command_id,
        comment_id,
        recorded_at: 2_000_000,
        event_id: Uuid::from_u128(100),
        actor: Actor {
            kind: ActorKind::Human,
            id: "dev-stub-user".to_owned(),
        },
    }
}

// ── AC1 + AC2 — full anchor-comment flow ──────────────────────────────────────

#[tokio::test]
async fn full_anchor_comment_flow_produces_event_in_comment_stream() {
    let (writer, reader) = make_in_memory_ledger();
    let (artifact_stream_id, anchor_id) = seed_artifact(&writer, &reader).await;

    let comment_stream_id = Uuid::from_u128(0xCCCC_0001);
    let comment_id = Uuid::from_u128(0x2222_0001);
    let command_id = Uuid::from_u128(0xEEEE_0001);
    let input = make_comment_input(
        artifact_stream_id,
        comment_stream_id,
        comment_id,
        command_id,
    );

    let result = handle_anchor_comment(
        &writer,
        &reader,
        input,
        "This paragraph needs clarification.".to_owned(),
        test_span(&anchor_id),
        None,
    )
    .await
    .expect("anchor comment should succeed");

    assert_eq!(result.new_version, 1);

    let events = reader
        .load_events(comment_stream_id)
        .await
        .expect("load events should succeed");
    assert_eq!(events.len(), 1, "exactly one event in comment stream");

    match &events[0].event {
        DomainEvent::CommentAnchored(ca) => {
            assert_eq!(ca.comment_id, comment_id);
            assert_eq!(ca.artifact_id, Uuid::from_u128(0xBBBB_0001));
            assert_eq!(ca.body, "This paragraph needs clarification.");
            assert_eq!(ca.anchor.anchor_id, anchor_id);
            assert_eq!(ca.parent_id, None);
        }
        other => panic!("expected CommentAnchored, got {other:?}"),
    }
}

// ── AC1 — anchor validation (cross-aggregate) ────────────────────────────────

#[tokio::test]
async fn handler_rejects_anchor_id_absent_from_artifact_span_anchors() {
    let (writer, reader) = make_in_memory_ledger();
    let (artifact_stream_id, _anchor_id) = seed_artifact(&writer, &reader).await;

    let input = make_comment_input(
        artifact_stream_id,
        Uuid::from_u128(0xCCCC_0002),
        Uuid::from_u128(0x2222_0002),
        Uuid::from_u128(0xEEEE_0002),
    );
    let bogus_anchor = test_span("bogus_anchor_id_not_real");

    let result = handle_anchor_comment(
        &writer,
        &reader,
        input,
        "nope".to_owned(),
        bogus_anchor,
        None,
    )
    .await;

    match result {
        Err(CommentCommandError::Domain(ideapot_domain::DomainError::InvalidAnchor(_))) => {}
        other => panic!("expected InvalidAnchor, got {other:?}"),
    }
}

#[tokio::test]
async fn handler_rejects_comment_on_nonexistent_artifact() {
    let (writer, reader) = make_in_memory_ledger();

    let input = make_comment_input(
        Uuid::from_u128(0xAAAA_DEAD), // never seeded
        Uuid::from_u128(0xCCCC_0003),
        Uuid::from_u128(0x2222_0003),
        Uuid::from_u128(0xEEEE_0003),
    );

    let result = handle_anchor_comment(
        &writer,
        &reader,
        input,
        "x".to_owned(),
        test_span("any"),
        None,
    )
    .await;
    assert!(matches!(result, Err(CommentCommandError::ArtifactNotFound)));
}

// ── AC2 — idempotency ─────────────────────────────────────────────────────────

#[tokio::test]
async fn idempotent_same_command_id_returns_first_outcome() {
    let (writer, reader) = make_in_memory_ledger();
    let (artifact_stream_id, anchor_id) = seed_artifact(&writer, &reader).await;

    let comment_stream_id = Uuid::from_u128(0xCCCC_0004);
    let comment_id = Uuid::from_u128(0x2222_0004);
    let command_id = Uuid::from_u128(0xEEEE_0004);

    let call = || {
        let input = make_comment_input(
            artifact_stream_id,
            comment_stream_id,
            comment_id,
            command_id,
        );
        handle_anchor_comment(
            &writer,
            &reader,
            input,
            "Idempotent comment.".to_owned(),
            test_span(&anchor_id),
            None,
        )
    };

    let r1 = call().await.expect("first call should succeed");
    let r2 = call()
        .await
        .expect("second call should return idempotent result");
    assert_eq!(r1, r2, "idempotent outcomes must match");

    let events = reader
        .load_events(comment_stream_id)
        .await
        .expect("load events");
    assert_eq!(
        events.len(),
        1,
        "only one event must exist after duplicate submit"
    );
}

// ── AC2 — provenance causation populated ──────────────────────────────────────

#[tokio::test]
async fn provenance_causation_links_comment_to_artifact_span() {
    let (writer, reader) = make_in_memory_ledger();
    let (artifact_stream_id, anchor_id) = seed_artifact(&writer, &reader).await;

    let comment_stream_id = Uuid::from_u128(0xCCCC_0005);
    let input = make_comment_input(
        artifact_stream_id,
        comment_stream_id,
        Uuid::from_u128(0x2222_0005),
        Uuid::from_u128(0xEEEE_0005),
    );

    handle_anchor_comment(
        &writer,
        &reader,
        input,
        "Provenance test.".to_owned(),
        test_span(&anchor_id),
        None,
    )
    .await
    .expect("anchor comment should succeed");

    // The in-memory reader exposes EventWithMeta via load_events_with_meta
    // (test-only). The artifact seed emitted event_id=1; the comment's
    // cause_event_ids must contain it, and originator must be set.
    let metas = reader.load_events_with_meta(comment_stream_id);
    assert_eq!(metas.len(), 1);
    let prov = metas[0]
        .provenance
        .as_ref()
        .expect("comment event must carry ProvenanceCausation");
    assert_eq!(
        prov.cause_event_ids,
        vec![seed_event_id()],
        "cause must be the artifact seed event_id"
    );
    let originator = prov
        .originator
        .as_ref()
        .expect("originator must be the comment author");
    assert_eq!(originator.id, "dev-stub-user");
}

// ── AC2 — EventWithMeta backward-compat for the artifact handler ─────────────

#[tokio::test]
async fn artifact_handler_still_works_after_event_with_meta_migration() {
    use ideapot_application::services::artifact_handler::{
        handle_import_artifact, ArtifactCommandInput,
    };
    use ideapot_application::testkit::acquisition_stub::AcquisitionStub;

    let (writer, _reader) = make_in_memory_ledger();
    let markdown = "# Compat Test\n\nParagraph.";
    let acquisition =
        AcquisitionStub::with_body_and_hash(markdown, hash_of_bytes(markdown.as_bytes()));

    let input = ArtifactCommandInput {
        stream_id: Uuid::from_u128(0xAAAA_F001),
        command_id: Uuid::from_u128(0xDDDD_F001),
        artifact_id: Uuid::from_u128(0xBBBB_F001),
        actor: Actor {
            kind: ActorKind::Human,
            id: "dev-stub".to_owned(),
        },
        event_id: Uuid::from_u128(1),
        recorded_at: 1_000_000,
        source: ideapot_application::ports::acquisition::AcquisitionRequest {
            source_kind: SourceKind::LocalFile,
            uri: "file:///compat.md".to_owned(),
        },
    };

    let result = handle_import_artifact(&writer, &_reader, &acquisition, input).await;
    assert!(
        result.is_ok(),
        "artifact import must still work after EventWithMeta migration: {result:?}"
    );
}

// ── AC3 — comment projection fold ─────────────────────────────────────────────

#[tokio::test]
async fn comment_projection_fold_with_renderer_renders_human_body() {
    let (writer, reader) = make_in_memory_ledger();
    let (artifact_stream_id, anchor_id) = seed_artifact(&writer, &reader).await;

    let comment_stream_id = Uuid::from_u128(0xCCCC_0006);
    let input = make_comment_input(
        artifact_stream_id,
        comment_stream_id,
        Uuid::from_u128(0x2222_0006),
        Uuid::from_u128(0xEEEE_0006),
    );
    handle_anchor_comment(
        &writer,
        &reader,
        input,
        "**bold** body".to_owned(),
        test_span(&anchor_id),
        None,
    )
    .await
    .expect("anchor comment should succeed");

    let events = reader
        .load_events(comment_stream_id)
        .await
        .expect("load events");
    let renderer = StubContentRenderPort::with_response(Ok(
        ideapot_application::ports::render::RenderedOutput {
            html: "<strong>bold</strong> body".to_owned(),
            degraded_blocks: Vec::new(),
        },
    ));
    let view = CommentProjection::fold_with_renderer(comment_stream_id, &events, &renderer);

    assert_eq!(view.artifact_id, Uuid::from_u128(0xBBBB_0001));
    assert_eq!(view.comments.len(), 1);
    let summary = &view.comments[0];
    assert_eq!(summary.author_id, "dev-stub-user");
    assert_eq!(summary.anchor.anchor_id, anchor_id);
    assert!(
        !summary.body_html.is_empty(),
        "rendered HTML must not be empty"
    );
}

// ── AC2 — parent_id (thread seam) carried through handler ────────────────────

#[tokio::test]
async fn parent_id_thread_seam_carried_through_handler() {
    let (writer, reader) = make_in_memory_ledger();
    let (artifact_stream_id, anchor_id) = seed_artifact(&writer, &reader).await;

    let comment_stream_id = Uuid::from_u128(0xCCCC_0007);
    let parent_id = Uuid::from_u128(0x3333_0007);
    let input = make_comment_input(
        artifact_stream_id,
        comment_stream_id,
        Uuid::from_u128(0x2222_0007),
        Uuid::from_u128(0xEEEE_0007),
    );

    handle_anchor_comment(
        &writer,
        &reader,
        input,
        "reply".to_owned(),
        test_span(&anchor_id),
        Some(parent_id),
    )
    .await
    .expect("anchor comment should succeed");

    let events = reader.load_events(comment_stream_id).await.expect("load");
    match &events[0].event {
        DomainEvent::CommentAnchored(ca) => assert_eq!(ca.parent_id, Some(parent_id)),
        other => panic!("expected CommentAnchored, got {other:?}"),
    }
}
