// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_domain::{
    access::{
        material_visible, notification_decision, notification_topic, NotificationDecision,
        SessionNotificationFacts, TopicAccessFacts,
    },
    sharing_policy::{topic_policy_stream_id, workspace_policy_stream_id},
    DomainEvent, SharingAdminDesignated, SharingAdminRevoked, SharingAudience, SharingDefaultSet,
    SharingPolicyState, SharingScope,
};
use ideapot_kernel::Uuid;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn default_event(scope: SharingScope, audience: SharingAudience) -> DomainEvent {
    DomainEvent::SharingDefaultSet(SharingDefaultSet {
        scope,
        audience,
        set_by: id(3),
    })
}

fn policy_events() -> [DomainEvent; 4] {
    [
        DomainEvent::SharingAdminDesignated(SharingAdminDesignated {
            account: id(2),
            designated_by: id(3),
        }),
        default_event(SharingScope::Workspace, SharingAudience::TopicMembers),
        default_event(
            SharingScope::Topic { topic_id: id(1) },
            SharingAudience::TopicMembers,
        ),
        DomainEvent::SharingAdminRevoked(SharingAdminRevoked {
            account: id(2),
            revoked_by: id(3),
        }),
    ]
}

fn topic_facts() -> TopicAccessFacts {
    TopicAccessFacts {
        topic_id: id(1),
        members: [id(2), id(3)].into(),
        related: Default::default(),
        version: 7,
    }
}

#[test]
fn policy_stream_ids_are_pinned_deterministic_and_separate() {
    assert_eq!(
        workspace_policy_stream_id(),
        Uuid::from_u128(0x962a_4c89_4aa4_5dea_bcb4_16ea_8cd2_3150)
    );
    assert_eq!(
        topic_policy_stream_id(id(1)),
        Uuid::from_u128(0xc8f5_aa20_ccf8_5afa_93f7_4e7a_3f8f_b601)
    );
    for topic_id in [
        id(0),
        id(1),
        id(2),
        workspace_policy_stream_id(),
        id(u128::MAX),
    ] {
        let stream_id = topic_policy_stream_id(topic_id);
        assert_eq!(stream_id, topic_policy_stream_id(topic_id));
        assert_ne!(stream_id, topic_id);
        assert_ne!(stream_id, workspace_policy_stream_id());
        assert_ne!(
            stream_id,
            ideapot_domain::agreement::decision_stream_id(topic_id)
        );
    }
    assert_ne!(topic_policy_stream_id(id(1)), topic_policy_stream_id(id(2)));
}

#[test]
fn admin_fold_uses_only_designations_and_revocation_preserves_default() {
    let mut state = SharingPolicyState::default();
    assert!(state.admins.is_empty());
    assert_eq!(state.default, None);
    for event in policy_events() {
        state.apply(&event);
        state.apply(&event);
        match event {
            DomainEvent::SharingAdminDesignated(_) => {
                assert_eq!(state.admins, [id(2)].into());
                assert_eq!(state.default, None);
            }
            DomainEvent::SharingAdminRevoked(_) => {
                assert!(state.admins.is_empty());
                assert_eq!(state.default, Some(SharingAudience::TopicMembers));
            }
            _ => {
                // Setting a default never designates its author as an admin.
                assert!(!state.admins.contains(&id(3)));
                assert_eq!(state.default, Some(SharingAudience::TopicMembers));
            }
        }
    }
}

#[test]
fn independently_folded_topic_override_wins_without_becoming_an_access_policy() {
    let mut workspace = SharingPolicyState::default();
    let mut topic = SharingPolicyState::default();
    let other_topic = SharingPolicyState::default();
    assert_eq!(topic.default.or(workspace.default), None);
    workspace.apply(&default_event(
        SharingScope::Workspace,
        SharingAudience::OnlyMe,
    ));
    assert_eq!(
        topic.default.or(workspace.default),
        Some(SharingAudience::OnlyMe)
    );
    topic.apply(&default_event(
        SharingScope::Topic { topic_id: id(1) },
        SharingAudience::TopicMembers,
    ));
    assert_eq!(
        topic.default.or(workspace.default),
        Some(SharingAudience::TopicMembers)
    );
    assert_eq!(
        other_topic.default.or(workspace.default),
        Some(SharingAudience::OnlyMe)
    );
    workspace.apply(&default_event(
        SharingScope::Workspace,
        SharingAudience::TopicMembers,
    ));
    workspace.apply(&default_event(
        SharingScope::Workspace,
        SharingAudience::OnlyMe,
    ));
    assert_eq!(
        topic.default.or(workspace.default),
        Some(SharingAudience::TopicMembers)
    );
    assert!(workspace.admins.is_empty());
    assert!(topic.admins.is_empty());
}

