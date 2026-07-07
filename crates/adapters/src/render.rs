// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! SharedRenderer — server-side markdown + diagrams to sanitized output (D35).
//!
//! Feature-gated under `render`. SSR-only (Pattern 5 — never in the WASM build).
//! Implements `ContentRenderPort` using pulldown-cmark, ammonia, syntect, merman,
//! and latex2mathml.
//!
//! ## Trust model (post code-review 2026-07-01)
//!
//! Two ammonia configurations, both built once and reused:
//! - `user_sanitizer` — strict. Strips `style` everywhere, has NO generic `data-`
//!   prefix (so user content cannot forge `data-epistemic-tier`), and only allows
//!   the fixed `data-trusted-block` sentinel attribute.
//! - `trusted_sanitizer` — permissive. Allows `style` on `<span>`/`<pre>` (syntect
//!   highlighting) plus SVG/MathML structural tags, so trusted library output is
//!   defense-in-depth sanitized without being mangled.
//!
//! Trusted blocks (syntect/MathML/merman/placeholder) are each run through the
//! trusted sanitizer, then stitched in via **nonce-gated sentinels** — a per-render
//! random value makes the markers unforgeable, so user content cannot duplicate or
//! relocate a trusted block. Epistemic-badge class tokens are scrubbed from
//! sanitized user content so only `wrap_epistemic_badge` can ever emit them.

use std::collections::HashSet;
use std::hash::{BuildHasher, Hasher};

use ideapot_application::ports::render::{
    ContentProvenance, ContentRenderPort, DiagramError, RenderError, RenderInput, RenderedOutput,
};
use ideapot_kernel::EpistemicTier;

use ammonia::Builder as AmmoniaBuilder;
use pulldown_cmark::{CodeBlockKind, CowStr, Event, Options, Parser, Tag, TagEnd};
use syntect::highlighting::ThemeSet;
use syntect::html::highlighted_html_for_string;
use syntect::parsing::SyntaxSet;

/// Sentinel attribute carried by trusted-block markers. Allowlisted *specifically*
/// (NOT via a generic `data-` prefix) so user-authored `data-epistemic-tier` and
/// other `data-*` attributes are stripped by the user sanitizer. The marker VALUE
/// embeds a per-render random nonce, making it unguessable even though the name is
/// fixed — a user cannot forge a marker that matches a real sentinel.
const TRUSTED_BLOCK_ATTR: &str = "data-trusted-block";

/// The four canonical tier class suffixes — scrubbed from sanitized user content
/// so a Member cannot forge an epistemic badge (AC4 provenance contract).
const BADGE_TIER_CLASSES: &[&str] = &[
    "epistemic-tier--human-verified",
    "epistemic-tier--actively-approved",
    "epistemic-tier--lazy-passed",
    "epistemic-tier--machine-asserted",
];

/// Shared renderer implementing `ContentRenderPort`.
///
/// Holds immutable configuration — no mutable state, no interior mutability.
/// `SyntaxSet`, `ThemeSet`, the mermaid renderer, and both ammonia sanitizers are
/// expensive to construct; created once at construction and reused.
pub struct SharedRenderer {
    syntax_set: SyntaxSet,
    theme_name: String,
    theme_set: ThemeSet,
    /// `None` when the merman constructor panicked — diagrams degrade to code blocks.
    mermaid: Option<merman::render::HeadlessRenderer>,
    /// Strict sanitizer for user-authored markdown (no `style`, no `data-` prefix).
    user_sanitizer: AmmoniaBuilder<'static>,
    /// Permissive sanitizer for trusted library output (style on span/pre allowed).
    trusted_sanitizer: AmmoniaBuilder<'static>,
}

