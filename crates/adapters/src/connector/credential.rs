// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The operator's connection secrets, read from files (epic 11).
//!
//! A secret is a file inside `IDEAPOT_CONNECTOR_SECRETS_DIR` named by the
//! connection's config. Every [`read`](ConnectorCredentialPort::read) reads
//! the file again, so replacing it (an atomic rename) reaches the next fetch
//! without a restart; nothing is cached.
//!
//! The file is **opened first**, following symlinks (as in a Kubernetes secret volume) and with
//! `O_NONBLOCK`, so a FIFO swapped in never blocks the read. Every check then
//! judges the open handle itself: its real path (`/proc/self/fd/<fd>`) must
//! lie inside the canonical secrets directory; it must be a regular file; its
//! mode grants no group write and nothing to others (`& 0o027 == 0`); its size
//! is 1 to 8192 bytes. At most 8193 bytes are read, one trailing `\n` or
//! `\r\n` is dropped and the rest must be visible ASCII. Because containment
//! is decided on the opened file, a path or directory swapped between a path
//! check and the open cannot make another file the credential. The platform
//! is Linux (the store refuses to open elsewhere).
//!
//! Every failure is a closed [`CredentialProblem`]: no path, no I/O error
//! text and nothing of the content leaves this module, and nothing here logs.

use std::path::{Path, PathBuf};

use async_trait::async_trait;
use ideapot_application::connectors_config::{ConnectorAuth, ConnectorsConfig};
use ideapot_application::{
    ConnectorCredentialPort, ConnectorSecret, CredentialProblem, SecretFileName, MAX_SECRET_BYTES,
};
use tokio::io::AsyncReadExt;

/// The environment variable naming the secrets directory.
pub const SECRETS_DIR_ENV: &str = "IDEAPOT_CONNECTOR_SECRETS_DIR";

/// Why the secrets directory cannot be used. The text is fixed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretsDirProblem {
    /// A connection needs credentials and the variable is unset or blank.
    NotSet,
    /// The variable does not name a readable directory (or the platform is
    /// not Linux).
    NotUsable,
    /// The directory can be written by its group or by others, so anyone who
    /// can write there could plant the credential.
    Writable,
}

impl std::fmt::Display for SecretsDirProblem {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::NotSet | Self::NotUsable => {
                "IDEAPOT_CONNECTOR_SECRETS_DIR must name a directory when a connector needs credentials"
            }
            Self::Writable => {
                "IDEAPOT_CONNECTOR_SECRETS_DIR must not be writable by its group or by others"
            }
        })
    }
}

/// `O_NONBLOCK` on Linux (x86, ARM): opening a FIFO neither blocks nor
/// succeeds as a credential.
const O_NONBLOCK: i32 = 0o4000;

impl std::error::Error for SecretsDirProblem {}

/// Reads connection secrets from the operator's directory.
#[derive(Debug, Default)]
pub struct FileCredentialStore {
    /// The canonical secrets directory and the handle opened on it at start;
    /// `None` when no connection needs credentials (every read is then
    /// `NotFound`).
    dir: Option<SecretsDir>,
}

#[derive(Debug)]
struct SecretsDir {
    path: PathBuf,
    /// Judged on every read: a directory that has become writable by its group
    /// or by others makes the read fail closed.
    handle: tokio::fs::File,
}

fn needs_credentials(config: &ConnectorsConfig) -> bool {
    config
        .connections()
        .iter()
        .any(|connection| matches!(connection.auth(), ConnectorAuth::Bearer { .. }))
}

impl FileCredentialStore {
    /// A store without a directory: every read is `NotFound`.
    pub fn unconfigured() -> Self {
        Self { dir: None }
    }

