// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Static canonical goldens of the two connector scope events. The adapters'
//! codec tests include the same files. Run with `IDEAPOT_UPDATE_GOLDEN=1` to
//! (re)write them; a plain run only compares.
// Reading and writing the golden files is test-side I/O, not domain logic.
#![allow(clippy::disallowed_methods)]

use ideapot_domain::connector::{
    ChannelScope, ConnectorScopeEvent, ConnectorScopeGranted, ConnectorScopeRevoked, GitScope,
    WebScope,
};
use ideapot_domain::source::ConnectorKind;
use ideapot_domain::topic::ContentRef;
use ideapot_domain::{canonicalize, DomainEvent};
use ideapot_kernel::Uuid;
use std::path::PathBuf;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(format!("{name}.canonical.hex"))
}

fn hex(event: &DomainEvent) -> String {
    canonicalize(event)
        .as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[test]
fn connector_scope_events_have_additive_static_goldens() {
    let scope = WebScope::new("http://connector-fake:8090", Some("/docs/scoped/"))
        .expect("a valid web scope");
    let git_scope = GitScope::new("team/handbook", Some("/docs/")).expect("a valid Git scope");
    let channel_scope = ChannelScope::new("C0ABCDEFGH").expect("a valid channel scope");
    let cases = [
        (
            "connector_scope_granted",
            DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeGranted(
                ConnectorScopeGranted {
                    topic_id: id(1),
                    grant_id: id(2),
                    connection: "fake-docs".to_owned(),
                    kind: ConnectorKind::Web,
                    scope: ContentRef {
                        content_id: id(3),
                        version: 1,
                    },
                    scope_sha256: scope.digest(),
                    granted_by: id(4),
                },
            )),
        ),
        (
            "connector_scope_granted_git",
            DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeGranted(
                ConnectorScopeGranted {
                    topic_id: id(1),
                    grant_id: id(2),
                    connection: "fake-git".to_owned(),
                    kind: ConnectorKind::Git,
                    scope: ContentRef {
                        content_id: id(3),
                        version: 1,
                    },
                    scope_sha256: git_scope.digest(),
                    granted_by: id(4),
                },
            )),
        ),
        (
            "connector_scope_granted_slack_channel",
            DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeGranted(
                ConnectorScopeGranted {
                    topic_id: id(1),
                    grant_id: id(2),
                    connection: "fake-slack".to_owned(),
                    kind: ConnectorKind::Slack,
                    scope: ContentRef {
                        content_id: id(3),
                        version: 1,
                    },
                    scope_sha256: channel_scope.digest(),
                    granted_by: id(4),
                },
            )),
        ),
        (
            "connector_scope_revoked",
            DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeRevoked(
                ConnectorScopeRevoked {
                    topic_id: id(1),
                    grant_id: id(2),
                    revoked_by: id(4),
                },
            )),
        ),
    ];
    let update = std::env::var_os("IDEAPOT_UPDATE_GOLDEN").is_some();
    for (name, event) in cases {
        let rendered = hex(&event);
        if update {
            std::fs::write(path(name), format!("{rendered}\n")).expect("write golden vector");
        }
        let committed = std::fs::read_to_string(path(name)).unwrap_or_else(|error| {
            panic!("missing vector {name} ({error}); run with IDEAPOT_UPDATE_GOLDEN=1")
        });
        assert_eq!(committed.trim(), rendered, "{name}");
    }
}
