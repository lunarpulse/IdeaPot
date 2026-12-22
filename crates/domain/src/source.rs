// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Material registration owns its own stream; authorization precedes this decision.
use crate::topic::ContentRef;
use ideapot_kernel::blob::{BlobRef, ContentDigest};
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MaterialAudience {
    TopicMembers,
    Registrant,
}

impl CanonicalEncode for MaterialAudience {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::TopicMembers => "TopicMembers",
            Self::Registrant => "Registrant",
        });
    }
}

/// The channel a binary original arrived through. Markdown materials carry no
/// attachment; their channel is implied by `attachment: None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InputChannel {
    Pdf,
    Docx,
    /// A PNG, JPEG or WebP image read by a contributor: its body is the
    /// contributor's interpretation, never an extraction.
    Image,
}

impl InputChannel {
    /// The media types an original of this channel may carry.
    pub fn media_types(self) -> &'static [&'static str] {
        match self {
            Self::Pdf => &[PDF_MEDIA_TYPE],
            Self::Docx => &[DOCX_MEDIA_TYPE],
            Self::Image => IMAGE_MEDIA_TYPES,
        }
    }

    /// Whether `media_type` is one this channel's originals may carry.
    pub fn accepts_media_type(self, media_type: &str) -> bool {
        self.media_types().contains(&media_type)
    }
}

impl CanonicalEncode for InputChannel {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Pdf => "Pdf",
            Self::Docx => "Docx",
            Self::Image => "Image",
        });
    }
}

/// The channel and media type a filename's extension names (case-insensitive):
/// `.pdf`, `.docx`, `.png`, `.jpg`/`.jpeg` or `.webp`; `None` for anything else.
pub fn original_kind(filename: &str) -> Option<(InputChannel, &'static str)> {
    let (_, extension) = filename.rsplit_once('.')?;
    match extension.to_ascii_lowercase().as_str() {
        "pdf" => Some((InputChannel::Pdf, PDF_MEDIA_TYPE)),
        "docx" => Some((InputChannel::Docx, DOCX_MEDIA_TYPE)),
        "png" => Some((InputChannel::Image, PNG_MEDIA_TYPE)),
        "jpg" | "jpeg" => Some((InputChannel::Image, JPEG_MEDIA_TYPE)),
        "webp" => Some((InputChannel::Image, WEBP_MEDIA_TYPE)),
        _ => None,
    }
}

/// The media type an original's leading bytes (file signature) identify:
/// `%PDF-`, a zip local file header (DOCX), PNG `\x89PNG\r\n\x1a\n`, JPEG
/// `\xFF\xD8\xFF` or WebP `RIFF....WEBP`; `None` for anything else.
pub fn signature_media_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"%PDF-") {
        Some(PDF_MEDIA_TYPE)
    } else if bytes.starts_with(b"PK\x03\x04") {
        Some(DOCX_MEDIA_TYPE)
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(PNG_MEDIA_TYPE)
    } else if bytes.starts_with(b"\xFF\xD8\xFF") {
        Some(JPEG_MEDIA_TYPE)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some(WEBP_MEDIA_TYPE)
    } else {
        None
    }
}

/// Whether text was cleanly extracted from the original. Unconfirmed
/// materials are never used as AI context or claim evidence; extracted ones
/// carry the position-marked text as their body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExtractionState {
    Unconfirmed,
    Extracted,
}

impl CanonicalEncode for ExtractionState {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Unconfirmed => "Unconfirmed",
            Self::Extracted => "Extracted",
        });
    }
}

/// Why extraction stayed unconfirmed (EXPERIENCE S-05: unclear or failed
/// reads wait for confirmation). The application records the validated
/// outcome of its extraction port; the domain only stores it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExtractionIssue {
    /// Parser error, panic, or a structurally broken original.
    ReadFailed,
    /// The original needs a password.
    Encrypted,
    /// At least one page carries no extractable text (e.g. a scan).
    PageWithoutText,
    /// Too many U+FFFD replacement characters in the extracted text.
    UnreadableText,
    /// The document holds no paragraph text.
    NoText,
    /// A page, size, entry or character limit of the input budget was exceeded.
    LimitExceeded,
    /// Extraction ran past the input budget's time limit.
    TimedOut,
    /// An image's body is a contributor's interpretation, never verified;
    /// the only, and permanent, state of every image original.
    ContributorInterpretation,
}

impl ExtractionIssue {
    /// User-facing reason shown next to 'Extraction unconfirmed'.
    pub fn describe(self) -> &'static str {
        match self {
            Self::ReadFailed => "The original could not be read",
            Self::Encrypted => "The original is encrypted",
            Self::PageWithoutText => "A page has no extractable text",
            Self::UnreadableText => "The extracted text is unreadable",
            Self::NoText => "The document has no paragraph text",
            Self::LimitExceeded => "The original exceeds the extraction limits",
            Self::TimedOut => "Extraction timed out",
            Self::ContributorInterpretation => {
                "Interpretation entered by a contributor; not verified"
            }
        }
    }
}

impl CanonicalEncode for ExtractionIssue {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::ReadFailed => "ReadFailed",
            Self::Encrypted => "Encrypted",
            Self::PageWithoutText => "PageWithoutText",
            Self::UnreadableText => "UnreadableText",
            Self::NoText => "NoText",
            Self::LimitExceeded => "LimitExceeded",
            Self::TimedOut => "TimedOut",
            Self::ContributorInterpretation => "ContributorInterpretation",
        });
    }
}

/// Media type of a PDF original.
pub const PDF_MEDIA_TYPE: &str = "application/pdf";

/// Media type of a DOCX original.
pub const DOCX_MEDIA_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document";

/// Media type of a PNG image original.
pub const PNG_MEDIA_TYPE: &str = "image/png";

/// Media type of a JPEG image original.
pub const JPEG_MEDIA_TYPE: &str = "image/jpeg";

/// Media type of a WebP image original.
pub const WEBP_MEDIA_TYPE: &str = "image/webp";

/// Media types an image original may carry.
pub const IMAGE_MEDIA_TYPES: &[&str] = &[PNG_MEDIA_TYPE, JPEG_MEDIA_TYPE, WEBP_MEDIA_TYPE];

/// Binary original attached to a material; the bytes live in the blob store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialAttachment {
    pub channel: InputChannel,
    pub blob: BlobRef,
    pub media_type: String,
    pub extraction: ExtractionState,
    /// Why extraction stayed unconfirmed; absent when extracted and for
    /// originals recorded before extraction existed. Omitted from canonical
    /// and stored JSON when absent so existing event bytes are unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extraction_issue: Option<ExtractionIssue>,
}

impl MaterialAttachment {
    /// Unconfirmed attachments are excluded from AI context and claim evidence.
    pub fn is_unconfirmed(&self) -> bool {
        self.extraction == ExtractionState::Unconfirmed
    }

