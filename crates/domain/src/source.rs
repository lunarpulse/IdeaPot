// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Material registration owns its own stream; authorization precedes this decision.
use crate::topic::ContentRef;
use ideapot_kernel::blob::BlobRef;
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

/// Whether one material version is excluded as claim evidence, AI context
/// and shared derivative input: its original's extraction is unconfirmed, or
/// it is an offline explanation or missing record.
pub fn version_is_unconfirmed(
    attachment: Option<&MaterialAttachment>,
    offline: Option<&OfflineRecord>,
) -> bool {
    attachment.is_some_and(MaterialAttachment::is_unconfirmed)
        || offline.is_some_and(|record| record.kind.is_unconfirmed())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
}

impl MaterialRegistered {
    /// Whether the first version is excluded as AI context and claim evidence.
    pub fn is_unconfirmed(&self) -> bool {
        version_is_unconfirmed(self.attachment.as_ref(), self.offline.as_ref())
    }
}

impl CanonicalEncode for MaterialRegistered {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("attachment", &self.attachment);
        enc.field("audience", &self.audience);
        enc.field("authored_at_micros", &self.authored_at_micros);
        enc.field("body", &self.body);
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
    /// An offline record carries no attachment.
    pub offline: Option<OfflineRecord>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MaterialState {
    pub material: Option<MaterialRegistered>,
    pub version: u64,
    pub body: Option<ContentRef>,
    /// The current version's original; `None` for Markdown materials.
    pub attachment: Option<MaterialAttachment>,
    pub withdrawn: bool,
    pub access_lost_by: std::collections::BTreeSet<Uuid>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceError {
    AlreadyRegistered,
    ChannelChanged,
    InvalidAttachment,
    InvalidContentReference,
    InvalidOfflineRecord,
    NotRegistered,
    OfflineRevision,
    RevisionDenied,
    VersionMismatch,
    Withdrawn,
    WithdrawalDenied,
    AccessLossAlreadyRecorded,
}
impl core::fmt::Display for SourceError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::AlreadyRegistered => "material already registered",
            Self::ChannelChanged => "a new version must keep the input channel of the material",
            Self::InvalidAttachment => {
                "an attachment needs a non-empty original whose media type matches its channel"
            }
            Self::InvalidOfflineRecord => "an offline record carries no attachment",
            Self::NotRegistered => "material not registered",
            Self::OfflineRevision => "Offline records cannot be revised; register a new record",
            Self::RevisionDenied => "only the registrant may revise a Topic members material",
            Self::VersionMismatch => "material version does not match",
            Self::Withdrawn => "Withdrawn material cannot be revised or withdrawn again",
            Self::WithdrawalDenied => "Only the registrant can withdraw this material",
            Self::AccessLossAlreadyRecorded => {
                "You have already reported original location access loss"
            }
            Self::InvalidContentReference => {
                "material content references require a positive version"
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
    Ok(MaterialRegistered {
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
    })
}

pub fn evolve(state: &mut MaterialState, event: &crate::DomainEvent) {
    match event {
        crate::DomainEvent::MaterialRegistered(material) => {
            state.material = Some(material.clone());
            state.version = 1;
            state.body = Some(material.body.clone());
            state.attachment = material.attachment.clone();
        }
        crate::DomainEvent::MaterialRevised(revision)
            if state.material.as_ref().is_some_and(|m| {
                m.material_id == revision.material_id && m.topic_id == revision.topic_id
            }) =>
        {
            state.version = revision.version;
            state.body = Some(revision.body.clone());
            state.attachment = revision.attachment.clone();
        }
        crate::DomainEvent::MaterialWithdrawn(event)
            if state.material.as_ref().is_some_and(|m| {
                m.material_id == event.material_id && m.topic_id == event.topic_id
            }) =>
        {
            state.withdrawn = true;
        }
        crate::DomainEvent::MaterialAccessLost(event)
            if state.material.as_ref().is_some_and(|m| {
                m.material_id == event.material_id && m.topic_id == event.topic_id
            }) =>
        {
            state.access_lost_by.insert(event.reported_by);
        }
        _ => {}
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
}

impl CanonicalEncode for MaterialRevised {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("attachment", &self.attachment);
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
    /// original; it must keep the material's channel.
    pub attachment: Option<MaterialAttachment>,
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
    if material.offline.is_some() {
        return Err(SourceError::OfflineRevision);
    }
    if material.registered_by != command.revised_by
        || material.audience != MaterialAudience::TopicMembers
    {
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
    match (&state.attachment, &command.attachment) {
        (None, None) => {}
        (Some(current), Some(next)) if current.channel == next.channel => {
            if !next.is_valid() {
                return Err(SourceError::InvalidAttachment);
            }
        }
        _ => return Err(SourceError::ChannelChanged),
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
