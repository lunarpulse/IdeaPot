// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! ConnectorFetchPort — the one way the application reads an external online
//! source (epic 11). Distinct from `AcquisitionPort`, which only imports
//! local artifacts.
//!
//! The application has already normalized the address and checked it against
//! the connection's allowed origins; the adapter defends the network itself
//! (resolved addresses, redirects, formats, sizes, time). Every outcome is a
//! closed value: no error text, status, header or address crosses this port,
//! so none can reach a log, a span or a member.
//!
//! A connection's secret is operator-owned and travels only as a
//! [`ConnectorSecret`]: a value that cannot be displayed, serialized, cloned
//! or compared by `==`, whose `Debug` is redacted, and that is read from the
//! [`ConnectorCredentialPort`] once per fetch and dropped with the request.

use async_trait::async_trait;

use crate::connectors_config::{CheckedAddress, ConnectorsConfig, WebConnection};
use crate::input_budget::WebBudget;
use crate::{ConnectorIssue, OnlineFormat};

/// The longest secret file the operator may install, in bytes.
pub const MAX_SECRET_BYTES: usize = 8192;

/// Why a connection's secret file cannot be used. A closed vocabulary: no
/// path, no I/O error text and nothing of the file's content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CredentialProblem {
    NotFound,
    OutsideDirectory,
    NotRegularFile,
    PermissionsTooOpen,
    Empty,
    TooLarge,
    InvalidCharacters,
    Unreadable,
}

impl CredentialProblem {
    /// The operator-facing reason (`connectors check`); members only ever see
    /// `ConnectorIssue::CredentialsMissing`.
    pub fn describe(self) -> &'static str {
        match self {
            Self::NotFound => "file not found",
            Self::OutsideDirectory => "outside the secrets directory",
            Self::NotRegularFile => "not a regular file",
            Self::PermissionsTooOpen => "permissions too open (allow owner and group read only)",
            Self::Empty => "empty",
            Self::TooLarge => "larger than 8192 bytes",
            Self::InvalidCharacters => "contains characters other than visible ASCII",
            Self::Unreadable => "cannot be read",
        }
    }
}

/// An operator-owned connection secret. It has no `Display`, `Serialize`,
/// `Deserialize`, `Clone`, `PartialEq` or `Hash`: misuse does not compile.
/// `Debug` is redacted. The value is exposed in exactly one place, the
/// adapter's authorization-header assembly.
pub struct ConnectorSecret(Box<str>);

impl ConnectorSecret {
    /// The only constructor: 1 to [`MAX_SECRET_BYTES`] bytes of visible ASCII
    /// (0x21..=0x7E), so the value can neither inject a header nor hide in
    /// whitespace.
    pub fn new(value: String) -> Result<Self, CredentialProblem> {
        if value.is_empty() {
            return Err(CredentialProblem::Empty);
        }
        if value.len() > MAX_SECRET_BYTES {
            return Err(CredentialProblem::TooLarge);
        }
        if !value.bytes().all(|byte| (0x21..=0x7E).contains(&byte)) {
            return Err(CredentialProblem::InvalidCharacters);
        }
        Ok(Self(value.into_boxed_str()))
    }

    /// The value, for the authorization header only.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Whether two reads returned the same value (rotation detection).
    pub fn same_value(&self, other: &Self) -> bool {
        self.0 == other.0
    }

    /// Whether the secret's bytes occur verbatim in `haystack` (echo
    /// detection in a document body). The value itself does not leave this
    /// type.
    pub fn appears_in(&self, haystack: &[u8]) -> bool {
        contains(haystack, self.0.as_bytes())
    }

