// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Sharing publication and current-permission reads through the application boundary.
use async_trait::async_trait;
use ideapot_application::testkit::{
    commit_memory::MemoryCommitPort,
    determinism_fakes::{FakeClock, FakeId},
};
use ideapot_application::*;
use ideapot_wire::{sharing::*, workbench::OfflineMaterialWire};
use std::sync::Arc;

struct Sessions(Arc<MemoryCommitPort>, Option<AiSessionView>);
#[async_trait]
impl AccessReadPort for Sessions {
    async fn topic_access_snapshot(
        &self,
        id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        self.0.topic_access_snapshot(id).await
    }
    async fn topic_access_snapshots(
        &self,
        id: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.0.topic_access_snapshots(id).await
    }
}
#[async_trait]
impl AiSessionReadPort for Sessions {
    async fn session_content(&self, id: Uuid) -> Result<Option<AiSessionView>, PortError> {
        Ok(self.1.clone().filter(|v| v.state.session_id == id))
    }
    async fn session_facts(&self, id: Uuid) -> Result<Option<(AiSessionState, u64)>, PortError> {
        Ok(self
            .1
            .as_ref()
            .filter(|v| v.state.session_id == id)
            .map(|v| (v.state.clone(), v.version)))
    }
    async fn session_facts_for_topic(&self, _: Uuid) -> Result<Vec<(Uuid, Uuid)>, PortError> {
        Ok(Vec::new())
    }
    async fn topic_content(&self, _: Uuid) -> Result<Option<TopicAiContext>, PortError> {
        Ok(None)
    }
    async fn current_data_processing(
        &self,
        _topic_id: Uuid,
        _provider: &str,
        _purpose: &str,
    ) -> Result<Option<(DataProcessingApprovalSet, LedgerPosition)>, PortError> {
        Ok(None)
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
fn principal(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}
fn reference(id: u128) -> ContentRef {
    ContentRef {
        content_id: Uuid::from_u128(id),
        version: 1,
    }
}
async fn append(
    store: &MemoryCommitPort,
    ids: &FakeId,
    event: DomainEvent,
    stream: Uuid,
    version: u64,
    body: Vec<ContentWrite>,
) {
    let actor = principal(Uuid::from_u128(1));
    store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: stream,
                version,
            }],
            events: vec![RecordedDomainEvent {
                header: ideapot_kernel::hashchain::EventHeader {
                    schema_version: 1,
                    event_id: ids.next_event_id(),
                    causation_id: Uuid::from_u128(0xdead),
                    correlation_id: Uuid::from_u128(0xdead),
                    actor: actor.actor,
                    recorded_at: 1,
                    stream_id: stream,
                    payload: canonicalize(&event),
                },
                event,
            }],
            content_writes: body,
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: Uuid::from_u128(1),
                    command_type: "Fixture".into(),
                    scope_marker: stream.to_string(),
                    key: ids.next_uuid(),
                },
                request_digest: [0; 32],
                result_bytes: vec![],
            },
        })
        .await
        .unwrap();
}

struct StopOnRead {
    store: Arc<MemoryCommitPort>,
    topic: Uuid,
    share: Uuid,
    owner: Uuid,
    stopped: std::sync::atomic::AtomicBool,
}
#[async_trait]
impl ContentStorePort for StopOnRead {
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
        if !self.stopped.swap(true, std::sync::atomic::Ordering::SeqCst) {
            handle_stop_sharing(
                ideapot_application::StopSharingPorts {
                    commit: self.store.as_ref(),
                    reads: self.store.clone(),
                    ids: &FakeId::new(90000, 90000),
                    clock: &FakeClock::new(1),
                },
                &principal(self.owner),
                StopSharingWire {
                    command_id: Uuid::from_u128(90000),
                    topic_id: self.topic,
                    share_id: self.share,
                },
            )
            .await
            .map_err(|_| PortError::Conflict)?;
        }
        self.store.get(reference).await
    }
}
#[tokio::test]
async fn selected_material_publication_retry_and_stop_apply_to_new_reads() {
    let store = Arc::new(MemoryCommitPort::default());
    let ids = FakeId::new(100, 1000);
    let clock = FakeClock::new(1);
    let owner = Uuid::from_u128(1);
    let recipient = Uuid::from_u128(2);
    let opened = handle_open_topic(
        store.as_ref(),
        &ids,
        &clock,
        &principal(owner),
        OpenTopicRequest {
            command_id: ids.next_uuid(),
            title: "Topic".into(),
            purpose: "Purpose".into(),
        },
    )
    .await
    .unwrap();
    let topic = opened.topic_id;
    handle_membership(
        store.as_ref(),
        store.clone(),
        &ids,
        &clock,
        &principal(owner),
        MembershipRequest {
            command_id: ids.next_uuid(),
            topic_id: topic,
            member_id: recipient,
            action: MembershipAction::Admit,
        },
    )
    .await
    .unwrap();
    let material = Uuid::from_u128(30);
    append(
        store.as_ref(),
        &ids,
        DomainEvent::MaterialRegistered(MaterialRegistered {
            schema_version: 1,
            material_id: material,
            topic_id: topic,
            title: reference(31),
            body: reference(32),
            original_location: Some(reference(33)),
            source_revision: Some(reference(34)),
            authored_at_micros: Some(1_700_000_000_000_000),
            audience: MaterialAudience::Registrant,
            registered_by: owner,
            attachment: None,
            offline: None,
            connector: None,
        }),
        material,
        0,
        vec![
            ContentWrite {
                reference: reference(31),
                body: "Private memo".into(),
            },
            ContentWrite {
                reference: reference(32),
                body: "Selected body".into(),
            },
            ContentWrite {
                reference: reference(33),
                body: "https://private.example/source".into(),
            },
            ContentWrite {
                reference: reference(34),
                body: "Private revision 7".into(),
            },
        ],
    )
    .await;
    let sessions = Arc::new(Sessions(store.clone(), None));
    let service = SharingService::new(store.clone(), sessions.clone(), store.clone());
    assert!(service.received(recipient, topic).await.unwrap().is_empty());
    let items = vec![ShareSelectionWire::Material {
        material_id: material,
    }];
    let preview = service
        .preview(
            owner,
            SharingPreviewRequestWire {
                topic_id: topic,
                items: items.clone(),
                recipients: vec![recipient],
            },
        )
        .await
        .unwrap();
    assert_eq!(preview.content.len(), 1);
    assert_eq!(preview.content[0].body, "Selected body");
    let previewed_content = preview.content[0].clone();
    assert_eq!(
        previewed_content.material_metadata,
        Some(SharingMaterialMetadataWire {
            original_location: "https://private.example/source".into(),
            source_revision: "Private revision 7".into(),
            authored_at_micros: Some(1_700_000_000_000_000),
            channel: "Markdown".into(),
            extraction: None,
            extraction_reason: None,
            unconfirmed: false,
            offline: None,
        })
    );
    assert!(preview.blocks.is_empty());
    let request = ShareItemsWire {
        command_id: ids.next_uuid(),
        topic_id: topic,
        items,
        recipients: vec![recipient],
        expected_versions: preview.expected_versions,
    };
    let before = store.event_count();
    let shares = handle_share_items(
        ideapot_application::ShareItemsPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            sessions: sessions.clone(),
            content: store.clone(),
            ids: &ids,
            clock: &clock,
        },
        &principal(owner),
        request.clone(),
    )
    .await
    .unwrap();
    assert_eq!(
        handle_share_items(
            ideapot_application::ShareItemsPorts {
                commit: store.as_ref(),
                reads: store.clone(),
                sessions: sessions.clone(),
                content: store.clone(),
                ids: &ids,
                clock: &clock,
            },
            &principal(owner),
            request
        )
        .await
        .unwrap(),
        shares
    );
    assert_eq!(store.event_count(), before + 1);
    let received = service.received(recipient, topic).await.unwrap();
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].content, previewed_content);
    assert!(!serde_json::to_string(&received)
        .unwrap()
        .contains(&material.to_string()));
    let stale_preview = service
        .preview(
            owner,
            SharingPreviewRequestWire {
                topic_id: topic,
                items: vec![ShareSelectionWire::Material {
                    material_id: material,
                }],
                recipients: vec![recipient],
            },
        )
        .await
        .unwrap();
    let mut stale = stale_preview.expected_versions.clone();
    stale[0].token.push('x');
    assert_eq!(
        handle_share_items(
            ideapot_application::ShareItemsPorts {
                commit: store.as_ref(),
                reads: store.clone(),
                sessions: sessions.clone(),
                content: store.clone(),
                ids: &ids,
                clock: &clock,
            },
            &principal(owner),
            ShareItemsWire {
                command_id: ids.next_uuid(),
                topic_id: topic,
                items: vec![ShareSelectionWire::Material {
                    material_id: material
                }],
                recipients: vec![recipient],
                expected_versions: stale
            }
        )
        .await,
        Err(SharingError::Conflict)
    );
    // A real permission change between preview and share invalidates the preview.
    handle_membership(
        store.as_ref(),
        store.clone(),
        &ids,
        &clock,
        &principal(owner),
        MembershipRequest {
            command_id: ids.next_uuid(),
            topic_id: topic,
            member_id: Uuid::from_u128(3),
            action: MembershipAction::Admit,
        },
    )
    .await
    .unwrap();
    let unchanged = store.event_count();
    assert_eq!(
        handle_share_items(
            ideapot_application::ShareItemsPorts {
                commit: store.as_ref(),
                reads: store.clone(),
                sessions: sessions.clone(),
                content: store.clone(),
                ids: &ids,
                clock: &clock,
            },
            &principal(owner),
            ShareItemsWire {
                command_id: ids.next_uuid(),
                topic_id: topic,
                items: vec![ShareSelectionWire::Material {
                    material_id: material
                }],
                recipients: vec![recipient],
                expected_versions: stale_preview.expected_versions
            }
        )
        .await,
        Err(SharingError::Conflict)
    );
    assert_eq!(store.event_count(), unchanged);
    let stop = StopSharingWire {
        command_id: ids.next_uuid(),
        topic_id: topic,
        share_id: shares[0],
    };
    assert_eq!(
        handle_stop_sharing(
            ideapot_application::StopSharingPorts {
                commit: store.as_ref(),
                reads: store.clone(),
                ids: &ids,
                clock: &clock,
            },
            &principal(recipient),
            stop.clone()
        )
        .await,
        Err(SharingError::Denied)
    );
    handle_stop_sharing(
        ideapot_application::StopSharingPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            ids: &ids,
            clock: &clock,
        },
        &principal(owner),
        stop.clone(),
    )
    .await
    .unwrap();
    handle_stop_sharing(
        ideapot_application::StopSharingPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            ids: &ids,
            clock: &clock,
        },
        &principal(owner),
        stop,
    )
    .await
    .unwrap();
    assert!(service.received(recipient, topic).await.unwrap().is_empty());
    assert!(service.own_shares(owner, topic).await.unwrap().is_empty());
}

