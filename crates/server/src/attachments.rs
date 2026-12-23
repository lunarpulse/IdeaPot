// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-05: PDF/DOCX/image original upload and authorized download.
//!
//! The upload picks the channel and media type from the `?filename=`
//! extension (`.pdf`, `.docx`, `.png`, `.jpg`/`.jpeg` or `.webp`), bounds the
//! body by that channel's `max_bytes` and requires the file signature to name
//! the same media type (`%PDF-`, `PK\x03\x04`, PNG, JPEG or WebP). The
//! download serves the current version's original, or a specific one with
//! `?version=N`, always as an `attachment` named after the real format.
//!
//! Both routes sit inside the cookie-session/Origin layer. The upload stores
//! the verified bytes before any commit and answers the digest-bound
//! reference the client then registers; the download re-runs the AD-8
//! material visibility check and never reveals whether a hidden original
//! exists.

use axum::{
    body::{to_bytes, Body},
    extract::{
        rejection::{PathRejection, QueryRejection},
        Path, Query, Request,
    },
    http::{header, Extensions, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use ideapot_application::{
    attachment_lifecycle::attachment_lifecycle,
    input_budget::input_budget,
    original_kind,
    services::attachments::{
        store_attachment, store_revision_attachment, RevisionUploadError, RevisionUploadPorts,
        StoreAttachmentPorts, StoreAttachmentRequest,
    },
    signature_media_type, AccessService, InputChannel, Principal, TopicWorkbenchService, Uuid,
    WorkbenchError, DOCX_MEDIA_TYPE, JPEG_MEDIA_TYPE, PNG_MEDIA_TYPE, WEBP_MEDIA_TYPE,
};
use ideapot_web::app_state::{app_state, AppState};
use ideapot_wire::{
    workbench::MaterialAttachmentWire, ErrorEnvelopeWire, MessageCodeWire, OriginalKindWire,
    WIRE_SCHEMA_VERSION,
};

/// Upload a PDF, DOCX or image original for a topic; the raw request body is the file.
pub const UPLOAD_PATH: &str = "/api/topics/{topic_id}/attachments";
/// Download the original bytes of a visible material.
pub const ORIGINAL_PATH: &str = "/api/topics/{topic_id}/materials/{material_id}/original";

/// A refusal: the status and the one versioned error envelope, a closed code
/// with typed arguments and never a sentence; the screen words it.
fn refusal(status: StatusCode, code: MessageCodeWire) -> Response {
    (
        status,
        Json(ErrorEnvelopeWire {
            schema_version: WIRE_SCHEMA_VERSION,
            code,
        }),
    )
        .into_response()
}

fn max_bytes(channel: InputChannel) -> u64 {
    match channel {
        InputChannel::Pdf => input_budget().pdf.max_bytes,
        InputChannel::Docx => input_budget().docx.max_bytes,
        InputChannel::Image => input_budget().image.max_bytes,
    }
}

/// The wire name of a channel's originals.
fn kind_wire(channel: InputChannel) -> OriginalKindWire {
    match channel {
        InputChannel::Pdf => OriginalKindWire::Pdf,
        InputChannel::Docx => OriginalKindWire::Docx,
        InputChannel::Image => OriginalKindWire::Image,
    }
}

/// Download file extension of an original's media type.
fn extension(media_type: &str) -> &'static str {
    match media_type {
        DOCX_MEDIA_TYPE => "docx",
        PNG_MEDIA_TYPE => "png",
        JPEG_MEDIA_TYPE => "jpg",
        WEBP_MEDIA_TYPE => "webp",
        _ => "pdf",
    }
}
#[derive(serde::Deserialize)]
pub struct UploadQuery {
    filename: Option<String>,
    /// The material this upload is a revision of; absent for a registration.
    material: Option<String>,
}

/// The material a revision upload names, if any. Only an explicit, well-formed
/// id links an upload to a material: nothing is inferred from the person or
/// the topic.
fn revision_target(material: Option<&str>) -> Result<Option<Uuid>, MessageCodeWire> {
    material
        .map(|raw| Uuid::parse_str(raw).map_err(|_| MessageCodeWire::InvalidRequest))
        .transpose()
}

#[derive(serde::Deserialize)]
pub struct OriginalQuery {
    version: Option<u64>,
}

fn not_found() -> Response {
    refusal(StatusCode::NOT_FOUND, MessageCodeWire::NotFound)
}

fn unavailable() -> Response {
    refusal(
        StatusCode::SERVICE_UNAVAILABLE,
        MessageCodeWire::Unavailable,
    )
}

/// The request principal, resolved the same way the server functions do:
/// the request-scoped identity first, then the auth layer's extension.
async fn principal_id(state: &AppState, extensions: &Extensions) -> Option<Uuid> {
    let principal = match state.identity.current_principal().await {
        Some(principal) => principal,
        None => extensions.get::<Principal>()?.clone(),
    };
    Uuid::parse_str(&principal.actor.id).ok()
}

/// An extractor rejection (bad path or query) as the coded envelope, never
/// the framework's English text. Callers answer it only after the person is
/// authenticated, so the order of refusals is unchanged.
fn invalid_request() -> Response {
    refusal(
        StatusCode::UNPROCESSABLE_ENTITY,
        MessageCodeWire::InvalidRequest,
    )
}

pub async fn upload(
    topic_id: Result<Path<String>, PathRejection>,
    query: Result<Query<UploadQuery>, QueryRejection>,
    request: Request<Body>,
) -> Response {
    let state = app_state();
    let (parts, body) = request.into_parts();
    let Some(principal) = principal_id(state, &parts.extensions).await else {
        return not_found();
    };
    let (Ok(Path(topic_id)), Ok(Query(query))) = (topic_id, query) else {
        return invalid_request();
    };
    let Ok(topic_id) = Uuid::parse_str(&topic_id) else {
        return not_found();
    };
    let (Some(access), Some(content), Some(blobs)) = (
        state.topic_access.clone(),
        state.topic_content.clone(),
        state.blob_store.clone(),
    ) else {
        return unavailable();
    };
    let Ok(lifecycle) = attachment_lifecycle() else {
        return unavailable();
    };
    match AccessService::new(access)
        .topic_access(principal, topic_id)
        .await
    {
        Ok(Some(decision)) if decision.allowed => {}
        Ok(_) => return not_found(),
        Err(error) => return workbench_error(error.into()),
    }
    let Some((channel, media_type)) = query.filename.as_deref().and_then(original_kind) else {
        return refusal(
            StatusCode::UNPROCESSABLE_ENTITY,
            MessageCodeWire::UnsupportedOriginal,
        );
    };
    let target_material_id = match revision_target(query.material.as_deref()) {
        Ok(target) => target,
        Err(code) => return refusal(StatusCode::UNPROCESSABLE_ENTITY, code),
    };
    let limit = max_bytes(channel);
    let declared = parts
        .headers
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok());
    if declared.is_some_and(|length| length > limit) {
        return refusal(
            StatusCode::PAYLOAD_TOO_LARGE,
            MessageCodeWire::OriginalTooLarge {
                kind: kind_wire(channel),
            },
        );
    }
    // The bounded read fails once the body passes the budget; a body that
    // cannot be read to the end is never stored either.
    let Ok(bytes) = to_bytes(body, usize::try_from(limit).unwrap_or(usize::MAX)).await else {
        return refusal(
            StatusCode::PAYLOAD_TOO_LARGE,
            MessageCodeWire::OriginalTooLarge {
                kind: kind_wire(channel),
            },
        );
    };
    // The signature decides the media type; it must be the one the name names.
    if signature_media_type(&bytes) != Some(media_type) {
        return refusal(
            StatusCode::UNPROCESSABLE_ENTITY,
            MessageCodeWire::NotOriginalOf {
                kind: kind_wire(channel),
            },
        );
    }
    // AD-12: the shared path reserves the key for this principal and topic
    // before the bytes are stored, so an unregistered upload is reclaimed.
    let ports = StoreAttachmentPorts {
        content: content.as_ref(),
        blobs: blobs.as_ref(),
        ids: state.id_port.as_ref(),
        clock: state.clock_port.as_ref(),
        lifecycle,
    };
    // A revision upload is judged and reserved under the material's deletion
    // guard; a person who cannot revise the material gets the same answer as
    // for a material that does not exist.
    let stored = match target_material_id {
        Some(material_id) => {
            let (Some(commit), Some(reads)) =
                (state.topic_commit.clone(), state.workbench_read.clone())
            else {
                return unavailable();
            };
            match store_revision_attachment(
                &ports,
                RevisionUploadPorts {
                    commit: commit.as_ref(),
                    reads: reads.as_ref(),
                },
                principal,
                topic_id,
                material_id,
                bytes.to_vec(),
            )
            .await
            {
                Ok(blob) => Ok(blob),
                Err(RevisionUploadError::NotRevisable) => return not_found(),
                Err(_) => Err(()),
            }
        }
        None => store_attachment(
            &ports,
            StoreAttachmentRequest {
                principal_id: principal,
                topic_id,
                bytes: bytes.to_vec(),
            },
        )
        .await
        .map_err(|_| ()),
    };
    match stored {
        Ok(blob) => Json(MaterialAttachmentWire {
            blob,
            media_type: media_type.to_owned(),
        })
        .into_response(),
        Err(()) => unavailable(),
    }
}

