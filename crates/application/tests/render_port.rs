// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
#![allow(clippy::unwrap_used)]

use std::collections::HashSet;

use ideapot_application::ports::render::{
    ContentProvenance, ContentRenderPort, DiagramError, RenderError, RenderInput, RenderedOutput,
};
use ideapot_application::testkit::render_stub::StubContentRenderPort;
use ideapot_application::EpistemicTier;

#[test]
fn stub_records_calls() {
    let stub = StubContentRenderPort::new();
    let first = RenderInput {
        markdown: "# First".to_string(),
        provenance: ContentProvenance::Human,
    };
    let second = RenderInput {
        markdown: "## Second".to_string(),
        provenance: ContentProvenance::AiDerived {
            tier: EpistemicTier::MachineAsserted,
        },
    };

    let _ = stub.render(first.clone());
    let _ = stub.render(second.clone());

    assert_eq!(stub.calls(), vec![first, second]);
}

#[test]
fn stub_returns_configurable_response() {
    let expected = RenderedOutput {
        html: "<p>configured</p>".to_string(),
        degraded_blocks: vec![DiagramError {
            language: "mermaid".to_string(),
            message: "syntax error".to_string(),
        }],
    };
    let stub = StubContentRenderPort::with_response(Ok(expected.clone()));
    let input = RenderInput {
        markdown: "ignored".to_string(),
        provenance: ContentProvenance::Human,
    };

    let output = stub.render(input).unwrap();

    assert_eq!(output, expected);
}

#[test]
fn epistemic_tier_values_distinct() {
    let tiers = [
        EpistemicTier::HumanVerified,
        EpistemicTier::ActivelyApproved,
        EpistemicTier::LazyPassed,
        EpistemicTier::MachineAsserted,
    ];

    let unique: HashSet<_> = tiers.iter().copied().collect();

    assert_eq!(
        unique.len(),
        4,
        "all four EpistemicTier variants must be distinct"
    );
    assert_eq!(tiers.len(), 4);
}

#[test]
fn epistemic_tier_css_class_canonical() {
    assert_eq!(EpistemicTier::HumanVerified.css_class(), "human-verified");
    assert_eq!(
        EpistemicTier::ActivelyApproved.css_class(),
        "actively-approved"
    );
    assert_eq!(EpistemicTier::LazyPassed.css_class(), "lazy-passed");
    assert_eq!(
        EpistemicTier::MachineAsserted.css_class(),
        "machine-asserted"
    );
}

#[test]
fn content_provenance_human_has_no_tier() {
    let provenance = ContentProvenance::Human;

    assert!(
        matches!(provenance, ContentProvenance::Human),
        "Human provenance must not carry an epistemic tier"
    );
    assert!(
        !matches!(provenance, ContentProvenance::AiDerived { .. }),
        "Human provenance must not be AiDerived"
    );
}

#[test]
fn content_provenance_ai_requires_tier() {
    let provenance = ContentProvenance::AiDerived {
        tier: EpistemicTier::ActivelyApproved,
    };

    assert!(
        matches!(provenance, ContentProvenance::AiDerived { tier } if tier == EpistemicTier::ActivelyApproved),
        "AiDerived provenance must always carry a tier"
    );
}

#[test]
fn render_error_display() {
    let err = RenderError::MissingEpistemicTier;
    let message = format!("{err}");

    assert_eq!(
        message,
        "AI-derived content must carry an epistemic tier for the badge contract"
    );
}
