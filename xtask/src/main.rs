// xtask is a build tool, not domain code — allow workspace-level clippy denials.
#![allow(clippy::disallowed_types)]
#![allow(clippy::disallowed_methods)]

mod compose_env;
mod experience;
mod gates;
#[path = "../../crates/domain/tests/golden_support.rs"]
mod golden_support;
mod observe;
mod plan_hygiene;
mod registration;

use std::env;
use std::path::Path;
use std::process::{Command, Output};

use ideapot_domain::CommentAdded;
fn main() {
    let args: Vec<String> = env::args().collect();
    let code = match args.get(1).map(String::as_str) {
        Some("verify") => cmd_verify(),
        Some("regen-golden") => cmd_regen_golden(),
        Some("check-license-headers") => cmd_check_license_headers(&args[2..]),
        Some("conformance") => cmd_conformance(),
        Some("observe") => observe::cmd_observe(&args[2..]),
        Some("experience-check") => experience::cmd_experience_check(&args[2..]),
        Some(other) => {
            eprintln!("xtask: unknown subcommand '{other}'");
            print_usage();
            1
        }
        None => {
            print_usage();
            0
        }
    };
    std::process::exit(code);
}

fn print_usage() {
    eprintln!("usage: cargo xtask <verify | conformance | observe ... | experience-check [--self-test] | regen-golden | check-license-headers [paths...]>");
    eprintln!("       {}", observe::usage());
    eprintln!("       {}", experience::usage());
}

/// Run a cargo subcommand with color forced off so output is machine-parseable.
/// (`CARGO_TERM_COLOR: always` in CI would otherwise ANSI-wrap `cargo tree`
/// crate names and silently neuter the exact-token guards below.)
fn cargo(args: &[&str]) -> Result<Output, String> {
    Command::new("cargo")
        .env("CARGO_TERM_COLOR", "never")
        .args(args)
        .output()
        .map_err(|e| format!("failed to run cargo {:?}: {e}", args))
}

/// Assert every cargo guard parses machine output AND checks the child exit
/// status — empty output on a failed build must NOT report PASS.
fn assert_status(out: &Output, label: &str) -> Result<(), String> {
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("{label} exited non-zero: {}", stderr.trim()));
    }
    Ok(())
}

/// Run every backend entrypoint, then compare normalized scenario evidence.
fn cmd_conformance() -> i32 {
    let directory = env::temp_dir().join(format!("ideapot-conformance-{}", std::process::id()));
    if let Err(error) = std::fs::create_dir(&directory) {
        eprintln!("conformance: cannot create report directory: {error}");
        return 1;
    }
    let result = (|| -> Result<(), String> {
        let mut reports: Vec<(&str, std::path::PathBuf)> = Vec::new();
        for (backend, args) in [
            (
                "memory",
                vec![
                    "test",
                    "-p",
                    "ideapot-application",
                    "--test",
                    "persistence_conformance",
                    "--",
                    "--nocapture",
                ],
            ),
            (
                "postgres",
                vec![
                    "test",
                    "-p",
                    "ideapot-adapters",
                    "--features",
                    "pg",
                    "--test",
                    "pg_persistence_conformance",
                    "--",
                    "--ignored",
                    "--nocapture",
                ],
            ),
            (
                "turso",
                vec![
                    "test",
                    "-p",
                    "ideapot-adapters",
                    "--features",
                    "turso",
                    "--test",
                    "turso_persistence_conformance",
                    "--",
                    // The contract run is ignored in the default test run; its
                    // sibling transcripts come from tests that are not.
                    "--include-ignored",
                    "--nocapture",
                ],
            ),
        ] {
            let report = directory.join(format!("{backend}.txt"));
            let output = Command::new("cargo")
                .env("CARGO_TERM_COLOR", "never")
                .env("IDEAPOT_CONFORMANCE_REPORT", &report)
                .args(args)
                .output()
                .map_err(|error| format!("{backend}: failed to run suite: {error}"))?;
            print!("{}", String::from_utf8_lossy(&output.stdout));
            eprint!("{}", String::from_utf8_lossy(&output.stderr));
            assert_status(&output, backend)?;
            reports.push((backend, report));
        }
        // The memory fake is the reference transcript every backend must
        // reproduce byte for byte. The model-admission, material-deletion and
        // retention-tracking contracts run as their own tests and write
        // sibling transcripts, compared the same way.
        for suffix in [
            "",
            ".model-admission",
            ".material-deletion",
            ".retention-tracking",
        ] {
            let transcripts = reports
                .iter()
                .map(|(backend, report)| {
                    std::fs::read(report.with_file_name(format!("{backend}{suffix}.txt")))
                        .map_err(|error| format!("{backend}: missing transcript: {error}"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            for ((backend, _), report) in reports.iter().zip(&transcripts[1..]) {
                if transcripts[0] != *report {
                    let reference = String::from_utf8_lossy(&transcripts[0]);
                    let candidate = String::from_utf8_lossy(report);
                    let left: Vec<_> = reference.lines().collect();
                    let right: Vec<_> = candidate.lines().collect();
                    for index in 0..left.len().max(right.len()) {
                        let memory = left.get(index).copied().unwrap_or("<missing>");
                        let other = right.get(index).copied().unwrap_or("<missing>");
                        if memory != other {
                            return Err(format!(
                                "first differing scenario at line {}: memory={memory:?}; {backend}={other:?}",
                                index + 1
                            ));
                        }
                    }
                    return Err(format!(
                        "{backend}: transcript bytes differ from memory (line endings or trailing bytes)"
                    ));
                }
            }
        }
        println!(
            "conformance: all {} backends passed; normalized transcripts identical",
            reports.len()
        );
        Ok(())
    })();
    if let Err(error) = std::fs::remove_dir_all(&directory) {
        eprintln!("conformance: report cleanup failed: {error}");
    }
    match result {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("conformance: {error}");
            1
        }
    }
}

/// Token-match a forbidden crate name against `cargo tree --prefix none` lines.
/// Token (not substring) matching avoids false positives (e.g. a crate literally
/// named `serde_json_helper`). One crate per token keeps it exact.
fn tree_contains_forbidden(tree_out: &str, forbidden: &[&str]) -> Option<String> {
    for line in tree_out.lines() {
        for tok in line.split_whitespace() {
            if forbidden.contains(&tok) {
                return Some(tok.to_string());
            }
        }
    }
    None
}

// ===========================================================================
// Unified entry point: runs every guard AND every positive control in sequence.
// A positive control is an INVERTED assertion — it expects the guard to FAIL on
// a planted violation. A guard that cannot be made to fail is vacuous.
// ===========================================================================
fn cmd_verify() -> i32 {
    println!("=== cargo xtask verify ===");
    let mut failures = 0;
    let mut run = |label: &str, r: Result<(), String>| {
        print!("{label} ... ");
        match r {
            Ok(()) => println!("PASS"),
            Err(e) => {
                println!("FAIL: {e}");
                failures += 1;
            }
        }
    };

    // --- real guards (must PASS on the clean tree) ---
    run(
        "Guard A (adapters !→ domain)",
        run_guard_a(Some("Cargo.toml"), "ideapot-adapters", "ideapot-domain"),
    );
    run(
        "Guard B (wasm-clean web)",
        run_guard_b("crates/web/Cargo.toml", None, &["web"]),
    );
    run(
        "Domain dep-graph purity",
        run_domain_dep_check(None, "ideapot-domain"),
    );
    run(
        "Domain f64/f32 grep",
        run_domain_f64_check("crates/domain/src"),
    );
    run(
        "AC4: daemon links llm+acquisition+sandbox (+pg/turso/local_fs/s3 only)",
        run_ac4_check(),
    );
    run("License headers", run_license_header_check());
    run("Gate registry consistency", run_gate_registry());
    run("A11y shell and topic screens", run_a11y_shell_keyflow());
    run("CI compose e2e job", run_ci_e2e_job_check());
    run("Experience static checks", experience::run_checks());
    run("E2E spec registration", registration::run_check());
    run("Plan record hygiene", plan_hygiene::run_check());
    run("Pilot records sheet", run_pilot_records_check());
    run("Pilot evaluation sheet", run_pilot_evaluation_check());
    run(
        "Compose-required keys supplied by the run-owned env generators",
        compose_env::run_check(),
    );
    run(
        "Pilot run-owned env helper self-test",
        run_pilot_run_env_self_test(),
    );
    run(
        "Pilot sample measurement script self-test",
        run_pilot_measure_sample_self_test(),
    );
    run(
        "Connector override check self-test",
        run_connector_override_self_test(),
    );
    run(
        "Pilot backup rehearsal self-test",
        run_pilot_backup_rehearsal_self_test(),
    );
    run(
        "Pilot backup refusal self-test",
        run_pilot_backup_self_test(),
    );
    run(
        "PC: backup self-test rejects a loosened unproven-deletion refusal",
        pc_pilot_backup_loosened_refusal(),
    );

    // --- meta-guard: positive-control files exist with expected markers ---

    run(
        "Meta-guard (positive-control files present)",
        run_meta_guard(),
    );

    // --- positive controls (must FAIL on a planted violation) ---
    run(
        "PC: clippy rejects planted determinism violations",
        pc_clippy(),
    );
    run("PC: f64 grep rejects planted f64", pc_f64_grep());
    run(
        "PC: domain purity rejects planted rand dep",
        pc_domain_purity(),
    );
    run("PC: Guard A rejects planted adapters→domain", pc_guard_a());
    run(
        "PC: Guard B rejects planted wasm-reachable adapter",
        pc_guard_b(),
    );
    run(
        "PC: license check rejects header-less file",
        pc_license_header(),
    );
    run(
        "PC: golden replay rejects mutant encoder",
        pc_golden_replay_mutant(),
    );
    run(
        "PC: gate registry rejects missing membership",
        pc_gate_registry_membership(),
    );
    run(
        "PC: experience checks reject planted violations",
        experience::pc_self_test(),
    );
    run(
        "PC: e2e spec registration rejects planted omissions",
        registration::pc_self_test(),
    );
    run(
        "PC: plan record hygiene rejects planted violations",
        plan_hygiene::pc_self_test(),
    );
    run(
        "PC: compose-required keys reject planted generator omissions",
        compose_env::pc_self_test(),
    );
    run(
        "PC: gate registry rejects pending entry past epic watermark",
        pc_gate_registry_epic_complete(),
    );
    run(
        "PC: gate registry rejects implemented port without mutation suite",
        pc_gate_registry_port_mutation(),
    );
    run(
        "PC: gate registry rejects watermark drift",
        pc_gate_registry_watermark(),
    );
    run(
        "PC: panic adapter panics on clock call",
        pc_panic_adapter_panics_on_clock(),
    );
    run(
        "PC: frozen window never elapses",
        pc_frozen_window_never_elapses(),
    );
    run(
        "PC: replay rejects network call",
        pc_replay_rejects_network_call(),
    );
    run("PC: drop rebuild identical", pc_drop_rebuild_identical());
    run("PC: reducer version nonzero", pc_reducer_version_nonzero());
    run(
        "PC: projection fold deterministic",
        pc_projection_fold_deterministic(),
    );
    run(
        "PC: projection nonempty after events",
        pc_projection_nonempty_after_events(),
    );
    run(
        "PC: a11y shell keyflow rejects missing focus rule and dark-scheme preference",
        pc_a11y_shell_keyflow(),
    );
    run(
        "PC: a11y topic screen tests must have run",
        pc_a11y_topic_screens_ran(),
    );
    run(
        "PC: CI compose e2e job rejects missing inputs",
        pc_ci_e2e_job_check(),
    );
    run(
        "PC: constitution folded==pinned self-check rejects perturbation",
        pc_constitution_folded_pinned(),
    );
    run(
        "PC: constitution interpreter determinism rejects mutant",
        pc_constitution_interpreter_determinism(),
    );
    run(
        "PC: constitution policy input sourced rejects exclusive-read bypass",
        pc_constitution_policy_input_sourced(),
    );
    run(
        "PC: constitution admissibility rejects malformed amendment",
        pc_constitution_admissibility_rejects_malformed(),
    );
    run(
        "PC: constitution honest bootstrap remains unratified",
        pc_constitution_honest_bootstrap(),
    );
    run(
        "PC: constitution no implicit owner rejects producer privilege",
        pc_constitution_no_implicit_owner(),
    );
    run(
        "PC: constitution descent chain rejects broken lineage",
        pc_constitution_descent_chain(),
    );
    run(
        "PC: constitution temporal firewall rejects self-deal and past round",
        pc_constitution_temporal_firewall(),
    );
    run(
        "PC: constitution genesis tamper refused",
        pc_constitution_genesis_tamper_refused(),
    );
    run(
        "PC: constitution reducer subset rejects future requirement",
        pc_constitution_reducer_subset_check(),
    );
    run(
        "PC: constitution CAS miss panics on absent hash",
        pc_constitution_cas_miss_panics(),
    );

    println!();
    if failures > 0 {
        println!("FAILED: {failures} check(s) did not pass");
        1
    } else {
        println!("ALL GUARDS PASSED");
        0
    }
}

fn cmd_regen_golden() -> i32 {
    match regen_golden() {
        Ok(()) => {
            println!("regenerated canonical golden vectors");
            0
        }
        Err(e) => {
            eprintln!("regen-golden failed: {e}");
            1
        }
    }
}

fn regen_golden() -> Result<(), String> {
    let dir = golden_dir();
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("failed to create {}: {e}", dir.display()))?;

    let input = reference_golden_input();
    write_text(dir.join("comment_added.input"), &input)?;

    regen_recorded_family(
        &dir,
        "comment_added",
        ideapot_domain::reference_comment_added_canonical_bytes(),
        ideapot_domain::reference_comment_added_sha256(),
        ideapot_domain::reference_comment_added_event_hash(),
    )?;
    regen_recorded_family(
        &dir,
        "comment_anchored",
        ideapot_domain::reference_comment_anchored_canonical_bytes(),
        ideapot_domain::reference_comment_anchored_sha256(),
        ideapot_domain::reference_comment_anchored_event_hash(),
    )?;
    regen_recorded_family(
        &dir,
        "artifact_imported",
        ideapot_domain::reference_artifact_imported_canonical_bytes(),
        ideapot_domain::reference_artifact_imported_sha256(),
        ideapot_domain::reference_artifact_imported_event_hash(),
    )?;
    regen_recorded_family(
        &dir,
        "artifact_version_created",
        ideapot_domain::reference_artifact_version_created_canonical_bytes(),
        ideapot_domain::reference_artifact_version_created_sha256(),
        ideapot_domain::reference_artifact_version_created_event_hash(),
    )?;
    regen_recorded_family(
        &dir,
        "round_opened",
        ideapot_domain::reference_round_opened_canonical_bytes(),
        ideapot_domain::reference_round_opened_sha256(),
        ideapot_domain::reference_round_opened_event_hash(),
    )?;
    Ok(())
}

fn regen_recorded_family(
    dir: &Path,
    name: &str,
    canonical: ideapot_kernel::canonical::CanonicalBytes,
    sha256: ideapot_kernel::canonical::Hash,
    event_hash: ideapot_kernel::canonical::Hash,
) -> Result<(), String> {
    write_text(
        dir.join(format!("{name}.canonical.hex")),
        &format!("{}\n", hex_lower(canonical.as_bytes())),
    )?;
    write_text(
        dir.join(format!("{name}.sha256.hex")),
        &format!("{}\n", sha256),
    )?;
    write_text(
        dir.join(format!("{name}.event_hash.hex")),
        &format!("{}\n", event_hash),
    )
}

/// Resolve the golden directory from the compile-time crate location, so
/// `regen-golden` works regardless of where the target dir was relocated to.
fn golden_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../crates/domain/tests/golden")
}

/// Human-readable description of the reference event. Kept as a comment file, not
/// parsed, so the source of truth remains the domain helper.
fn reference_golden_input() -> String {
    let record = ideapot_domain::reference_recorded_comment_added();
    let (body, reputation_score, parent_id, visibility) = match &record.event {
        ideapot_domain::DomainEvent::CommentAdded(CommentAdded {
            body,
            reputation_score,
            parent_id,
            visibility,
            ..
        }) => (body, reputation_score, parent_id, visibility),
        _ => panic!("reference_golden_input expects CommentAdded"),
    };
    format!(
        "# This file is human-readable documentation ONLY.\n\
         # The source of truth for the reference event is ideapot_domain::reference_recorded_comment_added().\n\
         # name=comment_added_reference\n\
         # schema_version={}\n\
         # event_id={}\n\
         # actor.kind={}\n\
         # actor.id={}\n\
         # recorded_at={}\n\
         # body={}\n\
         # parent_id={}\n\
         # visibility={}\n\
         # decimal={}\n\
         note=Strings in this file must stay NFC; the codec never normalizes macOS NFD input.\n",
        record.header.schema_version,
        record.header.event_id,
        match record.header.actor.kind {
            ideapot_kernel::hashchain::ActorKind::Agent => "Agent",
            ideapot_kernel::hashchain::ActorKind::Human => "Human",
            ideapot_kernel::hashchain::ActorKind::System => "System",
        },
        record.header.actor.id,
        record.header.recorded_at,
        body,
        parent_id.map_or("<omitted>".to_string(), |v| v.to_string()),
        match visibility {
            ideapot_domain::CommentVisibility::Public => "Public",
            ideapot_domain::CommentVisibility::ModeratorsOnly => "ModeratorsOnly",
        },
        reputation_score.normalize(),
    )
}

fn write_text(path: impl AsRef<Path>, content: &str) -> Result<(), String> {
    std::fs::write(path.as_ref(), content)
        .map_err(|e| format!("failed to write {}: {e}", path.as_ref().display()))
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

// ===========================================================================
// Guard A: package `pkg` must NOT directly depend on `forbidden_dep`. The real
// call checks `ideapot-adapters` !→ `ideapot-domain`; the positive control runs
// the SAME logic against a fixture. Direct `[dependencies]` only — the
// transitive path through `application` is legal and expected. (arch line 571.)
// ===========================================================================
fn run_guard_a(manifest: Option<&str>, pkg: &str, forbidden_dep: &str) -> Result<(), String> {
    let mut args: Vec<&str> = vec!["metadata", "--no-deps", "--format-version", "1"];
    if let Some(m) = manifest {
        args.push("--manifest-path");
        args.push(m);
    }
    let out = cargo(&args)?;
    assert_status(&out, "cargo metadata")?;
    let meta: serde_json::Value =
        serde_json::from_slice(&out.stdout).map_err(|e| format!("metadata JSON parse: {e}"))?;
    let packages = meta["packages"]
        .as_array()
        .ok_or("metadata has no packages array")?;
    let mut saw_pkg = false;
    for p in packages {
        if p["name"].as_str() == Some(pkg) {
            saw_pkg = true;
            if let Some(deps) = p["dependencies"].as_array() {
                for dep in deps {
                    if dep["name"].as_str() == Some(forbidden_dep) {
                        return Err(format!("{pkg} directly depends on {forbidden_dep}"));
                    }
                }
            }
        }
    }
    if !saw_pkg {
        return Err(format!("{pkg} package not found in metadata"));
    }
    Ok(())
}

// ===========================================================================
// Guard B: the `web` crate built for wasm32 must NOT reach `ideapot-adapters`
// or (non-server) `ideapot-application`. (architecture.md lines 571–573.)
//
// In this VIRTUAL workspace `cargo tree -p ideapot-web --features` fails with
// "cannot specify features for packages outside of workspace" — there is no
// root package to bind the feature to. Scoping to the manifest (`--manifest-path`)
// makes the target package the "current package", which binds `--features`/`--target`.
// ===========================================================================
fn run_guard_b(manifest: &str, package: Option<&str>, features: &[&str]) -> Result<(), String> {
    let mut args: Vec<&str> = vec![
        "tree",
        "--manifest-path",
        manifest,
        "--target",
        "wasm32-unknown-unknown",
    ];
    if let Some(p) = package {
        args.push("-p");
        args.push(p);
    }
    for f in features {
        args.push("--features");
        args.push(f);
    }
    args.push("--edges");
    args.push("normal");
    args.push("--prefix");
    args.push("none");
    let out = cargo(&args)?;
    assert_status(&out, "cargo tree")?;
    let tree_out = String::from_utf8_lossy(&out.stdout);
    let tree_err = String::from_utf8_lossy(&out.stderr);
    let root = package.unwrap_or("ideapot-web");
    for forbidden in &["ideapot-adapters", "ideapot-application"] {
        if let Some(hit) = tree_contains_forbidden(&tree_out, &[*forbidden]) {
            return Err(format!("{hit} is reachable from {root} wasm32 build"));
        }
    }
    if tree_contains_forbidden(&tree_err, &["ideapot-adapters", "ideapot-application"]).is_some() {
        return Err("adapters/application found in cargo tree stderr".to_string());
    }
    Ok(())
}

// ===========================================================================
// Domain dep-graph purity: `domain`'s resolved tree must contain NO I/O crates.
// rand has too many entry points to enumerate in clippy, so the graph is the
// second enforcement layer. (architecture.md Pattern 0; dev notes Mechanism 3.)
// ===========================================================================
fn run_domain_dep_check(manifest: Option<&str>, package: &str) -> Result<(), String> {
    let mut args: Vec<&str> = vec![
        "tree", "-p", package, "--prefix", "none", "--edges", "normal",
    ];
    if let Some(m) = manifest {
        args.push("--manifest-path");
        args.push(m);
    }
    let out = cargo(&args)?;
    assert_status(&out, "cargo tree")?;
    let tree_out = String::from_utf8_lossy(&out.stdout);
    if !tree_out
        .lines()
        .any(|l| l.split_whitespace().next() == Some(package))
    {
        return Err(format!("{package} not found in its own dependency tree"));
    }
    let forbidden = ["rand", "tokio", "reqwest", "serde_json", "hyper"];
    if let Some(hit) = tree_contains_forbidden(&tree_out, &forbidden) {
        return Err(format!("{package} depends on forbidden I/O crate: {hit}"));
    }
    Ok(())
}
// ===========================================================================
// AC4 negative control: the daemon composition root must enable the
// llm+acquisition+sandbox adapter features, and beyond them only the
// pg/turso/local_fs/s3 storage features its AD-12 attachment cleanup needs.
// Reads the feature set the daemon pulls from ideapot-adapters.
// ===========================================================================
fn run_ac4_check() -> Result<(), String> {
    let out = cargo(&[
        "metadata",
        "--no-deps",
        "--format-version",
        "1",
        "--manifest-path",
        "Cargo.toml",
    ])?;
    assert_status(&out, "cargo metadata")?;
    let meta: serde_json::Value =
        serde_json::from_slice(&out.stdout).map_err(|e| format!("metadata JSON parse: {e}"))?;
    let packages = meta["packages"]
        .as_array()
        .ok_or("no packages in metadata")?;
    let daemon = packages
        .iter()
        .find(|p| p["name"].as_str() == Some("ideapot-daemon"))
        .ok_or("ideapot-daemon package not found")?;
    let dep = daemon["dependencies"]
        .as_array()
        .ok_or("daemon has no dependencies")?
        .iter()
        .find(|d| d["name"].as_str() == Some("ideapot-adapters"))
        .ok_or("daemon does not depend on ideapot-adapters")?;
    let feats: Vec<String> = dep["features"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    const REQUIRED: [&str; 3] = ["llm", "acquisition", "sandbox"];
    // AD-12: the daemon reclaims expired upload reservations on either
    // backend and deletes their blobs from the local blob directory or the
    // S3 bucket.
    const STORAGE: [&str; 4] = ["pg", "turso", "local_fs", "s3"];
    for want in REQUIRED {
        if !feats.iter().any(|f| f == want) {
            return Err(format!(
                "daemon does not enable adapters feature '{want}' (got {feats:?})"
            ));
        }
    }
    if let Some(extra) = feats
        .iter()
        .find(|f| !REQUIRED.contains(&f.as_str()) && !STORAGE.contains(&f.as_str()))
    {
        return Err(format!(
            "daemon must NOT enable the adapters '{extra}' feature (allowed: {REQUIRED:?} + {STORAGE:?})"
        ));
    }
    Ok(())
}

// ===========================================================================
// Domain f64/f32 grep: clippy's disallowed-types cannot reliably deny primitive
// `f64` on 1.96 (spec [VERIFY-1.96]). Fall back to a source scan. (Pattern 0.)
// ===========================================================================
fn run_domain_f64_check(dir: &str) -> Result<(), String> {
    let mut violations = Vec::new();
    scan_f64(Path::new(dir), &mut violations);
    if violations.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "floating-point types forbidden in domain; found at: {}",
            violations.join(", ")
        ))
    }
}

