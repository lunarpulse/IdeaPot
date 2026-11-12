// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! `IDEAPOT_PG_COMMAND_GUARD_CONNECTIONS` is refused by every PostgreSQL CLI
//! path, including `migrate`, before any connection is attempted.

use std::process::{Command, Output};

const SENTENCE: &str = "IDEAPOT_PG_COMMAND_GUARD_CONNECTIONS must be an integer from 1 to 1000";

/// Runs `ideapot-cli migrate` with no `DATABASE_URL`: a run that passes the
/// guard-setting validation then fails at once on the missing URL, without a
/// connection attempt.
fn migrate(guard_connections: &str) -> std::io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_ideapot-cli"))
        .arg("migrate")
        .env_remove("DATABASE_URL")
        .env("IDEAPOT_PG_COMMAND_GUARD_CONNECTIONS", guard_connections)
        .env_remove("IDEAPOT_BACKEND")
        .output()
}

#[test]
fn migrate_refuses_an_invalid_guard_connection_setting() -> std::io::Result<()> {
    for invalid in ["0", "abc", "1001", "-1"] {
        let output = migrate(invalid)?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{invalid:?} must fail");
        assert!(stderr.contains(SENTENCE), "{invalid:?}: {stderr}");
    }
    Ok(())
}

#[test]
fn migrate_accepts_valid_guard_connection_settings_up_to_the_connection() -> std::io::Result<()> {
    for valid in ["", "1", "1000"] {
        let output = migrate(valid)?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{valid:?}: no DATABASE_URL");
        assert!(
            !stderr.contains(SENTENCE),
            "{valid:?} must pass validation: {stderr}"
        );
    }
    Ok(())
}
