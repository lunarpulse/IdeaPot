// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Delivery decisions use authoritative metadata, not protected content reads.
use ideapot_application::{
    agreement::decision_stream_id,
    canonicalize, execution_stream_id, official_stream_id,
    ports::{realtime::SequencedEvent, WorkbenchSnapshot},
    services::access::NotificationDecision as N,
    testkit::notification_reads::NotificationReads,
    AccessService, Actor, ActorKind, AiSessionEvent, AiSessionState, CommentAdded,
    CommentVisibility, ContentRef, DataProcessingApproved, DecisionOfficialized, DomainEvent,
    EventHeader, ExecutionEvent, ExecutionJudgment, ExecutionJudgmentHeld,
    ExecutionJudgmentRequested, ExecutionJudgmentStated, ExecutionRegistered, HeldStatement,
    JudgmentRequestEffect, LedgerPosition, MaterialAudience, MaterialRegistered, OfficialAgreement,
    ReconsiderationEvent, ReconsiderationOpened, RecordedDomainEvent, Reversibility,
    TopicAccessFacts, TopicAccessSnapshot, TopicMemberAdmitted, TopicMemberRemoved, Uuid,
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
        connector: None,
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
    assert_eq!(reads.policy_reads.load(Ordering::Relaxed), 1);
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
    assert_eq!(reads.policy_reads.load(Ordering::Relaxed), 3);
    assert_eq!(
        reads.workbench_reads.load(Ordering::Relaxed),
        0,
        "notification policy never reads the workbench history"
    );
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
    assert_eq!(
        reads.workbench_reads.load(Ordering::Relaxed),
        0,
        "notification policy never reads the workbench history"
    );
}

#[tokio::test]
async fn expert_exchange_events_notify_only_the_two_parties() {
    use ideapot_application::ExpertExchangeEvent as X;
    let requester = Uuid::from_u128(1);
    let responder = Uuid::from_u128(2);
    let other_related = Uuid::from_u128(3);
    let outsider = Uuid::from_u128(9);
    let topic = Uuid::from_u128(100);
    let elsewhere = Uuid::from_u128(101);
    let reference = ContentRef {
        content_id: Uuid::from_u128(900),
        version: 1,
    };
    let (answered, declined, withdrawn) = (
        Uuid::from_u128(700),
        Uuid::from_u128(701),
        Uuid::from_u128(702),
    );
    let exchange = |position: u64, event: X| {
        sequenced(
            position,
            event.request_id(),
            DomainEvent::ExpertExchange(event),
        )
    };
    let mut page = vec![
        exchange(
            1,
            X::ExpertAnswerRecorded {
                request_id: answered,
                topic_id: topic,
                requester_id: requester,
                responder_id: responder,
                answer: reference.clone(),
                context_topic_version: 1,
            },
        ),
        exchange(
            2,
            X::ExpertRequestDeclined {
                request_id: declined,
                topic_id: topic,
                requester_id: requester,
                responder_id: responder,
                note: Some(reference),
                context_topic_version: 1,
            },
        ),
        exchange(
            3,
            X::ExpertAnswerWithdrawn {
                request_id: answered,
                topic_id: topic,
                requester_id: requester,
                responder_id: responder,
            },
        ),
        exchange(
            4,
            X::ExpertRequestWithdrawn {
                request_id: withdrawn,
                topic_id: topic,
                requester_id: requester,
                recipient_id: responder,
            },
        ),
        // The same parties in a topic without a snapshot hear nothing.
        exchange(
            5,
            X::ExpertAnswerWithdrawn {
                request_id: Uuid::from_u128(703),
                topic_id: elsewhere,
                requester_id: requester,
                responder_id: responder,
            },
        ),
    ];
    // Session reads and exchange reads are `Denied`, and no session facts or
    // recipients are registered: only the event fields and the topic snapshot
    // can decide.
    let reads = Arc::new(NotificationReads::default());
    reads.topics.lock().insert(
        topic,
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: topic,
                    members: [requester, responder, other_related].into(),
                    related: [responder, other_related].into(),
                    version: 1,
                },
                authorization_position: LedgerPosition(5),
            },
            events: Vec::new(),
            handles: BTreeMap::new(),
            artifact_streams: BTreeMap::new(),
        },
    );
    let access = AccessService::new(reads.clone());
    let request = Some((N::ExpertRequest, topic));
    for party in [requester, responder] {
        assert_eq!(
            access.notifications(party, &page).await.unwrap(),
            vec![request, request, request, request, None]
        );
    }
    for bystander in [other_related, outsider] {
        assert!(access
            .notifications(bystander, &page)
            .await
            .unwrap()
            .iter()
            .all(Option::is_none));
    }

    // The responder is no longer related but still a member: their own
    // responses still reach them and the requester, the withdrawn request no
    // longer reaches them.
    reads
        .topics
        .lock()
        .get_mut(&topic)
        .unwrap()
        .access
        .facts
        .related
        .remove(&responder);
    assert_eq!(
        access.notifications(responder, &page).await.unwrap(),
        vec![request, request, request, None, None]
    );
    assert_eq!(
        access.notifications(requester, &page).await.unwrap(),
        vec![request, request, request, request, None]
    );

    // The responder is removed: the requester hears nothing about the
    // responses, only the ordinary topic change for the removal.
    reads
        .topics
        .lock()
        .get_mut(&topic)
        .unwrap()
        .access
        .facts
        .members
        .remove(&responder);
    page.push(sequenced(
        6,
        topic,
        DomainEvent::TopicMemberRemoved(TopicMemberRemoved {
            schema_version: 1,
            topic_id: topic,
            member_id: responder,
        }),
    ));
    assert_eq!(
        access.notifications(requester, &page).await.unwrap(),
        vec![None, None, None, request, None, Some((N::Topic, topic))]
    );
    assert_eq!(
        access.notifications(responder, &page).await.unwrap(),
        vec![
            None,
            None,
            None,
            None,
            None,
            Some((N::AccessRecheck, topic))
        ]
    );
    assert!(access
        .notifications(other_related, &page)
        .await
        .unwrap()
        .iter()
        .take(5)
        .all(Option::is_none));
    assert_eq!(
        reads.workbench_reads.load(Ordering::Relaxed),
        0,
        "notification policy never reads the workbench history"
    );
}

#[tokio::test]
async fn personal_notification_events_notify_nobody_and_read_nothing() {
    use ideapot_application::{
        notification_preferences_stream_id, AttentionItemKey, NotificationDelivery,
        NotificationEvent as P,
    };
    let owner = Uuid::from_u128(1);
    let member = Uuid::from_u128(2);
    let related = Uuid::from_u128(3);
    let outsider = Uuid::from_u128(9);
    let topic = Uuid::from_u128(100);
    let reference = ContentRef {
        content_id: Uuid::from_u128(900),
        version: 1,
    };
    let public = MaterialRegistered {
        schema_version: 1,
        material_id: Uuid::from_u128(202),
        topic_id: topic,
        title: reference.clone(),
        body: reference,
        original_location: None,
        source_revision: None,
        authored_at_micros: None,
        audience: MaterialAudience::TopicMembers,
        registered_by: owner,
        attachment: None,
        offline: None,
        connector: None,
    };
    let admitted = |position| {
        sequenced(
            position,
            topic,
            DomainEvent::TopicMemberAdmitted(TopicMemberAdmitted {
                schema_version: 1,
                topic_id: topic,
                member_id: member,
            }),
        )
    };
    let registered = |position| {
        sequenced(
            position,
            public.material_id,
            DomainEvent::MaterialRegistered(public.clone()),
        )
    };
    let personal = |position, person: Uuid, event: P| {
        sequenced(
            position,
            notification_preferences_stream_id(person),
            DomainEvent::Notification(event),
        )
    };
    let settings = |person_id| P::NotificationDeliverySet {
        person_id,
        expert_requests: NotificationDelivery::DailySummary,
        changes_affecting_me: NotificationDelivery::Immediate,
    };
    let marked = |person_id| P::AttentionItemsMarkedRead {
        person_id,
        item_keys: vec![AttentionItemKey([7; 32])],
    };
    let others = vec![admitted(1), registered(4)];
    let mixed = vec![
        admitted(1),
        personal(2, member, settings(member)),
        personal(3, member, marked(member)),
        registered(4),
        personal(5, owner, settings(owner)),
        personal(6, owner, marked(owner)),
    ];
    let only_personal: Vec<SequencedEvent> = mixed
        .iter()
        .filter(|event| matches!(event.recorded.event, DomainEvent::Notification(_)))
        .cloned()
        .collect();
    let reads = Arc::new(NotificationReads::default());
    reads.topics.lock().insert(
        topic,
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: topic,
                    members: [owner, member].into(),
                    related: [related].into(),
                    version: 1,
                },
                authorization_position: LedgerPosition(6),
            },
            events: others.iter().map(|event| event.recorded.clone()).collect(),
            handles: BTreeMap::new(),
            artifact_streams: BTreeMap::new(),
        },
    );
    let access = AccessService::new(reads.clone());
    let policy_reads = || reads.policy_reads.load(Ordering::Relaxed);
    // Every principal, the stream's own person included.
    for principal in [owner, member, related, outsider] {
        let before = policy_reads();
        let plain = access.notifications(principal, &others).await.unwrap();
        let plain_reads = policy_reads() - before;

        let before = policy_reads();
        let decided = access.notifications(principal, &mixed).await.unwrap();
        assert_eq!(
            policy_reads() - before,
            plain_reads,
            "no additional read for {principal}"
        );
        assert_eq!(
            decided,
            vec![plain[0], None, None, plain[1], None, None],
            "{principal}"
        );

        let before = policy_reads();
        assert!(access
            .notifications(principal, &only_personal)
            .await
            .unwrap()
            .iter()
            .all(Option::is_none));
        assert_eq!(policy_reads(), before, "no read at all for {principal}");
    }
    // The ordinary facts still notify the members as before.
    assert_eq!(
        access.notifications(member, &others).await.unwrap(),
        vec![Some((N::Topic, topic)), Some((N::Material, topic))]
    );
    assert_eq!(
        reads.workbench_reads.load(Ordering::Relaxed),
        0,
        "notification policy never reads the workbench history"
    );
}

