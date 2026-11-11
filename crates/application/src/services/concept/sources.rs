// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The sources a viewer may cite, numbered for one snapshot, and the
//! resolution of a request's choices against them.
use super::{WorkbenchError, DUPLICATE_SOURCE, TOO_MANY_SOURCES};
use crate::services::workbench::{Fold, MaterialRefs};
use crate::{AccessService, MaterialAudience, Uuid, WorkbenchSnapshot};
use ideapot_domain::client_relay::{client_relay_stream_id, ClientRelayState};
use ideapot_domain::concept::{ConceptSource, MAX_SOURCES};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::CONCEPT_SOURCE_UNAVAILABLE;
use ideapot_wire::{ConceptSourceChoiceWire, ConceptSourceKindWire};
use std::collections::{BTreeMap, BTreeSet};

/// A material the viewer may cite: visible to the viewer, not withdrawn, not
/// lost and not unconfirmed. Another member's private material is never one,
/// even when it was shared with the viewer.
pub(super) struct MaterialCandidate<'a> {
    /// The viewer's number of this candidate in this snapshot, from 1, in
    /// internal id order.
    pub handle: u64,
    pub material_id: Uuid,
    pub version: u64,
    pub refs: &'a MaterialRefs,
}

/// The viewer's candidate set of one snapshot.
pub(super) struct Candidates<'a> {
    /// Names this set: a hash of every candidate's identity and version, so
    /// it moves only when something the viewer can cite changes and never
    /// because of an activity the viewer cannot see.
    pub snapshot: u64,
    pub materials: Vec<MaterialCandidate<'a>>,
    /// Statement number and current wording version, in number order.
    pub statements: Vec<(u64, u64)>,
}

impl<'a> Candidates<'a> {
    pub(super) fn of(
        viewer: Uuid,
        snapshot: &WorkbenchSnapshot,
        fold: &'a Fold,
        relay: &ClientRelayState,
    ) -> Self {
        let shares = AccessService::<dyn crate::AccessReadPort>::sharing_states(snapshot);
        let facts = &snapshot.access.facts;
        let mut materials = Vec::new();
        for (material_id, refs) in &fold.materials {
            let registration = &refs.registration;
            if registration.topic_id != facts.topic_id
                || refs.excluded()
                || !(registration.audience == MaterialAudience::TopicMembers
                    || registration.registered_by == viewer)
                || !ideapot_domain::access::material_visible(viewer, facts, registration, &shares)
            {
                continue;
            }
            materials.push(MaterialCandidate {
                handle: materials.len() as u64 + 1,
                material_id: *material_id,
                version: refs.version,
                refs,
            });
        }
        let mut statements: Vec<(u64, u64)> = relay
            .statements
            .iter()
            .map(|statement| (statement.recorded.statement, statement.version))
            .collect();
        statements.sort_unstable();
        let mut hasher = Sha256::new();
        hasher.update(b"concept-candidates-v1");
        hasher.update(facts.topic_id.as_bytes());
        hasher.update((materials.len() as u64).to_be_bytes());
        for candidate in &materials {
            hasher.update(candidate.material_id.as_bytes());
            hasher.update(candidate.version.to_be_bytes());
        }
        hasher.update((statements.len() as u64).to_be_bytes());
        for (statement, version) in &statements {
            hasher.update(statement.to_be_bytes());
            hasher.update(version.to_be_bytes());
        }
        let digest: [u8; 32] = hasher.finalize().into();
        let mut head = [0u8; 8];
        head.copy_from_slice(&digest[..8]);
        Self {
            // 53 bits: the name travels through JSON numbers, which a browser
            // client reads as doubles.
            snapshot: u64::from_be_bytes(head) & ideapot_wire::CONCEPT_CANDIDATE_SNAPSHOT_MAX,
            materials,
            statements,
        }
    }

    pub(super) fn material(&self, material_id: Uuid) -> Option<&MaterialCandidate<'a>> {
        self.materials
            .iter()
            .find(|candidate| candidate.material_id == material_id)
    }
}

/// The pure checks of a request's source list, before any port call: at most
/// ten, no zero handle or version, none twice.
pub(super) fn check_choices(choices: &[ConceptSourceChoiceWire]) -> Result<(), WorkbenchError> {
    if choices.len() > MAX_SOURCES {
        return Err(WorkbenchError::Invalid(TOO_MANY_SOURCES.into()));
    }
    let mut seen = BTreeSet::new();
    for choice in choices {
        if choice.handle == 0 || choice.version == 0 {
            return Err(WorkbenchError::Invalid(CONCEPT_SOURCE_UNAVAILABLE.into()));
        }
        let kind = match choice.kind {
            ConceptSourceKindWire::Statement => 0u8,
            ConceptSourceKindWire::Material => 1u8,
        };
        if !seen.insert((kind, choice.handle)) {
            return Err(WorkbenchError::Invalid(DUPLICATE_SOURCE.into()));
        }
    }
    Ok(())
}

/// What the choices resolved to: the source references in request order and
/// the cited streams, each at its judged version, the command must declare so
/// a change to any of them conflicts.
pub(super) struct Resolved {
    pub sources: Vec<ConceptSource>,
    pub streams: BTreeMap<Uuid, u64>,
}

/// Resolves `choices` against the viewer's candidates of this snapshot. A set
/// that differs from the one the viewer chose from is a `Conflict`; a choice
/// that is not a current candidate at the chosen version is the one
/// `Invalid`.
pub(super) fn resolve(
    snapshot: &WorkbenchSnapshot,
    fold: &Fold,
    candidates: &Candidates<'_>,
    candidate_snapshot: u64,
    choices: &[ConceptSourceChoiceWire],
) -> Result<Resolved, WorkbenchError> {
    if candidates.snapshot != candidate_snapshot {
        return Err(WorkbenchError::Conflict);
    }
    let relay_stream = client_relay_stream_id(snapshot.access.facts.topic_id);
    let mut sources = Vec::with_capacity(choices.len());
    let mut streams = BTreeMap::new();
    for choice in choices {
        let version_of = |stream: Uuid| fold.versions.get(&stream).copied().unwrap_or(0);
        let unavailable = || WorkbenchError::Invalid(CONCEPT_SOURCE_UNAVAILABLE.into());
        match choice.kind {
            ConceptSourceKindWire::Statement => {
                candidates
                    .statements
                    .binary_search(&(choice.handle, choice.version))
                    .map_err(|_| unavailable())?;
                streams.insert(relay_stream, version_of(relay_stream));
                sources.push(ConceptSource::ClientStatement {
                    statement: choice.handle,
                    version: choice.version,
                });
            }
            ConceptSourceKindWire::Material => {
                let index = usize::try_from(choice.handle)
                    .ok()
                    .and_then(|handle| handle.checked_sub(1))
                    .ok_or_else(unavailable)?;
                let candidate = candidates
                    .materials
                    .get(index)
                    .filter(|candidate| candidate.version == choice.version)
                    .ok_or_else(unavailable)?;
                // A material's stream id is its own id.
                streams.insert(candidate.material_id, version_of(candidate.material_id));
                sources.push(ConceptSource::Material {
                    material_id: candidate.material_id,
                    version: choice.version,
                });
            }
        }
    }
    Ok(Resolved { sources, streams })
}
