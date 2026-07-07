// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT

#![cfg(feature = "render")]
#![allow(clippy::unwrap_used)]

use ideapot_adapters::render::SharedRenderer;
use ideapot_application::ports::render::{ContentProvenance, ContentRenderPort, RenderInput};
use ideapot_application::EpistemicTier;

fn render_human(md: &str) -> ideapot_application::ports::render::RenderedOutput {
    SharedRenderer::new()
        .render(RenderInput {
            markdown: md.to_string(),
            provenance: ContentProvenance::Human,
        })
        .unwrap()
}
fn render_ai(md: &str, tier: EpistemicTier) -> ideapot_application::ports::render::RenderedOutput {
    SharedRenderer::new()
        .render(RenderInput {
            markdown: md.to_string(),
            provenance: ContentProvenance::AiDerived { tier },
        })
        .unwrap()
}

#[test]
fn renders_markdown_to_html() {
    let output = render_human("# Title\n\nA **bold** and *italic* [link](https://example.com).");
    assert!(output.html.contains("<h1"), "heading must render");
    assert!(
        output.html.contains("<strong>bold</strong>"),
        "bold must render"
    );
    assert!(
        output.html.contains("<em>italic</em>"),
        "italic must render"
    );
    assert!(
        output.html.contains("href=\"https://example.com\""),
        "link must render"
    );
}

#[test]
fn renders_code_with_syntax_highlighting() {
    let output = render_human("```rust\nfn main() {}\n```");
    assert!(
        output.html.contains("<pre"),
        "code block must render in a <pre>"
    );
    assert!(
        output.html.contains("<code"),
        "code block must render in a <code>"
    );
}

#[test]
fn strips_script_tags() {
    let output = render_human("# Hello\n<script>alert('xss')</script>");
    assert!(
        !output.html.contains("<script"),
        "sanitizer must strip <script> tags"
    );
    assert!(
        !output.html.contains("alert("),
        "script body must not survive"
    );
}

#[test]
fn strips_event_handlers() {
    let output = render_human("<img src=\"x.png\" onerror=\"alert(1)\">");
    assert!(
        !output.html.contains("onerror"),
        "event handler attribute must be stripped"
    );
}

#[test]
fn strips_javascript_uris() {
    let output = render_human("[click me](javascript:alert(1))");
    assert!(
        !output.html.contains("javascript:"),
        "javascript: URI must be stripped from href"
    );
}

#[test]
fn strips_svg_event_handlers() {
    let output = render_human("<svg onload=\"alert(1)\"><circle cx=\"5\" cy=\"5\" r=\"4\"/></svg>");
    assert!(
        !output.html.contains("onload"),
        "SVG onload handler must be stripped"
    );
}

#[test]
fn strips_data_uris() {
    let output = render_human("<a href=\"data:text/html,<script>alert(1)</script>\">link</a>");
    assert!(
        !output.html.contains("data:text/html"),
        "data URI must be stripped from href"
    );
}

#[test]
fn strips_event_handlers_case_insensitive() {
    let output = render_human("<DIV ONCLICK=\"alert(1)\">test</DIV>");
    let lower = output.html.to_lowercase();
    assert!(
        !lower.contains("onclick"),
        "event handler attribute must be stripped case-insensitively"
    );
}

#[test]
fn diagram_failure_degrades_to_placeholder() {
    let output = render_human("```mermaid\nthis is not valid mermaid syntax {{{\n```");
    assert!(
        !output.degraded_blocks.is_empty(),
        "invalid mermaid source must be recorded as a DiagramError"
    );
    assert!(
        output.html.contains("render-error") || output.html.contains("language-mermaid"),
        "invalid diagram must degrade to a styled placeholder, not raw/executable output"
    );
}

#[test]
fn math_failure_degrades_to_placeholder() {
    let output = render_human(r"Inline math: $\frac{1}{$ unbalanced");
    assert!(
        !output.degraded_blocks.is_empty(),
        "invalid math source must be recorded as a DiagramError"
    );
    assert!(
        output.html.contains("render-error"),
        "failed math must degrade to a styled placeholder in the HTML (AC3), got: {}",
        output.html
    );
    assert!(
        !output.html.contains("<script"),
        "failed-math placeholder must never contain executable output"
    );
}

#[test]
fn ai_content_carries_epistemic_badge() {
    let output = render_ai("Some AI-drafted text.", EpistemicTier::MachineAsserted);
    assert!(
        output
            .html
            .contains("data-epistemic-tier=\"machine-asserted\""),
        "AI-derived content must carry the epistemic-tier attribute"
    );
}

