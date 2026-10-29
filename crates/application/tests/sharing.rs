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
    ) -> Result<Option<(DataProcessingApproved, LedgerPosition)>, PortError> {
        Ok(None)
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
                self.store.as_ref(),
                self.store.clone(),
                &FakeId::new(90000, 90000),
                &FakeClock::new(1),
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
        store.as_ref(),
        store.clone(),
        sessions.clone(),
        store.clone(),
        &ids,
        &clock,
        &principal(owner),
        request.clone(),
    )
    .await
    .unwrap();
    assert_eq!(
        handle_share_items(
            store.as_ref(),
            store.clone(),
            sessions.clone(),
            store.clone(),
            &ids,
            &clock,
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
            store.as_ref(),
            store.clone(),
            sessions.clone(),
            store.clone(),
            &ids,
            &clock,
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
            store.as_ref(),
            store.clone(),
            sessions.clone(),
            store.clone(),
            &ids,
            &clock,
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
            store.as_ref(),
            store.clone(),
            &ids,
            &clock,
            &principal(recipient),
            stop.clone()
        )
        .await,
        Err(SharingError::Denied)
    );
    handle_stop_sharing(
        store.as_ref(),
        store.clone(),
        &ids,
        &clock,
        &principal(owner),
        stop.clone(),
    )
    .await
    .unwrap();
    handle_stop_sharing(
        store.as_ref(),
        store.clone(),
        &ids,
        &clock,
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
        evidence: vec!["Derived protected output".into()],
        hypotheses: vec![],
        unknowns: vec![],
        follow_up: None,
        inaccessible_evidence_count: 0,
        partial_perspective: Default::default(),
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
            state: state.unwrap(),
            version: 2,
            authorization_position: LedgerPosition(1),
            turns: vec![],
            insights: vec![],
            summaries: vec![SessionSummary {
                summary_id: output.content_id,
                turns: vec![],
                materials: vec![MaterialCitation {
                    material_id: material,
                    version: 1,
                }],
                output,
            }],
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
            store.as_ref(),
            store.clone(),
            sessions.clone(),
            store.clone(),
            &ids,
            &clock,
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
        store.as_ref(),
        store.clone(),
        sessions.clone(),
        store.clone(),
        &ids,
        &clock,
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
        store.as_ref(),
        store.clone(),
        &ids,
        &clock,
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
            audience: MaterialAudience::TopicMembers,
            registered_by: owner,
            attachment: offline
                .is_none()
                .then(|| original(33, ExtractionState::Extracted)),
            offline: offline.map(|kind| OfflineRecord {
                kind,
                participation_context: reference(37),
            }),
        }),
        material,
        0,
        vec![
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
            })
            .unwrap(),
        }],
    )
    .await;
    let sessions = Arc::new(Sessions(
        store.clone(),
        Some(AiSessionView {
            state: state.unwrap(),
            version: 2,
            authorization_position: LedgerPosition(1),
            turns: vec![],
            insights: vec![],
            summaries: vec![SessionSummary {
                summary_id: output.content_id,
                turns: vec![],
                materials: cited,
                output: output.clone(),
            }],
        }),
    ));
    if let Some(lost) = availability_loss {
        use ideapot_wire::workbench::{WorkbenchActionWire, WorkbenchCommandWire};
        handle_workbench(
            store.as_ref(),
            store.clone(),
            store.clone(),
            &testkit::blob_memory::MemoryBlobStore::new(),
            store.as_ref(),
            &testkit::extraction_stub::StubExtractionPort::new(),
            &ids,
            &clock,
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
        store.as_ref(),
        store.clone(),
        sessions,
        store.clone(),
        &ids,
        &clock,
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
        store.as_ref(),
        store.clone(),
        sessions.clone(),
        store.clone(),
        &ids,
        &clock,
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
