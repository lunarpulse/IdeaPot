// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Independent store for signed stream checkpoints.
//!
//! One slot per ledger and UTC day. A slot is created once and never replaced:
//! the directory adapter links a finished file into place, the Git adapter
//! pushes one parentless commit to a tag ref that Git refuses to move. Neither
//! adapter reports remote output, paths or URLs in errors.

use std::{
    collections::BTreeMap,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use async_trait::async_trait;
use ideapot_kernel::{
    sha2::{Digest, Sha256},
    Uuid,
};

/// File name inside every slot.
pub const SLOT_FILE: &str = "checkpoint.json";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub ledger_id: Uuid,
    pub day: String,
}

impl Slot {
    pub fn ref_name(&self) -> String {
        format!(
            "refs/tags/checkpoint-v1/{}/{}",
            self.ledger_id.hyphenated(),
            self.day
        )
    }
}

/// What a fresh read of the store returned for a slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteCopy {
    pub bytes: Vec<u8>,
    /// Git commit id; for the directory adapter, the SHA-256 of the file.
    pub oid: String,
}

/// The store could not be written or read; no detail is carried on purpose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreUnavailable;

#[async_trait]
pub trait CheckpointPublishPort: Send + Sync {
    /// Creates the slot with `bytes` unless it exists. `Ok` means the slot now
    /// exists or already did; the caller decides by reading it back, never from
    /// this result.
    async fn create_if_absent(&self, slot: &Slot, bytes: &[u8]) -> Result<(), StoreUnavailable>;

    /// A fresh read of the slot, `None` when the store answered and has none.
    async fn read_back(&self, slot: &Slot) -> Result<Option<RemoteCopy>, StoreUnavailable>;

    /// Removes exactly the slot whose object id is `expected_oid`, and nothing
    /// else in the store. Used only by expiry, after a fresh read-back matched.
    async fn remove(&self, slot: &Slot, expected_oid: &str) -> Result<(), StoreUnavailable>;
}

/// `--store-config` contents: fixed destination and ledger, nothing else.
pub struct StoreConfig {
    pub ledger_id: Uuid,
    target: Target,
}

enum Target {
    Directory(PathBuf),
    Git(String),
}

impl StoreConfig {
    /// `key=value` lines: `kind` (`directory` or `git`), `ledger_id`, then
    /// `path` or `remote`. Unknown and repeated keys are refused.
    pub fn parse(text: &str) -> Result<Self, &'static str> {
        let mut fields = BTreeMap::new();
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let (key, value) = line
                .split_once('=')
                .ok_or("store config line is not key=value")?;
            if !matches!(key, "kind" | "ledger_id" | "path" | "remote") {
                return Err("store config has an unknown key");
            }
            if fields.insert(key, value.trim()).is_some() {
                return Err("store config repeats a key");
            }
        }
        let ledger_id = fields
            .get("ledger_id")
            .and_then(|raw| Uuid::parse_str(raw).ok())
            .ok_or("store config ledger_id is missing or invalid")?;
        let target = match (
            fields.get("kind").copied(),
            fields.get("path"),
            fields.get("remote"),
        ) {
            (Some("directory"), Some(path), None) if !path.is_empty() => {
                Target::Directory(PathBuf::from(path))
            }
            (Some("git"), None, Some(remote)) => Target::Git(checked_remote(remote)?.to_owned()),
            _ => {
                return Err("store config needs kind=directory with path, or kind=git with remote")
            }
        };
        Ok(Self { ledger_id, target })
    }

    pub fn open(self) -> Box<dyn CheckpointPublishPort> {
        match self.target {
            Target::Directory(root) => Box::new(DirectoryStore { root }),
            Target::Git(remote) => Box::new(GitStore { remote }),
        }
    }
}