pub async fn original(
    ids: Result<Path<(String, String)>, PathRejection>,
    query: Result<Query<OriginalQuery>, QueryRejection>,
    request: Request<Body>,
) -> Response {
    let state = app_state();
    let Some(principal) = principal_id(state, request.extensions()).await else {
        return not_found();
    };
    let (Ok(Path((topic_id, material_id))), Ok(Query(query))) = (ids, query) else {
        return invalid_request();
    };
    let (Ok(topic_id), Ok(material_id)) =
        (Uuid::parse_str(&topic_id), Uuid::parse_str(&material_id))
    else {
        return not_found();
    };
    let (Some(reads), Some(access), Some(content), Some(blobs)) = (
        state.workbench_read.clone(),
        state.topic_access.clone(),
        state.topic_content.clone(),
        state.blob_store.clone(),
    ) else {
        return unavailable();
    };
    let service = TopicWorkbenchService::new(reads, access, content, state.clock_port.clone());
    let (attachment, title, bytes) = match service
        .original(
            blobs.as_ref(),
            principal,
            topic_id,
            material_id,
            query.version,
        )
        .await
    {
        Ok(original) => original,
        Err(error) => return workbench_error(error),
    };
    let Ok(content_type) = HeaderValue::from_str(&attachment.media_type) else {
        return unavailable();
    };
    let Ok(disposition) = HeaderValue::from_str(&format!(
        "attachment; filename=\"{}.{}\"",
        download_name(&title),
        extension(&attachment.media_type)
    )) else {
        return unavailable();
    };
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, content_type),
            (header::CONTENT_DISPOSITION, disposition),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        ],
        bytes,
    )
        .into_response()
}

