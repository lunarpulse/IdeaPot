// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 11 Git-document persistence scenario: the real
//! `register_git_document` and the Git half of `Import again` over each
//! backend's commit, content, ledger and workbench ports with a scripted
//! Git port, under a Git grant recorded through the commit port.

use super::officialization::{officialization_fixture, OFFICIALIZATION_TOPIC};
use super::*;

pub(super) async fn git_material(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::connectors_config::ConnectorsConfig;
    use crate::services::connector::{
        import_online_material_again, register_git_document, ConnectorPorts,
    };
    use crate::testkit::connector_stub::{
        open_admission, seed_git_scope, stub_git_id, StubConnectorFetch,
    };
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};
    use crate::{ConnectorIssue, GitDocument, GitFetchOutcome, GitReference};
    use ideapot_wire::connector::{
        GitDocumentRegisterWire, GitExpectationWire, GitRefKindWire,
        ImportOnlineMaterialAgainRequestWire, ImportOnlineOutcomeWire,
    };

    const REPOSITORY: &str = "team/handbook";
    const GUIDE: &str = "docs/guide.md";
    const LATER: &str = "docs/later.md";
    const TEXT: &str = "# Guide\nBody\n";
    const COMMITTED_AT: i64 = 1_700_000_000_000_000;
    let topic = OFFICIALIZATION_TOPIC;
    let human = |id: Uuid| crate::Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    };
    let stub = StubConnectorFetch::new(
        ConnectorsConfig::parse(
            r#"{ "version": 3, "basis": "fixture", "connections": [
              { "id": "fake-git", "kind": "git", "label": "Fake Git host",
                "network": "private", "api_base": "http://git.connector-fake.test:8092/api/v3",
                "repositories": ["team/handbook"], "auth": {"scheme": "none"} } ] }"#,
        )
        .unwrap(),
    );
    let document = |commit: u64| {
        GitFetchOutcome::Fetched(GitDocument {
            commit: stub_git_id(commit),
            blob: stub_git_id(commit + 1000),
            committed_at_micros: COMMITTED_AT,
            bytes: TEXT.replace('\n', "\r\n").into_bytes(),
        })
    };
    stub.script_git(REPOSITORY, GUIDE, "branch:main", document(1));
    stub.script_git(
        REPOSITORY,
        LATER,
        "branch:main",
        GitFetchOutcome::Failed(ConnectorIssue::NotFound),
    );
    let sha256 = crate::ContentDigest::of(TEXT.as_bytes());
    let request = |command: u128, path: &str, expectation| GitDocumentRegisterWire {
        topic_id: topic,
        command_id: fixture_uuid(command),
        connection: "fake-git".into(),
        repository: REPOSITORY.into(),
        path: path.into(),
        ref_kind: GitRefKindWire::Branch,
        reference: "main".into(),
        title: "Guide".into(),
        expectation,
    };
    let clock = Arc::new(FakeClock::new(111));
    let p = h.fresh().await;
    officialization_fixture(&p, owner, member).await;
    let grant = seed_git_scope(
        p.commit.as_ref(),
        p.reader.as_ref(),
        topic,
        "fake-git",
        REPOSITORY,
        "/docs/",
    )
    .await;
    let ids = FakeId::new(0x131000, 0x131000);
    let admission = open_admission();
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
    let ledger_before = replay(&p, "git_material").await.events.len();
    let read = |reference: ContentRef| {
        let content = p.content.clone();
        async move { content.get(&reference).await.unwrap() }
    };

    // A fetched registration: one event, six contents, one receipt.
    let fetched = request(
        0x131001,
        GUIDE,
        GitExpectationWire::Fetched {
            sha256: sha256.to_string(),
            commit: stub_git_id(1).as_str().to_owned(),
        },
    );
    let receipt = register_git_document(&ports, &human(member), fetched.clone())
        .await
        .expect("git_material: register");
    let events = p.reader.load_events(receipt.material_id).await.unwrap();
    assert_eq!(events.len(), 1, "git_material: one event");
    let DomainEvent::MaterialRegistered(registered) = &events[0].event else {
        panic!("git_material: MaterialRegistered");
    };
    assert_eq!(workbench_topic_of(&events[0].event), Some(topic));
    assert_eq!(registered.registered_by, member);
    assert_eq!(registered.audience, crate::MaterialAudience::Registrant);
    let source = registered.connector.as_ref().expect("connector");
    assert_eq!(source.kind, crate::ConnectorKind::Git);
    assert_eq!(source.body_sha256, Some(sha256));
    assert_eq!(source.issue, None);
    assert_eq!(source.grant, Some(grant));
    let git = source.git.as_ref().expect("git source");
    let pin = git.pin.as_ref().expect("pin");
    assert_eq!(pin.commit, stub_git_id(1));
    assert_eq!(pin.blob, stub_git_id(1001));
    assert_eq!(pin.committed_at_micros, COMMITTED_AT);
    let GitReference::Branch(name) = &git.reference else {
        panic!("git_material: branch reference");
    };
    assert_eq!(read(name.clone()).await.as_deref(), Some("main"));
    assert_eq!(
        read(registered.title.clone()).await.as_deref(),
        Some("Guide")
    );
    assert_eq!(read(registered.body.clone()).await.as_deref(), Some(TEXT));
    assert_eq!(
        read(registered.original_location.clone().unwrap())
            .await
            .as_deref(),
        Some("team/handbook:docs/guide.md")
    );
    assert_eq!(
        read(registered.source_revision.clone().unwrap())
            .await
            .as_deref(),
        Some(stub_git_id(1).as_str())
    );
    assert_eq!(
        read(source.provider.clone()).await.as_deref(),
        Some("Fake Git host")
    );
    let all = replay(&p, "git_material").await;
    assert_eq!(all.events.len(), ledger_before + 1);
    all.validate_gap_free().expect("git_material");
    assert_eq!(
        all.events.last().map(|event| &event.recorded.event),
        Some(&events[0].event),
        "git_material: ledger reconstruction"
    );
    assert!(!receipt.cursor.is_empty());
    transcript.push_str("git_material: fetched registration atomic\n");

    // A replay is the same receipt with no second read.
    let reads = stub.git_calls().len();
    let again = register_git_document(&ports, &human(member), fetched)
        .await
        .expect("git_material: replay");
    assert_eq!(again, receipt);
    assert_eq!(stub.git_calls().len(), reads);
    transcript.push_str("git_material: replay\n");

    // An unconfirmed registration, then the successful import again.
    let unconfirmed = register_git_document(
        &ports,
        &human(member),
        request(0x131002, LATER, GitExpectationWire::Unconfirmed),
    )
    .await
    .expect("git_material: unconfirmed");
    let events = p.reader.load_events(unconfirmed.material_id).await.unwrap();
    let DomainEvent::MaterialRegistered(registered) = &events[0].event else {
        panic!("git_material: unconfirmed event");
    };
    let source = registered.connector.as_ref().unwrap();
    assert_eq!(source.issue, Some(ConnectorIssue::NotFound));
    assert!(source.git.as_ref().is_some_and(|git| git.pin.is_none()));
    assert!(registered.source_revision.is_none() && source.body_sha256.is_none());
    stub.script_git(REPOSITORY, LATER, "branch:main", document(2));
    let imported = import_online_material_again(
        &ports,
        &human(member),
        ImportOnlineMaterialAgainRequestWire {
            topic_id: topic,
            command_id: fixture_uuid(0x131003),
            material_id: unconfirmed.material_id,
            expected_version: 1,
        },
    )
    .await
    .expect("git_material: import again");
    assert_eq!(imported.outcome, ImportOnlineOutcomeWire::Imported);
    assert_eq!(imported.version, Some(2));
    let events = p.reader.load_events(unconfirmed.material_id).await.unwrap();
    assert_eq!(events.len(), 2, "git_material: registration and revision");
    let DomainEvent::MaterialRevised(revised) = &events[1].event else {
        panic!("git_material: MaterialRevised");
    };
    let source = revised.connector.as_ref().expect("revised source");
    assert_eq!(source.issue, None);
    let pin = source
        .git
        .as_ref()
        .and_then(|git| git.pin.as_ref())
        .expect("revised pin");
    assert_eq!(pin.commit, stub_git_id(2));
    assert_eq!(
        read(source.revision.clone().expect("marker"))
            .await
            .as_deref(),
        Some(stub_git_id(2).as_str())
    );
    assert_eq!(read(revised.body.clone()).await.as_deref(), Some(TEXT));
    transcript.push_str("git_material: unconfirmed then imported again\n");
}
