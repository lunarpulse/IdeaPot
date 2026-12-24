// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc,
};

use async_trait::async_trait;
use ideapot_application::testkit::{
    commit_memory::MemoryCommitPort,
    determinism_fakes::{FakeClock, FakeId},
};
use ideapot_application::{
    ask_question, ask_question_with_progress, compose_summary_with_progress, handle_membership,
    open_ai_session, raise_question_limit, resume_ai_session, AccessReadPort,
    AiSessionCommandError, AiSessionEvent, AiSessionReadPort, AiSessionState, AiSessionView,
    CommitBatch, CommitPort, ContentRef, ContentStorePort, DataProcessingApprovalSet, DomainEvent,
    ExpectedStreamVersion, IdPort, IdempotencyKey, IdempotencyRecord, JobProgress,
    MembershipAction, MembershipError, MembershipRequest, ModelAnswer, ModelError, ModelPort,
    ModelRequest, PortError, Principal, RecordedDomainEvent, SessionTurn, TopicAiContext,
    TopicMemberRemoved,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind, EventHeader},
    Uuid,
};
use ideapot_wire::MessageCodeWire;
use ideapot_wire::{stages_of, JobKindWire, ProgressStageWire};
use parking_lot::Mutex;
struct ReadFixture {
    owner: Uuid,
    topic: Uuid,
    session: Option<AiSessionView>,
    approval: Option<(
        DataProcessingApprovalSet,
        ideapot_application::LedgerPosition,
    )>,
}
#[async_trait]
impl AiSessionReadPort for ReadFixture {
    async fn session_content(&self, session_id: Uuid) -> Result<Option<AiSessionView>, PortError> {
        Ok(self
            .session
            .clone()
            .filter(|view| view.state.session_id == session_id))
    }
    async fn session_facts_for_topic(
        &self,
        topic_id: Uuid,
    ) -> Result<Vec<(Uuid, Uuid)>, PortError> {
        Ok(if topic_id == self.topic {
            self.session
                .as_ref()
                .map(|view| vec![(view.state.session_id, view.state.owner_id)])
                .unwrap_or_default()
        } else {
            Vec::new()
        })
    }
    async fn session_facts(
        &self,
        session_id: Uuid,
    ) -> Result<Option<(AiSessionState, u64)>, PortError> {
        Ok(self
            .session
            .as_ref()
            .filter(|view| view.state.session_id == session_id)
            .map(|view| (view.state.clone(), view.version)))
    }
    async fn topic_content(&self, topic_id: Uuid) -> Result<Option<TopicAiContext>, PortError> {
        Ok((topic_id == self.topic).then(|| TopicAiContext {
            topic_id,
            reflected_position: Default::default(),
            title: content_ref(4),
            purpose: content_ref(5),
            title_text: "private title".into(),
            purpose_text: "private purpose".into(),
        }))
    }
    async fn current_data_processing(
        &self,
        _topic_id: Uuid,
        _provider: &str,
        _purpose: &str,
    ) -> Result<
        Option<(
            DataProcessingApprovalSet,
            ideapot_application::LedgerPosition,
        )>,
        PortError,
    > {
        Ok(self.approval.clone())
    }
    async fn expert_request_recipient(&self, _: Uuid, _: Uuid) -> Result<Option<Uuid>, PortError> {
        Ok(None)
    }
    async fn expert_exchanges_for(
        &self,
        _: Uuid,
        _: Uuid,
    ) -> Result<ideapot_application::ParticipantExpertExchanges, PortError> {
        Ok(ideapot_application::ParticipantExpertExchanges {
            entries: Vec::new(),
            position: Default::default(),
        })
    }
}

#[async_trait]
impl ideapot_application::AccessReadPort for ReadFixture {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<ideapot_application::TopicAccessSnapshot>, PortError> {
        Ok(
            (topic_id == self.topic).then(|| ideapot_application::TopicAccessSnapshot {
                facts: ideapot_application::TopicAccessFacts {
                    topic_id,
                    members: [self.owner].into_iter().collect(),
                    related: Default::default(),
                    version: 0,
                },
                authorization_position: ideapot_kernel::LedgerPosition(1),
            }),
        )
    }
    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<ideapot_application::TopicAccessSnapshot>, PortError> {
        if principal == self.owner {
            Ok(self
                .topic_access_snapshot(self.topic)
                .await?
                .into_iter()
                .collect())
        } else {
            Ok(Vec::new())
        }
    }
}

#[async_trait]
impl ideapot_application::WorkbenchReadPort for ReadFixture {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<ideapot_application::WorkbenchSnapshot>, PortError> {
        Ok(self.topic_access_snapshot(topic_id).await?.map(|access| {
            ideapot_application::WorkbenchSnapshot {
                access,
                events: Vec::new(),
                handles: Default::default(),
                artifact_streams: Default::default(),
            }
        }))
    }
}

/// The fixture's static session overlaid with what `commit` has recorded on
/// that stream since: the debits and stream version a read of the live
/// session shows. Everything else is the fixture's.
struct Live<'a, R: ?Sized> {
    inner: &'a R,
    commit: &'a MemoryCommitPort,
}
impl<'a, R: ?Sized> Live<'a, R> {
    fn new(inner: &'a R, commit: &'a MemoryCommitPort) -> Self {
        Self { inner, commit }
    }
    /// Applies the debits and exhaustion recorded on the session stream to
    /// `state`; returns the stream's version.
    fn overlay(&self, state: &mut AiSessionState) -> u64 {
        let mut version = 0;
        for event in self.commit.events() {
            if event.header.stream_id != state.session_id {
                continue;
            }
            version += 1;
            if let DomainEvent::AiSession(event) = &event.event {
                match event {
                    AiSessionEvent::ModelCallAdmitted(_) => state.questions_used += 1,
                    AiSessionEvent::QuestionBudgetExhausted { .. } => state.exhausted = true,
                    _ => {}
                }
            }
        }
        version
    }
}
#[async_trait]
impl<R: AiSessionReadPort + ?Sized> AiSessionReadPort for Live<'_, R> {
    async fn session_content(&self, session_id: Uuid) -> Result<Option<AiSessionView>, PortError> {
        let Some(mut view) = self.inner.session_content(session_id).await? else {
            return Ok(None);
        };
        view.version = self.overlay(&mut view.state);
        Ok(Some(view))
    }
    async fn session_facts_for_topic(
        &self,
        topic_id: Uuid,
    ) -> Result<Vec<(Uuid, Uuid)>, PortError> {
        self.inner.session_facts_for_topic(topic_id).await
    }
    async fn session_facts(
        &self,
        session_id: Uuid,
    ) -> Result<Option<(AiSessionState, u64)>, PortError> {
        let Some((mut state, _)) = self.inner.session_facts(session_id).await? else {
            return Ok(None);
        };
        let version = self.overlay(&mut state);
        Ok(Some((state, version)))
    }
    async fn topic_content(&self, topic_id: Uuid) -> Result<Option<TopicAiContext>, PortError> {
        self.inner.topic_content(topic_id).await
    }
    async fn current_data_processing(
        &self,
        topic_id: Uuid,
        provider: &str,
        purpose: &str,
    ) -> Result<
        Option<(
            DataProcessingApprovalSet,
            ideapot_application::LedgerPosition,
        )>,
        PortError,
    > {
        self.inner
            .current_data_processing(topic_id, provider, purpose)
            .await
    }
    async fn expert_request_recipient(
        &self,
        session_id: Uuid,
        request_id: Uuid,
    ) -> Result<Option<Uuid>, PortError> {
        self.inner
            .expert_request_recipient(session_id, request_id)
            .await
    }
    async fn expert_exchanges_for(
        &self,
        topic_id: Uuid,
        recipient: Uuid,
    ) -> Result<ideapot_application::ParticipantExpertExchanges, PortError> {
        self.inner.expert_exchanges_for(topic_id, recipient).await
    }
}
#[async_trait]
impl<R: AiSessionReadPort + ?Sized> ideapot_application::AccessReadPort for Live<'_, R> {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<ideapot_application::TopicAccessSnapshot>, PortError> {
        self.inner.topic_access_snapshot(topic_id).await
    }
    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<ideapot_application::TopicAccessSnapshot>, PortError> {
        self.inner.topic_access_snapshots(principal).await
    }
}

struct RemovalAwareReader {
    inner: ReadFixture,
    commit: Arc<MemoryCommitPort>,
}
#[async_trait]
impl AiSessionReadPort for RemovalAwareReader {
    async fn session_content(&self, session_id: Uuid) -> Result<Option<AiSessionView>, PortError> {
        self.inner.session_content(session_id).await
    }
    async fn session_facts_for_topic(
        &self,
        topic_id: Uuid,
    ) -> Result<Vec<(Uuid, Uuid)>, PortError> {
        self.inner.session_facts_for_topic(topic_id).await
    }
    async fn session_facts(
        &self,
        session_id: Uuid,
    ) -> Result<Option<(AiSessionState, u64)>, PortError> {
        self.inner.session_facts(session_id).await
    }
    async fn topic_content(&self, topic_id: Uuid) -> Result<Option<TopicAiContext>, PortError> {
        self.inner.topic_content(topic_id).await
    }
    async fn current_data_processing(
        &self,
        topic_id: Uuid,
        provider: &str,
        purpose: &str,
    ) -> Result<
        Option<(
            DataProcessingApprovalSet,
            ideapot_application::LedgerPosition,
        )>,
        PortError,
    > {
        self.inner
            .current_data_processing(topic_id, provider, purpose)
            .await
    }
    async fn expert_request_recipient(
        &self,
        session_id: Uuid,
        request_id: Uuid,
    ) -> Result<Option<Uuid>, PortError> {
        self.inner
            .expert_request_recipient(session_id, request_id)
            .await
    }
    async fn expert_exchanges_for(
        &self,
        topic_id: Uuid,
        recipient: Uuid,
    ) -> Result<ideapot_application::ParticipantExpertExchanges, PortError> {
        self.inner.expert_exchanges_for(topic_id, recipient).await
    }
}
#[async_trait]
impl ideapot_application::AccessReadPort for RemovalAwareReader {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<ideapot_application::TopicAccessSnapshot>, PortError> {
        if self.commit.event_count() == 0 {
            self.inner.topic_access_snapshot(topic_id).await
        } else {
            self.commit.topic_access_snapshot(topic_id).await
        }
    }
    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<ideapot_application::TopicAccessSnapshot>, PortError> {
        self.inner.topic_access_snapshots(principal).await
    }
}

#[async_trait]
impl ideapot_application::WorkbenchReadPort for RemovalAwareReader {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<ideapot_application::WorkbenchSnapshot>, PortError> {
        ideapot_application::WorkbenchReadPort::workbench_snapshot(&self.inner, topic_id).await
    }
}
/// Withdraws the processing approval after its first read, simulating a
/// revocation that lands while content reads are in flight.
struct WithdrawingApprovalReader {
    inner: ReadFixture,
    armed: AtomicBool,
}
#[async_trait]
impl AiSessionReadPort for WithdrawingApprovalReader {
    async fn session_content(&self, session_id: Uuid) -> Result<Option<AiSessionView>, PortError> {
        self.inner.session_content(session_id).await
    }
    async fn session_facts_for_topic(
        &self,
        topic_id: Uuid,
    ) -> Result<Vec<(Uuid, Uuid)>, PortError> {
        self.inner.session_facts_for_topic(topic_id).await
    }
    async fn session_facts(
        &self,
        session_id: Uuid,
    ) -> Result<Option<(AiSessionState, u64)>, PortError> {
        self.inner.session_facts(session_id).await
    }
    async fn topic_content(&self, topic_id: Uuid) -> Result<Option<TopicAiContext>, PortError> {
        self.inner.topic_content(topic_id).await
    }
    async fn current_data_processing(
        &self,
        topic_id: Uuid,
        provider: &str,
        purpose: &str,
    ) -> Result<
        Option<(
            DataProcessingApprovalSet,
            ideapot_application::LedgerPosition,
        )>,
        PortError,
    > {
        if self.armed.swap(false, Ordering::SeqCst) {
            self.inner
                .current_data_processing(topic_id, provider, purpose)
                .await
        } else {
            Ok(None)
        }
    }
    async fn expert_request_recipient(
        &self,
        session_id: Uuid,
        request_id: Uuid,
    ) -> Result<Option<Uuid>, PortError> {
        self.inner
            .expert_request_recipient(session_id, request_id)
            .await
    }
    async fn expert_exchanges_for(
        &self,
        topic_id: Uuid,
        recipient: Uuid,
    ) -> Result<ideapot_application::ParticipantExpertExchanges, PortError> {
        self.inner.expert_exchanges_for(topic_id, recipient).await
    }
}
#[async_trait]
impl ideapot_application::AccessReadPort for WithdrawingApprovalReader {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<ideapot_application::TopicAccessSnapshot>, PortError> {
        ideapot_application::AccessReadPort::topic_access_snapshot(&self.inner, topic_id).await
    }
    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<ideapot_application::TopicAccessSnapshot>, PortError> {
        ideapot_application::AccessReadPort::topic_access_snapshots(&self.inner, principal).await
    }
}
#[async_trait]
impl ideapot_application::WorkbenchReadPort for WithdrawingApprovalReader {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<ideapot_application::WorkbenchSnapshot>, PortError> {
        ideapot_application::WorkbenchReadPort::workbench_snapshot(&self.inner, topic_id).await
    }
}

/// Withdraws the processing approval while the final pre-inference
/// workbench snapshot read is in flight: the snapshot itself succeeds and
/// the claim fingerprint is unchanged, but the approval read that follows
/// the snapshot observes the revocation.
struct SnapshotWithdrawingApprovalReader {
    inner: ReadFixture,
    snapshots: AtomicUsize,
    withdrawn: AtomicBool,
}
#[async_trait]
impl AiSessionReadPort for SnapshotWithdrawingApprovalReader {
    async fn session_content(&self, session_id: Uuid) -> Result<Option<AiSessionView>, PortError> {
        self.inner.session_content(session_id).await
    }
    async fn session_facts_for_topic(
        &self,
        topic_id: Uuid,
    ) -> Result<Vec<(Uuid, Uuid)>, PortError> {
        self.inner.session_facts_for_topic(topic_id).await
    }
    async fn session_facts(
        &self,
        session_id: Uuid,
    ) -> Result<Option<(AiSessionState, u64)>, PortError> {
        self.inner.session_facts(session_id).await
    }
    async fn topic_content(&self, topic_id: Uuid) -> Result<Option<TopicAiContext>, PortError> {
        self.inner.topic_content(topic_id).await
    }
    async fn current_data_processing(
        &self,
        topic_id: Uuid,
        provider: &str,
        purpose: &str,
    ) -> Result<
        Option<(
            DataProcessingApprovalSet,
            ideapot_application::LedgerPosition,
        )>,
        PortError,
    > {
        if self.withdrawn.load(Ordering::SeqCst) {
            Ok(None)
        } else {
            self.inner
                .current_data_processing(topic_id, provider, purpose)
                .await
        }
    }
    async fn expert_request_recipient(
        &self,
        session_id: Uuid,
        request_id: Uuid,
    ) -> Result<Option<Uuid>, PortError> {
        self.inner
            .expert_request_recipient(session_id, request_id)
            .await
    }
    async fn expert_exchanges_for(
        &self,
        topic_id: Uuid,
        recipient: Uuid,
    ) -> Result<ideapot_application::ParticipantExpertExchanges, PortError> {
        self.inner.expert_exchanges_for(topic_id, recipient).await
    }
}
#[async_trait]
impl ideapot_application::AccessReadPort for SnapshotWithdrawingApprovalReader {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<ideapot_application::TopicAccessSnapshot>, PortError> {
        ideapot_application::AccessReadPort::topic_access_snapshot(&self.inner, topic_id).await
    }
    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<ideapot_application::TopicAccessSnapshot>, PortError> {
        ideapot_application::AccessReadPort::topic_access_snapshots(&self.inner, principal).await
    }
}
#[async_trait]
impl ideapot_application::WorkbenchReadPort for SnapshotWithdrawingApprovalReader {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<ideapot_application::WorkbenchSnapshot>, PortError> {
        // The second read is the final pre-inference snapshot: revoke the
        // approval while that blocking read is in flight.
        if self.snapshots.fetch_add(1, Ordering::SeqCst) == 1 {
            self.withdrawn.store(true, Ordering::SeqCst);
        }
        ideapot_application::WorkbenchReadPort::workbench_snapshot(&self.inner, topic_id).await
    }
}

/// Adds a claim review to the workbench snapshot after its first read,
/// simulating a claim reviewed between context assembly and inference.
struct ClaimMutationReader {
    inner: ReadFixture,
    assembled: AtomicBool,
    claim_stream: Uuid,
}
#[async_trait]
impl AiSessionReadPort for ClaimMutationReader {
    async fn session_content(&self, session_id: Uuid) -> Result<Option<AiSessionView>, PortError> {
        self.inner.session_content(session_id).await
    }
    async fn session_facts_for_topic(
        &self,
        topic_id: Uuid,
    ) -> Result<Vec<(Uuid, Uuid)>, PortError> {
        self.inner.session_facts_for_topic(topic_id).await
    }
    async fn session_facts(
        &self,
        session_id: Uuid,
    ) -> Result<Option<(AiSessionState, u64)>, PortError> {
        self.inner.session_facts(session_id).await
    }
    async fn topic_content(&self, topic_id: Uuid) -> Result<Option<TopicAiContext>, PortError> {
        self.inner.topic_content(topic_id).await
    }
    async fn current_data_processing(
        &self,
        topic_id: Uuid,
        provider: &str,
        purpose: &str,
    ) -> Result<
        Option<(
            DataProcessingApprovalSet,
            ideapot_application::LedgerPosition,
        )>,
        PortError,
    > {
        self.inner
            .current_data_processing(topic_id, provider, purpose)
            .await
    }
    async fn expert_request_recipient(
        &self,
        session_id: Uuid,
        request_id: Uuid,
    ) -> Result<Option<Uuid>, PortError> {
        self.inner
            .expert_request_recipient(session_id, request_id)
            .await
    }
    async fn expert_exchanges_for(
        &self,
        topic_id: Uuid,
        recipient: Uuid,
    ) -> Result<ideapot_application::ParticipantExpertExchanges, PortError> {
        self.inner.expert_exchanges_for(topic_id, recipient).await
    }
}
#[async_trait]
impl ideapot_application::AccessReadPort for ClaimMutationReader {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<ideapot_application::TopicAccessSnapshot>, PortError> {
        ideapot_application::AccessReadPort::topic_access_snapshot(&self.inner, topic_id).await
    }
    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<ideapot_application::TopicAccessSnapshot>, PortError> {
        ideapot_application::AccessReadPort::topic_access_snapshots(&self.inner, principal).await
    }
}
#[async_trait]
impl ideapot_application::WorkbenchReadPort for ClaimMutationReader {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<ideapot_application::WorkbenchSnapshot>, PortError> {
        let Some(mut snapshot) =
            ideapot_application::WorkbenchReadPort::workbench_snapshot(&self.inner, topic_id)
                .await?
        else {
            return Ok(None);
        };
        if !self.assembled.swap(true, Ordering::SeqCst) {
            return Ok(Some(snapshot));
        }
        let event = DomainEvent::ClaimReviewed(ideapot_application::ClaimReviewed {
            schema_version: 1,
            claim_id: self.claim_stream,
            topic_id: self.inner.topic,
            state: ideapot_application::EpistemicState::VerifiedFact,
            evidence: Vec::new(),
            condition: None,
            result: content_ref(301),
            reviewer: self.inner.owner,
            interprets: None,
        });
        snapshot.events.push(RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id: Uuid::from_u128(777),
                causation_id: Uuid::from_u128(0xdead),
                correlation_id: Uuid::from_u128(0xdead),
                actor: principal(self.inner.owner).actor,
                recorded_at: 1,
                stream_id: self.claim_stream,
                payload: ideapot_application::canonicalize(&event),
            },
            event,
        });
        Ok(Some(snapshot))
    }
}

