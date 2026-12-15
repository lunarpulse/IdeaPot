// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The guarded Slack fetcher against the in-process fake workspace: threads
//! and windows, paging, direct conversations and membership, every status and
//! error code, every budget, the notation table, the request shape (POST
//! form, four methods, nothing in the address), the bearer header, its
//! rotation, the echo defence and the address guard. Each refusal and failure
//! is asserted next to the fake's own request counters, so a refusal that
//! still reached the workspace cannot pass; every outcome is a closed value
//! with no text to leak.

use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ideapot_adapters::connector::fake_slack::{
    ChannelKind, ChannelPatch, ChannelSpec, FakeSlackHost, FaultSpec, MessageSpec, Tamper, UserSpec,
};
use ideapot_adapters::connector::{
    ConnectorFetcher, FileCredentialStore, GitFetcher, SlackFetcher, WebFetcher,
};
use ideapot_application::connectors_config::{ConnectorsConfig, SlackConnection};
use ideapot_application::input_budget::ConversationBudget;
use ideapot_application::{
    render_conversation, ChannelScope, ConnectorFetchPort, ConnectorIssue, ConnectorSecret,
    ConversationFetchOutcome, ConversationFetchRequest, ConversationScope, FetchedConversation,
    PermittedChannelScopes, SecretFileName, SourceBoundary, SpeakerName, Uuid,
};

const FIXTURE: &str = include_str!("../../../e2e/fixtures/connector-slack.json");
const TOKEN: &str = "fake-slack-bot-token";
const SECRET_FILE: &str = "fake-slack-token";
const PRIVATE: &str = "C0PRIVATE01";
const PUBLIC: &str = "C0PUBLIC001";
const ROOT: &str = "1762765920.000100";
/// 2025-11-10T09:12:00Z.
const T0: i64 = 1_762_765_920_000_000;
const METHODS: [&str; 4] = [
    "conversations.info",
    "conversations.replies",
    "conversations.history",
    "users.info",
];

fn budget() -> ConversationBudget {
    ConversationBudget {
        max_messages: 200,
        max_window_days: 7,
        max_chars: 200_000,
        max_response_bytes: 1_048_576,
        timeout_ms: 3_000,
        max_requests: 24,
    }
}

fn loopback(_: &str) -> Option<Vec<IpAddr>> {
    Some(vec![IpAddr::from([127, 0, 0, 1])])
}

fn secret(value: &str) -> ConnectorSecret {
    ConnectorSecret::new(value.to_owned()).unwrap()
}

fn planted() -> String {
    format!("ideapot-planted-{}", Uuid::new_v4().simple())
}

struct Lab {
    host: FakeSlackHost,
    port: u16,
    config: ConnectorsConfig,
}

fn config_for(port: u16) -> ConnectorsConfig {
    ConnectorsConfig::parse(&format!(
        r#"{{ "version": 4, "basis": "fixture", "connections": [
          {{ "id": "fake-slack", "kind": "slack", "label": "Fake Slack",
             "network": "private",
             "api_origin": "http://slack.connector-fake.test:{port}",
             "workspace_url": "https://fake-workspace.slack.test",
             "auth": {{"scheme": "bearer", "secret_file": "{SECRET_FILE}"}},
             "allow_http_credentials": true }},
          {{ "id": "public-slack", "kind": "slack", "label": "Public Slack",
             "network": "public",
             "api_origin": "http://slack-public.connector-fake.test:{port}",
             "workspace_url": "https://fake-workspace.slack.test",
             "auth": {{"scheme": "bearer", "secret_file": "{SECRET_FILE}"}},
             "allow_http_credentials": true }} ] }}"#
    ))
    .expect("config")
}

async fn lab() -> Lab {
    let host = FakeSlackHost::from_fixture(FIXTURE).expect("fixture");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let router = host.api_router();
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    Lab {
        host,
        port,
        config: config_for(port),
    }
}

fn thread(channel: &str, root: &str) -> ConversationScope {
    ConversationScope::Thread {
        channel: channel.to_owned(),
        root: root.to_owned(),
    }
}

fn window(channel: &str, from_micros: i64, to_micros: i64) -> ConversationScope {
    ConversationScope::Window {
        channel: channel.to_owned(),
        from_micros,
        to_micros,
    }
}

fn failed(issue: ConnectorIssue) -> ConversationFetchOutcome {
    ConversationFetchOutcome::Failed(issue)
}

fn fetched(outcome: ConversationFetchOutcome) -> FetchedConversation {
    match outcome {
        ConversationFetchOutcome::Fetched(conversation) => conversation,
        other => panic!("expected a conversation, got {other:?}"),
    }
}

fn speakers(conversation: &FetchedConversation) -> Vec<String> {
    conversation
        .messages
        .iter()
        .map(|message| match &message.speaker {
            SpeakerName::Member(name) => format!("member {name}"),
            SpeakerName::App(name) => format!("app {name}"),
            SpeakerName::Unknown => "unknown".to_owned(),
        })
        .collect()
}

fn texts(conversation: &FetchedConversation) -> Vec<&str> {
    conversation
        .messages
        .iter()
        .map(|message| message.text.as_str())
        .collect()
}

fn fault(error: &str) -> FaultSpec {
    FaultSpec {
        error: Some(error.to_owned()),
        ..FaultSpec::default()
    }
}

fn status(status: u16) -> FaultSpec {
    FaultSpec {
        status: Some(status),
        ..FaultSpec::default()
    }
}

fn tamper(tamper: Tamper) -> FaultSpec {
    FaultSpec {
        tamper: Some(tamper),
        ..FaultSpec::default()
    }
}

fn reflecting(value: &str) -> FaultSpec {
    FaultSpec {
        reflect: Some(value.to_owned()),
        ..FaultSpec::default()
    }
}

fn only(method: &str, mut spec: FaultSpec) -> FaultSpec {
    spec.methods = vec![method.to_owned()];
    spec
}

/// A public channel with a name: the provider's answer needs one.
fn named() -> ChannelSpec {
    ChannelSpec {
        name: Some("scratch".to_owned()),
        ..ChannelSpec::default()
    }
}

fn say(user: &str, text: &str) -> MessageSpec {
    MessageSpec {
        user: Some(user.to_owned()),
        text: text.to_owned(),
        ..MessageSpec::default()
    }
}

/// What a read presents: the credential, every earlier one, and whether the
/// scope's channel is granted to the topic.
#[derive(Clone, Copy)]
struct Auth<'a> {
    credential: Option<&'a ConnectorSecret>,
    forbidden: &'a [&'a ConnectorSecret],
    grant: bool,
}

fn granted(credential: Option<&ConnectorSecret>) -> Auth<'_> {
    Auth {
        credential,
        forbidden: &[],
        grant: true,
    }
}

fn request_of<'a>(
    connection: &'a SlackConnection,
    scope: &'a ConversationScope,
    budget: &'a ConversationBudget,
    credential: &'a ConnectorSecret,
    permitted: &'a PermittedChannelScopes,
) -> ConversationFetchRequest<'a> {
    ConversationFetchRequest {
        connection,
        scope,
        budget,
        credential: Some(credential),
        permitted,
        forbidden: &[],
    }
}

impl Lab {
    fn fetcher(&self) -> SlackFetcher {
        SlackFetcher::with_fixture_resolver(self.config.clone(), loopback).unwrap()
    }

    /// One read through `fake-slack` with the fixture's token and the
    /// scope's channel granted.
    async fn run(
        &self,
        fetcher: &SlackFetcher,
        scope: &ConversationScope,
        budget: &ConversationBudget,
    ) -> ConversationFetchOutcome {
        let token = secret(TOKEN);
        self.run_as(fetcher, "fake-slack", scope, budget, granted(Some(&token)))
            .await
    }

    async fn run_as(
        &self,
        fetcher: &SlackFetcher,
        connection: &str,
        scope: &ConversationScope,
        budget: &ConversationBudget,
        auth: Auth<'_>,
    ) -> ConversationFetchOutcome {
        let mut permitted = PermittedChannelScopes::none();
        if auth.grant {
            if let Ok(channel) = ChannelScope::new(scope.channel()) {
                permitted.insert(connection, Uuid::from_u128(1), channel);
            }
        }
        fetcher
            .fetch(ConversationFetchRequest {
                connection: self.config.slack(connection).unwrap(),
                scope,
                budget,
                credential: auth.credential,
                permitted: &permitted,
                forbidden: auth.forbidden,
            })
            .await
    }

