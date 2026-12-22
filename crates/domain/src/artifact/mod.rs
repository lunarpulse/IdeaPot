// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Artifact aggregate — the first real domain aggregate beyond the reference `CommentThread`.
//!
//! Records BMAD markdown imports, source references and stable span anchors.
//! Explicit topic/invariant links and revision impacts are artifact-owned facts:
//! they advance the stream count without changing the imported business version.
//! Topic authorization and revision-source validation belong to the application;
//! the owner decisions enforce version, link and typed-cause consistency.
//! A stream can link to multiple topics. Link attribution does not authorize
//! disclosure of its imported body or other topics' link/impact facts; topic
//! snapshots must expose only their own facts and content-free version metadata.
//!
//! Pattern-0 guarantee: this module performs NO I/O, no wall-clock access, no
//! random number generation. All IDs, timestamps, and content hashes arrive via
//! commands. The `LocalFileAdapter` performs the only I/O (filesystem read) and
//! lives in the `adapters` crate, gated behind `#[cfg(feature = "local_fs")]`.
//!
//! Span-anchor computation is a pure structural parse (markdown text → event
//! stream) using `pulldown-cmark` parser only. It performs no I/O and is
//! deterministic, so it is Pattern-0 safe.

pub mod generated;

use std::collections::BTreeMap;

use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder, Hash};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_kernel::Uuid;
use pulldown_cmark::{Event, OffsetIter, Options, Parser, Tag, TagEnd};
use serde::{Deserialize, Serialize};

use crate::{
    cause::{ChangeCause, ChangeCauseKind, ChangeTarget},
    DomainError, DomainEvent,
};

// ── Value objects ────────────────────────────────────────────────────────────

/// Source kind for an imported artifact. New variants (Git, Url) are deferred
/// to Epic 4.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceKind {
    LocalFile,
}

/// Source reference retained on import events for later Source Grounding (E6)
/// and access inheritance (E3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceRef {
    pub kind: SourceKind,
    pub uri: String,
    pub content_hash: Hash,
}

/// Structural block type for span-anchor computation. These are the block
/// categories that receive stable span anchors in the rendered document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlockType {
    Heading { level: u8 },
    Paragraph,
    ListItem,
    CodeFence,
    Blockquote,
    Table,
    ThematicBreak,
}

/// A single span anchor — a stable, content-derived identifier attached to a
/// structural block in the imported markdown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpanAnchor {
    pub anchor_id: String,
    pub block_type: BlockType,
    pub content_preview: String,
    pub offset: usize,
}

// ── Aggregate state ────────────────────────────────────────────────────────────

/// In-memory aggregate state for an artifact stream.
///
/// Folded from events via `evolve`; never persisted directly.
/// `version` is the per-stream event count; `current_version_number` is the
/// business version (1, 2, 3…) displayed to users.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactState {
    pub version: u64,
    pub artifact_id: Uuid,
    pub current_version_number: u32,
    pub content_hash: Option<Hash>,
    pub title: Option<String>,
    pub source_ref: Option<SourceRef>,
    pub span_anchors: Vec<SpanAnchor>,
    pub links: Vec<ArtifactLinkedToTopic>,
    pub impacts: Vec<ArtifactImpactRecorded>,
}

/// Factory for a fresh aggregate state (no events yet).
pub fn initial_state() -> ArtifactState {
    ArtifactState {
        version: 0,
        artifact_id: Uuid::nil(),
        current_version_number: 0,
        content_hash: None,
        title: None,
        source_ref: None,
        span_anchors: Vec::new(),
        links: Vec::new(),
        impacts: Vec::new(),
    }
}

// ── Commands ─────────────────────────────────────────────────────────────────

/// Command: import a BMAD markdown document as a new artifact stream.
#[derive(Debug, Clone)]
pub struct ImportArtifact {
    pub stream_id: Uuid,
    pub command_id: Uuid,
    pub artifact_id: Uuid,
    pub markdown_body: String,
    pub metadata: BTreeMap<String, String>,
    pub source_ref: SourceRef,
}

