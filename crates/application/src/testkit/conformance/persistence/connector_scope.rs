// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 11 connector-scope persistence scenario: the real grant, revoke and
//! read services over each backend's commit, content, ledger and workbench
//! ports. The scope stream belongs to its topic's workbench snapshot, every
//! outcome is atomic, and a corrupt stored scope fails the read.

use super::officialization::{
    officialization_events, officialization_fixture, OFFICIALIZATION_TOPIC,
};
use super::*;
use ideapot_wire::MessageCodeWire;

const CONFIG: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
  { "id": "fake-docs", "kind": "web", "label": "Fake team docs",
    "boundary": "connection_internal", "network": "private",
    "auth": {"scheme": "none"}, "origins": ["http://connector-fake:8090"] } ] }"#;

pub(super) async fn connector_scope(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::connectors_config::ConnectorsConfig;
    use crate::services::connector_scope::{
        grant_connector_scope, read_connector_scopes, revoke_connector_scope,
        ConnectorScopeCommandPorts, ConnectorScopeError, ConnectorScopeOutcome,
        ConnectorScopeRequest, ScopeTarget, SCOPE_NONE_ACTIVE,
    };
    use crate::services::sharing_policy::{designate_sharing_admin, SharingPolicyCommandPorts};
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};
    use crate::{
        connector_scope_stream_id, ConnectorKind, ConnectorScopeEvent, ConnectorScopeGranted,
        ContentDigest,
    };
    use ideapot_wire::connector::{ConnectorScopeWire, ConnectorScopesWire};

    const ORIGIN: &str = "http://connector-fake:8090";
    const PREFIX: &str = "/docs/scoped/";
    let topic = OFFICIALIZATION_TOPIC;
    let other = Uuid::from_u128(0x116800);
    let stream = connector_scope_stream_id(topic);
    let human = |id: Uuid| crate::Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    };
    let config = ConnectorsConfig::parse(CONFIG).unwrap();
    let request = |command: u128, topic_id: Uuid, prefix: &str| ConnectorScopeRequest {
        topic_id,
        command_id: fixture_uuid(command),
        connection: "fake-docs".into(),
        target: ScopeTarget::Origin(ORIGIN.into()),
        path_prefix: Some(prefix.into()),
    };
    let p = h.fresh().await;
    officialization_fixture(&p, owner, member).await;
    sharing_topic_fixture(&p, owner, other).await;
    let clock = FakeClock::new(116);
    let ids = FakeId::new(0x116000, 0x116000);
    let ports = ConnectorScopeCommandPorts {
        commit: p.commit.as_ref(),
        reads: p.workbench.as_ref(),
        ledger: p.reader.as_ref(),
        content: p.content.as_ref(),
        ids: &ids,
        clock: &clock,
    };
    let scope_events = || async {
        p.reader
            .load_events(stream)
            .await
            .expect("connector_scope: stream read")
    };
    let global_events = || async { replay(&p, "connector_scope").await.events.len() };
    let list = |viewer: Uuid, topic_id: Uuid| {
        let (ledger, access, content, config) = (&p.reader, &p.access, &p.content, &config);
        async move {
            read_connector_scopes(
                ledger.as_ref(),
                access.as_ref(),
                content.as_ref(),
                config,
                &human(viewer),
                topic_id,
            )
            .await
        }
    };

    // Nobody is an administrator yet: nothing is written.
    let before = global_events().await;
    assert_eq!(
        grant_connector_scope(
            &ports,
            &config,
            &human(owner),
            request(0x116001, topic, PREFIX)
        )
        .await,
        Err(ConnectorScopeError::Denied),
        "connector_scope: no administrator"
    );
    assert_eq!(global_events().await, before);
    designate_sharing_admin(
        SharingPolicyCommandPorts {
            commit: p.commit.as_ref(),
            ledger: p.reader.as_ref(),
            ids: &ids,
            clock: &clock,
        },
        &human(owner),
        owner,
        true,
        fixture_uuid(0x116002),
    )
    .await
    .expect("connector_scope: designation");
    let designated = global_events().await;
    // A member who is not an administrator is denied; an outsider is not found.
    assert_eq!(
        grant_connector_scope(
            &ports,
            &config,
            &human(member),
            request(0x116003, topic, PREFIX)
        )
        .await,
        Err(ConnectorScopeError::Denied),
    );
    assert_eq!(
        grant_connector_scope(
            &ports,
            &config,
            &human(Uuid::from_u128(0x116999)),
            request(0x116004, topic, PREFIX)
        )
        .await,
        Err(ConnectorScopeError::NotFound),
    );
    assert_eq!(global_events().await, designated);
    transcript.push_str("connector_scope: administrator and membership required\n");

    // A grant: one event on the scope stream, one content body, one receipt.
    let granted = request(0x116010, topic, PREFIX);
    assert_eq!(
        grant_connector_scope(&ports, &config, &human(owner), granted.clone()).await,
        Ok(ConnectorScopeOutcome::Granted)
    );
    let events = scope_events().await;
    assert_eq!(events.len(), 1, "connector_scope: one event");
    let DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeGranted(first)) =
        &events[0].event
    else {
        panic!("connector_scope: ConnectorScopeGranted");
    };
    let body = format!("web-scope-v1\n{ORIGIN}\n{PREFIX}");
    assert_eq!(
        p.content.get(&first.scope).await.unwrap().as_deref(),
        Some(body.as_str())
    );
    assert_eq!(first.scope_sha256, ContentDigest::of(body.as_bytes()));
    assert_eq!(
        events[0].event,
        DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeGranted(
            ConnectorScopeGranted {
                topic_id: topic,
                grant_id: first.grant_id,
                connection: "fake-docs".into(),
                kind: ConnectorKind::Web,
                scope: first.scope.clone(),
                scope_sha256: first.scope_sha256,
                granted_by: owner,
            }
        ))
    );
    let all = replay(&p, "connector_scope").await;
    all.validate_gap_free().expect("connector_scope");
    assert_eq!(all.events.len(), designated + 1);
    assert_eq!(
        all.events.last().map(|event| &event.recorded.event),
        Some(&events[0].event),
        "connector_scope: ledger reconstruction"
    );
    assert_eq!(
        workbench_topic_of(&events[0].event),
        Some(topic),
        "connector_scope: topic attribution"
    );
    let attributed = |snapshot: &crate::WorkbenchSnapshot| {
        snapshot
            .events
            .iter()
            .filter(|recorded| matches!(recorded.event, DomainEvent::ConnectorScope(_)))
            .map(|recorded| recorded.header.stream_id)
            .collect::<Vec<_>>()
    };
    let snapshot = p
        .workbench
        .workbench_snapshot(topic)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(attributed(&snapshot), vec![stream]);
    transcript.push_str("connector_scope: grant atomic and attributed to its topic\n");

    // The member's list shows the scope only; an outsider finds nothing.
    let expected = ConnectorScopesWire {
        scopes: vec![ConnectorScopeWire {
            source: "Fake team docs".into(),
            boundary: "Connection-internal document".into(),
            allowed: format!("{ORIGIN}{PREFIX}"),
        }],
    };
    assert_eq!(list(member, topic).await, Ok(expected.clone()));
    assert_eq!(list(owner, topic).await, Ok(expected));
    assert_eq!(
        list(Uuid::from_u128(0x116999), topic).await,
        Err(ConnectorScopeError::NotFound)
    );
    transcript.push_str("connector_scope: member list\n");

    // A replay is the same result with nothing new; the same scope again is
    // already granted and writes no event.
    let count = global_events().await;
    assert_eq!(
        grant_connector_scope(&ports, &config, &human(owner), granted.clone()).await,
        Ok(ConnectorScopeOutcome::Granted)
    );
    assert_eq!(
        grant_connector_scope(
            &ports,
            &config,
            &human(owner),
            request(0x116010, topic, "/docs/other/")
        )
        .await,
        Err(ConnectorScopeError::Conflict)
    );
    assert_eq!(
        grant_connector_scope(
            &ports,
            &config,
            &human(owner),
            request(0x116011, topic, PREFIX)
        )
        .await,
        Ok(ConnectorScopeOutcome::AlreadyGranted)
    );
    assert_eq!(global_events().await, count);
    transcript.push_str("connector_scope: replay conflict and duplicate\n");

    // A revocation is one event and the list empties; revoking again finds nothing.
    assert_eq!(
        revoke_connector_scope(
            &ports,
            &config,
            &human(owner),
            request(0x116020, topic, PREFIX)
        )
        .await,
        Ok(ConnectorScopeOutcome::Revoked)
    );
    assert_eq!(scope_events().await.len(), 2);
    assert_eq!(global_events().await, count + 1);
    assert_eq!(
        attributed(
            &p.workbench
                .workbench_snapshot(topic)
                .await
                .unwrap()
                .unwrap()
        ),
        vec![stream, stream]
    );
    assert_eq!(
        list(member, topic).await,
        Ok(ConnectorScopesWire { scopes: vec![] })
    );
    assert_eq!(
        revoke_connector_scope(
            &ports,
            &config,
            &human(owner),
            request(0x116021, topic, PREFIX)
        )
        .await,
        Err(ConnectorScopeError::Invalid(SCOPE_NONE_ACTIVE.into()))
    );
    transcript.push_str("connector_scope: revoke atomic\n");

    // The same scope granted again is a new grant.
    assert_eq!(
        grant_connector_scope(
            &ports,
            &config,
            &human(owner),
            request(0x116030, topic, PREFIX)
        )
        .await,
        Ok(ConnectorScopeOutcome::Granted)
    );
    let events = scope_events().await;
    assert_eq!(events.len(), 3);
    let DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeGranted(again)) =
        &events[2].event
    else {
        panic!("connector_scope: second grant");
    };
    assert_ne!(again.grant_id, first.grant_id);
    assert_eq!(again.scope_sha256, first.scope_sha256);
    assert_eq!(list(member, topic).await.unwrap().scopes.len(), 1);
    transcript.push_str("connector_scope: regrant is a new grant\n");

    // Enforcement over the same stores: a registration inside the active
    // grant records that grant; revoking the scope marks the material without
    // touching it; the same scope granted again closes the mark.
    {
        use crate::services::connector::{register_online_material, ConnectorPorts};
        use crate::testkit::connector_stub::{open_admission, StubConnectorFetch};
        use crate::{FetchedBody, OnlineFormat, TopicWorkbenchService, WebFetchOutcome};
        use ideapot_wire::connector::{OnlineExpectationWire, OnlineMaterialRegisterWire};

        const DOC: &str = "http://connector-fake:8090/docs/scoped/a.md";
        const TEXT: &str = "# Scoped\nA line\n";
        let again_grant = again.grant_id;
        let stub = StubConnectorFetch::new(config.clone());
        stub.script(
            DOC,
            WebFetchOutcome::Fetched(FetchedBody {
                final_address: DOC.into(),
                format: OnlineFormat::Markdown,
                bytes: TEXT.as_bytes().to_vec(),
                etag: Some("\"v1\"".into()),
            }),
        );
        let admission = open_admission();
        let fetch_ids = FakeId::new(0x116400, 0x116400);
        let fetch_ports = ConnectorPorts {
            commit: p.commit.as_ref(),
            reads: p.workbench.as_ref(),
            access: p.access.as_ref(),
            fetch: &stub,
            ids: &fetch_ids,
            content: p.content.as_ref(),
            ledger: p.reader.as_ref(),
            admission: &admission,
            clock: &clock,
        };
        let register = |command: u128, address: &str, expectation| OnlineMaterialRegisterWire {
            topic_id: topic,
            command_id: fixture_uuid(command),
            connection: "fake-docs".into(),
            address: address.into(),
            title: "Scoped doc".into(),
            expectation,
        };
        let receipt = register_online_material(
            &fetch_ports,
            &human(member),
            register(
                0x116401,
                DOC,
                OnlineExpectationWire::Fetched {
                    sha256: ContentDigest::of(TEXT.as_bytes()).to_string(),
                },
            ),
        )
        .await
        .expect("connector_scope: granted registration");
        let registered = p.reader.load_events(receipt.material_id).await.unwrap();
        let DomainEvent::MaterialRegistered(material) = &registered[0].event else {
            panic!("connector_scope: MaterialRegistered");
        };
        assert_eq!(
            material.connector.as_ref().and_then(|source| source.grant),
            Some(again_grant),
            "connector_scope: the registration records its grant"
        );
        // An address outside the grant fetches nothing and writes nothing.
        let before = global_events().await;
        let fetches = stub.calls().len();
        assert_eq!(
            register_online_material(
                &fetch_ports,
                &human(member),
                register(
                    0x116402,
                    "http://connector-fake:8090/docs/elsewhere.md",
                    OnlineExpectationWire::Unconfirmed,
                ),
            )
            .await
            .map(|_| ()),
            Err(crate::services::workbench::WorkbenchError::Invalid(
                MessageCodeWire::OnlineAddressNotAllowed
            ))
        );
        assert_eq!(stub.calls().len(), fetches);
        assert_eq!(global_events().await, before);

        let service = TopicWorkbenchService::new(
            p.workbench.clone(),
            p.access.clone(),
            p.content.clone(),
            Arc::new(FakeClock::new(117)),
        );
        let marked = || async {
            let view = service
                .read(member, topic)
                .await
                .expect("connector_scope: registrant read");
            let row = view
                .materials
                .iter()
                .find(|row| row.material_id == receipt.material_id)
                .expect("connector_scope: registrant sees the material");
            (
                row.excluded,
                row.online.as_ref().map(|online| online.scope_revoked),
                row.version,
            )
        };
        assert_eq!(marked().await, (false, Some(false), 1));
        let material_events = p.reader.load_events(receipt.material_id).await.unwrap();
        assert_eq!(
            revoke_connector_scope(
                &ports,
                &config,
                &human(owner),
                request(0x116403, topic, PREFIX)
            )
            .await,
            Ok(ConnectorScopeOutcome::Revoked)
        );
        assert_eq!(marked().await, (true, Some(true), 1));
        assert_eq!(
            p.reader
                .load_events(receipt.material_id)
                .await
                .unwrap()
                .len(),
            material_events.len(),
            "connector_scope: a revocation touches no material event"
        );
        assert_eq!(
            grant_connector_scope(
                &ports,
                &config,
                &human(owner),
                request(0x116404, topic, PREFIX)
            )
            .await,
            Ok(ConnectorScopeOutcome::Granted)
        );
        assert_eq!(marked().await, (false, Some(false), 1));
        transcript.push_str("connector_scope: granted registration, revocation mark and regrant\n");
    }

    // A failed commit leaves no event, no content and no receipt; the retry
    // is a first execution.
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let command = 0x116100 + stage as u128;
        let prefix = format!("/stage-{}/", stage as u8);
        let attempt = request(command, topic, &prefix);
        let seed = 0x117000 + command as u64 * 16;
        let content_id = FakeId::new(seed, seed).next_uuid();
        let staged_ids = FakeId::new(seed, seed);
        let staged = ConnectorScopeCommandPorts {
            ids: &staged_ids,
            ..ports
        };
        let before = global_events().await;
        let scope_before = scope_events().await.len();
        // Any lazy attribution a read performs happens before the fault is armed.
        p.workbench.workbench_snapshot(topic).await.unwrap();
        h.fail_next_commit_at(stage).await;
        assert!(
            grant_connector_scope(&staged, &config, &human(owner), attempt.clone())
                .await
                .is_err(),
            "connector_scope {stage:?}: must fail"
        );
        assert_eq!(global_events().await, before, "{stage:?}: no event");
        assert_eq!(
            scope_events().await.len(),
            scope_before,
            "{stage:?}: scope stream"
        );
        assert_eq!(
            p.content
                .get(&ContentRef {
                    content_id,
                    version: 1
                })
                .await
                .unwrap(),
            None,
            "connector_scope {stage:?}: no content"
        );
        assert_eq!(
            p.commit
                .lookup_idempotent(
                    &IdempotencyKey {
                        principal_id: owner,
                        command_type: "GrantConnectorScope".into(),
                        scope_marker: topic.to_string(),
                        key: fixture_uuid(command),
                    },
                    [0; 32],
                )
                .await
                .unwrap(),
            None,
            "connector_scope {stage:?}: no receipt"
        );
        let retry_ids = FakeId::new(seed + 0x1000, seed + 0x1000);
        let retry = ConnectorScopeCommandPorts {
            ids: &retry_ids,
            ..ports
        };
        assert_eq!(
            grant_connector_scope(&retry, &config, &human(owner), attempt).await,
            Ok(ConnectorScopeOutcome::Granted),
            "connector_scope {stage:?}: retry"
        );
        assert_eq!(global_events().await, before + 1);
        transcript.push_str(&format!(
            "connector_scope {stage:?}: rolled back and retried\n"
        ));
    }

    // Another topic never saw any of it.
    let other_stream = connector_scope_stream_id(other);
    assert!(p.reader.load_events(other_stream).await.unwrap().is_empty());
    assert_eq!(
        list(owner, other).await,
        Ok(ConnectorScopesWire { scopes: vec![] })
    );
    assert!(attributed(
        &p.workbench
            .workbench_snapshot(other)
            .await
            .unwrap()
            .unwrap()
    )
    .is_empty());
    transcript.push_str("connector_scope: other topic unaffected\n");

    // A stored scope whose body does not match its digest fails every read
    // and command of that topic.
    let broken = ContentRef {
        content_id: Uuid::from_u128(0x116900),
        version: 1,
    };
    let mut corrupt = batch(owner, 0x116901, &[(other_stream, 0, 1)]);
    corrupt.content_writes = vec![ContentWrite {
        reference: broken.clone(),
        body: "not a scope".into(),
    }];
    officialization_events(
        &mut corrupt,
        vec![DomainEvent::ConnectorScope(
            ConnectorScopeEvent::ConnectorScopeGranted(ConnectorScopeGranted {
                topic_id: other,
                grant_id: Uuid::from_u128(0x116902),
                connection: "fake-docs".into(),
                kind: ConnectorKind::Web,
                scope: broken,
                scope_sha256: ContentDigest::of(b"not a scope"),
                granted_by: owner,
            }),
        )],
    );
    p.commit
        .commit(corrupt)
        .await
        .expect("connector_scope: corrupt fixture");
    assert_eq!(
        list(owner, other).await,
        Err(ConnectorScopeError::Unavailable)
    );
    assert_eq!(
        revoke_connector_scope(
            &ports,
            &config,
            &human(owner),
            request(0x116910, other, PREFIX)
        )
        .await,
        Err(ConnectorScopeError::Unavailable)
    );
    transcript.push_str("connector_scope: corrupt body is unavailable\n");
}
