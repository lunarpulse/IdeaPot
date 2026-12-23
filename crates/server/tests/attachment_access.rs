// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-05: the PDF/DOCX upload and original download routes keep the AD-8 boundary.
#![cfg(feature = "server")]

use axum::{
    body::{to_bytes, Body},
    http::{header, Request, StatusCode},
    response::Response,
    routing::{get, post},
    Router,
};
use ideapot_application::{
    handle_membership, handle_open_topic, handle_workbench,
    input_budget::input_budget,
    ports::identity::{with_request_principal, RequestIdentity},
    testkit::{
        acquisition_stub::AcquisitionStub,
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        fakes::make_in_memory_ledger,
        render_stub::StubContentRenderPort,
    },
    ContentDigest, ContentEraserPort, ContentStorePort, MembershipAction, MembershipRequest,
    OpenTopicRequest, Principal, RecoveryRecordPort, DOCX_MEDIA_TYPE, JPEG_MEDIA_TYPE,
    PDF_MEDIA_TYPE, PNG_MEDIA_TYPE, WEBP_MEDIA_TYPE,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};
use ideapot_server::attachments::{original, upload, ORIGINAL_PATH, UPLOAD_PATH};
use ideapot_web::app_state::{init_app_state, AppState};
use ideapot_wire::workbench::{MaterialAttachmentWire, WorkbenchActionWire, WorkbenchCommandWire};
use ideapot_wire::{ErrorEnvelopeWire, MessageCodeWire, OriginalKindWire, WIRE_SCHEMA_VERSION};
use std::sync::Arc;
use tower::ServiceExt;

const PDF: &[u8] = b"%PDF-1.7\n1 0 obj << /Type /Catalog >> endobj\ntrailer << >>\n%%EOF\n";
const DOCX: &[u8] = b"PK\x03\x04\x14\x00\x00\x00word/document.xml";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR";
const JPEG: &[u8] = b"\xFF\xD8\xFF\xE0\x00\x10JFIF";
const WEBP: &[u8] = b"RIFF\x10\x00\x00\x00WEBPVP8 ";

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

fn router() -> Router {
    Router::new()
        .route(UPLOAD_PATH, post(upload))
        .route(ORIGINAL_PATH, get(original))
}

/// The body of a refusal: the one versioned error envelope, a closed code with
/// its typed arguments and never a sentence.
fn envelope(code: MessageCodeWire) -> Vec<u8> {
    serde_json::to_vec(&ErrorEnvelopeWire {
        schema_version: WIRE_SCHEMA_VERSION,
        code,
    })
    .expect("envelope")
}

async fn call(who: Option<Uuid>, request: Request<Body>) -> (StatusCode, Vec<u8>, Response<()>) {
    let response = with_request_principal(who.map(actor), router().oneshot(request))
        .await
        .expect("router is infallible");
    let (parts, body) = response.into_parts();
    let bytes = to_bytes(body, usize::MAX)
        .await
        .expect("read body")
        .to_vec();
    (parts.status, bytes, Response::from_parts(parts, ()))
}

async fn upload_as(
    who: Option<Uuid>,
    topic: Uuid,
    filename: &str,
    bytes: Vec<u8>,
) -> (StatusCode, Vec<u8>) {
    let request = Request::builder()
        .method("POST")
        .uri(format!(
            "/api/topics/{topic}/attachments?filename={filename}"
        ))
        .body(Body::from(bytes))
        .expect("request should build");
    let (status, body, _) = call(who, request).await;
    (status, body)
}

async fn download_as(
    who: Option<Uuid>,
    topic: Uuid,
    material: Uuid,
) -> (StatusCode, Vec<u8>, Response<()>) {
    download_version(who, topic, material, None).await
}

async fn download_version(
    who: Option<Uuid>,
    topic: Uuid,
    material: Uuid,
    version: Option<u64>,
) -> (StatusCode, Vec<u8>, Response<()>) {
    let query = version.map(|v| format!("?version={v}")).unwrap_or_default();
    let request = Request::builder()
        .uri(format!(
            "/api/topics/{topic}/materials/{material}/original{query}"
        ))
        .body(Body::empty())
        .expect("request should build");
    call(who, request).await
}

