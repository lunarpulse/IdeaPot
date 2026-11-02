// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Agreement event persistence, reason visibility and derived projection replay.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use ideapot_adapters::pg::{
    accounts::PgAccounts, ledger::PgLedgerReader, topic_store::PgTopicStore,
};
use ideapot_application::{
    handle_membership, handle_open_topic,
    ports::{AccessReadPort, ClockPort, LedgerReaderPort, WorkbenchReadPort},
    services::{
        agreement::{handle_agreement, TopicAgreementService},
        understanding::{handle_understanding, UnderstandingReads},
    },
    Actor, ActorKind, DomainEvent, MembershipAction, MembershipRequest, OpenTopicRequest,
    Principal, Uuid,
};
use ideapot_wire::{
    AgreementActionWire, AgreementCommandWire, KeyQuestionAnswerInputWire, UnderstandingActionWire,
    UnderstandingCommandWire,
};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use std::{str::FromStr, sync::Arc};

struct Ids(std::sync::atomic::AtomicU64);
impl ideapot_application::IdPort for Ids {
    fn next_event_id(&self) -> ideapot_application::EventId {
        Uuid::from_u128(self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst) as u128)
    }
    fn next_uuid(&self) -> Uuid {
        Uuid::from_u128(u128::from(self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst)) + 1000)
    }
}
struct Clock;
impl ClockPort for Clock {
    fn now_millis(&self) -> i64 {
        1_700_000_000_000
    }
    fn freeze(&self) {}
    fn unfreeze(&self) {}
    fn is_frozen(&self) -> bool {
        false
    }
    fn has_window_elapsed(&self, _: i64, _: i64) -> bool {
        false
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

#[tokio::test]
#[ignore = "requires DATABASE_URL when run explicitly"]
async fn pg_agreement_roundtrip_visibility_idempotency_and_rebuild() {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL required");
    let options = PgConnectOptions::from_str(&url).unwrap();
    let admin = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options.clone().database("postgres"))
        .await
        .unwrap();
    let database = format!("ideapot_agreement_{}", Uuid::new_v4().simple());
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE DATABASE \"{database}\""
    )))
    .execute(&admin)
    .await
    .unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect_with(options.database(&database))
        .await
        .unwrap();
    sqlx::migrate!("../../migrations").run(&pool).await.unwrap();
    let accounts = PgAccounts::new(pool.clone());
    let owner = accounts
        .create("owner", "owner-test-password")
        .await
        .unwrap()
        .account_id;
    let member = accounts
        .create("member", "member-test-password")
        .await
        .unwrap()
        .account_id;
    let observer = accounts
        .create("observer", "observer-test-password")
        .await
        .unwrap()
        .account_id;
    let store = Arc::new(PgTopicStore::new(pool.clone(), [7; 32]));
    let ids = Ids(std::sync::atomic::AtomicU64::new(1));
    let clock = Arc::new(Clock);
    let owner_principal = principal(owner);
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &owner_principal,
        OpenTopicRequest {
            command_id: Uuid::new_v4(),
            title: "Agreement".into(),
            purpose: "Review a versioned pilot decision".into(),
        },
    )
    .await
    .unwrap();
    for (member_id, action) in [
        (member, MembershipAction::Admit),
        (observer, MembershipAction::Admit),
        (
            owner,
            MembershipAction::Relate {
                reason: "Own pilot delivery".into(),
            },
        ),
        (
            member,
            MembershipAction::Relate {
                reason: "Review pilot constraints".into(),
            },
        ),
    ] {
        handle_membership(
            store.as_ref(),
            store.clone(),
            &ids,
            clock.as_ref(),
            &owner_principal,
            MembershipRequest {
                command_id: Uuid::new_v4(),
                topic_id: topic.topic_id,
                member_id,
                action,
            },
        )
        .await
        .unwrap();
    }
    let question = handle_understanding(
        store.as_ref(),
        UnderstandingReads {
            reads: store.clone(),
            access: store.clone(),
            sessions: None,
        },
        &ids,
        clock.as_ref(),
        &owner_principal,
        UnderstandingCommandWire {
            command_id: Uuid::new_v4(),
            topic_id: topic.topic_id,
            action: UnderstandingActionWire::PoseKeyQuestion {
                question: "Which pilot scope?".into(),
            },
        },
    )
    .await
    .unwrap();
    let topic_version = store
        .topic_access_snapshot(topic.topic_id)
        .await
        .unwrap()
        .unwrap()
        .facts
        .version;
    let command = |action| AgreementCommandWire {
        command_id: Uuid::new_v4(),
        topic_id: topic.topic_id,
        action,
    };
    let propose = command(AgreementActionWire::ProposeDecision {
        topic_version,
        wording: "Run the constrained pilot".into(),
        conditions: "Keep rollback available".into(),
        uncertainty: String::new(),
        premises: Vec::new(),
    });
    let proposed = handle_agreement(
        store.as_ref(),
        store.clone(),
        store.clone(),
        &ids,
        clock.as_ref(),
        &owner_principal,
        propose.clone(),
    )
    .await
    .unwrap();
    assert_eq!(
        handle_agreement(
            store.as_ref(),
            store.clone(),
            store.clone(),
            &ids,
            clock.as_ref(),
            &owner_principal,
            propose
        )
        .await
        .unwrap(),
        proposed
    );
    for (account, position, audience, reason) in [
        (owner, "Hold", "Holder", "Private owner reservation"),
        (
            member,
            "Dissent",
            "RelatedMembers",
            "Shared member objection",
        ),
    ] {
        handle_agreement(
            store.as_ref(),
            store.clone(),
            store.clone(),
            &ids,
            clock.as_ref(),
            &principal(account),
            command(AgreementActionWire::RecordDecisionStatement {
                topic_version,
                wording_version: 1,
                position: position.into(),
                reason: reason.into(),
                audience: audience.into(),
            }),
        )
        .await
        .unwrap();
    }
    let service =
        TopicAgreementService::new(store.clone(), store.clone(), store.clone(), clock.clone());
    assert!(handle_agreement(
        store.as_ref(),
        store.clone(),
        store.clone(),
        &ids,
        clock.as_ref(),
        &owner_principal,
        command(AgreementActionWire::ProposeDecision {
            topic_version,
            wording: "Competing first proposal".into(),
            conditions: String::new(),
            uncertainty: String::new(),
            premises: Vec::new(),
        })
    )
    .await
    .is_err());
    let owner_view = service.read(owner, topic.topic_id).await.unwrap();
    let member_view = service.read(member, topic.topic_id).await.unwrap();
    let observer_view = service.read(observer, topic.topic_id).await.unwrap();
    assert_eq!(owner_view.consensus.related, 2);
    assert_eq!(owner_view.consensus.hold, 1);
    assert_eq!(owner_view.consensus.dissent, 1);
    assert_eq!(owner_view.consensus.outcome, "NotConsensus");
    assert_eq!(owner_view.decision.as_ref().unwrap().wording_version, 1);
    assert_eq!(owner_view.decision.as_ref().unwrap().uncertainty, None);
    assert!(!serde_json::to_string(&member_view)
        .unwrap()
        .contains("Private owner reservation"));
    let observer_json = serde_json::to_string(&observer_view).unwrap();
    assert!(!observer_json.contains("Private owner reservation"));
    assert!(!observer_json.contains("Shared member objection"));
    assert!(serde_json::to_string(&owner_view)
        .unwrap()
        .contains("Shared member objection"));
    for account in [owner, member] {
        handle_understanding(
            store.as_ref(),
            UnderstandingReads {
                reads: store.clone(),
                access: store.clone(),
                sessions: None,
            },
            &ids,
            clock.as_ref(),
            &principal(account),
            UnderstandingCommandWire {
                command_id: Uuid::new_v4(),
                topic_id: topic.topic_id,
                action: UnderstandingActionWire::RecordAlignment {
                    topic_version,
                    answers: vec![KeyQuestionAnswerInputWire {
                        question_id: question.target_id,
                        answer: "A constrained pilot".into(),
                        meaning_unclear: false,
                    }],
                    reason: "Scope understood".into(),
                    personal: None,
                },
            },
        )
        .await
        .unwrap();
        handle_agreement(
            store.as_ref(),
            store.clone(),
            store.clone(),
            &ids,
            clock.as_ref(),
            &principal(account),
            command(AgreementActionWire::RecordDecisionStatement {
                topic_version,
                wording_version: 1,
                position: "Agree".into(),
                reason: "Scope accepted".into(),
                audience: "RelatedMembers".into(),
            }),
        )
        .await
        .unwrap();
    }
    let consensus = service.read(owner, topic.topic_id).await.unwrap();
    assert_eq!(consensus.consensus.outcome, "Consensus");
    assert_eq!(consensus.consensus.agree, 2);
    handle_agreement(
        store.as_ref(),
        store.clone(),
        store.clone(),
        &ids,
        clock.as_ref(),
        &owner_principal,
        command(AgreementActionWire::ReviseDecision {
            topic_version,
            wording_version: 1,
            wording: "Run a smaller constrained pilot".into(),
            conditions: "Keep rollback available".into(),
            uncertainty: "Recruitment timing".into(),
            reason: "Reduce exposure".into(),
            premises: Vec::new(),
        }),
    )
    .await
    .unwrap();
    let before = service.read(owner, topic.topic_id).await.unwrap();
    let member_before = service.read(member, topic.topic_id).await.unwrap();
    let observer_before = service.read(observer, topic.topic_id).await.unwrap();
    assert_eq!(before.decision.as_ref().unwrap().wording_version, 2);
    assert_eq!(before.decision.as_ref().unwrap().earlier_versions.len(), 1);
    assert_eq!(before.consensus.not_stated, 2);
    assert_eq!(before.history.len(), 4);
    assert_eq!(before.topic_version, topic_version);
    let snapshot = store
        .workbench_snapshot(topic.topic_id)
        .await
        .unwrap()
        .unwrap();
    let agreement_events = snapshot
        .events
        .iter()
        .filter(|event| {
            matches!(
                event.event,
                DomainEvent::DecisionProposed(_)
                    | DomainEvent::DecisionRevised(_)
                    | DomainEvent::DecisionStatementRecorded(_)
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(agreement_events.len(), 6);
    let ledger = PgLedgerReader::new(pool.clone());
    for event in agreement_events {
        let persisted = ledger.load_events(event.header.stream_id).await.unwrap();
        assert!(persisted.contains(event));
        assert_eq!(
            event.header.payload,
            ideapot_application::canonicalize(&event.event)
        );
        let wire = ideapot_adapters::event_wire::recorded_event_to_wire(event).unwrap();
        let reconstructed = match wire.kind.as_str() {
            "DecisionProposed" => DomainEvent::DecisionProposed(
                serde_json::from_value::<ideapot_application::DecisionProposed>(wire.payload)
                    .unwrap(),
            ),
            "DecisionRevised" => DomainEvent::DecisionRevised(
                serde_json::from_value::<ideapot_application::DecisionRevised>(wire.payload)
                    .unwrap(),
            ),
            "DecisionStatementRecorded" => DomainEvent::DecisionStatementRecorded(
                serde_json::from_value::<ideapot_application::DecisionStatementRecorded>(
                    wire.payload,
                )
                .unwrap(),
            ),
            kind => panic!("unexpected agreement wire kind: {kind}"),
        };
        assert_eq!(reconstructed, event.event);
    }
    // Drop derived indexes only; catch-up must rediscover decision and statement streams.
    for table in [
        "topic_workbench_stream_projection",
        "topic_related_projection",
        "topic_member_projection",
        "topic_access_version_projection",
        "topic_list_projection",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM {table}")))
            .execute(&pool)
            .await
            .unwrap();
    }
    sqlx::query(
        "INSERT INTO projection_state_versions (projection_name, generation, checkpoint) \
         VALUES ('topic_projection', 0, 0) \
         ON CONFLICT (projection_name) DO UPDATE SET checkpoint = 0",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(service.read(owner, topic.topic_id).await.unwrap(), before);
    assert_eq!(
        service.read(member, topic.topic_id).await.unwrap(),
        member_before
    );
    assert_eq!(
        service.read(observer, topic.topic_id).await.unwrap(),
        observer_before
    );
    assert_eq!(
        store
            .workbench_snapshot(topic.topic_id)
            .await
            .unwrap()
            .unwrap()
            .events,
        snapshot.events
    );
    let projected_version: i64 = sqlx::query_scalar(
        "SELECT stream_version FROM topic_access_version_projection WHERE topic_id = $1",
    )
    .bind(topic.topic_id.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(u64::try_from(projected_version).unwrap(), topic_version);
    pool.close().await;
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP DATABASE \"{database}\"")))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}
