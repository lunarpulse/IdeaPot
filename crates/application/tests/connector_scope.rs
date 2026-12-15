// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Connector scope grant, revoke and list against the in-memory ledger: the
//! permission matrix, authorization before idempotent replay, receipts,
//! duplicate and cap handling, the fixed input sentences, corrupt stored
//! scopes and the two digests against hand-written byte oracles.

use std::sync::Arc;

use ideapot_application::{
    canonicalize, check_connector_scope_request,
    connectors_config::ConnectorsConfig,
    grant_connector_scope, handle_membership, handle_open_topic, read_connector_scopes,
    revoke_connector_scope,
    services::sharing_policy::{designate_sharing_admin, SharingPolicyCommandPorts},
    testkit::{
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        inspection::contains_uuid,
    },
    Actor, ActorKind, CommitBatch, CommitPort, ConnectorKind, ConnectorScopeCommandPorts,
    ConnectorScopeError, ConnectorScopeEvent, ConnectorScopeGranted, ConnectorScopeOutcome,
    ConnectorScopeRequest, ContentDigest, ContentRef, ContentWrite, DomainEvent, EventHeader,
    ExpectedStreamVersion, IdPort, IdempotencyKey, IdempotencyRecord, LedgerReaderPort,
    MembershipAction, MembershipRequest, OpenTopicRequest, PermittedChannelScopes, PortError,
    Principal, RecordedDomainEvent, ScopeTarget, Uuid,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::connector::{ConnectorScopeWire, ConnectorScopesWire};

const OWNER: u128 = 1;
const MEMBER: u128 = 2;
const ADMIN_OUTSIDE: u128 = 3;
const OUTSIDER: u128 = 4;
const NOW_MS: i64 = 1_700_000_000_000;

const ORIGIN: &str = "http://connector-fake:8090";
const PREFIX: &str = "/docs/scoped/";

const CONFIG: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
  { "id": "fake-docs", "kind": "web", "label": "Fake team docs", "boundary": "connection_internal",
    "network": "private", "auth": {"scheme": "none"}, "origins": ["http://connector-fake:8090"] },
  { "id": "fake-public", "kind": "web", "label": "Fake public web", "boundary": "public_web",
    "network": "public", "auth": {"scheme": "none"},
    "origins": ["http://public-web.connector-fake.test:8090"] },
  { "id": "fake-git", "kind": "git", "label": "Fake Git host", "network": "private",
    "api_base": "http://git.connector-fake.test:8092/api/v3",
    "repositories": ["team/handbook", "team/locked"], "auth": {"scheme": "none"} },
  { "id": "fake-slack", "kind": "slack", "label": "Fake Slack", "network": "private",
    "api_origin": "http://slack.connector-fake.test:8093",
    "workspace_url": "https://fake-workspace.slack.test",
    "auth": {"scheme": "bearer", "secret_file": "fake-slack-token"},
    "allow_http_credentials": true } ] }"#;

// The fixed sentences, written out here independently of the service.
const CHOOSE_CONNECTION: &str = "Choose a configured connection.";
const ENTER_ORIGIN: &str = "Enter an origin such as https://docs.example.com.";
const ORIGIN_NOT_ALLOWED: &str = "This origin is not allowed for the connection.";
const PREFIX_ABSOLUTE: &str = "Enter a path prefix that starts with /.";
const PREFIX_CHARACTERS: &str =
    "The path prefix cannot contain %, ?, #, \\, spaces or control characters.";
const PREFIX_SEGMENTS: &str = "The path prefix cannot contain . or .. segments or //.";
const PREFIX_LONG: &str = "The path prefix is too long (512 characters at most).";
const ENTER_REPOSITORY: &str = "Enter a repository such as owner/name.";
const REPOSITORY_NOT_ALLOWED: &str = "This repository is not allowed for the connection.";
const GIT_NEEDS_REPOSITORY: &str = "A Git connection needs --repository, not --origin.";
const WEB_NEEDS_ORIGIN: &str = "A web connection needs --origin, not --repository.";
const GIT_PREFIX_CHARACTERS: &str =
    "The path prefix cannot contain %, ?, #, \\, :, spaces or control characters.";
const ENTER_CHANNEL: &str = "Enter a Slack channel ID such as C0123ABCD.";
const DIRECT_NOT_ALLOWED: &str = "Direct messages cannot be allowed.";
const CHANNEL_NO_PREFIX: &str = "A channel scope takes no path prefix.";
const WEB_NOT_CHANNEL: &str = "A web connection needs --origin, not --channel.";
const GIT_NOT_CHANNEL: &str = "A Git connection needs --repository, not --channel.";
const SLACK_NEEDS_CHANNEL: &str =
    "A Slack connection needs --channel, not --origin or --repository.";
const LIMIT: &str = "This topic already has 64 connector scopes. Revoke one first.";
const NONE_ACTIVE: &str = "No active connector scope matches.";

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn human(n: u128) -> Principal {
    principal(ActorKind::Human, id(n).to_string())
}

fn principal(kind: ActorKind, id: String) -> Principal {
    Principal {
        actor: Actor { kind, id },
    }
}

fn invalid(sentence: &str) -> ConnectorScopeError {
    ConnectorScopeError::Invalid(sentence.into())
}

struct World {
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    clock: FakeClock,
    config: ConnectorsConfig,
    topic: Uuid,
}

impl World {
    /// A topic of the owner and one member; the owner and an outside account
    /// are sharing administrators.
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        let ids = FakeId::new(1_000_000, 1_000);
        let clock = FakeClock::new(NOW_MS);
        let topic = handle_open_topic(
            store.as_ref(),
            &ids,
            &clock,
            &human(OWNER),
            OpenTopicRequest {
                command_id: id(0xC0DE_0000),
                title: "Scopes".into(),
                purpose: "Allow online sources".into(),
            },
        )
        .await
        .expect("open topic")
        .topic_id;
        let world = Self {
            store,
            ids,
            clock,
            config: ConnectorsConfig::parse(CONFIG).unwrap(),
            topic,
        };
        world.membership(MEMBER, MembershipAction::Admit).await;
        world.designate(OWNER, true).await;
        world.designate(ADMIN_OUTSIDE, true).await;
        world
    }

    async fn membership(&self, member: u128, action: MembershipAction) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            &self.ids,
            &self.clock,
            &human(OWNER),
            MembershipRequest {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                member_id: id(member),
                action,
            },
        )
        .await
        .expect("membership");
    }

    async fn designate(&self, account: u128, designated: bool) {
        designate_sharing_admin(
            SharingPolicyCommandPorts {
                commit: self.store.as_ref(),
                ledger: self.store.as_ref(),
                ids: &self.ids,
                clock: &self.clock,
            },
            &human(OWNER),
            id(account),
            designated,
            self.ids.next_uuid(),
        )
        .await
        .expect("designation");
    }

    fn ports(&self) -> ConnectorScopeCommandPorts<'_> {
        ConnectorScopeCommandPorts {
            commit: self.store.as_ref(),
            reads: self.store.as_ref(),
            ledger: self.store.as_ref(),
            content: self.store.as_ref(),
            ids: &self.ids,
            clock: &self.clock,
        }
    }

    fn git_request(&self, command: u128, repository: &str, prefix: &str) -> ConnectorScopeRequest {
        ConnectorScopeRequest {
            topic_id: self.topic,
            command_id: id(0xC000_0000 + command),
            connection: "fake-git".into(),
            target: ScopeTarget::Repository(repository.into()),
            path_prefix: Some(prefix.into()),
        }
    }

    fn slack_request(&self, command: u128, channel: &str) -> ConnectorScopeRequest {
        ConnectorScopeRequest {
            topic_id: self.topic,
            command_id: id(0xC000_0000 + command),
            connection: "fake-slack".into(),
            target: ScopeTarget::Channel(channel.into()),
            path_prefix: None,
        }
    }

    fn request(&self, command: u128, prefix: &str) -> ConnectorScopeRequest {
        ConnectorScopeRequest {
            topic_id: self.topic,
            command_id: id(0xC000_0000 + command),
            connection: "fake-docs".into(),
            target: ScopeTarget::Origin(ORIGIN.into()),
            path_prefix: Some(prefix.into()),
        }
    }

    async fn grant(
        &self,
        who: &Principal,
        request: ConnectorScopeRequest,
    ) -> Result<ConnectorScopeOutcome, ConnectorScopeError> {
        grant_connector_scope(&self.ports(), &self.config, who, request).await
    }

    async fn revoke(
        &self,
        who: &Principal,
        request: ConnectorScopeRequest,
    ) -> Result<ConnectorScopeOutcome, ConnectorScopeError> {
        revoke_connector_scope(&self.ports(), &self.config, who, request).await
    }

    async fn list(
        &self,
        who: &Principal,
        topic: Uuid,
    ) -> Result<ConnectorScopesWire, ConnectorScopeError> {
        read_connector_scopes(
            self.store.as_ref(),
            self.store.as_ref(),
            self.store.as_ref(),
            &self.config,
            who,
            topic,
        )
        .await
    }

    async fn allowed(&self) -> Vec<String> {
        self.list(&human(MEMBER), self.topic)
            .await
            .expect("list")
            .scopes
            .into_iter()
            .map(|scope| scope.allowed)
            .collect()
    }

    fn stream(&self) -> Uuid {
        ideapot_application::connector_scope_stream_id(self.topic)
    }

    async fn scope_events(&self) -> Vec<RecordedDomainEvent> {
        self.store.load_events(self.stream()).await.unwrap()
    }

    fn total(&self) -> usize {
        self.store.event_count()
    }

    /// A scope event written behind the service's back.
    async fn plant(&self, n: u128, body: Option<&str>, stored_sha: ContentDigest) {
        self.plant_as(n, "fake-docs", ConnectorKind::Web, body, stored_sha)
            .await;
    }

    async fn plant_as(
        &self,
        n: u128,
        connection: &str,
        kind: ConnectorKind,
        body: Option<&str>,
        stored_sha: ContentDigest,
    ) {
        let reference = ContentRef {
            content_id: id(0xBAD0_0000 + n),
            version: 1,
        };
        let event = DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeGranted(
            ConnectorScopeGranted {
                topic_id: self.topic,
                grant_id: id(0xBAD1_0000 + n),
                connection: connection.into(),
                kind,
                scope: reference.clone(),
                scope_sha256: stored_sha,
                granted_by: id(OWNER),
            },
        ));
        let version = self.scope_events().await.len() as u64;
        self.store
            .commit(CommitBatch {
                expected_versions: vec![ExpectedStreamVersion {
                    stream_id: self.stream(),
                    version,
                }],
                topic_guard: None,
                events: vec![RecordedDomainEvent {
                    header: EventHeader {
                        schema_version: 1,
                        event_id: self.ids.next_event_id(),
                        causation_id: id(n),
                        correlation_id: id(n),
                        actor: human(OWNER).actor,
                        recorded_at: 1,
                        stream_id: self.stream(),
                        payload: canonicalize(&event),
                    },
                    event,
                }],
                content_writes: body
                    .map(|body| ContentWrite {
                        reference,
                        body: body.into(),
                    })
                    .into_iter()
                    .collect(),
                attachment_writes: Vec::new(),
                reservation_judged_at_micros: None,
                idempotency: IdempotencyRecord {
                    key: IdempotencyKey {
                        principal_id: id(OWNER),
                        command_type: "Plant".into(),
                        scope_marker: "fixture".into(),
                        key: id(n),
                    },
                    request_digest: [0; 32],
                    result_bytes: Vec::new(),
                },
            })
            .await
            .expect("plant");
    }
}