/// The remote forms a store config may name: `ssh://[user@]host/path` (no
/// password), scp-like `user@host:path`, and, for rehearsals, `file:///path`
/// or an absolute local path. Every `<helper>::<address>` form, option-looking
/// value, whitespace and control character is refused, as is HTTP(S), where
/// tokens end up embedded in URLs.
fn checked_remote(remote: &str) -> Result<&str, &'static str> {
    const REFUSED: &str =
        "store config remote must be an ssh remote, a file:// URL or an absolute local path";
    let name_ok = |text: &str| {
        !text.is_empty()
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    };
    let plain = !remote.is_empty()
        && !remote.starts_with('-')
        && !remote.contains("::")
        && !remote.chars().any(|c| c.is_whitespace() || c.is_control());
    let ok = plain
        && if let Some(rest) = remote.strip_prefix("ssh://") {
            let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
            let (user_ok, host) = match authority.rsplit_once('@') {
                Some((user, host)) => (name_ok(user), host),
                None => (true, authority),
            };
            let host_ok = !host.is_empty()
                && host
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._-:[]".contains(c));
            user_ok && host_ok && !path.is_empty()
        } else if let Some(path) = remote.strip_prefix("file://") {
            path.len() > 1 && path.starts_with('/')
        } else if remote.starts_with('/') {
            remote.len() > 1
        } else {
            match remote.split_once(':') {
                Some((left, path)) if !left.contains('/') && !path.is_empty() => {
                    matches!(left.split_once('@'), Some((user, host)) if name_ok(user) && name_ok(host))
                }
                _ => false,
            }
        };
    if ok {
        Ok(remote)
    } else {
        Err(REFUSED)
    }
}

// ── Directory adapter ─────────────────────────────────────────────────────────

/// A directory store for rehearsals and tests. Its root must already exist:
/// a missing root is an unreachable store, never evidence that a slot is absent.
pub struct DirectoryStore {
    pub root: PathBuf,
}

impl DirectoryStore {
    fn slot_dir(&self, slot: &Slot) -> PathBuf {
        self.root
            .join(slot.ledger_id.hyphenated().to_string())
            .join(&slot.day)
    }

    async fn require_root(&self) -> Result<(), StoreUnavailable> {
        match tokio::fs::metadata(&self.root).await {
            Ok(meta) if meta.is_dir() => Ok(()),
            _ => Err(StoreUnavailable),
        }
    }
}

#[async_trait]
impl CheckpointPublishPort for DirectoryStore {
    async fn create_if_absent(&self, slot: &Slot, bytes: &[u8]) -> Result<(), StoreUnavailable> {
        self.require_root().await?;
        let dir = self.slot_dir(slot);
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|_| StoreUnavailable)?;
        match create_only(&dir.join(SLOT_FILE), bytes, 0o644).await {
            Ok(_) => Ok(()),
            Err(_) => Err(StoreUnavailable),
        }
    }

    async fn read_back(&self, slot: &Slot) -> Result<Option<RemoteCopy>, StoreUnavailable> {
        self.require_root().await?;
        match tokio::fs::read(self.slot_dir(slot).join(SLOT_FILE)).await {
            Ok(bytes) => {
                let oid = hex(&Sha256::digest(&bytes));
                Ok(Some(RemoteCopy { bytes, oid }))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(_) => Err(StoreUnavailable),
        }
    }

    /// Moves the slot file to a private tombstone name first, so the object
    /// whose identity is checked is the object that is unlinked: a file put in
    /// the slot after the caller's read is never deleted by this call.
    async fn remove(&self, slot: &Slot, expected_oid: &str) -> Result<(), StoreUnavailable> {
        self.require_root().await?;
        let dir = self.slot_dir(slot);
        let file = dir.join(SLOT_FILE);
        let tombstone = dir.join(format!(".{SLOT_FILE}.expiring-{}", Uuid::new_v4().simple()));
        tokio::fs::rename(&file, &tombstone)
            .await
            .map_err(|_| StoreUnavailable)?;
        let held_matches = tokio::fs::read(&tombstone)
            .await
            .is_ok_and(|bytes| hex(&Sha256::digest(&bytes)) == expected_oid);
        if !held_matches {
            // Put the file back; if something already took its place the
            // tombstone stays as the only copy of what was moved.
            if tokio::fs::hard_link(&tombstone, &file).await.is_ok() {
                let _ = tokio::fs::remove_file(&tombstone).await;
            }
            return Err(StoreUnavailable);
        }
        tokio::fs::remove_file(&tombstone)
            .await
            .map_err(|_| StoreUnavailable)?;
        // Empty directories are tidied when nothing else lives there.
        let _ = tokio::fs::remove_dir(&dir).await;
        if let Some(ledger_dir) = dir.parent() {
            let _ = tokio::fs::remove_dir(ledger_dir).await;
        }
        Ok(())
    }
}

