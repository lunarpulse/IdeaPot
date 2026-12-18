//! `cargo xtask verify` check that the generators of run-owned env files supply every key Compose requires.
//!
//! The pilot rehearsals (`scripts/verify-pilot-backup.sh`, `scripts/verify-pilot-ops.sh`) run Compose against a
//! run-owned env file instead of the worktree's `.env`. A key a compose file requires (`${NAME:?message}`) that the
//! file lacks stops the rehearsal at its first Compose call, so the keys are compared statically:
//!
//! - required = every `${NAME:?` of `docker-compose.yml` and `docker-compose.pilot.yml`;
//! - supplied by a generator = the helper's `run_env_generated` array (a password generated per run) plus its
//!   `run_env_operator` array (an input the operator must give, refused by name) plus the generator's own
//!   `run_env_exported` array (the keys it exports itself);
//! - a generator must source `scripts/pilot-run-env.sh` and call `write_run_env`.
//!
//! An array is read from the line that starts with `name=(` up to the first `)` outside a `#` comment; its items are
//! the whitespace-separated words, one per line or several per line. A violation names the generator and the key.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

const COMPOSE_FILES: [&str; 2] = ["docker-compose.yml", "docker-compose.pilot.yml"];
const HELPER_PATH: &str = "scripts/pilot-run-env.sh";
const HELPER_NAME: &str = "pilot-run-env.sh";
const GENERATORS: [&str; 2] = [
    "scripts/verify-pilot-backup.sh",
    "scripts/verify-pilot-ops.sh",
];

/// `cargo xtask verify` entry: the real generators supply every required key of the real compose files.
pub(crate) fn run_check() -> Result<(), String> {
    let root = Path::new(".");
    let mut required = BTreeSet::new();
    for file in COMPOSE_FILES {
        required.extend(required_keys(&read(root, file)?));
    }
    let helper = read(root, HELPER_PATH)?;
    let mut texts = Vec::new();
    for path in GENERATORS {
        texts.push((path, read(root, path)?));
    }
    let generators: Vec<(&str, &str)> = texts
        .iter()
        .map(|(path, text)| (*path, text.as_str()))
        .collect();
    let violations = check(&required, &helper, &generators)?;
    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations.join("; "))
    }
}

fn read(root: &Path, relative: &str) -> Result<String, String> {
    let path = root.join(relative);
    fs::read_to_string(&path).map_err(|error| format!("cannot read {}: {error}", path.display()))
}

/// The `NAME` of every `${NAME:?` in a compose file (`${NAME:-default}` and `${NAME}` require nothing).
fn required_keys(compose: &str) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    let mut rest = compose;
    while let Some(at) = rest.find("${") {
        rest = &rest[at + 2..];
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        if end > 0 && rest[end..].starts_with(":?") {
            keys.insert(rest[..end].to_owned());
        }
    }
    keys
}

/// The items of the bash array `array=( ... )` declared in `text` (comments and the closing parenthesis excluded).
fn array_items(text: &str, array: &str) -> Result<BTreeSet<String>, String> {
    let opener = format!("{array}=(");
    let mut lines = text.lines();
    let first = lines
        .by_ref()
        .map(str::trim_start)
        .find(|line| line.starts_with(&opener))
        .ok_or_else(|| format!("no `{opener}` declaration"))?;
    let mut items = BTreeSet::new();
    let mut segment = &first[opener.len()..];
    loop {
        let code = segment.split('#').next().unwrap_or("");
        let (body, closed) = match code.find(')') {
            Some(at) => (&code[..at], true),
            None => (code, false),
        };
        items.extend(body.split_whitespace().map(str::to_owned));
        if closed {
            return Ok(items);
        }
        segment = lines
            .next()
            .ok_or_else(|| format!("`{opener}` is never closed"))?;
    }
}

/// A generator sources the helper and calls `write_run_env` (a comment that names the file does not count).
fn uses_helper(text: &str) -> bool {
    let sources = text.lines().map(str::trim_start).any(|line| {
        (line.starts_with("source ") || line.starts_with(". ")) && line.contains(HELPER_NAME)
    });
    let writes = text.lines().any(|line| line.starts_with("write_run_env "));
    sources && writes
}

/// Violations of the comparison, each naming the generator and the key; `Err` when the helper's arrays cannot be read.
fn check(
    required: &BTreeSet<String>,
    helper: &str,
    generators: &[(&str, &str)],
) -> Result<Vec<String>, String> {
    let mut helper_keys = array_items(helper, "run_env_generated")
        .map_err(|error| format!("{HELPER_PATH}: {error}"))?;
    helper_keys.extend(
        array_items(helper, "run_env_operator")
            .map_err(|error| format!("{HELPER_PATH}: {error}"))?,
    );
    let mut violations = Vec::new();
    for (path, text) in generators {
        if !uses_helper(text) {
            violations.push(format!(
                "{path} does not source {HELPER_PATH} and call write_run_env"
            ));
        }
        let exported = match array_items(text, "run_env_exported") {
            Ok(items) => items,
            Err(error) => {
                violations.push(format!("{path}: {error}"));
                continue;
            }
        };
        for key in required {
            if !helper_keys.contains(key) && !exported.contains(key) {
                violations.push(format!(
                    "{path} supplies no value for the compose-required key {key} (not in run_env_generated or run_env_operator of {HELPER_PATH}, not in its own run_env_exported)"
                ));
            }
        }
    }
    Ok(violations)
}

// ---------------------------------------------------------------------------
// Positive control: in-memory fixtures
// ---------------------------------------------------------------------------

const PATH_A: &str = "scripts/generator-a.sh";
const PATH_B: &str = "scripts/generator-b.sh";

