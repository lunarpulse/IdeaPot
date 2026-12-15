// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Connector scope grants: the web scope, the stream id, the fold, the
//! decisions and the notification verdicts.
use ideapot_domain::{
    access::{notification_decision, notification_topic, NotificationDecision, TopicAccessFacts},
    agreement::{decision_stream_id, official_stream_id},
    canonicalize,
    concept::concept_stream_id,
    connector::*,
    delivery::delivery_stream_id,
    execution::execution_stream_id,
    sharing_policy::{topic_policy_stream_id, workspace_policy_stream_id},
    source::ConnectorKind,
    topic::ContentRef,
    DomainEvent,
};
use ideapot_kernel::blob::ContentDigest;
use ideapot_kernel::Uuid;
use std::collections::BTreeSet;

const ORIGIN: &str = "http://connector-fake:8090";

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn content(n: u128) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version: 1,
    }
}

fn scope(origin: &str, prefix: &str) -> WebScope {
    WebScope::new(origin, Some(prefix)).expect("a valid scope")
}

fn grant(topic: u128, grant_id: u128, connection: &str, scope: &WebScope) -> GrantConnectorScope {
    GrantConnectorScope {
        topic_id: id(topic),
        grant_id: id(grant_id),
        connection: connection.to_owned(),
        kind: ConnectorKind::Web,
        scope: content(grant_id + 1_000),
        scope_sha256: scope.digest(),
        granted_by: id(9),
    }
}

fn revoke(topic: u128, connection: &str, scope: &WebScope) -> RevokeConnectorScope {
    RevokeConnectorScope {
        topic_id: id(topic),
        connection: connection.to_owned(),
        scope_sha256: scope.digest(),
        revoked_by: id(9),
    }
}

fn granted(topic: u128, grant_id: u128, connection: &str, scope: &WebScope) -> ConnectorScopeEvent {
    match decide_grant(
        &ConnectorScopeState::new(id(topic)),
        grant(topic, grant_id, connection, scope),
    ) {
        Ok(GrantDecision::Granted(event)) => event,
        other => panic!("expected a grant, got {other:?}"),
    }
}

fn revoked(topic: u128, grant_id: u128) -> ConnectorScopeEvent {
    ConnectorScopeEvent::ConnectorScopeRevoked(ConnectorScopeRevoked {
        topic_id: id(topic),
        grant_id: id(grant_id),
        revoked_by: id(9),
    })
}

#[test]
fn permits_follows_origin_and_segment_boundaries_case_sensitively() {
    let scoped = scope(ORIGIN, "/docs/scoped/");
    let bare = scope(ORIGIN, "/docs");
    let root = WebScope::new(ORIGIN, None).unwrap();
    // (scope, origin, path, permitted)
    let cases: &[(&WebScope, &str, &str, bool)] = &[
        // A prefix ending in `/` covers the directory and everything below.
        (&scoped, ORIGIN, "/docs/scoped/", true),
        (&scoped, ORIGIN, "/docs/scoped/a.md", true),
        (&scoped, ORIGIN, "/docs/scoped/deep/er/a.md", true),
        (&scoped, ORIGIN, "/docs/scoped/a%20b.md", true),
        // The directory without its slash, a sibling and a longer name are out.
        (&scoped, ORIGIN, "/docs/scoped", false),
        (&scoped, ORIGIN, "/docs/scopedX/a.md", false),
        (&scoped, ORIGIN, "/docs/other.md", false),
        (&scoped, ORIGIN, "/docs/", false),
        (&scoped, ORIGIN, "/", false),
        (&scoped, ORIGIN, "", false),
        // Case matters in the path.
        (&scoped, ORIGIN, "/Docs/scoped/a.md", false),
        (&scoped, ORIGIN, "/docs/Scoped/a.md", false),
        // An encoded dot or separator never passes a non-root prefix.
        (&scoped, ORIGIN, "/docs/scoped/%2E%2E/x", false),
        (&scoped, ORIGIN, "/docs/scoped/%2e%2e/x", false),
        (&scoped, ORIGIN, "/docs/scoped/..%2fx", false),
        (&scoped, ORIGIN, "/docs/scoped/a%2Fb", false),
        (&scoped, ORIGIN, "/docs/scoped/a%5Cb", false),
        (&scoped, ORIGIN, "/docs/scoped/a%5cb", false),
        (&scoped, ORIGIN, "/docs/scoped/a%2", true),
        // A prefix without a trailing slash matches whole segments only.
        (&bare, ORIGIN, "/docs", true),
        (&bare, ORIGIN, "/docs/", true),
        (&bare, ORIGIN, "/docs/a.md", true),
        (&bare, ORIGIN, "/docsx", false),
        (&bare, ORIGIN, "/docs.md", false),
        (&bare, ORIGIN, "/doc", false),
        (&bare, ORIGIN, "/docs%2Fa", false),
        // The root prefix covers the whole origin.
        (&root, ORIGIN, "/", true),
        (&root, ORIGIN, "/anything/at/all", true),
        // The origin is exact: scheme, host and port.
        (
            &scoped,
            "https://connector-fake:8090",
            "/docs/scoped/a.md",
            false,
        ),
        (
            &scoped,
            "http://connector-fake:8091",
            "/docs/scoped/a.md",
            false,
        ),
        (&scoped, "http://connector-fake", "/docs/scoped/a.md", false),
        (&scoped, "http://other:8090", "/docs/scoped/a.md", false),
        (&root, "http://connector-fake:8091", "/", false),
    ];
    for (candidate, origin, path, expected) in cases {
        assert_eq!(
            candidate.permits(origin, path),
            *expected,
            "{} + {origin}{path}",
            candidate.path_prefix()
        );
    }
}

