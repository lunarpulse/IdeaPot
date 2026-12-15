// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 11 conversation persistence scenario: the real
//! `register_conversation`, `refresh_online_material` and the conversation
//! half of `Import again` over each backend's commit, content, ledger and
//! workbench ports with a scripted conversation port, under channel grants
//! recorded through the commit port.

use super::officialization::{officialization_fixture, OFFICIALIZATION_TOPIC};
use super::*;

pub(super) async fn conversation_material(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::connectors_config::ConnectorsConfig;
    use crate::input_budget::input_budget;
    use crate::services::connector::{
        import_online_material_again, refresh_online_material, register_conversation,
        render_conversation, ConnectorPorts,
    };
    use crate::services::workbench::WorkbenchError;
    use crate::testkit::connector_stub::{open_admission, seed_channel_scope, StubConnectorFetch};
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};
    use crate::{
        ConnectorIssue, ConversationFetchOutcome, ConversationScope, FetchedConversation,
        FetchedMessage, SourceBoundary, SpeakerName, TopicWorkbenchService,
    };
    use ideapot_wire::connector::{
        ConversationRegisterWire, ConversationUnitWire, ImportOnlineMaterialAgainRequestWire,
        ImportOnlineOutcomeWire, OnlineExpectationWire, RefreshOnlineMaterialRequestWire,
        RefreshOnlineOutcomeWire,
    };

    const PRIVATE: &str = "C0ABCDEFGH";
    const PUBLIC: &str = "C0PUBLIC01";
    const LATER: &str = "C0LATERTHR";
    const ROOT: &str = "1699999000.000100";
    const LATER_ROOT: &str = "1699999500.000100";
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
              { "id": "fake-slack", "kind": "slack", "label": "Fake Slack",
                "network": "private", "api_origin": "http://slack.connector-fake.test:8093",
                "workspace_url": "https://fake-workspace.slack.test",
                "auth": {"scheme": "bearer", "secret_file": "fake-slack-token"},
                "allow_http_credentials": true } ] }"#,
        )
        .unwrap(),
    );
    stub.set_secret("fake-slack-token", "tok-1");
    let message = |name: &str, channel: &str, at: i64, text: &str| FetchedMessage {
        speaker: SpeakerName::Member(name.into()),
        posted_at_micros: at,
        permalink: format!(
            "https://fake-workspace.slack.test/archives/{channel}/p{}{:06}",
            at / 1_000_000,
            at % 1_000_000
        ),
        text: text.into(),
        edited: false,
        deleted: false,
        reply_count: 0,
        files: 0,
    };
    let conversation = |channel: &str, boundary, root: i64, edit: &str| FetchedConversation {
        channel_name: "design".into(),
        boundary,
        messages: vec![
            message("Mina", channel, root, "Shall we go with option A?"),
            message("Joon", channel, root + 60_000_000, edit),
        ],
        system_messages_omitted: 0,
    };
    let thread = |channel: &str, root: &str| ConversationScope::Thread {
        channel: channel.into(),
        root: root.into(),
    };
    let window = ConversationScope::Window {
        channel: PUBLIC.into(),
        from_micros: 1_699_992_000_000_000,
        to_micros: 1_699_999_200_000_000,
    };
    let reply_one = conversation(
        PRIVATE,
        SourceBoundary::PrivateChannel,
        1_699_999_000_000_100,
        "I agree",
    );
    let render = |scope: &ConversationScope, fetched: &FetchedConversation| {
        render_conversation("Slack", scope, fetched, &input_budget().conversation)
            .expect("conversation_material: render")
    };
    let thread_body = render(&thread(PRIVATE, ROOT), &reply_one).body;
    let thread_sha = crate::ContentDigest::of(thread_body.as_bytes());
    stub.script_conversation(
        &thread(PRIVATE, ROOT).to_body(),
        ConversationFetchOutcome::Fetched(reply_one.clone()),
    );
    let public_window = FetchedConversation {
        channel_name: "general".into(),
        boundary: SourceBoundary::PublicChannel,
        messages: vec![message("Mina", PUBLIC, 1_699_993_800_000_000, "Standup")],
        system_messages_omitted: 1,
    };
    let window_sha = crate::ContentDigest::of(render(&window, &public_window).body.as_bytes());
    stub.script_conversation(
        &window.to_body(),
        ConversationFetchOutcome::Fetched(public_window),
    );
    stub.script_conversation(
        &thread(LATER, LATER_ROOT).to_body(),
        ConversationFetchOutcome::Failed(ConnectorIssue::ProviderError),
    );
    let request = |command: u128, channel: &str, unit, expectation| ConversationRegisterWire {
        topic_id: topic,
        command_id: fixture_uuid(command),
        connection: "fake-slack".into(),
        channel: channel.into(),
        unit,
        title: "Conversation".into(),
        expectation,
    };
    let thread_unit = |root: &str| ConversationUnitWire::Thread { link: root.into() };
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let p = h.fresh().await;
    officialization_fixture(&p, owner, member).await;
    let mut grants = Vec::new();
    for channel in [PRIVATE, PUBLIC, LATER] {
        grants.push(
            seed_channel_scope(
                p.commit.as_ref(),
                p.reader.as_ref(),
                topic,
                "fake-slack",
                channel,
            )
            .await,
        );
    }
    let ids = FakeId::new(0x139000, 0x139000);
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
    let ledger_before = replay(&p, "conversation_material").await.events.len();
    let read = |reference: ContentRef| {
        let content = p.content.clone();
        async move { content.get(&reference).await.unwrap() }
    };

    // A fetched thread registration: one event, seven contents, one receipt.
    let fetched = request(
        0x139001,
        PRIVATE,
        thread_unit(ROOT),
        OnlineExpectationWire::Fetched {
            sha256: thread_sha.to_string(),
        },
    );
    let receipt = register_conversation(&ports, &human(member), fetched.clone())
        .await
        .expect("conversation_material: register");
    let events = p.reader.load_events(receipt.material_id).await.unwrap();
    assert_eq!(events.len(), 1, "conversation_material: one event");
    let DomainEvent::MaterialRegistered(registered) = &events[0].event else {
        panic!("conversation_material: MaterialRegistered");
    };
    assert_eq!(workbench_topic_of(&events[0].event), Some(topic));
    assert_eq!(registered.registered_by, member);
    assert_eq!(registered.audience, crate::MaterialAudience::Registrant);
    let source = registered.connector.as_ref().expect("connector");
    assert_eq!(source.kind, crate::ConnectorKind::Slack);
    assert_eq!(source.boundary, SourceBoundary::PrivateChannel);
    assert_eq!(source.body_sha256, Some(thread_sha));
    assert_eq!(source.issue, None);
    assert_eq!(source.grant, Some(grants[0]));
    let shown = source.conversation.as_ref().expect("conversation");
    assert_eq!((shown.messages, shown.speakers), (2, 2));
    assert_eq!(
        read(shown.scope.clone()).await.as_deref(),
        Some(format!("slack-thread-v1\n{PRIVATE}\n{ROOT}").as_str())
    );
    assert_eq!(
        read(shown.label.clone()).await.as_deref(),
        Some("Thread started 2023-11-14 21:56 UTC")
    );
    assert_eq!(
        read(registered.body.clone()).await.as_deref(),
        Some(thread_body.as_str())
    );
    assert_eq!(
        read(registered.source_revision.clone().unwrap())
            .await
            .as_deref(),
        Some(format!("sha256:{thread_sha}").as_str())
    );
    assert_eq!(
        read(source.provider.clone()).await.as_deref(),
        Some("Fake Slack")
    );
    assert_eq!(
        read(registered.original_location.clone().unwrap())
            .await
            .as_deref(),
        Some("https://fake-workspace.slack.test/archives/C0ABCDEFGH/p1699999000000100")
    );
    let all = replay(&p, "conversation_material").await;
    assert_eq!(all.events.len(), ledger_before + 1);
    all.validate_gap_free().expect("conversation_material");
    assert_eq!(
        all.events.last().map(|event| &event.recorded.event),
        Some(&events[0].event),
        "conversation_material: ledger reconstruction"
    );
    assert!(!receipt.cursor.is_empty());
    transcript.push_str("conversation_material: thread registration atomic\n");

    // A replay is the same receipt with no second read.
    let reads = stub.conversation_calls().len();
    let again = register_conversation(&ports, &human(member), fetched)
        .await
        .expect("conversation_material: replay");
    assert_eq!(again, receipt);
    assert_eq!(stub.conversation_calls().len(), reads);
    transcript.push_str("conversation_material: replay\n");

    // A window of a public channel.
    let windowed = register_conversation(
        &ports,
        &human(member),
        request(
            0x139002,
            PUBLIC,
            ConversationUnitWire::Window {
                from_utc: "2023-11-14 20:00".into(),
                to_utc: "2023-11-14 22:00".into(),
            },
            OnlineExpectationWire::Fetched {
                sha256: window_sha.to_string(),
            },
        ),
    )
    .await
    .expect("conversation_material: window");
    let events = p.reader.load_events(windowed.material_id).await.unwrap();
    let DomainEvent::MaterialRegistered(registered) = &events[0].event else {
        panic!("conversation_material: window event");
    };
    let source = registered.connector.as_ref().unwrap();
    assert_eq!(source.boundary, SourceBoundary::PublicChannel);
    assert_eq!(
        source.conversation.as_ref().unwrap().unit,
        crate::ConversationUnit::Window
    );
    transcript.push_str("conversation_material: window registration\n");

    // An unconfirmed registration assumes the stricter boundary and stores
    // six contents; the successful import again records what was observed.
    let unconfirmed = register_conversation(
        &ports,
        &human(member),
        request(
            0x139003,
            LATER,
            thread_unit(LATER_ROOT),
            OnlineExpectationWire::Unconfirmed,
        ),
    )
    .await
    .expect("conversation_material: unconfirmed");
    let events = p.reader.load_events(unconfirmed.material_id).await.unwrap();
    let DomainEvent::MaterialRegistered(registered) = &events[0].event else {
        panic!("conversation_material: unconfirmed event");
    };
    let source = registered.connector.as_ref().unwrap();
    assert_eq!(source.issue, Some(ConnectorIssue::ProviderError));
    assert_eq!(source.boundary, SourceBoundary::PrivateChannel);
    assert!(registered.source_revision.is_none() && source.body_sha256.is_none());
    assert_eq!(read(registered.body.clone()).await.as_deref(), Some(""));
    let later = conversation(
        LATER,
        SourceBoundary::PublicChannel,
        1_699_999_500_000_100,
        "Fine by me",
    );
    stub.script_conversation(
        &thread(LATER, LATER_ROOT).to_body(),
        ConversationFetchOutcome::Fetched(later),
    );
    let imported = import_online_material_again(
        &ports,
        &human(member),
        ImportOnlineMaterialAgainRequestWire {
            topic_id: topic,
            command_id: fixture_uuid(0x139004),
            material_id: unconfirmed.material_id,
            expected_version: 1,
        },
    )
    .await
    .expect("conversation_material: import again");
    assert_eq!(imported.outcome, ImportOnlineOutcomeWire::Imported);
    let events = p.reader.load_events(unconfirmed.material_id).await.unwrap();
    let DomainEvent::MaterialRevised(revised) = &events[1].event else {
        panic!("conversation_material: MaterialRevised");
    };
    let source = revised.connector.as_ref().expect("revised source");
    assert_eq!(source.boundary, SourceBoundary::PublicChannel);
    assert_eq!(source.issue, None);
    transcript.push_str("conversation_material: unconfirmed then imported again\n");

    // An edit at the source is observed, not adopted.
    stub.script_conversation(
        &thread(PRIVATE, ROOT).to_body(),
        ConversationFetchOutcome::Fetched(conversation(
            PRIVATE,
            SourceBoundary::PrivateChannel,
            1_699_999_000_000_100,
            "I agree, with a change",
        )),
    );
    let refreshed = refresh_online_material(
        &ports,
        &human(member),
        RefreshOnlineMaterialRequestWire {
            topic_id: topic,
            command_id: fixture_uuid(0x139005),
            material_id: receipt.material_id,
            expected_version: 1,
        },
    )
    .await
    .expect("conversation_material: refresh");
    assert_eq!(refreshed.outcome, RefreshOnlineOutcomeWire::NewerVersion);
    let events = p.reader.load_events(receipt.material_id).await.unwrap();
    assert_eq!(events.len(), 2);
    assert!(matches!(
        events[1].event,
        DomainEvent::MaterialUpstreamChanged(_)
    ));
    transcript.push_str("conversation_material: edit observed\n");

    // A failed commit at any stage leaves no event, content or receipt.
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let command = 0x139100 + stage as u128;
        let attempt = request(
            command,
            PRIVATE,
            thread_unit(ROOT),
            OnlineExpectationWire::Fetched {
                sha256: crate::ContentDigest::of(
                    render(
                        &thread(PRIVATE, ROOT),
                        &conversation(
                            PRIVATE,
                            SourceBoundary::PrivateChannel,
                            1_699_999_000_000_100,
                            "I agree, with a change",
                        ),
                    )
                    .body
                    .as_bytes(),
                )
                .to_string(),
            },
        );
        let seed = 0x13a000 + command as u64 * 16;
        let title = ContentRef {
            content_id: FakeId::new(seed, seed).next_uuid(),
            version: 1,
        };
        let ids = FakeId::new(seed, seed);
        let ports = ConnectorPorts { ids: &ids, ..ports };
        let before = replay(&p, "conversation_material").await.events.len();
        // Any lazy attribution a read performs happens before the fault is armed.
        p.workbench.workbench_snapshot(topic).await.unwrap();
        h.fail_next_commit_at(stage).await;
        let failed = register_conversation(&ports, &human(member), attempt.clone()).await;
        assert!(
            failed.is_err(),
            "conversation_material {stage:?}: must fail"
        );
        assert_eq!(
            replay(&p, "conversation_material").await.events.len(),
            before,
            "conversation_material {stage:?}: no event"
        );
        assert_eq!(
            p.content.get(&title).await.unwrap(),
            None,
            "conversation_material {stage:?}: no content"
        );
        assert_eq!(
            p.commit
                .lookup_idempotent(
                    &IdempotencyKey {
                        principal_id: member,
                        command_type: "RegisterConversation".into(),
                        scope_marker: topic.to_string(),
                        key: fixture_uuid(command),
                    },
                    [0; 32],
                )
                .await
                .unwrap(),
            None,
            "conversation_material {stage:?}: no receipt"
        );
        // The retry is a first execution.
        let ids = FakeId::new(seed + 0x1000, seed + 0x1000);
        let retry = ConnectorPorts { ids: &ids, ..ports };
        register_conversation(&retry, &human(member), attempt)
            .await
            .unwrap_or_else(|error| panic!("conversation_material {stage:?}: retry {error:?}"));
        assert_eq!(
            replay(&p, "conversation_material").await.events.len(),
            before + 1,
            "conversation_material {stage:?}: retried once"
        );
        transcript.push_str(&format!(
            "conversation_material {stage:?}: rolled back and retried\n"
        ));
    }

    // A stored Slack source without its conversation is `Unavailable`.
    let broken = Uuid::from_u128(0x139900);
    let reference = |n: u128| ContentRef {
        content_id: Uuid::from_u128(0x139900 + n),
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
        audience: crate::MaterialAudience::Registrant,
        registered_by: member,
        attachment: None,
        offline: None,
        connector: Some(crate::ConnectorSource {
            kind: crate::ConnectorKind::Slack,
            connection: "fake-slack".into(),
            provider: reference(5),
            boundary: SourceBoundary::PrivateChannel,
            collected_at_micros: 111,
            version: Some(crate::ConnectorVersion::ContentDigest),
            format: Some(crate::OnlineFormat::Conversation),
            body_sha256: Some(crate::ContentDigest::of(b"x")),
            issue: None,
            revision: None,
            grant: Some(grants[0]),
            git: None,
            conversation: None,
        }),
    });
    let mut corrupt = batch(owner, 0x139901, &[(broken, 0, 1)]);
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
        .expect("conversation_material: corrupt fixture");
    let service = TopicWorkbenchService::new(
        p.workbench.clone(),
        p.access.clone(),
        p.content.clone(),
        clock.clone(),
    );
    assert_eq!(
        service.read(member, topic).await.map(|_| ()),
        Err(WorkbenchError::Unavailable),
        "conversation_material: malformed source is unavailable"
    );
    transcript.push_str("conversation_material: malformed source unavailable\n");
}
