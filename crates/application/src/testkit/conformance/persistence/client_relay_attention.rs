// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 6 entry 9: the same summary and attention transcript on every backend.
use super::officialization::officialization_events;
use super::*;
use crate::testkit::{determinism_fakes::FakeClock, inspection::contains_uuid};
use crate::{
    client_relay_stream_id, AttentionReadPorts, AttentionService, ClientChannel,
    ClientContextTarget, ClientQuestionPosed, ClientRelayEvent, ClientRelayService,
    ClientReviewOutcome, ClientReviewRecorded, ClientStatementKind, ClientStatementRecorded,
    DecisionOfficialized, OfficialAgreement, ReconsiderationEvent, ReconsiderationOpened,
    RelayedOfficialStanding, ResultReviewRelayed, TopicContextAdvanced,
};
use ideapot_wire::{AttentionScreenWire, ClientReviewOutcomeWire, ResultRelayCurrencyWire};

const TOPIC: Uuid = Uuid::from_u128(0x6A900);
const STATEMENT: Uuid = Uuid::from_u128(0x6A901);
const REVIEW: Uuid = Uuid::from_u128(0x6A902);
const OWNER_AGREE: Uuid = Uuid::from_u128(0x6A903);
const MEMBER_AGREE: Uuid = Uuid::from_u128(0x6A904);
const NOW: i64 = 1_762_300_000_000;
const TODAY: i64 = 1_762_214_400_000_000;
fn reference(n: u128) -> ContentRef {
    ContentRef {
        content_id: Uuid::from_u128(0x6A920 + n),
        version: 1,
    }
}

/// Handles are stable across account-backed and memory harnesses, exactly as
/// in the other client-relay conformance scenarios.
struct Named {
    inner: Arc<dyn WorkbenchReadPort>,
    owner: Uuid,
    member: Uuid,
}
#[async_trait]
impl WorkbenchReadPort for Named {
    async fn workbench_snapshot(
        &self,
        topic: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        Ok(self
            .inner
            .workbench_snapshot(topic)
            .await?
            .map(|mut snapshot| {
                snapshot
                    .handles
                    .insert(self.owner, "attention_owner".into());
                snapshot
                    .handles
                    .insert(self.member, "attention_member".into());
                snapshot
            }))
    }
}
struct Topics {
    access: Arc<dyn AccessReadPort>,
}
#[async_trait]
impl TopicListPort for Topics {
    async fn list_topics(
        &self,
        _viewer: Uuid,
    ) -> Result<crate::ports::topic::TopicListSnapshot, PortError> {
        let snapshot = self
            .access
            .topic_access_snapshot(TOPIC)
            .await?
            .ok_or(PortError::NotFound)?;
        let position = snapshot.authorization_position;
        Ok((
            vec![(
                TopicListItem {
                    topic_id: TOPIC,
                    title: "Client attention pilot".into(),
                    version: snapshot.facts.version,
                    cursor: String::new(),
                },
                snapshot,
            )],
            position,
        ))
    }
}

