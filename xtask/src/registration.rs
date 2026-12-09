//! `cargo xtask verify` check for e2e spec registration (retrospective action A3).
//!
//! Three sets of spec names must agree:
//!
//! 1. the real top-level `e2e/*.spec.ts` files;
//! 2. the registry of `e2e/playwright.config.ts`: the entries of the GLOBAL
//!    `testMatch` array (the first `testMatch` before `projects:`), read after
//!    stripping `//` and `/* */` comments, with `"`, `'` and backtick literals.
//!    The project-level `testMatch` / `testIgnore` lists only order the runs
//!    (`sharing-defaults` and `data-processing-approval` run after the rest and
//!    are also in the global list), so they register nothing; their entries
//!    only count for the "entry without a file" direction;
//! 3. the spec inventory of the root `README.md`: the paragraph from the line
//!    containing "The configured suite has" to the next markdown heading outside
//!    a code fence. An ENTRY is (a) a backticked `name.spec.ts` in the lead-in
//!    (the lines before the first list line) or (b) the backticked name a list
//!    line STARTS with (an `e2e/` prefix is ignored). A name that only occurs
//!    inside another entry's description is not an entry, so list lines must not
//!    wrap a description onto a line that starts with a spec name.
//!
//! The inventory's own count (`The configured suite has N spec files`) must equal
//! the number of spec files; a stale count is a violation too.
//!
//! A spec missing from a source, and an entry of a source with no file, are
//! each reported per source with a stable message that names the spec.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

const CONFIG_PATH: &str = "e2e/playwright.config.ts";
const README_PATH: &str = "README.md";
const E2E_DIR: &str = "e2e";
const SPEC_SUFFIX: &str = ".spec.ts";
/// First line of the README spec inventory.
const INVENTORY_START: &str = "The configured suite has";

const SOURCE_CONFIG: &str = "playwright.config.ts testMatch";
const SOURCE_README: &str = "README spec inventory";

/// The three name sets, already extracted.
struct Sets {
    files: BTreeSet<String>,
    config: BTreeSet<String>,
    /// Names in project-level lists of the config (ordering only).
    config_projects: BTreeSet<String>,
    readme: BTreeSet<String>,
}

/// `cargo xtask verify` entry: the real tree registers every spec.
pub(crate) fn run_check() -> Result<(), String> {
    let root = Path::new(".");
    let files = spec_files(&root.join(E2E_DIR))?;
    let config = read(root, CONFIG_PATH)?;
    let readme = read(root, README_PATH)?;
    let violations = check(&files, &config, &readme)?;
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

/// Names of the top-level `*.spec.ts` files of a directory.
fn spec_files(dir: &Path) -> Result<BTreeSet<String>, String> {
    let entries =
        fs::read_dir(dir).map_err(|error| format!("cannot read {}: {error}", dir.display()))?;
    let mut names = BTreeSet::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read {}: {error}", dir.display()))?;
        let is_file = entry.file_type().is_ok_and(|kind| kind.is_file());
        if let (true, Some(name)) = (is_file, entry.file_name().to_str()) {
            if name.ends_with(SPEC_SUFFIX) {
                names.insert(name.to_owned());
            }
        }
    }
    Ok(names)
}

/// Violations of the three-way comparison; `Err` when a source cannot be parsed.
fn check(files: &BTreeSet<String>, config: &str, readme: &str) -> Result<Vec<String>, String> {
    let (global, projects) = config_names(config)?;
    let sets = Sets {
        files: files.clone(),
        config: global,
        config_projects: projects,
        readme: readme_names(readme)?,
    };
    let mut violations = Vec::new();
    let stated = readme_count(readme)?;
    if stated != sets.files.len() {
        violations.push(format!(
            "e2e spec registration: the {SOURCE_README} states {stated} spec files but e2e has {}",
            sets.files.len()
        ));
    }
    for name in &sets.files {
        if !sets.config.contains(name) {
            violations.push(format!(
                "e2e spec registration: {name} is not in {SOURCE_CONFIG}"
            ));
        }
        if !sets.readme.contains(name) {
            violations.push(format!(
                "e2e spec registration: {name} is not in the {SOURCE_README}"
            ));
        }
    }
    let config_entries = sets.config.iter().chain(&sets.config_projects);
    for name in config_entries.collect::<BTreeSet<_>>() {
        if !sets.files.contains(name) {
            violations.push(format!(
                "e2e spec registration: {name} is in {SOURCE_CONFIG} but e2e/{name} does not exist"
            ));
        }
    }
    for name in &sets.readme {
        if !sets.files.contains(name) {
            violations.push(format!(
                "e2e spec registration: {name} is in the {SOURCE_README} but e2e/{name} does not exist"
            ));
        }
    }
    Ok(violations)
}

