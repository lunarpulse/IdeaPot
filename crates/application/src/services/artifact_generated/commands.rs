// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::super::observe;
use super::super::official::{current_official, official_content_of};
use super::super::topic_command::{member_snapshot, person, raw_line, topic_command_key};
use super::super::workbench::WorkbenchError;
use super::context::collect;
use super::digest::generate_digest;
use super::kind::{draft_kind, parse};
use super::render::{render_draft, Bodies};
use super::{
    fold_generated, ArtifactPorts, GenerateArtifactReceipt, GenerateArtifactRequest, StoredReceipt,
    COMMAND_TYPE, SERVICE,
};
use crate::{
    CommitBatch, CommitReceipt, ContentRef, ContentStorePort, ContentWrite, DomainEvent,
    ExpectedStreamVersion, GenerateDraft, GeneratedArtifactError, GeneratedArtifactEvent,
    GeneratedArtifactKind, IdempotencyRecord, OfficialBasis, Principal, RecordedDomainEvent,
    TopicSnapshotGuard, Uuid, WorkbenchSnapshot,
};
use ideapot_domain::agreement::official_stream_id;
use ideapot_kernel::hashchain::EventHeader;
use ideapot_wire::{MessageCodeWire, RefusalFieldWire};
use std::collections::BTreeMap;

/// The kind a request names: control characters are refused on the raw text
/// before trimming, then exactly one of `prd`, `ux`, `architecture`, `epic`
/// and `story`.
pub(super) fn checked_kind(kind: &str) -> Result<GeneratedArtifactKind, WorkbenchError> {
    let text = raw_line(kind, 16, RefusalFieldWire::DraftKind)?;
    parse(text).ok_or(WorkbenchError::Invalid(MessageCodeWire::UnknownDraftKind))
}

