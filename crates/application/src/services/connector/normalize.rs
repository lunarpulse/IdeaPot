// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! What a fetched online document becomes: normalized text, a version
//! marker and the recorded outcome. Pure; the adapter already bounded the
//! bytes by `web.max_bytes`.
use crate::input_budget::WebBudget;
use crate::ports::connector::FetchedBody;
use crate::{ConnectorIssue, ConnectorVersion, OnlineFormat};
use ideapot_kernel::blob::ContentDigest;

/// The longest ETag the application accepts as a version marker.
const ETAG_MAX_BYTES: usize = 256;

/// The text stored for a fetched web document (see [`normalize_text`]),
/// within `web.max_chars`.
pub(super) fn normalize_web_text(
    bytes: &[u8],
    budget: &WebBudget,
) -> Result<String, ConnectorIssue> {
    normalize_text(bytes, budget.max_chars)
}

/// The text stored for a fetched document: UTF-8, a leading BOM removed, line
/// endings `\n`, no control characters other than `\t` and `\n`, not blank
/// and within `max_chars`.
///
/// Invalid UTF-8 and a blank body are an invalid response; control characters
/// mean the document is not plain text; too many characters is too large.
pub(super) fn normalize_text(bytes: &[u8], max_chars: u64) -> Result<String, ConnectorIssue> {
    let text = std::str::from_utf8(bytes).map_err(|_| ConnectorIssue::InvalidResponse)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    if text
        .chars()
        .any(|c| (c.is_control() && c != '\t' && c != '\n') || is_hidden_format(c))
    {
        return Err(ConnectorIssue::UnsupportedFormat);
    }
    if text.trim().is_empty() {
        return Err(ConnectorIssue::InvalidResponse);
    }
    if text.chars().count() as u64 > max_chars {
        return Err(ConnectorIssue::TooLarge);
    }
    Ok(text)
}

/// The ETag as a version marker: printable ASCII, 1 to 256 bytes and not
/// blank; anything else is ignored and the content digest versions the text.
fn valid_etag(etag: &str) -> bool {
    !etag.trim().is_empty()
        && etag.len() <= ETAG_MAX_BYTES
        && etag.bytes().all(|b| (0x20..=0x7e).contains(&b))
}

/// A fetched, normalized document ready to preview or register.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Document {
    pub(super) final_address: String,
    pub(super) format: OnlineFormat,
    pub(super) text: String,
    pub(super) sha256: ContentDigest,
    pub(super) version: ConnectorVersion,
    /// The version marker text: the ETag, or `sha256:<hex>`.
    pub(super) revision: String,
    pub(super) size_bytes: u64,
    pub(super) chars: u64,
}

impl Document {
    /// The ETag text, only when it versions the document.
    pub(super) fn etag(&self) -> Option<&str> {
        (self.version == ConnectorVersion::ETag).then_some(self.revision.as_str())
    }
}

pub(super) fn document(body: FetchedBody, budget: &WebBudget) -> Result<Document, ConnectorIssue> {
    let text = normalize_web_text(&body.bytes, budget)?;
    let sha256 = ContentDigest::of(text.as_bytes());
    let (version, revision) = match body.etag.filter(|etag| valid_etag(etag)) {
        Some(etag) => (ConnectorVersion::ETag, etag),
        None => (ConnectorVersion::ContentDigest, format!("sha256:{sha256}")),
    };
    Ok(Document {
        final_address: body.final_address,
        format: body.format,
        chars: text.chars().count() as u64,
        size_bytes: body.bytes.len() as u64,
        text,
        sha256,
        version,
        revision,
    })
}

