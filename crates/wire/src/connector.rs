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
    /// The registrant can refresh this confirmed, non-withdrawn, in-scope
    /// material from its source.
    #[serde(default)]
    pub can_refresh: bool,
    /// The latest observed source state that differs from the version in
    /// use. The registrant's own read only: never in another member's read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub newer: Option<NewerOnlineVersionWire>,
    /// The times the source answered again after an access loss, handles
    /// only; each is shown until the same member records a later loss.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub access_restored: Vec<crate::workbench::ChangeReasonWire>,
    /// Where a Git document lives and what was reviewed; present exactly for
    /// a Git material and never in another member's read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<GitMaterialWire>,
    /// The scope and counts of a conversation; present exactly for a
    /// conversation material and never in another member's read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<ConversationMaterialWire>,
}

pub const CONVERSATION_NOT_HUMAN: &str = "Only a person can register a conversation.";
pub const CONVERSATION_CHOOSE_SOURCE: &str = "Choose a conversation source.";
pub const CONVERSATION_CHOOSE_CHANNEL: &str = "Choose an allowed channel.";
pub const CONVERSATION_CHOOSE_UNIT: &str = "Choose what to import.";
pub const CONVERSATION_LINK_INVALID: &str = "Paste the link to the first message of the thread.";
pub const CONVERSATION_LINK_OTHER_CHANNEL: &str = "The link points to a different channel.";
pub const CONVERSATION_LINK_IS_REPLY: &str =
    "This link points to a reply. Link the first message of the thread.";
pub const CONVERSATION_WINDOW_FORMAT: &str =
    "Enter the start and end of the time window as YYYY-MM-DD HH:MM in UTC.";
pub const CONVERSATION_WINDOW_ORDER: &str = "The time window must end after it starts.";
pub const CONVERSATION_WINDOW_FUTURE: &str = "The time window cannot end in the future.";
pub const CONVERSATION_PREVIEW_FIRST: &str = "Preview the conversation before registering.";
pub const CONVERSATION_NOT_ALLOWED: &str = "This conversation is not among the allowed sources.";
pub const CONVERSATION_CHANGED: &str =
    "The conversation changed since your preview. Preview it again.";
pub const CONVERSATION_NOW_FETCHABLE: &str =
    "The conversation can be fetched now. Preview it again before registering.";
pub const CONVERSATION_DIRECT_REFUSED: &str =
    "Direct messages and group direct messages cannot be imported.";
/// Shown beside every conversation material and preview: a message that
/// agrees is not the team's agreement.
pub const CONVERSATION_AGREEMENT_NOTICE: &str = "Agreement in a message is not team agreement";
pub const CONVERSATION_AGREEMENT_NOTE: &str = "Messages that agree, and reactions, never become claims, stances, decision agreement or alignment, and IdeaPot never asks the AI to look for agreement in them. Record your own position in the topic.";

/// The sentence for a time window longer than the budget allows.
pub fn conversation_window_too_long(max_window_days: u32) -> String {
    format!("The time window is too long ({max_window_days} days at most).")
}

/// The sentence for a registration whose second fetch failed.
pub fn conversation_refetch_failed(reason: &str) -> String {
    format!("The conversation could not be fetched again: {reason}. Preview it again.")
}

/// One Slack connection with at least one channel allowed for the topic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationSourceWire {
    pub connection: String,
    pub label: String,
    /// The provider's name, such as `Slack`.
    pub provider: String,
    /// The channel id of each active grant of the connection.
    pub channels: Vec<String>,
}

/// The conversation connections a member may read from for one topic; empty
/// when the deployment or the topic allows none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationSourcesWire {
    pub sources: Vec<ConversationSourceWire>,
}

/// What a conversation request covers, as the member typed it: the link of
/// a thread's first message or a UTC time window (`YYYY-MM-DD HH:MM`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ConversationUnitWire {
    Thread { link: String },
    Window { from_utc: String, to_utc: String },
}

/// The closed unit of a stored conversation material.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversationUnitKindWire {
    Thread,
    Window,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConversationPreviewRequestWire {
    pub topic_id: Uuid,
    pub connection: String,
    pub channel: String,
    pub unit: ConversationUnitWire,
}

/// What a conversation preview found; nothing is stored. A failed fetch is
/// `Unconfirmed`, never an empty conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum ConversationPreviewWire {
    Fetched {
        source: String,
        channel_name: String,
        /// `Public channel` or `Private channel`.
        boundary: String,
        scope_label: String,
        collected_at_micros: i64,
        messages: u32,
        speakers: u32,
        first_at_micros: i64,
        last_at_micros: i64,
        /// Lowercase SHA-256 hex of the stored text.
        sha256: String,
        chars: u64,
        body: String,
    },
    Unconfirmed {
        source: String,
        scope_label: String,
        collected_at_micros: i64,
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConversationRegisterWire {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub connection: String,
    pub channel: String,
    pub unit: ConversationUnitWire,
    pub title: String,
    pub expectation: OnlineExpectationWire,
}

/// What a conversation material covers, as its registrant reads it. No
/// speaker, provider identifier or connection id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationMaterialWire {
    /// The provider's name, such as `Slack`.
    pub provider: String,
    pub unit: ConversationUnitKindWire,
    pub scope_label: String,
    /// Zero while unconfirmed.
    pub messages: u32,
    pub speakers: u32,
}

pub const GIT_MAX_PATH_CHARS: usize = 1024;

