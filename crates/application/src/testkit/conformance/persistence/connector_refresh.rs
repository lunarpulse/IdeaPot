// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 11 refresh-fact persistence scenario: an observation, a loss, its
//! restoration and an adopting revision are appended through each backend's
//! commit port and read back identically from the material stream, the global
//! ledger and the workbench read. A restoration by anyone but the registrant
//! is a contradiction and the read is `Unavailable`.

use super::officialization::{officialization_fixture, OFFICIALIZATION_TOPIC};
use super::*;

/// One fact committed alone on the material stream at `version`.
pub(super) async fn append_fact(
    p: &PersistencePorts,
    actor: Uuid,
    identity: u128,
    stream: Uuid,
    version: u64,
    event: DomainEvent,
    writes: Vec<(ContentRef, &str)>,
) {
    let mut fact = batch(actor, identity, &[(stream, version, 1)]);
    fact.events[0].header.payload = canonicalize(&event);
    fact.events[0].event = event;
    fact.content_writes = writes
        .into_iter()
        .map(|(reference, body)| ContentWrite {
            reference,
            body: body.into(),
        })
        .collect();
    p.commit
        .commit(fact)
        .await
        .expect("connector_refresh_facts: commit");
}

pub(super) async fn connector_refresh_facts(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::services::workbench::WorkbenchError;
    use crate::testkit::connector_stub::seed_connector_scope;
    use crate::testkit::determinism_fakes::FakeClock;
    use crate::{
        ConnectorKind, ConnectorSource, ConnectorVersion, ContentDigest, MaterialAccessLost,
        MaterialAccessRestored, MaterialAudience, MaterialRegistered, MaterialRevised,
        MaterialUpstreamChanged, OnlineFormat, SourceBoundary, TopicWorkbenchService,
    };

    const OLD: &str = "# Old\n";
    const NEWER: &str = "# Newer\n";
    let topic = OFFICIALIZATION_TOPIC;
    let material = Uuid::from_u128(0x116a00);
    let reference = |n: u128| ContentRef {
        content_id: Uuid::from_u128(0x116a00 + n),
        version: 1,
    };
    let p = h.fresh().await;
    officialization_fixture(&p, owner, member).await;
    let grant = seed_connector_scope(
        p.commit.as_ref(),
        p.reader.as_ref(),
        topic,
        "fake-docs",
        "http://connector-fake:8090",
        "/",
    )
    .await;
    let source = |body: &str, marker: Option<u128>| ConnectorSource {
        kind: ConnectorKind::Web,
        connection: "fake-docs".into(),
        provider: reference(14),
        boundary: SourceBoundary::ConnectionInternal,
        collected_at_micros: 1_700_000_000_000_000,
        version: Some(ConnectorVersion::ETag),
        format: Some(OnlineFormat::Markdown),
        body_sha256: Some(ContentDigest::of(body.as_bytes())),
        issue: None,
        revision: marker.map(reference),
        grant: Some(grant),
        git: None,
        conversation: None,
    };
    let service = TopicWorkbenchService::new(
        p.workbench.clone(),
        p.access.clone(),
        p.content.clone(),
        Arc::new(FakeClock::new(116)),
    );
    let view_of = |viewer: Uuid| {
        let service = &service;
        async move { service.read(viewer, topic).await }
    };
    let own = |view: ideapot_wire::workbench::TopicWorkbenchWire| {
        view.materials
            .into_iter()
            .find(|candidate| candidate.material_id == material)
            .expect("connector_refresh_facts: the registrant sees the material")
    };
    let ledger_before = replay(&p, "connector_refresh_facts").await.events.len();
    let mut facts: Vec<DomainEvent> = Vec::new();
    let mut identity = 0x116a10u128;
    let mut next = |event: DomainEvent| {
        facts.push(event.clone());
        identity += 1;
        (identity, facts.len() as u64 - 1, event)
    };

    // Registered, then a newer document observed.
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
        connector: Some(source(OLD, None)),
    }));
    append_fact(
        &p,
        member,
        id,
        material,
        version,
        event,
        vec![
            (reference(10), "Doc"),
            (reference(11), OLD),
            (reference(12), "http://connector-fake:8090/doc.md"),
            (reference(13), "\"v1\""),
            (reference(14), "Fake team docs"),
        ],
    )
    .await;
    let registered = own(view_of(member)
        .await
        .expect("connector_refresh_facts: read"));
    assert_eq!(registered.version, 1);
    assert!(!registered.excluded);
    let topic_version = view_of(member).await.unwrap().topic_version;

    let (id, version, event) = next(DomainEvent::MaterialUpstreamChanged(
        MaterialUpstreamChanged {
            schema_version: 1,
            material_id: material,
            topic_id: topic,
            observed_by: member,
            compared_version: 1,
            body: reference(20),
            connector: source(NEWER, Some(21)),
            reviewed_at_source: None,
        },
    ));
    append_fact(
        &p,
        member,
        id,
        material,
        version,
        event,
        vec![(reference(20), NEWER), (reference(21), "\"v2\"")],
    )
    .await;
    assert_eq!(
        p.content.get(&reference(20)).await.unwrap().as_deref(),
        Some(NEWER),
        "connector_refresh_facts: the observed body is stored"
    );
    let observed_view = view_of(member)
        .await
        .expect("connector_refresh_facts: read");
    assert_eq!(
        observed_view.topic_version, topic_version,
        "connector_refresh_facts: an observation does not advance the topic"
    );
    let observed = own(observed_view);
    assert_eq!(observed.version, 1);
    assert!(!observed.excluded && observed.access_losses.is_empty());
    assert!(
        view_of(owner)
            .await
            .expect("connector_refresh_facts: other read")
            .materials
            .iter()
            .all(|candidate| candidate.material_id != material),
        "connector_refresh_facts: another member sees nothing of the material"
    );
    transcript.push_str("connector_refresh_facts: observation stored and inert\n");

    // Lost, then restored: the registrant's own loss closes.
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
        vec![(reference(30), "The source denied access")],
    )
    .await;
    let lost = own(view_of(member)
        .await
        .expect("connector_refresh_facts: read"));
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
    let restored = own(view_of(member)
        .await
        .expect("connector_refresh_facts: read"));
    assert!(!restored.excluded && restored.access_losses.is_empty());
    transcript.push_str("connector_refresh_facts: loss closed by its restoration\n");

    // Adopted: a new version whose source carries the observed marker.
    let (id, version, event) = next(DomainEvent::MaterialRevised(MaterialRevised {
        schema_version: 1,
        material_id: material,
        topic_id: topic,
        version: 2,
        body: reference(40),
        reason: reference(41),
        revised_by: member,
        attachment: None,
        connector: Some(source(NEWER, Some(42))),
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
            (reference(42), "\"v2\""),
        ],
    )
    .await;
    let adopted = own(view_of(member)
        .await
        .expect("connector_refresh_facts: read"));
    assert_eq!(adopted.version, 2);
    assert!(!adopted.excluded);

    // Every fact reads back identically from the stream and the global ledger.
    let stored = p.reader.load_events(material).await.unwrap();
    assert_eq!(
        stored
            .iter()
            .map(|recorded| recorded.event.clone())
            .collect::<Vec<_>>(),
        facts,
        "connector_refresh_facts: stream reconstruction"
    );
    for recorded in &stored {
        assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
    }
    let all = replay(&p, "connector_refresh_facts").await;
    all.validate_gap_free().expect("connector_refresh_facts");
    assert!(all.events.len() >= ledger_before + facts.len());
    let tail: Vec<_> = all
        .events
        .iter()
        .rev()
        .take(facts.len())
        .rev()
        .map(|replayed| replayed.recorded.event.clone())
        .collect();
    assert_eq!(
        tail, facts,
        "connector_refresh_facts: ledger reconstruction"
    );
    transcript.push_str("connector_refresh_facts: adoption and identical read-back\n");

    // A restoration by someone who is not the registrant contradicts the
    // material: the read fails instead of hiding it.
    let version = facts.len() as u64;
    append_fact(
        &p,
        owner,
        0x116a90,
        material,
        version,
        DomainEvent::MaterialAccessRestored(MaterialAccessRestored {
            schema_version: 1,
            material_id: material,
            topic_id: topic,
            restored_by: owner,
        }),
        vec![],
    )
    .await;
    assert_eq!(
        view_of(member).await.map(|_| ()),
        Err(WorkbenchError::Unavailable),
        "connector_refresh_facts: a foreign restoration is unavailable"
    );
    transcript.push_str("connector_refresh_facts: contradicting restoration unavailable\n");
}
