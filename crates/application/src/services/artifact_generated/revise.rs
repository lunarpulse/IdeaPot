// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The two commands after a draft exists: updating the newest draft of a kind
//! and marking one reviewed version of a kind as an official artifact. A draft
//! is addressed by its kind and its number; the newest-version rule, the
//! already-marked rule and the part judgement never look at another kind's
//! draft of the same number.
//!
//! Both follow the generation's order: person check, pure validation, the
//! topic command key and request digest, one `member_snapshot` (`not found`
//! for a non-member or a missing topic), the action's own current permission
//! (any current member updates, only a current related member marks), and
//! only then an idempotent replay, so a retry by a member who lost the right
//! is refused and a member who still holds it gets the original receipt
//! whatever changed since. Then, on the same snapshot: the expected versions
//! (`Conflict`), the newest-version rule, the readable source, the part
//! judgement and one atomic batch. Each batch declares the topic, official,
//! generated and every used source stream and the topic-wide snapshot guard,
//! so a source, a share or a member change after the judgement is a
//! `Conflict` and nothing is written.
use super::super::concept::impact::ConceptImpact;
use super::super::official::{current_official, CurrentOfficial};
use super::super::reconsideration::fold_reconsiderations;
use super::super::topic_command::{member_snapshot, person, topic_command_key};
use super::super::workbench::WorkbenchError;
use super::super::{context_reason, observe, premise};
use super::commands::{cannot_compose, checked_kind, generated_error, load_bodies, stored_receipt};
use super::context::{collect, Collected};
use super::digest::{mark_digest, update_digest};
use super::impact::derive;
use super::judge::{judge, Judgement};
use super::kind::{label, with_article};
use super::read::readable_body;
use super::render::{preamble, render_section, split_draft, Bodies};
use super::{
    fold_generated, ArtifactPorts, MarkArtifactReceipt, MarkArtifactRequest, StoredReceipt,
    UpdateArtifactReceipt, UpdateArtifactRequest, MARK_COMMAND_TYPE, SERVICE, UPDATE_COMMAND_TYPE,
};
use crate::{
    CommitBatch, CommitReceipt, ContentRef, ContentWrite, DomainEvent, DraftPart, DraftRecord,
    ExpectedStreamVersion, GeneratedArtifactError, GeneratedArtifactEvent, GeneratedArtifactKind,
    GeneratedArtifactState, IdempotencyRecord, MarkVersion, PartBasis, Principal,
    RecordedDomainEvent, RegenerateParts, TopicSnapshotGuard, Uuid, WorkbenchSnapshot,
    DRAFT_SECTIONS,
};
use ideapot_domain::agreement::official_stream_id;
use ideapot_kernel::hashchain::EventHeader;
use std::collections::BTreeMap;

const NOT_HUMAN_UPDATE: &str = "Only a person can update an artifact draft.";
const NOT_HUMAN_MARK: &str = "Only a person can mark an artifact version.";
pub(super) const SOURCE_UNAVAILABLE: &str = "Source unavailable; draft cannot be displayed.";
const UPDATE_UNDETERMINED: &str =
    "Affected part: undetermined. The draft cannot be updated until the affected part is known.";
const MARK_UNDETERMINED: &str = "Affected part: undetermined. This version cannot be marked as an \
     official artifact until the affected part is known.";
const REVIEW_NEEDED: &str =
    "Review needed: update the draft before marking it as an official artifact.";

fn invalid(text: &str) -> WorkbenchError {
    WorkbenchError::Invalid(text.into())
}

fn no_draft(kind: GeneratedArtifactKind) -> WorkbenchError {
    WorkbenchError::Invalid(format!("There is no {} draft yet.", label(kind)))
}

fn no_official(kind: GeneratedArtifactKind) -> WorkbenchError {
    WorkbenchError::Invalid(format!(
        "Official content is required for {} draft.",
        with_article(kind)
    ))
}

fn bad_boundaries(kind: GeneratedArtifactKind) -> WorkbenchError {
    let label = label(kind);
    WorkbenchError::Invalid(format!(
        "The stored {label} draft text no longer has the template's section boundaries; generate a new {label} draft instead."
    ))
}

fn lineage_limit(kind: GeneratedArtifactKind) -> WorkbenchError {
    let label = label(kind);
    WorkbenchError::Invalid(format!(
        "The updated {label} draft would exceed the lineage limit; generate a new {label} draft instead."
    ))
}

