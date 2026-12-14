// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 11 entry 3 persistence scenario: an authenticated online document
//! registered through the real service over each backend, then a denial and a
//! missing secret file each recorded with `Register as unconfirmed`. Every
//! stored byte the scenario produced (events, their canonical payloads,
//! content, receipts and the member's read) is scanned for the planted secret
//! in plain, hex, percent and base64 form, after asserting the surfaces hold
//! what they should; and the `CredentialsMissing` material reconstructs from
//! the ledger the way it was recorded.

use super::officialization::{officialization_fixture, OFFICIALIZATION_TOPIC};
use super::*;

pub(super) async fn connector_credentials(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::connectors_config::ConnectorsConfig;
    use crate::services::connector::{register_online_material, ConnectorPorts};
    use crate::testkit::connector_stub::{open_admission, StubConnectorFetch};
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};
    use crate::testkit::inspection::assert_secret_absent;
    use crate::{
        ConnectorIssue, DomainEvent as Event, FetchedBody, OnlineFormat, TopicWorkbenchService,
        WebFetchOutcome,
    };
    use ideapot_wire::connector::{OnlineExpectationWire, OnlineMaterialRegisterWire};

    const DOC: &str = "http://auth-docs.connector-fake.test:8090/docs/secret.md";
    const TEXT: &str = "# Secret doc\nVisible text\n";
    const FILE: &str = "fake-auth-docs-token";
    const SECRET: &str = "ideapot-planted-0f1e2d3c4b5a69788796a5b4c3d2e1f0";
    const OTHER: &str = "ideapot-planted-ffeeddccbbaa99887766554433221100";
    let topic = OFFICIALIZATION_TOPIC;
    let human = |id: Uuid| crate::Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    };
    let stub = StubConnectorFetch::new(
        ConnectorsConfig::parse(
            r#"{ "version": 2, "basis": "fixture", "connections": [
              { "id": "fake-auth-docs", "kind": "web", "label": "Fake authenticated docs",
                "boundary": "connection_internal", "network": "private",
                "origins": ["http://auth-docs.connector-fake.test:8090"],
                "auth": {"scheme": "bearer", "secret_file": "fake-auth-docs-token"},
                "allow_http_credentials": true } ] }"#,
        )
        .unwrap(),
    );
    stub.script(
        DOC,
        WebFetchOutcome::Fetched(FetchedBody {
            final_address: DOC.into(),
            format: OnlineFormat::Markdown,
            bytes: TEXT.as_bytes().to_vec(),
            etag: Some("\"secret-v1\"".into()),
        }),
    );
    stub.set_secret(FILE, SECRET);
    stub.accept_only(&[SECRET]);
    let clock = Arc::new(FakeClock::new(333));
    let admission = open_admission();
    let p = h.fresh().await;
    officialization_fixture(&p, owner, member).await;
    crate::testkit::connector_stub::seed_connector_scope(
        p.commit.as_ref(),
        p.reader.as_ref(),
        topic,
        "fake-auth-docs",
        "http://auth-docs.connector-fake.test:8090",
        "/",
    )
    .await;
    let ids = FakeId::new(0x141000, 0x141000);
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
    let register = |command: u128, expectation: OnlineExpectationWire| OnlineMaterialRegisterWire {
        topic_id: topic,
        command_id: fixture_uuid(command),
        connection: "fake-auth-docs".into(),
        address: DOC.into(),
        title: "Authenticated doc".into(),
        expectation,
    };
    let sha = crate::ContentDigest::of(TEXT.as_bytes()).to_string();
    let mut receipts: Vec<(String, Vec<u8>)> = Vec::new();

    // An authenticated document registers like any other.
    let confirmed = register_online_material(
        &ports,
        &human(member),
        register(0x141001, OnlineExpectationWire::Fetched { sha256: sha }),
    )
    .await
    .expect("connector_credentials: authenticated registration");
    receipts.push((
        "confirmed receipt".into(),
        serde_json::to_vec(&confirmed).unwrap(),
    ));

    // The provider denies the value and reflects it; the member records the
    // observed denial as unconfirmed.
    stub.accept_only(&[OTHER]);
    stub.echo_secret(true);
    let denied = register_online_material(
        &ports,
        &human(member),
        register(0x141002, OnlineExpectationWire::Unconfirmed),
    )
    .await
    .expect("connector_credentials: denied registration");
    receipts.push((
        "denied receipt".into(),
        serde_json::to_vec(&denied).unwrap(),
    ));
    stub.echo_secret(false);

    // The operator's file is gone: no request, and the new issue is recorded.
    stub.remove_secret(FILE);
    let fetches = stub.calls().len();
    let missing = register_online_material(
        &ports,
        &human(member),
        register(0x141003, OnlineExpectationWire::Unconfirmed),
    )
    .await
    .expect("connector_credentials: missing registration");
    assert_eq!(stub.calls().len(), fetches, "no request without a secret");
    receipts.push((
        "missing receipt".into(),
        serde_json::to_vec(&missing).unwrap(),
    ));
    transcript.push_str("connector_credentials: registered success, denial and missing\n");

    // The ledger reconstructs each material with the issue it was recorded
    // with.
    let mut surfaces: Vec<(String, Vec<u8>)> = receipts;
    for (name, material, issue) in [
        ("confirmed", confirmed.material_id, None),
        (
            "denied",
            denied.material_id,
            Some(ConnectorIssue::AccessDenied),
        ),
        (
            "missing",
            missing.material_id,
            Some(ConnectorIssue::CredentialsMissing),
        ),
    ] {
        let events = p.reader.load_events(material).await.unwrap();
        assert_eq!(events.len(), 1, "connector_credentials: {name}");
        let Event::MaterialRegistered(registered) = &events[0].event else {
            panic!("connector_credentials: {name}: MaterialRegistered");
        };
        let source = registered
            .connector
            .as_ref()
            .expect("connector_credentials: source");
        assert_eq!(source.issue, issue, "connector_credentials: {name}");
        assert_eq!(source.connection, "fake-auth-docs");
        assert_eq!(source.body_sha256.is_some(), issue.is_none());
        surfaces.push((
            format!("{name} payload"),
            events[0].header.payload.as_bytes().to_vec(),
        ));
        surfaces.push((format!("{name} event"), format!("{events:?}").into_bytes()));
        let mut references = vec![
            registered.title.clone(),
            registered.body.clone(),
            source.provider.clone(),
        ];
        references.extend(registered.original_location.clone());
        references.extend(registered.source_revision.clone());
        for reference in references {
            let content = p
                .content
                .get(&reference)
                .await
                .unwrap()
                .expect("connector_credentials: stored content");
            surfaces.push((format!("{name} content"), content.into_bytes()));
        }
    }
    let ledger = replay(&p, "connector_credentials").await;
    ledger.validate_gap_free().expect("connector_credentials");
    for event in &ledger.events {
        surfaces.push((
            "ledger payload".into(),
            event.recorded.header.payload.as_bytes().to_vec(),
        ));
        surfaces.push((
            "ledger event".into(),
            format!("{:?}", event.recorded).into_bytes(),
        ));
    }
    let read = service
        .read(member, topic)
        .await
        .expect("connector_credentials: read");
    let issues: Vec<Option<String>> = read
        .materials
        .iter()
        .map(|shown| {
            shown
                .online
                .as_ref()
                .and_then(|online| online.issue.clone())
        })
        .collect();
    assert!(issues.contains(&Some(ConnectorIssue::CredentialsMissing.describe().into())));
    assert!(issues.contains(&Some(ConnectorIssue::AccessDenied.describe().into())));
    surfaces.push(("member read".into(), serde_json::to_vec(&read).unwrap()));
    // The surfaces hold the scenario's content (the absence below is not
    // vacuous): the document text and the three recorded materials.
    assert!(surfaces
        .iter()
        .any(|(_, bytes)| String::from_utf8_lossy(bytes).contains("Visible text")));
    assert_eq!(
        read.materials
            .iter()
            .filter(|shown| shown.online.is_some())
            .count(),
        3
    );
    assert_secret_absent(&[SECRET, OTHER], &surfaces);
    transcript.push_str("connector_credentials: no secret in any stored surface\n");
}