    /// Channel, media type, size and extraction outcome agree. An image is
    /// always unconfirmed as a contributor's interpretation; that reason
    /// belongs to images only.
    fn is_valid(&self) -> bool {
        let contributor = self.extraction_issue == Some(ExtractionIssue::ContributorInterpretation);
        self.channel.accepts_media_type(&self.media_type)
            && self.blob.size_bytes > 0
            && match (self.channel, self.extraction) {
                (InputChannel::Image, ExtractionState::Unconfirmed) => contributor,
                (InputChannel::Image, ExtractionState::Extracted) => false,
                (_, ExtractionState::Extracted) => self.extraction_issue.is_none(),
                (_, ExtractionState::Unconfirmed) => !contributor,
            }
    }
}

impl CanonicalEncode for MaterialAttachment {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("blob", &self.blob);
        enc.field("channel", &self.channel);
        enc.field("extraction", &self.extraction);
        enc.field("extraction_issue", &self.extraction_issue);
        enc.field("media_type", self.media_type.as_str());
        enc.finish_map();
    }
}

/// What an offline record (a meeting note, a paper record) holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OfflineKind {
    /// The member's own record with a direct quote; citable as evidence.
    Record,
    /// The recorder's explanation without a quote; never verified.
    Explanation,
    /// The fact that no record exists, with its reason; never evidence.
    Missing,
}

impl OfflineKind {
    /// A recorder explanation and a missing record are never claim
    /// evidence, AI context or shared derivative input.
    pub fn is_unconfirmed(self) -> bool {
        self != Self::Record
    }
}

impl CanonicalEncode for OfflineKind {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Record => "Record",
            Self::Explanation => "Explanation",
            Self::Missing => "Missing",
        });
    }
}

/// An offline record's kind and who took part in which role. The recorder
/// is the registrant and the known time is `authored_at_micros`; the quote,
/// interpretation or missing reason live in marked blocks of the body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfflineRecord {
    pub kind: OfflineKind,
    pub participation_context: ContentRef,
}

impl CanonicalEncode for OfflineRecord {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("kind", &self.kind);
        enc.field("participation_context", &self.participation_context);
        enc.finish_map();
    }
}

/// What kind of external source a connector material was fetched from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectorKind {
    /// A document fetched over HTTP(S) from an allowed web origin.
    Web,
    /// A document read from an allowed Git repository at a pinned commit.
    Git,
    /// A thread or time window read from an allowed Slack channel.
    Slack,
}

impl CanonicalEncode for ConnectorKind {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Web => "Web",
            Self::Git => "Git",
            Self::Slack => "Slack",
        });
    }
}

/// The closed boundary label of an online source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceBoundary {
    PublicWeb,
    ConnectionInternal,
    /// A Slack channel the workspace lists publicly when it was read.
    PublicChannel,
    /// A private Slack channel, or one whose privacy could not be observed.
    PrivateChannel,
}

impl SourceBoundary {
    /// The label S-05 and the preview show.
    pub fn describe(self) -> &'static str {
        match self {
            Self::PublicWeb => "Public web",
            Self::ConnectionInternal => "Connection-internal document",
            Self::PublicChannel => "Public channel",
            Self::PrivateChannel => "Private channel",
        }
    }
}

impl CanonicalEncode for SourceBoundary {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::PublicWeb => "PublicWeb",
            Self::ConnectionInternal => "ConnectionInternal",
            Self::PublicChannel => "PublicChannel",
            Self::PrivateChannel => "PrivateChannel",
        });
    }
}

/// What the version marker of an online document is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectorVersion {
    /// The source's ETag; the marker text is the material's source revision.
    ETag,
    /// No usable ETag: the marker is the SHA-256 of the stored text.
    ContentDigest,
    /// The commit a Git document was read at; the marker text is the commit id.
    GitCommit,
}

impl CanonicalEncode for ConnectorVersion {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::ETag => "ETag",
            Self::ContentDigest => "ContentDigest",
            Self::GitCommit => "GitCommit",
        });
    }
}

/// The format an online document was normalized from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OnlineFormat {
    Markdown,
    PlainText,
    /// The normalized transcript of a chat conversation.
    Conversation,
}

impl OnlineFormat {
    /// The label the preview shows.
    pub fn describe(self) -> &'static str {
        match self {
            Self::Markdown => "Markdown",
            Self::PlainText => "Plain text",
            Self::Conversation => "Conversation transcript",
        }
    }
}

impl CanonicalEncode for OnlineFormat {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Markdown => "Markdown",
            Self::PlainText => "PlainText",
            Self::Conversation => "Conversation",
        });
    }
}

/// Why an online document could not be fetched. A closed vocabulary: the
/// provider's error body, headers and address are never recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectorIssue {
    TimedOut,
    TooLarge,
    UnsupportedFormat,
    AccessDenied,
    NotFound,
    ProviderError,
    RateLimited,
    InvalidResponse,
    /// A recorded material's connection is no longer configured. Only ever
    /// a response sentence: it is never stored (stored events are refused).
    ConnectionNotConfigured,
    /// The connection has no usable credentials: the operator's secret file
    /// is missing or unusable. Recordable: the server observed it and made
    /// no request.
    CredentialsMissing,
    /// The path is a directory, a symbolic link or a submodule, or the host
    /// answered with another path than the requested one.
    NotAFile,
    /// The document is a Git LFS pointer, not the document.
    LfsPointer,
    /// The conversation is a direct or group direct message, which is never
    /// imported. Only ever a response sentence: it is never stored (stored
    /// events are refused).
    DirectConversation,
}

impl ConnectorIssue {
    /// User-facing reason shown next to 'Unconfirmed'.
    pub fn describe(self) -> &'static str {
        match self {
            Self::TimedOut => "The source did not answer in time",
            Self::TooLarge => "The document exceeds the size limit",
            Self::UnsupportedFormat => "The document is not plain text or Markdown",
            Self::AccessDenied => "The source denied access",
            Self::NotFound => "The source has no document at this address",
            Self::RateLimited => "The source asked to slow down",
            Self::ProviderError => "The source could not be reached or reported an error",
            Self::InvalidResponse => "The source sent a response that could not be read",
            Self::ConnectionNotConfigured => "The connection is not configured",
            Self::CredentialsMissing => "The connection has no usable credentials",
            Self::NotAFile => {
                "The path is not a regular file (a directory, symbolic link or submodule)"
            }
            Self::LfsPointer => "The document is stored in Git LFS, which is not supported",
            Self::DirectConversation => "The conversation is a direct message",
        }
    }
}

impl CanonicalEncode for ConnectorIssue {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::TimedOut => "TimedOut",
            Self::TooLarge => "TooLarge",
            Self::UnsupportedFormat => "UnsupportedFormat",
            Self::AccessDenied => "AccessDenied",
            Self::NotFound => "NotFound",
            Self::ProviderError => "ProviderError",
            Self::RateLimited => "RateLimited",
            Self::InvalidResponse => "InvalidResponse",
            Self::ConnectionNotConfigured => "ConnectionNotConfigured",
            Self::CredentialsMissing => "CredentialsMissing",
            Self::NotAFile => "NotAFile",
            Self::LfsPointer => "LfsPointer",
            Self::DirectConversation => "DirectConversation",
        });
    }
}