struct Content;
struct RemoveOwnerOnRead {
    commit: Arc<MemoryCommitPort>,
    owner: Uuid,
    topic: Uuid,
    removed: AtomicBool,
}
#[async_trait]
impl ContentStorePort for RemoveOwnerOnRead {
    async fn attachment(
        &self,
        material_id: Uuid,
        version: u64,
    ) -> Result<Option<ideapot_application::MaterialAttachment>, PortError> {
        self.commit.attachment(material_id, version).await
    }
    async fn reserve_attachment(
        &self,
        reservation: &ideapot_application::AttachmentReservation,
    ) -> Result<(), PortError> {
        self.commit.reserve_attachment(reservation).await
    }
    async fn claim_expired_reservations(
        &self,
        now_micros: i64,
        limit: u32,
    ) -> Result<Vec<ideapot_application::AttachmentReservation>, PortError> {
        self.commit
            .claim_expired_reservations(now_micros, limit)
            .await
    }
    async fn finish_reclaim(&self, key: &ideapot_application::BlobKey) -> Result<(), PortError> {
        self.commit.finish_reclaim(key).await
    }
    async fn reservation(
        &self,
        key: &ideapot_application::BlobKey,
    ) -> Result<Option<ideapot_application::AttachmentReservation>, PortError> {
        self.commit.reservation(key).await
    }
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        if !self.removed.swap(true, Ordering::SeqCst) {
            let event = DomainEvent::TopicMemberRemoved(TopicMemberRemoved {
                schema_version: 1,
                topic_id: self.topic,
                member_id: self.owner,
            });
            self.commit
                .commit(CommitBatch {
                    topic_guard: None,
                    expected_versions: vec![ExpectedStreamVersion {
                        stream_id: self.topic,
                        version: 0,
                    }],
                    events: vec![RecordedDomainEvent {
                        header: EventHeader {
                            schema_version: 1,
                            event_id: Uuid::from_u128(990),
                            causation_id: Uuid::from_u128(0xdead),
                            correlation_id: Uuid::from_u128(0xdead),
                            actor: principal(self.owner).actor,
                            recorded_at: 1,
                            stream_id: self.topic,
                            payload: ideapot_application::canonicalize(&event),
                        },
                        event,
                    }],
                    content_writes: vec![],
                    attachment_writes: vec![],
                    reservation_judged_at_micros: None,
                    idempotency: IdempotencyRecord {
                        key: IdempotencyKey {
                            principal_id: self.owner,
                            command_type: "TopicMember".into(),
                            scope_marker: self.topic.to_string(),
                            key: Uuid::from_u128(991),
                        },
                        request_digest: [1; 32],
                        result_bytes: vec![],
                    },
                })
                .await?;
        }
        Ok(Some(
            if reference.content_id == Uuid::from_u128(4) {
                "private title"
            } else {
                "private purpose"
            }
            .to_owned(),
        ))
    }
}
#[async_trait]
impl ContentStorePort for Content {
    async fn attachment(
        &self,
        _material_id: Uuid,
        _version: u64,
    ) -> Result<Option<ideapot_application::MaterialAttachment>, PortError> {
        Ok(None)
    }
    async fn reserve_attachment(
        &self,
        _reservation: &ideapot_application::AttachmentReservation,
    ) -> Result<(), PortError> {
        Err(PortError::Unavailable(
            "no reservations in this fixture".into(),
        ))
    }
    async fn claim_expired_reservations(
        &self,
        _now_micros: i64,
        _limit: u32,
    ) -> Result<Vec<ideapot_application::AttachmentReservation>, PortError> {
        Err(PortError::Unavailable(
            "no reservations in this fixture".into(),
        ))
    }
    async fn finish_reclaim(&self, _key: &ideapot_application::BlobKey) -> Result<(), PortError> {
        Err(PortError::Unavailable(
            "no reservations in this fixture".into(),
        ))
    }
    async fn reservation(
        &self,
        _key: &ideapot_application::BlobKey,
    ) -> Result<Option<ideapot_application::AttachmentReservation>, PortError> {
        Err(PortError::Unavailable(
            "no reservations in this fixture".into(),
        ))
    }
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        // The topic's title and purpose are the fixture's; every other
        // reference is a body a command wrote, and the commands that answer
        // read their own output back, so it is an answer.
        Ok(Some(match reference.content_id.as_u128() {
            4 => "private title".to_owned(),
            5 => "private purpose".to_owned(),
            _ => r#"{"evidence":["evidence"],"hypotheses":[],"unknowns":[]}"#.to_owned(),
        }))
    }
}

struct Model {
    calls: AtomicUsize,
    fail: bool,
}
#[async_trait]
impl ModelPort for Model {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        if request.purpose == "share-summary" {
            assert!(request.data.contains("Selected question"));
            assert!(!request.data.contains("Unselected secret"));
        }
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.fail {
            return Err(ModelError::Unavailable);
        }
        Ok(ModelAnswer {
            claim_draft: None,
            automatic_question: None,
            automatic_review: None,
            automatic_context_check: None,
            expert_suggestion: None,
            evidence: vec!["evidence".into()],
            hypotheses: vec!["hypothesis".into()],
            unknowns: vec!["unknown".into()],
            inaccessible_evidence_count: 0,
            partial_perspective: ideapot_application::PartialPerspective::default(),
            follow_up: None,
            stale: Vec::new(),
            coverage: Vec::new(),
            key_questions: Vec::new(),
            clarification: None,
        })
    }
}
struct BlockingFirstModel {
    calls: AtomicUsize,
    entered: tokio::sync::mpsc::UnboundedSender<()>,
    release_first: tokio::sync::Mutex<Option<tokio::sync::oneshot::Receiver<()>>>,
}
#[async_trait]
impl ModelPort for BlockingFirstModel {
    async fn answer(&self, _request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
            self.entered.send(()).expect("test waits for model entry");
            let release = { self.release_first.lock().await.take() };
            if let Some(release) = release {
                let _ = release.await;
            }
        }
        Ok(ModelAnswer {
            claim_draft: None,
            automatic_question: None,
            automatic_review: None,
            automatic_context_check: None,
            expert_suggestion: None,
            evidence: vec!["evidence".into()],
            hypotheses: vec!["hypothesis".into()],
            unknowns: vec!["unknown".into()],
            inaccessible_evidence_count: 0,
            partial_perspective: ideapot_application::PartialPerspective::default(),
            follow_up: None,
            stale: Vec::new(),
            coverage: Vec::new(),
            key_questions: Vec::new(),
            clarification: None,
        })
    }
}
fn content_ref(id: u128) -> ContentRef {
    ContentRef {
        content_id: Uuid::from_u128(id),
        version: 1,
    }
}
fn state(owner: Uuid, topic: Uuid, used: u32, limit: u32, exhausted: bool) -> AiSessionView {
    AiSessionView {
        claim_drafts: Vec::new(),
        automatic_question_outputs: Vec::new(),
        automatic_step_outputs: Vec::new(),
        automatic_runs: Vec::new(),
        state: AiSessionState {
            session_id: Uuid::from_u128(10),
            topic_id: topic,
            owner_id: owner,
            title: content_ref(4),
            purpose: content_ref(5),
            question_limit: limit,
            questions_used: used,
            exhausted,
            resumed: false,
        },
        version: 0,
        authorization_position: ideapot_kernel::LedgerPosition(25),
        turns: Vec::<SessionTurn>::new(),
        breadth_depth_checks: Vec::new(),
        wording_clarifications: Vec::new(),
        insights: Vec::new(),
        summaries: Vec::new(),
        expert_requests: Vec::new(),
        key_question_sets: Vec::new(),
    }
}
fn approval(topic: Uuid) -> DataProcessingApprovalSet {
    DataProcessingApprovalSet {
        topic_id: topic,
        provider: "openai".into(),
        model_id: "gpt-6-luna".into(),
        purpose: "demo".into(),
        store_responses: false,
        hosted_tools: vec![],
        approver_id: Uuid::from_u128(90),
        criteria: Default::default(),
    }
}
fn principal(owner: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: owner.to_string(),
        },
    }
}

struct SummaryContent {
    store: Arc<MemoryCommitPort>,
    reads: Mutex<Vec<ContentRef>>,
    pause_at: Option<ContentRef>,
    entered: tokio::sync::mpsc::UnboundedSender<()>,
    release: tokio::sync::Mutex<Option<tokio::sync::oneshot::Receiver<()>>>,
}
#[async_trait]
impl ContentStorePort for SummaryContent {
    async fn attachment(
        &self,
        material_id: Uuid,
        version: u64,
    ) -> Result<Option<ideapot_application::MaterialAttachment>, PortError> {
        self.store.attachment(material_id, version).await
    }
    async fn reserve_attachment(
        &self,
        reservation: &ideapot_application::AttachmentReservation,
    ) -> Result<(), PortError> {
        self.store.reserve_attachment(reservation).await
    }
    async fn claim_expired_reservations(
        &self,
        now_micros: i64,
        limit: u32,
    ) -> Result<Vec<ideapot_application::AttachmentReservation>, PortError> {
        self.store
            .claim_expired_reservations(now_micros, limit)
            .await
    }
    async fn finish_reclaim(&self, key: &ideapot_application::BlobKey) -> Result<(), PortError> {
        self.store.finish_reclaim(key).await
    }
    async fn reservation(
        &self,
        key: &ideapot_application::BlobKey,
    ) -> Result<Option<ideapot_application::AttachmentReservation>, PortError> {
        self.store.reservation(key).await
    }
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        self.reads.lock().push(reference.clone());
        if self.pause_at.as_ref() == Some(reference) {
            let release = self.release.lock().await.take();
            if let Some(release) = release {
                self.entered
                    .send(())
                    .expect("test waits for protected read");
                release.await.expect("test releases protected read");
            }
        }
        self.store.get(reference).await
    }
}
fn summary_content(
    store: Arc<MemoryCommitPort>,
    pause_at: Option<ContentRef>,
) -> (
    SummaryContent,
    tokio::sync::mpsc::UnboundedReceiver<()>,
    tokio::sync::oneshot::Sender<()>,
) {
    let (entered, entered_rx) = tokio::sync::mpsc::unbounded_channel();
    let (release, release_rx) = tokio::sync::oneshot::channel();
    (
        SummaryContent {
            store,
            reads: Mutex::new(Vec::new()),
            pause_at,
            entered,
            release: tokio::sync::Mutex::new(Some(release_rx)),
        },
        entered_rx,
        release,
    )
}
struct SummaryModel {
    inner: Model,
    prompts: Mutex<Vec<String>>,
}
#[async_trait]
impl ModelPort for SummaryModel {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        self.prompts.lock().push(request.data.clone());
        self.inner.answer(request).await
    }
}
async fn append_summary_fixture(
    store: &MemoryCommitPort,
    ids: &FakeId,
    event: DomainEvent,
    stream: Uuid,
    writes: Vec<ideapot_application::ContentWrite>,
) {
    append_summary_fixture_at(store, ids, event, stream, 0, writes).await;
}
async fn append_summary_fixture_at(
    store: &MemoryCommitPort,
    ids: &FakeId,
    event: DomainEvent,
    stream: Uuid,
    stream_version: u64,
    writes: Vec<ideapot_application::ContentWrite>,
) {
    store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: stream,
                version: stream_version,
            }],
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: ids.next_event_id(),
                    causation_id: Uuid::from_u128(0xdead),
                    correlation_id: Uuid::from_u128(0xdead),
                    actor: principal(Uuid::from_u128(31)).actor,
                    recorded_at: 1,
                    stream_id: stream,
                    payload: ideapot_application::canonicalize(&event),
                },
                event,
            }],
            content_writes: writes,
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: Uuid::from_u128(31),
                    command_type: "SummaryFixture".into(),
                    scope_marker: stream.to_string(),
                    key: ids.next_uuid(),
                },
                request_digest: [0; 32],
                result_bytes: vec![],
            },
        })
        .await
        .expect("persist authoritative summary input");
}
async fn summary_material_fixture(
    audience: ideapot_application::MaterialAudience,
) -> (Arc<MemoryCommitPort>, ReadFixture, FakeId) {
    let store = Arc::new(MemoryCommitPort::default());
    let ids = FakeId::new(1000, 2000);
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    append_summary_fixture(
        store.as_ref(),
        &ids,
        DomainEvent::TopicOpened(ideapot_application::TopicOpened {
            schema_version: 1,
            topic_id: topic,
            owner_id: owner,
            title: content_ref(4),
            purpose: content_ref(5),
        }),
        topic,
        vec![
            ideapot_application::ContentWrite {
                reference: content_ref(4),
                body: "Topic title".into(),
            },
            ideapot_application::ContentWrite {
                reference: content_ref(5),
                body: "Topic purpose".into(),
            },
        ],
    )
    .await;
    handle_membership(
        store.as_ref(),
        store.clone(),
        &ids,
        &FakeClock::new(1),
        &principal(owner),
        MembershipRequest {
            command_id: ids.next_uuid(),
            topic_id: topic,
            member_id: Uuid::from_u128(31),
            action: MembershipAction::Admit,
        },
    )
    .await
    .expect("admit material registrant");
    for (id, title, body, audience) in [
        (
            90,
            "Selected source title",
            "Selected source body",
            audience,
        ),
        (
            100,
            "Unselected source title",
            "Unselected source body",
            ideapot_application::MaterialAudience::TopicMembers,
        ),
    ] {
        append_summary_fixture(
            store.as_ref(),
            &ids,
            DomainEvent::MaterialRegistered(ideapot_application::MaterialRegistered {
                schema_version: 1,
                material_id: Uuid::from_u128(id),
                topic_id: topic,
                title: content_ref(id + 1),
                body: content_ref(id + 2),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                audience,
                registered_by: Uuid::from_u128(31),
                attachment: None,
                offline: None,
                connector: None,
            }),
            Uuid::from_u128(id),
            vec![
                ideapot_application::ContentWrite {
                    reference: content_ref(id + 1),
                    body: title.into(),
                },
                ideapot_application::ContentWrite {
                    reference: content_ref(id + 2),
                    body: body.into(),
                },
            ],
        )
        .await;
    }
    let mut session = state(owner, topic, 0, 2, false);
    session.turns.push(SessionTurn {
        question: "Selected question".into(),
        answer: "Selected answer".into(),
        question_ref: content_ref(60),
        answer_ref: content_ref(61),
        event_id: Uuid::from_u128(60),
        provenance: None,
    });
    (
        store,
        ReadFixture {
            owner,
            topic,
            session: Some(session),
            approval: Some((approval(topic), ideapot_application::LedgerPosition(50))),
        },
        ids,
    )
}

#[tokio::test]
async fn private_insight_retry_keeps_one_record_without_spending_question_budget() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = ReadFixture {
        owner,
        topic,
        session: Some(state(owner, topic, 2, 2, true)),
        approval: None,
    };
    let commit = MemoryCommitPort::default();
    let ids = FakeId::new(100, 200);
    let clock = FakeClock::new(1);
    for _ in 0..2 {
        let result = ideapot_application::record_insight(
            &ideapot_application::AiSessionCommandPorts {
                commit: &commit,
                reader: &reader,
                ids: &ids,
                clock: &clock,
            },
            &principal(owner),
            ideapot_application::RecordInsightRequest {
                session_id: Uuid::from_u128(10),
                command_id: Uuid::from_u128(77),
                body: "Private insight".into(),
            },
        )
        .await
        .expect("insight");
        assert_eq!(result.remaining, 0);
        assert!(result.answer.is_none());
    }
    assert_eq!(commit.event_count(), 1);
    assert!(matches!(
        &commit.events()[0].event,
        DomainEvent::AiSession(AiSessionEvent::InsightRecorded { .. })
    ));
}

#[tokio::test]
async fn summary_uses_selected_turn_only_and_debits_once_on_retry() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let mut session = state(owner, topic, 0, 1, false);
    for (id, text) in [(60, "Selected question"), (70, "Unselected secret")] {
        session.turns.push(SessionTurn {
            question: text.into(),
            answer: serde_json::to_string(&ModelAnswer {
                claim_draft: None,
                automatic_question: None,
                automatic_review: None,
                automatic_context_check: None,
                expert_suggestion: None,
                evidence: vec![text.into()],
                hypotheses: vec![],
                unknowns: vec![],
                follow_up: None,
                inaccessible_evidence_count: 0,
                partial_perspective: Default::default(),
                stale: Vec::new(),
                coverage: Vec::new(),
                key_questions: Vec::new(),
                clarification: None,
            })
            .unwrap(),
            question_ref: content_ref(id),
            answer_ref: content_ref(id + 1),
            event_id: Uuid::from_u128(id),
            provenance: None,
        });
    }
    let reader = ReadFixture {
        owner,
        topic,
        session: Some(session),
        approval: Some((approval(topic), ideapot_application::LedgerPosition(50))),
    };
    let commit = MemoryCommitPort::default();
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let ids = FakeId::new(100, 200);
    let clock = FakeClock::new(1);
    for _ in 0..2 {
        let result = ideapot_application::compose_summary(
            &ideapot_application::AiSessionModelPorts {
                commit: &commit,
                reader: &Live::new(&reader, &commit),
                workbench: &reader,
                content: &Content,
                model: &model,
                ids: &ids,
                clock: &clock,
            },
            &principal(owner),
            ideapot_application::ComposeSummaryRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: Uuid::from_u128(10),
                command_id: Uuid::from_u128(77),
                turn_ids: vec![Uuid::from_u128(61)],
                material_ids: vec![],
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
        )
        .await
        .expect("summary");
        assert_eq!(result.remaining, 0);
    }
    assert_eq!(model.calls.load(Ordering::SeqCst), 1);
    assert_eq!(commit.event_count(), 5);
    let events = commit.events();
    let used = events
        .iter()
        .find_map(|record| match &record.event {
            DomainEvent::AiSession(AiSessionEvent::EvidenceUsed {
                purpose,
                assembly_version,
                used_content,
                ..
            }) => Some((purpose, assembly_version, used_content)),
            _ => None,
        })
        .expect("lineage");
    assert_eq!(used.0, "share-summary");
    assert_eq!(used.1, "share-summary-v4");
    assert!(used.2.contains(&content_ref(60)));
    assert!(used.2.contains(&content_ref(61)));
    assert!(!used.2.contains(&content_ref(70)));
    assert!(!used.2.contains(&content_ref(71)));
}

#[tokio::test]
async fn summary_rejects_unknown_material_before_model_or_commit() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = ReadFixture {
        owner,
        topic,
        session: Some(state(owner, topic, 0, 2, false)),
        approval: Some((approval(topic), ideapot_application::LedgerPosition(50))),
    };
    let commit = MemoryCommitPort::default();
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let result = ideapot_application::compose_summary(
        &ideapot_application::AiSessionModelPorts {
            commit: &commit,
            reader: &Live::new(&reader, &commit),
            workbench: &reader,
            content: &Content,
            model: &model,
            ids: &FakeId::new(100, 200),
            clock: &FakeClock::new(1),
        },
        &principal(owner),
        ideapot_application::ComposeSummaryRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: Uuid::from_u128(10),
            command_id: Uuid::from_u128(77),
            turn_ids: vec![Uuid::from_u128(61)],
            material_ids: vec![Uuid::from_u128(90)],
            model_id: "gpt-6-luna",
            input_budget: Some(12000),
        },
    )
    .await;
    assert_eq!(result, Err(AiSessionCommandError::NotFound));
    assert_eq!(model.calls.load(Ordering::SeqCst), 0);
    assert_eq!(commit.event_count(), 0);
}

#[tokio::test]
async fn summary_sends_selected_material_title_and_body_to_model_but_excludes_unselected_material()
{
    let (store, reader, ids) =
        summary_material_fixture(ideapot_application::MaterialAudience::TopicMembers).await;
    ideapot_application::services::workbench::handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            access: store.clone(),
            blobs: &ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
            content_store: store.as_ref(),
            extraction: &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
            ids: &ids,
            clock: &FakeClock::new(1),
        },
        &principal(Uuid::from_u128(31)),
        ideapot_wire::workbench::WorkbenchCommandWire {
            command_id: ids.next_uuid(),
            topic_id: reader.topic,
            action: ideapot_wire::workbench::WorkbenchActionWire::ReviseMaterial {
                material_id: Uuid::from_u128(90),
                version: 1,
                filename: "selected.md".into(),
                body: "Revised selected source body".into(),
                reason: "Update selected evidence".into(),
                attachment: None,
                interpretation: None,
                position: None,
            },
        },
    )
    .await
    .expect("commit selected material revision before composing summary");
    let revised = store
        .events()
        .into_iter()
        .find_map(|record| match record.event {
            DomainEvent::MaterialRevised(revised) if revised.material_id == Uuid::from_u128(90) => {
                Some(revised)
            }
            _ => None,
        })
        .expect("real material revision persisted");
    assert_eq!(revised.version, 2);
    assert_ne!(revised.body, content_ref(92));
    assert_eq!(
        store.content(&content_ref(92)).as_deref(),
        Some("Selected source body"),
        "registration body remains historical"
    );
    let (content, _entered, _release) = summary_content(store.clone(), None);
    let model = SummaryModel {
        inner: Model {
            calls: AtomicUsize::new(0),
            fail: false,
        },
        prompts: Mutex::new(Vec::new()),
    };
    let baseline = store.event_count();
    let result = ideapot_application::compose_summary(
        &ideapot_application::AiSessionModelPorts {
            commit: store.as_ref(),
            reader: &Live::new(&reader, store.as_ref()),
            workbench: store.as_ref(),
            content: &content,
            model: &model,
            ids: &ids,
            clock: &FakeClock::new(1),
        },
        &principal(reader.owner),
        ideapot_application::ComposeSummaryRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: Uuid::from_u128(10),
            command_id: Uuid::from_u128(77),
            turn_ids: vec![Uuid::from_u128(61)],
            material_ids: vec![Uuid::from_u128(90)],
            model_id: "gpt-6-luna",
            input_budget: Some(12000),
        },
    )
    .await
    .expect("compose summary from authorized selected material");
    assert_eq!(result.remaining, 1);
    assert_eq!(model.inner.calls.load(Ordering::SeqCst), 1);
    let prompts = model.prompts.lock();
    assert_eq!(prompts.len(), 1);
    assert!(prompts[0].contains("Material: Selected source title\nRevised selected source body"));
    assert!(!prompts[0].contains("Selected source body"));
    assert!(!prompts[0].contains("Unselected source title"));
    assert!(!prompts[0].contains("Unselected source body"));
    let reads = content.reads.lock();
    assert!(reads.contains(&content_ref(91)));
    assert!(reads.contains(&revised.body));
    assert!(!reads.contains(&content_ref(92)));
    assert!(!reads.contains(&content_ref(101)));
    assert!(!reads.contains(&content_ref(102)));
    let events = store.events();
    let committed = &events[baseline..];
    let (materials, output) = committed
        .iter()
        .find_map(|record| match &record.event {
            DomainEvent::AiSession(AiSessionEvent::SummaryComposed {
                materials, output, ..
            }) => Some((materials, output)),
            _ => None,
        })
        .expect("summary persisted");
    assert_eq!(
        materials,
        &vec![ideapot_application::MaterialCitation {
            material_id: Uuid::from_u128(90),
            version: 2,
        }]
    );
    assert!(store.content(output).is_some());
    let used = committed
        .iter()
        .find_map(|record| match &record.event {
            DomainEvent::AiSession(AiSessionEvent::EvidenceUsed { used_content, .. }) => {
                Some(used_content)
            }
            _ => None,
        })
        .expect("material lineage persisted");
    assert!(used.contains(&content_ref(91)));
    assert!(used.contains(&revised.body));
    assert!(!used.contains(&content_ref(92)));
    assert!(!used.contains(&content_ref(101)));
    assert!(!used.contains(&content_ref(102)));
    assert_eq!(
        committed
            .iter()
            .filter(|record| matches!(
                &record.event,
                DomainEvent::AiSession(AiSessionEvent::ModelCallAdmitted(admitted))
                    if admitted.used == 1
            ))
            .count(),
        1
    );
}