#[tokio::test]
async fn grant_then_revoke_then_grant_again_records_each_fact_once() {
    let world = World::new().await;
    let owner = human(OWNER);
    let baseline = world.total();
    let topic_events = world.store.load_events(world.topic).await.unwrap().len();
    assert_eq!(
        world.list(&owner, world.topic).await.unwrap().scopes,
        vec![]
    );

    assert_eq!(
        world.grant(&owner, world.request(1, PREFIX)).await,
        Ok(ConnectorScopeOutcome::Granted)
    );
    assert_eq!(world.total(), baseline + 1);
    let events = world.scope_events().await;
    let DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeGranted(first)) =
        &events[0].event
    else {
        panic!("a grant is recorded");
    };
    assert_eq!(first.topic_id, world.topic);
    assert_eq!(first.connection, "fake-docs");
    assert_eq!(first.kind, ConnectorKind::Web);
    assert_eq!(first.granted_by, id(OWNER));
    assert_eq!(events[0].header.actor, owner.actor);
    assert_eq!(events[0].header.causation_id, id(0xC000_0001));
    assert_eq!(
        world.store.content(&first.scope).as_deref(),
        Some("web-scope-v1\nhttp://connector-fake:8090\n/docs/scoped/")
    );
    // The topic stream is untouched: scopes never move the topic version.
    assert_eq!(
        world.store.load_events(world.topic).await.unwrap().len(),
        topic_events,
    );
    assert_eq!(
        world.list(&human(MEMBER), world.topic).await,
        Ok(ConnectorScopesWire {
            scopes: vec![ConnectorScopeWire {
                source: "Fake team docs".into(),
                boundary: "Connection-internal document".into(),
                allowed: "http://connector-fake:8090/docs/scoped/".into(),
            }]
        })
    );

    assert_eq!(
        world.revoke(&owner, world.request(2, PREFIX)).await,
        Ok(ConnectorScopeOutcome::Revoked)
    );
    assert_eq!(world.total(), baseline + 2);
    let events = world.scope_events().await;
    let DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeRevoked(revoked)) =
        &events[1].event
    else {
        panic!("a revocation is recorded");
    };
    assert_eq!(revoked.grant_id, first.grant_id);
    assert_eq!(revoked.revoked_by, id(OWNER));
    assert!(world.allowed().await.is_empty());

    assert_eq!(
        world.grant(&owner, world.request(3, PREFIX)).await,
        Ok(ConnectorScopeOutcome::Granted)
    );
    let events = world.scope_events().await;
    let DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeGranted(again)) =
        &events[2].event
    else {
        panic!("the scope is granted again");
    };
    assert_ne!(again.grant_id, first.grant_id);
    assert_eq!(again.scope_sha256, first.scope_sha256);
    assert_eq!(world.allowed().await, [format!("{ORIGIN}{PREFIX}")]);
}

#[tokio::test]
async fn an_omitted_prefix_is_the_whole_origin_and_the_origin_is_normalized() {
    let world = World::new().await;
    let mut request = world.request(1, "");
    request.path_prefix = None;
    request.target = ScopeTarget::Origin("HTTP://Connector-Fake:8090/".into());
    assert_eq!(
        world.grant(&human(OWNER), request).await,
        Ok(ConnectorScopeOutcome::Granted)
    );
    let events = world.scope_events().await;
    let DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeGranted(granted)) =
        &events[0].event
    else {
        panic!("a grant is recorded");
    };
    assert_eq!(
        world.store.content(&granted.scope).as_deref(),
        Some("web-scope-v1\nhttp://connector-fake:8090\n/")
    );
    assert_eq!(world.allowed().await, ["http://connector-fake:8090/"]);
}

#[tokio::test]
async fn only_an_administrator_member_who_is_a_person_may_change_scopes() {
    let world = World::new().await;
    let baseline = world.total();
    let ai = |n: u128| principal(ActorKind::Agent, id(n).to_string());
    let system = principal(ActorKind::System, id(OWNER).to_string());
    let garbled = principal(ActorKind::Human, "not-a-uuid".into());
    let unknown_topic = {
        let mut request = world.request(1, PREFIX);
        request.topic_id = id(0xDEAD);
        request
    };
    for (who, topic_request, expected) in [
        // A member who is not an administrator.
        (
            human(MEMBER),
            world.request(1, PREFIX),
            ConnectorScopeError::Denied,
        ),
        // An administrator who is not a member, and a stranger.
        (
            human(ADMIN_OUTSIDE),
            world.request(1, PREFIX),
            ConnectorScopeError::NotFound,
        ),
        (
            human(OUTSIDER),
            world.request(1, PREFIX),
            ConnectorScopeError::NotFound,
        ),
        // A missing topic.
        (human(OWNER), unknown_topic, ConnectorScopeError::NotFound),
        // Not a person, even with an administrator's id.
        (
            ai(OWNER),
            world.request(1, PREFIX),
            ConnectorScopeError::Denied,
        ),
        (
            system,
            world.request(1, PREFIX),
            ConnectorScopeError::Denied,
        ),
        (
            garbled,
            world.request(1, PREFIX),
            ConnectorScopeError::NotFound,
        ),
    ] {
        assert_eq!(
            world.grant(&who, topic_request.clone()).await,
            Err(expected.clone()),
            "grant by {:?}",
            who.actor
        );
        assert_eq!(
            world.revoke(&who, topic_request).await,
            Err(expected),
            "revoke by {:?}",
            who.actor
        );
    }
    assert_eq!(world.total(), baseline);
    assert!(world.scope_events().await.is_empty());

    // Reading is for members only, persons only.
    assert_eq!(
        world.list(&human(OUTSIDER), world.topic).await,
        Err(ConnectorScopeError::NotFound)
    );
    assert_eq!(
        world.list(&human(ADMIN_OUTSIDE), world.topic).await,
        Err(ConnectorScopeError::NotFound)
    );
    assert_eq!(
        world.list(&human(OWNER), id(0xDEAD)).await,
        Err(ConnectorScopeError::NotFound)
    );
    assert_eq!(
        world.list(&ai(MEMBER), world.topic).await,
        Err(ConnectorScopeError::Denied)
    );
    assert_eq!(world.total(), baseline);
}

