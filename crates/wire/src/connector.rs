// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-05 online material (epic 11 connector tracer): the allowed sources of a
//! deployment, a no-write preview of one fetched document, and the register
//! command. The fixed sentences live here so the browser's pre-check and the
//! application refuse the same raw input with the same words. The only
//! identifiers are the request's `topic_id` and `command_id` and the
//! receipt's own `material_id`; no member id and no secret appears.
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

pub const ONLINE_ADDRESS_MAX_CHARS: usize = 2048;
pub const ONLINE_TITLE_MAX_CHARS: usize = 200;

pub const ONLINE_NOT_HUMAN: &str = "Only a person can register online material.";
pub const ONLINE_CHOOSE_SOURCE: &str = "Choose an online source.";
pub const ONLINE_ADDRESS_EMPTY: &str = "Enter the address of the document.";
pub const ONLINE_ADDRESS_CONTROL: &str = "Remove control characters from the address.";
pub const ONLINE_ADDRESS_TOO_LONG: &str = "The address is too long (2048 characters at most).";
pub const ONLINE_ADDRESS_NOT_ABSOLUTE: &str =
    "Enter a full address starting with https:// or http://.";
pub const ONLINE_ADDRESS_USERINFO: &str = "Remove the user name or password from the address.";
pub const ONLINE_ADDRESS_QUERY: &str = "Remove the query (the part after ?) from the address.";
pub const ONLINE_ADDRESS_NOT_ALLOWED: &str =
    "This address is not among the allowed online sources.";
pub const ONLINE_TITLE_EMPTY: &str = "Enter a material title.";
pub const ONLINE_TITLE_CONTROL: &str = "Remove control characters from the material title.";
pub const ONLINE_TITLE_TOO_LONG: &str = "The material title is too long (200 characters at most).";
pub const ONLINE_PREVIEW_FIRST: &str = "Preview the online material before registering.";
pub const ONLINE_CHANGED: &str = "The document changed since your preview. Preview it again.";
pub const ONLINE_NOW_FETCHABLE: &str =
    "The document can be fetched now. Preview it again before registering.";
pub const ONLINE_CANNOT_SHARE: &str = "Online material cannot be shared yet.";
pub const ONLINE_MATERIAL_UNAVAILABLE: &str =
    "The material is not available. Reload the workbench.";
pub const ONLINE_IMPORT_NOT_HUMAN: &str = "Only a person can import online material.";
pub const ONLINE_IMPORT_NOT_REGISTRANT: &str =
    "Only the member who registered this material can import it again.";
pub const ONLINE_IMPORT_NOT_UNCONFIRMED: &str =
    "This material's current version is not an unconfirmed import.";
/// Said only to the registrant who already sees the material.
pub const ONLINE_IMPORT_SCOPE_REVOKED: &str = "The connector scope for this material was revoked.";
/// The reason of the revision an import again records.
pub const ONLINE_IMPORT_AGAIN_REASON: &str = "Imported again after an unconfirmed import.";
/// What an unconfirmed version's detail shows in place of an empty copy.
pub const ONLINE_NO_STORED_COPY: &str = "No stored copy: the import is unconfirmed.";

/// The sentence for a failed import again.
pub fn online_still_unconfirmed(reason: &str) -> String {
    format!("Still unconfirmed: {reason}. Nothing was changed.")
}

/// The sentence for a successful import again.
pub fn online_imported(version: u64) -> String {
    format!("Imported as version {version}.")
}

/// The sentence for a registration whose second fetch failed.
pub fn online_refetch_failed(reason: &str) -> String {
    format!("The document could not be fetched again: {reason}. Preview it again.")
}

/// The refusal of a raw address the browser can judge without the
/// connection's origins: control characters (checked before any trimming),
/// empty and too long, in that order.
pub fn online_address_problem(raw: &str) -> Option<&'static str> {
    if crate::client_text_has_controls(raw, false) {
        return Some(ONLINE_ADDRESS_CONTROL);
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Some(ONLINE_ADDRESS_EMPTY);
    }
    (trimmed.chars().count() > ONLINE_ADDRESS_MAX_CHARS).then_some(ONLINE_ADDRESS_TOO_LONG)
}

/// The refusal of a raw material title (control characters before trimming,
/// then empty, then too long).
pub fn online_title_problem(raw: &str) -> Option<&'static str> {
    if crate::client_text_has_controls(raw, false) {
        return Some(ONLINE_TITLE_CONTROL);
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Some(ONLINE_TITLE_EMPTY);
    }
    (trimmed.chars().count() > ONLINE_TITLE_MAX_CHARS).then_some(ONLINE_TITLE_TOO_LONG)
}

