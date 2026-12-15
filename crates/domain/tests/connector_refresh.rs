// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The two refresh facts: decode validation, canonical bytes, the fold of a
//! material stream and the notification policy. Run with
//! `IDEAPOT_UPDATE_GOLDEN=1` to (re)write the static goldens; a plain run
//! only compares and a missing file fails with the computed hex.
// Reading and writing the golden files is test-side I/O, not domain logic.
#![allow(clippy::disallowed_methods)]

use ideapot_domain::access::{
    notification_decision, notification_topic, NotificationDecision, TopicAccessFacts,
};
use ideapot_domain::sharing::{ItemShared, ShareState, SharedItem};
use ideapot_domain::source::*;
use ideapot_domain::topic::ContentRef;
use ideapot_domain::{canonicalize, DomainEvent};
use ideapot_kernel::blob::ContentDigest;
use ideapot_kernel::Uuid;
use std::path::PathBuf;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn r(n: u128, version: u64) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version,
    }
}

fn hex(event: &DomainEvent) -> String {
    canonicalize(event)
        .as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(format!("{name}.canonical.hex"))
}

fn observed_source(body: &[u8], marker: u128) -> ConnectorSource {
    ConnectorSource {
        kind: ConnectorKind::Web,
        connection: "fake-docs".into(),
        provider: r(52, 1),
        boundary: SourceBoundary::ConnectionInternal,
        collected_at_micros: 1_700_000_100_000_000,
        version: Some(ConnectorVersion::ContentDigest),
        format: Some(OnlineFormat::PlainText),
        body_sha256: Some(ContentDigest::of(body)),
        issue: None,
        revision: Some(r(marker, 1)),
        grant: None,
        git: None,
        conversation: None,
    }
}

fn observation() -> MaterialUpstreamChanged {
    MaterialUpstreamChanged {
        schema_version: 1,
        material_id: id(9),
        topic_id: id(1),
        observed_by: id(2),
        compared_version: 1,
        body: r(54, 1),
        connector: observed_source(b"newer\n", 53),
        reviewed_at_source: None,
    }
}

fn restoration() -> MaterialAccessRestored {
    MaterialAccessRestored {
        schema_version: 1,
        material_id: id(9),
        topic_id: id(1),
        restored_by: id(2),
    }
}

fn adopted() -> MaterialRevised {
    let mut connector = observed_source(b"newer\n", 57);
    connector.collected_at_micros = 1_700_000_200_000_000;
    MaterialRevised {
        schema_version: 1,
        material_id: id(9),
        topic_id: id(1),
        version: 2,
        body: r(55, 1),
        reason: r(56, 1),
        revised_by: id(2),
        attachment: None,
        connector: Some(connector),
    }
}

fn git_object(digit: char) -> GitObjectId {
    GitObjectId::parse(&digit.to_string().repeat(40)).expect("a valid object id")
}

fn git_source(body: &[u8], commit: char, marker: u128) -> ConnectorSource {
    ConnectorSource {
        kind: ConnectorKind::Git,
        connection: "fake-git".into(),
        provider: r(52, 1),
        boundary: SourceBoundary::ConnectionInternal,
        collected_at_micros: 1_700_000_100_000_000,
        version: Some(ConnectorVersion::GitCommit),
        format: Some(OnlineFormat::Markdown),
        body_sha256: Some(ContentDigest::of(body)),
        issue: None,
        revision: Some(r(marker, 1)),
        grant: Some(id(70)),
        git: Some(GitSource {
            reference: GitReference::Branch(r(61, 1)),
            pin: Some(GitPin {
                commit: git_object(commit),
                blob: git_object('9'),
                committed_at_micros: 1_700_000_050_000_000,
            }),
        }),
        conversation: None,
    }
}

/// A newer commit that changed the document; the reviewed commit is still on
/// the branch, and every Git observation says so.
fn git_observation() -> MaterialUpstreamChanged {
    MaterialUpstreamChanged {
        schema_version: 1,
        material_id: id(9),
        topic_id: id(1),
        observed_by: id(2),
        compared_version: 1,
        body: r(54, 1),
        connector: git_source(b"newer\n", 'b', 63),
        reviewed_at_source: Some(ReviewedAtSource::Reachable),
    }
}

