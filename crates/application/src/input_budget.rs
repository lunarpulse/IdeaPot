// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Versioned input budget (OQ-5). Limits live in `config/input-budget.json`,
//! committed with the repository; the first values are fixture-based and the
//! pilot values are set before real material enters (DF-3).

use serde::Deserialize;
use std::sync::LazyLock;

const SOURCE: &str = include_str!("../../../config/input-budget.json");

/// Highest config version this build understands.
pub const SUPPORTED_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputBudget {
    pub version: u32,
    /// Where the values come from (`fixture` until the pilot values are set).
    pub basis: String,
    pub pdf: PdfBudget,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PdfBudget {
    pub max_bytes: u64,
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
        if budget.pdf.max_bytes == 0 {
            return Err("input budget: pdf.max_bytes must be positive".into());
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

    #[test]
    fn committed_budget_parses_with_fixture_values() {
        let budget = InputBudget::parse(SOURCE).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(budget.version, 1);
        assert_eq!(budget.basis, "fixture");
        assert_eq!(budget.pdf.max_bytes, 1_048_576);
        assert_eq!(input_budget(), &budget);
    }

    #[test]
    fn invalid_budgets_are_rejected() {
        for text in [
            r#"{"version":2,"basis":"fixture","pdf":{"max_bytes":1}}"#,
            r#"{"version":1,"basis":"","pdf":{"max_bytes":1}}"#,
            r#"{"version":1,"basis":"fixture","pdf":{"max_bytes":0}}"#,
            r#"{"version":1,"basis":"fixture","pdf":{}}"#,
            r#"{"version":1,"basis":"fixture","pdf":{"max_bytes":1,"extra":1}}"#,
            "not json",
        ] {
            assert!(InputBudget::parse(text).is_err(), "{text}");
        }
    }
}