/// A format (`Cf`) character that hides or reorders text: bidirectional
/// controls, zero-width and invisible separators and operators, the byte
/// order mark inside the text and the tag characters (invisible ASCII
/// look-alikes). Zero-width joiners and non-joiners are kept: they shape
/// emoji sequences and Indic or Persian words, and cannot hide a word alone.
/// A document with any of them is not plain text (`UnsupportedFormat`).
fn is_hidden_format(c: char) -> bool {
    matches!(
        c,
        '\u{061c}'
            | '\u{200b}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}'
            | '\u{feff}'
            | '\u{e0000}'..='\u{e007f}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn budget(max_chars: u64) -> WebBudget {
        WebBudget {
            max_bytes: 1024,
            max_chars,
            timeout_ms: 1000,
            max_redirects: 3,
        }
    }

    fn fetched(bytes: &[u8], etag: Option<&str>) -> FetchedBody {
        FetchedBody {
            final_address: "http://a.test/x.md".into(),
            format: OnlineFormat::Markdown,
            bytes: bytes.to_vec(),
            etag: etag.map(str::to_owned),
        }
    }

    #[test]
    fn text_is_normalized_and_bounded() {
        let budget = budget(10);
        assert_eq!(
            normalize_web_text(b"\xef\xbb\xbfa\r\nb\rc\td\n", &budget).as_deref(),
            Ok("a\nb\nc\td\n")
        );
        assert_eq!(
            normalize_web_text("héllo".as_bytes(), &budget).as_deref(),
            Ok("héllo")
        );
        // Exactly the limit passes; one more character is too large.
        assert!(normalize_web_text("é".repeat(10).as_bytes(), &budget).is_ok());
        assert_eq!(
            normalize_web_text("é".repeat(11).as_bytes(), &budget),
            Err(ConnectorIssue::TooLarge)
        );
        for bad in [
            &b"\xff\xfe"[..],
            b"a\xc3",
            b"",
            b"\xef\xbb\xbf",
            b" \n\t\r\n ",
            b"\xef\xbb\xbf\n",
        ] {
            assert_eq!(
                normalize_web_text(bad, &budget),
                Err(ConnectorIssue::InvalidResponse),
                "{bad:?}"
            );
        }
        for control in [
            "a\u{0}b",
            "a\u{7}",
            "a\u{1b}[0m",
            "a\u{7f}",
            "a\u{85}",
            "a\u{b}",
            "a\u{c}",
            "\u{feff}a\u{feff}b\u{0}",
        ] {
            assert_eq!(
                normalize_web_text(control.as_bytes(), &budget),
                Err(ConnectorIssue::UnsupportedFormat),
                "{control:?}"
            );
        }
    }

    #[test]
    fn hidden_format_characters_are_not_plain_text_but_joiners_stay() {
        let budget = budget(100);
        // Bidirectional controls, zero-width and invisible separators, the
        // byte order mark inside the text and the tag characters used to
        // hide instructions all make the document not plain text.
        for hidden in [
            "a\u{200b}b",
            "a\u{200e}b",
            "a\u{200f}b",
            "a\u{202a}b",
            "a\u{202e}b",
            "a\u{2060}b",
            "a\u{2064}b",
            "a\u{2066}b",
            "a\u{2069}b",
            "a\u{061c}b",
            "a\u{feff}b",
            "a\u{e0001}b",
            "a\u{e0041}b",
            "a\u{e007f}b",
        ] {
            assert_eq!(
                normalize_web_text(hidden.as_bytes(), &budget),
                Err(ConnectorIssue::UnsupportedFormat),
                "{hidden:?}"
            );
        }
        // Joiners shape emoji and Indic or Persian text; a leading BOM is
        // still stripped before the check.
        for kept in ["👨\u{200d}👩", "می\u{200c}خواهم", "\u{feff}plain"] {
            assert!(
                normalize_web_text(kept.as_bytes(), &budget).is_ok(),
                "{kept:?}"
            );
        }
    }

    #[test]
    fn version_marker_is_a_valid_etag_or_the_content_digest() {
        let budget = budget(1000);
        let with_etag = document(fetched(b"# T\r\n", Some("\"tracer-v1\"")), &budget).unwrap();
        assert_eq!(with_etag.version, ConnectorVersion::ETag);
        assert_eq!(with_etag.revision, "\"tracer-v1\"");
        assert_eq!(with_etag.etag(), Some("\"tracer-v1\""));
        assert_eq!(with_etag.text, "# T\n");
        assert_eq!(with_etag.sha256, ContentDigest::of(b"# T\n"));
        assert_eq!((with_etag.size_bytes, with_etag.chars), (5, 4));
        let invalid_etags = [
            String::new(),
            "   ".into(),
            "a\u{7f}b".into(),
            "é".into(),
            "a\tb".into(),
            "x".repeat(257),
        ];
        for etag in invalid_etags {
            let doc = document(fetched(b"# T\n", Some(&etag)), &budget).unwrap();
            assert_eq!(doc.version, ConnectorVersion::ContentDigest, "{etag:?}");
            assert_eq!(
                doc.revision,
                format!("sha256:{}", ContentDigest::of(b"# T\n"))
            );
            assert_eq!(doc.etag(), None);
        }
        assert!(document(fetched(b"# T\n", Some(&"x".repeat(256))), &budget)
            .is_ok_and(|d| d.version == ConnectorVersion::ETag));
        let none = document(fetched(b"# T\n", None), &budget).unwrap();
        assert_eq!(none.version, ConnectorVersion::ContentDigest);
    }
}