#[tokio::test]
async fn an_administrator_designation_or_membership_ending_stops_a_replay() {
    let world = World::new().await;
    let owner = human(OWNER);
    let request = world.request(1, PREFIX);
    assert_eq!(
        world.grant(&owner, request.clone()).await,
        Ok(ConnectorScopeOutcome::Granted)
    );

    // The administrator is removed: the same request is denied, not replayed.
    world.designate(OWNER, false).await;
    let after_designation = world.total();
    assert_eq!(
        world.grant(&owner, request.clone()).await,
        Err(ConnectorScopeError::Denied)
    );
    assert_eq!(world.total(), after_designation);
    // The grant itself is not withdrawn by the designation ending.
    assert_eq!(world.allowed().await, [format!("{ORIGIN}{PREFIX}")]);
    // Restored, the receipt is served again.
    world.designate(OWNER, true).await;
    let restored = world.total();
    assert_eq!(
        world.grant(&owner, request).await,
        Ok(ConnectorScopeOutcome::Granted)
    );
    assert_eq!(world.total(), restored);
    assert_eq!(world.scope_events().await.len(), 1);

    // A member administrator who is then removed from the topic: not found.
    let member = human(MEMBER);
    world.designate(MEMBER, true).await;
    let by_member = world.request(2, "/members/");
    assert_eq!(
        world.grant(&member, by_member.clone()).await,
        Ok(ConnectorScopeOutcome::Granted)
    );
    world.membership(MEMBER, MembershipAction::Remove).await;
    let removed = world.total();
    assert_eq!(
        world.grant(&member, by_member).await,
        Err(ConnectorScopeError::NotFound)
    );
    assert_eq!(world.total(), removed);
}

#[tokio::test]
async fn a_replay_is_the_same_result_and_a_changed_request_is_a_conflict() {
    let world = World::new().await;
    let owner = human(OWNER);
    let granted = world.request(1, PREFIX);
    assert_eq!(
        world.grant(&owner, granted.clone()).await,
        Ok(ConnectorScopeOutcome::Granted)
    );
    let total = world.total();
    assert_eq!(
        world.grant(&owner, granted.clone()).await,
        Ok(ConnectorScopeOutcome::Granted),
        "the receipt answers again"
    );
    assert_eq!(world.total(), total, "a replay records nothing");

    for changed in [
        world.request(1, "/docs/other/"),
        ConnectorScopeRequest {
            target: ScopeTarget::Origin("http://public-web.connector-fake.test:8090".into()),
            connection: "fake-public".into(),
            ..granted.clone()
        },
    ] {
        assert_eq!(
            world.grant(&owner, changed).await,
            Err(ConnectorScopeError::Conflict)
        );
    }
    assert_eq!(world.total(), total);

    let revoke = world.request(2, PREFIX);
    assert_eq!(
        world.revoke(&owner, revoke.clone()).await,
        Ok(ConnectorScopeOutcome::Revoked)
    );
    let total = world.total();
    assert_eq!(
        world.revoke(&owner, revoke).await,
        Ok(ConnectorScopeOutcome::Revoked)
    );
    assert_eq!(world.total(), total);
    // The same id for a grant of the same scope is another command type.
    assert_eq!(
        world.grant(&owner, world.request(2, PREFIX)).await,
        Ok(ConnectorScopeOutcome::Granted)
    );
}

#[tokio::test]
async fn the_same_active_scope_is_already_granted_and_writes_nothing() {
    let world = World::new().await;
    let owner = human(OWNER);
    assert_eq!(
        world.grant(&owner, world.request(1, PREFIX)).await,
        Ok(ConnectorScopeOutcome::Granted)
    );
    let total = world.total();
    assert_eq!(
        world.grant(&owner, world.request(2, PREFIX)).await,
        Ok(ConnectorScopeOutcome::AlreadyGranted)
    );
    assert_eq!(world.total(), total);
    assert_eq!(world.scope_events().await.len(), 1);
    // The receipt of the duplicate is replayed as already granted.
    assert_eq!(
        world.grant(&owner, world.request(2, PREFIX)).await,
        Ok(ConnectorScopeOutcome::AlreadyGranted)
    );
    // A different prefix of the same origin is another scope.
    assert_eq!(
        world.grant(&owner, world.request(3, "/docs/")).await,
        Ok(ConnectorScopeOutcome::Granted)
    );
    assert_eq!(world.allowed().await.len(), 2);
}

#[tokio::test]
async fn a_topic_holds_at_most_64_active_scopes() {
    let world = World::new().await;
    let owner = human(OWNER);
    for n in 0..64u128 {
        assert_eq!(
            world
                .grant(&owner, world.request(n, &format!("/p{n}/")))
                .await,
            Ok(ConnectorScopeOutcome::Granted),
            "scope {n}"
        );
    }
    let total = world.total();
    assert_eq!(
        world.grant(&owner, world.request(100, "/p64/")).await,
        Err(invalid(LIMIT))
    );
    assert_eq!(world.total(), total);
    // An already active scope is still reported as such at the cap.
    assert_eq!(
        world.grant(&owner, world.request(101, "/p0/")).await,
        Ok(ConnectorScopeOutcome::AlreadyGranted)
    );
    // Revoking one makes room for exactly one.
    assert_eq!(
        world.revoke(&owner, world.request(102, "/p7/")).await,
        Ok(ConnectorScopeOutcome::Revoked)
    );
    assert_eq!(
        world.grant(&owner, world.request(103, "/p64/")).await,
        Ok(ConnectorScopeOutcome::Granted)
    );
    assert_eq!(
        world.grant(&owner, world.request(104, "/p65/")).await,
        Err(invalid(LIMIT))
    );
    assert_eq!(world.allowed().await.len(), 64);
}

#[tokio::test]
async fn revoking_what_is_not_active_has_one_fixed_sentence() {
    let world = World::new().await;
    let owner = human(OWNER);
    assert_eq!(
        world.revoke(&owner, world.request(1, PREFIX)).await,
        Err(invalid(NONE_ACTIVE))
    );
    world.grant(&owner, world.request(2, PREFIX)).await.unwrap();
    // Another connection's identical origin text is another scope.
    let mut other_connection = world.request(3, PREFIX);
    other_connection.connection = "fake-public".into();
    other_connection.target =
        ScopeTarget::Origin("http://public-web.connector-fake.test:8090".into());
    assert_eq!(
        world.revoke(&owner, other_connection).await,
        Err(invalid(NONE_ACTIVE))
    );
    assert_eq!(
        world.revoke(&owner, world.request(4, "/docs/")).await,
        Err(invalid(NONE_ACTIVE))
    );
    world
        .revoke(&owner, world.request(5, PREFIX))
        .await
        .unwrap();
    assert_eq!(
        world.revoke(&owner, world.request(6, PREFIX)).await,
        Err(invalid(NONE_ACTIVE))
    );
    assert_eq!(world.scope_events().await.len(), 2);
}

