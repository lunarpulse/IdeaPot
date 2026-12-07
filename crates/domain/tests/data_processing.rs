// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Keyed data-processing approvals: decisions, permission and the cutover fold.

use ideapot_domain::{
    data_processing::{
        decide, decide_revoke, decide_set, ApprovalBook, ApprovalCriteria, ApproveDataProcessing,
        DataProcessingApprovalRevoked, DataProcessingApprovalSet, DataProcessingApproved,
        DataProcessingError, RevokeDataProcessingApproval, SetDataProcessingApproval,
    },
    DomainEvent,
};
use ideapot_kernel::{LedgerPosition, Uuid};

const TOPIC_A: Uuid = Uuid::from_u128(0xA);
const TOPIC_B: Uuid = Uuid::from_u128(0xB);
const OWNER: Uuid = Uuid::from_u128(0x1);

fn criteria() -> ApprovalCriteria {
    ApprovalCriteria {
        training_use_excluded: Some(true),
        abuse_log_retention_accepted: Some(true),
        abuse_log_note: Some("Legal and harm-prevention exceptions accepted.".into()),
        subprocessors_reviewed_on: Some("2026-12-07".into()),
    }
}

fn set(topic_id: Uuid, model_id: &str) -> DataProcessingApprovalSet {
    DataProcessingApprovalSet {
        topic_id,
        provider: "openai".into(),
        model_id: model_id.into(),
        purpose: "demo".into(),
        store_responses: false,
        hosted_tools: vec![],
        approver_id: OWNER,
        criteria: ApprovalCriteria::default(),
    }
}

fn revoked(topic_id: Uuid) -> DataProcessingApprovalRevoked {
    DataProcessingApprovalRevoked {
        topic_id,
        provider: "openai".into(),
        purpose: "demo".into(),
        revoked_by: OWNER,
    }
}

fn list(model_id: &str, topics: Vec<Uuid>) -> DataProcessingApproved {
    DataProcessingApproved {
        provider: "openai".into(),
        model_id: model_id.into(),
        purpose: "demo".into(),
        store_responses: false,
        hosted_tools: vec![],
        approver_id: OWNER,
        approved_topic_ids: topics,
    }
}

#[test]
fn permission_needs_the_exact_key_model_and_a_closed_configuration() {
    let approval = set(TOPIC_A, "gpt-6-luna");
    assert!(approval.permits("openai", "gpt-6-luna", "demo", TOPIC_A));
    assert!(!approval.permits("openai", "gpt-6-luna", "demo", TOPIC_B));
    assert!(!approval.permits("other", "gpt-6-luna", "demo", TOPIC_A));
    assert!(!approval.permits("openai", "other-model", "demo", TOPIC_A));
    assert!(!approval.permits("openai", "gpt-6-luna", "other", TOPIC_A));
    let storing = DataProcessingApprovalSet {
        store_responses: true,
        ..approval.clone()
    };
    assert!(!storing.permits("openai", "gpt-6-luna", "demo", TOPIC_A));
    let hosted = DataProcessingApprovalSet {
        hosted_tools: vec!["web_search".into()],
        ..approval.clone()
    };
    assert!(!hosted.permits("openai", "gpt-6-luna", "demo", TOPIC_A));
    // The criteria are a record, never a permission input.
    let with_criteria = DataProcessingApprovalSet {
        criteria: criteria(),
        ..approval.clone()
    };
    assert!(with_criteria.permits("openai", "gpt-6-luna", "demo", TOPIC_A));
    assert!(criteria().is_recorded());
    assert!(!ApprovalCriteria::default().is_recorded());
}

#[test]
fn criteria_are_complete_only_with_every_part() {
    assert_eq!(criteria().validate_complete(), Ok(()));
    for (broken, field) in [
        (
            ApprovalCriteria {
                training_use_excluded: Some(false),
                ..criteria()
            },
            "training_use_excluded",
        ),
        (
            ApprovalCriteria {
                abuse_log_retention_accepted: None,
                ..criteria()
            },
            "abuse_log_retention_accepted",
        ),
        (
            ApprovalCriteria {
                abuse_log_note: Some("   ".into()),
                ..criteria()
            },
            "abuse_log_note",
        ),
        (
            ApprovalCriteria {
                subprocessors_reviewed_on: Some("07-12-2026".into()),
                ..criteria()
            },
            "subprocessors_reviewed_on",
        ),
        (
            ApprovalCriteria {
                subprocessors_reviewed_on: Some("2026-13-07".into()),
                ..criteria()
            },
            "subprocessors_reviewed_on",
        ),
    ] {
        assert_eq!(
            broken.validate_complete(),
            Err(DataProcessingError::Criteria(field))
        );
    }
}

