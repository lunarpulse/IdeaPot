// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The Slack part of a connector source: the scope bodies, the consistency
//! rules `decide` and every decode of a stored event share, and the closed
//! issue that is never stored.
use ideapot_domain::source::{
    decide, decide_revise_material, evolve, slack_ts_is_valid, ConnectorIssue, ConnectorKind,
    ConnectorSource, ConnectorVersion, ConversationScope, ConversationSource, ConversationUnit,
    GitPin, GitReference, GitSource, MaterialAudience, MaterialRegistered, MaterialState,
    MaterialUpstreamChanged, OnlineFormat, RegisterMaterial, ReviseMaterial, SourceBoundary,
    SourceError,
};
use ideapot_domain::topic::ContentRef;
use ideapot_domain::DomainEvent;
use ideapot_kernel::blob::ContentDigest;
use ideapot_kernel::Uuid;

const CHANNEL: &str = "C0ABCDEFGH";
const ROOT: &str = "1762765920.000100";

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn r(n: u128) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version: 1,
    }
}

fn read_source(unit: ConversationUnit, boundary: SourceBoundary) -> ConnectorSource {
    ConnectorSource {
        kind: ConnectorKind::Slack,
        connection: "fake-slack".into(),
        provider: r(10),
        boundary,
        collected_at_micros: 1_700_000_000_000_000,
        version: Some(ConnectorVersion::ContentDigest),
        format: Some(OnlineFormat::Conversation),
        body_sha256: Some(ContentDigest::of(b"transcript")),
        issue: None,
        revision: None,
        grant: Some(id(60)),
        git: None,
        conversation: Some(ConversationSource {
            unit,
            scope: r(11),
            label: r(12),
            messages: 4,
            speakers: 3,
        }),
    }
}

fn unread_source(issue: ConnectorIssue) -> ConnectorSource {
    let mut source = read_source(ConversationUnit::Thread, SourceBoundary::PrivateChannel);
    source.version = None;
    source.format = None;
    source.body_sha256 = None;
    source.issue = Some(issue);
    let conversation = source.conversation.as_mut().unwrap();
    conversation.messages = 0;
    conversation.speakers = 0;
    source
}

fn command(connector: ConnectorSource) -> RegisterMaterial {
    let read = connector.issue.is_none();
    RegisterMaterial {
        material_id: id(3),
        topic_id: id(1),
        title: r(4),
        body: r(5),
        original_location: Some(r(6)),
        source_revision: read.then(|| r(7)),
        authored_at_micros: None,
        audience: MaterialAudience::Registrant,
        registered_by: id(2),
        attachment: None,
        offline: None,
        connector: Some(connector),
    }
}

fn registers(connector: ConnectorSource) -> bool {
    decide(&MaterialState::default(), command(connector)).is_ok()
}

/// What the stored JSON of a source decodes to: the same check `decide` runs.
fn stored(connector: ConnectorSource) -> Result<MaterialRegistered, String> {
    let event = MaterialRegistered {
        schema_version: 1,
        material_id: id(3),
        topic_id: id(1),
        title: r(4),
        body: r(5),
        original_location: Some(r(6)),
        source_revision: connector.issue.is_none().then(|| r(7)),
        authored_at_micros: None,
        audience: MaterialAudience::Registrant,
        registered_by: id(2),
        attachment: None,
        offline: None,
        connector: Some(connector),
    };
    let json = serde_json::to_string(&event).unwrap();
    serde_json::from_str(&json).map_err(|error| error.to_string())
}

fn web_source() -> ConnectorSource {
    ConnectorSource {
        kind: ConnectorKind::Web,
        connection: "fake-docs".into(),
        provider: r(10),
        boundary: SourceBoundary::ConnectionInternal,
        collected_at_micros: 1_700_000_000_000_000,
        version: Some(ConnectorVersion::ETag),
        format: Some(OnlineFormat::Markdown),
        body_sha256: Some(ContentDigest::of(b"body")),
        issue: None,
        revision: None,
        grant: None,
        git: None,
        conversation: None,
    }
}

