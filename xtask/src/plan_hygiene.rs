//! `cargo xtask verify` check for plan record hygiene (retrospective action A25).
//!
//! For every `story-*-plan.md` in every epic folder under
//! `_bmad-output/initiative-ideapot-shared-context/epic-*/`:
//!
//! * the frontmatter must exist: an opening `---` first line and a closing `---`
//!   line, otherwise `frontmatter missing or unterminated` (body lines are never
//!   read as metadata); keys `ticket`, `status`, `created` have bare, `'`- or
//!   `"`-quoted values; a plan without `status` is `status missing`;
//! * a plan whose `status` is not `done` is otherwise ignored;
//! * binding, for ALL done plans and never exemptible: `ticket` equals the `id`
//!   of an `[[entry]]` table in the same folder's `tickets.toml` (`id = 6` and
//!   `id = "6"` are one id; `[[entry]]` may be followed by a `# comment`, the key
//!   may be `id` or `"id"`, a trailing `# comment` of the value is dropped; read
//!   textually, no TOML dependency). An unreadable `tickets.toml` is reported as
//!   `tickets.toml unreadable: <error>`, not as an unbound ticket;
//! * a done plan needs a non-blank `created` date (`created date missing`);
//! * only when `created >= RULE_FROM` (compared textually as `YYYY-MM-DD`; an
//!   earlier plan is out of scope for the two section rules): a
//!   `## Review Triage Log` and a `## Auto Run Result` section, each with at
//!   least one non-blank line before the next `## ` heading. A heading counts
//!   only outside code fences (``` or ~~~ toggle) and matches its text as a
//!   prefix followed by the end of the line or a space, so
//!   `## Review Triage Log (patch pass, 2026-10-25)` counts.
//!
//! A violation is reported as `plan record hygiene: <epic folder>/<file>:
//! <reason>` with one stable reason per rule.
//!
//! Exemption policy: [`EXEMPT`] lists, by `<epic folder>/<file>`, plans whose
//! missing `created` date or incomplete section record predates this guard. An
//! exemption suppresses ONLY the `created date missing` and the two section
//! reasons; binding and frontmatter violations are always reported. It only
//! shrinks: a plan written from ticket 12.24 on is never exempt, and an entry
//! that suppresses nothing any more (the plan was repaired or removed) is itself
//! a violation (`stale exemption`), so the list cannot rot.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

const ROOT: &str = "_bmad-output/initiative-ideapot-shared-context";
/// First `created` date (the retrospective that named A13/A25) the section rules apply to.
const RULE_FROM: &str = "2026-11-22";
const TRIAGE_HEADING: &str = "## Review Triage Log";
const RESULT_HEADING: &str = "## Auto Run Result";

const REASON_FRONTMATTER: &str = "frontmatter missing or unterminated";
const REASON_STATUS: &str = "status missing";
const REASON_UNBOUND: &str = "ticket is not the id of an [[entry]] in tickets.toml";
const REASON_CREATED: &str = "created date missing";
const REASON_TRIAGE: &str = "`## Review Triage Log` is missing or empty";
const REASON_RESULT: &str = "`## Auto Run Result` is missing or empty";

const EXEMPT_LATE: &str =
    "created after the 2026-11-22 retrospective and before the guard (A25); record not completed";
const EXEMPT_NO_CREATED: &str = "predates the plan template (no created date)";