fn nothing_to_update(kind: GeneratedArtifactKind) -> WorkbenchError {
    WorkbenchError::Invalid(format!(
        "The {} draft already reflects the current topic input; there is nothing to update.",
        label(kind)
    ))
}

/// A missing body is a source that can no longer be shown; any other failure
/// stays what it is.
fn source_gap(error: WorkbenchError) -> WorkbenchError {
    match error {
        WorkbenchError::Unavailable => invalid(SOURCE_UNAVAILABLE),
        other => other,
    }
}

/// What one command judged on its snapshot about the newest draft.
struct Judged<'a> {
    latest: &'a DraftRecord,
    current: CurrentOfficial,
    collected: Collected,
    judgement: Judgement,
    /// The stored text of the newest draft.
    text: String,
}

/// The checks both commands share, on the snapshot they hold: the official
/// record, the three expected versions, the newest draft of `kind`, its
/// readable source and the part judgement. `named` is the draft number the
/// member read (the update's base or the mark's version): a lower number than
/// the newest of `kind` is a `Conflict`.
async fn judge_latest<'a>(
    ports: &ArtifactPorts<'_>,
    snapshot: &WorkbenchSnapshot,
    generated: &'a GeneratedArtifactState,
    viewer: Uuid,
    kind: GeneratedArtifactKind,
    expected: [u64; 3],
    named: u64,
) -> Result<Judged<'a>, WorkbenchError> {
    let facts = &snapshot.access.facts;
    let current = current_official(snapshot)?.ok_or_else(|| no_official(kind))?;
    let [topic_version, official_version, generated_version] = expected;
    if topic_version != facts.version
        || official_version != current.official_stream_version
        || generated_version != generated.version
    {
        return Err(WorkbenchError::Conflict);
    }
    let latest = generated.latest(kind).ok_or_else(|| no_draft(kind))?;
    if named != latest.generated.version {
        return Err(if named < latest.generated.version {
            WorkbenchError::Conflict
        } else {
            generated_error(kind, GeneratedArtifactError::NoSuchVersion)
        });
    }
    let collected = collect(snapshot, viewer, &current)?;
    let text = readable_body(ports.content, latest, Some(&collected))
        .await
        .ok_or_else(|| invalid(SOURCE_UNAVAILABLE))?;
    let (_, reconsiderations) = fold_reconsiderations(snapshot)?;
    let premises = premise::recorded_changes(snapshot);
    let causes = context_reason::causes_since(viewer, snapshot, &premises, 0, None);
    let concept = ConceptImpact::of(snapshot)?;
    let impacts = derive(snapshot, generated, &reconsiderations, &causes, &concept);
    let judgement = judge(
        generated,
        latest,
        current.event_id,
        &collected.lineage(),
        &impacts,
    );
    Ok(Judged {
        latest,
        current,
        collected,
        judgement,
        text,
    })
}

/// The expected versions and the topic-wide guard both commands declare.
fn batch(
    snapshot: &WorkbenchSnapshot,
    judged: &Judged<'_>,
    generated_version: u64,
    event: RecordedDomainEvent,
    content_writes: Vec<ContentWrite>,
    idempotency: IdempotencyRecord,
) -> CommitBatch {
    let topic_id = snapshot.access.facts.topic_id;
    let mut expected = BTreeMap::new();
    expected.insert(topic_id, snapshot.access.facts.version);
    expected.insert(
        official_stream_id(topic_id),
        judged.current.official_stream_version,
    );
    expected.insert(
        crate::generated_artifact_stream_id(topic_id),
        generated_version,
    );
    for (stream, version) in &judged.collected.streams {
        expected.entry(*stream).or_insert(*version);
    }
    CommitBatch {
        topic_guard: Some(TopicSnapshotGuard::for_topic(
            topic_id,
            snapshot.access.authorization_position,
        )),
        expected_versions: expected
            .into_iter()
            .map(|(stream_id, version)| ExpectedStreamVersion { stream_id, version })
            .collect(),
        events: vec![event],
        content_writes,
        attachment_writes: Vec::new(),
        reservation_judged_at_micros: None,
        idempotency,
    }
}

fn recorded(
    ports: &ArtifactPorts<'_>,
    principal: &Principal,
    key: Uuid,
    topic_id: Uuid,
    event: GeneratedArtifactEvent,
) -> RecordedDomainEvent {
    let event = DomainEvent::GeneratedArtifact(event);
    RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: ports.ids.next_event_id(),
            causation_id: key,
            correlation_id: key,
            actor: principal.actor.clone(),
            recorded_at: ports.clock.now_micros(),
            stream_id: crate::generated_artifact_stream_id(topic_id),
            payload: crate::canonicalize(&event),
        },
        event,
    }
}