#[tokio::test]
async fn summary_rejects_existing_private_material_before_protected_reads_model_or_commit() {
    let (store, reader, ids) =
        summary_material_fixture(ideapot_application::MaterialAudience::Registrant).await;
    assert_eq!(
        store.content(&content_ref(92)).as_deref(),
        Some("Selected source body")
    );
    let baseline = store.events();
    assert!(baseline.iter().any(|record| matches!(
        &record.event,
        DomainEvent::MaterialRegistered(material)
            if material.material_id == Uuid::from_u128(90)
                && material.registered_by != reader.owner
                && material.audience == ideapot_application::MaterialAudience::Registrant
    )));
    let (content, _entered, _release) = summary_content(store.clone(), None);
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let result = ideapot_application::compose_summary(
        &ideapot_application::AiSessionModelPorts {
            commit: store.as_ref(),
            reader: &Live::new(&reader, store.as_ref()),
            workbench: store.as_ref(),
            content: &content,
            model: &model,
            ids: &ids,
            clock: &FakeClock::new(1),
        },
        &principal(reader.owner),
        ideapot_application::ComposeSummaryRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: Uuid::from_u128(10),
            command_id: Uuid::from_u128(77),
            turn_ids: vec![Uuid::from_u128(61)],
            material_ids: vec![Uuid::from_u128(90)],
            model_id: "gpt-6-luna",
            input_budget: Some(12000),
        },
    )
    .await;
    assert_eq!(result, Err(AiSessionCommandError::NotFound));
    assert!(content.reads.lock().is_empty());
    assert_eq!(model.calls.load(Ordering::SeqCst), 0);
    assert_eq!(store.events(), baseline, "no summary or budget commit");
}

fn pdf_original(
    key: u128,
    extraction: ideapot_application::ExtractionState,
) -> ideapot_application::MaterialAttachment {
    ideapot_application::MaterialAttachment {
        channel: ideapot_application::InputChannel::Pdf,
        blob: ideapot_application::BlobRef::of(
            ideapot_application::BlobKey(Uuid::from_u128(key)),
            format!("%PDF-1.4\n% original {key}\n%%EOF\n").as_bytes(),
        ),
        media_type: ideapot_application::PDF_MEDIA_TYPE.into(),
        extraction,
        extraction_issue: (extraction == ideapot_application::ExtractionState::Unconfirmed)
            .then_some(ideapot_application::ExtractionIssue::PageWithoutText),
    }
}

/// Composes a summary from a PDF material registered with `first` and,
/// when given, revised to a version with `current`; returns the result and
/// whether anything was read, asked or committed.
async fn summary_with_pdf_versions(
    first: ideapot_application::ExtractionState,
    current: Option<ideapot_application::ExtractionState>,
) -> (
    Result<ideapot_application::AiSessionResult, AiSessionCommandError>,
    bool,
) {
    let (store, reader, ids) =
        summary_material_fixture(ideapot_application::MaterialAudience::TopicMembers).await;
    let pdf = Uuid::from_u128(110);
    let body = |extraction| {
        if extraction == ideapot_application::ExtractionState::Extracted {
            "[page 1]\nExtracted PDF text".to_owned()
        } else {
            String::new()
        }
    };
    append_summary_fixture(
        store.as_ref(),
        &ids,
        DomainEvent::MaterialRegistered(ideapot_application::MaterialRegistered {
            schema_version: 1,
            material_id: pdf,
            topic_id: reader.topic,
            title: content_ref(111),
            body: content_ref(112),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            audience: ideapot_application::MaterialAudience::TopicMembers,
            registered_by: Uuid::from_u128(31),
            attachment: Some(pdf_original(113, first)),
            offline: None,
            connector: None,
        }),
        pdf,
        vec![
            ideapot_application::ContentWrite {
                reference: content_ref(111),
                body: "PDF title".into(),
            },
            ideapot_application::ContentWrite {
                reference: content_ref(112),
                body: body(first),
            },
        ],
    )
    .await;
    if let Some(current) = current {
        append_summary_fixture_at(
            store.as_ref(),
            &ids,
            DomainEvent::MaterialRevised(ideapot_application::MaterialRevised {
                schema_version: 1,
                material_id: pdf,
                topic_id: reader.topic,
                version: 2,
                body: content_ref(114),
                reason: content_ref(115),
                revised_by: Uuid::from_u128(31),
                attachment: Some(pdf_original(116, current)),
                connector: None,
            }),
            pdf,
            1,
            vec![
                ideapot_application::ContentWrite {
                    reference: content_ref(114),
                    body: body(current),
                },
                ideapot_application::ContentWrite {
                    reference: content_ref(115),
                    body: "New scan".into(),
                },
            ],
        )
        .await;
    }
    let baseline = store.events();
    let (content, _entered, _release) = summary_content(store.clone(), None);
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let result = ideapot_application::compose_summary(
        &ideapot_application::AiSessionModelPorts {
            commit: store.as_ref(),
            reader: &Live::new(&reader, store.as_ref()),
            workbench: store.as_ref(),
            content: &content,
            model: &model,
            ids: &ids,
            clock: &FakeClock::new(1),
        },
        &principal(reader.owner),
        ideapot_application::ComposeSummaryRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: Uuid::from_u128(10),
            command_id: Uuid::from_u128(77),
            turn_ids: vec![Uuid::from_u128(61)],
            material_ids: vec![pdf],
            model_id: "gpt-6-luna",
            input_budget: Some(12000),
        },
    )
    .await;
    let untouched = content.reads.lock().is_empty()
        && model.calls.load(Ordering::SeqCst) == 0
        && store.events() == baseline;
    (result, untouched)
}

#[tokio::test]
async fn summary_rejects_unconfirmed_pdf_material_before_protected_reads_model_or_commit() {
    let (result, untouched) =
        summary_with_pdf_versions(ideapot_application::ExtractionState::Unconfirmed, None).await;
    assert_eq!(result, Err(AiSessionCommandError::Denied));
    assert!(
        untouched,
        "no protected read, model call, summary or budget commit"
    );
}

#[tokio::test]
async fn summary_judges_pdf_material_by_its_current_version() {
    use ideapot_application::ExtractionState::{Extracted, Unconfirmed};
    // Extracted v1 revised to an unconfirmed v2 is no longer AI context.
    let (result, untouched) = summary_with_pdf_versions(Extracted, Some(Unconfirmed)).await;
    assert_eq!(result, Err(AiSessionCommandError::Denied));
    assert!(untouched);
    // An unconfirmed v1 revised to an extracted v2 is usable again.
    let (result, untouched) = summary_with_pdf_versions(Unconfirmed, Some(Extracted)).await;
    assert!(result.is_ok(), "{result:?}");
    assert!(!untouched);
    let (result, _) = summary_with_pdf_versions(Extracted, None).await;
    assert!(result.is_ok(), "{result:?}");
}

/// Composes a summary from one offline record of `kind`; returns the result
/// and whether anything was read, asked or committed.
async fn summary_with_offline_record(
    kind: ideapot_application::OfflineKind,
) -> (
    Result<ideapot_application::AiSessionResult, AiSessionCommandError>,
    bool,
) {
    let (store, reader, ids) =
        summary_material_fixture(ideapot_application::MaterialAudience::TopicMembers).await;
    let record = Uuid::from_u128(120);
    append_summary_fixture(
        store.as_ref(),
        &ids,
        DomainEvent::MaterialRegistered(ideapot_application::MaterialRegistered {
            schema_version: 1,
            material_id: record,
            topic_id: reader.topic,
            title: content_ref(121),
            body: content_ref(122),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            audience: ideapot_application::MaterialAudience::TopicMembers,
            registered_by: Uuid::from_u128(31),
            attachment: None,
            offline: Some(ideapot_application::OfflineRecord {
                kind,
                participation_context: content_ref(123),
            }),
            connector: None,
        }),
        record,
        vec![
            ideapot_application::ContentWrite {
                reference: content_ref(121),
                body: "Prep meeting".into(),
            },
            ideapot_application::ContentWrite {
                reference: content_ref(122),
                body: "[missing record]\nNobody took notes".into(),
            },
            ideapot_application::ContentWrite {
                reference: content_ref(123),
                body: "junho (owner), jimin (product)".into(),
            },
        ],
    )
    .await;
    let baseline = store.events();
    let (content, _entered, _release) = summary_content(store.clone(), None);
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let result = ideapot_application::compose_summary(
        &ideapot_application::AiSessionModelPorts {
            commit: store.as_ref(),
            reader: &Live::new(&reader, store.as_ref()),
            workbench: store.as_ref(),
            content: &content,
            model: &model,
            ids: &ids,
            clock: &FakeClock::new(1),
        },
        &principal(reader.owner),
        ideapot_application::ComposeSummaryRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: Uuid::from_u128(10),
            command_id: Uuid::from_u128(77),
            turn_ids: vec![Uuid::from_u128(61)],
            material_ids: vec![record],
            model_id: "gpt-6-luna",
            input_budget: Some(12000),
        },
    )
    .await;
    let untouched = content.reads.lock().is_empty()
        && model.calls.load(Ordering::SeqCst) == 0
        && store.events() == baseline;
    (result, untouched)
}

#[tokio::test]
async fn summary_never_reads_offline_explanations_or_missing_records() {
    use ideapot_application::OfflineKind::{Explanation, Missing, Record};
    for kind in [Explanation, Missing] {
        let (result, untouched) = summary_with_offline_record(kind).await;
        assert_eq!(result, Err(AiSessionCommandError::Denied), "{kind:?}");
        assert!(untouched, "{kind:?}: no read, model call or commit");
    }
    // A direct record with a quote is AI material like Markdown.
    let (result, untouched) = summary_with_offline_record(Record).await;
    assert!(result.is_ok(), "{result:?}");
    assert!(!untouched);
}

/// Composes a summary selecting the session owner's own online material
/// (fetched, or unconfirmed with `failed`); returns the result and whether
/// anything was read, asked or committed.
async fn summary_with_online_material(
    failed: bool,
) -> (
    Result<ideapot_application::AiSessionResult, AiSessionCommandError>,
    bool,
) {
    let (store, reader, ids) =
        summary_material_fixture(ideapot_application::MaterialAudience::TopicMembers).await;
    let online = Uuid::from_u128(130);
    let owner = reader.owner;
    append_summary_fixture(
        store.as_ref(),
        &ids,
        DomainEvent::MaterialRegistered(ideapot_application::MaterialRegistered {
            schema_version: 1,
            material_id: online,
            topic_id: reader.topic,
            title: content_ref(131),
            body: content_ref(132),
            original_location: Some(content_ref(133)),
            source_revision: (!failed).then(|| content_ref(134)),
            authored_at_micros: None,
            audience: ideapot_application::MaterialAudience::Registrant,
            registered_by: owner,
            attachment: None,
            offline: None,
            connector: Some(ideapot_application::ConnectorSource {
                kind: ideapot_application::ConnectorKind::Web,
                connection: "fake-docs".into(),
                provider: content_ref(135),
                boundary: ideapot_application::SourceBoundary::ConnectionInternal,
                collected_at_micros: 1_700_000_000_000_000,
                version: (!failed).then_some(ideapot_application::ConnectorVersion::ETag),
                format: (!failed).then_some(ideapot_application::OnlineFormat::Markdown),
                body_sha256: (!failed)
                    .then(|| ideapot_application::ContentDigest::of(b"Online text")),
                issue: failed.then_some(ideapot_application::ConnectorIssue::NotFound),
                revision: None,
                grant: None,
                git: None,
                conversation: None,
            }),
        }),
        online,
        vec![
            ideapot_application::ContentWrite {
                reference: content_ref(131),
                body: "Online title".into(),
            },
            ideapot_application::ContentWrite {
                reference: content_ref(132),
                body: if failed { "" } else { "Online text" }.into(),
            },
            ideapot_application::ContentWrite {
                reference: content_ref(133),
                body: "http://connector-fake:8090/docs/tracer.md".into(),
            },
            ideapot_application::ContentWrite {
                reference: content_ref(134),
                body: "\"v1\"".into(),
            },
            ideapot_application::ContentWrite {
                reference: content_ref(135),
                body: "Fake team docs".into(),
            },
        ],
    )
    .await;
    let baseline = store.events();
    let (content, _entered, _release) = summary_content(store.clone(), None);
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let result = ideapot_application::compose_summary(
        &ideapot_application::AiSessionModelPorts {
            commit: store.as_ref(),
            reader: &Live::new(&reader, store.as_ref()),
            workbench: store.as_ref(),
            content: &content,
            model: &model,
            ids: &ids,
            clock: &FakeClock::new(1),
        },
        &principal(reader.owner),
        ideapot_application::ComposeSummaryRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: Uuid::from_u128(10),
            command_id: Uuid::from_u128(77),
            turn_ids: vec![Uuid::from_u128(61)],
            material_ids: vec![online],
            model_id: "gpt-6-luna",
            input_budget: Some(12000),
        },
    )
    .await;
    let untouched = content.reads.lock().is_empty()
        && model.calls.load(Ordering::SeqCst) == 0
        && store.events() == baseline;
    (result, untouched)
}

#[tokio::test]
async fn summary_never_takes_online_material_even_the_registrants_own() {
    for failed in [false, true] {
        let (result, untouched) = summary_with_online_material(failed).await;
        assert_eq!(
            result,
            Err(AiSessionCommandError::Denied),
            "failed={failed}"
        );
        assert!(
            untouched,
            "failed={failed}: no protected read, model call or commit"
        );
    }
}

#[tokio::test]
async fn summary_share_revocation_during_material_read_prevents_inference_and_commit() {
    let (store, reader, ids) =
        summary_material_fixture(ideapot_application::MaterialAudience::Registrant).await;
    let share = Uuid::from_u128(110);
    append_summary_fixture(
        store.as_ref(),
        &ids,
        DomainEvent::ItemShared(ideapot_application::ItemShared {
            schema_version: 1,
            share_id: share,
            topic_id: reader.topic,
            sharer: Uuid::from_u128(31),
            recipients: vec![reader.owner],
            item: ideapot_application::SharedItem::Material {
                material_id: Uuid::from_u128(90),
            },
        }),
        share,
        vec![],
    )
    .await;
    let baseline = store.event_count();
    let (content, mut entered, release) = summary_content(store.clone(), Some(content_ref(92)));
    let content = Arc::new(content);
    let model = Arc::new(Model {
        calls: AtomicUsize::new(0),
        fail: false,
    });
    let task_store = store.clone();
    let task_content = content.clone();
    let task_model = model.clone();
    let topic = reader.topic;
    let mut summary = tokio::spawn(async move {
        ideapot_application::compose_summary(
            &ideapot_application::AiSessionModelPorts {
                commit: task_store.as_ref(),
                reader: &Live::new(&reader, task_store.as_ref()),
                workbench: task_store.as_ref(),
                content: task_content.as_ref(),
                model: task_model.as_ref(),
                ids: &ids,
                clock: &FakeClock::new(1),
            },
            &principal(reader.owner),
            ideapot_application::ComposeSummaryRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: Uuid::from_u128(10),
                command_id: Uuid::from_u128(77),
                turn_ids: vec![Uuid::from_u128(61)],
                material_ids: vec![Uuid::from_u128(90)],
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
        )
        .await
    });
    tokio::select! {
        entered = entered.recv() => entered.expect("authorized material body read paused"),
        result = &mut summary => panic!("summary finished before protected read: {result:?}"),
    }
    assert_eq!(model.calls.load(Ordering::SeqCst), 0);
    ideapot_application::handle_stop_sharing(
        ideapot_application::StopSharingPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            ids: &FakeId::new(9000, 9000),
            clock: &FakeClock::new(1),
        },
        &principal(Uuid::from_u128(31)),
        ideapot_wire::sharing::StopSharingWire {
            command_id: Uuid::from_u128(9000),
            topic_id: topic,
            share_id: share,
        },
    )
    .await
    .expect("revoke the real input grant while body read is paused");
    let after_revocation = store.events();
    assert_eq!(after_revocation.len(), baseline + 1);
    assert!(matches!(
        &after_revocation[baseline].event,
        DomainEvent::ShareStopped(stopped) if stopped.share_id == share
    ));
    release.send(()).expect("resume protected material read");
    assert_eq!(
        summary.await.expect("summary task"),
        Err(AiSessionCommandError::Conflict)
    );
    assert!(content.reads.lock().contains(&content_ref(92)));
    assert_eq!(model.calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        store.events(),
        after_revocation,
        "no summary or budget commit"
    );
}

#[tokio::test]
async fn command_retry_is_idempotent_and_digest_mismatch_conflicts_without_recalling_model() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = ReadFixture {
        owner,
        topic,
        session: Some(state(owner, topic, 0, 2, false)),
        approval: Some((approval(topic), ideapot_application::LedgerPosition(50))),
    };
    let commit = MemoryCommitPort::default();
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let ids = FakeId::new(100, 200);
    let clock = FakeClock::new(1);
    let result = ask_question(
        &ideapot_application::AiSessionModelPorts {
            commit: &commit,
            reader: &Live::new(&reader, &commit),
            workbench: &reader,
            content: &Content,
            model: &model,
            ids: &ids,
            clock: &clock,
        },
        &principal(owner),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: Uuid::from_u128(10),
            command_id: Uuid::from_u128(77),
            question: "same question".into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(12000),
        },
    )
    .await
    .expect("first ask");
    let retry = ask_question(
        &ideapot_application::AiSessionModelPorts {
            commit: &commit,
            reader: &Live::new(&reader, &commit),
            workbench: &reader,
            content: &Content,
            model: &model,
            ids: &ids,
            clock: &clock,
        },
        &principal(owner),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: Uuid::from_u128(10),
            command_id: Uuid::from_u128(77),
            question: "same question".into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(12000),
        },
    )
    .await
    .expect("retry");
    assert_eq!(result.session_id, retry.session_id);
    assert_eq!(model.calls.load(Ordering::SeqCst), 1);
    assert_eq!(commit.event_count(), 4);
    let events = commit.events();
    let evidence = events
        .iter()
        .find_map(|recorded| match &recorded.event {
            DomainEvent::AiSession(AiSessionEvent::EvidenceUsed {
                output_id,
                used_content,
                authorization_position,
                ..
            }) => Some((output_id, used_content, authorization_position)),
            _ => None,
        })
        .expect("evidence-use event");
    assert_eq!(*evidence.2, 50);
    assert!(evidence
        .1
        .iter()
        .any(|reference| reference.content_id == Uuid::from_u128(4)));
    assert!(evidence
        .1
        .iter()
        .any(|reference| reference.content_id == Uuid::from_u128(5)));
    assert!(evidence.1.len() >= 3);
    let stored_output = commit.content(evidence.0).expect("stored derived answer");
    assert!(stored_output.contains("\"evidence\""));
    assert!(!format!("{:?}", evidence).contains("private title"));
    assert_eq!(
        ask_question(
            &ideapot_application::AiSessionModelPorts {
                commit: &commit,
                reader: &Live::new(&reader, &commit),
                workbench: &reader,
                content: &Content,
                model: &model,
                ids: &ids,
                clock: &clock,
            },
            &principal(owner),
            ideapot_application::AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: Uuid::from_u128(10),
                command_id: Uuid::from_u128(77),
                question: "different question".into(),
                objection_id: None,
                facilitation_mode: None,
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
        )
        .await,
        Err(AiSessionCommandError::Conflict)
    );
}

#[tokio::test]
async fn missing_limit_and_foreign_session_fail_without_model_invocation() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let read = ReadFixture {
        owner,
        topic,
        session: None,
        approval: Some((approval(topic), ideapot_application::LedgerPosition(50))),
    };
    let commit = MemoryCommitPort::default();
    let ids = FakeId::new(100, 200);
    let clock = FakeClock::new(1);
    assert_eq!(
        open_ai_session(&commit, &read, &ids, &clock, &principal(owner), topic, None).await,
        Err(AiSessionCommandError::Denied)
    );
    assert_eq!(commit.event_count(), 0);
    let read = ReadFixture {
        session: Some(state(owner, topic, 0, 2, false)),
        ..read
    };
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    assert_eq!(
        ask_question(
            &ideapot_application::AiSessionModelPorts {
                commit: &commit,
                reader: &Live::new(&read, &commit),
                workbench: &read,
                content: &Content,
                model: &model,
                ids: &ids,
                clock: &clock,
            },
            &principal(Uuid::from_u128(31)),
            ideapot_application::AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: Uuid::from_u128(10),
                command_id: Uuid::from_u128(78),
                question: "secret".into(),
                objection_id: None,
                facilitation_mode: None,
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
        )
        .await,
        Err(AiSessionCommandError::NotFound)
    );
    assert_eq!(model.calls.load(Ordering::SeqCst), 0);
    assert_eq!(commit.event_count(), 0);
}