    fn hits(&self, channel: &str, method: &str) -> u64 {
        self.host.channel_hits(channel, method)
    }
}

// ── Threads ────────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_thread_is_its_first_message_and_every_reply_with_names_instead_of_ids() {
    let lab = lab().await;
    let conversation = fetched(
        lab.run(&lab.fetcher(), &thread(PRIVATE, ROOT), &budget())
            .await,
    );
    assert_eq!(conversation.channel_name, "secret-plans");
    assert_eq!(conversation.boundary, SourceBoundary::PrivateChannel);
    assert_eq!(conversation.system_messages_omitted, 0);
    assert_eq!(
        speakers(&conversation),
        [
            "member Mina",
            "member Joon Park",
            "member seo",
            "member Mina"
        ]
    );
    assert_eq!(
        texts(&conversation),
        [
            "Shall we go with option A? @Joon Park please check & confirm",
            "I agree :+1:",
            "LGTM :+1:",
            "동의합니다",
        ]
    );
    let times: Vec<i64> = conversation
        .messages
        .iter()
        .map(|message| message.posted_at_micros)
        .collect();
    assert_eq!(
        times,
        [
            T0 + 100,
            T0 + 120_000_200,
            T0 + 180_000_300,
            T0 + 240_000_400
        ]
    );
    let flags: Vec<(bool, u32, u32)> = conversation
        .messages
        .iter()
        .map(|message| (message.edited, message.files, message.reply_count))
        .collect();
    assert_eq!(
        flags,
        [(false, 1, 0), (true, 0, 0), (false, 0, 0), (false, 0, 0)]
    );
    assert!(conversation.messages.iter().all(|message| !message.deleted));
    assert_eq!(
        conversation.messages[0].permalink,
        "https://fake-workspace.slack.test/archives/C0PRIVATE01/p1762765920000100"
    );
    assert_eq!(
        conversation.messages[1].permalink,
        "https://fake-workspace.slack.test/archives/C0PRIVATE01/p1762766040000200\
         ?thread_ts=1762765920.000100&cid=C0PRIVATE01"
    );

    // One info, one replies page, one lookup per distinct person (the
    // mentioned person is also an author).
    assert_eq!(lab.hits(PRIVATE, "conversations.info"), 1);
    assert_eq!(lab.hits(PRIVATE, "conversations.replies"), 1);
    assert_eq!(lab.hits(PRIVATE, "conversations.history"), 0);
    assert_eq!(lab.host.method_hits("users.info"), 3);
    for user in ["U0MINA0001", "U0JOON0001", "U0SEO00001"] {
        assert_eq!(lab.host.user_hits(user), 1, "{user}");
    }
    assert_eq!(lab.host.total_hits(), 5);
}

#[tokio::test]
async fn nothing_the_provider_identifies_people_by_reaches_the_returned_value() {
    let lab = lab().await;
    let conversation = fetched(
        lab.run(&lab.fetcher(), &thread(PRIVATE, ROOT), &budget())
            .await,
    );
    let shown = format!("{conversation:?}");
    // Positive control: the workspace really sent each of these.
    for sent in ["U0MINA0001", "mina.kim@fake-workspace.example", "eyes"] {
        assert!(FIXTURE.contains(sent), "{sent}");
    }
    for provider_value in [
        "U0MINA0001",
        "U0JOON0001",
        "U0SEO00001",
        "mina.kim",
        "joon.park",
        "eyes",
        "secret-plan-0",
        "T0FAKETEAM",
        "U0REACT",
        "B0FAKEBOT",
    ] {
        assert!(
            !shown.contains(provider_value),
            "{provider_value} in {shown}"
        );
    }
}

#[tokio::test]
async fn a_link_to_a_reply_is_not_a_thread() {
    let lab = lab().await;
    // Not a failure to record as unconfirmed: a link to correct.
    assert_eq!(
        lab.run(
            &lab.fetcher(),
            &thread(PRIVATE, "1762766040.000200"),
            &budget()
        )
        .await,
        ConversationFetchOutcome::NotFirstMessage
    );
    assert_eq!(lab.hits(PRIVATE, "conversations.replies"), 1);
    assert_eq!(lab.host.method_hits("users.info"), 0);
}

#[tokio::test]
async fn a_thread_that_is_gone_is_not_found_and_a_deleted_first_message_with_replies_is_a_tombstone(
) {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    // The fixture's first message is a tombstone with two replies.
    let conversation = fetched(
        lab.run(&fetcher, &thread("C0TOMBSTONE1", ROOT), &budget())
            .await,
    );
    assert_eq!(
        speakers(&conversation),
        ["unknown", "member Joon Park", "member seo"]
    );
    assert!(conversation.messages[0].deleted);
    assert_eq!(conversation.messages[0].text, "");
    assert!(!conversation.messages[1].deleted);

    // Slack's own rule: a first message with replies stays as a tombstone, one
    // without is gone.
    assert!(lab.host.put_channel("C0LIFECYCLE1", &named()));
    assert!(lab
        .host
        .put_message("C0LIFECYCLE1", ROOT, &say("U0MINA0001", "first")));
    assert!(lab.host.put_message(
        "C0LIFECYCLE1",
        "1762766040.000200",
        &MessageSpec {
            thread_ts: Some(ROOT.to_owned()),
            ..say("U0JOON0001", "reply")
        }
    ));
    let scope = thread("C0LIFECYCLE1", ROOT);
    assert_eq!(
        fetched(lab.run(&fetcher, &scope, &budget()).await)
            .messages
            .len(),
        2
    );
    assert!(lab.host.delete_message("C0LIFECYCLE1", ROOT));
    let after = fetched(lab.run(&fetcher, &scope, &budget()).await);
    assert!(after.messages[0].deleted);
    assert!(lab.host.delete_message("C0LIFECYCLE1", "1762766040.000200"));
    assert!(lab.host.delete_message("C0LIFECYCLE1", ROOT));
    assert_eq!(
        lab.run(&fetcher, &scope, &budget()).await,
        failed(ConnectorIssue::NotFound)
    );
}

#[tokio::test]
async fn housekeeping_messages_are_counted_not_carried_and_me_messages_are_kept() {
    let lab = lab().await;
    let conversation = fetched(
        lab.run(&lab.fetcher(), &thread("C0SYSTEM001", ROOT), &budget())
            .await,
    );
    assert_eq!(conversation.system_messages_omitted, 1);
    assert_eq!(
        texts(&conversation),
        ["A thread with housekeeping", "waves"]
    );
}

// ── Windows ────────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_window_is_its_top_level_messages_with_reply_counts_and_no_reply_requests() {
    let lab = lab().await;
    let scope = window(PUBLIC, T0, T0 + 800_000_000);
    let conversation = fetched(lab.run(&lab.fetcher(), &scope, &budget()).await);
    assert_eq!(conversation.channel_name, "design");
    assert_eq!(conversation.boundary, SourceBoundary::PublicChannel);
    assert_eq!(conversation.system_messages_omitted, 1);
    assert_eq!(
        speakers(&conversation),
        [
            "member Mina",
            "member Joon Park",
            "app Deploy Bot",
            "member Joon Park"
        ]
    );
    assert_eq!(
        conversation
            .messages
            .iter()
            .map(|m| m.reply_count)
            .collect::<Vec<_>>(),
        [3, 0, 0, 0]
    );
    // Oldest first, though the provider answers newest first.
    let times: Vec<i64> = conversation
        .messages
        .iter()
        .map(|m| m.posted_at_micros)
        .collect();
    assert!(times.windows(2).all(|pair| pair[0] < pair[1]));
    // The fixture's reply that was also sent to the channel belongs to its
    // thread: it is neither carried nor linked as a reply.
    assert!(!texts(&conversation).contains(&"Also visible in the channel"));
    assert!(conversation
        .messages
        .iter()
        .all(|m| !m.permalink.contains("thread_ts")));
    assert_eq!(lab.hits(PUBLIC, "conversations.history"), 1);
    assert_eq!(lab.hits(PUBLIC, "conversations.replies"), 0);
    // Mina, Joon and the two mentioned people; the app and the join are not
    // looked up.
    assert_eq!(lab.host.method_hits("users.info"), 4);
}