/// Updates the newest draft of the requested kind: renders again only the
/// parts the current input reaches (judged on the same snapshot as every other check) and keeps
/// the other parts' bytes, lineage and basis. `Affected part: undetermined`,
/// an unreadable source and nothing to update are definite refusals with no
/// write; a stale expected version or base is a `Conflict`.
pub async fn update_artifact(
    ports: &ArtifactPorts<'_>,
    principal: &Principal,
    request: UpdateArtifactRequest,
) -> Result<UpdateArtifactReceipt, WorkbenchError> {
    let topic_id = request.topic_id;
    observe::command(
        SERVICE,
        UPDATE_COMMAND_TYPE,
        topic_id,
        update_inner(ports, principal, request),
    )
    .await
}

async fn update_inner(
    ports: &ArtifactPorts<'_>,
    principal: &Principal,
    request: UpdateArtifactRequest,
) -> Result<(UpdateArtifactReceipt, bool), WorkbenchError> {
    let principal_id = person(principal, NOT_HUMAN_UPDATE)?;
    let kind = checked_kind(&request.kind)?;
    let topic_id = request.topic_id;
    let key = topic_command_key(
        principal_id,
        UPDATE_COMMAND_TYPE,
        topic_id,
        request.command_id,
    );
    let digest = update_digest(&request, kind);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    // Authorized above, so a replay is served only to a current member.
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        let (version, cursor) = stored_receipt(&stored.result_bytes, stored.cursor_tokens)?;
        return Ok((UpdateArtifactReceipt { version, cursor }, true));
    }
    let facts = &snapshot.access.facts;
    let generated = fold_generated(&snapshot)?;
    let judged = judge_latest(
        ports,
        &snapshot,
        &generated,
        principal_id,
        kind,
        [
            request.topic_version,
            request.official_version,
            request.generated_version,
        ],
        request.base_version,
    )
    .await?;
    if judged.judgement.undetermined {
        return Err(invalid(UPDATE_UNDETERMINED));
    }
    if judged.judgement.affected.is_empty() {
        return Err(nothing_to_update(kind));
    }
    let split = split_draft(kind, &judged.text).map_err(|_| bad_boundaries(kind))?;

    // Only the parts the input reaches are rendered, from only the bodies
    // they read; every other part's bytes come from the stored text.
    let mut refs: Vec<&ContentRef> = Vec::new();
    for section in judged.judgement.affected.keys() {
        refs.extend(judged.collected.section_refs(*section));
    }
    let bodies = load_bodies(ports.content, &refs, Bodies::default())
        .await
        .map_err(source_gap)?;
    let new_version = generated
        .next_version(kind)
        .ok_or_else(|| cannot_compose(kind))?;
    let basis = PartBasis {
        rendered_version: new_version,
        topic_version: facts.version,
        official_event_id: judged.current.event_id,
        official_version: judged.current.record.official_version,
        wording_version: judged.current.record.wording_version,
        official_topic_version: judged.current.record.topic_version,
    };
    let mut text = preamble(kind);
    let mut parts: Vec<DraftPart> = Vec::with_capacity(DRAFT_SECTIONS.len());
    for (index, section) in DRAFT_SECTIONS.iter().enumerate() {
        let kept = judged
            .latest
            .part(*section)
            .ok_or_else(|| cannot_compose(kind))?
            .clone();
        if judged.judgement.affected.contains_key(section) {
            text.push_str(
                &render_section(kind, *section, &judged.collected, &bodies)
                    .map_err(|_| source_gap(WorkbenchError::Unavailable))?,
            );
            parts.push(DraftPart {
                section: *section,
                basis,
                lineage: judged.collected.lineage_of(*section),
            });
        } else {
            text.push_str(split.sections[index]);
            parts.push(kept);
        }
    }
    let causes = judged.judgement.causes();
    if parts.iter().map(|part| part.lineage.len()).sum::<usize>() > crate::MAX_LINEAGE_ENTRIES
        || causes.len() > crate::MAX_PART_CAUSES
    {
        return Err(lineage_limit(kind));
    }
    let body = ContentRef {
        content_id: ports.ids.next_uuid(),
        version: 1,
    };
    let event = crate::decide_regenerate(
        &generated,
        facts,
        RegenerateParts {
            topic_id,
            regenerated_by: principal_id,
            kind,
            base_version: request.base_version,
            generated_topic_version: facts.version,
            body: body.clone(),
            parts,
            causes,
        },
    )
    .map_err(|error| generated_error(kind, error))?;
    let version = event.version;
    let result_bytes =
        serde_json::to_vec(&StoredReceipt { version }).map_err(|_| WorkbenchError::Unavailable)?;
    let recorded = recorded(
        ports,
        principal,
        key.key,
        topic_id,
        GeneratedArtifactEvent::DraftPartsRegenerated(event),
    );
    let committed: CommitReceipt = ports
        .commit
        .commit(batch(
            &snapshot,
            &judged,
            generated.version,
            recorded,
            vec![ContentWrite {
                reference: body,
                body: text,
            }],
            IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes,
            },
        ))
        .await?;
    let (version, cursor) = stored_receipt(&committed.result_bytes, committed.cursor_tokens)?;
    Ok((UpdateArtifactReceipt { version, cursor }, false))
}