/// `(global testMatch entries, project-level spec names)` of a Playwright config.
fn config_names(config: &str) -> Result<(BTreeSet<String>, BTreeSet<String>), String> {
    let code = strip_comments(config);
    let projects_at = code
        .find("projects:")
        .ok_or_else(|| format!("{CONFIG_PATH}: no `projects:` list"))?;
    let (global_part, project_part) = code.split_at(projects_at);
    let key = global_part
        .find("testMatch:")
        .ok_or_else(|| format!("{CONFIG_PATH}: no global `testMatch:` before `projects:`"))?;
    let after = &global_part[key..];
    let open = after
        .find('[')
        .ok_or_else(|| format!("{CONFIG_PATH}: global `testMatch` is not an array"))?;
    let close = after[open..]
        .find(']')
        .ok_or_else(|| format!("{CONFIG_PATH}: global `testMatch` array is not closed"))?;
    let global = spec_literals(&after[open..open + close]);
    if global.is_empty() {
        return Err(format!("{CONFIG_PATH}: global `testMatch` lists no spec"));
    }
    Ok((global, spec_literals(project_part)))
}

/// `text` without `//` and `/* */` comments; string literals (`"`, `'`, backtick) are kept.
fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('/', Some('/')) => {
                while chars.peek().is_some_and(|next| *next != '\n') {
                    chars.next();
                }
            }
            ('/', Some('*')) => {
                chars.next();
                let mut previous = ' ';
                for next in chars.by_ref() {
                    if previous == '*' && next == '/' {
                        break;
                    }
                    previous = next;
                }
                out.push(' ');
            }
            ('"' | '\'' | '`', _) => {
                out.push(c);
                while let Some(next) = chars.next() {
                    out.push(next);
                    if next == '\\' {
                        out.extend(chars.next());
                    } else if next == c {
                        break;
                    }
                }
            }
            _ => out.push(c),
        }
    }
    out
}

/// Contents of the string literals (`"`, `'`, backtick) that name a spec file.
fn spec_literals(text: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if matches!(c, '"' | '\'' | '`') {
            let mut literal = String::new();
            while let Some(next) = chars.next() {
                if next == '\\' {
                    chars.next();
                } else if next == c {
                    break;
                } else {
                    literal.push(next);
                }
            }
            if literal.ends_with(SPEC_SUFFIX) && bare_name(&literal) {
                names.insert(literal);
            }
        }
    }
    names
}

/// Spec names that are entries of the README inventory (see the module comment).
fn readme_names(readme: &str) -> Result<BTreeSet<String>, String> {
    let from = readme
        .lines()
        .position(|line| line.contains(INVENTORY_START))
        .ok_or_else(|| {
            format!(
                "{README_PATH}: no line containing `{INVENTORY_START}` starts the spec inventory"
            )
        })?;
    let spec_name = |span: &str| -> Option<String> {
        let name = span.strip_prefix("e2e/").unwrap_or(span);
        (name.ends_with(SPEC_SUFFIX) && bare_name(name)).then(|| name.to_owned())
    };
    let mut names = BTreeSet::new();
    let mut fenced = false;
    let mut in_lead_in = true;
    for line in readme.lines().skip(from) {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        if line.starts_with('#') {
            break;
        }
        let spans = line.split('`').skip(1).step_by(2);
        let first_at_start = line
            .strip_prefix('`')
            .and_then(|rest| rest.split('`').next())
            .and_then(spec_name);
        if first_at_start.is_some() {
            in_lead_in = false;
        }
        if in_lead_in {
            names.extend(spans.filter_map(spec_name));
        } else {
            names.extend(first_at_start);
        }
    }
    Ok(names)
}

/// The `N` of `The configured suite has N spec files`.
fn readme_count(readme: &str) -> Result<usize, String> {
    let line = readme
        .lines()
        .find(|line| line.contains(INVENTORY_START))
        .ok_or_else(|| format!("{README_PATH}: no line containing `{INVENTORY_START}`"))?;
    let after = line.split(INVENTORY_START).nth(1).unwrap_or_default();
    after
        .split_whitespace()
        .next()
        .and_then(|word| word.parse().ok())
        .ok_or_else(|| format!("{README_PATH}: `{INVENTORY_START}` is not followed by a count"))
}