#[tokio::test]
async fn a_window_includes_a_message_at_either_bound() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    // From the first message's own instant to the instant of the second
    // top-level message: both are in.
    let both = fetched(
        lab.run(
            &fetcher,
            &window(PUBLIC, T0 + 100, T0 + 480_000_400),
            &budget(),
        )
        .await,
    );
    assert_eq!(texts(&both).len(), 2);
    assert_eq!(texts(&both)[0], "Kickoff notes");
    let neither = fetched(
        lab.run(
            &fetcher,
            &window(PUBLIC, T0 + 101, T0 + 480_000_399),
            &budget(),
        )
        .await,
    );
    assert!(neither.messages.is_empty());
    let history = lab
        .host
        .requests()
        .into_iter()
        .filter(|request| request.method == "conversations.history")
        .count();
    assert_eq!(history, 2);
}

#[tokio::test]
async fn slack_notation_becomes_plain_text_and_the_rest_is_left_as_written() {
    let lab = lab().await;
    let conversation = fetched(
        lab.run(
            &lab.fetcher(),
            &window(PUBLIC, T0, T0 + 800_000_000),
            &budget(),
        )
        .await,
    );
    assert_eq!(
        conversation.messages[1].text,
        "Second item, see the spec (https://docs.fake-workspace.example/spec?a=1&b=2) and #secret-plans"
    );
    assert_eq!(conversation.messages[2].text, "Deployed build 42");
    // A person the provider will not name, whether unknown or refused, is
    // `Unknown member` and the import goes on.
    assert_eq!(
        conversation.messages[3].text,
        "@here @channel @everyone @designers Nov 10 @Unknown member @Unknown member 5 > 3"
    );
}

#[tokio::test]
async fn text_that_only_looks_like_notation_is_kept_and_notation_that_cannot_be_read_is_refused() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    assert!(lab.host.put_channel("C0NOTATION01", &named()));
    assert!(lab.host.put_message(
        "C0NOTATION01",
        ROOT,
        &say("U0MINA0001", "I agree :+1: 👍 &lt;3 a\nb"),
    ));
    let scope = thread("C0NOTATION01", ROOT);
    let kept = fetched(lab.run(&fetcher, &scope, &budget()).await);
    assert_eq!(kept.messages[0].text, "I agree :+1: 👍 <3 a\nb");

    // An entity-escaped mention would read as an id once restored: the
    // answer is refused and no id reaches the returned value.
    for broken in [
        "<!bogus>",
        "<@lower>",
        "oops <@U0MINA0001",
        "&lt;@U0JOON0001&gt;",
        "&lt;#C0PRIVATE01&gt;",
        "&lt;!channel&gt;",
    ] {
        assert!(lab
            .host
            .put_message("C0NOTATION01", ROOT, &say("U0MINA0001", broken)));
        let outcome = lab.run(&fetcher, &scope, &budget()).await;
        assert_eq!(outcome, failed(ConnectorIssue::InvalidResponse), "{broken}");
        assert!(!format!("{outcome:?}").contains("U0JOON0001"), "{broken}");
    }
}

#[tokio::test]
async fn a_person_without_a_profile_or_a_lookup_is_an_unknown_member_and_a_flaky_lookup_fails_the_import(
) {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    assert!(lab.host.put_channel("C0UNKNOWN001", &named()));
    for (index, user) in ["U0NOBODY001", "U0GONE0001", "U0DENIED01"]
        .iter()
        .enumerate()
    {
        let ts = format!("{}.000100", 1_762_765_920 + 10 * (index as i64 + 1));
        assert!(lab
            .host
            .put_message("C0UNKNOWN001", &ts, &say(user, "hello")));
    }
    let conversation = fetched(
        lab.run(
            &fetcher,
            &window("C0UNKNOWN001", T0, T0 + 600_000_000),
            &budget(),
        )
        .await,
    );
    assert_eq!(speakers(&conversation), ["unknown", "unknown", "unknown"]);

    // A lookup that fails for a moment must not read as a rename.
    assert!(lab.host.set_user_fault("U0MINA0001", Some(status(503))));
    assert_eq!(
        lab.run(&fetcher, &thread(PRIVATE, ROOT), &budget()).await,
        failed(ConnectorIssue::ProviderError)
    );
    assert!(lab
        .host
        .set_user_fault("U0MINA0001", Some(fault("ratelimited"))));
    assert_eq!(
        lab.run(&fetcher, &thread(PRIVATE, ROOT), &budget()).await,
        failed(ConnectorIssue::RateLimited)
    );
    assert!(lab
        .host
        .set_user_fault("U0MINA0001", Some(fault("missing_scope"))));
    let unnamed = fetched(lab.run(&fetcher, &thread(PRIVATE, ROOT), &budget()).await);
    assert_eq!(speakers(&unnamed)[0], "unknown");
}

#[tokio::test]
async fn a_name_is_display_then_real_then_account_and_follows_the_workspace() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let scope = thread(PRIVATE, ROOT);
    assert!(lab.host.put_user(
        "U0MINA0001",
        &UserSpec {
            name: "mina".to_owned(),
            display_name: "Minnie".to_owned(),
            real_name: "Mina Kim".to_owned(),
            ..UserSpec::default()
        }
    ));
    assert_eq!(
        speakers(&fetched(lab.run(&fetcher, &scope, &budget()).await))[0],
        "member Minnie"
    );
    assert!(lab.host.put_channel(
        PRIVATE,
        &ChannelSpec {
            name: Some("renamed".to_owned()),
            kind: ChannelKind::Private,
            ..ChannelSpec::default()
        }
    ));
    assert_eq!(
        fetched(lab.run(&fetcher, &scope, &budget()).await).channel_name,
        "renamed"
    );
}

// ── Paging ─────────────────────────────────────────────────────────────────

#[tokio::test]
async fn cursors_are_followed_in_the_body_until_the_provider_has_no_more() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let conversation = fetched(
        lab.run(&fetcher, &thread("C0PAGED0001", ROOT), &budget())
            .await,
    );
    assert_eq!(
        texts(&conversation),
        [
            "Paged root",
            "Paged reply 1",
            "Paged reply 2",
            "Paged reply 3",
            "Paged reply 4"
        ]
    );
    assert_eq!(lab.hits("C0PAGED0001", "conversations.replies"), 3);
    let cursors: Vec<bool> = lab
        .host
        .requests()
        .into_iter()
        .filter(|request| request.method == "conversations.replies")
        .map(|request| request.cursor_in_form)
        .collect();
    assert_eq!(cursors, [false, true, true]);

    let paged = fetched(
        lab.run(
            &fetcher,
            &window("C0PAGED0001", T0, T0 + 900_000_000),
            &budget(),
        )
        .await,
    );
    assert_eq!(
        texts(&paged),
        [
            "Paged root",
            "Paged top-level 1",
            "Paged top-level 2",
            "Paged top-level 3"
        ]
    );
    assert_eq!(lab.hits("C0PAGED0001", "conversations.history"), 2);
}

#[tokio::test]
async fn more_requests_than_the_budget_allows_is_too_large() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let scope = thread("C0PAGED0001", ROOT);
    // info + three pages = 4; the lookups would be the fifth.
    let tight = ConversationBudget {
        max_requests: 4,
        ..budget()
    };
    assert_eq!(
        lab.run(&fetcher, &scope, &tight).await,
        failed(ConnectorIssue::TooLarge)
    );
    assert_eq!(lab.host.method_hits("users.info"), 0);
    let enough = ConversationBudget {
        max_requests: 7,
        ..budget()
    };
    assert!(matches!(
        lab.run(&fetcher, &scope, &enough).await,
        ConversationFetchOutcome::Fetched(_)
    ));
}

// ── Direct conversations, membership, grants ───────────────────────────────