#[test]
fn only_target_topic_members_receive_content_free_topic_invalidation() {
    let facts = topic_facts();
    for event in policy_events() {
        let topic_default = matches!(
            event,
            DomainEvent::SharingDefaultSet(SharingDefaultSet {
                scope: SharingScope::Topic { .. },
                ..
            })
        );
        assert_eq!(notification_topic(&event), topic_default.then_some(id(1)));
        for principal in [id(2), id(3), id(99)] {
            assert_eq!(
                notification_decision(principal, &event, &facts, &[], &[], None),
                if topic_default && principal != id(99) {
                    NotificationDecision::Topic
                } else {
                    NotificationDecision::None
                }
            );
        }
        let other_topic = TopicAccessFacts {
            topic_id: id(99),
            ..facts.clone()
        };
        assert_eq!(
            notification_decision(id(2), &event, &other_topic, &[], &[], None),
            NotificationDecision::None
        );
        let removed_members = TopicAccessFacts {
            members: Default::default(),
            ..facts.clone()
        };
        assert_eq!(
            notification_decision(id(2), &event, &removed_members, &[], &[], None),
            NotificationDecision::None
        );
    }
}

#[test]
fn policy_payload_types_roundtrip_without_accepting_other_audiences(
) -> Result<(), serde_json::Error> {
    for audience in [SharingAudience::OnlyMe, SharingAudience::TopicMembers] {
        assert_eq!(
            serde_json::from_str::<SharingAudience>(&serde_json::to_string(&audience)?)?,
            audience
        );
    }
    for scope in [
        SharingScope::Workspace,
        SharingScope::Topic { topic_id: id(1) },
    ] {
        assert_eq!(
            serde_json::from_str::<SharingScope>(&serde_json::to_string(&scope)?)?,
            scope
        );
    }
    for unsupported in ["Public", "Related members", "Registrant", "Holder"] {
        assert!(
            serde_json::from_str::<SharingAudience>(&serde_json::to_string(unsupported)?).is_err()
        );
    }
    Ok(())
}

#[test]
fn policy_facts_are_ignored_by_other_exhaustive_aggregate_folds(
) -> Result<(), ideapot_domain::constitution::BreakKind> {
    use ideapot_domain::{artifact, comment, constitution, substrate};
    let mut artifact_state = artifact::initial_state();
    let mut comment_state = comment::initial_state();
    let mut constitution_state = constitution::initial_state();
    let mut thread_state = substrate::initial_state();
    let original = (
        artifact_state.clone(),
        comment_state.clone(),
        constitution_state.clone(),
        thread_state.clone(),
    );
    for event in policy_events() {
        artifact::evolve(&mut artifact_state, &event);
        comment::evolve(&mut comment_state, &event);
        constitution::evolve(&mut constitution_state, &event)?;
        substrate::evolve(&mut thread_state, &event);
    }
    assert_eq!(
        (
            artifact_state,
            comment_state,
            constitution_state,
            thread_state
        ),
        original
    );
    Ok(())
}