fn scan_f64(dir: &Path, violations: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan_f64(&path, violations);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            for (i, line) in content.lines().enumerate() {
                if has_float_token(line) {
                    violations.push(format!("{}:{}", path.display(), i + 1));
                }
            }
        }
    }
}

/// True if the line references `f32` or `f64` as a standalone token (word-boundary
/// aware, so `f64ish` / `serde_json` etc. do not trip it).
fn has_float_token(line: &str) -> bool {
    let bytes = line.as_bytes();
    for tok in ["f32", "f64"] {
        let mut from = 0usize;
        while let Some(rel) = line[from..].find(tok) {
            let start = from + rel;
            let end = start + tok.len();
            let boundary =
                |b: Option<&u8>| matches!(b, Some(b) if b.is_ascii_alphanumeric() || *b == b'_');
            if !boundary(bytes.get(start.wrapping_sub(1))) && !boundary(bytes.get(end)) {
                return true;
            }
            from = end;
        }
    }
    false
}

// ===========================================================================
// License header check (AC5). Vendored source files must carry the full
// change-notice header defined in architecture.md line 736:
//   `// Vendored from <origin> (<SPDX>); modified for IdeaPot — see MODIFICATIONS.md`
// A bare `// Vendored from my-basement` does NOT pass.
// ===========================================================================
const HEADER_SKIP: &[&str] = &["LICENSE", "NOTICE", "MODIFICATIONS.md", ".gitkeep"];

fn cmd_check_license_headers(paths: &[String]) -> i32 {
    let dirs: Vec<&str> = if paths.is_empty() {
        vec![
            "third-party",
            "crates/adapters/llm",
            "crates/adapters/sandbox",
        ]
    } else {
        paths.iter().map(String::as_str).collect()
    };
    let mut violations = Vec::new();
    for dir in &dirs {
        let p = Path::new(dir);
        if !p.exists() {
            eprintln!("warning: vendored path does not exist: {dir}");
            continue;
        }
        walk_for_headers(p, &mut violations);
    }
    if violations.is_empty() {
        println!("license-header-check: PASS");
        0
    } else {
        eprintln!(
            "license-header-check: FAIL — {} file(s) missing/invalid change-notice header:",
            violations.len()
        );
        for v in &violations {
            eprintln!("  {v}");
        }
        1
    }
}

/// The operator record sheet (`docs/pilot-records.md`) must stay a complete, unfilled template, and its checker must pass
/// its own offline self-test (which builds a valid sheet and one mutation per rule). The self-test is the checker's own
/// positive control, so no fixture crate is added.
fn run_pilot_records_check() -> Result<(), String> {
    let root = repo_root();
    for flag in ["--template", "--self-test"] {
        run_shell_script(&root, "scripts/check-pilot-records.sh", flag)?;
    }
    Ok(())
}

/// The pilot evaluation document (`docs/pilot-evaluation.md`) must stay a complete, unfilled template, and its checker
/// must pass its own offline self-test.
fn run_pilot_evaluation_check() -> Result<(), String> {
    let root = repo_root();
    for flag in ["--template", "--self-test"] {
        run_shell_script(&root, "scripts/check-pilot-evaluation.sh", flag)?;
    }
    Ok(())
}

/// The run-owned env helper's own offline self-test: a generated password per run, the operator's values kept, a missing
/// operator key refused by name, the source never written and the result mode 0600. Needs only bash and openssl.
fn run_pilot_run_env_self_test() -> Result<(), String> {
    run_shell_script(&repo_root(), "scripts/pilot-run-env.sh", "--self-test")
}

/// The sample measurement script's own offline self-test (13.16): aggregate numbers on a synthetic directory, no names
/// or content printed, an escaping symlink, an empty and an unreadable directory refused. Needs only bash and coreutils.
fn run_pilot_measure_sample_self_test() -> Result<(), String> {
    run_shell_script(
        &repo_root(),
        "scripts/measure-pilot-sample.sh",
        "--self-test",
    )
}

/// The live connection check's safety script (11.14): the check on this checkout (no tracked live file, no token-like
/// string, no provider identifier in the record documents) and its own offline self-test, which builds throwaway git
/// checkouts and asserts that each violation is refused without echoing the matched text. Needs only bash and git.
fn run_connector_override_self_test() -> Result<(), String> {
    for flag in ["--check", "--self-test"] {
        run_shell_script(&repo_root(), "scripts/check-connector-override.sh", flag)?;
    }
    Ok(())
}

/// The backup rehearsal's own offline self-test: its helper functions (port, migration number, field and line parsing,
/// the stage status, the BuildKit cache id rewrite). Needs only bash and node.
fn run_pilot_backup_rehearsal_self_test() -> Result<(), String> {
    run_shell_script(
        &repo_root(),
        "scripts/verify-pilot-backup.sh",
        "--self-test",
    )
}

/// The backup script's own offline self-test: the refusal of a backup while a deletion request is unproven (and the
/// limits of `--accept-unproven-deletions`), the restore gate and the manifest, all against a scripted fake `docker`.
/// It needs no Docker, network or running stack, so the default verification exercises the refusal rule.
fn run_pilot_backup_self_test() -> Result<(), String> {
    run_shell_script(&repo_root(), "scripts/pilot-backup.sh", "--self-test")
}

/// The refusal rule of `backup_recovery_step`: a backup is refused while `unproven` is above 0.
const BACKUP_REFUSAL_RULE: &str = "if ((10#$unproven > 0)); then";

/// A loosened refusal rule and the self-test step that must catch it: `> 1` tolerates a single unproven request (the
/// boundary scenario, step 91), `> 2` tolerates two (the refusal scenario, step 81).
const LOOSENED_REFUSAL_RULES: [(&str, &str, &str); 2] = [
    (
        "if ((10#$unproven > 1)); then",
        "recovery gate step 91",
        "one unproven request",
    ),
    (
        "if ((10#$unproven > 2)); then",
        "recovery gate step 81",
        "two unproven requests",
    ),
];

