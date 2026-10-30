// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_domain::{
    canonicalize, DomainEvent, SharingAdminDesignated, SharingAdminRevoked, SharingAudience,
    SharingDefaultSet, SharingScope,
};
use ideapot_kernel::Uuid;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

#[test]
fn sharing_policy_events_have_additive_static_goldens() {
    let cases = [
        (
            DomainEvent::SharingAdminDesignated(SharingAdminDesignated {
                account: id(2),
                designated_by: id(3),
            }),
            include_str!("golden/sharing_admin_designated.canonical.hex"),
        ),
        (
            DomainEvent::SharingAdminRevoked(SharingAdminRevoked {
                account: id(2),
                revoked_by: id(3),
            }),
            include_str!("golden/sharing_admin_revoked.canonical.hex"),
        ),
        (
            DomainEvent::SharingDefaultSet(SharingDefaultSet {
                scope: SharingScope::Workspace,
                audience: SharingAudience::OnlyMe,
                set_by: id(3),
            }),
            include_str!("golden/sharing_default_workspace_only_me.canonical.hex"),
        ),
        (
            DomainEvent::SharingDefaultSet(SharingDefaultSet {
                scope: SharingScope::Workspace,
                audience: SharingAudience::TopicMembers,
                set_by: id(3),
            }),
            include_str!("golden/sharing_default_workspace_topic_members.canonical.hex"),
        ),
        (
            DomainEvent::SharingDefaultSet(SharingDefaultSet {
                scope: SharingScope::Topic { topic_id: id(1) },
                audience: SharingAudience::OnlyMe,
                set_by: id(3),
            }),
            include_str!("golden/sharing_default_topic_only_me.canonical.hex"),
        ),
        (
            DomainEvent::SharingDefaultSet(SharingDefaultSet {
                scope: SharingScope::Topic { topic_id: id(1) },
                audience: SharingAudience::TopicMembers,
                set_by: id(3),
            }),
            include_str!("golden/sharing_default_topic_topic_members.canonical.hex"),
        ),
    ];
    for (event, expected) in cases {
        let hex: String = canonicalize(&event)
            .as_bytes()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(hex, expected.trim());
    }
}

#[test]
fn legacy_share_payload_decodes_and_retains_existing_canonical_bytes(
) -> Result<(), serde_json::Error> {
    let event = serde_json::from_str::<ideapot_domain::sharing::ShareStopped>(
        r#"{"schema_version":1,"share_id":"00000000-0000-0000-0000-000000000001","topic_id":"00000000-0000-0000-0000-000000000002","stopped_by":"00000000-0000-0000-0000-000000000003"}"#,
    )?;
    let hex: String = canonicalize(&DomainEvent::ShareStopped(event))
        .as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(
        hex,
        include_str!("golden/sharing_share_stopped.canonical.hex").trim()
    );
    Ok(())
}