pub const GIT_NOT_HUMAN: &str = "Only a person can register a Git document.";
pub const GIT_CHOOSE_SOURCE: &str = "Choose a Git source.";
pub const GIT_CHOOSE_REPOSITORY: &str = "Choose a repository.";
pub const GIT_PATH_EMPTY: &str = "Enter the path of the document.";
pub const GIT_PATH_CONTROL: &str = "Remove control characters from the path.";
pub const GIT_PATH_TOO_LONG: &str = "The path is too long (1024 characters at most).";
pub const GIT_CHOOSE_REF_KIND: &str = "Choose a branch, tag or commit.";
pub const GIT_REF_EMPTY: &str = "Enter a branch, tag or commit.";
pub const GIT_REF_CONTROL: &str = "Remove control characters from the reference.";
pub const GIT_REF_NAME_INVALID: &str = "Enter a valid branch or tag name.";
pub const GIT_REF_COMMIT_INVALID: &str =
    "Enter the full commit SHA (40 or 64 hexadecimal characters).";
pub const GIT_PREVIEW_FIRST: &str = "Preview the Git document before registering.";
/// Every refusal of a repository, path or connection outside what the
/// operator and the topic allow, whether or not the target exists.
pub const GIT_NOT_ALLOWED: &str = "This document is not among the allowed Git sources.";
/// The refusal of refreshing a Git document registered at a tag or a commit:
/// only a branch has later versions.
pub const GIT_REFRESH_FIXED_REF: &str =
    "This document is pinned to a fixed revision and is not tracked.";

/// The kind of reference a member names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GitRefKindWire {
    Branch,
    Tag,
    Commit,
}

/// The refusal of a raw Git path the browser can judge without the
/// operator's configuration: control characters (before any trimming), empty
/// and too long, in that order.
pub fn git_path_problem(raw: &str) -> Option<&'static str> {
    if crate::client_text_has_controls(raw, false) {
        return Some(GIT_PATH_CONTROL);
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Some(GIT_PATH_EMPTY);
    }
    (trimmed.chars().count() > GIT_MAX_PATH_CHARS).then_some(GIT_PATH_TOO_LONG)
}

/// A branch or tag name as `git check-ref-format` is narrowed here: 1 to 255
/// characters of `[A-Za-z0-9._/-]`, no `..` or `//`, not starting or ending
/// with `/` or `.`, not ending in `.lock`; and each `/`-separated component
/// is non-empty, does not start with `.` and does not end in `.lock`.
pub fn git_ref_name_is_valid(name: &str) -> bool {
    (1..=255).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'/' | b'-'))
        && !name.contains("..")
        && !name.contains("//")
        && !name.starts_with(['/', '.'])
        && !name.ends_with(['/', '.'])
        && !name.ends_with(".lock")
        && name
            .split('/')
            .all(|part| !part.is_empty() && !part.starts_with('.') && !part.ends_with(".lock"))
}

/// The refusal of a raw reference of `kind`: control characters (before any
/// trimming), empty, then the kind's own syntax; a commit is the full id only.
pub fn git_reference_problem(kind: GitRefKindWire, raw: &str) -> Option<&'static str> {
    if crate::client_text_has_controls(raw, false) {
        return Some(GIT_REF_CONTROL);
    }
    let text = raw.trim();
    if text.is_empty() {
        return Some(GIT_REF_EMPTY);
    }
    match kind {
        GitRefKindWire::Branch | GitRefKindWire::Tag => {
            (!git_ref_name_is_valid(text)).then_some(GIT_REF_NAME_INVALID)
        }
        GitRefKindWire::Commit => (!matches!(text.len(), 40 | 64)
            || !text.bytes().all(|b| b.is_ascii_hexdigit()))
        .then_some(GIT_REF_COMMIT_INVALID),
    }
}

/// One allowed repository of a Git source and the path prefixes the topic
/// allows in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitRepositoryWire {
    pub repository: String,
    /// The path prefix of each active grant, `/` for the whole repository.
    pub allowed_prefixes: Vec<String>,
}

/// One Git connection with at least one allowed repository for the topic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitSourceWire {
    pub connection: String,
    pub label: String,
    pub repositories: Vec<GitRepositoryWire>,
}

/// The Git connections a member may read from for one topic; empty when the
/// deployment or the topic allows none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitSourcesWire {
    pub sources: Vec<GitSourceWire>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GitDocumentPreviewRequestWire {
    pub topic_id: Uuid,
    pub connection: String,
    pub repository: String,
    pub path: String,
    pub ref_kind: GitRefKindWire,
    pub reference: String,
}

/// What a Git preview found; nothing is stored. A failed read is
/// `Unconfirmed`, never an empty document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum GitDocumentPreviewWire {
    Fetched {
        repository: String,
        path: String,
        ref_kind: GitRefKindWire,
        /// The branch or tag name, or the commit the member typed.
        reference: String,
        /// Whether later versions are tracked: only for a branch.
        tracked: bool,
        /// The commit the reference pointed at, pinned as the reviewed version.
        commit: String,
        committed_at_micros: i64,
        blob: String,
        source: String,
        boundary: String,
        collected_at_micros: i64,
        /// Lowercase SHA-256 hex of the stored text.
        sha256: String,
        /// `Markdown` or `Plain text`.
        format: String,
        size_bytes: u64,
        chars: u64,
        body: String,
    },
    Unconfirmed {
        repository: String,
        path: String,
        ref_kind: GitRefKindWire,
        reference: String,
        source: String,
        boundary: String,
        collected_at_micros: i64,
        reason: String,
    },
}

/// What the member saw in the Git preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GitExpectationWire {
    /// Register only if the reference still resolves to this commit and the
    /// document still has this SHA-256 (lowercase hex).
    Fetched { sha256: String, commit: String },
    /// Register as unconfirmed only if the read still fails.
    Unconfirmed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GitDocumentRegisterWire {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub connection: String,
    pub repository: String,
    pub path: String,
    pub ref_kind: GitRefKindWire,
    pub reference: String,
    pub title: String,
    pub expectation: GitExpectationWire,
}