impl SharedRenderer {
    pub fn new() -> Self {
        // Disaster-flag #17: a panic in the merman constructor must not crash the
        // server. On panic, degrade to `None` — diagrams render as code blocks.
        let mermaid = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            merman::render::HeadlessRenderer::new()
        }))
        .ok();

        Self {
            syntax_set: SyntaxSet::load_defaults_newlines(),
            theme_name: "base16-ocean.dark".to_string(),
            theme_set: ThemeSet::load_defaults(),
            mermaid,
            user_sanitizer: Self::build_sanitizer(),
            trusted_sanitizer: Self::build_trusted_sanitizer(),
        }
    }

    /// Strict base sanitizer for user-authored markdown.
    ///
    /// Allows SVG + MathML structural tags/attrs (without `style`), strips
    /// dangerous tags/schemes, and allowlists the fixed `data-trusted-block`
    /// sentinel attribute instead of a generic `data-` prefix — so user content
    /// cannot inject `data-epistemic-tier` (badge forgery, AC4).
    fn build_sanitizer() -> AmmoniaBuilder<'static> {
        let mut builder = AmmoniaBuilder::new();

        // ── Tags ──────────────────────────────────────────────────────────

        // Safe SVG structural elements (mermaid output IS svg — user svg is also
        // allowed structurally, but without style/script/handlers).
        builder.add_tags(&[
            "svg",
            "path",
            "circle",
            "rect",
            "g",
            "text",
            "line",
            "polyline",
            "polygon",
            "defs",
            "use",
            "marker",
            "tspan",
            "ellipse",
            "title",
            "desc",
            "clipPath",
            "mask",
            "linearGradient",
            "radialGradient",
            "stop",
            "pattern",
        ]);

        // MathML elements (incl. `mstyle`).
        builder.add_tags(&[
            "math",
            "mi",
            "mo",
            "mn",
            "ms",
            "mtext",
            "mspace",
            "mrow",
            "mfrac",
            "msqrt",
            "mroot",
            "msub",
            "msup",
            "msubsup",
            "munder",
            "mover",
            "munderover",
            "mtable",
            "mtr",
            "mtd",
            "mfenced",
            "menclose",
            "mpadded",
            "mphantom",
            "mstyle",
            "semantics",
            "annotation",
        ]);

        // Remove dangerous elements (removes from the allowed set).
        builder.rm_tags(&[
            "script",
            "iframe",
            "object",
            "embed",
            "form",
            "meta",
            "base",
            "foreignObject",
        ]);

        // ── Clean-content tags (strip tag AND its text) ───────────────────
        builder.add_clean_content_tags(&["script", "style"]);

        // ── Generic attributes (allowed on ALL elements) ──────────────────
        // NO generic `data-` prefix — only the fixed sentinel attribute survives,
        // preventing `data-epistemic-tier` badge forgery from user content.
        builder.add_generic_attributes(&["class", "role", "aria-label", TRUSTED_BLOCK_ATTR]);

        // ── SVG element attributes (NO `style` — D4) ───────────────────────
        let svg_attrs: HashSet<&str> = [
            "viewBox",
            "d",
            "fill",
            "stroke",
            "transform",
            "id",
            "width",
            "height",
            "x",
            "y",
            "cx",
            "cy",
            "r",
            "rx",
            "ry",
            "x1",
            "y1",
            "x2",
            "y2",
            "points",
            "font-size",
            "text-anchor",
            "dominant-baseline",
            "stroke-width",
            "stroke-dasharray",
            "stroke-linecap",
            "stroke-linejoin",
            "fill-opacity",
            "stroke-opacity",
            "opacity",
            "font-family",
            "font-weight",
            "font-style",
            "text-decoration",
            "dx",
            "dy",
            "xmlns",
            "xmlns:xlink",
            "preserveAspectRatio",
            "marker-end",
            "marker-start",
            "marker-mid",
            "refX",
            "refY",
            "markerWidth",
            "markerHeight",
            "orient",
            "markerUnits",
            "clip-path",
            "gradientUnits",
            "offset",
            "stop-color",
            "stop-opacity",
            "patternUnits",
            "patternContentUnits",
        ]
        .into_iter()
        .collect();

        let svg_elements: &[&str] = &[
            "svg",
            "path",
            "circle",
            "rect",
            "g",
            "text",
            "line",
            "polyline",
            "polygon",
            "defs",
            "use",
            "marker",
            "tspan",
            "ellipse",
            "clipPath",
            "mask",
            "linearGradient",
            "radialGradient",
            "stop",
            "pattern",
        ];
        for elem in svg_elements {
            builder.add_tag_attributes(elem, svg_attrs.clone());
        }

        // ── MathML element attributes ─────────────────────────────────────
        let mathml_attrs: HashSet<&str> = [
            "xmlns",
            "display",
            "displaystyle",
            "mathvariant",
            "mathsize",
            "lspace",
            "rspace",
            "stretchy",
            "fence",
            "separator",
            "accent",
            "accentunder",
            "columnalign",
            "rowalign",
            "columnspacing",
            "rowspacing",
            "open",
            "close",
            "separators",
            "encoding",
        ]
        .into_iter()
        .collect();

        let mathml_elements: &[&str] = &[
            "math",
            "mi",
            "mo",
            "mn",
            "ms",
            "mtext",
            "mspace",
            "mrow",
            "mfrac",
            "msqrt",
            "mroot",
            "msub",
            "msup",
            "msubsup",
            "munder",
            "mover",
            "munderover",
            "mtable",
            "mtr",
            "mtd",
            "mfenced",
            "menclose",
            "mpadded",
            "mphantom",
            "mstyle",
            "semantics",
            "annotation",
        ];
        for elem in mathml_elements {
            builder.add_tag_attributes(elem, mathml_attrs.clone());
        }

        // ── URL schemes ───────────────────────────────────────────────────
        // Safe-only schemes (no javascript:, no data:).
        let schemes: HashSet<&str> = ["http", "https", "mailto"].into_iter().collect();
        builder.url_schemes(schemes);

        builder
    }

    /// Permissive sanitizer for trusted library output (syntect, latex2mathml,
    /// merman SVG, degradation placeholders). Extends the strict base with `style`
    /// on `<span>`/`<pre>` so syntect's inline highlighting survives a
    /// defense-in-depth sanitization pass without being mangled.
    fn build_trusted_sanitizer() -> AmmoniaBuilder<'static> {
        let mut builder = Self::build_sanitizer();
        let style_attr: HashSet<&str> = ["style"].into_iter().collect();
        builder.add_tag_attributes("span", style_attr.clone());
        builder.add_tag_attributes("pre", style_attr);
        builder
    }

    /// Render a mermaid diagram source to SVG, with panic protection. Returns
    /// `Err` (→ code-block placeholder) when the renderer is unavailable or panics.
    fn render_mermaid(&self, source: &str) -> Result<String, DiagramError> {
        let Some(mermaid) = self.mermaid.as_ref() else {
            return Err(DiagramError {
                language: "mermaid".to_string(),
                message: "diagram renderer unavailable".to_string(),
            });
        };
        let source_owned = source.to_string();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            mermaid.render_svg_sync(&source_owned)
        }));

        match result {
            Ok(Ok(Some(svg))) => Ok(svg),
            Ok(Ok(None)) => Err(DiagramError {
                language: "mermaid".to_string(),
                message: "unrecognized diagram type".to_string(),
            }),
            Ok(Err(e)) => Err(DiagramError {
                language: "mermaid".to_string(),
                message: e.to_string(),
            }),
            Err(_panic) => Err(DiagramError {
                language: "mermaid".to_string(),
                message: "diagram renderer panicked".to_string(),
            }),
        }
    }

    /// Render LaTeX math to MathML.
    fn render_math(
        latex: &str,
        display_style: latex2mathml::DisplayStyle,
    ) -> Result<String, DiagramError> {
        latex2mathml::latex_to_mathml(latex, display_style).map_err(|e| DiagramError {
            language: "math".to_string(),
            message: e.to_string(),
        })
    }

    /// Build a degradation placeholder for a failed diagram/math block.
    ///
    /// Uses only text-escaped values — safe to inject (it is also run through the
    /// trusted sanitizer by the caller).
    fn degradation_placeholder(error: &DiagramError, source: &str) -> String {
        let lang_class = format!("language-{}", error.language);
        format!(
            "<div class=\"render-error\" role=\"img\" \
             aria-label=\"{kind} rendering failed: {msg}\">\
             <span class=\"render-error__message\">{msg}</span>\
             <pre class=\"render-error__source\"><code class=\"{cls}\">{src}</code></pre>\
             </div>",
            kind = ammonia::clean_text(&error.language),
            msg = ammonia::clean_text(&error.message),
            cls = ammonia::clean_text(&lang_class),
            src = ammonia::clean_text(source),
        )
    }

    /// Syntax-highlight a code block, falling back to plain `<pre><code>`.
    fn highlight_code(&self, lang: &str, code: &str) -> String {
        let syntax = self
            .syntax_set
            .find_syntax_by_token(lang)
            .unwrap_or_else(|| self.syntax_set.find_syntax_plain_text());

        let theme = self
            .theme_set
            .themes
            .get(&self.theme_name)
            .unwrap_or_else(|| {
                self.theme_set
                    .themes
                    .values()
                    .next()
                    .expect("syntect ships at least one theme")
            });

        match highlighted_html_for_string(code, &self.syntax_set, syntax, theme) {
            Ok(html) => {
                // syntect produces `<pre style="...">..spans..</pre>\n`.
                // Wrap the inner content in <code> for semantic correctness.
                let trimmed = html.trim_end();
                if let Some(pre_end) = trimmed.find('>') {
                    let (pre_open, rest) = trimmed.split_at(pre_end + 1);
                    if let Some(inner) = rest.strip_suffix("</pre>") {
                        return format!(
                            "{pre_open}<code class=\"language-{lang}\">{inner}</code></pre>",
                            lang = ammonia::clean_text(lang),
                        );
                    }
                }
                html
            }
            Err(_) => {
                format!(
                    "<pre><code class=\"language-{}\">{}</code></pre>",
                    ammonia::clean_text(lang),
                    ammonia::clean_text(code),
                )
            }
        }
    }

    /// Process inline math (`$...$` and `$$...$$`) in a text fragment.
    ///
    /// Disambiguation heuristics (code-review D6): inline `$…$` is treated as math
    /// only when the char after the opening `$` and the char before the closing `$`
    /// are both non-space and the content is non-empty. A backslash-escaped `\$` is
    /// a literal dollar. This prevents currency like `$5 and $6` from being misread.
    fn process_inline_math(text: &str) -> (String, Vec<DiagramError>) {
        let mut result = String::new();
        let mut errors = Vec::new();
        let chars: Vec<(usize, char)> = text.char_indices().collect();
        let n = chars.len();
        let mut i = 0;

        while i < n {
            let (_, ch) = chars[i];

            // Escaped dollar: `\$` -> literal `$`.
            if ch == '\\' && i + 1 < n && chars[i + 1].1 == '$' {
                result.push('$');
                i += 2;
                continue;
            }

            if ch == '$' {
                // Display math `$$…$$`
                if i + 1 < n && chars[i + 1].1 == '$' {
                    let content_start = i + 2;
                    let mut close = None;
                    let mut j = content_start;
                    while j + 1 < n {
                        if chars[j].1 == '$' && chars[j + 1].1 == '$' {
                            let before_ok = j > content_start && chars[j - 1].1 != ' ';
                            if before_ok {
                                close = Some(j);
                            }
                            break;
                        }
                        j += 1;
                    }
                    if let Some(end) = close {
                        let start_byte = chars[content_start].0;
                        let end_byte = chars[end].0;
                        let latex = &text[start_byte..end_byte];
                        if chars[content_start].1 != ' ' && !latex.trim().is_empty() {
                            match Self::render_math(latex, latex2mathml::DisplayStyle::Block) {
                                Ok(mathml) => result.push_str(&mathml),
                                Err(err) => {
                                    result.push_str(&Self::degradation_placeholder(&err, latex));
                                    errors.push(err);
                                }
                            }
                            i = end + 2;
                            continue;
                        }
                        // Looked like display math but failed a heuristic: emit `$$` literally.
                        result.push_str("$$");
                        i += 2;
                        continue;
                    }
                    // No closing `$$`: emit `$$` literally and keep scanning.
                    result.push_str("$$");
                    i += 2;
                    continue;
                }

                // Inline math `$…$`
                let content_start = i + 1;
                let mut close = None;
                let mut j = content_start;
                while j < n {
                    if chars[j].1 == '$' {
                        let before_ok = j > content_start && chars[j - 1].1 != ' ';
                        if before_ok {
                            close = Some(j);
                        }
                        break;
                    }
                    j += 1;
                }
                if let Some(end_idx) = close {
                    let start_byte = chars[content_start].0;
                    let end_byte = chars[end_idx].0;
                    let latex = &text[start_byte..end_byte];
                    if chars[content_start].1 != ' ' && !latex.trim().is_empty() {
                        match Self::render_math(latex, latex2mathml::DisplayStyle::Inline) {
                            Ok(mathml) => result.push_str(&mathml),
                            Err(err) => {
                                result.push_str(&Self::degradation_placeholder(&err, latex));
                                errors.push(err);
                            }
                        }
                        i = end_idx + 1;
                        continue;
                    }
                    // Failed a heuristic: emit `$` literally.
                    result.push('$');
                    i += 1;
                    continue;
                }
                // No closing `$`: emit this `$` literally and keep scanning.
                result.push('$');
                i += 1;
                continue;
            }

            result.push(ch);
            i += 1;
        }

        (result, errors)
    }

    /// Core rendering pipeline: markdown → HTML with diagram/math/highlight processing.
    ///
    /// Trusted blocks are produced from library output, individually sanitized with
    /// the trusted sanitizer, and collected behind **nonce-gated sentinels**. The
    /// main markdown HTML is sanitized with the strict user sanitizer (and scrubbed
    /// of badge tokens), then sentinels are replaced with the trusted blocks.
    fn render_pipeline(&self, markdown: &str) -> (String, Vec<DiagramError>) {
        let mut degraded_blocks = Vec::new();
        let mut trusted_blocks: Vec<String> = Vec::new();
        let mut html_output = String::new();

        // Per-render random nonce: makes sentinels unforgeable. The nonce is an
        // intermediate marker only — it never appears in the final HTML — so this
        // non-determinism does not affect rendered output.
        let nonce = fresh_nonce();

        let options =
            Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
        let parser = Parser::new_ext(markdown, options);

        let mut in_code_block = false;
        let mut code_lang = String::new();
        let mut code_content = String::new();
        let mut processed_events: Vec<Event<'_>> = Vec::new();

        for event in parser {
            match &event {
                Event::Start(Tag::CodeBlock(kind)) => {
                    in_code_block = true;
                    code_content.clear();
                    code_lang = match kind {
                        CodeBlockKind::Fenced(lang) => lang.to_string(),
                        CodeBlockKind::Indented => String::new(),
                    };
                    continue;
                }
                Event::End(TagEnd::CodeBlock) => {
                    in_code_block = false;
                    let lang = code_lang.trim().to_lowercase();
                    let code = std::mem::take(&mut code_content);

                    let trusted_html = if lang == "mermaid" {
                        match self.render_mermaid(&code) {
                            Ok(svg) => self.trusted_sanitizer.clean(&svg).to_string(),
                            Err(err) => {
                                let placeholder = Self::degradation_placeholder(&err, &code);
                                degraded_blocks.push(err);
                                self.trusted_sanitizer.clean(&placeholder).to_string()
                            }
                        }
                    } else if lang == "math" || lang == "katex" {
                        match Self::render_math(&code, latex2mathml::DisplayStyle::Block) {
                            Ok(mathml) => self.trusted_sanitizer.clean(&mathml).to_string(),
                            Err(err) => {
                                let placeholder = Self::degradation_placeholder(&err, &code);
                                degraded_blocks.push(err);
                                self.trusted_sanitizer.clean(&placeholder).to_string()
                            }
                        }
                    } else {
                        let highlighted =
                            self.highlight_code(if lang.is_empty() { "txt" } else { &lang }, &code);
                        self.trusted_sanitizer.clean(&highlighted).to_string()
                    };

                    let idx = trusted_blocks.len();
                    trusted_blocks.push(trusted_html);
                    processed_events.push(Event::Html(CowStr::from(div_sentinel(&nonce, idx))));
                    continue;
                }
                Event::Text(text) if in_code_block => {
                    code_content.push_str(text);
                    continue;
                }
                Event::Text(text) if !in_code_block && text.contains('$') => {
                    let (processed, math_errors) = Self::process_inline_math(text);
                    if !math_errors.is_empty() || processed != text.as_ref() {
                        degraded_blocks.extend(math_errors);
                        let sanitized = self.trusted_sanitizer.clean(&processed).to_string();
                        let idx = trusted_blocks.len();
                        trusted_blocks.push(sanitized);
                        // InlineHtml, not Html — this lives inside a paragraph.
                        processed_events
                            .push(Event::InlineHtml(CowStr::from(span_sentinel(&nonce, idx))));
                        continue;
                    }
                    // No math found, fall through to normal processing.
                }
                _ => {}
            }
            processed_events.push(event);
        }

        pulldown_cmark::html::push_html(&mut html_output, processed_events.into_iter());

        // Phase 2: strict-sanitize user markdown, then scrub forged badge tokens.
        let sanitized = self.user_sanitizer.clean(&html_output).to_string();
        let sanitized = scrub_user_badge_markup(&sanitized);

        // Phase 3: replace nonce-gated sentinels with trusted blocks. A user cannot
        // forge these — the nonce is random per render.
        let mut final_html = sanitized;
        for (idx, block) in trusted_blocks.iter().enumerate() {
            let div = div_sentinel(&nonce, idx);
            let span = span_sentinel(&nonce, idx);
            final_html = final_html.replace(&div, block).replace(&span, block);
        }

        (final_html, degraded_blocks)
    }

    /// Wrap sanitized HTML in the epistemic badge container.
    ///
    /// Happens AFTER sanitization + scrubbing — the wrapper is trusted output from
    /// our code. Uses only hardcoded HTML with values from `EpistemicTier::css_class()`
    /// (a fixed set of 4 `&'static str`). NEVER interpolates user input.
    fn wrap_epistemic_badge(html: &str, tier: EpistemicTier) -> String {
        let css_class = tier.css_class();
        format!(
            "<div class=\"epistemic-badge epistemic-tier--{css}\" \
             data-epistemic-tier=\"{css}\">\
             {html}\
             </div>",
            css = css_class,
            html = html,
        )
    }
}

