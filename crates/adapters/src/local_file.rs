// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Local filesystem acquisition adapter (Story 1.8).
//!
//! Reads a BMAD markdown file from a local path, extracts optional YAML frontmatter,
//! computes the raw-content SHA-256 hash, and returns the markdown body for the
//! artifact import flow.
//!
//! Feature-gated behind `local_fs` (Pattern 5 — server-only, never in WASM).

use std::collections::BTreeMap;
use std::path::PathBuf;

use async_trait::async_trait;
use ideapot_application::ports::acquisition::{
    AcquiredContent, AcquisitionError, AcquisitionPort, AcquisitionRequest,
};
use ideapot_kernel::canonical::Hash;
use ideapot_kernel::sha2::{Digest, Sha256};
use yaml_rust2::{Yaml, YamlLoader};

/// Local filesystem acquisition adapter.
pub struct LocalFileAdapter;

impl LocalFileAdapter {
    /// Create a new adapter instance.
    pub fn new() -> Self {
        Self
    }
}

impl Default for LocalFileAdapter {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl AcquisitionPort for LocalFileAdapter {
    async fn acquire(
        &self,
        source: AcquisitionRequest,
    ) -> Result<AcquiredContent, AcquisitionError> {
        let path = PathBuf::from(&source.uri);
        let raw_bytes = tokio::fs::read(&path).await.map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                AcquisitionError::NotFound(source.uri.clone())
            } else {
                AcquisitionError::ReadError(format!("{e}"))
            }
        })?;

        let content_hash = sha256_bytes(&raw_bytes);
        let source_string = String::from_utf8(raw_bytes)
            .map_err(|e| AcquisitionError::InvalidFormat(format!("not valid UTF-8: {e}")))?;

        let (metadata, markdown_body) = parse_frontmatter(&source_string)?;

        Ok(AcquiredContent {
            raw_bytes: source_string.into_bytes(),
            content_hash,
            metadata,
            markdown_body,
        })
    }
}

fn sha256_bytes(bytes: &[u8]) -> Hash {
    let digest = Sha256::digest(bytes);
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    Hash::from_bytes(out)
}

/// Parse optional YAML frontmatter delimited by `---` and return the metadata map
/// plus the markdown body (everything after the closing `---`).
fn parse_frontmatter(source: &str) -> Result<(BTreeMap<String, String>, String), AcquisitionError> {
    let trimmed = source.trim_start();
    if !trimmed.starts_with("---") {
        return Ok((BTreeMap::new(), source.to_owned()));
    }

    let after_first = &trimmed[3..];
    // Skip the rest of the opening delimiter line (e.g. "---\n").
    let after_first = after_first.trim_start_matches(|c: char| c != '\n');
    let after_first = after_first.strip_prefix('\n').unwrap_or(after_first);
    // An empty frontmatter block closes on the very next line.
    if let Some(rest) = after_first.strip_prefix("---") {
        if rest.is_empty() || rest.starts_with('\n') {
            return Ok((BTreeMap::new(), rest.trim_start().to_owned()));
        }
    }
    // Find the closing delimiter on its own line.
    let Some(end_idx) = after_first.find("\n---") else {
        // Also check if the content ends with --- (no trailing newline).
        if after_first.ends_with("---")
            && (after_first.len() == 3 || after_first.as_bytes()[after_first.len() - 4] == b'\n')
        {
            let yaml_text = &after_first[..after_first.len() - 3];
            let body = String::new();
            let metadata = yaml_to_map(yaml_text)?;
            return Ok((metadata, body));
        }
        return Err(AcquisitionError::InvalidFormat(
            "frontmatter start delimiter without matching end delimiter".into(),
        ));
    };

    let yaml_text = &after_first[..end_idx];
    let body = after_first[end_idx + 4..].trim_start().to_owned();
    let metadata = yaml_to_map(yaml_text)?;
    Ok((metadata, body))
}

fn yaml_to_map(yaml_text: &str) -> Result<BTreeMap<String, String>, AcquisitionError> {
    let docs = YamlLoader::load_from_str(yaml_text)
        .map_err(|e| AcquisitionError::InvalidFormat(format!("yaml parse error: {e}")))?;

    let mut map = BTreeMap::new();
    let Some(first) = docs.first() else {
        return Ok(map);
    };

    let Yaml::Hash(hash) = first else {
        return Err(AcquisitionError::InvalidFormat(
            "frontmatter must be a YAML mapping".into(),
        ));
    };

    for (k, v) in hash {
        let key = yaml_string(k).ok_or_else(|| {
            AcquisitionError::InvalidFormat("frontmatter keys must be strings".into())
        })?;
        let value = yaml_string(v).unwrap_or_default();
        map.insert(key, value);
    }

    Ok(map)
}

fn yaml_string(value: &Yaml) -> Option<String> {
    match value {
        Yaml::String(s) => Some(s.clone()),
        Yaml::Integer(n) => Some(n.to_string()),
        Yaml::Real(s) => Some(s.clone()),
        Yaml::Boolean(b) => Some(b.to_string()),
        Yaml::Null => Some(String::new()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn frontmatter_with_metadata_and_body() {
        let source = "---\ntitle: My Doc\nstatus: draft\n---\n# Hello\n\nBody.";
        let (metadata, body) = parse_frontmatter(source).unwrap();
        assert_eq!(metadata.get("title"), Some(&"My Doc".to_owned()));
        assert_eq!(metadata.get("status"), Some(&"draft".to_owned()));
        assert_eq!(body, "# Hello\n\nBody.");
    }

    #[test]
    fn frontmatter_without_metadata() {
        let source = "---\n---\n# Hello";
        let (metadata, body) = parse_frontmatter(source).unwrap();
        assert!(metadata.is_empty());
        assert_eq!(body, "# Hello");
    }

    #[test]
    fn no_frontmatter() {
        let source = "# Hello\n\nBody.";
        let (metadata, body) = parse_frontmatter(source).unwrap();
        assert!(metadata.is_empty());
        assert_eq!(body, "# Hello\n\nBody.");
    }

    #[test]
    fn unicode_content_preserved() {
        // U+3000 IDEOGRAPHIC SPACE is not YAML whitespace, so it is preserved.
        let source = "---\ntitle: \u{3000}café\n---\n# \u{3000}café\n\n日本語.";
        let (metadata, body) = parse_frontmatter(source).unwrap();
        assert_eq!(metadata.get("title"), Some(&"\u{3000}café".to_owned()));
        assert_eq!(body, "# \u{3000}café\n\n日本語.");
    }

    #[test]
    fn missing_end_delimiter_is_error() {
        let source = "---\ntitle: X\n# Hello";
        assert!(parse_frontmatter(source).is_err());
    }
}