#[tokio::test]
async fn refused_input_has_a_fixed_sentence_and_writes_nothing() {
    let world = World::new().await;
    let owner = human(OWNER);
    let long = format!("/{}", "a".repeat(512));
    let longest_allowed = format!("/{}", "a".repeat(511));
    let cases: Vec<(&str, &str, Option<&str>, &str)> = vec![
        ("", ORIGIN, Some("/"), CHOOSE_CONNECTION),
        ("missing", ORIGIN, Some("/"), CHOOSE_CONNECTION),
        ("fake-docs", "", Some("/"), ENTER_ORIGIN),
        (
            "fake-docs",
            "ftp://connector-fake:8090",
            Some("/"),
            ENTER_ORIGIN,
        ),
        (
            "fake-docs",
            "http://connector-fake:8090/docs",
            Some("/"),
            ENTER_ORIGIN,
        ),
        (
            "fake-docs",
            "http://user@connector-fake:8090",
            Some("/"),
            ENTER_ORIGIN,
        ),
        (
            "fake-docs",
            "http://127.0.0.1:8090",
            Some("/"),
            ENTER_ORIGIN,
        ),
        ("fake-docs", "connector-fake", Some("/"), ENTER_ORIGIN),
        (
            "fake-docs",
            "http://other.example",
            Some("/"),
            ORIGIN_NOT_ALLOWED,
        ),
        (
            "fake-docs",
            "http://connector-fake:8091",
            Some("/"),
            ORIGIN_NOT_ALLOWED,
        ),
        (
            "fake-docs",
            "https://connector-fake:8090",
            Some("/"),
            ORIGIN_NOT_ALLOWED,
        ),
        // Another connection's origin is not this connection's.
        (
            "fake-docs",
            "http://public-web.connector-fake.test:8090",
            Some("/"),
            ORIGIN_NOT_ALLOWED,
        ),
        ("fake-docs", ORIGIN, Some(""), PREFIX_ABSOLUTE),
        ("fake-docs", ORIGIN, Some("docs"), PREFIX_ABSOLUTE),
        ("fake-docs", ORIGIN, Some(" /docs"), PREFIX_ABSOLUTE),
        ("fake-docs", ORIGIN, Some("/a b"), PREFIX_CHARACTERS),
        ("fake-docs", ORIGIN, Some("/a%2Fb"), PREFIX_CHARACTERS),
        ("fake-docs", ORIGIN, Some("/a?x=1"), PREFIX_CHARACTERS),
        ("fake-docs", ORIGIN, Some("/a#x"), PREFIX_CHARACTERS),
        ("fake-docs", ORIGIN, Some("/a\\b"), PREFIX_CHARACTERS),
        ("fake-docs", ORIGIN, Some("/a\tb"), PREFIX_CHARACTERS),
        ("fake-docs", ORIGIN, Some("/a\u{0}b"), PREFIX_CHARACTERS),
        ("fake-docs", ORIGIN, Some("/a/../b"), PREFIX_SEGMENTS),
        ("fake-docs", ORIGIN, Some("/./a"), PREFIX_SEGMENTS),
        ("fake-docs", ORIGIN, Some("/a/.."), PREFIX_SEGMENTS),
        ("fake-docs", ORIGIN, Some("/a//b"), PREFIX_SEGMENTS),
        ("fake-docs", ORIGIN, Some(long.as_str()), PREFIX_LONG),
    ];
    let baseline = world.total();
    for (connection, origin, prefix, sentence) in cases {
        let request = ConnectorScopeRequest {
            connection: connection.into(),
            target: ScopeTarget::Origin(origin.into()),
            path_prefix: prefix.map(str::to_owned),
            ..world.request(1, "/")
        };
        assert_eq!(
            world.grant(&owner, request.clone()).await,
            Err(invalid(sentence)),
            "grant {connection:?} {origin:?} {prefix:?}"
        );
        assert_eq!(
            world.revoke(&owner, request.clone()).await,
            Err(invalid(sentence)),
            "revoke {connection:?} {origin:?} {prefix:?}"
        );
        assert_eq!(
            check_connector_scope_request(&world.config, &request),
            Err(invalid(sentence)),
            "check {connection:?} {origin:?} {prefix:?}"
        );
    }
    // The sentence does not depend on who asks: refused input is judged first.
    let mut bad = world.request(1, PREFIX);
    bad.target = ScopeTarget::Origin("http://other.example".into());
    assert_eq!(
        world.grant(&human(MEMBER), bad).await,
        Err(invalid(ORIGIN_NOT_ALLOWED))
    );
    assert_eq!(world.total(), baseline);

    // The longest allowed prefix is accepted.
    assert_eq!(
        world
            .grant(&owner, world.request(2, &longest_allowed))
            .await,
        Ok(ConnectorScopeOutcome::Granted)
    );
}

#[tokio::test]
async fn a_corrupt_stored_scope_makes_every_read_and_command_unavailable() {
    const BODY: &str = "web-scope-v1\nhttp://connector-fake:8090\n/x/";
    let corrupt: Vec<(&str, Option<&str>, ContentDigest)> = vec![
        // The body does not match the stored digest.
        ("digest", Some(BODY), ContentDigest::of(b"something else")),
        // The body is not a scope.
        ("garbage", Some("garbage"), ContentDigest::of(b"garbage")),
        // A scope that is not in canonical form.
        (
            "non-canonical",
            Some("web-scope-v1\nHTTP://connector-fake:8090\n/x/"),
            ContentDigest::of(b"web-scope-v1\nHTTP://connector-fake:8090\n/x/"),
        ),
        (
            "trailing newline",
            Some("web-scope-v1\nhttp://connector-fake:8090\n/x/\n"),
            ContentDigest::of(b"web-scope-v1\nhttp://connector-fake:8090\n/x/\n"),
        ),
        // The body was never written.
        ("missing", None, ContentDigest::of(BODY.as_bytes())),
    ];
    for (label, body, sha) in corrupt {
        let world = World::new().await;
        let owner = human(OWNER);
        world.plant(1, body, sha).await;
        let total = world.total();
        assert_eq!(
            world.list(&human(MEMBER), world.topic).await,
            Err(ConnectorScopeError::Unavailable),
            "{label}: read"
        );
        assert_eq!(
            world.grant(&owner, world.request(1, PREFIX)).await,
            Err(ConnectorScopeError::Unavailable),
            "{label}: grant"
        );
        assert_eq!(
            world.revoke(&owner, world.request(2, "/x/")).await,
            Err(ConnectorScopeError::Unavailable),
            "{label}: revoke"
        );
        assert_eq!(world.total(), total, "{label}: nothing written");
    }
}

#[tokio::test]
async fn a_contradicting_scope_stream_is_unavailable() {
    // A revocation of a grant that was never made.
    let world = World::new().await;
    let revoked = DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeRevoked(
        ideapot_application::ConnectorScopeRevoked {
            topic_id: world.topic,
            grant_id: id(0xBAD2),
            revoked_by: id(OWNER),
        },
    ));
    world
        .store
        .commit(CommitBatch {
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: world.stream(),
                version: 0,
            }],
            topic_guard: None,
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: world.ids.next_event_id(),
                    causation_id: id(1),
                    correlation_id: id(1),
                    actor: human(OWNER).actor,
                    recorded_at: 1,
                    stream_id: world.stream(),
                    payload: canonicalize(&revoked),
                },
                event: revoked,
            }],
            content_writes: Vec::new(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: id(OWNER),
                    command_type: "Plant".into(),
                    scope_marker: "fixture".into(),
                    key: id(1),
                },
                request_digest: [0; 32],
                result_bytes: Vec::new(),
            },
        })
        .await
        .unwrap();
    assert_eq!(
        world.list(&human(OWNER), world.topic).await,
        Err(ConnectorScopeError::Unavailable)
    );
    assert_eq!(
        world.grant(&human(OWNER), world.request(1, PREFIX)).await,
        Err(ConnectorScopeError::Unavailable)
    );
}

#[tokio::test]
async fn the_list_hides_identities_and_names_unconfigured_connections() {
    let world = World::new().await;
    let owner = human(OWNER);
    world.grant(&owner, world.request(1, PREFIX)).await.unwrap();
    let mut public = world.request(2, "/");
    public.connection = "fake-public".into();
    public.target = ScopeTarget::Origin("http://public-web.connector-fake.test:8090".into());
    world.grant(&owner, public).await.unwrap();

    let events = world.scope_events().await;
    let DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeGranted(first)) =
        &events[0].event
    else {
        panic!("a grant is recorded");
    };
    let wire = world.list(&human(MEMBER), world.topic).await.unwrap();
    assert_eq!(
        wire.scopes,
        vec![
            ConnectorScopeWire {
                source: "Fake team docs".into(),
                boundary: "Connection-internal document".into(),
                allowed: "http://connector-fake:8090/docs/scoped/".into(),
            },
            ConnectorScopeWire {
                source: "Fake public web".into(),
                boundary: "Public web".into(),
                allowed: "http://public-web.connector-fake.test:8090/".into(),
            },
        ]
    );
    let text = serde_json::to_string(&wire).unwrap();
    assert!(!contains_uuid(&text), "no identity in {text}");
    assert!(!text.contains(&first.scope_sha256.to_string()));
    let mut keys: Vec<_> = serde_json::to_value(&wire).unwrap()["scopes"][0]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    keys.sort();
    assert_eq!(keys, ["allowed", "boundary", "source"]);

    // A connection the operator no longer configures is shown by its id.
    let read = read_connector_scopes(
        world.store.as_ref(),
        world.store.as_ref(),
        world.store.as_ref(),
        &ConnectorsConfig::empty(),
        &human(MEMBER),
        world.topic,
    )
    .await
    .unwrap();
    assert_eq!(
        read.scopes[0],
        ConnectorScopeWire {
            source: "fake-docs".into(),
            boundary: "Not configured".into(),
            allowed: "http://connector-fake:8090/docs/scoped/".into(),
        }
    );
}