/// Plans that predate the guard: `(<epic folder>/<file>, reason)`.
const EXEMPT: &[(&str, &str)] = &[
    (
        "epic-experience-conformance/story-correctness-fixes-plan.md",
        EXEMPT_LATE,
    ),
    (
        "epic-facilitation-initiative/story-progress-tracer-plan.md",
        EXEMPT_LATE,
    ),
    (
        "epic-facilitation-initiative/story-progress-all-ai-jobs-plan.md",
        EXEMPT_LATE,
    ),
    (
        "epic-pilot-readiness/story-e2e-timeout-flakes-plan.md",
        EXEMPT_LATE,
    ),
    (
        "epic-pilot-readiness/story-home-read-cost-plan.md",
        EXEMPT_LATE,
    ),
    (
        "epic-experience-conformance/story-ux-a-v1-plan.md",
        EXEMPT_NO_CREATED,
    ),
    (
        "epic-pilot-readiness/story-untitled-plan.md",
        EXEMPT_NO_CREATED,
    ),
    (
        "epic-backend-parity/story-ci-backend-conformance-pg-workbench-plan.md",
        EXEMPT_NO_CREATED,
    ),
    (
        "epic-backend-parity/story-projectionstoreport-pg-plan.md",
        EXEMPT_NO_CREATED,
    ),
    (
        "epic-backend-parity/story-turso-e2e-plan.md",
        EXEMPT_NO_CREATED,
    ),
    (
        "epic-backend-parity/story-turso-projectionstoreport-conformance-plan.md",
        EXEMPT_NO_CREATED,
    ),
];

/// `cargo xtask verify` entry: the real tree has no un-exempted violation.
pub(crate) fn run_check() -> Result<(), String> {
    let violations = check(&Path::new(".").join(ROOT), EXEMPT, RULE_FROM)?;
    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations.join("; "))
    }
}

/// A violated rule; `exemptible` reasons can be suppressed by an `EXEMPT` entry.
struct Reason {
    text: String,
    exemptible: bool,
}

fn reason(text: &str, exemptible: bool) -> Reason {
    Reason {
        text: text.to_owned(),
        exemptible,
    }
}

/// Violations of every `epic-*` folder under `root`, with `exempt` applied.
fn check(root: &Path, exempt: &[(&str, &str)], rule_from: &str) -> Result<Vec<String>, String> {
    let mut violations = Vec::new();
    let mut matched: BTreeSet<&str> = BTreeSet::new();
    for epic in sorted_entries(root)? {
        let epic_name = file_name(&epic);
        if !epic.is_dir() || !epic_name.starts_with("epic-") {
            continue;
        }
        let ids = ticket_ids(&epic.join("tickets.toml"));
        for plan in sorted_entries(&epic)? {
            let name = file_name(&plan);
            if !(name.starts_with("story-") && name.ends_with("-plan.md")) {
                continue;
            }
            let text = fs::read_to_string(&plan)
                .map_err(|error| format!("cannot read {}: {error}", plan.display()))?;
            let key = format!("{epic_name}/{name}");
            let exemption = exempt.iter().find(|(k, _)| *k == key).map(|(k, _)| *k);
            for reason in plan_reasons(&text, &ids, rule_from) {
                if reason.exemptible && exemption.is_some() {
                    matched.extend(exemption);
                } else {
                    violations.push(format!("plan record hygiene: {key}: {}", reason.text));
                }
            }
        }
    }
    for (key, _) in exempt {
        if !matched.contains(key) {
            violations.push(format!(
                "plan record hygiene: {key}: stale exemption (suppresses no violation; remove it from EXEMPT)"
            ));
        }
    }
    Ok(violations)
}

/// Sorted directory entries (stable report order).
fn sorted_entries(dir: &Path) -> Result<Vec<std::path::PathBuf>, String> {
    let mut paths = Vec::new();
    let entries = fs::read_dir(dir)
        .map_err(|error| format!("cannot read directory {}: {error}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read {}: {error}", dir.display()))?;
        paths.push(entry.path());
    }
    paths.sort();
    Ok(paths)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Reasons a plan breaks the rules; empty for a passing or non-done plan.