#[tokio::test]
async fn an_officialization_notifies_current_members_only_with_agreement() {
    let owner = Uuid::from_u128(1);
    let related = Uuid::from_u128(2);
    let consultant = Uuid::from_u128(3);
    let outsider = Uuid::from_u128(4);
    let topic = Uuid::from_u128(100);
    let other_topic = Uuid::from_u128(101);
    let reference = ContentRef {
        content_id: Uuid::from_u128(900),
        version: 1,
    };
    let officialized = |topic_id: Uuid| {
        DomainEvent::DecisionOfficialized(DecisionOfficialized {
            schema_version: 1,
            official_version: 1,
            decision_id: decision_stream_id(topic_id),
            topic_id,
            wording_version: 1,
            topic_version: 4,
            wording: reference.clone(),
            conditions: None,
            uncertainty: None,
            agreements: vec![
                OfficialAgreement {
                    member: owner,
                    statement_id: Uuid::from_u128(700),
                },
                OfficialAgreement {
                    member: related,
                    statement_id: Uuid::from_u128(701),
                },
            ],
            officialized_by: related,
        })
    };
    let page = vec![
        sequenced(1, official_stream_id(topic), officialized(topic)),
        // A topic nobody here belongs to.
        sequenced(
            2,
            official_stream_id(other_topic),
            officialized(other_topic),
        ),
    ];
    let reads = Arc::new(NotificationReads::default());
    reads.topics.lock().insert(
        topic,
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: topic,
                    members: [owner, related, consultant].into(),
                    related: [owner, related].into(),
                    version: 4,
                },
                authorization_position: LedgerPosition(2),
            },
            events: vec![page[0].recorded.clone()],
            handles: BTreeMap::new(),
            artifact_streams: BTreeMap::new(),
        },
    );
    let access = AccessService::new(reads.clone());
    // Related or not, every current member is told only that S-08 changed.
    for member in [owner, related, consultant] {
        assert_eq!(
            access.notifications(member, &page).await.unwrap(),
            vec![Some((N::Agreement, topic)), None],
            "{member}"
        );
    }
    assert_eq!(
        access.notifications(outsider, &page).await.unwrap(),
        vec![None, None]
    );
    // Judged on the facts at delivery: a removed agreeing member gets nothing.
    reads
        .topics
        .lock()
        .get_mut(&topic)
        .unwrap()
        .access
        .facts
        .members
        .remove(&related);
    assert_eq!(
        access.notifications(related, &page).await.unwrap(),
        vec![None, None]
    );
    assert_eq!(
        access.notifications(consultant, &page).await.unwrap(),
        vec![Some((N::Agreement, topic)), None]
    );
    assert_eq!(
        reads.workbench_reads.load(Ordering::Relaxed),
        0,
        "notification policy never reads the workbench history"
    );
}

#[tokio::test]
async fn execution_events_notify_current_members_only_with_execution() {
    let owner = Uuid::from_u128(1);
    let related = Uuid::from_u128(2);
    let consultant = Uuid::from_u128(3);
    let outsider = Uuid::from_u128(4);
    let topic = Uuid::from_u128(100);
    let other_topic = Uuid::from_u128(101);
    let execution_id = Uuid::from_u128(600);
    let reference = ContentRef {
        content_id: Uuid::from_u128(900),
        version: 1,
    };
    let registered = |topic_id: Uuid| {
        DomainEvent::Execution(ExecutionEvent::ExecutionRegistered(ExecutionRegistered {
            execution_id,
            number: 1,
            topic_id,
            topic_version: 4,
            registered_by: related,
            name: reference.clone(),
            description: reference.clone(),
            assignee: owner,
            official_version: 1,
            official_event_id: Uuid::from_u128(700),
            reversibility: Reversibility::Unclassified,
        }))
    };
    let stated = DomainEvent::Execution(ExecutionEvent::ExecutionJudgmentStated(
        ExecutionJudgmentStated {
            execution_id,
            topic_id: topic,
            topic_version: 4,
            round: 1,
            judge: related,
            judgment: ExecutionJudgment::Stop,
            reason: reference.clone(),
            conditions: None,
            review_condition: reference.clone(),
        },
    ));
    let held = DomainEvent::Execution(ExecutionEvent::ExecutionJudgmentHeld(
        ExecutionJudgmentHeld {
            execution_id,
            topic_id: topic,
            topic_version: 4,
            round: 1,
            judgment: ExecutionJudgment::Stop,
            statements: vec![
                HeldStatement {
                    judge: owner,
                    statement_id: Uuid::from_u128(801),
                },
                HeldStatement {
                    judge: related,
                    statement_id: Uuid::from_u128(3),
                },
            ],
        },
    ));
    let page = vec![
        sequenced(1, execution_stream_id(topic), registered(topic)),
        // A topic nobody here belongs to.
        sequenced(2, execution_stream_id(other_topic), registered(other_topic)),
        sequenced(3, execution_stream_id(topic), stated),
        sequenced(4, execution_stream_id(topic), held),
    ];
    let reads = Arc::new(NotificationReads::default());
    reads.topics.lock().insert(
        topic,
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: topic,
                    members: [owner, related, consultant].into(),
                    related: [owner, related].into(),
                    version: 4,
                },
                authorization_position: LedgerPosition(4),
            },
            events: vec![page[0].recorded.clone()],
            handles: BTreeMap::new(),
            artifact_streams: BTreeMap::new(),
        },
    );
    let access = AccessService::new(reads.clone());
    let member_view = vec![
        Some((N::Execution, topic)),
        None,
        Some((N::Execution, topic)),
        Some((N::Execution, topic)),
    ];
    // Related or not, every current member is told only that executions changed.
    for member in [owner, related, consultant] {
        assert_eq!(
            access.notifications(member, &page).await.unwrap(),
            member_view,
            "{member}"
        );
    }
    assert_eq!(
        access.notifications(outsider, &page).await.unwrap(),
        vec![None; 4]
    );
    // Judged on the facts at delivery: a removed judge gets nothing on replay.
    reads
        .topics
        .lock()
        .get_mut(&topic)
        .unwrap()
        .access
        .facts
        .members
        .remove(&related);
    assert_eq!(
        access.notifications(related, &page).await.unwrap(),
        vec![None; 4]
    );
    assert_eq!(
        access.notifications(consultant, &page).await.unwrap(),
        member_view
    );
    assert_eq!(
        reads.workbench_reads.load(Ordering::Relaxed),
        0,
        "notification policy never reads the workbench history"
    );
}

#[tokio::test]
async fn an_opening_batch_notifies_current_members_with_topic_agreement_and_execution() {
    let owner = Uuid::from_u128(1);
    let related = Uuid::from_u128(2);
    let consultant = Uuid::from_u128(3);
    let outsider = Uuid::from_u128(4);
    let topic = Uuid::from_u128(100);
    let other_topic = Uuid::from_u128(101);
    let cause = ideapot_domain::cause::ChangeCause {
        kind: ideapot_domain::cause::ChangeCauseKind::PremiseChanged,
        target: ideapot_domain::cause::ChangeTarget::Decision {
            id: decision_stream_id(topic),
        },
        event_id: Uuid::from_u128(802),
    };
    let requested = |topic_id: Uuid, execution: u128, effect: JudgmentRequestEffect| {
        DomainEvent::Execution(ExecutionEvent::JudgmentRequested(
            ExecutionJudgmentRequested {
                execution_id: Uuid::from_u128(execution),
                topic_id,
                topic_version: 5,
                round: 1,
                reconsideration: 1,
                official_version: 1,
                effect,
            },
        ))
    };
    // The cause batch: the topic advance, the opening, then one request per
    // affected execution.
    let page = vec![
        sequenced(
            1,
            topic,
            DomainEvent::TopicContextAdvanced(ideapot_domain::topic::TopicContextAdvanced {
                schema_version: 1,
                topic_id: topic,
                material_id: None,
                material_version: None,
                cause: Some(cause.clone()),
                advanced_by: owner,
            }),
        ),
        sequenced(
            2,
            official_stream_id(topic),
            DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
                ReconsiderationOpened {
                    reconsideration: 1,
                    topic_id: topic,
                    decision_id: decision_stream_id(topic),
                    official_version: 1,
                    official_event_id: Uuid::from_u128(700),
                    agreed_topic_version: 4,
                    topic_version: 5,
                    causes: vec![cause],
                },
            )),
        ),
        sequenced(
            3,
            execution_stream_id(topic),
            requested(topic, 600, JudgmentRequestEffect::Halted),
        ),
        sequenced(
            4,
            execution_stream_id(topic),
            requested(topic, 601, JudgmentRequestEffect::JudgmentNeeded),
        ),
    ];
    let reads = Arc::new(NotificationReads::default());
    reads.topics.lock().insert(
        topic,
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: topic,
                    members: [owner, related, consultant].into(),
                    related: [owner, related].into(),
                    version: 5,
                },
                authorization_position: LedgerPosition(4),
            },
            events: page.iter().map(|event| event.recorded.clone()).collect(),
            handles: BTreeMap::new(),
            artifact_streams: BTreeMap::new(),
        },
    );
    let access = AccessService::new(reads.clone());
    let told = vec![
        Some((N::Topic, topic)),
        Some((N::Agreement, topic)),
        Some((N::Execution, topic)),
        Some((N::Execution, topic)),
    ];
    // Judges or not, every current member is told only which sections
    // changed; one page of one topic reads its facts once.
    for member in [owner, related, consultant] {
        let before = reads.policy_reads.load(Ordering::Relaxed);
        assert_eq!(
            access.notifications(member, &page).await.unwrap(),
            told,
            "{member}"
        );
        assert_eq!(reads.policy_reads.load(Ordering::Relaxed), before + 1);
    }
    assert_eq!(
        access.notifications(outsider, &page).await.unwrap(),
        vec![None; 4]
    );
    // A request in a topic nobody here belongs to tells nobody.
    let elsewhere = vec![sequenced(
        5,
        execution_stream_id(other_topic),
        requested(other_topic, 602, JudgmentRequestEffect::Halted),
    )];
    for member in [owner, related, consultant, outsider] {
        assert_eq!(
            access.notifications(member, &elsewhere).await.unwrap(),
            vec![None]
        );
    }
    // Judged on the facts at delivery: a removed judge gets nothing on replay.
    reads
        .topics
        .lock()
        .get_mut(&topic)
        .unwrap()
        .access
        .facts
        .members
        .remove(&related);
    assert_eq!(
        access.notifications(related, &page).await.unwrap(),
        vec![None; 4]
    );
    assert_eq!(access.notifications(consultant, &page).await.unwrap(), told);
    assert_eq!(
        reads.workbench_reads.load(Ordering::Relaxed),
        0,
        "notification policy never reads the workbench history"
    );
}