#[test]
fn a_thread_scope_body_round_trips_and_a_window_scope_body_too() {
    let thread = ConversationScope::Thread {
        channel: CHANNEL.into(),
        root: ROOT.into(),
    };
    assert_eq!(
        thread.to_body(),
        format!("slack-thread-v1\n{CHANNEL}\n{ROOT}")
    );
    assert_eq!(
        ConversationScope::parse_body(&thread.to_body()),
        Some(thread.clone())
    );
    assert_eq!(thread.unit(), ConversationUnit::Thread);
    assert_eq!(thread.channel(), CHANNEL);

    let window = ConversationScope::Window {
        channel: "G0ABCDEFGH".into(),
        from_micros: 1_762_765_920_000_000,
        to_micros: 1_762_773_120_000_000,
    };
    assert_eq!(
        window.to_body(),
        "slack-window-v1\nG0ABCDEFGH\n1762765920000000\n1762773120000000"
    );
    assert_eq!(
        ConversationScope::parse_body(&window.to_body()),
        Some(window.clone())
    );
    assert_eq!(window.unit(), ConversationUnit::Window);
    assert_eq!(window.channel(), "G0ABCDEFGH");
}

#[test]
fn scope_bodies_that_are_not_exactly_canonical_are_refused() {
    for body in [
        "",
        "slack-thread-v1",
        "slack-thread-v1\nC0ABCDEFGH",
        "slack-thread-v1\nC0ABCDEFGH\n1762765920.000100\n",
        "slack-thread-v1\nC0ABCDEFGH\n1762765920.000100\nextra",
        "slack-thread-v2\nC0ABCDEFGH\n1762765920.000100",
        "slack-thread-v1\nD0ABCDEFGH\n1762765920.000100",
        "slack-thread-v1\nc0abcdefgh\n1762765920.000100",
        "slack-thread-v1\nC0ABCDEFGH\n1762765920.00010",
        "slack-thread-v1\nC0ABCDEFGH\n176276592.0000100",
        "slack-thread-v1\nC0ABCDEFGH\n1762765920000100",
        "slack-thread-v1\nC0ABCDEFGH\n1762765920.00010a",
        "slack-thread-v1\nC0ABCDEFGH\n 1762765920.000100",
        "slack-thread-v1\r\nC0ABCDEFGH\r\n1762765920.000100",
        "slack-window-v1\nC0ABCDEFGH\n1\n2\n",
        "slack-window-v1\nC0ABCDEFGH\n1\n",
        "slack-window-v1\nC0ABCDEFGH\n2\n2",
        "slack-window-v1\nC0ABCDEFGH\n3\n2",
        "slack-window-v1\nC0ABCDEFGH\n0\n2",
        "slack-window-v1\nC0ABCDEFGH\n-1\n2",
        "slack-window-v1\nC0ABCDEFGH\n+1\n2",
        "slack-window-v1\nC0ABCDEFGH\n01\n2",
        "slack-window-v1\nC0ABCDEFGH\n1.5\n2",
        "slack-window-v1\nC0ABCDEFGH\n1\n99999999999999999999",
        "slack-window-v1\nD0ABCDEFGH\n1\n2",
        "slack-window-v1\nC0ABCDEFGH\n1762765920.000100\n2",
        "channel-scope-v1\nC0ABCDEFGH",
        "web-scope-v1\nC0ABCDEFGH\n1",
    ] {
        assert_eq!(ConversationScope::parse_body(body), None, "{body:?}");
    }
    assert!(slack_ts_is_valid("1762765920.000100"));
    for bad in [
        "",
        ".",
        "1762765920.00010",
        "17627659200.000100",
        "1762765920,000100",
    ] {
        assert!(!slack_ts_is_valid(bad), "{bad:?}");
    }
}

