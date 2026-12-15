// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 11 entry 2 persistence scenario: an unconfirmed online registration,
//! a failed `Import again` that writes nothing, the successful one (a new
//! version, replayed from its receipt), atomic rollback at every commit
//! stage, ledger reconstruction, and stored online sources that fail the
//! domain check making the topic read `Unavailable`.

use super::officialization::{officialization_fixture, OFFICIALIZATION_TOPIC};
use super::*;

pub(super) async fn connector_failures(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::connectors_config::ConnectorsConfig;
    use crate::services::connector::{
        import_online_material_again, register_online_material, ConnectorPorts,
    };
    use crate::services::workbench::WorkbenchError;
    use crate::testkit::connector_stub::{open_admission, StubConnectorFetch};
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};
    use crate::{
        ConnectorIssue, DomainEvent as Event, FetchedBody, OnlineFormat, TopicWorkbenchService,
        WebFetchOutcome,
    };
    use ideapot_wire::connector::{
        ImportOnlineMaterialAgainRequestWire, ImportOnlineOutcomeWire, OnlineExpectationWire,
        OnlineMaterialRegisterWire,
    };

    const DOC: &str = "http://connector-fake:8090/docs/failing.md";
    const TEXT: &str = "# Recovered\nBack again\n";
    let topic = OFFICIALIZATION_TOPIC;
    let human = |id: Uuid| crate::Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    };
    let config = || {
        ConnectorsConfig::parse(
            r#"{ "version": 4, "basis": "fixture", "connections": [
              { "id": "fake-docs", "kind": "web", "label": "Fake team docs",
                "boundary": "connection_internal", "network": "private",
                "auth": {"scheme": "none"}, "origins": ["http://connector-fake:8090"] } ] }"#,
        )
        .unwrap()
    };
    let recovered = || {
        WebFetchOutcome::Fetched(FetchedBody {
            final_address: DOC.into(),
            format: OnlineFormat::Markdown,
            bytes: TEXT.as_bytes().to_vec(),
            etag: Some("\"v2\"".into()),
        })
    };
    let register = |command: u128| OnlineMaterialRegisterWire {
        topic_id: topic,
        command_id: fixture_uuid(command),
        connection: "fake-docs".into(),
        address: DOC.into(),
        title: "Failing doc".into(),
        expectation: OnlineExpectationWire::Unconfirmed,
    };
    let import =
        |command: u128, material: Uuid, version: u64| ImportOnlineMaterialAgainRequestWire {
            topic_id: topic,
            command_id: fixture_uuid(command),
            material_id: material,
            expected_version: version,
        };

    let stub = StubConnectorFetch::new(config());
    stub.script(DOC, WebFetchOutcome::Failed(ConnectorIssue::ProviderError));
    let clock = Arc::new(FakeClock::new(222));
    let admission = open_admission();
    let p = h.fresh().await;
    officialization_fixture(&p, owner, member).await;
    crate::testkit::connector_stub::seed_connector_scope(
        p.commit.as_ref(),
        p.reader.as_ref(),
        topic,
        "fake-docs",
        "http://connector-fake:8090",
        "/",
    )
    .await;
    let ids = FakeId::new(0x121000, 0x121000);
    let ports = ConnectorPorts {
        commit: p.commit.as_ref(),
        reads: p.workbench.as_ref(),
        access: p.access.as_ref(),
        fetch: &stub,
        ids: &ids,
        content: p.content.as_ref(),
        ledger: p.reader.as_ref(),
        admission: &admission,
        clock: clock.as_ref(),
    };
    let service = TopicWorkbenchService::new(
        p.workbench.clone(),
        p.access.clone(),
        p.content.clone(),
        clock.clone(),
    );

    // An unconfirmed registration records the observed reason.
    let unconfirmed = register_online_material(&ports, &human(member), register(0x121001))
        .await
        .expect("connector_failures: unconfirmed registration");
    let material = unconfirmed.material_id;
    let events = p.reader.load_events(material).await.unwrap();
    assert_eq!(events.len(), 1, "connector_failures: one registration");
    let Event::MaterialRegistered(registered) = &events[0].event else {
        panic!("connector_failures: MaterialRegistered");
    };
    assert_eq!(
        registered
            .connector
            .as_ref()
            .and_then(|source| source.issue),
        Some(ConnectorIssue::ProviderError)
    );
    transcript.push_str("connector_failures: unconfirmed registration\n");

    // A failing import again writes nothing: no event, no content, no receipt.
    let ledger = replay(&p, "connector_failures").await.events.len();
    let failed =
        import_online_material_again(&ports, &human(member), import(0x121002, material, 1))
            .await
            .expect("connector_failures: failed import");
    assert_eq!(failed.outcome, ImportOnlineOutcomeWire::Unconfirmed);
    assert_eq!(
        failed.reason.as_deref(),
        Some("The source could not be reached or reported an error")
    );
    assert_eq!(replay(&p, "connector_failures").await.events.len(), ledger);
    assert_eq!(
        p.commit
            .lookup_idempotent(
                &IdempotencyKey {
                    principal_id: member,
                    command_type: "ImportOnlineMaterialAgain".into(),
                    scope_marker: topic.to_string(),
                    key: fixture_uuid(0x121002),
                },
                [0; 32],
            )
            .await
            .unwrap(),
        None,
        "connector_failures: no receipt for a failed import"
    );
    transcript.push_str("connector_failures: failed import writes nothing\n");

    // A failed commit at any stage of a successful import leaves no event,
    // content or receipt, and the retry is a first execution of that
    // request. The retries below leave the material at version 1 only
    // because each stage uses its own unconfirmed material.
    stub.script(DOC, recovered());
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        stub.script(DOC, WebFetchOutcome::Failed(ConnectorIssue::NotFound));
        let registering = FakeId::new(0x122000 + stage as u64 * 64, 0x122000 + stage as u64 * 64);
        let stage_ports = ConnectorPorts {
            ids: &registering,
            ..ports
        };
        let staged = register_online_material(
            &stage_ports,
            &human(member),
            register(0x122000 + stage as u128),
        )
        .await
        .expect("connector_failures: staged registration")
        .material_id;
        stub.script(DOC, recovered());
        let request = import(0x123000 + stage as u128, staged, 1);
        let seed = 0x124000 + stage as u64 * 64;
        let body = ContentRef {
            content_id: FakeId::new(seed, seed).next_uuid(),
            version: 1,
        };
        let attempt_ids = FakeId::new(seed, seed);
        let attempt = ConnectorPorts {
            ids: &attempt_ids,
            ..ports
        };
        let before = replay(&p, "connector_failures").await.events.len();
        // Any lazy attribution a read performs happens before the fault is armed.
        p.workbench.workbench_snapshot(topic).await.unwrap();
        h.fail_next_commit_at(stage).await;
        let failed = import_online_material_again(&attempt, &human(member), request.clone()).await;
        assert!(failed.is_err(), "connector_failures {stage:?}: must fail");
        assert_eq!(
            replay(&p, "connector_failures").await.events.len(),
            before,
            "connector_failures {stage:?}: no event"
        );
        assert_eq!(
            p.content.get(&body).await.unwrap(),
            None,
            "connector_failures {stage:?}: no content"
        );
        assert_eq!(
            p.commit
                .lookup_idempotent(
                    &IdempotencyKey {
                        principal_id: member,
                        command_type: "ImportOnlineMaterialAgain".into(),
                        scope_marker: topic.to_string(),
                        key: fixture_uuid(0x123000 + stage as u128),
                    },
                    [0; 32],
                )
                .await
                .unwrap(),
            None,
            "connector_failures {stage:?}: no receipt"
        );
        let retry_ids = FakeId::new(seed + 32, seed + 32);
        let retry = ConnectorPorts {
            ids: &retry_ids,
            ..ports
        };
        let done = import_online_material_again(&retry, &human(member), request)
            .await
            .unwrap_or_else(|error| panic!("connector_failures {stage:?}: retry {error:?}"));
        assert_eq!(done.version, Some(2));
        assert_eq!(
            replay(&p, "connector_failures").await.events.len(),
            before + 1,
            "connector_failures {stage:?}: retried once"
        );
        transcript.push_str(&format!(
            "connector_failures {stage:?}: rolled back and retried\n"
        ));
    }

    // The successful import of the first material: version 2, the ledger
    // reconstructs it, and its replay is the same answer without a fetch.
    let request = import(0x121003, material, 1);
    let ledger = replay(&p, "connector_failures").await.events.len();
    let imported = import_online_material_again(&ports, &human(member), request.clone())
        .await
        .expect("connector_failures: import");
    assert_eq!(imported.outcome, ImportOnlineOutcomeWire::Imported);
    assert_eq!(imported.version, Some(2));
    assert!(imported
        .cursor
        .as_deref()
        .is_some_and(|cursor| !cursor.is_empty()));
    let events = p.reader.load_events(material).await.unwrap();
    assert_eq!(
        events.len(),
        2,
        "connector_failures: registration and revision"
    );
    let Event::MaterialRevised(revised) = &events[1].event else {
        panic!("connector_failures: MaterialRevised");
    };
    let source = revised
        .connector
        .as_ref()
        .expect("connector_failures: source");
    assert!(source.issue.is_none() && source.body_sha256.is_some());
    assert_eq!(
        p.content.get(&revised.body).await.unwrap().as_deref(),
        Some(TEXT)
    );
    assert_eq!(
        p.content
            .get(source.revision.as_ref().unwrap())
            .await
            .unwrap()
            .as_deref(),
        Some("\"v2\"")
    );
    assert_eq!(
        p.content.get(&revised.reason).await.unwrap().as_deref(),
        Some("Imported again after an unconfirmed import.")
    );
    let all = replay(&p, "connector_failures").await;
    assert_eq!(all.events.len(), ledger + 1);
    all.validate_gap_free().expect("connector_failures");
    assert_eq!(
        all.events.last().map(|event| &event.recorded.event),
        Some(&events[1].event),
        "connector_failures: ledger reconstruction"
    );
    let fetches = stub.calls().len();
    let again = import_online_material_again(&ports, &human(member), request)
        .await
        .expect("connector_failures: replay");
    assert_eq!(again, imported);
    assert_eq!(stub.calls().len(), fetches, "a replay does not fetch");
    let read = service
        .read(member, topic)
        .await
        .expect("connector_failures: read");
    let shown = read
        .materials
        .iter()
        .find(|shown| shown.material_id == material)
        .expect("connector_failures: registrant sees it");
    assert_eq!(shown.version, 2);
    assert!(!shown.excluded && !shown.unconfirmed);
    assert_eq!(shown.source_revision, "\"v2\"");
    assert!(shown
        .online
        .as_ref()
        .is_some_and(|online| online.issue.is_none()));
    transcript.push_str("connector_failures: import recorded version 2 and replayed\n");

    // Stored online sources that fail the domain check make the read
    // `Unavailable`, each in its own topic: a stored `ConnectionNotConfigured`
    // and a revision source that carries a failure fail at decode on a real
    // backend; a revision without its source contradicts the registration.
    for (name, corrupt) in [
        ("stored ConnectionNotConfigured", 0u8),
        ("revision with a failure", 1),
        ("revision without its source", 2),
    ] {
        let stub = StubConnectorFetch::new(config());
        stub.script(DOC, WebFetchOutcome::Failed(ConnectorIssue::TimedOut));
        let p = h.fresh().await;
        officialization_fixture(&p, owner, member).await;
        crate::testkit::connector_stub::seed_connector_scope(
            p.commit.as_ref(),
            p.reader.as_ref(),
            topic,
            "fake-docs",
            "http://connector-fake:8090",
            "/",
        )
        .await;
        let ids = FakeId::new(0x131000, 0x131000);
        let ports = ConnectorPorts {
            commit: p.commit.as_ref(),
            reads: p.workbench.as_ref(),
            access: p.access.as_ref(),
            fetch: &stub,
            ids: &ids,
            content: p.content.as_ref(),
            ledger: p.reader.as_ref(),
            admission: &admission,
            clock: clock.as_ref(),
        };
        let service = TopicWorkbenchService::new(
            p.workbench.clone(),
            p.access.clone(),
            p.content.clone(),
            clock.clone(),
        );
        let good = register_online_material(&ports, &human(member), register(0x131001))
            .await
            .expect("connector_failures: corruption fixture")
            .material_id;
        assert!(service.read(member, topic).await.is_ok(), "{name}: healthy");
        let events = p.reader.load_events(good).await.unwrap();
        let Event::MaterialRegistered(registered) = &events[0].event else {
            panic!("connector_failures: registration");
        };
        let reference = |n: u128| ContentRef {
            content_id: Uuid::from_u128(0x131900 + n),
            version: 1,
        };
        let source = registered.connector.clone().unwrap();
        let revised_source = |issue: Option<ConnectorIssue>| crate::ConnectorSource {
            provider: reference(5),
            collected_at_micros: 222,
            version: Some(crate::ConnectorVersion::ETag),
            format: Some(OnlineFormat::Markdown),
            body_sha256: Some(crate::ContentDigest::of(b"x")),
            issue,
            revision: Some(reference(6)),
            ..source.clone()
        };
        let (stream, expected, event) = match corrupt {
            0 => {
                let broken = Uuid::from_u128(0x131800);
                let mut event = registered.clone();
                event.material_id = broken;
                event.title = reference(1);
                event.body = reference(2);
                event.original_location = Some(reference(3));
                if let Some(connector) = event.connector.as_mut() {
                    connector.provider = reference(5);
                    connector.issue = Some(ConnectorIssue::ConnectionNotConfigured);
                }
                (broken, 0, Event::MaterialRegistered(event))
            }
            1 => (
                good,
                1,
                Event::MaterialRevised(crate::MaterialRevised {
                    schema_version: 1,
                    material_id: good,
                    topic_id: topic,
                    version: 2,
                    body: reference(2),
                    reason: reference(4),
                    revised_by: member,
                    attachment: None,
                    connector: Some(revised_source(Some(ConnectorIssue::NotFound))),
                }),
            ),
            _ => (
                good,
                1,
                Event::MaterialRevised(crate::MaterialRevised {
                    schema_version: 1,
                    material_id: good,
                    topic_id: topic,
                    version: 2,
                    body: reference(2),
                    reason: reference(4),
                    revised_by: member,
                    attachment: None,
                    connector: None,
                }),
            ),
        };
        let mut batch = batch(
            owner,
            0x131901 + u128::from(corrupt),
            &[(stream, expected, 1)],
        );
        batch.events[0].header.payload = canonicalize(&event);
        batch.events[0].event = event;
        batch.content_writes = (1..=6)
            .map(|n| ContentWrite {
                reference: reference(n),
                body: format!("stored {n}"),
            })
            .collect();
        p.commit
            .commit(batch)
            .await
            .unwrap_or_else(|error| panic!("{name}: fixture {error:?}"));
        assert_eq!(
            service.read(member, topic).await.map(|_| ()),
            Err(WorkbenchError::Unavailable),
            "connector_failures: {name} is unavailable"
        );
        transcript.push_str(&format!("connector_failures: {name} unavailable\n"));
    }
    // Entry 3's scenario runs from here, boxed for the same stack reason.
    Box::pin(super::connector_credentials::connector_credentials(
        h, owner, member, transcript,
    ))
    .await;
}