#[tokio::test]
async fn premise_changes_notify_current_members_only_with_topic() {
    let owner = Uuid::from_u128(1);
    let related = Uuid::from_u128(2);
    let consultant = Uuid::from_u128(3);
    let outsider = Uuid::from_u128(4);
    let topic = Uuid::from_u128(100);
    let event = DomainEvent::TopicContextAdvanced(ideapot_domain::topic::TopicContextAdvanced {
        schema_version: 1,
        topic_id: topic,
        material_id: None,
        material_version: None,
        cause: Some(ideapot_domain::cause::ChangeCause {
            kind: ideapot_domain::cause::ChangeCauseKind::PremiseChanged,
            target: ideapot_domain::cause::ChangeTarget::Decision {
                id: decision_stream_id(topic),
            },
            event_id: Uuid::from_u128(700),
        }),
        advanced_by: owner,
    });
    let page = vec![sequenced(1, topic, event)];
    let reads = Arc::new(NotificationReads::default());
    reads.topics.lock().insert(
        topic,
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: topic,
                    members: [owner, related, consultant].into(),
                    related: [owner, related].into(),
                    version: 4,
                },
                authorization_position: LedgerPosition(1),
            },
            events: vec![page[0].recorded.clone()],
            handles: BTreeMap::new(),
            artifact_streams: BTreeMap::new(),
        },
    );
    let access = AccessService::new(reads.clone());
    for member in [owner, related, consultant] {
        assert_eq!(
            access.notifications(member, &page).await.unwrap(),
            vec![Some((N::Topic, topic))]
        );
    }
    assert_eq!(
        access.notifications(outsider, &page).await.unwrap(),
        vec![None]
    );
    reads
        .topics
        .lock()
        .get_mut(&topic)
        .unwrap()
        .access
        .facts
        .members
        .remove(&related);
    assert_eq!(
        access.notifications(related, &page).await.unwrap(),
        vec![None]
    );
    assert_eq!(
        reads.workbench_reads.load(Ordering::Relaxed),
        0,
        "notification policy never reads the workbench history"
    );
}

#[tokio::test]
async fn participation_objections_notify_current_members_only_with_participation_scope() {
    use ideapot_application::{
        scope_objection_stream_id, ScopeJudgment, ScopeJudgmentRef, ScopeObjectionEvent as S,
        ScopeObjectionJudged, ScopeObjectionRaised, ScopeObjectionResolved, ScopeOutcome,
        TopicMemberRelated,
    };
    let owner = Uuid::from_u128(1);
    let related = Uuid::from_u128(2);
    let consultant = Uuid::from_u128(3);
    let outsider = Uuid::from_u128(4);
    let topic = Uuid::from_u128(100);
    let other_topic = Uuid::from_u128(101);
    let reason = ContentRef {
        content_id: Uuid::from_u128(900),
        version: 1,
    };
    let raised = |topic_id: Uuid| {
        DomainEvent::ScopeObjection(S::ScopeObjectionRaised(ScopeObjectionRaised {
            objection: 1,
            objection_id: Uuid::from_u128(800),
            topic_id,
            topic_version: 4,
            objector: consultant,
            impact: ContentRef {
                content_id: Uuid::from_u128(901),
                version: 1,
            },
            reason: reason.clone(),
        }))
    };
    let judged = |topic_id: Uuid, party: Uuid| {
        DomainEvent::ScopeObjection(S::ScopeObjectionJudged(ScopeObjectionJudged {
            objection: 1,
            topic_id,
            topic_version: 4,
            party,
            judgment: ScopeJudgment::Accept,
            reason: reason.clone(),
        }))
    };
    let objections = scope_objection_stream_id(topic);
    let cause = ideapot_domain::cause::ChangeCause {
        kind: ideapot_domain::cause::ChangeCauseKind::ParticipationScopeAccepted,
        target: ideapot_domain::cause::ChangeTarget::ScopeObjection {
            id: Uuid::from_u128(800),
        },
        event_id: Uuid::from_u128(6),
    };
    // Raising (objector's own Accept), then the acceptance batch: the last
    // judgment, the resolution, the new related member, the caused advance,
    // the opening and the halt of one irreversible execution.
    let page = vec![
        sequenced(1, objections, raised(topic)),
        sequenced(2, objections, judged(topic, consultant)),
        sequenced(3, objections, judged(topic, owner)),
        sequenced(4, objections, judged(topic, related)),
        sequenced(
            5,
            objections,
            DomainEvent::ScopeObjection(S::ScopeObjectionResolved(ScopeObjectionResolved {
                objection: 1,
                topic_id: topic,
                topic_version: 4,
                outcome: ScopeOutcome::Accepted,
                judgments: [(owner, 3u128), (related, 4), (consultant, 2)]
                    .into_iter()
                    .map(|(party, position)| ScopeJudgmentRef {
                        party,
                        judgment_id: Uuid::from_u128(position),
                    })
                    .collect(),
            })),
        ),
        sequenced(
            6,
            topic,
            DomainEvent::TopicMemberRelated(TopicMemberRelated {
                schema_version: 1,
                topic_id: topic,
                member_id: consultant,
                reason: reason.clone(),
            }),
        ),
        sequenced(
            7,
            topic,
            DomainEvent::TopicContextAdvanced(ideapot_domain::topic::TopicContextAdvanced {
                schema_version: 1,
                topic_id: topic,
                material_id: None,
                material_version: None,
                cause: Some(cause.clone()),
                advanced_by: related,
            }),
        ),
        sequenced(
            8,
            official_stream_id(topic),
            DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
                ReconsiderationOpened {
                    reconsideration: 1,
                    topic_id: topic,
                    decision_id: decision_stream_id(topic),
                    official_version: 1,
                    official_event_id: Uuid::from_u128(700),
                    agreed_topic_version: 4,
                    topic_version: 6,
                    causes: vec![cause],
                },
            )),
        ),
        sequenced(
            9,
            execution_stream_id(topic),
            DomainEvent::Execution(ExecutionEvent::JudgmentRequested(
                ExecutionJudgmentRequested {
                    execution_id: Uuid::from_u128(600),
                    topic_id: topic,
                    topic_version: 6,
                    round: 1,
                    reconsideration: 1,
                    official_version: 1,
                    effect: JudgmentRequestEffect::Halted,
                },
            )),
        ),
    ];
    let reads = Arc::new(NotificationReads::default());
    reads.topics.lock().insert(
        topic,
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: topic,
                    members: [owner, related, consultant].into(),
                    related: [owner, related, consultant].into(),
                    version: 6,
                },
                authorization_position: LedgerPosition(9),
            },
            events: page.iter().map(|event| event.recorded.clone()).collect(),
            handles: BTreeMap::new(),
            artifact_streams: BTreeMap::new(),
        },
    );
    let access = AccessService::new(reads.clone());
    let told = vec![
        Some((N::ParticipationScope, topic)),
        Some((N::ParticipationScope, topic)),
        Some((N::ParticipationScope, topic)),
        Some((N::ParticipationScope, topic)),
        Some((N::ParticipationScope, topic)),
        Some((N::Topic, topic)),
        Some((N::Topic, topic)),
        Some((N::Agreement, topic)),
        Some((N::Execution, topic)),
    ];
    // Parties or not, every current member is told only which section
    // changed (no impact, reason or judgment); one page reads facts once.
    for member in [owner, related, consultant] {
        let before = reads.policy_reads.load(Ordering::Relaxed);
        assert_eq!(
            access.notifications(member, &page).await.unwrap(),
            told,
            "{member}"
        );
        assert_eq!(reads.policy_reads.load(Ordering::Relaxed), before + 1);
    }
    assert_eq!(
        access.notifications(outsider, &page).await.unwrap(),
        vec![None; 9]
    );
    // An objection of a topic nobody here belongs to tells nobody, even on
    // this topic's stream id shape.
    let elsewhere = vec![
        sequenced(
            10,
            scope_objection_stream_id(other_topic),
            raised(other_topic),
        ),
        sequenced(
            11,
            scope_objection_stream_id(other_topic),
            judged(other_topic, consultant),
        ),
    ];
    for member in [owner, related, consultant, outsider] {
        assert_eq!(
            access.notifications(member, &elsewhere).await.unwrap(),
            vec![None; 2],
            "{member}"
        );
    }
    // Judged on the facts at delivery: a removed member gets nothing on
    // replay, the remaining members still do.
    reads
        .topics
        .lock()
        .get_mut(&topic)
        .unwrap()
        .access
        .facts
        .members
        .remove(&related);
    assert_eq!(
        access.notifications(related, &page).await.unwrap(),
        vec![None; 9]
    );
    assert_eq!(access.notifications(consultant, &page).await.unwrap(), told);
    assert_eq!(
        reads.workbench_reads.load(Ordering::Relaxed),
        0,
        "notification policy never reads the workbench history"
    );
}

