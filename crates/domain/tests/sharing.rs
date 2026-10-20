// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_domain::{
    access::{material_visible, shared_visible, TopicAccessFacts},
    sharing::*,
    source::{MaterialAudience, MaterialRegistered},
    topic::ContentRef,
    DomainEvent,
};
use ideapot_kernel::Uuid;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}
fn r(n: u128) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version: 1,
    }
}
fn topic() -> TopicAccessFacts {
    TopicAccessFacts {
        topic_id: id(1),
        members: [id(2), id(3), id(4)].into(),
        related: Default::default(),
        version: 3,
    }
}
fn material(owner: u128) -> MaterialRegistered {
    MaterialRegistered {
        schema_version: 1,
        material_id: id(10),
        topic_id: id(1),
        title: r(11),
        body: r(12),
        original_location: None,
        source_revision: None,
        authored_at_micros: None,
        audience: MaterialAudience::Registrant,
        registered_by: id(owner),
    }
}
fn grant(sharer: u128, recipients: Vec<Uuid>, item: SharedItem) -> ShareState {
    ShareState {
        share: Some(ItemShared {
            schema_version: 1,
            share_id: id(20),
            topic_id: id(1),
            sharer: id(sharer),
            recipients,
            item,
        }),
        stopped: false,
    }
}
fn summary() -> ShareState {
    grant(
        2,
        vec![id(3)],
        SharedItem::Summary {
            session_id: id(30),
            summary_id: id(31),
            output: r(32),
            inputs: vec![
                DerivativeInput::Turn { answer: r(33) },
                DerivativeInput::Material {
                    material_id: id(10),
                    version: 1,
                },
            ],
        },
    )
}

#[test]
fn derivative_intersection_requires_every_other_owners_input_on_every_read() {
    let facts = topic();
    let material = material(4);
    let mut input_share = grant(
        4,
        vec![id(2)],
        SharedItem::Material {
            material_id: id(10),
        },
    );
    let derived = summary();
    assert!(material_visible(
        id(2),
        &facts,
        &material,
        std::slice::from_ref(&input_share)
    ));
    assert!(!shared_visible(
        id(3),
        &facts,
        &derived,
        &[&material],
        std::slice::from_ref(&input_share)
    ));
    input_share.share.as_mut().unwrap().recipients.push(id(3));
    assert!(shared_visible(
        id(3),
        &facts,
        &derived,
        &[&material],
        std::slice::from_ref(&input_share)
    ));
    input_share.stopped = true;
    assert!(!shared_visible(
        id(3),
        &facts,
        &derived,
        &[&material],
        std::slice::from_ref(&input_share)
    ));
    assert!(!shared_visible(
        id(2),
        &facts,
        &derived,
        &[&material],
        &[input_share]
    ));
}

#[test]
fn owners_may_widen_their_own_inputs_but_not_missing_or_wrong_versions() {
    let facts = topic();
    let owned = material(2);
    assert!(shared_visible(id(3), &facts, &summary(), &[&owned], &[]));
    assert!(!material_visible(id(3), &facts, &owned, &[]));
    let mut wrong_version = owned;
    wrong_version.body.version = 2;
    assert!(!shared_visible(
        id(3),
        &facts,
        &summary(),
        &[&wrong_version],
        &[]
    ));
    assert!(!shared_visible(id(3), &facts, &summary(), &[], &[]));
}

#[test]
fn sharer_and_recipient_membership_and_active_grants_are_mandatory() {
    let mut facts = topic();
    let mut shared = grant(
        2,
        vec![id(3)],
        SharedItem::Insight {
            session_id: id(30),
            insight_id: id(31),
            body: r(32),
        },
    );
    assert!(shared_visible(id(3), &facts, &shared, &[], &[]));
    assert!(!shared_visible(id(4), &facts, &shared, &[], &[]));
    facts.members.remove(&id(3));
    assert!(!shared_visible(id(3), &facts, &shared, &[], &[]));
    facts.members.insert(id(3));
    facts.members.remove(&id(2));
    assert!(!shared_visible(id(3), &facts, &shared, &[], &[]));
    facts.members.insert(id(2));
    shared.stopped = true;
    assert!(!shared_visible(id(3), &facts, &shared, &[], &[]));
    let private = material(4);
    let grant = grant(
        4,
        vec![id(3)],
        SharedItem::Material {
            material_id: id(10),
        },
    );
    assert!(material_visible(
        id(3),
        &facts,
        &private,
        std::slice::from_ref(&grant)
    ));
    facts.members.remove(&id(4));
    assert!(!material_visible(id(3), &facts, &private, &[grant]));
}

