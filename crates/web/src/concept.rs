// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-06 concepts and meanings: the server functions of the concept,
//! relation and link commands and of the concepts read, the server's tokens
//! (the option values the forms send and the names the server's sentences
//! are tied to) and the addresses other screens link to. The screen itself
//! is `relation_list` (inside the topic frame), the nine forms are
//! `concept_forms`.
use dioxus::prelude::*;
#[cfg(feature = "server")]
use ideapot_kernel::Uuid;
use ideapot_wire::concept::*;
use ideapot_wire::ChangeKind;

/// `Topic` renames a removed member and moves the topic version; `Concept`
/// changes the terms, meanings, relations and links; `Material` and `Share`
/// change which materials a viewer may cite and their numbers; `ClientRelay`
/// changes the statements a source or a link cites; `Claim` (a claim's
/// review) and `Agreement` (the decision wording, its officialization and a
/// reconsideration) change the current version a link's target has now.
pub(crate) const WAKE_KINDS: &[ChangeKind] = &[
    ChangeKind::Topic,
    ChangeKind::Concept,
    ChangeKind::Material,
    ChangeKind::Share,
    ChangeKind::ClientRelay,
    ChangeKind::Claim,
    ChangeKind::Agreement,
];

#[cfg(feature = "server")]
async fn viewer() -> Result<Uuid, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    Uuid::parse_str(&principal.actor.id).map_err(|_| ServerFnError::new("not found"))
}

#[cfg(feature = "server")]
fn service() -> Result<ideapot_application::ConceptService, ServerFnError> {
    let state = crate::app_state::app_state();
    Ok(ideapot_application::ConceptService::new(
        state
            .workbench_read
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state
            .topic_access
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state
            .topic_content
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state.clock_port.clone(),
    ))
}

#[cfg(feature = "server")]
fn result_of(receipt: ideapot_application::ConceptReceipt) -> ConceptResultWire {
    ConceptResultWire {
        concept: receipt.concept,
        meaning: receipt.meaning,
        version: receipt.version,
        cursor: receipt.cursor,
    }
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording.
#[server]
pub async fn create_concept(
    request: CreateConceptWire,
) -> Result<ConceptResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    ideapot_application::create_concept(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::CreateConceptRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            term: request.term,
            text: request.text,
            candidate_snapshot: request.candidate_snapshot,
            sources: request.sources,
        },
    )
    .await
    .map(result_of)
    .map_err(|error| ServerFnError::new(error.to_string()))
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording.
#[server]
pub async fn add_meaning(request: AddMeaningWire) -> Result<ConceptResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    ideapot_application::add_meaning(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::AddMeaningRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            concept: request.concept,
            text: request.text,
            candidate_snapshot: request.candidate_snapshot,
            sources: request.sources,
        },
    )
    .await
    .map(result_of)
    .map_err(|error| ServerFnError::new(error.to_string()))
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording.
#[server]
pub async fn correct_meaning(
    request: CorrectMeaningWire,
) -> Result<ConceptResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    ideapot_application::correct_meaning(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::CorrectMeaningRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            concept: request.concept,
            meaning: request.meaning,
            version: request.version,
            text: request.text,
            reason: request.reason,
            candidate_snapshot: request.candidate_snapshot,
            sources: request.sources,
        },
    )
    .await
    .map(result_of)
    .map_err(|error| ServerFnError::new(error.to_string()))
}

#[cfg(feature = "server")]
fn relation_result_of(receipt: ideapot_application::RelationReceipt) -> RelationResultWire {
    RelationResultWire {
        relation: receipt.relation,
        version: receipt.version,
        cursor: receipt.cursor,
    }
}

#[cfg(feature = "server")]
fn link_result_of(receipt: ideapot_application::LinkReceipt) -> LinkResultWire {
    LinkResultWire {
        version: receipt.version,
        cursor: receipt.cursor,
    }
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording.
#[server]
pub async fn record_relation(
    request: RecordRelationWire,
) -> Result<RelationResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    ideapot_application::record_relation(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::RecordRelationRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            from: request.from,
            to: request.to,
            relation_type: request.relation_type,
            condition: request.condition,
            candidate_snapshot: request.candidate_snapshot,
            sources: request.sources,
        },
    )
    .await
    .map(relation_result_of)
    .map_err(|error| ServerFnError::new(error.to_string()))
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording.
#[server]
pub async fn correct_relation(
    request: CorrectRelationWire,
) -> Result<RelationResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    ideapot_application::correct_relation(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::CorrectRelationRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            relation: request.relation,
            version: request.version,
            from: request.from,
            to: request.to,
            relation_type: request.relation_type,
            condition: request.condition,
            reason: request.reason,
            candidate_snapshot: request.candidate_snapshot,
            sources: request.sources,
        },
    )
    .await
    .map(relation_result_of)
    .map_err(|error| ServerFnError::new(error.to_string()))
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording.
#[server]
pub async fn retract_relation(
    request: RetractRelationWire,
) -> Result<RelationResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    ideapot_application::retract_relation(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::RetractRelationRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            relation: request.relation,
            version: request.version,
            reason: request.reason,
        },
    )
    .await
    .map(relation_result_of)
    .map_err(|error| ServerFnError::new(error.to_string()))
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording.
#[server]
pub async fn record_link(request: RecordLinkWire) -> Result<LinkResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    ideapot_application::record_link(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::RecordLinkRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            meaning: request.meaning,
            target: request.target,
            target_snapshot: request.target_snapshot,
            condition: request.condition,
            candidate_snapshot: request.candidate_snapshot,
            sources: request.sources,
        },
    )
    .await
    .map(link_result_of)
    .map_err(|error| ServerFnError::new(error.to_string()))
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording.
#[server]
pub async fn correct_link(request: CorrectLinkWire) -> Result<LinkResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    ideapot_application::correct_link(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::CorrectLinkRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            link: request.link,
            link_snapshot: request.link_snapshot,
            version: request.version,
            meaning: request.meaning,
            target: request.target,
            target_snapshot: request.target_snapshot,
            condition: request.condition,
            reason: request.reason,
            candidate_snapshot: request.candidate_snapshot,
            sources: request.sources,
        },
    )
    .await
    .map(link_result_of)
    .map_err(|error| ServerFnError::new(error.to_string()))
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording.
#[server]
pub async fn retract_link(request: RetractLinkWire) -> Result<LinkResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    ideapot_application::retract_link(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::RetractLinkRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            link: request.link,
            link_snapshot: request.link_snapshot,
            version: request.version,
            reason: request.reason,
        },
    )
    .await
    .map(link_result_of)
    .map_err(|error| ServerFnError::new(error.to_string()))
}