/// Where a Git material lives, as its registrant reads it. No connection id,
/// address or token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitMaterialWire {
    pub repository: String,
    pub path: String,
    pub ref_kind: GitRefKindWire,
    pub reference: String,
    /// Only a branch is tracked.
    pub tracked: bool,
    /// The reviewed commit; absent while unconfirmed.
    pub commit: Option<String>,
    pub committed_at_micros: Option<i64>,
    pub blob: Option<String>,
    /// Whether the reviewed commit is still on the tracked branch; present
    /// only for a confirmed branch document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed_at_source: Option<ReviewedAtSourceWire>,
}

/// Whether a Git document's reviewed commit can still be found on the
/// tracked branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewedAtSourceWire {
    Reachable,
    Unavailable,
}

/// The newer commit of a Git document, as its registrant reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitCommitWire {
    /// The full commit hex.
    pub sha: String,
    pub committed_at_micros: i64,
}

/// What the registrant may know about the newer version found at the
/// source. The body is read through the material detail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewerOnlineVersionWire {
    pub observed_at_micros: i64,
    /// `ETag` or `content digest`.
    pub version_kind: String,
    /// The material version in use when the source was compared.
    pub version: u64,
    /// The version marker text of the observed document.
    pub revision: String,
    /// Lowercase SHA-256 hex of the observed text.
    pub sha256: String,
    /// The commit that last changed a Git document at the tracked branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<GitCommitWire>,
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

pub const ONLINE_REFRESH_NOT_HUMAN: &str = "Only a person can refresh online material.";
pub const ONLINE_REFRESH_NOT_REGISTRANT: &str =
    "Only the member who registered this material can refresh it.";
pub const ONLINE_REFRESH_NO_SOURCE: &str = "This material has no online source to refresh.";
pub const ONLINE_REFRESH_UNCONFIRMED: &str =
    "This material's current version is unconfirmed. Use Import again.";
pub const ONLINE_ADOPT_NOT_HUMAN: &str = "Only a person can adopt a newer version.";
pub const ONLINE_ADOPT_NOT_REGISTRANT: &str =
    "Only the member who registered this material can adopt a newer version.";
/// The existing refusal of revising a material while it is shared.
pub const ONLINE_ADOPT_SHARED: &str = "Stop sharing this material before revising it";
pub const ONLINE_ADOPT_UNAVAILABLE: &str =
    "The source is unavailable to you. Refresh it before adopting a newer version.";
pub const ONLINE_ADOPT_NO_NEWER: &str = "There is no newer version to adopt.";
pub const ONLINE_ADOPT_STALE: &str =
    "A newer version was found since you reviewed it. Review it before adopting.";
/// The reason of the access loss a refresh records, whatever the status was.
pub const ONLINE_ACCESS_LOST_REASON: &str =
    "The source denied access or no longer has this document.";
/// The reason of the revision an adoption records.
pub const ONLINE_ADOPT_REASON: &str = "Adopted the newer version found at the source.";
/// The line S-05 shows for a restoration.
pub const ONLINE_ACCESS_RESTORED_LINE: &str = "The source answered again when refreshed.";
pub const ONLINE_REFRESH_UP_TO_DATE: &str =
    "The source has the version this topic uses. Nothing was changed.";
pub const ONLINE_REFRESH_STILL_NEWER: &str =
    "The newer version found earlier is still the latest. Nothing was changed.";
pub const ONLINE_REFRESH_ACCESS_LOST: &str =
    "The source no longer gives access to this document. Access loss was recorded.";
pub const ONLINE_REFRESH_STILL_UNAVAILABLE: &str =
    "The source still gives no access. Nothing was changed.";
pub const ONLINE_REFRESH_ACCESS_RESTORED: &str = "Access to the source was restored.";

/// The sentence for a refresh that found a newer version.
pub fn online_newer_found(version: u64) -> String {
    format!(
        "A newer version was found at the source. The topic still uses version {version} until you adopt it."
    )
}

/// The sentence for a refresh that could not reach a verdict.
pub fn online_could_not_refresh(reason: &str) -> String {
    format!("Could not refresh: {reason}. Nothing was changed.")
}

/// The sentence for a successful adoption.
pub fn online_adopted(version: u64) -> String {
    format!("Adopted as version {version}.")
}

/// Refresh an online material from its source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RefreshOnlineMaterialRequestWire {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub material_id: Uuid,
    /// The material version the member saw as current (at least 1).
    pub expected_version: u64,
}

/// How a refresh ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefreshOnlineOutcomeWire {
    /// The source has the version in use.
    UpToDate,
    /// A newer version was observed and recorded.
    NewerVersion,
    /// The newer version recorded earlier is still the latest.
    StillNewer,
    /// The source denied access or has no document; the loss was recorded.
    AccessLost,
    /// The loss was already recorded; nothing was changed.
    StillUnavailable,
    /// The source answered again and the registrant's loss was closed.
    AccessRestored,
    /// No verdict; nothing was changed.
    Unchanged,
    /// A Git document's reviewed commit is gone from the tracked branch; the
    /// stored copy is unchanged.
    ReviewedUnavailable,
    /// A Git document's reviewed commit is on the tracked branch again.
    ReviewedAvailable,
    /// The reviewed commit was already recorded as gone; nothing was changed.
    StillReviewedUnavailable,
    /// A conversation's channel moved between public and private at the
    /// source; nothing was recorded.
    BoundaryChanged,
}