    /// The store for an explicit directory. A deployment without
    /// credentialed connections needs no directory (`None` or any value is
    /// ignored); one with them needs an existing directory.
    pub async fn open(
        config: &ConnectorsConfig,
        dir: Option<&str>,
    ) -> Result<Self, SecretsDirProblem> {
        if !needs_credentials(config) {
            return Ok(Self::unconfigured());
        }
        if cfg!(not(target_os = "linux")) {
            // File modes and the opened file's path cannot be checked: refuse
            // rather than skip the check.
            return Err(SecretsDirProblem::NotUsable);
        }
        let dir = dir
            .filter(|dir| !dir.trim().is_empty())
            .ok_or(SecretsDirProblem::NotSet)?;
        let dir = tokio::fs::canonicalize(dir)
            .await
            .map_err(|_| SecretsDirProblem::NotUsable)?;
        let metadata = tokio::fs::metadata(&dir)
            .await
            .map_err(|_| SecretsDirProblem::NotUsable)?;
        if !metadata.is_dir() {
            return Err(SecretsDirProblem::NotUsable);
        }
        let handle = tokio::fs::File::open(&dir)
            .await
            .map_err(|_| SecretsDirProblem::NotUsable)?;
        let opened = handle
            .metadata()
            .await
            .map_err(|_| SecretsDirProblem::NotUsable)?;
        if !opened.is_dir() {
            return Err(SecretsDirProblem::NotUsable);
        }
        if dir_is_writable_by_others(&metadata) || dir_is_writable_by_others(&opened) {
            return Err(SecretsDirProblem::Writable);
        }
        Ok(Self {
            dir: Some(SecretsDir { path: dir, handle }),
        })
    }

    async fn read_file(&self, name: &SecretFileName) -> Result<Vec<u8>, CredentialProblem> {
        let secrets = self.dir.as_ref().ok_or(CredentialProblem::NotFound)?;
        // The directory is judged again on every read.
        let directory = secrets
            .handle
            .metadata()
            .await
            .map_err(|_| CredentialProblem::Unreadable)?;
        if dir_is_writable_by_others(&directory) {
            return Err(CredentialProblem::PermissionsTooOpen);
        }
        let dir = secrets.path.as_path();
        let file = open_nonblocking(&dir.join(name.as_str())).await?;
        verify_opened(&file, dir).await?;
        read_bounded(file).await
    }
}

/// Opens `path` read-only and non-blocking, following symlinks.
async fn open_nonblocking(path: &Path) -> Result<tokio::fs::File, CredentialProblem> {
    tokio::fs::OpenOptions::new()
        .read(true)
        .custom_flags(O_NONBLOCK)
        .open(path)
        .await
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => CredentialProblem::NotFound,
            _ => CredentialProblem::Unreadable,
        })
}

/// Judges an already opened file: its real path is inside `dir` (the
/// canonical secrets directory), it is a regular file, its mode is closed
/// and its size is 1 to 8192 bytes. The seam the open-first order rests on:
/// a file opened from anywhere else is refused whatever happened before.
async fn verify_opened(file: &tokio::fs::File, dir: &Path) -> Result<(), CredentialProblem> {
    use std::os::fd::AsRawFd;
    let opened = file
        .metadata()
        .await
        .map_err(|_| CredentialProblem::Unreadable)?;
    // The kernel's own path of the open file (no links, no `..`), judged as it
    // is. Only a file that is really unlinked (no name left: the operator has
    // just replaced it by rename) shows `<path> (deleted)`; then, and only
    // then, the suffix goes, because it is still the complete old value
    // inside the directory. A different file that merely has such a name is
    // judged by its own path.
    let link = tokio::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd()))
        .await
        .map_err(|_| CredentialProblem::Unreadable)?;
    let text = link.to_string_lossy();
    let unlinked = std::os::unix::fs::MetadataExt::nlink(&opened) == 0;
    let real = match text.strip_suffix(" (deleted)") {
        Some(stripped) if unlinked => Path::new(stripped),
        _ => Path::new(&*text),
    };
    if !real.starts_with(dir) {
        return Err(CredentialProblem::OutsideDirectory);
    }
    if !opened.is_file() {
        return Err(CredentialProblem::NotRegularFile);
    }
    if !mode_is_closed(&opened) {
        return Err(CredentialProblem::PermissionsTooOpen);
    }
    if opened.len() == 0 {
        return Err(CredentialProblem::Empty);
    }
    if opened.len() > MAX_SECRET_BYTES as u64 {
        return Err(CredentialProblem::TooLarge);
    }
    Ok(())
}