#[test]
fn a_scope_body_round_trips_and_digests_its_exact_bytes() {
    let scoped = scope(ORIGIN, "/docs/scoped/");
    assert_eq!(
        scoped.to_body(),
        "web-scope-v1\nhttp://connector-fake:8090\n/docs/scoped/"
    );
    assert_eq!(WebScope::parse_body(&scoped.to_body()), Ok(scoped.clone()));
    // The digest is over the UTF-8 body bytes, nothing else.
    assert_eq!(
        scoped.digest(),
        ContentDigest::of(b"web-scope-v1\nhttp://connector-fake:8090\n/docs/scoped/")
    );
    // No prefix means `/`; the origin is written normalized.
    let root = WebScope::new("HTTPS://Docs.Example.com:443/", None).unwrap();
    assert_eq!(root.origin(), "https://docs.example.com");
    assert_eq!(root.path_prefix(), "/");
    assert_eq!(root.to_body(), "web-scope-v1\nhttps://docs.example.com\n/");
    assert_eq!(WebScope::parse_body(&root.to_body()), Ok(root));
    assert_ne!(scoped.digest(), scope(ORIGIN, "/docs/scoped").digest());
}

#[test]
fn stored_bodies_that_are_not_exactly_canonical_are_refused() {
    for body in [
        "",
        "web-scope-v1",
        "web-scope-v1\nhttp://connector-fake:8090",
        "web-scope-v1\nhttp://connector-fake:8090\n/docs/\n",
        "web-scope-v1\nhttp://connector-fake:8090\n/docs/\nextra",
        "web-scope-v2\nhttp://connector-fake:8090\n/docs/",
        "git-scope-v1\nhttp://connector-fake:8090\n/docs/",
        // A readable origin that is not the canonical text.
        "web-scope-v1\nHTTP://connector-fake:8090\n/docs/",
        "web-scope-v1\nhttp://connector-fake:8090/\n/docs/",
        "web-scope-v1\nhttp://connector-fake:80\n/docs/",
        "web-scope-v1\nhttp://connector-fake:8090/docs\n/docs/",
        // A prefix the grant path would have refused.
        "web-scope-v1\nhttp://connector-fake:8090\n",
        "web-scope-v1\nhttp://connector-fake:8090\ndocs",
        "web-scope-v1\nhttp://connector-fake:8090\n/a/../b",
        "web-scope-v1\nhttp://connector-fake:8090\n/a%2Fb",
        "web-scope-v1\r\nhttp://connector-fake:8090\r\n/",
    ] {
        assert_eq!(
            WebScope::parse_body(body),
            Err(WebScopeError::Body),
            "{body:?}"
        );
    }
}

#[test]
fn prefixes_and_origins_the_grant_command_refuses_are_named() {
    let long = format!("/{}", "a".repeat(MAX_PATH_PREFIX_CHARS));
    let longest = format!("/{}", "a".repeat(MAX_PATH_PREFIX_CHARS - 1));
    assert!(WebScope::new(ORIGIN, Some(&longest)).is_ok());
    let prefixes: &[(&str, WebScopeError)] = &[
        ("", WebScopeError::PrefixNotAbsolute),
        ("docs", WebScopeError::PrefixNotAbsolute),
        ("http://x/", WebScopeError::PrefixNotAbsolute),
        (&long, WebScopeError::PrefixTooLong),
        ("/a%2Fb", WebScopeError::PrefixCharacters),
        ("/a%", WebScopeError::PrefixCharacters),
        ("/a?b", WebScopeError::PrefixCharacters),
        ("/a#b", WebScopeError::PrefixCharacters),
        ("/a\\b", WebScopeError::PrefixCharacters),
        ("/a b", WebScopeError::PrefixCharacters),
        ("/a\tb", WebScopeError::PrefixCharacters),
        ("/a\u{7f}b", WebScopeError::PrefixCharacters),
        ("/a\u{3000}b", WebScopeError::PrefixCharacters),
        ("/a//b", WebScopeError::PrefixSegments),
        ("//", WebScopeError::PrefixSegments),
        ("/./a", WebScopeError::PrefixSegments),
        ("/a/.", WebScopeError::PrefixSegments),
        ("/a/../b", WebScopeError::PrefixSegments),
        ("/..", WebScopeError::PrefixSegments),
    ];
    for (prefix, error) in prefixes {
        assert_eq!(
            WebScope::new(ORIGIN, Some(prefix)),
            Err(*error),
            "{prefix:?}"
        );
    }
    // Dots inside a segment name are not dot segments.
    for prefix in ["/.hidden/", "/a.b/", "/...", "/a..b"] {
        assert!(WebScope::new(ORIGIN, Some(prefix)).is_ok(), "{prefix:?}");
    }
    for origin in [
        "",
        "connector-fake:8090",
        "ftp://connector-fake",
        "http://connector-fake:8090/docs",
        "http://connector-fake:8090?x=1",
        "http://connector-fake:8090#a",
        "http://user@connector-fake:8090",
        "http://127.0.0.1:8090",
        "http://127.1",
        "http://0x7f.0x1",
        "http://[::1]:8090",
        "http://connector-fake:0",
        "http://connector-fake:65536",
        "http://connector-fake:",
        "http://connector-fake:80a",
        "http://connector fake",
        "http://-fake.example.com",
        "http://fake_.example.com",
        "http://\u{e9}.example.com",
    ] {
        assert_eq!(
            WebScope::new(origin, None),
            Err(WebScopeError::Origin),
            "{origin:?}"
        );
    }
}