// Inspect the raw JSON shape to ensure dependency identities stay opaque.
#[allow(clippy::disallowed_types)]
#[tokio::test]
async fn derivative_requires_each_input_grant_and_disappears_when_source_stops() {
    let store = Arc::new(MemoryCommitPort::default());
    let ids = FakeId::new(200, 2000);
    let clock = FakeClock::new(1);
    let owner = Uuid::from_u128(1);
    let recipient = Uuid::from_u128(2);
    let registrant = Uuid::from_u128(3);
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        &clock,
        &principal(owner),
        OpenTopicRequest {
            command_id: ids.next_uuid(),
            title: "Topic".into(),
            purpose: "Purpose".into(),
        },
    )
    .await
    .unwrap()
    .topic_id;
    for member in [recipient, registrant] {
        handle_membership(
            store.as_ref(),
            store.clone(),
            &ids,
            &clock,
            &principal(owner),
            MembershipRequest {
                command_id: ids.next_uuid(),
                topic_id: topic,
                member_id: member,
                action: MembershipAction::Admit,
            },
        )
        .await
        .unwrap();
    }
    let material = Uuid::from_u128(30);
    append(
        store.as_ref(),
        &ids,
        DomainEvent::MaterialRegistered(MaterialRegistered {
            schema_version: 1,
            material_id: material,
            topic_id: topic,
            title: reference(31),
            body: reference(32),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            audience: MaterialAudience::Registrant,
            registered_by: registrant,
            attachment: None,
            offline: None,
            connector: None,
        }),
        material,
        0,
        vec![
            ContentWrite {
                reference: reference(31),
                body: "Consultant memo".into(),
            },
            ContentWrite {
                reference: reference(32),
                body: "Restricted source".into(),
            },
        ],
    )
    .await;
    let source_share = Uuid::from_u128(40);
    append(
        store.as_ref(),
        &ids,
        DomainEvent::ItemShared(ItemShared {
            schema_version: 1,
            share_id: source_share,
            topic_id: topic,
            sharer: registrant,
            recipients: vec![owner],
            item: SharedItem::Material {
                material_id: material,
            },
        }),
        source_share,
        0,
        vec![],
    )
    .await;
    let session_id = Uuid::from_u128(50);
    let opened = AiSessionEvent::SessionOpened {
        session_id,
        topic_id: topic,
        owner_id: owner,
        title: reference(31),
        purpose: reference(32),
        question_limit: 10,
    };
    let mut state = None;
    ideapot_domain::ai_session::evolve(&mut state, &opened);
    append(
        store.as_ref(),
        &ids,
        DomainEvent::AiSession(opened),
        session_id,
        0,
        vec![],
    )
    .await;
    let answer = ModelAnswer {
        claim_draft: None,
        automatic_question: None,
        automatic_review: None,
        automatic_context_check: None,
        evidence: vec!["Derived protected output".into()],
        hypotheses: vec![],
        unknowns: vec![],
        follow_up: None,
        inaccessible_evidence_count: 0,
        partial_perspective: Default::default(),
        stale: Vec::new(),
        coverage: Vec::new(),
        key_questions: Vec::new(),
        clarification: None,
    };
    let output = reference(51);
    append(
        store.as_ref(),
        &ids,
        DomainEvent::AiSession(AiSessionEvent::SummaryComposed {
            session_id,
            owner_id: owner,
            summary_id: output.content_id,
            turns: vec![],
            materials: vec![MaterialCitation {
                material_id: material,
                version: 1,
            }],
            output: output.clone(),
        }),
        session_id,
        1,
        vec![ContentWrite {
            reference: output.clone(),
            body: serde_json::to_string(&answer).unwrap(),
        }],
    )
    .await;
    let sessions = Arc::new(Sessions(
        store.clone(),
        Some(AiSessionView {
            claim_drafts: Vec::new(),
            automatic_question_outputs: Vec::new(),
            automatic_step_outputs: Vec::new(),
            automatic_runs: Vec::new(),
            state: state.unwrap(),
            version: 2,
            authorization_position: LedgerPosition(1),
            turns: vec![],
            breadth_depth_checks: vec![],
            wording_clarifications: vec![],
            insights: vec![],
            summaries: vec![SessionSummary {
                summary_id: output.content_id,
                turns: vec![],
                materials: vec![MaterialCitation {
                    material_id: material,
                    version: 1,
                }],
                output,
                provenance: None,
            }],
            expert_requests: vec![],
            key_question_sets: Vec::new(),
        }),
    ));
    let service = SharingService::new(store.clone(), sessions.clone(), store.clone());
    let selection = ShareSelectionWire::Summary {
        session_id,
        summary_id: Uuid::from_u128(51),
    };
    let preview = service
        .preview(
            owner,
            SharingPreviewRequestWire {
                topic_id: topic,
                items: vec![selection.clone()],
                recipients: vec![recipient],
            },
        )
        .await
        .unwrap();
    let serialized_versions = serde_json::to_value(&preview.expected_versions).unwrap();
    let tokens = serialized_versions.as_array().expect("commitment array");
    assert_eq!(tokens.len(), 2);
    for entry in tokens {
        let fields = entry.as_object().expect("commitment object");
        assert_eq!(fields.len(), 1);
        let token = fields
            .get("token")
            .and_then(serde_json::Value::as_str)
            .expect("opaque token");
        assert_eq!(token.len(), 64);
        assert!(token
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)));
    }
    let serialized_versions = serialized_versions.to_string();
    for protected_id in [topic, session_id, material, source_share] {
        assert!(
            !serialized_versions.contains(&protected_id.to_string()),
            "preview must not serialize dependency stream IDs"
        );
    }
    assert_eq!(preview.blocks.len(), 1);
    assert_eq!(preview.blocks[0].input_title, "Consultant memo");
    let count = store.event_count();
    assert_eq!(
        handle_share_items(
            ideapot_application::ShareItemsPorts {
                commit: store.as_ref(),
                reads: store.clone(),
                sessions: sessions.clone(),
                content: store.clone(),
                ids: &ids,
                clock: &clock,
            },
            &principal(owner),
            ShareItemsWire {
                command_id: ids.next_uuid(),
                topic_id: topic,
                items: vec![selection.clone()],
                recipients: vec![recipient],
                expected_versions: preview.expected_versions
            }
        )
        .await,
        Err(SharingError::Denied)
    );
    assert_eq!(store.event_count(), count);
    assert!(service.received(recipient, topic).await.unwrap().is_empty());
    let recipient_grant = Uuid::from_u128(41);
    append(
        store.as_ref(),
        &ids,
        DomainEvent::ItemShared(ItemShared {
            schema_version: 1,
            share_id: recipient_grant,
            topic_id: topic,
            sharer: registrant,
            recipients: vec![recipient],
            item: SharedItem::Material {
                material_id: material,
            },
        }),
        recipient_grant,
        0,
        vec![],
    )
    .await;
    let preview = service
        .preview(
            owner,
            SharingPreviewRequestWire {
                topic_id: topic,
                items: vec![selection.clone()],
                recipients: vec![recipient],
            },
        )
        .await
        .unwrap();
    assert!(preview.blocks.is_empty());
    let derivative_share = handle_share_items(
        ideapot_application::ShareItemsPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            sessions: sessions.clone(),
            content: store.clone(),
            ids: &ids,
            clock: &clock,
        },
        &principal(owner),
        ShareItemsWire {
            command_id: ids.next_uuid(),
            topic_id: topic,
            items: vec![selection.clone()],
            recipients: vec![recipient],
            expected_versions: preview.expected_versions,
        },
    )
    .await
    .unwrap()[0];
    assert!(service
        .received(recipient, topic)
        .await
        .unwrap()
        .iter()
        .any(|item| item.content.kind == "AI summary"));
    // The source owner may share their own derivative without separately
    // granting the input, but input titles still require current access.
    append(
        store.as_ref(),
        &ids,
        DomainEvent::AiSession(AiSessionEvent::SessionOpened {
            session_id: Uuid::from_u128(52),
            topic_id: topic,
            owner_id: registrant,
            title: reference(31),
            purpose: reference(32),
            question_limit: 10,
        }),
        Uuid::from_u128(52),
        0,
        vec![],
    )
    .await;
    append(
        store.as_ref(),
        &ids,
        DomainEvent::AiSession(AiSessionEvent::SummaryComposed {
            session_id: Uuid::from_u128(52),
            owner_id: registrant,
            summary_id: Uuid::from_u128(53),
            turns: vec![],
            materials: vec![MaterialCitation {
                material_id: material,
                version: 1,
            }],
            output: reference(51),
        }),
        Uuid::from_u128(52),
        1,
        vec![],
    )
    .await;
    let owner_exception_share = Uuid::from_u128(42);
    append(
        store.as_ref(),
        &ids,
        DomainEvent::ItemShared(ItemShared {
            schema_version: 1,
            share_id: owner_exception_share,
            topic_id: topic,
            sharer: registrant,
            recipients: vec![recipient],
            item: SharedItem::Summary {
                session_id: Uuid::from_u128(52),
                summary_id: Uuid::from_u128(53),
                output: reference(51),
                inputs: vec![DerivativeInput::Material {
                    material_id: material,
                    version: 1,
                }],
            },
        }),
        owner_exception_share,
        0,
        vec![],
    )
    .await;
    let before_revocation = service.received(recipient, topic).await.unwrap();
    let own_derivative = before_revocation
        .iter()
        .find(|item| item.share_id == owner_exception_share)
        .unwrap();
    assert_eq!(own_derivative.content.inputs[0].title, "Consultant memo");
    let racing = SharingService::new(
        store.clone(),
        sessions.clone(),
        Arc::new(StopOnRead {
            store: store.clone(),
            topic,
            share: recipient_grant,
            owner: registrant,
            stopped: std::sync::atomic::AtomicBool::new(false),
        }),
    );
    let raced = racing.received(recipient, topic).await.unwrap();
    assert!(!raced.iter().any(|item| item.share_id == derivative_share));
    let retained = raced
        .iter()
        .find(|item| item.share_id == owner_exception_share)
        .unwrap();
    assert_eq!(
        retained.content.answer.as_ref().unwrap().evidence,
        vec!["Derived protected output"]
    );
    assert!(retained.content.inputs.is_empty());
    let json = serde_json::to_string(&raced).unwrap();
    for secret in [
        "Consultant memo",
        &material.to_string(),
        &Uuid::from_u128(52).to_string(),
    ] {
        assert!(
            !json.contains(secret),
            "revoked input metadata must not survive the final check"
        );
    }
    let fresh = service.received(recipient, topic).await.unwrap();
    assert!(!fresh.iter().any(|item| item.share_id == derivative_share));
    assert!(fresh
        .iter()
        .find(|item| item.share_id == owner_exception_share)
        .unwrap()
        .content
        .inputs
        .is_empty());
    handle_stop_sharing(
        ideapot_application::StopSharingPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            ids: &ids,
            clock: &clock,
        },
        &principal(registrant),
        StopSharingWire {
            command_id: ids.next_uuid(),
            topic_id: topic,
            share_id: source_share,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        service
            .preview(
                owner,
                SharingPreviewRequestWire {
                    topic_id: topic,
                    items: vec![selection],
                    recipients: vec![recipient]
                }
            )
            .await,
        Err(SharingError::NotFound)
    );
    handle_membership(
        store.as_ref(),
        store.clone(),
        &ids,
        &clock,
        &principal(owner),
        MembershipRequest {
            command_id: ids.next_uuid(),
            topic_id: topic,
            member_id: recipient,
            action: MembershipAction::Remove,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        service.received(recipient, topic).await,
        Err(SharingError::NotFound)
    );
    handle_membership(
        store.as_ref(),
        store.clone(),
        &ids,
        &clock,
        &principal(owner),
        MembershipRequest {
            command_id: ids.next_uuid(),
            topic_id: topic,
            member_id: owner,
            action: MembershipAction::Remove,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        service.own_shares(owner, topic).await,
        Err(SharingError::NotFound)
    );
}

/// A Topic members PDF summarized while extracted; `revise_to` appends a new
/// version with that extraction state before the summary is shared. With
/// `offline`, the summarized material is instead an offline record of that kind.
async fn share_summary_of_pdf(
    revise_to: Option<ExtractionState>,
    offline: Option<OfflineKind>,
    availability_loss: Option<bool>,
) -> Result<Vec<Uuid>, SharingError> {
    share_summary_of(revise_to, offline, availability_loss, false).await
}

/// [`share_summary_of_pdf`]; with `online`, the summarized material is the
/// owner's fetched online material (a stored summary can never legitimately
/// reference one, so the share path must refuse it itself).
async fn share_summary_of(
    revise_to: Option<ExtractionState>,
    offline: Option<OfflineKind>,
    availability_loss: Option<bool>,
    online: bool,
) -> Result<Vec<Uuid>, SharingError> {
    let store = Arc::new(MemoryCommitPort::default());
    let ids = FakeId::new(200, 2000);
    let clock = FakeClock::new(1);
    let owner = Uuid::from_u128(1);
    let recipient = Uuid::from_u128(2);
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        &clock,
        &principal(owner),
        OpenTopicRequest {
            command_id: ids.next_uuid(),
            title: "Topic".into(),
            purpose: "Purpose".into(),
        },
    )
    .await
    .unwrap()
    .topic_id;
    handle_membership(
        store.as_ref(),
        store.clone(),
        &ids,
        &clock,
        &principal(owner),
        MembershipRequest {
            command_id: ids.next_uuid(),
            topic_id: topic,
            member_id: recipient,
            action: MembershipAction::Admit,
        },
    )
    .await
    .unwrap();
    let original = |key: u128, extraction: ExtractionState| MaterialAttachment {
        channel: InputChannel::Pdf,
        blob: BlobRef::of(BlobKey(Uuid::from_u128(key)), b"%PDF-1.4\n%%EOF\n"),
        media_type: PDF_MEDIA_TYPE.into(),
        extraction,
        extraction_issue: (extraction == ExtractionState::Unconfirmed)
            .then_some(ExtractionIssue::PageWithoutText),
    };
    let material = Uuid::from_u128(30);
    let grant = if online {
        Some(
            ideapot_application::testkit::connector_stub::seed_connector_scope(
                store.as_ref(),
                store.as_ref(),
                topic,
                "fake-docs",
                "http://connector-fake:8090",
                "/",
            )
            .await,
        )
    } else {
        None
    };
    append(
        store.as_ref(),
        &ids,
        DomainEvent::MaterialRegistered(MaterialRegistered {
            schema_version: 1,
            material_id: material,
            topic_id: topic,
            title: reference(31),
            body: reference(32),
            original_location: online.then(|| reference(38)),
            source_revision: online.then(|| reference(39)),
            authored_at_micros: None,
            audience: if online {
                MaterialAudience::Registrant
            } else {
                MaterialAudience::TopicMembers
            },
            registered_by: owner,
            attachment: (offline.is_none() && !online)
                .then(|| original(33, ExtractionState::Extracted)),
            offline: offline.map(|kind| OfflineRecord {
                kind,
                participation_context: reference(37),
            }),
            connector: online.then(|| ConnectorSource {
                kind: ConnectorKind::Web,
                connection: "fake-docs".into(),
                provider: reference(40),
                boundary: SourceBoundary::ConnectionInternal,
                collected_at_micros: 1_700_000_000_000_000,
                version: Some(ConnectorVersion::ETag),
                format: Some(OnlineFormat::Markdown),
                body_sha256: Some(ContentDigest::of(b"[page 1]\nExtracted")),
                issue: None,
                revision: None,
                grant,
            }),
        }),
        material,
        0,
        vec![
            ContentWrite {
                reference: reference(38),
                body: "http://connector-fake:8090/docs/tracer.md".into(),
            },
            ContentWrite {
                reference: reference(39),
                body: "\"v1\"".into(),
            },
            ContentWrite {
                reference: reference(40),
                body: "Fake team docs".into(),
            },
            ContentWrite {
                reference: reference(31),
                body: "Pilot PDF".into(),
            },
            ContentWrite {
                reference: reference(32),
                body: "[page 1]\nExtracted".into(),
            },
            ContentWrite {
                reference: reference(37),
                body: "junho (owner)".into(),
            },
        ],
    )
    .await;
    if let Some(extraction) = revise_to {
        append(
            store.as_ref(),
            &ids,
            DomainEvent::MaterialRevised(MaterialRevised {
                schema_version: 1,
                material_id: material,
                topic_id: topic,
                version: 2,
                body: reference(34),
                reason: reference(35),
                revised_by: owner,
                attachment: Some(original(36, extraction)),
                connector: None,
            }),
            material,
            1,
            vec![
                ContentWrite {
                    reference: reference(34),
                    body: String::new(),
                },
                ContentWrite {
                    reference: reference(35),
                    body: "New scan".into(),
                },
            ],
        )
        .await;
    }
    let session_id = Uuid::from_u128(50);
    let opened = AiSessionEvent::SessionOpened {
        session_id,
        topic_id: topic,
        owner_id: owner,
        title: reference(31),
        purpose: reference(32),
        question_limit: 10,
    };
    let mut state = None;
    ideapot_domain::ai_session::evolve(&mut state, &opened);
    append(
        store.as_ref(),
        &ids,
        DomainEvent::AiSession(opened),
        session_id,
        0,
        vec![],
    )
    .await;
    let output = reference(51);
    let cited = vec![MaterialCitation {
        material_id: material,
        version: 1,
    }];
    append(
        store.as_ref(),
        &ids,
        DomainEvent::AiSession(AiSessionEvent::SummaryComposed {
            session_id,
            owner_id: owner,
            summary_id: output.content_id,
            turns: vec![],
            materials: cited.clone(),
            output: output.clone(),
        }),
        session_id,
        1,
        vec![ContentWrite {
            reference: output.clone(),
            body: serde_json::to_string(&ModelAnswer {
                evidence: vec!["Derived".into()],
                hypotheses: vec![],
                unknowns: vec![],
                follow_up: None,
                inaccessible_evidence_count: 0,
                partial_perspective: Default::default(),
                stale: Vec::new(),
                coverage: Vec::new(),
                key_questions: Vec::new(),
                clarification: None,
                claim_draft: None,
                automatic_question: None,
                automatic_review: None,
                automatic_context_check: None,
            })
            .unwrap(),
        }],
    )
    .await;
    let sessions = Arc::new(Sessions(
        store.clone(),
        Some(AiSessionView {
            claim_drafts: Vec::new(),
            automatic_question_outputs: Vec::new(),
            automatic_step_outputs: Vec::new(),
            automatic_runs: Vec::new(),
            state: state.unwrap(),
            version: 2,
            authorization_position: LedgerPosition(1),
            turns: vec![],
            breadth_depth_checks: vec![],
            wording_clarifications: vec![],
            insights: vec![],
            summaries: vec![SessionSummary {
                summary_id: output.content_id,
                turns: vec![],
                materials: cited,
                output: output.clone(),
                provenance: None,
            }],
            expert_requests: vec![],
            key_question_sets: Vec::new(),
        }),
    ));
    if let Some(lost) = availability_loss {
        use ideapot_wire::workbench::{WorkbenchActionWire, WorkbenchCommandWire};
        handle_workbench(
            ideapot_application::WorkbenchCommandPorts {
                commit: store.as_ref(),
                reads: store.clone(),
                access: store.clone(),
                blobs: &testkit::blob_memory::MemoryBlobStore::new(),
                content_store: store.as_ref(),
                extraction: &testkit::extraction_stub::StubExtractionPort::new(),
                ids: &ids,
                clock: &clock,
            },
            &principal(owner),
            WorkbenchCommandWire {
                command_id: ids.next_uuid(),
                topic_id: topic,
                action: if lost {
                    WorkbenchActionWire::ReportMaterialAccessLost {
                        material_id: material,
                        reason: "Original removed".into(),
                    }
                } else {
                    WorkbenchActionWire::WithdrawMaterial {
                        material_id: material,
                        reason: "Original withdrawn".into(),
                    }
                },
            },
        )
        .await
        .expect("availability change after summary generation");
    }
    let selection = ShareSelectionWire::Summary {
        session_id,
        summary_id: output.content_id,
    };
    let preview = SharingService::new(store.clone(), sessions.clone(), store.clone())
        .preview(
            owner,
            SharingPreviewRequestWire {
                topic_id: topic,
                items: vec![selection.clone()],
                recipients: vec![recipient],
            },
        )
        .await?;
    handle_share_items(
        ideapot_application::ShareItemsPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            sessions,
            content: store.clone(),
            ids: &ids,
            clock: &clock,
        },
        &principal(owner),
        ShareItemsWire {
            command_id: ids.next_uuid(),
            topic_id: topic,
            items: vec![selection],
            recipients: vec![recipient],
            expected_versions: preview.expected_versions,
        },
    )
    .await
}

