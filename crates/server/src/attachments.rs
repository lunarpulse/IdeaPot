// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-05: PDF original upload and authorized download.
//!
//! Both routes sit inside the cookie-session/Origin layer. The upload stores
//! the verified bytes before any commit and answers the digest-bound
//! reference the client then registers; the download re-runs the AD-8
//! material visibility check and never reveals whether a hidden original
//! exists.

use axum::{
    body::{to_bytes, Body},
    extract::{Path, Query, Request},
    http::{header, Extensions, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use ideapot_application::{
    attachment_lifecycle::attachment_lifecycle, input_budget::input_budget,
    services::attachments::store_attachment, AccessService, Principal, TopicWorkbenchService, Uuid,
    WorkbenchError, PDF_MEDIA_TYPE,
};
use ideapot_web::app_state::{app_state, AppState};
use ideapot_wire::workbench::MaterialAttachmentWire;

/// Upload a PDF original for a topic; the raw request body is the file.
pub const UPLOAD_PATH: &str = "/api/topics/{topic_id}/attachments";
/// Download the original bytes of a visible material.
pub const ORIGINAL_PATH: &str = "/api/topics/{topic_id}/materials/{material_id}/original";

const TOO_LARGE: &str = "The PDF exceeds the input size limit";
const NOT_PDF: &str = "The file is not a PDF";
const PDF_MAGIC: &[u8] = b"%PDF-";

#[derive(serde::Deserialize)]
pub struct UploadQuery {
    filename: Option<String>,
}

fn not_found() -> Response {
    (StatusCode::NOT_FOUND, "not found").into_response()
}

fn unavailable() -> Response {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        "Topic workbench unavailable",
    )
        .into_response()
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

pub async fn upload(
    Path(topic_id): Path<String>,
    Query(query): Query<UploadQuery>,
    request: Request<Body>,
) -> Response {
    let state = app_state();
    let (parts, body) = request.into_parts();
    let Some(principal) = principal_id(state, &parts.extensions).await else {
        return not_found();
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
    let limit = input_budget().pdf.max_bytes;
    let declared = parts
        .headers
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok());
    if declared.is_some_and(|length| length > limit) {
        return (StatusCode::PAYLOAD_TOO_LARGE, TOO_LARGE).into_response();
    }
    // The bounded read fails once the body passes the budget; a body that
    // cannot be read to the end is never stored either.
    let Ok(bytes) = to_bytes(body, usize::try_from(limit).unwrap_or(usize::MAX)).await else {
        return (StatusCode::PAYLOAD_TOO_LARGE, TOO_LARGE).into_response();
    };
    let is_pdf_name = query
        .filename
        .as_deref()
        .is_some_and(|name| name.to_ascii_lowercase().ends_with(".pdf"));
    if !is_pdf_name || !bytes.starts_with(PDF_MAGIC) {
        return (StatusCode::UNPROCESSABLE_ENTITY, NOT_PDF).into_response();
    }
    // AD-12: the shared path reserves the key for this principal and topic
    // before the bytes are stored, so an unregistered upload is reclaimed.
    match store_attachment(
        content.as_ref(),
        blobs.as_ref(),
        state.id_port.as_ref(),
        state.clock_port.as_ref(),
        lifecycle,
        principal,
        topic_id,
        bytes.to_vec(),
    )
    .await
    {
        Ok(blob) => Json(MaterialAttachmentWire {
            blob,
            media_type: PDF_MEDIA_TYPE.to_owned(),
        })
        .into_response(),
        Err(_) => unavailable(),
    }
}

pub async fn original(
    Path((topic_id, material_id)): Path<(String, String)>,
    request: Request<Body>,
) -> Response {
    let state = app_state();
    let Some(principal) = principal_id(state, request.extensions()).await else {
        return not_found();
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
        .original(blobs.as_ref(), principal, topic_id, material_id)
        .await
    {
        Ok(original) => original,
        Err(error) => return workbench_error(error),
    };
    let Ok(content_type) = HeaderValue::from_str(&attachment.media_type) else {
        return unavailable();
    };
    let Ok(disposition) = HeaderValue::from_str(&format!(
        "attachment; filename=\"{}.pdf\"",
        download_name(&title)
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
    use super::download_name;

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