#[tokio::test]
async fn client_relay_records_notify_current_members_only_with_client_relay() {
    use ideapot_application::{
        client_relay_stream_id, ClientChannel, ClientQuestionPosed, ClientRelayEvent as R,
        ClientStatementKind, ClientStatementRecorded,
    };
    let owner = Uuid::from_u128(1);
    let related = Uuid::from_u128(2);
    let consultant = Uuid::from_u128(3);
    let outsider = Uuid::from_u128(4);
    let topic = Uuid::from_u128(100);
    let other_topic = Uuid::from_u128(101);
    let content = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    let posed = |topic_id: Uuid| {
        DomainEvent::ClientRelay(R::ClientQuestionPosed(ClientQuestionPosed {
            question: 1,
            topic_id,
            topic_version: 4,
            author: consultant,
            body: content(900),
        }))
    };
    let recorded = |topic_id: Uuid| {
        DomainEvent::ClientRelay(R::ClientStatementRecorded(ClientStatementRecorded {
            statement: 1,
            statement_id: Uuid::from_u128(800),
            topic_id,
            topic_version: 4,
            kind: ClientStatementKind::Answer { question: 1 },
            quote: content(901),
            speaker: content(902),
            channel: ClientChannel::Email,
            source_time_micros: 1_762_128_000_000_000,
            recorder: owner,
            changes: None,
            supersedes: None,
        }))
    };
    let relay = client_relay_stream_id(topic);
    // A question kept by a member who is not related, then the owner's
    // record of the client's answer.
    let page = vec![
        sequenced(1, relay, posed(topic)),
        sequenced(2, relay, recorded(topic)),
    ];
    let reads = Arc::new(NotificationReads::default());
    reads.topics.lock().insert(
        topic,
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: topic,
                    members: [owner, related, consultant].into(),
                    related: [owner, related].into(),
                    version: 4,
                },
                authorization_position: LedgerPosition(2),
            },
            events: page.iter().map(|event| event.recorded.clone()).collect(),
            handles: BTreeMap::new(),
            artifact_streams: BTreeMap::new(),
        },
    );
    let access = AccessService::new(reads.clone());
    let told = vec![Some((N::ClientRelay, topic)); 2];
    // Related or not, every current member is told only that the client
    // relay changed (no question, words or speaker); one page reads facts
    // once.
    for member in [owner, related, consultant] {
        let before = reads.policy_reads.load(Ordering::Relaxed);
        assert_eq!(
            access.notifications(member, &page).await.unwrap(),
            told,
            "{member}"
        );
        assert_eq!(reads.policy_reads.load(Ordering::Relaxed), before + 1);
    }
    // Entry 9's author-specific attention item does not narrow this row:
    // the answer's recorder (owner) and question author (consultant) differ.
    for member in [owner, related, consultant] {
        assert_eq!(
            access.notifications(member, &page[1..]).await.unwrap(),
            vec![Some((N::ClientRelay, topic))],
            "answer recorded by another member: {member}"
        );
    }
    assert_eq!(
        access.notifications(outsider, &page).await.unwrap(),
        vec![None; 2]
    );
    // Another topic's relay records tell nobody here.
    let elsewhere = vec![
        sequenced(3, client_relay_stream_id(other_topic), posed(other_topic)),
        sequenced(
            4,
            client_relay_stream_id(other_topic),
            recorded(other_topic),
        ),
    ];
    for member in [owner, related, consultant, outsider] {
        assert_eq!(
            access.notifications(member, &elsewhere).await.unwrap(),
            vec![None; 2],
            "{member}"
        );
    }
    // Judged on the facts at delivery: a removed member gets nothing on
    // replay, the remaining members still do.
    reads
        .topics
        .lock()
        .get_mut(&topic)
        .unwrap()
        .access
        .facts
        .members
        .remove(&consultant);
    assert_eq!(
        access.notifications(consultant, &page).await.unwrap(),
        vec![None; 2]
    );
    assert_eq!(access.notifications(owner, &page).await.unwrap(), told);
    assert_eq!(
        reads.workbench_reads.load(Ordering::Relaxed),
        0,
        "notification policy never reads the workbench history"
    );
}

#[tokio::test]
async fn generated_artifact_drafts_notify_current_members_only_with_artifact() {
    use ideapot_application::{
        generated_artifact_stream_id, DraftGenerated, DraftSection, GeneratedArtifactEvent,
        GeneratedArtifactKind, LineageEntry, LineageSource,
    };
    let owner = Uuid::from_u128(1);
    let related = Uuid::from_u128(2);
    let consultant = Uuid::from_u128(3);
    let outsider = Uuid::from_u128(4);
    let topic = Uuid::from_u128(100);
    let other_topic = Uuid::from_u128(101);
    let content = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    let draft = |topic_id: Uuid| {
        DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(DraftGenerated {
            topic_id,
            version: 1,
            kind: GeneratedArtifactKind::Prd,
            generated_by: consultant,
            generated_topic_version: 4,
            official_event_id: Uuid::from_u128(700),
            official_version: 1,
            wording_version: 1,
            official_topic_version: 3,
            body: content(900),
            lineage: vec![LineageEntry {
                section: DraftSection::OfficialDecision,
                source: LineageSource::OfficialWording,
                event_id: Uuid::from_u128(700),
                content: Some(content(901)),
                source_id: None,
                related_id: None,
                version: None,
                state: None,
                member: None,
                statement: None,
            }],
        }))
    };
    let stream = generated_artifact_stream_id(topic);
    let page = vec![sequenced(1, stream, draft(topic))];
    let reads = Arc::new(NotificationReads::default());
    reads.topics.lock().insert(
        topic,
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: topic,
                    members: [owner, related, consultant].into(),
                    related: [owner, related].into(),
                    version: 4,
                },
                authorization_position: LedgerPosition(1),
            },
            events: page.iter().map(|event| event.recorded.clone()).collect(),
            handles: BTreeMap::new(),
            artifact_streams: BTreeMap::new(),
        },
    );
    let access = AccessService::new(reads.clone());
    let told = vec![Some((N::Artifact, topic))];
    // Related or not, every current member is told only that the artifacts
    // changed (no draft, lineage or author); one page reads facts once.
    for member in [owner, related, consultant] {
        let before = reads.policy_reads.load(Ordering::Relaxed);
        assert_eq!(
            access.notifications(member, &page).await.unwrap(),
            told,
            "{member}"
        );
        assert_eq!(reads.policy_reads.load(Ordering::Relaxed), before + 1);
    }
    assert_eq!(
        access.notifications(outsider, &page).await.unwrap(),
        vec![None]
    );
    // Another topic's draft tells nobody here.
    let elsewhere = vec![sequenced(
        2,
        generated_artifact_stream_id(other_topic),
        draft(other_topic),
    )];
    for member in [owner, related, consultant, outsider] {
        assert_eq!(
            access.notifications(member, &elsewhere).await.unwrap(),
            vec![None],
            "{member}"
        );
    }
    // Judged on the facts at delivery: a removed member gets nothing on
    // replay, the remaining members still do.
    reads
        .topics
        .lock()
        .get_mut(&topic)
        .unwrap()
        .access
        .facts
        .members
        .remove(&consultant);
    assert_eq!(
        access.notifications(consultant, &page).await.unwrap(),
        vec![None]
    );
    assert_eq!(access.notifications(owner, &page).await.unwrap(), told);
    assert_eq!(
        reads.workbench_reads.load(Ordering::Relaxed),
        0,
        "notification policy never reads the workbench history"
    );
}

#[tokio::test]
async fn artifact_updates_and_marks_notify_current_members_only_with_artifact() {
    use ideapot_application::{
        generated_artifact_stream_id, ArtifactVersionOfficialMarked, DraftPart,
        DraftPartsRegenerated, DraftSection, GeneratedArtifactEvent, GeneratedArtifactKind,
        PartBasis, PartCause, PartCauseKind, DRAFT_SECTIONS,
    };
    let owner = Uuid::from_u128(1);
    let related = Uuid::from_u128(2);
    let consultant = Uuid::from_u128(3);
    let outsider = Uuid::from_u128(4);
    let topic = Uuid::from_u128(100);
    let other_topic = Uuid::from_u128(101);
    let content = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    let update = |topic_id: Uuid| {
        DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftPartsRegenerated(
            DraftPartsRegenerated {
                topic_id,
                version: 2,
                base_version: 1,
                kind: GeneratedArtifactKind::Prd,
                regenerated_by: consultant,
                generated_topic_version: 4,
                body: content(900),
                parts: DRAFT_SECTIONS
                    .iter()
                    .map(|section| DraftPart {
                        section: *section,
                        basis: PartBasis {
                            rendered_version: if *section == DraftSection::OpenDissent {
                                2
                            } else {
                                1
                            },
                            topic_version: 4,
                            official_event_id: Uuid::from_u128(700),
                            official_version: 1,
                            wording_version: 1,
                            official_topic_version: 3,
                        },
                        lineage: Vec::new(),
                    })
                    .collect(),
                causes: vec![PartCause {
                    section: DraftSection::OpenDissent,
                    event_id: Some(Uuid::from_u128(701)),
                    kind: PartCauseKind::InputsChanged,
                }],
            },
        ))
    };
    let mark = |topic_id: Uuid| {
        DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::ArtifactVersionOfficialMarked(
            ArtifactVersionOfficialMarked {
                topic_id,
                kind: GeneratedArtifactKind::Prd,
                version: 2,
                marked_by: related,
                marked_topic_version: 4,
            },
        ))
    };
    let stream = generated_artifact_stream_id(topic);
    let page = vec![
        sequenced(1, stream, update(topic)),
        sequenced(2, stream, mark(topic)),
    ];
    let reads = Arc::new(NotificationReads::default());
    reads.topics.lock().insert(
        topic,
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: topic,
                    members: [owner, related, consultant].into(),
                    related: [owner, related].into(),
                    version: 4,
                },
                authorization_position: LedgerPosition(1),
            },
            events: page.iter().map(|event| event.recorded.clone()).collect(),
            handles: BTreeMap::new(),
            artifact_streams: BTreeMap::new(),
        },
    );
    let access = AccessService::new(reads.clone());
    let told = vec![Some((N::Artifact, topic)); 2];
    // Related or not, every current member is told only that the artifacts
    // changed: no draft, part, cause or person; one page reads facts once.
    for member in [owner, related, consultant] {
        let before = reads.policy_reads.load(Ordering::Relaxed);
        assert_eq!(
            access.notifications(member, &page).await.unwrap(),
            told,
            "{member}"
        );
        assert_eq!(reads.policy_reads.load(Ordering::Relaxed), before + 1);
    }
    assert_eq!(
        access.notifications(outsider, &page).await.unwrap(),
        vec![None; 2]
    );
    let elsewhere = vec![
        sequenced(
            3,
            generated_artifact_stream_id(other_topic),
            update(other_topic),
        ),
        sequenced(
            4,
            generated_artifact_stream_id(other_topic),
            mark(other_topic),
        ),
    ];
    for member in [owner, related, consultant, outsider] {
        assert_eq!(
            access.notifications(member, &elsewhere).await.unwrap(),
            vec![None; 2],
            "{member}"
        );
    }
    // Judged on the facts at delivery: a removed member gets nothing on
    // replay, the remaining members still do.
    reads
        .topics
        .lock()
        .get_mut(&topic)
        .unwrap()
        .access
        .facts
        .members
        .remove(&consultant);
    assert_eq!(
        access.notifications(consultant, &page).await.unwrap(),
        vec![None; 2]
    );
    assert_eq!(access.notifications(owner, &page).await.unwrap(), told);
    assert_eq!(
        reads.workbench_reads.load(Ordering::Relaxed),
        0,
        "notification policy never reads the workbench history"
    );
}