pub(super) async fn client_relay_attention(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::agreement::{decision_stream_id, official_stream_id};
    let p = h.fresh().await;
    let decision = decision_stream_id(TOPIC);
    let official = official_stream_id(TOPIC);
    let relay = client_relay_stream_id(TOPIC);
    let mut seed = batch(
        owner,
        0x6A950,
        &[
            (TOPIC, 0, 4),
            (decision, 0, 1),
            (OWNER_AGREE, 0, 1),
            (MEMBER_AGREE, 0, 1),
            (official, 0, 1),
            (relay, 0, 1),
        ],
    );
    seed.content_writes = [
        "Client attention pilot",
        "Decide the pilot",
        "Takes part",
        "SECRET wording",
        "Agree",
        "SECRET question",
        "SECRET answer",
        "SECRET speaker",
        "SECRET review",
    ]
    .into_iter()
    .enumerate()
    .map(|(n, body)| ContentWrite {
        reference: reference(n as u128),
        body: body.into(),
    })
    .collect();
    let agree = |stream: Uuid, who: Uuid| {
        DomainEvent::DecisionStatementRecorded(crate::DecisionStatementRecorded {
            schema_version: 1,
            statement_id: stream,
            decision_id: decision,
            topic_id: TOPIC,
            member: who,
            wording_version: 1,
            topic_version: 4,
            position: crate::DecisionPosition::Agree,
            reason: reference(4),
            audience: crate::StatementAudience::Holder,
        })
    };
    officialization_events(
        &mut seed,
        vec![
            DomainEvent::TopicOpened(crate::decide_open_topic(crate::OpenTopic {
                topic_id: TOPIC,
                owner_id: owner,
                title: reference(0),
                purpose: reference(1),
            })),
            DomainEvent::TopicMemberAdmitted(crate::TopicMemberAdmitted {
                schema_version: 1,
                topic_id: TOPIC,
                member_id: member,
            }),
            DomainEvent::TopicMemberRelated(crate::TopicMemberRelated {
                schema_version: 1,
                topic_id: TOPIC,
                member_id: owner,
                reason: reference(2),
            }),
            DomainEvent::TopicMemberRelated(crate::TopicMemberRelated {
                schema_version: 1,
                topic_id: TOPIC,
                member_id: member,
                reason: reference(2),
            }),
            DomainEvent::DecisionProposed(crate::DecisionProposed {
                schema_version: 1,
                decision_id: decision,
                topic_id: TOPIC,
                topic_version: 4,
                wording: reference(3),
                conditions: None,
                uncertainty: None,
                proposed_by: owner,
                premises: None,
            }),
            agree(OWNER_AGREE, owner),
            agree(MEMBER_AGREE, member),
            DomainEvent::DecisionOfficialized(DecisionOfficialized {
                schema_version: 1,
                official_version: 1,
                decision_id: decision,
                topic_id: TOPIC,
                wording_version: 1,
                topic_version: 4,
                wording: reference(3),
                conditions: None,
                uncertainty: None,
                agreements: vec![
                    OfficialAgreement {
                        member: owner,
                        statement_id: OWNER_AGREE,
                    },
                    OfficialAgreement {
                        member,
                        statement_id: MEMBER_AGREE,
                    },
                ],
                officialized_by: member,
            }),
            DomainEvent::ClientRelay(ClientRelayEvent::ClientQuestionPosed(ClientQuestionPosed {
                question: 1,
                topic_id: TOPIC,
                topic_version: 4,
                author: owner,
                body: reference(5),
            })),
        ],
    );
    let official_event = seed.events[7].header.event_id;
    p.commit
        .commit(seed)
        .await
        .expect("client_relay_attention: seed official and question");
    let mut changed = batch(
        member,
        0x6A951,
        &[(relay, 1, 1), (TOPIC, 4, 1), (official, 1, 1)],
    );
    changed.content_writes.clear();
    let source = changed.events[0].header.event_id;
    let cause = crate::ChangeCause {
        kind: crate::ChangeCauseKind::ClientStatementRecorded,
        target: crate::ChangeTarget::ClientStatement { id: STATEMENT },
        event_id: source,
    };
    officialization_events(
        &mut changed,
        vec![
            DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(
                ClientStatementRecorded {
                    statement: 1,
                    statement_id: STATEMENT,
                    topic_id: TOPIC,
                    topic_version: 4,
                    kind: ClientStatementKind::Answer { question: 1 },
                    quote: reference(6),
                    speaker: reference(7),
                    channel: ClientChannel::Email,
                    source_time_micros: TODAY,
                    recorder: member,
                    changes: Some(vec![ClientContextTarget::Decision {
                        id: decision,
                        version: 1,
                    }]),
                    supersedes: None,
                },
            )),
            DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
                schema_version: 1,
                topic_id: TOPIC,
                material_id: None,
                material_version: None,
                cause: Some(cause.clone()),
                advanced_by: member,
            }),
            DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
                ReconsiderationOpened {
                    reconsideration: 1,
                    topic_id: TOPIC,
                    decision_id: decision,
                    official_version: 1,
                    official_event_id: official_event,
                    agreed_topic_version: 4,
                    topic_version: 5,
                    causes: vec![cause],
                },
            )),
        ],
    );
    for event in &mut changed.events {
        event.header.recorded_at = NOW * 1_000;
    }
    p.commit
        .commit(changed)
        .await
        .expect("client_relay_attention: marked answer");
    let mut reviewed = batch(member, 0x6A952, &[(relay, 2, 2)]);
    reviewed.content_writes.clear();
    officialization_events(
        &mut reviewed,
        vec![
            DomainEvent::ClientRelay(ClientRelayEvent::ResultReviewRelayed(ResultReviewRelayed {
                result_relay: 1,
                topic_id: TOPIC,
                topic_version: 5,
                official_event_id: official_event,
                official_version: 1,
                wording_version: 1,
                official_topic_version: 4,
                standing: RelayedOfficialStanding::UnderReconsideration {
                    reconsideration: 1,
                    since_topic_version: 5,
                },
                channel: ClientChannel::Email,
                relayed_on_micros: TODAY,
                relayer: member,
            })),
            DomainEvent::ClientRelay(ClientRelayEvent::ClientReviewRecorded(
                ClientReviewRecorded {
                    review: 1,
                    review_id: REVIEW,
                    topic_id: TOPIC,
                    topic_version: 5,
                    result_relay: 1,
                    official_version: 1,
                    outcome: ClientReviewOutcome::Accepted,
                    quote: reference(8),
                    speaker: reference(7),
                    channel: ClientChannel::Email,
                    source_time_micros: TODAY,
                    evidence: None,
                    replaces: None,
                    changes: None,
                    recorder: member,
                },
            )),
        ],
    );
    for event in &mut reviewed.events {
        event.header.recorded_at = NOW * 1_000;
    }
    p.commit
        .commit(reviewed)
        .await
        .expect("client_relay_attention: result and response");
    let reads = Arc::new(Named {
        inner: p.workbench.clone(),
        owner,
        member,
    });
    let clock = Arc::new(FakeClock::new(NOW));
    let summary_service = ClientRelayService::new(
        reads.clone(),
        p.access.clone(),
        p.content.clone(),
        clock.clone(),
    );
    let mut expected = None;
    for (viewer, label) in [(owner, "owner"), (member, "member")] {
        let (mut summary, _) = summary_service
            .summary_reflected(viewer, TOPIC)
            .await
            .expect("client_relay_attention: summary");
        summary.read_at_micros = 0;
        assert_eq!(
            (
                summary.questions,
                summary.unconfirmed_questions,
                summary.no_response_questions,
                summary.statements
            ),
            (1, 0, 0, 1)
        );
        assert_eq!(summary.topic_version, 5);
        let current = summary.official.as_ref().unwrap();
        assert_eq!(current.official_version, 1);
        assert_eq!(
            current.latest_client_relay.as_ref().unwrap().currency,
            ResultRelayCurrencyWire::Current
        );
        assert_eq!(
            current.latest_client_review.as_ref().unwrap().outcome,
            ClientReviewOutcomeWire::Accepted
        );
        let json = serde_json::to_string(&summary).unwrap();
        assert!(!contains_uuid(&json));
        if let Some(expected) = &expected {
            assert_eq!(&json, expected);
        } else {
            expected = Some(json.clone());
        }
        transcript.push_str(&format!("client_relay_attention: {label} summary {json}\n"));
        let principal = crate::Principal {
            actor: Actor {
                kind: ActorKind::Human,
                id: viewer.to_string(),
            },
        };
        let (attention, _) = AttentionService {
            ports: AttentionReadPorts {
                topic_list: Arc::new(Topics {
                    access: p.access.clone(),
                }),
                access: p.access.clone(),
                workbench: reads.clone(),
                sessions: Some(p.sessions.clone()),
                content: p.content.clone(),
                ledger: p.reader.as_ref(),
                clock: clock.clone(),
            },
        }
        .read_reflected(&principal, Some(TOPIC))
        .await
        .expect("client_relay_attention: attention");
        let items: Vec<_> = attention
            .items
            .into_iter()
            .filter(|item| {
                item.links
                    .iter()
                    .any(|link| link.screen == AttentionScreenWire::ClientRelay)
            })
            .collect();
        assert_eq!(items.len(), if viewer == owner { 3 } else { 0 });
        let json = serde_json::to_string(&items).unwrap();
        let private = json.replace(&TOPIC.to_string(), "TOPIC");
        assert!(!contains_uuid(&private));
        assert!(!private.contains("SECRET"));
        if viewer == owner {
            assert!(items.iter().any(|item| item.reason == "Client statement 1 recorded by attention_member changed the existing context at Topic v5."));
            assert!(items.iter().any(|item| item.reason == "attention_member recorded the client's answer to your question 1 as client statement 1."));
            assert!(items.iter().any(|item| item.reason == "attention_member recorded that the client accepted official version 1 (client review response 1 to relay 1)."));
        }
        transcript.push_str(&format!("client_relay_attention: {label} items {json}\n"));
    }
}