impl Default for SharedRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl ContentRenderPort for SharedRenderer {
    fn render(&self, input: RenderInput) -> Result<RenderedOutput, RenderError> {
        // Render markdown → sanitized HTML with trusted-block injection.
        let (sanitized_html, degraded_blocks) = self.render_pipeline(&input.markdown);

        // Apply epistemic badge wrapping (after sanitization — trusted output).
        let final_html = match &input.provenance {
            ContentProvenance::Human => sanitized_html,
            ContentProvenance::AiDerived { tier } => {
                Self::wrap_epistemic_badge(&sanitized_html, *tier)
            }
        };

        Ok(RenderedOutput {
            html: final_html,
            degraded_blocks,
        })
    }
}

/// A per-render random hex nonce sourced from OS entropy (via `RandomState`).
/// Used only to gate trusted-block sentinels; never reaches final output.
fn fresh_nonce() -> String {
    let hasher = std::collections::hash_map::RandomState::new().build_hasher();
    format!("{:x}", hasher.finish())
}

/// Trusted-block sentinel markup. Both emission and replacement go through these
/// helpers so the shape can never drift.
fn div_sentinel(nonce: &str, idx: usize) -> String {
    format!(
        r#"<div {ATTR}="{nonce}-{idx}"></div>"#,
        ATTR = TRUSTED_BLOCK_ATTR
    )
}
fn span_sentinel(nonce: &str, idx: usize) -> String {
    format!(
        r#"<span {ATTR}="{nonce}-{idx}"></span>"#,
        ATTR = TRUSTED_BLOCK_ATTR
    )
}

/// Strip renderer-internal epistemic-badge class tokens from sanitized user
/// content. The `data-epistemic-tier` attribute is already removed by the user
/// sanitizer (no generic `data-` prefix); this removes the matching class tokens
/// so a Member cannot forge a trust tier via `class="epistemic-badge …"` (AC4).
fn scrub_user_badge_markup(html: &str) -> String {
    let mut out = html.to_string();
    for class in BADGE_TIER_CLASSES {
        out = out.replace(class, "");
    }
    out = out.replace("epistemic-badge", "");
    out
}