/// Unreflected read for server tests.
#[cfg(feature = "server")]
pub async fn read_concepts(topic_id: String) -> Result<ConceptsWire, ServerFnError> {
    let viewer = viewer().await?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    service()?
        .read_reflected(viewer, topic)
        .await
        .map(|(value, _)| value)
        .map_err(|error| ServerFnError::new(error.to_string()))
}

/// A non-member topic, an unknown one and an unparseable id are the same "not found".
#[server]
pub async fn read_concepts_reflected(
    topic_id: String,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<ConceptsWire>, ServerFnError> {
    let viewer = viewer().await?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    let (value, position) = service()?
        .read_reflected(viewer, topic)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::live_updates::reflected(value, position, minimum)
}

// ── Addresses and the server's names ──────────────────────────────────────

/// The S-06 screen of a topic; other screens link here.
pub(crate) fn concepts_href(topic_id: impl std::fmt::Display) -> String {
    format!("/topics/{topic_id}/concepts")
}
/// One meaning on S-06 (`li#meaning-{n}`), by its topic-wide public number.
pub(crate) fn meaning_href(topic_id: impl std::fmt::Display, meaning: u64) -> String {
    format!("{}#meaning-{meaning}", concepts_href(topic_id))
}

/// The field names `SERVER_FIELD_ERRORS` ties the concept, relation and link
/// rules to (the controls' labels are the catalog's, the same English words).
pub(crate) const TERM: &str = "Term";
pub(crate) const MEANING: &str = "Meaning";
pub(crate) const REASON: &str = "Correction reason";
pub(crate) const SOURCES: &str = "Sources";
pub(crate) const FROM: &str = "From meaning";
pub(crate) const RELATION_TYPE: &str = "Relation type";
pub(crate) const TO: &str = "To meaning";
pub(crate) const CONDITION: &str = "Condition (optional)";
pub(crate) const LINKED_TARGET: &str = "Linked target";
/// The change reason of a relation or link. Its label says `Change reason`,
/// but the table already ties that name to the S-02 purpose and invariant
/// forms, so the relation and link rules have a name of their own: the S-02
/// forms never show an S-06 sentence and these forms never show an S-02 one.
pub(crate) const CHANGE_REASON: &str = "Change reason of a relation or link";

// ── Option values: the server's tokens ────────────────────────────────────

/// The option value of a relation type: the wire enum's own name.
pub(crate) fn type_key(relation_type: RelationTypeWire) -> &'static str {
    match relation_type {
        RelationTypeWire::DependsOn => "depends_on",
        RelationTypeWire::Disputes => "disputes",
        RelationTypeWire::RelatedTo => "related_to",
    }
}

pub(crate) fn type_of(key: &str) -> Option<RelationTypeWire> {
    crate::relation_list::TYPES
        .into_iter()
        .find(|relation_type| type_key(*relation_type) == key)
}

/// The option value of a meaning end: the exact `(concept, meaning, version)`
/// the member saw, so a retained request resubmits exactly that.
pub(crate) fn end_key(end: &MeaningEndWire) -> String {
    format!("{}-{}-{}", end.concept, end.meaning, end.version)
}

pub(crate) fn end_of(key: &str) -> Option<MeaningEndWire> {
    let mut parts = key.split('-').map(str::parse::<u64>);
    let end = MeaningEndWire {
        concept: parts.next()?.ok()?,
        meaning: parts.next()?.ok()?,
        version: parts.next()?.ok()?,
    };
    parts.next().is_none().then_some(end)
}

pub(crate) fn kind_key(kind: LinkTargetKindWire) -> &'static str {
    match kind {
        LinkTargetKindWire::Claim => "claim",
        LinkTargetKindWire::Decision => "decision",
        LinkTargetKindWire::Official => "official",
        LinkTargetKindWire::Statement => "statement",
    }
}

/// The option value of a target: its kind, number and the version shown.
pub(crate) fn target_key(kind: LinkTargetKindWire, handle: u64, version: u64) -> String {
    format!("{}-{handle}-{version}", kind_key(kind))
}

pub(crate) fn target_of(key: &str) -> Option<LinkTargetChoiceWire> {
    let mut parts = key.split('-');
    let named = parts.next()?;
    let kind = crate::relation_list::KINDS
        .into_iter()
        .find(|kind| kind_key(*kind) == named)?;
    let handle = parts.next()?.parse().ok()?;
    let version = parts.next()?.parse().ok()?;
    parts.next().is_none().then_some(LinkTargetChoiceWire {
        kind,
        handle,
        version,
    })
}

#[cfg(test)]
mod tests;