#[tokio::test]
async fn shared_summary_inputs_are_judged_by_the_current_material_version() {
    let shared = share_summary_of_pdf(None, None, None).await;
    assert!(shared.is_ok(), "{shared:?}");
    let shared = share_summary_of_pdf(Some(ExtractionState::Extracted), None, None).await;
    assert!(shared.is_ok(), "{shared:?}");
    assert_eq!(
        share_summary_of_pdf(Some(ExtractionState::Unconfirmed), None, None).await,
        Err(SharingError::NotFound)
    );
}

#[tokio::test]
async fn shared_summary_inputs_exclude_offline_explanations_and_missing_records() {
    let shared = share_summary_of_pdf(None, Some(OfflineKind::Record), None).await;
    assert!(shared.is_ok(), "{shared:?}");
    for kind in [OfflineKind::Explanation, OfflineKind::Missing] {
        assert_eq!(
            share_summary_of_pdf(None, Some(kind), None).await,
            Err(SharingError::NotFound),
            "{kind:?}"
        );
    }
}

#[tokio::test]
async fn a_stored_summary_of_online_material_is_never_shared() {
    // The same summary of an ordinary Topic-members material shares fine.
    let shared = share_summary_of(None, None, None, false).await;
    assert!(shared.is_ok(), "{shared:?}");
    // Online material is refused by the share path itself (revert-sensitive:
    // `excluded` alone would let it through).
    assert_eq!(
        share_summary_of(None, None, None, true).await,
        Err(SharingError::NotFound)
    );
}