/// The list `connectors_config` of the application tests against too.
#[test]
fn origin_normalization_matches_the_shared_vectors() {
    for (input, expected) in WEB_ORIGIN_VECTORS {
        assert_eq!(
            normalize_web_origin(input).as_deref(),
            *expected,
            "{input:?}"
        );
    }
}

#[test]
fn the_fold_keeps_active_grants_and_finds_them_by_connection_and_digest() {
    let docs = scope(ORIGIN, "/docs/");
    let other = scope(ORIGIN, "/other/");
    let mut state = ConnectorScopeState::new(id(1));
    assert_eq!(state.active_count(), 0);
    assert!(state.active_with("fake-docs", &docs.digest()).is_none());

    state.apply(&granted(1, 20, "fake-docs", &docs)).unwrap();
    state.apply(&granted(1, 10, "fake-docs", &other)).unwrap();
    state.apply(&granted(1, 30, "fake-public", &docs)).unwrap();
    assert_eq!(state.active_count(), 3);
    // Grant-id order, not insertion order.
    let order: Vec<Uuid> = state.active().map(|grant| grant.grant_id).collect();
    assert_eq!(order, [id(10), id(20), id(30)]);
    let found = state.active_with("fake-docs", &docs.digest()).unwrap();
    assert_eq!(found.grant_id, id(20));
    assert_eq!(found.scope, content(1_020));
    assert_eq!(found.kind, ConnectorKind::Web);
    // The connection is part of the identity.
    assert_eq!(
        state
            .active_with("fake-public", &docs.digest())
            .unwrap()
            .grant_id,
        id(30)
    );
    assert!(state.active_with("fake-auth", &docs.digest()).is_none());

    state.apply(&revoked(1, 20)).unwrap();
    assert_eq!(state.active_count(), 2);
    assert!(state.grant(id(20)).is_none());
    assert!(state.active_with("fake-docs", &docs.digest()).is_none());
    // The same scope can be allowed again under a new grant id.
    state.apply(&granted(1, 40, "fake-docs", &docs)).unwrap();
    assert_eq!(
        state
            .active_with("fake-docs", &docs.digest())
            .unwrap()
            .grant_id,
        id(40)
    );
}

#[test]
fn the_fold_detects_contradictions_and_keeps_its_state_when_it_does() {
    let docs = scope(ORIGIN, "/docs/");
    let mut state = ConnectorScopeState::new(id(1));
    state.apply(&granted(1, 20, "fake-docs", &docs)).unwrap();
    let before = state.clone();

    // Another topic's event in this topic's stream.
    assert_eq!(
        state.apply(&granted(2, 21, "fake-docs", &docs)),
        Err(ScopeContradiction::WrongTopic)
    );
    assert_eq!(
        state.apply(&revoked(2, 20)),
        Err(ScopeContradiction::WrongTopic)
    );
    // The same grant id twice.
    assert_eq!(
        state.apply(&granted(1, 20, "fake-docs", &scope(ORIGIN, "/b/"))),
        Err(ScopeContradiction::GrantReused)
    );
    // A grant that never existed.
    assert_eq!(
        state.apply(&revoked(1, 99)),
        Err(ScopeContradiction::UnknownGrant)
    );
    assert_eq!(state, before);

    // A revoked grant cannot be revoked again, nor its id granted again.
    state.apply(&revoked(1, 20)).unwrap();
    assert_eq!(
        state.apply(&revoked(1, 20)),
        Err(ScopeContradiction::UnknownGrant)
    );
    assert_eq!(
        state.apply(&granted(1, 20, "fake-docs", &docs)),
        Err(ScopeContradiction::GrantReused)
    );
    assert_eq!(state.active_count(), 0);
}

#[test]
fn apply_domain_folds_scope_events_and_ignores_every_other_event() {
    let docs = scope(ORIGIN, "/docs/");
    let mut state = ConnectorScopeState::new(id(1));
    let other = DomainEvent::SharingAdminRevoked(ideapot_domain::SharingAdminRevoked {
        account: id(7),
        revoked_by: id(8),
    });
    state.apply_domain(&other).unwrap();
    assert_eq!(state.active_count(), 0);
    state
        .apply_domain(&DomainEvent::ConnectorScope(granted(
            1,
            20,
            "fake-docs",
            &docs,
        )))
        .unwrap();
    assert_eq!(state.active_count(), 1);
    assert_eq!(
        state.apply_domain(&DomainEvent::ConnectorScope(revoked(1, 99))),
        Err(ScopeContradiction::UnknownGrant)
    );
}

