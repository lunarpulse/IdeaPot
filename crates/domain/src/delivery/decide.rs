// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT

use super::events::*;
use super::model::{MAX_HANDOFF_ITEMS, MAX_ITEM_MEANINGS};
use super::state::DeliveryState;
use crate::access::TopicAccessFacts;
use crate::client_relay::SOURCE_TIME_LEEWAY_MICROS;
use crate::topic::ContentRef;
use ideapot_kernel::Uuid;

/// One day in microseconds: a delivery date is the UTC midnight starting it.
pub const MICROS_PER_DAY: i64 = 86_400_000_000;

/// Why a delivery command or a stored delivery event is refused. The
/// wording is for the application to choose; none of it names a person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryError {
    NotMember,
    /// The export does not exist in this topic.
    UnknownExport,
    /// The export already has its one recorded delivery.
    AlreadyDelivered,
    /// The delivery day lies past the recording time plus the leeway.
    DeliveredInFuture,
    /// The delivery day is before the day the export was recorded.
    DeliveredBeforeExport,
    /// The delivery date is not the UTC midnight of a day.
    InvalidDate,
    /// The bundle digest is not 64 lower-case hex characters.
    InvalidDigest,
    /// No item, too many, an item twice, items out of the bundle's order or
    /// an item naming nothing.
    InvalidItems,
    /// More inputs than [`MAX_EXPORT_INPUTS`], or inputs out of order or
    /// repeated.
    TooManyInputs,
    /// A content reference that is not a first version, or one reference
    /// used for two texts.
    InvalidReference,
    /// A schema version this build does not record.
    InvalidSchema,
    /// A number out of order or of another topic in a stored stream.
    OutOfOrder,
    /// A counter that cannot grow.
    Overflow,
    /// A recorded topic, person, event id or topic version is missing (nil
    /// or zero).
    MissingField,
    /// A re-delivery link that is not a valid link: numbers not in order, a
    /// digest that is not the earlier export's, or a link that does not
    /// follow the export it names.
    InvalidLink,
    /// A re-delivery the stream refuses (see [`RedeliveryError`]).
    Redelivery(RedeliveryError),
}

impl core::fmt::Display for DeliveryError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::NotMember => "not a member of this topic",
            Self::UnknownExport => "there is no such export in this topic",
            Self::AlreadyDelivered => "this export is already recorded as delivered",
            Self::DeliveredInFuture => "the delivery day is later than today",
            Self::DeliveredBeforeExport => "the delivery day is earlier than the day of the export",
            Self::InvalidDate => "the delivery date is not a day",
            Self::InvalidDigest => "the bundle digest is not a lower-case SHA-256",
            Self::InvalidItems => "the exported items are not valid",
            Self::TooManyInputs => "the exported inputs are not valid",
            Self::InvalidReference => "a content reference is not valid",
            Self::InvalidSchema => "the bundle schema version is not supported",
            Self::OutOfOrder => "the delivery stream is out of order",
            Self::Overflow => "a delivery counter would overflow",
            Self::MissingField => "a recorded identifier or version is missing",
            Self::InvalidLink => "the re-delivery link is not valid",
            Self::Redelivery(error) => return core::fmt::Display::fmt(error, f),
        })
    }
}

impl std::error::Error for DeliveryError {}

/// Why a re-delivery link, or the delivery statement of a linked export, is
/// refused. Each says what the chain of deliveries is, never who did what.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedeliveryError {
    /// The export being re-delivered does not exist in this topic.
    Missing,
    /// The export being re-delivered has no recorded delivery.
    NotDelivered,
    /// The export being re-delivered was already re-delivered by an export
    /// whose delivery is recorded (`by`).
    NotLatest { by: u64 },
    /// The target of the new export is not byte-identical to the earlier one.
    TargetDiffers,
    /// Another export linked to the same earlier export already has its
    /// delivery recorded.
    AlreadyRedelivered,
}

impl core::fmt::Display for RedeliveryError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Missing => "there is no such export to re-deliver",
            Self::NotDelivered => "the export has no recorded delivery",
            Self::NotLatest { .. } => "the export was already re-delivered",
            Self::TargetDiffers => "the external target is not the earlier export's",
            Self::AlreadyRedelivered => "another export already re-delivered the earlier export",
        })
    }
}