/// The same text as the version in use, found while the reviewed commit is
/// gone from the branch: nothing but the status is new.
fn git_unavailable() -> MaterialUpstreamChanged {
    MaterialUpstreamChanged {
        body: r(66, 1),
        connector: git_source(b"first\n", 'c', 65),
        reviewed_at_source: Some(ReviewedAtSource::Unavailable),
        ..git_observation()
    }
}

fn git_adopted() -> MaterialRevised {
    MaterialRevised {
        schema_version: 1,
        material_id: id(9),
        topic_id: id(1),
        version: 2,
        body: r(55, 1),
        reason: r(56, 1),
        revised_by: id(2),
        attachment: None,
        connector: Some(git_source(b"newer\n", 'b', 67)),
    }
}

#[test]
fn the_refresh_facts_have_exactly_these_static_goldens() {
    let cases = [
        (
            "material_upstream_changed_web",
            DomainEvent::MaterialUpstreamChanged(observation()),
        ),
        (
            "material_access_restored",
            DomainEvent::MaterialAccessRestored(restoration()),
        ),
        (
            "material_revised_web_adopted",
            DomainEvent::MaterialRevised(adopted()),
        ),
        (
            "material_upstream_changed_git",
            DomainEvent::MaterialUpstreamChanged(git_observation()),
        ),
        (
            "material_upstream_changed_git_unavailable",
            DomainEvent::MaterialUpstreamChanged(git_unavailable()),
        ),
        (
            "material_revised_git_adopted",
            DomainEvent::MaterialRevised(git_adopted()),
        ),
    ];
    let update = std::env::var_os("IDEAPOT_UPDATE_GOLDEN").is_some();
    for (name, event) in cases {
        let rendered = hex(&event);
        if update {
            std::fs::write(golden_path(name), format!("{rendered}\n")).expect("write golden");
        }
        let committed = std::fs::read_to_string(golden_path(name)).unwrap_or_else(|error| {
            panic!(
                "missing golden {name} ({error}); computed hex:\n{rendered}\nrun with IDEAPOT_UPDATE_GOLDEN=1"
            )
        });
        assert_eq!(committed.trim(), rendered, "{name}");
    }
}

#[test]
fn canonical_bytes_are_deterministic_and_track_the_observed_marker() {
    let first = hex(&DomainEvent::MaterialUpstreamChanged(observation()));
    assert_eq!(
        first,
        hex(&DomainEvent::MaterialUpstreamChanged(observation()))
    );
    let mut other_marker = observation();
    other_marker.connector.revision = Some(r(58, 1));
    assert_ne!(
        first,
        hex(&DomainEvent::MaterialUpstreamChanged(other_marker))
    );
    let mut other_compared = observation();
    other_compared.compared_version = 2;
    assert_ne!(
        first,
        hex(&DomainEvent::MaterialUpstreamChanged(other_compared))
    );
    let restored = hex(&DomainEvent::MaterialAccessRestored(restoration()));
    let mut other_restorer = restoration();
    other_restorer.restored_by = id(3);
    assert_ne!(
        restored,
        hex(&DomainEvent::MaterialAccessRestored(other_restorer))
    );
}

#[test]
fn stored_facts_decode_to_the_same_events() {
    let observed = observation();
    let json = serde_json::to_string(&observed).unwrap();
    assert_eq!(
        serde_json::from_str::<MaterialUpstreamChanged>(&json).unwrap(),
        observed
    );
    let restored = restoration();
    let json = serde_json::to_string(&restored).unwrap();
    assert_eq!(
        serde_json::from_str::<MaterialAccessRestored>(&json).unwrap(),
        restored
    );
    let adopted = adopted();
    let json = serde_json::to_string(&adopted).unwrap();
    assert_eq!(
        serde_json::from_str::<MaterialRevised>(&json).unwrap(),
        adopted
    );
}

