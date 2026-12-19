// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The daemon reclaims an expired upload reservation only through the blob
//! store the ledger is bound to (8.37).
//!
//! Process tests of `ideapot-daemon --once` over a Turso ledger file holding
//! one expired reservation whose object sits in the local blob directory A,
//! the store the ledger is bound to. The daemon is pointed at another store
//! (an empty directory, a directory marked by another installation) or runs
//! against an unbound ledger: the reservation must stay `Reclaiming`, the pass
//! is reported failed and exits non-zero, and nothing is marked in the wrong
//! store. With the right bound store the same reservation is reclaimed, also
//! on the pass after the operator binds a running installation.
// The sandbox is a real temporary directory managed with std::fs.
#![allow(clippy::disallowed_methods, clippy::disallowed_types)]
#![allow(clippy::expect_used)]

use std::{
    path::PathBuf,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

use ideapot_adapters::{
    local_blob::LocalBlobStore,
    turso::{migrate, open_dev_database, TursoCommit},
};
use ideapot_application::{
    AttachmentReservation, BlobKey, BlobRef, BlobStoreError, BlobStoreIdentityPort, BlobStorePort,
    ContentStorePort, ReservationState, RetentionTrackerPort,
};
use ideapot_kernel::Uuid;

/// The id the ledger is bound to and directory A is marked with.
const STORE_A: Uuid = Uuid::from_u128(0x37_0001);
/// The id of another installation.
const OTHER_INSTALLATION: Uuid = Uuid::from_u128(0x37_0002);

struct Sandbox(PathBuf);

impl Sandbox {
    fn new() -> Self {
        let path =
            std::env::temp_dir().join(format!("ideapot-daemon-blob-binding-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&path).expect("sandbox");
        Self(path)
    }

    fn text(&self, name: &str) -> String {
        self.0.join(name).to_str().expect("utf-8 path").to_owned()
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Outcome {
    code: i32,
    stdout: String,
    stderr: String,
}

/// A migrated ledger with one reservation that expired long ago, and the blob
/// directories `a` (marked [`STORE_A`], holding the reserved key's object) and
/// `b` (empty). The ledger is not bound yet.
struct Scene {
    sandbox: Sandbox,
    key: BlobKey,
    original: BlobRef,
    bytes: Vec<u8>,
}

impl Scene {
    async fn new() -> Self {
        let sandbox = Sandbox::new();
        let a = LocalBlobStore::new(sandbox.text("a"));
        a.write_identity(STORE_A).await.expect("mark store A");
        std::fs::create_dir_all(sandbox.text("b")).expect("directory B");
        let key = BlobKey(Uuid::new_v4());
        let bytes = b"%PDF-1.4\n% the bytes of an abandoned upload\n%%EOF\n".to_vec();
        let original = a.put(key, bytes.clone()).await.expect("write the object");

        let database = open_dev_database(&sandbox.text("ledger.db"))
            .await
            .expect("open ledger");
        migrate(&database).await.expect("migrate ledger");
        let now = i64::try_from(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("after the epoch")
                .as_micros(),
        )
        .expect("micros fit");
        TursoCommit::new(database)
            .reserve_attachment(&AttachmentReservation {
                key,
                principal_id: Uuid::new_v4(),
                topic_id: Uuid::new_v4(),
                state: ReservationState::Reserved,
                reserved_at_micros: now - 7_200_000_000,
                expires_at_micros: now - 3_600_000_000,
                target_material_id: None,
            })
            .await
            .expect("reserve the key");
        Self {
            sandbox,
            key,
            original,
            bytes,
        }
    }

    fn a(&self) -> LocalBlobStore {
        LocalBlobStore::new(self.sandbox.text("a"))
    }

    fn b(&self) -> LocalBlobStore {
        LocalBlobStore::new(self.sandbox.text("b"))
    }

    async fn ledger(&self) -> TursoCommit {
        let database = open_dev_database(&self.sandbox.text("ledger.db"))
            .await
            .expect("open ledger");
        TursoCommit::new(database)
    }

    /// The operator ran `deletion-store bind` for directory A.
    async fn bind_ledger_to_a(&self) {
        let bound = self
            .ledger()
            .await
            .bind_blob_store(STORE_A)
            .await
            .expect("bind the ledger");
        assert_eq!(bound, STORE_A);
    }

    async fn state(&self) -> ReservationState {
        self.ledger()
            .await
            .reservation(&self.key)
            .await
            .expect("read the reservation")
            .expect("the reservation exists")
            .state
    }

    /// One `ideapot-daemon --once` pass with the blob directory `dir`.
    fn daemon(&self, dir: &str) -> Outcome {
        let output = Command::new(env!("CARGO_BIN_EXE_ideapot-daemon"))
            .arg("--once")
            .env_clear()
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("HOME", &self.sandbox.0)
            .env("IDEAPOT_BACKEND", "turso")
            .env("IDEAPOT_TURSO_DB_PATH", self.sandbox.text("ledger.db"))
            .env("IDEAPOT_BLOB_DIR", self.sandbox.text(dir))
            .output()
            .expect("run ideapot-daemon");
        Outcome {
            code: output.status.code().expect("exit code"),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }

    /// The pass reclaims nothing: it exits non-zero, reports the reservation
    /// failed and leaves the row `Reclaiming`.
    async fn assert_left_reclaiming(&self, outcome: &Outcome) {
        assert_ne!(
            outcome.code, 0,
            "stdout: {} stderr: {}",
            outcome.stdout, outcome.stderr
        );
        assert!(
            outcome.stdout.contains("reclaimed=0 failed=1"),
            "stdout: {} stderr: {}",
            outcome.stdout,
            outcome.stderr
        );
        assert!(
            outcome.stderr.contains("left reclaiming"),
            "stderr: {}",
            outcome.stderr
        );
        assert_eq!(self.state().await, ReservationState::Reclaiming);
    }

    /// The pass reclaims the reservation: exit 0 and the row is `Reclaimed`.
    async fn assert_reclaimed(&self, outcome: &Outcome) {
        assert_eq!(
            outcome.code, 0,
            "stdout: {} stderr: {}",
            outcome.stdout, outcome.stderr
        );
        assert!(
            outcome.stdout.contains("reclaimed=1 failed=0"),
            "stdout: {}",
            outcome.stdout
        );
        assert_eq!(self.state().await, ReservationState::Reclaimed);
    }

    async fn assert_original_in_a(&self) {
        assert_eq!(
            self.a()
                .get(&self.original)
                .await
                .expect("A keeps the object"),
            self.bytes
        );
    }

    async fn assert_original_gone_from_a(&self) {
        assert!(matches!(
            self.a().get(&self.original).await,
            Err(BlobStoreError::Missing(key)) if key == self.key
        ));
    }
}

/// Directory B is not the ledger's store: the reservation is not reclaimed
/// through it, the next pass on the right store is.
async fn assert_wrong_store_reclaims_nothing(scene: &Scene) {
    scene.bind_ledger_to_a().await;
    let wrong = scene.daemon("b");
    scene.assert_left_reclaiming(&wrong).await;
    scene.assert_original_in_a().await;
    // Another pass on the same wrong store changes nothing.
    let again = scene.daemon("b");
    scene.assert_left_reclaiming(&again).await;
    scene.assert_original_in_a().await;
    // The row is retried and finished on the pass through the bound store.
    let right = scene.daemon("a");
    scene.assert_reclaimed(&right).await;
    scene.assert_original_gone_from_a().await;
}

#[tokio::test]
async fn server_blob_binding_daemon_an_empty_store_does_not_reclaim() {
    let scene = Scene::new().await;
    assert_wrong_store_reclaims_nothing(&scene).await;
    // The passes through B created no marker and no object.
    let b = scene.b();
    assert_eq!(b.read_identity().await.expect("read B's marker"), None);
    assert!(!b.holds_objects().await.expect("list B"));
}

#[tokio::test]
async fn server_blob_binding_daemon_another_installations_store_does_not_reclaim() {
    let scene = Scene::new().await;
    scene
        .b()
        .write_identity(OTHER_INSTALLATION)
        .await
        .expect("mark B with another id");
    assert_wrong_store_reclaims_nothing(&scene).await;
    let b = scene.b();
    assert_eq!(
        b.read_identity().await.expect("read B's marker"),
        Some(OTHER_INSTALLATION)
    );
    assert!(!b.holds_objects().await.expect("list B"));
}

#[tokio::test]
async fn server_blob_binding_daemon_an_unbound_ledger_reclaims_only_after_the_operator_binds() {
    let scene = Scene::new().await;
    // Directory A is the right store, but the ledger was never bound (an
    // installation from before 8.30): nothing proves the key absent.
    let unbound = scene.daemon("a");
    scene.assert_left_reclaiming(&unbound).await;
    // The operator binds the installation; the next pass finishes the row.
    scene.bind_ledger_to_a().await;
    let bound = scene.daemon("a");
    scene.assert_reclaimed(&bound).await;
    scene.assert_original_gone_from_a().await;
}

#[tokio::test]
async fn server_blob_binding_daemon_the_ledgers_own_store_reclaims() {
    let scene = Scene::new().await;
    scene.bind_ledger_to_a().await;
    let outcome = scene.daemon("a");
    scene.assert_reclaimed(&outcome).await;
    scene.assert_original_gone_from_a().await;
    // The marker is the store's identity, not an object: it stays.
    assert_eq!(
        scene.a().read_identity().await.expect("read A's marker"),
        Some(STORE_A)
    );
}