#[test]
fn share_decisions_sort_recipients_and_stop_only_once_by_sharer() {
    let command = ShareItems {
        share_id: id(20),
        topic_id: id(1),
        sharer: id(2),
        recipients: vec![id(4), id(3), id(4)],
        item: SharedItem::Turn {
            session_id: id(30),
            question: r(31),
            answer: r(32),
        },
    };
    let event = decide_share(&ShareState::default(), command.clone()).unwrap();
    assert_eq!(event.recipients, vec![id(3), id(4)]);
    let mut state = ShareState::default();
    evolve(&mut state, &DomainEvent::ItemShared(event));
    assert_eq!(
        decide_share(&state, command),
        Err(SharingError::AlreadyShared)
    );
    let mut stop = StopSharing {
        share_id: id(20),
        topic_id: id(1),
        stopped_by: id(3),
    };
    assert_eq!(
        decide_stop(&state, stop.clone()),
        Err(SharingError::NotSharer)
    );
    stop.stopped_by = id(2);
    let event = decide_stop(&state, stop.clone()).unwrap();
    evolve(&mut state, &DomainEvent::ShareStopped(event));
    assert!(state.stopped);
    assert_eq!(decide_stop(&state, stop), Err(SharingError::AlreadyStopped));
}

#[test]
fn invalid_recipients_or_content_do_not_produce_a_share() {
    let mut command = ShareItems {
        share_id: id(20),
        topic_id: id(1),
        sharer: id(2),
        recipients: vec![],
        item: SharedItem::Insight {
            session_id: id(30),
            insight_id: id(31),
            body: r(32),
        },
    };
    assert_eq!(
        decide_share(&ShareState::default(), command.clone()),
        Err(SharingError::InvalidRecipients)
    );
    command.recipients = vec![id(2)];
    assert_eq!(
        decide_share(&ShareState::default(), command.clone()),
        Err(SharingError::InvalidRecipients)
    );
    command.recipients = vec![id(3)];
    command.item = SharedItem::Insight {
        session_id: id(30),
        insight_id: id(31),
        body: ContentRef {
            content_id: id(32),
            version: 0,
        },
    };
    assert_eq!(
        decide_share(&ShareState::default(), command),
        Err(SharingError::InvalidContentReference)
    );
}

#[test]
fn evidence_grants_require_current_membership_of_both_parties() {
    use ideapot_domain::access::{decide_access, AccessDecision, AccessTarget};
    let mut facts = topic();
    let recipients = [id(3)].into();
    let decision = |facts: &TopicAccessFacts| {
        decide_access(
            id(3),
            AccessTarget::SharedEvidence {
                topic: facts,
                private_owner: Some(id(4)),
                shared_recipients: &recipients,
            },
        )
    };
    assert_eq!(decision(&facts), AccessDecision::Allow);
    facts.members.remove(&id(4));
    assert_ne!(decision(&facts), AccessDecision::Allow);
    facts.members.insert(id(4));
    facts.members.remove(&id(3));
    assert_ne!(decision(&facts), AccessDecision::Allow);
}

#[test]
fn material_preview_grant_does_not_require_a_preexisting_share() {
    let facts = topic();
    let material = material(2);
    let candidate = grant(
        2,
        vec![id(3)],
        SharedItem::Material {
            material_id: id(10),
        },
    );
    assert!(!material_visible(id(3), &facts, &material, &[]));
    assert!(shared_visible(id(3), &facts, &candidate, &[&material], &[]));
}