#[tokio::test]
async fn out_of_scope_and_model_failure_leave_the_batch_uncommitted() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let ids = FakeId::new(100, 200);
    let clock = FakeClock::new(1);
    let commit = MemoryCommitPort::default();
    let out_of_scope = ReadFixture {
        owner,
        topic,
        session: Some(state(owner, topic, 0, 2, false)),
        approval: Some((
            approval(Uuid::from_u128(21)),
            ideapot_application::LedgerPosition(50),
        )),
    };
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    assert_eq!(
        ask_question(
            &ideapot_application::AiSessionModelPorts {
                commit: &commit,
                reader: &Live::new(&out_of_scope, &commit),
                workbench: &out_of_scope,
                content: &Content,
                model: &model,
                ids: &ids,
                clock: &clock,
            },
            &principal(owner),
            ideapot_application::AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: Uuid::from_u128(10),
                command_id: Uuid::from_u128(79),
                question: "question".into(),
                objection_id: None,
                facilitation_mode: None,
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
        )
        .await,
        Err(AiSessionCommandError::Denied)
    );
    assert_eq!(model.calls.load(Ordering::SeqCst), 0);
    let allowed = ReadFixture {
        approval: Some((approval(topic), ideapot_application::LedgerPosition(50))),
        ..out_of_scope
    };
    let failing = Model {
        calls: AtomicUsize::new(0),
        fail: true,
    };
    assert_eq!(
        ask_question(
            &ideapot_application::AiSessionModelPorts {
                commit: &commit,
                reader: &Live::new(&allowed, &commit),
                workbench: &allowed,
                content: &Content,
                model: &failing,
                ids: &ids,
                clock: &clock,
            },
            &principal(owner),
            ideapot_application::AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: Uuid::from_u128(10),
                command_id: Uuid::from_u128(80),
                question: "question".into(),
                objection_id: None,
                facilitation_mode: None,
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
        )
        .await,
        Err(AiSessionCommandError::CallUnavailable)
    );
    assert_eq!(failing.calls.load(Ordering::SeqCst), 1);
    assert_eq!(commit.event_count(), 1, "the admitted call is charged");
}

#[tokio::test]
async fn every_processing_policy_mismatch_and_missing_approval_denies_before_provider_or_commit() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let baseline = approval(topic);
    let mut wrong_provider = baseline.clone();
    wrong_provider.provider = "other".into();
    let mut wrong_model = baseline.clone();
    wrong_model.model_id = "other-model".into();
    let mut wrong_purpose = baseline.clone();
    wrong_purpose.purpose = "other-purpose".into();
    let mut stores_responses = baseline.clone();
    stores_responses.store_responses = true;
    let mut has_hosted_tools = baseline;
    has_hosted_tools.hosted_tools = vec!["web_search".into()];
    let cases = [
        (
            "provider",
            Some((wrong_provider, ideapot_application::LedgerPosition(50))),
        ),
        (
            "model",
            Some((wrong_model, ideapot_application::LedgerPosition(50))),
        ),
        (
            "purpose",
            Some((wrong_purpose, ideapot_application::LedgerPosition(50))),
        ),
        (
            "response storage",
            Some((stores_responses, ideapot_application::LedgerPosition(50))),
        ),
        (
            "hosted tools",
            Some((has_hosted_tools, ideapot_application::LedgerPosition(50))),
        ),
        ("missing approval", None),
    ];

    for (index, (dimension, policy)) in cases.into_iter().enumerate() {
        let reader = ReadFixture {
            owner,
            topic,
            session: Some(state(owner, topic, 0, 2, false)),
            approval: policy,
        };
        let commit = MemoryCommitPort::default();
        let model = Model {
            calls: AtomicUsize::new(0),
            fail: false,
        };
        let result = ask_question(
            &ideapot_application::AiSessionModelPorts {
                commit: &commit,
                reader: &Live::new(&reader, &commit),
                workbench: &reader,
                content: &Content,
                model: &model,
                ids: &FakeId::new(100, 200),
                clock: &FakeClock::new(1),
            },
            &principal(owner),
            ideapot_application::AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: Uuid::from_u128(10),
                command_id: Uuid::from_u128(100 + index as u128),
                question: "question".into(),
                objection_id: None,
                facilitation_mode: None,
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
        )
        .await;
        assert_eq!(result, Err(AiSessionCommandError::Denied), "{dimension}");
        assert_eq!(
            model.calls.load(Ordering::SeqCst),
            0,
            "{dimension} rejection must precede provider invocation"
        );
        assert_eq!(
            commit.event_count(),
            0,
            "{dimension} rejection must not commit"
        );
    }
}

struct EmptyModel {
    calls: AtomicUsize,
}
#[async_trait]
impl ModelPort for EmptyModel {
    async fn answer(&self, _request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(ModelAnswer {
            claim_draft: None,
            automatic_question: None,
            automatic_review: None,
            automatic_context_check: None,
            expert_suggestion: None,
            evidence: Vec::new(),
            hypotheses: Vec::new(),
            unknowns: Vec::new(),
            inaccessible_evidence_count: 0,
            partial_perspective: ideapot_application::PartialPerspective::default(),
            follow_up: None,
            stale: Vec::new(),
            coverage: Vec::new(),
            key_questions: Vec::new(),
            clarification: None,
        })
    }
}
fn retry_question(command: u128) -> ideapot_application::AskQuestionRequest<'static> {
    ideapot_application::AskQuestionRequest {
        answer_language: ideapot_application::AnswerLanguage::English,
        session_id: Uuid::from_u128(10),
        command_id: Uuid::from_u128(command),
        question: "retryable question".into(),
        objection_id: None,
        facilitation_mode: None,
        model_id: "gpt-6-luna",
        input_budget: Some(12000),
    }
}

#[tokio::test]
async fn failed_provider_attempt_stays_charged_and_same_command_retry_never_redispatches() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = ReadFixture {
        owner,
        topic,
        session: Some(state(owner, topic, 0, 1, false)),
        approval: Some((approval(topic), ideapot_application::LedgerPosition(50))),
    };
    let commit = MemoryCommitPort::default();
    let ids = FakeId::new(100, 200);
    let clock = FakeClock::new(1);
    let owner_principal = principal(owner);
    let failing = Model {
        calls: AtomicUsize::new(0),
        fail: true,
    };
    assert_eq!(
        ask_question(
            &ideapot_application::AiSessionModelPorts {
                commit: &commit,
                reader: &Live::new(&reader, &commit),
                workbench: &reader,
                content: &Content,
                model: &failing,
                ids: &ids,
                clock: &clock,
            },
            &owner_principal,
            retry_question(88),
        )
        .await,
        Err(AiSessionCommandError::CallUnavailable)
    );
    assert_eq!(failing.calls.load(Ordering::SeqCst), 1);
    // The debit and the exhaustion it caused are durable; nothing else is.
    assert_eq!(commit.event_count(), 2);
    assert!(matches!(
        commit.events()[0].event,
        DomainEvent::AiSession(AiSessionEvent::ModelCallAdmitted(_))
    ));
    assert!(matches!(
        commit.events()[1].event,
        DomainEvent::AiSession(AiSessionEvent::QuestionBudgetExhausted { .. })
    ));

    // The session now reads as spent. The exact retry is answered from the
    // admission, never redispatched and never reported as plain exhaustion;
    // a new command is an ordinary free refusal.
    let spent = ReadFixture {
        owner,
        topic,
        session: Some(state(owner, topic, 1, 1, true)),
        approval: Some((approval(topic), ideapot_application::LedgerPosition(50))),
    };
    let succeeding = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let spent_ports = ideapot_application::AiSessionModelPorts {
        commit: &commit,
        reader: &spent,
        workbench: &spent,
        content: &Content,
        model: &succeeding,
        ids: &ids,
        clock: &clock,
    };
    assert_eq!(
        ask_question(&spent_ports, &owner_principal, retry_question(88)).await,
        Err(AiSessionCommandError::CallInterrupted)
    );
    assert_eq!(
        ask_question(&spent_ports, &owner_principal, retry_question(89)).await,
        Err(AiSessionCommandError::BudgetExhausted)
    );
    assert_eq!(succeeding.calls.load(Ordering::SeqCst), 0);
    assert_eq!(commit.event_count(), 2);
}

#[tokio::test]
async fn malformed_provider_output_stays_charged_and_exact_retry_never_redispatches() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = ReadFixture {
        owner,
        topic,
        session: Some(state(owner, topic, 0, 2, false)),
        approval: Some((approval(topic), ideapot_application::LedgerPosition(50))),
    };
    let commit = MemoryCommitPort::default();
    let ids = FakeId::new(100, 200);
    let clock = FakeClock::new(1);
    let owner_principal = principal(owner);
    let malformed = EmptyModel {
        calls: AtomicUsize::new(0),
    };
    for attempt in 0..2 {
        let expected = if attempt == 0 {
            AiSessionCommandError::CallUnavailable
        } else {
            AiSessionCommandError::CallInterrupted
        };
        assert_eq!(
            ask_question(
                &ideapot_application::AiSessionModelPorts {
                    commit: &commit,
                    reader: &Live::new(&reader, &commit),
                    workbench: &reader,
                    content: &Content,
                    model: &malformed,
                    ids: &ids,
                    clock: &clock,
                },
                &owner_principal,
                retry_question(90),
            )
            .await,
            Err(expected),
            "attempt {attempt}"
        );
        assert_eq!(malformed.calls.load(Ordering::SeqCst), 1);
        assert_eq!(commit.event_count(), 1, "one debit, no output");
    }
}

#[tokio::test]
async fn reopening_session_with_changed_deployment_limit_keeps_creation_limit() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = ReadFixture {
        owner,
        topic,
        session: None,
        approval: Some((approval(topic), ideapot_application::LedgerPosition(50))),
    };
    let commit = MemoryCommitPort::default();
    let ids = FakeId::new(100, 200);
    let clock = FakeClock::new(1);
    let owner_principal = principal(owner);
    let created = open_ai_session(
        &commit,
        &reader,
        &ids,
        &clock,
        &owner_principal,
        topic,
        Some(10),
    )
    .await
    .expect("create session");
    let mut persisted = state(owner, topic, 0, 10, false);
    persisted.state.session_id = created.session_id;
    let existing_reader = ReadFixture {
        session: Some(persisted),
        ..reader
    };
    let reopened = open_ai_session(
        &commit,
        &existing_reader,
        &ids,
        &clock,
        &owner_principal,
        topic,
        Some(20),
    )
    .await
    .expect("deployment limit does not change session identity");

    assert_eq!(reopened.session_id, created.session_id);
    assert_eq!(reopened.remaining, 10);
    assert!(reopened.answer.is_none());
    assert_eq!(commit.event_count(), 1);
    assert!(matches!(
        &commit.events()[0].event,
        DomainEvent::AiSession(AiSessionEvent::SessionOpened {
            question_limit: 10,
            ..
        })
    ));
}

#[tokio::test]
async fn spent_budget_prevents_provider_call() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let read = ReadFixture {
        owner,
        topic,
        session: Some(state(owner, topic, 2, 2, true)),
        approval: Some((approval(topic), ideapot_application::LedgerPosition(50))),
    };
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let result = ask_question(
        &ideapot_application::AiSessionModelPorts {
            commit: &MemoryCommitPort::default(),
            reader: &read,
            workbench: &read,
            content: &Content,
            model: &model,
            ids: &FakeId::new(100, 200),
            clock: &FakeClock::new(1),
        },
        &principal(owner),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: Uuid::from_u128(10),
            command_id: Uuid::from_u128(81),
            question: "question".into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(12000),
        },
    )
    .await;
    assert_eq!(result, Err(AiSessionCommandError::BudgetExhausted));
    assert_eq!(model.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn overlapping_identical_commands_invoke_provider_once_and_commit_once() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = Arc::new(ReadFixture {
        owner,
        topic,
        session: Some(state(owner, topic, 0, 2, false)),
        approval: Some((approval(topic), ideapot_application::LedgerPosition(50))),
    });
    let commit = Arc::new(MemoryCommitPort::default());
    let ids = Arc::new(FakeId::new(100, 200));
    let clock = Arc::new(FakeClock::new(1));
    let owner_principal = Arc::new(principal(owner));
    let (entered, mut entered_rx) = tokio::sync::mpsc::unbounded_channel();
    let (release, release_rx) = tokio::sync::oneshot::channel();
    let model = Arc::new(BlockingFirstModel {
        calls: AtomicUsize::new(0),
        entered,
        release_first: tokio::sync::Mutex::new(Some(release_rx)),
    });

    let task_commit = Arc::clone(&commit);
    let task_model = Arc::clone(&model);
    let task = tokio::spawn(async move {
        let content = Content;
        let ports = ideapot_application::AiSessionModelPorts {
            commit: task_commit.as_ref(),
            reader: &Live::new(reader.as_ref(), task_commit.as_ref()),
            workbench: reader.as_ref(),
            content: &content,
            model: task_model.as_ref(),
            ids: ids.as_ref(),
            clock: clock.as_ref(),
        };
        tokio::join!(
            ask_question(
                &ports,
                owner_principal.as_ref(),
                ideapot_application::AskQuestionRequest {
                    answer_language: ideapot_application::AnswerLanguage::English,
                    session_id: Uuid::from_u128(10),
                    command_id: Uuid::from_u128(89),
                    question: "same question".into(),
                    objection_id: None,
                    facilitation_mode: None,
                    model_id: "gpt-6-luna",
                    input_budget: Some(12000),
                },
            ),
            ask_question(
                &ports,
                owner_principal.as_ref(),
                ideapot_application::AskQuestionRequest {
                    answer_language: ideapot_application::AnswerLanguage::English,
                    session_id: Uuid::from_u128(10),
                    command_id: Uuid::from_u128(89),
                    question: "same question".into(),
                    objection_id: None,
                    facilitation_mode: None,
                    model_id: "gpt-6-luna",
                    input_budget: Some(12000),
                },
            )
        )
    });

    entered_rx.recv().await.expect("first provider entry");
    release.send(()).expect("release provider");
    let (first, second) = task.await.expect("concurrent questions");
    assert_eq!(first, second);
    assert_eq!(model.calls.load(Ordering::SeqCst), 1);
    assert_eq!(commit.event_count(), 4);
}

#[tokio::test]
async fn membership_removal_during_content_reads_conflicts_before_model_call() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let commit = Arc::new(MemoryCommitPort::default());
    let reader = RemovalAwareReader {
        inner: ReadFixture {
            owner,
            topic,
            session: Some(state(owner, topic, 0, 2, false)),
            approval: Some((approval(topic), ideapot_application::LedgerPosition(50))),
        },
        commit: Arc::clone(&commit),
    };
    let content = RemoveOwnerOnRead {
        commit: Arc::clone(&commit),
        owner,
        topic,
        removed: AtomicBool::new(false),
    };
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let result = ask_question(
        &ideapot_application::AiSessionModelPorts {
            commit: commit.as_ref(),
            reader: &Live::new(&reader, commit.as_ref()),
            workbench: &reader,
            content: &content,
            model: &model,
            ids: &FakeId::new(100, 200),
            clock: &FakeClock::new(1),
        },
        &principal(owner),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: Uuid::from_u128(10),
            command_id: Uuid::from_u128(90),
            question: "question after removal".into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(12000),
        },
    )
    .await;
    assert_eq!(result, Err(AiSessionCommandError::Conflict));
    assert_eq!(model.calls.load(Ordering::SeqCst), 0);
    assert_eq!(commit.event_count(), 1);
    assert!(matches!(
        commit.events()[0].event,
        DomainEvent::TopicMemberRemoved(_)
    ));
}

#[tokio::test]
async fn membership_change_during_model_call_conflicts_before_answer_or_debit_commit() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = Arc::new(ReadFixture {
        owner,
        topic,
        session: Some(state(owner, topic, 0, 2, false)),
        approval: Some((approval(topic), ideapot_application::LedgerPosition(50))),
    });
    let commit = Arc::new(MemoryCommitPort::default());
    let ids = Arc::new(FakeId::new(100, 200));
    let clock = Arc::new(FakeClock::new(1));
    let owner_principal = Arc::new(principal(owner));
    let (entered, mut entered_rx) = tokio::sync::mpsc::unbounded_channel();
    let (release, release_rx) = tokio::sync::oneshot::channel();
    let model = Arc::new(BlockingFirstModel {
        calls: AtomicUsize::new(0),
        entered,
        release_first: tokio::sync::Mutex::new(Some(release_rx)),
    });
    let task_commit = Arc::clone(&commit);
    let task_model = Arc::clone(&model);
    let task_reader = Arc::clone(&reader);
    let task_ids = Arc::clone(&ids);
    let task_clock = Arc::clone(&clock);
    let task_principal = Arc::clone(&owner_principal);
    let question = tokio::spawn(async move {
        ask_question(
            &ideapot_application::AiSessionModelPorts {
                commit: task_commit.as_ref(),
                reader: &Live::new(task_reader.as_ref(), task_commit.as_ref()),
                workbench: task_reader.as_ref(),
                content: &Content,
                model: task_model.as_ref(),
                ids: task_ids.as_ref(),
                clock: task_clock.as_ref(),
            },
            task_principal.as_ref(),
            ideapot_application::AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: Uuid::from_u128(10),
                command_id: Uuid::from_u128(90),
                question: "question while removal occurs".into(),
                objection_id: None,
                facilitation_mode: None,
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
        )
        .await
    });
    entered_rx.recv().await.expect("model entered");

    let event = DomainEvent::TopicMemberRemoved(TopicMemberRemoved {
        schema_version: 1,
        topic_id: topic,
        member_id: owner,
    });
    commit
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: topic,
                version: 0,
            }],
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: Uuid::from_u128(900),
                    causation_id: Uuid::from_u128(0xdead),
                    correlation_id: Uuid::from_u128(0xdead),
                    actor: owner_principal.actor.clone(),
                    recorded_at: 1,
                    stream_id: topic,
                    payload: ideapot_application::canonicalize(&event),
                },
                event,
            }],
            content_writes: vec![],
            attachment_writes: vec![],
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: owner,
                    command_type: "TopicMember".into(),
                    scope_marker: topic.to_string(),
                    key: Uuid::from_u128(91),
                },
                request_digest: [1; 32],
                result_bytes: vec![],
            },
        })
        .await
        .expect("membership removal commits while provider is blocked");
    let folded = commit
        .topic_access_snapshot(topic)
        .await
        .expect("memory access fold")
        .expect("topic snapshot");
    assert!(!folded.facts.members.contains(&owner));
    assert_eq!(folded.facts.version, 1);
    assert_eq!(
        folded.authorization_position,
        ideapot_application::LedgerPosition(2)
    );
    release.send(()).expect("release provider");
    assert_eq!(
        question.await.expect("question task"),
        Err(AiSessionCommandError::CallConflict)
    );
    assert_eq!(model.calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        commit.event_count(),
        2,
        "the admission and the removal are recorded"
    );
    assert!(matches!(
        commit.events()[0].event,
        DomainEvent::AiSession(AiSessionEvent::ModelCallAdmitted(_))
    ));
    assert!(matches!(
        commit.events()[1].event,
        DomainEvent::TopicMemberRemoved(_)
    ));
}
#[tokio::test]
async fn unmembered_operator_can_admit_and_related_nonmember_is_rejected_without_commit() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let admin = Uuid::from_u128(31);
    let outsider = Uuid::from_u128(32);
    let reader = Arc::new(ReadFixture {
        owner,
        topic,
        session: None,
        approval: None,
    });
    let clock = FakeClock::new(1);
    let ids = FakeId::new(100, 200);

    let admit_commit = MemoryCommitPort::default();
    handle_membership(
        &admit_commit,
        reader.clone(),
        &ids,
        &clock,
        &principal(admin),
        MembershipRequest {
            command_id: Uuid::from_u128(40),
            topic_id: topic,
            member_id: outsider,
            action: MembershipAction::Admit,
        },
    )
    .await
    .expect("trusted unmembered admin can admit");
    assert!(matches!(
        admit_commit.events()[0].event,
        DomainEvent::TopicMemberAdmitted(_)
    ));

    let relate_commit = MemoryCommitPort::default();
    assert_eq!(
        handle_membership(
            &relate_commit,
            reader,
            &ids,
            &clock,
            &principal(admin),
            MembershipRequest {
                command_id: Uuid::from_u128(41),
                topic_id: topic,
                member_id: outsider,
                action: MembershipAction::Relate {
                    reason: "not a member".into(),
                },
            },
        )
        .await,
        Err(MembershipError::NotFound)
    );
    assert_eq!(relate_commit.event_count(), 0);
}