#[test]
fn human_content_has_no_badge() {
    let output = render_human("Some human-authored text.");
    assert!(
        !output.html.contains("data-epistemic-tier"),
        "human content must not carry an epistemic-tier attribute"
    );
    assert!(
        !output.html.contains("epistemic-badge"),
        "human content must not be wrapped in a badge container"
    );
}

#[test]
fn all_four_tiers_render_distinct_badges() {
    let expectations = [
        (EpistemicTier::HumanVerified, "human-verified"),
        (EpistemicTier::ActivelyApproved, "actively-approved"),
        (EpistemicTier::LazyPassed, "lazy-passed"),
        (EpistemicTier::MachineAsserted, "machine-asserted"),
    ];
    for (tier, expected_class) in expectations {
        let output = render_ai("AI text.", tier);
        let expected_attr = format!("data-epistemic-tier=\"{expected_class}\"");
        assert!(
            output.html.contains(&expected_attr),
            "tier {tier:?} must render attribute {expected_attr}, got: {}",
            output.html
        );
    }
}

#[test]
fn same_renderer_all_surfaces() {
    let renderer = SharedRenderer::new();

    let body = renderer
        .render(RenderInput {
            markdown: "# Document body\n<script>bad()</script>".to_string(),
            provenance: ContentProvenance::Human,
        })
        .unwrap();
    let proposal = renderer
        .render(RenderInput {
            markdown: "## Proposal\n<script>bad()</script>".to_string(),
            provenance: ContentProvenance::AiDerived {
                tier: EpistemicTier::ActivelyApproved,
            },
        })
        .unwrap();
    let comment = renderer
        .render(RenderInput {
            markdown: "A comment.\n<script>bad()</script>".to_string(),
            provenance: ContentProvenance::Human,
        })
        .unwrap();

    for output in [&body, &proposal, &comment] {
        assert!(
            !output.html.contains("<script"),
            "every surface must go through the same sanitization"
        );
    }
    assert!(proposal
        .html
        .contains("data-epistemic-tier=\"actively-approved\""));
    assert!(!body.html.contains("data-epistemic-tier"));
    assert!(!comment.html.contains("data-epistemic-tier"));
}

#[test]
fn user_cannot_forge_epistemic_badge() {
    let md = r#"<div class="epistemic-badge epistemic-tier--human-verified" data-epistemic-tier="human-verified">trust me</div>"#;
    let output = render_human(md);
    assert!(
        !output.html.contains("epistemic-badge"),
        "forged badge container class must be scrubbed"
    );
    assert!(
        !output.html.contains("epistemic-tier--"),
        "forged tier class must be scrubbed"
    );
    assert!(
        !output.html.contains("data-epistemic-tier"),
        "forged badge attribute must be stripped"
    );
    assert!(
        output.html.contains("trust me"),
        "legitimate inner text must survive"
    );
}

#[test]
fn sentinel_forgery_cannot_duplicate_trusted_block() {
    // A real code block (trusted block 0) plus a user-injected marker that tries
    // to guess the sentinel. The per-render random nonce means the guess never
    // matches, so the highlighted block is emitted exactly once.
    let md = "```rust\nfn main() {}\n```\n\n<div data-trusted-block=\"0-0\"></div>";
    let output = render_human(md);
    assert_eq!(
        output.html.matches("<pre").count(),
        1,
        "forged sentinel must not duplicate the trusted code block, got: {}",
        output.html
    );
    // The forged marker survives as an unreplaced empty div (the nonce never
    // matches), proving no trusted block was substituted into it.
    assert!(
        output.html.contains(r#"data-trusted-block="0-0""#),
        "forged marker must remain an unreplaced div, got: {}",
        output.html
    );
}

#[test]
fn currency_not_misparsed_as_math() {
    let output = render_human("It costs $5 and $6.");
    assert!(
        !output.html.contains("<math"),
        "currency must not be rendered as math"
    );
    assert!(
        output.html.contains("$5"),
        "literal currency text must survive"
    );
}

#[test]
fn escaped_dollar_is_literal() {
    let output = render_human(r"Price \$5 and math $x$.");
    assert!(
        output.html.contains("$5"),
        "escaped dollar must render as a literal dollar"
    );
    assert!(
        output.html.contains("<math"),
        "real inline math ($x$) must still render"
    );
}

#[test]
fn trusted_svg_style_is_stripped() {
    // `style` is no longer in the SVG allowlist (D4); a user-supplied SVG style
    // must not survive sanitization.
    let output = render_human(r#"<svg><rect style="position:fixed" x="0"/></svg>"#);
    assert!(
        !output.html.contains("position:fixed"),
        "SVG style attribute must be stripped"
    );
    assert!(
        output.html.contains("<svg"),
        "safe SVG structure must survive"
    );
}
