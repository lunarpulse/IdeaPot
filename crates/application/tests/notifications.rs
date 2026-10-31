// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Delivery decisions use authoritative metadata, not protected content reads.
use ideapot_application::{
    canonicalize,
    ports::{realtime::SequencedEvent, WorkbenchSnapshot},
    services::access::NotificationDecision as N,
    testkit::notification_reads::NotificationReads,
    AccessService, Actor, ActorKind, AiSessionEvent, AiSessionState, CommentAdded,
    CommentVisibility, ContentRef, DataProcessingApproved, DomainEvent, EventHeader,
    LedgerPosition, MaterialAudience, MaterialRegistered, RecordedDomainEvent, TopicAccessFacts,
    TopicAccessSnapshot, TopicMemberAdmitted, TopicMemberRemoved, Uuid,
};
use std::{
    collections::BTreeMap,
    sync::{atomic::Ordering, Arc},
};

fn sequenced(position: u64, stream: Uuid, event: DomainEvent) -> SequencedEvent {
    SequencedEvent {
        cursor: LedgerPosition(position),
        stream_version: 1,
        recorded: RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id: Uuid::from_u128(u128::from(position)),
                causation_id: Uuid::from_u128(0xdead),
                correlation_id: Uuid::from_u128(0xdead),
                recorded_at: 0,
                actor: Actor {
                    kind: ActorKind::Human,
                    id: Uuid::from_u128(1).to_string(),
                },
                stream_id: stream,
                payload: canonicalize(&event),
            },
            event,
        },
    }
}

#[tokio::test]
async fn a_page_groups_current_facts_and_never_loads_private_session_or_material_bodies() {
    let owner = Uuid::from_u128(1);
    let principal = Uuid::from_u128(2);
    let related = Uuid::from_u128(3);
    let topic = Uuid::from_u128(100);
    let session = Uuid::from_u128(400);
    let other_session = Uuid::from_u128(401);
    let reference = ContentRef {
        content_id: Uuid::from_u128(900),
        version: 1,
    };
    let material = MaterialRegistered {
        schema_version: 1,
        material_id: Uuid::from_u128(201),
        topic_id: topic,
        title: reference.clone(),
        body: reference.clone(),
        original_location: None,
        source_revision: None,
        authored_at_micros: None,
        audience: MaterialAudience::Registrant,
        registered_by: owner,
        attachment: None,
        offline: None,
    };
    let mut public = material.clone();
    public.material_id = Uuid::from_u128(202);
    public.audience = MaterialAudience::TopicMembers;
    let mut page = vec![
        sequenced(
            1,
            topic,
            DomainEvent::TopicMemberAdmitted(TopicMemberAdmitted {
                schema_version: 1,
                topic_id: topic,
                member_id: principal,
            }),
        ),
        sequenced(
            2,
            material.material_id,
            DomainEvent::MaterialRegistered(material),
        ),
        sequenced(
            3,
            public.material_id,
            DomainEvent::MaterialRegistered(public),
        ),
        sequenced(
            4,
            session,
            DomainEvent::AiSession(AiSessionEvent::QuestionBudgetExhausted {
                session_id: session,
            }),
        ),
        sequenced(
            5,
            other_session,
            DomainEvent::AiSession(AiSessionEvent::QuestionBudgetExhausted {
                session_id: other_session,
            }),
        ),
        sequenced(
            6,
            Uuid::from_u128(402),
            DomainEvent::AiSession(AiSessionEvent::QuestionBudgetExhausted {
                session_id: Uuid::from_u128(402),
            }),
        ),
        sequenced(
            7,
            Uuid::from_u128(500),
            DomainEvent::DataProcessingApproved(DataProcessingApproved {
                provider: "provider".into(),
                model_id: "model".into(),
                purpose: "purpose".into(),
                store_responses: false,
                hosted_tools: vec![],
                approver_id: owner,
                approved_topic_ids: vec![topic],
            }),
        ),
        sequenced(
            8,
            Uuid::from_u128(501),
            DomainEvent::CommentAdded(CommentAdded {
                comment_id: 1,
                author_id: owner.to_string(),
                body: "legacy private payload".into(),
                reputation_score: Default::default(),
                parent_id: None,
                visibility: CommentVisibility::Public,
            }),
        ),
    ];
    let reads = Arc::new(NotificationReads::default());
    reads.topics.lock().insert(
        topic,
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: topic,
                    members: [owner, principal].into(),
                    related: [related].into(),
                    version: 1,
                },
                authorization_position: LedgerPosition(8),
            },
            events: page.iter().map(|event| event.recorded.clone()).collect(),
            handles: BTreeMap::new(),
            artifact_streams: BTreeMap::new(),
        },
    );
    for (session_id, owner_id) in [(session, principal), (other_session, owner)] {
        reads.sessions.lock().insert(
            session_id,
            (
                AiSessionState {
                    session_id,
                    topic_id: topic,
                    owner_id,
                    title: reference.clone(),
                    purpose: reference.clone(),
                    question_limit: 1,
                    questions_used: 1,
                    exhausted: true,
                    resumed: false,
                },
                5,
            ),
        );
    }
    let access = AccessService::new(reads.clone());
    assert_eq!(
        access.notifications(principal, &page).await.unwrap(),
        vec![
            Some((N::Topic, topic)),
            None,
            Some((N::Material, topic)),
            Some((N::AiSession, topic)),
            None,
            None,
            None,
            None,
        ]
    );
    assert_eq!(reads.workbench_reads.load(Ordering::Relaxed), 1);
    assert!(access
        .notifications(related, &page)
        .await
        .unwrap()
        .iter()
        .all(Option::is_none));
    // A historical admission cannot re-grant access when replay is evaluated
    // after removal. Only the removed principal's identifier-free recheck remains.
    reads
        .topics
        .lock()
        .get_mut(&topic)
        .unwrap()
        .access
        .facts
        .members
        .remove(&principal);
    page.push(sequenced(
        9,
        topic,
        DomainEvent::TopicMemberRemoved(TopicMemberRemoved {
            schema_version: 1,
            topic_id: topic,
            member_id: principal,
        }),
    ));
    let revoked = access.notifications(principal, &page).await.unwrap();
    assert!(revoked[..8].iter().all(Option::is_none));
    assert_eq!(revoked[8], Some((N::AccessRecheck, topic)));
    assert_eq!(reads.workbench_reads.load(Ordering::Relaxed), 3);
}