/// A file name without a path, glob or placeholder.
fn bare_name(name: &str) -> bool {
    name.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

// ---------------------------------------------------------------------------
// Positive control: in-memory fixtures
// ---------------------------------------------------------------------------

fn fixture_config(global: &[&str], sharing: &[&str]) -> String {
    let quote = |names: &[&str]| {
        names
            .iter()
            .map(|name| format!("\"{name}\""))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "export default defineConfig({{\n  testDir: \".\",\n  testMatch: [{}],\n  // \"commented.spec.ts\" registers nothing\n  projects: [\n    {{ name: \"existing\", testIgnore: [{}] }},\n    {{ name: \"later\", testMatch: [{}] }},\n  ],\n  use: {{ baseURL: \"http://app:8080\" }},\n}});\n",
        quote(global),
        quote(sharing),
        quote(sharing)
    )
}

fn fixture_readme(names: &[&str], count: usize) -> String {
    let entries = names
        .iter()
        .map(|name| format!("`{name}` (what it covers),"))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "# Title\n\nRun `e2e/outside.spec.ts` alone.\n\n### Section\n\nThe configured suite has {} spec files, including\n{entries}\n\n```bash\nnpx playwright test e2e/fenced.spec.ts\n```\n\n### Next\n\n`after-heading.spec.ts` is out of the inventory.\n",
        count
    )
}

/// `cargo xtask verify` positive control: planted omissions and extras fail.
pub(crate) fn pc_self_test() -> Result<(), String> {
    let all = ["a.spec.ts", "b.spec.ts", "c.spec.ts"];
    let without_b = ["a.spec.ts", "c.spec.ts"];
    let run = |files: &[&str], config: &[&str], readme: &[&str]| {
        check(
            &files_of(files),
            &fixture_config(config, &["c.spec.ts"]),
            &fixture_readme(readme, files.len()),
        )
    };
    let expect = |label: &str, got: Vec<String>, wanted: String| -> Result<(), String> {
        if got == [wanted.clone()] {
            Ok(())
        } else {
            Err(format!("{label}: expected exactly `{wanted}`, got {got:?}"))
        }
    };

    let clean = run(&all, &all, &all)?;
    if !clean.is_empty() {
        return Err(format!("a matching trio must pass, got {clean:?}"));
    }
    expect(
        "spec omitted from the config",
        run(&all, &without_b, &all)?,
        format!("e2e spec registration: b.spec.ts is not in {SOURCE_CONFIG}"),
    )?;
    expect(
        "spec omitted from the README",
        run(&all, &all, &without_b)?,
        format!("e2e spec registration: b.spec.ts is not in the {SOURCE_README}"),
    )?;
    expect(
        "config entry without a file",
        run(&without_b, &all, &without_b)?,
        format!(
            "e2e spec registration: b.spec.ts is in {SOURCE_CONFIG} but e2e/b.spec.ts does not exist"
        ),
    )?;
    expect(
        "README entry without a file",
        run(&without_b, &without_b, &all)?,
        format!(
            "e2e spec registration: b.spec.ts is in the {SOURCE_README} but e2e/b.spec.ts does not exist"
        ),
    )?;
    let both = run(&all, &without_b, &without_b)?;
    if both.len() != 2 {
        return Err(format!("a spec absent from both registries: {both:?}"));
    }
    // A project-level entry registers nothing: absent from the global list it still fails.
    expect(
        "project-level list as registry",
        check(
            &files_of(&all),
            &fixture_config(&without_b, &["b.spec.ts"]),
            &fixture_readme(&all, 3),
        )?,
        format!("e2e spec registration: b.spec.ts is not in {SOURCE_CONFIG}"),
    )?;
    expect(
        "stale README count",
        check(
            &files_of(&all),
            &fixture_config(&all, &["c.spec.ts"]),
            &fixture_readme(&all, 2),
        )?,
        format!("e2e spec registration: the {SOURCE_README} states 2 spec files but e2e has 3"),
    )?;
    // README names before the inventory, in a code fence and after its end never register.
    let inventory = readme_names(&fixture_readme(&all, 3))?;
    if inventory != files_of(&all) {
        return Err(format!(
            "README text outside the inventory counted: {inventory:?}"
        ));
    }
    // A name only mentioned inside another entry's description is not an entry.
    let mention = fixture_readme(&without_b, 2).replace(
        "`a.spec.ts` (what it covers)",
        "`a.spec.ts` (covers what `b.spec.ts` also touches)",
    );
    expect(
        "name only inside another entry's description",
        check(
            &files_of(&all),
            &fixture_config(&all, &["c.spec.ts"]),
            &mention.replace("has 2", "has 3"),
        )?,
        format!("e2e spec registration: b.spec.ts is not in the {SOURCE_README}"),
    )?;
    // Names in the lead-in (before the first list line) are entries.
    let lead_in = "The configured suite has 2 spec files, including the browser-only `d.spec.ts`,\n`e.spec.ts` (x),\n";
    if readme_names(lead_in)? != files_of(&["d.spec.ts", "e.spec.ts"]) {
        return Err("lead-in names must be entries".to_owned());
    }
    pc_config_comments(&all)?;
    pc_real_reader()
}