#[tokio::test]
async fn a_direct_or_group_direct_conversation_stops_after_the_info_request() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    assert!(lab.host.put_channel(
        "C0FAKEIM001",
        &ChannelSpec {
            kind: ChannelKind::Im,
            ..ChannelSpec::default()
        }
    ));
    for channel in ["G0GROUPDM01", "C0FAKEIM001"] {
        assert_eq!(
            lab.run(&fetcher, &window(channel, T0, T0 + 600_000_000), &budget())
                .await,
            failed(ConnectorIssue::DirectConversation),
            "{channel}"
        );
        assert_eq!(lab.hits(channel, "conversations.info"), 1);
        assert_eq!(lab.hits(channel, "conversations.history"), 0);
        assert_eq!(lab.hits(channel, "conversations.replies"), 0);
    }
    assert_eq!(lab.host.total_hits(), 2);
    // A `D…` id is not even a request.
    assert_eq!(
        lab.run(&fetcher, &thread("D0DIRECT001", ROOT), &budget())
            .await,
        ConversationFetchOutcome::Refused
    );
    assert_eq!(lab.host.total_hits(), 2);
}

#[tokio::test]
async fn a_channel_the_bot_was_not_invited_to_is_denied_after_one_request() {
    let lab = lab().await;
    assert_eq!(
        lab.run(
            &lab.fetcher(),
            &window("C0OUTSIDE01", T0, T0 + 600_000_000),
            &budget()
        )
        .await,
        failed(ConnectorIssue::AccessDenied)
    );
    assert_eq!(lab.host.total_hits(), 1);
    assert_eq!(lab.hits("C0OUTSIDE01", "conversations.info"), 1);

    // Inviting the bot is the operator's decision and takes effect at once.
    assert!(lab.host.patch_channel(
        "C0OUTSIDE01",
        &ChannelPatch {
            bot_member: Some(true),
            ..ChannelPatch::default()
        }
    ));
    let conversation = fetched(
        lab.run(
            &lab.fetcher(),
            &window("C0OUTSIDE01", T0, T0 + 600_000_000),
            &budget(),
        )
        .await,
    );
    assert_eq!(conversation.boundary, SourceBoundary::PublicChannel);
}

#[tokio::test]
async fn the_boundary_is_what_the_channel_is_when_it_is_read() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let scope = thread(PUBLIC, ROOT);
    assert_eq!(
        fetched(lab.run(&fetcher, &scope, &budget()).await).boundary,
        SourceBoundary::PublicChannel
    );
    assert!(lab.host.patch_channel(
        PUBLIC,
        &ChannelPatch {
            kind: Some(ChannelKind::Private),
            ..ChannelPatch::default()
        }
    ));
    assert_eq!(
        fetched(lab.run(&fetcher, &scope, &budget()).await).boundary,
        SourceBoundary::PrivateChannel
    );
}

#[tokio::test]
async fn a_missing_channel_is_not_found() {
    let lab = lab().await;
    assert_eq!(
        lab.run(&lab.fetcher(), &thread("C0MISSING01", ROOT), &budget())
            .await,
        failed(ConnectorIssue::NotFound)
    );
    assert_eq!(lab.host.total_hits(), 1);
    assert!(lab.host.delete_channel(PRIVATE));
    assert_eq!(
        lab.run(&lab.fetcher(), &thread(PRIVATE, ROOT), &budget())
            .await,
        failed(ConnectorIssue::NotFound)
    );
}

#[tokio::test]
async fn a_read_outside_the_configuration_or_the_grants_is_refused_before_any_request() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let token = secret(TOKEN);
    let scope = thread(PRIVATE, ROOT);

    // No grant for the channel.
    assert_eq!(
        lab.run_as(
            &fetcher,
            "fake-slack",
            &scope,
            &budget(),
            Auth {
                grant: false,
                ..granted(Some(&token))
            },
        )
        .await,
        ConversationFetchOutcome::Refused
    );
    // A grant of another channel.
    let mut other = PermittedChannelScopes::none();
    other.insert(
        "fake-slack",
        Uuid::from_u128(1),
        ChannelScope::new(PUBLIC).unwrap(),
    );
    let connection = lab.config.slack("fake-slack").unwrap();
    let limits = budget();
    assert_eq!(
        fetcher
            .fetch(request_of(connection, &scope, &limits, &token, &other))
            .await,
        ConversationFetchOutcome::Refused
    );
    // A look-alike connection value.
    let mut forged = connection.clone();
    forged.label = "Forged".to_owned();
    let mut allowed = PermittedChannelScopes::none();
    allowed.insert(
        "fake-slack",
        Uuid::from_u128(1),
        ChannelScope::new(PRIVATE).unwrap(),
    );
    assert_eq!(
        fetcher
            .fetch(request_of(&forged, &scope, &limits, &token, &allowed))
            .await,
        ConversationFetchOutcome::Refused
    );
    // A malformed scope.
    assert_eq!(
        lab.run(&fetcher, &thread(PRIVATE, "yesterday"), &budget())
            .await,
        ConversationFetchOutcome::Refused
    );
    assert_eq!(
        lab.run(&fetcher, &window(PRIVATE, T0, T0), &budget()).await,
        ConversationFetchOutcome::Refused
    );
    assert_eq!(lab.host.total_hits(), 0);

    // The control: the same read, granted, is served.
    assert!(matches!(
        fetcher
            .fetch(request_of(connection, &scope, &limits, &token, &allowed))
            .await,
        ConversationFetchOutcome::Fetched(_)
    ));
}

#[tokio::test]
async fn a_name_that_resolves_to_a_blocked_address_is_refused_by_the_guard() {
    let lab = lab().await;
    let fetcher = SlackFetcher::with_fixture_resolver(lab.config.clone(), |_| {
        Some(vec![IpAddr::from([10, 0, 0, 7])])
    })
    .unwrap();
    let token = secret(TOKEN);
    // A public connection never reaches a private address, and a private one
    // reaches only what its policy allows.
    assert_eq!(
        lab.run_as(
            &fetcher,
            "public-slack",
            &thread(PRIVATE, ROOT),
            &budget(),
            granted(Some(&token))
        )
        .await,
        ConversationFetchOutcome::Refused
    );
    assert_eq!(lab.host.total_hits(), 0);
    let unresolvable = SlackFetcher::with_fixture_resolver(lab.config.clone(), |_| None).unwrap();
    assert_eq!(
        lab.run_as(
            &unresolvable,
            "fake-slack",
            &thread(PRIVATE, ROOT),
            &budget(),
            granted(Some(&token))
        )
        .await,
        failed(ConnectorIssue::ProviderError)
    );
}

#[tokio::test]
async fn a_deployment_without_slack_refuses_conversation_reads() {
    let lab = lab().await;
    let web = WebFetcher::with_fixture_resolver(lab.config.clone(), loopback).unwrap();
    let git = GitFetcher::with_fixture_resolver(lab.config.clone(), loopback).unwrap();
    let composite = ConnectorFetcher::new(web, git);
    let mut permitted = PermittedChannelScopes::none();
    permitted.insert(
        "fake-slack",
        Uuid::from_u128(1),
        ChannelScope::new(PRIVATE).unwrap(),
    );
    let outcome = composite
        .fetch_conversation(ConversationFetchRequest {
            connection: lab.config.slack("fake-slack").unwrap(),
            scope: &thread(PRIVATE, ROOT),
            budget: &budget(),
            credential: None,
            permitted: &permitted,
            forbidden: &[],
        })
        .await;
    assert_eq!(outcome, ConversationFetchOutcome::Refused);
    assert_eq!(lab.host.total_hits(), 0);
}

// ── Failures ───────────────────────────────────────────────────────────────

