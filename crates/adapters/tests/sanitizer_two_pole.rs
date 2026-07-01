// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Two-pole conformance test for the sanitizer bypass mutant (D32 anti-vacuous).
//!
//! GREEN pole: real `SharedRenderer` strips `<script>` tags.
//! RED pole: `MutantUnsanitizedRenderer` passes `<script>` through.
//!
//! The structural separation (separate struct, not a flag) makes the
//! contract-relevant divergence explicitly visible. Pattern from
//! `projection_two_pole.rs` and `determinism_two_pole.rs`.

#![cfg(feature = "render")]
#![allow(clippy::unwrap_used)]

use ideapot_adapters::render::SharedRenderer;
use ideapot_application::ports::render::{
    ContentProvenance, ContentRenderPort, RenderError, RenderInput, RenderedOutput,
};

/// Mutant renderer that skips ammonia sanitization (D32 anti-vacuous).
///
/// Duplicates the pulldown-cmark pipeline but deliberately omits the
/// sanitization step. The divergence IS the contract-relevant behavior.
struct MutantUnsanitizedRenderer;

impl MutantUnsanitizedRenderer {
    fn new() -> Self {
        Self
    }
}

impl ContentRenderPort for MutantUnsanitizedRenderer {
    fn render(&self, input: RenderInput) -> Result<RenderedOutput, RenderError> {
        // Same as SharedRenderer EXCEPT: no ammonia sanitization.
        // Raw pulldown-cmark HTML passes through unfiltered.
        let options = pulldown_cmark::Options::ENABLE_TABLES
            | pulldown_cmark::Options::ENABLE_STRIKETHROUGH
            | pulldown_cmark::Options::ENABLE_TASKLISTS;

        let parser = pulldown_cmark::Parser::new_ext(&input.markdown, options);
        let mut html_output = String::new();
        pulldown_cmark::html::push_html(&mut html_output, parser);

        // NO SANITIZATION — this is the contract-relevant divergence.

        Ok(RenderedOutput {
            html: html_output,
            degraded_blocks: Vec::new(),
        })
    }
}

#[test]
fn sanitizer_bypass_two_pole_rejects_mutant() {
    let xss = "# Hello\n<script>alert('xss')</script>";
    let input = RenderInput {
        markdown: xss.to_string(),
        provenance: ContentProvenance::Human,
    };

    // GREEN pole: real sanitizer strips <script>
    let real = SharedRenderer::new();
    let output = real.render(input.clone()).unwrap();
    assert!(
        !output.html.contains("<script>"),
        "real sanitizer must strip <script>"
    );
    assert!(
        !output.html.contains("alert("),
        "real sanitizer must strip script body"
    );

    // RED pole: mutant passes <script> through
    let mutant = MutantUnsanitizedRenderer::new();
    let input2 = RenderInput {
        markdown: xss.to_string(),
        provenance: ContentProvenance::Human,
    };
    let output = mutant.render(input2).unwrap();
    assert!(
        output.html.contains("<script>"),
        "mutant must pass <script> — proves the suite is anti-vacuous"
    );
}

/// Additional two-pole: event handler attributes.
#[test]
fn sanitizer_bypass_two_pole_event_handlers() {
    let xss = "<img src=\"x.png\" onerror=\"alert(1)\">";
    let input = RenderInput {
        markdown: xss.to_string(),
        provenance: ContentProvenance::Human,
    };

    // GREEN: real sanitizer strips event handler
    let real = SharedRenderer::new();
    let output = real.render(input.clone()).unwrap();
    assert!(
        !output.html.contains("onerror"),
        "real sanitizer must strip event handlers"
    );

    // RED: mutant preserves event handler
    let mutant = MutantUnsanitizedRenderer::new();
    let input2 = RenderInput {
        markdown: xss.to_string(),
        provenance: ContentProvenance::Human,
    };
    let output = mutant.render(input2).unwrap();
    assert!(
        output.html.contains("onerror"),
        "mutant must pass event handlers — anti-vacuous"
    );
}
