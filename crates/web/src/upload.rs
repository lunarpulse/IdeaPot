//! Posting a chosen original to the topic's attachment route before the
//! request that registers it. Transport only: what the member is told about
//! a failure is the form's (`form.rs`), so nothing here is worded.

use ideapot_kernel::Uuid;
use ideapot_wire::workbench::MaterialAttachmentWire;

use crate::refusal::Rejection;

/// Why posting an original to the upload route did not return an attachment.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum UploadFailure {
    /// The server refused the request (401/403/413/422) with this refusal:
    /// the route's JSON error envelope (a refused file), the auth layer's
    /// (a session that ended, an origin that does not match) or the same body
    /// a server function's payload carries.
    Rejected(Rejection),
    /// The topic is not accessible.
    NotFound,
    /// Network or storage failure; submitting again uploads again.
    Unavailable,
}

/// Maps a non-success upload response to its form outcome. A refusal is the
/// JSON envelope of the route (413/422) or of the auth layer (401/403); a
/// code this build does not know is still a refusal (its generic sentence),
/// and a body that is no envelope at all (a proxy's page, say) leaves the
/// upload retryable.
pub(crate) fn upload_failure(status: u16, body: &str) -> UploadFailure {
    match status {
        404 => UploadFailure::NotFound,
        401 | 403 | 413 | 422 => crate::refusal::rejection_of_body(body)
            .map_or(UploadFailure::Unavailable, UploadFailure::Rejected),
        _ => UploadFailure::Unavailable,
    }
}

/// The address an original is posted to. `encoded_filename` is already
/// percent-encoded. A revision names the material it is a revision of, so the
/// server can tie the stored bytes to that material before the revision
/// commits; a registration names none.
#[cfg_attr(not(feature = "web"), allow(dead_code))]
pub(crate) fn upload_url(
    topic_id: Uuid,
    encoded_filename: &str,
    target_material_id: Option<Uuid>,
) -> String {
    match target_material_id {
        Some(material) => format!(
            "/api/topics/{topic_id}/attachments?filename={encoded_filename}&material={material}"
        ),
        None => format!("/api/topics/{topic_id}/attachments?filename={encoded_filename}"),
    }
}

/// Posts the original bytes before commit; the command then carries only the returned `BlobRef`.
#[cfg(feature = "web")]
pub(crate) async fn upload_original(
    topic_id: Uuid,
    target_material_id: Option<Uuid>,
    filename: &str,
    bytes: &[u8],
) -> Result<MaterialAttachmentWire, UploadFailure> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    let window = web_sys::window().ok_or(UploadFailure::Unavailable)?;
    let url = upload_url(
        topic_id,
        &String::from(js_sys::encode_uri_component(filename)),
        target_material_id,
    );
    let init = web_sys::RequestInit::new();
    init.set_method(crate::machine_text::HTTP_POST);
    init.set_credentials(web_sys::RequestCredentials::SameOrigin);
    init.set_body(&js_sys::Uint8Array::from(bytes));
    let response: web_sys::Response = JsFuture::from(window.fetch_with_str_and_init(&url, &init))
        .await
        .ok()
        .and_then(|value| value.dyn_into().ok())
        .ok_or(UploadFailure::Unavailable)?;
    let text = JsFuture::from(response.text().map_err(|_| UploadFailure::Unavailable)?)
        .await
        .map_err(|_| UploadFailure::Unavailable)?
        .as_string()
        .unwrap_or_default();
    if response.status() == 200 {
        serde_json::from_str(&text).map_err(|_| UploadFailure::Unavailable)
    } else {
        Err(upload_failure(response.status(), &text))
    }
}

#[cfg(not(feature = "web"))]
pub(crate) async fn upload_original(
    _topic_id: Uuid,
    _target_material_id: Option<Uuid>,
    _filename: &str,
    _bytes: &[u8],
) -> Result<MaterialAttachmentWire, UploadFailure> {
    // Nothing is uploaded outside the browser: no answer, as a refused
    // connection gives none.
    Err(upload_failure(0, ""))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ideapot_wire::MessageCodeWire;

    #[test]
    fn a_revision_upload_names_its_material_and_a_registration_names_none() {
        let topic = Uuid::from_u128(1);
        let material = Uuid::from_u128(2);
        assert_eq!(
            upload_url(topic, "memo.pdf", None),
            format!("/api/topics/{topic}/attachments?filename=memo.pdf")
        );
        assert_eq!(
            upload_url(topic, "memo%20v2.pdf", Some(material)),
            format!("/api/topics/{topic}/attachments?filename=memo%20v2.pdf&material={material}")
        );
    }

    fn envelope(code: MessageCodeWire) -> String {
        ideapot_wire::refusal_details(code).to_string()
    }

    #[test]
    fn upload_rejections_carry_the_server_code_and_others_stay_retryable() {
        let too_large = MessageCodeWire::OriginalTooLarge {
            kind: ideapot_wire::OriginalKindWire::Image,
        };
        assert_eq!(
            upload_failure(413, &envelope(too_large)),
            UploadFailure::Rejected(Rejection::of(too_large))
        );
        assert_eq!(
            upload_failure(422, &envelope(MessageCodeWire::UnsupportedOriginal)),
            UploadFailure::Rejected(Rejection::of(MessageCodeWire::UnsupportedOriginal))
        );
        // A code this build does not know, or another schema version, is a
        // refusal with the generic sentence.
        assert_eq!(
            upload_failure(422, r#"{"schema_version":1,"code":"SomethingNew"}"#),
            UploadFailure::Rejected(Rejection::unknown())
        );
        assert_eq!(
            upload_failure(413, r#"{"schema_version":9,"code":"NotFound"}"#),
            UploadFailure::Rejected(Rejection::unknown())
        );
        // No envelope (a bare sentence, a blank body, a proxy's page) is
        // nothing the member can act on.
        assert_eq!(
            upload_failure(413, "The image is too large"),
            UploadFailure::Unavailable
        );
        assert_eq!(upload_failure(413, "  "), UploadFailure::Unavailable);
        assert_eq!(
            upload_failure(404, &envelope(MessageCodeWire::NotFound)),
            UploadFailure::NotFound
        );
        assert_eq!(upload_failure(404, ""), UploadFailure::NotFound);
        assert_eq!(upload_failure(500, "boom"), UploadFailure::Unavailable);
    }

    #[test]
    fn the_auth_layers_refusals_are_the_members_to_read() {
        // A session that ended: the client error payload shape the layer writes.
        let unauthenticated = serde_json::json!({
            "message": "Unauthenticated",
            "code": 401,
            "details": ideapot_wire::refusal_details(MessageCodeWire::Unauthenticated),
        })
        .to_string();
        assert_eq!(
            upload_failure(401, &unauthenticated),
            UploadFailure::Rejected(Rejection::of(MessageCodeWire::Unauthenticated))
        );
        // An origin that does not match: the bare versioned envelope.
        assert_eq!(
            upload_failure(403, &envelope(MessageCodeWire::Denied)),
            UploadFailure::Rejected(Rejection::of(MessageCodeWire::Denied))
        );
        assert_eq!(
            upload_failure(403, r#"{"schema_version":1,"code":"SomethingNew"}"#),
            UploadFailure::Rejected(Rejection::unknown())
        );
        assert_eq!(upload_failure(403, "Forbidden"), UploadFailure::Unavailable);
        assert_eq!(upload_failure(401, ""), UploadFailure::Unavailable);
    }
}