/// Comments register nothing; `"`, `'` and backtick literals all register.
fn pc_config_comments(all: &[&str; 3]) -> Result<(), String> {
    let config = "export default defineConfig({\n  testMatch: [\"a.spec.ts\", /* \"b.spec.ts\", */ 'c.spec.ts', `d.spec.ts`,\n    // \"e.spec.ts\",\n  ],\n  projects: [],\n  use: { baseURL: \"http://app:8080\" },\n});\n";
    let (global, _) = config_names(config)?;
    if global != files_of(&["a.spec.ts", "c.spec.ts", "d.spec.ts"]) {
        return Err(format!("comments or quote styles misread: {global:?}"));
    }
    // The commented b.spec.ts must be reported as unregistered.
    let violations = check(&files_of(all), config, &fixture_readme(all, 3))?;
    let wanted = format!("e2e spec registration: b.spec.ts is not in {SOURCE_CONFIG}");
    if !violations.contains(&wanted) {
        return Err(format!("a commented-out entry registered: {violations:?}"));
    }
    Ok(())
}

/// Controls through the real directory reader over a temporary spec directory.
fn pc_real_reader() -> Result<(), String> {
    let all = ["a.spec.ts", "b.spec.ts", "c.spec.ts"];
    let without_b = ["a.spec.ts", "c.spec.ts"];
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let dir =
        std::env::temp_dir().join(format!("xtask-registration-{}-{nanos}", std::process::id()));
    let outcome = (|| -> Result<(), String> {
        fs::create_dir_all(dir.join("nested")).map_err(|error| error.to_string())?;
        for name in all
            .iter()
            .copied()
            .chain(["support.ts", "nested/d.spec.ts"])
        {
            fs::write(dir.join(name), "").map_err(|error| error.to_string())?;
        }
        let run = |config: &[&str], readme: &[&str]| {
            let files = spec_files(&dir)?;
            check(
                &files,
                &fixture_config(config, &["c.spec.ts"]),
                &fixture_readme(readme, files.len()),
            )
        };
        let in_config = format!("e2e spec registration: b.spec.ts is not in {SOURCE_CONFIG}");
        let in_readme = format!("e2e spec registration: b.spec.ts is not in the {SOURCE_README}");
        if !run(&all, &all)?.is_empty() {
            return Err("real reader: a matching directory must pass".to_owned());
        }
        if run(&without_b, &all)? != [in_config.clone()] {
            return Err("real reader: a spec absent from the config only".to_owned());
        }
        if run(&all, &without_b)? != [in_readme.clone()] {
            return Err("real reader: a spec absent from the README only".to_owned());
        }
        // The file alone disappears while both registries still list it.
        fs::remove_file(dir.join("b.spec.ts")).map_err(|error| error.to_string())?;
        let gone = [
            format!("e2e spec registration: b.spec.ts is in {SOURCE_CONFIG} but e2e/b.spec.ts does not exist"),
            format!("e2e spec registration: b.spec.ts is in the {SOURCE_README} but e2e/b.spec.ts does not exist"),
        ];
        let got = {
            let files = spec_files(&dir)?;
            check(
                &files,
                &fixture_config(&all, &["c.spec.ts"]),
                &fixture_readme(&all, 2),
            )?
        };
        if got != gone {
            return Err(format!(
                "real reader: a removed file with both registrations: {got:?}"
            ));
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&dir);
    outcome
}

fn files_of(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}