#[test]
fn deciding_a_grant_records_once_and_refuses_the_65th_scope() {
    let docs = scope(ORIGIN, "/docs/");
    let mut state = ConnectorScopeState::new(id(1));

    let Ok(GrantDecision::Granted(event)) = decide_grant(&state, grant(1, 20, "fake-docs", &docs))
    else {
        panic!("a first grant is recorded");
    };
    let ConnectorScopeEvent::ConnectorScopeGranted(recorded) = &event else {
        panic!("a grant event");
    };
    assert_eq!(
        (
            recorded.topic_id,
            recorded.grant_id,
            recorded.connection.as_str(),
            recorded.kind,
            recorded.scope.clone(),
            recorded.scope_sha256,
            recorded.granted_by
        ),
        (
            id(1),
            id(20),
            "fake-docs",
            ConnectorKind::Web,
            content(1_020),
            docs.digest(),
            id(9)
        )
    );
    state.apply(&event).unwrap();

    // The same scope again records nothing and names the active grant, even
    // under a different fresh id.
    assert_eq!(
        decide_grant(&state, grant(1, 21, "fake-docs", &docs)),
        Ok(GrantDecision::AlreadyGranted { grant_id: id(20) })
    );
    // Another connection or another prefix is a new scope.
    assert!(matches!(
        decide_grant(&state, grant(1, 21, "fake-public", &docs)),
        Ok(GrantDecision::Granted(_))
    ));
    assert!(matches!(
        decide_grant(&state, grant(1, 21, "fake-docs", &scope(ORIGIN, "/docs"))),
        Ok(GrantDecision::Granted(_))
    ));
    // Another topic, a reused grant id.
    assert_eq!(
        decide_grant(&state, grant(2, 21, "fake-public", &docs)),
        Err(ScopeRefusal::WrongTopic)
    );
    assert_eq!(
        decide_grant(&state, grant(1, 20, "fake-public", &docs)),
        Err(ScopeRefusal::GrantIdReused)
    );

    // Fill to the limit with distinct prefixes.
    for n in 1..MAX_ACTIVE_SCOPES {
        let prefix = format!("/p{n}/");
        let next = scope(ORIGIN, &prefix);
        let event = match decide_grant(&state, grant(1, 100 + n as u128, "fake-docs", &next)) {
            Ok(GrantDecision::Granted(event)) => event,
            other => panic!("grant {n}: {other:?}"),
        };
        state.apply(&event).unwrap();
    }
    assert_eq!(state.active_count(), MAX_ACTIVE_SCOPES);
    let extra = scope(ORIGIN, "/one-too-many/");
    assert_eq!(
        decide_grant(&state, grant(1, 900, "fake-docs", &extra)),
        Err(ScopeRefusal::LimitReached)
    );
    // An already active scope is still answered at the limit.
    assert_eq!(
        decide_grant(&state, grant(1, 901, "fake-docs", &docs)),
        Ok(GrantDecision::AlreadyGranted { grant_id: id(20) })
    );
    // A revocation frees one place.
    let event = decide_revoke(&state, revoke(1, "fake-docs", &docs)).unwrap();
    state.apply(&event).unwrap();
    assert!(matches!(
        decide_grant(&state, grant(1, 900, "fake-docs", &extra)),
        Ok(GrantDecision::Granted(_))
    ));
}

#[test]
fn deciding_a_revoke_names_the_active_grant_or_refuses() {
    let docs = scope(ORIGIN, "/docs/");
    let mut state = ConnectorScopeState::new(id(1));
    assert_eq!(
        decide_revoke(&state, revoke(1, "fake-docs", &docs)),
        Err(ScopeRefusal::NoActiveScope)
    );
    state.apply(&granted(1, 20, "fake-docs", &docs)).unwrap();
    assert_eq!(
        decide_revoke(&state, revoke(1, "fake-public", &docs)),
        Err(ScopeRefusal::NoActiveScope)
    );
    assert_eq!(
        decide_revoke(&state, revoke(1, "fake-docs", &scope(ORIGIN, "/docs"))),
        Err(ScopeRefusal::NoActiveScope)
    );
    assert_eq!(
        decide_revoke(&state, revoke(2, "fake-docs", &docs)),
        Err(ScopeRefusal::WrongTopic)
    );
    let event = decide_revoke(&state, revoke(1, "fake-docs", &docs)).unwrap();
    assert_eq!(event, revoked(1, 20));
    state.apply(&event).unwrap();
    // Revoked once: nothing left to revoke.
    assert_eq!(
        decide_revoke(&state, revoke(1, "fake-docs", &docs)),
        Err(ScopeRefusal::NoActiveScope)
    );
}

#[test]
fn scope_streams_are_deterministic_and_distinct_from_every_reserved_stream() {
    for n in 0..64u128 {
        let topic = id(n);
        let stream = connector_scope_stream_id(topic);
        assert_eq!(stream, connector_scope_stream_id(topic));
        for other in [
            topic,
            workspace_policy_stream_id(),
            topic_policy_stream_id(topic),
            delivery_stream_id(topic),
            concept_stream_id(topic),
            execution_stream_id(topic),
            decision_stream_id(topic),
            official_stream_id(topic),
        ] {
            assert_ne!(stream, other, "topic {n}");
        }
        assert_ne!(stream, connector_scope_stream_id(id(n + 1)));
    }
    // The namespace is its own: the v5 id is exactly the hash under it.
    assert_eq!(
        connector_scope_stream_id(id(1)),
        Uuid::new_v5(&CONNECTOR_SCOPE_NAMESPACE, id(1).as_bytes())
    );
}