/// An "Only me" offline record of `kind` shared directly with a member; the
/// recipient's received content.
async fn received_offline_share(kind: OfflineKind, body: &str) -> SharingContentWire {
    let store = Arc::new(MemoryCommitPort::default());
    let ids = FakeId::new(300, 3000);
    let clock = FakeClock::new(1);
    let owner = Uuid::from_u128(1);
    let recipient = Uuid::from_u128(2);
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        &clock,
        &principal(owner),
        OpenTopicRequest {
            command_id: ids.next_uuid(),
            title: "Topic".into(),
            purpose: "Purpose".into(),
        },
    )
    .await
    .unwrap()
    .topic_id;
    handle_membership(
        store.as_ref(),
        store.clone(),
        &ids,
        &clock,
        &principal(owner),
        MembershipRequest {
            command_id: ids.next_uuid(),
            topic_id: topic,
            member_id: recipient,
            action: MembershipAction::Admit,
        },
    )
    .await
    .unwrap();
    let material = Uuid::from_u128(60);
    append(
        store.as_ref(),
        &ids,
        DomainEvent::MaterialRegistered(MaterialRegistered {
            schema_version: 1,
            material_id: material,
            topic_id: topic,
            title: reference(61),
            body: reference(62),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            audience: MaterialAudience::Registrant,
            registered_by: owner,
            attachment: None,
            offline: Some(OfflineRecord {
                kind,
                participation_context: reference(63),
            }),
            connector: None,
        }),
        material,
        0,
        vec![
            ContentWrite {
                reference: reference(61),
                body: "Prep meeting".into(),
            },
            ContentWrite {
                reference: reference(62),
                body: body.into(),
            },
            ContentWrite {
                reference: reference(63),
                body: "junho (owner), jimin (product)".into(),
            },
        ],
    )
    .await;
    let sessions = Arc::new(Sessions(store.clone(), None));
    let items = vec![ShareSelectionWire::Material {
        material_id: material,
    }];
    let preview = SharingService::new(store.clone(), sessions.clone(), store.clone())
        .preview(
            owner,
            SharingPreviewRequestWire {
                topic_id: topic,
                items: items.clone(),
                recipients: vec![recipient],
            },
        )
        .await
        .unwrap();
    handle_share_items(
        ideapot_application::ShareItemsPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            sessions: sessions.clone(),
            content: store.clone(),
            ids: &ids,
            clock: &clock,
        },
        &principal(owner),
        ShareItemsWire {
            command_id: ids.next_uuid(),
            topic_id: topic,
            items,
            recipients: vec![recipient],
            expected_versions: preview.expected_versions,
        },
    )
    .await
    .unwrap();
    let mut received = SharingService::new(store.clone(), sessions, store.clone())
        .received(recipient, topic)
        .await
        .unwrap();
    assert_eq!(received.len(), 1);
    received.remove(0).content
}

#[tokio::test]
async fn directly_shared_offline_records_keep_their_status_and_context() {
    for (kind, body, label, status) in [
        (
            OfflineKind::Explanation,
            "[interpretation]\nRead as a pause",
            "Recorder explanation",
            "Recorder explanation — not verified",
        ),
        (
            OfflineKind::Missing,
            "[missing record]\nNobody took notes",
            "Missing record",
            "Missing record — not evidence",
        ),
    ] {
        let content = received_offline_share(kind, body).await;
        assert_eq!(content.body, body);
        let metadata = content.material_metadata.unwrap();
        assert_eq!(metadata.channel, "Offline record");
        assert!(metadata.unconfirmed, "{label}");
        assert_eq!(metadata.extraction, None);
        assert_eq!(
            metadata.offline,
            Some(OfflineMaterialWire {
                kind: label.into(),
                participation_context: "junho (owner), jimin (product)".into(),
                status: Some(status.into()),
            })
        );
    }
    // A direct record stays citable and carries no status label.
    let content = received_offline_share(OfflineKind::Record, "[quote]\n\"Pause\"").await;
    let metadata = content.material_metadata.unwrap();
    assert!(!metadata.unconfirmed);
    assert_eq!(metadata.offline.unwrap().status, None);
}

#[tokio::test]
async fn sharing_an_existing_summary_refuses_withdrawn_or_unavailable_material_inputs() {
    for lost in [false, true] {
        assert_eq!(
            share_summary_of_pdf(None, None, Some(lost)).await,
            Err(SharingError::NotFound)
        );
    }
}

