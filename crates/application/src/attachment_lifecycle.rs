// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Versioned attachment lifecycle (AD-12). The reservation TTL and the daemon
//! cleanup cadence live in `config/attachment-lifecycle.json`, committed with
//! the repository. `IDEAPOT_ATTACHMENT_LIFECYCLE_PATH` names a file of the
//! same format that replaces it (smoke runs use a short TTL); the server and the
//! daemon read the values through [`attachment_lifecycle`].

use serde::Deserialize;
use std::sync::LazyLock;

const SOURCE: &str = include_str!("../../../config/attachment-lifecycle.json");

/// Environment variable naming a replacement lifecycle file.
pub const PATH_ENV: &str = "IDEAPOT_ATTACHMENT_LIFECYCLE_PATH";

/// Highest config version this build understands.
pub const SUPPORTED_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttachmentLifecycle {
    pub version: u32,
    /// How long an upload reservation stays committable.
    pub reservation_ttl_seconds: u64,
    /// Pause between daemon cleanup passes.
    pub cleanup_interval_seconds: u64,
    /// Most reservations one cleanup pass claims.
    pub cleanup_batch_size: u32,
}

impl AttachmentLifecycle {
    /// Parses and validates a lifecycle document.
    pub fn parse(text: &str) -> Result<Self, String> {
        let lifecycle: Self =
            serde_json::from_str(text).map_err(|error| format!("attachment lifecycle: {error}"))?;
        if lifecycle.version != SUPPORTED_VERSION {
            return Err(format!(
                "attachment lifecycle: unsupported version {} (expected {SUPPORTED_VERSION})",
                lifecycle.version
            ));
        }
        if lifecycle.reservation_ttl_seconds == 0 {
            return Err("attachment lifecycle: reservation_ttl_seconds must be positive".into());
        }
        if lifecycle.reservation_ttl_micros().is_none() {
            return Err("attachment lifecycle: reservation_ttl_seconds is too large".into());
        }
        if lifecycle.cleanup_interval_seconds == 0 {
            return Err("attachment lifecycle: cleanup_interval_seconds must be positive".into());
        }
        if lifecycle.cleanup_batch_size == 0 {
            return Err("attachment lifecycle: cleanup_batch_size must be positive".into());
        }
        Ok(lifecycle)
    }

    /// The repository's committed lifecycle.
    ///
    /// # Panics
    /// When the committed config is invalid; the unit tests below keep that from shipping.
    #[allow(clippy::expect_used)]
    pub fn committed() -> Self {
        Self::parse(SOURCE).expect("committed attachment lifecycle is valid")
    }

    /// Reservation TTL in microseconds, the unit of `ClockPort::now_micros`.
    pub fn reservation_ttl_micros(&self) -> Option<i64> {
        i64::try_from(self.reservation_ttl_seconds)
            .ok()?
            .checked_mul(1_000_000)
    }
}

/// Reads the lifecycle the process runs with: the file named by
/// [`PATH_ENV`] when set, otherwise the committed config.
// Composition-time configuration read, not domain logic.
#[allow(clippy::disallowed_methods)]
fn load() -> Result<AttachmentLifecycle, String> {
    match std::env::var_os(PATH_ENV).filter(|path| !path.is_empty()) {
        Some(path) => {
            let text = std::fs::read_to_string(&path).map_err(|error| {
                format!(
                    "attachment lifecycle: cannot read {}: {error}",
                    std::path::Path::new(&path).display()
                )
            })?;
            AttachmentLifecycle::parse(&text)
        }
        None => AttachmentLifecycle::parse(SOURCE),
    }
}
static LIFECYCLE: LazyLock<Result<AttachmentLifecycle, String>> = LazyLock::new(load);

/// The process-wide lifecycle, loaded once. Composition roots call this at
/// start-up so a bad override fails fast.
pub fn attachment_lifecycle() -> Result<&'static AttachmentLifecycle, String> {
    LIFECYCLE.as_ref().map_err(Clone::clone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn committed_lifecycle_parses() {
        let lifecycle =
            AttachmentLifecycle::parse(SOURCE).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(lifecycle.version, 1);
        assert_eq!(lifecycle.reservation_ttl_seconds, 3600);
        assert_eq!(lifecycle.cleanup_interval_seconds, 300);
        assert_eq!(lifecycle.cleanup_batch_size, 100);
        assert_eq!(lifecycle.reservation_ttl_micros(), Some(3_600_000_000));
        assert_eq!(AttachmentLifecycle::committed(), lifecycle);
    }

    #[test]
    fn invalid_lifecycles_are_rejected() {
        for text in [
            r#"{"version":2,"reservation_ttl_seconds":1,"cleanup_interval_seconds":1,"cleanup_batch_size":1}"#,
            r#"{"version":1,"reservation_ttl_seconds":0,"cleanup_interval_seconds":1,"cleanup_batch_size":1}"#,
            r#"{"version":1,"reservation_ttl_seconds":18446744073709551615,"cleanup_interval_seconds":1,"cleanup_batch_size":1}"#,
            r#"{"version":1,"reservation_ttl_seconds":1,"cleanup_interval_seconds":0,"cleanup_batch_size":1}"#,
            r#"{"version":1,"reservation_ttl_seconds":1,"cleanup_interval_seconds":1,"cleanup_batch_size":0}"#,
            r#"{"version":1,"reservation_ttl_seconds":1,"cleanup_interval_seconds":1}"#,
            r#"{"version":1,"reservation_ttl_seconds":1,"cleanup_interval_seconds":1,"cleanup_batch_size":1,"extra":1}"#,
            "not json",
        ] {
            assert!(AttachmentLifecycle::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn short_smoke_lifecycle_is_valid() {
        let lifecycle = AttachmentLifecycle::parse(
            r#"{"version":1,"reservation_ttl_seconds":2,"cleanup_interval_seconds":1,"cleanup_batch_size":10}"#,
        )
        .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(lifecycle.reservation_ttl_micros(), Some(2_000_000));
    }
}
