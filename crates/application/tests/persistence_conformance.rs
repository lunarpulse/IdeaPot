// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Runs the backend-neutral persistence contract against the memory backend.

use ideapot_application::testkit::{
    commit_memory::MemoryPersistenceHarness, conformance::persistence,
};

// The harness writes a transcript for cross-backend conformance comparison.
#[allow(clippy::disallowed_methods)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn persistence_conformance() {
    let transcript = persistence::run(&MemoryPersistenceHarness::default()).await;
    if let Some(path) = std::env::var_os("IDEAPOT_CONFORMANCE_REPORT") {
        std::fs::write(path, &transcript).expect("write memory conformance transcript");
    }
    println!("{transcript}");
}

#[allow(clippy::disallowed_methods)]
#[tokio::test]
async fn model_admission_conformance() {
    let transcript = persistence::run_model_admission(&MemoryPersistenceHarness::default()).await;
    if let Some(path) = std::env::var_os("IDEAPOT_CONFORMANCE_REPORT") {
        std::fs::write(persistence::model_admission_report(&path), &transcript)
            .expect("write memory model-admission transcript");
    }
    println!("{transcript}");
}

#[allow(clippy::disallowed_methods)]
#[tokio::test]
async fn material_deletion_conformance() {
    let transcript = persistence::run_material_deletion(&MemoryPersistenceHarness::default()).await;
    if let Some(path) = std::env::var_os("IDEAPOT_CONFORMANCE_REPORT") {
        std::fs::write(persistence::material_deletion_report(&path), &transcript)
            .expect("write memory material-deletion transcript");
    }
    println!("{transcript}");
}

#[allow(clippy::disallowed_methods)]
#[tokio::test]
async fn ai_receipt_conformance() {
    let transcript = persistence::run_ai_receipt(&MemoryPersistenceHarness::default()).await;
    println!("{transcript}");
}

#[allow(clippy::disallowed_methods)]
#[tokio::test]
async fn stored_derivative_conformance() {
    let transcript = persistence::run_stored_derivative(&MemoryPersistenceHarness::default()).await;
    println!("{transcript}");
}

#[allow(clippy::disallowed_methods)]
#[tokio::test]
async fn retention_tracking_conformance() {
    let transcript =
        persistence::run_retention_tracking(&MemoryPersistenceHarness::default()).await;
    if let Some(path) = std::env::var_os("IDEAPOT_CONFORMANCE_REPORT") {
        std::fs::write(persistence::retention_tracking_report(&path), &transcript)
            .expect("write memory retention-tracking transcript");
    }
    println!("{transcript}");
}

#[allow(clippy::disallowed_methods)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn store_order_conformance() {
    let transcript = persistence::run_store_order(&MemoryPersistenceHarness::default()).await;
    if let Some(path) = std::env::var_os("IDEAPOT_CONFORMANCE_REPORT") {
        std::fs::write(persistence::store_order_report(&path), &transcript)
            .expect("write memory store-order transcript");
    }
    println!("{transcript}");
}