/// Where a material was fetched from and what was fetched. The fetched text
/// itself lives behind the material's `body` content reference (AD-4); the
/// original address and version marker live in `original_location` and
/// `source_revision`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorSource {
    pub kind: ConnectorKind,
    /// The operator's connection id at registration time.
    pub connection: String,
    /// The connection's label at registration time, frozen as content.
    pub provider: ContentRef,
    pub boundary: SourceBoundary,
    pub collected_at_micros: i64,
    pub version: Option<ConnectorVersion>,
    pub format: Option<OnlineFormat>,
    /// SHA-256 of the stored normalized text.
    pub body_sha256: Option<ContentDigest>,
    /// Why the fetch failed; present exactly for an unconfirmed material.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<ConnectorIssue>,
    /// The version marker text (the ETag or `sha256:<hex>`) of a document
    /// fetched again; only a revision's source carries it, a registration
    /// keeps its marker in `source_revision`. Omitted from canonical and
    /// stored JSON when absent so existing bytes are unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<ContentRef>,
    /// The connector scope grant that permitted this fetch (11.4); `None`
    /// only on a material recorded before scopes existed, which then counts
    /// as revoked. Omitted from canonical and stored JSON when absent so
    /// existing bytes are unchanged; never the nil id when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grant: Option<Uuid>,
    /// The repository reference and pinned commit of a Git document; present
    /// exactly for [`ConnectorKind::Git`]. Omitted from canonical and stored
    /// JSON when absent so existing bytes are unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<GitSource>,
    /// The scope and counts of a conversation; present exactly for
    /// [`ConnectorKind::Slack`]. Omitted from canonical and stored JSON when
    /// absent so existing bytes are unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<ConversationSource>,
}

/// A git object id: 40 (SHA-1) or 64 (SHA-256) lowercase hexadecimal digits.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct GitObjectId(String);

impl GitObjectId {
    /// A full id in any letter case, normalized to lowercase; abbreviations
    /// and anything that is not hexadecimal are `None`.
    pub fn parse(text: &str) -> Option<Self> {
        let valid = matches!(text.len(), 40 | 64) && text.bytes().all(|b| b.is_ascii_hexdigit());
        valid.then(|| Self(text.to_ascii_lowercase()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for GitObjectId {
    type Error = &'static str;

    /// Stored ids are already normalized: an uppercase one is corrupt. The
    /// error never carries the stored text.
    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(&text)
            .filter(|id| id.0 == text)
            .ok_or("a git object id is invalid")
    }
}

impl From<GitObjectId> for String {
    fn from(id: GitObjectId) -> Self {
        id.0
    }
}

impl CanonicalEncode for GitObjectId {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_str(&self.0);
    }
}

/// What the member asked for: the name of a branch or tag (content, AD-4)
/// or a full commit id. A branch is the ref later versions are tracked on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GitReference {
    Branch(ContentRef),
    Tag(ContentRef),
    Commit(GitObjectId),
}

impl GitReference {
    fn is_valid(&self) -> bool {
        match self {
            Self::Branch(name) | Self::Tag(name) => name.version >= 1,
            Self::Commit(_) => true,
        }
    }
}

impl CanonicalEncode for GitReference {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        match self {
            Self::Branch(name) => {
                enc.field("kind", "Branch");
                enc.field("name", name);
            }
            Self::Tag(name) => {
                enc.field("kind", "Tag");
                enc.field("name", name);
            }
            Self::Commit(commit) => {
                enc.field("commit", commit);
                enc.field("kind", "Commit");
            }
        }
        enc.finish_map();
    }
}

/// The commit a Git document was read at and the blob it carried there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitPin {
    pub commit: GitObjectId,
    pub blob: GitObjectId,
    /// The commit's committer date.
    pub committed_at_micros: i64,
}

impl CanonicalEncode for GitPin {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("blob", &self.blob);
        enc.field("commit", &self.commit);
        enc.field("committed_at_micros", &self.committed_at_micros);
        enc.finish_map();
    }
}

/// The Git part of a [`ConnectorSource`]. The pin is absent exactly when the
/// source carries an issue: nothing was read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitSource {
    pub reference: GitReference,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin: Option<GitPin>,
}

impl CanonicalEncode for GitSource {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("pin", &self.pin);
        enc.field("reference", &self.reference);
        enc.finish_map();
    }
}

/// The `original_location` text of a Git document: `{owner}/{name}:{path}`.
/// A repository has exactly two segments and a path never holds `:`, so the
/// first `:` splits it.
pub fn git_location_body(repository: &str, path: &str) -> String {
    format!("{repository}:{path}")
}

/// The repository and path of [`git_location_body`] text.
pub fn parse_git_location(location: &str) -> Option<(&str, &str)> {
    location.split_once(':').filter(|(repository, path)| {
        crate::connector::git_repository_is_valid(repository)
            && crate::connector::git_path_is_valid(path)
    })
}

/// The format a Git document's path extension names (case-insensitive):
/// `.md` and `.markdown` are Markdown, `.txt` is plain text.
pub fn git_format_for_path(path: &str) -> Option<OnlineFormat> {
    let (_, extension) = path.rsplit_once('.')?;
    match extension.to_ascii_lowercase().as_str() {
        "md" | "markdown" => Some(OnlineFormat::Markdown),
        "txt" => Some(OnlineFormat::PlainText),
        _ => None,
    }
}

/// What a conversation material covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConversationUnit {
    /// One thread: its first message and every reply.
    Thread,
    /// The top-level messages of a channel inside a time window.
    Window,
}

impl CanonicalEncode for ConversationUnit {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Thread => "Thread",
            Self::Window => "Window",
        });
    }
}

/// The conversation part of a [`ConnectorSource`]. A source that carries an
/// issue read nothing: its counts are zero but its scope is kept, so the
/// same range can be fetched again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationSource {
    pub unit: ConversationUnit,
    /// The scope body ([`ConversationScope::to_body`], content): the only
    /// record of exactly which range a refresh fetches again.
    pub scope: ContentRef,
    /// The scope as a sentence members read (content).
    pub label: ContentRef,
    pub messages: u32,
    pub speakers: u32,
}

impl CanonicalEncode for ConversationSource {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("label", &self.label);
        enc.field("messages", &self.messages);
        enc.field("scope", &self.scope);
        enc.field("speakers", &self.speakers);
        enc.field("unit", &self.unit);
        enc.finish_map();
    }
}

/// First line of a thread scope body.
pub const SLACK_THREAD_SCOPE_HEADER: &str = "slack-thread-v1";
/// First line of a time-window scope body.
pub const SLACK_WINDOW_SCOPE_HEADER: &str = "slack-window-v1";

/// Whether `text` is a Slack message timestamp: ten digits, a dot, six
/// digits.
pub fn slack_ts_is_valid(text: &str) -> bool {
    text.split_once('.').is_some_and(|(seconds, micros)| {
        seconds.len() == 10
            && micros.len() == 6
            && seconds
                .bytes()
                .chain(micros.bytes())
                .all(|b| b.is_ascii_digit())
    })
}