#[tokio::test]
async fn every_error_code_is_its_closed_issue_and_none_is_shown() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let scope = thread(PRIVATE, ROOT);
    let table = [
        ("invalid_auth", ConnectorIssue::AccessDenied),
        ("not_authed", ConnectorIssue::AccessDenied),
        ("account_inactive", ConnectorIssue::AccessDenied),
        ("token_revoked", ConnectorIssue::AccessDenied),
        ("token_expired", ConnectorIssue::AccessDenied),
        ("missing_scope", ConnectorIssue::AccessDenied),
        ("not_in_channel", ConnectorIssue::AccessDenied),
        ("no_permission", ConnectorIssue::AccessDenied),
        ("access_denied", ConnectorIssue::AccessDenied),
        ("ekm_access_denied", ConnectorIssue::AccessDenied),
        ("channel_not_found", ConnectorIssue::NotFound),
        ("thread_not_found", ConnectorIssue::NotFound),
        ("message_not_found", ConnectorIssue::NotFound),
        ("ratelimited", ConnectorIssue::RateLimited),
        ("fatal_error", ConnectorIssue::ProviderError),
        ("internal_error", ConnectorIssue::ProviderError),
        ("service_unavailable", ConnectorIssue::ProviderError),
        ("request_timeout", ConnectorIssue::ProviderError),
        ("something_new", ConnectorIssue::InvalidResponse),
    ];
    for (code, issue) in table {
        assert!(lab.host.set_channel_fault(PRIVATE, Some(fault(code))));
        let outcome = lab.run(&fetcher, &scope, &budget()).await;
        assert_eq!(outcome, failed(issue), "{code}");
        assert!(!format!("{outcome:?}").contains(code));
    }
    // The error of a later call fails that call; the earlier ones were made.
    assert!(lab.host.set_channel_fault(
        PRIVATE,
        Some(only("conversations.replies", fault("thread_not_found")))
    ));
    let before = lab.hits(PRIVATE, "conversations.info");
    assert_eq!(
        lab.run(&fetcher, &scope, &budget()).await,
        failed(ConnectorIssue::NotFound)
    );
    assert_eq!(lab.hits(PRIVATE, "conversations.info"), before + 1);
    assert_eq!(lab.host.method_hits("users.info"), 0);
}

#[tokio::test]
async fn every_http_status_is_its_closed_issue_and_a_redirect_is_never_followed() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let scope = thread(PRIVATE, ROOT);
    let table = [
        (401, ConnectorIssue::AccessDenied),
        (403, ConnectorIssue::AccessDenied),
        (404, ConnectorIssue::NotFound),
        (410, ConnectorIssue::NotFound),
        (429, ConnectorIssue::RateLimited),
        (400, ConnectorIssue::ProviderError),
        (500, ConnectorIssue::ProviderError),
        (502, ConnectorIssue::ProviderError),
        (503, ConnectorIssue::ProviderError),
        (204, ConnectorIssue::InvalidResponse),
    ];
    for (code, issue) in table {
        assert!(lab.host.set_channel_fault(PRIVATE, Some(status(code))));
        assert_eq!(
            lab.run(&fetcher, &scope, &budget()).await,
            failed(issue),
            "{code}"
        );
    }
    let target = format!(
        "http://slack.connector-fake.test:{}/api/users.info",
        lab.port
    );
    for code in [301, 302, 303, 307, 308] {
        assert!(lab.host.set_channel_fault(
            PRIVATE,
            Some(FaultSpec {
                status: Some(code),
                location: Some(target.clone()),
                ..FaultSpec::default()
            })
        ));
        assert_eq!(
            lab.run(&fetcher, &scope, &budget()).await,
            failed(ConnectorIssue::InvalidResponse),
            "{code}"
        );
    }
    assert_eq!(lab.host.method_hits("users.info"), 0);
}

#[tokio::test]
async fn a_rate_limit_is_reported_once_without_waiting_or_retrying() {
    let lab = lab().await;
    assert!(lab.host.set_channel_fault(PRIVATE, Some(status(429))));
    let outcome = tokio::time::timeout(
        Duration::from_secs(5),
        lab.run(&lab.fetcher(), &thread(PRIVATE, ROOT), &budget()),
    )
    .await
    .expect("no Retry-After wait");
    assert_eq!(outcome, failed(ConnectorIssue::RateLimited));
    assert_eq!(lab.host.total_hits(), 1);
}

#[tokio::test]
async fn one_deadline_covers_every_request() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let scope = thread(PRIVATE, ROOT);
    let slow = FaultSpec {
        delay_ms: 400,
        ..FaultSpec::default()
    };
    assert!(lab.host.set_channel_fault(PRIVATE, Some(slow)));
    let short = ConversationBudget {
        timeout_ms: 100,
        ..budget()
    };
    assert_eq!(
        lab.run(&fetcher, &scope, &short).await,
        failed(ConnectorIssue::TimedOut)
    );

    // Two answers of 60 ms are each within 100 ms and together are not.
    let slight = FaultSpec {
        delay_ms: 60,
        ..FaultSpec::default()
    };
    assert!(lab.host.set_channel_fault(PRIVATE, Some(slight)));
    assert_eq!(
        lab.run(&fetcher, &scope, &short).await,
        failed(ConnectorIssue::TimedOut)
    );
    assert!(matches!(
        lab.run(&fetcher, &scope, &budget()).await,
        ConversationFetchOutcome::Fetched(_)
    ));
}

#[tokio::test]
async fn a_malformed_answer_is_an_invalid_response() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let scope = thread(PRIVATE, ROOT);
    for (method, spec) in [
        ("conversations.info", tamper(Tamper::NotJson)),
        ("conversations.replies", tamper(Tamper::NotJson)),
        ("conversations.replies", tamper(Tamper::NoMessages)),
        ("conversations.replies", tamper(Tamper::BadTs)),
    ] {
        assert!(lab
            .host
            .set_channel_fault(PRIVATE, Some(only(method, spec))));
        assert_eq!(
            lab.run(&fetcher, &scope, &budget()).await,
            failed(ConnectorIssue::InvalidResponse),
            "{method}"
        );
    }
    assert!(lab.host.set_channel_fault(PRIVATE, None));
    assert!(lab
        .host
        .set_user_fault("U0MINA0001", Some(tamper(Tamper::NotJson))));
    assert_eq!(
        lab.run(&fetcher, &scope, &budget()).await,
        failed(ConnectorIssue::InvalidResponse)
    );
}

#[tokio::test]
async fn an_unreachable_workspace_is_a_provider_error_without_its_address() {
    let lab = lab().await;
    let free = {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        listener.local_addr().unwrap().port()
    };
    let config = config_for(free);
    let fetcher = SlackFetcher::with_fixture_resolver(config.clone(), loopback).unwrap();
    let mut permitted = PermittedChannelScopes::none();
    permitted.insert(
        "fake-slack",
        Uuid::from_u128(1),
        ChannelScope::new(PRIVATE).unwrap(),
    );
    let outcome = fetcher
        .fetch(ConversationFetchRequest {
            connection: config.slack("fake-slack").unwrap(),
            scope: &thread(PRIVATE, ROOT),
            budget: &budget(),
            credential: Some(&secret(TOKEN)),
            permitted: &permitted,
            forbidden: &[],
        })
        .await;
    assert_eq!(outcome, failed(ConnectorIssue::ProviderError));
    let shown = format!("{outcome:?}");
    assert!(!shown.contains(&free.to_string()) && !shown.contains("connector-fake"));
    assert_eq!(lab.host.total_hits(), 0);
}

// ── Budgets ────────────────────────────────────────────────────────────────

#[tokio::test]
async fn more_messages_or_characters_than_the_budget_is_too_large_and_nothing_is_cut() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let scope = thread(PRIVATE, ROOT);
    let few = ConversationBudget {
        max_messages: 3,
        ..budget()
    };
    assert_eq!(
        lab.run(&fetcher, &scope, &few).await,
        failed(ConnectorIssue::TooLarge)
    );
    let exact = ConversationBudget {
        max_messages: 4,
        ..budget()
    };
    assert_eq!(
        fetched(lab.run(&fetcher, &scope, &exact).await)
            .messages
            .len(),
        4
    );
    let short = ConversationBudget {
        max_chars: 20,
        ..budget()
    };
    assert_eq!(
        lab.run(&fetcher, &scope, &short).await,
        failed(ConnectorIssue::TooLarge)
    );
}

#[tokio::test]
async fn the_fixture_s_oversized_thread_and_window_exceed_the_default_budget() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    assert_eq!(
        lab.run(&fetcher, &thread("C0BIGTHREAD1", ROOT), &budget())
            .await,
        failed(ConnectorIssue::TooLarge)
    );
    assert_eq!(
        lab.run(
            &fetcher,
            &window("C0BIGWINDOW1", T0, T0 + 900_000_000),
            &budget()
        )
        .await,
        failed(ConnectorIssue::TooLarge)
    );
    // A page is never larger than one more than the budget allows.
    let wide = ConversationBudget {
        max_messages: 300,
        ..budget()
    };
    assert_eq!(
        fetched(
            lab.run(&fetcher, &thread("C0BIGTHREAD1", ROOT), &wide)
                .await
        )
        .messages
        .len(),
        211
    );
}