fn plan_reasons(
    text: &str,
    ids: &Result<BTreeSet<String>, String>,
    rule_from: &str,
) -> Vec<Reason> {
    let Some(frontmatter) = frontmatter(text) else {
        return vec![reason(REASON_FRONTMATTER, false)];
    };
    let value = |key: &str| {
        frontmatter
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    };
    let Some(status) = value("status") else {
        return vec![reason(REASON_STATUS, false)];
    };
    let mut reasons = Vec::new();
    if status != "done" {
        return reasons;
    }
    match ids {
        Err(error) => reasons.push(Reason {
            text: format!("tickets.toml unreadable: {error}"),
            exemptible: false,
        }),
        Ok(ids) => {
            if !value("ticket").is_some_and(|ticket| ids.contains(ticket)) {
                reasons.push(reason(REASON_UNBOUND, false));
            }
        }
    }
    match value("created").filter(|created| !created.is_empty()) {
        None => reasons.push(reason(REASON_CREATED, true)),
        Some(created) if created >= rule_from => {
            if !section_has_content(text, TRIAGE_HEADING) {
                reasons.push(reason(REASON_TRIAGE, true));
            }
            if !section_has_content(text, RESULT_HEADING) {
                reasons.push(reason(REASON_RESULT, true));
            }
        }
        Some(_) => {}
    }
    reasons
}

/// `(key, unquoted value)` pairs between the opening and closing `---` lines;
/// `None` when either delimiter is missing.
fn frontmatter(text: &str) -> Option<Vec<(String, String)>> {
    let mut lines = text.lines();
    if lines.next()?.trim_end() != "---" {
        return None;
    }
    let mut pairs = Vec::new();
    for line in lines {
        if line.trim_end() == "---" {
            return Some(pairs);
        }
        if let Some((key, value)) = line.split_once(':') {
            pairs.push((key.to_owned(), unquote(value)));
        }
    }
    None
}

/// A value without surrounding whitespace, quotes, or a trailing `# comment`.
fn unquote(raw: &str) -> String {
    let value = raw.trim();
    for quote in ['\'', '"'] {
        if let Some(inner) = value.strip_prefix(quote) {
            return inner
                .find(quote)
                .map_or(inner, |end| &inner[..end])
                .to_owned();
        }
    }
    value.split('#').next().unwrap_or(value).trim().to_owned()
}

/// Whether the section `heading` (outside code fences; see the module comment)
/// has a non-blank line before the next `## ` heading outside code fences.
fn section_has_content(text: &str, heading: &str) -> bool {
    let mut in_fence = false;
    let mut in_section = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
        } else if !in_fence && line.starts_with("## ") {
            in_section = line
                .strip_prefix(heading)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '));
            continue;
        }
        if in_section && !line.trim().is_empty() {
            return true;
        }
    }
    false
}

/// Ids of the `[[entry]]` tables of a `tickets.toml`; `Err` with the read error.
fn ticket_ids(path: &Path) -> Result<BTreeSet<String>, String> {
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let mut ids = BTreeSet::new();
    let mut in_entry = false;
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("[[entry]]") {
            let rest = rest.trim_start();
            in_entry = rest.is_empty() || rest.starts_with('#');
        } else if line.starts_with('[') {
            in_entry = false;
        } else if in_entry {
            let key_rest = line
                .strip_prefix("\"id\"")
                .or_else(|| line.strip_prefix("id"));
            if let Some(value) = key_rest
                .map(str::trim_start)
                .and_then(|rest| rest.strip_prefix('='))
            {
                ids.insert(unquote(value));
            }
        }
    }
    Ok(ids)
}

// ---------------------------------------------------------------------------
// Positive control: plans in a temporary directory
// ---------------------------------------------------------------------------

fn fixture_plan(
    ticket: &str,
    status: &str,
    created: Option<&str>,
    triage: &str,
    result: Option<&str>,
) -> String {
    let created = created.map_or_else(String::new, |c| format!("created: '{c}'\n"));
    let mut text = format!(
        "---\ntitle: 'x'\nticket: {ticket}\n{created}status: {status}\n---\n\n## Intent\n\nbody\n\n## Review Triage Log\n\n{triage}\n\n"
    );
    if let Some(result) = result {
        text.push_str(&format!("## Auto Run Result\n\n{result}\n\n"));
    }
    text.push_str("## Verification\n\nchecks\n");
    text
}