/// Command: re-import an updated source for an existing artifact stream.
#[derive(Debug, Clone)]
pub struct ReimportArtifact {
    pub stream_id: Uuid,
    pub command_id: Uuid,
    pub artifact_id: Uuid,
    pub markdown_body: String,
    pub metadata: BTreeMap<String, String>,
    pub source_ref: SourceRef,
}

/// Link an existing business version; application authorizes the topic and IDs.
#[derive(Debug, Clone)]
pub struct LinkArtifactToTopic {
    pub artifact_id: Uuid,
    pub artifact_version: u32,
    pub topic_id: Uuid,
    pub invariant_ids: Vec<Uuid>,
    pub linked_by: Uuid,
}

/// Record a linked invariant revision without changing artifact contents.
#[derive(Debug, Clone)]
pub struct RecordArtifactImpact {
    pub artifact_id: Uuid,
    pub artifact_version: u32,
    pub topic_id: Uuid,
    pub invariant_id: Uuid,
    pub cause: ChangeCause,
}

// ── Events ───────────────────────────────────────────────────────────────────

/// Event: a BMAD artifact was imported for the first time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactImported {
    pub artifact_id: Uuid,
    pub content_hash: Hash,
    pub markdown_body: String,
    pub metadata: BTreeMap<String, String>,
    pub source_ref: SourceRef,
    pub span_anchors: Vec<SpanAnchor>,
    pub title: Option<String>,
    pub version_number: u32,
}

/// Event: a new version of an existing artifact was created from a re-import.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactVersionCreated {
    pub artifact_id: Uuid,
    pub content_hash: Hash,
    pub markdown_body: String,
    pub metadata: BTreeMap<String, String>,
    pub source_ref: SourceRef,
    pub span_anchors: Vec<SpanAnchor>,
    pub title: Option<String>,
    pub version_number: u32,
}

/// Explicit, additive association; never inferred from imported content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactLinkedToTopic {
    pub artifact_id: Uuid,
    pub artifact_version: u32,
    pub topic_id: Uuid,
    pub invariant_ids: Vec<Uuid>,
    pub linked_by: Uuid,
}

/// A revision affected a linked business version; no content is copied here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactImpactRecorded {
    pub artifact_id: Uuid,
    pub artifact_version: u32,
    pub topic_id: Uuid,
    pub invariant_id: Uuid,
    pub cause: ChangeCause,
}

impl CanonicalEncode for ArtifactLinkedToTopic {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("artifact_id", &self.artifact_id);
        enc.field("artifact_version", &self.artifact_version);
        enc.field("invariant_ids", &self.invariant_ids);
        enc.field("linked_by", &self.linked_by);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

impl CanonicalEncode for ArtifactImpactRecorded {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("artifact_id", &self.artifact_id);
        enc.field("artifact_version", &self.artifact_version);
        enc.field("cause", &self.cause);
        enc.field("invariant_id", &self.invariant_id);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

// ── Canonical encoding ───────────────────────────────────────────────────────

impl CanonicalEncode for SourceKind {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        match self {
            Self::LocalFile => enc.encode_enum_tag("LocalFile"),
        }
    }
}

impl CanonicalEncode for SourceRef {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("content_hash", &self.content_hash);
        enc.field("kind", &self.kind);
        enc.field("uri", &self.uri);
        enc.finish_map();
    }
}

impl CanonicalEncode for BlockType {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        match self {
            Self::Heading { level } => {
                enc.begin_map();
                enc.field("Heading", level);
                enc.finish_map();
            }
            Self::Paragraph => enc.encode_enum_tag("Paragraph"),
            Self::ListItem => enc.encode_enum_tag("ListItem"),
            Self::CodeFence => enc.encode_enum_tag("CodeFence"),
            Self::Blockquote => enc.encode_enum_tag("Blockquote"),
            Self::Table => enc.encode_enum_tag("Table"),
            Self::ThematicBreak => enc.encode_enum_tag("ThematicBreak"),
        }
    }
}