/// The commit batch of a draft command: the topic, official and generated
/// streams at the versions the command judged plus every collected source
/// stream (the first declaration of a stream wins), under the topic-wide
/// snapshot guard. Generation, update and mark all declare exactly this.
pub(super) fn draft_batch(
    snapshot: &WorkbenchSnapshot,
    official_stream_version: u64,
    generated_version: u64,
    streams: &BTreeMap<Uuid, u64>,
    event: RecordedDomainEvent,
    content_writes: Vec<ContentWrite>,
    idempotency: IdempotencyRecord,
) -> CommitBatch {
    let topic_id = snapshot.access.facts.topic_id;
    let mut expected = BTreeMap::new();
    expected.insert(topic_id, snapshot.access.facts.version);
    expected.insert(official_stream_id(topic_id), official_stream_version);
    expected.insert(
        crate::generated_artifact_stream_id(topic_id),
        generated_version,
    );
    for (stream, version) in streams {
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

/// The recorded event of a draft command: the header is built here, so the
/// event id and the clock are read once, in that order.
pub(super) fn draft_event(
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

/// The domain refusal of a command on a draft of `kind`, in the kind's words.
pub(super) fn generated_error(
    kind: GeneratedArtifactKind,
    error: GeneratedArtifactError,
) -> WorkbenchError {
    match error {
        GeneratedArtifactError::NotMember => WorkbenchError::NotFound,
        GeneratedArtifactError::NoOfficial => {
            WorkbenchError::Invalid(MessageCodeWire::DraftNeedsOfficial {
                kind: draft_kind(kind),
            })
        }
        GeneratedArtifactError::NotRelated => {
            WorkbenchError::Invalid(MessageCodeWire::ArtifactNotRelated)
        }
        GeneratedArtifactError::NoSuchVersion => {
            WorkbenchError::Invalid(MessageCodeWire::ArtifactVersionMissing)
        }
        GeneratedArtifactError::AlreadyMarked => {
            WorkbenchError::Invalid(MessageCodeWire::ArtifactAlreadyMarked)
        }
        // The newest draft moved on since the member read: reload and review.
        GeneratedArtifactError::NotLatest => WorkbenchError::Conflict,
        // The same input always fails the same way: a definite refusal, not an
        // unknown outcome a retry could confirm.
        GeneratedArtifactError::OutOfOrder
        | GeneratedArtifactError::InvalidReference
        | GeneratedArtifactError::InvalidLineage => cannot_compose(kind),
    }
}

/// The one safe sentence for a draft the current topic input cannot produce.
pub(super) fn cannot_compose(kind: GeneratedArtifactKind) -> WorkbenchError {
    WorkbenchError::Invalid(MessageCodeWire::DraftCannotBeComposed {
        kind: draft_kind(kind),
    })
}

/// The stored receipt's version and the commit's newest cursor token.
pub(super) fn stored_receipt(
    bytes: &[u8],
    cursor_tokens: Vec<String>,
) -> Result<(u64, String), WorkbenchError> {
    let stored: StoredReceipt =
        serde_json::from_slice(bytes).map_err(|_| WorkbenchError::Unavailable)?;
    let cursor = cursor_tokens
        .into_iter()
        .last()
        .ok_or(WorkbenchError::Unavailable)?;
    Ok((stored.version, cursor))
}

fn receipt(
    bytes: &[u8],
    cursor_tokens: Vec<String>,
) -> Result<GenerateArtifactReceipt, WorkbenchError> {
    let (version, cursor) = stored_receipt(bytes, cursor_tokens)?;
    Ok(GenerateArtifactReceipt { version, cursor })
}

/// Reads every body the draft renders that the official read did not already
/// supply.
pub(super) async fn load_bodies(
    content: &dyn ContentStorePort,
    references: &[&ContentRef],
    mut bodies: Bodies,
) -> Result<Bodies, WorkbenchError> {
    for reference in references {
        if !bodies.contains(reference) {
            let text = content
                .get(reference)
                .await?
                .ok_or(WorkbenchError::Unavailable)?;
            bodies.insert(reference, text);
        }
    }
    Ok(bodies)
}

/// Generates one draft of the requested kind from the topic's current
/// official content.
///
/// Order: person check, pure validation of the raw kind (control characters
/// before trimming, exactly one of the five request texts; no port call), `topic_command_key` and the
/// request digest, command guard with one member snapshot (`not found` for a
/// non-member or missing topic), and only then an idempotent replay, so a
/// retry by a removed member is refused and a current member gets the
/// original receipt whatever changed since. Then, on the same snapshot, the
/// official record (none is an `Invalid` with no write), the stale checks of
/// the topic, official-stream and generated-stream versions, the
/// common-visible context, the deterministic render and one atomic batch: the
/// body, one `DraftGenerated` event on the generated stream and the receipt.
/// The batch declares the topic, official, generated and every used source
/// stream, and the topic-wide snapshot guard.
pub async fn generate_artifact(
    ports: &ArtifactPorts<'_>,
    principal: &Principal,
    request: GenerateArtifactRequest,
) -> Result<GenerateArtifactReceipt, WorkbenchError> {
    let topic_id = request.topic_id;
    observe::command(
        SERVICE,
        COMMAND_TYPE,
        topic_id,
        generate_inner(ports, principal, request),
    )
    .await
}

async fn generate_inner(
    ports: &ArtifactPorts<'_>,
    principal: &Principal,
    request: GenerateArtifactRequest,
) -> Result<(GenerateArtifactReceipt, bool), WorkbenchError> {
    let principal_id = person(principal)?;
    let kind = checked_kind(&request.kind)?;
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, COMMAND_TYPE, topic_id, request.command_id);
    let digest = generate_digest(&request, kind);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    // Authorized above, so a replay is served only to a current member.
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((receipt(&stored.result_bytes, stored.cursor_tokens)?, true));
    }
    let facts = &snapshot.access.facts;
    let generated = fold_generated(&snapshot)?;
    let current = current_official(&snapshot)?
        .ok_or_else(|| generated_error(kind, GeneratedArtifactError::NoOfficial))?;
    if request.topic_version != facts.version
        || request.official_version != current.official_stream_version
        || request.generated_version != generated.version
    {
        return Err(WorkbenchError::Conflict);
    }
    let collected = collect(&snapshot, principal_id, &current)?;
    let official = official_content_of(&snapshot, principal_id, ports.content).await?;
    let record = official
        .records
        .first()
        .filter(|record| record.event_id == current.event_id)
        .ok_or_else(|| cannot_compose(kind))?;
    let mut known = Bodies::default();
    known.insert(&record.wording_ref, record.wording.clone());
    if let (Some(reference), Some(text)) = (&record.conditions_ref, &record.conditions) {
        known.insert(reference, text.clone());
    }
    if let (Some(reference), Some(text)) = (&record.uncertainty_ref, &record.uncertainty) {
        known.insert(reference, text.clone());
    }
    let bodies = load_bodies(ports.content, &collected.content_refs(), known).await?;
    let text = render_draft(kind, &collected, &bodies).map_err(|_| cannot_compose(kind))?;

    let body = ContentRef {
        content_id: ports.ids.next_uuid(),
        version: 1,
    };
    let draft = crate::decide_generate(
        &generated,
        facts,
        GenerateDraft {
            topic_id,
            generated_by: principal_id,
            kind,
            generated_topic_version: facts.version,
            official: Some(OfficialBasis {
                event_id: current.event_id,
                official_version: current.record.official_version,
                wording_version: current.record.wording_version,
                topic_version: current.record.topic_version,
            }),
            body: body.clone(),
            lineage: collected.lineage(),
        },
    )
    .map_err(|error| generated_error(kind, error))?;
    let version = draft.version;

    let recorded = draft_event(
        ports,
        principal,
        key.key,
        topic_id,
        GeneratedArtifactEvent::DraftGenerated(draft),
    );
    let result_bytes =
        serde_json::to_vec(&StoredReceipt { version }).map_err(|_| WorkbenchError::Unavailable)?;
    let committed: CommitReceipt = ports
        .commit
        .commit(draft_batch(
            &snapshot,
            current.official_stream_version,
            generated.version,
            &collected.streams,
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
    Ok((
        receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::GENERATED_ARTIFACT_KINDS;
    use ideapot_wire::DraftKindWire;

    #[test]
    fn deterministic_failures_are_definite_and_carry_no_detail() {
        let prd = GeneratedArtifactKind::Prd;
        for error in [
            GeneratedArtifactError::OutOfOrder,
            GeneratedArtifactError::InvalidReference,
            GeneratedArtifactError::InvalidLineage,
        ] {
            assert_eq!(generated_error(prd, error), cannot_compose(prd));
        }
        assert_eq!(
            generated_error(prd, GeneratedArtifactError::NotMember),
            WorkbenchError::NotFound
        );
        assert_eq!(
            generated_error(prd, GeneratedArtifactError::NoOfficial),
            WorkbenchError::Invalid(MessageCodeWire::DraftNeedsOfficial {
                kind: DraftKindWire::Prd
            })
        );
        assert_eq!(
            cannot_compose(prd),
            WorkbenchError::Invalid(MessageCodeWire::DraftCannotBeComposed {
                kind: DraftKindWire::Prd
            })
        );
    }

    #[test]
    fn every_kind_names_itself_in_its_own_refusals() {
        let names = [
            DraftKindWire::Prd,
            DraftKindWire::Ux,
            DraftKindWire::Architecture,
            DraftKindWire::Epic,
            DraftKindWire::Story,
        ];
        for (kind, name) in GENERATED_ARTIFACT_KINDS.into_iter().zip(names) {
            assert_eq!(
                generated_error(kind, GeneratedArtifactError::NoOfficial),
                WorkbenchError::Invalid(MessageCodeWire::DraftNeedsOfficial { kind: name })
            );
            assert_eq!(
                cannot_compose(kind),
                WorkbenchError::Invalid(MessageCodeWire::DraftCannotBeComposed { kind: name })
            );
        }
    }

    #[test]
    fn the_kind_is_checked_on_the_raw_text_and_is_exactly_one_of_five() {
        for (text, kind) in [
            ("prd", GeneratedArtifactKind::Prd),
            (" ux ", GeneratedArtifactKind::Ux),
            ("architecture", GeneratedArtifactKind::Architecture),
            ("epic", GeneratedArtifactKind::Epic),
            ("story", GeneratedArtifactKind::Story),
        ] {
            assert_eq!(checked_kind(text), Ok(kind), "{text:?}");
        }
        assert_eq!(
            checked_kind(""),
            Err(WorkbenchError::Invalid(MessageCodeWire::Required {
                field: RefusalFieldWire::DraftKind
            }))
        );
        for text in ["PRD", "Ux", "design", "prd ux", "stories", "tasks"] {
            assert_eq!(
                checked_kind(text),
                Err(WorkbenchError::Invalid(MessageCodeWire::UnknownDraftKind)),
                "{text:?}"
            );
        }
        // A control character is refused before trimming can hide it.
        for text in ["prd\n", "\tux", "epic\u{7f}", "story\0"] {
            assert_eq!(
                checked_kind(text),
                Err(WorkbenchError::Invalid(
                    MessageCodeWire::ControlCharacters {
                        field: RefusalFieldWire::DraftKind
                    }
                )),
                "{text:?}"
            );
        }
    }
}