/// `cargo xtask verify` positive control: every planted violation fails with its
/// reason; good, non-done, out-of-scope and exempt plans pass; stale exemptions fail.
pub(crate) fn pc_self_test() -> Result<(), String> {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let root = std::env::temp_dir().join(format!(
        "xtask-plan-hygiene-{}-{nanos}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let result = pc_in_dir(&root);
    let _ = fs::remove_dir_all(&root);
    result
}

fn pc_in_dir(root: &Path) -> Result<(), String> {
    // `"id"` key, `[[entry]] # comment`, value comments, and a non-entry table.
    const TICKETS: &str = "# header\n[[entry]] # first\n\"id\" = 1 # one\ntype = \"story\"\n\n[[entry]]\nid = \"2\" # two\n\n[other]\nid = 99\n";
    const NEW: Option<&str> = Some("2026-12-01");
    let write = |epic: &str, relative: &str, text: &str| -> Result<(), String> {
        let dir = root.join(epic);
        fs::create_dir_all(&dir)
            .map_err(|error| format!("cannot create {}: {error}", dir.display()))?;
        let path = dir.join(relative);
        fs::write(&path, text).map_err(|error| format!("cannot write {}: {error}", path.display()))
    };
    let s = "epic-sample";
    let o = "epic-other";
    let n = "epic-nolist";
    write(s, "tickets.toml", TICKETS)?;
    write(o, "tickets.toml", "[[entry]]\nid = 50\n")?;
    let plan = |ticket: &str, created: Option<&str>, triage: &str, result: Option<&str>| {
        fixture_plan(ticket, "done", created, triage, result)
    };
    let good = plan("'1'", NEW, "- kept", Some("passed"));

    // Passing controls.
    write(s, "story-good-plan.md", &good)?;
    write(
        s,
        "story-quoted-id-plan.md",
        &fixture_plan("\"2\"", "'done'", NEW, "- kept", Some("passed")),
    )?;
    write(
        s,
        "story-wip-plan.md",
        &fixture_plan("'77'", "in-progress", NEW, "", None),
    )?;
    write(
        s,
        "story-old-plan.md",
        &plan("'1'", Some("2026-11-21"), "", None),
    )?;
    write(
        s,
        "story-annotated-plan.md",
        &good.replace(
            "## Review Triage Log",
            "## Review Triage Log (patch pass, 2026-10-25)",
        ),
    )?;
    // Planted violations.
    write(
        s,
        "story-unbound-plan.md",
        &plan("'99'", NEW, "- kept", Some("passed")),
    )?;
    write(
        o,
        "story-crossepic-plan.md",
        &plan("'1'", NEW, "- kept", Some("passed")),
    )?; // id 1 exists only in epic-sample
    write(
        s,
        "story-triage-plan.md",
        &plan("'1'", NEW, "", Some("passed")),
    )?;
    write(s, "story-nores-plan.md", &plan("'1'", NEW, "- kept", None))?;
    write(
        s,
        "story-emptyres-plan.md",
        &plan("'1'", NEW, "- kept", Some("")),
    )?;
    write(
        s,
        "story-boundary-plan.md",
        &plan("'1'", Some(RULE_FROM), "", Some("passed")),
    )?;
    write(
        s,
        "story-nocreated-plan.md",
        &plan("'1'", None, "- kept", Some("passed")),
    )?;
    write(
        s,
        "story-blankcreated-plan.md",
        &plan("'1'", Some(""), "- kept", Some("passed")),
    )?;
    write(
        s,
        "story-nocreated-unbound-plan.md",
        &plan("'99'", None, "", None),
    )?;
    write(
        s,
        "story-fenced-plan.md",
        &good.replace(
            "## Auto Run Result\n\npassed\n\n",
            "```\n## Auto Run Result\n\npassed\n```\n\n",
        ),
    )?;
    write(
        s,
        "story-prefix-plan.md",
        &good.replace("## Review Triage Log", "## Review Triage Logs"),
    )?;
    write(
        "epic-sample",
        "story-noopen-plan.md",
        "# plan\nticket: '1'\nstatus: done\n",
    )?;
    write(
        s,
        "story-noclose-plan.md",
        "---\ntitle: 'x'\n\n## Intent\n\nticket: '1'\nstatus: done\n",
    )?;
    write(s, "story-nostatus-plan.md", "---\nticket: '1'\n---\n")?;
    write(n, "story-nolist-plan.md", &good)?;
    // Exemptions: suppress created/section reasons only, keyed by folder.
    write(s, "story-exempt-plan.md", &plan("'1'", NEW, "", None))?;
    write(
        s,
        "story-exempt-nocreated-plan.md",
        &plan("'1'", None, "", None),
    )?;
    write(
        s,
        "story-exempt-unbound-plan.md",
        &plan("'99'", NEW, "", None),
    )?;
    write(o, "story-exempt-plan.md", &plan("'50'", NEW, "", None))?;

    let exempt: &[(&str, &str)] = &[
        ("epic-sample/story-exempt-plan.md", "predates A25"),
        ("epic-sample/story-exempt-nocreated-plan.md", "no created"),
        ("epic-sample/story-exempt-unbound-plan.md", "predates A25"),
    ];
    let mut got = check(root, exempt, RULE_FROM)?;
    let v = |folder: &str, file: &str, reason: &str| {
        format!("plan record hygiene: {folder}/{file}: {reason}")
    };
    let unreadable: Vec<String> = got
        .iter()
        .filter(|x| x.contains("tickets.toml unreadable:"))
        .cloned()
        .collect();
    if unreadable.len() != 1 || !unreadable[0].starts_with(&v(n, "story-nolist-plan.md", "")) {
        return Err(format!(
            "plan hygiene controls: expected one unreadable tickets.toml violation, got {unreadable:?}"
        ));
    }
    got.retain(|x| !x.contains("tickets.toml unreadable:"));
    let mut want = vec![
        v(s, "story-unbound-plan.md", REASON_UNBOUND),
        v(o, "story-crossepic-plan.md", REASON_UNBOUND),
        v(s, "story-triage-plan.md", REASON_TRIAGE),
        v(s, "story-nores-plan.md", REASON_RESULT),
        v(s, "story-emptyres-plan.md", REASON_RESULT),
        v(s, "story-boundary-plan.md", REASON_TRIAGE),
        v(s, "story-nocreated-plan.md", REASON_CREATED),
        v(s, "story-blankcreated-plan.md", REASON_CREATED),
        v(s, "story-nocreated-unbound-plan.md", REASON_CREATED),
        v(s, "story-nocreated-unbound-plan.md", REASON_UNBOUND),
        v(s, "story-fenced-plan.md", REASON_RESULT),
        v(s, "story-prefix-plan.md", REASON_TRIAGE),
        v(s, "story-noopen-plan.md", REASON_FRONTMATTER),
        v(s, "story-noclose-plan.md", REASON_FRONTMATTER),
        v(s, "story-nostatus-plan.md", REASON_STATUS),
        // the exemption of the exempt-unbound plan hides no binding violation
        v(s, "story-exempt-unbound-plan.md", REASON_UNBOUND),
        // an exemption is keyed by folder
        v(o, "story-exempt-plan.md", REASON_TRIAGE),
        v(o, "story-exempt-plan.md", REASON_RESULT),
    ];
    got.sort();
    want.sort();
    if got != want {
        return Err(format!(
            "plan hygiene controls: expected exactly {want:?}, got {got:?}"
        ));
    }

    // Repairing the exempt plans leaves nothing to suppress: all three are stale
    // (the exempt-unbound plan still has its binding violation, which no exemption hides).
    write(s, "story-exempt-plan.md", &good)?;
    write(s, "story-exempt-nocreated-plan.md", &good)?;
    write(
        s,
        "story-exempt-unbound-plan.md",
        &plan("'99'", NEW, "- kept", Some("passed")),
    )?;
    let stale = check(root, exempt, RULE_FROM)?;
    for (key, _) in exempt {
        if !stale
            .iter()
            .any(|x| x.contains(&format!("{key}: stale exemption")))
        {
            return Err(format!(
                "plan hygiene controls: stale exemption {key} was not reported: {stale:?}"
            ));
        }
    }
    Ok(())
}