fn workbench_error(error: WorkbenchError) -> Response {
    match error {
        WorkbenchError::NotFound => not_found(),
        _ => unavailable(),
    }
}

/// The title reduced to a header-safe file stem; nothing usable → `original`.
fn download_name(title: &str) -> String {
    let kept: String = title
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '.' | '_' | '-'))
        .collect();
    let kept = kept.trim();
    if kept.is_empty() {
        "original".to_owned()
    } else {
        kept.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::{download_name, revision_target, MessageCodeWire, Uuid};

    #[test]
    fn a_revision_upload_names_its_material_only_by_a_well_formed_id() {
        let id = Uuid::from_u128(0x8170);
        assert_eq!(revision_target(None), Ok(None));
        assert_eq!(revision_target(Some(&id.to_string())), Ok(Some(id)));
        assert_eq!(
            revision_target(Some("not-a-uuid")),
            Err(MessageCodeWire::InvalidRequest)
        );
        assert_eq!(
            revision_target(Some("")),
            Err(MessageCodeWire::InvalidRequest)
        );
    }

    #[test]
    fn download_names_keep_only_header_safe_characters() {
        assert_eq!(
            download_name("Q3 report_v1.2-final"),
            "Q3 report_v1.2-final"
        );
        assert_eq!(download_name("a\"b\r\n/c;d"), "abcd");
        assert_eq!(download_name("한국어"), "original");
        assert_eq!(download_name("  "), "original");
    }
}
