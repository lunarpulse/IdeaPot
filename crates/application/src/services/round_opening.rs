// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Application service for opening a deliberation round.
//!
//! The service is a loader/append shell only: it loads constitution facts,
//! verifies the pinned constitution exists in CAS, calls the pure domain
//! `open_round`, assembles the ledger header, then appends one event.

use crate::PortError;
use ideapot_kernel::canonical::{CanonicalBytes, Hash};
use ideapot_kernel::hashchain::{Actor, EventHeader, EventId};
use ideapot_kernel::Uuid;

use crate::ports::constitution_store::{ConstitutionStoreError, ConstitutionStorePort};
use crate::ports::ledger::{AppendResult, LedgerReaderPort, LedgerWriteError, LedgerWriterPort};
use crate::{
    open_round, ConstitutionAmended, DomainError, DomainEvent, EventWithMeta, FrozenPolicyInputs,
    RecordedDomainEvent, VerifiedGenesis,
};

const MAX_ATTEMPTS: u32 = 3;

#[derive(Debug, Clone)]
pub struct OpenRoundInput {
    /// Constitution aggregate stream containing genesis + amendments.
    pub constitution_stream_id: Uuid,
    /// Round stream ID, minted by the edge through `IdPort`.
    pub round_id: Uuid,
    pub command_id: Uuid,
    pub pinned_hash: Hash,
    pub frozen_inputs: FrozenPolicyInputs,
    pub actor: Actor,
    pub event_id: EventId,
    pub recorded_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenRoundResult {
    pub new_version: u64,
    pub sequence_numbers: Vec<i64>,
}

#[derive(Debug)]
pub enum OpenRoundError {
    MissingGenesis,
    Domain(DomainError),
    ConstitutionStore(String),
    Conflict,
    Storage(String),
    Read(PortError),
    InvalidEventCount { count: usize },
}

impl core::fmt::Display for OpenRoundError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::MissingGenesis => write!(f, "constitution stream has no genesis event"),
            Self::Domain(e) => write!(f, "domain error: {e}"),
            Self::ConstitutionStore(msg) => write!(f, "constitution store error: {msg}"),
            Self::Conflict => write!(f, "serialization conflict after max retries"),
            Self::Storage(msg) => write!(f, "storage error: {msg}"),
            Self::Read(e) => write!(f, "read error: {e}"),
            Self::InvalidEventCount { count } => {
                write!(f, "open_round returned {count} events; exactly 1 expected")
            }
        }
    }
}

impl std::error::Error for OpenRoundError {}

impl From<DomainError> for OpenRoundError {
    fn from(e: DomainError) -> Self {
        Self::Domain(e)
    }
}

