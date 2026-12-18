// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Recovery replay (13.18) on the Turso engine: the shared scenario of
//! `testkit::recovery_replay_scenario`, run against real Turso stores (an old
//! dump plus the recovery record ends up denying what was restricted).

#![allow(clippy::expect_used)]

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use ideapot_adapters::turso::{migrate, TursoCommit, TursoTopicStore};
use ideapot_application::{
    ports::{ContentEraserPort, ContentStorePort},
    testkit::{
        conformance::persistence::PersistencePorts,
        recovery_replay_scenario::{
            recovery_deletion_scenario, recovery_replay_scenario, recovery_rerequest_scenario,
            recovery_unaccepted_scenario,
        },
    },
    Uuid,
};

fn legacy_store(commit: TursoCommit) -> TursoTopicStore {
    // The topic store reads its cursor key from the runtime environment.
    std::env::set_var("CURSOR_KEY", hex::encode([9u8; 32]));
    TursoTopicStore::new(commit).expect("topic store")
}

async fn fresh_ports(files: &Mutex<Vec<PathBuf>>) -> PersistencePorts {
    fresh_with_eraser(files).await.0
}

/// The ports and the deleting role of the same Turso store.
async fn fresh_with_eraser(
    files: &Mutex<Vec<PathBuf>>,
) -> (PersistencePorts, Arc<dyn ContentEraserPort>) {
    let path = std::env::temp_dir().join(format!("ideapot-turso-recovery-{}.db", Uuid::new_v4()));
    files.lock().expect("file registry").push(path.clone());
    let database = Arc::new(
        turso::Builder::new_local(path.to_str().expect("utf-8 temp path"))
            .build()
            .await
            .expect("open turso database"),
    );
    migrate(&database).await.expect("turso migrations");
    let commit = TursoCommit::new(database);
    let eraser: Arc<dyn ContentEraserPort> = Arc::new(commit.clone());
    let ports = PersistencePorts {
        commit: Arc::new(commit.clone()),
        content: Arc::new(commit.clone()) as Arc<dyn ContentStorePort>,
        reader: Arc::new(commit.ledger()),
        projections: Arc::new(commit.projections()),
        workbench: Arc::new(legacy_store(commit.clone())),
        notification_policy: Arc::new(legacy_store(commit.clone())),
        access: Arc::new(legacy_store(commit.clone())),
        data_processing: Arc::new(legacy_store(commit.clone())),
        sessions: Arc::new(legacy_store(commit)),
    };
    (ports, eraser)
}

// The test removes its own temporary database files.
#[allow(clippy::disallowed_methods)]
fn remove_files(files: &Mutex<Vec<PathBuf>>) {
    for path in files.lock().expect("file registry").iter() {
        for suffix in ["", "-wal", "-shm", "-log"] {
            let path = PathBuf::from(format!("{}{suffix}", path.display()));
            match std::fs::remove_file(path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => panic!("temporary database cleanup: {e}"),
            }
        }
    }
}

#[tokio::test]
async fn recovery_replay_scenario_holds_on_turso() {
    let files = Arc::new(Mutex::new(Vec::new()));
    let shared = files.clone();
    recovery_replay_scenario(move || {
        let files = shared.clone();
        async move { fresh_ports(&files).await }
    })
    .await;
    remove_files(&files);
}

#[tokio::test]
async fn recovery_rerequest_scenario_holds_on_turso() {
    let files = Arc::new(Mutex::new(Vec::new()));
    let shared = files.clone();
    recovery_rerequest_scenario(move || {
        let files = shared.clone();
        async move { fresh_with_eraser(&files).await }
    })
    .await;
    remove_files(&files);
}

#[tokio::test]
async fn recovery_unaccepted_scenario_holds_on_turso() {
    let files = Arc::new(Mutex::new(Vec::new()));
    let shared = files.clone();
    recovery_unaccepted_scenario(move || {
        let files = shared.clone();
        async move { fresh_with_eraser(&files).await }
    })
    .await;
    remove_files(&files);
}

#[tokio::test]
async fn recovery_deletion_scenario_holds_on_turso() {
    let files = Arc::new(Mutex::new(Vec::new()));
    let shared = files.clone();
    recovery_deletion_scenario(move || {
        let files = shared.clone();
        async move { fresh_with_eraser(&files).await }
    })
    .await;
    remove_files(&files);
}