impl CanonicalEncode for SpanAnchor {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("anchor_id", &self.anchor_id);
        enc.field("block_type", &self.block_type);
        enc.field("content_preview", &self.content_preview);
        enc.field("offset", &(self.offset as u64));
        enc.finish_map();
    }
}

impl CanonicalEncode for ArtifactImported {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("artifact_id", &self.artifact_id);
        enc.field("content_hash", &self.content_hash);
        enc.field("markdown_body", &self.markdown_body);
        enc.field("metadata", &self.metadata);
        enc.field("source_ref", &self.source_ref);
        enc.field("span_anchors", &self.span_anchors);
        enc.field("title", &self.title);
        enc.field("version_number", &self.version_number);
        enc.finish_map();
    }
}

impl CanonicalEncode for ArtifactVersionCreated {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("artifact_id", &self.artifact_id);
        enc.field("content_hash", &self.content_hash);
        enc.field("markdown_body", &self.markdown_body);
        enc.field("metadata", &self.metadata);
        enc.field("source_ref", &self.source_ref);
        enc.field("span_anchors", &self.span_anchors);
        enc.field("title", &self.title);
        enc.field("version_number", &self.version_number);
        enc.finish_map();
    }
}

// ── Span anchor computation ──────────────────────────────────────────────────

/// Compute stable span anchors for every structural block in the markdown body.
///
/// Anchors are deterministic (same markdown → same anchors) and insertion-stable
/// (adding/removing a neighboring block does not change a block's anchor). The
/// anchor ID is the first 12 hex characters of `SHA-256(block_type_tag || content)`.
/// Duplicate `(type, content)` pairs receive `-1`, `-2`, … suffixes by document order.
pub fn compute_span_anchors(markdown_source: &str) -> Vec<SpanAnchor> {
    let parser = Parser::new_ext(markdown_source, Options::ENABLE_TABLES);
    let iter: OffsetIter<'_> = parser.into_offset_iter();
    let mut anchors = Vec::new();
    let mut stack: Vec<(BlockType, usize, String)> = Vec::new();
    let mut seen_base_ids: BTreeMap<String, usize> = BTreeMap::new();

    for (event, range) in iter {
        match event {
            Event::Start(tag) => {
                if let Some(block_type) = block_type_from_tag(&tag) {
                    stack.push((block_type, range.start, String::new()));
                }
            }
            Event::End(end_tag) => {
                if tracked_block_end(&end_tag).is_some() {
                    if let Some((block_type, start_offset, content)) = stack.pop() {
                        // Patch 1: propagate child content to parent frame so container
                        // blocks (ListItem, Blockquote) hash their nested text, making
                        // their anchors content-aware and insertion-stable.
                        if let Some(parent) = stack.last_mut() {
                            if !parent.2.is_empty() {
                                parent.2.push('\n');
                            }
                            parent.2.push_str(&content);
                        }
                        let anchor_id = make_anchor_id(&block_type, &content, &mut seen_base_ids);
                        let content_preview = preview_text(&content);
                        anchors.push(SpanAnchor {
                            anchor_id,
                            block_type,
                            content_preview,
                            offset: start_offset,
                        });
                    }
                }
            }
            Event::Text(text) | Event::Code(text) => {
                if let Some(last) = stack.last_mut() {
                    last.2.push_str(&text);
                }
            }
            Event::SoftBreak => {
                if let Some(last) = stack.last_mut() {
                    last.2.push(' ');
                }
            }
            Event::HardBreak => {
                if let Some(last) = stack.last_mut() {
                    last.2.push('\n');
                }
            }
            Event::Html(html) | Event::InlineHtml(html) => {
                if let Some(last) = stack.last_mut() {
                    last.2.push_str(&html);
                }
            }
            Event::Rule => {
                let anchor_id = make_anchor_id(&BlockType::ThematicBreak, "", &mut seen_base_ids);
                anchors.push(SpanAnchor {
                    anchor_id,
                    block_type: BlockType::ThematicBreak,
                    content_preview: String::new(),
                    offset: range.start,
                });
            }
            _ => {}
        }
    }

    anchors
}