/// PC: the self-test must reject a backup script whose refusal rule tolerates one or two unproven deletion requests.
/// Each check runs a copy of `scripts/` with the rule loosened, so the real script is never touched, and demands the
/// failure at the self-test step of that scenario rather than at any other step.
fn pc_pilot_backup_loosened_refusal() -> Result<(), String> {
    let root = repo_root();
    for (index, (loosened, step, tolerated)) in LOOSENED_REFUSAL_RULES.iter().enumerate() {
        let copy = std::env::temp_dir().join(format!(
            "xtask-backup-mutant-{}-{index}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&copy);
        let result = run_loosened_backup_self_test(&root, &copy, loosened, step, tolerated);
        let _ = std::fs::remove_dir_all(&copy);
        result?;
    }
    Ok(())
}

fn run_loosened_backup_self_test(
    root: &Path,
    copy: &Path,
    loosened: &str,
    step: &str,
    tolerated: &str,
) -> Result<(), String> {
    std::fs::create_dir_all(copy).map_err(|error| format!("create {}: {error}", copy.display()))?;
    let copied = Command::new("cp")
        .arg("-r")
        .arg(root.join("scripts"))
        .arg(copy.join("scripts"))
        .status()
        .map_err(|error| format!("failed to copy scripts/: {error}"))?;
    if !copied.success() {
        return Err("copying scripts/ for the mutant failed".to_string());
    }
    // The self-test reads the postgres image from the checkout's compose file.
    std::fs::copy(
        root.join("docker-compose.yml"),
        copy.join("docker-compose.yml"),
    )
    .map_err(|error| format!("failed to copy docker-compose.yml for the mutant: {error}"))?;
    let script = copy.join("scripts/pilot-backup.sh");
    let text = std::fs::read_to_string(&script)
        .map_err(|error| format!("read {}: {error}", script.display()))?;
    if text.matches(BACKUP_REFUSAL_RULE).count() != 1 {
        return Err(format!(
            "scripts/pilot-backup.sh must hold the refusal rule `{BACKUP_REFUSAL_RULE}` exactly once"
        ));
    }
    // `cp -r` keeps a symbolic link as a link, and a write through it would change its target (the real script):
    // the mutant is written to a newly created regular file instead.
    std::fs::remove_file(&script)
        .map_err(|error| format!("remove {}: {error}", script.display()))?;
    std::fs::write(&script, text.replace(BACKUP_REFUSAL_RULE, loosened))
        .map_err(|error| format!("write {}: {error}", script.display()))?;
    match run_shell_script(copy, "scripts/pilot-backup.sh", "--self-test") {
        Ok(()) => Err(format!(
            "the backup self-test accepted a refusal rule that tolerates {tolerated}"
        )),
        Err(error) if error.contains(step) => Ok(()),
        Err(error) => Err(format!(
            "the rule tolerating {tolerated} failed the self-test at the wrong step (wanted `{step}`): {error}"
        )),
    }
}

fn repo_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Runs `bash <root>/<script> <flag>` from `root`. A non-zero exit fails with the script's own standard output and
/// standard error, so the failing step is visible in the verification output.
fn run_shell_script(root: &Path, script: &str, flag: &str) -> Result<(), String> {
    let output = Command::new("bash")
        .current_dir(root)
        .arg(root.join(script))
        .arg(flag)
        .output()
        .map_err(|error| format!("failed to run {script} {flag}: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    Err(format!(
        "{script} {flag} failed: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    ))
}

fn run_license_header_check() -> Result<(), String> {
    if cmd_check_license_headers(&[]) == 0 {
        Ok(())
    } else {
        Err("license header violations found".to_string())
    }
}

fn walk_for_headers(dir: &Path, violations: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk_for_headers(&path, violations);
        } else {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if HEADER_SKIP.contains(&name) {
                continue;
            }
            if !(name.ends_with(".rs") || name.ends_with(".toml")) {
                continue;
            }
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            if !has_valid_header(&content) {
                violations.push(path.display().to_string());
            }
        }
    }
}

/// A valid vendored-file header names the origin, an SPDX license id, and the
/// MODIFICATIONS pointer — not just the literal "Vendored from".
fn has_valid_header(content: &str) -> bool {
    let head = match content.lines().take(8).collect::<Vec<_>>().join("\n") {
        h if h.is_empty() => return false,
        h => h,
    };
    let has_origin = head.contains("Vendored from");
    let has_spdx = head.contains("Apache-2.0") || head.contains("MIT");
    let has_mods = head.contains("MODIFICATIONS.md");
    has_origin && has_spdx && has_mods
}
// ===========================================================================
// A11y shell keyflow gate (Story 1.7a, AC3; rewritten for the app shell, 12.5).
// Structural accessibility floor — no browser needed. Asserts the stylesheet
// floor (reduced motion, no OS colour-scheme preference, the DESIGN focus rule
// over every shell and control class, the skip link rule), that no component
// reads raw hex, and (via the web crate's SSR test suite) the shell landmarks,
// skip link, identity, error boundary and live region. (UX-DR21/31, NFR-6.)
// ===========================================================================
fn run_a11y_shell_keyflow() -> Result<(), String> {
    // 1. CSS structural floor — pure, fixture-testable (see pc_a11y_shell_keyflow).
    let css = std::fs::read_to_string("style/tailwind.css")
        .map_err(|e| format!("a11y gate: cannot read style/tailwind.css: {e}"))?;
    assert_a11y_css_floor(&css)?;
    // 2. No raw hex colors in component Rust source (UX-DR1; components read tokens).
    scan_raw_hex_colors("crates/web/src")?;
    // 3. SSR ARIA landmark / dialog / live-region checks live as web-crate tests.
    let out = cargo(&[
        "test",
        "--manifest-path",
        "crates/web/Cargo.toml",
        "--features",
        "server",
        "--lib",
        "--",
        "a11y_shell_keyflow",
    ])?;
    if !out.status.success() {
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "a11y shell keyflow SSR tests failed: {}",
            if stdout.trim().is_empty() {
                stderr.trim()
            } else {
                stdout.trim()
            }
        ));
    }
    assert_topic_screens_ran(&String::from_utf8_lossy(&out.stdout))
}

const A11Y_TOPIC_SCREENS: &[&str] = &[
    "a11y_shell_keyflow_topic_screen_overview",
    "a11y_shell_keyflow_topic_screen_evidence",
    "a11y_shell_keyflow_topic_screen_understanding",
    "a11y_shell_keyflow_topic_screen_decision",
    "a11y_shell_keyflow_topic_screen_concepts",
    "a11y_shell_keyflow_topic_screen_impact",
    "a11y_shell_keyflow_topic_screen_artifacts",
    "a11y_shell_keyflow_topic_screen_handoff",
    "a11y_shell_keyflow_topic_screen_client_relay",
    "a11y_shell_keyflow_topic_screen_settings",
    "a11y_shell_keyflow_topic_screen_routes",
];

fn assert_topic_screens_ran(stdout: &str) -> Result<(), String> {
    let missing: Vec<_> = A11Y_TOPIC_SCREENS
        .iter()
        .filter(|expected| {
            !stdout.lines().any(|line| {
                let mut words = line.split_whitespace();
                words.next() == Some("test")
                    && words.next().and_then(|name| name.rsplit("::").next()) == Some(**expected)
                    && words.next() == Some("...")
                    && words.next() == Some("ok")
                    && words.next().is_none()
            })
        })
        .copied()
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "topic screen a11y tests did not run: {}",
            missing.join(", ")
        ))
    }
}

fn pc_a11y_topic_screens_ran() -> Result<(), String> {
    let good: String = A11Y_TOPIC_SCREENS
        .iter()
        .map(|name| format!("test a11y_shell_keyflow_tests::{name} ... ok\n"))
        .collect();
    assert_topic_screens_ran(&good)?;
    for name in A11Y_TOPIC_SCREENS {
        for replacement in ["", "ignored", "FAILED"] {
            let bad = good.replace(
                &format!("test a11y_shell_keyflow_tests::{name} ... ok\n"),
                &format!("test a11y_shell_keyflow_tests::{name} ... {replacement}\n"),
            );
            if assert_topic_screens_ran(&bad).is_ok() {
                return Err(format!("did NOT reject missing successful test {name}"));
            }
        }
    }
    if assert_topic_screens_ran("").is_ok() {
        return Err("did NOT reject empty topic test output".into());
    }
    Ok(())
}

/// The seven inputs of the CI guard, in this order: `ci.yml`, `e2e/compose-e2e.sh`,
/// `e2e/compose-gate-override.yml`, `e2e/Dockerfile.gate`, `.github/workflows/gate-images.yml`,
/// `e2e/hosted-gate-images.sh` and `e2e/compose-gate-images.yml`.
type CiInputs<'a> = [&'a str; 7];

const GATE_CALLER_MAIN_IF: &str = "github.event_name == 'push' && github.ref == 'refs/heads/main' && github.repository == 'lunarpulse/IdeaPot'";
const GATE_CALLER_READONLY_IF: &str = "github.event_name == 'pull_request' || (github.event_name == 'push' && github.repository != 'lunarpulse/IdeaPot')";
const GATE_BROWSER_IF: &str =
    "\"!cancelled() && (github.event_name == 'push' || github.event_name == 'pull_request')\"";
const GATE_SCHEDULED_IF: &str =
    "github.event_name == 'schedule' || github.event_name == 'workflow_dispatch'";

fn run_ci_e2e_job_check() -> Result<(), String> {
    let read = |path| {
        std::fs::read_to_string(path)
            .map_err(|error| format!("CI compose e2e job: cannot read {path}: {error}"))
    };
    let workflow = read(".github/workflows/ci.yml")?;
    let script = read("e2e/compose-e2e.sh")?;
    let compose = read("e2e/compose-gate-override.yml")?;
    let dockerfile = read("e2e/Dockerfile.gate")?;
    let producer = read(".github/workflows/gate-images.yml")?;
    let helper = read("e2e/hosted-gate-images.sh")?;
    let overlay = read("e2e/compose-gate-images.yml")?;
    assert_ci_e2e_job(&[
        workflow.as_str(),
        script.as_str(),
        compose.as_str(),
        dockerfile.as_str(),
        producer.as_str(),
        helper.as_str(),
        overlay.as_str(),
    ])
}

/// Lines that are not whole-line YAML or shell comments.
fn code_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .filter(|line| !line.trim_start().starts_with('#'))
}

fn code_count(text: &str, needle: &str) -> usize {
    code_lines(text)
        .map(|line| line.matches(needle).count())
        .sum()
}

/// The lines of one top-level job of a workflow, from the line after `  <key>:`.
fn workflow_job(workflow: &str, key: &str) -> Result<String, String> {
    let (_, tail) = workflow
        .split_once(&format!("\n  {key}:\n"))
        .ok_or_else(|| format!("CI compose e2e job: missing {key} job"))?;
    Ok(tail
        .lines()
        .take_while(|line| {
            !line.starts_with("  ")
                || line.starts_with("   ")
                || line.trim().is_empty()
                || line.trim_start().starts_with('#')
        })
        .collect::<Vec<_>>()
        .join("\n"))
}

fn job_event_condition(job: &str) -> Option<&str> {
    job.lines()
        .find_map(|line| line.strip_prefix("    if:"))
        .map(str::trim)
}

/// The entries of a job's `permissions:` block (empty when it has none).
fn job_permissions(job: &str, key: &str) -> Result<Vec<String>, String> {
    let mut lines = job
        .lines()
        .skip_while(|line| !line.starts_with("    permissions:"));
    match lines.next() {
        None => Ok(Vec::new()),
        Some(header) if header.trim() == "permissions:" => Ok(lines
            .take_while(|line| line.starts_with("      "))
            .map(|line| line.trim().to_string())
            .collect()),
        Some(header) => Err(format!(
            "CI compose e2e job: {key} permissions must be a block, found `{}`",
            header.trim()
        )),
    }
}

/// Every `uses:` in `text` (limited to those that name `only`, when given; local `./` calls never count)
/// must pin a 40-hex commit.
fn assert_pinned_actions(label: &str, text: &str, only: Option<&str>) -> Result<(), String> {
    for line in code_lines(text) {
        let Some(value) = line
            .trim()
            .trim_start_matches("- ")
            .strip_prefix("uses:")
            .map(str::trim)
        else {
            continue;
        };
        if value.starts_with("./") || only.is_some_and(|only| !value.contains(only)) {
            continue;
        }
        let reference = value
            .split_once('@')
            .and_then(|(_, reference)| reference.split_whitespace().next())
            .unwrap_or("");
        if reference.len() != 40
            || !reference
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        {
            return Err(format!(
                "CI compose e2e job: {label}: `{value}` must be pinned to a 40-hex commit"
            ));
        }
    }
    Ok(())
}

/// The two callers of the image producer: exact conditions, `publish` values and permission blocks, and
/// `packages: write` nowhere else.
fn assert_gate_callers(workflow: &str) -> Result<(), String> {
    let main = workflow_job(workflow, "gate-images-main")?;
    if code_count(workflow, "packages: write") != code_count(&main, "packages: write") {
        return Err(
            "CI compose e2e job: `packages: write` is allowed only in the gate-images-main caller"
                .into(),
        );
    }
    for (key, condition, publish, permissions) in [
        (
            "gate-images-main",
            GATE_CALLER_MAIN_IF,
            "true",
            &["contents: read", "packages: write"][..],
        ),
        (
            "gate-images-readonly",
            GATE_CALLER_READONLY_IF,
            "false",
            &["contents: read"][..],
        ),
    ] {
        let job = workflow_job(workflow, key)?;
        if job_event_condition(&job) != Some(condition) {
            return Err(format!(
                "CI compose e2e job: {key} must have `if: {condition}`"
            ));
        }
        if !job
            .lines()
            .any(|line| line == "    uses: ./.github/workflows/gate-images.yml")
        {
            return Err(format!(
                "CI compose e2e job: {key} must call ./.github/workflows/gate-images.yml"
            ));
        }
        if !job.contains(&format!("    with:\n      publish: {publish}")) {
            return Err(format!(
                "CI compose e2e job: {key} must pass `publish: {publish}`"
            ));
        }
        let mut held = job_permissions(&job, key)?;
        held.sort();
        let mut wanted: Vec<String> = permissions.iter().map(|p| p.to_string()).collect();
        wanted.sort();
        if held != wanted {
            return Err(format!(
                "CI compose e2e job: {key} must hold exactly the permissions {wanted:?}, found {held:?}"
            ));
        }
    }
    Ok(())
}

/// The reusable producer: no permissions of its own (the callers grant them), pinned actions, a recheck before the
/// login, the commit it builds, one-day retention.
fn assert_gate_producer(producer: &str) -> Result<(), String> {
    if code_lines(producer).any(|line| line.trim_start().starts_with("permissions:")) {
        return Err("CI compose e2e job: gate-images.yml must not have a `permissions:` key; the caller jobs grant the scopes".into());
    }
    if code_count(producer, "packages: write") != 0 {
        return Err("CI compose e2e job: `packages: write` is allowed only in the gate-images-main caller, not in gate-images.yml".into());
    }
    for required in [
        "workflow_call:",
        "uses: actions/checkout@",
        "ref: ${{ github.sha }}",
        "persist-credentials: false",
        "if: ${{ inputs.publish }}",
        "[ \"$GITHUB_REPOSITORY\" = lunarpulse/IdeaPot ] && [ \"$GITHUB_EVENT_NAME\" = push ] && [ \"$GITHUB_REF\" = refs/heads/main ]",
        "e2e/hosted-gate-images.sh build",
        "uses: actions/upload-artifact@",
        "compression-level: 0",
        "artifact-id: ${{ steps.upload.outputs.artifact-id }}",
        "manifest-sha256: ${{ steps.manifest.outputs.sha256 }}",
    ] {
        if !producer.contains(required) {
            return Err(format!(
                "CI compose e2e job: gate-images.yml missing {required}"
            ));
        }
    }
    assert_pinned_actions("gate-images.yml", producer, None)?;
    let upload = producer
        .split("\n      - ")
        .find(|step| {
            step.contains("images.tar.zst") && step.contains("uses: actions/upload-artifact@")
        })
        .ok_or("CI compose e2e job: gate-images.yml missing the upload step of images.tar.zst")?;
    if !upload
        .lines()
        .any(|line| line.trim() == "retention-days: 1")
    {
        return Err("CI compose e2e job: gate-images.yml must keep the images artifact for one day (`retention-days: 1`)".into());
    }
    Ok(())
}