#[test]
fn scope_events_notify_current_members_of_that_topic_only() {
    let docs = scope(ORIGIN, "/docs/");
    let facts = |topic: u128, members: &[u128]| TopicAccessFacts {
        topic_id: id(topic),
        members: members.iter().copied().map(id).collect::<BTreeSet<_>>(),
        related: BTreeSet::new(),
        version: 1,
    };
    let events = [
        DomainEvent::ConnectorScope(granted(1, 20, "fake-docs", &docs)),
        DomainEvent::ConnectorScope(revoked(1, 20)),
    ];
    for event in &events {
        assert_eq!(notification_topic(event), Some(id(1)));
        let members = facts(1, &[2, 3]);
        // Members hear it as a plain topic change.
        for member in [2, 3] {
            assert_eq!(
                notification_decision(id(member), event, &members, &[], &[], None),
                NotificationDecision::Topic
            );
        }
        // A person who was never a member, or was removed, hears nothing.
        for outsider in [4, 9] {
            assert_eq!(
                notification_decision(id(outsider), event, &members, &[], &[], None),
                NotificationDecision::None
            );
        }
        // Facts of another topic never judge this topic's event.
        let other = facts(2, &[2, 3]);
        assert_eq!(
            notification_decision(id(2), event, &other, &[], &[], None),
            NotificationDecision::None
        );
    }
}

#[test]
fn the_two_events_nest_under_one_name_and_differ_by_event_type() {
    let docs = scope(ORIGIN, "/docs/");
    let granted = DomainEvent::ConnectorScope(granted(1, 20, "fake-docs", &docs));
    let revoked = DomainEvent::ConnectorScope(revoked(1, 20));
    let contains = |haystack: &[u8], needle: &str| {
        haystack
            .windows(needle.len())
            .any(|window| window == needle.as_bytes())
    };
    let granted_bytes = canonicalize(&granted);
    let revoked_bytes = canonicalize(&revoked);
    assert!(contains(granted_bytes.as_bytes(), "ConnectorScope"));
    assert!(contains(granted_bytes.as_bytes(), "ConnectorScopeGranted"));
    assert!(contains(revoked_bytes.as_bytes(), "ConnectorScope"));
    assert!(contains(revoked_bytes.as_bytes(), "ConnectorScopeRevoked"));
    assert!(!contains(revoked_bytes.as_bytes(), "ConnectorScopeGranted"));
    assert_ne!(granted_bytes.as_bytes(), revoked_bytes.as_bytes());
}

#[test]
fn a_unicode_prefix_permits_its_percent_encoded_request_path() {
    let scope = WebScope::new(ORIGIN, Some("/자료/")).unwrap();
    // The prefix stays as entered.
    assert_eq!(scope.path_prefix(), "/자료/");
    let encoded = "/%EC%9E%90%EB%A3%8C/";
    // The exact granted address, a document under it, a lowercase spelling.
    assert!(scope.permits(ORIGIN, encoded));
    assert!(scope.permits(ORIGIN, "/%EC%9E%90%EB%A3%8C/x.md"));
    assert!(scope.permits(ORIGIN, "/%ec%9e%90%eb%a3%8c/x.md"));
    // Siblings: another directory with the same lead, another file name.
    assert!(!scope.permits(ORIGIN, "/%EC%9E%90%EB%A3%8C2/x.md"));
    assert!(!scope.permits(ORIGIN, "/%EC%9E%90%EB%A3%8Cx"));
    assert!(!scope.permits(ORIGIN, "/%EC%9E%90/x.md"));
    // Encoded dots and separators are refused before anything is decoded.
    assert!(!scope.permits(ORIGIN, "/%EC%9E%90%EB%A3%8C/%2e%2e/x"));
    assert!(!scope.permits(ORIGIN, "/%EC%9E%90%EB%A3%8C%2Fx"));
    assert!(!scope.permits(ORIGIN, "/%EC%9E%90%EB%A3%8C%5Cx"));
    // Invalid UTF-8 and encoded control characters are not permitted.
    let ascii = WebScope::new(ORIGIN, Some("/a/")).unwrap();
    assert!(ascii.permits(ORIGIN, "/a/%41"));
    assert!(!ascii.permits(ORIGIN, "/a/%FF"));
    assert!(!ascii.permits(ORIGIN, "/a/%00"));
    assert!(!ascii.permits(ORIGIN, "/a/%0A"));
    // A prefix without a trailing slash matches whole segments only.
    let bare = WebScope::new(ORIGIN, Some("/자료")).unwrap();
    assert!(bare.permits(ORIGIN, "/%EC%9E%90%EB%A3%8C"));
    assert!(bare.permits(ORIGIN, "/%EC%9E%90%EB%A3%8C/x"));
    assert!(!bare.permits(ORIGIN, "/%EC%9E%90%EB%A3%8Cx"));
}

