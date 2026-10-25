// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_domain::{canonicalize, sharing::*, topic::ContentRef, DomainEvent};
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

#[test]
fn sharing_events_replay_static_canonical_goldens() {
    let cases = [
        (
            DomainEvent::ItemShared(ItemShared {
                schema_version: 1,
                share_id: id(1),
                topic_id: id(2),
                sharer: id(3),
                recipients: vec![id(4), id(5)],
                item: SharedItem::Summary {
                    session_id: id(6),
                    summary_id: id(7),
                    output: r(8),
                    inputs: vec![
                        DerivativeInput::Turn { answer: r(9) },
                        DerivativeInput::Material {
                            material_id: id(10),
                            version: 2,
                        },
                    ],
                },
            }),
            include_str!("golden/sharing_item_shared.canonical.hex"),
        ),
        (
            DomainEvent::ShareStopped(ShareStopped {
                schema_version: 1,
                share_id: id(1),
                topic_id: id(2),
                stopped_by: id(3),
            }),
            include_str!("golden/sharing_share_stopped.canonical.hex"),
        ),
    ];
    for (event, expected) in cases.iter() {
        let actual: String = canonicalize(event)
            .as_bytes()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(actual, expected.trim());
    }
}
