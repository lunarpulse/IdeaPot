// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Shared blob-store selection for the server, CLI and daemon composition
//! roots. `IDEAPOT_BLOB_BACKEND` picks `local` (default, `IDEAPOT_BLOB_DIR`)
//! or `s3` (`IDEAPOT_S3_*`, bucket checked before use; AD-12).

use std::sync::Arc;

use ideapot_application::BlobStorePort;

use crate::{local_blob::LocalBlobStore, s3_blob::S3BlobStore};

/// Environment variable selecting the blob backend.
pub const BLOB_BACKEND_ENV: &str = "IDEAPOT_BLOB_BACKEND";

/// The configured blob store; an `s3` bucket that versions or locks objects,
/// or cannot be inspected, is an error.
pub async fn blob_store_from_env() -> Result<Arc<dyn BlobStorePort>, String> {
    match std::env::var(BLOB_BACKEND_ENV).as_deref() {
        Ok("local") | Ok("") | Err(std::env::VarError::NotPresent) => {
            Ok(Arc::new(LocalBlobStore::from_env()?))
        }
        Ok("s3") => Ok(Arc::new(S3BlobStore::from_env().await?)),
        _ => Err(format!("{BLOB_BACKEND_ENV} must be local or s3")),
    }
}