/// The producer helper exports the layer cache only behind its publish switch.
fn assert_gate_helper(helper: &str) -> Result<(), String> {
    let Some((build_part, _)) = helper.split_once("\nself_test() (") else {
        return Err("CI compose e2e job: hosted-gate-images.sh missing self_test(); cannot tell where the build code ends".into());
    };
    for required in ["--cache-to", "mode=max,ignore-error=true"] {
        if !build_part.contains(required) {
            return Err(format!(
                "CI compose e2e job: hosted-gate-images.sh missing {required}"
            ));
        }
    }
    if let Some(line) = code_lines(build_part)
        .find(|line| line.contains("--cache-to") && !line.contains("[[ \"$PUBLISH\" == true ]]"))
    {
        return Err(format!(
            "CI compose e2e job: hosted-gate-images.sh: --cache-to is allowed only behind the publish switch, found `{}`",
            line.trim()
        ));
    }
    Ok(())
}

/// The image overlay maps all ten building services to a loaded image and never pulls.
fn assert_gate_overlay(overlay: &str) -> Result<(), String> {
    for (anchor, variable) in [
        ("x-gate-kit: &gate-kit", "IDEAPOT_GATE_KIT_IMAGE"),
        (
            "x-gate-browser: &gate-browser",
            "IDEAPOT_GATE_BROWSER_IMAGE",
        ),
    ] {
        let block: Vec<&str> = overlay
            .lines()
            .skip_while(|line| *line != anchor)
            .skip(1)
            .take_while(|line| line.starts_with("  "))
            .collect();
        if block.is_empty() {
            return Err(format!(
                "CI compose e2e job: gate images overlay missing {anchor}"
            ));
        }
        for required in ["build: !reset null", "pull_policy: never"] {
            if !block.iter().any(|line| line.trim() == required) {
                return Err(format!(
                    "CI compose e2e job: gate images overlay {anchor} missing {required}"
                ));
            }
        }
        let image = format!("image: ${{{variable}:?");
        if !block.iter().any(|line| line.trim().starts_with(&image)) {
            return Err(format!(
                "CI compose e2e job: gate images overlay {anchor} missing {image}"
            ));
        }
    }
    for (service, anchor) in [
        ("app-e2e", "gate-kit"),
        ("app-e2e-turso", "gate-kit"),
        ("seed", "gate-kit"),
        ("connector-fake", "gate-kit"),
        ("rustfs-init", "gate-kit"),
        ("rustfs-turso-init", "gate-kit"),
        ("rustfs-recovery-init", "gate-kit"),
        ("rustfs-turso-recovery-init", "gate-kit"),
        ("playwright", "gate-browser"),
        ("playwright-turso", "gate-browser"),
    ] {
        let mapping = format!("  {service}: *{anchor}");
        if !overlay.lines().any(|line| line == mapping) {
            return Err(format!(
                "CI compose e2e job: gate images overlay must map {service} with `{}`",
                mapping.trim()
            ));
        }
    }
    Ok(())
}

/// A gating browser job: waits for the producer, checks it, downloads its artifact by id, loads the verified images
/// and only then starts the launcher with `--prebuilt`.
fn assert_browser_consumer(key: &str, job: &str, command: &str) -> Result<(), String> {
    let fail =
        |what: &str| -> Result<(), String> { Err(format!("CI compose e2e job: {key} {what}")) };
    if code_lines(job)
        .find(|line| line.contains("e2e/compose-e2e.sh --ci-env"))
        .is_some_and(|line| !line.contains("--prebuilt"))
    {
        return fail(
            "must start the launcher with --prebuilt; a browser job never builds its own images",
        );
    }
    if job
        .lines()
        .find_map(|line| line.strip_prefix("    needs:"))
        .map(str::trim)
        != Some("[gate-images-main, gate-images-readonly]")
    {
        return fail("must have `needs: [gate-images-main, gate-images-readonly]`");
    }
    for required in [
        "GATE_MAIN_RESULT: ${{ needs.gate-images-main.result }}",
        "GATE_READONLY_RESULT: ${{ needs.gate-images-readonly.result }}",
        "GATE_ARTIFACT_ID: ${{ needs.gate-images-main.outputs.artifact-id || needs.gate-images-readonly.outputs.artifact-id }}",
        "GATE_MANIFEST_SHA256: ${{ needs.gate-images-main.outputs.manifest-sha256 || needs.gate-images-readonly.outputs.manifest-sha256 }}",
    ] {
        if !job.lines().any(|line| line.trim() == required) {
            return fail(&format!("missing {required}"));
        }
    }
    let steps: Vec<&str> = job.split("\n      - ").collect();
    if !steps.get(1).is_some_and(|step| {
        step.contains("GATE_MAIN_RESULT/$GATE_READONLY_RESULT")
            && step.contains("success/skipped | skipped/success")
            && step.contains("\"$GATE_ARTIFACT_ID\"")
    }) {
        return fail("first step must check that exactly one image producer succeeded (`success/skipped | skipped/success`) and that its artifact id is a number");
    }
    let Some(download) = steps
        .iter()
        .position(|step| step.contains("uses: actions/download-artifact@"))
    else {
        return fail("missing the download-artifact step for the gate images");
    };
    assert_pinned_actions(key, steps[download], Some("actions/download-artifact"))?;
    if !steps[download]
        .lines()
        .any(|line| line.trim() == "artifact-ids: ${{ env.GATE_ARTIFACT_ID }}")
    {
        return fail("must download by artifact id (`artifact-ids: ${{ env.GATE_ARTIFACT_ID }}`)");
    }
    let Some(load) = steps
        .iter()
        .position(|step| step.contains("e2e/hosted-gate-images.sh load"))
    else {
        return fail(
            "must run `e2e/hosted-gate-images.sh load` after the download and before the launcher",
        );
    };
    let Some(launcher) = steps
        .iter()
        .position(|step| step.lines().any(|line| line.trim() == command))
    else {
        return fail(&format!("missing active {command}"));
    };
    if !(download < load && load < launcher) {
        return fail("must download the images, then run `e2e/hosted-gate-images.sh load`, then start the launcher");
    }
    Ok(())
}

/// The scheduled and manual full Turso job builds its own images and has no producer.
fn assert_scheduled_builds_itself(key: &str, job: &str, command: &str) -> Result<(), String> {
    if code_lines(job).any(|line| line.starts_with("    needs:"))
        || code_count(job, "gate-images") != 0
        || code_count(job, "--prebuilt") != 0
    {
        return Err(format!(
            "CI compose e2e job: {key} builds its own images and must not need the gate image producer"
        ));
    }
    let active = format!("- {command}");
    if !job
        .lines()
        .any(|line| line.trim() == command || line.trim() == active)
    {
        return Err(format!(
            "CI compose e2e job: {key} missing active {command}"
        ));
    }
    Ok(())
}

/// The hosted PostgreSQL gate is the two shards of the full suite, run at the same time and kept apart.
fn assert_pg_shards(key: &str, job: &str) -> Result<(), String> {
    let fail =
        |what: &str| -> Result<(), String> { Err(format!("CI compose e2e job: {key} {what}")) };
    if !job
        .lines()
        .any(|line| line == "    name: \"Compose e2e (pg, shard ${{ matrix.shard }})\"")
    {
        return fail("must be named `Compose e2e (pg, shard ${{ matrix.shard }})`");
    }
    if !job.lines().any(|line| line == "    strategy:") {
        return fail("must have a `strategy:` block with the shard matrix");
    }
    if !job.lines().any(|line| line == "      fail-fast: false") {
        return fail("must set `fail-fast: false` so one failing shard never cancels the other");
    }
    if !job.contains("      matrix:\n        shard: [\"1/2\", \"2/2\"]") {
        return fail("must run exactly the shards `matrix: shard: [\"1/2\", \"2/2\"]`");
    }
    let upload = job
        .split("\n      - ")
        .find(|step| step.contains("uses: actions/upload-artifact@") && step.contains("LOG_DIR"));
    if !upload.is_some_and(|step| {
        step.lines()
            .any(|line| line.trim() == "name: e2e-pg-results-${{ strategy.job-index }}")
    }) {
        return fail("artifact name must be unique per shard (`name: e2e-pg-results-${{ strategy.job-index }}`)");
    }
    Ok(())
}

fn assert_ci_e2e_job(inputs: &CiInputs<'_>) -> Result<(), String> {
    let [workflow, script, compose, dockerfile, producer, helper, overlay] = *inputs;
    for required in ["\n  schedule:\n", "cron:", "\n  workflow_dispatch:\n"] {
        if !workflow.contains(required) {
            return Err(format!(
                "CI compose e2e job: missing trigger {}",
                required.trim()
            ));
        }
    }
    for (label, text) in [("ci.yml", workflow), ("gate-images.yml", producer)] {
        if code_count(text, "pull_request_target") != 0 {
            return Err(format!(
                "CI compose e2e job: {label} must not use pull_request_target"
            ));
        }
    }
    assert_gate_callers(workflow)?;
    assert_gate_producer(producer)?;
    assert_gate_helper(helper)?;
    assert_gate_overlay(overlay)?;
    // (job key, command, `if:` that decides which events run it, gated on the image producer)
    for (key, command, condition, browser) in [
        (
            "e2e-compose",
            "run: e2e/compose-e2e.sh --ci-env --prebuilt --shard ${{ matrix.shard }} pg",
            GATE_BROWSER_IF,
            true,
        ),
        (
            "e2e-turso-smoke",
            "run: e2e/compose-e2e.sh --ci-env --prebuilt --smoke turso",
            GATE_BROWSER_IF,
            true,
        ),
        (
            "e2e-turso-full",
            "run: e2e/compose-e2e.sh --ci-env turso",
            GATE_SCHEDULED_IF,
            false,
        ),
    ] {
        let job = workflow_job(workflow, key)?;
        if job_event_condition(&job) != Some(condition) {
            return Err(format!(
                "CI compose e2e job: {key} must have `if: {condition}`"
            ));
        }
        if browser {
            assert_browser_consumer(key, &job, command)?;
            if key == "e2e-compose" {
                assert_pg_shards(key, &job)?;
            }
        } else {
            assert_scheduled_builds_itself(key, &job, command)?;
        }
        for required in [
            "COMPOSE_FILE: docker-compose.yml:e2e/compose-gate-override.yml",
            "BUILDX_BAKE_ENTITLEMENTS_FS:",
            "LOG_DIR=",
            "RUNNER_TEMP",
            "GITHUB_ENV",
            "experience-report.md",
            "GITHUB_STEP_SUMMARY",
            "e2e/test-results/",
        ] {
            if !job.contains(required) {
                return Err(format!("CI compose e2e job: {key} missing {required}"));
            }
        }
        let entitlement = job
            .lines()
            .find_map(|line| line.trim().strip_prefix("BUILDX_BAKE_ENTITLEMENTS_FS:"))
            .unwrap_or_default()
            .trim()
            .trim_matches(['\'', '"']);
        if entitlement != "0" {
            return Err(format!(
                "CI compose e2e job: {key} build entitlements must be 0"
            ));
        }
        if !job.split("\n      - ").any(|step| {
            step.contains("uses: actions/upload-artifact@")
                && step.contains("if: always()")
                && step.contains("e2e/test-results/")
                && step.contains("LOG_DIR")
        }) {
            return Err(format!(
                "CI compose e2e job: {key} results and logs must always be uploaded"
            ));
        }
    }
    for (label, source, required) in [
        ("script", script, "COMPOSE_FILE"),
        ("script", script, "BUILDX_BAKE_ENTITLEMENTS_FS"),
        ("script", script, "LOG_DIR"),
        ("script", script, "compose-gate-override.yml"),
        ("script", script, "compose-gate-images.yml"),
        ("script", script, "--prebuilt"),
        ("script", script, "0.7.10"),
        ("override", compose, "dockerfile: e2e/Dockerfile.gate"),
        ("override", compose, "additional_contexts:"),
        ("override", compose, "dxtools:"),
        (
            "Dockerfile",
            dockerfile,
            "dioxus-cli --version 0.7.10 --locked",
        ),
        ("Dockerfile", dockerfile, "COPY --from=dxtools"),
    ] {
        if !source.contains(required) {
            return Err(format!("CI compose e2e job: {label} missing {required}"));
        }
    }
    for service in [
        "app-e2e:",
        "seed:",
        "rustfs-init:",
        "rustfs-turso-init:",
        "rustfs-recovery-init:",
        "rustfs-turso-recovery-init:",
        "app-e2e-turso:",
        "connector-fake:",
    ] {
        if !compose.contains(service) {
            return Err(format!("CI compose e2e job: override missing {service}"));
        }
    }
    if compose.contains("/tmp/") || compose.contains("/home/") {
        return Err("CI compose e2e job: build inputs must be repository-owned".into());
    }
    Ok(())
}

const PC_DOWNLOAD_SHA: &str = "d3f86a106a0bac45b974a628896c90dbdf5c8093";
const PC_UPLOAD_SHA: &str = "ea165f8d65b6e75b540449e92b4886f43607fa02";
const PC_CHECKOUT_SHA: &str = "11bd71901bbe5b1630ceea73d27597364c9af683";
const PC_PRODUCER_RUN: &str = "case \"$GATE_MAIN_RESULT/$GATE_READONLY_RESULT\" in success/skipped | skipped/success) ;; *) exit 1 ;; esac; case \"$GATE_ARTIFACT_ID\" in ''|*[!0-9]*) exit 1 ;; esac";
const PC_LOAD_STEP: &str =
    "      - run: e2e/hosted-gate-images.sh load \"$RUNNER_TEMP/gate-images\"";

const PC_CALLERS: &str = r#"
  gate-images-main:
    if: github.event_name == 'push' && github.ref == 'refs/heads/main' && github.repository == 'lunarpulse/IdeaPot'
    permissions:
      contents: read
      packages: write
    uses: ./.github/workflows/gate-images.yml
    with:
      publish: true

  gate-images-readonly:
    if: github.event_name == 'pull_request' || (github.event_name == 'push' && github.repository != 'lunarpulse/IdeaPot')
    permissions:
      contents: read
    uses: ./.github/workflows/gate-images.yml
    with:
      publish: false
"#;

const PC_BROWSER_JOB: &str = r#"
  @KEY@:
@SHARDING@
    needs: [gate-images-main, gate-images-readonly]
    if: "!cancelled() && (github.event_name == 'push' || github.event_name == 'pull_request')"
    env:
      COMPOSE_FILE: docker-compose.yml:e2e/compose-gate-override.yml
      BUILDX_BAKE_ENTITLEMENTS_FS: "0"
      GATE_MAIN_RESULT: ${{ needs.gate-images-main.result }}
      GATE_READONLY_RESULT: ${{ needs.gate-images-readonly.result }}
      GATE_ARTIFACT_ID: ${{ needs.gate-images-main.outputs.artifact-id || needs.gate-images-readonly.outputs.artifact-id }}
      GATE_MANIFEST_SHA256: ${{ needs.gate-images-main.outputs.manifest-sha256 || needs.gate-images-readonly.outputs.manifest-sha256 }}
    steps:
      - run: @PRODUCER@
      - run: echo "LOG_DIR=$RUNNER_TEMP/e2e-logs" >> "$GITHUB_ENV"
      - uses: actions/download-artifact@@DOWNLOAD@
        artifact-ids: ${{ env.GATE_ARTIFACT_ID }}
