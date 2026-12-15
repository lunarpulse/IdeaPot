// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Versioned input budget (OQ-5). Limits live in `config/input-budget.json`,
//! committed with the repository; the first values are fixture-based and the
//! pilot values are set before real material enters (DF-3).

use serde::Deserialize;
use std::sync::{LazyLock, OnceLock};

const SOURCE: &str = include_str!("../../../config/input-budget.json");

/// Highest config version this build understands.
pub const SUPPORTED_VERSION: u32 = 5;

/// The most unchanged lines a difference view keeps around a change.
const MAX_DIFF_CONTEXT_LINES: u32 = 20;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputBudget {
    pub version: u32,
    /// Where the values come from (`fixture` until the pilot values are set).
    pub basis: String,
    pub pdf: PdfBudget,
    pub docx: DocxBudget,
    pub image: ImageBudget,
    pub offline: OfflineBudget,
    pub extraction: ExtractionBudget,
    pub connector: ConnectorBudget,
    pub web: WebBudget,
    pub git: GitBudget,
    pub conversation: ConversationBudget,
    pub version_diff: VersionDiffBudget,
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
pub struct OfflineBudget {
    /// Longest direct quote of an offline record, in Unicode scalar values.
    pub max_quote_chars: u32,
    /// Longest recorder interpretation or explanation, in Unicode scalar values.
    pub max_interpretation_chars: u32,
    /// Longest participation context (who was there in which role).
    pub max_context_chars: u32,
    /// Longest reason a record is missing.
    pub max_reason_chars: u32,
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

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WebBudget {
    /// Largest online document body accepted (`Content-Length` pre-check and
    /// accumulated chunk limit).
    pub max_bytes: u64,
    /// More characters in the normalized text make the fetch fail as too large.
    pub max_chars: u64,
    /// Wall-clock limit of one fetch, redirects and body included.
    pub timeout_ms: u64,
    /// More redirect hops make the response invalid.
    pub max_redirects: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GitBudget {
    /// Largest Git document accepted: a file whose reported size is larger
    /// is refused before it is decoded, and the response body is bounded by
    /// twice this plus a fixed allowance for the JSON envelope.
    pub max_bytes: u64,
    /// More characters in the normalized text make the fetch fail as too large.
    pub max_chars: u64,
    /// Wall-clock limit of one Git read: both requests and the body.
    pub timeout_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConversationBudget {
    /// More messages in one import make the fetch fail as too large; nothing
    /// is cut off.
    pub max_messages: u32,
    /// A time window longer than this many days is refused before any request.
    pub max_window_days: u32,
    /// More characters in the normalized transcript make the fetch fail as
    /// too large.
    pub max_chars: u64,
    /// Largest single provider response accepted.
    pub max_response_bytes: u64,
    /// Wall-clock limit of one import: every request and body together.
    pub timeout_ms: u64,
    /// More provider requests than this in one import make it fail as too
    /// large.
    pub max_requests: u32,
}

/// Limits of the line difference between two stored versions of an online
/// document. It is derived on request from stored text, never fetched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VersionDiffBudget {
    /// More lines in either version leave the comparison without rows.
    pub max_lines: u32,
    /// More added and removed lines than this leave the comparison without rows.
    pub max_changed_lines: u32,
    /// Unchanged lines kept around each change.
    pub context_lines: u32,
}

/// Limits every connector shares (online, Git, conversation): in-process
/// admission of the fetches that start from a member's request. The per-kind
/// sections (`web`, `git`, `conversation`) own sizes, characters,
/// times and redirects.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectorBudget {
    /// Fetches running at once in this server process; more are refused.
    pub max_concurrent: u32,
    /// Fetches running at once for one connection.
    pub max_concurrent_per_connection: u32,
    /// Fetches running at once for one member.
    pub max_concurrent_per_member: u32,
    /// Fetches one member may start inside `member_window_ms`.
    pub member_fetches_per_window: u32,
    /// Length of that window.
    pub member_window_ms: u64,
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
            (
                "offline.max_quote_chars",
                u64::from(budget.offline.max_quote_chars),
            ),
            (
                "offline.max_interpretation_chars",
                u64::from(budget.offline.max_interpretation_chars),
            ),
            (
                "offline.max_context_chars",
                u64::from(budget.offline.max_context_chars),
            ),
            (
                "offline.max_reason_chars",
                u64::from(budget.offline.max_reason_chars),
            ),
            ("extraction.timeout_ms", budget.extraction.timeout_ms),
            ("extraction.max_chars", budget.extraction.max_chars),
            (
                "extraction.max_concurrent",
                u64::from(budget.extraction.max_concurrent),
            ),
            ("web.max_bytes", budget.web.max_bytes),
            ("web.max_chars", budget.web.max_chars),
            ("web.timeout_ms", budget.web.timeout_ms),
            ("web.max_redirects", u64::from(budget.web.max_redirects)),
            ("git.max_bytes", budget.git.max_bytes),
            ("git.max_chars", budget.git.max_chars),
            ("git.timeout_ms", budget.git.timeout_ms),
            (
                "conversation.max_messages",
                u64::from(budget.conversation.max_messages),
            ),
            (
                "conversation.max_window_days",
                u64::from(budget.conversation.max_window_days),
            ),
            ("conversation.max_chars", budget.conversation.max_chars),
            (
                "conversation.max_response_bytes",
                budget.conversation.max_response_bytes,
            ),
            ("conversation.timeout_ms", budget.conversation.timeout_ms),
            (
                "conversation.max_requests",
                u64::from(budget.conversation.max_requests),
            ),
            (
                "version_diff.max_lines",
                u64::from(budget.version_diff.max_lines),
            ),
            (
                "version_diff.max_changed_lines",
                u64::from(budget.version_diff.max_changed_lines),
            ),
            (
                "version_diff.context_lines",
                u64::from(budget.version_diff.context_lines),
            ),
            (
                "connector.max_concurrent",
                u64::from(budget.connector.max_concurrent),
            ),
            (
                "connector.max_concurrent_per_connection",
                u64::from(budget.connector.max_concurrent_per_connection),
            ),
            (
                "connector.max_concurrent_per_member",
                u64::from(budget.connector.max_concurrent_per_member),
            ),
            (
                "connector.member_fetches_per_window",
                u64::from(budget.connector.member_fetches_per_window),
            ),
            (
                "connector.member_window_ms",
                budget.connector.member_window_ms,
            ),
        ] {
            if value == 0 {
                return Err(format!("input budget: {name} must be positive"));
            }
        }
        if budget.connector.max_concurrent_per_connection > budget.connector.max_concurrent {
            return Err("input budget: connector.max_concurrent_per_connection must not exceed connector.max_concurrent".into());
        }
        if budget.connector.max_concurrent_per_member > budget.connector.max_concurrent {
            return Err("input budget: connector.max_concurrent_per_member must not exceed connector.max_concurrent".into());
        }
        if budget.version_diff.context_lines > MAX_DIFF_CONTEXT_LINES {
            return Err(format!(
                "input budget: version_diff.context_lines must not exceed {MAX_DIFF_CONTEXT_LINES}"
            ));
        }
        Ok(budget)
    }
}