#[tokio::test]
async fn another_topic_does_not_see_the_scopes() {
    let world = World::new().await;
    let other = handle_open_topic(
        world.store.as_ref(),
        &world.ids,
        &world.clock,
        &human(OWNER),
        OpenTopicRequest {
            command_id: id(0xC0DE_0001),
            title: "Other".into(),
            purpose: "Another topic".into(),
        },
    )
    .await
    .unwrap()
    .topic_id;
    world
        .grant(&human(OWNER), world.request(1, PREFIX))
        .await
        .unwrap();
    assert_eq!(
        world.list(&human(OWNER), other).await,
        Ok(ConnectorScopesWire { scopes: vec![] })
    );
    assert!(world
        .store
        .load_events(ideapot_application::connector_scope_stream_id(other))
        .await
        .unwrap()
        .is_empty());
}

/// The digests against bytes written out here, not the service's code.
#[tokio::test]
async fn the_scope_digest_and_the_request_digest_match_hand_written_bytes() {
    let world = World::new().await;
    let owner = human(OWNER);
    let request = world.request(1, PREFIX);
    world.grant(&owner, request.clone()).await.unwrap();

    // scope_sha256: SHA-256 of these exact bytes, no trailing newline.
    let body: &[u8] = b"web-scope-v1\nhttp://connector-fake:8090\n/docs/scoped/";
    let expected: [u8; 32] = Sha256::digest(body).into();
    let events = world.scope_events().await;
    let DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeGranted(granted)) =
        &events[0].event
    else {
        panic!("a grant is recorded");
    };
    assert_eq!(granted.scope_sha256.as_bytes(), &expected);
    // A pinned value, so a change of the body format cannot go unnoticed.
    assert_eq!(
        granted.scope_sha256.to_string().len(),
        64,
        "lowercase hex of 32 bytes"
    );

    // The request digest of the grant.
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"connector-scope-grant-v1");
    bytes.extend_from_slice(world.topic.as_bytes());
    for part in ["fake-docs", ORIGIN, PREFIX] {
        bytes.extend_from_slice(&(part.len() as u64).to_be_bytes());
        bytes.extend_from_slice(part.as_bytes());
    }
    let digest: [u8; 32] = Sha256::digest(&bytes).into();
    let key = |command_type: &str| IdempotencyKey {
        principal_id: id(OWNER),
        command_type: command_type.into(),
        scope_marker: world.topic.to_string(),
        key: request.command_id,
    };
    let stored = world
        .store
        .lookup_idempotent(&key("GrantConnectorScope"), digest)
        .await
        .unwrap()
        .expect("the receipt is stored under the hand-computed digest");
    assert_eq!(stored.result_bytes, vec![0]);
    assert!(matches!(
        world
            .store
            .lookup_idempotent(&key("GrantConnectorScope"), [0; 32])
            .await,
        Err(PortError::Conflict)
    ));

    // The revoke digest differs only in its tag.
    let revoke = world.request(2, PREFIX);
    world.revoke(&owner, revoke.clone()).await.unwrap();
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"connector-scope-revoke-v1");
    bytes.extend_from_slice(world.topic.as_bytes());
    for part in ["fake-docs", ORIGIN, PREFIX] {
        bytes.extend_from_slice(&(part.len() as u64).to_be_bytes());
        bytes.extend_from_slice(part.as_bytes());
    }
    let digest: [u8; 32] = Sha256::digest(&bytes).into();
    let revoke_key = IdempotencyKey {
        key: revoke.command_id,
        ..key("RevokeConnectorScope")
    };
    let stored = world
        .store
        .lookup_idempotent(&revoke_key, digest)
        .await
        .unwrap()
        .expect("the revoke receipt is stored under the hand-computed digest");
    assert_eq!(stored.result_bytes, vec![2]);
}

#[tokio::test]
async fn a_git_grant_records_its_kind_and_body_and_lists_by_repository_and_prefix() {
    let world = World::new().await;
    let owner = human(OWNER);
    let baseline = world.total();
    assert_eq!(
        world
            .grant(&owner, world.git_request(1, "team/handbook", "/docs/"))
            .await,
        Ok(ConnectorScopeOutcome::Granted)
    );
    assert_eq!(world.total(), baseline + 1);
    let events = world.scope_events().await;
    let DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeGranted(granted)) =
        &events[0].event
    else {
        panic!("a grant is recorded");
    };
    assert_eq!(granted.connection, "fake-git");
    assert_eq!(granted.kind, ConnectorKind::Git);
    let body = "git-scope-v1\nteam/handbook\n/docs/";
    assert_eq!(world.store.content(&granted.scope).as_deref(), Some(body));
    assert_eq!(
        granted.scope_sha256.as_bytes(),
        &<[u8; 32]>::from(Sha256::digest(body.as_bytes()))
    );

    let wire = world.list(&human(MEMBER), world.topic).await.unwrap();
    assert_eq!(
        wire.scopes,
        vec![ConnectorScopeWire {
            source: "Fake Git host".into(),
            boundary: "Connection-internal document".into(),
            allowed: "team/handbook:/docs/".into(),
        }]
    );
    let text = serde_json::to_string(&wire).unwrap();
    assert!(!contains_uuid(&text), "no identity in {text}");

    // The same scope again records nothing; an omitted prefix is `/`.
    let again = world.git_request(2, "team/handbook", "/docs/");
    assert_eq!(
        world.grant(&owner, again).await,
        Ok(ConnectorScopeOutcome::AlreadyGranted)
    );
    let mut whole = world.git_request(3, "team/locked", "/");
    whole.path_prefix = None;
    assert_eq!(
        world.grant(&owner, whole).await,
        Ok(ConnectorScopeOutcome::Granted)
    );
    assert_eq!(
        world.allowed().await,
        ["team/handbook:/docs/", "team/locked:/"]
    );

    // A web grant and a Git grant never collide, and a revoke names its own.
    assert_eq!(
        world.grant(&owner, world.request(4, "/docs/")).await,
        Ok(ConnectorScopeOutcome::Granted)
    );
    let before = world.total();
    assert_eq!(
        world
            .revoke(&owner, world.git_request(5, "team/handbook", "/docs/"))
            .await,
        Ok(ConnectorScopeOutcome::Revoked)
    );
    assert_eq!(world.total(), before + 1);
    assert_eq!(
        world.allowed().await,
        ["team/locked:/", "http://connector-fake:8090/docs/"]
    );
    assert_eq!(
        world
            .revoke(&owner, world.git_request(6, "team/handbook", "/docs/"))
            .await,
        Err(invalid(NONE_ACTIVE))
    );
}