/// Link the export about to be recorded (`export`, the next number) to the
/// earlier export it re-delivers. `target_matches` is the application's
/// byte comparison of the new target text with the earlier export's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkRedelivery {
    pub topic_id: Uuid,
    pub linked_by: Uuid,
    pub previous_export: u64,
    pub export: u64,
    pub target_matches: bool,
}

/// Export one previewed bundle. Everything the event records comes from the
/// command; the application has already judged the bundle on its snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportHandoff {
    pub topic_id: Uuid,
    pub exported_by: Uuid,
    pub schema_version: u32,
    pub bundle_sha256: String,
    pub bundle: ContentRef,
    pub target: ContentRef,
    pub purpose: ContentRef,
    pub items: Vec<ExportedItem>,
    pub inputs: Vec<ExportInput>,
}

/// State that one delivery was given to its recipient.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmDelivery {
    pub topic_id: Uuid,
    pub confirmed_by: Uuid,
    pub export: u64,
    pub delivered_on_micros: i64,
    pub recorded_at_micros: i64,
}

fn is_member(facts: &TopicAccessFacts, topic_id: Uuid, principal: Uuid) -> bool {
    topic_id == facts.topic_id && facts.members.contains(&principal)
}

/// The start of the UTC day `micros` falls in.
pub fn day_start(micros: i64) -> i64 {
    micros.div_euclid(MICROS_PER_DAY) * MICROS_PER_DAY
}