/// One allowed online source of the deployment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnlineSourceWire {
    pub connection: String,
    pub label: String,
    /// `Public web` or `Connection-internal document`.
    pub boundary: String,
    /// What the topic allows on this connection: `{origin}{path_prefix}` of
    /// each active grant that the connection's origins also allow.
    pub allowed_prefixes: Vec<String>,
}

/// The connections a member may fetch from; an empty list when the
/// deployment configures none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnlineSourcesWire {
    pub sources: Vec<OnlineSourceWire>,
}

/// One connector scope a sharing administrator allowed for a topic, as a
/// member reads it. No grant id, administrator or digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorScopeWire {
    /// The connection's label, or its id when the deployment no longer
    /// configures it.
    pub source: String,
    /// `Public web` or `Connection-internal document`; `Not configured` for
    /// a connection the deployment no longer configures.
    pub boundary: String,
    /// `{origin}{path_prefix}`.
    pub allowed: String,
}

/// The active connector scopes of one topic, in grant order of the ledger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorScopesWire {
    pub scopes: Vec<ConnectorScopeWire>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OnlineMaterialPreviewRequestWire {
    pub topic_id: Uuid,
    pub connection: String,
    pub address: String,
}

/// What a preview found; nothing is stored. A failed fetch is
/// `Unconfirmed`, never an empty document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum OnlineMaterialPreviewWire {
    Fetched {
        address: String,
        /// Where the document finally came from (query removed), when a
        /// redirect led elsewhere.
        final_address: Option<String>,
        source: String,
        boundary: String,
        collected_at_micros: i64,
        /// `ETag` or `content digest`.
        version_kind: String,
        /// The ETag text; absent for a content-digest version.
        version: Option<String>,
        /// Lowercase SHA-256 hex of the stored text.
        sha256: String,
        /// `Markdown` or `Plain text`.
        format: String,
        size_bytes: u64,
        chars: u64,
        body: String,
    },
    Unconfirmed {
        address: String,
        source: String,
        boundary: String,
        collected_at_micros: i64,
        reason: String,
    },
}

/// What the member saw in the preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OnlineExpectationWire {
    /// Register only if the document still has this SHA-256 (lowercase hex).
    Fetched { sha256: String },
    /// Register as unconfirmed only if the fetch still fails.
    Unconfirmed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OnlineMaterialRegisterWire {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub connection: String,
    pub address: String,
    pub title: String,
    pub expectation: OnlineExpectationWire,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnlineMaterialReceiptWire {
    /// The registrant's own material.
    pub material_id: Uuid,
    pub cursor: String,
}

/// How S-05 shows the source of one online material to its registrant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnlineMaterialWire {
    /// The label the connection had at registration.
    pub source: String,
    pub boundary: String,
    pub collected_at_micros: i64,
    /// `ETag` or `content digest`; absent while unconfirmed.
    pub version_kind: Option<String>,
    /// Lowercase SHA-256 hex of the stored text; absent while unconfirmed.
    pub sha256: Option<String>,
    /// Why the fetch failed; present exactly while unconfirmed.
    pub issue: Option<String>,
    /// The registrant can import the current, unconfirmed version again.
    #[serde(default)]
    pub can_import_again: bool,
    /// The scope this material was fetched under is no longer granted for the
    /// topic: its recorded versions stay, but it cannot be imported again,
    /// refreshed or cited as new evidence.
    #[serde(default)]
    pub scope_revoked: bool,
}

/// Import an unconfirmed online material again from its recorded address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportOnlineMaterialAgainRequestWire {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub material_id: Uuid,
    /// The material version the member saw as current (at least 1).
    pub expected_version: u64,
}

/// How an import again ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportOnlineOutcomeWire {
    /// A new version was recorded.
    Imported,
    /// The fetch failed again; nothing was changed.
    Unconfirmed,
}