#[tokio::test]
async fn simultaneous_last_slot_requests_commit_exactly_one_debit() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = ReadFixture {
        owner,
        topic,
        session: Some(state(owner, topic, 0, 1, false)),
        approval: Some((approval(topic), ideapot_application::LedgerPosition(50))),
    };
    let commit = MemoryCommitPort::default();
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let ids = FakeId::new(100, 200);
    let clock = FakeClock::new(1);
    let owner_principal = principal(owner);
    let live = Live::new(&reader, &commit);
    let ports = ideapot_application::AiSessionModelPorts {
        commit: &commit,
        reader: &live,
        workbench: &reader,
        content: &Content,
        model: &model,
        ids: &ids,
        clock: &clock,
    };
    let request = |command: u128, question: &str| ideapot_application::AskQuestionRequest {
        answer_language: ideapot_application::AnswerLanguage::English,
        session_id: Uuid::from_u128(10),
        command_id: Uuid::from_u128(command),
        question: question.into(),
        objection_id: None,
        facilitation_mode: None,
        model_id: "gpt-6-luna",
        input_budget: Some(12000),
    };
    // The first request passes every preflight and parks at its admission
    // commit, holding the only remaining slot unspent.
    let hold = commit.hold_next_commit_at(
        ideapot_application::testkit::conformance::persistence::CommitStage::TransactionCommit,
    );
    let first = ask_question(&ports, &owner_principal, request(82, "first"));
    tokio::pin!(first);
    tokio::select! {
        () = hold.wait_held() => {}
        result = &mut first => panic!("first request finished before its admission: {result:?}"),
    }
    // The second request sees the same unspent slot, is admitted first and
    // records its answer; its debit exhausts the session.
    let second = ask_question(&ports, &owner_principal, request(83, "second"))
        .await
        .expect("second request takes the last slot");
    assert_eq!(second.remaining, 0);
    hold.release();
    assert_eq!(
        first.await,
        Err(AiSessionCommandError::Conflict),
        "the parked admission is refused: no debit, no provider call"
    );
    assert_eq!(
        model.calls.load(Ordering::SeqCst),
        1,
        "the loser is refused at admission, before any provider call"
    );
    assert_eq!(
        commit
            .events()
            .iter()
            .filter(|record| matches!(
                record.event,
                DomainEvent::AiSession(AiSessionEvent::ModelCallAdmitted(_))
            ))
            .count(),
        1
    );
    assert_eq!(commit.event_count(), 5);
}
#[tokio::test]
async fn successful_question_limit_raise_retry_returns_original_success() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let commit = MemoryCommitPort::default();
    let ids = FakeId::new(100, 200);
    let clock = FakeClock::new(1);
    let initial = ReadFixture {
        owner,
        topic,
        session: Some(state(owner, topic, 1, 1, true)),
        approval: Some((approval(topic), ideapot_application::LedgerPosition(50))),
    };
    let command_id = Uuid::from_u128(86);
    raise_question_limit(
        &ideapot_application::AiSessionCommandPorts {
            commit: &commit,
            reader: &initial,
            ids: &ids,
            clock: &clock,
        },
        &principal(owner),
        ideapot_application::RaiseQuestionLimitRequest {
            session_id: Uuid::from_u128(10),
            new_limit: 2,
            command_id,
        },
    )
    .await
    .expect("first raise");
    let after_raise = ReadFixture {
        session: Some(state(owner, topic, 1, 2, true)),
        ..initial
    };
    raise_question_limit(
        &ideapot_application::AiSessionCommandPorts {
            commit: &commit,
            reader: &after_raise,
            ids: &ids,
            clock: &clock,
        },
        &principal(owner),
        ideapot_application::RaiseQuestionLimitRequest {
            session_id: Uuid::from_u128(10),
            new_limit: 2,
            command_id,
        },
    )
    .await
    .expect("retry returns original success before validating the new state");
    assert_eq!(commit.event_count(), 1);
}

#[tokio::test]
async fn successful_resume_retry_returns_original_success() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let commit = MemoryCommitPort::default();
    let ids = FakeId::new(100, 200);
    let clock = FakeClock::new(1);
    let initial = ReadFixture {
        owner,
        topic,
        session: Some(state(owner, topic, 1, 2, true)),
        approval: Some((approval(topic), ideapot_application::LedgerPosition(50))),
    };
    let command_id = Uuid::from_u128(87);
    resume_ai_session(
        &commit,
        &initial,
        &ids,
        &clock,
        &principal(owner),
        Uuid::from_u128(10),
        command_id,
    )
    .await
    .expect("first resume");
    let unavailable_after_commit = ReadFixture {
        session: None,
        ..initial
    };
    resume_ai_session(
        &commit,
        &unavailable_after_commit,
        &ids,
        &clock,
        &principal(owner),
        Uuid::from_u128(10),
        command_id,
    )
    .await
    .expect("retry returns original success without re-reading session state");
    assert_eq!(commit.event_count(), 1);
}

#[tokio::test]
async fn exhausted_summary_budget_never_calls_model() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = ReadFixture {
        owner,
        topic,
        session: Some(state(owner, topic, 1, 1, true)),
        approval: Some((approval(topic), ideapot_application::LedgerPosition(50))),
    };
    let commit = MemoryCommitPort::default();
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let result = ideapot_application::compose_summary(
        &ideapot_application::AiSessionModelPorts {
            commit: &commit,
            reader: &Live::new(&reader, &commit),
            workbench: &reader,
            content: &Content,
            model: &model,
            ids: &FakeId::new(100, 200),
            clock: &FakeClock::new(1),
        },
        &principal(owner),
        ideapot_application::ComposeSummaryRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: Uuid::from_u128(10),
            command_id: Uuid::from_u128(77),
            turn_ids: vec![Uuid::from_u128(61)],
            material_ids: vec![],
            model_id: "gpt-6-luna",
            input_budget: Some(12000),
        },
    )
    .await;
    assert_eq!(result, Err(AiSessionCommandError::BudgetExhausted));
    assert_eq!(model.calls.load(Ordering::SeqCst), 0);
    assert_eq!(commit.event_count(), 0);
}

#[tokio::test]
async fn approval_withdrawn_during_content_reads_denies_before_provider_call() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = WithdrawingApprovalReader {
        inner: ReadFixture {
            owner,
            topic,
            session: Some(state(owner, topic, 0, 2, false)),
            approval: Some((approval(topic), ideapot_application::LedgerPosition(50))),
        },
        armed: AtomicBool::new(true),
    };
    let commit = MemoryCommitPort::default();
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let result = ask_question(
        &ideapot_application::AiSessionModelPorts {
            commit: &commit,
            reader: &Live::new(&reader, &commit),
            workbench: &reader,
            content: &Content,
            model: &model,
            ids: &FakeId::new(100, 200),
            clock: &FakeClock::new(1),
        },
        &principal(owner),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: Uuid::from_u128(10),
            command_id: Uuid::from_u128(90),
            question: "question after withdrawal".into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(12000),
        },
    )
    .await;
    assert_eq!(result, Err(AiSessionCommandError::Denied));
    assert_eq!(model.calls.load(Ordering::SeqCst), 0);
    assert_eq!(commit.event_count(), 0);
}

#[tokio::test]
async fn approval_withdrawn_during_final_snapshot_denies_before_provider_call() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = SnapshotWithdrawingApprovalReader {
        inner: ReadFixture {
            owner,
            topic,
            session: Some(state(owner, topic, 0, 2, false)),
            approval: Some((approval(topic), ideapot_application::LedgerPosition(50))),
        },
        snapshots: AtomicUsize::new(0),
        withdrawn: AtomicBool::new(false),
    };
    let commit = MemoryCommitPort::default();
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let result = ask_question(
        &ideapot_application::AiSessionModelPorts {
            commit: &commit,
            reader: &Live::new(&reader, &commit),
            workbench: &reader,
            content: &Content,
            model: &model,
            ids: &FakeId::new(100, 200),
            clock: &FakeClock::new(1),
        },
        &principal(owner),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: Uuid::from_u128(10),
            command_id: Uuid::from_u128(91),
            question: "question during final snapshot".into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(12000),
        },
    )
    .await;
    assert_eq!(result, Err(AiSessionCommandError::Denied));
    assert_eq!(model.calls.load(Ordering::SeqCst), 0);
    assert_eq!(commit.event_count(), 0);
}

#[tokio::test]
async fn summary_approval_withdrawn_before_provider_call_denies_without_inference() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let mut session = state(owner, topic, 0, 1, false);
    session.turns.push(SessionTurn {
        question: "Selected question".into(),
        answer: "Selected answer".into(),
        question_ref: content_ref(60),
        answer_ref: content_ref(61),
        event_id: Uuid::from_u128(60),
        provenance: None,
    });
    let reader = WithdrawingApprovalReader {
        inner: ReadFixture {
            owner,
            topic,
            session: Some(session),
            approval: Some((approval(topic), ideapot_application::LedgerPosition(50))),
        },
        armed: AtomicBool::new(true),
    };
    let commit = MemoryCommitPort::default();
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let result = ideapot_application::compose_summary(
        &ideapot_application::AiSessionModelPorts {
            commit: &commit,
            reader: &Live::new(&reader, &commit),
            workbench: &reader,
            content: &Content,
            model: &model,
            ids: &FakeId::new(100, 200),
            clock: &FakeClock::new(1),
        },
        &principal(owner),
        ideapot_application::ComposeSummaryRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: Uuid::from_u128(10),
            command_id: Uuid::from_u128(77),
            turn_ids: vec![Uuid::from_u128(61)],
            material_ids: vec![],
            model_id: "gpt-6-luna",
            input_budget: Some(12000),
        },
    )
    .await;
    assert_eq!(result, Err(AiSessionCommandError::Denied));
    assert_eq!(model.calls.load(Ordering::SeqCst), 0);
    assert_eq!(commit.event_count(), 0);
}

#[tokio::test]
async fn claim_reviewed_after_context_assembly_conflicts_before_inference() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = ClaimMutationReader {
        inner: ReadFixture {
            owner,
            topic,
            session: Some(state(owner, topic, 0, 2, false)),
            approval: Some((approval(topic), ideapot_application::LedgerPosition(50))),
        },
        assembled: AtomicBool::new(false),
        claim_stream: Uuid::from_u128(300),
    };
    let commit = MemoryCommitPort::default();
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let result = ask_question(
        &ideapot_application::AiSessionModelPorts {
            commit: &commit,
            reader: &Live::new(&reader, &commit),
            workbench: &reader,
            content: &Content,
            model: &model,
            ids: &FakeId::new(100, 200),
            clock: &FakeClock::new(1),
        },
        &principal(owner),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: Uuid::from_u128(10),
            command_id: Uuid::from_u128(90),
            question: "question about a freshly reviewed claim".into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(12000),
        },
    )
    .await;
    assert_eq!(result, Err(AiSessionCommandError::Conflict));
    assert_eq!(model.calls.load(Ordering::SeqCst), 0);
    assert_eq!(commit.event_count(), 0);
}

#[tokio::test]
async fn withdrawn_and_lost_material_are_denied_before_reads_but_citing_claims_remain_marked() {
    use ideapot_wire::workbench::{WorkbenchActionWire, WorkbenchCommandWire};
    for lost in [false, true] {
        let (store, reader, ids) =
            summary_material_fixture(ideapot_application::MaterialAudience::TopicMembers).await;
        let material_id = Uuid::from_u128(90);
        for action in [
            WorkbenchActionWire::RecordClaim {
                body: "The source supports this judgment".into(),
                form: "Claim".into(),
                state: "Verified fact".into(),
                evidence: vec![ideapot_wire::workbench::MaterialCitationWire {
                    material_id,
                    version: 1,
                }],
                condition: None,
                scope: None,
                review_result: Some("Checked the source".into()),
                interprets: Vec::new(),
            },
            if lost {
                WorkbenchActionWire::ReportMaterialAccessLost {
                    material_id,
                    reason: "The original is gone".into(),
                }
            } else {
                WorkbenchActionWire::WithdrawMaterial {
                    material_id,
                    reason: "The original is withdrawn".into(),
                }
            },
        ] {
            ideapot_application::handle_workbench(
                ideapot_application::WorkbenchCommandPorts {
                    commit: store.as_ref(),
                    reads: store.clone(),
                    access: store.clone(),
                    blobs: &ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
                    content_store: store.as_ref(),
                    extraction:
                        &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
                    ids: &ids,
                    clock: &FakeClock::new(1),
                },
                &principal(Uuid::from_u128(31)),
                WorkbenchCommandWire {
                    command_id: ids.next_uuid(),
                    topic_id: reader.topic,
                    action,
                },
            )
            .await
            .expect("real source change");
        }
        let baseline = store.events();
        let (content, _entered, _release) = summary_content(store.clone(), None);
        let model = SummaryModel {
            inner: Model {
                calls: AtomicUsize::new(0),
                fail: false,
            },
            prompts: Mutex::new(Vec::new()),
        };
        let denied = ideapot_application::compose_summary(
            &ideapot_application::AiSessionModelPorts {
                commit: store.as_ref(),
                reader: &Live::new(&reader, store.as_ref()),
                workbench: store.as_ref(),
                content: &content,
                model: &model,
                ids: &ids,
                clock: &FakeClock::new(1),
            },
            &principal(reader.owner),
            ideapot_application::ComposeSummaryRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: Uuid::from_u128(10),
                command_id: ids.next_uuid(),
                turn_ids: vec![Uuid::from_u128(61)],
                material_ids: vec![material_id],
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
        )
        .await;
        assert_eq!(denied, Err(AiSessionCommandError::Denied));
        assert!(content.reads.lock().is_empty());
        assert_eq!(model.inner.calls.load(Ordering::SeqCst), 0);
        assert_eq!(store.events(), baseline);
        ideapot_application::compose_summary(
            &ideapot_application::AiSessionModelPorts {
                commit: store.as_ref(),
                reader: &Live::new(&reader, store.as_ref()),
                workbench: store.as_ref(),
                content: &content,
                model: &model,
                ids: &ids,
                clock: &FakeClock::new(1),
            },
            &principal(reader.owner),
            ideapot_application::ComposeSummaryRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: Uuid::from_u128(10),
                command_id: ids.next_uuid(),
                turn_ids: vec![Uuid::from_u128(61)],
                material_ids: vec![],
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
        )
        .await
        .expect("claims remain in context");
        let prompts = model.prompts.lock();
        assert!(prompts[0].contains("The source supports this judgment"));
        assert!(prompts[0].contains("cited evidence withdrawn or unavailable; review needed"));
        assert!(!prompts[0].contains("Selected source body"));
        assert!(!content.reads.lock().contains(&content_ref(92)));
        let events = store.events();
        let source_id = events
            .iter()
            .find(|record| {
                matches!(
                    record.event,
                    DomainEvent::MaterialWithdrawn(_) | DomainEvent::MaterialAccessLost(_)
                )
            })
            .expect("source fact")
            .header
            .event_id;
        assert!(events.iter().any(|record| matches!(&record.event, DomainEvent::AiSession(AiSessionEvent::EvidenceUsed { used_event_ids, .. }) if used_event_ids.contains(&source_id))));
    }
}

#[tokio::test]
async fn regenerated_marked_answer_composes_without_reattaching_changed_public_material() {
    use ideapot_application::{
        approve_data_processing, compose_summary, handle_workbench, ApproveDataProcessing,
        WorkbenchReadPort,
    };
    use ideapot_wire::workbench::{
        MaterialCitationWire, WorkbenchActionWire, WorkbenchCommandWire,
    };
    async fn workbench(
        store: &Arc<MemoryCommitPort>,
        ids: &FakeId,
        topic: Uuid,
        action: WorkbenchActionWire,
    ) {
        handle_workbench(
            ideapot_application::WorkbenchCommandPorts {
                commit: store.as_ref(),
                reads: store.clone(),
                access: store.clone(),
                blobs: &ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
                content_store: store.as_ref(),
                extraction: &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(
                ),
                ids,
                clock: &FakeClock::new(1),
            },
            &principal(Uuid::from_u128(31)),
            WorkbenchCommandWire {
                command_id: ids.next_uuid(),
                topic_id: topic,
                action,
            },
        )
        .await
        .unwrap();
    }
    for change in 0..3 {
        let (store, fixture, ids) =
            summary_material_fixture(ideapot_application::MaterialAudience::TopicMembers).await;
        let material_id = Uuid::from_u128(90);
        workbench(
            &store,
            &ids,
            fixture.topic,
            WorkbenchActionWire::RecordClaim {
                body: "The public source supports this uncertain judgment".into(),
                form: "Claim".into(),
                state: "Uncertainty".into(),
                evidence: vec![MaterialCitationWire {
                    material_id,
                    version: 1,
                }],
                condition: None,
                scope: None,
                review_result: None,
                interprets: Vec::new(),
            },
        )
        .await;
        approve_data_processing(
            store.as_ref(),
            &ids,
            &FakeClock::new(1),
            &principal(fixture.owner),
            ApproveDataProcessing {
                provider: "openai".into(),
                model_id: "gpt-6-luna".into(),
                purpose: "demo".into(),
                store_responses: false,
                hosted_tools: vec![],
                approver_id: fixture.owner,
                criteria: Default::default(),
                approved_topic_ids: vec![fixture.topic],
            },
            ids.next_uuid(),
        )
        .await
        .unwrap();
        let session = open_ai_session(
            store.as_ref(),
            store.as_ref(),
            &ids,
            &FakeClock::new(1),
            &principal(fixture.owner),
            fixture.topic,
            Some(10),
        )
        .await
        .unwrap()
        .session_id;
        let model = SummaryModel {
            inner: Model {
                calls: AtomicUsize::new(0),
                fail: false,
            },
            prompts: Mutex::new(Vec::new()),
        };
        ask_question(
            &ideapot_application::AiSessionModelPorts {
                commit: store.as_ref(),
                reader: store.as_ref(),
                workbench: store.as_ref(),
                content: store.as_ref(),
                model: &model,
                ids: &ids,
                clock: &FakeClock::new(1),
            },
            &principal(fixture.owner),
            ideapot_application::AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: session,
                command_id: ids.next_uuid(),
                question: "Selected question before the source changes".into(),
                objection_id: None,
                facilitation_mode: None,
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
        )
        .await
        .unwrap();
        let initial = store.session_content(session).await.unwrap().unwrap();
        compose_summary(
            &ideapot_application::AiSessionModelPorts {
                commit: store.as_ref(),
                reader: store.as_ref(),
                workbench: store.as_ref(),
                content: store.as_ref(),
                model: &model,
                ids: &ids,
                clock: &FakeClock::new(1),
            },
            &principal(fixture.owner),
            ideapot_application::ComposeSummaryRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: session,
                command_id: ids.next_uuid(),
                turn_ids: vec![initial.turns[0].answer_ref.content_id],
                material_ids: vec![material_id],
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
        )
        .await
        .unwrap();
        let action = match change {
            0 => WorkbenchActionWire::ReviseMaterial {
                material_id,
                version: 1,
                filename: "selected.md".into(),
                body: "Revised public source".into(),
                reason: "Updated evidence".into(),
                attachment: None,
                interpretation: None,
                position: None,
            },
            1 => WorkbenchActionWire::WithdrawMaterial {
                material_id,
                reason: "Source withdrawn".into(),
            },
            _ => WorkbenchActionWire::ReportMaterialAccessLost {
                material_id,
                reason: "Original location unavailable".into(),
            },
        };
        workbench(&store, &ids, fixture.topic, action).await;
        let fresh = ask_question(
            &ideapot_application::AiSessionModelPorts {
                commit: store.as_ref(),
                reader: store.as_ref(),
                workbench: store.as_ref(),
                content: store.as_ref(),
                model: &model,
                ids: &ids,
                clock: &FakeClock::new(1),
            },
            &principal(fixture.owner),
            ideapot_application::AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: session,
                command_id: ids.next_uuid(),
                question: "Selected question regenerated after the source changes".into(),
                objection_id: None,
                facilitation_mode: None,
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
        )
        .await
        .unwrap();
        assert!(fresh.answer.unwrap().stale.is_empty());
        let current = store.session_content(session).await.unwrap().unwrap();
        let fresh_id = current.turns.last().unwrap().answer_ref.content_id;
        let marker = if change == 0 {
            "cited evidence revised; review needed"
        } else {
            "cited evidence withdrawn or unavailable; review needed"
        };
        assert!(model.prompts.lock().last().unwrap().contains(marker));
        if change != 0 {
            let calls = model.inner.calls.load(Ordering::SeqCst);
            let rejected = compose_summary(
                &ideapot_application::AiSessionModelPorts {
                    commit: store.as_ref(),
                    reader: store.as_ref(),
                    workbench: store.as_ref(),
                    content: store.as_ref(),
                    model: &model,
                    ids: &ids,
                    clock: &FakeClock::new(1),
                },
                &principal(fixture.owner),
                ideapot_application::ComposeSummaryRequest {
                    answer_language: ideapot_application::AnswerLanguage::English,
                    session_id: session,
                    command_id: ids.next_uuid(),
                    turn_ids: vec![fresh_id],
                    material_ids: vec![material_id],
                    model_id: "gpt-6-luna",
                    input_budget: Some(12000),
                },
            )
            .await;
            assert_eq!(
                rejected,
                Err(AiSessionCommandError::Denied),
                "a retained hidden checkbox must not reattach an unavailable source"
            );
            assert_eq!(model.inner.calls.load(Ordering::SeqCst), calls);
        }
        let regenerated = compose_summary(
            &ideapot_application::AiSessionModelPorts {
                commit: store.as_ref(),
                reader: store.as_ref(),
                workbench: store.as_ref(),
                content: store.as_ref(),
                model: &model,
                ids: &ids,
                clock: &FakeClock::new(1),
            },
            &principal(fixture.owner),
            ideapot_application::ComposeSummaryRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: session,
                command_id: ids.next_uuid(),
                turn_ids: vec![fresh_id],
                material_ids: vec![],
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
        )
        .await
        .unwrap();
        assert!(regenerated.answer.unwrap().stale.is_empty());
        assert!(model.prompts.lock().last().unwrap().contains(marker));
        let view = store.session_content(session).await.unwrap().unwrap();
        let snapshot = store
            .workbench_snapshot(fixture.topic)
            .await
            .unwrap()
            .unwrap();
        let impact = ideapot_application::services::ai_impact::AiImpact::evaluate(
            fixture.owner,
            &snapshot,
            &view,
        );
        assert!(impact.is_stale(view.turns[0].answer_ref.content_id));
        assert!(!impact.is_stale(fresh_id));
        assert!(!impact.is_stale(view.summaries.last().unwrap().output.content_id));
        assert!(view.summaries.last().unwrap().materials.is_empty());
        assert_eq!(
            view.state.questions_used, 4,
            "rejected material selection spends no question"
        );
    }
}