#[allow(clippy::expect_used)]
static EMBEDDED: LazyLock<InputBudget> =
    LazyLock::new(|| InputBudget::parse(SOURCE).expect("committed input budget is valid"));

/// A replacement budget installed at start-up by a composition root.
static INSTALLED: OnceLock<InputBudget> = OnceLock::new();

/// Installs `text` (a replacement budget file's contents, read by the caller)
/// as the process-wide budget, after the same validation as the embedded file.
/// Installing the same budget again is accepted; a different one is refused.
/// Call it before the first [`input_budget`] use.
pub fn install_input_budget(text: &str) -> Result<&'static InputBudget, String> {
    let budget = InputBudget::parse(text)?;
    let installed = INSTALLED.get_or_init(|| budget.clone());
    if *installed != budget {
        return Err("input budget: a different budget is already installed".into());
    }
    Ok(installed)
}

/// The process-wide input budget: the installed replacement when there is
/// one, otherwise the repository's committed config.
///
/// # Panics
/// When the committed config is invalid; the unit tests below keep that from shipping.
pub fn input_budget() -> &'static InputBudget {
    INSTALLED.get().unwrap_or(&EMBEDDED)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = r#"{"version":5,"basis":"fixture",
        "pdf":{"max_bytes":1,"max_pages":1},
        "docx":{"max_bytes":1,"max_uncompressed_bytes":1,"max_entries":1},
        "image":{"max_bytes":1,"max_interpretation_chars":1,"max_position_chars":1},
        "offline":{"max_quote_chars":1,"max_interpretation_chars":1,"max_context_chars":1,"max_reason_chars":1},
        "extraction":{"timeout_ms":1,"max_chars":1,"max_concurrent":1},
        "connector":{"max_concurrent":1,"max_concurrent_per_connection":1,"max_concurrent_per_member":1,"member_fetches_per_window":1,"member_window_ms":1},
        "web":{"max_bytes":1,"max_chars":1,"timeout_ms":1,"max_redirects":1},
        "git":{"max_bytes":1,"max_chars":1,"timeout_ms":1},
        "conversation":{"max_messages":1,"max_window_days":1,"max_chars":1,"max_response_bytes":1,"timeout_ms":1,"max_requests":1},
        "version_diff":{"max_lines":1,"max_changed_lines":1,"context_lines":1}}"#;

    #[test]
    fn committed_budget_parses_with_fixture_values() {
        let budget = InputBudget::parse(SOURCE).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(budget.version, 5);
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
            budget.offline,
            OfflineBudget {
                max_quote_chars: 20_000,
                max_interpretation_chars: 4000,
                max_context_chars: 1000,
                max_reason_chars: 1000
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
        assert_eq!(
            budget.web,
            WebBudget {
                max_bytes: 1_048_576,
                max_chars: 200_000,
                timeout_ms: 3000,
                max_redirects: 3
            }
        );
        assert_eq!(
            budget.git,
            GitBudget {
                max_bytes: 1_048_576,
                max_chars: 200_000,
                timeout_ms: 5000
            }
        );
        assert_eq!(
            budget.conversation,
            ConversationBudget {
                max_messages: 200,
                max_window_days: 7,
                max_chars: 200_000,
                max_response_bytes: 1_048_576,
                timeout_ms: 5000,
                max_requests: 24
            }
        );
        assert_eq!(
            budget.version_diff,
            VersionDiffBudget {
                max_lines: 5000,
                max_changed_lines: 1000,
                context_lines: 3
            }
        );
        assert_eq!(
            budget.connector,
            ConnectorBudget {
                max_concurrent: 4,
                max_concurrent_per_connection: 2,
                max_concurrent_per_member: 1,
                member_fetches_per_window: 60,
                member_window_ms: 60_000
            }
        );
        assert_eq!(input_budget(), &budget);
    }

    #[test]
    fn a_minimal_valid_budget_parses() {
        assert!(InputBudget::parse(VALID).is_ok());
    }

    #[test]
    fn the_difference_context_stops_at_twenty_lines() {
        let with = |context: u32| {
            VALID.replace(
                r#""context_lines":1"#,
                &format!(r#""context_lines":{context}"#),
            )
        };
        assert!(InputBudget::parse(&with(20)).is_ok());
        assert_eq!(
            InputBudget::parse(&with(21)),
            Err("input budget: version_diff.context_lines must not exceed 20".into())
        );
    }

    #[test]
    fn invalid_budgets_are_rejected() {
        let texts =
            vec![
            VALID.replace(r#""version":5"#, r#""version":4"#),
            VALID.replace(r#""basis":"fixture""#, r#""basis":"""#),
            VALID.replace(r#""max_pages":1}"#, r#""max_pages":1,"extra":1}"#),
            VALID.replace(r#""extraction":{"#, r#""extra":{},"extraction":{"#),
            // Version 3 requires the image section.
            VALID.replace(
                r#""image":{"max_bytes":1,"max_interpretation_chars":1,"max_position_chars":1},"#,
                "",
            ),
            VALID.replace(r#""max_position_chars":1}"#, r#""max_position_chars":1,"extra":1}"#),
            // Version 4 requires the offline section.
            VALID.replace(
                r#""offline":{"max_quote_chars":1,"max_interpretation_chars":1,"max_context_chars":1,"max_reason_chars":1},"#,
                "",
            ),
            VALID.replace(r#""max_reason_chars":1}"#, r#""max_reason_chars":1,"extra":1}"#),
            // Version 5 requires the connector section.
            VALID.replace(
                r#""connector":{"max_concurrent":1,"max_concurrent_per_connection":1,"max_concurrent_per_member":1,"member_fetches_per_window":1,"member_window_ms":1},"#,
                "",
            ),
            VALID.replace(r#""member_window_ms":1}"#, r#""member_window_ms":1,"extra":1}"#),
            VALID.replace(r#","member_window_ms":1}"#, "}"),
            // Version 5 requires the web section.
            VALID.replace(
                r#""web":{"max_bytes":1,"max_chars":1,"timeout_ms":1,"max_redirects":1}"#,
                r#""web":{"max_bytes":1,"max_chars":1,"timeout_ms":1}"#,
            ),
            VALID.replace(r#""max_redirects":1}"#, r#""max_redirects":1,"extra":1}"#),
            // Version 5 requires the git section.
            VALID.replace(
                ",\n        \"git\":{\"max_bytes\":1,\"max_chars\":1,\"timeout_ms\":1}",
                "",
            ),
            VALID.replace(
                r#""git":{"max_bytes":1,"max_chars":1,"timeout_ms":1}"#,
                r#""git":{"max_bytes":1,"max_chars":1}"#,
            ),
            VALID.replace(r#""git":{"max_bytes":1,"#, r#""git":{"extra":1,"max_bytes":1,"#),
            // Version 5 requires the conversation section.
            VALID.replace(
                ",\n        \"conversation\":{\"max_messages\":1,\"max_window_days\":1,\"max_chars\":1,\"max_response_bytes\":1,\"timeout_ms\":1,\"max_requests\":1}",
                "",
            ),
            VALID.replace(
                r#""conversation":{"max_messages":1,"max_window_days":1,"max_chars":1,"max_response_bytes":1,"timeout_ms":1,"max_requests":1}"#,
                r#""conversation":{"max_messages":1,"max_window_days":1,"max_chars":1,"max_response_bytes":1,"timeout_ms":1}"#,
            ),
            VALID.replace(
                r#""conversation":{"max_messages":1,"#,
                r#""conversation":{"extra":1,"max_messages":1,"#,
            ),
            // Version 5 requires the version_diff section.
            VALID.replace(
                ",\n        \"version_diff\":{\"max_lines\":1,\"max_changed_lines\":1,\"context_lines\":1}",
                "",
            ),
            VALID.replace(
                r#""version_diff":{"max_lines":1,"max_changed_lines":1,"context_lines":1}"#,
                r#""version_diff":{"max_lines":1,"max_changed_lines":1}"#,
            ),
            VALID.replace(
                r#""version_diff":{"max_lines":1,"#,
                r#""version_diff":{"extra":1,"max_lines":1,"#,
            ),
            r#"{"version":1,"basis":"fixture","pdf":{"max_bytes":1}}"#.into(),
            "not json".into(),
        ];
        for text in texts {
            assert!(InputBudget::parse(&text).is_err(), "{text}");
        }
        // Every limit must be positive; each case zeroes exactly one key, so
        // keys shared by two sections are checked apart.
        for (section, key) in [
            ("pdf", "max_bytes"),
            ("pdf", "max_pages"),
            ("docx", "max_bytes"),
            ("docx", "max_uncompressed_bytes"),
            ("docx", "max_entries"),
            ("image", "max_bytes"),
            ("image", "max_interpretation_chars"),
            ("image", "max_position_chars"),
            ("offline", "max_quote_chars"),
            ("offline", "max_interpretation_chars"),
            ("offline", "max_context_chars"),
            ("offline", "max_reason_chars"),
            ("extraction", "timeout_ms"),
            ("extraction", "max_chars"),
            ("extraction", "max_concurrent"),
            ("web", "max_bytes"),
            ("web", "max_chars"),
            ("web", "timeout_ms"),
            ("web", "max_redirects"),
            ("git", "max_bytes"),
            ("git", "max_chars"),
            ("git", "timeout_ms"),
            ("conversation", "max_messages"),
            ("conversation", "max_window_days"),
            ("conversation", "max_chars"),
            ("conversation", "max_response_bytes"),
            ("conversation", "timeout_ms"),
            ("conversation", "max_requests"),
            ("version_diff", "max_lines"),
            ("version_diff", "max_changed_lines"),
            ("version_diff", "context_lines"),
            ("connector", "max_concurrent"),
            ("connector", "max_concurrent_per_connection"),
            ("connector", "max_concurrent_per_member"),
            ("connector", "member_fetches_per_window"),
            ("connector", "member_window_ms"),
        ] {
            let section_at = VALID
                .find(&format!(r#""{section}":{{"#))
                .unwrap_or_else(|| panic!("section {section}"));
            let needle = format!(r#""{key}":1"#);
            let key_at = section_at
                + VALID[section_at..]
                    .find(&needle)
                    .unwrap_or_else(|| panic!("{section}.{key}"));
            let mut text = VALID.to_string();
            text.replace_range(key_at..key_at + needle.len(), &format!(r#""{key}":0"#));
            assert_eq!(
                InputBudget::parse(&text),
                Err(format!("input budget: {section}.{key} must be positive"))
            );
        }
    }
}

#[cfg(test)]
mod connector_tests {
    use super::*;

    fn with(connector: &str) -> String {
        format!(
            r#"{{"version":5,"basis":"fixture",
            "pdf":{{"max_bytes":1,"max_pages":1}},
            "docx":{{"max_bytes":1,"max_uncompressed_bytes":1,"max_entries":1}},
            "image":{{"max_bytes":1,"max_interpretation_chars":1,"max_position_chars":1}},
            "offline":{{"max_quote_chars":1,"max_interpretation_chars":1,"max_context_chars":1,"max_reason_chars":1}},
            "extraction":{{"timeout_ms":1,"max_chars":1,"max_concurrent":1}},
            "connector":{connector},
            "web":{{"max_bytes":1,"max_chars":1,"timeout_ms":1,"max_redirects":1}},
            "git":{{"max_bytes":1,"max_chars":1,"timeout_ms":1}},
            "conversation":{{"max_messages":1,"max_window_days":1,"max_chars":1,"max_response_bytes":1,"timeout_ms":1,"max_requests":1}},
            "version_diff":{{"max_lines":1,"max_changed_lines":1,"context_lines":1}}}}"#
        )
    }

    fn limits(total: u32, connection: u32, member: u32) -> String {
        format!(
            r#"{{"max_concurrent":{total},"max_concurrent_per_connection":{connection},"max_concurrent_per_member":{member},"member_fetches_per_window":1,"member_window_ms":1}}"#
        )
    }

    #[test]
    fn per_connection_and_per_member_limits_must_not_exceed_the_process_limit() {
        assert!(InputBudget::parse(&with(&limits(2, 2, 2))).is_ok());
        assert_eq!(
            InputBudget::parse(&with(&limits(2, 3, 1))),
            Err("input budget: connector.max_concurrent_per_connection must not exceed connector.max_concurrent".into())
        );
        assert_eq!(
            InputBudget::parse(&with(&limits(2, 1, 3))),
            Err("input budget: connector.max_concurrent_per_member must not exceed connector.max_concurrent".into())
        );
    }
}