fn header_value(response: &Response<()>, name: header::HeaderName) -> String {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_owned()
}

#[tokio::test]
async fn pdf_originals_are_uploaded_and_downloaded_only_by_authorized_readers() {
    let owner = Uuid::from_u128(30);
    let member = Uuid::from_u128(31);
    let outsider = Uuid::from_u128(32);
    let store = Arc::new(MemoryCommitPort::default());
    store.set_handle(owner, "junho");
    store.set_handle(member, "jimin");
    let ids = FakeId::new(100, 1000);
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        OpenTopicRequest {
            command_id: Uuid::now_v7(),
            title: "Attachment topic".into(),
            purpose: "Keep the originals".into(),
        },
    )
    .await
    .expect("open topic")
    .topic_id;
    handle_membership(
        store.as_ref(),
        store.clone(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        MembershipRequest {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            member_id: member,
            action: MembershipAction::Admit,
        },
    )
    .await
    .expect("admit member");
    let blobs = MemoryBlobStore::new();
    let extractor = StubExtractionPort::new();
    let (writer, reader) = make_in_memory_ledger();
    init_app_state(AppState {
        ledger_writer: Box::new(writer),
        ledger_reader: Box::new(reader),
        renderer: Box::new(StubContentRenderPort::new()),
        acquisition: Box::new(AcquisitionStub::with_error(
            ideapot_application::ports::acquisition::AcquisitionError::InvalidFormat(
                "unused".into(),
            ),
        )),
        id_port: Box::new(FakeId::new(500, 5000)),
        clock_port: clock.clone(),
        identity: Box::new(RequestIdentity),
        cursor: Arc::new(ideapot_adapters::cursor::ChaChaCursorToken::new([1; 32])),
        topic_commit: Some(store.clone()),
        topic_content: Some(store.clone()),
        blob_store: Some(Arc::new(blobs.clone())),
        topic_access: Some(store.clone()),
        topic_list: None,
        workbench_read: Some(store.clone()),
        data_processing_read: None,
        ai_session_read: None,
        ai_model: None,
        ai_model_id: None,
        ai_question_limit: None,
        ai_context_input_budget: None,
        ai_stage_hook: None,
        durable_doorbell: Arc::new(|_| {}),
        extraction: Some(Arc::new(
            ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
        )),
        connector: None,
    });

    // Upload: the owner receives the digest-bound reference of the stored bytes.
    let (status, body) = upload_as(Some(owner), topic, "Q3%20report.pdf", PDF.to_vec()).await;
    assert_eq!(status, StatusCode::OK);
    let uploaded: MaterialAttachmentWire = serde_json::from_slice(&body).expect("attachment wire");
    assert_eq!(uploaded.media_type, PDF_MEDIA_TYPE);
    assert_eq!(uploaded.blob.digest, ContentDigest::of(PDF));
    assert_eq!(uploaded.blob.size_bytes, PDF.len() as u64);

    // The plain upload records no material. A malformed material id is refused.
    let plain = store
        .reservation(&uploaded.blob.key)
        .await
        .expect("read reservation")
        .expect("plain reservation");
    assert_eq!(plain.target_material_id, None);
    let (status, body) = upload_as(
        Some(owner),
        topic,
        "Q3%20report.pdf&material=not-a-uuid",
        PDF.to_vec(),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body, envelope(MessageCodeWire::InvalidRequest));

    // A query the framework cannot read is the coded refusal, not its English
    // text; a caller with no session still gets the not-found answer first.
    for (who, status, code) in [
        (
            Some(owner),
            StatusCode::UNPROCESSABLE_ENTITY,
            MessageCodeWire::InvalidRequest,
        ),
        (None, StatusCode::NOT_FOUND, MessageCodeWire::NotFound),
    ] {
        let request = Request::builder()
            .uri(format!(
                "/api/topics/{topic}/materials/{}/original?version=x",
                Uuid::now_v7()
            ))
            .body(Body::empty())
            .expect("request should build");
        let (got, body, _) = call(who, request).await;
        assert_eq!(got, status);
        assert_eq!(body, envelope(code));
    }

    // Uploads are refused without topic access, over budget, or for non-PDFs.
    let missing_topic = Uuid::now_v7();
    for (who, target) in [
        (Some(outsider), topic),
        (None, topic),
        (Some(owner), missing_topic),
    ] {
        let (status, body) = upload_as(who, target, "report.pdf", PDF.to_vec()).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        // A missing and an inaccessible topic, and a caller with no session,
        // get the same body: the closed code, no sentence.
        assert_eq!(body, envelope(MessageCodeWire::NotFound));
    }
    let limit = usize::try_from(input_budget().pdf.max_bytes).expect("budget fits in memory");
    let mut oversized = PDF.to_vec();
    oversized.resize(limit + 1, b' ');
    let (status, body) = upload_as(Some(owner), topic, "big.pdf", oversized).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(
        body,
        envelope(MessageCodeWire::OriginalTooLarge {
            kind: OriginalKindWire::Pdf
        })
    );
    let declared_oversize = Request::builder()
        .method("POST")
        .uri(format!("/api/topics/{topic}/attachments?filename=big.pdf"))
        .header(header::CONTENT_LENGTH, (limit + 1).to_string())
        .body(Body::from(PDF.to_vec()))
        .expect("request should build");
    let (status, body, _) = call(Some(owner), declared_oversize).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(
        body,
        envelope(MessageCodeWire::OriginalTooLarge {
            kind: OriginalKindWire::Pdf
        })
    );
    for (filename, bytes) in [
        ("notes.pdf", b"# Not a PDF".to_vec()),
        ("empty.pdf", Vec::new()),
    ] {
        let (status, body) = upload_as(Some(owner), topic, filename, bytes).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{filename}");
        assert_eq!(
            body,
            envelope(MessageCodeWire::NotOriginalOf {
                kind: OriginalKindWire::Pdf
            })
        );
    }
    // A name outside every channel lists the supported formats.
    for filename in ["notes.txt", "anim.gif", "logo.svg", "photo.heic", "noext"] {
        let (status, body) = upload_as(Some(owner), topic, filename, PDF.to_vec()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{filename}");
        assert_eq!(body, envelope(MessageCodeWire::UnsupportedOriginal));
    }

    // Register the uploaded original for topic members, then a private one.
    let register =
        |title: &str, audience: &str, attachment: MaterialAttachmentWire| WorkbenchCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            action: WorkbenchActionWire::RegisterMaterial {
                filename: "report.pdf".into(),
                title: title.into(),
                body: String::new(),
                audience: audience.into(),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                attachment: Some(attachment),
                interpretation: None,
                position: None,
                offline: None,
            },
        };
    let shared = handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            access: store.clone(),
            blobs: &blobs,
            content_store: store.as_ref(),
            extraction: &extractor,
            ids: &ids,
            clock: clock.as_ref(),
        },
        &actor(owner),
        register("Q3 report", "Topic members", uploaded.clone()),
    )
    .await
    .expect("register shared PDF")
    .target_id;
    let private_pdf = b"%PDF-1.7\nprivate original\n%%EOF\n".to_vec();
    let (status, body) = upload_as(Some(owner), topic, "secret.pdf", private_pdf.clone()).await;
    assert_eq!(status, StatusCode::OK);
    let private_upload: MaterialAttachmentWire =
        serde_json::from_slice(&body).expect("private attachment wire");
    let private = handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            access: store.clone(),
            blobs: &blobs,
            content_store: store.as_ref(),
            extraction: &extractor,
            ids: &ids,
            clock: clock.as_ref(),
        },
        &actor(owner),
        register("Secret plan", "Only me", private_upload),
    )
    .await
    .expect("register private PDF")
    .target_id;

    // A revision upload names its material: the registrant's reservation
    // records exactly that id.
    let (status, body) = upload_as(
        Some(owner),
        topic,
        &format!("Q3%20report.pdf&material={shared}"),
        PDF.to_vec(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let revision: MaterialAttachmentWire = serde_json::from_slice(&body).expect("attachment wire");
    let linked = store
        .reservation(&revision.blob.key)
        .await
        .expect("read reservation")
        .expect("revision reservation");
    assert_eq!(linked.target_material_id, Some(shared));
    // Nobody else can revise it, and every refusal is the same one: a member
    // who reads the material, one who cannot see it, and one naming nothing.
    // Nothing is reserved.
    let nothing = Uuid::from_u128(0x8170);
    let refused: Vec<(StatusCode, Vec<u8>)> = vec![
        upload_as(
            Some(member),
            topic,
            &format!("Q3%20report.pdf&material={shared}"),
            PDF.to_vec(),
        )
        .await,
        upload_as(
            Some(member),
            topic,
            &format!("Q3%20report.pdf&material={private}"),
            PDF.to_vec(),
        )
        .await,
        upload_as(
            Some(member),
            topic,
            &format!("Q3%20report.pdf&material={nothing}"),
            PDF.to_vec(),
        )
        .await,
        upload_as(
            Some(owner),
            topic,
            &format!("Q3%20report.pdf&material={nothing}"),
            PDF.to_vec(),
        )
        .await,
    ];
    for answer in &refused {
        assert_eq!(answer.0, StatusCode::NOT_FOUND);
        assert_eq!(answer, &refused[0], "every refusal is the same answer");
    }
    assert_eq!(
        store
            .reserved_uploads(shared)
            .await
            .expect("list uploads")
            .len(),
        1,
        "a refused upload reserves nothing: only the registrant's revision is named"
    );
    assert!(store
        .reserved_uploads(private)
        .await
        .expect("list uploads")
        .is_empty());
    // A third material, whose deletion the registrant requests after a
    // revision upload: the request claims that upload, and a revision upload
    // after it gets the same answer as any other refusal.
    let (status, body) = upload_as(
        Some(owner),
        topic,
        "doomed.pdf",
        b"%PDF-1.7\ndoomed original\n%%EOF\n".to_vec(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let doomed_upload: MaterialAttachmentWire =
        serde_json::from_slice(&body).expect("doomed attachment wire");
    let doomed = handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            access: store.clone(),
            blobs: &blobs,
            content_store: store.as_ref(),
            extraction: &extractor,
            ids: &ids,
            clock: clock.as_ref(),
        },
        &actor(owner),
        register("Doomed", "Topic members", doomed_upload),
    )
    .await
    .expect("register doomed PDF")
    .target_id;
    let (status, body) = upload_as(
        Some(owner),
        topic,
        &format!("doomed.pdf&material={doomed}"),
        PDF.to_vec(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let doomed_revision: MaterialAttachmentWire =
        serde_json::from_slice(&body).expect("doomed revision wire");
    let recorder = ideapot_application::testkit::recovery_memory::MemoryRecoveryRecord::default();
    recorder
        .init(Uuid::from_u128(0x5001))
        .await
        .expect("recovery record");
    let recording =
        ideapot_application::RecordingCommitPort::new(store.clone(), Arc::new(recorder));
    handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: &recording,
            reads: store.clone(),
            access: store.clone(),
            blobs: &blobs,
            content_store: store.as_ref(),
            extraction: &extractor,
            ids: &ids,
            clock: clock.as_ref(),
        },
        &actor(owner),
        WorkbenchCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            action: WorkbenchActionWire::RequestMaterialDeletion {
                material_id: doomed,
            },
        },
    )
    .await
    .expect("request the deletion");
    assert_eq!(
        store
            .reservation(&doomed_revision.blob.key)
            .await
            .expect("read reservation")
            .expect("revision reservation")
            .state,
        ideapot_application::ReservationState::Reclaiming
    );
    let after_request = upload_as(
        Some(owner),
        topic,
        &format!("doomed.pdf&material={doomed}"),
        PDF.to_vec(),
    )
    .await;
    assert_eq!(after_request, refused[0]);
    assert_eq!(
        store
            .reserved_uploads(doomed)
            .await
            .expect("list uploads")
            .len(),
        1,
        "the refused upload after the request reserved nothing"
    );

    // Owner and member read the shared original byte-for-byte.
    for reader in [owner, member] {
        let (status, body, response) = download_as(Some(reader), topic, shared).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, PDF);
        assert_eq!(
            header_value(&response, header::CONTENT_TYPE),
            PDF_MEDIA_TYPE
        );
        assert_eq!(
            header_value(&response, header::CONTENT_DISPOSITION),
            "attachment; filename=\"Q3 report.pdf\""
        );
        assert_eq!(header_value(&response, header::CACHE_CONTROL), "no-store");
    }
    let (status, body, _) = download_as(Some(owner), topic, private).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, private_pdf);

    // Denied, unauthenticated, hidden, and missing all look identical.
    let (_, missing_body, _) = download_as(Some(owner), topic, Uuid::now_v7()).await;
    assert_eq!(missing_body, envelope(MessageCodeWire::NotFound));
    for (who, target_topic, material) in [
        (Some(outsider), topic, shared),
        (None, topic, shared),
        (Some(member), topic, private),
        (Some(outsider), topic, private),
        (Some(owner), missing_topic, shared),
    ] {
        let (status, body, response) = download_as(who, target_topic, material).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body, missing_body);
        assert!(!body.starts_with(b"%PDF-"));
        assert!(response
            .headers()
            .get(header::CONTENT_DISPOSITION)
            .is_none());
    }

    // DOCX: accepted with its media type, refused when not a zip or too big.
    let (status, body) = upload_as(Some(owner), topic, "Notes.DOCX", DOCX.to_vec()).await;
    assert_eq!(status, StatusCode::OK);
    let docx: MaterialAttachmentWire = serde_json::from_slice(&body).expect("docx wire");
    assert_eq!(docx.media_type, DOCX_MEDIA_TYPE);
    assert_eq!(docx.blob.digest, ContentDigest::of(DOCX));
    let (status, body) = upload_as(Some(owner), topic, "notes.docx", PDF.to_vec()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body,
        envelope(MessageCodeWire::NotOriginalOf {
            kind: OriginalKindWire::Docx
        })
    );
    let docx_limit = usize::try_from(input_budget().docx.max_bytes).expect("budget fits");
    let mut big_docx = DOCX.to_vec();
    big_docx.resize(docx_limit + 1, 0);
    let (status, body) = upload_as(Some(owner), topic, "big.docx", big_docx).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(
        body,
        envelope(MessageCodeWire::OriginalTooLarge {
            kind: OriginalKindWire::Docx
        })
    );

    // A PDF revision: the default original is v2, `?version=1` still v1.
    let revised_pdf = b"%PDF-1.7\nrevised original\n%%EOF\n".to_vec();
    let (status, body) = upload_as(Some(owner), topic, "report-v2.pdf", revised_pdf.clone()).await;
    assert_eq!(status, StatusCode::OK);
    let revised_upload: MaterialAttachmentWire =
        serde_json::from_slice(&body).expect("revised attachment wire");
    handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            access: store.clone(),
            blobs: &blobs,
            content_store: store.as_ref(),
            extraction: &extractor,
            ids: &ids,
            clock: clock.as_ref(),
        },
        &actor(owner),
        WorkbenchCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            action: WorkbenchActionWire::ReviseMaterial {
                material_id: shared,
                version: 1,
                filename: "report-v2.pdf".into(),
                body: String::new(),
                reason: "Updated figures".into(),
                attachment: Some(revised_upload),
                interpretation: None,
                position: None,
            },
        },
    )
    .await
    .expect("revise shared PDF");
    let (status, body, _) = download_as(Some(member), topic, shared).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, revised_pdf);
    let (status, body, _) = download_version(Some(member), topic, shared, Some(2)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, revised_pdf);
    let (status, body, response) = download_version(Some(member), topic, shared, Some(1)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, PDF);
    assert_eq!(
        header_value(&response, header::CONTENT_TYPE),
        PDF_MEDIA_TYPE
    );
    let (status, body, _) = download_version(Some(owner), topic, shared, Some(9)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body, missing_body);
    let (status, _, _) = download_version(Some(outsider), topic, shared, Some(1)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Images: the signature decides the media type and must match the name.
    for (filename, bytes, media_type) in [
        ("sign.PNG", PNG, PNG_MEDIA_TYPE),
        ("photo.jpeg", JPEG, JPEG_MEDIA_TYPE),
        ("photo.jpg", JPEG, JPEG_MEDIA_TYPE),
        ("board.webp", WEBP, WEBP_MEDIA_TYPE),
    ] {
        let (status, body) = upload_as(Some(owner), topic, filename, bytes.to_vec()).await;
        assert_eq!(status, StatusCode::OK, "{filename}");
        let image: MaterialAttachmentWire = serde_json::from_slice(&body).expect("image wire");
        assert_eq!(image.media_type, media_type, "{filename}");
        assert_eq!(image.blob.digest, ContentDigest::of(bytes));
    }
    for (filename, bytes) in [
        ("sign.png", JPEG.to_vec()),
        ("photo.jpg", PNG.to_vec()),
        ("board.webp", b"RIFF\x10\x00\x00\x00WAVEfmt ".to_vec()),
        ("sign.png", b"GIF89a".to_vec()),
        ("sign.png", Vec::new()),
    ] {
        let (status, body) = upload_as(Some(owner), topic, filename, bytes).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{filename}");
        assert_eq!(
            body,
            envelope(MessageCodeWire::NotOriginalOf {
                kind: OriginalKindWire::Image
            })
        );
    }
    let image_limit = usize::try_from(input_budget().image.max_bytes).expect("budget fits");
    let mut big_image = PNG.to_vec();
    big_image.resize(image_limit + 1, 0);
    let (status, body) = upload_as(Some(owner), topic, "big.png", big_image).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(
        body,
        envelope(MessageCodeWire::OriginalTooLarge {
            kind: OriginalKindWire::Image
        })
    );

    // A registered image downloads as an attachment named after its format.
    let (status, body) = upload_as(Some(owner), topic, "sign.png", PNG.to_vec()).await;
    assert_eq!(status, StatusCode::OK);
    let png_upload: MaterialAttachmentWire = serde_json::from_slice(&body).expect("png wire");
    let image = handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            access: store.clone(),
            blobs: &blobs,
            content_store: store.as_ref(),
            extraction: &extractor,
            ids: &ids,
            clock: clock.as_ref(),
        },
        &actor(owner),
        WorkbenchCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            action: WorkbenchActionWire::RegisterMaterial {
                filename: "sign.png".into(),
                title: "Station sign".into(),
                body: String::new(),
                audience: "Topic members".into(),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                attachment: Some(png_upload),
                interpretation: Some("Exit B closes at 22:00".into()),
                position: Some("top-right sign".into()),
                offline: None,
            },
        },
    )
    .await
    .expect("register image")
    .target_id;
    let (status, body, response) = download_as(Some(member), topic, image).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, PNG);
    assert_eq!(
        header_value(&response, header::CONTENT_TYPE),
        PNG_MEDIA_TYPE
    );
    assert_eq!(
        header_value(&response, header::CONTENT_DISPOSITION),
        "attachment; filename=\"Station sign.png\""
    );

    // A JPEG revision downloads as `.jpg`; the PNG v1 still opens.
    let (status, body) = upload_as(Some(owner), topic, "sign-v2.jpg", JPEG.to_vec()).await;
    assert_eq!(status, StatusCode::OK);
    let jpeg_upload: MaterialAttachmentWire = serde_json::from_slice(&body).expect("jpeg wire");
    handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            access: store.clone(),
            blobs: &blobs,
            content_store: store.as_ref(),
            extraction: &extractor,
            ids: &ids,
            clock: clock.as_ref(),
        },
        &actor(owner),
        WorkbenchCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            action: WorkbenchActionWire::ReviseMaterial {
                material_id: image,
                version: 1,
                filename: "sign-v2.jpg".into(),
                body: String::new(),
                reason: "New photo".into(),
                attachment: Some(jpeg_upload),
                interpretation: Some("Exit B closes at 23:00".into()),
                position: Some("bottom-left notice".into()),
            },
        },
    )
    .await
    .expect("revise image");
    let (status, body, response) = download_as(Some(member), topic, image).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, JPEG);
    assert_eq!(
        header_value(&response, header::CONTENT_TYPE),
        JPEG_MEDIA_TYPE
    );
    assert_eq!(
        header_value(&response, header::CONTENT_DISPOSITION),
        "attachment; filename=\"Station sign.jpg\""
    );
    let (status, body, response) = download_version(Some(member), topic, image, Some(1)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, PNG);
    assert_eq!(
        header_value(&response, header::CONTENT_DISPOSITION),
        "attachment; filename=\"Station sign.png\""
    );
}
