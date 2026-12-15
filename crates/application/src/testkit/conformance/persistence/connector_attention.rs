// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 11 entry 11: the same connector attention transcript on every
//! backend. A newer version, an access loss, an unconfirmed import and a
//! revoked scope are derived from facts committed through each backend's
//! commit port, carry the same keys and sentences everywhere, reach only the
//! members the copy is shown to, write no event and name no title, location,
//! provider, marker or identifier.

use super::artifact_generated::human;
use super::connector_refresh::append_fact;
use super::officialization::{officialization_fixture, OFFICIALIZATION_TOPIC};
use super::*;
use crate::testkit::{
    connector_stub::seed_connector_scope,
    determinism_fakes::{FakeClock, FakeId},
    inspection::contains_uuid,
};
use crate::{
    connector_scope_stream_id, handle_share_items, AttentionReadPorts, AttentionService,
    ConnectorKind, ConnectorScopeEvent, ConnectorScopeRevoked, ConnectorSource, ConnectorVersion,
    ContentDigest, MaterialAccessLost, MaterialAccessRestored, MaterialAudience,
    MaterialRegistered, MaterialUpstreamChanged, OnlineFormat, ShareItemsPorts, SharingService,
    SourceBoundary, TopicListItem, TopicListPort,
};
use ideapot_domain::notification::AttentionItemKey;
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    sharing::{ShareItemsWire, ShareSelectionWire, SharingPreviewRequestWire},
    AttentionItemWire,
};

const LABEL: &str = "connector_attention";
const TOPIC: Uuid = OFFICIALIZATION_TOPIC;
const OLD: &str = "# Old\n";
const NEWER_TEXT: &str = "# Newer\n";
const SECRET_TITLE: &str = "SECRET connector title";
const SECRET_LOCATION: &str = "http://connector-fake:8090/doc.md";
const SECRET_PROVIDER: &str = "SECRET Fake team docs";
const SECRET_REASON: &str = "SECRET denied reason";

struct Topics {
    access: Arc<dyn AccessReadPort>,
}

#[async_trait]
impl TopicListPort for Topics {
    async fn list_topics(
        &self,
        _viewer: Uuid,
    ) -> Result<crate::ports::topic::TopicListSnapshot, PortError> {
        let snapshot = self
            .access
            .topic_access_snapshot(TOPIC)
            .await?
            .ok_or(PortError::NotFound)?;
        let position = snapshot.authorization_position;
        Ok((
            vec![(
                TopicListItem {
                    topic_id: TOPIC,
                    title: "Pilot".into(),
                    cursor: String::new(),
                },
                snapshot,
            )],
            position,
        ))
    }
}

/// The independent item key oracle (`attention-item-v1`).
fn key(kind: &str, material: Uuid, revision: Uuid) -> String {
    let mut hash = Sha256::new();
    hash.update(b"attention-item-v1");
    hash.update(kind.as_bytes());
    hash.update([0]);
    hash.update(TOPIC.as_bytes());
    hash.update(material.as_bytes());
    hash.update(revision.as_bytes());
    AttentionItemKey(hash.finalize().into()).to_hex()
}

/// The id of the last event of `stream`.
async fn last_event(p: &PersistencePorts, stream: Uuid) -> Uuid {
    p.reader
        .load_events(stream)
        .await
        .expect("connector_attention: stream")
        .last()
        .expect("connector_attention: an event")
        .header
        .event_id
}