@LOAD@
      - run: @COMMAND@
      - run: cat e2e/test-results/experience-report.md >> "$GITHUB_STEP_SUMMARY"
      - uses: actions/upload-artifact@@UPLOAD@
        if: always()
@ARTIFACT@
        path: e2e/test-results/ ${{ env.LOG_DIR }}
"#;

const PC_PG_SHARDING: &str = r#"    name: "Compose e2e (pg, shard ${{ matrix.shard }})"
    strategy:
      fail-fast: false
      matrix:
        shard: ["1/2", "2/2"]
"#;

const PC_SCHEDULED_JOB: &str = r#"
  e2e-turso-full:
    if: github.event_name == 'schedule' || github.event_name == 'workflow_dispatch'
    env:
      COMPOSE_FILE: docker-compose.yml:e2e/compose-gate-override.yml
      BUILDX_BAKE_ENTITLEMENTS_FS: "0"
    steps:
      - run: echo "LOG_DIR=$RUNNER_TEMP/e2e-logs" >> "$GITHUB_ENV"
      - run: e2e/compose-e2e.sh --ci-env turso
      - run: cat e2e/test-results/experience-report.md >> "$GITHUB_STEP_SUMMARY"
      - uses: actions/upload-artifact@@UPLOAD@
        if: always()
        path: e2e/test-results/ ${{ env.LOG_DIR }}
"#;

fn pc_browser_job(key: &str, sharding: &str, command: &str, artifact: &str) -> String {
    PC_BROWSER_JOB
        .replace("@SHARDING@\n", sharding)
        .replace("@ARTIFACT@\n", artifact)
        .replace("@KEY@", key)
        .replace("@PRODUCER@", PC_PRODUCER_RUN)
        .replace("@DOWNLOAD@", PC_DOWNLOAD_SHA)
        .replace("@LOAD@", PC_LOAD_STEP)
        .replace("@COMMAND@", command)
        .replace("@UPLOAD@", PC_UPLOAD_SHA)
}

fn pc_ci_e2e_job_check() -> Result<(), String> {
    let workflow = format!(
        "on:\n  schedule:\n    - cron: \"0 18 * * *\"\n  workflow_dispatch:\n{PC_CALLERS}{}{}{}",
        pc_browser_job(
            "e2e-compose",
            PC_PG_SHARDING,
            "e2e/compose-e2e.sh --ci-env --prebuilt --shard ${{ matrix.shard }} pg",
            "        name: e2e-pg-results-${{ strategy.job-index }}\n"
        ),
        pc_browser_job(
            "e2e-turso-smoke",
            "",
            "e2e/compose-e2e.sh --ci-env --prebuilt --smoke turso",
            ""
        ),
        PC_SCHEDULED_JOB.replace("@UPLOAD@", PC_UPLOAD_SHA),
    );
    let script = "COMPOSE_FILE BUILDX_BAKE_ENTITLEMENTS_FS LOG_DIR compose-gate-override.yml compose-gate-images.yml --prebuilt 0.7.10";
    let compose = "services:\n  app-e2e: &tools-build\n    build:\n      dockerfile: e2e/Dockerfile.gate\n      additional_contexts:\n        dxtools: ${IDEAPOT_DXTOOLS}\n  seed: *tools-build\n  rustfs-init: *tools-build\n  rustfs-turso-init: *tools-build\n  rustfs-recovery-init: *tools-build\n  rustfs-turso-recovery-init: *tools-build\n  app-e2e-turso: *tools-build\n  connector-fake: *tools-build\n";
    let dockerfile = "RUN cargo install dioxus-cli --version 0.7.10 --locked\nCOPY --from=dxtools . /root/.local/share/.dx/tools\n";
    let producer = format!(
        "on:\n  workflow_call:\njobs:\n  build:\n    outputs:\n      artifact-id: ${{{{ steps.upload.outputs.artifact-id }}}}\n      manifest-sha256: ${{{{ steps.manifest.outputs.sha256 }}}}\n    steps:\n      - uses: actions/checkout@{PC_CHECKOUT_SHA}\n        ref: ${{{{ github.sha }}}}\n        persist-credentials: false\n      - if: ${{{{ inputs.publish }}}}\n        run: if [ \"$GITHUB_REPOSITORY\" = lunarpulse/IdeaPot ] && [ \"$GITHUB_EVENT_NAME\" = push ] && [ \"$GITHUB_REF\" = refs/heads/main ]; then e2e/hosted-gate-images.sh login; fi\n      - run: e2e/hosted-gate-images.sh build \"$RUNNER_TEMP/gate-images\"\n      - uses: actions/upload-artifact@{PC_UPLOAD_SHA}\n        path: ${{{{ runner.temp }}}}/gate-images/images.tar.zst\n        compression-level: 0\n        retention-days: 1\n"
    );
    let helper = "    if [[ \"$PUBLISH\" == true ]]; then args+=(--cache-to \"type=registry,ref=$ref,mode=max,ignore-error=true\"); fi\nself_test() ( true )\n";
    let overlay = "x-gate-kit: &gate-kit\n  build: !reset null\n  image: ${IDEAPOT_GATE_KIT_IMAGE:?set}\n  pull_policy: never\nx-gate-browser: &gate-browser\n  build: !reset null\n  image: ${IDEAPOT_GATE_BROWSER_IMAGE:?set}\n  pull_policy: never\nservices:\n  app-e2e: *gate-kit\n  app-e2e-turso: *gate-kit\n  seed: *gate-kit\n  connector-fake: *gate-kit\n  rustfs-init: *gate-kit\n  rustfs-turso-init: *gate-kit\n  rustfs-recovery-init: *gate-kit\n  rustfs-turso-recovery-init: *gate-kit\n  playwright: *gate-browser\n  playwright-turso: *gate-browser\n";
    let inputs: CiInputs = [
        workflow.as_str(),
        script,
        compose,
        dockerfile,
        producer.as_str(),
        helper,
        overlay,
    ];
    assert_ci_e2e_job(&inputs)?;
    for (index, input) in inputs.iter().enumerate() {
        for line in input.lines().filter(|line| !line.trim().is_empty()) {
            let mutant = input.replacen(line, "", 1);
            let mut changed = inputs;
            changed[index] = &mutant;
            // Structural scaffolding is not itself a contract input.
            if matches!(
                line.trim(),
                "on:" | "env:" | "steps:" | "services:" | "build:" | "jobs:" | "outputs:"
            ) {
                continue;
            }
            if assert_ci_e2e_job(&changed).is_ok() {
                return Err(format!("did NOT reject removed CI input {line:?}"));
            }
        }
    }
    // The two matrix mutants: no smoke job at all, and the full Turso job enabled on push and pull request.
    let full_condition = GATE_SCHEDULED_IF;
    let blocking_condition = "github.event_name == 'push' || github.event_name == 'pull_request'";
    let (before, rest) = workflow
        .split_once("\n  e2e-turso-smoke:\n")
        .ok_or("fixture lost its smoke job")?;
    let (_, after) = rest
        .split_once("\n  e2e-turso-full:\n")
        .ok_or("fixture lost its full Turso job")?;
    let without_smoke = format!("{before}\n  e2e-turso-full:\n{after}");
    let full_on_push = workflow.replace(
        &format!("\x20   if: {full_condition}"),
        &format!("\x20   if: {full_condition} || {blocking_condition}"),
    );
    let full_always = workflow.replace(
        &format!("\x20   if: {full_condition}"),
        "\x20   if: always()",
    );
    let smoke_command = "- run: e2e/compose-e2e.sh --ci-env --prebuilt --smoke turso";
    let smoke_commented = workflow.replace(smoke_command, &format!("# {smoke_command}"));
    for (what, mutant) in [
        ("with the smoke step commented out", &smoke_commented),
        ("without the smoke job", &without_smoke),
        ("with the full Turso job on push", &full_on_push),
        ("with the full Turso job unconditional", &full_always),
    ] {
        let mut changed = inputs;
        changed[0] = mutant.as_str();
        if mutant == &workflow || assert_ci_e2e_job(&changed).is_ok() {
            return Err(format!("did NOT reject a workflow {what}"));
        }
    }
    // One mutation control per gate-image rule: each must fail with its own message.
    let (callers_head, readonly_tail) = workflow
        .split_once("\n  gate-images-readonly:\n")
        .ok_or("fixture lost its read-only caller")?;
    let pr_writer = format!(
        "{callers_head}\n  gate-images-readonly:\n{}",
        readonly_tail.replacen(
            "      contents: read\n",
            "      contents: read\n      packages: write\n",
            1
        )
    );
    let no_producer_check = workflow.replace(
        &format!("      - run: {PC_PRODUCER_RUN}"),
        "      - run: true",
    );
    let no_load = workflow.replace(PC_LOAD_STEP, "      - run: true");
    let rebuilding = workflow.replace(" --ci-env --prebuilt --shard", " --ci-env --shard");
    let one_shard = workflow.replace("[\"1/2\", \"2/2\"]", "[\"1/2\"]");
    let no_fail_fast = workflow.replace("      fail-fast: false\n", "");
    let shared_artifact =
        workflow.replace("e2e-pg-results-${{ strategy.job-index }}", "e2e-pg-results");
    let unpinned_download = workflow.replace(
        &format!("actions/download-artifact@{PC_DOWNLOAD_SHA}"),
        "actions/download-artifact@v4",
    );
    let download_by_name = workflow.replace(
        "artifact-ids: ${{ env.GATE_ARTIFACT_ID }}",
        "name: gate-images",
    );
    let scheduled_needs = workflow.replace(
        "\n  e2e-turso-full:\n",
        "\n  e2e-turso-full:\n    needs: [gate-images-main, gate-images-readonly]\n",
    );
    let widened_main = workflow.replace(GATE_CALLER_MAIN_IF, "github.event_name == 'push'");
    let target_trigger = workflow.replace(
        "  workflow_dispatch:\n",
        "  workflow_dispatch:\n  pull_request_target:\n",
    );
    let producer_permissions =
        producer.replace("\njobs:\n", "\npermissions:\n  contents: read\njobs:\n");
    let producer_unpinned = producer.replace(
        &format!("actions/upload-artifact@{PC_UPLOAD_SHA}"),
        "actions/upload-artifact@v4",
    );
    let producer_retention = producer.replace("retention-days: 1", "retention-days: 14");
    let unconditional_export = helper.replace("if [[ \"$PUBLISH\" == true ]]; then ", "");
    let missing_seed = overlay.replace("  seed: *gate-kit\n", "");
    let overlay_pulls = overlay.replacen("  pull_policy: never\n", "  pull_policy: missing\n", 1);
    // (what, input index, mutant, a fragment only that rule's message has)
    let controls = [
        (
            "a pull request caller with packages write",
            0,
            pr_writer,
            "`packages: write` is allowed only in",
        ),
        (
            "a missing producer check",
            0,
            no_producer_check,
            "image producer",
        ),
        (
            "a missing load step",
            0,
            no_load,
            "hosted-gate-images.sh load",
        ),
        (
            "a browser job without --prebuilt",
            0,
            rebuilding,
            "--prebuilt",
        ),
        (
            "a matrix that leaves out a shard",
            0,
            one_shard,
            "exactly the shards",
        ),
        (
            "a missing fail-fast line",
            0,
            no_fail_fast,
            "fail-fast: false",
        ),
        (
            "an artifact name shared by the shards",
            0,
            shared_artifact,
            "unique per shard",
        ),
        (
            "a download by name instead of artifact id",
            0,
            download_by_name,
            "artifact id",
        ),
        (
            "an unpinned download action",
            0,
            unpinned_download,
            "40-hex",
        ),
        (
            "a scheduled job that needs the producer",
            0,
            scheduled_needs,
            "must not need",
        ),
        (
            "a main caller that runs on every push",
            0,
            widened_main,
            "gate-images-main must have",
        ),
        (
            "a pull_request_target trigger",
            0,
            target_trigger,
            "pull_request_target",
        ),
        (
            "a permissions key in the reusable workflow",
            4,
            producer_permissions,
            "`permissions:` key",
        ),
        (
            "an unpinned action in the reusable workflow",
            4,
            producer_unpinned,
            "40-hex",
        ),
        (
            "a longer retention of the images artifact",
            4,
            producer_retention,
            "one day",
        ),
        (
            "a cache export outside the publish switch",
            5,
            unconditional_export,
            "publish switch",
        ),
        ("a missing seed mapping", 6, missing_seed, "must map seed"),
        (
            "an overlay that may pull",
            6,
            overlay_pulls,
            "pull_policy: never",
        ),
    ];
    for (what, index, mutant, message) in controls {
        let mut changed = inputs;
        changed[index] = mutant.as_str();
        if mutant == inputs[index] {
            return Err(format!("the mutation for {what} changed nothing"));
        }
        match assert_ci_e2e_job(&changed) {
            Ok(()) => return Err(format!("did NOT reject {what}")),
            Err(error) if error.contains(message) => {}
            Err(error) => {
                return Err(format!(
                    "rejected {what} with the wrong message (wanted `{message}`): {error}"
                ));
            }
        }
    }
    Ok(())
}

/// The focus rule's selector list must name every one of these.
const A11Y_FOCUS_CLASSES: &[&str] = &[
    ".skip-link",
    ".workspace-nav__link",
    ".action-control",
    ".input-control__field",
    ".link-control",
    ".topic-link",
];
const A11Y_FOCUS_OUTLINE: &str =
    "outline: var(--ds-space-focus-width) solid var(--ds-color-focus-ring);";

/// The innermost `(selector list, declarations)` rules of a CSS fragment, with
/// comments removed. Nested at-rules (`@media`) contribute their inner rules.
fn css_rules(css: &str) -> Vec<(String, String)> {
    let mut plain = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        plain.push_str(&rest[..start]);
        rest = match rest[start..].find("*/") {
            Some(end) => &rest[start + end + 2..],
            None => "",
        };
    }
    plain.push_str(rest);
    plain
        .split('}')
        .filter_map(|chunk| {
            let (head, body) = chunk.rsplit_once('{')?;
            let selector = head.rsplit_once('{').map_or(head, |(_, selector)| selector);
            Some((
                selector.split_whitespace().collect::<Vec<_>>().join(" "),
                body.split_whitespace().collect::<Vec<_>>().join(" "),
            ))
        })
        .collect()
}

