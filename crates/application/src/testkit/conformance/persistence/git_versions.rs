// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 11 Git version-tracking persistence scenario: observations of a
//! tracked branch (a status-only one, a newer commit, a reviewed commit that
//! is reachable again), a loss and its restoration and an adopting revision
//! are appended through each backend's commit port and read back identically
//! from the material stream, the global ledger and the workbench read. An
//! observation that names another branch than the version in use is a
//! contradiction and the read is `Unavailable`.

use super::connector_refresh::append_fact;
use super::officialization::{officialization_fixture, OFFICIALIZATION_TOPIC};
use super::*;

pub(super) async fn git_versions(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::services::workbench::WorkbenchError;
    use crate::testkit::connector_stub::seed_git_scope;
    use crate::testkit::determinism_fakes::FakeClock;
    use crate::{
        ConnectorKind, ConnectorSource, ConnectorVersion, ContentDigest, GitObjectId, GitPin,
        GitReference, GitSource, MaterialAccessLost, MaterialAccessRestored, MaterialAudience,
        MaterialRegistered, MaterialRevised, MaterialUpstreamChanged, OnlineFormat,
        ReviewedAtSource, SourceBoundary, TopicWorkbenchService,
    };

    const OLD: &str = "# Old\n";
    const NEWER: &str = "# Newer\n";
    let topic = OFFICIALIZATION_TOPIC;
    let material = Uuid::from_u128(0x118a00);
    let reference = |n: u128| ContentRef {
        content_id: Uuid::from_u128(0x118a00 + n),
        version: 1,
    };
    let commit = |digit: &str| GitObjectId::parse(&digit.repeat(40)).expect("git_versions: id");
    let (a_hex, b_hex, c_hex, d_hex) = (
        "a".repeat(40),
        "b".repeat(40),
        "c".repeat(40),
        "d".repeat(40),
    );
    let p = h.fresh().await;
    officialization_fixture(&p, owner, member).await;
    let grant = seed_git_scope(
        p.commit.as_ref(),
        p.reader.as_ref(),
        topic,
        "fake-git",
        "team/handbook",
        "/docs/",
    )
    .await;
    let source = |body: &str, pinned: &str, marker: Option<u128>, branch: u128| ConnectorSource {
        kind: ConnectorKind::Git,
        connection: "fake-git".into(),
        provider: reference(14),
        boundary: SourceBoundary::ConnectionInternal,
        collected_at_micros: 1_700_000_000_000_000,
        version: Some(ConnectorVersion::GitCommit),
        format: Some(OnlineFormat::Markdown),
        body_sha256: Some(ContentDigest::of(body.as_bytes())),
        issue: None,
        revision: marker.map(reference),
        grant: Some(grant),
        git: Some(GitSource {
            reference: GitReference::Branch(reference(branch)),
            pin: Some(GitPin {
                commit: commit(pinned),
                blob: commit("9"),
                committed_at_micros: 1_699_999_000_000_000,
            }),
        }),
        conversation: None,
    };
    let observation =
        |body: u128, connector: ConnectorSource, reviewed: Option<ReviewedAtSource>| {
            MaterialUpstreamChanged {
                schema_version: 1,
                material_id: material,
                topic_id: topic,
                observed_by: member,
                compared_version: 1,
                body: reference(body),
                connector,
                reviewed_at_source: reviewed,
            }
        };
    let service = TopicWorkbenchService::new(
        p.workbench.clone(),
        p.access.clone(),
        p.content.clone(),
        Arc::new(FakeClock::new(118)),
    );
    let view_of = |viewer: Uuid| {
        let service = &service;
        async move { service.read(viewer, topic).await }
    };
    let own = |view: ideapot_wire::workbench::TopicWorkbenchWire| {
        view.materials
            .into_iter()
            .find(|candidate| candidate.material_id == material)
            .expect("git_versions: the registrant sees the material")
    };
    let ledger_before = replay(&p, "git_versions").await.events.len();
    let mut facts: Vec<DomainEvent> = Vec::new();
    let mut identity = 0x118a10u128;
    let mut next = |event: DomainEvent| {
        facts.push(event.clone());
        identity += 1;
        (identity, facts.len() as u64 - 1, event)
    };

    // Registered on the branch `main` at commit `a…`.
    let (id, version, event) = next(DomainEvent::MaterialRegistered(MaterialRegistered {
        schema_version: 1,
        material_id: material,
        topic_id: topic,
        title: reference(10),
        body: reference(11),
        original_location: Some(reference(12)),
        source_revision: Some(reference(13)),
        authored_at_micros: None,
        audience: MaterialAudience::Registrant,
        registered_by: member,
        attachment: None,
        offline: None,
        connector: Some(source(OLD, "a", None, 15)),
    }));
    append_fact(
        &p,
        member,
        id,
        material,
        version,
        event,
        vec![
            (reference(10), "Guide"),
            (reference(11), OLD),
            (reference(12), "team/handbook:docs/guide.md"),
            (reference(13), a_hex.as_str()),
            (reference(14), "Fake Git host"),
            (reference(15), "main"),
        ],
    )
    .await;
    let registered = own(view_of(member).await.expect("git_versions: read"));
    assert_eq!((registered.version, registered.excluded), (1, false));
    assert!(registered.online.as_ref().unwrap().can_refresh);
    let topic_version = view_of(member).await.unwrap().topic_version;

    // The branch was rewritten: the text is the one in use, the reviewed
    // commit is gone from the source. Recorded, with nothing pending.
    let (id, version, event) = next(DomainEvent::MaterialUpstreamChanged(observation(
        20,
        source(OLD, "c", Some(21), 15),
        Some(ReviewedAtSource::Unavailable),
    )));
    append_fact(
        &p,
        member,
        id,
        material,
        version,
        event,
        vec![(reference(20), OLD), (reference(21), c_hex.as_str())],
    )
    .await;
    let rewritten_view = view_of(member).await.expect("git_versions: read");
    assert_eq!(
        rewritten_view.topic_version, topic_version,
        "git_versions: an observation does not advance the topic"
    );
    let rewritten = own(rewritten_view);
    assert!(!rewritten.excluded && rewritten.access_losses.is_empty());
    assert!(
        rewritten.online.as_ref().unwrap().newer.is_none(),
        "git_versions: the same text leaves nothing to adopt"
    );
    transcript.push_str("git_versions: reviewed commit gone, stored copy untouched\n");

    // A newer commit changed the document.
    let (id, version, event) = next(DomainEvent::MaterialUpstreamChanged(observation(
        22,
        source(NEWER, "b", Some(23), 15),
        Some(ReviewedAtSource::Unavailable),
    )));
    append_fact(
        &p,
        member,
        id,
        material,
        version,
        event,
        vec![(reference(22), NEWER), (reference(23), b_hex.as_str())],
    )
    .await;
    let newer = own(view_of(member).await.expect("git_versions: read"));
    assert_eq!(newer.version, 1);
    let pending = newer.online.as_ref().unwrap().newer.as_ref().unwrap();
    assert_eq!(
        pending.sha256,
        ContentDigest::of(NEWER.as_bytes()).to_string()
    );
    assert_eq!(pending.revision, b_hex);
    assert!(
        view_of(owner)
            .await
            .expect("git_versions: other read")
            .materials
            .iter()
            .all(|candidate| candidate.material_id != material),
        "git_versions: another member sees nothing of the material"
    );

    // The reviewed commit is reachable again.
    let (id, version, event) = next(DomainEvent::MaterialUpstreamChanged(observation(
        24,
        source(NEWER, "b", Some(25), 15),
        Some(ReviewedAtSource::Reachable),
    )));
    append_fact(
        &p,
        member,
        id,
        material,
        version,
        event,
        vec![(reference(24), NEWER), (reference(25), b_hex.as_str())],
    )
    .await;
    let again = own(view_of(member).await.expect("git_versions: read"));
    assert!(again.online.as_ref().unwrap().newer.is_some());
    transcript.push_str("git_versions: newer commit observed, reviewed commit reachable\n");

    // The path was deleted: the registrant's loss; then it came back.
    let (id, version, event) = next(DomainEvent::MaterialAccessLost(MaterialAccessLost {
        schema_version: 1,
        material_id: material,
        topic_id: topic,
        reported_by: member,
        reason: reference(30),
    }));
    append_fact(
        &p,
        member,
        id,
        material,
        version,
        event,
        vec![(reference(30), "The source no longer has this document.")],
    )
    .await;
    let lost = own(view_of(member).await.expect("git_versions: read"));
    assert!(lost.excluded);
    assert_eq!(lost.access_losses.len(), 1);
    let (id, version, event) = next(DomainEvent::MaterialAccessRestored(
        MaterialAccessRestored {
            schema_version: 1,
            material_id: material,
            topic_id: topic,
            restored_by: member,
        },
    ));
    append_fact(&p, member, id, material, version, event, vec![]).await;
    let restored = own(view_of(member).await.expect("git_versions: read"));
    assert!(!restored.excluded && restored.access_losses.is_empty());
    transcript.push_str("git_versions: deleted path lost and restored\n");

    // Adopted: the reviewed commit moves to the observed one.
    let (id, version, event) = next(DomainEvent::MaterialRevised(MaterialRevised {
        schema_version: 1,
        material_id: material,
        topic_id: topic,
        version: 2,
        body: reference(40),
        reason: reference(41),
        revised_by: member,
        attachment: None,
        connector: Some(source(NEWER, "b", Some(42), 15)),
    }));
    append_fact(
        &p,
        member,
        id,
        material,
        version,
        event,
        vec![
            (reference(40), NEWER),
            (
                reference(41),
                "Adopted the newer version found at the source.",
            ),
            (reference(42), b_hex.as_str()),
        ],
    )
    .await;
    let adopted = own(view_of(member).await.expect("git_versions: read"));
    assert_eq!((adopted.version, adopted.excluded), (2, false));
    assert!(adopted.online.as_ref().unwrap().newer.is_none());

    // Every fact reads back identically from the stream and the global ledger.
    let stored = p.reader.load_events(material).await.unwrap();
    assert_eq!(
        stored
            .iter()
            .map(|recorded| recorded.event.clone())
            .collect::<Vec<_>>(),
        facts,
        "git_versions: stream reconstruction"
    );
    for recorded in &stored {
        assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
    }
    let all = replay(&p, "git_versions").await;
    all.validate_gap_free().expect("git_versions");
    assert!(all.events.len() >= ledger_before + facts.len());
    let tail: Vec<_> = all
        .events
        .iter()
        .rev()
        .take(facts.len())
        .rev()
        .map(|replayed| replayed.recorded.event.clone())
        .collect();
    assert_eq!(tail, facts, "git_versions: ledger reconstruction");
    transcript.push_str("git_versions: adoption and identical read-back\n");

    // An observation of another branch than the version in use contradicts
    // the material: the read fails instead of hiding it.
    let version = facts.len() as u64;
    let mut other = observation(
        50,
        source(NEWER, "d", Some(51), 52),
        Some(ReviewedAtSource::Reachable),
    );
    other.compared_version = 2;
    append_fact(
        &p,
        member,
        0x118a90,
        material,
        version,
        DomainEvent::MaterialUpstreamChanged(other),
        vec![
            (reference(50), NEWER),
            (reference(51), d_hex.as_str()),
            (reference(52), "release"),
        ],
    )
    .await;
    assert_eq!(
        view_of(member).await.map(|_| ()),
        Err(WorkbenchError::Unavailable),
        "git_versions: an observation of another branch is unavailable"
    );
    transcript.push_str("git_versions: contradicting observation unavailable\n");
}