/// Whether `create_only` made the file or found it already in place.
#[derive(Debug, PartialEq, Eq)]
pub enum Created {
    New,
    Existing,
}

/// Writes `bytes` to a private temporary file beside `path`, syncs it, and
/// links it to `path` so it appears complete or not at all and never replaces
/// a file. An existing file is left alone; the caller compares its bytes.
pub async fn create_only(path: &Path, bytes: &[u8], mode: u32) -> std::io::Result<Created> {
    use std::os::unix::fs::OpenOptionsExt;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = path.file_name().ok_or(std::io::ErrorKind::InvalidInput)?;
    let temp = parent.join(format!(
        ".{}.tmp-{}",
        name.to_string_lossy(),
        Uuid::new_v4().simple()
    ));
    let written = {
        let temp = temp.clone();
        let bytes = bytes.to_vec();
        tokio::task::spawn_blocking(move || -> std::io::Result<()> {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(mode)
                .open(&temp)?;
            file.write_all(&bytes)?;
            file.sync_all()
        })
        .await
        .map_err(std::io::Error::other)?
    };
    let linked = match written {
        Ok(()) => tokio::fs::hard_link(&temp, path).await,
        Err(e) => Err(e),
    };
    let _ = tokio::fs::remove_file(&temp).await;
    let outcome = match linked {
        Ok(()) => Created::New,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Created::Existing,
        Err(e) => return Err(e),
    };
    sync_dir(parent).await?;
    Ok(outcome)
}

pub async fn sync_dir(dir: &Path) -> std::io::Result<()> {
    tokio::fs::File::open(dir).await?.sync_all().await
}

// ── Git adapter ───────────────────────────────────────────────────────────────

/// Publishes through the `git` binary and the operator's own SSH setup.
pub struct GitStore {
    remote: String,
}

#[async_trait]
impl CheckpointPublishPort for GitStore {
    async fn create_if_absent(&self, slot: &Slot, bytes: &[u8]) -> Result<(), StoreUnavailable> {
        let remote = self.remote.clone();
        let slot = slot.clone();
        let bytes = bytes.to_vec();
        with_scratch(move |dir| git_create(&dir, &remote, &slot, &bytes)).await
    }

    async fn read_back(&self, slot: &Slot) -> Result<Option<RemoteCopy>, StoreUnavailable> {
        let remote = self.remote.clone();
        let slot = slot.clone();
        with_scratch(move |dir| git_read(&dir, &remote, &slot)).await
    }

    async fn remove(&self, slot: &Slot, expected_oid: &str) -> Result<(), StoreUnavailable> {
        let remote = self.remote.clone();
        let slot = slot.clone();
        let oid = expected_oid.to_owned();
        with_scratch(move |dir| git_remove(&dir, &remote, &slot, &oid)).await
    }
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, StoreUnavailable> + Send + 'static,
) -> Result<T, StoreUnavailable> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| StoreUnavailable)?
}

/// Runs `work` in a private scratch directory that is removed afterwards.
async fn with_scratch<T: Send + 'static>(
    work: impl FnOnce(PathBuf) -> Result<T, StoreUnavailable> + Send + 'static,
) -> Result<T, StoreUnavailable> {
    let path = std::env::temp_dir().join(format!("ideapot-checkpoint-{}", Uuid::new_v4().simple()));
    tokio::fs::DirBuilder::new()
        .mode(0o700)
        .create(&path)
        .await
        .map_err(|_| StoreUnavailable)?;
    let result = {
        let path = path.clone();
        blocking(move || work(path)).await
    };
    // A leftover scratch directory would hold only a public file.
    let _ = tokio::fs::remove_dir_all(&path).await;
    result
}