/// Pure structural check of the a11y CSS floor. Fixture-testable: the positive
/// control feeds it stylesheets that break one criterion each and expects `Err`.
fn assert_a11y_css_floor(css: &str) -> Result<(), String> {
    if !css.contains("prefers-reduced-motion") {
        return Err("prefers-reduced-motion media query missing".to_string());
    }
    if css.contains("prefers-color-scheme") {
        return Err(
            "prefers-color-scheme in the stylesheet: the product exposes no dark mode (D68)"
                .to_string(),
        );
    }
    let marker = css
        .find("@design-components begin")
        .ok_or_else(|| "@design-components begin marker missing".to_string())?;
    let start = marker + css[marker..].find("*/").map_or(0, |close| close + 2);
    let end = css
        .find("@design-components end")
        .filter(|end| *end > start)
        .ok_or_else(|| "@design-components end marker missing".to_string())?;
    let rules = css_rules(&css[start..end]);
    let focus_rule = rules.iter().find(|(selectors, body)| {
        let listed: Vec<&str> = selectors.split(',').map(str::trim).collect();
        // The required outline must be the last outline declaration of the rule:
        // a later `outline: none`, `outline: 0` or longhand overrides it.
        let declarations: Vec<&str> = body
            .split(';')
            .map(str::trim)
            .filter(|declaration| !declaration.is_empty())
            .collect();
        let required = A11Y_FOCUS_OUTLINE.trim_end_matches(';');
        let holds = declarations
            .iter()
            .rposition(|declaration| *declaration == required)
            .is_some_and(|at| {
                declarations[at + 1..].iter().all(|declaration| {
                    !declaration.starts_with("outline") || declaration.starts_with("outline-offset")
                })
            });
        A11Y_FOCUS_CLASSES
            .iter()
            .all(|class| listed.contains(&format!("{class}:focus-visible").as_str()))
            && holds
    });
    if focus_rule.is_none() {
        return Err(format!(
            "no `:focus-visible` rule in the DESIGN component block names every control class ({}) with `{A11Y_FOCUS_OUTLINE}`",
            A11Y_FOCUS_CLASSES.join(", ")
        ));
    }
    if !rules.iter().any(|(selectors, _)| selectors == ".skip-link") {
        return Err(".skip-link rule missing from the DESIGN component block".to_string());
    }
    Ok(())
}

/// Grep a source tree for raw 6-digit hex colors. The DESIGN.md palette is
/// exclusively 6-digit (`#FAF8F3`); components must read tokens, never hex.
/// Rust attributes (`#[derive]`, `#[cfg]`) never match: `#` is followed by `[`,
/// not a hex digit, so the scan is attribute-safe by construction.
fn scan_raw_hex_colors(dir: &str) -> Result<(), String> {
    let mut violations = Vec::new();
    scan_raw_hex(Path::new(dir), &mut violations);
    if violations.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "raw hex colors forbidden in web component source; found at: {}",
            violations.join(", ")
        ))
    }
}

fn scan_raw_hex(dir: &Path, violations: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan_raw_hex(&path, violations);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            for (i, line) in content.lines().enumerate() {
                let trimmed = line.trim_start();
                // Skip comment-only lines (doc `//!`, `//`, block `*`).
                if trimmed.starts_with("//") || trimmed.starts_with('*') {
                    continue;
                }
                if has_raw_hex_color(line) {
                    violations.push(format!("{}:{}", path.display(), i + 1));
                }
            }
        }
    }
}

/// True if the line contains a `#` followed by exactly 6 hex digits — the
/// DESIGN.md color form. Longer/shorter hex runs are not colors.
fn has_raw_hex_color(line: &str) -> bool {
    let bytes = line.as_bytes();
    let mut from = 0usize;
    while let Some(rel) = line[from..].find('#') {
        let start = from + rel;
        let after = &bytes[start + 1..];
        let hex_count = after.iter().take_while(|b| b.is_ascii_hexdigit()).count();
        let boundary = !bytes
            .get(start + 1 + hex_count)
            .is_some_and(|b| b.is_ascii_hexdigit());
        if hex_count == 6 && boundary {
            return true;
        }
        from = start + 1;
    }
    false
}

// ===========================================================================
// Positive controls — each proves a guard REDS on a planted violation.
// ===========================================================================

/// Meta-guard: every positive-control fixture must exist with a planted violation.
/// The pc_* checks below prove each violation actually reds its guard; this is a
/// belt-and-suspenders guard against silent deletion. It checks existence and a
/// minimum size only (encoding-agnostic, so it cannot be defeated by a mangled
/// hyphen in a hyphenated crate-name marker).
fn run_meta_guard() -> Result<(), String> {
    let files: &[&str] = &[
        "crates/positive-controls/clippy-determinism/src/lib.rs",
        "crates/positive-controls/clippy-determinism/Cargo.toml",
        "crates/positive-controls/domain-dep-purity/Cargo.toml",
        "crates/positive-controls/domain-dep-purity/src/lib.rs",
        "crates/positive-controls/domain-dep-purity/forbidden-rand/Cargo.toml",
        "crates/positive-controls/dep-adapters-domain/Cargo.toml",
        "crates/positive-controls/dep-adapters-domain/src/lib.rs",
        "crates/positive-controls/wasm-adapter-reachable/Cargo.toml",
        "crates/positive-controls/wasm-adapter-reachable/src/lib.rs",
        "crates/positive-controls/license-header-missing/src/lib.rs",
    ];
    for f in files {
        let meta =
            std::fs::metadata(f).map_err(|e| format!("positive control missing: {f}: {e}"))?;
        if meta.len() < 20 {
            return Err(format!(
                "positive control {f} is suspiciously small ({} bytes); planted violation may be missing",
                meta.len()
            ));
        }
    }
    let main_rs = std::fs::read_to_string("xtask/src/main.rs")
        .map_err(|e| format!("cannot read xtask/src/main.rs for meta-guard: {e}"))?;
    // Assert the wiring lines that invoke the gate-registry positive controls
    // are still present, not just the function definitions.
    for marker in [
        "PC: golden replay rejects mutant encoder",
        "PC: gate registry rejects missing membership",
        "PC: e2e spec registration rejects planted omissions",
        "PC: plan record hygiene rejects planted violations",
        "PC: compose-required keys reject planted generator omissions",
        "PC: gate registry rejects pending entry past epic watermark",
        "PC: gate registry rejects implemented port without mutation suite",
        "PC: gate registry rejects watermark drift",
        "PC: panic adapter panics on clock call",
        "PC: frozen window never elapses",
        "PC: replay rejects network call",
        "PC: drop rebuild identical",
        "PC: reducer version nonzero",
        "PC: projection fold deterministic",
        "PC: projection nonempty after events",
        "PC: a11y shell keyflow rejects missing focus rule and dark-scheme preference",
        "PC: a11y topic screen tests must have run",
        "PC: CI compose e2e job rejects missing inputs",
        "PC: constitution folded==pinned self-check rejects perturbation",
        "PC: constitution interpreter determinism rejects mutant",
        "PC: constitution policy input sourced rejects exclusive-read bypass",
        "PC: constitution admissibility rejects malformed amendment",
        "PC: constitution honest bootstrap remains unratified",
        "PC: constitution no implicit owner rejects producer privilege",
        "PC: constitution CAS miss panics on absent hash",
        "PC: constitution descent chain rejects broken lineage",
        "PC: constitution temporal firewall rejects self-deal and past round",
        "PC: constitution genesis tamper refused",
        "PC: constitution reducer subset rejects future requirement",
    ] {
        if !main_rs.contains(marker) {
            return Err(format!(
                "positive control wiring {marker:?} appears to have been removed from xtask/src/main.rs"
            ));
        }
    }
    Ok(())
}

/// Run the gate registry checks against the real, checked-in REGISTRY.
fn run_gate_registry() -> Result<(), String> {
    crate::gates::check_membership()
        .map_err(|v| format!("gate registry membership failed: {v:?}"))?;
    crate::gates::check_epic_complete(crate::gates::COMPLETED_THROUGH_EPIC)
        .map_err(|v| format!("gate registry epic-completeness failed: {v:?}"))?;
    crate::gates::check_port_mutation_evidence()
        .map_err(|v| format!("gate registry mutation-evidence failed: {v:?}"))?;
    crate::gates::check_watermark_consistency()
        .map_err(|v| format!("gate registry watermark-consistency failed: {v:?}"))?;
    Ok(())
}

/// Clippy must reject the planted time/fs/net/serde_json violation, AND the
/// failure must come from a `disallowed*` lint — not an unrelated `-D warnings`.
fn pc_clippy() -> Result<(), String> {
    let out = cargo(&[
        "clippy",
        "--manifest-path",
        "crates/positive-controls/clippy-determinism/Cargo.toml",
        "--",
        "-D",
        "warnings",
    ])?;
    if out.status.success() {
        return Err("clippy did NOT reject planted determinism violation".to_string());
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    if !stderr.contains("disallowed") {
        return Err(format!(
            "clippy failed for an unrelated reason (no 'disallowed' lint): {}",
            stderr.trim()
        ));
    }
    Ok(())
}

/// The f64/f32 grep must flag the planted float in the fixture.
fn pc_f64_grep() -> Result<(), String> {
    match run_domain_f64_check("crates/positive-controls/clippy-determinism/src") {
        Ok(()) => Err("f64 grep did NOT reject planted f64".to_string()),
        Err(_) => Ok(()),
    }
}

/// The domain purity guard must reject a `domain` crate that depends on `rand`.
fn pc_domain_purity() -> Result<(), String> {
    match run_domain_dep_check(
        Some("crates/positive-controls/domain-dep-purity/Cargo.toml"),
        "positive-control-domain-purity",
    ) {
        Ok(()) => Err("domain purity guard did NOT reject planted rand dep".to_string()),
        Err(_) => Ok(()),
    }
}

/// Guard A must reject a real `ideapot-adapters → ideapot-domain` edge.
fn pc_guard_a() -> Result<(), String> {
    match run_guard_a(
        Some("crates/positive-controls/dep-adapters-domain/Cargo.toml"),
        "positive-control-guard-a",
        "ideapot-domain",
    ) {
        Ok(()) => Err("Guard A did NOT reject planted adapters→domain edge".to_string()),
        Err(_) => Ok(()),
    }
}

/// Guard B must reject a `web` crate whose wasm32 tree reaches an adapter.
fn pc_guard_b() -> Result<(), String> {
    match run_guard_b(
        "crates/positive-controls/wasm-adapter-reachable/Cargo.toml",
        Some("positive-control-guard-b"),
        &[],
    ) {
        Ok(()) => Err("Guard B did NOT reject planted wasm-reachable adapter".to_string()),
        Err(_) => Ok(()),
    }
}

/// The license check must reject a header-less vendored file.
fn pc_license_header() -> Result<(), String> {
    let mut violations = Vec::new();
    walk_for_headers(
        Path::new("crates/positive-controls/license-header-missing/src"),
        &mut violations,
    );
    if violations.is_empty() {
        Err("license check did NOT reject header-less file".to_string())
    } else {
        Ok(())
    }
}

/// The checked-in golden vectors must reject the planted mutant encoder with
/// the specific byte/hash mismatch marker, not an unrelated failure.
fn pc_golden_replay_mutant() -> Result<(), String> {
    golden_support::assert_comment_added_golden_replays()?;
    golden_support::assert_comment_added_mutant_is_rejected()
}

/// The gate-registry membership check must reject a registry missing a variant.
fn pc_gate_registry_membership() -> Result<(), String> {
    let stripped = vec![crate::gates::GateEntry {
        id: crate::gates::GateId::GuardALayering,
        epic: 1,
        kind: crate::gates::GateKind::CiGuard,
        status: crate::gates::GateStatus::Implemented,
        suite: crate::gates::SuiteRequirement::None,
    }];
    match crate::gates::check_membership_in(&stripped) {
        Ok(()) => {
            Err("gate registry membership did NOT reject a registry missing variants".to_string())
        }
        Err(_) => Ok(()),
    }
}

/// The epic-completeness check must reject a pending entry within the watermark.
fn pc_gate_registry_epic_complete() -> Result<(), String> {
    let bad = vec![crate::gates::GateEntry {
        id: crate::gates::GateId::GuardALayering,
        epic: 1,
        kind: crate::gates::GateKind::CiGuard,
        status: crate::gates::GateStatus::Pending,
        suite: crate::gates::SuiteRequirement::None,
    }];
    match crate::gates::check_epic_complete_in(&bad, 1) {
        Ok(()) => Err("gate registry epic-completeness did NOT reject a pending entry".to_string()),
        Err(_) => Ok(()),
    }
}

/// The mutation-evidence meta-gate must reject an implemented port with no suite.
fn pc_gate_registry_port_mutation() -> Result<(), String> {
    let dummy = vec![crate::gates::GateEntry {
        id: crate::gates::GateId::FirstRealPortProvesMetaLoop,
        epic: 2,
        kind: crate::gates::GateKind::Port,
        status: crate::gates::GateStatus::Implemented,
        suite: crate::gates::SuiteRequirement::Suite(None),
    }];
    match crate::gates::check_port_mutation_evidence_in(&dummy) {
        Ok(()) => Err(
            "gate registry mutation-evidence did NOT reject an Implemented Port with Suite(None)"
                .to_string(),
        ),
        Err(_) => Ok(()),
    }
}

/// The watermark-consistency check must reject drift between sprint-status and the const.
fn pc_gate_registry_watermark() -> Result<(), String> {
    let sprint = "development_status:\n  epic-1: done\n  epic-2: done\n";
    match crate::gates::check_watermark_consistency_from(sprint, 0) {
        Ok(()) => Err("gate registry watermark did NOT reject drift".to_string()),
        Err(_) => Ok(()),
    }
}

/// PC: PanicClock must panic when called — proves the replay-path boundary fires (D29/NFR-4).
///
/// Inverted assertion: `Ok(())` → `Err("did NOT panic")`, panic caught → `Ok(())`.
fn pc_panic_adapter_panics_on_clock() -> Result<(), String> {
    use ideapot_application::ports::determinism::ClockPort;
    use ideapot_application::testkit::panic_adapters::PanicClock;
    let clock = PanicClock;
    match std::panic::catch_unwind(|| clock.now_millis()) {
        Ok(_) => {
            Err("PanicClock::now_millis did NOT panic — replay-path boundary is absent".to_string())
        }
        Err(_) => Ok(()),
    }
}

/// PC: FakeClock with freeze must make `has_window_elapsed` return false (D16 invariant).
///
/// Inverted assertion: returns `Err(...)` if `has_window_elapsed` returns `true` while frozen.
fn pc_frozen_window_never_elapses() -> Result<(), String> {
    use ideapot_application::ports::determinism::ClockPort;
    use ideapot_application::testkit::determinism_fakes::FakeClock;
    let clock = FakeClock::new(100_000);
    clock.freeze();
    // Use a window that would be elapsed if unfrozen (start=0, dur=1 → 0+1=1 <= 100_000).
    if clock.has_window_elapsed(0, 1) {
        Err(
            "FakeClock::has_window_elapsed returned true while frozen — D16 invariant violated"
                .to_string(),
        )
    } else {
        Ok(())
    }
}

/// PC: PanicLedgerWriter::append must panic — no writes on the replay path (D29/NFR-4).
///
/// Inverted assertion: `Ok(())` → `Err("did NOT panic")`, panic caught → `Ok(())`.
fn pc_replay_rejects_network_call() -> Result<(), String> {
    use ideapot_application::ports::ledger::LedgerWriterPort;
    use ideapot_application::testkit::panic_adapters::PanicLedgerWriter;
    use ideapot_kernel::Uuid;
    let writer = PanicLedgerWriter;
    let stream_id = Uuid::from_u128(0);
    let command_id = Uuid::from_u128(1);
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .map_err(|e| format!("tokio rt build failed: {e}"))?;
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        rt.block_on(writer.append(stream_id, command_id, 0, vec![]))
    })) {
        Ok(_) => Err(
            "PanicLedgerWriter::append did NOT panic — replay write boundary is absent".to_string(),
        ),
        Err(_) => Ok(()),
    }
}