async fn read_bounded(file: tokio::fs::File) -> Result<Vec<u8>, CredentialProblem> {
    let mut bytes = Vec::new();
    file.take(MAX_SECRET_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .await
        .map_err(|_| CredentialProblem::Unreadable)?;
    // The file grew between the size check and the read.
    if bytes.len() > MAX_SECRET_BYTES {
        return Err(CredentialProblem::TooLarge);
    }
    Ok(bytes)
}

/// A directory the group or others can write to.
fn dir_is_writable_by_others(metadata: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode() & 0o022 != 0
}

/// No group write and nothing for others; owner and group may read.
fn mode_is_closed(metadata: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode() & 0o027 == 0
}

/// One trailing `\n` or `\r\n` is not part of the value.
fn without_line_end(mut bytes: Vec<u8>) -> Vec<u8> {
    if bytes.last() == Some(&b'\n') {
        bytes.pop();
        if bytes.last() == Some(&b'\r') {
            bytes.pop();
        }
    }
    bytes
}

#[async_trait]
impl ConnectorCredentialPort for FileCredentialStore {
    async fn read(&self, name: &SecretFileName) -> Result<ConnectorSecret, CredentialProblem> {
        let bytes = without_line_end(self.read_file(name).await?);
        // Not UTF-8 is not visible ASCII either.
        let text = String::from_utf8(bytes).map_err(|_| CredentialProblem::InvalidCharacters)?;
        ConnectorSecret::new(text)
    }
}

impl FileCredentialStore {
    /// The canonical directory, for tests that compose paths.
    pub fn directory(&self) -> Option<&Path> {
        self.dir.as_ref().map(|dir| dir.path.as_path())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    struct Dir(PathBuf);

    impl Dir {
        async fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "ideapot-credentials-{}",
                ideapot_application::Uuid::new_v4()
            ));
            tokio::fs::create_dir_all(&path).await.unwrap();
            tokio::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                .await
                .unwrap();
            Self(path)
        }

        async fn put(&self, name: &str, bytes: &[u8], mode: u32) -> PathBuf {
            let path = self.0.join(name);
            // A read-only file cannot be rewritten in place.
            let _ = tokio::fs::remove_file(&path).await;
            tokio::fs::write(&path, bytes).await.unwrap();
            tokio::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode))
                .await
                .unwrap();
            path
        }

        async fn store(&self) -> FileCredentialStore {
            let config = config();
            FileCredentialStore::open(&config, self.0.to_str())
                .await
                .unwrap()
        }

        async fn cleanup(self) {
            let _ = tokio::fs::remove_dir_all(&self.0).await;
        }
    }

    fn config() -> ConnectorsConfig {
        ConnectorsConfig::parse(
            r#"{"version":4,"basis":"b","connections":[{"id":"c1","kind":"web","label":"L",
            "boundary":"public_web","network":"public","origins":["https://a.test"],
            "auth":{"scheme":"bearer","secret_file":"tok"}}]}"#,
        )
        .unwrap()
    }

    fn name(text: &str) -> SecretFileName {
        SecretFileName::new(text).unwrap()
    }

    async fn value(store: &FileCredentialStore, file: &str) -> Result<String, CredentialProblem> {
        store
            .read(&name(file))
            .await
            .map(|secret| secret.expose().to_owned())
    }

    #[tokio::test]
    async fn a_usable_file_is_read_with_one_trailing_line_end_removed() {
        let dir = Dir::new().await;
        let store = dir.store().await;
        for (text, expected) in [("tokA", "tokA"), ("tokA\n", "tokA"), ("tokA\r\n", "tokA")] {
            for mode in [0o600, 0o640, 0o440, 0o400] {
                dir.put("tok", text.as_bytes(), mode).await;
                assert_eq!(
                    value(&store, "tok").await.as_deref(),
                    Ok(expected),
                    "{mode:o}"
                );
            }
        }
        // Only one line end goes; a second one is not visible ASCII.
        dir.put("tok", b"tokA\n\n", 0o600).await;
        assert_eq!(
            value(&store, "tok").await,
            Err(CredentialProblem::InvalidCharacters)
        );
        dir.put("tok", b"tokA\r", 0o600).await;
        assert_eq!(
            value(&store, "tok").await,
            Err(CredentialProblem::InvalidCharacters)
        );
        dir.cleanup().await;
    }

    #[tokio::test]
    async fn every_unusable_file_is_one_closed_problem() {
        let dir = Dir::new().await;
        let store = dir.store().await;
        assert_eq!(value(&store, "tok").await, Err(CredentialProblem::NotFound));
        for mode in [0o644, 0o660, 0o604, 0o602, 0o666, 0o777] {
            dir.put("tok", b"tokA", mode).await;
            assert_eq!(
                value(&store, "tok").await,
                Err(CredentialProblem::PermissionsTooOpen),
                "{mode:o}"
            );
        }
        dir.put("tok", b"", 0o600).await;
        assert_eq!(value(&store, "tok").await, Err(CredentialProblem::Empty));
        dir.put("tok", b"\n", 0o600).await;
        assert_eq!(value(&store, "tok").await, Err(CredentialProblem::Empty));
        for bad in [
            &b"tok A"[..],
            b"tok\tA",
            b"to\x01k",
            b"tok\x7f",
            b"caf\xc3\xa9",
            b"\xff\xfe",
            b" tokA",
        ] {
            dir.put("tok", bad, 0o600).await;
            assert_eq!(
                value(&store, "tok").await,
                Err(CredentialProblem::InvalidCharacters),
                "{bad:?}"
            );
        }
        dir.cleanup().await;
    }

    #[tokio::test]
    async fn the_size_boundary_is_8192_bytes() {
        let dir = Dir::new().await;
        let store = dir.store().await;
        dir.put("tok", "a".repeat(8192).as_bytes(), 0o600).await;
        assert_eq!(value(&store, "tok").await.unwrap().len(), 8192);
        dir.put("tok", "a".repeat(8193).as_bytes(), 0o600).await;
        assert_eq!(value(&store, "tok").await, Err(CredentialProblem::TooLarge));
        // A line end does not buy room: the file is judged by its size.
        dir.put("tok", format!("{}\n", "a".repeat(8192)).as_bytes(), 0o600)
            .await;
        assert_eq!(value(&store, "tok").await, Err(CredentialProblem::TooLarge));
        dir.put("tok", "a".repeat(100_000).as_bytes(), 0o600).await;
        assert_eq!(value(&store, "tok").await, Err(CredentialProblem::TooLarge));
        dir.cleanup().await;
    }

    #[tokio::test]
    async fn directories_and_links_must_stay_inside_the_secrets_directory() {
        let dir = Dir::new().await;
        let store = dir.store().await;
        let outside = Dir::new().await;
        outside.put("elsewhere", b"tokOut", 0o600).await;
        dir.put("real", b"tokIn", 0o600).await;
        // A link to a file inside, as a Kubernetes secret volume uses.
        tokio::fs::symlink(dir.0.join("real"), dir.0.join("tok"))
            .await
            .unwrap();
        assert_eq!(value(&store, "tok").await.as_deref(), Ok("tokIn"));
        // A relative link inside the directory, through a `..data`-style hop.
        tokio::fs::create_dir(dir.0.join("data-1")).await.unwrap();
        dir.put("data-1/inner", b"tokInner", 0o600).await;
        tokio::fs::symlink("data-1", dir.0.join("data"))
            .await
            .unwrap();
        tokio::fs::symlink("data/inner", dir.0.join("linked"))
            .await
            .unwrap();
        assert_eq!(value(&store, "linked").await.as_deref(), Ok("tokInner"));
        // A link out of the directory is refused, and so is its target's mode
        // being fine.
        tokio::fs::symlink(outside.0.join("elsewhere"), dir.0.join("escape"))
            .await
            .unwrap();
        assert_eq!(
            value(&store, "escape").await,
            Err(CredentialProblem::OutsideDirectory)
        );
        // A dangling link, a directory and a link to a directory.
        tokio::fs::symlink(dir.0.join("gone"), dir.0.join("dangling"))
            .await
            .unwrap();
        assert_eq!(
            value(&store, "dangling").await,
            Err(CredentialProblem::NotFound)
        );
        assert_eq!(
            value(&store, "data-1").await,
            Err(CredentialProblem::NotRegularFile)
        );
        assert_eq!(
            value(&store, "data").await,
            Err(CredentialProblem::NotRegularFile)
        );
        // A link to the secrets directory itself is not a file either.
        tokio::fs::symlink(&dir.0, dir.0.join("self"))
            .await
            .unwrap();
        assert_eq!(
            value(&store, "self").await,
            Err(CredentialProblem::NotRegularFile)
        );
        outside.cleanup().await;
        dir.cleanup().await;
    }

    #[tokio::test]
    async fn replacing_the_file_reaches_the_next_read_without_a_restart() {
        let dir = Dir::new().await;
        let store = dir.store().await;
        dir.put("tok", b"tokA\n", 0o600).await;
        assert_eq!(value(&store, "tok").await.as_deref(), Ok("tokA"));
        // An atomic rename of a new file over the old one.
        let staged = dir.put(".tok.staged", b"tokB\n", 0o600).await;
        tokio::fs::rename(&staged, dir.0.join("tok")).await.unwrap();
        assert_eq!(value(&store, "tok").await.as_deref(), Ok("tokB"));
        // Deleting it makes the next read `NotFound`: nothing is cached.
        tokio::fs::remove_file(dir.0.join("tok")).await.unwrap();
        assert_eq!(value(&store, "tok").await, Err(CredentialProblem::NotFound));
        dir.cleanup().await;
    }

    #[tokio::test]
    async fn startup_needs_a_directory_only_for_credentialed_connections() {
        let none = ConnectorsConfig::empty();
        assert!(FileCredentialStore::open(&none, None).await.is_ok());
        let with = config();
        assert_eq!(
            FileCredentialStore::open(&with, None).await.unwrap_err(),
            SecretsDirProblem::NotSet
        );
        assert_eq!(
            FileCredentialStore::open(&with, Some("  "))
                .await
                .unwrap_err(),
            SecretsDirProblem::NotSet
        );
        let dir = Dir::new().await;
        let file = dir.put("plain", b"x", 0o600).await;
        for bad in [dir.0.join("absent"), file] {
            assert_eq!(
                FileCredentialStore::open(&with, bad.to_str())
                    .await
                    .unwrap_err(),
                SecretsDirProblem::NotUsable
            );
        }
        let sentence = SecretsDirProblem::NotSet.to_string();
        assert_eq!(
            sentence,
            "IDEAPOT_CONNECTOR_SECRETS_DIR must name a directory when a connector needs credentials"
        );
        assert_eq!(sentence, SecretsDirProblem::NotUsable.to_string());
        dir.cleanup().await;
    }

    #[tokio::test]
    async fn a_store_without_a_directory_finds_nothing() {
        let store = FileCredentialStore::unconfigured();
        assert_eq!(value(&store, "tok").await, Err(CredentialProblem::NotFound));
    }

    #[tokio::test]
    async fn a_file_opened_from_outside_the_directory_is_refused_whatever_checks_came_before() {
        let dir = Dir::new().await;
        let outside = Dir::new().await;
        outside.put("elsewhere", b"tokOut", 0o600).await;
        dir.put("inside", b"tokIn", 0o600).await;
        let canonical = tokio::fs::canonicalize(&dir.0).await.unwrap();
        // The seam: the open handle is what is judged, not any path.
        let foreign = open_nonblocking(&outside.0.join("elsewhere"))
            .await
            .unwrap();
        assert_eq!(
            verify_opened(&foreign, &canonical).await,
            Err(CredentialProblem::OutsideDirectory)
        );
        let own = open_nonblocking(&canonical.join("inside")).await.unwrap();
        assert_eq!(verify_opened(&own, &canonical).await, Ok(()));
        // The read path agrees when a link points out of the directory.
        tokio::fs::symlink(outside.0.join("elsewhere"), dir.0.join("tok"))
            .await
            .unwrap();
        assert_eq!(
            value(&dir.store().await, "tok").await,
            Err(CredentialProblem::OutsideDirectory)
        );
        // A path whose directory component is swapped for a link out is the
        // same outside file for the open handle.
        tokio::fs::create_dir(dir.0.join("sub")).await.unwrap();
        tokio::fs::symlink(&outside.0, dir.0.join("sub-link"))
            .await
            .unwrap();
        tokio::fs::symlink("sub-link/elsewhere", dir.0.join("tok2"))
            .await
            .unwrap();
        assert_eq!(
            value(&dir.store().await, "tok2").await,
            Err(CredentialProblem::OutsideDirectory)
        );
        outside.cleanup().await;
        dir.cleanup().await;
    }

    #[tokio::test]
    async fn a_fifo_swapped_in_neither_blocks_nor_succeeds() {
        let dir = Dir::new().await;
        let store = dir.store().await;
        dir.put("tok", b"tokA", 0o600).await;
        assert_eq!(value(&store, "tok").await.as_deref(), Ok("tokA"));
        // Swap the regular file for a FIFO with no writer.
        tokio::fs::remove_file(dir.0.join("tok")).await.unwrap();
        let made = tokio::process::Command::new("mkfifo")
            .arg(dir.0.join("tok"))
            .status()
            .await
            .unwrap();
        assert!(made.success());
        let read = tokio::time::timeout(std::time::Duration::from_secs(2), value(&store, "tok"))
            .await
            .expect("a FIFO must not block the read");
        assert_eq!(read, Err(CredentialProblem::NotRegularFile));
        dir.cleanup().await;
    }

    #[tokio::test]
    async fn a_directory_others_can_write_is_not_a_secrets_directory() {
        let with = config();
        let dir = Dir::new().await;
        for (mode, usable) in [
            (0o755, true),
            (0o750, true),
            (0o700, true),
            (0o775, false),
            (0o757, false),
            (0o777, false),
            (0o1777, false),
        ] {
            tokio::fs::set_permissions(&dir.0, std::fs::Permissions::from_mode(mode))
                .await
                .unwrap();
            let opened = FileCredentialStore::open(&with, dir.0.to_str()).await;
            if usable {
                assert!(opened.is_ok(), "{mode:o}");
            } else {
                assert_eq!(opened.unwrap_err(), SecretsDirProblem::Writable, "{mode:o}");
            }
        }
        assert_eq!(
            SecretsDirProblem::Writable.to_string(),
            "IDEAPOT_CONNECTOR_SECRETS_DIR must not be writable by its group or by others"
        );
        tokio::fs::set_permissions(&dir.0, std::fs::Permissions::from_mode(0o755))
            .await
            .unwrap();
        dir.cleanup().await;
    }

    #[tokio::test]
    async fn a_file_replaced_while_it_is_open_is_still_the_complete_old_value() {
        let dir = Dir::new().await;
        let canonical = tokio::fs::canonicalize(&dir.0).await.unwrap();
        dir.put("tok", b"tokA\n", 0o600).await;
        let file = open_nonblocking(&canonical.join("tok")).await.unwrap();
        // The operator rotates by rename between the open and the checks.
        let staged = dir.put(".staged", b"tokB\n", 0o600).await;
        tokio::fs::rename(&staged, canonical.join("tok"))
            .await
            .unwrap();
        assert_eq!(verify_opened(&file, &canonical).await, Ok(()));
        assert_eq!(read_bounded(file).await.unwrap(), b"tokA\n");
        dir.cleanup().await;
    }

    #[tokio::test]
    async fn an_outside_file_literally_named_like_a_deleted_one_is_still_outside() {
        let dir = Dir::new().await;
        let canonical = tokio::fs::canonicalize(&dir.0).await.unwrap();
        // `<dir> (deleted)` next to the directory: a regular, linked file.
        let lookalike = PathBuf::from(format!("{} (deleted)", canonical.display()));
        tokio::fs::write(&lookalike, b"tokOut\n").await.unwrap();
        tokio::fs::set_permissions(&lookalike, std::fs::Permissions::from_mode(0o600))
            .await
            .unwrap();
        let file = open_nonblocking(&lookalike).await.unwrap();
        assert_eq!(
            verify_opened(&file, &canonical).await,
            Err(CredentialProblem::OutsideDirectory)
        );
        let _ = tokio::fs::remove_file(&lookalike).await;
        dir.cleanup().await;
    }

    #[tokio::test]
    async fn a_directory_that_becomes_writable_fails_every_later_read_closed() {
        let dir = Dir::new().await;
        let store = dir.store().await;
        dir.put("tok", b"tokA\n", 0o600).await;
        assert_eq!(value(&store, "tok").await.as_deref(), Ok("tokA"));
        tokio::fs::set_permissions(&dir.0, std::fs::Permissions::from_mode(0o777))
            .await
            .unwrap();
        assert_eq!(
            value(&store, "tok").await,
            Err(CredentialProblem::PermissionsTooOpen)
        );
        tokio::fs::set_permissions(&dir.0, std::fs::Permissions::from_mode(0o755))
            .await
            .unwrap();
        assert_eq!(value(&store, "tok").await.as_deref(), Ok("tokA"));
        dir.cleanup().await;
    }
}