/// The answer of an import again. A failure is a normal answer that changed
/// nothing; it carries only a closed reason sentence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportOnlineMaterialAgainWire {
    pub outcome: ImportOnlineOutcomeWire,
    /// The new material version when imported.
    pub version: Option<u64>,
    /// The closed reason when the fetch failed again.
    pub reason: Option<String>,
    /// The committed position, when imported.
    pub cursor: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_browser_pre_checks_use_the_servers_sentences_in_its_order() {
        assert_eq!(online_address_problem(""), Some(ONLINE_ADDRESS_EMPTY));
        assert_eq!(online_address_problem("  \t"), Some(ONLINE_ADDRESS_CONTROL));
        assert_eq!(online_address_problem(" a\n"), Some(ONLINE_ADDRESS_CONTROL));
        assert_eq!(online_address_problem("   "), Some(ONLINE_ADDRESS_EMPTY));
        assert_eq!(
            online_address_problem(&"a".repeat(2049)),
            Some(ONLINE_ADDRESS_TOO_LONG)
        );
        assert_eq!(online_address_problem(&"a".repeat(2048)), None);
        assert_eq!(online_title_problem(""), Some(ONLINE_TITLE_EMPTY));
        assert_eq!(online_title_problem("a\u{7}"), Some(ONLINE_TITLE_CONTROL));
        assert_eq!(
            online_title_problem(&"t".repeat(201)),
            Some(ONLINE_TITLE_TOO_LONG)
        );
        assert_eq!(online_title_problem(&"t".repeat(200)), None);
        assert_eq!(
            online_refetch_failed("The source denied access"),
            "The document could not be fetched again: The source denied access. Preview it again."
        );
    }

    #[test]
    fn preview_and_register_requests_reject_unknown_fields_and_keep_their_shape() {
        let topic = Uuid::from_u128(1);
        let bad = format!(r#"{{"topic_id":"{topic}","connection":"c","address":"a","extra":1}}"#);
        assert!(serde_json::from_str::<OnlineMaterialPreviewRequestWire>(&bad).is_err());
        let register = OnlineMaterialRegisterWire {
            topic_id: topic,
            command_id: Uuid::from_u128(2),
            connection: "c".into(),
            address: "a".into(),
            title: "t".into(),
            expectation: OnlineExpectationWire::Fetched {
                sha256: "0".repeat(64),
            },
        };
        let text = serde_json::to_string(&register).unwrap();
        assert!(text.contains(r#""expectation":{"kind":"fetched","sha256""#));
        assert_eq!(
            serde_json::from_str::<OnlineMaterialRegisterWire>(&text).unwrap(),
            register
        );
        let unconfirmed = serde_json::to_string(&OnlineExpectationWire::Unconfirmed).unwrap();
        assert_eq!(unconfirmed, r#"{"kind":"unconfirmed"}"#);
    }

    #[test]
    fn the_import_again_request_rejects_unknown_fields_and_the_sentences_are_fixed() {
        let request = ImportOnlineMaterialAgainRequestWire {
            topic_id: Uuid::from_u128(1),
            command_id: Uuid::from_u128(2),
            material_id: Uuid::from_u128(3),
            expected_version: 1,
        };
        let text = serde_json::to_string(&request).unwrap();
        assert_eq!(
            serde_json::from_str::<ImportOnlineMaterialAgainRequestWire>(&text).unwrap(),
            request
        );
        let extra = text.replace('}', r#","extra":1}"#);
        assert!(serde_json::from_str::<ImportOnlineMaterialAgainRequestWire>(&extra).is_err());
        let answer = ImportOnlineMaterialAgainWire {
            outcome: ImportOnlineOutcomeWire::Unconfirmed,
            version: None,
            reason: Some("r".into()),
            cursor: None,
        };
        assert_eq!(
            serde_json::to_string(&answer).unwrap(),
            r#"{"outcome":"unconfirmed","version":null,"reason":"r","cursor":null}"#
        );
        assert_eq!(
            online_still_unconfirmed("The source denied access"),
            "Still unconfirmed: The source denied access. Nothing was changed."
        );
        assert_eq!(online_imported(2), "Imported as version 2.");
        assert_eq!(
            ONLINE_MATERIAL_UNAVAILABLE,
            "The material is not available. Reload the workbench."
        );
        assert_eq!(
            ONLINE_IMPORT_NOT_REGISTRANT,
            "Only the member who registered this material can import it again."
        );
        assert_eq!(
            ONLINE_IMPORT_NOT_UNCONFIRMED,
            "This material's current version is not an unconfirmed import."
        );
        assert_eq!(
            ONLINE_IMPORT_SCOPE_REVOKED,
            "The connector scope for this material was revoked."
        );
        assert_eq!(
            ONLINE_IMPORT_AGAIN_REASON,
            "Imported again after an unconfirmed import."
        );
        assert_eq!(
            ONLINE_NO_STORED_COPY,
            "No stored copy: the import is unconfirmed."
        );
    }
}