pub async fn handle_open_round(
    writer: &dyn LedgerWriterPort,
    reader: &dyn LedgerReaderPort,
    constitution_store: &dyn ConstitutionStorePort,
    input: OpenRoundInput,
) -> Result<OpenRoundResult, OpenRoundError> {
    match writer
        .lookup_idempotent(input.round_id, input.command_id)
        .await
    {
        Ok(Some(first_outcome)) => {
            return Ok(OpenRoundResult {
                new_version: first_outcome.new_version,
                sequence_numbers: first_outcome.sequence_numbers,
            });
        }
        Ok(None) => {}
        Err(LedgerWriteError::DuplicateCommand { first_outcome, .. }) => {
            return Ok(OpenRoundResult {
                new_version: first_outcome.new_version,
                sequence_numbers: first_outcome.sequence_numbers,
            });
        }
        Err(LedgerWriteError::SsiConflict) | Err(LedgerWriteError::VersionConflict { .. }) => {}
        Err(LedgerWriteError::StorageError(msg)) => return Err(OpenRoundError::Storage(msg)),
    }

    ensure_pinned_constitution_exists(constitution_store, input.pinned_hash).await?;

    for attempt in 0..MAX_ATTEMPTS {
        if attempt > 0 {
            tracing::debug!(
                attempt,
                round_id = %input.round_id,
                "round-open handler retrying after conflict"
            );
        }

        let constitution_events = reader
            .load_events(input.constitution_stream_id)
            .await
            .map_err(OpenRoundError::Read)?;
        let (genesis, amendments) = constitution_facts(&constitution_events)?;

        let round_events = reader
            .load_events(input.round_id)
            .await
            .map_err(OpenRoundError::Read)?;
        let expected_version = round_events.len() as u64;

        let new_domain_events = open_round(
            &genesis,
            &amendments,
            input.pinned_hash,
            input.frozen_inputs.clone(),
            input.round_id,
        )?;
        if new_domain_events.len() != 1 {
            return Err(OpenRoundError::InvalidEventCount {
                count: new_domain_events.len(),
            });
        }

        let recorded = assemble_recorded_events(
            new_domain_events,
            input.event_id,
            input.command_id,
            input.recorded_at,
            input.actor.clone(),
            input.round_id,
        )?;
        debug_assert!(recorded[0].header.stream_id == input.round_id);
        match &recorded[0].event {
            DomainEvent::RoundOpened(round) => debug_assert!(round.round_id == input.round_id),
            DomainEvent::AiSession(_)
            | DomainEvent::ExpertExchange(_)
            | DomainEvent::Notification(_)
            | DomainEvent::Execution(_)
            | DomainEvent::Reconsideration(_)
            | DomainEvent::ScopeObjection(_)
            | DomainEvent::ClientRelay(_)
            | DomainEvent::GeneratedArtifact(_)
            | DomainEvent::Concept(_)
            | DomainEvent::Delivery(_)
            | DomainEvent::ConnectorScope(_)
            | DomainEvent::DataProcessingApproved(_)
            | DomainEvent::DataProcessingApprovalSet(_)
            | DomainEvent::DataProcessingApprovalRevoked(_)
            | DomainEvent::SharingAdminDesignated(_)
            | DomainEvent::SharingAdminRevoked(_)
            | DomainEvent::SharingDefaultSet(_)
            | DomainEvent::AnchorReceiptRecorded(_)
            | DomainEvent::ArtifactImported(_)
            | DomainEvent::ArtifactVersionCreated(_)
            | DomainEvent::ArtifactLinkedToTopic(_)
            | DomainEvent::ArtifactImpactRecorded(_)
            | DomainEvent::CommentAdded(_)
            | DomainEvent::CommentAnchored(_)
            | DomainEvent::ConstitutionAmended(_)
            | DomainEvent::ConstitutionGenesis(_)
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
            | DomainEvent::MaterialAccessLost(_)
            | DomainEvent::MaterialDeletionRequested(_)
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
            | DomainEvent::TopicKeyQuestionPosed(_)
            | DomainEvent::AlignmentRecorded(_)
            | DomainEvent::StanceRecorded(_)
            | DomainEvent::DecisionProposed(_)
            | DomainEvent::DecisionRevised(_)
            | DomainEvent::DecisionStatementRecorded(_)
            | DomainEvent::DecisionOfficialized(_)
            | DomainEvent::ItemShared(_)
            | DomainEvent::ShareStopped(_)
            | DomainEvent::TopicOpened(_) => {}
        }

        match writer
            .append(
                input.round_id,
                input.command_id,
                expected_version,
                recorded.into_iter().map(EventWithMeta::from).collect(),
            )
            .await
        {
            Ok(AppendResult {
                new_version,
                sequence_numbers,
            }) => {
                return Ok(OpenRoundResult {
                    new_version,
                    sequence_numbers,
                });
            }
            Err(LedgerWriteError::DuplicateCommand { first_outcome, .. }) => {
                return Ok(OpenRoundResult {
                    new_version: first_outcome.new_version,
                    sequence_numbers: first_outcome.sequence_numbers,
                });
            }
            Err(LedgerWriteError::SsiConflict) | Err(LedgerWriteError::VersionConflict { .. }) => {}
            Err(LedgerWriteError::StorageError(msg)) => return Err(OpenRoundError::Storage(msg)),
        }
    }

    Err(OpenRoundError::Conflict)
}