/// The range a conversation material covers, as the scope body stores it.
/// The channel id is the provider's own reference, never a person's id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConversationScope {
    /// The thread whose first message has timestamp `root`.
    Thread { channel: String, root: String },
    /// Top-level messages from `from_micros` (inclusive) to `to_micros`.
    Window {
        channel: String,
        from_micros: i64,
        to_micros: i64,
    },
}

impl ConversationScope {
    /// Whether every part has its documented syntax and a window ends after
    /// it starts. The one check shared by parsing and by callers that build
    /// a scope from input.
    pub fn is_valid(&self) -> bool {
        match self {
            Self::Thread { channel, root } => {
                crate::connector::slack_channel_id_is_valid(channel) && slack_ts_is_valid(root)
            }
            Self::Window {
                channel,
                from_micros,
                to_micros,
            } => {
                crate::connector::slack_channel_id_is_valid(channel)
                    && *from_micros > 0
                    && to_micros > from_micros
            }
        }
    }

    pub fn unit(&self) -> ConversationUnit {
        match self {
            Self::Thread { .. } => ConversationUnit::Thread,
            Self::Window { .. } => ConversationUnit::Window,
        }
    }

    pub fn channel(&self) -> &str {
        match self {
            Self::Thread { channel, .. } | Self::Window { channel, .. } => channel,
        }
    }

    /// `slack-thread-v1\n{channel}\n{root}` or
    /// `slack-window-v1\n{channel}\n{from_micros}\n{to_micros}`, no trailing
    /// newline.
    pub fn to_body(&self) -> String {
        match self {
            Self::Thread { channel, root } => {
                format!("{SLACK_THREAD_SCOPE_HEADER}\n{channel}\n{root}")
            }
            Self::Window {
                channel,
                from_micros,
                to_micros,
            } => format!("{SLACK_WINDOW_SCOPE_HEADER}\n{channel}\n{from_micros}\n{to_micros}"),
        }
    }

    /// Reads a stored body; anything but the exact canonical form is `None`.
    pub fn parse_body(body: &str) -> Option<Self> {
        fn micros(text: &str) -> Option<i64> {
            let value: i64 = text.parse().ok()?;
            (value.to_string() == text).then_some(value)
        }
        let mut lines = body.split('\n');
        let scope = match lines.next()? {
            SLACK_THREAD_SCOPE_HEADER => Self::Thread {
                channel: lines.next()?.to_owned(),
                root: lines.next()?.to_owned(),
            },
            SLACK_WINDOW_SCOPE_HEADER => Self::Window {
                channel: lines.next()?.to_owned(),
                from_micros: micros(lines.next()?)?,
                to_micros: micros(lines.next()?)?,
            },
            _ => return None,
        };
        (lines.next().is_none() && scope.is_valid()).then_some(scope)
    }
}

/// The longest accepted connection id.
pub const CONNECTION_ID_MAX_CHARS: usize = 40;

/// A connection id: lowercase letters, digits and inner hyphens.
pub fn connection_id_is_valid(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= CONNECTION_ID_MAX_CHARS
        && !id.starts_with('-')
        && !id.ends_with('-')
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl ConnectorSource {
    /// The fields every stored source needs, fetched or not.
    fn identity_is_valid(&self) -> bool {
        connection_id_is_valid(&self.connection)
            && self.provider.version >= 1
            && self.collected_at_micros > 0
            && self.grant != Some(Uuid::nil())
            && self.kind_is_valid()
    }

    /// `kind == Git` exactly when `git` is present and `kind == Slack`
    /// exactly when `conversation` is. A Git source is connection-internal,
    /// its version (when it has one) is the commit, and its pin is present
    /// exactly when nothing failed. A conversation source is a channel's,
    /// versioned by content digest, with counts exactly when it was read; an
    /// unread one assumes the stricter boundary.
    fn kind_is_valid(&self) -> bool {
        if self.format == Some(OnlineFormat::Conversation) && self.kind != ConnectorKind::Slack {
            return false;
        }
        match (self.kind, &self.git, &self.conversation) {
            (ConnectorKind::Web, None, None) => {
                matches!(
                    self.boundary,
                    SourceBoundary::PublicWeb | SourceBoundary::ConnectionInternal
                ) && self.version != Some(ConnectorVersion::GitCommit)
            }
            (ConnectorKind::Git, Some(git), None) => {
                self.boundary == SourceBoundary::ConnectionInternal
                    && matches!(self.version, None | Some(ConnectorVersion::GitCommit))
                    && git.reference.is_valid()
                    && self.issue.is_none() == git.pin.is_some()
                    && git.pin.as_ref().is_none_or(|pin| {
                        pin.committed_at_micros > 0
                            // One object-id algorithm per pin, and a pinned
                            // commit reference is the commit itself.
                            && pin.commit.as_str().len() == pin.blob.as_str().len()
                            && match &git.reference {
                                GitReference::Commit(requested) => *requested == pin.commit,
                                _ => true,
                            }
                    })
            }
            (ConnectorKind::Slack, None, Some(conversation)) => {
                conversation.scope.version >= 1
                    && conversation.label.version >= 1
                    && matches!(self.version, None | Some(ConnectorVersion::ContentDigest))
                    && match self.issue {
                        None => {
                            self.format == Some(OnlineFormat::Conversation)
                                && matches!(
                                    self.boundary,
                                    SourceBoundary::PublicChannel | SourceBoundary::PrivateChannel
                                )
                                && conversation.messages >= 1
                                && conversation.speakers >= 1
                                && conversation.speakers <= conversation.messages
                        }
                        Some(_) => {
                            self.boundary == SourceBoundary::PrivateChannel
                                && conversation.messages == 0
                                && conversation.speakers == 0
                        }
                    }
            }
            _ => false,
        }
    }

    /// Whether this source, a later version of the document `registered`
    /// registered, keeps what registration fixed: the kind, the connection,
    /// (for Git) the branch, tag or commit reference and (for a
    /// conversation) the unit and the stored scope. The one comparison
    /// shared by the revise command and the replay of a stored revision.
    pub fn keeps_registration_of(&self, registered: &ConnectorSource) -> bool {
        self.kind == registered.kind
            && self.connection == registered.connection
            && self.git.as_ref().map(|git| &git.reference)
                == registered.git.as_ref().map(|git| &git.reference)
            && self
                .conversation
                .as_ref()
                .map(|conversation| (conversation.unit, &conversation.scope))
                == registered
                    .conversation
                    .as_ref()
                    .map(|conversation| (conversation.unit, &conversation.scope))
    }

    /// A source of a document that was fetched, without the version marker
    /// placement that differs between a registration and a revision.
    fn is_fetched(&self) -> bool {
        self.identity_is_valid()
            && self.issue.is_none()
            && self.body_sha256.is_some()
            && self.version.is_some()
            && self.format.is_some()
    }

    /// A source a new version of an online material may carry (a failed
    /// fetch never makes a version): fetched, with its own version marker.
    pub fn is_fetched_revision(&self) -> bool {
        self.is_fetched()
            && self
                .revision
                .as_ref()
                .is_some_and(|marker| marker.version >= 1)
    }
}

impl CanonicalEncode for ConnectorSource {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("body_sha256", &self.body_sha256);
        enc.field("boundary", &self.boundary);
        enc.field("collected_at_micros", &self.collected_at_micros);
        enc.field("connection", self.connection.as_str());
        enc.field("conversation", &self.conversation);
        enc.field("format", &self.format);
        enc.field("git", &self.git);
        enc.field("grant", &self.grant);
        enc.field("issue", &self.issue);
        enc.field("kind", &self.kind);
        enc.field("provider", &self.provider);
        enc.field("revision", &self.revision);
        enc.field("version", &self.version);
        enc.finish_map();
    }
}