/// The answer of a refresh. Only an outcome that wrote something carries a
/// cursor; a closed reason sentence is the only provider-derived text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefreshOnlineMaterialWire {
    pub outcome: RefreshOnlineOutcomeWire,
    /// A newer version than the one in use is waiting for adoption.
    pub newer: bool,
    /// The material version in use.
    pub version: u64,
    /// The closed reason when the outcome is `unchanged`.
    pub reason: Option<String>,
    /// The committed position, when something was written.
    pub cursor: Option<String>,
}

/// Adopt the newer version the registrant reviewed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdoptOnlineVersionRequestWire {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub material_id: Uuid,
    /// The material version the member saw as current (at least 1).
    pub expected_version: u64,
    /// Lowercase SHA-256 hex of the newer text the member reviewed.
    pub sha256: String,
}

/// The answer of an adoption.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdoptOnlineVersionWire {
    /// The new material version.
    pub version: u64,
    pub cursor: String,
}

pub const ONLINE_COMPARE_NOT_HUMAN: &str = "Only a person can compare online versions.";
pub const ONLINE_COMPARE_NOT_REGISTRANT: &str =
    "Only the member who registered this material can compare its versions.";
pub const ONLINE_COMPARE_NO_NEWER: &str = "There is no newer version to compare.";

/// Read the difference between the version in use and the newer version found
/// at the source, from the stored texts only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OnlineVersionDiffRequestWire {
    pub topic_id: Uuid,
    pub material_id: Uuid,
}

/// One of the two compared versions. The newer one is told by its digest, so
/// a client holding an older answer can tell that the versions changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffSideWire {
    /// The material version; absent for the newer version, which is not
    /// adopted yet.
    pub version: Option<u64>,
    /// Lowercase SHA-256 hex of the stored text.
    pub sha256: String,
    /// How many lines the text has (split at every line feed).
    pub lines: u32,
    /// The commit of a Git document's version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<GitCommitWire>,
}

/// One row of the difference, in the order of the texts. Line numbers start at
/// 1 and count the line feeds of each text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DiffRowWire {
    Same {
        left: u32,
        right: u32,
        text: String,
    },
    /// A removed line paired with the added line that replaces it.
    Changed {
        left: u32,
        left_text: String,
        right: u32,
        right_text: String,
    },
    Removed {
        left: u32,
        text: String,
    },
    Added {
        right: u32,
        text: String,
    },
    /// Unchanged lines left out between changes.
    Skipped {
        count: u32,
    },
}

/// What was computed. A refusal carries the limit and no rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DiffComparisonWire {
    /// `added` and `removed` count the rows that stand alone, `changed` the
    /// pairs.
    Lines {
        added: u32,
        removed: u32,
        changed: u32,
        rows: Vec<DiffRowWire>,
    },
    /// One of the texts has more lines than the budget allows.
    TooLong { max_lines: u32 },
    /// The texts differ in more lines than the budget allows.
    TooDifferent { max_changed_lines: u32 },
}