struct StaleSharingFixture {
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    owner: Uuid,
    recipient: Uuid,
    topic: Uuid,
    material: Uuid,
    session: Uuid,
}
impl StaleSharingFixture {
    async fn new(audience: MaterialAudience) -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        let ids = FakeId::new(10_000, 20_000);
        let owner = Uuid::from_u128(1);
        let recipient = Uuid::from_u128(2);
        let clock = FakeClock::new(1);
        let topic = handle_open_topic(
            store.as_ref(),
            &ids,
            &clock,
            &principal(owner),
            OpenTopicRequest {
                command_id: ids.next_uuid(),
                title: "Topic".into(),
                purpose: "Purpose".into(),
            },
        )
        .await
        .unwrap()
        .topic_id;
        handle_membership(
            store.as_ref(),
            store.clone(),
            &ids,
            &clock,
            &principal(owner),
            MembershipRequest {
                command_id: ids.next_uuid(),
                topic_id: topic,
                member_id: recipient,
                action: MembershipAction::Admit,
            },
        )
        .await
        .unwrap();
        let material = Uuid::from_u128(300);
        append(
            store.as_ref(),
            &ids,
            DomainEvent::MaterialRegistered(MaterialRegistered {
                schema_version: 1,
                material_id: material,
                topic_id: topic,
                title: reference(301),
                body: reference(302),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                audience,
                registered_by: owner,
                attachment: None,
                offline: None,
                connector: None,
            }),
            material,
            0,
            vec![
                ContentWrite {
                    reference: reference(301),
                    body: "Protected evidence title".into(),
                },
                ContentWrite {
                    reference: reference(302),
                    body: "Original evidence body".into(),
                },
            ],
        )
        .await;
        let citations = vec![MaterialCitation {
            material_id: material,
            version: 1,
        }];
        let claim_id = Uuid::from_u128(310);
        append(
            store.as_ref(),
            &ids,
            DomainEvent::ClaimRecorded(ClaimRecorded {
                proposal_origin: None,
                schema_version: 1,
                claim_id,
                topic_id: topic,
                body: reference(311),
                form: ideapot_domain::claim::ContributionForm::Claim,
                state: ideapot_domain::claim::EpistemicState::ConditionalAssumption,
                evidence: citations.clone(),
                condition: None,
                scope: None,
                review_result: None,
                contributor: owner,
                interprets: None,
            }),
            claim_id,
            0,
            vec![ContentWrite {
                reference: reference(311),
                body: "A claim using the historical evidence".into(),
            }],
        )
        .await;
        let claim_event = store
            .events()
            .iter()
            .find(|record| {
                matches!(&record.event, DomainEvent::ClaimRecorded(claim) if claim.claim_id == claim_id)
            })
            .unwrap()
            .header
            .event_id;
        let session = Uuid::from_u128(320);
        let answer = serde_json::to_string(&ModelAnswer {
            claim_draft: None,
            automatic_question: None,
            automatic_review: None,
            automatic_context_check: None,
            evidence: vec!["Historical generated output".into()],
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
        .unwrap();
        let evidence = |output_id, used_content, used_event_ids| {
            DomainEvent::AiSession(AiSessionEvent::EvidenceUsed {
                output_id,
                purpose: "sharing-test".into(),
                facilitation_mode: None,
                recipient_id: owner,
                model_id: "test-model".into(),
                assembly_version: "recorded-lineage".into(),
                used_content,
                used_event_ids,
                authorization_position: 1,
                excluded_count: 0,
                excluded_reason: String::new(),
            })
        };
        let events = vec![
            (
                DomainEvent::AiSession(AiSessionEvent::SessionOpened {
                    session_id: session,
                    topic_id: topic,
                    owner_id: owner,
                    title: reference(301),
                    purpose: reference(302),
                    question_limit: 10,
                }),
                vec![],
            ),
            (
                DomainEvent::AiSession(AiSessionEvent::QuestionAnswered {
                    session_id: session,
                    owner_id: owner,
                    question: reference(321),
                    answer: reference(322),
                }),
                vec![
                    ContentWrite {
                        reference: reference(321),
                        body: "Explain the claim".into(),
                    },
                    ContentWrite {
                        reference: reference(322),
                        body: answer.clone(),
                    },
                ],
            ),
            (
                evidence(reference(322), vec![reference(311)], vec![claim_event]),
                vec![],
            ),
            (
                DomainEvent::AiSession(AiSessionEvent::SummaryComposed {
                    session_id: session,
                    owner_id: owner,
                    summary_id: Uuid::from_u128(323),
                    turns: vec![],
                    materials: citations,
                    output: reference(323),
                }),
                vec![ContentWrite {
                    reference: reference(323),
                    body: answer.clone(),
                }],
            ),
            (
                evidence(reference(323), vec![reference(302)], vec![]),
                vec![],
            ),
            (
                DomainEvent::AiSession(AiSessionEvent::SummaryComposed {
                    session_id: session,
                    owner_id: owner,
                    summary_id: Uuid::from_u128(324),
                    turns: vec![reference(322)],
                    materials: vec![],
                    output: reference(324),
                }),
                vec![ContentWrite {
                    reference: reference(324),
                    body: answer,
                }],
            ),
            (
                evidence(reference(324), vec![reference(322)], vec![]),
                vec![],
            ),
            (
                DomainEvent::AiSession(AiSessionEvent::InsightRecorded {
                    session_id: session,
                    owner_id: owner,
                    insight_id: Uuid::from_u128(325),
                    body: reference(326),
                }),
                vec![ContentWrite {
                    reference: reference(326),
                    body: "Human insight, not an AI derivative".into(),
                }],
            ),
        ];
        for (version, (event, content)) in events.into_iter().enumerate() {
            append(
                store.as_ref(),
                &ids,
                event,
                session,
                version as u64,
                content,
            )
            .await;
        }
        Self {
            store,
            ids,
            owner,
            recipient,
            topic,
            material,
            session,
        }
    }

    fn service(&self) -> SharingService {
        SharingService::new(self.store.clone(), self.store.clone(), self.store.clone())
    }

    fn selections(&self) -> Vec<ShareSelectionWire> {
        vec![
            ShareSelectionWire::Turn {
                session_id: self.session,
                turn_id: Uuid::from_u128(322),
            },
            ShareSelectionWire::Summary {
                session_id: self.session,
                summary_id: Uuid::from_u128(323),
            },
            ShareSelectionWire::Summary {
                session_id: self.session,
                summary_id: Uuid::from_u128(324),
            },
            ShareSelectionWire::Insight {
                session_id: self.session,
                insight_id: Uuid::from_u128(325),
            },
        ]
    }

    async fn preview(
        &self,
        items: Vec<ShareSelectionWire>,
    ) -> Result<SharingPreviewWire, SharingError> {
        self.service()
            .preview(
                self.owner,
                SharingPreviewRequestWire {
                    topic_id: self.topic,
                    items,
                    recipients: vec![self.recipient],
                },
            )
            .await
    }

    async fn publish(&self) -> Vec<Uuid> {
        let items = self.selections();
        let preview = self.preview(items.clone()).await.unwrap();
        handle_share_items(
            ideapot_application::ShareItemsPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                sessions: self.store.clone(),
                content: self.store.clone(),
                ids: &self.ids,
                clock: &FakeClock::new(1),
            },
            &principal(self.owner),
            ShareItemsWire {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                items,
                recipients: vec![self.recipient],
                expected_versions: preview.expected_versions,
            },
        )
        .await
        .unwrap()
    }

    async fn change(&self, reason: ideapot_wire::AiStaleReasonWire) {
        let event = match reason {
            ideapot_wire::AiStaleReasonWire::EvidenceRevised => {
                DomainEvent::MaterialRevised(MaterialRevised {
                    schema_version: 1,
                    material_id: self.material,
                    topic_id: self.topic,
                    version: 2,
                    body: reference(303),
                    reason: reference(304),
                    revised_by: self.owner,
                    attachment: None,
                    connector: None,
                })
            }
            ideapot_wire::AiStaleReasonWire::SourceWithdrawn => {
                DomainEvent::MaterialWithdrawn(MaterialWithdrawn {
                    schema_version: 1,
                    material_id: self.material,
                    topic_id: self.topic,
                    withdrawn_by: self.owner,
                    reason: reference(304),
                })
            }
            ideapot_wire::AiStaleReasonWire::OriginalLocationUnavailable => {
                DomainEvent::MaterialAccessLost(MaterialAccessLost {
                    schema_version: 1,
                    material_id: self.material,
                    topic_id: self.topic,
                    reported_by: self.owner,
                    reason: reference(304),
                })
            }
            ideapot_wire::AiStaleReasonWire::DependsOnStaleAnswer
            | ideapot_wire::AiStaleReasonWire::ClaimCorrected
            | ideapot_wire::AiStaleReasonWire::InvariantRevised => {
                unreachable!("this fixture creates material changes only")
            }
        };
        append(
            self.store.as_ref(),
            &self.ids,
            event,
            self.material,
            1,
            vec![
                ContentWrite {
                    reference: reference(303),
                    body: "Changed evidence body".into(),
                },
                ContentWrite {
                    reference: reference(304),
                    body: "Protected change reason".into(),
                },
            ],
        )
        .await;
    }
}

