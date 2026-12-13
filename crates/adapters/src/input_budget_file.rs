// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Loader for the input budget override: `IDEAPOT_INPUT_BUDGET_PATH` names a
//! file in the format of `config/input-budget.json` that replaces the embedded
//! budget. Server, daemon and CLI call [`install_from_env`] once at startup, so
//! a bad file stops startup and never falls back silently.
// Composition-time configuration read (and its tests), not domain logic.
#![allow(clippy::disallowed_methods)]

use ideapot_application::input_budget::install_input_budget;
use std::path::Path;

/// Environment variable naming the replacement budget file.
pub const PATH_ENV: &str = "IDEAPOT_INPUT_BUDGET_PATH";

/// Installs the budget file named by [`PATH_ENV`]; unset or blank leaves the
/// embedded budget in place.
pub fn install_from_env() -> Result<(), String> {
    let value =
        std::env::var_os(PATH_ENV).filter(|value| !value.to_string_lossy().trim().is_empty());
    install_from_path(value.as_deref().map(Path::new))
}

/// Installs the budget file at `path`; `None` leaves the embedded budget.
pub fn install_from_path(path: Option<&Path>) -> Result<(), String> {
    let Some(path) = path else {
        return Ok(());
    };
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("{PATH_ENV}: cannot read {}: {error}", path.display()))?;
    install_input_budget(&text)
        .map(|_| ())
        .map_err(|error| format!("{PATH_ENV}={}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ideapot_application::input_budget::input_budget;

    fn temp_file(name: &str, text: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!(
            "ideapot-input-budget-{}-{name}.json",
            std::process::id()
        ));
        std::fs::write(&path, text).unwrap_or_else(|error| panic!("{error}"));
        path
    }

    // One test: the install is process-global.
    #[test]
    fn refusals_name_the_variable_and_a_valid_file_is_installed() {
        let source = include_str!("../../../config/input-budget.json");
        let embedded = input_budget().clone();

        install_from_path(None).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(input_budget(), &embedded);

        let missing = std::env::temp_dir().join("ideapot-input-budget-does-not-exist.json");
        let error = install_from_path(Some(&missing)).expect_err("missing file");
        assert!(
            error.contains(PATH_ENV) && error.contains("does-not-exist"),
            "{error}"
        );

        let invalid = [
            (
                "version",
                source.replace("\"version\": 5", "\"version\": 4"),
            ),
            (
                "unknown",
                source.replace("\"version\": 5", "\"version\": 5, \"extra\": 1"),
            ),
            (
                "basis",
                source.replace("\"basis\": \"fixture\"", "\"basis\": \" \""),
            ),
            (
                "zero",
                source.replace("\"max_pages\": 64", "\"max_pages\": 0"),
            ),
            (
                "concurrency",
                source.replace("\"max_concurrent\": 4", "\"max_concurrent\": 1"),
            ),
        ];
        for (name, text) in invalid {
            assert_ne!(text, source, "{name}");
            let path = temp_file(name, &text);
            let error = install_from_path(Some(&path)).expect_err(name);
            assert!(error.contains(PATH_ENV), "{name}: {error}");
            assert_eq!(input_budget(), &embedded, "{name}: nothing installed");
        }

        let changed = source.replacen(
            &format!("\"max_bytes\": {}", embedded.pdf.max_bytes),
            "\"max_bytes\": 777",
            1,
        );
        let path = temp_file("valid", &changed);
        install_from_path(Some(&path)).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(input_budget().pdf.max_bytes, 777);
        assert_eq!(input_budget().docx, embedded.docx);
    }
}