#[test]
fn a_git_scope_permits_by_exact_repository_and_path_prefix_boundaries() {
    let docs = GitScope::new("team/handbook", Some("/docs/")).unwrap();
    let bare = GitScope::new("team/handbook", Some("/docs")).unwrap();
    let root = GitScope::new("team/handbook", None).unwrap();
    // (scope, repository, path, permitted)
    let cases: &[(&GitScope, &str, &str, bool)] = &[
        (&docs, "team/handbook", "docs/guide.md", true),
        (&docs, "team/handbook", "docs/deep/er/guide.md", true),
        // The directory is not a file inside it, and siblings are out.
        (&docs, "team/handbook", "docs", false),
        (&docs, "team/handbook", "docsX/a.md", false),
        (&docs, "team/handbook", "other/guide.md", false),
        (&docs, "team/handbook", "secret/keys.md", false),
        // A prefix without its slash matches whole segments only.
        (&bare, "team/handbook", "docs", true),
        (&bare, "team/handbook", "docs/a.md", true),
        (&bare, "team/handbook", "docsX/a.md", false),
        (&root, "team/handbook", "anything/at/all.md", true),
        // The repository is exact, case included.
        (&docs, "team/other", "docs/guide.md", false),
        (&docs, "Team/handbook", "docs/guide.md", false),
        (&docs, "team/Handbook", "docs/guide.md", false),
        (&docs, "team/handbook2", "docs/guide.md", false),
        (&docs, "", "docs/guide.md", false),
        // Case matters in the path.
        (&docs, "team/handbook", "Docs/guide.md", false),
        // Paths that break the syntax are never permitted, not even by `/`.
        (&root, "team/handbook", "", false),
        (&root, "team/handbook", "/docs/guide.md", false),
        (&root, "team/handbook", "docs/", false),
        (&docs, "team/handbook", "docs//guide.md", false),
        (&docs, "team/handbook", "docs/../secret/keys.md", false),
        (&docs, "team/handbook", "docs/./guide.md", false),
        (&docs, "team/handbook", "docs/%2e%2e/secret/keys.md", false),
        (&docs, "team/handbook", "docs/a%2Fb.md", false),
        (&docs, "team/handbook", "docs\\x.md", false),
        (&docs, "team/handbook", "docs/a?x=1", false),
        (&docs, "team/handbook", "docs/a#b", false),
        (&docs, "team/handbook", "docs/a:b", false),
        (&docs, "team/handbook", "docs/a b.md", false),
        (&docs, "team/handbook", "docs/a\u{0}.md", false),
    ];
    for (scope, repository, path, permitted) in cases {
        assert_eq!(
            scope.permits(repository, path),
            *permitted,
            "{} {repository:?} {path:?}",
            scope.to_body().escape_debug()
        );
    }
}

#[test]
fn the_shared_prefix_rule_is_the_web_rule() {
    let cases = [
        ("/", "/anything", true),
        ("/docs/", "/docs/a", true),
        ("/docs/", "/docs", false),
        ("/docs", "/docs", true),
        ("/docs", "/docs/a", true),
        ("/docs", "/docsX", false),
        ("/docs/scoped/", "/docs/scopedX/a", false),
    ];
    for (prefix, path, permitted) in cases {
        assert_eq!(
            path_prefix_permits(prefix, path),
            permitted,
            "{prefix} {path}"
        );
    }
}

#[test]
fn git_repositories_are_two_exact_segments() {
    for valid in [
        "team/handbook",
        "a/b",
        "Team_1/hand.book-2",
        "a/.github",
        "a/..x",
        &format!("{0}/{0}", "a".repeat(100)),
    ] {
        assert!(git_repository_is_valid(valid), "{valid}");
    }
    for invalid in [
        "",
        "team",
        "team/",
        "/handbook",
        "team//handbook",
        "team/handbook/extra",
        "./handbook",
        "team/.",
        "../handbook",
        "team/..",
        "te am/handbook",
        "team/hand%62ook",
        "team/hand:book",
        "team/händ",
        "team\\handbook",
        &format!("{}/b", "a".repeat(101)),
        &format!("a/{}", "b".repeat(101)),
    ] {
        assert!(!git_repository_is_valid(invalid), "{invalid}");
        assert_eq!(
            GitScope::new(invalid, None),
            Err(GitScopeError::Repository),
            "{invalid}"
        );
    }
}

#[test]
fn git_paths_refuse_every_bypass_shape() {
    for valid in [
        "a.md",
        "docs/guide.md",
        "docs/a+b/한글.md",
        "docs/.hidden/a.md",
        "a..b/c",
    ] {
        assert!(git_path_is_valid(valid), "{valid}");
    }
    let longest = "a".repeat(MAX_GIT_PATH_CHARS);
    assert!(git_path_is_valid(&longest));
    assert!(!git_path_is_valid(&format!("{longest}a")));
    for invalid in [
        "",
        "/docs/a.md",
        "docs/a.md/",
        "docs//a.md",
        "docs/./a.md",
        "docs/../a.md",
        "..",
        ".",
        "docs\\a.md",
        "docs/%2e%2e/a.md",
        "docs/a%20b.md",
        "docs/a?.md",
        "docs/a#.md",
        "docs/a:b.md",
        "docs/a b.md",
        "docs/a\tb.md",
        "docs/a\nb.md",
    ] {
        assert!(!git_path_is_valid(invalid), "{invalid:?}");
    }
}

