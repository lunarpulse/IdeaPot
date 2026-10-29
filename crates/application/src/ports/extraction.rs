// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! ExtractionPort — text extraction from untrusted binary originals (entry 5).
//!
//! The adapter parses PDF and DOCX bytes inside the input budget's page,
//! size, entry, character, time and concurrency limits. Every failure —
//! parser error, panic, timeout, exceeded limit, encryption, unclear text —
//! is an [`ExtractionOutcome::Unconfirmed`] value, never an error: a failed
//! extraction must not fail the registration that carries it.
//!
//! Extracted text is position-marked: one block per PDF page
//! (`[page N]`) or DOCX paragraph (`[paragraph N]`), each a header line
//! followed by the text, blocks separated by a blank line. Use
//! [`position_marked`] so every adapter renders the same format.

use async_trait::async_trait;

use crate::input_budget::InputBudget;
use crate::{ExtractionIssue, InputChannel};

/// The validated result the domain records for one original version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtractionOutcome {
    /// Clean extraction: position-marked text that becomes the version body.
    Extracted { text: String },
    /// The original stays 'Extraction unconfirmed'; its body stays empty.
    Unconfirmed { reason: ExtractionIssue },
}

/// Kind of position marker for one extracted block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PositionUnit {
    Page,
    Paragraph,
}

impl PositionUnit {
    fn label(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Paragraph => "paragraph",
        }
    }
}

/// Renders numbered blocks (1-based) as `[unit N]\n<text>` separated by a
/// blank line.
pub fn position_marked<'a>(
    unit: PositionUnit,
    blocks: impl IntoIterator<Item = &'a str>,
) -> String {
    let mut text = String::new();
    for (index, block) in blocks.into_iter().enumerate() {
        if index > 0 {
            text.push_str("\n\n");
        }
        text.push('[');
        text.push_str(unit.label());
        text.push(' ');
        text.push_str(&(index + 1).to_string());
        text.push_str("]\n");
        text.push_str(block.trim());
    }
    text
}

/// Extracts position-marked text from a PDF or DOCX original.
#[async_trait]
pub trait ExtractionPort: Send + Sync {
    /// Never fails: every failure is an `Unconfirmed` outcome with a reason.
    async fn extract(
        &self,
        channel: InputChannel,
        bytes: Vec<u8>,
        budget: &InputBudget,
    ) -> ExtractionOutcome;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_carry_one_based_position_headers_separated_by_a_blank_line() {
        assert_eq!(
            position_marked(PositionUnit::Page, [" first ", "second"]),
            "[page 1]\nfirst\n\n[page 2]\nsecond"
        );
        assert_eq!(
            position_marked(PositionUnit::Paragraph, ["only"]),
            "[paragraph 1]\nonly"
        );
    }
}