/// Environment that would point Git at another repository, object store or
/// configuration than the scratch repository this module creates.
const REPO_SELECTING_ENV: &[&str] = &[
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_NAMESPACE",
    "GIT_PREFIX",
    "GIT_CEILING_DIRECTORIES",
    "GIT_CONFIG",
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_PARAMETERS",
    "GIT_TEMPLATE_DIR",
    "GIT_REPLACE_REF_BASE",
    "GIT_NO_REPLACE_OBJECTS",
    "GIT_SHALLOW_FILE",
    "GIT_GRAFT_FILE",
];

/// Runs `git` in `dir` with the operator's environment stripped of everything
/// that selects a repository or configuration, hooks off, only the ssh and
/// file transports allowed, and no system configuration. The global Git
/// configuration is empty unless `IDEAPOT_CHECKPOINT_GIT_CONFIG` names one
/// (for a `core.sshCommand` that selects the deploy key); `GIT_SSH` and
/// `GIT_SSH_COMMAND` pass through untouched.
fn git(dir: &Path, args: &[&str], envs: &[(&str, String)]) -> Result<Vec<u8>, StoreUnavailable> {
    let global = std::env::var_os("IDEAPOT_CHECKPOINT_GIT_CONFIG")
        .unwrap_or_else(|| std::ffi::OsString::from("/dev/null"));
    let mut command = Command::new("git");
    command
        .current_dir(dir)
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "protocol.allow=never",
            "-c",
            "protocol.ssh.allow=always",
            "-c",
            "protocol.file.allow=always",
        ])
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", global)
        .env("GIT_ALLOW_PROTOCOL", "ssh:file")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for name in REPO_SELECTING_ENV {
        command.env_remove(name);
    }
    for (key, value) in envs {
        command.env(key, value);
    }
    let output = command.output().map_err(|_| StoreUnavailable)?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(StoreUnavailable)
    }
}

fn git_create(dir: &Path, remote: &str, slot: &Slot, bytes: &[u8]) -> Result<(), StoreUnavailable> {
    git(dir, &["init", "-q"], &[])?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join(SLOT_FILE))
        .map_err(|_| StoreUnavailable)?;
    file.write_all(bytes).map_err(|_| StoreUnavailable)?;
    drop(file);
    git(dir, &["add", SLOT_FILE], &[])?;
    // A fixed identity and date make the same file produce the same commit, so
    // a retry after a lost answer meets the commit it already pushed.
    let date = format!("{}T00:00:00+0000", slot.day);
    let identity = [
        ("GIT_AUTHOR_NAME", "ideapot-checkpoint".to_owned()),
        ("GIT_AUTHOR_EMAIL", "checkpoint@invalid".to_owned()),
        ("GIT_COMMITTER_NAME", "ideapot-checkpoint".to_owned()),
        ("GIT_COMMITTER_EMAIL", "checkpoint@invalid".to_owned()),
        ("GIT_AUTHOR_DATE", date.clone()),
        ("GIT_COMMITTER_DATE", date),
    ];
    git(
        dir,
        &[
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
            "commit",
            "-q",
            "--no-verify",
            "-m",
            "checkpoint",
        ],
        &identity,
    )?;
    // No `+` and no force: Git refuses to move or recreate an existing tag ref.
    let refspec = format!("HEAD:{}", slot.ref_name());
    git(dir, &["push", "-q", "--", remote, &refspec], &[]).map(|_| ())
}

