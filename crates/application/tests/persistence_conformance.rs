// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Runs the backend-neutral persistence contract against the memory backend.

use async_trait::async_trait;
use ideapot_application::testkit::{
    commit_memory::MemoryCommitPort,
    conformance::persistence::{
        self, CommitHold, CommitStage, PersistenceHarness, PersistencePorts,
    },
};
use ideapot_kernel::Uuid;
use parking_lot::Mutex;
use std::sync::Arc;

#[derive(Default)]
struct MemoryHarness(Mutex<Option<Arc<MemoryCommitPort>>>);

#[async_trait]
impl PersistenceHarness for MemoryHarness {
    async fn fresh(&self) -> PersistencePorts {
        let store = Arc::new(MemoryCommitPort::default());
        *self.0.lock() = Some(store.clone());
        PersistencePorts {
            commit: store.clone(),
            content: store.clone(),
            reader: store.clone(),
            projections: store,
        }
    }
    async fn fail_next_commit_at(&self, stage: CommitStage) {
        self.0
            .lock()
            .as_ref()
            .expect("fresh store")
            .fail_next_commit_at(stage);
    }
    async fn hold_next_commit_at(&self, stage: CommitStage) -> Box<dyn CommitHold> {
        self.0
            .lock()
            .as_ref()
            .expect("fresh store")
            .hold_next_commit_at(stage)
    }
    fn fixture_principals(&self) -> Vec<Uuid> {
        vec![Uuid::from_u128(1)]
    }
}

// The harness writes a transcript for cross-backend conformance comparison.
#[allow(clippy::disallowed_methods)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn persistence_conformance() {
    let transcript = persistence::run(&MemoryHarness::default()).await;
    if let Some(path) = std::env::var_os("IDEAPOT_CONFORMANCE_REPORT") {
        std::fs::write(path, &transcript).expect("write memory conformance transcript");
    }
    println!("{transcript}");
}