#[test]
fn a_consistent_slack_source_registers_in_each_documented_shape() {
    for (unit, boundary) in [
        (ConversationUnit::Thread, SourceBoundary::PrivateChannel),
        (ConversationUnit::Thread, SourceBoundary::PublicChannel),
        (ConversationUnit::Window, SourceBoundary::PrivateChannel),
        (ConversationUnit::Window, SourceBoundary::PublicChannel),
    ] {
        let source = read_source(unit, boundary);
        assert!(registers(source.clone()));
        assert!(stored(source).is_ok());
    }
    // A single speaker and every message by one speaker are real
    // conversations.
    let mut one = read_source(ConversationUnit::Thread, SourceBoundary::PublicChannel);
    one.conversation.as_mut().unwrap().messages = 1;
    one.conversation.as_mut().unwrap().speakers = 1;
    assert!(registers(one));
    // An unconfirmed registration keeps its scope and assumes the stricter
    // boundary, whatever failed (the closed issues that can be stored).
    for issue in [
        ConnectorIssue::TimedOut,
        ConnectorIssue::TooLarge,
        ConnectorIssue::AccessDenied,
        ConnectorIssue::NotFound,
        ConnectorIssue::ProviderError,
        ConnectorIssue::RateLimited,
        ConnectorIssue::InvalidResponse,
        ConnectorIssue::CredentialsMissing,
    ] {
        assert!(registers(unread_source(issue)), "{issue:?}");
        let event = stored(unread_source(issue)).unwrap();
        assert!(event.is_unconfirmed());
    }
}

fn edited(mut source: ConnectorSource, edit: impl FnOnce(&mut ConnectorSource)) -> ConnectorSource {
    edit(&mut source);
    source
}

fn thread() -> ConnectorSource {
    read_source(ConversationUnit::Thread, SourceBoundary::PrivateChannel)
}

fn counts(source: &mut ConnectorSource) -> &mut ConversationSource {
    source.conversation.as_mut().unwrap()
}

#[test]
fn every_inconsistent_slack_source_is_refused_by_decide_and_by_decode() {
    let unread = || unread_source(ConnectorIssue::ProviderError);
    let cases = [
        (
            "without conversation",
            edited(thread(), |s| s.conversation = None),
        ),
        (
            "with a git part",
            edited(thread(), |s| {
                s.git = Some(GitSource {
                    reference: GitReference::Branch(r(20)),
                    pin: None,
                })
            }),
        ),
        (
            "web boundary",
            edited(thread(), |s| s.boundary = SourceBoundary::PublicWeb),
        ),
        (
            "internal boundary",
            edited(thread(), |s| {
                s.boundary = SourceBoundary::ConnectionInternal
            }),
        ),
        (
            "etag",
            edited(thread(), |s| s.version = Some(ConnectorVersion::ETag)),
        ),
        (
            "git commit",
            edited(thread(), |s| s.version = Some(ConnectorVersion::GitCommit)),
        ),
        (
            "read without a version",
            edited(thread(), |s| s.version = None),
        ),
        (
            "markdown",
            edited(thread(), |s| s.format = Some(OnlineFormat::Markdown)),
        ),
        (
            "read without a format",
            edited(thread(), |s| s.format = None),
        ),
        (
            "read without a digest",
            edited(thread(), |s| s.body_sha256 = None),
        ),
        ("no messages", edited(thread(), |s| counts(s).messages = 0)),
        ("no speakers", edited(thread(), |s| counts(s).speakers = 0)),
        (
            "more speakers than messages",
            edited(thread(), |s| counts(s).speakers = 5),
        ),
        (
            "scope without a version",
            edited(thread(), |s| counts(s).scope.version = 0),
        ),
        (
            "label without a version",
            edited(thread(), |s| counts(s).label.version = 0),
        ),
        (
            "nil grant",
            edited(thread(), |s| s.grant = Some(Uuid::nil())),
        ),
        (
            "bad connection id",
            edited(thread(), |s| s.connection = "Fake Slack".into()),
        ),
        (
            "unconfirmed on a public channel",
            edited(unread(), |s| s.boundary = SourceBoundary::PublicChannel),
        ),
        (
            "unconfirmed on an internal boundary",
            edited(unread(), |s| {
                s.boundary = SourceBoundary::ConnectionInternal
            }),
        ),
        (
            "unconfirmed with messages",
            edited(unread(), |s| counts(s).messages = 1),
        ),
        (
            "unconfirmed with speakers",
            edited(unread(), |s| counts(s).speakers = 1),
        ),
        (
            "unconfirmed with a version",
            edited(unread(), |s| {
                s.version = Some(ConnectorVersion::ContentDigest)
            }),
        ),
        (
            "unconfirmed with a format",
            edited(unread(), |s| s.format = Some(OnlineFormat::Conversation)),
        ),
        (
            "unconfirmed with a digest",
            edited(unread(), |s| s.body_sha256 = Some(ContentDigest::of(b"x"))),
        ),
        (
            "unconfirmed without conversation",
            edited(unread(), |s| s.conversation = None),
        ),
    ];
    for (name, source) in cases {
        assert!(!registers(source.clone()), "decide accepted: {name}");
        let error = stored(source).expect_err(name);
        assert!(
            error.contains("an online material record is inconsistent"),
            "{name}: {error}"
        );
        // The error never carries a stored value.
        assert!(!error.contains("fake-slack"), "{name}: {error}");
    }
}

