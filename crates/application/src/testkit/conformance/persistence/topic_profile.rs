// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Ticket 3.18 persistence scenario: every backend records, authorizes, replays
//! and reads back the topic profile (requirements, constraints, desired outputs
//! and product owner) through the real command path, with the same outcomes.

use super::*;
use crate::services::workbench::WorkbenchError;
use crate::testkit::determinism_fakes::{FakeClock, FakeId};
use crate::{
    handle_membership, handle_open_topic, handle_workbench, MembershipAction, MembershipRequest,
    OpenTopicRequest, TopicWorkbenchService, WorkbenchCommandPorts,
};
use ideapot_wire::{WorkbenchActionWire, WorkbenchCommandWire};

pub(super) async fn topic_profile(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    let p = h.fresh().await;
    let ids = FakeId::new(0x318000, 0x318000);
    let clock = Arc::new(FakeClock::new(318));
    let principal = |id: Uuid| crate::Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    };
    let outsider = Uuid::from_u128(0x3180_ffff);
    let opened = handle_open_topic(
        p.commit.as_ref(),
        &ids,
        clock.as_ref(),
        &principal(owner),
        OpenTopicRequest {
            command_id: fixture_uuid(0x318001),
            title: "Profile topic".into(),
            purpose: "Profile purpose".into(),
        },
    )
    .await
    .expect("topic_profile: open");
    let topic = opened.topic_id;
    handle_membership(
        p.commit.as_ref(),
        p.access.clone(),
        &ids,
        clock.as_ref(),
        &principal(owner),
        MembershipRequest {
            command_id: fixture_uuid(0x318002),
            topic_id: topic,
            member_id: member,
            action: MembershipAction::Admit,
        },
    )
    .await
    .expect("topic_profile: admit");
    let service = TopicWorkbenchService::new(
        p.workbench.clone(),
        p.access.clone(),
        p.content.clone(),
        clock.clone(),
    );
    let run = |who: Uuid, command: u128, action: WorkbenchActionWire| {
        let (p, ids, clock) = (&p, &ids, clock.clone());
        async move {
            handle_workbench(
                WorkbenchCommandPorts {
                    commit: p.commit.as_ref(),
                    reads: p.workbench.clone(),
                    access: p.access.clone(),
                    blobs: &crate::testkit::blob_memory::MemoryBlobStore::new(),
                    content_store: p.content.as_ref(),
                    extraction: &crate::testkit::extraction_stub::StubExtractionPort::new(),
                    ids,
                    clock: clock.as_ref(),
                },
                &principal(who),
                WorkbenchCommandWire {
                    command_id: fixture_uuid(command),
                    topic_id: topic,
                    action,
                },
            )
            .await
        }
    };
    let action = |version: u64, requirements: &str, owner_name: &str, reason: &str| {
        WorkbenchActionWire::ReviseProfile {
            profile_version: version,
            requirements: requirements.into(),
            constraints: format!("constraints of {requirements}"),
            desired_outputs: format!("outputs of {requirements}"),
            product_owner: owner_name.into(),
            reason: reason.into(),
        }
    };

    // Nothing is revised yet: empty texts, version 0, the creator owns the topic.
    let before = service
        .read(owner, topic)
        .await
        .expect("topic_profile: read");
    assert_eq!(before.profile.version, 0, "topic_profile: initial version");
    assert!(
        before.profile.history.is_empty(),
        "topic_profile: no history"
    );
    let owner_name = before.profile.product_owner.clone();
    let creator_snapshot = p
        .workbench
        .workbench_snapshot(topic)
        .await
        .unwrap()
        .unwrap();
    let members = creator_snapshot.access.facts.members.clone();
    assert!(members.contains(&owner) && members.contains(&member));

    // A person outside the topic cannot write, and nothing is recorded.
    let events = replay(&p, "topic_profile_denied").await.events.len();
    assert_eq!(
        run(outsider, 0x318010, action(0, "No", &owner_name, "No")).await,
        Err(WorkbenchError::NotFound),
        "topic_profile: outsider"
    );
    assert_eq!(
        replay(&p, "topic_profile_denied").await.events.len(),
        events
    );

    // A member updates the three texts; the owner stays, so the product owner
    // is neither re-resolved nor changed.
    let revision = run(
        member,
        0x318011,
        action(0, "First", &owner_name, "Scope call"),
    )
    .await
    .expect("topic_profile: member revision");
    let again = run(
        member,
        0x318011,
        action(0, "First", &owner_name, "Scope call"),
    )
    .await
    .expect("topic_profile: replay");
    assert_eq!(revision, again, "topic_profile: replay returns the receipt");
    assert_eq!(
        replay(&p, "topic_profile_replay").await.events.len(),
        events + 1,
        "topic_profile: one event"
    );
    let view = service
        .read(owner, topic)
        .await
        .expect("topic_profile: read");
    assert_eq!(view.profile.version, 1);
    assert_eq!(view.profile.requirements, "First");
    assert_eq!(view.profile.constraints, "constraints of First");
    assert_eq!(view.profile.desired_outputs, "outputs of First");
    assert_eq!(view.profile.product_owner, owner_name);
    let change = view.profile.change.as_ref().expect("topic_profile: change");
    assert_eq!(change.reason, "Scope call");
    assert_eq!(view.topic_version, before.topic_version + 1);
    let access = p
        .access
        .topic_access_snapshot(topic)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(access.facts.version, view.topic_version);
    assert_eq!(
        access.facts.members, members,
        "topic_profile: no access change"
    );

    // A revision drafted against the old version is refused and records nothing.
    assert_eq!(
        run(owner, 0x318012, action(0, "Stale", &owner_name, "Stale")).await,
        Err(WorkbenchError::Conflict),
        "topic_profile: stale version"
    );
    // An owner who is not a current member of the topic is refused.
    assert_eq!(
        run(
            owner,
            0x318013,
            action(1, "Second", "nobody-at-all", "Hand over")
        )
        .await,
        Err(WorkbenchError::Invalid(
            "The product owner must be a current topic member".into()
        )),
        "topic_profile: non-member owner"
    );
    assert_eq!(
        replay(&p, "topic_profile_refused").await.events.len(),
        events + 1,
        "topic_profile: refusals record nothing"
    );

    // A second revision keeps the content identity and the whole history reads back.
    run(owner, 0x318014, action(1, "Second", &owner_name, "Moved"))
        .await
        .expect("topic_profile: second revision");
    let view = service
        .read(member, topic)
        .await
        .expect("topic_profile: member read");
    assert_eq!(view.profile.version, 2);
    assert_eq!(view.profile.requirements, "Second");
    assert_eq!(
        view.profile
            .history
            .iter()
            .map(|entry| (
                entry.version,
                entry.requirements.as_str(),
                entry.reason.as_str()
            ))
            .collect::<Vec<_>>(),
        [(1, "First", "Scope call"), (2, "Second", "Moved")]
    );
    let profile_events = p
        .reader
        .load_events(topic)
        .await
        .unwrap()
        .into_iter()
        .filter_map(|recorded| match recorded.event {
            DomainEvent::TopicProfileRevised(event) => Some(event),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(profile_events.len(), 2);
    assert_eq!(
        profile_events[0].requirements.content_id,
        profile_events[1].requirements.content_id
    );
    assert_eq!(profile_events[1].requirements.version, 2);

    // Where the backend knows the members' handles, the owner can be reassigned
    // exactly by the rules: only the current owner, only to a current member,
    // and no access changes.
    let snapshot = p
        .workbench
        .workbench_snapshot(topic)
        .await
        .unwrap()
        .unwrap();
    let handle_of_member = snapshot.handles.get(&member).cloned();
    if let Some(member_name) = handle_of_member {
        assert_eq!(
            run(
                member,
                0x318015,
                action(2, "Third", &member_name, "Take over")
            )
            .await,
            Err(WorkbenchError::Invalid(
                "Only the current product owner can reassign the product owner".into()
            )),
            "topic_profile: non-owner reassignment"
        );
        run(
            owner,
            0x318016,
            action(2, "Third", &member_name, "Hand over"),
        )
        .await
        .expect("topic_profile: reassignment");
        let view = service.read(member, topic).await.unwrap();
        assert_eq!(view.profile.product_owner, member_name);
        let access = p
            .access
            .topic_access_snapshot(topic)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            access.facts.members, members,
            "topic_profile: owner change grants no access"
        );
        assert_eq!(
            run(
                owner,
                0x318017,
                action(3, "Fourth", &owner_name, "Take back")
            )
            .await,
            Err(WorkbenchError::Invalid(
                "Only the current product owner can reassign the product owner".into()
            )),
            "topic_profile: former owner reassignment"
        );
    }
    transcript.push_str(
        "topic_profile: member_revision replay stale_conflict non_member_owner_refused history identity_kept owner_rules\n",
    );
}