fn git_read(dir: &Path, remote: &str, slot: &Slot) -> Result<Option<RemoteCopy>, StoreUnavailable> {
    git(dir, &["init", "-q"], &[])?;
    let name = slot.ref_name();
    if git(dir, &["ls-remote", "--", remote, &name], &[])?.is_empty() {
        return Ok(None);
    }
    git(dir, &["fetch", "-q", "--no-tags", "--", remote, &name], &[])?;
    // The slot commit is a lone commit holding exactly the checkpoint file.
    let commits = git(dir, &["rev-list", "--count", "FETCH_HEAD"], &[])?;
    let files = git(dir, &["ls-tree", "-r", "--name-only", "FETCH_HEAD"], &[])?;
    if commits.trim_ascii() != b"1" || files.trim_ascii() != SLOT_FILE.as_bytes() {
        return Err(StoreUnavailable);
    }
    let bytes = git(
        dir,
        &["cat-file", "blob", &format!("FETCH_HEAD:{SLOT_FILE}")],
        &[],
    )?;
    let oid = String::from_utf8(git(dir, &["rev-parse", "FETCH_HEAD"], &[])?)
        .map_err(|_| StoreUnavailable)?
        .trim()
        .to_owned();
    Ok(Some(RemoteCopy { bytes, oid }))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn git_remove(
    dir: &Path,
    remote: &str,
    slot: &Slot,
    expected_oid: &str,
) -> Result<(), StoreUnavailable> {
    git(dir, &["init", "-q"], &[])?;
    let name = slot.ref_name();
    // The lease makes the delete conditional on the ref still pointing at the
    // commit that was just verified; any other ref is out of reach.
    let lease = format!("--force-with-lease={name}:{expected_oid}");
    git(
        dir,
        &["push", "-q", &lease, "--", remote, &format!(":{name}")],
        &[],
    )
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::{
        checked_remote, hex, CheckpointPublishPort, DirectoryStore, Sha256, Slot, StoreUnavailable,
    };
    use ideapot_kernel::{sha2::Digest, Uuid};

    #[test]
    fn remote_forms_are_parsed_explicitly() {
        for accepted in [
            "git@example.invalid:owner/repo.git",
            "ssh://git@example.invalid/owner/repo.git",
            "ssh://example.invalid:2222/owner/repo.git",
            "file:///srv/checkpoints.git",
            "/srv/checkpoints.git",
        ] {
            assert!(checked_remote(accepted).is_ok(), "{accepted}");
        }
        for refused in [
            "",
            "--upload-pack=touch /tmp/x",
            "-oProxyCommand=x",
            "ext::sh -c touch% /tmp/x",
            "fd::17/foo",
            "transport::address",
            "http://example.invalid/r.git",
            "https://user:token@example.invalid/r.git",
            "git://example.invalid/r.git",
            "ssh://user:secret@example.invalid/r.git",
            "ssh://example.invalid",
            "example.invalid:path",
            "git@example.invalid:",
            "git@exa mple:path",
            "file://relative/path",
            "relative/path",
        ] {
            assert!(checked_remote(refused).is_err(), "{refused}");
        }
    }

    #[tokio::test]
    async fn directory_removal_deletes_only_the_object_it_was_told_about() {
        let root = std::env::temp_dir().join(format!("ideapot-store-unit-{}", Uuid::new_v4()));
        tokio::fs::create_dir_all(&root).await.expect("root");
        let store = DirectoryStore { root: root.clone() };
        let slot = Slot {
            ledger_id: Uuid::from_u128(7),
            day: "2026-12-16".into(),
        };
        store.create_if_absent(&slot, b"one").await.expect("create");
        let file = root
            .join(slot.ledger_id.hyphenated().to_string())
            .join(&slot.day)
            .join(super::SLOT_FILE);

        let wrong = hex(&Sha256::digest(b"other"));
        assert_eq!(store.remove(&slot, &wrong).await, Err(StoreUnavailable));
        assert_eq!(tokio::fs::read(&file).await.expect("kept"), b"one");

        let right = hex(&Sha256::digest(b"one"));
        store.remove(&slot, &right).await.expect("remove");
        assert_eq!(store.read_back(&slot).await, Ok(None));

        // A missing root is an unreachable store, not an absent slot.
        tokio::fs::remove_dir_all(&root).await.expect("cleanup");
        assert_eq!(store.read_back(&slot).await, Err(StoreUnavailable));
        assert_eq!(
            store.create_if_absent(&slot, b"one").await,
            Err(StoreUnavailable)
        );
        assert!(!root.exists(), "no store root is created implicitly");
    }
}