#[tokio::test]
async fn result_relays_notify_current_members_only_with_client_relay() {
    use ideapot_application::{
        client_relay_stream_id, ClientChannel, ClientRelayEvent as R, RelayedOfficialStanding,
        ResultReviewRelayed,
    };
    let owner = Uuid::from_u128(1);
    let related = Uuid::from_u128(2);
    let consultant = Uuid::from_u128(3);
    let outsider = Uuid::from_u128(4);
    let topic = Uuid::from_u128(100);
    let other_topic = Uuid::from_u128(101);
    let relayed = |topic_id: Uuid, result_relay: u64, standing: RelayedOfficialStanding| {
        DomainEvent::ClientRelay(R::ResultReviewRelayed(ResultReviewRelayed {
            result_relay,
            topic_id,
            topic_version: 5,
            official_event_id: Uuid::from_u128(700),
            official_version: 1,
            wording_version: 1,
            official_topic_version: 4,
            standing,
            channel: ClientChannel::Email,
            relayed_on_micros: 1_762_128_000_000_000,
            relayer: consultant,
        }))
    };
    let relay = client_relay_stream_id(topic);
    // A member who is not related relays the current official result, then
    // relays it again as under reconsideration.
    let page = vec![
        sequenced(
            1,
            relay,
            relayed(topic, 1, RelayedOfficialStanding::Current),
        ),
        sequenced(
            2,
            relay,
            relayed(
                topic,
                2,
                RelayedOfficialStanding::UnderReconsideration {
                    reconsideration: 1,
                    since_topic_version: 5,
                },
            ),
        ),
    ];
    let reads = Arc::new(NotificationReads::default());
    reads.topics.lock().insert(
        topic,
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: topic,
                    members: [owner, related, consultant].into(),
                    related: [owner, related].into(),
                    version: 5,
                },
                authorization_position: LedgerPosition(2),
            },
            events: page.iter().map(|event| event.recorded.clone()).collect(),
            handles: BTreeMap::new(),
            artifact_streams: BTreeMap::new(),
        },
    );
    let access = AccessService::new(reads.clone());
    let told = vec![Some((N::ClientRelay, topic)); 2];
    // Related or not, every current member is told only that the client
    // relay changed; one page reads facts once.
    for member in [owner, related, consultant] {
        let before = reads.policy_reads.load(Ordering::Relaxed);
        assert_eq!(
            access.notifications(member, &page).await.unwrap(),
            told,
            "{member}"
        );
        assert_eq!(reads.policy_reads.load(Ordering::Relaxed), before + 1);
    }
    assert_eq!(
        access.notifications(outsider, &page).await.unwrap(),
        vec![None; 2]
    );
    // Another topic's result relay tells nobody here.
    let elsewhere = vec![sequenced(
        3,
        client_relay_stream_id(other_topic),
        relayed(other_topic, 1, RelayedOfficialStanding::Current),
    )];
    for member in [owner, related, consultant, outsider] {
        assert_eq!(
            access.notifications(member, &elsewhere).await.unwrap(),
            vec![None],
            "{member}"
        );
    }
    // Judged on the facts at delivery: a removed member gets nothing on
    // replay, the remaining members still do.
    reads
        .topics
        .lock()
        .get_mut(&topic)
        .unwrap()
        .access
        .facts
        .members
        .remove(&consultant);
    assert_eq!(
        access.notifications(consultant, &page).await.unwrap(),
        vec![None; 2]
    );
    assert_eq!(access.notifications(owner, &page).await.unwrap(), told);
    assert_eq!(access.notifications(related, &page).await.unwrap(), told);
    assert_eq!(
        reads.workbench_reads.load(Ordering::Relaxed),
        0,
        "notification policy never reads the workbench history"
    );
}

#[tokio::test]
async fn client_reviews_notify_current_members_and_a_marked_batch_every_changed_section() {
    use ideapot_application::{
        client_relay_stream_id, review_context_cause, ClientChannel, ClientContextTarget,
        ClientRelayEvent as R, ClientReviewOutcome, ClientReviewRecorded, ClientReviewReplaces,
        MaterialCitation,
    };
    let owner = Uuid::from_u128(1);
    let related = Uuid::from_u128(2);
    let consultant = Uuid::from_u128(3);
    let outsider = Uuid::from_u128(4);
    let topic = Uuid::from_u128(100);
    let other_topic = Uuid::from_u128(101);
    let content = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    let accepted = |topic_id: Uuid| ClientReviewRecorded {
        review: 1,
        review_id: Uuid::from_u128(800),
        topic_id,
        topic_version: 4,
        result_relay: 1,
        official_version: 1,
        outcome: ClientReviewOutcome::Accepted,
        quote: content(901),
        speaker: content(902),
        channel: ClientChannel::Meeting,
        source_time_micros: 1_762_128_000_000_000,
        evidence: Some(MaterialCitation {
            material_id: Uuid::from_u128(903),
            version: 1,
        }),
        replaces: None,
        changes: None,
        recorder: consultant,
    };
    let marked = ClientReviewRecorded {
        review: 2,
        review_id: Uuid::from_u128(801),
        outcome: ClientReviewOutcome::ChangeRequested,
        evidence: None,
        replaces: Some(ClientReviewReplaces::LaterResponse { review: 1 }),
        changes: Some(vec![ClientContextTarget::Decision {
            id: decision_stream_id(topic),
            version: 1,
        }]),
        ..accepted(topic)
    };
    // The marked response is the page's second event, so its header event
    // id is `Uuid::from_u128(2)`.
    let cause = review_context_cause(Uuid::from_u128(2), &marked).expect("a marked response");
    let relay = client_relay_stream_id(topic);
    let page = vec![
        sequenced(
            1,
            relay,
            DomainEvent::ClientRelay(R::ClientReviewRecorded(accepted(topic))),
        ),
        sequenced(
            2,
            relay,
            DomainEvent::ClientRelay(R::ClientReviewRecorded(marked)),
        ),
        sequenced(
            3,
            topic,
            DomainEvent::TopicContextAdvanced(ideapot_domain::topic::TopicContextAdvanced {
                schema_version: 1,
                topic_id: topic,
                material_id: None,
                material_version: None,
                cause: Some(cause.clone()),
                advanced_by: consultant,
            }),
        ),
        sequenced(
            4,
            official_stream_id(topic),
            DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
                ReconsiderationOpened {
                    reconsideration: 1,
                    topic_id: topic,
                    decision_id: decision_stream_id(topic),
                    official_version: 1,
                    official_event_id: Uuid::from_u128(700),
                    agreed_topic_version: 4,
                    topic_version: 5,
                    causes: vec![cause],
                },
            )),
        ),
    ];
    let reads = Arc::new(NotificationReads::default());
    reads.topics.lock().insert(
        topic,
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: topic,
                    members: [owner, related, consultant].into(),
                    related: [owner, related].into(),
                    version: 5,
                },
                authorization_position: LedgerPosition(4),
            },
            events: page.iter().map(|event| event.recorded.clone()).collect(),
            handles: BTreeMap::new(),
            artifact_streams: BTreeMap::new(),
        },
    );
    let access = AccessService::new(reads.clone());
    let told = vec![
        Some((N::ClientRelay, topic)),
        Some((N::ClientRelay, topic)),
        Some((N::Topic, topic)),
        Some((N::Agreement, topic)),
    ];
    // Related, recorder or neither, every current member is told only which
    // sections changed (no outcome, words or evidence); one page of one topic
    // reads its facts once.
    for member in [owner, related, consultant] {
        let before = reads.policy_reads.load(Ordering::Relaxed);
        assert_eq!(
            access.notifications(member, &page).await.unwrap(),
            told,
            "{member}"
        );
        assert_eq!(reads.policy_reads.load(Ordering::Relaxed), before + 1);
    }
    // A review-status attention item is related-member-only, but this
    // transport row still reaches every current member, including its recorder.
    for member in [owner, related, consultant] {
        assert_eq!(
            access.notifications(member, &page[..1]).await.unwrap(),
            vec![Some((N::ClientRelay, topic))],
            "client review response: {member}"
        );
    }
    assert_eq!(
        access.notifications(outsider, &page).await.unwrap(),
        vec![None; 4]
    );
    // Another topic's response tells nobody here.
    let elsewhere = vec![sequenced(
        5,
        client_relay_stream_id(other_topic),
        DomainEvent::ClientRelay(R::ClientReviewRecorded(accepted(other_topic))),
    )];
    for member in [owner, related, consultant, outsider] {
        assert_eq!(
            access.notifications(member, &elsewhere).await.unwrap(),
            vec![None],
            "{member}"
        );
    }
    // Judged on the facts at delivery: a removed member gets nothing on
    // replay, the remaining members still do.
    reads
        .topics
        .lock()
        .get_mut(&topic)
        .unwrap()
        .access
        .facts
        .members
        .remove(&consultant);
    assert_eq!(
        access.notifications(consultant, &page).await.unwrap(),
        vec![None; 4]
    );
    assert_eq!(access.notifications(owner, &page).await.unwrap(), told);
    assert_eq!(
        reads.workbench_reads.load(Ordering::Relaxed),
        0,
        "notification policy never reads the workbench history"
    );
}

