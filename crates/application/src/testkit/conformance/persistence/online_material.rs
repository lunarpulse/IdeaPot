// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 11 online-material persistence scenario: the real
//! `register_online_material` over each backend's commit, content, ledger and
//! workbench ports with a scripted fetch port.

use super::officialization::{officialization_fixture, OFFICIALIZATION_TOPIC};
use super::*;

pub(super) async fn online_material(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::connectors_config::ConnectorsConfig;
    use crate::services::connector::{register_online_material, ConnectorPorts};
    use crate::services::workbench::WorkbenchError;
    use crate::testkit::connector_stub::StubConnectorFetch;
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};
    use crate::{
        ConnectorIssue, FetchedBody, OnlineFormat, TopicWorkbenchService, WebFetchOutcome,
    };
    use ideapot_wire::connector::{
        OnlineExpectationWire, OnlineMaterialReceiptWire, OnlineMaterialRegisterWire,
    };

    const DOC: &str = "http://connector-fake:8090/docs/tracer.md";
    const GONE: &str = "http://connector-fake:8090/docs/gone.md";
    const LATER: &str = "http://connector-fake:8090/docs/later.md";
    const TEXT: &str = "# Tracer\nSecond line\n";
    let topic = OFFICIALIZATION_TOPIC;
    let human = |id: Uuid| crate::Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    };
    let stub = StubConnectorFetch::new(
        ConnectorsConfig::parse(
            r#"{ "version": 4, "basis": "fixture", "connections": [
              { "id": "fake-docs", "kind": "web", "label": "Fake team docs",
                "boundary": "connection_internal", "network": "private",
                "auth": {"scheme": "none"}, "origins": ["http://connector-fake:8090"] } ] }"#,
        )
        .unwrap(),
    );
    let page = |address: &str| {
        WebFetchOutcome::Fetched(FetchedBody {
            final_address: address.into(),
            format: OnlineFormat::Markdown,
            bytes: format!("\u{feff}{}", TEXT.replace('\n', "\r\n")).into_bytes(),
            etag: Some("\"v1\"".into()),
        })
    };
    stub.script(DOC, page(DOC));
    stub.script(LATER, page(LATER));
    stub.script(GONE, WebFetchOutcome::Failed(ConnectorIssue::NotFound));
    let sha256 = crate::ContentDigest::of(TEXT.as_bytes());
    let request = |command: u128, address: &str, expectation| OnlineMaterialRegisterWire {
        topic_id: topic,
        command_id: fixture_uuid(command),
        connection: "fake-docs".into(),
        address: address.into(),
        title: "Tracer doc".into(),
        expectation,
    };
    let clock = Arc::new(FakeClock::new(111));
    let p = h.fresh().await;
    officialization_fixture(&p, owner, member).await;
    // The scope this scenario registers under (11.4): enforcement refuses an
    // address no grant of the topic covers.
    let grant = crate::testkit::connector_stub::seed_connector_scope(
        p.commit.as_ref(),
        p.reader.as_ref(),
        topic,
        "fake-docs",
        "http://connector-fake:8090",
        "/",
    )
    .await;
    let ids = FakeId::new(0x111000, 0x111000);
    let admission = crate::testkit::connector_stub::open_admission();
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
    let ledger_before = replay(&p, "online_material").await.events.len();

    // A fetched registration: one event, five contents, one receipt.
    let fetched = request(
        0x111001,
        DOC,
        OnlineExpectationWire::Fetched {
            sha256: sha256.to_string(),
        },
    );
    let receipt = register_online_material(&ports, &human(member), fetched.clone())
        .await
        .expect("online_material: register");
    let events = p.reader.load_events(receipt.material_id).await.unwrap();
    assert_eq!(events.len(), 1, "online_material: one event");
    let DomainEvent::MaterialRegistered(registered) = &events[0].event else {
        panic!("online_material: MaterialRegistered");
    };
    assert_eq!(workbench_topic_of(&events[0].event), Some(topic));
    assert_eq!(registered.registered_by, member);
    assert_eq!(registered.audience, crate::MaterialAudience::Registrant);
    let source = registered.connector.as_ref().expect("connector");
    assert_eq!(source.body_sha256, Some(sha256));
    assert_eq!(source.issue, None);
    assert_eq!(
        source.grant,
        Some(grant),
        "online_material: the permitting grant is recorded"
    );
    let read = |reference: ContentRef| {
        let content = p.content.clone();
        async move { content.get(&reference).await.unwrap() }
    };
    assert_eq!(
        read(registered.title.clone()).await.as_deref(),
        Some("Tracer doc")
    );
    assert_eq!(read(registered.body.clone()).await.as_deref(), Some(TEXT));
    assert_eq!(
        read(registered.original_location.clone().unwrap())
            .await
            .as_deref(),
        Some(DOC)
    );
    assert_eq!(
        read(registered.source_revision.clone().unwrap())
            .await
            .as_deref(),
        Some("\"v1\"")
    );
    assert_eq!(
        read(source.provider.clone()).await.as_deref(),
        Some("Fake team docs")
    );
    let all = replay(&p, "online_material").await;
    assert_eq!(all.events.len(), ledger_before + 1);
    all.validate_gap_free().expect("online_material");
    assert_eq!(
        all.events.last().map(|event| &event.recorded.event),
        Some(&events[0].event),
        "online_material: ledger reconstruction"
    );
    assert!(!receipt.cursor.is_empty());
    transcript.push_str("online_material: fetched registration atomic\n");

    // A replay is the same receipt with no second fetch.
    let fetches = stub.calls().len();
    let again = register_online_material(&ports, &human(member), fetched.clone())
        .await
        .expect("online_material: replay");
    assert_eq!(again, receipt);
    assert_eq!(stub.calls().len(), fetches);
    assert_eq!(
        register_online_material(
            &ports,
            &human(member),
            OnlineMaterialRegisterWire {
                title: "Another title".into(),
                ..fetched
            }
        )
        .await,
        Err(WorkbenchError::Conflict)
    );
    transcript.push_str("online_material: replay and conflict\n");

    // The registrant reads it; a topic member who is not the registrant does not.
    let service = TopicWorkbenchService::new(
        p.workbench.clone(),
        p.access.clone(),
        p.content.clone(),
        clock.clone(),
    );
    let own = service
        .read(member, topic)
        .await
        .expect("online_material: read");
    let material = own
        .materials
        .iter()
        .find(|material| material.material_id == receipt.material_id)
        .expect("online_material: registrant sees it");
    assert_eq!(material.channel, "Online material");
    assert!(material.online.is_some() && material.can_share && !material.can_revise);
    assert!(service
        .read(owner, topic)
        .await
        .expect("online_material: other read")
        .materials
        .iter()
        .all(|material| material.material_id != receipt.material_id));
    transcript.push_str("online_material: registrant-only read\n");

    // An unconfirmed registration: four contents and the reason.
    let unconfirmed = register_online_material(
        &ports,
        &human(member),
        request(0x111002, GONE, OnlineExpectationWire::Unconfirmed),
    )
    .await
    .expect("online_material: unconfirmed");
    let events = p.reader.load_events(unconfirmed.material_id).await.unwrap();
    let DomainEvent::MaterialRegistered(registered) = &events[0].event else {
        panic!("online_material: unconfirmed event");
    };
    let source = registered.connector.as_ref().unwrap();
    assert_eq!(source.issue, Some(ConnectorIssue::NotFound));
    assert!(registered.source_revision.is_none() && source.body_sha256.is_none());
    assert_eq!(read(registered.body.clone()).await.as_deref(), Some(""));
    assert!(registered.is_unconfirmed());
    transcript.push_str("online_material: unconfirmed registration\n");

    // A failed commit at any stage leaves no event, content or receipt.
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let command = 0x111100 + stage as u128;
        let attempt = request(
            command,
            LATER,
            OnlineExpectationWire::Fetched {
                sha256: sha256.to_string(),
            },
        );
        // The title content id the attempt will draw.
        let first = FakeId::new(
            0x112000 + command as u64 * 16,
            0x112000 + command as u64 * 16,
        );
        let title = ContentRef {
            content_id: first.next_uuid(),
            version: 1,
        };
        let ids = FakeId::new(
            0x112000 + command as u64 * 16,
            0x112000 + command as u64 * 16,
        );
        let ports = ConnectorPorts { ids: &ids, ..ports };
        let before = replay(&p, "online_material").await.events.len();
        // Any lazy attribution a read performs happens before the fault is armed.
        p.workbench.workbench_snapshot(topic).await.unwrap();
        h.fail_next_commit_at(stage).await;
        let failed = register_online_material(&ports, &human(member), attempt.clone()).await;
        assert!(failed.is_err(), "online_material {stage:?}: must fail");
        assert_eq!(
            replay(&p, "online_material").await.events.len(),
            before,
            "online_material {stage:?}: no event"
        );
        assert_eq!(
            p.content.get(&title).await.unwrap(),
            None,
            "online_material {stage:?}: no content"
        );
        assert_eq!(
            p.commit
                .lookup_idempotent(
                    &IdempotencyKey {
                        principal_id: member,
                        command_type: "RegisterOnlineMaterial".into(),
                        scope_marker: topic.to_string(),
                        key: fixture_uuid(command),
                    },
                    [0; 32],
                )
                .await
                .unwrap(),
            None,
            "online_material {stage:?}: no receipt"
        );
        // The retry is a first execution.
        let ids = FakeId::new(
            0x113000 + command as u64 * 16,
            0x113000 + command as u64 * 16,
        );
        let retry = ConnectorPorts { ids: &ids, ..ports };
        let done: OnlineMaterialReceiptWire =
            register_online_material(&retry, &human(member), attempt)
                .await
                .unwrap_or_else(|error| panic!("online_material {stage:?}: retry {error:?}"));
        assert_eq!(
            replay(&p, "online_material").await.events.len(),
            before + 1,
            "online_material {stage:?}: retried once"
        );
        let _ = done;
        transcript.push_str(&format!(
            "online_material {stage:?}: rolled back and retried\n"
        ));
    }

    // A stored online source that fails the domain check is `Unavailable`.
    let broken = Uuid::from_u128(0x111900);
    let reference = |n: u128| ContentRef {
        content_id: Uuid::from_u128(0x111900 + n),
        version: 1,
    };
    let event = DomainEvent::MaterialRegistered(crate::MaterialRegistered {
        schema_version: 1,
        material_id: broken,
        topic_id: topic,
        title: reference(1),
        body: reference(2),
        original_location: Some(reference(3)),
        source_revision: Some(reference(4)),
        authored_at_micros: None,
        // Online material is registrant-only: this audience is a defect.
        audience: crate::MaterialAudience::TopicMembers,
        registered_by: member,
        attachment: None,
        offline: None,
        connector: Some(crate::ConnectorSource {
            kind: crate::ConnectorKind::Web,
            connection: "fake-docs".into(),
            provider: reference(5),
            boundary: crate::SourceBoundary::ConnectionInternal,
            collected_at_micros: 111,
            version: Some(crate::ConnectorVersion::ETag),
            format: Some(OnlineFormat::Markdown),
            body_sha256: Some(crate::ContentDigest::of(b"x")),
            issue: None,
            revision: None,
            grant: None,
            git: None,
            conversation: None,
        }),
    });
    let mut corrupt = batch(owner, 0x111901, &[(broken, 0, 1)]);
    corrupt.events[0].header.payload = canonicalize(&event);
    corrupt.events[0].event = event;
    corrupt.content_writes = (1..=5)
        .map(|n| ContentWrite {
            reference: reference(n),
            body: format!("stored {n}"),
        })
        .collect();
    p.commit
        .commit(corrupt)
        .await
        .expect("online_material: corrupt fixture");
    assert_eq!(
        service.read(member, topic).await.map(|_| ()),
        Err(WorkbenchError::Unavailable),
        "online_material: malformed source is unavailable"
    );
    transcript.push_str("online_material: malformed source unavailable\n");
    // Entry 2's scenario runs from here, boxed, so the conformance run's own
    // frame does not grow (it is close to the default test stack in debug).
    Box::pin(super::connector_failures::connector_failures(
        h, owner, member, transcript,
    ))
    .await;
}
