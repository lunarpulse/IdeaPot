// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Shared value objects — reused across aggregates and later epics.
//!
//! Pattern-0 guarantee: this module performs NO I/O, no wall-clock access, no
//! random number generation. Pure structs + `CanonicalEncode` impls only.
//!
//! `Span` is the W3C Web Annotation selector composite (architecture.md line
//! 541: "shared VOs: Span(W3C selector) · Weight · BlastRadius · …"). It is
//! introduced by Story 1.9 for comment anchoring and reused by later epics
//! for proposal anchoring and blast-radius scoping.

use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use serde::{Deserialize, Serialize};

/// W3C Web Annotation `TextQuoteSelector` — the selected text plus
/// surrounding context, used to re-anchor a span after content edits.
///
/// _[Source: W3C Web Annotation Data Model §4.2.4.]_
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextQuoteSelector {
    /// The exact selected text.
    pub exact: String,
    /// ~32 characters of context immediately before the selection.
    pub prefix: String,
    /// ~32 characters of context immediately after the selection.
    pub suffix: String,
}

/// W3C Web Annotation `TextPositionSelector` — character offsets within the
/// anchor block. Fallback selector when the quote selector fails to match
/// (e.g. after large edits).
///
/// _[Source: W3C Web Annotation Data Model §4.2.5.]_
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextPositionSelector {
    /// Character offset of the selection start within the anchor block.
    pub start: u32,
    /// Character offset of the selection end within the anchor block.
    pub end: u32,
}

/// W3C Web Annotation selector composite — the stable identity of a span
/// within a document.
///
/// Composed of three selector layers, most-to-least stable:
/// - `anchor_id` (stable-unit-id): the `SpanAnchorId` content-hash from
///   `artifact::compute_span_anchors` — the primary anchor.
/// - `text_quote`: handles re-anchoring after content edits.
/// - `text_position`: fallback when the quote selector fails.
///
/// The anchor identity is never mutated once recorded — re-anchor/orphan
/// *transitions* are a seam deferred to Epic 3 (Story 3.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    /// The `SpanAnchorId` (12-hex content-hash) from Story 1.8's
    /// `compute_span_anchors`. This is the primary anchor (stable-unit-id).
    pub anchor_id: String,
    pub text_quote: TextQuoteSelector,
    pub text_position: TextPositionSelector,
}

impl CanonicalEncode for TextQuoteSelector {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("exact", &self.exact);
        enc.field("prefix", &self.prefix);
        enc.field("suffix", &self.suffix);
        enc.finish_map();
    }
}

impl CanonicalEncode for TextPositionSelector {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("end", &(self.end as u64));
        enc.field("start", &(self.start as u64));
        enc.finish_map();
    }
}

impl CanonicalEncode for Span {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("anchor_id", &self.anchor_id);
        enc.field("text_position", &self.text_position);
        enc.field("text_quote", &self.text_quote);
        enc.finish_map();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_span() -> Span {
        Span {
            anchor_id: "a1b2c3d4e5f6".to_owned(),
            text_quote: TextQuoteSelector {
                exact: "selected text".to_owned(),
                prefix: "before ".to_owned(),
                suffix: " after".to_owned(),
            },
            text_position: TextPositionSelector { start: 10, end: 24 },
        }
    }

    #[test]
    fn span_canonical_encoding_is_deterministic() {
        let span = sample_span();
        let mut enc1 = CanonicalEncoder::new();
        span.encode(&mut enc1);
        let bytes1 = enc1.finish();

        let mut enc2 = CanonicalEncoder::new();
        span.encode(&mut enc2);
        let bytes2 = enc2.finish();

        assert_eq!(bytes1.as_bytes(), bytes2.as_bytes());
    }
}