#[tokio::test]
async fn client_opinions_and_interpretation_claims_notify_members_with_their_existing_kinds() {
    use ideapot_application::{
        client_relay_stream_id, ClaimRecorded, ClaimReviewed, ClientChannel, ClientRelayEvent as R,
        ClientStatementCitation, ClientStatementKind, ClientStatementRecorded, ContributionForm,
        EpistemicState,
    };
    let owner = Uuid::from_u128(1);
    let related = Uuid::from_u128(2);
    let consultant = Uuid::from_u128(3);
    let outsider = Uuid::from_u128(4);
    let topic = Uuid::from_u128(100);
    let other_topic = Uuid::from_u128(101);
    let claim = Uuid::from_u128(500);
    let content = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    let opinion = |topic_id: Uuid| {
        DomainEvent::ClientRelay(R::ClientStatementRecorded(ClientStatementRecorded {
            statement: 1,
            statement_id: Uuid::from_u128(800),
            topic_id,
            topic_version: 4,
            kind: ClientStatementKind::Opinion,
            quote: content(901),
            speaker: content(902),
            channel: ClientChannel::Meeting,
            source_time_micros: 1_762_128_000_000_000,
            recorder: consultant,
            changes: None,
            supersedes: None,
        }))
    };
    let cited = vec![ClientStatementCitation {
        statement_id: Uuid::from_u128(800),
        version: 1,
    }];
    // The consultant's unprompted client opinion, then the owner's claim
    // interpreting it and the review that clears the citation.
    let page = vec![
        sequenced(1, client_relay_stream_id(topic), opinion(topic)),
        sequenced(
            2,
            claim,
            DomainEvent::ClaimRecorded(ClaimRecorded {
                schema_version: 1,
                claim_id: claim,
                topic_id: topic,
                body: content(903),
                form: ContributionForm::Claim,
                state: EpistemicState::Uncertainty,
                evidence: Vec::new(),
                condition: None,
                scope: None,
                review_result: None,
                contributor: owner,
                interprets: Some(cited),
                proposal_origin: None,
            }),
        ),
        sequenced(
            3,
            claim,
            DomainEvent::ClaimReviewed(ClaimReviewed {
                schema_version: 1,
                claim_id: claim,
                topic_id: topic,
                state: EpistemicState::Uncertainty,
                evidence: Vec::new(),
                condition: None,
                result: content(904),
                reviewer: owner,
                interprets: Some(Vec::new()),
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
                    members: [owner, related, consultant].into(),
                    related: [owner, related].into(),
                    version: 4,
                },
                authorization_position: LedgerPosition(3),
            },
            events: page.iter().map(|event| event.recorded.clone()).collect(),
            handles: BTreeMap::new(),
            artifact_streams: BTreeMap::new(),
        },
    );
    let access = AccessService::new(reads.clone());
    // No new kind: the opinion is a client relay change and the
    // interpretation is a claim change, for every current member alike.
    let told = vec![
        Some((N::ClientRelay, topic)),
        Some((N::Claim, topic)),
        Some((N::Claim, topic)),
    ];
    for member in [owner, related, consultant] {
        let before = reads.policy_reads.load(Ordering::Relaxed);
        assert_eq!(
            access.notifications(member, &page).await.unwrap(),
            told,
            "{member}"
        );
        assert_eq!(reads.policy_reads.load(Ordering::Relaxed), before + 1);
    }
    assert_eq!(
        access.notifications(outsider, &page).await.unwrap(),
        vec![None; 3]
    );
    // Another topic's opinion tells nobody here.
    let elsewhere = vec![sequenced(
        4,
        client_relay_stream_id(other_topic),
        opinion(other_topic),
    )];
    for member in [owner, related, consultant, outsider] {
        assert_eq!(
            access.notifications(member, &elsewhere).await.unwrap(),
            vec![None],
            "{member}"
        );
    }
    // Judged on the facts at delivery: a removed member gets nothing on
    // replay, the remaining members still do.
    reads
        .topics
        .lock()
        .get_mut(&topic)
        .unwrap()
        .access
        .facts
        .members
        .remove(&consultant);
    assert_eq!(
        access.notifications(consultant, &page).await.unwrap(),
        vec![None; 3]
    );
    assert_eq!(access.notifications(related, &page).await.unwrap(), told);
    assert_eq!(
        reads.workbench_reads.load(Ordering::Relaxed),
        0,
        "notification policy never reads the workbench history"
    );
}

#[tokio::test]
async fn a_marked_client_statement_batch_notifies_current_members_with_every_changed_section() {
    use ideapot_application::{
        client_relay_stream_id, context_cause, ClientChannel, ClientContextTarget,
        ClientRelayEvent as R, ClientStatementKind, ClientStatementRecorded,
    };
    let owner = Uuid::from_u128(1);
    let related = Uuid::from_u128(2);
    let consultant = Uuid::from_u128(3);
    let outsider = Uuid::from_u128(4);
    let topic = Uuid::from_u128(100);
    let other_topic = Uuid::from_u128(101);
    let content = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    let statement = |topic_id: Uuid| ClientStatementRecorded {
        statement: 1,
        statement_id: Uuid::from_u128(800),
        topic_id,
        topic_version: 4,
        kind: ClientStatementKind::Answer { question: 1 },
        quote: content(901),
        speaker: content(902),
        channel: ClientChannel::Meeting,
        source_time_micros: 1_762_128_000_000_000,
        recorder: consultant,
        changes: Some(vec![
            ClientContextTarget::Claim {
                id: Uuid::from_u128(500),
                version: 1,
            },
            ClientContextTarget::Decision {
                id: decision_stream_id(topic_id),
                version: 1,
            },
        ]),
        supersedes: None,
    };
    // The statement is the page's first event, so its header event id is
    // `Uuid::from_u128(1)`.
    let cause = context_cause(Uuid::from_u128(1), &statement(topic)).expect("a marked statement");
    // The marked answer's batch: the statement, the caused advance, the
    // opening and the halt of one irreversible execution.
    let page = vec![
        sequenced(
            1,
            client_relay_stream_id(topic),
            DomainEvent::ClientRelay(R::ClientStatementRecorded(statement(topic))),
        ),
        sequenced(
            2,
            topic,
            DomainEvent::TopicContextAdvanced(ideapot_domain::topic::TopicContextAdvanced {
                schema_version: 1,
                topic_id: topic,
                material_id: None,
                material_version: None,
                cause: Some(cause.clone()),
                advanced_by: consultant,
            }),
        ),
        sequenced(
            3,
            official_stream_id(topic),
            DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
                ReconsiderationOpened {
                    reconsideration: 1,
                    topic_id: topic,
                    decision_id: decision_stream_id(topic),
                    official_version: 1,
                    official_event_id: Uuid::from_u128(700),
                    agreed_topic_version: 4,
                    topic_version: 5,
                    causes: vec![cause],
                },
            )),
        ),
        sequenced(
            4,
            execution_stream_id(topic),
            DomainEvent::Execution(ExecutionEvent::JudgmentRequested(
                ExecutionJudgmentRequested {
                    execution_id: Uuid::from_u128(600),
                    topic_id: topic,
                    topic_version: 5,
                    round: 1,
                    reconsideration: 1,
                    official_version: 1,
                    effect: JudgmentRequestEffect::Halted,
                },
            )),
        ),
    ];
    let reads = Arc::new(NotificationReads::default());
    reads.topics.lock().insert(
        topic,
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: topic,
                    members: [owner, related, consultant].into(),
                    related: [owner, related].into(),
                    version: 5,
                },
                authorization_position: LedgerPosition(4),
            },
            events: page.iter().map(|event| event.recorded.clone()).collect(),
            handles: BTreeMap::new(),
            artifact_streams: BTreeMap::new(),
        },
    );
    let access = AccessService::new(reads.clone());
    let told = vec![
        Some((N::ClientRelay, topic)),
        Some((N::Topic, topic)),
        Some((N::Agreement, topic)),
        Some((N::Execution, topic)),
    ];
    // Related, recorder or neither, every current member is told only which
    // sections changed (no words, speaker or marked records); one page of one
    // topic reads its facts once.
    for member in [owner, related, consultant] {
        let before = reads.policy_reads.load(Ordering::Relaxed);
        assert_eq!(
            access.notifications(member, &page).await.unwrap(),
            told,
            "{member}"
        );
        assert_eq!(reads.policy_reads.load(Ordering::Relaxed), before + 1);
    }
    // K1/K3 eligibility never filters the marked answer's content-free row.
    for member in [owner, related, consultant] {
        assert_eq!(
            access.notifications(member, &page[..2]).await.unwrap(),
            vec![Some((N::ClientRelay, topic)), Some((N::Topic, topic))],
            "marked client answer: {member}"
        );
    }
    assert_eq!(
        access.notifications(outsider, &page).await.unwrap(),
        vec![None; 4]
    );
    // Another topic's marked statement tells nobody here.
    let elsewhere = vec![sequenced(
        5,
        client_relay_stream_id(other_topic),
        DomainEvent::ClientRelay(R::ClientStatementRecorded(statement(other_topic))),
    )];
    for member in [owner, related, consultant, outsider] {
        assert_eq!(
            access.notifications(member, &elsewhere).await.unwrap(),
            vec![None],
            "{member}"
        );
    }
    // Judged on the facts at delivery: a removed member gets nothing on
    // replay, the remaining members still do.
    reads
        .topics
        .lock()
        .get_mut(&topic)
        .unwrap()
        .access
        .facts
        .members
        .remove(&related);
    assert_eq!(
        access.notifications(related, &page).await.unwrap(),
        vec![None; 4]
    );
    assert_eq!(access.notifications(consultant, &page).await.unwrap(), told);
    assert_eq!(
        reads.workbench_reads.load(Ordering::Relaxed),
        0,
        "notification policy never reads the workbench history"
    );
}

