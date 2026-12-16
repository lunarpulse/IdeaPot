// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The deletion request at the delivery boundary: session-bound authority,
//! the recovery record as a precondition, and what each caller can read back.
#![cfg(feature = "server")]

use ideapot_application::RecoveryRecordPort;
use ideapot_application::{
    handle_membership, handle_open_topic,
    ports::{
        identity::{with_request_principal, RequestIdentity},
        RecoveryRecordError,
    },
    services::sharing_policy::{designate_sharing_admin, SharingPolicyCommandPorts},
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        recovery_memory::MemoryRecoveryRecord,
        render_stub::StubContentRenderPort,
    },
    MembershipAction, MembershipRequest, OpenTopicRequest, Principal, RecordingCommitPort,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};
use ideapot_web::{
    app_state::{init_app_state, AppState},
    workbench::{
        read_topic_workbench, read_workbench_material, read_workbench_material_state,
        submit_workbench,
    },
};
use ideapot_wire::workbench::*;
use std::sync::Arc;

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

async fn submit(
    who: Uuid,
    command_id: Uuid,
    topic_id: Uuid,
    action: WorkbenchActionWire,
) -> Result<WorkbenchResultWire, dioxus::prelude::ServerFnError> {
    with_request_principal(
        Some(actor(who)),
        submit_workbench(WorkbenchCommandWire {
            command_id,
            topic_id,
            action,
        }),
    )
    .await
}

fn memo(title: &str, audience: &str) -> WorkbenchActionWire {
    WorkbenchActionWire::RegisterMaterial {
        filename: "memo.md".into(),
        title: title.into(),
        body: format!("# {title} body"),
        audience: audience.into(),
        original_location: None,
        source_revision: None,
        authored_at_micros: None,
        attachment: None,
        interpretation: None,
        position: None,
        offline: None,
    }
}

fn delete(material: Uuid) -> WorkbenchActionWire {
    WorkbenchActionWire::RequestMaterialDeletion {
        material_id: material,
    }
}