pub(super) async fn connector_attention(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    let material = Uuid::from_u128(0x117a00);
    let unconfirmed = Uuid::from_u128(0x117b00);
    let reference = |n: u128| ContentRef {
        content_id: Uuid::from_u128(0x117a00 + n),
        version: 1,
    };
    let other = |n: u128| ContentRef {
        content_id: Uuid::from_u128(0x117b00 + n),
        version: 1,
    };
    let p = h.fresh().await;
    officialization_fixture(&p, owner, member).await;
    let grant = seed_connector_scope(
        p.commit.as_ref(),
        p.reader.as_ref(),
        TOPIC,
        "fake-docs",
        "http://connector-fake:8090",
        "/",
    )
    .await;
    let source = |body: &str, marker: Option<ContentRef>, provider: ContentRef| ConnectorSource {
        kind: ConnectorKind::Web,
        connection: "fake-docs".into(),
        provider,
        boundary: SourceBoundary::ConnectionInternal,
        collected_at_micros: 1_700_000_000_000_000,
        version: Some(ConnectorVersion::ETag),
        format: Some(OnlineFormat::Markdown),
        body_sha256: Some(ContentDigest::of(body.as_bytes())),
        issue: None,
        revision: marker,
        grant: Some(grant),
        git: None,
        conversation: None,
    };
    let clock = Arc::new(FakeClock::new(1_762_300_000_000));
    let ids = FakeId::new(0x117c00, 0x117c00);

    let read_items = |viewer: Uuid, step: &'static str| {
        let access = p.access.clone();
        let reads = p.workbench.clone();
        let content = p.content.clone();
        let sessions = p.sessions.clone();
        let reader = p.reader.clone();
        let clock = clock.clone();
        Box::pin(async move {
            let before = reader.load_events(TOPIC).await.unwrap().len()
                + reader.load_events(material).await.unwrap().len()
                + reader.load_events(unconfirmed).await.unwrap().len();
            let (list, _) = AttentionService {
                ports: AttentionReadPorts {
                    topic_list: Arc::new(Topics {
                        access: access.clone(),
                    }),
                    access,
                    workbench: reads,
                    sessions: Some(sessions),
                    content,
                    ledger: reader.as_ref(),
                    clock,
                },
            }
            .read_reflected(&human(viewer), Some(TOPIC))
            .await
            .expect("connector_attention: attention");
            let after = reader.load_events(TOPIC).await.unwrap().len()
                + reader.load_events(material).await.unwrap().len()
                + reader.load_events(unconfirmed).await.unwrap().len();
            assert_eq!(before, after, "{LABEL}: {step} a read writes nothing");
            let items: Vec<AttentionItemWire> = list
                .items
                .into_iter()
                .filter(|item| {
                    item.links
                        .iter()
                        .any(|link| link.anchor.starts_with("material-"))
                })
                .collect();
            let mut json = serde_json::to_string(&items)
                .unwrap()
                .replace(&TOPIC.to_string(), "TOPIC");
            for id in [material, unconfirmed] {
                json = json.replace(&format!("material-{id}"), "material-ID");
            }
            assert!(!contains_uuid(&json), "{LABEL}: {step}: {json}");
            for secret in [
                SECRET_TITLE,
                SECRET_LOCATION,
                SECRET_PROVIDER,
                SECRET_REASON,
            ] {
                assert!(!json.contains(secret), "{LABEL}: {step}: {json}");
            }
            (items, json)
        })
    };
    let mut record = |step: &str, viewer: &str, json: &str| {
        transcript.push_str(&format!("{LABEL}: {step} {viewer} {json}\n"));
    };

    // The registrant imports a document: nothing is wrong yet.
    append_fact(
        &p,
        member,
        0x117a10,
        material,
        0,
        DomainEvent::MaterialRegistered(MaterialRegistered {
            schema_version: 1,
            material_id: material,
            topic_id: TOPIC,
            title: reference(10),
            body: reference(11),
            original_location: Some(reference(12)),
            source_revision: Some(reference(13)),
            authored_at_micros: None,
            audience: MaterialAudience::Registrant,
            registered_by: member,
            attachment: None,
            offline: None,
            connector: Some(source(OLD, None, reference(14))),
        }),
        vec![
            (reference(10), SECRET_TITLE),
            (reference(11), OLD),
            (reference(12), SECRET_LOCATION),
            (reference(13), "\"v1\""),
            (reference(14), SECRET_PROVIDER),
        ],
    )
    .await;
    for (viewer, name) in [(member, "registrant"), (owner, "member")] {
        let (items, json) = read_items(viewer, "registered").await;
        assert!(items.is_empty(), "{LABEL}: registered {name}");
        record("registered", name, &json);
    }

    // A newer version is found: the registrant's alone.
    append_fact(
        &p,
        member,
        0x117a11,
        material,
        1,
        DomainEvent::MaterialUpstreamChanged(MaterialUpstreamChanged {
            schema_version: 1,
            material_id: material,
            topic_id: TOPIC,
            observed_by: member,
            compared_version: 1,
            body: reference(20),
            connector: source(NEWER_TEXT, Some(reference(21)), reference(14)),
            reviewed_at_source: None,
        }),
        vec![(reference(20), NEWER_TEXT), (reference(21), "\"v2\"")],
    )
    .await;
    let observed = last_event(&p, material).await;
    let newer = key("connector_newer_version", material, observed);
    let (items, json) = read_items(member, "observed").await;
    let [item] = items.as_slice() else {
        panic!("{LABEL}: one newer-version item: {items:?}")
    };
    assert_eq!(item.item_key, newer, "{LABEL}: newer key");
    assert_eq!(
        item.reason,
        "A newer version of a material you imported was found at its source. The topic still uses version 1."
    );
    assert_eq!(item.links.len(), 1);
    assert_eq!(item.links[0].label, "Open the material");
    assert_eq!(item.links[0].anchor, format!("material-{material}"));
    record("observed", "registrant", &json);
    let (items, json) = read_items(owner, "observed").await;
    assert!(items.is_empty(), "{LABEL}: nobody else is told of it");
    record("observed", "member", &json);

    // The registrant shares the copy; then its source denies access, which
    // both the registrant and the recipient are told, each in their words.
    let request = SharingPreviewRequestWire {
        topic_id: TOPIC,
        items: vec![ShareSelectionWire::Material {
            material_id: material,
        }],
        recipients: vec![owner],
    };
    let preview = Box::pin(
        SharingService::new(p.workbench.clone(), p.sessions.clone(), p.content.clone())
            .preview(member, request.clone()),
    )
    .await
    .expect("connector_attention: preview");
    Box::pin(handle_share_items(
        ShareItemsPorts {
            commit: p.commit.as_ref(),
            reads: p.workbench.clone(),
            sessions: p.sessions.clone(),
            content: p.content.clone(),
            ids: &ids,
            clock: clock.as_ref(),
        },
        &human(member),
        ShareItemsWire {
            command_id: fixture_uuid(0x117a30),
            topic_id: TOPIC,
            items: request.items,
            recipients: request.recipients,
            expected_versions: preview.expected_versions,
        },
    ))
    .await
    .expect("connector_attention: share");
    let (items, json) = read_items(member, "shared").await;
    assert_eq!(items.len(), 1, "{LABEL}: shared registrant");
    assert_eq!(
        items[0].action,
        "This material is shared. To adopt the newer version, stop sharing it first, then compare and adopt."
    );
    record("shared", "registrant", &json);
    let (items, json) = read_items(owner, "shared").await;
    assert!(
        items.is_empty(),
        "{LABEL}: a recipient has no newer version"
    );
    record("shared", "member", &json);

    append_fact(
        &p,
        member,
        0x117a12,
        material,
        2,
        DomainEvent::MaterialAccessLost(MaterialAccessLost {
            schema_version: 1,
            material_id: material,
            topic_id: TOPIC,
            reported_by: member,
            reason: reference(30),
        }),
        vec![(reference(30), SECRET_REASON)],
    )
    .await;
    let lost = last_event(&p, material).await;
    let lost_key = key("connector_access_lost", material, lost);
    for (viewer, name, reason) in [
        (
            member,
            "registrant",
            "The source of a material you imported no longer gives access to it.",
        ),
        (
            owner,
            "member",
            "The source of a material shared with you no longer gives access to it.",
        ),
    ] {
        let (items, json) = read_items(viewer, "lost").await;
        let [item] = items.as_slice() else {
            panic!("{LABEL}: one loss item for {name}: {items:?}")
        };
        assert_eq!(item.item_key, lost_key, "{LABEL}: loss key {name}");
        assert_eq!(item.reason, reason);
        record("lost", name, &json);
    }

    // The registrant's restoration closes the loss; the newer version is the
    // item it was.
    append_fact(
        &p,
        member,
        0x117a13,
        material,
        3,
        DomainEvent::MaterialAccessRestored(MaterialAccessRestored {
            schema_version: 1,
            material_id: material,
            topic_id: TOPIC,
            restored_by: member,
        }),
        vec![],
    )
    .await;
    let (items, json) = read_items(member, "restored").await;
    assert_eq!(items.len(), 1, "{LABEL}: restored registrant");
    assert_eq!(items[0].item_key, newer);
    record("restored", "registrant", &json);
    let (items, json) = read_items(owner, "restored").await;
    assert!(items.is_empty(), "{LABEL}: restored recipient");
    record("restored", "member", &json);

    // An import that could not fetch is unconfirmed for the registrant.
    append_fact(
        &p,
        member,
        0x117b10,
        unconfirmed,
        0,
        DomainEvent::MaterialRegistered(MaterialRegistered {
            schema_version: 1,
            material_id: unconfirmed,
            topic_id: TOPIC,
            title: other(10),
            body: other(11),
            original_location: Some(other(12)),
            source_revision: None,
            authored_at_micros: None,
            audience: MaterialAudience::Registrant,
            registered_by: member,
            attachment: None,
            offline: None,
            connector: Some(ConnectorSource {
                version: None,
                format: None,
                body_sha256: None,
                issue: Some(crate::ConnectorIssue::TimedOut),
                ..source(OLD, None, other(14))
            }),
        }),
        vec![
            (other(10), SECRET_TITLE),
            (other(11), ""),
            (other(12), SECRET_LOCATION),
            (other(14), SECRET_PROVIDER),
        ],
    )
    .await;
    let registered = last_event(&p, unconfirmed).await;
    let unconfirmed_key = key("connector_unconfirmed", unconfirmed, registered);
    let (items, json) = read_items(member, "unconfirmed").await;
    assert_eq!(items.len(), 2, "{LABEL}: unconfirmed registrant");
    assert!(items.iter().any(|item| item.item_key == unconfirmed_key));
    assert!(items.iter().any(|item| item.item_key == newer));
    record("unconfirmed", "registrant", &json);
    let (items, json) = read_items(owner, "unconfirmed").await;
    assert!(items.is_empty());
    record("unconfirmed", "member", &json);

    // The scope is revoked: both materials read as revoked for the registrant
    // (the unconfirmed item is hidden under it), the shared copy for the
    // recipient too.
    append_fact(
        &p,
        owner,
        0x117d10,
        connector_scope_stream_id(TOPIC),
        1,
        DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeRevoked(
            ConnectorScopeRevoked {
                topic_id: TOPIC,
                grant_id: grant,
                revoked_by: owner,
            },
        )),
        vec![],
    )
    .await;
    let revoked = last_event(&p, connector_scope_stream_id(TOPIC)).await;
    let (items, json) = read_items(member, "revoked").await;
    assert_eq!(items.len(), 2, "{LABEL}: revoked registrant");
    for subject in [material, unconfirmed] {
        assert!(
            items
                .iter()
                .any(|item| item.item_key == key("connector_scope_revoked", subject, revoked)),
            "{LABEL}: revoked {subject}"
        );
    }
    record("revoked", "registrant", &json);
    let (items, json) = read_items(owner, "revoked").await;
    let [item] = items.as_slice() else {
        panic!("{LABEL}: one revoked item for the recipient: {items:?}")
    };
    assert_eq!(
        item.item_key,
        key("connector_scope_revoked", material, revoked)
    );
    assert_eq!(
        item.reason,
        "The connector scope of a material shared with you was revoked."
    );
    record("revoked", "member", &json);

    // The same scope allowed again: the hidden items return under their
    // first keys.
    let regranted = seed_connector_scope(
        p.commit.as_ref(),
        p.reader.as_ref(),
        TOPIC,
        "fake-docs",
        "http://connector-fake:8090",
        "/",
    )
    .await;
    assert_ne!(regranted, grant, "{LABEL}: a new grant");
    let (items, json) = read_items(member, "regranted").await;
    assert_eq!(items.len(), 2, "{LABEL}: regranted registrant");
    assert!(items.iter().any(|item| item.item_key == unconfirmed_key));
    assert!(items.iter().any(|item| item.item_key == newer));
    record("regranted", "registrant", &json);
    let (items, json) = read_items(owner, "regranted").await;
    assert!(items.is_empty());
    record("regranted", "member", &json);

    // A read is not a write, on every backend.
    let events = replay(&p, LABEL).await.events.len();
    let _ = read_items(member, "final").await;
    assert_eq!(replay(&p, LABEL).await.events.len(), events);
}