/// Whether one material version is excluded as claim evidence, AI context
/// and shared derivative input: its original's extraction is unconfirmed, it
/// is an offline explanation or missing record, or its online source could
/// not be fetched. An offline record's text is what its recorder entered; an
/// original attached to a correction of it is never extracted, so only the
/// record's kind decides.
pub fn version_is_unconfirmed(
    attachment: Option<&MaterialAttachment>,
    offline: Option<&OfflineRecord>,
    connector: Option<&ConnectorSource>,
) -> bool {
    let original_unconfirmed = match offline {
        Some(record) => record.kind.is_unconfirmed(),
        None => attachment.is_some_and(MaterialAttachment::is_unconfirmed),
    };
    original_unconfirmed || connector.is_some_and(|source| source.issue.is_some())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "MaterialRegisteredRaw")]
pub struct MaterialRegistered {
    pub schema_version: u32,
    pub material_id: Uuid,
    pub topic_id: Uuid,
    pub title: ContentRef,
    pub body: ContentRef,
    pub original_location: Option<ContentRef>,
    pub source_revision: Option<ContentRef>,
    pub authored_at_micros: Option<i64>,
    pub audience: MaterialAudience,
    pub registered_by: Uuid,
    /// Absent for Markdown materials; omitted from canonical and stored JSON
    /// when absent so existing event bytes are unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment: Option<MaterialAttachment>,
    /// Present only for an offline record; omitted from canonical and stored
    /// JSON when absent so existing event bytes are unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offline: Option<OfflineRecord>,
    /// Present only for an online material; omitted from canonical and
    /// stored JSON when absent so existing event bytes are unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connector: Option<ConnectorSource>,
}

/// The fixed decode error of a stored online source that fails the domain's
/// consistency check; it never carries a stored value.
const INCONSISTENT_CONNECTOR: &str = "an online material record is inconsistent";

/// The stored shape of [`MaterialRegistered`]. Decoding goes through it so a
/// stored online source that fails [`MaterialRegistered::connector_is_consistent`]
/// is a decode error, which makes the topic read `Unavailable`.
#[derive(Deserialize)]
struct MaterialRegisteredRaw {
    schema_version: u32,
    material_id: Uuid,
    topic_id: Uuid,
    title: ContentRef,
    body: ContentRef,
    original_location: Option<ContentRef>,
    source_revision: Option<ContentRef>,
    authored_at_micros: Option<i64>,
    audience: MaterialAudience,
    registered_by: Uuid,
    #[serde(default)]
    attachment: Option<MaterialAttachment>,
    #[serde(default)]
    offline: Option<OfflineRecord>,
    #[serde(default)]
    connector: Option<ConnectorSource>,
}

impl TryFrom<MaterialRegisteredRaw> for MaterialRegistered {
    type Error = &'static str;

    fn try_from(raw: MaterialRegisteredRaw) -> Result<Self, Self::Error> {
        let event = Self {
            schema_version: raw.schema_version,
            material_id: raw.material_id,
            topic_id: raw.topic_id,
            title: raw.title,
            body: raw.body,
            original_location: raw.original_location,
            source_revision: raw.source_revision,
            authored_at_micros: raw.authored_at_micros,
            audience: raw.audience,
            registered_by: raw.registered_by,
            attachment: raw.attachment,
            offline: raw.offline,
            connector: raw.connector,
        };
        if event.connector_is_consistent() {
            Ok(event)
        } else {
            Err(INCONSISTENT_CONNECTOR)
        }
    }
}

impl MaterialRegistered {
    /// Whether the first version is excluded as AI context and claim evidence.
    pub fn is_unconfirmed(&self) -> bool {
        version_is_unconfirmed(
            self.attachment.as_ref(),
            self.offline.as_ref(),
            self.connector.as_ref(),
        )
    }

    /// The one consistency check for an online source, shared by `decide`
    /// and every read of a stored event. A material without a connector is
    /// always consistent.
    pub fn connector_is_consistent(&self) -> bool {
        let Some(connector) = &self.connector else {
            return true;
        };
        let located = self
            .original_location
            .as_ref()
            .is_some_and(|location| location.version >= 1);
        let outcome_ok = match connector.issue {
            None => {
                connector.body_sha256.is_some()
                    && connector.version.is_some()
                    && connector.format.is_some()
                    && self.source_revision.is_some()
            }
            // `ConnectionNotConfigured` and `DirectConversation` are response
            // sentences only; a stored one is corrupt.
            Some(issue) => {
                !matches!(
                    issue,
                    ConnectorIssue::ConnectionNotConfigured | ConnectorIssue::DirectConversation
                ) && connector.body_sha256.is_none()
                    && connector.version.is_none()
                    && connector.format.is_none()
                    && self.source_revision.is_none()
            }
        };
        self.attachment.is_none()
            && self.offline.is_none()
            && self.audience == MaterialAudience::Registrant
            && located
            && self.authored_at_micros.is_none()
            && connector.identity_is_valid()
            && connector.revision.is_none()
            && outcome_ok
    }
}

impl CanonicalEncode for MaterialRegistered {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("attachment", &self.attachment);
        enc.field("audience", &self.audience);
        enc.field("authored_at_micros", &self.authored_at_micros);
        enc.field("body", &self.body);
        enc.field("connector", &self.connector);
        enc.field("material_id", &self.material_id);
        enc.field("offline", &self.offline);
        enc.field("original_location", &self.original_location);
        enc.field("registered_by", &self.registered_by);
        enc.field("schema_version", &self.schema_version);
        enc.field("source_revision", &self.source_revision);
        enc.field("title", &self.title);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisterMaterial {
    pub material_id: Uuid,
    pub topic_id: Uuid,
    pub title: ContentRef,
    pub body: ContentRef,
    pub original_location: Option<ContentRef>,
    pub source_revision: Option<ContentRef>,
    pub authored_at_micros: Option<i64>,
    pub audience: MaterialAudience,
    pub registered_by: Uuid,
    pub attachment: Option<MaterialAttachment>,
    /// An offline record is registered without an attachment; its original
    /// is attached to a later version.
    pub offline: Option<OfflineRecord>,
    /// An online material is always registrant-only, has no attachment and
    /// records where and when it was fetched.
    pub connector: Option<ConnectorSource>,
}

/// Whether the commit a Git document was reviewed at can still be reached
/// from the branch the document is tracked on. It is a fact about the source
/// only: the stored copy, the citations and what the topic derived from it
/// stay as they were whatever the source says.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReviewedAtSource {
    #[default]
    Reachable,
    Unavailable,
}