#[tokio::test]
async fn a_response_larger_than_the_budget_is_too_large() {
    let lab = lab().await;
    let small = ConversationBudget {
        max_response_bytes: 100,
        ..budget()
    };
    assert_eq!(
        lab.run(&lab.fetcher(), &thread(PRIVATE, ROOT), &small)
            .await,
        failed(ConnectorIssue::TooLarge)
    );
    assert_eq!(lab.host.total_hits(), 1);
}

// ── The request ────────────────────────────────────────────────────────────

#[tokio::test]
async fn every_request_is_a_form_post_to_one_of_four_methods_with_nothing_in_the_address() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    fetched(
        lab.run(&fetcher, &thread("C0PAGED0001", ROOT), &budget())
            .await,
    );
    fetched(
        lab.run(
            &fetcher,
            &window("C0PAGED0001", T0, T0 + 900_000_000),
            &budget(),
        )
        .await,
    );
    let requests = lab.host.requests();
    assert!(requests.len() > 8);
    for request in &requests {
        assert!(METHODS.contains(&request.method.as_str()), "{request:?}");
        assert_eq!(request.path, format!("/api/{}", request.method));
        assert!(!request.query, "{request:?}");
        assert_eq!(
            request.content_type.as_deref(),
            Some("application/x-www-form-urlencoded"),
            "{request:?}"
        );
        match request.method.as_str() {
            "users.info" => assert_eq!(request.form_keys, ["user"]),
            "conversations.info" => {
                assert!(request.channel_in_form && !request.ts_in_form && !request.cursor_in_form);
                assert_eq!(request.form_keys, ["channel"]);
            }
            "conversations.replies" => {
                assert!(request.channel_in_form && request.ts_in_form);
                assert!(request.form_keys.contains(&"limit".to_owned()));
            }
            "conversations.history" => {
                assert!(request.channel_in_form && !request.ts_in_form);
                for key in ["oldest", "latest", "inclusive", "limit"] {
                    assert!(request.form_keys.contains(&key.to_owned()), "{key}");
                }
            }
            other => panic!("{other}"),
        }
    }
}

#[tokio::test]
async fn the_credential_goes_as_a_bearer_header_on_every_request_and_nothing_else_goes() {
    let lab = lab().await;
    fetched(
        lab.run(&lab.fetcher(), &thread(PRIVATE, ROOT), &budget())
            .await,
    );
    for method in ["conversations.info", "conversations.replies", "users.info"] {
        let headers = lab.host.last_request_headers(method);
        let value = |name: &str| {
            headers
                .iter()
                .find(|(header, _)| header == name)
                .map(|(_, value)| value.as_str())
        };
        assert_eq!(
            value("authorization"),
            Some("Bearer fake-slack-bot-token"),
            "{method}"
        );
        assert_eq!(value("user-agent"), Some("IdeaPot-connector/1"));
        assert_eq!(value("accept-encoding"), Some("identity"));
        assert_eq!(
            value("host"),
            Some(format!("slack.connector-fake.test:{}", lab.port).as_str())
        );
        for forbidden in ["cookie", "referer", "proxy-authorization"] {
            assert_eq!(value(forbidden), None, "{method} {forbidden}");
        }
    }
    assert_eq!(lab.host.auth_stats(), (5, 0, 0));
}

#[tokio::test]
async fn a_missing_or_unknown_token_is_access_denied_and_the_host_decides() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let scope = thread(PRIVATE, ROOT);
    let wrong = secret("some-other-token");
    assert_eq!(
        lab.run_as(&fetcher, "fake-slack", &scope, &budget(), granted(None))
            .await,
        failed(ConnectorIssue::AccessDenied)
    );
    assert_eq!(
        lab.run_as(
            &fetcher,
            "fake-slack",
            &scope,
            &budget(),
            granted(Some(&wrong))
        )
        .await,
        failed(ConnectorIssue::AccessDenied)
    );
    assert_eq!(lab.host.auth_stats(), (0, 1, 1));
    let added = planted();
    lab.host.add_tokens(std::slice::from_ref(&added));
    assert!(matches!(
        lab.run_as(
            &fetcher,
            "fake-slack",
            &scope,
            &budget(),
            granted(Some(&secret(&added)))
        )
        .await,
        ConversationFetchOutcome::Fetched(_)
    ));
}

// ── Rotation and the echo defence ──────────────────────────────────────────

struct SecretsDir(PathBuf);

impl SecretsDir {
    async fn new() -> Self {
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::temp_dir().join(format!("ideapot-slack-it-{}", Uuid::new_v4()));
        tokio::fs::create_dir_all(&path).await.unwrap();
        tokio::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .await
            .unwrap();
        Self(path)
    }

    /// Installs `value` the way an operator rotates: a new file in the same
    /// directory, then an atomic rename over the old one.
    async fn install(&self, value: &str) {
        use std::os::unix::fs::PermissionsExt;
        let staged = self.0.join(format!(".staged-{}", Uuid::new_v4().simple()));
        tokio::fs::write(&staged, format!("{value}\n"))
            .await
            .unwrap();
        tokio::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o600))
            .await
            .unwrap();
        tokio::fs::rename(&staged, self.0.join(SECRET_FILE))
            .await
            .unwrap();
    }

    fn path(&self) -> &Path {
        &self.0
    }

    async fn remove(self) {
        let _ = tokio::fs::remove_dir_all(&self.0).await;
    }
}

#[tokio::test]
async fn a_rotated_secret_file_reaches_the_next_conversation_read_through_the_composite() {
    let lab = lab().await;
    let secrets = SecretsDir::new().await;
    let store = FileCredentialStore::open(&lab.config, secrets.path().to_str())
        .await
        .unwrap();
    let web = WebFetcher::with_fixture_resolver(lab.config.clone(), loopback)
        .unwrap()
        .with_credentials(store);
    let git = GitFetcher::with_fixture_resolver(lab.config.clone(), loopback).unwrap();
    let composite = ConnectorFetcher::new(web, git).with_slack(lab.fetcher());
    let name = SecretFileName::new(SECRET_FILE).unwrap();
    let connection = lab.config.slack("fake-slack").unwrap();
    let mut permitted = PermittedChannelScopes::none();
    permitted.insert(
        "fake-slack",
        Uuid::from_u128(1),
        ChannelScope::new(PRIVATE).unwrap(),
    );
    let scope = thread(PRIVATE, ROOT);
    let attempt = || async {
        // The application's order: read the file once per fetch, then fetch.
        let credential = composite.credentials().read(&name).await.ok();
        composite
            .fetch_conversation(ConversationFetchRequest {
                connection,
                scope: &scope,
                budget: &budget(),
                credential: credential.as_ref(),
                permitted: &permitted,
                forbidden: &[],
            })
            .await
    };

    assert_eq!(attempt().await, failed(ConnectorIssue::AccessDenied));
    secrets.install(TOKEN).await;
    assert!(matches!(
        attempt().await,
        ConversationFetchOutcome::Fetched(_)
    ));
    let rotated = planted();
    secrets.install(&rotated).await;
    assert_eq!(attempt().await, failed(ConnectorIssue::AccessDenied));
    let sent = lab
        .host
        .last_request_headers("conversations.info")
        .into_iter()
        .find(|(name, _)| name == "authorization")
        .map(|(_, value)| value);
    assert_eq!(sent, Some(format!("Bearer {rotated}")));
    lab.host.add_tokens(std::slice::from_ref(&rotated));
    assert!(matches!(
        attempt().await,
        ConversationFetchOutcome::Fetched(_)
    ));
    secrets.remove().await;
}