#[tokio::test]
async fn refused_git_input_has_a_fixed_sentence_and_writes_nothing() {
    let world = World::new().await;
    let owner = human(OWNER);
    let long = format!("/{}", "a".repeat(512));
    let cases: Vec<(&str, ScopeTarget, Option<&str>, &str)> = vec![
        // The kind of target must match the connection's kind.
        (
            "fake-git",
            ScopeTarget::Origin("http://connector-fake:8090".into()),
            Some("/"),
            GIT_NEEDS_REPOSITORY,
        ),
        (
            "fake-docs",
            ScopeTarget::Repository("team/handbook".into()),
            Some("/"),
            WEB_NEEDS_ORIGIN,
        ),
        // Repository syntax.
        (
            "fake-git",
            ScopeTarget::Repository("".into()),
            Some("/"),
            ENTER_REPOSITORY,
        ),
        (
            "fake-git",
            ScopeTarget::Repository("team".into()),
            Some("/"),
            ENTER_REPOSITORY,
        ),
        (
            "fake-git",
            ScopeTarget::Repository("team/".into()),
            Some("/"),
            ENTER_REPOSITORY,
        ),
        (
            "fake-git",
            ScopeTarget::Repository("../x".into()),
            Some("/"),
            ENTER_REPOSITORY,
        ),
        (
            "fake-git",
            ScopeTarget::Repository("a/b/c".into()),
            Some("/"),
            ENTER_REPOSITORY,
        ),
        (
            "fake-git",
            ScopeTarget::Repository("te am/x".into()),
            Some("/"),
            ENTER_REPOSITORY,
        ),
        (
            "fake-git",
            ScopeTarget::Repository(" team/handbook".into()),
            Some("/"),
            ENTER_REPOSITORY,
        ),
        // Well formed, but not in the connection's list (case matters).
        (
            "fake-git",
            ScopeTarget::Repository("team/other".into()),
            Some("/"),
            REPOSITORY_NOT_ALLOWED,
        ),
        (
            "fake-git",
            ScopeTarget::Repository("Team/handbook".into()),
            Some("/"),
            REPOSITORY_NOT_ALLOWED,
        ),
        (
            "fake-git",
            ScopeTarget::Repository("team/handbook2".into()),
            Some("/"),
            REPOSITORY_NOT_ALLOWED,
        ),
        // Prefix syntax.
        (
            "fake-git",
            ScopeTarget::Repository("team/handbook".into()),
            Some(""),
            PREFIX_ABSOLUTE,
        ),
        (
            "fake-git",
            ScopeTarget::Repository("team/handbook".into()),
            Some("docs/"),
            PREFIX_ABSOLUTE,
        ),
        (
            "fake-git",
            ScopeTarget::Repository("team/handbook".into()),
            Some("/a b"),
            GIT_PREFIX_CHARACTERS,
        ),
        (
            "fake-git",
            ScopeTarget::Repository("team/handbook".into()),
            Some("/a%2Fb"),
            GIT_PREFIX_CHARACTERS,
        ),
        (
            "fake-git",
            ScopeTarget::Repository("team/handbook".into()),
            Some("/a?b"),
            GIT_PREFIX_CHARACTERS,
        ),
        (
            "fake-git",
            ScopeTarget::Repository("team/handbook".into()),
            Some("/a#b"),
            GIT_PREFIX_CHARACTERS,
        ),
        (
            "fake-git",
            ScopeTarget::Repository("team/handbook".into()),
            Some("/a\\b"),
            GIT_PREFIX_CHARACTERS,
        ),
        (
            "fake-git",
            ScopeTarget::Repository("team/handbook".into()),
            Some("/a:b"),
            GIT_PREFIX_CHARACTERS,
        ),
        (
            "fake-git",
            ScopeTarget::Repository("team/handbook".into()),
            Some("/a/../b"),
            PREFIX_SEGMENTS,
        ),
        (
            "fake-git",
            ScopeTarget::Repository("team/handbook".into()),
            Some("/a//b"),
            PREFIX_SEGMENTS,
        ),
        (
            "fake-git",
            ScopeTarget::Repository("team/handbook".into()),
            Some(long.as_str()),
            PREFIX_LONG,
        ),
    ];
    let baseline = world.total();
    for (connection, target, prefix, sentence) in cases {
        let request = ConnectorScopeRequest {
            connection: connection.into(),
            target: target.clone(),
            path_prefix: prefix.map(str::to_owned),
            ..world.request(1, "/")
        };
        for (what, result) in [
            ("grant", world.grant(&owner, request.clone()).await),
            ("revoke", world.revoke(&owner, request.clone()).await),
            (
                "check",
                check_connector_scope_request(&world.config, &request)
                    .map(|()| ConnectorScopeOutcome::Granted),
            ),
        ] {
            assert_eq!(
                result,
                Err(invalid(sentence)),
                "{what} {connection:?} {target:?} {prefix:?}"
            );
        }
    }
    assert_eq!(world.total(), baseline);
}

#[tokio::test]
async fn a_topic_holds_at_most_64_active_scopes_across_both_kinds() {
    let world = World::new().await;
    let owner = human(OWNER);
    for n in 0..32u128 {
        assert_eq!(
            world
                .grant(&owner, world.request(n, &format!("/p{n}/")))
                .await,
            Ok(ConnectorScopeOutcome::Granted)
        );
        assert_eq!(
            world
                .grant(
                    &owner,
                    world.git_request(100 + n, "team/handbook", &format!("/p{n}/"))
                )
                .await,
            Ok(ConnectorScopeOutcome::Granted)
        );
    }
    assert_eq!(
        world
            .grant(&owner, world.git_request(300, "team/locked", "/"))
            .await,
        Err(invalid(LIMIT))
    );
    assert_eq!(world.allowed().await.len(), 64);
}

/// The Git digests against bytes written out here, not the service's code.
#[tokio::test]
async fn the_git_scope_digest_and_request_digest_match_hand_written_bytes() {
    let world = World::new().await;
    let owner = human(OWNER);
    let request = world.git_request(1, "team/handbook", "/docs/");
    world.grant(&owner, request.clone()).await.unwrap();

    // The request digest puts `git:{repository}` where a web grant has the origin.
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"connector-scope-grant-v1");
    bytes.extend_from_slice(world.topic.as_bytes());
    for part in ["fake-git", "git:team/handbook", "/docs/"] {
        bytes.extend_from_slice(&(part.len() as u64).to_be_bytes());
        bytes.extend_from_slice(part.as_bytes());
    }
    let digest: [u8; 32] = Sha256::digest(&bytes).into();
    let key = IdempotencyKey {
        principal_id: id(OWNER),
        command_type: "GrantConnectorScope".into(),
        scope_marker: world.topic.to_string(),
        key: request.command_id,
    };
    let stored = world
        .store
        .lookup_idempotent(&key, digest)
        .await
        .unwrap()
        .expect("the receipt is stored under the hand-computed digest");
    assert_eq!(stored.result_bytes, vec![0]);

    // The repository changes the digest, and so does the kind of target:
    // the same command id with another repository is a conflict.
    let other = ConnectorScopeRequest {
        target: ScopeTarget::Repository("team/locked".into()),
        ..request
    };
    assert_eq!(
        world.grant(&owner, other).await,
        Err(ConnectorScopeError::Conflict)
    );
}

#[tokio::test]
async fn a_corrupt_stored_git_scope_makes_every_read_and_command_unavailable() {
    const GIT_BODY: &str = "git-scope-v1\nteam/handbook\n/x/";
    const WEB_BODY: &str = "web-scope-v1\nhttp://connector-fake:8090\n/x/";
    let corrupt: Vec<(&str, ConnectorKind, Option<&str>, ContentDigest)> = vec![
        (
            "digest",
            ConnectorKind::Git,
            Some(GIT_BODY),
            ContentDigest::of(b"other"),
        ),
        (
            "garbage",
            ConnectorKind::Git,
            Some("garbage"),
            ContentDigest::of(b"garbage"),
        ),
        // A Git grant whose body is a web scope, and the other way round.
        (
            "web body",
            ConnectorKind::Git,
            Some(WEB_BODY),
            ContentDigest::of(WEB_BODY.as_bytes()),
        ),
        (
            "git body",
            ConnectorKind::Web,
            Some(GIT_BODY),
            ContentDigest::of(GIT_BODY.as_bytes()),
        ),
        (
            "non-canonical repository",
            ConnectorKind::Git,
            Some("git-scope-v1\nteam\n/x/"),
            ContentDigest::of(b"git-scope-v1\nteam\n/x/"),
        ),
        (
            "trailing newline",
            ConnectorKind::Git,
            Some("git-scope-v1\nteam/handbook\n/x/\n"),
            ContentDigest::of(b"git-scope-v1\nteam/handbook\n/x/\n"),
        ),
        (
            "missing",
            ConnectorKind::Git,
            None,
            ContentDigest::of(GIT_BODY.as_bytes()),
        ),
    ];
    for (label, kind, body, sha) in corrupt {
        let world = World::new().await;
        let owner = human(OWNER);
        world.plant_as(1, "fake-git", kind, body, sha).await;
        let total = world.total();
        assert_eq!(
            world.list(&human(MEMBER), world.topic).await,
            Err(ConnectorScopeError::Unavailable),
            "{label}: read"
        );
        assert_eq!(
            world
                .grant(&owner, world.git_request(1, "team/handbook", "/docs/"))
                .await,
            Err(ConnectorScopeError::Unavailable),
            "{label}: grant"
        );
        assert_eq!(world.total(), total, "{label}: nothing written");
    }
}

#[tokio::test]
async fn a_git_grant_of_a_connection_that_is_now_another_kind_reads_as_not_configured() {
    let world = World::new().await;
    world
        .grant(
            &human(OWNER),
            world.git_request(1, "team/handbook", "/docs/"),
        )
        .await
        .unwrap();
    let web_only = ConnectorsConfig::parse(
        r#"{ "version": 4, "basis": "fixture", "connections": [
          { "id": "fake-git", "kind": "web", "label": "Now web", "boundary": "public_web",
            "network": "public", "auth": {"scheme": "none"},
            "origins": ["http://connector-fake:8090"] } ] }"#,
    )
    .unwrap();
    let read = read_connector_scopes(
        world.store.as_ref(),
        world.store.as_ref(),
        world.store.as_ref(),
        &web_only,
        &human(MEMBER),
        world.topic,
    )
    .await
    .unwrap();
    assert_eq!(
        read.scopes,
        vec![ConnectorScopeWire {
            source: "fake-git".into(),
            boundary: "Not configured".into(),
            allowed: "team/handbook:/docs/".into(),
        }]
    );
}