/// Whether `text` is exactly 64 lower-case hex characters.
pub fn is_sha256_hex(text: &str) -> bool {
    text.len() == BUNDLE_SHA256_LEN
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn item_order(item: &ExportedItem) -> (u8, u8, u64) {
    use crate::artifact::generated::GeneratedArtifactKind as K;
    match item {
        ExportedItem::OfficialRecord { .. } => (0, 0, 0),
        ExportedItem::ArtifactDraft { kind, .. } => (
            1,
            match kind {
                K::Prd => 0,
                K::Ux => 1,
                K::Architecture => 2,
                K::Epic => 3,
                K::Story => 4,
            },
            0,
        ),
        ExportedItem::Concept { concept, .. } => (2, 0, *concept),
        ExportedItem::Relation { relation, .. } => (3, 0, *relation),
    }
}

fn items_valid(items: &[ExportedItem]) -> bool {
    if items.is_empty() || items.len() > MAX_HANDOFF_ITEMS {
        return false;
    }
    // Strictly ascending in the bundle's order: no item twice.
    if !items
        .windows(2)
        .all(|pair| item_order(&pair[0]) < item_order(&pair[1]))
    {
        return false;
    }
    items.iter().all(|item| match item {
        ExportedItem::OfficialRecord {
            official_version,
            official_event_id,
        } => *official_version >= 1 && !official_event_id.is_nil(),
        ExportedItem::ArtifactDraft {
            version,
            draft_event_id,
            ..
        } => *version >= 1 && !draft_event_id.is_nil(),
        ExportedItem::Concept { concept, meanings } => {
            *concept >= 1
                && !meanings.is_empty()
                && meanings.len() <= MAX_ITEM_MEANINGS
                && meanings
                    .iter()
                    .all(|meaning| meaning.meaning >= 1 && meaning.version >= 1)
                && meanings
                    .windows(2)
                    .all(|pair| pair[0].meaning < pair[1].meaning)
        }
        ExportedItem::Relation { relation, version } => *relation >= 1 && *version >= 1,
    })
}

/// At most [`MAX_EXPORT_INPUTS`] inputs, strictly ascending, each naming a
/// recorded event and, with a text, a recorded version of it.
fn inputs_valid(inputs: &[ExportInput]) -> bool {
    inputs.len() <= MAX_EXPORT_INPUTS
        && inputs.iter().all(|input| {
            !input.event_id.is_nil()
                && input
                    .content
                    .as_ref()
                    .is_none_or(|content| content.version >= 1 && !content.content_id.is_nil())
        })
        && inputs
            .windows(2)
            .all(|pair| pair[0].sort_key() < pair[1].sort_key())
}

/// The checks every recorded export satisfies, in order: the bundle schema
/// this build records, a bundle digest, items and inputs in their fixed
/// order, first-version references of three distinct texts, then a topic, an
/// exporter and a topic version. Used by the decision and by the fold, so a
/// stored export that fails is never accepted.
pub fn check_exported(export: &HandoffExported) -> Result<(), DeliveryError> {
    if export.schema_version != EXPORT_SCHEMA_VERSION {
        return Err(DeliveryError::InvalidSchema);
    }
    if !is_sha256_hex(&export.bundle_sha256) {
        return Err(DeliveryError::InvalidDigest);
    }
    if !items_valid(&export.items) {
        return Err(DeliveryError::InvalidItems);
    }
    if !inputs_valid(&export.inputs) {
        return Err(DeliveryError::TooManyInputs);
    }
    let texts = [&export.bundle, &export.target, &export.purpose];
    if texts
        .iter()
        .any(|text| text.version != 1 || text.content_id.is_nil())
        || texts[0].content_id == texts[1].content_id
        || texts[0].content_id == texts[2].content_id
        || texts[1].content_id == texts[2].content_id
    {
        return Err(DeliveryError::InvalidReference);
    }
    if export.topic_id.is_nil() || export.exported_by.is_nil() || export.topic_version == 0 {
        return Err(DeliveryError::MissingField);
    }
    Ok(())
}

/// The checks every recorded delivery statement satisfies on its own, in
/// order: a day after the epoch that is a UTC midnight, a digest, then a
/// topic, a confirmer, the export's event id and a topic version.
pub fn check_confirmed(confirmed: &HandoffDeliveryConfirmed) -> Result<(), DeliveryError> {
    if confirmed.delivered_on_micros <= 0 || confirmed.delivered_on_micros % MICROS_PER_DAY != 0 {
        return Err(DeliveryError::InvalidDate);
    }
    if !is_sha256_hex(&confirmed.bundle_sha256) {
        return Err(DeliveryError::InvalidDigest);
    }
    if confirmed.topic_id.is_nil()
        || confirmed.confirmed_by.is_nil()
        || confirmed.export_event_id.is_nil()
        || confirmed.topic_version == 0
    {
        return Err(DeliveryError::MissingField);
    }
    Ok(())
}

/// Whether a delivery stream already belongs to another topic.
fn other_topic(state: &DeliveryState, topic_id: Uuid) -> bool {
    state.topic().is_some_and(|topic| topic != topic_id)
}

/// Records one export: any current topic member may. In order: membership,
/// the stream's own topic, the next export number, then the command's own
/// shape ([`check_exported`]).
pub fn decide_export(
    facts: &TopicAccessFacts,
    state: &DeliveryState,
    command: ExportHandoff,
) -> Result<HandoffExported, DeliveryError> {
    if !is_member(facts, command.topic_id, command.exported_by) {
        return Err(DeliveryError::NotMember);
    }
    if other_topic(state, command.topic_id) {
        return Err(DeliveryError::OutOfOrder);
    }
    let export = state.next_export().ok_or(DeliveryError::Overflow)?;
    let exported = HandoffExported {
        export,
        topic_id: command.topic_id,
        exported_by: command.exported_by,
        topic_version: facts.version,
        schema_version: command.schema_version,
        bundle_sha256: command.bundle_sha256,
        bundle: command.bundle,
        target: command.target,
        purpose: command.purpose,
        items: command.items,
        inputs: command.inputs,
    };
    check_exported(&exported)?;
    Ok(exported)
}

/// Whether a delivery day lies past the recording time plus the leeway.
fn dated_after_recording(delivered_on_micros: i64, recorded_at_micros: i64) -> bool {
    delivered_on_micros > recorded_at_micros.saturating_add(SOURCE_TIME_LEEWAY_MICROS)
}

/// Records one delivery statement: any current topic member may, once per
/// export, without judging the items again (the bytes left when they were
/// exported). In order: membership, the stream's own topic, the export, no
/// earlier delivery of it, for an export linked as a re-delivery that no other
/// export linked to the same earlier export has a delivery, a day after the
/// epoch (UTC midnight), the day
/// against the recording time plus the leeway, the day against the day the
/// export was recorded, then the next delivery number.
pub fn decide_confirm_delivery(
    facts: &TopicAccessFacts,
    state: &DeliveryState,
    command: ConfirmDelivery,
) -> Result<HandoffDeliveryConfirmed, DeliveryError> {
    if !is_member(facts, command.topic_id, command.confirmed_by) {
        return Err(DeliveryError::NotMember);
    }
    if other_topic(state, command.topic_id) {
        return Err(DeliveryError::OutOfOrder);
    }
    let record = state
        .export(command.export)
        .ok_or(DeliveryError::UnknownExport)?;
    if record.delivery.is_some() {
        return Err(DeliveryError::AlreadyDelivered);
    }
    if let Some(previous) = record.previous_export {
        if state
            .delivered_successor(previous, Some(command.export))
            .is_some()
        {
            return Err(DeliveryError::Redelivery(
                RedeliveryError::AlreadyRedelivered,
            ));
        }
    }
    if command.delivered_on_micros <= 0
        || command.delivered_on_micros.rem_euclid(MICROS_PER_DAY) != 0
    {
        return Err(DeliveryError::InvalidDate);
    }
    if dated_after_recording(command.delivered_on_micros, command.recorded_at_micros) {
        return Err(DeliveryError::DeliveredInFuture);
    }
    if command.delivered_on_micros < day_start(record.recorded_at_micros) {
        return Err(DeliveryError::DeliveredBeforeExport);
    }
    let delivery = state.next_delivery().ok_or(DeliveryError::Overflow)?;
    Ok(HandoffDeliveryConfirmed {
        delivery,
        export: record.exported.export,
        export_event_id: record.event_id,
        topic_id: command.topic_id,
        bundle_sha256: record.exported.bundle_sha256.clone(),
        confirmed_by: command.confirmed_by,
        delivered_on_micros: command.delivered_on_micros,
        topic_version: facts.version,
    })
}

/// The checks every recorded link satisfies on its own, in order: numbers
/// that follow (a later export than the one it re-delivers, which is not the
/// first), a digest, then a topic, a person and a topic version.
pub fn check_linked(linked: &HandoffRedeliveryLinked) -> Result<(), DeliveryError> {
    if linked.previous_export == 0 || linked.previous_export >= linked.export {
        return Err(DeliveryError::InvalidLink);
    }
    if !is_sha256_hex(&linked.previous_bundle_sha256) {
        return Err(DeliveryError::InvalidDigest);
    }
    if linked.topic_id.is_nil() || linked.linked_by.is_nil() || linked.topic_version == 0 {
        return Err(DeliveryError::MissingField);
    }
    Ok(())
}

/// Records that the export about to be recorded re-delivers an earlier one:
/// any current topic member may, on the stream as it is before that export.
/// In order: membership, the stream's own topic, the number the export will
/// get, the earlier export, its recorded delivery, that no other export
/// re-delivering it has a recorded delivery (the chain is linear), then the
/// target. Branches that were exported but never delivered do not block:
/// only the first delivery statement of a branch wins.
pub fn decide_redelivery_link(
    facts: &TopicAccessFacts,
    state: &DeliveryState,
    command: LinkRedelivery,
) -> Result<HandoffRedeliveryLinked, DeliveryError> {
    if !is_member(facts, command.topic_id, command.linked_by) {
        return Err(DeliveryError::NotMember);
    }
    if other_topic(state, command.topic_id) {
        return Err(DeliveryError::OutOfOrder);
    }
    if state.next_export() != Some(command.export) {
        return Err(DeliveryError::OutOfOrder);
    }
    let previous = state
        .export(command.previous_export)
        .ok_or(DeliveryError::Redelivery(RedeliveryError::Missing))?;
    if previous.delivery.is_none() {
        return Err(DeliveryError::Redelivery(RedeliveryError::NotDelivered));
    }
    if let Some(by) = state.delivered_successor(command.previous_export, None) {
        return Err(DeliveryError::Redelivery(RedeliveryError::NotLatest { by }));
    }
    if !command.target_matches {
        return Err(DeliveryError::Redelivery(RedeliveryError::TargetDiffers));
    }
    let linked = HandoffRedeliveryLinked {
        topic_id: command.topic_id,
        topic_version: facts.version,
        export: command.export,
        previous_export: command.previous_export,
        previous_bundle_sha256: previous.exported.bundle_sha256.clone(),
        linked_by: command.linked_by,
    };
    check_linked(&linked)?;
    Ok(linked)
}