impl CanonicalEncode for ReviewedAtSource {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Reachable => "Reachable",
            Self::Unavailable => "Unavailable",
        });
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MaterialState {
    pub material: Option<MaterialRegistered>,
    pub version: u64,
    pub body: Option<ContentRef>,
    /// The current version's original; `None` for Markdown materials.
    pub attachment: Option<MaterialAttachment>,
    /// The current version's online source; `None` for other channels.
    pub connector: Option<ConnectorSource>,
    pub withdrawn: bool,
    /// The first deletion request of the original text. It is not a revision:
    /// `version` and `body` stay what the last registration or revision set.
    pub deletion_requested: Option<MaterialDeletionRequested>,
    pub access_lost_by: std::collections::BTreeSet<Uuid>,
    /// The digest of the most recently recorded state of the online source:
    /// the registration, an adoption or a revision, or an observation,
    /// whichever came last. A fetch whose digest equals it records nothing.
    pub known_upstream: Option<ContentDigest>,
    /// The latest observation after the current version, present only while
    /// its digest differs from the current version's.
    pub pending_upstream: Option<MaterialUpstreamChanged>,
    /// Whether the reviewed commit of a Git document was last seen on the
    /// tracked branch; every registration and revision reviews the commit it
    /// pins, which is reachable then.
    pub known_reviewed: ReviewedAtSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceError {
    AlreadyRegistered,
    ConnectorRevision,
    InvalidConnectorSource,
    ChannelChanged,
    InvalidAttachment,
    InvalidContentReference,
    InvalidOfflineRecord,
    NotRegistered,
    MissingRecordRevision,
    RevisionDenied,
    VersionMismatch,
    Withdrawn,
    WithdrawalDenied,
    AccessLossAlreadyRecorded,
    DeletionAlreadyRequested,
}
impl core::fmt::Display for SourceError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::AlreadyRegistered => "material already registered",
            Self::ChannelChanged => "a new version must keep the input channel of the material",
            Self::InvalidAttachment => {
                "an attachment needs a non-empty original whose media type matches its channel"
            }
            Self::InvalidOfflineRecord => {
                "an offline record is registered without an attachment; attach its original to a corrected version"
            }
            Self::NotRegistered => "material not registered",
            Self::MissingRecordRevision => {
                "A missing record cannot be revised; register a new record"
            }
            Self::RevisionDenied => "only the registrant may revise a material",
            Self::VersionMismatch => "material version does not match",
            Self::Withdrawn => "Withdrawn material cannot be revised or withdrawn again",
            Self::WithdrawalDenied => "Only the registrant can withdraw this material",
            Self::AccessLossAlreadyRecorded => {
                "You have already reported original location access loss"
            }
            Self::DeletionAlreadyRequested => "deletion of this material is already requested",
            Self::InvalidContentReference => {
                "material content references require a positive version"
            }
            Self::ConnectorRevision => "Online material changes only through its source",
            Self::InvalidConnectorSource => {
                "an online material needs a consistent source record and stays with its registrant"
            }
        })
    }
}
impl std::error::Error for SourceError {}

pub fn decide(
    state: &MaterialState,
    command: RegisterMaterial,
) -> Result<MaterialRegistered, SourceError> {
    if state.material.is_some() {
        return Err(SourceError::AlreadyRegistered);
    }
    if command.title.version == 0
        || command.body.version == 0
        || command
            .original_location
            .as_ref()
            .is_some_and(|r| r.version == 0)
        || command
            .source_revision
            .as_ref()
            .is_some_and(|r| r.version == 0)
        || command
            .offline
            .as_ref()
            .is_some_and(|r| r.participation_context.version == 0)
    {
        return Err(SourceError::InvalidContentReference);
    }
    if command.offline.is_some() && command.attachment.is_some() {
        return Err(SourceError::InvalidOfflineRecord);
    }
    if command
        .attachment
        .as_ref()
        .is_some_and(|attachment| !attachment.is_valid())
    {
        return Err(SourceError::InvalidAttachment);
    }
    let event = MaterialRegistered {
        schema_version: 1,
        material_id: command.material_id,
        topic_id: command.topic_id,
        title: command.title,
        body: command.body,
        original_location: command.original_location,
        source_revision: command.source_revision,
        authored_at_micros: command.authored_at_micros,
        audience: command.audience,
        registered_by: command.registered_by,
        attachment: command.attachment,
        offline: command.offline,
        connector: command.connector,
    };
    if !event.connector_is_consistent() {
        return Err(SourceError::InvalidConnectorSource);
    }
    Ok(event)
}
pub fn evolve(state: &mut MaterialState, event: &crate::DomainEvent) {
    match event {
        crate::DomainEvent::MaterialRegistered(material) => {
            state.material = Some(material.clone());
            state.version = 1;
            state.body = Some(material.body.clone());
            state.attachment = material.attachment.clone();
            state.connector = material.connector.clone();
            state.known_upstream = material
                .connector
                .as_ref()
                .and_then(|source| source.body_sha256);
            state.pending_upstream = None;
            state.known_reviewed = ReviewedAtSource::Reachable;
        }
        crate::DomainEvent::MaterialRevised(revision)
            if state.material.as_ref().is_some_and(|m| {
                m.material_id == revision.material_id && m.topic_id == revision.topic_id
            }) =>
        {
            state.version = revision.version;
            state.body = Some(revision.body.clone());
            state.attachment = revision.attachment.clone();
            state.connector = revision.connector.clone();
            state.known_upstream = revision
                .connector
                .as_ref()
                .and_then(|source| source.body_sha256);
            state.pending_upstream = None;
            state.known_reviewed = ReviewedAtSource::Reachable;
        }
        crate::DomainEvent::MaterialUpstreamChanged(event)
            if state.material.as_ref().is_some_and(|m| {
                m.material_id == event.material_id && m.topic_id == event.topic_id
            }) =>
        {
            let current = state
                .connector
                .as_ref()
                .and_then(|source| source.body_sha256.as_ref());
            state.pending_upstream = if current == event.connector.body_sha256.as_ref() {
                None
            } else {
                Some(event.clone())
            };
            state.known_upstream = event.connector.body_sha256;
            if let Some(reviewed) = event.reviewed_at_source {
                state.known_reviewed = reviewed;
            }
        }
        crate::DomainEvent::MaterialWithdrawn(event)
            if state.material.as_ref().is_some_and(|m| {
                m.material_id == event.material_id && m.topic_id == event.topic_id
            }) =>
        {
            state.withdrawn = true;
        }
        crate::DomainEvent::MaterialDeletionRequested(event)
            if state.material.as_ref().is_some_and(|m| {
                m.material_id == event.material_id && m.topic_id == event.topic_id
            }) =>
        {
            state
                .deletion_requested
                .get_or_insert_with(|| event.clone());
        }
        crate::DomainEvent::MaterialAccessLost(event)
            if state.material.as_ref().is_some_and(|m| {
                m.material_id == event.material_id && m.topic_id == event.topic_id
            }) =>
        {
            state.access_lost_by.insert(event.reported_by);
        }
        crate::DomainEvent::MaterialAccessRestored(event)
            if state.material.as_ref().is_some_and(|m| {
                m.material_id == event.material_id && m.topic_id == event.topic_id
            }) =>
        {
            state.access_lost_by.remove(&event.restored_by);
        }
        _ => {}
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "MaterialRevisedRaw")]
pub struct MaterialRevised {
    pub schema_version: u32,
    pub material_id: Uuid,
    pub topic_id: Uuid,
    pub version: u64,
    pub body: ContentRef,
    pub reason: ContentRef,
    pub revised_by: Uuid,
    /// The new version's original for a non-Markdown material; omitted from
    /// canonical and stored JSON when absent so existing bytes are unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment: Option<MaterialAttachment>,
    /// The source of a document fetched again, for an online material only;
    /// omitted from canonical and stored JSON when absent so existing bytes
    /// are unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connector: Option<ConnectorSource>,
}