async fn ensure_pinned_constitution_exists(
    constitution_store: &dyn ConstitutionStorePort,
    pinned_hash: Hash,
) -> Result<(), OpenRoundError> {
    match constitution_store.get(pinned_hash).await {
        Ok(_) => Ok(()),
        Err(ConstitutionStoreError::Missing(hash)) => {
            panic!("constitution CAS miss for {hash}: never fall back to current (D33.b)")
        }
        Err(ConstitutionStoreError::IntegrityError(msg))
        | Err(ConstitutionStoreError::StorageError(msg)) => {
            Err(OpenRoundError::ConstitutionStore(msg))
        }
    }
}

fn constitution_facts(
    events: &[RecordedDomainEvent],
) -> Result<(VerifiedGenesis, Vec<ConstitutionAmended>), OpenRoundError> {
    let mut genesis = None;
    let mut amendments = Vec::new();
    for recorded in events {
        match &recorded.event {
            DomainEvent::ConstitutionGenesis(event) => {
                genesis = Some(VerifiedGenesis::from_verified(event.clone()));
            }
            DomainEvent::ConstitutionAmended(event) => amendments.push(event.clone()),
            DomainEvent::AiSession(_)
            | DomainEvent::ExpertExchange(_)
            | DomainEvent::Notification(_)
            | DomainEvent::Execution(_)
            | DomainEvent::Reconsideration(_)
            | DomainEvent::ScopeObjection(_)
            | DomainEvent::ClientRelay(_)
            | DomainEvent::GeneratedArtifact(_)
            | DomainEvent::Concept(_)
            | DomainEvent::Delivery(_)
            | DomainEvent::ConnectorScope(_)
            | DomainEvent::DataProcessingApproved(_)
            | DomainEvent::DataProcessingApprovalSet(_)
            | DomainEvent::DataProcessingApprovalRevoked(_)
            | DomainEvent::SharingAdminDesignated(_)
            | DomainEvent::SharingAdminRevoked(_)
            | DomainEvent::SharingDefaultSet(_)
            | DomainEvent::AnchorReceiptRecorded(_)
            | DomainEvent::ArtifactImported(_)
            | DomainEvent::ArtifactVersionCreated(_)
            | DomainEvent::ArtifactLinkedToTopic(_)
            | DomainEvent::ArtifactImpactRecorded(_)
            | DomainEvent::CommentAdded(_)
            | DomainEvent::CommentAnchored(_)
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
            | DomainEvent::MaterialAccessLost(_)
            | DomainEvent::MaterialDeletionRequested(_)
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
            | DomainEvent::TopicKeyQuestionPosed(_)
            | DomainEvent::AlignmentRecorded(_)
            | DomainEvent::StanceRecorded(_)
            | DomainEvent::DecisionProposed(_)
            | DomainEvent::DecisionRevised(_)
            | DomainEvent::DecisionStatementRecorded(_)
            | DomainEvent::DecisionOfficialized(_)
            | DomainEvent::ItemShared(_)
            | DomainEvent::ShareStopped(_)
            | DomainEvent::TopicOpened(_) => {}
        }
    }
    let Some(genesis) = genesis else {
        return Err(OpenRoundError::MissingGenesis);
    };
    Ok((genesis, amendments))
}

fn assemble_recorded_events(
    new_domain_events: Vec<DomainEvent>,
    event_id: EventId,
    command_id: Uuid,
    recorded_at: i64,
    actor: Actor,
    stream_id: Uuid,
) -> Result<Vec<RecordedDomainEvent>, OpenRoundError> {
    new_domain_events
        .into_iter()
        .map(|event| {
            let payload = assemble_payload(&event);
            Ok(RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id,
                    causation_id: command_id,
                    correlation_id: command_id,
                    actor: actor.clone(),
                    recorded_at,
                    stream_id,
                    payload,
                },
                event,
            })
        })
        .collect()
}

fn assemble_payload(event: &DomainEvent) -> CanonicalBytes {
    crate::canonicalize(event)
}