    /// Whether `field` (an `ETag`, an address, a redirect target) carries the
    /// secret in any of the forms [`secret_forms`] lists, also after one round
    /// of percent-decoding.
    pub fn appears_in_field(&self, field: &str) -> bool {
        let decoded = percent_decode(field);
        secret_forms(&self.0).iter().any(|form| {
            contains(field.as_bytes(), form.as_bytes()) || contains(&decoded, form.as_bytes())
        })
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

fn percent_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let pair = std::str::from_utf8(&bytes[index + 1..index + 3])
                .ok()
                .filter(|hex| hex.bytes().all(|digit| digit.is_ascii_hexdigit()))
                .and_then(|hex| u8::from_str_radix(hex, 16).ok());
            if let Some(byte) = pair {
                out.push(byte);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    out
}

fn base64(bytes: &[u8], url_safe: bool) -> String {
    let alphabet: &[u8; 64] = if url_safe {
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"
    } else {
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
    };
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let block = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for index in 0..=chunk.len() {
            out.push(char::from(
                alphabet[(block >> (18 - 6 * index) & 63) as usize],
            ));
        }
    }
    out
}

/// Every form a secret could take in a short structured field or a stored
/// text: plain, lower-case hex, percent-encoded (both cases) and base64 in
/// both alphabets at each of the three byte alignments, reduced to the
/// characters the secret alone determines. The one enumeration the echo guards
/// and the tests share; forms that come out empty are left out.
pub fn secret_forms(secret: &str) -> Vec<String> {
    let bytes = secret.as_bytes();
    let mut forms = vec![
        secret.to_owned(),
        bytes.iter().map(|byte| format!("{byte:02x}")).collect(),
        bytes.iter().map(|byte| format!("%{byte:02X}")).collect(),
        bytes.iter().map(|byte| format!("%{byte:02x}")).collect(),
    ];
    for url_safe in [false, true] {
        for offset in 0..3usize {
            let mut shifted = vec![b'.'; offset];
            shifted.extend_from_slice(bytes);
            let encoded = base64(&shifted, url_safe);
            forms.push(encoded[(offset * 8).div_ceil(6)..(shifted.len() * 8) / 6].to_owned());
        }
    }
    forms.retain(|form| !form.is_empty());
    forms
}

impl std::fmt::Debug for ConnectorSecret {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ConnectorSecret([redacted])")
    }
}

/// The name of a secret file inside the operator's secrets directory:
/// `^[a-z0-9][a-z0-9._-]{0,63}$`. Never a path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretFileName(String);