#[tokio::test]
async fn a_slack_grant_records_its_kind_and_body_and_lists_by_channel() {
    let world = World::new().await;
    let owner = human(OWNER);
    let baseline = world.total();
    assert_eq!(
        world
            .grant(&owner, world.slack_request(1, "C0ABCDEFGH"))
            .await,
        Ok(ConnectorScopeOutcome::Granted)
    );
    assert_eq!(world.total(), baseline + 1);
    let events = world.scope_events().await;
    let DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeGranted(granted)) =
        &events[0].event
    else {
        panic!("a grant is recorded");
    };
    assert_eq!(granted.connection, "fake-slack");
    assert_eq!(granted.kind, ConnectorKind::Slack);
    let body = "channel-scope-v1\nC0ABCDEFGH";
    assert_eq!(world.store.content(&granted.scope).as_deref(), Some(body));
    assert_eq!(
        granted.scope_sha256.as_bytes(),
        &<[u8; 32]>::from(Sha256::digest(body.as_bytes()))
    );

    let wire = world.list(&human(MEMBER), world.topic).await.unwrap();
    assert_eq!(
        wire.scopes,
        vec![ConnectorScopeWire {
            source: "Fake Slack".into(),
            boundary: "Public or private channel".into(),
            allowed: "Channel C0ABCDEFGH".into(),
        }]
    );
    let text = serde_json::to_string(&wire).unwrap();
    assert!(!contains_uuid(&text), "no identity in {text}");

    // The same channel again records nothing; another channel and another
    // kind's grant do not collide with it.
    assert_eq!(
        world
            .grant(&owner, world.slack_request(2, "C0ABCDEFGH"))
            .await,
        Ok(ConnectorScopeOutcome::AlreadyGranted)
    );
    assert_eq!(
        world
            .grant(&owner, world.slack_request(3, "G0ABCDEFGH"))
            .await,
        Ok(ConnectorScopeOutcome::Granted)
    );
    assert_eq!(
        world.grant(&owner, world.request(4, "/docs/")).await,
        Ok(ConnectorScopeOutcome::Granted)
    );
    assert_eq!(
        world.allowed().await,
        [
            "Channel C0ABCDEFGH",
            "Channel G0ABCDEFGH",
            "http://connector-fake:8090/docs/"
        ]
    );
    let before = world.total();
    assert_eq!(
        world
            .revoke(&owner, world.slack_request(5, "C0ABCDEFGH"))
            .await,
        Ok(ConnectorScopeOutcome::Revoked)
    );
    assert_eq!(world.total(), before + 1);
    assert_eq!(
        world
            .revoke(&owner, world.slack_request(6, "C0ABCDEFGH"))
            .await,
        Err(invalid(NONE_ACTIVE))
    );
    assert_eq!(
        world.allowed().await,
        ["Channel G0ABCDEFGH", "http://connector-fake:8090/docs/"]
    );
}

#[tokio::test]
async fn refused_slack_input_has_a_fixed_sentence_and_writes_nothing() {
    let world = World::new().await;
    let owner = human(OWNER);
    let with_prefix = ConnectorScopeRequest {
        path_prefix: Some("/".into()),
        ..world.slack_request(1, "C0ABCDEFGH")
    };
    let cases: Vec<(ConnectorScopeRequest, &str)> = vec![
        // A direct-message id is named whatever follows the `D`.
        (world.slack_request(1, "D0ABCDEFGH"), DIRECT_NOT_ALLOWED),
        (world.slack_request(1, "D"), DIRECT_NOT_ALLOWED),
        (world.slack_request(1, "Dnot an id"), DIRECT_NOT_ALLOWED),
        // Channel syntax.
        (world.slack_request(1, ""), ENTER_CHANNEL),
        (world.slack_request(1, "C"), ENTER_CHANNEL),
        (world.slack_request(1, "c0abcdefgh"), ENTER_CHANNEL),
        (world.slack_request(1, "#general"), ENTER_CHANNEL),
        (world.slack_request(1, "C0ABCDEFG-"), ENTER_CHANNEL),
        (world.slack_request(1, " C0ABCDEFGH"), ENTER_CHANNEL),
        (world.slack_request(1, "C0ABCDEFGH\n"), ENTER_CHANNEL),
        (world.slack_request(1, "*"), ENTER_CHANNEL),
        (world.slack_request(1, "T0ABCDEFGH"), ENTER_CHANNEL),
        (
            world.slack_request(1, &format!("C{}", "A".repeat(21))),
            ENTER_CHANNEL,
        ),
        (
            world.slack_request(1, &format!("C{}", "A".repeat(7))),
            ENTER_CHANNEL,
        ),
        // A channel has no path prefix.
        (with_prefix, CHANNEL_NO_PREFIX),
        // The kind of target must match the connection's kind.
        (
            ConnectorScopeRequest {
                connection: "fake-docs".into(),
                ..world.slack_request(1, "C0ABCDEFGH")
            },
            WEB_NOT_CHANNEL,
        ),
        (
            ConnectorScopeRequest {
                connection: "fake-git".into(),
                ..world.slack_request(1, "C0ABCDEFGH")
            },
            GIT_NOT_CHANNEL,
        ),
        (
            ConnectorScopeRequest {
                target: ScopeTarget::Origin(ORIGIN.into()),
                ..world.slack_request(1, "C0ABCDEFGH")
            },
            SLACK_NEEDS_CHANNEL,
        ),
        (
            ConnectorScopeRequest {
                target: ScopeTarget::Repository("team/handbook".into()),
                ..world.slack_request(1, "C0ABCDEFGH")
            },
            SLACK_NEEDS_CHANNEL,
        ),
        // A connection the deployment does not configure.
        (
            ConnectorScopeRequest {
                connection: "missing".into(),
                ..world.slack_request(1, "C0ABCDEFGH")
            },
            CHOOSE_CONNECTION,
        ),
    ];
    let baseline = world.total();
    for (request, sentence) in cases {
        for (what, result) in [
            ("grant", world.grant(&owner, request.clone()).await),
            ("revoke", world.revoke(&owner, request.clone()).await),
            (
                "check",
                check_connector_scope_request(&world.config, &request)
                    .map(|()| ConnectorScopeOutcome::Granted),
            ),
        ] {
            assert_eq!(
                result,
                Err(invalid(sentence)),
                "{what} {:?} {:?}",
                request.target,
                request.connection
            );
        }
    }
    assert_eq!(world.total(), baseline);
    // Refused input is judged before who asks.
    assert_eq!(
        world
            .grant(&human(MEMBER), world.slack_request(1, "D0ABCDEFGH"))
            .await,
        Err(invalid(DIRECT_NOT_ALLOWED))
    );
}

#[tokio::test]
async fn the_64_scope_limit_counts_channels_with_the_other_kinds() {
    let world = World::new().await;
    let owner = human(OWNER);
    for n in 0..32u128 {
        assert_eq!(
            world
                .grant(&owner, world.slack_request(n, &format!("C0ABCDE{n:03}")))
                .await,
            Ok(ConnectorScopeOutcome::Granted)
        );
        assert_eq!(
            world
                .grant(&owner, world.request(100 + n, &format!("/p{n}/")))
                .await,
            Ok(ConnectorScopeOutcome::Granted)
        );
    }
    assert_eq!(
        world
            .grant(&owner, world.slack_request(300, "C0ABCDEF99"))
            .await,
        Err(invalid(LIMIT))
    );
    assert_eq!(
        world
            .grant(&owner, world.git_request(301, "team/locked", "/"))
            .await,
        Err(invalid(LIMIT))
    );
    // Revoking one channel makes room for exactly one grant.
    assert_eq!(
        world
            .revoke(&owner, world.slack_request(302, "C0ABCDE000"))
            .await,
        Ok(ConnectorScopeOutcome::Revoked)
    );
    assert_eq!(
        world
            .grant(&owner, world.slack_request(303, "C0ABCDEF99"))
            .await,
        Ok(ConnectorScopeOutcome::Granted)
    );
    assert_eq!(world.allowed().await.len(), 64);
}