#[tokio::test]
async fn client_statement_revisions_notify_current_members_with_every_changed_section() {
    use ideapot_application::{
        client_relay_stream_id, revision_cause, ClientChannel, ClientRelayEvent as R,
        ClientStatementCorrected, ClientStatementKind, ClientStatementRecorded,
    };
    let owner = Uuid::from_u128(1);
    let related = Uuid::from_u128(2);
    let consultant = Uuid::from_u128(3);
    let outsider = Uuid::from_u128(4);
    let topic = Uuid::from_u128(100);
    let other_topic = Uuid::from_u128(101);
    let first = Uuid::from_u128(800);
    let later = Uuid::from_u128(801);
    let content = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    // The consultant corrects the answer they recorded.
    let corrected = |topic_id: Uuid| {
        DomainEvent::ClientRelay(R::ClientStatementCorrected(ClientStatementCorrected {
            statement: 1,
            statement_id: first,
            topic_id,
            topic_version: 4,
            version: 2,
            quote: content(901),
            speaker: content(902),
            channel: ClientChannel::Email,
            source_time_micros: 1_762_128_000_000_000,
            reason: content(903),
            corrected_by: consultant,
        }))
    };
    // The owner records what the client said later instead.
    let superseding = |topic_id: Uuid| {
        DomainEvent::ClientRelay(R::ClientStatementRecorded(ClientStatementRecorded {
            statement: 2,
            statement_id: later,
            topic_id,
            topic_version: 5,
            kind: ClientStatementKind::Answer { question: 1 },
            quote: content(904),
            speaker: content(905),
            channel: ClientChannel::Call,
            source_time_micros: 1_762_128_000_000_000,
            recorder: owner,
            changes: None,
            supersedes: Some(1),
        }))
    };
    let advanced = |cause, advanced_by| {
        DomainEvent::TopicContextAdvanced(ideapot_domain::topic::TopicContextAdvanced {
            schema_version: 1,
            topic_id: topic,
            material_id: None,
            material_version: None,
            cause: Some(cause),
            advanced_by,
        })
    };
    let relay = client_relay_stream_id(topic);
    // A cited answer's correction batch (the correction, the caused advance,
    // the opening and the halt of one irreversible execution), then a later
    // statement superseding it with its own caused advance. Header event ids
    // are the page positions.
    let correction_cause = revision_cause(Uuid::from_u128(1), first);
    let page = vec![
        sequenced(1, relay, corrected(topic)),
        sequenced(2, topic, advanced(correction_cause.clone(), consultant)),
        sequenced(
            3,
            official_stream_id(topic),
            DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
                ReconsiderationOpened {
                    reconsideration: 1,
                    topic_id: topic,
                    decision_id: decision_stream_id(topic),
                    official_version: 1,
                    official_event_id: Uuid::from_u128(700),
                    agreed_topic_version: 4,
                    topic_version: 5,
                    causes: vec![correction_cause],
                },
            )),
        ),
        sequenced(
            4,
            execution_stream_id(topic),
            DomainEvent::Execution(ExecutionEvent::JudgmentRequested(
                ExecutionJudgmentRequested {
                    execution_id: Uuid::from_u128(600),
                    topic_id: topic,
                    topic_version: 5,
                    round: 1,
                    reconsideration: 1,
                    official_version: 1,
                    effect: JudgmentRequestEffect::Halted,
                },
            )),
        ),
        sequenced(5, relay, superseding(topic)),
        sequenced(
            6,
            topic,
            advanced(revision_cause(Uuid::from_u128(5), later), owner),
        ),
    ];
    let reads = Arc::new(NotificationReads::default());
    reads.topics.lock().insert(
        topic,
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: topic,
                    members: [owner, related, consultant].into(),
                    related: [owner, related].into(),
                    version: 6,
                },
                authorization_position: LedgerPosition(6),
            },
            events: page.iter().map(|event| event.recorded.clone()).collect(),
            handles: BTreeMap::new(),
            artifact_streams: BTreeMap::new(),
        },
    );
    let access = AccessService::new(reads.clone());
    // No new kind: a correction or a later statement is a client relay
    // change, its reaction the sections it changed.
    let told = vec![
        Some((N::ClientRelay, topic)),
        Some((N::Topic, topic)),
        Some((N::Agreement, topic)),
        Some((N::Execution, topic)),
        Some((N::ClientRelay, topic)),
        Some((N::Topic, topic)),
    ];
    // Related, recorder or neither, every current member is told only which
    // sections changed (no words, reason or speaker); one page of one topic
    // reads its facts once.
    for member in [owner, related, consultant] {
        let before = reads.policy_reads.load(Ordering::Relaxed);
        assert_eq!(
            access.notifications(member, &page).await.unwrap(),
            told,
            "{member}"
        );
        assert_eq!(reads.policy_reads.load(Ordering::Relaxed), before + 1);
    }
    assert_eq!(
        access.notifications(outsider, &page).await.unwrap(),
        vec![None; 6]
    );
    // Another topic's correction and later statement tell nobody here.
    let elsewhere = vec![
        sequenced(
            7,
            client_relay_stream_id(other_topic),
            corrected(other_topic),
        ),
        sequenced(
            8,
            client_relay_stream_id(other_topic),
            superseding(other_topic),
        ),
    ];
    for member in [owner, related, consultant, outsider] {
        assert_eq!(
            access.notifications(member, &elsewhere).await.unwrap(),
            vec![None; 2],
            "{member}"
        );
    }
    // Judged on the facts at delivery: the removed recorder gets nothing on
    // replay, the remaining members still do.
    reads
        .topics
        .lock()
        .get_mut(&topic)
        .unwrap()
        .access
        .facts
        .members
        .remove(&consultant);
    assert_eq!(
        access.notifications(consultant, &page).await.unwrap(),
        vec![None; 6]
    );
    assert_eq!(access.notifications(related, &page).await.unwrap(), told);
    assert_eq!(
        reads.workbench_reads.load(Ordering::Relaxed),
        0,
        "notification policy never reads the workbench history"
    );
}

#[tokio::test]
async fn client_question_relays_and_no_responses_notify_current_members_only_with_client_relay() {
    use ideapot_application::{
        client_relay_stream_id, ClientChannel, ClientNoResponseRecorded, ClientQuestionRelayed,
        ClientRelayEvent as R,
    };
    let owner = Uuid::from_u128(1);
    let related = Uuid::from_u128(2);
    let consultant = Uuid::from_u128(3);
    let outsider = Uuid::from_u128(4);
    let topic = Uuid::from_u128(100);
    let other_topic = Uuid::from_u128(101);
    let relayed = |topic_id: Uuid| {
        DomainEvent::ClientRelay(R::ClientQuestionRelayed(ClientQuestionRelayed {
            relay: 1,
            question: 1,
            topic_id,
            topic_version: 4,
            channel: ClientChannel::Email,
            relayed_on_micros: 1_762_128_000_000_000,
            relayer: consultant,
        }))
    };
    let no_response = |topic_id: Uuid| {
        DomainEvent::ClientRelay(R::ClientNoResponseRecorded(ClientNoResponseRecorded {
            no_response: 1,
            question: 1,
            relay: 1,
            topic_id,
            topic_version: 4,
            checked_on_micros: 1_762_732_800_000_000,
            reason: ContentRef {
                content_id: Uuid::from_u128(903),
                version: 1,
            },
            recorder: related,
        }))
    };
    let relay = client_relay_stream_id(topic);
    // A member who is not related records the relay, a related member the
    // client's no response.
    let page = vec![
        sequenced(1, relay, relayed(topic)),
        sequenced(2, relay, no_response(topic)),
    ];
    let reads = Arc::new(NotificationReads::default());
    reads.topics.lock().insert(
        topic,
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: topic,
                    members: [owner, related, consultant].into(),
                    related: [owner, related].into(),
                    version: 4,
                },
                authorization_position: LedgerPosition(2),
            },
            events: page.iter().map(|event| event.recorded.clone()).collect(),
            handles: BTreeMap::new(),
            artifact_streams: BTreeMap::new(),
        },
    );
    let access = AccessService::new(reads.clone());
    let told = vec![Some((N::ClientRelay, topic)); 2];
    // Related or not, every current member is told only that the client
    // relay changed (no question, channel, date or reason); no new kind.
    for member in [owner, related, consultant] {
        let before = reads.policy_reads.load(Ordering::Relaxed);
        assert_eq!(
            access.notifications(member, &page).await.unwrap(),
            told,
            "{member}"
        );
        assert_eq!(reads.policy_reads.load(Ordering::Relaxed), before + 1);
    }
    assert_eq!(
        access.notifications(outsider, &page).await.unwrap(),
        vec![None; 2]
    );
    // Another topic's relay records tell nobody here.
    let elsewhere = vec![
        sequenced(3, client_relay_stream_id(other_topic), relayed(other_topic)),
        sequenced(
            4,
            client_relay_stream_id(other_topic),
            no_response(other_topic),
        ),
    ];
    for member in [owner, related, consultant, outsider] {
        assert_eq!(
            access.notifications(member, &elsewhere).await.unwrap(),
            vec![None; 2],
            "{member}"
        );
    }
    // Judged on the facts at delivery: the removed relayer gets nothing on
    // replay, the remaining members still do.
    reads
        .topics
        .lock()
        .get_mut(&topic)
        .unwrap()
        .access
        .facts
        .members
        .remove(&consultant);
    assert_eq!(
        access.notifications(consultant, &page).await.unwrap(),
        vec![None; 2]
    );
    assert_eq!(access.notifications(owner, &page).await.unwrap(), told);
    assert_eq!(
        reads.workbench_reads.load(Ordering::Relaxed),
        0,
        "notification policy never reads the workbench history"
    );
}

#[tokio::test]
async fn concept_events_notify_current_members_only_with_concept() {
    use ideapot_application::{
        concept_stream_id, ConceptCreated, ConceptEvent, ConceptSource, MeaningAdded,
    };
    let owner = Uuid::from_u128(1);
    let related = Uuid::from_u128(2);
    let consultant = Uuid::from_u128(3);
    let outsider = Uuid::from_u128(4);
    let topic = Uuid::from_u128(100);
    let other_topic = Uuid::from_u128(101);
    let content = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    let created = |topic_id: Uuid| {
        DomainEvent::Concept(ConceptEvent::ConceptCreated(ConceptCreated {
            topic_id,
            topic_version: 4,
            concept: 1,
            meaning: 1,
            version: 1,
            term: content(900),
            text: content(901),
            author: consultant,
            // A private source never changes who is told, nor what.
            sources: vec![ConceptSource::Material {
                material_id: Uuid::from_u128(902),
                version: 1,
            }],
        }))
    };
    let added = DomainEvent::Concept(ConceptEvent::MeaningAdded(MeaningAdded {
        topic_id: topic,
        topic_version: 4,
        concept: 1,
        meaning: 2,
        version: 1,
        text: content(903),
        author: owner,
        sources: Vec::new(),
    }));
    let stream = concept_stream_id(topic);
    let page = vec![
        sequenced(1, stream, created(topic)),
        sequenced(2, stream, added),
    ];
    let reads = Arc::new(NotificationReads::default());
    reads.topics.lock().insert(
        topic,
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: topic,
                    members: [owner, related, consultant].into(),
                    related: [owner].into(),
                    version: 4,
                },
                authorization_position: LedgerPosition(2),
            },
            events: page.iter().map(|event| event.recorded.clone()).collect(),
            handles: BTreeMap::new(),
            artifact_streams: BTreeMap::new(),
        },
    );
    let access = AccessService::new(reads.clone());
    let told = vec![Some((N::Concept, topic)); 2];
    // Related or not, every current member is told only that the concepts
    // changed (no term, meaning, source or author); one page reads facts once.
    for member in [owner, related, consultant] {
        let before = reads.policy_reads.load(Ordering::Relaxed);
        assert_eq!(
            access.notifications(member, &page).await.unwrap(),
            told,
            "{member}"
        );
        assert_eq!(reads.policy_reads.load(Ordering::Relaxed), before + 1);
    }
    assert_eq!(
        access.notifications(outsider, &page).await.unwrap(),
        vec![None; 2]
    );
    // Another topic's concept tells nobody here.
    let elsewhere = vec![sequenced(
        3,
        concept_stream_id(other_topic),
        created(other_topic),
    )];
    for member in [owner, related, consultant, outsider] {
        assert_eq!(
            access.notifications(member, &elsewhere).await.unwrap(),
            vec![None],
            "{member}"
        );
    }
    // Judged on the facts at delivery: a removed member (even the author) gets
    // nothing on replay, the remaining members still do.
    reads
        .topics
        .lock()
        .get_mut(&topic)
        .unwrap()
        .access
        .facts
        .members
        .remove(&consultant);
    assert_eq!(
        access.notifications(consultant, &page).await.unwrap(),
        vec![None; 2]
    );
    assert_eq!(access.notifications(owner, &page).await.unwrap(), told);
    assert_eq!(
        reads.workbench_reads.load(Ordering::Relaxed),
        0,
        "notification policy never reads the workbench history"
    );
}