fn fixture_compose(keys: &[&str]) -> String {
    let mut text = String::from("services:\n  app:\n    environment:\n");
    for key in keys {
        text.push_str(&format!("      {key}: ${{{key}:?Set {key}}}\n"));
    }
    // Not required: a default and a bare reference.
    text.push_str("      OPTIONAL: ${OPTIONAL:-fallback}\n      BARE: ${BARE}\n");
    text
}

fn fixture_helper(generated: &[&str], operator: &[&str]) -> String {
    format!(
        "# header text that names run_env_exported and ) but declares nothing\nrun_env_generated=(\n  {}\n)\nrun_env_operator=(\n  {}\n)\n",
        generated.join("\n  "),
        operator.join("\n  ")
    )
}

fn fixture_generator(exported: &str) -> String {
    format!(
        "source scripts/pilot-run-env.sh\nwrite_run_env .env \"$run/stack.env\" || exit 2\nrun_env_exported=({exported})\n"
    )
}

fn keys_of(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn violations_of(
    required: &[&str],
    helper: &str,
    generators: &[(&str, &str)],
) -> Result<Vec<String>, String> {
    check(&keys_of(required), helper, generators)
}

/// `cargo xtask verify` positive control: a dropped key, a new required key nobody declares and a generator that
/// bypasses the helper fail, naming generator and key; the controls that supply every key pass.
pub(crate) fn pc_self_test() -> Result<(), String> {
    let required = ["GEN_PASSWORD", "OP_SECRET", "PILOT_HOST"];
    let helper = fixture_helper(&["GEN_PASSWORD"], &["OP_SECRET"]);
    let helper = helper.as_str();
    let exporting = fixture_generator("\n  PILOT_HOST\n");
    let exporting = exporting.as_str();

    // The compose reader finds exactly the `:?` keys.
    let compose = fixture_compose(&["GEN_PASSWORD", "OP_SECRET", "PILOT_HOST"]);
    if required_keys(&compose) != keys_of(&required) {
        return Err(format!(
            "required_keys read {:?}, expected {required:?}",
            required_keys(&compose)
        ));
    }

    // A generator that supplies every key passes (the clean control).
    let clean = violations_of(
        &required,
        helper,
        &[(PATH_A, exporting), (PATH_B, exporting)],
    )?;
    if !clean.is_empty() {
        return Err(format!("the clean control reported: {clean:?}"));
    }
    // A one-line array and a comment inside an array read the same way.
    let one_line = fixture_generator("PILOT_HOST");
    let commented = fixture_generator("\n  PILOT_HOST # NEW_KEY )\n");
    let (one_line, commented) = (one_line.as_str(), commented.as_str());
    for text in [one_line, commented] {
        let violations = violations_of(&required, helper, &[(PATH_A, text)])?;
        if !violations.is_empty() {
            return Err(format!("an array form was misread: {violations:?}"));
        }
    }

    // GUARD_GENERATOR_DROPS_KEY: one generator loses PILOT_HOST; only it is named.
    let dropped = fixture_generator("\n");
    let violations = violations_of(
        &required,
        helper,
        &[(PATH_A, exporting), (PATH_B, dropped.as_str())],
    )?;
    match violations.as_slice() {
        [only] if only.contains(PATH_B) && only.contains("PILOT_HOST") => {}
        _ => {
            return Err(format!(
                "a generator that dropped a key must be the only one named with that key: {violations:?}"
            ))
        }
    }

    // GUARD_NEW_REQUIRED_KEY: a new `:?` key nobody declares fails for every generator, naming the key; a comment that
    // names the key does not supply it; listing it as an operator input passes.
    let with_new = ["GEN_PASSWORD", "OP_SECRET", "PILOT_HOST", "NEW_KEY"];
    for generators in [
        [(PATH_A, exporting), (PATH_B, exporting)],
        [(PATH_A, commented), (PATH_B, commented)],
    ] {
        let violations = violations_of(&with_new, helper, &generators)?;
        for path in [PATH_A, PATH_B] {
            if !violations
                .iter()
                .any(|line| line.contains(path) && line.contains("NEW_KEY"))
            {
                return Err(format!(
                    "a new required key nobody declares must fail for {path}: {violations:?}"
                ));
            }
        }
    }
    let operator_input = fixture_helper(&["GEN_PASSWORD"], &["OP_SECRET", "NEW_KEY"]);
    let declared = violations_of(
        &with_new,
        operator_input.as_str(),
        &[(PATH_A, exporting), (PATH_B, exporting)],
    )?;
    if !declared.is_empty() {
        return Err(format!(
            "a key declared as an operator input must pass: {declared:?}"
        ));
    }

    // A generator that only mentions the helper in a comment, one without the array, and a helper without its arrays.
    let bypass = "# uses scripts/pilot-run-env.sh\nrun_env_exported=(\n  PILOT_HOST\n)\n";
    let violations = violations_of(&required, helper, &[(PATH_A, bypass)])?;
    if !violations
        .iter()
        .any(|line| line.contains(PATH_A) && line.contains(HELPER_PATH))
    {
        return Err(format!(
            "a generator that bypasses the helper must be named: {violations:?}"
        ));
    }
    let no_array = "source scripts/pilot-run-env.sh\nwrite_run_env .env x\n";
    let violations = violations_of(&required, helper, &[(PATH_A, no_array)])?;
    if !violations
        .iter()
        .any(|line| line.contains(PATH_A) && line.contains("run_env_exported"))
    {
        return Err(format!(
            "a generator without run_env_exported must be named: {violations:?}"
        ));
    }
    if violations_of(&required, "no arrays here\n", &[(PATH_A, exporting)]).is_ok() {
        return Err("a helper without its arrays must be an error, not a pass".to_owned());
    }
    Ok(())
}