/// The registrant's difference view of an online material.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnlineVersionDiffWire {
    pub reviewed: DiffSideWire,
    pub latest: DiffSideWire,
    pub comparison: DiffComparisonWire,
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

    #[test]
    fn the_refresh_and_adopt_wires_keep_their_shape_and_sentences() {
        let request = RefreshOnlineMaterialRequestWire {
            topic_id: Uuid::from_u128(1),
            command_id: Uuid::from_u128(2),
            material_id: Uuid::from_u128(3),
            expected_version: 1,
        };
        let text = serde_json::to_string(&request).unwrap();
        assert!(serde_json::from_str::<RefreshOnlineMaterialRequestWire>(
            &text.replace('}', r#","extra":1}"#)
        )
        .is_err());
        let adopt = AdoptOnlineVersionRequestWire {
            topic_id: Uuid::from_u128(1),
            command_id: Uuid::from_u128(2),
            material_id: Uuid::from_u128(3),
            expected_version: 1,
            sha256: "0".repeat(64),
        };
        let text = serde_json::to_string(&adopt).unwrap();
        assert_eq!(
            serde_json::from_str::<AdoptOnlineVersionRequestWire>(&text).unwrap(),
            adopt
        );
        assert!(serde_json::from_str::<AdoptOnlineVersionRequestWire>(
            &text.replace('}', r#","extra":1}"#)
        )
        .is_err());
        for (outcome, name) in [
            (RefreshOnlineOutcomeWire::UpToDate, "up_to_date"),
            (RefreshOnlineOutcomeWire::NewerVersion, "newer_version"),
            (RefreshOnlineOutcomeWire::StillNewer, "still_newer"),
            (RefreshOnlineOutcomeWire::AccessLost, "access_lost"),
            (
                RefreshOnlineOutcomeWire::StillUnavailable,
                "still_unavailable",
            ),
            (RefreshOnlineOutcomeWire::AccessRestored, "access_restored"),
            (RefreshOnlineOutcomeWire::Unchanged, "unchanged"),
            (
                RefreshOnlineOutcomeWire::ReviewedUnavailable,
                "reviewed_unavailable",
            ),
            (
                RefreshOnlineOutcomeWire::ReviewedAvailable,
                "reviewed_available",
            ),
            (
                RefreshOnlineOutcomeWire::StillReviewedUnavailable,
                "still_reviewed_unavailable",
            ),
            (
                RefreshOnlineOutcomeWire::BoundaryChanged,
                "boundary_changed",
            ),
        ] {
            assert_eq!(
                serde_json::to_string(&RefreshOnlineMaterialWire {
                    outcome,
                    newer: false,
                    version: 1,
                    reason: None,
                    cursor: None,
                })
                .unwrap(),
                format!(
                    r#"{{"outcome":"{name}","newer":false,"version":1,"reason":null,"cursor":null}}"#
                )
            );
        }
        assert_eq!(
            online_newer_found(3),
            "A newer version was found at the source. The topic still uses version 3 until you adopt it."
        );
        assert_eq!(
            online_could_not_refresh("The source denied access"),
            "Could not refresh: The source denied access. Nothing was changed."
        );
        assert_eq!(online_adopted(2), "Adopted as version 2.");
    }
    fn keys(value: &impl Serialize) -> Vec<String> {
        let mut keys: Vec<String> = serde_json::to_value(value)
            .unwrap()
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        keys.sort();
        keys
    }

    #[test]
    fn the_git_requests_reject_unknown_fields_and_keep_their_shape() {
        let preview = GitDocumentPreviewRequestWire {
            topic_id: Uuid::from_u128(1),
            connection: "fake-git".into(),
            repository: "team/handbook".into(),
            path: "docs/guide.md".into(),
            ref_kind: GitRefKindWire::Branch,
            reference: "main".into(),
        };
        assert_eq!(
            keys(&preview),
            [
                "connection",
                "path",
                "ref_kind",
                "reference",
                "repository",
                "topic_id"
            ]
        );
        let text = serde_json::to_string(&preview).unwrap();
        assert_eq!(
            serde_json::from_str::<GitDocumentPreviewRequestWire>(&text).unwrap(),
            preview
        );
        assert!(serde_json::from_str::<GitDocumentPreviewRequestWire>(
            &text.replace('}', r#","extra":1}"#)
        )
        .is_err());
        let register = GitDocumentRegisterWire {
            topic_id: Uuid::from_u128(1),
            command_id: Uuid::from_u128(2),
            connection: "fake-git".into(),
            repository: "team/handbook".into(),
            path: "docs/guide.md".into(),
            ref_kind: GitRefKindWire::Commit,
            reference: "a".repeat(40),
            title: "Guide".into(),
            expectation: GitExpectationWire::Fetched {
                sha256: "0".repeat(64),
                commit: "a".repeat(40),
            },
        };
        assert_eq!(
            keys(&register),
            [
                "command_id",
                "connection",
                "expectation",
                "path",
                "ref_kind",
                "reference",
                "repository",
                "title",
                "topic_id"
            ]
        );
        let text = serde_json::to_string(&register).unwrap();
        assert_eq!(
            serde_json::from_str::<GitDocumentRegisterWire>(&text).unwrap(),
            register
        );
        assert!(serde_json::from_str::<GitDocumentRegisterWire>(
            &text.replace('}', r#","extra":1}"#)
        )
        .is_err());
        // The reference kind and the expectation are closed values.
        for kind in ["Branch", "head", "ref", ""] {
            assert!(
                serde_json::from_str::<GitDocumentPreviewRequestWire>(&text_with_kind(
                    &preview, kind
                ))
                .is_err()
            );
        }
        assert_eq!(
            serde_json::to_string(&GitExpectationWire::Unconfirmed).unwrap(),
            r#"{"kind":"unconfirmed"}"#
        );
        assert_eq!(
            serde_json::to_string(&GitExpectationWire::Fetched {
                sha256: "s".into(),
                commit: "c".into()
            })
            .unwrap(),
            r#"{"kind":"fetched","sha256":"s","commit":"c"}"#
        );
        for (kind, name) in [
            (GitRefKindWire::Branch, "branch"),
            (GitRefKindWire::Tag, "tag"),
            (GitRefKindWire::Commit, "commit"),
        ] {
            assert_eq!(serde_json::to_string(&kind).unwrap(), format!("\"{name}\""));
        }
    }

    fn text_with_kind(preview: &GitDocumentPreviewRequestWire, kind: &str) -> String {
        serde_json::to_string(preview)
            .unwrap()
            .replace(r#""ref_kind":"branch""#, &format!(r#""ref_kind":"{kind}""#))
    }

    #[test]
    fn the_git_answers_keep_their_key_sets() {
        assert_eq!(
            keys(&GitSourcesWire {
                sources: vec![GitSourceWire {
                    connection: "fake-git".into(),
                    label: "Fake Git host".into(),
                    repositories: vec![GitRepositoryWire {
                        repository: "team/handbook".into(),
                        allowed_prefixes: vec!["/docs/".into()],
                    }],
                }],
            }),
            ["sources"]
        );
        let source = GitSourceWire {
            connection: "c".into(),
            label: "l".into(),
            repositories: vec![GitRepositoryWire {
                repository: "r".into(),
                allowed_prefixes: vec![],
            }],
        };
        assert_eq!(keys(&source), ["connection", "label", "repositories"]);
        assert_eq!(
            keys(&source.repositories[0]),
            ["allowed_prefixes", "repository"]
        );
        let fetched = GitDocumentPreviewWire::Fetched {
            repository: "r".into(),
            path: "p".into(),
            ref_kind: GitRefKindWire::Tag,
            reference: "v1".into(),
            tracked: false,
            commit: "c".into(),
            committed_at_micros: 1,
            blob: "b".into(),
            source: "s".into(),
            boundary: "Connection-internal document".into(),
            collected_at_micros: 2,
            sha256: "h".into(),
            format: "Markdown".into(),
            size_bytes: 3,
            chars: 3,
            body: "x".into(),
        };
        assert_eq!(
            keys(&fetched),
            [
                "blob",
                "body",
                "boundary",
                "chars",
                "collected_at_micros",
                "commit",
                "committed_at_micros",
                "format",
                "outcome",
                "path",
                "ref_kind",
                "reference",
                "repository",
                "sha256",
                "size_bytes",
                "source",
                "tracked"
            ]
        );
        let unconfirmed = GitDocumentPreviewWire::Unconfirmed {
            repository: "r".into(),
            path: "p".into(),
            ref_kind: GitRefKindWire::Commit,
            reference: "c".into(),
            source: "s".into(),
            boundary: "b".into(),
            collected_at_micros: 2,
            reason: "why".into(),
        };
        assert_eq!(
            keys(&unconfirmed),
            [
                "boundary",
                "collected_at_micros",
                "outcome",
                "path",
                "reason",
                "ref_kind",
                "reference",
                "repository",
                "source"
            ]
        );
        for preview in [fetched, unconfirmed] {
            let text = serde_json::to_string(&preview).unwrap();
            assert_eq!(
                serde_json::from_str::<GitDocumentPreviewWire>(&text).unwrap(),
                preview
            );
        }
        let material = GitMaterialWire {
            repository: "r".into(),
            path: "p".into(),
            ref_kind: GitRefKindWire::Branch,
            reference: "main".into(),
            tracked: true,
            commit: Some("c".into()),
            committed_at_micros: Some(1),
            blob: Some("b".into()),
            reviewed_at_source: None,
        };
        assert_eq!(
            keys(&material),
            [
                "blob",
                "commit",
                "committed_at_micros",
                "path",
                "ref_kind",
                "reference",
                "repository",
                "tracked"
            ]
        );
        assert_eq!(
            keys(&GitMaterialWire {
                reviewed_at_source: Some(ReviewedAtSourceWire::Unavailable),
                ..material.clone()
            }),
            [
                "blob",
                "commit",
                "committed_at_micros",
                "path",
                "ref_kind",
                "reference",
                "repository",
                "reviewed_at_source",
                "tracked"
            ]
        );
        for (state, name) in [
            (ReviewedAtSourceWire::Reachable, "reachable"),
            (ReviewedAtSourceWire::Unavailable, "unavailable"),
        ] {
            assert_eq!(
                serde_json::to_string(&state).unwrap(),
                format!("\"{name}\"")
            );
        }
        let newer = NewerOnlineVersionWire {
            observed_at_micros: 1,
            version_kind: "content digest".into(),
            version: 1,
            revision: "r".into(),
            sha256: "s".into(),
            commit: None,
        };
        assert_eq!(
            keys(&newer),
            [
                "observed_at_micros",
                "revision",
                "sha256",
                "version",
                "version_kind"
            ]
        );
        assert_eq!(
            keys(&NewerOnlineVersionWire {
                commit: Some(GitCommitWire {
                    sha: "c".into(),
                    committed_at_micros: 2,
                }),
                ..newer
            }),
            [
                "commit",
                "observed_at_micros",
                "revision",
                "sha256",
                "version",
                "version_kind"
            ]
        );
    }

    #[test]
    fn a_web_material_has_no_git_key_and_a_git_one_has_it() {
        let web = OnlineMaterialWire {
            source: "s".into(),
            boundary: "b".into(),
            collected_at_micros: 1,
            version_kind: None,
            sha256: None,
            issue: None,
            can_import_again: false,
            scope_revoked: false,
            can_refresh: false,
            newer: None,
            access_restored: Vec::new(),
            git: None,
            conversation: None,
        };
        assert!(!keys(&web).contains(&"git".to_owned()));
        let json = serde_json::to_string(&web).unwrap();
        assert_eq!(
            serde_json::from_str::<OnlineMaterialWire>(&json).unwrap(),
            web
        );
        let git = OnlineMaterialWire {
            git: Some(GitMaterialWire {
                repository: "r".into(),
                path: "p".into(),
                ref_kind: GitRefKindWire::Tag,
                reference: "v1".into(),
                tracked: false,
                commit: None,
                committed_at_micros: None,
                blob: None,
                reviewed_at_source: None,
            }),
            ..web
        };
        assert!(keys(&git).contains(&"git".to_owned()));
        let json = serde_json::to_string(&git).unwrap();
        assert_eq!(
            serde_json::from_str::<OnlineMaterialWire>(&json).unwrap(),
            git
        );
    }

    #[test]
    fn the_git_sentences_are_fixed() {
        for (sentence, expected) in [
            (GIT_NOT_HUMAN, "Only a person can register a Git document."),
            (GIT_CHOOSE_SOURCE, "Choose a Git source."),
            (GIT_CHOOSE_REPOSITORY, "Choose a repository."),
            (GIT_PATH_EMPTY, "Enter the path of the document."),
            (GIT_PATH_CONTROL, "Remove control characters from the path."),
            (
                GIT_PATH_TOO_LONG,
                "The path is too long (1024 characters at most).",
            ),
            (GIT_CHOOSE_REF_KIND, "Choose a branch, tag or commit."),
            (GIT_REF_EMPTY, "Enter a branch, tag or commit."),
            (
                GIT_REF_CONTROL,
                "Remove control characters from the reference.",
            ),
            (GIT_REF_NAME_INVALID, "Enter a valid branch or tag name."),
            (
                GIT_REF_COMMIT_INVALID,
                "Enter the full commit SHA (40 or 64 hexadecimal characters).",
            ),
            (
                GIT_PREVIEW_FIRST,
                "Preview the Git document before registering.",
            ),
            (
                GIT_NOT_ALLOWED,
                "This document is not among the allowed Git sources.",
            ),
            (
                GIT_REFRESH_FIXED_REF,
                "This document is pinned to a fixed revision and is not tracked.",
            ),
        ] {
            assert_eq!(sentence, expected);
        }
        assert_eq!(GIT_MAX_PATH_CHARS, 1024);
    }

    #[test]
    fn a_git_path_is_judged_for_controls_then_emptiness_then_length() {
        assert_eq!(git_path_problem("docs/guide.md"), None);
        assert_eq!(git_path_problem("  docs/guide.md  "), None);
        assert_eq!(git_path_problem(""), Some(GIT_PATH_EMPTY));
        assert_eq!(git_path_problem("   "), Some(GIT_PATH_EMPTY));
        assert_eq!(git_path_problem(" a\n"), Some(GIT_PATH_CONTROL));
        assert_eq!(git_path_problem("a\tb"), Some(GIT_PATH_CONTROL));
        assert_eq!(git_path_problem(&"a".repeat(1024)), None);
        assert_eq!(git_path_problem(&"a".repeat(1025)), Some(GIT_PATH_TOO_LONG));
    }

    #[test]
    fn a_git_reference_is_judged_by_its_kind() {
        use GitRefKindWire::{Branch, Commit, Tag};
        let longest = "a".repeat(255);
        for name in ["main", "release/1.0", "v1", "a_b-c.d", longest.as_str()] {
            assert!(git_ref_name_is_valid(name), "{name}");
            assert_eq!(git_reference_problem(Branch, name), None, "{name}");
            assert_eq!(git_reference_problem(Tag, name), None, "{name}");
        }
        let too_long = "a".repeat(256);
        for name in [
            "",
            "/a",
            "a/",
            ".a",
            "a.",
            "a..b",
            "a//b",
            "a b",
            "a@{b",
            "a.lock",
            "feature/./guide",
            "feature/.hidden/x",
            "a/b.lock/c",
            "ä",
            too_long.as_str(),
        ] {
            assert!(!git_ref_name_is_valid(name), "{name}");
        }
        assert_eq!(git_reference_problem(Branch, ""), Some(GIT_REF_EMPTY));
        assert_eq!(git_reference_problem(Tag, "  "), Some(GIT_REF_EMPTY));
        assert_eq!(git_reference_problem(Branch, "a\nb"), Some(GIT_REF_CONTROL));
        assert_eq!(
            git_reference_problem(Tag, "a..b"),
            Some(GIT_REF_NAME_INVALID)
        );
        // A commit is the full id, 40 or 64 hexadecimal characters, never a name.
        let sha1 = "0123456789abcdef0123456789abcdef01234567";
        let sha256 = "a".repeat(64);
        assert_eq!(git_reference_problem(Commit, sha1), None);
        assert_eq!(git_reference_problem(Commit, &sha256), None);
        assert_eq!(
            git_reference_problem(Commit, &sha1.to_uppercase()),
            None,
            "the server lowercases it"
        );
        let overlong = format!("{sha1}0");
        let not_hex = "g".repeat(40);
        for text in [
            "main",
            &sha1[..39],
            &sha1[..7],
            overlong.as_str(),
            not_hex.as_str(),
        ] {
            assert_eq!(
                git_reference_problem(Commit, text),
                Some(GIT_REF_COMMIT_INVALID),
                "{text}"
            );
        }
    }

    #[test]
    fn the_version_diff_wires_keep_their_keys_and_reject_unknown_fields() {
        let request = OnlineVersionDiffRequestWire {
            topic_id: Uuid::from_u128(1),
            material_id: Uuid::from_u128(2),
        };
        let text = serde_json::to_string(&request).unwrap();
        assert_eq!(
            serde_json::from_str::<OnlineVersionDiffRequestWire>(&text).unwrap(),
            request
        );
        let extra = text.replace('}', r#","extra":1}"#);
        assert!(serde_json::from_str::<OnlineVersionDiffRequestWire>(&extra).is_err());
        let side = |version, commit| DiffSideWire {
            version,
            sha256: "0".repeat(64),
            lines: 2,
            commit,
        };
        let answer = OnlineVersionDiffWire {
            reviewed: side(Some(1), None),
            latest: side(
                None,
                Some(GitCommitWire {
                    sha: "a".repeat(40),
                    committed_at_micros: 7,
                }),
            ),
            comparison: DiffComparisonWire::Lines {
                added: 1,
                removed: 1,
                changed: 1,
                rows: vec![
                    DiffRowWire::Same {
                        left: 1,
                        right: 1,
                        text: "s".into(),
                    },
                    DiffRowWire::Changed {
                        left: 2,
                        left_text: "l".into(),
                        right: 2,
                        right_text: "r".into(),
                    },
                    DiffRowWire::Removed {
                        left: 3,
                        text: "x".into(),
                    },
                    DiffRowWire::Added {
                        right: 3,
                        text: "y".into(),
                    },
                    DiffRowWire::Skipped { count: 4 },
                ],
            },
        };
        // Written out independently of the types: the key set and its order.
        let zeros = "0".repeat(64);
        let commit = "a".repeat(40);
        let expected = format!(
            concat!(
                r#"{{"reviewed":{{"version":1,"sha256":"{zeros}","lines":2}},"#,
                r#""latest":{{"version":null,"sha256":"{zeros}","lines":2,"#,
                r#""commit":{{"sha":"{commit}","committed_at_micros":7}}}},"#,
                r#""comparison":{{"kind":"lines","added":1,"removed":1,"changed":1,"rows":["#,
                r#"{{"kind":"same","left":1,"right":1,"text":"s"}},"#,
                r#"{{"kind":"changed","left":2,"left_text":"l","right":2,"right_text":"r"}},"#,
                r#"{{"kind":"removed","left":3,"text":"x"}},"#,
                r#"{{"kind":"added","right":3,"text":"y"}},"#,
                r#"{{"kind":"skipped","count":4}}]}}}}"#
            ),
            zeros = zeros,
            commit = commit
        );
        assert_eq!(serde_json::to_string(&answer).unwrap(), expected);
        assert_eq!(
            serde_json::from_str::<OnlineVersionDiffWire>(&expected).unwrap(),
            answer
        );
        assert_eq!(
            serde_json::to_string(&DiffComparisonWire::TooLong { max_lines: 5 }).unwrap(),
            r#"{"kind":"too_long","max_lines":5}"#
        );
        assert_eq!(
            serde_json::to_string(&DiffComparisonWire::TooDifferent {
                max_changed_lines: 6
            })
            .unwrap(),
            r#"{"kind":"too_different","max_changed_lines":6}"#
        );
        assert_eq!(
            ONLINE_COMPARE_NOT_REGISTRANT,
            "Only the member who registered this material can compare its versions."
        );
        assert_eq!(
            ONLINE_COMPARE_NO_NEWER,
            "There is no newer version to compare."
        );
    }

    #[test]
    fn the_conversation_wires_keep_their_keys_and_reject_unknown_fields() {
        let topic = Uuid::from_u128(1);
        let request = ConversationPreviewRequestWire {
            topic_id: topic,
            connection: "c".into(),
            channel: "C0ABCDEFGH".into(),
            unit: ConversationUnitWire::Window {
                from_utc: "2026-11-10 09:00".into(),
                to_utc: "2026-11-10 11:00".into(),
            },
        };
        let text = serde_json::to_string(&request).unwrap();
        assert_eq!(
            text,
            format!(
                r#"{{"topic_id":"{topic}","connection":"c","channel":"C0ABCDEFGH","unit":{{"kind":"window","from_utc":"2026-11-10 09:00","to_utc":"2026-11-10 11:00"}}}}"#
            )
        );
        assert_eq!(
            serde_json::from_str::<ConversationPreviewRequestWire>(&text).unwrap(),
            request
        );
        let extra = format!(r#"{},"extra":1}}"#, &text[..text.len() - 1]);
        assert!(serde_json::from_str::<ConversationPreviewRequestWire>(&extra).is_err());
        assert!(
            serde_json::from_str::<ConversationPreviewRequestWire>(&text.replace(
                r#""to_utc":"2026-11-10 11:00""#,
                r#""to_utc":"2026-11-10 11:00","extra":1"#
            ))
            .is_err()
        );

        let register = ConversationRegisterWire {
            topic_id: topic,
            command_id: Uuid::from_u128(2),
            connection: "c".into(),
            channel: "C0ABCDEFGH".into(),
            unit: ConversationUnitWire::Thread {
                link: "1762765920.000100".into(),
            },
            title: "t".into(),
            expectation: OnlineExpectationWire::Unconfirmed,
        };
        let text = serde_json::to_string(&register).unwrap();
        assert!(text.contains(r#""unit":{"kind":"thread","link":"1762765920.000100"}"#));
        assert_eq!(
            serde_json::from_str::<ConversationRegisterWire>(&text).unwrap(),
            register
        );
        let extra = format!(r#"{},"extra":1}}"#, &text[..text.len() - 1]);
        assert!(serde_json::from_str::<ConversationRegisterWire>(&extra).is_err());

        let fetched = ConversationPreviewWire::Fetched {
            source: "s".into(),
            channel_name: "design".into(),
            boundary: "Private channel".into(),
            scope_label: "l".into(),
            collected_at_micros: 1,
            messages: 4,
            speakers: 3,
            first_at_micros: 2,
            last_at_micros: 3,
            sha256: "0".repeat(64),
            chars: 9,
            body: "b".into(),
        };
        assert_eq!(
            serde_json::to_string(&fetched).unwrap(),
            format!(
                concat!(
                    r#"{{"outcome":"fetched","source":"s","channel_name":"design","#,
                    r#""boundary":"Private channel","scope_label":"l","collected_at_micros":1,"#,
                    r#""messages":4,"speakers":3,"first_at_micros":2,"last_at_micros":3,"#,
                    r#""sha256":"{zeros}","chars":9,"body":"b"}}"#
                ),
                zeros = "0".repeat(64)
            )
        );
        assert_eq!(
            serde_json::to_string(&ConversationPreviewWire::Unconfirmed {
                source: "s".into(),
                scope_label: "l".into(),
                collected_at_micros: 1,
                reason: "r".into(),
            })
            .unwrap(),
            r#"{"outcome":"unconfirmed","source":"s","scope_label":"l","collected_at_micros":1,"reason":"r"}"#
        );

        assert_eq!(
            serde_json::to_string(&ConversationMaterialWire {
                provider: "Slack".into(),
                unit: ConversationUnitKindWire::Thread,
                scope_label: "l".into(),
                messages: 4,
                speakers: 3,
            })
            .unwrap(),
            r#"{"provider":"Slack","unit":"thread","scope_label":"l","messages":4,"speakers":3}"#
        );
        assert_eq!(
            serde_json::to_string(&ConversationSourcesWire {
                sources: vec![ConversationSourceWire {
                    connection: "c".into(),
                    label: "L".into(),
                    provider: "Slack".into(),
                    channels: vec!["C0ABCDEFGH".into()],
                }]
            })
            .unwrap(),
            r#"{"sources":[{"connection":"c","label":"L","provider":"Slack","channels":["C0ABCDEFGH"]}]}"#
        );
        assert_eq!(
            conversation_window_too_long(7),
            "The time window is too long (7 days at most)."
        );
        assert_eq!(
            conversation_refetch_failed("The source denied access"),
            "The conversation could not be fetched again: The source denied access. Preview it again."
        );
        assert_eq!(
            CONVERSATION_AGREEMENT_NOTICE,
            "Agreement in a message is not team agreement"
        );
    }
}