#[test]
fn a_git_scope_body_round_trips_and_names_what_it_refuses() {
    let scope = GitScope::new("team/handbook", Some("/docs/")).unwrap();
    assert_eq!(scope.repository(), "team/handbook");
    assert_eq!(scope.path_prefix(), "/docs/");
    assert_eq!(scope.to_body(), "git-scope-v1\nteam/handbook\n/docs/");
    assert_eq!(GitScope::parse_body(&scope.to_body()), Ok(scope.clone()));
    assert_eq!(
        scope.digest(),
        ContentDigest::of(b"git-scope-v1\nteam/handbook\n/docs/")
    );
    let root = GitScope::new("team/handbook", None).unwrap();
    assert_eq!(root.to_body(), "git-scope-v1\nteam/handbook\n/");
    assert_ne!(scope.digest(), root.digest());
    // The same text is a different scope than the web scope of its header.
    assert_ne!(
        scope.digest(),
        WebScope::new(ORIGIN, Some("/docs/")).unwrap().digest()
    );

    for body in [
        "",
        "git-scope-v1",
        "git-scope-v1\nteam/handbook",
        "git-scope-v1\nteam/handbook\n/docs/\n",
        "git-scope-v1\nteam/handbook\n/docs/\nextra",
        "git-scope-v2\nteam/handbook\n/docs/",
        "web-scope-v1\nteam/handbook\n/docs/",
        "git-scope-v1\nhandbook\n/docs/",
        "git-scope-v1\nteam/handbook/x\n/docs/",
        "git-scope-v1\nteam/handbook\n",
        "git-scope-v1\nteam/handbook\ndocs",
        "git-scope-v1\nteam/handbook\n/a/../b",
        "git-scope-v1\nteam/handbook\n/a%2Fb",
        "git-scope-v1\nteam/handbook\n/a:b",
        "git-scope-v1\r\nteam/handbook\r\n/",
    ] {
        assert_eq!(
            GitScope::parse_body(body),
            Err(GitScopeError::Body),
            "{body:?}"
        );
    }
    // The Git header is never a web scope.
    assert_eq!(
        WebScope::parse_body("git-scope-v1\nhttp://connector-fake:8090\n/docs/"),
        Err(WebScopeError::Body)
    );
    assert_eq!(
        WebScope::parse_body(&scope.to_body()),
        Err(WebScopeError::Body)
    );
}

#[test]
fn git_prefixes_the_grant_command_refuses_are_named() {
    let long = format!("/{}", "a".repeat(MAX_PATH_PREFIX_CHARS));
    let longest = format!("/{}", "a".repeat(MAX_PATH_PREFIX_CHARS - 1));
    assert!(GitScope::new("a/b", Some(&longest)).is_ok());
    for (prefix, error) in [
        ("docs/", GitScopeError::PrefixNotAbsolute),
        ("", GitScopeError::PrefixNotAbsolute),
        (long.as_str(), GitScopeError::PrefixTooLong),
        ("/a%2Fb", GitScopeError::PrefixCharacters),
        ("/a?b", GitScopeError::PrefixCharacters),
        ("/a#b", GitScopeError::PrefixCharacters),
        ("/a\\b", GitScopeError::PrefixCharacters),
        ("/a:b", GitScopeError::PrefixCharacters),
        ("/a b", GitScopeError::PrefixCharacters),
        ("/a\u{7}b", GitScopeError::PrefixCharacters),
        ("/a//b", GitScopeError::PrefixSegments),
        ("/a/../b", GitScopeError::PrefixSegments),
        ("/./b", GitScopeError::PrefixSegments),
    ] {
        assert_eq!(GitScope::new("a/b", Some(prefix)), Err(error), "{prefix:?}");
    }
}

#[test]
fn a_git_grant_decides_like_any_other_grant_with_the_kind_recorded() {
    let scope = GitScope::new("team/handbook", Some("/docs/")).unwrap();
    let state = ConnectorScopeState::new(id(1));
    let command = GrantConnectorScope {
        topic_id: id(1),
        grant_id: id(2),
        connection: "fake-git".to_owned(),
        kind: ConnectorKind::Git,
        scope: content(3),
        scope_sha256: scope.digest(),
        granted_by: id(4),
    };
    let GrantDecision::Granted(ConnectorScopeEvent::ConnectorScopeGranted(event)) =
        decide_grant(&state, command).unwrap()
    else {
        panic!("a new Git scope is granted");
    };
    assert_eq!(event.kind, ConnectorKind::Git);
    assert_eq!(event.scope_sha256, scope.digest());
}

#[test]
fn a_channel_scope_body_round_trips_and_names_what_it_refuses() {
    let scope = ChannelScope::new("C0ABCDEFGH").unwrap();
    assert_eq!(scope.channel(), "C0ABCDEFGH");
    assert_eq!(scope.to_body(), "channel-scope-v1\nC0ABCDEFGH");
    assert_eq!(
        ChannelScope::parse_body(&scope.to_body()),
        Ok(scope.clone())
    );
    assert_eq!(
        scope.digest(),
        ContentDigest::of(b"channel-scope-v1\nC0ABCDEFGH")
    );
    assert_ne!(
        scope.digest(),
        ChannelScope::new("G0ABCDEFGH").unwrap().digest()
    );

    for body in [
        "",
        "channel-scope-v1",
        "channel-scope-v1\n",
        "channel-scope-v1\nC0ABCDEFGH\n",
        "channel-scope-v1\nC0ABCDEFGH\nextra",
        "channel-scope-v2\nC0ABCDEFGH",
        "web-scope-v1\nC0ABCDEFGH",
        "git-scope-v1\nC0ABCDEFGH",
        "channel-scope-v1\nD0ABCDEFGH",
        "channel-scope-v1\nc0abcdefgh",
        "channel-scope-v1\nC0ABCDEFGH ",
        "channel-scope-v1\r\nC0ABCDEFGH",
        "channel-scope-v1\n*",
    ] {
        assert_eq!(
            ChannelScope::parse_body(body),
            Err(ChannelScopeError::Body),
            "{body:?}"
        );
    }
    // No other kind reads a channel body, and the channel header is never one
    // of theirs.
    assert_eq!(
        WebScope::parse_body(&scope.to_body()),
        Err(WebScopeError::Body)
    );
    assert_eq!(
        GitScope::parse_body(&scope.to_body()),
        Err(GitScopeError::Body)
    );
    assert_eq!(
        GitScope::parse_body("channel-scope-v1\nteam/handbook\n/docs/"),
        Err(GitScopeError::Body)
    );
    assert_eq!(
        WebScope::parse_body("channel-scope-v1\nhttp://connector-fake:8090\n/docs/"),
        Err(WebScopeError::Body)
    );
}