#[tokio::test]
async fn expert_request_dispatch_notifies_owner_and_current_recipient_only() {
    let owner = Uuid::from_u128(1);
    let recipient = Uuid::from_u128(2);
    let other_member = Uuid::from_u128(3);
    let topic = Uuid::from_u128(100);
    let session = Uuid::from_u128(400);
    let reference = ContentRef {
        content_id: Uuid::from_u128(900),
        version: 1,
    };
    let page = vec![
        sequenced(
            1,
            session,
            DomainEvent::AiSession(AiSessionEvent::ExpertRequestRecorded {
                session_id: session,
                owner_id: owner,
                request_id: Uuid::from_u128(700),
                topic_id: topic,
                recipient_id: recipient,
                question: reference.clone(),
                reason: reference.clone(),
                scope: ideapot_application::ExpertRequestScope::Recipient,
                context_topic_version: 1,
                source_turn_id: Uuid::from_u128(701),
            }),
        ),
        sequenced(
            2,
            session,
            DomainEvent::AiSession(AiSessionEvent::ExpertRequestDispatched {
                session_id: session,
                request_id: Uuid::from_u128(700),
            }),
        ),
    ];
    let reads = Arc::new(NotificationReads::default());
    reads.topics.lock().insert(
        topic,
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: topic,
                    members: [owner, recipient, other_member].into(),
                    related: [recipient].into(),
                    version: 1,
                },
                authorization_position: LedgerPosition(2),
            },
            events: page.iter().map(|event| event.recorded.clone()).collect(),
            handles: BTreeMap::new(),
            artifact_streams: BTreeMap::new(),
        },
    );
    reads.sessions.lock().insert(
        session,
        (
            AiSessionState {
                session_id: session,
                topic_id: topic,
                owner_id: owner,
                title: reference.clone(),
                purpose: reference,
                question_limit: 4,
                questions_used: 2,
                exhausted: false,
                resumed: false,
            },
            2,
        ),
    );
    reads
        .expert_recipients
        .lock()
        .insert((session, Uuid::from_u128(700)), recipient);
    let access = AccessService::new(reads.clone());
    // `NotificationReads::session_content` is `Denied`: no path reads a request body.
    assert_eq!(
        access.notifications(owner, &page).await.unwrap(),
        vec![Some((N::AiSession, topic)), Some((N::AiSession, topic))]
    );
    assert_eq!(
        access.notifications(recipient, &page).await.unwrap(),
        vec![None, Some((N::ExpertRequest, topic))]
    );
    assert_eq!(
        access.notifications(other_member, &page).await.unwrap(),
        vec![None, None]
    );
    // A recipient who is no longer a related member hears nothing at replay time.
    reads
        .topics
        .lock()
        .get_mut(&topic)
        .unwrap()
        .access
        .facts
        .related
        .remove(&recipient);
    assert_eq!(
        access.notifications(recipient, &page).await.unwrap(),
        vec![None, None]
    );
    // The owner's own notification does not depend on the recipient.
    assert_eq!(
        access.notifications(owner, &page).await.unwrap(),
        vec![Some((N::AiSession, topic)), Some((N::AiSession, topic))]
    );
}