#[test]
fn other_kinds_refuse_what_belongs_to_slack() {
    assert!(registers(web_source()));
    let mut cases: Vec<(&str, ConnectorSource)> = Vec::new();
    for boundary in [
        SourceBoundary::PublicChannel,
        SourceBoundary::PrivateChannel,
    ] {
        let mut source = web_source();
        source.boundary = boundary;
        cases.push(("web with a channel boundary", source));
    }
    let mut source = web_source();
    source.conversation =
        read_source(ConversationUnit::Thread, SourceBoundary::PrivateChannel).conversation;
    cases.push(("web with a conversation", source));
    let mut source = web_source();
    source.format = Some(OnlineFormat::Conversation);
    cases.push(("web with the conversation format", source));
    let mut source = web_source();
    source.version = Some(ConnectorVersion::ContentDigest);
    source.format = Some(OnlineFormat::Conversation);
    cases.push(("web digest with the conversation format", source));
    let mut git = ConnectorSource {
        kind: ConnectorKind::Git,
        connection: "fake-git".into(),
        provider: r(10),
        boundary: SourceBoundary::ConnectionInternal,
        collected_at_micros: 1_700_000_000_000_000,
        version: Some(ConnectorVersion::GitCommit),
        format: Some(OnlineFormat::Markdown),
        body_sha256: Some(ContentDigest::of(b"body")),
        issue: None,
        revision: None,
        grant: None,
        git: Some(GitSource {
            reference: GitReference::Branch(r(20)),
            pin: Some(GitPin {
                commit: ideapot_domain::source::GitObjectId::parse(&"a".repeat(40)).unwrap(),
                blob: ideapot_domain::source::GitObjectId::parse(&"b".repeat(40)).unwrap(),
                committed_at_micros: 1_699_999_000_000_000,
            }),
        }),
        conversation: None,
    };
    assert!(registers(git.clone()));
    git.format = Some(OnlineFormat::Conversation);
    cases.push(("git with the conversation format", git.clone()));
    git.format = Some(OnlineFormat::Markdown);
    git.conversation =
        read_source(ConversationUnit::Thread, SourceBoundary::PrivateChannel).conversation;
    cases.push(("git with a conversation", git.clone()));
    git.conversation = None;
    git.boundary = SourceBoundary::PrivateChannel;
    cases.push(("git with a channel boundary", git));
    for (name, source) in cases {
        assert!(!registers(source.clone()), "decide accepted: {name}");
        assert!(stored(source).is_err(), "decode accepted: {name}");
    }
}

#[test]
fn a_direct_conversation_is_never_stored_for_any_kind() {
    for source in [unread_source(ConnectorIssue::DirectConversation), {
        let mut web = web_source();
        web.version = None;
        web.format = None;
        web.body_sha256 = None;
        web.issue = Some(ConnectorIssue::DirectConversation);
        web
    }] {
        assert!(!registers(source.clone()));
        let error = stored(source).unwrap_err();
        assert!(
            error.contains("an online material record is inconsistent"),
            "{error}"
        );
    }
    assert_eq!(
        ConnectorIssue::DirectConversation.describe(),
        "The conversation is a direct message"
    );
    // The other response-only sentence stays refused too.
    assert!(!registers(unread_source(
        ConnectorIssue::ConnectionNotConfigured
    )));
}

#[test]
fn the_closed_labels_are_fixed() {
    assert_eq!(SourceBoundary::PublicChannel.describe(), "Public channel");
    assert_eq!(SourceBoundary::PrivateChannel.describe(), "Private channel");
    assert_eq!(
        OnlineFormat::Conversation.describe(),
        "Conversation transcript"
    );
}