#[tokio::test]
async fn a_host_that_reflects_the_value_never_hands_it_back() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let scope = thread(PRIVATE, ROOT);
    for (method, spec) in [
        ("conversations.info", tamper(Tamper::EchoAuthorization)),
        ("conversations.info", tamper(Tamper::EchoBody)),
        ("conversations.replies", tamper(Tamper::EchoAuthorization)),
        ("conversations.replies", tamper(Tamper::EchoBody)),
    ] {
        assert!(lab
            .host
            .set_channel_fault(PRIVATE, Some(only(method, spec))));
        let before = lab.host.total_hits();
        let outcome = lab.run(&fetcher, &scope, &budget()).await;
        assert_eq!(outcome, failed(ConnectorIssue::InvalidResponse), "{method}");
        assert!(!format!("{outcome:?}").contains(TOKEN));
        // Nothing further is asked after the reflecting answer.
        let expected = if method == "conversations.info" { 1 } else { 2 };
        assert_eq!(lab.host.total_hits() - before, expected, "{method}");
    }
    assert!(lab.host.set_channel_fault(PRIVATE, None));
    assert!(lab
        .host
        .set_user_fault("U0MINA0001", Some(tamper(Tamper::EchoAuthorization))));
    assert_eq!(
        lab.run(&fetcher, &scope, &budget()).await,
        failed(ConnectorIssue::InvalidResponse)
    );
    // The control: without the reflection the conversation is read.
    assert!(lab.host.set_user_fault("U0MINA0001", None));
    assert!(matches!(
        lab.run(&fetcher, &scope, &budget()).await,
        ConversationFetchOutcome::Fetched(_)
    ));
}

#[tokio::test]
async fn an_earlier_value_reflected_in_a_header_of_any_request_is_never_handed_back() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let scope = thread(PRIVATE, ROOT);
    let old = secret(&planted());
    let new = secret(TOKEN);
    let forbidden = [&old, &new];
    let old_value = old.expose().to_owned();
    let limits = budget();
    let run = || {
        lab.run_as(
            &fetcher,
            "fake-slack",
            &scope,
            &limits,
            Auth {
                forbidden: &forbidden,
                ..granted(Some(&new))
            },
        )
    };
    for method in ["conversations.info", "conversations.replies"] {
        assert!(lab
            .host
            .set_channel_fault(PRIVATE, Some(only(method, reflecting(&old_value)))));
        assert_eq!(
            run().await,
            failed(ConnectorIssue::InvalidResponse),
            "{method}"
        );
    }
    assert!(lab.host.set_channel_fault(PRIVATE, None));
    assert!(lab
        .host
        .set_user_fault("U0MINA0001", Some(reflecting(&old_value))));
    assert_eq!(run().await, failed(ConnectorIssue::InvalidResponse));
    // The control: an unrelated reflected value is read past.
    assert!(lab
        .host
        .set_user_fault("U0MINA0001", Some(reflecting("unrelated"))));
    assert!(matches!(run().await, ConversationFetchOutcome::Fetched(_)));
}

#[tokio::test]
async fn a_message_that_contains_the_value_is_not_kept() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let token = planted();
    lab.host.add_tokens(std::slice::from_ref(&token));
    assert!(lab.host.put_channel("C0LEAKING001", &named()));
    assert!(lab.host.put_message(
        "C0LEAKING001",
        ROOT,
        &say("U0MINA0001", &format!("the token is {token}")),
    ));
    let credential = secret(&token);
    let outcome = lab
        .run_as(
            &fetcher,
            "fake-slack",
            &thread("C0LEAKING001", ROOT),
            &budget(),
            granted(Some(&credential)),
        )
        .await;
    assert_eq!(outcome, failed(ConnectorIssue::InvalidResponse));
    assert!(!format!("{outcome:?}").contains(&token));
}

// ── What a record must belong to ───────────────────────────────────────────

#[tokio::test]
async fn a_reply_sent_to_the_channel_is_not_part_of_a_window_and_its_author_is_never_looked_up() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    assert!(lab.host.put_channel("C0BROADCAST1", &named()));
    assert!(lab
        .host
        .put_message("C0BROADCAST1", ROOT, &say("U0MINA0001", "top level")));
    let broadcast = MessageSpec {
        subtype: Some("thread_broadcast".to_owned()),
        thread_ts: Some(ROOT.to_owned()),
        ..say("U0ONLYREPLY1", "also to the channel")
    };
    assert!(lab
        .host
        .put_message("C0BROADCAST1", "1762765980.000100", &broadcast));
    let scope = window("C0BROADCAST1", T0, T0 + 600_000_000);
    let conversation = fetched(lab.run(&fetcher, &scope, &budget()).await);
    assert_eq!(texts(&conversation), ["top level"]);
    assert_eq!(lab.host.user_hits("U0ONLYREPLY1"), 0);
    assert_eq!(lab.host.method_hits("users.info"), 1);

    // The control: the same author on a top-level message is looked up, so
    // the zero above is the filter and not the fixture.
    assert!(lab.host.put_message(
        "C0BROADCAST1",
        "1762765980.000100",
        &say("U0ONLYREPLY1", "now top level")
    ));
    fetched(lab.run(&fetcher, &scope, &budget()).await);
    assert_eq!(lab.host.user_hits("U0ONLYREPLY1"), 1);
}

#[tokio::test]
async fn a_host_that_answers_outside_the_asked_range_or_thread_is_not_believed() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    // The host ignores the bounds of a window that holds one message.
    assert!(lab.host.set_channel_fault(
        PUBLIC,
        Some(only("conversations.history", tamper(Tamper::IgnoreBounds)))
    ));
    assert_eq!(
        lab.run(&fetcher, &window(PUBLIC, T0, T0 + 100), &budget())
            .await,
        failed(ConnectorIssue::InvalidResponse)
    );
    // The host answers a thread with messages of other threads.
    assert!(lab.host.set_channel_fault(
        PUBLIC,
        Some(only("conversations.replies", tamper(Tamper::IgnoreThread)))
    ));
    assert_eq!(
        lab.run(&fetcher, &thread(PUBLIC, ROOT), &budget()).await,
        failed(ConnectorIssue::InvalidResponse)
    );
    assert_eq!(lab.host.method_hits("users.info"), 0);
    // The control: without the tampering both are read.
    assert!(lab.host.set_channel_fault(PUBLIC, None));
    assert_eq!(
        fetched(
            lab.run(&fetcher, &window(PUBLIC, T0, T0 + 100), &budget())
                .await
        )
        .messages
        .len(),
        1
    );
    assert_eq!(
        fetched(lab.run(&fetcher, &thread(PUBLIC, ROOT), &budget()).await)
            .messages
            .len(),
        4
    );
}

// ── Identification of the channel ──────────────────────────────────────────

#[tokio::test]
async fn a_channel_answer_must_identify_the_channel_and_say_whether_the_bot_belongs_to_it() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    for tampering in [
        Tamper::NoChannelId,
        Tamper::WrongChannelId,
        Tamper::NoIsIm,
        Tamper::NoIsMpim,
        Tamper::NoIsMember,
    ] {
        assert!(lab
            .host
            .set_channel_fault(PRIVATE, Some(only("conversations.info", tamper(tampering)))));
        let before = lab.host.total_hits();
        // A field left out is an unreadable answer: never the denial that
        // records a loss of access.
        assert_eq!(
            lab.run(&fetcher, &thread(PRIVATE, ROOT), &budget()).await,
            failed(ConnectorIssue::InvalidResponse),
            "{tampering:?}"
        );
        assert_eq!(lab.host.total_hits() - before, 1, "{tampering:?}");
    }
    assert!(lab.host.set_channel_fault(PRIVATE, None));
    assert!(matches!(
        lab.run(&fetcher, &thread(PRIVATE, ROOT), &budget()).await,
        ConversationFetchOutcome::Fetched(_)
    ));
}

// ── Budgets met while reading ──────────────────────────────────────────────

#[tokio::test]
async fn system_messages_count_against_the_message_budget() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    assert!(lab.host.put_channel("C0JOINS00001", &named()));
    assert!(lab
        .host
        .put_message("C0JOINS00001", ROOT, &say("U0MINA0001", "the only message")));
    for n in 1..=6 {
        let joined = MessageSpec {
            subtype: Some("channel_join".to_owned()),
            ..say("U0JOON0001", "has joined")
        };
        assert!(lab.host.put_message(
            "C0JOINS00001",
            &format!("{}.000100", 1_762_765_920 + n * 10),
            &joined
        ));
    }
    let scope = window("C0JOINS00001", T0, T0 + 600_000_000);
    let few = ConversationBudget {
        max_messages: 3,
        ..budget()
    };
    assert_eq!(
        lab.run(&fetcher, &scope, &few).await,
        failed(ConnectorIssue::TooLarge)
    );
    assert_eq!(lab.host.method_hits("users.info"), 0);
    // The displayed counts stay what they were: one message, six notices.
    let enough = ConversationBudget {
        max_messages: 7,
        ..budget()
    };
    let conversation = fetched(lab.run(&fetcher, &scope, &enough).await);
    assert_eq!(conversation.messages.len(), 1);
    assert_eq!(conversation.system_messages_omitted, 6);
}