/// Marks one exact draft (a kind and a version) as an official artifact. Only a current
/// related member may, and only for the newest version whose source is
/// readable and which the current input does not reach; an older version, a
/// version that changed or an undetermined scope is refused with no write,
/// and a version already marked is a definite no-op refusal (the same command
/// id replays the original receipt).
pub async fn mark_artifact_official(
    ports: &ArtifactPorts<'_>,
    principal: &Principal,
    request: MarkArtifactRequest,
) -> Result<MarkArtifactReceipt, WorkbenchError> {
    let topic_id = request.topic_id;
    observe::command(
        SERVICE,
        MARK_COMMAND_TYPE,
        topic_id,
        mark_inner(ports, principal, request),
    )
    .await
}

async fn mark_inner(
    ports: &ArtifactPorts<'_>,
    principal: &Principal,
    request: MarkArtifactRequest,
) -> Result<(MarkArtifactReceipt, bool), WorkbenchError> {
    let principal_id = person(principal, NOT_HUMAN_MARK)?;
    let kind = checked_kind(&request.kind)?;
    let topic_id = request.topic_id;
    let key = topic_command_key(
        principal_id,
        MARK_COMMAND_TYPE,
        topic_id,
        request.command_id,
    );
    let digest = mark_digest(&request, kind);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    if !snapshot.access.facts.related.contains(&principal_id) {
        return Err(generated_error(kind, GeneratedArtifactError::NotRelated));
    }
    // Authorized above, so a replay is served only to a current related member.
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        let (version, cursor) = stored_receipt(&stored.result_bytes, stored.cursor_tokens)?;
        return Ok((MarkArtifactReceipt { version, cursor }, true));
    }
    let facts = &snapshot.access.facts;
    let generated = fold_generated(&snapshot)?;
    let judged = judge_latest(
        ports,
        &snapshot,
        &generated,
        principal_id,
        kind,
        [
            request.topic_version,
            request.official_version,
            request.generated_version,
        ],
        request.version,
    )
    .await?;
    if generated.mark_of(kind, request.version).is_some() {
        return Err(generated_error(kind, GeneratedArtifactError::AlreadyMarked));
    }
    if judged.judgement.undetermined {
        return Err(invalid(MARK_UNDETERMINED));
    }
    if !judged.judgement.affected.is_empty() {
        return Err(invalid(REVIEW_NEEDED));
    }
    // The text must still have the template's boundaries and every input the
    // draft consumed must still be readable, as an update requires.
    split_draft(kind, &judged.text).map_err(|_| bad_boundaries(kind))?;
    load_bodies(
        ports.content,
        &judged.collected.content_refs(),
        Bodies::default(),
    )
    .await
    .map_err(source_gap)?;
    let event = crate::decide_mark(
        &generated,
        facts,
        MarkVersion {
            topic_id,
            marked_by: principal_id,
            kind,
            version: request.version,
            marked_topic_version: facts.version,
        },
    )
    .map_err(|error| generated_error(kind, error))?;
    let version = event.version;
    let result_bytes =
        serde_json::to_vec(&StoredReceipt { version }).map_err(|_| WorkbenchError::Unavailable)?;
    let recorded = recorded(
        ports,
        principal,
        key.key,
        topic_id,
        GeneratedArtifactEvent::ArtifactVersionOfficialMarked(event),
    );
    let committed: CommitReceipt = ports
        .commit
        .commit(batch(
            &snapshot,
            &judged,
            generated.version,
            recorded,
            Vec::new(),
            IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes,
            },
        ))
        .await?;
    let (version, cursor) = stored_receipt(&committed.result_bytes, committed.cursor_tokens)?;
    Ok((MarkArtifactReceipt { version, cursor }, false))
}