#[test]
fn a_stored_observation_that_is_not_a_fetched_newer_document_fails_to_decode() {
    type Corruption = (&'static str, fn(&mut MaterialUpstreamChanged));
    let corrupt: [Corruption; 9] = [
        ("compared version zero", |e| e.compared_version = 0),
        ("body version zero", |e| e.body.version = 0),
        ("an issue is present", |e| {
            e.connector.issue = Some(ConnectorIssue::TimedOut)
        }),
        ("the digest is missing", |e| e.connector.body_sha256 = None),
        ("the marker is missing", |e| e.connector.revision = None),
        ("the marker version is zero", |e| {
            e.connector.revision = Some(r(53, 0))
        }),
        ("the version kind is missing", |e| {
            e.connector.version = None
        }),
        ("the format is missing", |e| e.connector.format = None),
        ("the connection id is invalid", |e| {
            e.connector.connection = "Not Valid".into()
        }),
    ];
    for (why, mutate) in corrupt {
        let mut event = observation();
        mutate(&mut event);
        let json = serde_json::to_string(&event).unwrap();
        assert!(
            serde_json::from_str::<MaterialUpstreamChanged>(&json).is_err(),
            "{why}"
        );
    }
    // The failure never echoes a stored value.
    let mut event = observation();
    event.connector.connection = "Secret Name".into();
    let json = serde_json::to_string(&event).unwrap();
    let error = serde_json::from_str::<MaterialUpstreamChanged>(&json).unwrap_err();
    assert!(!error.to_string().contains("Secret"), "{error}");
}

#[test]
fn the_reviewed_state_is_canonical_only_when_present_and_decodes_back() {
    let json = serde_json::to_string(&observation()).unwrap();
    assert!(
        !json.contains("reviewed_at_source"),
        "an absent state is omitted"
    );
    for event in [git_observation(), git_unavailable()] {
        let json = serde_json::to_string(&event).unwrap();
        assert_eq!(
            serde_json::from_str::<MaterialUpstreamChanged>(&json).unwrap(),
            event
        );
    }
    assert_ne!(
        hex(&DomainEvent::MaterialUpstreamChanged(git_unavailable())),
        hex(&DomainEvent::MaterialUpstreamChanged(
            MaterialUpstreamChanged {
                reviewed_at_source: Some(ReviewedAtSource::Reachable),
                ..git_unavailable()
            }
        )),
        "the two states are different facts"
    );
}

#[test]
fn a_stored_git_observation_that_does_not_belong_to_a_tracked_branch_fails_to_decode() {
    type Corruption = (&'static str, fn(&mut MaterialUpstreamChanged));
    let corrupt: [Corruption; 6] = [
        ("a git observation states no reviewed state", |e| {
            e.reviewed_at_source = None
        }),
        ("a web observation carries a reviewed state", |e| {
            *e = MaterialUpstreamChanged {
                reviewed_at_source: Some(ReviewedAtSource::Unavailable),
                ..observation()
            }
        }),
        ("the reference is a tag", |e| {
            e.connector.git.as_mut().unwrap().reference = GitReference::Tag(r(61, 1))
        }),
        ("the reference is a commit", |e| {
            e.connector.git.as_mut().unwrap().reference = GitReference::Commit(git_object('c'))
        }),
        ("the pin is missing", |e| {
            e.connector.git.as_mut().unwrap().pin = None
        }),
        ("the git part is missing", |e| e.connector.git = None),
    ];
    for (why, mutate) in corrupt {
        let mut event = git_unavailable();
        mutate(&mut event);
        let json = serde_json::to_string(&event).unwrap();
        assert!(
            serde_json::from_str::<MaterialUpstreamChanged>(&json).is_err(),
            "{why}"
        );
    }
}

#[test]
fn a_stored_adoption_keeps_the_revision_consistency_rules() {
    let mut event = adopted();
    event.connector.as_mut().unwrap().revision = None;
    let json = serde_json::to_string(&event).unwrap();
    assert!(serde_json::from_str::<MaterialRevised>(&json).is_err());
}

fn registered(registrant: Uuid) -> MaterialRegistered {
    let mut connector = observed_source(b"first\n", 53);
    connector.revision = None;
    MaterialRegistered {
        schema_version: 1,
        material_id: id(9),
        topic_id: id(1),
        title: r(10, 1),
        body: r(11, 1),
        original_location: Some(r(12, 1)),
        source_revision: Some(r(13, 1)),
        authored_at_micros: None,
        audience: MaterialAudience::Registrant,
        registered_by: registrant,
        attachment: None,
        offline: None,
        connector: Some(connector),
    }
}

fn folded(events: &[DomainEvent]) -> MaterialState {
    let mut state = MaterialState::default();
    for event in events {
        evolve(&mut state, event);
    }
    state
}

#[test]
fn an_observation_is_pending_without_changing_the_current_version() {
    let registered = DomainEvent::MaterialRegistered(registered(id(2)));
    let state = folded(&[
        registered.clone(),
        DomainEvent::MaterialUpstreamChanged(observation()),
    ]);
    assert_eq!(state.version, 1);
    assert_eq!(state.body, Some(r(11, 1)));
    assert_eq!(state.pending_upstream, Some(observation()));
    assert_eq!(
        state.known_upstream,
        Some(ContentDigest::of(b"newer\n")),
        "a repeated fetch of the same document must compare equal"
    );
    assert!(state.access_lost_by.is_empty());
    assert!(!state.withdrawn);
}

#[test]
fn an_observation_of_the_current_content_clears_the_pending_one() {
    let mut back = observation();
    back.connector = observed_source(b"first\n", 59);
    let state = folded(&[
        DomainEvent::MaterialRegistered(registered(id(2))),
        DomainEvent::MaterialUpstreamChanged(observation()),
        DomainEvent::MaterialUpstreamChanged(back),
    ]);
    assert_eq!(state.pending_upstream, None);
    assert_eq!(state.known_upstream, Some(ContentDigest::of(b"first\n")));
}

#[test]
fn a_revision_ends_the_pending_observation_and_becomes_the_known_state() {
    let state = folded(&[
        DomainEvent::MaterialRegistered(registered(id(2))),
        DomainEvent::MaterialUpstreamChanged(observation()),
        DomainEvent::MaterialRevised(adopted()),
    ]);
    assert_eq!(state.version, 2);
    assert_eq!(state.body, Some(r(55, 1)));
    assert_eq!(state.pending_upstream, None);
    assert_eq!(state.known_upstream, Some(ContentDigest::of(b"newer\n")));
}

fn registered_git() -> MaterialRegistered {
    let mut connector = git_source(b"first\n", 'a', 53);
    connector.revision = None;
    MaterialRegistered {
        connector: Some(connector),
        ..registered(id(2))
    }
}

#[test]
fn a_status_only_observation_is_recorded_without_a_pending_body_and_reachable_clears_it() {
    let reachable_again = MaterialUpstreamChanged {
        body: r(68, 1),
        connector: git_source(b"first\n", 'c', 69),
        reviewed_at_source: Some(ReviewedAtSource::Reachable),
        ..git_observation()
    };
    let registered = DomainEvent::MaterialRegistered(registered_git());
    assert_eq!(
        folded(std::slice::from_ref(&registered)).known_reviewed,
        ReviewedAtSource::Reachable
    );
    let gone = folded(&[
        registered.clone(),
        DomainEvent::MaterialUpstreamChanged(git_unavailable()),
    ]);
    assert_eq!(gone.known_reviewed, ReviewedAtSource::Unavailable);
    assert_eq!(gone.pending_upstream, None, "the text is the one in use");
    assert_eq!(gone.known_upstream, Some(ContentDigest::of(b"first\n")));
    assert_eq!(gone.version, 1);
    let back = folded(&[
        registered.clone(),
        DomainEvent::MaterialUpstreamChanged(git_unavailable()),
        DomainEvent::MaterialUpstreamChanged(reachable_again),
    ]);
    assert_eq!(back.known_reviewed, ReviewedAtSource::Reachable);
    assert_eq!(back.pending_upstream, None);
    // Every observation states the status, so a newer body found while the
    // commit is reachable again says so.
    let newer = folded(&[
        registered,
        DomainEvent::MaterialUpstreamChanged(git_unavailable()),
        DomainEvent::MaterialUpstreamChanged(git_observation()),
    ]);
    assert_eq!(newer.known_reviewed, ReviewedAtSource::Reachable);
    assert_eq!(newer.pending_upstream, Some(git_observation()));
}

#[test]
fn adopting_moves_the_reviewed_commit_and_makes_it_reachable_again() {
    let state = folded(&[
        DomainEvent::MaterialRegistered(registered_git()),
        DomainEvent::MaterialUpstreamChanged(MaterialUpstreamChanged {
            reviewed_at_source: Some(ReviewedAtSource::Unavailable),
            ..git_observation()
        }),
        DomainEvent::MaterialRevised(git_adopted()),
    ]);
    assert_eq!(state.known_reviewed, ReviewedAtSource::Reachable);
    assert_eq!(state.pending_upstream, None);
    assert_eq!(state.version, 2);
    assert_eq!(
        state
            .connector
            .and_then(|source| source.git)
            .and_then(|git| git.pin)
            .map(|pin| pin.commit),
        Some(git_object('b'))
    );
}

#[test]
fn an_observation_of_another_material_is_ignored() {
    let mut other = observation();
    other.material_id = id(99);
    let state = folded(&[
        DomainEvent::MaterialRegistered(registered(id(2))),
        DomainEvent::MaterialUpstreamChanged(other),
    ]);
    assert_eq!(state.pending_upstream, None);
}

#[test]
fn a_restoration_closes_only_the_restoring_reporters_loss() {
    let loss = |by: Uuid| {
        DomainEvent::MaterialAccessLost(MaterialAccessLost {
            schema_version: 1,
            material_id: id(9),
            topic_id: id(1),
            reported_by: by,
            reason: r(20, 1),
        })
    };
    let state = folded(&[
        DomainEvent::MaterialRegistered(registered(id(2))),
        loss(id(2)),
        loss(id(3)),
        DomainEvent::MaterialAccessRestored(restoration()),
    ]);
    assert_eq!(state.access_lost_by, [id(3)].into());
    let report = decide_report_access_lost(
        &state,
        ReportMaterialAccessLost {
            material_id: id(9),
            topic_id: id(1),
            reported_by: id(2),
            reason: r(21, 1),
        },
    );
    assert!(report.is_ok(), "a later loss by the restorer is recordable");
}

#[test]
fn a_restoration_does_not_undo_a_withdrawal() {
    let state = folded(&[
        DomainEvent::MaterialRegistered(registered(id(2))),
        DomainEvent::MaterialWithdrawn(MaterialWithdrawn {
            schema_version: 1,
            material_id: id(9),
            topic_id: id(1),
            withdrawn_by: id(2),
            reason: r(22, 1),
        }),
        DomainEvent::MaterialAccessRestored(restoration()),
    ]);
    assert!(state.withdrawn);
}

#[test]
fn both_facts_belong_to_their_topic() {
    assert_eq!(
        notification_topic(&DomainEvent::MaterialUpstreamChanged(observation())),
        Some(id(1))
    );
    assert_eq!(
        notification_topic(&DomainEvent::MaterialAccessRestored(restoration())),
        Some(id(1))
    );
}

#[test]
fn an_observation_notifies_only_the_registrant_and_a_restoration_every_viewer() {
    use NotificationDecision as N;
    let owner = id(2);
    let recipient = id(3);
    let unrelated = id(4);
    let outsider = id(5);
    let facts = TopicAccessFacts {
        topic_id: id(1),
        members: [owner, recipient, unrelated].into(),
        related: Default::default(),
        version: 3,
    };
    let material = registered(owner);
    let shares = [ShareState {
        share: Some(ItemShared {
            schema_version: 1,
            share_id: id(300),
            topic_id: id(1),
            sharer: owner,
            recipients: vec![recipient],
            item: SharedItem::Material { material_id: id(9) },
        }),
        stopped: false,
    }];
    let observed = DomainEvent::MaterialUpstreamChanged(observation());
    let restored = DomainEvent::MaterialAccessRestored(restoration());
    for (principal, on_observed, on_restored) in [
        (owner, N::Material, N::Material),
        (recipient, N::None, N::Material),
        (unrelated, N::None, N::None),
        (outsider, N::None, N::None),
    ] {
        assert_eq!(
            notification_decision(principal, &observed, &facts, &[&material], &shares, None),
            on_observed,
            "observation for {principal}"
        );
        assert_eq!(
            notification_decision(principal, &restored, &facts, &[&material], &shares, None),
            on_restored,
            "restoration for {principal}"
        );
    }
    assert_eq!(
        notification_decision(owner, &observed, &facts, &[], &shares, None),
        N::None,
        "an unknown material notifies nobody"
    );
}

#[test]
fn neither_fact_advances_the_topic_access_version() {
    use ideapot_domain::access::evolve_topic_access;
    let mut facts = TopicAccessFacts {
        topic_id: id(1),
        members: [id(2)].into(),
        related: Default::default(),
        version: 5,
    };
    for event in [
        DomainEvent::MaterialUpstreamChanged(observation()),
        DomainEvent::MaterialAccessRestored(restoration()),
    ] {
        evolve_topic_access(&mut facts, &event, 9);
    }
    assert_eq!(facts.version, 5);
    assert_eq!(facts.members, [id(2)].into());
}
