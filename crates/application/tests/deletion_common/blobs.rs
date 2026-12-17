// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! File-original fixtures of the deletion test crates: a blob key, a PDF
//! payload and the attachment that records it.

use ideapot_application::*;

use super::ids::id;

pub fn key(n: u128) -> BlobKey {
    BlobKey(id(0xB000 + n))
}

pub fn payload(marker: &str) -> Vec<u8> {
    format!("%PDF-1.4\n% {marker}\n%%EOF\n").into_bytes()
}

pub fn pdf(blob: BlobRef) -> MaterialAttachment {
    MaterialAttachment {
        channel: InputChannel::Pdf,
        blob,
        media_type: PDF_MEDIA_TYPE.into(),
        extraction: ExtractionState::Extracted,
        extraction_issue: None,
    }
}