impl MaterialRevised {
    /// A revision's online source is always a fetched document's and has no
    /// attachment beside it; shared by `decide_revise_material` and every
    /// read of a stored event.
    pub fn connector_is_consistent(&self) -> bool {
        self.connector
            .as_ref()
            .is_none_or(|source| self.attachment.is_none() && source.is_fetched_revision())
    }
}

/// The stored shape of [`MaterialRevised`]; see [`MaterialRegisteredRaw`].
#[derive(Deserialize)]
struct MaterialRevisedRaw {
    schema_version: u32,
    material_id: Uuid,
    topic_id: Uuid,
    version: u64,
    body: ContentRef,
    reason: ContentRef,
    revised_by: Uuid,
    #[serde(default)]
    attachment: Option<MaterialAttachment>,
    #[serde(default)]
    connector: Option<ConnectorSource>,
}

impl TryFrom<MaterialRevisedRaw> for MaterialRevised {
    type Error = &'static str;

    fn try_from(raw: MaterialRevisedRaw) -> Result<Self, Self::Error> {
        let event = Self {
            schema_version: raw.schema_version,
            material_id: raw.material_id,
            topic_id: raw.topic_id,
            version: raw.version,
            body: raw.body,
            reason: raw.reason,
            revised_by: raw.revised_by,
            attachment: raw.attachment,
            connector: raw.connector,
        };
        if event.connector_is_consistent() {
            Ok(event)
        } else {
            Err(INCONSISTENT_CONNECTOR)
        }
    }
}