/// The channel digests against bytes written out here, not the service's code.
#[tokio::test]
async fn the_channel_scope_digest_and_request_digest_match_hand_written_bytes() {
    let world = World::new().await;
    let owner = human(OWNER);
    let request = world.slack_request(1, "C0ABCDEFGH");
    world.grant(&owner, request.clone()).await.unwrap();

    // The request digest puts `slack:{channel}` where a web grant has the
    // origin and an empty prefix where it has the path prefix.
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"connector-scope-grant-v1");
    bytes.extend_from_slice(world.topic.as_bytes());
    for part in ["fake-slack", "slack:C0ABCDEFGH", ""] {
        bytes.extend_from_slice(&(part.len() as u64).to_be_bytes());
        bytes.extend_from_slice(part.as_bytes());
    }
    let digest: [u8; 32] = Sha256::digest(&bytes).into();
    let key = IdempotencyKey {
        principal_id: id(OWNER),
        command_type: "GrantConnectorScope".into(),
        scope_marker: world.topic.to_string(),
        key: request.command_id,
    };
    let stored = world
        .store
        .lookup_idempotent(&key, digest)
        .await
        .unwrap()
        .expect("the receipt is stored under the hand-computed digest");
    assert_eq!(stored.result_bytes, vec![0]);

    // Another channel under the same command id is a conflict.
    let other = ConnectorScopeRequest {
        target: ScopeTarget::Channel("C0ABCDEFGI".into()),
        ..request
    };
    assert_eq!(
        world.grant(&owner, other).await,
        Err(ConnectorScopeError::Conflict)
    );
}

#[tokio::test]
async fn a_corrupt_stored_channel_scope_makes_every_read_and_command_unavailable() {
    const CHANNEL_BODY: &str = "channel-scope-v1\nC0ABCDEFGH";
    const WEB_BODY: &str = "web-scope-v1\nhttp://connector-fake:8090\n/x/";
    const GIT_BODY: &str = "git-scope-v1\nteam/handbook\n/x/";
    let corrupt: Vec<(&str, ConnectorKind, Option<&str>, ContentDigest)> = vec![
        (
            "digest",
            ConnectorKind::Slack,
            Some(CHANNEL_BODY),
            ContentDigest::of(b"other"),
        ),
        (
            "garbage",
            ConnectorKind::Slack,
            Some("garbage"),
            ContentDigest::of(b"garbage"),
        ),
        // A channel grant whose body belongs to another kind, and the other
        // way round.
        (
            "web body",
            ConnectorKind::Slack,
            Some(WEB_BODY),
            ContentDigest::of(WEB_BODY.as_bytes()),
        ),
        (
            "git body",
            ConnectorKind::Slack,
            Some(GIT_BODY),
            ContentDigest::of(GIT_BODY.as_bytes()),
        ),
        (
            "channel body under the web kind",
            ConnectorKind::Web,
            Some(CHANNEL_BODY),
            ContentDigest::of(CHANNEL_BODY.as_bytes()),
        ),
        (
            "channel body under the git kind",
            ConnectorKind::Git,
            Some(CHANNEL_BODY),
            ContentDigest::of(CHANNEL_BODY.as_bytes()),
        ),
        (
            "direct id",
            ConnectorKind::Slack,
            Some("channel-scope-v1\nD0ABCDEFGH"),
            ContentDigest::of(b"channel-scope-v1\nD0ABCDEFGH"),
        ),
        (
            "trailing newline",
            ConnectorKind::Slack,
            Some("channel-scope-v1\nC0ABCDEFGH\n"),
            ContentDigest::of(b"channel-scope-v1\nC0ABCDEFGH\n"),
        ),
        (
            "missing",
            ConnectorKind::Slack,
            None,
            ContentDigest::of(CHANNEL_BODY.as_bytes()),
        ),
    ];
    for (label, kind, body, sha) in corrupt {
        let world = World::new().await;
        let owner = human(OWNER);
        world.plant_as(1, "fake-slack", kind, body, sha).await;
        let total = world.total();
        assert_eq!(
            world.list(&human(MEMBER), world.topic).await,
            Err(ConnectorScopeError::Unavailable),
            "{label}: read"
        );
        assert_eq!(
            world
                .grant(&owner, world.slack_request(1, "C0ABCDEFGH"))
                .await,
            Err(ConnectorScopeError::Unavailable),
            "{label}: grant"
        );
        assert!(
            PermittedChannelScopes::load(world.store.as_ref(), world.store.as_ref(), world.topic)
                .await
                .is_err(),
            "{label}: load"
        );
        assert_eq!(world.total(), total, "{label}: nothing written");
    }
}

#[tokio::test]
async fn a_slack_grant_of_a_connection_that_is_now_another_kind_reads_as_not_configured() {
    let world = World::new().await;
    world
        .grant(&human(OWNER), world.slack_request(1, "C0ABCDEFGH"))
        .await
        .unwrap();
    let web_only = ConnectorsConfig::parse(
        r#"{ "version": 4, "basis": "fixture", "connections": [
          { "id": "fake-slack", "kind": "web", "label": "Now web", "boundary": "public_web",
            "network": "public", "auth": {"scheme": "none"},
            "origins": ["http://connector-fake:8090"] } ] }"#,
    )
    .unwrap();
    let read = read_connector_scopes(
        world.store.as_ref(),
        world.store.as_ref(),
        world.store.as_ref(),
        &web_only,
        &human(MEMBER),
        world.topic,
    )
    .await
    .unwrap();
    assert_eq!(
        read.scopes,
        vec![ConnectorScopeWire {
            source: "fake-slack".into(),
            boundary: "Not configured".into(),
            allowed: "Channel C0ABCDEFGH".into(),
        }]
    );
}

#[tokio::test]
async fn permitted_channels_follow_the_active_grants_of_the_connection_exactly() {
    let world = World::new().await;
    let owner = human(OWNER);
    let permitted = || async {
        PermittedChannelScopes::load(world.store.as_ref(), world.store.as_ref(), world.topic)
            .await
            .expect("load")
    };
    let (none, version) = permitted().await;
    assert_eq!(version, 0);
    assert!(!none.permits("fake-slack", "C0ABCDEFGH"));
    assert_eq!(none.grant_for("fake-slack", "C0ABCDEFGH"), None);

    world
        .grant(&owner, world.slack_request(1, "C0ABCDEFGH"))
        .await
        .unwrap();
    world
        .grant(&owner, world.slack_request(2, "G0ABCDEFGH"))
        .await
        .unwrap();
    // Web and Git grants of the same stream are not channels.
    world.grant(&owner, world.request(3, "/")).await.unwrap();
    world
        .grant(&owner, world.git_request(4, "team/handbook", "/"))
        .await
        .unwrap();
    let (loaded, version) = permitted().await;
    assert_eq!(version, 4);
    assert!(loaded.permits("fake-slack", "C0ABCDEFGH"));
    assert!(loaded.permits("fake-slack", "G0ABCDEFGH"));
    // Exact id, exact connection: nothing else is permitted.
    for (connection, channel) in [
        ("fake-slack", "C0ABCDEFGI"),
        ("fake-slack", "c0abcdefgh"),
        ("fake-slack", "D0ABCDEFGH"),
        ("fake-slack", "C0ABCDEFGH "),
        ("fake-slack", "*"),
        ("fake-slack", ""),
        ("fake-other", "C0ABCDEFGH"),
        ("fake-docs", "C0ABCDEFGH"),
        ("fake-git", "C0ABCDEFGH"),
    ] {
        assert!(
            !loaded.permits(connection, channel),
            "{connection} {channel:?}"
        );
    }
    let first = loaded.grant_for("fake-slack", "C0ABCDEFGH").unwrap();
    let second = loaded.grant_for("fake-slack", "G0ABCDEFGH").unwrap();
    assert_ne!(first, second);
    assert_eq!(loaded.grants("fake-slack").len(), 2);
    assert!(loaded.grants("fake-docs").is_empty());

    // A revoked grant stops permitting, and a regrant is a new grant id.
    world
        .revoke(&owner, world.slack_request(5, "C0ABCDEFGH"))
        .await
        .unwrap();
    let (loaded, version) = permitted().await;
    assert_eq!(version, 5);
    assert!(!loaded.permits("fake-slack", "C0ABCDEFGH"));
    assert!(loaded.permits("fake-slack", "G0ABCDEFGH"));
    world
        .grant(&owner, world.slack_request(6, "C0ABCDEFGH"))
        .await
        .unwrap();
    let (loaded, _) = permitted().await;
    assert_ne!(loaded.grant_for("fake-slack", "C0ABCDEFGH"), Some(first));
    assert!(loaded.grant_for("fake-slack", "C0ABCDEFGH").is_some());
}
