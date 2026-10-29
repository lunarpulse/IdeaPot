// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Versioned input budget (OQ-5). Limits live in `config/input-budget.json`,
//! committed with the repository; the first values are fixture-based and the
//! pilot values are set before real material enters (DF-3).

use serde::Deserialize;
use std::sync::LazyLock;

const SOURCE: &str = include_str!("../../../config/input-budget.json");

/// Highest config version this build understands.
pub const SUPPORTED_VERSION: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputBudget {
    pub version: u32,
    /// Where the values come from (`fixture` until the pilot values are set).
    pub basis: String,
    pub pdf: PdfBudget,
    pub docx: DocxBudget,
    pub image: ImageBudget,
    pub extraction: ExtractionBudget,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PdfBudget {
    /// Upload size limit of one PDF original.
    pub max_bytes: u64,
    /// More pages leave the extraction unconfirmed.
    pub max_pages: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocxBudget {
    /// Upload size limit of one DOCX original.
    pub max_bytes: u64,
    /// Decompressed size limit of the archive entries read (zip-bomb guard).
    pub max_uncompressed_bytes: u64,
    /// More archive entries leave the extraction unconfirmed.
    pub max_entries: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageBudget {
    /// Upload size limit of one PNG, JPEG or WebP original.
    pub max_bytes: u64,
    /// Longest contributor interpretation, in Unicode scalar values.
    pub max_interpretation_chars: u32,
    /// Longest free-text position in the image, in Unicode scalar values.
    pub max_position_chars: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtractionBudget {
    /// Wall-clock limit of one extraction.
    pub timeout_ms: u64,
    /// More extracted characters leave the extraction unconfirmed.
    pub max_chars: u64,
    /// Extractions running at once; later ones wait.
    pub max_concurrent: u32,
}

impl InputBudget {
    /// Parses and validates a budget document.
    pub fn parse(text: &str) -> Result<Self, String> {
        let budget: Self =
            serde_json::from_str(text).map_err(|error| format!("input budget: {error}"))?;
        if budget.version != SUPPORTED_VERSION {
            return Err(format!(
                "input budget: unsupported version {} (expected {SUPPORTED_VERSION})",
                budget.version
            ));
        }
        if budget.basis.trim().is_empty() {
            return Err("input budget: basis is required".into());
        }
        for (name, value) in [
            ("pdf.max_bytes", budget.pdf.max_bytes),
            ("pdf.max_pages", u64::from(budget.pdf.max_pages)),
            ("docx.max_bytes", budget.docx.max_bytes),
            (
                "docx.max_uncompressed_bytes",
                budget.docx.max_uncompressed_bytes,
            ),
            ("docx.max_entries", u64::from(budget.docx.max_entries)),
            ("image.max_bytes", budget.image.max_bytes),
            (
                "image.max_interpretation_chars",
                u64::from(budget.image.max_interpretation_chars),
            ),
            (
                "image.max_position_chars",
                u64::from(budget.image.max_position_chars),
            ),
            ("extraction.timeout_ms", budget.extraction.timeout_ms),
            ("extraction.max_chars", budget.extraction.max_chars),
            (
                "extraction.max_concurrent",
                u64::from(budget.extraction.max_concurrent),
            ),
        ] {
            if value == 0 {
                return Err(format!("input budget: {name} must be positive"));
            }
        }
        Ok(budget)
    }
}

#[allow(clippy::expect_used)]
static BUDGET: LazyLock<InputBudget> =
    LazyLock::new(|| InputBudget::parse(SOURCE).expect("committed input budget is valid"));

/// The repository's committed input budget.
///
/// # Panics
/// When the committed config is invalid; the unit tests below keep that from shipping.
pub fn input_budget() -> &'static InputBudget {
    &BUDGET
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = r#"{"version":3,"basis":"fixture",
        "pdf":{"max_bytes":1,"max_pages":1},
        "docx":{"max_bytes":1,"max_uncompressed_bytes":1,"max_entries":1},
        "image":{"max_bytes":1,"max_interpretation_chars":1,"max_position_chars":1},
        "extraction":{"timeout_ms":1,"max_chars":1,"max_concurrent":1}}"#;

    #[test]
    fn committed_budget_parses_with_fixture_values() {
        let budget = InputBudget::parse(SOURCE).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(budget.version, 3);
        assert_eq!(budget.basis, "fixture");
        assert_eq!(
            budget.pdf,
            PdfBudget {
                max_bytes: 1_048_576,
                max_pages: 64
            }
        );
        assert_eq!(
            budget.docx,
            DocxBudget {
                max_bytes: 1_048_576,
                max_uncompressed_bytes: 8_388_608,
                max_entries: 256
            }
        );
        assert_eq!(
            budget.image,
            ImageBudget {
                max_bytes: 1_048_576,
                max_interpretation_chars: 4000,
                max_position_chars: 200
            }
        );
        assert_eq!(
            budget.extraction,
            ExtractionBudget {
                timeout_ms: 10_000,
                max_chars: 200_000,
                max_concurrent: 2
            }
        );
        assert_eq!(input_budget(), &budget);
    }

    #[test]
    fn a_minimal_valid_budget_parses() {
        assert!(InputBudget::parse(VALID).is_ok());
    }

    #[test]
    fn invalid_budgets_are_rejected() {
        let mut texts =
            vec![
            VALID.replace(r#""version":3"#, r#""version":2"#),
            VALID.replace(r#""basis":"fixture""#, r#""basis":"""#),
            VALID.replace(r#""max_pages":1}"#, r#""max_pages":1,"extra":1}"#),
            VALID.replace(r#""extraction":{"#, r#""extra":{},"extraction":{"#),
            // Version 3 requires the image section.
            VALID.replace(
                r#""image":{"max_bytes":1,"max_interpretation_chars":1,"max_position_chars":1},"#,
                "",
            ),
            VALID.replace(r#""max_position_chars":1}"#, r#""max_position_chars":1,"extra":1}"#),
            r#"{"version":1,"basis":"fixture","pdf":{"max_bytes":1}}"#.into(),
            "not json".into(),
        ];
        // Every limit must be positive (first `max_bytes` is the PDF one).
        texts.push(VALID.replacen(r#""max_bytes":1"#, r#""max_bytes":0"#, 1));
        texts.push(VALID.replace(r#""docx":{"max_bytes":1"#, r#""docx":{"max_bytes":0"#));
        texts.push(VALID.replace(r#""image":{"max_bytes":1"#, r#""image":{"max_bytes":0"#));
        for key in [
            "max_pages",
            "max_uncompressed_bytes",
            "max_entries",
            "timeout_ms",
            "max_chars",
            "max_concurrent",
            "max_interpretation_chars",
            "max_position_chars",
        ] {
            texts.push(VALID.replace(&format!("\"{key}\":1"), &format!("\"{key}\":0")));
        }
        for text in texts {
            assert!(InputBudget::parse(&text).is_err(), "{text}");
        }
    }
}