#[test]
fn legacy_private_registration_and_stance_are_not_rewritten_by_policy(
) -> Result<(), serde_json::Error> {
    use ideapot_domain::{sharing, source, stance, topic};
    let material: source::MaterialRegistered = serde_json::from_str(
        r#"{"schema_version":1,"material_id":"00000000-0000-0000-0000-000000000004","topic_id":"00000000-0000-0000-0000-000000000001","title":{"content_id":"00000000-0000-0000-0000-000000000005","version":1},"body":{"content_id":"00000000-0000-0000-0000-000000000006","version":1},"audience":"Registrant","registered_by":"00000000-0000-0000-0000-000000000002"}"#,
    )?;
    let recorded_stance: stance::StanceRecorded = serde_json::from_str(
        r#"{"schema_version":1,"stance_id":"00000000-0000-0000-0000-000000000007","topic_id":"00000000-0000-0000-0000-000000000001","member":"00000000-0000-0000-0000-000000000002","topic_version":1,"position":"Support","reason":{"content_id":"00000000-0000-0000-0000-000000000008","version":1},"audience":"Holder"}"#,
    )?;
    let mut material_state = source::MaterialState::default();
    source::evolve(
        &mut material_state,
        &DomainEvent::MaterialRegistered(material),
    );
    let mut stance_state = stance::StanceState::default();
    stance::evolve(
        &mut stance_state,
        &DomainEvent::StanceRecorded(recorded_stance),
    );
    let mut share_state = sharing::ShareState::default();
    sharing::evolve(
        &mut share_state,
        &DomainEvent::ItemShared(sharing::ItemShared {
            schema_version: 1,
            share_id: id(9),
            topic_id: id(1),
            sharer: id(2),
            recipients: vec![id(3)],
            item: sharing::SharedItem::Material { material_id: id(4) },
        }),
    );
    let mut topic_state = topic::TopicWorkbenchState::default();
    let mut facts = topic_facts();
    let original = (
        material_state.clone(),
        stance_state.clone(),
        share_state.clone(),
        topic_state.clone(),
        facts.clone(),
    );
    for event in policy_events() {
        source::evolve(&mut material_state, &event);
        stance::evolve(&mut stance_state, &event);
        sharing::evolve(&mut share_state, &event);
        topic::evolve_workbench(&mut topic_state, &event);
        ideapot_domain::access::evolve_topic_access(&mut facts, &event, 99);
    }
    assert_eq!(
        (
            &material_state,
            &stance_state,
            &share_state,
            &topic_state,
            &facts
        ),
        (
            &original.0,
            &original.1,
            &original.2,
            &original.3,
            &original.4
        )
    );
    if let Some(material) = &material_state.material {
        assert_eq!(material.audience, source::MaterialAudience::Registrant);
        assert!(!material_visible(id(3), &facts, material, &[]));
    }
    assert_eq!(
        stance_state.stance.as_ref().map(|stance| stance.audience),
        Some(stance::StanceAudience::Holder)
    );
    // A shared source remains explicit; no additional grant is synthesized.
    assert!(!share_state.stopped);
    Ok(())
}

#[test]
fn owning_a_topic_does_not_designate_a_sharing_admin() {
    use ideapot_domain::topic::{ContentRef, TopicOpened};
    let content = ContentRef {
        content_id: id(4),
        version: 1,
    };
    let opened = DomainEvent::TopicOpened(TopicOpened {
        schema_version: 1,
        topic_id: id(1),
        owner_id: id(2),
        title: content.clone(),
        purpose: content,
    });
    let mut policy = SharingPolicyState::default();
    policy.apply(&opened);
    policy.apply(&ideapot_domain::reference_comment_added_payload());
    assert_eq!(policy, SharingPolicyState::default());
}

#[test]
fn topic_members_default_never_grants_private_session_notifications() {
    use ideapot_domain::ai_session::AiSessionEvent;
    let mut policy = SharingPolicyState::default();
    policy.apply(&default_event(
        SharingScope::Workspace,
        SharingAudience::TopicMembers,
    ));
    assert_eq!(policy.default, Some(SharingAudience::TopicMembers));
    let private_session =
        DomainEvent::AiSession(AiSessionEvent::QuestionBudgetExhausted { session_id: id(4) });
    assert_eq!(
        notification_decision(
            id(3),
            &private_session,
            &topic_facts(),
            &[],
            &[],
            Some(SessionNotificationFacts {
                owner: id(2),
                expert_recipient: None
            })
        ),
        NotificationDecision::None
    );
}