#[test]
fn deciding_rejects_empty_key_parts_and_keeps_everything_else() {
    let command = SetDataProcessingApproval {
        topic_id: TOPIC_A,
        provider: "openai".into(),
        model_id: "gpt-6-luna".into(),
        purpose: "demo".into(),
        store_responses: false,
        hosted_tools: vec![],
        approver_id: OWNER,
        criteria: criteria(),
    };
    let event = decide_set(command.clone()).expect("approval");
    assert_eq!(event.topic_id, TOPIC_A);
    assert_eq!(event.criteria, criteria());
    assert_eq!(
        decide_set(SetDataProcessingApproval {
            model_id: " ".into(),
            ..command
        }),
        Err(DataProcessingError::Empty("model_id"))
    );
    assert_eq!(
        decide_revoke(RevokeDataProcessingApproval {
            topic_id: TOPIC_A,
            provider: "openai".into(),
            purpose: String::new(),
            revoked_by: OWNER,
        }),
        Err(DataProcessingError::Empty("purpose"))
    );
}

#[test]
fn the_operator_command_makes_one_keyed_approval_per_distinct_topic() {
    let events = decide(ApproveDataProcessing {
        provider: "openai".into(),
        model_id: "gpt-6-luna".into(),
        purpose: "demo".into(),
        store_responses: false,
        hosted_tools: vec![],
        approver_id: OWNER,
        approved_topic_ids: vec![TOPIC_B, TOPIC_A, TOPIC_B],
        criteria: ApprovalCriteria::default(),
    });
    assert_eq!(
        events
            .iter()
            .map(|event| event.topic_id)
            .collect::<Vec<_>>(),
        vec![TOPIC_B, TOPIC_A]
    );
}

fn fold(events: &[DomainEvent]) -> ApprovalBook {
    let mut book = ApprovalBook::default();
    for (index, event) in events.iter().enumerate() {
        book.apply(event, LedgerPosition(index as u64 + 1));
    }
    book
}

#[test]
fn keys_replace_alone_count_versions_and_keep_withdrawn_settings() {
    let book = fold(&[
        DomainEvent::DataProcessingApprovalSet(set(TOPIC_A, "model-1")),
        DomainEvent::DataProcessingApprovalSet(set(TOPIC_B, "model-b")),
        DomainEvent::DataProcessingApprovalSet(set(TOPIC_A, "model-2")),
    ]);
    let a = book.key(TOPIC_A, "openai", "demo").expect("key a");
    assert_eq!(
        (a.version, a.approval.model_id.as_str(), a.position),
        (2, "model-2", LedgerPosition(3))
    );
    let b = book.key(TOPIC_B, "openai", "demo").expect("key b");
    assert_eq!((b.version, b.approval.model_id.as_str()), (1, "model-b"));
    assert_eq!(book.topic_keys(TOPIC_A).len(), 1);

    let book = fold(&[
        DomainEvent::DataProcessingApprovalSet(set(TOPIC_A, "model-1")),
        DomainEvent::DataProcessingApprovalSet(set(TOPIC_B, "model-b")),
        DomainEvent::DataProcessingApprovalRevoked(revoked(TOPIC_A)),
    ]);
    let a = book.key(TOPIC_A, "openai", "demo").expect("key a");
    assert_eq!(a.version, 2);
    assert_eq!(a.revoked_by, Some(OWNER));
    assert!(a.current().is_none(), "a withdrawn key permits nothing");
    assert_eq!(
        a.approval.model_id, "model-1",
        "the withdrawn settings stay"
    );
    assert!(book
        .key(TOPIC_B, "openai", "demo")
        .and_then(|state| state.current())
        .is_some());

    let book = fold(&[
        DomainEvent::DataProcessingApprovalSet(set(TOPIC_A, "model-1")),
        DomainEvent::DataProcessingApprovalRevoked(revoked(TOPIC_A)),
        DomainEvent::DataProcessingApprovalSet(set(TOPIC_A, "model-3")),
    ]);
    let a = book.key(TOPIC_A, "openai", "demo").expect("key a");
    assert_eq!(a.version, 3, "approving again raises the version again");
    assert_eq!(
        a.current().map(|approval| approval.model_id.as_str()),
        Some("model-3")
    );
}

#[test]
fn withdrawing_a_key_nobody_approved_changes_nothing() {
    let book = fold(&[DomainEvent::DataProcessingApprovalRevoked(revoked(TOPIC_A))]);
    assert!(book.key(TOPIC_A, "openai", "demo").is_none());
}

#[test]
fn only_the_last_earlier_list_seeds_the_keys() {
    let book = fold(&[
        DomainEvent::DataProcessingApproved(list("legacy-1", vec![TOPIC_A, TOPIC_B])),
        DomainEvent::DataProcessingApproved(list("legacy-2", vec![TOPIC_B])),
    ]);
    assert!(
        book.key(TOPIC_A, "openai", "demo").is_none(),
        "an earlier list grants nothing"
    );
    let b = book.key(TOPIC_B, "openai", "demo").expect("seeded key");
    assert_eq!((b.version, b.approval.model_id.as_str()), (1, "legacy-2"));
    assert_eq!(b.position, LedgerPosition(2));
    assert!(b.current().is_some());

    // Keyed approvals recorded after the cutover replace the seeded key.
    let book = fold(&[
        DomainEvent::DataProcessingApproved(list("legacy", vec![TOPIC_A])),
        DomainEvent::DataProcessingApprovalSet(set(TOPIC_A, "keyed")),
    ]);
    let a = book.key(TOPIC_A, "openai", "demo").expect("key");
    assert_eq!((a.version, a.approval.model_id.as_str()), (2, "keyed"));
}