#[tokio::test]
async fn shared_ai_copies_use_actual_viewer_visibility_for_each_stale_cause() {
    use ideapot_wire::AiStaleReasonWire::*;
    for reason in [
        EvidenceRevised,
        SourceWithdrawn,
        OriginalLocationUnavailable,
    ] {
        for audience in [MaterialAudience::TopicMembers, MaterialAudience::Registrant] {
            let fixture = StaleSharingFixture::new(audience).await;
            let share_ids = fixture.publish().await;
            let before = fixture
                .service()
                .received(fixture.recipient, fixture.topic)
                .await
                .unwrap();
            let before_bytes = serde_json::to_vec(&before).unwrap();
            fixture.change(reason).await;
            let received = fixture
                .service()
                .received(fixture.recipient, fixture.topic)
                .await
                .unwrap();
            assert_eq!(
                received.len(),
                4,
                "a stale copy is historical, not retroactively revoked"
            );
            if audience == MaterialAudience::Registrant {
                assert_eq!(serde_json::to_vec(&received).unwrap(), before_bytes);
                let json = serde_json::to_string(&received).unwrap();
                for secret in [
                    "Protected evidence title",
                    "Protected change reason",
                    &fixture.material.to_string(),
                    &fixture.session.to_string(),
                ] {
                    assert!(!json.contains(secret), "{secret}");
                }
            }
            let received: Vec<_> = share_ids
                .iter()
                .map(|id| received.iter().find(|item| item.share_id == *id).unwrap())
                .collect();
            if audience == MaterialAudience::TopicMembers {
                assert_eq!(received[0].content.stale, vec![reason]);
                assert_eq!(received[1].content.stale, vec![reason]);
                assert_eq!(received[2].content.stale, vec![DependsOnStaleAnswer]);
            }
            assert!(
                received[3].content.stale.is_empty(),
                "human insights never become stale"
            );
            for item in &received {
                if let Some(answer) = &item.content.answer {
                    assert_eq!(answer.stale, item.content.stale);
                    assert_eq!(answer.evidence, vec!["Historical generated output"]);
                }
            }
            let own = fixture
                .service()
                .own_shares(fixture.owner, fixture.topic)
                .await
                .unwrap();
            let own: Vec<_> = share_ids
                .iter()
                .map(|id| own.iter().find(|item| item.share_id == *id).unwrap())
                .collect();
            assert_eq!(own[0].content.stale, vec![reason]);
            assert_eq!(own[1].content.stale, vec![reason]);
            assert_eq!(own[2].content.stale, vec![DependsOnStaleAnswer]);
            assert!(own[3].content.stale.is_empty());
            for selection in fixture.selections().into_iter().take(3) {
                assert!(matches!(
                    fixture.preview(vec![selection]).await,
                    Err(SharingError::Invalid(message)) if message.contains("stale")
                ));
            }
            assert!(fixture
                .preview(vec![fixture.selections()[3].clone()])
                .await
                .is_ok());
        }
    }
}

#[tokio::test]
async fn forged_stale_qa_and_summary_selections_are_rejected_at_commit() {
    let fixture = StaleSharingFixture::new(MaterialAudience::TopicMembers).await;
    fixture
        .change(ideapot_wire::AiStaleReasonWire::EvidenceRevised)
        .await;
    let mut legacy = fixture
        .store
        .session_content(fixture.session)
        .await
        .unwrap()
        .unwrap();
    for turn in &mut legacy.turns {
        turn.provenance = None;
    }
    for summary in &mut legacy.summaries {
        summary.provenance = None;
    }
    let permissive_preview = SharingService::new(
        fixture.store.clone(),
        Arc::new(Sessions(fixture.store.clone(), Some(legacy))),
        fixture.store.clone(),
    );
    for selection in fixture.selections().into_iter().take(3) {
        // Produce a syntactically valid, current token without trusting its
        // client's assertion that a generated selection is still usable.
        let items = vec![selection];
        let preview = permissive_preview
            .preview(
                fixture.owner,
                SharingPreviewRequestWire {
                    topic_id: fixture.topic,
                    items: items.clone(),
                    recipients: vec![fixture.recipient],
                },
            )
            .await
            .unwrap();
        let count = fixture.store.event_count();
        assert!(matches!(
            handle_share_items(
                ideapot_application::ShareItemsPorts {
                    commit: fixture.store.as_ref(),
                    reads: fixture.store.clone(),
                    sessions: fixture.store.clone(),
                    content: fixture.store.clone(),
                    ids: &fixture.ids,
                    clock: &FakeClock::new(1),
                },
                &principal(fixture.owner),
                ShareItemsWire {
                    command_id: fixture.ids.next_uuid(),
                    topic_id: fixture.topic,
                    items,
                    recipients: vec![fixture.recipient],
                    expected_versions: preview.expected_versions,
                },
            )
            .await,
            Err(SharingError::Invalid(message)) if message.contains("stale")
        ));
        assert_eq!(fixture.store.event_count(), count);
    }
}

struct ChangeOnSecondSnapshot {
    fixture: Arc<StaleSharingFixture>,
    reads: std::sync::atomic::AtomicUsize,
}
#[async_trait]
impl WorkbenchReadPort for ChangeOnSecondSnapshot {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        if self.reads.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 1 {
            self.fixture
                .change(ideapot_wire::AiStaleReasonWire::EvidenceRevised)
                .await;
        }
        self.fixture.store.workbench_snapshot(topic_id).await
    }
}

#[tokio::test]
async fn received_copy_rechecks_stale_and_hidden_causes_after_content_reads() {
    use ideapot_wire::AiStaleReasonWire::*;
    for audience in [MaterialAudience::TopicMembers, MaterialAudience::Registrant] {
        let fixture = Arc::new(StaleSharingFixture::new(audience).await);
        let share_ids = fixture.publish().await;
        let before = fixture
            .service()
            .received(fixture.recipient, fixture.topic)
            .await
            .unwrap();
        let racing = SharingService::new(
            Arc::new(ChangeOnSecondSnapshot {
                fixture: fixture.clone(),
                reads: std::sync::atomic::AtomicUsize::new(0),
            }),
            fixture.store.clone(),
            fixture.store.clone(),
        );
        let received = racing
            .received(fixture.recipient, fixture.topic)
            .await
            .unwrap();
        if audience == MaterialAudience::Registrant {
            assert_eq!(
                serde_json::to_vec(&received).unwrap(),
                serde_json::to_vec(&before).unwrap()
            );
        } else {
            let turn = received
                .iter()
                .find(|item| item.share_id == share_ids[0])
                .unwrap();
            assert_eq!(turn.content.stale, vec![EvidenceRevised]);
            assert_eq!(
                turn.content.answer.as_ref().unwrap().stale,
                vec![EvidenceRevised]
            );
            let summary = received
                .iter()
                .find(|item| item.share_id == share_ids[2])
                .unwrap();
            assert_eq!(summary.content.stale, vec![DependsOnStaleAnswer]);
        }
    }
}

#[tokio::test]
async fn sharing_preview_commit_and_own_read_conflict_on_visible_source_races() {
    for boundary in 0..3 {
        let fixture = Arc::new(StaleSharingFixture::new(MaterialAudience::TopicMembers).await);
        fixture.publish().await;
        let items = vec![fixture.selections()[0].clone()];
        let preview = fixture.preview(items.clone()).await.unwrap();
        let reads = Arc::new(ChangeOnSecondSnapshot {
            fixture: fixture.clone(),
            reads: std::sync::atomic::AtomicUsize::new(0),
        });
        let service =
            SharingService::new(reads.clone(), fixture.store.clone(), fixture.store.clone());
        let count = fixture.store.event_count();
        match boundary {
            0 => assert_eq!(
                service
                    .preview(
                        fixture.owner,
                        SharingPreviewRequestWire {
                            topic_id: fixture.topic,
                            items,
                            recipients: vec![fixture.recipient],
                        },
                    )
                    .await,
                Err(SharingError::Conflict)
            ),
            1 => assert_eq!(
                handle_share_items(
                    ideapot_application::ShareItemsPorts {
                        commit: fixture.store.as_ref(),
                        reads,
                        sessions: fixture.store.clone(),
                        content: fixture.store.clone(),
                        ids: &fixture.ids,
                        clock: &FakeClock::new(1),
                    },
                    &principal(fixture.owner),
                    ShareItemsWire {
                        command_id: fixture.ids.next_uuid(),
                        topic_id: fixture.topic,
                        items,
                        recipients: vec![fixture.recipient],
                        expected_versions: preview.expected_versions,
                    },
                )
                .await,
                Err(SharingError::Conflict)
            ),
            _ => assert_eq!(
                service.own_shares(fixture.owner, fixture.topic).await,
                Err(SharingError::Conflict)
            ),
        }
        assert_eq!(
            fixture.store.event_count(),
            count + 1,
            "only the raced source change is committed"
        );
    }
}