fn registered_state(source: ConnectorSource) -> MaterialState {
    let event = decide(&MaterialState::default(), command(source)).unwrap();
    let mut state = MaterialState::default();
    evolve(&mut state, &DomainEvent::MaterialRegistered(event));
    state
}

fn revision(connector: ConnectorSource) -> ReviseMaterial {
    ReviseMaterial {
        material_id: id(3),
        topic_id: id(1),
        version: 1,
        body: r(30),
        reason: r(31),
        revised_by: id(2),
        attachment: None,
        connector: Some(connector),
    }
}

#[test]
fn a_revision_keeps_the_unit_and_the_stored_scope() {
    let registered = read_source(ConversationUnit::Thread, SourceBoundary::PrivateChannel);
    let state = registered_state(registered.clone());
    let mut next = registered.clone();
    next.revision = Some(r(32));
    next.body_sha256 = Some(ContentDigest::of(b"edited"));
    next.conversation.as_mut().unwrap().messages = 5;
    next.conversation.as_mut().unwrap().label = r(33);
    // The boundary the source has now is the version's own; the scope is not.
    next.boundary = SourceBoundary::PublicChannel;
    assert!(decide_revise_material(&state, revision(next.clone())).is_ok());

    let mut other_scope = next.clone();
    other_scope.conversation.as_mut().unwrap().scope = r(34);
    assert_eq!(
        decide_revise_material(&state, revision(other_scope)),
        Err(SourceError::InvalidConnectorSource)
    );
    let mut other_unit = next.clone();
    other_unit.conversation.as_mut().unwrap().unit = ConversationUnit::Window;
    assert_eq!(
        decide_revise_material(&state, revision(other_unit)),
        Err(SourceError::InvalidConnectorSource)
    );
    let mut without = next.clone();
    without.conversation = None;
    assert_eq!(
        decide_revise_material(&state, revision(without)),
        Err(SourceError::InvalidConnectorSource)
    );
    let mut other_kind = web_source();
    other_kind.revision = Some(r(32));
    assert_eq!(
        decide_revise_material(&state, revision(other_kind)),
        Err(SourceError::InvalidConnectorSource)
    );
    // A failed read never makes a version.
    let mut failed = unread_source(ConnectorIssue::NotFound);
    failed.revision = Some(r(32));
    assert_eq!(
        decide_revise_material(&state, revision(failed)),
        Err(SourceError::InvalidConnectorSource)
    );
    // A web document never becomes a conversation.
    let web_state = registered_state(web_source());
    assert_eq!(
        decide_revise_material(&web_state, revision(next)),
        Err(SourceError::InvalidConnectorSource)
    );
}

#[test]
fn an_observation_of_a_conversation_decodes_only_when_its_source_is_consistent() {
    let observation = |source: ConnectorSource| MaterialUpstreamChanged {
        schema_version: 1,
        material_id: id(3),
        topic_id: id(1),
        observed_by: id(2),
        compared_version: 1,
        body: r(40),
        connector: source,
        reviewed_at_source: None,
    };
    let mut observed = read_source(ConversationUnit::Window, SourceBoundary::PublicChannel);
    observed.revision = Some(r(41));
    let json = serde_json::to_string(&observation(observed.clone())).unwrap();
    assert_eq!(
        serde_json::from_str::<MaterialUpstreamChanged>(&json).unwrap(),
        observation(observed.clone())
    );
    let mut bare = observed.clone();
    bare.conversation = None;
    let json = serde_json::to_string(&observation(bare)).unwrap();
    assert!(serde_json::from_str::<MaterialUpstreamChanged>(&json).is_err());
    let mut empty = observed;
    empty.conversation.as_mut().unwrap().messages = 0;
    let json = serde_json::to_string(&observation(empty)).unwrap();
    assert!(serde_json::from_str::<MaterialUpstreamChanged>(&json).is_err());
}

#[test]
fn a_stored_event_without_the_conversation_key_decodes_unchanged() {
    let web = stored(web_source()).unwrap();
    let json = serde_json::to_string(&web).unwrap();
    assert!(!json.contains("conversation"), "{json}");
    assert_eq!(
        serde_json::from_str::<MaterialRegistered>(&json).unwrap(),
        web
    );
}