#[tokio::test]
async fn many_distinct_mentions_are_too_large_before_the_first_lookup() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    assert!(lab.host.put_channel("C0MENTIONS01", &named()));
    let mentions: Vec<String> = (0..30).map(|n| format!("<@U0MEN{n:05}>")).collect();
    assert!(lab.host.put_message(
        "C0MENTIONS01",
        ROOT,
        &say("U0MINA0001", &mentions.join(" ")),
    ));
    let scope = thread("C0MENTIONS01", ROOT);
    // info and one page leave eight requests for thirty-one people.
    let tight = ConversationBudget {
        max_requests: 10,
        ..budget()
    };
    assert_eq!(
        lab.run(&fetcher, &scope, &tight).await,
        failed(ConnectorIssue::TooLarge)
    );
    assert_eq!(lab.host.method_hits("users.info"), 0);
    // The control: with the requests for everyone the read goes through.
    let wide = ConversationBudget {
        max_requests: 40,
        ..budget()
    };
    fetched(lab.run(&fetcher, &scope, &wide).await);
    assert_eq!(lab.host.method_hits("users.info"), 31);
}

#[tokio::test]
async fn repeated_mentions_of_a_long_name_cannot_multiply_past_the_character_budget() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    assert!(lab.host.put_user(
        "U0LONGNAME1",
        &UserSpec {
            name: "x".repeat(500),
            ..UserSpec::default()
        }
    ));
    assert!(lab.host.put_channel("C0LONGNAMES1", &named()));
    assert!(lab.host.put_message(
        "C0LONGNAMES1",
        ROOT,
        &say("U0MINA0001", &"<@U0LONGNAME1>".repeat(40)),
    ));
    let scope = thread("C0LONGNAMES1", ROOT);
    // The text as sent is about five hundred characters; expanded it would be
    // twenty thousand.
    let tight = ConversationBudget {
        max_chars: 2_000,
        ..budget()
    };
    assert_eq!(
        lab.run(&fetcher, &scope, &tight).await,
        failed(ConnectorIssue::TooLarge)
    );
    let wide = ConversationBudget {
        max_chars: 30_000,
        ..budget()
    };
    assert_eq!(
        fetched(lab.run(&fetcher, &scope, &wide).await).messages[0]
            .text
            .chars()
            .count(),
        40 * 501
    );
}

// ── Names ──────────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_name_that_is_an_identifier_or_an_address_is_never_shown_or_stored() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    // The profile repeats the id, an address and another id; only the
    // account name is a name.
    assert!(lab.host.put_user(
        "U0NAMEID001",
        &UserSpec {
            name: "idhandle".to_owned(),
            display_name: "U0NAMEID001".to_owned(),
            real_name: "id@corp.example".to_owned(),
            ..UserSpec::default()
        }
    ));
    // Nothing usable is left.
    assert!(lab.host.put_user(
        "U0NAMEALL01",
        &UserSpec {
            name: "U0NAMEALL01".to_owned(),
            display_name: "W0SOMEONE01".to_owned(),
            real_name: "all@corp.example".to_owned(),
            ..UserSpec::default()
        }
    ));
    assert!(lab.host.put_channel("C0NAMES00001", &named()));
    assert!(lab.host.put_message(
        "C0NAMES00001",
        ROOT,
        &say("U0NAMEID001", "hello <@U0NAMEALL01>"),
    ));
    let reply = |user: Option<&str>, bot: Option<&str>, username: Option<&str>| MessageSpec {
        user: user.map(str::to_owned),
        bot_name: bot.map(str::to_owned),
        username: username.map(str::to_owned),
        subtype: bot.map(|_| "bot_message".to_owned()),
        thread_ts: Some(ROOT.to_owned()),
        text: "reply".to_owned(),
        ..MessageSpec::default()
    };
    for (ts, spec) in [
        ("1762765980.000100", reply(Some("U0NAMEALL01"), None, None)),
        (
            "1762766040.000100",
            reply(None, Some("bot@corp.example"), Some("Deploys")),
        ),
        (
            "1762766100.000100",
            reply(None, Some("B0FAKEBOT99"), Some("ops@corp.example")),
        ),
    ] {
        assert!(lab.host.put_message("C0NAMES00001", ts, &spec));
    }
    let scope = thread("C0NAMES00001", ROOT);
    let conversation = fetched(lab.run(&fetcher, &scope, &budget()).await);
    assert_eq!(
        speakers(&conversation),
        ["member idhandle", "unknown", "app Deploys", "unknown"]
    );
    assert_eq!(conversation.messages[0].text, "hello @Unknown member");

    // What would be stored: the rendered transcript carries none of them.
    let rendered =
        render_conversation("Slack", &scope, &conversation, &budget()).expect("rendered");
    for provider_value in [
        "U0NAMEID001",
        "U0NAMEALL01",
        "W0SOMEONE01",
        "B0FAKEBOT99",
        "corp.example",
    ] {
        assert!(
            !rendered.body.contains(provider_value),
            "{provider_value} in {}",
            rendered.body
        );
    }
    assert!(rendered.body.contains("> idhandle · "));
    assert!(rendered.body.contains("> Deploys (app) · "));
    assert!(rendered.body.contains("> Unknown member · "));
}

// ── Echo defence ───────────────────────────────────────────────────────────

#[tokio::test]
async fn a_reflected_value_is_an_invalid_response_whatever_the_status() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let scope = thread(PRIVATE, ROOT);
    let reflecting_403 = FaultSpec {
        status: Some(403),
        reflect: Some(TOKEN.to_owned()),
        ..FaultSpec::default()
    };
    // The status alone is a denial; with the value reflected it is not
    // believed, whichever method answered.
    assert!(lab.host.set_channel_fault(PRIVATE, Some(status(403))));
    assert_eq!(
        lab.run(&fetcher, &scope, &budget()).await,
        failed(ConnectorIssue::AccessDenied)
    );
    assert!(lab
        .host
        .set_channel_fault(PRIVATE, Some(reflecting_403.clone())));
    assert_eq!(
        lab.run(&fetcher, &scope, &budget()).await,
        failed(ConnectorIssue::InvalidResponse)
    );
    assert!(lab.host.set_channel_fault(PRIVATE, None));
    assert!(lab.host.set_user_fault("U0MINA0001", Some(status(403))));
    let unnamed = fetched(lab.run(&fetcher, &scope, &budget()).await);
    assert_eq!(speakers(&unnamed)[0], "unknown");
    assert!(lab.host.set_user_fault("U0MINA0001", Some(reflecting_403)));
    assert_eq!(
        lab.run(&fetcher, &scope, &budget()).await,
        failed(ConnectorIssue::InvalidResponse)
    );
}

#[tokio::test]
async fn an_app_name_that_carries_the_value_after_decoding_is_not_kept() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    // A quote is escaped on the wire, so the raw body never holds the value.
    let token = format!("ab\"cd-{}", Uuid::new_v4().simple());
    lab.host.add_tokens(std::slice::from_ref(&token));
    assert!(lab.host.put_channel("C0APPECHO001", &named()));
    let app = MessageSpec {
        subtype: Some("bot_message".to_owned()),
        bot_name: Some(format!("Bot {token}")),
        text: "deployed".to_owned(),
        ..MessageSpec::default()
    };
    assert!(lab.host.put_message("C0APPECHO001", ROOT, &app));
    let credential = secret(&token);
    let outcome = lab
        .run_as(
            &fetcher,
            "fake-slack",
            &thread("C0APPECHO001", ROOT),
            &budget(),
            granted(Some(&credential)),
        )
        .await;
    assert_eq!(outcome, failed(ConnectorIssue::InvalidResponse));
    assert!(!format!("{outcome:?}").contains(&token));
    // The control: the same app under a credential it does not carry.
    assert!(matches!(
        lab.run(&fetcher, &thread("C0APPECHO001", ROOT), &budget())
            .await,
        ConversationFetchOutcome::Fetched(_)
    ));
}