#[test]
fn channel_ids_follow_the_fixed_syntax_and_direct_ids_are_named() {
    let longest = format!("C{}", "A1".repeat(10));
    let shortest = "C".to_owned() + &"A".repeat(8);
    for valid in [
        "C0ABCDEFGH",
        "G0ABCDEFGH",
        longest.as_str(),
        shortest.as_str(),
    ] {
        assert!(slack_channel_id_is_valid(valid), "{valid}");
        assert!(ChannelScope::new(valid).is_ok(), "{valid}");
    }
    let too_long = format!("C{}", "A".repeat(21));
    let too_short = "C".to_owned() + &"A".repeat(7);
    for invalid in [
        "",
        "C",
        "0ABCDEFGH",
        "c0abcdefgh",
        "C0abcdefgh",
        "C0ABCDEFG-",
        "C0ABCDEFG\n",
        "C0ABCDEF\u{FF21}H",
        "C0ABCDEFGH ",
        " C0ABCDEFGH",
        "#general",
        "T0ABCDEFGH",
        too_long.as_str(),
        too_short.as_str(),
    ] {
        assert!(!slack_channel_id_is_valid(invalid), "{invalid:?}");
        assert_eq!(
            ChannelScope::new(invalid),
            Err(ChannelScopeError::Channel),
            "{invalid:?}"
        );
    }
    // A direct-message id is named whatever follows the `D`.
    for direct in ["D0ABCDEFGH", "D", "D0", "Dnot an id"] {
        assert!(slack_channel_id_is_direct(direct), "{direct}");
        assert!(!slack_channel_id_is_valid(direct), "{direct}");
        assert_eq!(
            ChannelScope::new(direct),
            Err(ChannelScopeError::DirectConversation),
            "{direct}"
        );
    }
    assert!(!slack_channel_id_is_direct("C0ABCDEFGH"));
}

#[test]
fn a_channel_scope_permits_exactly_its_own_id() {
    let scope = ChannelScope::new("C0ABCDEFGH").unwrap();
    assert!(scope.permits("C0ABCDEFGH"));
    for other in [
        "C0ABCDEFGI",
        "c0abcdefgh",
        "G0ABCDEFGH",
        "D0ABCDEFGH",
        "C0ABCDEFG",
        "C0ABCDEFGHI",
        "C0ABCDEFGH ",
        "",
        "*",
        "C*",
    ] {
        assert!(!scope.permits(other), "{other:?}");
    }
}

#[test]
fn a_channel_grant_decides_like_any_other_grant_with_the_kind_recorded() {
    let scope = ChannelScope::new("C0ABCDEFGH").unwrap();
    let state = ConnectorScopeState::new(id(1));
    let command = GrantConnectorScope {
        topic_id: id(1),
        grant_id: id(2),
        connection: "fake-slack".to_owned(),
        kind: ConnectorKind::Slack,
        scope: content(3),
        scope_sha256: scope.digest(),
        granted_by: id(4),
    };
    let GrantDecision::Granted(ConnectorScopeEvent::ConnectorScopeGranted(event)) =
        decide_grant(&state, command.clone()).unwrap()
    else {
        panic!("a new channel scope is granted");
    };
    assert_eq!(event.kind, ConnectorKind::Slack);
    assert_eq!(event.scope_sha256, scope.digest());
    // The same channel granted again records nothing; another channel does.
    let mut state = ConnectorScopeState::new(id(1));
    state
        .apply(&ConnectorScopeEvent::ConnectorScopeGranted(event))
        .unwrap();
    assert_eq!(
        decide_grant(&state, command),
        Ok(GrantDecision::AlreadyGranted { grant_id: id(2) })
    );
    let other = ChannelScope::new("C0ABCDEFGI").unwrap();
    assert!(matches!(
        decide_grant(
            &state,
            GrantConnectorScope {
                topic_id: id(1),
                grant_id: id(5),
                connection: "fake-slack".to_owned(),
                kind: ConnectorKind::Slack,
                scope: content(6),
                scope_sha256: other.digest(),
                granted_by: id(4),
            }
        ),
        Ok(GrantDecision::Granted(_))
    ));
    // Revoking names the active grant by connection and digest.
    let revoked = decide_revoke(
        &state,
        RevokeConnectorScope {
            topic_id: id(1),
            connection: "fake-slack".to_owned(),
            scope_sha256: scope.digest(),
            revoked_by: id(4),
        },
    )
    .unwrap();
    assert_eq!(
        revoked,
        ConnectorScopeEvent::ConnectorScopeRevoked(ConnectorScopeRevoked {
            topic_id: id(1),
            grant_id: id(2),
            revoked_by: id(4),
        })
    );
}