/// Records each stage a job enters, in order.
#[derive(Default)]
struct StageLog {
    entered: Mutex<Vec<(JobKindWire, ProgressStageWire)>>,
}
#[async_trait]
impl JobProgress for StageLog {
    async fn entered(&self, job: JobKindWire, stage: ProgressStageWire) {
        self.entered.lock().push((job, stage));
    }
}
impl StageLog {
    /// The stages a question entered.
    fn stages(&self) -> Vec<ProgressStageWire> {
        self.stages_by(JobKindWire::PrivateQuestion)
    }

    /// The stages entered, each of them by `job`.
    fn stages_by(&self, job: JobKindWire) -> Vec<ProgressStageWire> {
        self.entered
            .lock()
            .iter()
            .map(|(entered_by, stage)| {
                assert_eq!(*entered_by, job);
                *stage
            })
            .collect()
    }
}

fn progress_question(
    command_id: u128,
    question: &str,
) -> ideapot_application::AskQuestionRequest<'static> {
    ideapot_application::AskQuestionRequest {
        answer_language: ideapot_application::AnswerLanguage::English,
        session_id: Uuid::from_u128(10),
        command_id: Uuid::from_u128(command_id),
        question: question.into(),
        objection_id: None,
        facilitation_mode: None,
        model_id: "gpt-6-luna",
        input_budget: Some(12000),
    }
}

fn progress_ports<'a>(
    commit: &'a MemoryCommitPort,
    reader: &'a dyn AiSessionReadPort,
    workbench: &'a ReadFixture,
    model: &'a dyn ModelPort,
    ids: &'a FakeId,
    clock: &'a FakeClock,
) -> ideapot_application::AiSessionModelPorts<'a> {
    ideapot_application::AiSessionModelPorts {
        commit,
        reader,
        workbench,
        content: &Content,
        model,
        ids,
        clock,
    }
}

fn answerable(owner: Uuid, topic: Uuid) -> ReadFixture {
    ReadFixture {
        owner,
        topic,
        session: Some(state(owner, topic, 0, 2, false)),
        approval: Some((approval(topic), ideapot_application::LedgerPosition(50))),
    }
}

const ALL_STAGES: [ProgressStageWire; 3] = [
    ProgressStageWire::ContextAssembly,
    ProgressStageWire::ModelWait,
    ProgressStageWire::Recording,
];

#[tokio::test]
async fn the_question_passes_three_stages_in_order() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = answerable(owner, topic);
    let commit = MemoryCommitPort::default();
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let ids = FakeId::new(100, 200);
    let clock = FakeClock::new(1);
    let log = StageLog::default();
    let result = ask_question_with_progress(
        &progress_ports(
            &commit,
            &Live::new(&reader, &commit),
            &reader,
            &model,
            &ids,
            &clock,
        ),
        &principal(owner),
        progress_question(77, "which stages does this pass?"),
        &log,
    )
    .await
    .expect("answered");
    assert_eq!(result.remaining, 1);
    assert_eq!(log.stages(), ALL_STAGES);
    assert_eq!(log.stages(), stages_of(JobKindWire::PrivateQuestion));
    assert_eq!(model.calls.load(Ordering::SeqCst), 1);
    assert_eq!(commit.event_count(), 4);
}

#[tokio::test]
async fn refusals_before_authorization_enter_no_stage() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let cases = [
        (
            "missing session",
            ReadFixture {
                session: None,
                ..answerable(owner, topic)
            },
            owner,
            Some(12000),
            AiSessionCommandError::NotFound,
        ),
        (
            "foreign session",
            answerable(owner, topic),
            Uuid::from_u128(31),
            Some(12000),
            AiSessionCommandError::NotFound,
        ),
        (
            "limit spent",
            ReadFixture {
                session: Some(state(owner, topic, 2, 2, false)),
                ..answerable(owner, topic)
            },
            owner,
            Some(12000),
            AiSessionCommandError::BudgetExhausted,
        ),
        (
            "session exhausted",
            ReadFixture {
                session: Some(state(owner, topic, 0, 2, true)),
                ..answerable(owner, topic)
            },
            owner,
            Some(12000),
            AiSessionCommandError::BudgetExhausted,
        ),
        (
            "no approval",
            ReadFixture {
                approval: None,
                ..answerable(owner, topic)
            },
            owner,
            Some(12000),
            AiSessionCommandError::Denied,
        ),
        (
            "approval for another topic",
            ReadFixture {
                approval: Some((
                    approval(Uuid::from_u128(21)),
                    ideapot_application::LedgerPosition(50),
                )),
                ..answerable(owner, topic)
            },
            owner,
            Some(12000),
            AiSessionCommandError::Denied,
        ),
        (
            "no input budget",
            answerable(owner, topic),
            owner,
            None,
            AiSessionCommandError::Denied,
        ),
    ];
    for (case, reader, asker, input_budget, refusal) in cases {
        let commit = MemoryCommitPort::default();
        let model = Model {
            calls: AtomicUsize::new(0),
            fail: false,
        };
        let log = StageLog::default();
        let result = ask_question_with_progress(
            &progress_ports(
                &commit,
                &Live::new(&reader, &commit),
                &reader,
                &model,
                &FakeId::new(100, 200),
                &FakeClock::new(1),
            ),
            &principal(asker),
            ideapot_application::AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                input_budget,
                ..progress_question(78, "refused question")
            },
            &log,
        )
        .await;
        assert_eq!(result, Err(refusal), "{case}");
        assert!(log.stages().is_empty(), "{case}");
        assert_eq!(model.calls.load(Ordering::SeqCst), 0, "{case}");
        assert_eq!(commit.event_count(), 0, "{case}");
    }
}

#[tokio::test]
async fn a_replayed_command_enters_no_stage() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = answerable(owner, topic);
    let commit = MemoryCommitPort::default();
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let ids = FakeId::new(100, 200);
    let clock = FakeClock::new(1);
    let first_log = StageLog::default();
    let first = ask_question_with_progress(
        &progress_ports(
            &commit,
            &Live::new(&reader, &commit),
            &reader,
            &model,
            &ids,
            &clock,
        ),
        &principal(owner),
        progress_question(79, "asked once"),
        &first_log,
    )
    .await
    .expect("answered");
    assert_eq!(first_log.stages(), ALL_STAGES);
    let replay_log = StageLog::default();
    let replay = ask_question_with_progress(
        &progress_ports(
            &commit,
            &Live::new(&reader, &commit),
            &reader,
            &model,
            &ids,
            &clock,
        ),
        &principal(owner),
        progress_question(79, "asked once"),
        &replay_log,
    )
    .await
    .expect("replayed");
    assert_eq!(replay.session_id, first.session_id);
    assert_eq!(replay.remaining, first.remaining);
    assert_eq!(replay.answer, first.answer);
    assert!(replay_log.stages().is_empty());
    assert_eq!(model.calls.load(Ordering::SeqCst), 1);
    assert_eq!(commit.event_count(), 4);
}

#[tokio::test]
async fn a_model_failure_stops_after_model_wait() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = answerable(owner, topic);
    let commit = MemoryCommitPort::default();
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: true,
    };
    let log = StageLog::default();
    let result = ask_question_with_progress(
        &progress_ports(
            &commit,
            &Live::new(&reader, &commit),
            &reader,
            &model,
            &FakeId::new(100, 200),
            &FakeClock::new(1),
        ),
        &principal(owner),
        progress_question(80, "the model is down"),
        &log,
    )
    .await;
    assert_eq!(result, Err(AiSessionCommandError::CallUnavailable));
    assert_eq!(
        log.stages(),
        [
            ProgressStageWire::ContextAssembly,
            ProgressStageWire::ModelWait
        ]
    );
    assert_eq!(model.calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        commit.event_count(),
        1,
        "the admitted call stays charged; nothing else is recorded"
    );
}

/// Answers after removing the asker from the topic, so the topic changes
/// while the model is answering.
struct RemovingModel {
    commit: Arc<MemoryCommitPort>,
    owner: Uuid,
    topic: Uuid,
}
#[async_trait]
impl ModelPort for RemovingModel {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        let event = DomainEvent::TopicMemberRemoved(TopicMemberRemoved {
            schema_version: 1,
            topic_id: self.topic,
            member_id: self.owner,
        });
        self.commit
            .commit(CommitBatch {
                topic_guard: None,
                expected_versions: vec![ExpectedStreamVersion {
                    stream_id: self.topic,
                    version: 0,
                }],
                events: vec![RecordedDomainEvent {
                    header: EventHeader {
                        schema_version: 1,
                        event_id: Uuid::from_u128(990),
                        causation_id: Uuid::from_u128(0xdead),
                        correlation_id: Uuid::from_u128(0xdead),
                        actor: principal(self.owner).actor,
                        recorded_at: 1,
                        stream_id: self.topic,
                        payload: ideapot_application::canonicalize(&event),
                    },
                    event,
                }],
                content_writes: vec![],
                attachment_writes: vec![],
                reservation_judged_at_micros: None,
                idempotency: IdempotencyRecord {
                    key: IdempotencyKey {
                        principal_id: self.owner,
                        command_type: "TopicMember".into(),
                        scope_marker: self.topic.to_string(),
                        key: Uuid::from_u128(991),
                    },
                    request_digest: [1; 32],
                    result_bytes: vec![],
                },
            })
            .await
            .expect("the topic changes while the model answers");
        Model {
            calls: AtomicUsize::new(0),
            fail: false,
        }
        .answer(request)
        .await
    }
}

/// The asker is removed while the model answers. The read fixture's workbench
/// snapshot is fixed, so this conflict comes from the commit's own check, not
/// from the context re-check after the model call; that re-check is
/// `a_topic_change_during_the_model_call_stops_after_recording`.
#[tokio::test]
async fn a_late_conflict_stops_after_recording() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = answerable(owner, topic);
    let commit = Arc::new(MemoryCommitPort::default());
    let model = RemovingModel {
        commit: Arc::clone(&commit),
        owner,
        topic,
    };
    let log = StageLog::default();
    let result = ask_question_with_progress(
        &progress_ports(
            commit.as_ref(),
            &Live::new(&reader, commit.as_ref()),
            &reader,
            &model,
            &FakeId::new(100, 200),
            &FakeClock::new(1),
        ),
        &principal(owner),
        progress_question(81, "the topic changes meanwhile"),
        &log,
    )
    .await;
    assert_eq!(result, Err(AiSessionCommandError::CallConflict));
    assert_eq!(log.stages(), ALL_STAGES);
    assert_eq!(
        commit.event_count(),
        2,
        "the admission and the removal are recorded"
    );
    assert!(matches!(
        commit.events()[0].event,
        DomainEvent::AiSession(AiSessionEvent::ModelCallAdmitted(_))
    ));
    assert!(matches!(
        commit.events()[1].event,
        DomainEvent::TopicMemberRemoved(_)
    ));
}

/// Stages of one question on the material fixture, optionally with another
/// member's registrant-only material and a claim citing it, both hidden from
/// the asker; also the number of recorded events before the question.
async fn stages_beside_hidden_records(hidden: bool) -> (Vec<ProgressStageWire>, usize) {
    use ideapot_wire::workbench::{
        MaterialCitationWire, WorkbenchActionWire, WorkbenchCommandWire,
    };
    let (store, reader, ids) =
        summary_material_fixture(ideapot_application::MaterialAudience::TopicMembers).await;
    if hidden {
        let material_id = Uuid::from_u128(110);
        append_summary_fixture(
            store.as_ref(),
            &ids,
            DomainEvent::MaterialRegistered(ideapot_application::MaterialRegistered {
                schema_version: 1,
                material_id,
                topic_id: reader.topic,
                title: content_ref(111),
                body: content_ref(112),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                audience: ideapot_application::MaterialAudience::Registrant,
                registered_by: Uuid::from_u128(31),
                attachment: None,
                offline: None,
                connector: None,
            }),
            material_id,
            vec![
                ideapot_application::ContentWrite {
                    reference: content_ref(111),
                    body: "Only-me source title".into(),
                },
                ideapot_application::ContentWrite {
                    reference: content_ref(112),
                    body: "Only-me source body".into(),
                },
            ],
        )
        .await;
        ideapot_application::handle_workbench(
            ideapot_application::WorkbenchCommandPorts {
                commit: store.as_ref(),
                reads: store.clone(),
                access: store.clone(),
                blobs: &ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
                content_store: store.as_ref(),
                extraction: &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(
                ),
                ids: &ids,
                clock: &FakeClock::new(1),
            },
            &principal(Uuid::from_u128(31)),
            WorkbenchCommandWire {
                command_id: ids.next_uuid(),
                topic_id: reader.topic,
                action: WorkbenchActionWire::RecordClaim {
                    body: "A claim on a private source".into(),
                    form: "Claim".into(),
                    state: "Verified fact".into(),
                    evidence: vec![MaterialCitationWire {
                        material_id,
                        version: 1,
                    }],
                    condition: None,
                    scope: None,
                    review_result: Some("Checked the source".into()),
                    interprets: Vec::new(),
                },
            },
        )
        .await
        .expect("private claim");
    }
    let recorded_before = store.event_count();
    let owner = reader.owner;
    ideapot_application::approve_data_processing(
        store.as_ref(),
        &ids,
        &FakeClock::new(1),
        &principal(owner),
        ideapot_application::ApproveDataProcessing {
            provider: "openai".into(),
            model_id: "gpt-6-luna".into(),
            purpose: "demo".into(),
            store_responses: false,
            hosted_tools: vec![],
            approver_id: owner,
            criteria: Default::default(),
            approved_topic_ids: vec![reader.topic],
        },
        ids.next_uuid(),
    )
    .await
    .expect("approval");
    let session = open_ai_session(
        store.as_ref(),
        store.as_ref(),
        &ids,
        &FakeClock::new(1),
        &principal(owner),
        reader.topic,
        Some(10),
    )
    .await
    .expect("session")
    .session_id;
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let log = StageLog::default();
    ask_question_with_progress(
        &ideapot_application::AiSessionModelPorts {
            commit: store.as_ref(),
            reader: store.as_ref(),
            workbench: store.as_ref(),
            content: store.as_ref(),
            model: &model,
            ids: &ids,
            clock: &FakeClock::new(1),
        },
        &principal(owner),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session,
            ..progress_question(82, "same question either way")
        },
        &log,
    )
    .await
    .expect("answered");
    (log.stages(), recorded_before)
}

#[tokio::test]
async fn hidden_materials_do_not_change_the_stages() {
    let (visible_only, visible_records) = stages_beside_hidden_records(false).await;
    let (with_hidden, all_records) = stages_beside_hidden_records(true).await;
    assert!(
        all_records > visible_records,
        "the hidden records really exist"
    );
    assert_eq!(visible_only, ALL_STAGES);
    assert_eq!(with_hidden, visible_only);
}

#[tokio::test]
async fn progress_adds_no_ledger_event() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = answerable(owner, topic);
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let plain_store = MemoryCommitPort::default();
    let plain = ask_question(
        &progress_ports(
            &plain_store,
            &Live::new(&reader, &plain_store),
            &reader,
            &model,
            &FakeId::new(100, 200),
            &FakeClock::new(1),
        ),
        &principal(owner),
        progress_question(83, "the same question"),
    )
    .await
    .expect("answered");
    let traced_store = MemoryCommitPort::default();
    let log = StageLog::default();
    let traced = ask_question_with_progress(
        &progress_ports(
            &traced_store,
            &Live::new(&reader, &traced_store),
            &reader,
            &model,
            &FakeId::new(100, 200),
            &FakeClock::new(1),
        ),
        &principal(owner),
        progress_question(83, "the same question"),
        &log,
    )
    .await
    .expect("answered");
    assert_eq!(log.stages(), ALL_STAGES);
    assert_eq!(traced, plain);
    assert_eq!(traced_store.event_count(), plain_store.event_count());
    assert_eq!(traced_store.events(), plain_store.events());
}

/// Records the processing approval of `owner` covering exactly `topics`.
async fn approve_topics(store: &MemoryCommitPort, ids: &FakeId, owner: Uuid, topics: Vec<Uuid>) {
    ideapot_application::approve_data_processing(
        store,
        ids,
        &FakeClock::new(1),
        &principal(owner),
        ideapot_application::ApproveDataProcessing {
            provider: "openai".into(),
            model_id: "gpt-6-luna".into(),
            purpose: "demo".into(),
            store_responses: false,
            hosted_tools: vec![],
            approver_id: owner,
            criteria: Default::default(),
            approved_topic_ids: topics,
        },
        ids.next_uuid(),
    )
    .await
    .expect("approval");
}

/// The material fixture with processing approved for its topic and the
/// owner's session open: the store, the fixture, its ids and the session.
async fn approved_store_session() -> (Arc<MemoryCommitPort>, ReadFixture, FakeId, Uuid) {
    let (store, reader, ids) =
        summary_material_fixture(ideapot_application::MaterialAudience::TopicMembers).await;
    approve_topics(store.as_ref(), &ids, reader.owner, vec![reader.topic]).await;
    let session = open_ai_session(
        store.as_ref(),
        store.as_ref(),
        &ids,
        &FakeClock::new(1),
        &principal(reader.owner),
        reader.topic,
        Some(10),
    )
    .await
    .expect("session")
    .session_id;
    (store, reader, ids, session)
}

fn store_ports<'a>(
    store: &'a MemoryCommitPort,
    model: &'a dyn ModelPort,
    ids: &'a FakeId,
    clock: &'a FakeClock,
) -> ideapot_application::AiSessionModelPorts<'a> {
    ideapot_application::AiSessionModelPorts {
        commit: store,
        reader: store,
        workbench: store,
        content: store,
        model,
        ids,
        clock,
    }
}

/// Records the stages, and withdraws the topic's processing approval while
/// the model wait is being reported.
struct RevokingProgress {
    log: StageLog,
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    owner: Uuid,
    topic: Uuid,
}
#[async_trait]
impl JobProgress for RevokingProgress {
    async fn entered(&self, job: JobKindWire, stage: ProgressStageWire) {
        self.log.entered(job, stage).await;
        if stage == ProgressStageWire::ModelWait {
            ideapot_application::revoke_data_processing(
                self.store.as_ref(),
                self.store.as_ref(),
                &self.ids,
                &FakeClock::new(1),
                &principal(self.owner),
                ideapot_application::RevokeDataProcessingApproval {
                    topic_id: self.topic,
                    provider: "openai".into(),
                    purpose: "demo".into(),
                    revoked_by: self.owner,
                },
                self.ids.next_uuid(),
            )
            .await
            .expect("approval withdrawn");
        }
    }
}

/// Reporting a stage may await I/O of its own (the server's sink checks
/// access before each frame), so no report sits between the last checks and
/// the model call: an approval withdrawn while the model wait is reported is
/// still caught before anything reaches the model.
#[tokio::test]
async fn the_last_checks_before_the_model_call_follow_the_model_wait_report() {
    let (store, reader, ids, session) = approved_store_session().await;
    let progress = RevokingProgress {
        log: StageLog::default(),
        store: Arc::clone(&store),
        ids: FakeId::new(9_000, 90_000),
        owner: reader.owner,
        topic: reader.topic,
    };
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let before = store.event_count();
    let result = ask_question_with_progress(
        &store_ports(store.as_ref(), &model, &ids, &FakeClock::new(1)),
        &principal(reader.owner),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session,
            ..progress_question(84, "is the approval still in force?")
        },
        &progress,
    )
    .await;
    assert_eq!(result, Err(AiSessionCommandError::Denied));
    assert_eq!(
        progress.log.stages(),
        [
            ProgressStageWire::ContextAssembly,
            ProgressStageWire::ModelWait
        ]
    );
    assert_eq!(
        model.calls.load(Ordering::SeqCst),
        0,
        "nothing reached the model"
    );
    assert_eq!(
        store.event_count(),
        before + 1,
        "only the withdrawal is recorded"
    );
}