#[tokio::test]
async fn hidden_source_changes_do_not_change_another_members_preview_or_commit_guards() {
    let fixture = StaleSharingFixture::new(MaterialAudience::Registrant).await;
    let session = Uuid::from_u128(400);
    append(
        fixture.store.as_ref(),
        &fixture.ids,
        DomainEvent::AiSession(AiSessionEvent::SessionOpened {
            session_id: session,
            topic_id: fixture.topic,
            owner_id: fixture.recipient,
            title: reference(301),
            purpose: reference(302),
            question_limit: 10,
        }),
        session,
        0,
        vec![],
    )
    .await;
    append(
        fixture.store.as_ref(),
        &fixture.ids,
        DomainEvent::AiSession(AiSessionEvent::InsightRecorded {
            session_id: session,
            owner_id: fixture.recipient,
            insight_id: Uuid::from_u128(401),
            body: reference(402),
        }),
        session,
        1,
        vec![ContentWrite {
            reference: reference(402),
            body: "Recipient's independent human insight".into(),
        }],
    )
    .await;
    let request = SharingPreviewRequestWire {
        topic_id: fixture.topic,
        items: vec![ShareSelectionWire::Insight {
            session_id: session,
            insight_id: Uuid::from_u128(401),
        }],
        recipients: vec![fixture.owner],
    };
    let before = fixture
        .service()
        .preview(fixture.recipient, request.clone())
        .await
        .unwrap();
    fixture
        .change(ideapot_wire::AiStaleReasonWire::EvidenceRevised)
        .await;
    let after = fixture
        .service()
        .preview(fixture.recipient, request.clone())
        .await
        .unwrap();
    assert_eq!(
        serde_json::to_vec(&after).unwrap(),
        serde_json::to_vec(&before).unwrap()
    );
    handle_share_items(
        ideapot_application::ShareItemsPorts {
            commit: fixture.store.as_ref(),
            reads: fixture.store.clone(),
            sessions: fixture.store.clone(),
            content: fixture.store.clone(),
            ids: &fixture.ids,
            clock: &FakeClock::new(1),
        },
        &principal(fixture.recipient),
        ShareItemsWire {
            command_id: fixture.ids.next_uuid(),
            topic_id: fixture.topic,
            items: request.items,
            recipients: request.recipients,
            expected_versions: before.expected_versions,
        },
    )
    .await
    .expect("a hidden source revision must not invalidate an unrelated member's preview");
}

#[tokio::test]
async fn active_source_grants_authorize_private_stale_reasons_on_received_copies() {
    use ideapot_wire::AiStaleReasonWire::*;
    for reason in [
        EvidenceRevised,
        SourceWithdrawn,
        OriginalLocationUnavailable,
    ] {
        let fixture = StaleSharingFixture::new(MaterialAudience::Registrant).await;
        let share_ids = fixture.publish().await;
        let grant_id = Uuid::from_u128(500);
        append(
            fixture.store.as_ref(),
            &fixture.ids,
            DomainEvent::ItemShared(ItemShared {
                schema_version: 1,
                share_id: grant_id,
                topic_id: fixture.topic,
                sharer: fixture.owner,
                recipients: vec![fixture.recipient],
                item: SharedItem::Material {
                    material_id: fixture.material,
                },
            }),
            grant_id,
            0,
            vec![],
        )
        .await;
        fixture.change(reason).await;
        let received = fixture
            .service()
            .received(fixture.recipient, fixture.topic)
            .await
            .unwrap();
        for id in &share_ids[..2] {
            let item = received.iter().find(|item| item.share_id == *id).unwrap();
            assert_eq!(item.content.stale, vec![reason]);
        }
        let dependent = received
            .iter()
            .find(|item| item.share_id == share_ids[2])
            .unwrap();
        assert_eq!(dependent.content.stale, vec![DependsOnStaleAnswer]);
        handle_stop_sharing(
            ideapot_application::StopSharingPorts {
                commit: fixture.store.as_ref(),
                reads: fixture.store.clone(),
                ids: &fixture.ids,
                clock: &FakeClock::new(1),
            },
            &principal(fixture.owner),
            StopSharingWire {
                command_id: fixture.ids.next_uuid(),
                topic_id: fixture.topic,
                share_id: grant_id,
            },
        )
        .await
        .unwrap();
        let after = fixture
            .service()
            .received(fixture.recipient, fixture.topic)
            .await
            .unwrap();
        assert_eq!(
            after.len(),
            4,
            "stopping source access does not revoke the owner's derivative copy"
        );
        assert!(after.iter().all(|item| item.content.stale.is_empty()));
        assert!(after.iter().all(|item| item.content.inputs.is_empty()));
    }
}

async fn member_derivative_selection(
    fixture: &StaleSharingFixture,
    summary: bool,
) -> ShareSelectionWire {
    let session = Uuid::from_u128(700);
    let topic = fixture
        .store
        .topic_content(fixture.topic)
        .await
        .unwrap()
        .unwrap();
    let claim_event = fixture.store.events().iter().find_map(|record| {
        matches!(&record.event, DomainEvent::ClaimRecorded(claim) if claim.claim_id == Uuid::from_u128(310))
            .then_some(record.header.event_id)
    }).unwrap();
    let output = fixture.store.content(&reference(322)).unwrap();
    let evidence = |output_id, used_content, used_event_ids| {
        DomainEvent::AiSession(AiSessionEvent::EvidenceUsed {
            output_id,
            purpose: "sharing-test".into(),
            facilitation_mode: None,
            recipient_id: fixture.recipient,
            model_id: "test-model".into(),
            assembly_version: "recorded-lineage".into(),
            used_content,
            used_event_ids,
            authorization_position: 1,
            excluded_count: 0,
            excluded_reason: String::new(),
        })
    };
    let events = [
        (
            DomainEvent::AiSession(AiSessionEvent::SessionOpened {
                session_id: session,
                topic_id: fixture.topic,
                owner_id: fixture.recipient,
                title: topic.title,
                purpose: topic.purpose,
                question_limit: 10,
            }),
            vec![],
        ),
        (
            DomainEvent::AiSession(AiSessionEvent::QuestionAnswered {
                session_id: session,
                owner_id: fixture.recipient,
                question: reference(701),
                answer: reference(702),
            }),
            vec![
                ContentWrite {
                    reference: reference(701),
                    body: "Member's question".into(),
                },
                ContentWrite {
                    reference: reference(702),
                    body: output.clone(),
                },
            ],
        ),
        (
            evidence(reference(702), vec![reference(311)], vec![claim_event]),
            vec![],
        ),
        (
            DomainEvent::AiSession(AiSessionEvent::SummaryComposed {
                session_id: session,
                owner_id: fixture.recipient,
                summary_id: Uuid::from_u128(703),
                turns: vec![reference(702)],
                materials: vec![],
                output: reference(703),
            }),
            vec![ContentWrite {
                reference: reference(703),
                body: output,
            }],
        ),
        (
            evidence(reference(703), vec![reference(702)], vec![]),
            vec![],
        ),
    ];
    for (version, (event, writes)) in events.into_iter().enumerate() {
        append(
            fixture.store.as_ref(),
            &fixture.ids,
            event,
            session,
            version as u64,
            writes,
        )
        .await;
    }
    if summary {
        ShareSelectionWire::Summary {
            session_id: session,
            summary_id: Uuid::from_u128(703),
        }
    } else {
        ShareSelectionWire::Turn {
            session_id: session,
            turn_id: Uuid::from_u128(702),
        }
    }
}

#[tokio::test]
async fn material_grant_after_final_snapshot_conflicts_but_hidden_revision_does_not() {
    use ideapot_application::testkit::conformance::persistence::CommitStage;
    for summary in [false, true] {
        for grant in [false, true] {
            let fixture = Arc::new(StaleSharingFixture::new(MaterialAudience::Registrant).await);
            let selection = member_derivative_selection(&fixture, summary).await;
            fixture
                .change(ideapot_wire::AiStaleReasonWire::EvidenceRevised)
                .await;
            let items = vec![selection];
            let preview = fixture
                .service()
                .preview(
                    fixture.recipient,
                    SharingPreviewRequestWire {
                        topic_id: fixture.topic,
                        items: items.clone(),
                        recipients: vec![fixture.owner],
                    },
                )
                .await
                .unwrap();
            let request = ShareItemsWire {
                command_id: fixture.ids.next_uuid(),
                topic_id: fixture.topic,
                items,
                recipients: vec![fixture.owner],
                expected_versions: preview.expected_versions,
            };
            // This hook is reached only after select(), blocks(), and the final
            // stable() snapshot, before the transaction's atomic guard check.
            let hold = fixture
                .store
                .hold_next_commit_at(CommitStage::TransactionCommit);
            let pending_fixture = fixture.clone();
            let pending_request = request.clone();
            let pending = tokio::spawn(async move {
                handle_share_items(
                    ideapot_application::ShareItemsPorts {
                        commit: pending_fixture.store.as_ref(),
                        reads: pending_fixture.store.clone(),
                        sessions: pending_fixture.store.clone(),
                        content: pending_fixture.store.clone(),
                        ids: &pending_fixture.ids,
                        clock: &FakeClock::new(1),
                    },
                    &principal(pending_fixture.recipient),
                    pending_request,
                )
                .await
            });
            hold.wait_held().await;
            if grant {
                let share_id = fixture.ids.next_uuid();
                append(
                    fixture.store.as_ref(),
                    &fixture.ids,
                    DomainEvent::ItemShared(ItemShared {
                        schema_version: 1,
                        share_id,
                        topic_id: fixture.topic,
                        sharer: fixture.owner,
                        recipients: vec![fixture.recipient],
                        item: SharedItem::Material {
                            material_id: fixture.material,
                        },
                    }),
                    share_id,
                    0,
                    vec![],
                )
                .await;
            } else {
                append(
                    fixture.store.as_ref(),
                    &fixture.ids,
                    DomainEvent::MaterialRevised(MaterialRevised {
                        schema_version: 1,
                        material_id: fixture.material,
                        topic_id: fixture.topic,
                        version: 3,
                        body: reference(305),
                        reason: reference(306),
                        revised_by: fixture.owner,
                        attachment: None,
                        connector: None,
                    }),
                    fixture.material,
                    2,
                    vec![
                        ContentWrite {
                            reference: reference(305),
                            body: "Still hidden evidence v3".into(),
                        },
                        ContentWrite {
                            reference: reference(306),
                            body: "Still hidden reason".into(),
                        },
                    ],
                )
                .await;
            }
            let before_commit = fixture.store.event_count();
            hold.release();
            let result = pending.await.unwrap();
            if grant {
                assert_eq!(result, Err(SharingError::Conflict));
                assert_eq!(
                    fixture.store.event_count(),
                    before_commit,
                    "no stale publication committed"
                );
                assert!(fixture
                    .service()
                    .received(fixture.owner, fixture.topic)
                    .await
                    .unwrap()
                    .is_empty());
                let retry = handle_share_items(
                    ideapot_application::ShareItemsPorts {
                        commit: fixture.store.as_ref(),
                        reads: fixture.store.clone(),
                        sessions: fixture.store.clone(),
                        content: fixture.store.clone(),
                        ids: &fixture.ids,
                        clock: &FakeClock::new(1),
                    },
                    &principal(fixture.recipient),
                    request,
                )
                .await;
                assert!(
                    matches!(
                        retry,
                        Err(SharingError::Conflict) | Err(SharingError::Invalid(_))
                    ),
                    "no success receipt survives the rejected transaction"
                );
            } else {
                assert_eq!(result.as_ref().map(Vec::len), Ok(1));
                assert_eq!(fixture.store.event_count(), before_commit + 1);
            }
        }
    }
}

