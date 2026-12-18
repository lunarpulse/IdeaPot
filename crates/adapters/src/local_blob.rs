// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Local filesystem [`BlobStorePort`] for development and the compose e2e
//! profiles. Each blob is one file named by its key under the root directory;
//! writes go to a unique temporary file first and are then published under the
//! key without clobbering, so a reader never sees a partially written blob and
//! a key never silently changes bytes.

use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
};

use async_trait::async_trait;
use ideapot_application::{BlobEraserPort, BlobKey, BlobRef, BlobStoreError, BlobStorePort, Uuid};

/// Environment variable naming the blob root directory.
pub const BLOB_DIR_ENV: &str = "IDEAPOT_BLOB_DIR";

#[derive(Debug, Clone)]
pub struct LocalBlobStore {
    root: PathBuf,
}

impl LocalBlobStore {
    /// Store rooted at `root`; the directory is created on first write.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Store rooted at `IDEAPOT_BLOB_DIR`.
    pub fn from_env() -> Result<Self, String> {
        match std::env::var(BLOB_DIR_ENV) {
            Ok(root) if !root.trim().is_empty() => Ok(Self::new(root)),
            _ => Err(format!("{BLOB_DIR_ENV} must name the blob directory")),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn path(&self, key: &BlobKey) -> PathBuf {
        self.root.join(key.to_string())
    }
}

fn storage(error: std::io::Error) -> BlobStoreError {
    BlobStoreError::Storage(error.to_string())
}

async fn read_existing(path: &Path) -> Result<Option<Vec<u8>>, BlobStoreError> {
    match tokio::fs::read(path).await {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(storage(error)),
    }
}

#[async_trait]
impl BlobStorePort for LocalBlobStore {
    async fn put(&self, key: BlobKey, bytes: Vec<u8>) -> Result<BlobRef, BlobStoreError> {
        let reference = BlobRef::of(key, &bytes);
        let path = self.path(&key);
        if let Some(existing) = read_existing(&path).await? {
            return if existing == bytes {
                Ok(reference)
            } else {
                Err(BlobStoreError::Integrity(format!(
                    "key {key} already holds different bytes"
                )))
            };
        }
        tokio::fs::create_dir_all(&self.root)
            .await
            .map_err(storage)?;
        let temporary = self
            .root
            .join(format!(".{key}.{}.tmp", Uuid::new_v4().simple()));
        if let Err(error) = tokio::fs::write(&temporary, &bytes).await {
            let _ = tokio::fs::remove_file(&temporary).await;
            return Err(storage(error));
        }
        let published = tokio::fs::hard_link(&temporary, &path).await;
        let _ = tokio::fs::remove_file(&temporary).await;
        match published {
            Ok(()) => Ok(reference),
            // A concurrent writer published first; accept only identical bytes.
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                match read_existing(&path).await? {
                    Some(existing) if existing == bytes => Ok(reference),
                    _ => Err(BlobStoreError::Integrity(format!(
                        "key {key} already holds different bytes"
                    ))),
                }
            }
            Err(error) => Err(storage(error)),
        }
    }

    async fn get(&self, reference: &BlobRef) -> Result<Vec<u8>, BlobStoreError> {
        let bytes = read_existing(&self.path(&reference.key))
            .await?
            .ok_or(BlobStoreError::Missing(reference.key))?;
        if reference.matches(&bytes) {
            Ok(bytes)
        } else {
            Err(BlobStoreError::Integrity(format!(
                "stored bytes for {} do not match the reference",
                reference.key
            )))
        }
    }

    async fn delete(&self, key: &BlobKey) -> Result<(), BlobStoreError> {
        match tokio::fs::remove_file(self.path(key)).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            Err(error) => Err(storage(error)),
        }
    }
}

/// A removed file keeps no bytes anywhere, so there is nothing to confirm.
#[async_trait]
impl BlobEraserPort for LocalBlobStore {
    async fn confirm_unretained(&self) -> Result<(), BlobStoreError> {
        Ok(())
    }

    /// A removed file keeps no bytes and no history under its key.
    async fn confirm_key_unretained(&self, _key: &BlobKey) -> Result<(), BlobStoreError> {
        Ok(())
    }
}