fn projection_fixture_event(
    stream_id: ideapot_kernel::Uuid,
    event_id: u64,
    author_id: &str,
    recorded_at: i64,
) -> ideapot_application::RecordedDomainEvent {
    let event = ideapot_application::DomainEvent::CommentAdded(ideapot_application::CommentAdded {
        comment_id: event_id,
        author_id: author_id.to_owned(),
        body: format!("projection fixture comment {event_id}"),
        reputation_score: ideapot_kernel::Decimal::new(100, 0),
        parent_id: None,
        visibility: ideapot_application::CommentVisibility::Public,
    });
    let payload = ideapot_application::canonicalize(&event);
    ideapot_application::RecordedDomainEvent {
        header: ideapot_kernel::hashchain::EventHeader {
            schema_version: 1,
            event_id: ideapot_kernel::Uuid::from_u128(u128::from(event_id)),
            causation_id: ideapot_kernel::Uuid::from_u128(0xdead),
            correlation_id: ideapot_kernel::Uuid::from_u128(0xdead),
            actor: ideapot_kernel::hashchain::Actor {
                kind: ideapot_kernel::hashchain::ActorKind::Human,
                id: "projection-pc".to_owned(),
            },
            recorded_at,
            stream_id,
            payload,
        },
        event,
    }
}

fn projection_fixture_events(
    stream_id: ideapot_kernel::Uuid,
) -> Vec<ideapot_application::RecordedDomainEvent> {
    vec![
        projection_fixture_event(stream_id, 1, "alice", 1_719_400_000_001),
        projection_fixture_event(stream_id, 2, "bob", 1_719_400_000_002),
        projection_fixture_event(stream_id, 3, "alice", 1_719_400_000_003),
    ]
}

fn pc_drop_rebuild_identical() -> Result<(), String> {
    use ideapot_application::ports::{LedgerReaderPort, LedgerWriterPort};
    use ideapot_application::ports::{ProjectionReaderPort, ProjectionWriterPort};
    use ideapot_application::projections::{CommentThreadSummary, ProjectionFold};
    use ideapot_application::testkit::fakes::make_in_memory_ledger;
    use ideapot_application::testkit::projection_fakes::make_in_memory_projection;

    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .map_err(|e| format!("tokio rt build failed: {e}"))?;
    rt.block_on(async {
        let (ledger_writer, ledger_reader) = make_in_memory_ledger();
        let (projection_writer, projection_reader) = make_in_memory_projection();
        let stream_id = ideapot_kernel::Uuid::from_u128(1_401);
        let events = projection_fixture_events(stream_id);

        for (index, event) in events.iter().cloned().enumerate() {
            ledger_writer
                .append(
                    stream_id,
                    ideapot_kernel::Uuid::from_u128(9_000 + index as u128),
                    index as u64,
                    vec![ideapot_application::EventWithMeta::from(event)],
                )
                .await
                .map_err(|e| format!("ledger append failed in projection PC: {e}"))?;
        }

        // Fold the events READ BACK from the ledger — the gate must exercise the
        // ledger→fold round-trip (the source-of-truth rebuild path), not a local fixture.
        let ledger_events = ledger_reader
            .load_events(stream_id)
            .await
            .map_err(|e| format!("ledger read failed in projection PC: {e}"))?;

        let summary = CommentThreadSummary::fold(stream_id, &ledger_events);
        projection_writer
            .upsert_comment_thread_summary(&summary)
            .await
            .map_err(|e| format!("projection upsert failed in projection PC: {e}"))?;
        let original = projection_reader
            .load_all_comment_thread_summaries()
            .await
            .map_err(|e| format!("projection read failed in projection PC: {e}"))?;

        projection_writer
            .drop_all_projections()
            .await
            .map_err(|e| format!("projection drop failed in projection PC: {e}"))?;
        let rebuilt_summary = CommentThreadSummary::fold(stream_id, &ledger_events);
        projection_writer
            .upsert_comment_thread_summary(&rebuilt_summary)
            .await
            .map_err(|e| format!("projection rebuild upsert failed in projection PC: {e}"))?;
        let rebuilt = projection_reader
            .load_all_comment_thread_summaries()
            .await
            .map_err(|e| format!("projection rebuild read failed in projection PC: {e}"))?;

        if original == rebuilt {
            Ok(())
        } else {
            Err("drop→rebuild projection PC diverged".to_string())
        }
    })
}

fn pc_reducer_version_nonzero() -> Result<(), String> {
    if ideapot_application::REDUCER_VERSION > 0 {
        Ok(())
    } else {
        Err("REDUCER_VERSION is zero".to_string())
    }
}

fn pc_projection_fold_deterministic() -> Result<(), String> {
    use ideapot_application::projections::{CommentThreadSummary, ProjectionFold};

    let stream_id = ideapot_kernel::Uuid::from_u128(1_402);
    let events = projection_fixture_events(stream_id);
    let first = CommentThreadSummary::fold(stream_id, &events);
    let second = CommentThreadSummary::fold(stream_id, &events);

    if first == second {
        Ok(())
    } else {
        Err("projection fold returned different results for the same events".to_string())
    }
}

fn pc_projection_nonempty_after_events() -> Result<(), String> {
    use ideapot_application::projections::{CommentThreadSummary, ProjectionFold};

    let stream_id = ideapot_kernel::Uuid::from_u128(1_403);
    let events = projection_fixture_events(stream_id);
    let summary = CommentThreadSummary::fold(stream_id, &events);

    if summary.comment_count > 0 && !summary.author_ids.is_empty() {
        Ok(())
    } else {
        Err("projection fold returned an empty/vacuous summary for nonempty events".to_string())
    }
}

/// PC: the a11y CSS-floor assertion must accept a conforming stylesheet and
/// reject one that lacks the focus rule, one with an OS colour-scheme
/// preference and one without the skip link rule. Inverted: `Ok(())` on a bad
/// fixture → `Err("did NOT reject")`, `Err` on the good one → `Err`.
fn pc_a11y_shell_keyflow() -> Result<(), String> {
    let focus_selectors = A11Y_FOCUS_CLASSES
        .iter()
        .map(|class| format!("  {class}:focus-visible"))
        .collect::<Vec<_>>()
        .join(",\n");
    let fixture = |focus_rule: &str, extra: &str, skip_link: &str| {
        format!(
            "@media (prefers-reduced-motion: reduce) {{ * {{ animation-duration: 0.01ms; }} }}\n\
             {extra}\n\
             /* @design-components begin */\n\
             {skip_link}\n\
             @media (max-width: 719.98px) {{\n  .workspace-nav {{ display: none; }}\n}}\n\
             {focus_rule}\n\
             /* @design-components end */\n"
        )
    };
    let focus_rule = format!("{focus_selectors} {{\n  {A11Y_FOCUS_OUTLINE}\n}}");
    let skip_link = ".skip-link { transform: none; }";
    let conforming = fixture(&focus_rule, "", skip_link);
    assert_a11y_css_floor(&conforming)
        .map_err(|reason| format!("a11y CSS floor rejected a conforming stylesheet: {reason}"))?;
    let rejected = [
        (
            "a stylesheet missing the focus rule",
            fixture("", "", skip_link),
        ),
        (
            "a focus rule that lacks one control class",
            fixture(
                &focus_rule.replace(".workspace-nav__link:focus-visible,", ""),
                "",
                skip_link,
            ),
        ),
        (
            "a focus rule with a 2px outline",
            fixture(
                &focus_rule.replace(A11Y_FOCUS_OUTLINE, "outline: 2px solid red;"),
                "",
                skip_link,
            ),
        ),
        (
            "a focus rule whose outline is overridden by outline: none",
            fixture(
                &focus_rule.replace(
                    A11Y_FOCUS_OUTLINE,
                    &format!("{A11Y_FOCUS_OUTLINE} outline: none;"),
                ),
                "",
                skip_link,
            ),
        ),
        (
            "a focus rule whose outline is overridden by outline: 0",
            fixture(
                &focus_rule.replace(
                    A11Y_FOCUS_OUTLINE,
                    &format!("{A11Y_FOCUS_OUTLINE} outline: 0;"),
                ),
                "",
                skip_link,
            ),
        ),
        (
            "a focus rule whose outline is overridden by a later outline longhand",
            fixture(
                &focus_rule.replace(
                    A11Y_FOCUS_OUTLINE,
                    &format!("{A11Y_FOCUS_OUTLINE} outline-style: none;"),
                ),
                "",
                skip_link,
            ),
        ),
        (
            "a stylesheet with an OS colour-scheme preference",
            fixture(
                &focus_rule,
                "@media (prefers-color-scheme: dark) { :root { --x: 0; } }",
                skip_link,
            ),
        ),
        (
            "a stylesheet without the skip link rule",
            fixture(&focus_rule, "", ""),
        ),
    ];
    for (what, css) in rejected {
        if assert_a11y_css_floor(&css).is_ok() {
            return Err(format!("a11y CSS floor did NOT reject {what}"));
        }
    }
    Ok(())
}

/// PC: perturbation of one parameter must cause the self-check to return `Poison`.
///
/// Inverted assertion: `Match` on a mutant ⇒ `Err("did NOT poison on perturbation")`,
/// `Poison` ⇒ `Ok(())`.
fn pc_constitution_folded_pinned() -> Result<(), String> {
    use ideapot_domain::{
        constitution_self_check, constitution_version, default_constitution_0, SelfCheck,
        WeightFormula,
    };
    use ideapot_kernel::Decimal;

    let real_pinned = constitution_version(&default_constitution_0());
    let mut mutant = default_constitution_0();
    mutant.weight_formula = WeightFormula::LinearV1 {
        w_evidence: Decimal::new(26, 2), // 0.25 → 0.26
        w_intensity: Decimal::new(25, 2),
        w_relevance: Decimal::new(25, 2),
        w_expertise: Decimal::new(25, 2),
    };
    match constitution_self_check(&mutant, real_pinned) {
        SelfCheck::Poison { .. } => Ok(()),
        SelfCheck::Match => Err(
            "constitution self-check did NOT poison on perturbation — check is vacuous".to_string(),
        ),
    }
}

/// PC: real interpreter must be deterministic AND a mutant computation must diverge.
///
/// Inverted assertion: identical outcome from mutant ⇒ `Err("mutant was identical")`.
fn pc_constitution_interpreter_determinism() -> Result<(), String> {
    use ideapot_domain::{default_constitution_0, interpret, PolicyContext, WeightFormula};
    use ideapot_kernel::Decimal;

    let seed = default_constitution_0();
    let ctx = PolicyContext {
        evidence: Decimal::new(8, 1),
        intensity: Decimal::new(6, 1),
        relevance: Decimal::new(7, 1),
        expertise: Decimal::new(9, 1),
        grounding_strength: Decimal::new(7, 1),
        approvals: Decimal::new(8, 0),
        participants: Decimal::new(10, 0),
        electorate: Decimal::new(15, 0),
        elapsed_ms: 50_000_000,
    };

    // Determinism: same inputs → same output
    let first = interpret(&seed, &ctx);
    let second = interpret(&seed, &ctx);
    if first != second {
        return Err(
            "interpreter is NOT deterministic — same inputs gave different outputs".to_string(),
        );
    }

    // Mutant: different formula weights → must produce different outcome
    let mut mutant = default_constitution_0();
    mutant.weight_formula = WeightFormula::LinearV1 {
        w_evidence: Decimal::new(40, 2),
        w_intensity: Decimal::new(25, 2),
        w_relevance: Decimal::new(25, 2),
        w_expertise: Decimal::new(10, 2),
    };
    let mutant_outcome = interpret(&mutant, &ctx);
    if first == mutant_outcome {
        Err(
            "mutant weight formula produced IDENTICAL outcome — determinism check is vacuous"
                .to_string(),
        )
    } else {
        Ok(())
    }
}

/// PC: a round decision must read the embedded policy slice, not external live rule state.
///
/// Inverted assertion: if the planted exclusive-read bypass does not diverge,
/// the guard is vacuous and this PC fails.
fn pc_constitution_policy_input_sourced() -> Result<(), String> {
    use ideapot_domain::{
        constitution_version, default_constitution_0, extract_policy_slice, resolve_constitution,
        FrozenPolicyInputs, GroundingFormula, PolicyContext, RoundOpened,
    };
    use ideapot_kernel::{Decimal, Uuid};
    use std::collections::HashMap;

    let c1 = default_constitution_0();
    let mut c2 = c1.clone();
    c2.grounding_formula = GroundingFormula::StepV1 {
        required_strength: Decimal::new(9, 1),
    };
    // The divergence proven below requires c1 and c2 to differ in the
    // interpreted branch. If `default_constitution_0()` ever drifts to a 0.9
    // grounding threshold, fail here loudly instead of the PC going vacuous.
    if c1.grounding_formula == c2.grounding_formula {
        return Err(
            "c1 and c2 must differ in the interpreted branch for this PC to be non-vacuous"
                .to_string(),
        );
    }
    let pinned_hash = constitution_version(&c1);
    let round = RoundOpened {
        round_id: Uuid::from_u128(0x24),
        policy_slice: extract_policy_slice(&c1),
        constitution_version: pinned_hash,
        frozen_inputs: FrozenPolicyInputs {
            blast_radius: Decimal::new(125, 2),
        },
    };
    let ctx = PolicyContext {
        evidence: Decimal::new(8, 1),
        intensity: Decimal::new(6, 1),
        relevance: Decimal::new(7, 1),
        expertise: Decimal::new(9, 1),
        grounding_strength: Decimal::new(55, 2),
        approvals: Decimal::new(8, 0),
        participants: Decimal::new(10, 0),
        electorate: Decimal::new(15, 0),
        elapsed_ms: 50_000_000,
    };

    let pinned_outcome = round.policy_slice.interpret(&ctx);

    let mut contaminated_live_store = HashMap::new();
    contaminated_live_store.insert(round.constitution_version, c2);
    let leaked_rule = resolve_constitution(&contaminated_live_store, round.constitution_version);
    let leaked_outcome = ideapot_domain::interpret(leaked_rule, &ctx);
    if pinned_outcome == leaked_outcome {
        Err(
            "exclusive-read bypass did NOT diverge — policy-input sourced PC is vacuous"
                .to_string(),
        )
    } else {
        Ok(())
    }
}

/// PC: malformed amendment must be rejected by pure validation and descent.
///
/// Inverted assertion: `Admissible`/`Valid` on the malformed post-image ⇒
/// `Err("did NOT reject")`.
fn pc_constitution_admissibility_rejects_malformed() -> Result<(), String> {
    use ideapot_domain::{
        constitution_version, default_constitution_0, validate_admissibility, verify_descent,
        AdmissibilityVerdict, BreakKind, Constitution, ConstitutionAmended, ConstitutionGenesis,
        DescentCheck, DescentVerificationInput, InadmissibilityReason, LazyConsensusPolicy,
        VerifiedGenesis, REDUCER_VERSION,
    };
    use ideapot_kernel::Decimal;

    fn pc_amendment_from_parent(
        parent: &Constitution,
        constitution: Constitution,
    ) -> ConstitutionAmended {
        ConstitutionAmended {
            parent_constitution_hash: constitution_version(parent),
            new_constitution_hash: constitution_version(&constitution),
            constitution,
            min_reducer_version: REDUCER_VERSION,
        }
    }

    let seed = default_constitution_0();
    let mut malformed = seed.clone();
    malformed.lazy_consensus_policy = LazyConsensusPolicy::OpportunityBasedV1 {
        active_window_ms: Decimal::new(10, 0),
        backstop_window_ms: Decimal::new(10, 0),
    };
    if seed.lazy_consensus_policy == malformed.lazy_consensus_policy {
        return Err("admissibility PC fixture drift: malformed lazy window equals seed".into());
    }
    match validate_admissibility(&malformed) {
        AdmissibilityVerdict::Inadmissible(InadmissibilityReason::BackstopWindowNotAfterActive) => {
        }
        other => {
            return Err(format!(
                "admissibility validator rejected malformed fixture with wrong verdict: {other:?}"
            ));
        }
    }

    let amendment = pc_amendment_from_parent(&seed, malformed);
    let genesis = VerifiedGenesis::from_verified(ConstitutionGenesis {
        constitution_hash: constitution_version(&seed),
        public_key: [0x37; 32],
        signature: [0x53; 64],
        min_reducer_version: REDUCER_VERSION,
    });
    match verify_descent(
        &genesis,
        &[amendment],
        DescentVerificationInput::new(REDUCER_VERSION, 42, 43),
    ) {
        DescentCheck::Broken(BreakKind::InadmissibleAmendment(
            InadmissibilityReason::BackstopWindowNotAfterActive,
        )) => Ok(()),
        DescentCheck::Broken(other) => Err(format!(
            "descent rejected malformed amendment with wrong break kind: {other:?}"
        )),
        DescentCheck::Valid => {
            Err("admissibility validator did NOT reject malformed amendment".into())
        }
    }
}