#[tokio::test]
async fn a_redelivery_link_notifies_current_members_only_with_delivery() {
    use ideapot_application::{delivery_stream_id, DeliveryEvent, HandoffRedeliveryLinked};
    let owner = Uuid::from_u128(1);
    let related = Uuid::from_u128(2);
    let exporter = Uuid::from_u128(3);
    let outsider = Uuid::from_u128(4);
    let topic = Uuid::from_u128(100);
    let other_topic = Uuid::from_u128(101);
    let link = |topic_id: Uuid| {
        DomainEvent::Delivery(DeliveryEvent::HandoffRedeliveryLinked(
            HandoffRedeliveryLinked {
                topic_id,
                topic_version: 4,
                export: 2,
                previous_export: 1,
                previous_bundle_sha256: "a".repeat(64),
                linked_by: exporter,
            },
        ))
    };
    let page = vec![sequenced(1, delivery_stream_id(topic), link(topic))];
    let reads = Arc::new(NotificationReads::default());
    reads.topics.lock().insert(
        topic,
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: topic,
                    members: [owner, related, exporter].into(),
                    related: [owner].into(),
                    version: 4,
                },
                authorization_position: LedgerPosition(1),
            },
            events: page.iter().map(|event| event.recorded.clone()).collect(),
            handles: BTreeMap::new(),
            artifact_streams: BTreeMap::new(),
        },
    );
    let access = AccessService::new(reads.clone());
    // Related or not, every current member is told only that the delivery
    // records changed: no target, digest, number or person.
    for member in [owner, related, exporter] {
        assert_eq!(
            access.notifications(member, &page).await.unwrap(),
            vec![Some((N::Delivery, topic))],
            "{member}"
        );
    }
    assert_eq!(
        access.notifications(outsider, &page).await.unwrap(),
        vec![None]
    );
    let elsewhere = vec![sequenced(
        2,
        delivery_stream_id(other_topic),
        link(other_topic),
    )];
    for member in [owner, related, exporter, outsider] {
        assert_eq!(
            access.notifications(member, &elsewhere).await.unwrap(),
            vec![None],
            "{member}"
        );
    }
    // Judged on the facts at delivery: a removed exporter hears nothing on
    // replay, the others still do.
    reads
        .topics
        .lock()
        .get_mut(&topic)
        .unwrap()
        .access
        .facts
        .members
        .remove(&exporter);
    assert_eq!(
        access.notifications(exporter, &page).await.unwrap(),
        vec![None]
    );
    assert_eq!(
        access.notifications(owner, &page).await.unwrap(),
        vec![Some((N::Delivery, topic))]
    );
    assert_eq!(
        reads.workbench_reads.load(Ordering::Relaxed),
        0,
        "notification policy never reads the workbench history"
    );
}

#[tokio::test]
async fn an_export_and_a_delivery_statement_notify_current_members_only_with_delivery() {
    use ideapot_application::{
        delivery_stream_id, DeliveryEvent, HandoffDeliveryConfirmed, HandoffExported,
    };
    let owner = Uuid::from_u128(1);
    let related = Uuid::from_u128(2);
    let exporter = Uuid::from_u128(3);
    let outsider = Uuid::from_u128(4);
    let topic = Uuid::from_u128(100);
    let other_topic = Uuid::from_u128(101);
    let content = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    let exported = |topic_id: Uuid| {
        DomainEvent::Delivery(DeliveryEvent::HandoffExported(HandoffExported {
            export: 1,
            topic_id,
            exported_by: exporter,
            topic_version: 4,
            schema_version: 1,
            bundle_sha256: "a".repeat(64),
            bundle: content(901),
            target: content(902),
            purpose: content(903),
            items: Vec::new(),
            inputs: Vec::new(),
        }))
    };
    let delivered = |topic_id: Uuid| {
        DomainEvent::Delivery(DeliveryEvent::HandoffDeliveryConfirmed(
            HandoffDeliveryConfirmed {
                delivery: 1,
                export: 1,
                export_event_id: Uuid::from_u128(700),
                topic_id,
                bundle_sha256: "a".repeat(64),
                confirmed_by: exporter,
                delivered_on_micros: 86_400_000_000,
                topic_version: 4,
            },
        ))
    };
    let stream = delivery_stream_id(topic);
    let page = vec![
        sequenced(1, stream, exported(topic)),
        sequenced(2, stream, delivered(topic)),
    ];
    let reads = Arc::new(NotificationReads::default());
    reads.topics.lock().insert(
        topic,
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: topic,
                    members: [owner, related, exporter].into(),
                    related: [owner].into(),
                    version: 4,
                },
                authorization_position: LedgerPosition(1),
            },
            events: page.iter().map(|event| event.recorded.clone()).collect(),
            handles: BTreeMap::new(),
            artifact_streams: BTreeMap::new(),
        },
    );
    let access = AccessService::new(reads.clone());
    let told = vec![Some((N::Delivery, topic)); 2];
    // Related, exporter or not, every current member is told only that the
    // delivery records changed: no target, purpose, digest, number or person.
    for member in [owner, related, exporter] {
        assert_eq!(
            access.notifications(member, &page).await.unwrap(),
            told,
            "{member}"
        );
    }
    assert_eq!(
        access.notifications(outsider, &page).await.unwrap(),
        vec![None; 2]
    );
    let elsewhere = vec![
        sequenced(3, delivery_stream_id(other_topic), exported(other_topic)),
        sequenced(4, delivery_stream_id(other_topic), delivered(other_topic)),
    ];
    for member in [owner, related, exporter, outsider] {
        assert_eq!(
            access.notifications(member, &elsewhere).await.unwrap(),
            vec![None; 2],
            "{member}"
        );
    }
    // Judged on the facts at delivery: a removed exporter hears nothing on
    // replay, the others still do.
    reads
        .topics
        .lock()
        .get_mut(&topic)
        .unwrap()
        .access
        .facts
        .members
        .remove(&exporter);
    assert_eq!(
        access.notifications(exporter, &page).await.unwrap(),
        vec![None; 2]
    );
    assert_eq!(access.notifications(owner, &page).await.unwrap(), told);
    assert_eq!(
        reads.workbench_reads.load(Ordering::Relaxed),
        0,
        "notification policy never reads the workbench history"
    );
}

#[test]
fn notification_policy_snapshot_keeps_stopped_shares_and_every_registration_and_ignores_other_events(
) {
    use ideapot_application::{
        ItemShared, MaterialRevised, NotificationPolicySnapshot, ShareStopped, SharedItem,
    };
    let topic = Uuid::from_u128(100);
    let other_topic = Uuid::from_u128(101);
    let reference = ContentRef {
        content_id: Uuid::from_u128(900),
        version: 1,
    };
    let registered = |material: u128, topic_id: Uuid, audience: MaterialAudience| {
        DomainEvent::MaterialRegistered(MaterialRegistered {
            schema_version: 1,
            material_id: Uuid::from_u128(material),
            topic_id,
            title: reference.clone(),
            body: reference.clone(),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            audience,
            registered_by: Uuid::from_u128(2),
            attachment: None,
            offline: None,
            connector: None,
        })
    };
    let shared = |share: u128, material: u128| {
        DomainEvent::ItemShared(ItemShared {
            schema_version: 1,
            share_id: Uuid::from_u128(share),
            topic_id: topic,
            sharer: Uuid::from_u128(2),
            recipients: vec![Uuid::from_u128(1)],
            item: SharedItem::Material {
                material_id: Uuid::from_u128(material),
            },
        })
    };
    // Shares are recorded out of `share_id` order; the fold sorts by id and
    // keeps each share's own ledger order.
    let events: Vec<_> = [
        registered(11, topic, MaterialAudience::TopicMembers),
        shared(32, 12),
        registered(12, topic, MaterialAudience::Registrant),
        shared(31, 11),
        DomainEvent::MaterialRevised(MaterialRevised {
            schema_version: 1,
            material_id: Uuid::from_u128(12),
            topic_id: topic,
            version: 2,
            body: reference.clone(),
            reason: reference.clone(),
            revised_by: Uuid::from_u128(2),
            attachment: None,
            connector: None,
        }),
        DomainEvent::ShareStopped(ShareStopped {
            schema_version: 1,
            share_id: Uuid::from_u128(32),
            topic_id: topic,
            stopped_by: Uuid::from_u128(2),
        }),
        // A registration naming another topic stays: the stream attributed it.
        registered(13, other_topic, MaterialAudience::Registrant),
        DomainEvent::CommentAdded(CommentAdded {
            comment_id: 1,
            author_id: Uuid::from_u128(2).to_string(),
            body: "ignored".into(),
            reputation_score: ideapot_kernel::Decimal::new(100, 0),
            parent_id: None,
            visibility: CommentVisibility::Public,
        }),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, event)| sequenced(index as u64 + 1, topic, event).recorded)
    .collect();
    let access = TopicAccessSnapshot {
        facts: TopicAccessFacts {
            topic_id: topic,
            members: [Uuid::from_u128(2)].into(),
            related: Default::default(),
            version: 3,
        },
        authorization_position: LedgerPosition(8),
    };
    let snapshot = NotificationPolicySnapshot::from_events(access.clone(), &events);
    assert_eq!(snapshot.access, access);
    assert_eq!(
        snapshot
            .materials
            .iter()
            .map(|material| (material.material_id, material.topic_id))
            .collect::<Vec<_>>(),
        vec![
            (Uuid::from_u128(11), topic),
            (Uuid::from_u128(12), topic),
            (Uuid::from_u128(13), other_topic),
        ],
        "every registration, in ledger order"
    );
    assert_eq!(
        snapshot
            .shares
            .iter()
            .map(|state| {
                (
                    state.share.as_ref().map(|share| share.share_id),
                    state.stopped,
                )
            })
            .collect::<Vec<_>>(),
        vec![
            (Some(Uuid::from_u128(31)), false),
            (Some(Uuid::from_u128(32)), true),
        ],
        "stopped shares stay, ordered by share id"
    );
    let workbench = WorkbenchSnapshot {
        access,
        events: events.clone(),
        handles: BTreeMap::new(),
        artifact_streams: BTreeMap::new(),
    };
    assert_eq!(
        NotificationPolicySnapshot::from_workbench(&workbench),
        snapshot
    );
    assert_eq!(
        AccessService::<NotificationReads>::sharing_states(&workbench),
        snapshot.shares,
        "the shared fold is the one every sharing consumer uses"
    );
}
