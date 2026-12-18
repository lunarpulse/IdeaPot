// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Local filesystem [`BlobStorePort`] for development and the compose e2e
//! profiles. Each blob is one file named by its key under the root directory;
//! writes go to a unique temporary file first and are then published under the
//! key without clobbering, so a reader never sees a partially written blob and
//! a key never silently changes bytes. The temporary file is `.<key>.<32 hex>.tmp`
//! and is unlinked best-effort after publishing; `delete` removes every such
//! staging link of the key together with the key's file, and the per-key proof
//! of erasure refuses while either exists.

use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
};

use async_trait::async_trait;
use ideapot_application::ports::blob_store::{decode_store_id, encode_store_id};
use ideapot_application::{
    BlobEraserPort, BlobKey, BlobRef, BlobStoreError, BlobStoreIdentityPort, BlobStorePort, Uuid,
    STORE_ID_NAME,
};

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

    fn marker_path(&self) -> PathBuf {
        self.root.join(STORE_ID_NAME)
    }

    /// The staging files `put` left for `key` (`.<key>.<32 hex>.tmp`), and
    /// only those: another key's files and staging files never match. A
    /// missing root holds none; a root that cannot be read is `Storage`.
    async fn staging_links(&self, key: &BlobKey) -> Result<Vec<PathBuf>, BlobStoreError> {
        let mut entries = match tokio::fs::read_dir(&self.root).await {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(storage(error)),
        };
        let prefix = format!(".{key}.");
        let mut links = Vec::new();
        while let Some(entry) = entries.next_entry().await.map_err(storage)? {
            let name = entry.file_name();
            if name
                .to_str()
                .is_some_and(|name| is_staging_name(name, &prefix))
            {
                links.push(entry.path());
            }
        }
        Ok(links)
    }
}

fn storage(error: std::io::Error) -> BlobStoreError {
    BlobStoreError::Storage(error.to_string())
}

/// The name `put` stages the bytes of `key` under: `.<key>.<32 hex>.tmp`.
fn staging_name(key: &BlobKey, id: Uuid) -> String {
    format!(".{key}.{}.tmp", id.simple())
}

/// Whether `name` is `<prefix><32 hex>.tmp`, the staging name `put` gives a
/// key (`prefix` is `.<key>.`).
fn is_staging_name(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .and_then(|rest| rest.strip_suffix(".tmp"))
        .is_some_and(|id| id.len() == 32 && id.bytes().all(|byte| byte.is_ascii_hexdigit()))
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
        let temporary = self.root.join(staging_name(&key, Uuid::new_v4()));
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

    /// Removes the key's staging links first, then its file: the bytes are
    /// gone from every name `put` could have given them.
    async fn delete(&self, key: &BlobKey) -> Result<(), BlobStoreError> {
        for link in self.staging_links(key).await? {
            match tokio::fs::remove_file(&link).await {
                Ok(()) => {}
                // `put` unlinked it meanwhile.
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(storage(error)),
            }
        }
        match tokio::fs::remove_file(self.path(key)).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            Err(error) => Err(storage(error)),
        }
    }
}

/// The store keeps no history: a key's bytes live only in its file and in
/// the staging links of `put`, so bucket-level there is nothing to confirm.
#[async_trait]
impl BlobEraserPort for LocalBlobStore {
    async fn confirm_unretained(&self) -> Result<(), BlobStoreError> {
        Ok(())
    }

    /// Per-key proof: `Integrity` while the key's file or one of its staging
    /// links (`.<key>.<32 hex>.tmp`, which `put` unlinks only best-effort)
    /// exists, `Storage` when the root cannot be read. A missing root holds
    /// nothing.
    async fn confirm_key_unretained(&self, key: &BlobKey) -> Result<(), BlobStoreError> {
        if !self.staging_links(key).await?.is_empty() {
            return Err(BlobStoreError::Integrity(format!(
                "a staging file of key {key} still exists"
            )));
        }
        if tokio::fs::try_exists(self.path(key))
            .await
            .map_err(storage)?
        {
            return Err(BlobStoreError::Integrity(format!(
                "key {key} still holds a file"
            )));
        }
        Ok(())
    }
}

/// The marker is the file `<root>/.ideapot-store-id`. An attachment key is a
/// hyphenated UUID, so no attachment names it.
#[async_trait]
impl BlobStoreIdentityPort for LocalBlobStore {
    async fn read_identity(&self) -> Result<Option<Uuid>, BlobStoreError> {
        match read_existing(&self.marker_path()).await? {
            Some(bytes) => decode_store_id(&bytes).map(Some),
            None => Ok(None),
        }
    }

    /// Writes the marker to a temporary file and publishes it with a hard link,
    /// which fails when a marker exists: a reader never sees a partial marker
    /// and an existing one is never replaced.
    async fn write_identity(&self, id: Uuid) -> Result<(), BlobStoreError> {
        tokio::fs::create_dir_all(&self.root)
            .await
            .map_err(storage)?;
        let temporary = self
            .root
            .join(format!(".{STORE_ID_NAME}.{}.tmp", Uuid::new_v4().simple()));
        if let Err(error) = tokio::fs::write(&temporary, encode_store_id(id)).await {
            let _ = tokio::fs::remove_file(&temporary).await;
            return Err(storage(error));
        }
        let published = tokio::fs::hard_link(&temporary, self.marker_path()).await;
        let _ = tokio::fs::remove_file(&temporary).await;
        match published {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => Err(
                BlobStoreError::Integrity("the store identity marker exists already".into()),
            ),
            Err(error) => Err(storage(error)),
        }
    }

    /// Any entry but the marker and the `.*.tmp` staging files of a write.
    async fn holds_objects(&self) -> Result<bool, BlobStoreError> {
        let mut entries = match tokio::fs::read_dir(&self.root).await {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(storage(error)),
        };
        while let Some(entry) = entries.next_entry().await.map_err(storage)? {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let staging = name.starts_with('.') && name.ends_with(".tmp");
            if name != STORE_ID_NAME && !staging {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `delete` and the per-key proof find the names `put` stages under.
    #[test]
    fn the_name_put_stages_under_is_the_name_the_proof_looks_for() {
        let key = BlobKey(Uuid::from_u128(0x3106));
        let name = staging_name(&key, Uuid::new_v4());
        assert!(is_staging_name(&name, &format!(".{key}.")), "{name}");
        let other = BlobKey(Uuid::from_u128(0x3107));
        assert!(!is_staging_name(&name, &format!(".{other}.")), "{name}");
    }
}