#[tokio::test]
async fn online_material_cannot_be_selected_for_sharing() {
    let store = Arc::new(MemoryCommitPort::default());
    let ids = FakeId::new(100, 1000);
    let clock = FakeClock::new(1);
    let owner = Uuid::from_u128(1);
    let recipient = Uuid::from_u128(2);
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        &clock,
        &principal(owner),
        OpenTopicRequest {
            command_id: ids.next_uuid(),
            title: "Topic".into(),
            purpose: "Purpose".into(),
        },
    )
    .await
    .unwrap()
    .topic_id;
    handle_membership(
        store.as_ref(),
        store.clone(),
        &ids,
        &clock,
        &principal(owner),
        MembershipRequest {
            command_id: ids.next_uuid(),
            topic_id: topic,
            member_id: recipient,
            action: MembershipAction::Admit,
        },
    )
    .await
    .unwrap();
    let material = Uuid::from_u128(30);
    let grant = ideapot_application::testkit::connector_stub::seed_connector_scope(
        store.as_ref(),
        store.as_ref(),
        topic,
        "fake-docs",
        "http://connector-fake:8090",
        "/",
    )
    .await;
    append(
        store.as_ref(),
        &ids,
        DomainEvent::MaterialRegistered(MaterialRegistered {
            schema_version: 1,
            material_id: material,
            topic_id: topic,
            title: reference(31),
            body: reference(32),
            original_location: Some(reference(33)),
            source_revision: Some(reference(34)),
            authored_at_micros: None,
            audience: MaterialAudience::Registrant,
            registered_by: owner,
            attachment: None,
            offline: None,
            connector: Some(ConnectorSource {
                kind: ConnectorKind::Web,
                connection: "fake-docs".into(),
                provider: reference(35),
                boundary: SourceBoundary::ConnectionInternal,
                collected_at_micros: 1_700_000_000_000_000,
                version: Some(ConnectorVersion::ETag),
                format: Some(OnlineFormat::Markdown),
                body_sha256: Some(ContentDigest::of(b"Online text")),
                issue: None,
                revision: None,
                grant: Some(grant),
            }),
        }),
        material,
        0,
        vec![
            ContentWrite {
                reference: reference(31),
                body: "Online doc".into(),
            },
            ContentWrite {
                reference: reference(32),
                body: "Online text".into(),
            },
            ContentWrite {
                reference: reference(33),
                body: "http://connector-fake:8090/docs/tracer.md".into(),
            },
            ContentWrite {
                reference: reference(34),
                body: "\"v1\"".into(),
            },
            ContentWrite {
                reference: reference(35),
                body: "Fake team docs".into(),
            },
        ],
    )
    .await;
    let sessions = Arc::new(Sessions(store.clone(), None));
    let service = SharingService::new(store.clone(), sessions.clone(), store.clone());
    let items = vec![ShareSelectionWire::Material {
        material_id: material,
    }];
    let refused = Err(SharingError::Invalid(
        "Online material cannot be shared yet.".into(),
    ));
    assert_eq!(
        service
            .preview(
                owner,
                SharingPreviewRequestWire {
                    topic_id: topic,
                    items: items.clone(),
                    recipients: vec![recipient],
                },
            )
            .await
            .map(|_| ()),
        refused
    );
    let before = store.event_count();
    assert_eq!(
        handle_share_items(
            ideapot_application::ShareItemsPorts {
                commit: store.as_ref(),
                reads: store.clone(),
                sessions: sessions.clone(),
                content: store.clone(),
                ids: &ids,
                clock: &clock,
            },
            &principal(owner),
            ShareItemsWire {
                command_id: ids.next_uuid(),
                topic_id: topic,
                items,
                recipients: vec![recipient],
                expected_versions: Vec::new(),
            },
        )
        .await
        .map(|_| ()),
        // No preview of an online material exists to name a valid token.
        Err(SharingError::Conflict)
    );
    assert_eq!(store.event_count(), before, "nothing was shared");
    assert!(service.received(recipient, topic).await.unwrap().is_empty());
}

/// A Markdown material shared with a member that later received a revision
/// carrying an online source contradicts its registration: both sharing reads
/// (received and own) fail closed instead of rendering the current body.
#[tokio::test]
async fn a_shared_material_with_a_contradicting_revision_is_unavailable_on_both_sharing_reads() {
    let store = Arc::new(MemoryCommitPort::default());
    let ids = FakeId::new(300, 3000);
    let clock = FakeClock::new(1);
    let owner = Uuid::from_u128(1);
    let recipient = Uuid::from_u128(2);
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        &clock,
        &principal(owner),
        OpenTopicRequest {
            command_id: ids.next_uuid(),
            title: "Topic".into(),
            purpose: "Purpose".into(),
        },
    )
    .await
    .unwrap()
    .topic_id;
    handle_membership(
        store.as_ref(),
        store.clone(),
        &ids,
        &clock,
        &principal(owner),
        MembershipRequest {
            command_id: ids.next_uuid(),
            topic_id: topic,
            member_id: recipient,
            action: MembershipAction::Admit,
        },
    )
    .await
    .unwrap();
    let material = Uuid::from_u128(80);
    append(
        store.as_ref(),
        &ids,
        DomainEvent::MaterialRegistered(MaterialRegistered {
            schema_version: 1,
            material_id: material,
            topic_id: topic,
            title: reference(81),
            body: reference(82),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            audience: MaterialAudience::Registrant,
            registered_by: owner,
            attachment: None,
            offline: None,
            connector: None,
        }),
        material,
        0,
        vec![
            ContentWrite {
                reference: reference(81),
                body: "Memo".into(),
            },
            ContentWrite {
                reference: reference(82),
                body: "Original text".into(),
            },
        ],
    )
    .await;
    let sessions = Arc::new(Sessions(store.clone(), None));
    let items = vec![ShareSelectionWire::Material {
        material_id: material,
    }];
    let service = || SharingService::new(store.clone(), sessions.clone(), store.clone());
    let preview = service()
        .preview(
            owner,
            SharingPreviewRequestWire {
                topic_id: topic,
                items: items.clone(),
                recipients: vec![recipient],
            },
        )
        .await
        .unwrap();
    handle_share_items(
        ideapot_application::ShareItemsPorts {
            commit: store.as_ref(),
            reads: store.clone(),
            sessions: sessions.clone(),
            content: store.clone(),
            ids: &ids,
            clock: &clock,
        },
        &principal(owner),
        ShareItemsWire {
            command_id: ids.next_uuid(),
            topic_id: topic,
            items,
            recipients: vec![recipient],
            expected_versions: preview.expected_versions,
        },
    )
    .await
    .unwrap();
    // Healthy before the contradicting revision.
    assert_eq!(service().received(recipient, topic).await.unwrap().len(), 1);
    assert_eq!(service().own_shares(owner, topic).await.unwrap().len(), 1);
    append(
        store.as_ref(),
        &ids,
        DomainEvent::MaterialRevised(MaterialRevised {
            schema_version: 1,
            material_id: material,
            topic_id: topic,
            version: 2,
            body: reference(83),
            reason: reference(84),
            revised_by: owner,
            attachment: None,
            connector: Some(ConnectorSource {
                kind: ConnectorKind::Web,
                connection: "fake-docs".into(),
                provider: reference(85),
                boundary: SourceBoundary::ConnectionInternal,
                collected_at_micros: 1_700_000_000_000_000,
                version: Some(ConnectorVersion::ETag),
                format: Some(OnlineFormat::Markdown),
                body_sha256: Some(ContentDigest::of(b"online")),
                issue: None,
                revision: Some(reference(86)),
                grant: None,
            }),
        }),
        material,
        1,
        vec![
            ContentWrite {
                reference: reference(83),
                body: "Online text".into(),
            },
            ContentWrite {
                reference: reference(84),
                body: "because".into(),
            },
            ContentWrite {
                reference: reference(85),
                body: "Fake team docs".into(),
            },
            ContentWrite {
                reference: reference(86),
                body: "\"v2\"".into(),
            },
        ],
    )
    .await;
    assert_eq!(
        service().received(recipient, topic).await.map(|_| ()),
        Err(SharingError::Unavailable)
    );
    assert_eq!(
        service().own_shares(owner, topic).await.map(|_| ()),
        Err(SharingError::Unavailable)
    );
}