fn block_type_from_tag(tag: &Tag) -> Option<BlockType> {
    match tag {
        Tag::Heading { level, .. } => Some(BlockType::Heading {
            level: heading_level_u8(level),
        }),
        Tag::Paragraph => Some(BlockType::Paragraph),
        Tag::Item => Some(BlockType::ListItem),
        Tag::CodeBlock(_) => Some(BlockType::CodeFence),
        Tag::BlockQuote(_) => Some(BlockType::Blockquote),
        Tag::Table(_) => Some(BlockType::Table),
        _ => None,
    }
}

fn heading_level_u8(level: &pulldown_cmark::HeadingLevel) -> u8 {
    *level as u8
}

fn tracked_block_end(end: &TagEnd) -> Option<()> {
    match end {
        TagEnd::Heading(_)
        | TagEnd::Paragraph
        | TagEnd::Item
        | TagEnd::CodeBlock
        | TagEnd::BlockQuote(_)
        | TagEnd::Table => Some(()),
        _ => None,
    }
}

fn block_type_tag(block_type: &BlockType) -> String {
    match block_type {
        BlockType::Heading { level } => format!("H{level}"),
        BlockType::Paragraph => "P".to_owned(),
        BlockType::ListItem => "LI".to_owned(),
        BlockType::CodeFence => "CODE".to_owned(),
        BlockType::Blockquote => "BQ".to_owned(),
        BlockType::Table => "TABLE".to_owned(),
        BlockType::ThematicBreak => "HR".to_owned(),
    }
}