impl CanonicalEncode for MaterialRevised {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("attachment", &self.attachment);
        enc.field("connector", &self.connector);
        enc.field("body", &self.body);
        enc.field("material_id", &self.material_id);
        enc.field("reason", &self.reason);
        enc.field("revised_by", &self.revised_by);
        enc.field("schema_version", &self.schema_version);
        enc.field("topic_id", &self.topic_id);
        enc.field("version", &self.version);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviseMaterial {
    pub material_id: Uuid,
    pub topic_id: Uuid,
    pub version: u64,
    pub body: ContentRef,
    pub reason: ContentRef,
    pub revised_by: Uuid,
    /// Required for, and only for, a material whose current version has an
    /// original; it must keep the material's channel. A correction of an
    /// offline record may attach an original of any channel, or none.
    pub attachment: Option<MaterialAttachment>,
    /// Required for, and only for, a revision of an online material: the
    /// source of the document fetched again (same kind and connection, no
    /// issue).
    pub connector: Option<ConnectorSource>,
}

pub fn decide_revise_material(
    state: &MaterialState,
    command: ReviseMaterial,
) -> Result<MaterialRevised, SourceError> {
    let material = state.material.as_ref().ok_or(SourceError::NotRegistered)?;
    if material.material_id != command.material_id || material.topic_id != command.topic_id {
        return Err(SourceError::NotRegistered);
    }
    if state.withdrawn {
        return Err(SourceError::Withdrawn);
    }
    // A missing-record marker stays its own history; a direct record or a
    // recorder explanation is corrected as a new version of the same material.
    if material
        .offline
        .as_ref()
        .is_some_and(|record| record.kind == OfflineKind::Missing)
    {
        return Err(SourceError::MissingRecordRevision);
    }
    match (&material.connector, &command.connector) {
        (Some(_), None) => return Err(SourceError::ConnectorRevision),
        (None, Some(_)) => return Err(SourceError::ChannelChanged),
        (Some(current), Some(next)) => {
            if !next.is_fetched_revision() || !next.keeps_registration_of(current) {
                return Err(SourceError::InvalidConnectorSource);
            }
        }
        (None, None) => {}
    }
    if material.registered_by != command.revised_by {
        return Err(SourceError::RevisionDenied);
    }
    let version = state
        .version
        .checked_add(1)
        .ok_or(SourceError::VersionMismatch)?;
    if command.version != state.version || command.version == 0 {
        return Err(SourceError::VersionMismatch);
    }
    if command.body.version == 0 || command.reason.version == 0 {
        return Err(SourceError::InvalidContentReference);
    }
    if material.offline.is_some() {
        // A correction of an offline record may attach its original (a scan,
        // a photo) in any channel, or none.
        if command
            .attachment
            .as_ref()
            .is_some_and(|attachment| !attachment.is_valid())
        {
            return Err(SourceError::InvalidAttachment);
        }
    } else {
        match (&state.attachment, &command.attachment) {
            (None, None) => {}
            (Some(current), Some(next)) if current.channel == next.channel => {
                if !next.is_valid() {
                    return Err(SourceError::InvalidAttachment);
                }
            }
            _ => return Err(SourceError::ChannelChanged),
        }
    }
    Ok(MaterialRevised {
        schema_version: 1,
        material_id: command.material_id,
        topic_id: command.topic_id,
        version,
        body: command.body,
        reason: command.reason,
        revised_by: command.revised_by,
        attachment: command.attachment,
        connector: command.connector,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialWithdrawn {
    pub schema_version: u32,
    pub material_id: Uuid,
    pub topic_id: Uuid,
    pub withdrawn_by: Uuid,
    pub reason: ContentRef,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialAccessLost {
    pub schema_version: u32,
    pub material_id: Uuid,
    pub topic_id: Uuid,
    pub reported_by: Uuid,
    pub reason: ContentRef,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WithdrawMaterial {
    pub material_id: Uuid,
    pub topic_id: Uuid,
    pub withdrawn_by: Uuid,
    pub reason: ContentRef,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportMaterialAccessLost {
    pub material_id: Uuid,
    pub topic_id: Uuid,
    pub reported_by: Uuid,
    pub reason: ContentRef,
}
impl CanonicalEncode for MaterialWithdrawn {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("material_id", &self.material_id);
        enc.field("reason", &self.reason);
        enc.field("schema_version", &self.schema_version);
        enc.field("topic_id", &self.topic_id);
        enc.field("withdrawn_by", &self.withdrawn_by);
        enc.finish_map();
    }
}
impl CanonicalEncode for MaterialAccessLost {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("material_id", &self.material_id);
        enc.field("reason", &self.reason);
        enc.field("reported_by", &self.reported_by);
        enc.field("schema_version", &self.schema_version);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

/// An online document found, by a fetch the registrant asked for, to differ
/// from the version the topic uses, or a Git document whose reviewed commit
/// is no longer (or again) on the tracked branch. It is an observation of
/// the outside world, not a cause: it never advances the topic or starts a
/// review, and its body stays registrant-only until the registrant adopts
/// it. The marker of the observed document is `connector.revision`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "MaterialUpstreamChangedRaw")]
pub struct MaterialUpstreamChanged {
    pub schema_version: u32,
    pub material_id: Uuid,
    pub topic_id: Uuid,
    pub observed_by: Uuid,
    /// The material version that was current when the source was compared.
    pub compared_version: u64,
    pub body: ContentRef,
    pub connector: ConnectorSource,
    /// The reviewed commit's state the pass found; every Git observation
    /// carries it, a web observation never does. Omitted from stored JSON
    /// when absent so existing bytes are unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed_at_source: Option<ReviewedAtSource>,
}

impl MaterialUpstreamChanged {
    /// What every stored observation must satisfy by itself: it names a
    /// compared version and a stored body, and its source is a fetched
    /// document with its own version marker. Relations to the material
    /// stream are checked where that stream is folded.
    pub fn is_intrinsically_valid(&self) -> bool {
        self.compared_version >= 1
            && self.body.version >= 1
            && self.connector.is_fetched_revision()
            && match &self.connector.git {
                // A tracked document's later versions are found on its branch.
                Some(git) => {
                    matches!(git.reference, GitReference::Branch(_))
                        && self.reviewed_at_source.is_some()
                }
                None => self.reviewed_at_source.is_none(),
            }
    }
}

/// The stored shape of [`MaterialUpstreamChanged`]; see [`MaterialRegisteredRaw`].
#[derive(Deserialize)]
struct MaterialUpstreamChangedRaw {
    schema_version: u32,
    material_id: Uuid,
    topic_id: Uuid,
    observed_by: Uuid,
    compared_version: u64,
    body: ContentRef,
    connector: ConnectorSource,
    #[serde(default)]
    reviewed_at_source: Option<ReviewedAtSource>,
}

impl TryFrom<MaterialUpstreamChangedRaw> for MaterialUpstreamChanged {
    type Error = &'static str;

    fn try_from(raw: MaterialUpstreamChangedRaw) -> Result<Self, Self::Error> {
        let event = Self {
            schema_version: raw.schema_version,
            material_id: raw.material_id,
            topic_id: raw.topic_id,
            observed_by: raw.observed_by,
            compared_version: raw.compared_version,
            body: raw.body,
            connector: raw.connector,
            reviewed_at_source: raw.reviewed_at_source,
        };
        if event.is_intrinsically_valid() {
            Ok(event)
        } else {
            Err(INCONSISTENT_CONNECTOR)
        }
    }
}

impl CanonicalEncode for MaterialUpstreamChanged {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("body", &self.body);
        enc.field("compared_version", &self.compared_version);
        enc.field("connector", &self.connector);
        enc.field("material_id", &self.material_id);
        enc.field("observed_by", &self.observed_by);
        enc.field("reviewed_at_source", &self.reviewed_at_source);
        enc.field("schema_version", &self.schema_version);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

/// The source gave access again, closing the restoring reporter's own open
/// access loss. It is not a cause: what the loss excluded or marked stays
/// decided by the facts that were recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialAccessRestored {
    pub schema_version: u32,
    pub material_id: Uuid,
    pub topic_id: Uuid,
    pub restored_by: Uuid,
}

impl CanonicalEncode for MaterialAccessRestored {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("material_id", &self.material_id);
        enc.field("restored_by", &self.restored_by);
        enc.field("schema_version", &self.schema_version);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}
pub fn decide_withdraw_material(
    state: &MaterialState,
    command: WithdrawMaterial,
) -> Result<MaterialWithdrawn, SourceError> {
    let material = state
        .material
        .as_ref()
        .filter(|m| m.material_id == command.material_id && m.topic_id == command.topic_id)
        .ok_or(SourceError::NotRegistered)?;
    if material.registered_by != command.withdrawn_by {
        return Err(SourceError::WithdrawalDenied);
    }
    if state.withdrawn {
        return Err(SourceError::Withdrawn);
    }
    if command.reason.version == 0 {
        return Err(SourceError::InvalidContentReference);
    }
    Ok(MaterialWithdrawn {
        schema_version: 1,
        material_id: command.material_id,
        topic_id: command.topic_id,
        withdrawn_by: command.withdrawn_by,
        reason: command.reason,
    })
}

/// The original text of a material, in every version, is asked to be deleted.
/// It carries identifiers only: no title, body, preview, reason or hash, so
/// the event and the recovery effect derived from it disclose nothing a
/// restored database would not already hold.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialDeletionRequested {
    pub schema_version: u32,
    pub topic_id: Uuid,
    pub material_id: Uuid,
    /// The current version when the request was accepted.
    pub material_version: u64,
    pub requested_by: Uuid,
}

impl CanonicalEncode for MaterialDeletionRequested {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("material_id", &self.material_id);
        enc.field("material_version", &self.material_version);
        enc.field("requested_by", &self.requested_by);
        enc.field("schema_version", &self.schema_version);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

/// Who may ask (the registrant or the topic's administrator) is decided by
/// the application before this source decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestMaterialDeletion {
    pub material_id: Uuid,
    pub topic_id: Uuid,
    pub requested_by: Uuid,
}

/// Text entered directly, an attachment (PDF, DOCX, Markdown file, image), an
/// offline record and material imported from a connector (web, Git, Slack) can
/// be asked to be deleted. A withdrawn material can: withdrawing is not
/// deleting. The request is a fact about the local copies; it says nothing of
/// the remote original, which it never touches.
pub fn decide_request_deletion(
    state: &MaterialState,
    command: RequestMaterialDeletion,
) -> Result<MaterialDeletionRequested, SourceError> {
    state
        .material
        .as_ref()
        .filter(|m| m.material_id == command.material_id && m.topic_id == command.topic_id)
        .ok_or(SourceError::NotRegistered)?;
    if state.deletion_requested.is_some() {
        return Err(SourceError::DeletionAlreadyRequested);
    }
    Ok(MaterialDeletionRequested {
        schema_version: 1,
        topic_id: command.topic_id,
        material_id: command.material_id,
        material_version: state.version,
        requested_by: command.requested_by,
    })
}
/// Visibility is authorized by the application before this source decision.
pub fn decide_report_access_lost(
    state: &MaterialState,
    command: ReportMaterialAccessLost,
) -> Result<MaterialAccessLost, SourceError> {
    state
        .material
        .as_ref()
        .filter(|m| m.material_id == command.material_id && m.topic_id == command.topic_id)
        .ok_or(SourceError::NotRegistered)?;
    if state.access_lost_by.contains(&command.reported_by) {
        return Err(SourceError::AccessLossAlreadyRecorded);
    }
    if command.reason.version == 0 {
        return Err(SourceError::InvalidContentReference);
    }
    Ok(MaterialAccessLost {
        schema_version: 1,
        material_id: command.material_id,
        topic_id: command.topic_id,
        reported_by: command.reported_by,
        reason: command.reason,
    })
}
