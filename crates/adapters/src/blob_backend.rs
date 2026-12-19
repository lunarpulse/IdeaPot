// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Shared blob-store selection for the server, CLI and daemon composition
//! roots. `IDEAPOT_BLOB_BACKEND` picks `local` (default, `IDEAPOT_BLOB_DIR`)
//! or `s3` (`IDEAPOT_S3_*`, bucket checked before use; AD-12).

use std::sync::Arc;

use ideapot_application::{BlobStoreIdentityPort, BlobStorePort};

use crate::{local_blob::LocalBlobStore, s3_blob::S3BlobStore};

/// Environment variable selecting the blob backend.
pub const BLOB_BACKEND_ENV: &str = "IDEAPOT_BLOB_BACKEND";

/// The configured blob store; an `s3` bucket that versions or locks objects,
/// or cannot be inspected, is an error.
pub async fn blob_store_from_env() -> Result<Arc<dyn BlobStorePort>, String> {
    let store: Arc<dyn BlobStorePort> = blob_identity_store_from_env().await?;
    Ok(store)
}

/// The configured blob store with its identity marker (same selection and the
/// same bucket checks as [`blob_store_from_env`]), for the operator commands
/// that bind the ledger to a store, and for the server and daemon, which wrap
/// it in a `BoundBlobEraser` to read absence only from the bound one (8.37).
pub async fn blob_identity_store_from_env() -> Result<Arc<dyn BlobStoreIdentityPort>, String> {
    match std::env::var(BLOB_BACKEND_ENV).as_deref() {
        Ok("local") | Ok("") | Err(std::env::VarError::NotPresent) => {
            Ok(Arc::new(LocalBlobStore::from_env()?))
        }
        Ok("s3") => Ok(Arc::new(S3BlobStore::from_env().await?)),
        _ => Err(format!("{BLOB_BACKEND_ENV} must be local or s3")),
    }
}