/// Records another member's claim in the topic while answering, so the
/// context the answer was built on changes during the model call.
struct ClaimingModel {
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    topic: Uuid,
    inner: Model,
}
#[async_trait]
impl ModelPort for ClaimingModel {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        use ideapot_wire::workbench::{
            MaterialCitationWire, WorkbenchActionWire, WorkbenchCommandWire,
        };
        ideapot_application::handle_workbench(
            ideapot_application::WorkbenchCommandPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                access: self.store.clone(),
                blobs: &ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
                content_store: self.store.as_ref(),
                extraction: &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(
                ),
                ids: &self.ids,
                clock: &FakeClock::new(1),
            },
            &principal(Uuid::from_u128(31)),
            WorkbenchCommandWire {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                action: WorkbenchActionWire::RecordClaim {
                    body: "A claim recorded while the model answers".into(),
                    form: "Claim".into(),
                    state: "Verified fact".into(),
                    evidence: vec![MaterialCitationWire {
                        material_id: Uuid::from_u128(90),
                        version: 1,
                    }],
                    condition: None,
                    scope: None,
                    review_result: Some("Checked the source".into()),
                    interprets: Vec::new(),
                },
            },
        )
        .await
        .expect("a claim while the model answers");
        self.inner.answer(request).await
    }
}

/// The matrix row "the topic changes after the model": the context re-check
/// after the model call refuses as a conflict once recording was entered,
/// and nothing of the question is recorded or charged.
#[tokio::test]
async fn a_topic_change_during_the_model_call_stops_after_recording() {
    let (store, reader, ids, session) = approved_store_session().await;
    let model = ClaimingModel {
        store: Arc::clone(&store),
        ids: FakeId::new(9_000, 90_000),
        topic: reader.topic,
        inner: Model {
            calls: AtomicUsize::new(0),
            fail: false,
        },
    };
    let log = StageLog::default();
    let before = store.event_count();
    let result = ask_question_with_progress(
        &store_ports(store.as_ref(), &model, &ids, &FakeClock::new(1)),
        &principal(reader.owner),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session,
            ..progress_question(85, "does the context hold still?")
        },
        &log,
    )
    .await;
    assert_eq!(result, Err(AiSessionCommandError::CallConflict));
    assert_eq!(log.stages(), ALL_STAGES);
    assert_eq!(model.inner.calls.load(Ordering::SeqCst), 1);
    let recorded = store.events();
    assert!(
        recorded[before..]
            .iter()
            .any(|record| matches!(record.event, DomainEvent::ClaimRecorded(_))),
        "the claim was recorded meanwhile"
    );
    let ai: Vec<_> = recorded[before..]
        .iter()
        .filter_map(|record| match &record.event {
            DomainEvent::AiSession(event) => Some(event),
            _ => None,
        })
        .collect();
    assert!(
        matches!(ai.as_slice(), [AiSessionEvent::ModelCallAdmitted(_)]),
        "the question is charged but its answer is not recorded"
    );
}

// ── The share summary's stages (14.2) ───────────────────────────────────────

/// The owner's session with one answered turn a summary can select (its
/// answer is `content_ref(61)`).
fn summarisable(owner: Uuid, topic: Uuid) -> ReadFixture {
    let mut session = state(owner, topic, 0, 2, false);
    session.turns.push(SessionTurn {
        question: "Selected question".into(),
        answer: "Selected answer".into(),
        question_ref: content_ref(60),
        answer_ref: content_ref(61),
        event_id: Uuid::from_u128(60),
        provenance: None,
    });
    ReadFixture {
        session: Some(session),
        ..answerable(owner, topic)
    }
}

fn progress_summary(command_id: u128) -> ideapot_application::ComposeSummaryRequest<'static> {
    ideapot_application::ComposeSummaryRequest {
        answer_language: ideapot_application::AnswerLanguage::English,
        session_id: Uuid::from_u128(10),
        command_id: Uuid::from_u128(command_id),
        turn_ids: vec![Uuid::from_u128(61)],
        material_ids: vec![],
        model_id: "gpt-6-luna",
        input_budget: Some(12000),
    }
}

/// Records `action` as the material registrant of the summary fixture.
async fn as_registrant(
    store: &Arc<MemoryCommitPort>,
    ids: &FakeId,
    topic: Uuid,
    action: ideapot_wire::workbench::WorkbenchActionWire,
) {
    ideapot_application::handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            access: store.clone(),
            blobs: &ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
            content_store: store.as_ref(),
            extraction: &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
            ids,
            clock: &FakeClock::new(1),
        },
        &principal(Uuid::from_u128(31)),
        ideapot_wire::workbench::WorkbenchCommandWire {
            command_id: ids.next_uuid(),
            topic_id: topic,
            action,
        },
    )
    .await
    .expect("registrant's record");
}

#[tokio::test]
async fn summary_passes_three_stages_in_order() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = summarisable(owner, topic);
    let commit = MemoryCommitPort::default();
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let log = StageLog::default();
    let result = compose_summary_with_progress(
        &progress_ports(
            &commit,
            &Live::new(&reader, &commit),
            &reader,
            &model,
            &FakeId::new(100, 200),
            &FakeClock::new(1),
        ),
        &principal(owner),
        progress_summary(90),
        &log,
    )
    .await
    .expect("summarised");
    assert_eq!(result.remaining, 1);
    assert_eq!(log.stages_by(JobKindWire::ShareSummary), ALL_STAGES);
    assert_eq!(
        log.stages_by(JobKindWire::ShareSummary),
        stages_of(JobKindWire::ShareSummary)
    );
    assert_eq!(model.calls.load(Ordering::SeqCst), 1);
    assert!(commit.event_count() > 0);
}

/// Runs a summary of `request` that must be refused with `refusal` before
/// any stage, model call or record.
async fn summary_refused_without_a_stage(
    case: &str,
    ports: &ideapot_application::AiSessionModelPorts<'_>,
    asker: Uuid,
    request: ideapot_application::ComposeSummaryRequest<'_>,
    refusal: AiSessionCommandError,
) {
    let log = StageLog::default();
    let result = compose_summary_with_progress(ports, &principal(asker), request, &log).await;
    assert_eq!(result, Err(refusal), "{case}");
    assert!(log.entered.lock().is_empty(), "{case}");
}

#[tokio::test]
async fn summary_refusals_before_authorization_enter_no_stage() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let fixture_cases = [
        (
            "missing session",
            ReadFixture {
                session: None,
                ..summarisable(owner, topic)
            },
            owner,
            progress_summary(91),
            AiSessionCommandError::NotFound,
        ),
        (
            "foreign session",
            summarisable(owner, topic),
            Uuid::from_u128(31),
            progress_summary(91),
            AiSessionCommandError::NotFound,
        ),
        (
            "nothing selected",
            summarisable(owner, topic),
            owner,
            ideapot_application::ComposeSummaryRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                turn_ids: Vec::new(),
                ..progress_summary(91)
            },
            AiSessionCommandError::Denied,
        ),
        (
            "no input budget",
            summarisable(owner, topic),
            owner,
            ideapot_application::ComposeSummaryRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                input_budget: None,
                ..progress_summary(91)
            },
            AiSessionCommandError::Denied,
        ),
        (
            "limit spent",
            ReadFixture {
                session: Some(state(owner, topic, 2, 2, false)),
                ..summarisable(owner, topic)
            },
            owner,
            progress_summary(91),
            AiSessionCommandError::BudgetExhausted,
        ),
        (
            "session exhausted",
            ReadFixture {
                session: Some(state(owner, topic, 0, 2, true)),
                ..summarisable(owner, topic)
            },
            owner,
            progress_summary(91),
            AiSessionCommandError::BudgetExhausted,
        ),
        (
            "no approval",
            ReadFixture {
                approval: None,
                ..summarisable(owner, topic)
            },
            owner,
            progress_summary(91),
            AiSessionCommandError::Denied,
        ),
        (
            "approval for another topic",
            ReadFixture {
                approval: Some((
                    approval(Uuid::from_u128(21)),
                    ideapot_application::LedgerPosition(50),
                )),
                ..summarisable(owner, topic)
            },
            owner,
            progress_summary(91),
            AiSessionCommandError::Denied,
        ),
        (
            "unknown material",
            summarisable(owner, topic),
            owner,
            ideapot_application::ComposeSummaryRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                material_ids: vec![Uuid::from_u128(90)],
                ..progress_summary(91)
            },
            AiSessionCommandError::NotFound,
        ),
    ];
    for (case, reader, asker, request, refusal) in fixture_cases {
        let commit = MemoryCommitPort::default();
        let model = Model {
            calls: AtomicUsize::new(0),
            fail: false,
        };
        summary_refused_without_a_stage(
            case,
            &progress_ports(
                &commit,
                &Live::new(&reader, &commit),
                &reader,
                &model,
                &FakeId::new(100, 200),
                &FakeClock::new(1),
            ),
            asker,
            request,
            refusal,
        )
        .await;
        assert_eq!(model.calls.load(Ordering::SeqCst), 0, "{case}");
        assert_eq!(commit.event_count(), 0, "{case}");
    }

    // A material the requester may not see, and one excluded from the model.
    for (case, audience, withdrawn, refusal) in [
        (
            "another member's private material",
            ideapot_application::MaterialAudience::Registrant,
            false,
            AiSessionCommandError::NotFound,
        ),
        (
            "withdrawn material",
            ideapot_application::MaterialAudience::TopicMembers,
            true,
            AiSessionCommandError::Denied,
        ),
    ] {
        let (store, reader, ids) = summary_material_fixture(audience).await;
        if withdrawn {
            as_registrant(
                &store,
                &ids,
                reader.topic,
                ideapot_wire::workbench::WorkbenchActionWire::WithdrawMaterial {
                    material_id: Uuid::from_u128(90),
                    reason: "The original is withdrawn".into(),
                },
            )
            .await;
        }
        let baseline = store.events();
        let model = Model {
            calls: AtomicUsize::new(0),
            fail: false,
        };
        summary_refused_without_a_stage(
            case,
            &ideapot_application::AiSessionModelPorts {
                commit: store.as_ref(),
                reader: &Live::new(&reader, store.as_ref()),
                workbench: store.as_ref(),
                content: store.as_ref(),
                model: &model,
                ids: &ids,
                clock: &FakeClock::new(1),
            },
            reader.owner,
            ideapot_application::ComposeSummaryRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                material_ids: vec![Uuid::from_u128(90)],
                ..progress_summary(92)
            },
            refusal,
        )
        .await;
        assert_eq!(model.calls.load(Ordering::SeqCst), 0, "{case}");
        assert_eq!(store.events(), baseline, "{case}");
    }

    // A Q&A whose cited evidence changed after it was answered.
    let (store, reader, ids, session) = approved_store_session().await;
    as_registrant(
        &store,
        &ids,
        reader.topic,
        ideapot_wire::workbench::WorkbenchActionWire::RecordClaim {
            body: "The source supports this judgment".into(),
            form: "Claim".into(),
            state: "Uncertainty".into(),
            evidence: vec![ideapot_wire::workbench::MaterialCitationWire {
                material_id: Uuid::from_u128(90),
                version: 1,
            }],
            condition: None,
            scope: None,
            review_result: None,
            interprets: Vec::new(),
        },
    )
    .await;
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    ask_question(
        &store_ports(store.as_ref(), &model, &ids, &FakeClock::new(1)),
        &principal(reader.owner),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session,
            ..progress_question(93, "Selected question on the source")
        },
    )
    .await
    .expect("answered");
    let turn = store
        .session_content(session)
        .await
        .expect("session read")
        .expect("session")
        .turns[0]
        .answer_ref
        .content_id;
    as_registrant(
        &store,
        &ids,
        reader.topic,
        ideapot_wire::workbench::WorkbenchActionWire::ReviseMaterial {
            material_id: Uuid::from_u128(90),
            version: 1,
            filename: "selected.md".into(),
            body: "Revised source".into(),
            reason: "Updated evidence".into(),
            attachment: None,
            interpretation: None,
            position: None,
        },
    )
    .await;
    let baseline = store.events();
    summary_refused_without_a_stage(
        "stale Q&A",
        &store_ports(store.as_ref(), &model, &ids, &FakeClock::new(1)),
        reader.owner,
        ideapot_application::ComposeSummaryRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session,
            turn_ids: vec![turn],
            ..progress_summary(94)
        },
        AiSessionCommandError::Invalid(MessageCodeWire::EvidenceChanged),
    )
    .await;
    assert_eq!(model.calls.load(Ordering::SeqCst), 1, "only the question");
    assert_eq!(store.events(), baseline);
}

#[tokio::test]
async fn summary_replayed_command_enters_no_stage() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = summarisable(owner, topic);
    let commit = MemoryCommitPort::default();
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let ids = FakeId::new(100, 200);
    let clock = FakeClock::new(1);
    let first_log = StageLog::default();
    let first = compose_summary_with_progress(
        &progress_ports(
            &commit,
            &Live::new(&reader, &commit),
            &reader,
            &model,
            &ids,
            &clock,
        ),
        &principal(owner),
        progress_summary(95),
        &first_log,
    )
    .await
    .expect("summarised");
    assert_eq!(first_log.stages_by(JobKindWire::ShareSummary), ALL_STAGES);
    let events = commit.event_count();
    let replay_log = StageLog::default();
    let replay = compose_summary_with_progress(
        &progress_ports(
            &commit,
            &Live::new(&reader, &commit),
            &reader,
            &model,
            &ids,
            &clock,
        ),
        &principal(owner),
        progress_summary(95),
        &replay_log,
    )
    .await
    .expect("replayed");
    assert_eq!(replay, first);
    assert!(replay_log.entered.lock().is_empty());
    assert_eq!(model.calls.load(Ordering::SeqCst), 1);
    assert_eq!(commit.event_count(), events);
}

#[tokio::test]
async fn summary_model_failure_stops_after_model_wait() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = summarisable(owner, topic);
    let commit = MemoryCommitPort::default();
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: true,
    };
    let log = StageLog::default();
    let result = compose_summary_with_progress(
        &progress_ports(
            &commit,
            &Live::new(&reader, &commit),
            &reader,
            &model,
            &FakeId::new(100, 200),
            &FakeClock::new(1),
        ),
        &principal(owner),
        progress_summary(96),
        &log,
    )
    .await;
    assert_eq!(result, Err(AiSessionCommandError::CallUnavailable));
    assert_eq!(
        log.stages_by(JobKindWire::ShareSummary),
        [
            ProgressStageWire::ContextAssembly,
            ProgressStageWire::ModelWait
        ]
    );
    assert_eq!(model.calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        commit.event_count(),
        1,
        "the admitted call stays charged; nothing else is recorded"
    );
}

/// An approval withdrawn while the summary's model wait is reported is
/// still caught before anything reaches the model.
#[tokio::test]
async fn summary_last_checks_before_the_model_call_follow_the_model_wait_report() {
    let (store, reader, ids, session) = approved_store_session().await;
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    ask_question(
        &store_ports(store.as_ref(), &model, &ids, &FakeClock::new(1)),
        &principal(reader.owner),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session,
            ..progress_question(97, "Selected question for the summary")
        },
    )
    .await
    .expect("answered");
    let turn = store
        .session_content(session)
        .await
        .expect("session read")
        .expect("session")
        .turns[0]
        .answer_ref
        .content_id;
    let progress = RevokingProgress {
        log: StageLog::default(),
        store: Arc::clone(&store),
        ids: FakeId::new(9_000, 90_000),
        owner: reader.owner,
        topic: reader.topic,
    };
    let before = store.event_count();
    let result = compose_summary_with_progress(
        &store_ports(store.as_ref(), &model, &ids, &FakeClock::new(1)),
        &principal(reader.owner),
        ideapot_application::ComposeSummaryRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session,
            turn_ids: vec![turn],
            ..progress_summary(98)
        },
        &progress,
    )
    .await;
    assert_eq!(result, Err(AiSessionCommandError::Denied));
    assert_eq!(
        progress.log.stages_by(JobKindWire::ShareSummary),
        [
            ProgressStageWire::ContextAssembly,
            ProgressStageWire::ModelWait
        ]
    );
    assert_eq!(
        model.calls.load(Ordering::SeqCst),
        1,
        "only the question reached the model"
    );
    assert_eq!(
        store.event_count(),
        before + 1,
        "only the withdrawal is recorded"
    );
}

#[tokio::test]
async fn summary_progress_adds_no_ledger_event() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = summarisable(owner, topic);
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let plain_store = MemoryCommitPort::default();
    let plain = ideapot_application::compose_summary(
        &progress_ports(
            &plain_store,
            &Live::new(&reader, &plain_store),
            &reader,
            &model,
            &FakeId::new(100, 200),
            &FakeClock::new(1),
        ),
        &principal(owner),
        progress_summary(99),
    )
    .await
    .expect("summarised");
    let traced_store = MemoryCommitPort::default();
    let log = StageLog::default();
    let traced = compose_summary_with_progress(
        &progress_ports(
            &traced_store,
            &Live::new(&reader, &traced_store),
            &reader,
            &model,
            &FakeId::new(100, 200),
            &FakeClock::new(1),
        ),
        &principal(owner),
        progress_summary(99),
        &log,
    )
    .await
    .expect("summarised");
    assert_eq!(log.stages_by(JobKindWire::ShareSummary), ALL_STAGES);
    assert_eq!(traced, plain);
    assert_eq!(traced_store.event_count(), plain_store.event_count());
    assert_eq!(traced_store.events(), plain_store.events());
}

/// Answers only while the last stage its job reported is the model wait.
struct WatchedModel {
    log: Arc<StageLog>,
    inner: Model,
}
#[async_trait]
impl ModelPort for WatchedModel {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        let job = match request.purpose.as_str() {
            "private-question" => JobKindWire::PrivateQuestion,
            "share-summary" => JobKindWire::ShareSummary,
            other => panic!("unexpected model call {other}"),
        };
        assert_eq!(
            self.log.entered.lock().last().copied(),
            Some((job, ProgressStageWire::ModelWait)),
            "{job:?} calls the model only under its model wait"
        );
        self.inner.answer(request).await
    }
}

/// The question and the summary call the model only while their model wait
/// is the stage last reported (the breadth and depth check and the wording
/// suggestion have the same test in their own suites).
#[tokio::test]
async fn every_model_call_runs_under_model_wait() {
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    // Each job on a fixture and a ledger of its own: the session never moves.
    let question_reader = answerable(owner, topic);
    let summary_reader = summarisable(owner, topic);
    let question_store = MemoryCommitPort::default();
    let summary_store = MemoryCommitPort::default();
    let log = Arc::new(StageLog::default());
    let model = WatchedModel {
        log: Arc::clone(&log),
        inner: Model {
            calls: AtomicUsize::new(0),
            fail: false,
        },
    };
    let ids = FakeId::new(100, 200);
    let clock = FakeClock::new(1);
    ask_question_with_progress(
        &progress_ports(
            &question_store,
            &Live::new(&question_reader, &question_store),
            &question_reader,
            &model,
            &ids,
            &clock,
        ),
        &principal(owner),
        progress_question(100, "asked under the model wait"),
        log.as_ref(),
    )
    .await
    .expect("answered");
    compose_summary_with_progress(
        &progress_ports(
            &summary_store,
            &Live::new(&summary_reader, &summary_store),
            &summary_reader,
            &model,
            &ids,
            &clock,
        ),
        &principal(owner),
        progress_summary(101),
        log.as_ref(),
    )
    .await
    .expect("summarised");
    assert_eq!(model.inner.calls.load(Ordering::SeqCst), 2);
    assert_eq!(
        *log.entered.lock(),
        [JobKindWire::PrivateQuestion, JobKindWire::ShareSummary]
            .into_iter()
            .flat_map(|job| ALL_STAGES.map(|stage| (job, stage)))
            .collect::<Vec<_>>()
    );
}

/// Records the stages, and the topic owner removes `member` from the topic
/// while the model wait is being reported.
struct RemovingProgress {
    log: StageLog,
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    topic: Uuid,
    owner: Uuid,
    member: Uuid,
}
#[async_trait]
impl JobProgress for RemovingProgress {
    async fn entered(&self, job: JobKindWire, stage: ProgressStageWire) {
        self.log.entered(job, stage).await;
        if stage == ProgressStageWire::ModelWait {
            handle_membership(
                self.store.as_ref(),
                self.store.clone(),
                &self.ids,
                &FakeClock::new(1),
                &principal(self.owner),
                MembershipRequest {
                    command_id: self.ids.next_uuid(),
                    topic_id: self.topic,
                    member_id: self.member,
                    action: MembershipAction::Remove,
                },
            )
            .await
            .expect("removal");
        }
    }
}

/// A member's session on the material fixture, approved for its topic, with
/// one answered question: the store, the fixture, its ids, the session and
/// the answered turn.
async fn member_summary_session(
    member: Uuid,
) -> (Arc<MemoryCommitPort>, ReadFixture, FakeId, Uuid, Uuid) {
    let (store, reader, ids) =
        summary_material_fixture(ideapot_application::MaterialAudience::TopicMembers).await;
    approve_topics(store.as_ref(), &ids, reader.owner, vec![reader.topic]).await;
    let session = open_ai_session(
        store.as_ref(),
        store.as_ref(),
        &ids,
        &FakeClock::new(1),
        &principal(member),
        reader.topic,
        Some(10),
    )
    .await
    .expect("session")
    .session_id;
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    ask_question(
        &store_ports(store.as_ref(), &model, &ids, &FakeClock::new(1)),
        &principal(member),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session,
            ..progress_question(102, "Selected question by the member")
        },
    )
    .await
    .expect("answered");
    let turn = store
        .session_content(session)
        .await
        .expect("session read")
        .expect("session")
        .turns[0]
        .answer_ref
        .content_id;
    (store, reader, ids, session, turn)
}