#[tokio::test]
async fn the_request_is_judged_by_the_session_and_recorded_before_it_is_accepted() {
    let [owner, member, admin, outsider] = [20, 21, 22, 23].map(Uuid::from_u128);
    let store = Arc::new(MemoryCommitPort::default());
    let recorder = Arc::new(MemoryRecoveryRecord::default());
    recorder.init(Uuid::from_u128(0x5002)).await.unwrap();
    let ids = FakeId::new(100, 1000);
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &actor(owner),
        OpenTopicRequest {
            command_id: Uuid::now_v7(),
            title: "Deletion topic".into(),
            purpose: "Purpose".into(),
        },
    )
    .await
    .expect("open topic")
    .topic_id;
    for who in [member, admin] {
        handle_membership(
            store.as_ref(),
            store.clone(),
            &ids,
            clock.as_ref(),
            &actor(owner),
            MembershipRequest {
                command_id: Uuid::now_v7(),
                topic_id: topic,
                member_id: who,
                action: MembershipAction::Admit,
            },
        )
        .await
        .expect("admit");
    }
    designate_sharing_admin(
        SharingPolicyCommandPorts {
            commit: store.as_ref(),
            ledger: store.as_ref(),
            ids: &ids,
            clock: clock.as_ref(),
        },
        &actor(owner),
        admin,
        true,
        Uuid::now_v7(),
    )
    .await
    .expect("designate administrator");
    let (writer, reader) = make_in_memory_ledger();
    init_app_state(AppState {
        ledger_writer: Box::new(writer),
        ledger_reader: Box::new(reader),
        renderer: Box::new(StubContentRenderPort::new()),
        acquisition: Box::new(AcquisitionStub::with_error(
            ideapot_application::ports::acquisition::AcquisitionError::InvalidFormat(
                "unused".into(),
            ),
        )),
        id_port: Box::new(FakeId::new(500, 5000)),
        clock_port: clock.clone(),
        identity: Box::new(RequestIdentity),
        cursor: Arc::new(ideapot_adapters::cursor::ChaChaCursorToken::new([1; 32])),
        topic_commit: Some(Arc::new(RecordingCommitPort::new(
            store.clone(),
            recorder.clone(),
        ))),
        topic_content: Some(store.clone()),
        blob_store: Some(Arc::new(
            ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
        )),
        topic_access: Some(store.clone()),
        topic_list: None,
        workbench_read: Some(store.clone()),
        data_processing_read: None,
        ai_session_read: None,
        ai_model: None,
        ai_model_id: None,
        ai_question_limit: None,
        ai_context_input_budget: None,
        ai_stage_hook: None,
        durable_doorbell: Arc::new(|_| {}),
        extraction: Some(Arc::new(
            ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
        )),
        connector: None,
    });

    let target = submit(
        owner,
        Uuid::now_v7(),
        topic,
        memo("Target memo", "Topic members"),
    )
    .await
    .expect("target")
    .target_id;
    let control = submit(
        owner,
        Uuid::now_v7(),
        topic,
        memo("Control memo", "Topic members"),
    )
    .await
    .expect("control")
    .target_id;
    let hidden = submit(
        owner,
        Uuid::now_v7(),
        topic,
        memo("Hidden sentinel", "Only me"),
    )
    .await
    .expect("hidden")
    .target_id;
    let third = submit(
        owner,
        Uuid::now_v7(),
        topic,
        memo("Third memo", "Topic members"),
    )
    .await
    .expect("third")
    .target_id;

    // A reader, a stranger and an administrator who cannot see the material
    // are refused alike, and the refusal is the one a missing material gets.
    let events = store.events().len();
    let missing = submit(
        member,
        Uuid::now_v7(),
        topic,
        delete(Uuid::from_u128(0xdead)),
    )
    .await
    .expect_err("missing material")
    .to_string();
    for (who, material) in [
        (member, target),
        (outsider, target),
        (admin, hidden),
        (member, hidden),
    ] {
        let refused = submit(who, Uuid::now_v7(), topic, delete(material))
            .await
            .expect_err("refused")
            .to_string();
        assert_eq!(refused, missing);
        assert!(!refused.contains("Hidden sentinel"));
    }
    assert_eq!(store.events().len(), events);
    assert!(recorder.appended_effects().is_empty());

    // The registrant and the administrator are accepted; both are recorded.
    let key = Uuid::now_v7();
    let accepted = submit(owner, key, topic, delete(target))
        .await
        .expect("registrant request");
    assert_eq!(accepted.target_id, target);
    assert_eq!(
        submit(owner, key, topic, delete(target)).await.unwrap(),
        accepted,
        "a lost response is confirmed by the same request"
    );
    submit(admin, Uuid::now_v7(), topic, delete(control))
        .await
        .expect("administrator request");
    assert_eq!(recorder.appended_effects().len(), 2);

    // What each session reads back.
    let owner_view =
        with_request_principal(Some(actor(owner)), read_topic_workbench(topic.to_string()))
            .await
            .expect("owner view");
    assert_eq!(
        owner_view
            .pending_deletions
            .iter()
            .map(|row| row.material_id)
            .collect::<std::collections::BTreeSet<_>>(),
        std::collections::BTreeSet::from([target, control])
    );
    let reader_view =
        with_request_principal(Some(actor(member)), read_topic_workbench(topic.to_string()))
            .await
            .expect("member view");
    assert!(reader_view.pending_deletions.is_empty());
    let reader_json = serde_json::to_string(&reader_view).unwrap();
    for blocked in [target, control] {
        assert!(!reader_json.contains(&blocked.to_string()));
    }
    for (who, expected_pending) in [(owner, true), (admin, true), (member, false)] {
        let read = with_request_principal(
            Some(actor(who)),
            read_workbench_material_state(topic.to_string(), target.to_string(), None),
        )
        .await;
        if expected_pending {
            let pending = read.expect("progress");
            assert_eq!(
                pending,
                MaterialReadWire::Pending {
                    material_id: target
                }
            );
            assert!(!serde_json::to_string(&pending)
                .unwrap()
                .contains("Target memo"));
        } else {
            let error = read.expect_err("no text").to_string();
            assert!(!error.contains("Target memo"));
        }
        // The plain detail read never carries a blocked material's text.
        let plain = with_request_principal(
            Some(actor(who)),
            read_workbench_material(topic.to_string(), target.to_string(), Some(1)),
        )
        .await;
        assert!(plain.is_err());
    }

    // The recovery record failing: nothing is accepted and nothing is written;
    // the same command goes through once it recovers.
    let events = store.events().len();
    let effects = recorder.appended_effects().len();
    recorder.fail_next_appends(1, RecoveryRecordError::Unavailable("down".into()));
    let retry_key = Uuid::now_v7();
    let failed = submit(owner, retry_key, topic, delete(third))
        .await
        .expect_err("record down");
    assert!(!failed.to_string().contains("Third memo"));
    assert_eq!(store.events().len(), events);
    assert_eq!(recorder.appended_effects().len(), effects);
    submit(owner, retry_key, topic, delete(third))
        .await
        .expect("retry once the record is back");
    assert_eq!(recorder.appended_effects().len(), effects + 1);
}
