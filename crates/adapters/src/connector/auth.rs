// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The authorization header of a credentialed connection (epic 11).
//!
//! [`bearer`] is the only place in the codebase that exposes a
//! [`ConnectorSecret`]'s value. The header is marked sensitive so `reqwest`
//! and `hyper` print it as `Sensitive` in any `Debug` output, and the
//! intermediate text is dropped before this function returns. It is provider
//! neutral: the web connection uses it now and the Git and chat connections
//! reuse it.

use ideapot_application::ConnectorSecret;
use reqwest::header::HeaderValue;

/// `Bearer <secret>` as a sensitive header value; `None` only if the value
/// is not a valid header (a [`ConnectorSecret`] is always visible ASCII, so
/// this does not happen).
pub fn bearer(secret: &ConnectorSecret) -> Option<HeaderValue> {
    let mut text = String::with_capacity("Bearer ".len() + secret.expose().len());
    text.push_str("Bearer ");
    text.push_str(secret.expose());
    let mut value = HeaderValue::from_str(&text).ok()?;
    value.set_sensitive(true);
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_is_sensitive_and_debug_hides_it() {
        let secret = ConnectorSecret::new("ideapot-planted-1".into()).unwrap();
        let value = bearer(&secret).unwrap();
        assert!(value.is_sensitive());
        assert_eq!(value.as_bytes(), b"Bearer ideapot-planted-1");
        assert_eq!(format!("{value:?}"), "Sensitive");
        // Positive control: an ordinary header shows its value.
        let plain = HeaderValue::from_static("visible");
        assert_eq!(format!("{plain:?}"), "\"visible\"");
        // The built request keeps the mark.
        let request = reqwest::Client::new()
            .get("http://a.test/")
            .header(reqwest::header::AUTHORIZATION, value)
            .build()
            .unwrap();
        assert!(request.headers()[reqwest::header::AUTHORIZATION].is_sensitive());
        assert!(!format!("{request:?}").contains("planted"));
    }

    /// `expose()` is the one way a value leaves a `ConnectorSecret`. Every
    /// `src` tree of the workspace is scanned (the part before its test
    /// module): the header assembly here and the scripted test double in the
    /// application's (ungated) testkit are the only call sites, so a new one
    /// anywhere fails this test.
    #[tokio::test]
    async fn the_secret_value_is_exposed_only_here() {
        const ALLOWED: [&str; 2] = [
            "crates/adapters/src/connector/auth.rs",
            "crates/application/src/testkit/connector_stub.rs",
        ];
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut pending = vec![root.join("crates"), root.join("xtask")];
        let mut scanned = 0;
        let mut found = Vec::new();
        while let Some(dir) = pending.pop() {
            let mut entries = tokio::fs::read_dir(&dir).await.unwrap();
            while let Some(entry) = entries.next_entry().await.unwrap() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if entry.file_type().await.unwrap().is_dir() {
                    if !matches!(name.as_str(), "target" | "node_modules" | ".git") {
                        pending.push(path);
                    }
                    continue;
                }
                let text = path.to_string_lossy().replace('\\', "/");
                if !text.ends_with(".rs") || !text.contains("/src/") {
                    continue;
                }
                let source = tokio::fs::read_to_string(&path).await.unwrap();
                let production = source
                    .split("#[cfg(test)]")
                    .next()
                    .and_then(|part| part.split("#[cfg(all(test").next())
                    .and_then(|part| part.split("mod tests {").next())
                    .unwrap();
                scanned += 1;
                if production.contains(".expose(") {
                    found.push(text);
                }
            }
        }
        assert!(scanned > 100, "the scan must see the workspace ({scanned})");
        assert_eq!(found.len(), ALLOWED.len(), "{found:?}");
        for allowed in ALLOWED {
            assert!(
                found.iter().any(|path| path.ends_with(allowed)),
                "{allowed}"
            );
        }
    }
}