/// The matrix row "access lost mid-run": a requester removed from the topic
/// while the summary's model wait is reported is refused before anything
/// reaches the model, and nothing is recorded or charged; the same summary
/// by a member who stays calls the model exactly once.
#[tokio::test]
async fn summary_access_lost_at_the_model_wait_stops_before_the_model_call() {
    let member = Uuid::from_u128(31);
    for removed in [true, false] {
        let (store, reader, ids, session, turn) = member_summary_session(member).await;
        let model = Model {
            calls: AtomicUsize::new(0),
            fail: false,
        };
        let progress = RemovingProgress {
            log: StageLog::default(),
            store: Arc::clone(&store),
            ids: FakeId::new(9_000, 90_000),
            topic: reader.topic,
            owner: reader.owner,
            member,
        };
        let log = StageLog::default();
        let before = store.event_count();
        let sink: &dyn JobProgress = if removed { &progress } else { &log };
        let result = compose_summary_with_progress(
            &store_ports(store.as_ref(), &model, &ids, &FakeClock::new(1)),
            &principal(member),
            ideapot_application::ComposeSummaryRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: session,
                turn_ids: vec![turn],
                ..progress_summary(103)
            },
            sink,
        )
        .await;
        if removed {
            assert_eq!(result, Err(AiSessionCommandError::Conflict));
            assert_eq!(
                progress.log.stages_by(JobKindWire::ShareSummary),
                [
                    ProgressStageWire::ContextAssembly,
                    ProgressStageWire::ModelWait
                ]
            );
            assert_eq!(
                model.calls.load(Ordering::SeqCst),
                0,
                "nothing reached the model"
            );
            assert_eq!(
                store.event_count(),
                before + 1,
                "only the removal is recorded"
            );
        } else {
            result.expect("summarised");
            assert_eq!(log.stages_by(JobKindWire::ShareSummary), ALL_STAGES);
            assert_eq!(model.calls.load(Ordering::SeqCst), 1);
        }
    }
}

/// The store's workbench snapshots, with `member` left out of the topic's
/// members from the `hide_from`-th read on while the access version stays:
/// only the session access decision itself can see the change.
struct HidingMember {
    store: Arc<MemoryCommitPort>,
    member: Uuid,
    hide_from: usize,
    reads: AtomicUsize,
}
#[async_trait]
impl ideapot_application::WorkbenchReadPort for HidingMember {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<ideapot_application::WorkbenchSnapshot>, PortError> {
        let read = self.reads.fetch_add(1, Ordering::SeqCst) + 1;
        let mut snapshot = ideapot_application::WorkbenchReadPort::workbench_snapshot(
            self.store.as_ref(),
            topic_id,
        )
        .await?;
        if read >= self.hide_from {
            if let Some(snapshot) = snapshot.as_mut() {
                snapshot.access.facts.members.remove(&self.member);
            }
        }
        Ok(snapshot)
    }
}

/// The summary decides the requester's access to the session on the
/// snapshot it re-reads right before the model call, not only on the
/// snapshot's version: a requester the re-read no longer admits is refused
/// before anything reaches the model, as for a question.
#[tokio::test]
async fn summary_decides_session_access_again_right_before_the_model_call() {
    let member = Uuid::from_u128(31);
    let (store, _reader, ids, session, turn) = member_summary_session(member).await;
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    // Read 1 is the summary's first snapshot, read 2 the re-read before the
    // model call.
    let workbench = HidingMember {
        store: Arc::clone(&store),
        member,
        hide_from: 2,
        reads: AtomicUsize::new(0),
    };
    let log = StageLog::default();
    let before = store.event_count();
    let result = compose_summary_with_progress(
        &ideapot_application::AiSessionModelPorts {
            workbench: &workbench,
            ..store_ports(store.as_ref(), &model, &ids, &FakeClock::new(1))
        },
        &principal(member),
        ideapot_application::ComposeSummaryRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session,
            turn_ids: vec![turn],
            ..progress_summary(104)
        },
        &log,
    )
    .await;
    assert_eq!(result, Err(AiSessionCommandError::Conflict));
    assert_eq!(workbench.reads.load(Ordering::SeqCst), 2);
    assert_eq!(
        log.stages_by(JobKindWire::ShareSummary),
        [
            ProgressStageWire::ContextAssembly,
            ProgressStageWire::ModelWait
        ]
    );
    assert_eq!(
        model.calls.load(Ordering::SeqCst),
        0,
        "nothing reached the model"
    );
    assert_eq!(store.event_count(), before, "nothing recorded or charged");
}

/// Commits through `store` and, when armed, completes a withdrawal of the
/// topic's approval right after the model-call admission commit returned:
/// the window between the admission and the provider dispatch.
struct WithdrawAfterAdmission {
    store: Arc<MemoryCommitPort>,
    armed: AtomicBool,
    owner: Uuid,
    topic: Uuid,
}
#[async_trait]
impl CommitPort for WithdrawAfterAdmission {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn ideapot_application::CommandExecutionGuard>, PortError> {
        self.store.acquire_command_guard(key).await
    }
    async fn verify_snapshot(
        &self,
        topic_guard: Option<&ideapot_application::TopicSnapshotGuard>,
        expected_versions: &[ideapot_application::ExpectedStreamVersion],
    ) -> Result<
        Box<dyn ideapot_application::CommandExecutionGuard>,
        ideapot_application::ports::PortError,
    > {
        self.store
            .verify_snapshot(topic_guard, expected_versions)
            .await
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        digest: [u8; 32],
    ) -> Result<Option<ideapot_application::CommitReceipt>, PortError> {
        self.store.lookup_idempotent(key, digest).await
    }
    async fn commit(
        &self,
        batch: CommitBatch,
    ) -> Result<ideapot_application::CommitReceipt, PortError> {
        let admission = batch.events.iter().any(|recorded| {
            matches!(
                recorded.event,
                DomainEvent::AiSession(AiSessionEvent::ModelCallAdmitted(_))
            )
        });
        let receipt = self.store.commit(batch).await?;
        if admission && self.armed.swap(false, Ordering::SeqCst) {
            let ids = FakeId::new(9_000, 90_000);
            ideapot_application::revoke_data_processing(
                self.store.as_ref(),
                self.store.as_ref(),
                &ids,
                &FakeClock::new(1),
                &principal(self.owner),
                ideapot_application::RevokeDataProcessingApproval {
                    topic_id: self.topic,
                    provider: "openai".into(),
                    purpose: "demo".into(),
                    revoked_by: self.owner,
                },
                ids.next_uuid(),
            )
            .await
            .expect("approval withdrawn");
        }
        Ok(receipt)
    }
}

async fn ask_with_withdrawal_after_admission(
    withdraw: bool,
    command: u128,
) -> (
    Result<ideapot_application::AiSessionResult, AiSessionCommandError>,
    usize,
    Arc<MemoryCommitPort>,
) {
    let (store, reader, ids, session) = approved_store_session().await;
    let commit = WithdrawAfterAdmission {
        store: Arc::clone(&store),
        armed: AtomicBool::new(withdraw),
        owner: reader.owner,
        topic: reader.topic,
    };
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let clock = FakeClock::new(1);
    let result = ask_question(
        &ideapot_application::AiSessionModelPorts {
            commit: &commit,
            reader: store.as_ref(),
            workbench: store.as_ref(),
            content: store.as_ref(),
            model: &model,
            ids: &ids,
            clock: &clock,
        },
        &principal(reader.owner),
        ideapot_application::AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session,
            ..progress_question(command, "is the approval still in force at dispatch?")
        },
    )
    .await;
    let calls = model.calls.load(Ordering::SeqCst);
    (result, calls, store)
}

fn admitted_debits(store: &MemoryCommitPort) -> usize {
    store
        .events()
        .iter()
        .filter(|recorded| {
            matches!(
                recorded.event,
                DomainEvent::AiSession(AiSessionEvent::ModelCallAdmitted(_))
            )
        })
        .count()
}

/// A withdrawal that completes after the admission commit and before the
/// dispatch leaves the provider uncalled; the admission stays charged like any
/// other failed call.
#[tokio::test]
async fn withdrawal_between_admission_and_dispatch_calls_no_provider_and_stays_charged() {
    let (result, calls, store) = ask_with_withdrawal_after_admission(true, 85).await;
    assert_eq!(result, Err(AiSessionCommandError::CallDenied));
    assert_eq!(calls, 0, "the provider was never entered");
    assert_eq!(admitted_debits(&store), 1, "the debit is kept");
    assert!(
        !store.events().iter().any(|recorded| matches!(
            recorded.event,
            DomainEvent::AiSession(AiSessionEvent::QuestionAnswered { .. })
        )),
        "no answer was recorded"
    );
}

#[tokio::test]
async fn without_a_withdrawal_the_admitted_call_reaches_the_provider_once() {
    let (result, calls, store) = ask_with_withdrawal_after_admission(false, 85).await;
    result.expect("answered");
    assert_eq!(calls, 1);
    assert_eq!(admitted_debits(&store), 1);
}

/// The dispatch gate is not held while the provider answers: a withdrawal
/// completes during a slow provider response.
#[tokio::test]
async fn withdrawal_completes_while_a_dispatched_provider_call_is_pending() {
    let (store, reader, ids, session) = approved_store_session().await;
    let (entered, mut entered_rx) = tokio::sync::mpsc::unbounded_channel();
    let (release, release_rx) = tokio::sync::oneshot::channel();
    let model = BlockingFirstModel {
        calls: AtomicUsize::new(0),
        entered,
        release_first: tokio::sync::Mutex::new(Some(release_rx)),
    };
    let clock = FakeClock::new(1);
    let withdraw = async {
        entered_rx.recv().await.expect("the provider was entered");
        let revoke_ids = FakeId::new(9_000, 90_000);
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            ideapot_application::revoke_data_processing(
                store.as_ref(),
                store.as_ref(),
                &revoke_ids,
                &FakeClock::new(1),
                &principal(reader.owner),
                ideapot_application::RevokeDataProcessingApproval {
                    topic_id: reader.topic,
                    provider: "openai".into(),
                    purpose: "demo".into(),
                    revoked_by: reader.owner,
                },
                revoke_ids.next_uuid(),
            ),
        )
        .await
        .expect("the withdrawal is not blocked by the pending provider call")
        .expect("approval withdrawn");
        release.send(()).expect("the call still waits");
    };
    let ports = store_ports(store.as_ref(), &model, &ids, &clock);
    let owner = principal(reader.owner);
    let (_, _) = tokio::join!(
        ask_question(
            &ports,
            &owner,
            ideapot_application::AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: session,
                ..progress_question(86, "slow provider")
            },
        ),
        withdraw
    );
    assert_eq!(model.calls.load(Ordering::SeqCst), 1);
}

/// Reads through `store`, but the first approval read after the admission
/// commit captures the approval in force, announces it and returns only when
/// released: a dispatch caught between reading the approval and entering the
/// provider.
struct HoldingApprovalReader {
    store: Arc<MemoryCommitPort>,
    armed: AtomicBool,
    captured: tokio::sync::mpsc::UnboundedSender<()>,
    release: tokio::sync::Mutex<Option<tokio::sync::oneshot::Receiver<()>>>,
}
#[async_trait]
impl AiSessionReadPort for HoldingApprovalReader {
    async fn session_content(&self, session_id: Uuid) -> Result<Option<AiSessionView>, PortError> {
        self.store.session_content(session_id).await
    }
    async fn session_facts_for_topic(
        &self,
        topic_id: Uuid,
    ) -> Result<Vec<(Uuid, Uuid)>, PortError> {
        self.store.session_facts_for_topic(topic_id).await
    }
    async fn session_facts(
        &self,
        session_id: Uuid,
    ) -> Result<Option<(AiSessionState, u64)>, PortError> {
        self.store.session_facts(session_id).await
    }
    async fn topic_content(&self, topic_id: Uuid) -> Result<Option<TopicAiContext>, PortError> {
        self.store.topic_content(topic_id).await
    }
    async fn current_data_processing(
        &self,
        topic_id: Uuid,
        provider: &str,
        purpose: &str,
    ) -> Result<
        Option<(
            DataProcessingApprovalSet,
            ideapot_application::LedgerPosition,
        )>,
        PortError,
    > {
        let admitted = admitted_debits(&self.store) > 0;
        let current = self
            .store
            .current_data_processing(topic_id, provider, purpose)
            .await;
        if admitted && self.armed.swap(false, Ordering::SeqCst) {
            self.captured.send(()).expect("the test waits for the read");
            let release = { self.release.lock().await.take() };
            if let Some(release) = release {
                let _ = release.await;
            }
        }
        current
    }
    async fn expert_request_recipient(
        &self,
        session_id: Uuid,
        request_id: Uuid,
    ) -> Result<Option<Uuid>, PortError> {
        self.store
            .expert_request_recipient(session_id, request_id)
            .await
    }
    async fn expert_exchanges_for(
        &self,
        topic_id: Uuid,
        recipient: Uuid,
    ) -> Result<ideapot_application::ParticipantExpertExchanges, PortError> {
        self.store.expert_exchanges_for(topic_id, recipient).await
    }
}
#[async_trait]
impl ideapot_application::AccessReadPort for HoldingApprovalReader {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<ideapot_application::TopicAccessSnapshot>, PortError> {
        ideapot_application::AccessReadPort::topic_access_snapshot(self.store.as_ref(), topic_id)
            .await
    }
    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<ideapot_application::TopicAccessSnapshot>, PortError> {
        ideapot_application::AccessReadPort::topic_access_snapshots(self.store.as_ref(), principal)
            .await
    }
}

/// A withdrawal that starts while the dispatch holds the approval it read but
/// has not entered the provider cannot complete until the dispatch crosses
/// that boundary: the dispatch is linearized before the withdrawal, and the
/// provider is entered exactly once. Without the dispatch gate the withdrawal
/// completes at once.
#[tokio::test]
async fn withdrawal_cannot_complete_between_the_approval_read_and_provider_entry() {
    let (store, reader, ids, session) = approved_store_session().await;
    let (captured, mut captured_rx) = tokio::sync::mpsc::unbounded_channel();
    let (release, release_rx) = tokio::sync::oneshot::channel();
    let holding = HoldingApprovalReader {
        store: Arc::clone(&store),
        armed: AtomicBool::new(true),
        captured,
        release: tokio::sync::Mutex::new(Some(release_rx)),
    };
    let model = Model {
        calls: AtomicUsize::new(0),
        fail: false,
    };
    let clock = FakeClock::new(1);
    let withdraw = async {
        captured_rx
            .recv()
            .await
            .expect("the dispatch read the approval");
        let revoke_ids = FakeId::new(9_000, 90_000);
        let revoke_clock = FakeClock::new(1);
        let revoker = principal(reader.owner);
        let withdrawal = ideapot_application::revoke_data_processing(
            store.as_ref(),
            store.as_ref(),
            &revoke_ids,
            &revoke_clock,
            &revoker,
            ideapot_application::RevokeDataProcessingApproval {
                topic_id: reader.topic,
                provider: "openai".into(),
                purpose: "demo".into(),
                revoked_by: reader.owner,
            },
            revoke_ids.next_uuid(),
        );
        tokio::pin!(withdrawal);
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(300), &mut withdrawal)
                .await
                .is_err(),
            "the withdrawal waits for the dispatch"
        );
        assert_eq!(model.calls.load(Ordering::SeqCst), 0);
        release.send(()).expect("the dispatch still waits");
        assert!(withdrawal.await.expect("approval withdrawn"));
    };
    let ports = ideapot_application::AiSessionModelPorts {
        commit: store.as_ref(),
        reader: &holding,
        workbench: store.as_ref(),
        content: store.as_ref(),
        model: &model,
        ids: &ids,
        clock: &clock,
    };
    let asker = principal(reader.owner);
    let (_, _) = tokio::join!(
        ask_question(
            &ports,
            &asker,
            ideapot_application::AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: session,
                ..progress_question(87, "dispatch holds the approval it read")
            },
        ),
        withdraw
    );
    assert_eq!(model.calls.load(Ordering::SeqCst), 1);
}

/// Records every request the model receives.
struct LanguageModel {
    requests: Mutex<Vec<ModelRequest>>,
}
#[async_trait]
impl ModelPort for LanguageModel {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        self.requests.lock().push(request);
        Model {
            calls: AtomicUsize::new(0),
            fail: false,
        }
        .answer(ModelRequest {
            model_id: String::new(),
            instructions: String::new(),
            data: String::new(),
            purpose: String::new(),
            topic_id: Uuid::nil(),
        })
        .await
    }
}

fn language_sentences(instructions: &str) -> (usize, usize) {
    (
        instructions
            .matches(ideapot_application::ANSWER_LANGUAGE_INSTRUCTION_EN)
            .count(),
        instructions
            .matches(ideapot_application::ANSWER_LANGUAGE_INSTRUCTION_KO)
            .count(),
    )
}

#[tokio::test]
async fn private_question_and_summary_name_the_screen_language_once_and_keep_the_data() {
    use ideapot_application::AnswerLanguage;
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let model = LanguageModel {
        requests: Mutex::new(Vec::new()),
    };
    let mut seen = Vec::new();
    for answer_language in [AnswerLanguage::English, AnswerLanguage::Korean] {
        let mut session = state(owner, topic, 0, 3, false);
        for (id, text) in [(60, "Selected question"), (70, "Unselected secret")] {
            session.turns.push(SessionTurn {
                question: text.into(),
                answer: r#"{"evidence":["e"],"hypotheses":[],"unknowns":[]}"#.into(),
                question_ref: content_ref(id),
                answer_ref: content_ref(id + 1),
                event_id: Uuid::from_u128(id),
                provenance: None,
            });
        }
        let reader = ReadFixture {
            owner,
            topic,
            session: Some(session),
            approval: Some((approval(topic), ideapot_application::LedgerPosition(50))),
        };
        let commit = MemoryCommitPort::default();
        let ids = FakeId::new(100, 200);
        let clock = FakeClock::new(1);
        let ports = ideapot_application::AiSessionModelPorts {
            commit: &commit,
            reader: &Live::new(&reader, &commit),
            workbench: &reader,
            content: &Content,
            model: &model,
            ids: &ids,
            clock: &clock,
        };
        ask_question(
            &ports,
            &principal(owner),
            ideapot_application::AskQuestionRequest {
                answer_language,
                session_id: Uuid::from_u128(10),
                command_id: Uuid::from_u128(77),
                question: "Was ist das?".into(),
                objection_id: None,
                facilitation_mode: None,
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
        )
        .await
        .expect("question");
        ideapot_application::compose_summary(
            &ports,
            &principal(owner),
            ideapot_application::ComposeSummaryRequest {
                answer_language,
                session_id: Uuid::from_u128(10),
                command_id: Uuid::from_u128(78),
                turn_ids: vec![Uuid::from_u128(61)],
                material_ids: vec![],
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
        )
        .await
        .expect("summary");
        let first_call = seen.len();
        seen.extend(model.requests.lock().iter().skip(first_call).cloned());
        let expected = match answer_language {
            AnswerLanguage::English => (1, 0),
            AnswerLanguage::Korean => (0, 1),
        };
        for request in &seen[first_call..] {
            assert_eq!(language_sentences(&request.instructions), expected);
            assert!(!request.data.contains("Write the answer in English"));
        }
    }
    let [en_q, en_s, ko_q, ko_s] = &seen[..] else {
        panic!("four calls");
    };
    assert_eq!(en_q.purpose, "private-question");
    assert_eq!(en_s.purpose, "share-summary");
    assert_eq!(en_q.data, ko_q.data);
    assert_eq!(en_s.data, ko_s.data);
}

#[tokio::test]
async fn a_command_repeated_from_the_other_language_returns_the_first_result_without_a_call() {
    use ideapot_application::AnswerLanguage;
    let owner = Uuid::from_u128(30);
    let topic = Uuid::from_u128(20);
    let reader = ReadFixture {
        owner,
        topic,
        session: Some(state(owner, topic, 0, 2, false)),
        approval: Some((approval(topic), ideapot_application::LedgerPosition(50))),
    };
    let commit = MemoryCommitPort::default();
    let model = LanguageModel {
        requests: Mutex::new(Vec::new()),
    };
    let ids = FakeId::new(100, 200);
    let clock = FakeClock::new(1);
    let mut results = Vec::new();
    for answer_language in [AnswerLanguage::English, AnswerLanguage::Korean] {
        results.push(
            ask_question(
                &ideapot_application::AiSessionModelPorts {
                    commit: &commit,
                    reader: &Live::new(&reader, &commit),
                    workbench: &reader,
                    content: &Content,
                    model: &model,
                    ids: &ids,
                    clock: &clock,
                },
                &principal(owner),
                ideapot_application::AskQuestionRequest {
                    answer_language,
                    session_id: Uuid::from_u128(10),
                    command_id: Uuid::from_u128(77),
                    question: "same question".into(),
                    objection_id: None,
                    facilitation_mode: None,
                    model_id: "gpt-6-luna",
                    input_budget: Some(12000),
                },
            )
            .await
            .expect("ask"),
        );
    }
    assert_eq!(results[0].remaining, results[1].remaining);
    let requests = model.requests.lock();
    assert_eq!(requests.len(), 1);
    assert_eq!(language_sentences(&requests[0].instructions), (1, 0));
}
