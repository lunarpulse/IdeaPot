// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! ideapot-daemon — composition root #2: background maintenance.
//!
//! AD-12 attachment cleanup: every `cleanup_interval_seconds` of the versioned
//! attachment lifecycle, reclaim upload reservations that expired unused —
//! claim them, delete their blobs, prove each key absent, mark them reclaimed.
//! `IDEAPOT_BACKEND` selects PostgreSQL (default, `DATABASE_URL`) or the shared
//! Turso dev database (`IDEAPOT_TURSO_DB_PATH`, never migrated here);
//! `IDEAPOT_BLOB_BACKEND` selects the blob directory (`local`, default) or a
//! checked S3 bucket (`s3`). The proof of absence counts only when the store is
//! the one the ledger is bound to (`deletion-store bind`, read on every pass):
//! otherwise the reservation stays `Reclaiming` and is reported failed. `--once`
//! runs a single pass, prints its summary and exits non-zero when a reservation
//! could not be reclaimed.

use std::{error::Error, sync::Arc, time::Duration};

use ideapot_adapters::{blob_backend::blob_identity_store_from_env, determinism::SystemClock};
use ideapot_application::{
    attachment_lifecycle::{attachment_lifecycle, AttachmentLifecycle},
    services::attachments::{reclaim_expired, ReclaimReport},
    BlobEraserPort, BoundBlobEraser, ClockPort, ContentStorePort, RetentionTrackerPort,
};

const USAGE: &str = "usage: ideapot-daemon [--once]";

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("ideapot-daemon: {error}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let once = match (args.next().as_deref(), args.next()) {
        (None, None) => false,
        (Some("--once"), None) => true,
        _ => return Err(USAGE.into()),
    };
    let lifecycle = attachment_lifecycle()?;
    // Same override as the app (`IDEAPOT_INPUT_BUDGET_PATH`): a bad file stops startup.
    ideapot_adapters::input_budget_file::install_from_env()?;
    let identity = blob_identity_store_from_env().await?;
    let (content, retention) = open_content().await?;
    let blobs = BoundBlobEraser::live(identity, retention);
    let clock = SystemClock::default();
    if once {
        let report = reclaim_expired(content.as_ref(), &blobs, &clock, lifecycle).await?;
        print_report(&report);
        if !report.failed.is_empty() {
            return Err(format!(
                "{} reservation(s) left reclaiming; the next pass retries them",
                report.failed.len()
            )
            .into());
        }
        return Ok(());
    }
    serve(content.as_ref(), &blobs, &clock, lifecycle).await
}

/// The reservation store of the configured backend, and the same backend as
/// the ledger's statements tracker (where the blob store binding is read).
async fn open_content(
) -> Result<(Arc<dyn ContentStorePort>, Arc<dyn RetentionTrackerPort>), Box<dyn Error>> {
    if std::env::var("IDEAPOT_BACKEND").as_deref() == Ok("turso") {
        let path = std::env::var("IDEAPOT_TURSO_DB_PATH")
            .map_err(|_| "IDEAPOT_TURSO_DB_PATH must be set to a Turso database file path")?;
        // The server owns migrations; the daemon joins the shared dev
        // database like the CLI does.
        let database = ideapot_adapters::turso::open_dev_database(&path).await?;
        let commit = Arc::new(ideapot_adapters::turso::TursoCommit::new_dev(
            database, &path,
        )?);
        let content: Arc<dyn ContentStorePort> = commit.clone();
        let retention: Arc<dyn RetentionTrackerPort> = commit;
        Ok((content, retention))
    } else {
        let database_url = std::env::var("DATABASE_URL")
            .map_err(|_| "DATABASE_URL must be set to a PostgreSQL connection string")?;
        // Lazy: the loop tolerates a database that is not up yet.
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(2)
            .connect_lazy(&database_url)?;
        let store = Arc::new(ideapot_adapters::pg::topic_store::PgTopicStore::from_env(
            pool,
        )?);
        let content: Arc<dyn ContentStorePort> = store.clone();
        let retention: Arc<dyn RetentionTrackerPort> = store;
        Ok((content, retention))
    }
}

/// Runs a cleanup pass every interval until SIGTERM or Ctrl-C. A failed pass
/// (database unavailable or busy, blob store errors) is reported and retried
/// on the next interval; reclaiming rows resume where they stopped.
async fn serve(
    content: &dyn ContentStorePort,
    blobs: &dyn BlobEraserPort,
    clock: &dyn ClockPort,
    lifecycle: &AttachmentLifecycle,
) -> Result<(), Box<dyn Error>> {
    let interval = Duration::from_secs(lifecycle.cleanup_interval_seconds);
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    eprintln!(
        "ideapot-daemon: attachment cleanup every {}s (reservation TTL {}s, batch {})",
        lifecycle.cleanup_interval_seconds,
        lifecycle.reservation_ttl_seconds,
        lifecycle.cleanup_batch_size
    );
    loop {
        match reclaim_expired(content, blobs, clock, lifecycle).await {
            Ok(report) if report.reclaimed.is_empty() && report.failed.is_empty() => {}
            Ok(report) => print_report(&report),
            Err(error) => eprintln!("ideapot-daemon: cleanup pass failed: {error:?}"),
        }
        tokio::select! {
            () = tokio::time::sleep(interval) => {}
            _ = terminate.recv() => return Ok(()),
            _ = tokio::signal::ctrl_c() => return Ok(()),
        }
    }
}

fn print_report(report: &ReclaimReport) {
    println!(
        "attachment cleanup: reclaimed={} failed={}",
        report.reclaimed.len(),
        report.failed.len()
    );
    for key in &report.reclaimed {
        println!("reclaimed {key}");
    }
    for (key, error) in &report.failed {
        eprintln!("ideapot-daemon: {key} left reclaiming: {error}");
    }
}