fn make_anchor_id(
    block_type: &BlockType,
    content: &str,
    seen_base_ids: &mut BTreeMap<String, usize>,
) -> String {
    let tag = block_type_tag(block_type);
    let mut hasher = Sha256::new();
    hasher.update(tag.as_bytes());
    hasher.update(content.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(12);
    use core::fmt::Write;
    for byte in &digest[..6] {
        let _ = write!(hex, "{byte:02x}");
    }
    let base = &hex;
    let occurrence = seen_base_ids.get(base).copied().unwrap_or(0);
    let anchor_id = if occurrence == 0 {
        base.to_owned()
    } else {
        format!("{base}-{occurrence}")
    };
    *seen_base_ids.entry(base.to_owned()).or_insert(0) += 1;
    anchor_id
}

fn preview_text(content: &str) -> String {
    const PREVIEW_LIMIT: usize = 80;
    let mut byte_end = content.len();
    for (char_count, (i, _)) in content.char_indices().enumerate() {
        if char_count == PREVIEW_LIMIT {
            byte_end = i;
            break;
        }
    }
    if byte_end < content.len() {
        let mut s = content[..byte_end].to_owned();
        s.push('…');
        s
    } else {
        content.to_owned()
    }
}

// ── Pure decision functions ──────────────────────────────────────────────────

/// Decide whether an import command is valid and, if so, emit the initial event.
///
/// Rejects empty markdown bodies and non-empty aggregate states (imports must be
/// the first event in a stream).
pub fn decide_import(
    state: &ArtifactState,
    cmd: ImportArtifact,
) -> Result<Vec<DomainEvent>, DomainError> {
    if cmd.markdown_body.trim().is_empty() {
        return Err(DomainError::EmptyContent);
    }
    if state.version != 0 {
        return Err(DomainError::InvalidCommand(
            "artifact stream already exists; use ReimportArtifact instead".into(),
        ));
    }

    let span_anchors = compute_span_anchors(&cmd.markdown_body);
    if span_anchors.is_empty() {
        return Err(DomainError::NoRenderableBlocks);
    }
    let title = cmd.metadata.get("title").cloned();

    Ok(vec![DomainEvent::ArtifactImported(ArtifactImported {
        artifact_id: cmd.artifact_id,
        content_hash: cmd.source_ref.content_hash,
        markdown_body: cmd.markdown_body,
        metadata: cmd.metadata,
        source_ref: cmd.source_ref,
        span_anchors,
        title,
        version_number: 1,
    })])
}

/// Decide whether a re-import command creates a new version.
///
/// Rejects empty markdown bodies and identical content hashes (`NoChange`).
/// Otherwise emits `ArtifactVersionCreated` with `version_number` incremented
/// from the current state.
pub fn decide_reimport(
    state: &ArtifactState,
    cmd: ReimportArtifact,
) -> Result<Vec<DomainEvent>, DomainError> {
    if cmd.markdown_body.trim().is_empty() {
        return Err(DomainError::EmptyContent);
    }
    if state.version == 0 {
        return Err(DomainError::InvalidCommand(
            "artifact stream does not exist; use ImportArtifact first".into(),
        ));
    }
    if cmd.artifact_id != state.artifact_id {
        return Err(DomainError::InvalidCommand(
            "artifact_id does not match the existing stream".into(),
        ));
    }
    if state.content_hash == Some(cmd.source_ref.content_hash) {
        return Err(DomainError::NoChange);
    }

    let span_anchors = compute_span_anchors(&cmd.markdown_body);
    if span_anchors.is_empty() {
        return Err(DomainError::NoRenderableBlocks);
    }
    let next_version = state
        .current_version_number
        .checked_add(1)
        .ok_or_else(|| DomainError::InvalidCommand("version number overflow".into()))?;
    let title = cmd.metadata.get("title").cloned();

    Ok(vec![DomainEvent::ArtifactVersionCreated(
        ArtifactVersionCreated {
            artifact_id: cmd.artifact_id,
            content_hash: cmd.source_ref.content_hash,
            markdown_body: cmd.markdown_body,
            metadata: cmd.metadata,
            source_ref: cmd.source_ref,
            span_anchors,
            title,
            version_number: next_version,
        },
    )])
}

/// Link only an existing version, retaining only newly associated invariants.
/// Repeating an existing link succeeds without producing another event.
pub fn decide_link_to_topic(
    state: &ArtifactState,
    cmd: LinkArtifactToTopic,
) -> Result<Vec<DomainEvent>, DomainError> {
    if state.artifact_id != cmd.artifact_id
        || cmd.artifact_version == 0
        || cmd.artifact_version > state.current_version_number
    {
        return Err(DomainError::InvalidCommand(
            "artifact version does not exist".into(),
        ));
    }
    if cmd.invariant_ids.is_empty()
        || cmd
            .invariant_ids
            .iter()
            .enumerate()
            .any(|(index, id)| cmd.invariant_ids[..index].contains(id))
    {
        return Err(DomainError::InvalidCommand(
            "invariant_ids must be nonempty and unique".into(),
        ));
    }
    let invariant_ids: Vec<_> = cmd
        .invariant_ids
        .into_iter()
        .filter(|id| {
            !state.links.iter().any(|link| {
                link.artifact_version == cmd.artifact_version
                    && link.topic_id == cmd.topic_id
                    && link.invariant_ids.contains(id)
            })
        })
        .collect();
    if invariant_ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(vec![DomainEvent::ArtifactLinkedToTopic(
        ArtifactLinkedToTopic {
            artifact_id: cmd.artifact_id,
            artifact_version: cmd.artifact_version,
            topic_id: cmd.topic_id,
            invariant_ids,
            linked_by: cmd.linked_by,
        },
    )])
}

/// The artifact owner accepts only a matching invariant cause and current,
/// explicitly linked business version. Historical impacts remain immutable.
pub fn decide_record_impact(
    state: &ArtifactState,
    cmd: RecordArtifactImpact,
) -> Result<Vec<DomainEvent>, DomainError> {
    if state.artifact_id != cmd.artifact_id
        || cmd.artifact_version == 0
        || cmd.artifact_version != state.current_version_number
        || cmd.cause.kind != ChangeCauseKind::InvariantRevised
        || cmd.cause.target
            != (ChangeTarget::Invariant {
                id: cmd.invariant_id,
            })
        || !state.links.iter().any(|link| {
            link.artifact_version == cmd.artifact_version
                && link.topic_id == cmd.topic_id
                && link.invariant_ids.contains(&cmd.invariant_id)
        })
    {
        return Err(DomainError::InvalidCommand(
            "impact requires a linked current artifact version and matching invariant revision"
                .into(),
        ));
    }
    if state.impacts.iter().any(|impact| {
        impact.artifact_version == cmd.artifact_version
            && impact.topic_id == cmd.topic_id
            && impact.invariant_id == cmd.invariant_id
            && impact.cause.event_id == cmd.cause.event_id
    }) {
        return Ok(Vec::new());
    }
    Ok(vec![DomainEvent::ArtifactImpactRecorded(
        ArtifactImpactRecorded {
            artifact_id: cmd.artifact_id,
            artifact_version: cmd.artifact_version,
            topic_id: cmd.topic_id,
            invariant_id: cmd.invariant_id,
            cause: cmd.cause,
        },
    )])
}

// ── Pure evolution function ─────────────────────────────────────────────────

/// Apply a recorded domain event to the aggregate state.
///
/// Ignores events belonging to other aggregates (cross-aggregate pattern).
pub fn evolve(state: &mut ArtifactState, event: &DomainEvent) {
    match event {
        DomainEvent::ArtifactImported(evt) => {
            state.version += 1;
            state.artifact_id = evt.artifact_id;
            state.current_version_number = evt.version_number;
            state.content_hash = Some(evt.content_hash);
            state.title = evt.title.clone();
            state.source_ref = Some(evt.source_ref.clone());
            state.span_anchors = evt.span_anchors.clone();
        }
        DomainEvent::ArtifactVersionCreated(evt) => {
            state.version += 1;
            state.artifact_id = evt.artifact_id;
            state.current_version_number = evt.version_number;
            state.content_hash = Some(evt.content_hash);
            state.title = evt.title.clone();
            state.source_ref = Some(evt.source_ref.clone());
            state.span_anchors = evt.span_anchors.clone();
        }
        DomainEvent::ArtifactLinkedToTopic(evt) => {
            state.version += 1;
            state.links.push(evt.clone());
        }
        DomainEvent::ArtifactImpactRecorded(evt) => {
            state.version += 1;
            state.impacts.push(evt.clone());
        }
        DomainEvent::AiSession(_)
        | DomainEvent::ExpertExchange(_)
        | DomainEvent::Notification(_)
        | DomainEvent::Execution(_)
        | DomainEvent::AlignmentRecorded(_)
        | DomainEvent::StanceRecorded(_)
        | DomainEvent::DecisionProposed(_)
        | DomainEvent::DecisionRevised(_)
        | DomainEvent::DecisionStatementRecorded(_)
        | DomainEvent::DecisionOfficialized(_)
        | DomainEvent::Reconsideration(_)
        | DomainEvent::ScopeObjection(_)
        | DomainEvent::ClientRelay(_)
        | DomainEvent::GeneratedArtifact(_)
        | DomainEvent::Concept(_)
        | DomainEvent::Delivery(_)
        | DomainEvent::ConnectorScope(_)
        | DomainEvent::TopicKeyQuestionPosed(_)
        | DomainEvent::DataProcessingApproved(_)
        | DomainEvent::DataProcessingApprovalSet(_)
        | DomainEvent::DataProcessingApprovalRevoked(_)
        | DomainEvent::AnchorReceiptRecorded(_)
        | DomainEvent::CommentAdded(_)
        | DomainEvent::CommentAnchored(_)
        | DomainEvent::ConstitutionAmended(_)
        | DomainEvent::ConstitutionGenesis(_)
        | DomainEvent::RoundOpened(_)
        | DomainEvent::TopicMemberAdmitted(_)
        | DomainEvent::TopicMemberRemoved(_)
        | DomainEvent::TopicMemberRelated(_)
        | DomainEvent::TopicPurposeRevised(_)
        | DomainEvent::TopicProfileRevised(_)
        | DomainEvent::TopicInvariantProposed(_)
        | DomainEvent::TopicInvariantRevised(_)
        | DomainEvent::MaterialRegistered(_)
        | DomainEvent::MaterialRevised(_)
        | DomainEvent::MaterialWithdrawn(_)
        | DomainEvent::MaterialDeletionRequested(_)
        | DomainEvent::MaterialAccessLost(_)
        | DomainEvent::MaterialUpstreamChanged(_)
        | DomainEvent::MaterialAccessRestored(_)
        | DomainEvent::TopicContextAdvanced(_)
        | DomainEvent::AlignmentInvalidated(_)
        | DomainEvent::ClaimRecorded(_)
        | DomainEvent::ClaimReviewed(_)
        | DomainEvent::ClaimRelated(_)
        | DomainEvent::ObjectionRaised(_)
        | DomainEvent::ObjectionPositionMaintained(_)
        | DomainEvent::ObjectionResolved(_)
        | DomainEvent::ItemShared(_)
        | DomainEvent::ShareStopped(_)
        | DomainEvent::SharingAdminDesignated(_)
        | DomainEvent::SharingAdminRevoked(_)
        | DomainEvent::SharingDefaultSet(_)
        | DomainEvent::TopicOpened(_) => {
            // Cross-aggregate event: this aggregate ignores comment events.
        }
    }
}

// ── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    #![allow(clippy::expect_used)]
    #![allow(clippy::panic)]

    use super::*;
    use ideapot_kernel::canonical::sha256;
    use ideapot_kernel::canonical::CanonicalBytes;

    fn fixture_hash() -> Hash {
        let bytes = CanonicalBytes::from_bytes_unchecked(b"fixture".to_vec());
        sha256(&bytes)
    }

    fn fixture_source_ref() -> SourceRef {
        SourceRef {
            kind: SourceKind::LocalFile,
            uri: "/tmp/test.md".to_owned(),
            content_hash: fixture_hash(),
        }
    }

    fn fixture_import_cmd(body: &str) -> ImportArtifact {
        ImportArtifact {
            stream_id: Uuid::from_u128(0x1000_0000_0000_0000_0000_0000_0000_0001),
            command_id: Uuid::from_u128(0x2000_0000_0000_0000_0000_0000_0000_0001),
            artifact_id: Uuid::from_u128(0x3000_0000_0000_0000_0000_0000_0000_0001),
            markdown_body: body.to_owned(),
            metadata: BTreeMap::new(),
            source_ref: fixture_source_ref(),
        }
    }

    fn fixture_reimport_cmd(body: &str, hash: Hash) -> ReimportArtifact {
        ReimportArtifact {
            stream_id: Uuid::from_u128(0x1000_0000_0000_0000_0000_0000_0000_0001),
            command_id: Uuid::from_u128(0x2000_0000_0000_0000_0000_0000_0000_0002),
            artifact_id: Uuid::from_u128(0x3000_0000_0000_0000_0000_0000_0000_0001),
            markdown_body: body.to_owned(),
            metadata: BTreeMap::new(),
            source_ref: SourceRef {
                kind: SourceKind::LocalFile,
                uri: "/tmp/test.md".to_owned(),
                content_hash: hash,
            },
        }
    }

    #[test]
    fn decide_import_happy_path() {
        let state = initial_state();
        let cmd = fixture_import_cmd("# Hello\n\nBody text.");
        let events = decide_import(&state, cmd).expect("import must succeed");
        assert_eq!(events.len(), 1);
        let evt = match &events[0] {
            DomainEvent::ArtifactImported(e) => e,
            _ => panic!("expected ArtifactImported"),
        };
        assert_eq!(evt.version_number, 1);
        assert!(!evt.span_anchors.is_empty());
    }

    #[test]
    fn decide_import_rejects_empty_body() {
        let state = initial_state();
        let cmd = fixture_import_cmd("");
        assert!(matches!(
            decide_import(&state, cmd),
            Err(DomainError::EmptyContent)
        ));
    }

    #[test]
    fn decide_import_rejects_non_empty_state() {
        let mut state = initial_state();
        let cmd = fixture_import_cmd("# Hello");
        let events = decide_import(&state, cmd.clone()).unwrap();
        evolve(&mut state, &events[0]);
        assert!(matches!(
            decide_import(&state, cmd),
            Err(DomainError::InvalidCommand(_))
        ));
    }

    #[test]
    fn decide_reimport_different_hash_creates_version() {
        let mut state = initial_state();
        let cmd1 = fixture_import_cmd("# Hello");
        let events = decide_import(&state, cmd1).unwrap();
        evolve(&mut state, &events[0]);

        let new_hash = {
            let bytes = CanonicalBytes::from_bytes_unchecked(b"new".to_vec());
            sha256(&bytes)
        };
        let cmd2 = fixture_reimport_cmd("# Hello\n\nUpdated body.", new_hash);
        let events = decide_reimport(&state, cmd2).expect("reimport must succeed");
        assert_eq!(events.len(), 1);
        let evt = match &events[0] {
            DomainEvent::ArtifactVersionCreated(e) => e,
            _ => panic!("expected ArtifactVersionCreated"),
        };
        assert_eq!(evt.version_number, 2);
    }

    #[test]
    fn decide_reimport_same_hash_rejected_as_no_change() {
        let mut state = initial_state();
        let cmd1 = fixture_import_cmd("# Hello");
        let events = decide_import(&state, cmd1).unwrap();
        evolve(&mut state, &events[0]);

        let cmd2 = fixture_reimport_cmd("# Hello", fixture_hash());
        assert!(matches!(
            decide_reimport(&state, cmd2),
            Err(DomainError::NoChange)
        ));
    }

    #[test]
    fn evolve_updates_state() {
        let mut state = initial_state();
        let cmd = fixture_import_cmd("# Title\n\nParagraph.");
        let events = decide_import(&state, cmd).unwrap();
        evolve(&mut state, &events[0]);

        assert_eq!(state.version, 1);
        assert_eq!(state.current_version_number, 1);
        assert!(state.content_hash.is_some());
        assert_eq!(state.span_anchors.len(), 2);
    }

    #[test]
    fn span_anchors_are_deterministic() {
        let md = "# A\n\nB\n\n- C\n- D";
        let a1 = compute_span_anchors(md);
        let a2 = compute_span_anchors(md);
        assert_eq!(a1, a2);
    }

    #[test]
    fn span_anchors_insertion_stable() {
        let md1 = "# A\n\nB\n\nC";
        let md2 = "# X\n\n# A\n\nB\n\nC";
        let a1 = compute_span_anchors(md1);
        let a2 = compute_span_anchors(md2);
        // Anchor IDs of the shared blocks are stable (insertion-stability); offsets shift.
        let ids1: Vec<_> = a1.iter().map(|a| a.anchor_id.clone()).collect();
        let ids2: Vec<_> = a2.iter().map(|a| a.anchor_id.clone()).collect();
        assert_eq!(ids2[1..], ids1[..]);
    }

    #[test]
    fn duplicate_content_blocks_are_disambiguated() {
        let md = "A\n\nA";
        let anchors = compute_span_anchors(md);
        assert_eq!(anchors.len(), 2);
        assert_ne!(anchors[0].anchor_id, anchors[1].anchor_id);
        assert!(anchors[1].anchor_id.contains('-'));
    }

    #[test]
    fn metadata_title_extracted() {
        let mut metadata = BTreeMap::new();
        metadata.insert("title".to_owned(), "My Title".to_owned());
        let mut cmd = fixture_import_cmd("# Hello");
        cmd.metadata = metadata;
        let events = decide_import(&initial_state(), cmd).unwrap();
        let evt = match &events[0] {
            DomainEvent::ArtifactImported(e) => e,
            _ => panic!("expected ArtifactImported"),
        };
        assert_eq!(evt.title, Some("My Title".to_owned()));
    }
}
