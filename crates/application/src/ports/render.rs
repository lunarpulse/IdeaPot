// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! ContentRenderPort — server-side markdown + diagrams to sanitized output (D35).
//!
//! Architecture D35: a single shared renderer behind a driven port.
//! Server-side only (Pattern 5 — never in the WASM build).
//!
//! Synchronous by design. Every library in the pipeline (pulldown-cmark,
//! ammonia, syntect, merman, latex2mathml) is CPU-bound and sync. No
//! `async_trait` boxing overhead.
//!
//! No `serde` on port types — Pattern-0 discipline.

use ideapot_kernel::EpistemicTier;

/// Content provenance — the render-time chokepoint for the epistemic badge.
///
/// AI-derived content MUST carry a tier; the renderer refuses to emit
/// AI content without one (`RenderError::MissingEpistemicTier`).
/// Human-authored content renders without a badge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContentProvenance {
    Human,
    AiDerived { tier: EpistemicTier },
}

/// Input to the shared renderer.
///
/// The same input shape serves all three surfaces: document body,
/// proposal/variant cards, and comment cards (UX-DR32).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderInput {
    /// Raw markdown source (untrusted).
    pub markdown: String,
    /// Provenance determines whether the epistemic badge is attached.
    pub provenance: ContentProvenance,
}

/// A diagram/math source that failed to parse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagramError {
    /// The diagram/math language (e.g., "mermaid", "katex").
    pub language: String,
    /// The error message from the parser.
    pub message: String,
}

/// Successfully rendered output.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderedOutput {
    /// Sanitized HTML. Script/event-handler free.
    pub html: String,
    /// Diagram/math sources that degraded to placeholders.
    pub degraded_blocks: Vec<DiagramError>,
}

/// Rendering errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderError {
    /// AI-derived content provided without an epistemic tier.
    /// The renderer REFUSES to emit AI content without a tier (AC4).
    MissingEpistemicTier,
    /// Internal rendering failure (e.g., sanitizer not available).
    InternalError(String),
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingEpistemicTier => write!(
                f,
                "AI-derived content must carry an epistemic tier for the badge contract"
            ),
            Self::InternalError(msg) => write!(f, "render error: {msg}"),
        }
    }
}

impl std::error::Error for RenderError {}

/// Port for rendering markdown + diagrams to sanitized HTML + static SVG.
///
/// Architecture D35: a single shared renderer behind a driven port.
/// Server-side only (Pattern 5 — never in the WASM build).
///
/// **Synchronous by design.** Every library in the pipeline (pulldown-cmark,
/// ammonia, syntect, merman, latex2mathml) is CPU-bound and sync. No
/// `async_trait` boxing overhead. If the caller is in an async context,
/// call via `spawn_blocking`. If a future adapter genuinely needs async
/// (subprocess, network), evolve the signature then — the migration cost
/// is low (add `async_trait`, update callers).
///
/// Conformance (D32): a sanitizer mutant that lets a `<script>` or
/// event handler through MUST fail the conformance suite (anti-vacuous;
/// gate `SanitizerBypassMutant`).
pub trait ContentRenderPort: Send + Sync {
    /// Render markdown to sanitized HTML with optional diagrams/math.
    ///
    /// Returns `Err(MissingEpistemicTier)` if `provenance` is
    /// `AiDerived` without a tier (structurally impossible with the
    /// current enum, but enforced for safety).
    fn render(&self, input: RenderInput) -> Result<RenderedOutput, RenderError>;
}
