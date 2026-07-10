use sqlx::postgres::PgPoolOptions;
use testcontainers_modules::postgres::Postgres;
use testcontainers_modules::testcontainers::{runners::AsyncRunner, ImageExt};

use ideapot_adapters::changefeed::{parse_doorbell_payload, PgChangeFeed};
use ideapot_adapters::pg::ledger::make_pg_ledger;
use ideapot_application::ports::{
    change_feed::{ChangeDoorbell, ChangeFeedError, ChangeFeedPort},
    ledger::LedgerWriterPort,
};
use ideapot_application::{
    canonicalize, Actor, ActorKind, CommentAdded, CommentVisibility, DomainEvent, EventHeader,
    RecordedDomainEvent, Uuid,
};
use ideapot_kernel::Decimal;

#[test]
fn notify_payload_is_exactly_one_bigint_cursor() {
    assert_eq!(
        parse_doorbell_payload("17"),
        Ok(ChangeDoorbell { cursor: 17 })
    );
    assert_eq!(
        parse_doorbell_payload("-1"),
        Err(ChangeFeedError::InvalidPayload("-1".to_owned()))
    );
    assert_eq!(
        parse_doorbell_payload(r#"{"cursor":17,"event":{"fake":true}}"#),
        Err(ChangeFeedError::InvalidPayload(
            r#"{"cursor":17,"event":{"fake":true}}"#.to_owned()
        ))
    );
    assert_eq!(
        parse_doorbell_payload(&(u64::try_from(i64::MAX).unwrap() + 1).to_string()),
        Err(ChangeFeedError::InvalidPayload(
            (u64::try_from(i64::MAX).unwrap() + 1).to_string()
        ))
    );
}

#[tokio::test]
#[ignore = "requires Docker for testcontainers"]
async fn pg_trigger_notifies_only_the_inserted_sequence_number() {
    let container = Postgres::default()
        .with_tag("18-alpine")
        .start()
        .await
        .expect("postgres container");
    let port = container
        .get_host_port_ipv4(5432)
        .await
        .expect("postgres port");
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&format!(
            "postgres://postgres:postgres@localhost:{port}/postgres"
        ))
        .await
        .expect("pool");
    sqlx::migrate!("../../migrations")
        .run(&pool)
        .await
        .expect("migrations");

    let mut feed = PgChangeFeed::connect(&pool).await.expect("LISTEN");
    let (writer, _) = make_pg_ledger(pool);
    let stream_id = Uuid::new_v4();
    let event = DomainEvent::CommentAdded(CommentAdded {
        comment_id: 1,
        author_id: "changefeed-test".to_owned(),
        body: "doorbell".to_owned(),
        reputation_score: Decimal::ONE,
        parent_id: None,
        visibility: CommentVisibility::Public,
    });
    let recorded = RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: 901,
            actor: Actor {
                kind: ActorKind::Human,
                id: "changefeed-test".to_owned(),
            },
            recorded_at: 1_700_000_901,
            stream_id,
            payload: canonicalize(&event),
        },
        event,
    };
    let append = writer
        .append(stream_id, Uuid::new_v4(), 0, vec![recorded.into()])
        .await
        .expect("append");

    let doorbell = tokio::time::timeout(std::time::Duration::from_secs(2), feed.next_change())
        .await
        .expect("NOTIFY timeout")
        .expect("NOTIFY receive");
    assert_eq!(
        doorbell,
        ChangeDoorbell {
            cursor: u64::try_from(append.sequence_numbers[0]).expect("positive cursor"),
        }
    );
}