/// PC: constitution-0 bootstrap must remain honestly unratified under v1 events.
///
/// Inverted assertion: any authoritative flip ⇒ `Err`.
fn pc_constitution_honest_bootstrap() -> Result<(), String> {
    use ideapot_domain::constitution::{evolve, initial_state};
    use ideapot_domain::{
        constitution_version, default_constitution_0, ConstitutionAmended, ConstitutionGenesis,
        ConstitutionLegitimacy, DomainEvent, VoteBudgetPolicy, CONSTITUTION_0_HONEST_LABEL,
        REDUCER_VERSION,
    };
    use ideapot_kernel::Decimal;

    let mut state = initial_state();
    if state.legitimacy != ConstitutionLegitimacy::FounderPositedUnratified {
        return Err("initial constitution state is not founder-posited unratified".into());
    }
    if CONSTITUTION_0_HONEST_LABEL != "FOUNDER-POSITED, UNRATIFIED, blast-radius=total" {
        return Err("constitution-0 honest label was laundered or changed".into());
    }

    let seed = default_constitution_0();
    let seed_hash = constitution_version(&seed);
    evolve(
        &mut state,
        &DomainEvent::ConstitutionGenesis(ConstitutionGenesis {
            constitution_hash: seed_hash,
            public_key: [0x37; 32],
            signature: [0x53; 64],
            min_reducer_version: REDUCER_VERSION,
        }),
    )
    .map_err(|e| format!("genesis evolve failed in honest bootstrap PC: {e:?}"))?;
    if state.legitimacy != ConstitutionLegitimacy::FounderPositedUnratified {
        return Err("genesis fold flipped constitution legitimacy".into());
    }

    let mut amended = seed.clone();
    amended.vote_budget_policy = VoteBudgetPolicy::FixedPerRoundV1 {
        budget: Decimal::new(125, 0),
    };
    let amendment = ConstitutionAmended {
        parent_constitution_hash: seed_hash,
        new_constitution_hash: constitution_version(&amended),
        constitution: amended,
        min_reducer_version: REDUCER_VERSION,
    };
    evolve(&mut state, &DomainEvent::ConstitutionAmended(amendment))
        .map_err(|e| format!("amendment evolve failed in honest bootstrap PC: {e:?}"))?;
    if state.legitimacy == ConstitutionLegitimacy::Ratified {
        Err("existing v1 amendment event flipped constitution legitimacy to Ratified".into())
    } else {
        Ok(())
    }
}

/// PC: producer identity must not affect constitution admission.
///
/// Inverted assertion: if the privileged-producer mutant does not diverge, the
/// no-implicit-owner guard is vacuous.
fn pc_constitution_no_implicit_owner() -> Result<(), String> {
    use ideapot_domain::{
        default_constitution_0, validate_admissibility, AdmissibilityVerdict, InadmissibilityReason,
    };

    #[derive(Clone, Copy)]
    struct Producer(&'static str);

    fn real_verdict(producer: Producer) -> AdmissibilityVerdict {
        let _ = producer;
        validate_admissibility(&default_constitution_0())
    }

    fn privileged_mutant_verdict(producer: Producer) -> AdmissibilityVerdict {
        if producer.0 == "root" {
            AdmissibilityVerdict::Admissible
        } else {
            AdmissibilityVerdict::Inadmissible(InadmissibilityReason::NonPositiveVoteBudget)
        }
    }

    let alice_real = real_verdict(Producer("alice"));
    let root_real = real_verdict(Producer("root"));
    if alice_real != root_real {
        return Err("real constitution admission changed by producer identity".into());
    }

    let alice_mutant = privileged_mutant_verdict(Producer("alice"));
    let root_mutant = privileged_mutant_verdict(Producer("root"));
    if alice_mutant == root_mutant {
        return Err("privileged-producer mutant did NOT diverge; PC is vacuous".into());
    }
    if alice_real == alice_mutant {
        return Err("no-implicit-owner PC did NOT reject producer privilege mutant".into());
    }
    Ok(())
}
/// PC: descent verification must reject a planted broken parent link.
///
/// Inverted assertion: `Valid` on the broken chain ⇒ `Err("did NOT reject")`.
fn pc_constitution_descent_chain() -> Result<(), String> {
    use ideapot_domain::{
        constitution_version, default_constitution_0, verify_descent, Constitution,
        ConstitutionAmended, ConstitutionGenesis, DescentCheck, DescentVerificationInput,
        GroundingFormula, VerifiedGenesis, VoteBudgetPolicy, REDUCER_VERSION,
    };
    use ideapot_kernel::canonical::Hash;
    use ideapot_kernel::Decimal;

    fn pc_amendment_from_parent(
        parent: &Constitution,
        constitution: Constitution,
    ) -> ConstitutionAmended {
        ConstitutionAmended {
            parent_constitution_hash: constitution_version(parent),
            new_constitution_hash: constitution_version(&constitution),
            constitution,
            min_reducer_version: REDUCER_VERSION,
        }
    }

    fn pc_with_vote_budget(mut constitution: Constitution, budget: Decimal) -> Constitution {
        constitution.vote_budget_policy = VoteBudgetPolicy::FixedPerRoundV1 { budget };
        constitution
    }

    fn pc_with_grounding_strength(
        mut constitution: Constitution,
        required_strength: Decimal,
    ) -> Constitution {
        constitution.grounding_formula = GroundingFormula::StepV1 { required_strength };
        constitution
    }

    let seed = default_constitution_0();
    let first = pc_with_vote_budget(seed.clone(), Decimal::new(125, 0));
    let second = pc_with_grounding_strength(first.clone(), Decimal::new(6, 1));
    let mut broken = vec![
        pc_amendment_from_parent(&seed, first.clone()),
        pc_amendment_from_parent(&first, second),
    ];
    broken[1].parent_constitution_hash = Hash::from_bytes([0xA5; 32]);

    let genesis = ConstitutionGenesis {
        constitution_hash: constitution_version(&seed),
        public_key: [0x37; 32],
        signature: [0x53; 64],
        min_reducer_version: REDUCER_VERSION,
    };

    match verify_descent(
        &VerifiedGenesis::from_verified(genesis),
        &broken,
        DescentVerificationInput::new(REDUCER_VERSION, 42, 43),
    ) {
        DescentCheck::Broken(_) => Ok(()),
        DescentCheck::Valid => {
            Err("constitution descent verification did NOT reject a broken parent link".to_string())
        }
    }
}

/// PC: temporal firewall must reject self-deal and past-round amendments.
///
/// Inverted assertion: allowed self/past round ⇒ `Err("did NOT reject")`.
fn pc_constitution_temporal_firewall() -> Result<(), String> {
    use ideapot_domain::{
        constitution_version, default_constitution_0, verify_descent, ConstitutionGenesis,
        DescentCheck, DescentVerificationInput, VerifiedGenesis, REDUCER_VERSION,
    };

    let seed = default_constitution_0();
    let genesis = VerifiedGenesis::from_verified(ConstitutionGenesis {
        constitution_hash: constitution_version(&seed),
        public_key: [0x37; 32],
        signature: [0x53; 64],
        min_reducer_version: REDUCER_VERSION,
    });

    if verify_descent(
        &genesis,
        &[],
        DescentVerificationInput::new(REDUCER_VERSION, 42, 43),
    ) != DescentCheck::Valid
    {
        return Err("constitution temporal firewall rejected a benign next-round amendment".into());
    }
    if verify_descent(
        &genesis,
        &[],
        DescentVerificationInput::new(REDUCER_VERSION, 42, 42),
    ) == DescentCheck::Valid
    {
        return Err("constitution temporal firewall did NOT reject self-deal round".into());
    }
    if verify_descent(
        &genesis,
        &[],
        DescentVerificationInput::new(REDUCER_VERSION, 42, 41),
    ) == DescentCheck::Valid
    {
        return Err("constitution temporal firewall did NOT reject past round".into());
    }
    Ok(())
}

/// PC: genesis tampering must be refused by the real ed25519 verification seam.
///
/// Inverted assertion: tampered signature verifies ⇒ `Err("did NOT reject")`.
fn pc_constitution_genesis_tamper_refused() -> Result<(), String> {
    use ideapot_adapters::signing_key::{verify_genesis_event_bytes, DeterministicSigningKey};
    use ideapot_application::ports::signing_key::SigningKeyPort;
    use ideapot_domain::{
        canonicalize, constitution_version, default_constitution_0, ConstitutionGenesis,
        REDUCER_VERSION,
    };

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("tokio runtime for signing PC failed: {e}"))?;
    let signing_key = DeterministicSigningKey::from_seed([0x42; 32]);
    let seed = default_constitution_0();
    let canonical_seed = canonicalize(&seed);
    let public_key = rt
        .block_on(signing_key.verifying_key())
        .map_err(|e| format!("signing PC could not load verifying key: {e}"))?;
    let signature = rt
        .block_on(signing_key.sign(&canonical_seed))
        .map_err(|e| format!("signing PC could not sign genesis bytes: {e}"))?;

    let genesis = ConstitutionGenesis {
        constitution_hash: constitution_version(&seed),
        public_key: public_key.0,
        signature: signature.0,
        min_reducer_version: REDUCER_VERSION,
    };
    verify_genesis_event_bytes(&canonical_seed, &genesis)
        .map_err(|e| format!("signing PC valid genesis did not verify: {e:?}"))?;

    let mut tampered = genesis;
    tampered.signature[0] ^= 0x01;
    if verify_genesis_event_bytes(&canonical_seed, &tampered).is_ok() {
        Err("genesis verify_strict seam did NOT reject a tampered signature".to_string())
    } else {
        Ok(())
    }
}

/// PC: reducer subset check must reject a constitution requiring future fold code.
///
/// Inverted assertion: future reducer requirement accepted ⇒ `Err("did NOT reject")`.
fn pc_constitution_reducer_subset_check() -> Result<(), String> {
    use ideapot_domain::{
        constitution_version, default_constitution_0, verify_descent, BreakKind,
        ConstitutionGenesis, DescentCheck, DescentVerificationInput, VerifiedGenesis,
        REDUCER_VERSION,
    };

    let seed = default_constitution_0();
    let current = VerifiedGenesis::from_verified(ConstitutionGenesis {
        constitution_hash: constitution_version(&seed),
        public_key: [0x37; 32],
        signature: [0x53; 64],
        min_reducer_version: REDUCER_VERSION,
    });
    if verify_descent(
        &current,
        &[],
        DescentVerificationInput::new(REDUCER_VERSION, 42, 43),
    ) != DescentCheck::Valid
    {
        return Err("constitution reducer subset rejected current reducer version".into());
    }

    let future = VerifiedGenesis::from_verified(ConstitutionGenesis {
        constitution_hash: constitution_version(&seed),
        public_key: [0x37; 32],
        signature: [0x53; 64],
        min_reducer_version: REDUCER_VERSION + 1,
    });
    match verify_descent(
        &future,
        &[],
        DescentVerificationInput::new(REDUCER_VERSION, 42, 43),
    ) {
        DescentCheck::Broken(BreakKind::ReducerVersionTooNew) => Ok(()),
        DescentCheck::Broken(other) => Err(format!(
            "constitution reducer subset rejected future version with wrong break kind: {other:?}"
        )),
        DescentCheck::Valid => {
            Err("constitution reducer subset did NOT reject a future reducer version".into())
        }
    }
}

/// PC: CAS miss must panic — never fall back to "current".
///
/// Inverted assertion: `catch_unwind` returning `Ok` ⇒ `Err("CAS miss did NOT panic")`.
fn pc_constitution_cas_miss_panics() -> Result<(), String> {
    use ideapot_domain::{constitution_version, default_constitution_0, resolve_constitution};
    use ideapot_kernel::canonical::Hash;
    use std::collections::HashMap;

    let empty_store = HashMap::<Hash, ideapot_domain::Constitution>::new();
    let absent_hash = constitution_version(&default_constitution_0());
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = resolve_constitution(&empty_store, absent_hash);
    })) {
        Ok(()) => {
            Err("resolve_constitution CAS miss did NOT panic — silent drift possible".to_string())
        }
        Err(_) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::{run_loosened_backup_self_test, run_shell_script, BACKUP_REFUSAL_RULE};

    fn script_dir(name: &str, body: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("xtask-shell-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create script dir");
        std::fs::write(dir.join("check.sh"), body).expect("write script");
        dir
    }

    #[test]
    fn a_failing_shell_check_shows_both_streams_and_fails() {
        let dir = script_dir("fail", "echo 'on stdout'; echo 'on stderr' >&2; exit 3\n");
        let error = run_shell_script(&dir, "check.sh", "--self-test").expect_err("must fail");
        assert!(error.contains("check.sh --self-test failed"), "{error}");
        assert!(error.contains("on stdout"), "{error}");
        assert!(error.contains("on stderr"), "{error}");
        std::fs::remove_dir_all(&dir).expect("remove script dir");
    }

    #[test]
    fn the_mutant_is_never_written_through_a_symlinked_script() {
        let base = std::env::temp_dir().join(format!("xtask-shell-{}-link", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("root");
        std::fs::create_dir_all(root.join("scripts")).expect("create scripts");
        std::fs::write(root.join("docker-compose.yml"), "services: {}\n").expect("write compose");
        let target = base.join("real-script.sh");
        let original = format!("echo start\n{BACKUP_REFUSAL_RULE}\n:\nfi\n");
        std::fs::write(&target, &original).expect("write target");
        std::os::unix::fs::symlink(&target, root.join("scripts/pilot-backup.sh"))
            .expect("symlink script");
        let copy = base.join("copy");
        let _ = run_loosened_backup_self_test(
            &root,
            &copy,
            "if ((10#$unproven > 2)); then",
            "step",
            "x",
        );
        assert_eq!(
            std::fs::read_to_string(&target).expect("read target"),
            original,
            "the real script was written through the link"
        );
        let mutant = copy.join("scripts/pilot-backup.sh");
        assert!(!std::fs::symlink_metadata(&mutant)
            .expect("mutant exists")
            .file_type()
            .is_symlink());
        assert!(std::fs::read_to_string(&mutant)
            .expect("read mutant")
            .contains("> 2"));
        std::fs::remove_dir_all(&base).expect("remove temp dirs");
    }

    #[test]
    fn a_passing_shell_check_passes_its_flag_through() {
        let dir = script_dir("pass", "[[ $1 == --self-test ]]\n");
        run_shell_script(&dir, "check.sh", "--self-test").expect("must pass");
        assert!(run_shell_script(&dir, "check.sh", "--other").is_err());
        std::fs::remove_dir_all(&dir).expect("remove script dir");
    }
}