impl SecretFileName {
    pub fn new(name: &str) -> Option<Self> {
        let mut bytes = name.bytes();
        let first = bytes.next()?;
        let valid = (first.is_ascii_lowercase() || first.is_ascii_digit())
            && name.len() <= 64
            && bytes.all(|byte| {
                byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || matches!(byte, b'.' | b'_' | b'-')
            });
        valid.then(|| Self(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Reads an operator-installed secret. Every call reads the current file:
/// nothing is cached, so a replaced file reaches the next fetch.
#[async_trait]
pub trait ConnectorCredentialPort: Send + Sync {
    async fn read(&self, name: &SecretFileName) -> Result<ConnectorSecret, CredentialProblem>;
}

/// One document fetch inside the web budget. It may carry the connection's
/// secret; `Debug` only (a secret-bearing request cannot be serialized).
#[derive(Debug, Clone, Copy)]
pub struct WebFetchRequest<'a> {
    pub connection: &'a WebConnection,
    pub address: &'a CheckedAddress,
    pub budget: &'a WebBudget,
    /// Present only for a connection that authenticates; sent only to that
    /// connection's allowed origins.
    pub credential: Option<&'a ConnectorSecret>,
}

/// A fetched document, before normalization. The bytes are within
/// `budget.max_bytes`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchedBody {
    /// Where the document came from after redirects: query and fragment
    /// removed.
    pub final_address: String,
    pub format: OnlineFormat,
    pub bytes: Vec<u8>,
    /// The `ETag` response header as sent (validated by the application).
    pub etag: Option<String>,
}

impl FetchedBody {
    /// Whether the response carries any of `secrets` back: verbatim in the
    /// body (transformed body echoes are not detected), in any encoded form in
    /// the `ETag` or the final address. Such a document is not kept (a wrongly
    /// allowed endpoint that reflects its request headers).
    pub fn echoes(&self, secrets: &[&ConnectorSecret]) -> bool {
        secrets.iter().any(|secret| {
            secret.appears_in(&self.bytes)
                || secret.appears_in_field(&self.final_address)
                || self
                    .etag
                    .as_deref()
                    .is_some_and(|etag| secret.appears_in_field(etag))
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebFetchOutcome {
    Fetched(FetchedBody),
    /// The source did not give a document; this is the member-visible
    /// reason and may be recorded as an unconfirmed material.
    Failed(ConnectorIssue),
    /// The address, a redirect hop or a resolved network address is not
    /// allowed. Never recorded and never an unconfirmed material.
    Refused,
}

#[async_trait]
pub trait ConnectorFetchPort: Send + Sync {
    /// The operator's validated connections.
    fn config(&self) -> &ConnectorsConfig;

    /// Where the connections' secrets are read from.
    fn credentials(&self) -> &dyn ConnectorCredentialPort;

    /// Fetches one document. Never fails with an error value: every refusal
    /// and failure is an outcome.
    async fn fetch_web(&self, request: WebFetchRequest<'_>) -> WebFetchOutcome;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether `$type` implements `$trait`, decided at compile time by an
    /// inherent const that shadows the blanket trait const exactly when the
    /// bound holds.
    macro_rules! implements {
        ($type:ty, $($bound:tt)+) => {{
            // Unused unless the bound-gated inherent const is absent, which
            // is the answer this probe exists to give.
            #[allow(dead_code)]
            trait Absent {
                const IMPLEMENTED: bool = false;
            }
            impl<T: ?Sized> Absent for T {}
            struct Probe<T: ?Sized>(std::marker::PhantomData<T>);
            // Unused for a type that does not meet the bound.
            #[allow(dead_code)]
            impl<T: ?Sized + $($bound)+> Probe<T> {
                const IMPLEMENTED: bool = true;
            }
            <Probe<$type>>::IMPLEMENTED
        }};
    }

    #[test]
    fn debug_is_redacted_and_misuse_does_not_compile() {
        let secret = ConnectorSecret::new("ideapot-planted-abc".into()).unwrap();
        assert_eq!(format!("{secret:?}"), "ConnectorSecret([redacted])");
        assert_eq!(format!("{secret:#?}"), "ConnectorSecret([redacted])");
        // Positive control: the probe sees implementations that exist.
        assert!(implements!(String, std::fmt::Display));
        assert!(implements!(String, Clone));
        assert!(implements!(String, PartialEq));
        assert!(implements!(String, std::hash::Hash));
        assert!(implements!(String, serde::Serialize));
        assert!(implements!(String, serde::de::DeserializeOwned));
        assert!(implements!(ConnectorSecret, std::fmt::Debug));
        assert!(!implements!(ConnectorSecret, std::fmt::Display));
        assert!(!implements!(ConnectorSecret, Clone));
        assert!(!implements!(ConnectorSecret, PartialEq));
        assert!(!implements!(ConnectorSecret, std::hash::Hash));
        assert!(!implements!(ConnectorSecret, serde::Serialize));
        assert!(!implements!(ConnectorSecret, serde::de::DeserializeOwned));
        // A request that carries a secret has `Debug` but no serialization.
        assert!(implements!(WebFetchRequest<'static>, std::fmt::Debug));
        assert!(!implements!(WebFetchRequest<'static>, serde::Serialize));
    }

    #[test]
    fn the_constructor_enforces_size_and_visible_ascii() {
        let largest = "a".repeat(MAX_SECRET_BYTES);
        assert!(ConnectorSecret::new(largest.clone()).is_ok());
        assert_eq!(
            ConnectorSecret::new(format!("{largest}a")).unwrap_err(),
            CredentialProblem::TooLarge
        );
        assert_eq!(
            ConnectorSecret::new(String::new()).unwrap_err(),
            CredentialProblem::Empty
        );
        for bad in [
            "a b",
            "a\tb",
            "a\nb",
            "a\rb",
            "caf\u{e9}",
            "a\u{7f}",
            " ",
            "a\0",
        ] {
            assert_eq!(
                ConnectorSecret::new(bad.into()).unwrap_err(),
                CredentialProblem::InvalidCharacters,
                "{bad:?}"
            );
        }
        assert!(ConnectorSecret::new("!~".into()).is_ok());
    }

    #[test]
    fn comparison_and_echo_detection_do_not_expose_the_value() {
        let a = ConnectorSecret::new("tokA".into()).unwrap();
        let same = ConnectorSecret::new("tokA".into()).unwrap();
        let other = ConnectorSecret::new("tokB".into()).unwrap();
        assert!(a.same_value(&same));
        assert!(!a.same_value(&other));
        assert!(a.appears_in(b"xx tokA yy"));
        assert!(a.appears_in(b"tokA"));
        assert!(!a.appears_in(b"tok"));
        assert!(!a.appears_in(b"tokB tokC"));
        assert!(!a.appears_in(b""));
    }

    #[test]
    fn file_names_follow_the_closed_rule() {
        for good in ["a", "0", "fake-auth-docs-token", "a.b_c-d", &"a".repeat(64)] {
            assert_eq!(SecretFileName::new(good).unwrap().as_str(), good);
        }
        for bad in [
            "",
            ".a",
            "-a",
            "_a",
            "A",
            "a/b",
            "../x",
            "a\\b",
            "a b",
            "a\0",
            "é",
            &"a".repeat(65),
        ] {
            assert!(SecretFileName::new(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn every_problem_has_one_fixed_sentence_without_text_from_the_system() {
        let problems = [
            CredentialProblem::NotFound,
            CredentialProblem::OutsideDirectory,
            CredentialProblem::NotRegularFile,
            CredentialProblem::PermissionsTooOpen,
            CredentialProblem::Empty,
            CredentialProblem::TooLarge,
            CredentialProblem::InvalidCharacters,
            CredentialProblem::Unreadable,
        ];
        let sentences: std::collections::BTreeSet<_> =
            problems.iter().map(|problem| problem.describe()).collect();
        assert_eq!(sentences.len(), problems.len());
    }
}
