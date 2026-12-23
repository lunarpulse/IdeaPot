//! `cargo xtask experience-check [--self-test]` — static checks of the
//! experience contract over the web product module tree.
//!
//! Every non-test module reachable from lib.rs is checked, except the closed
//! `PRESERVED_LEGACY` list. Rules are reported as `path:line RULE excerpt`:
//!
//! * C1 DESIGN classes only; C2 no dynamic classes; C3 DESIGN component
//!   references use declared tokens; C4 token values equal DESIGN.md;
//!   C5 every DESIGN token is declared; C6 no previous-generation CSS.
//! * T1 no literal child text; T2 no literal text-bearing props; T3 no
//!   phrase-like expression literals; T4 no surface codes in web literals;
//!   T5 no surface codes in server sentence literals.
//! * M1 machine text never appears inside rsx; M2 it is never imported.
//!   Catalogs, machine text, and server-only code receive T4 only; eval
//!   arguments are exempt from T3, not T4. Missing preserved names are LEGACY.
//! * R1 a refusal is its code, never the server's message text: outside
//!   `crates/web/src/refusal.rs`, web production code neither builds an error
//!   from a sentence (`ServerFnError::new(`) nor binds or matches the
//!   `message` of a `ServerFnError::ServerError`.
//! * L1 the locale vocabulary appears only in the locale files; L2 those web
//!   files declare no server function (the locale never reaches one).
//! * N1 every named component of EXPERIENCE.md (the first column of the
//!   `## Component Patterns` table — the contract names exactly 19) is a
//!   `data-component` literal (or `data_component` prop value) of a scoped
//!   item; N2 the keys of `export const NAMED_COMPONENT_SCREENS = { … }` in
//!   `e2e/support.ts` are exactly those names, so the e2e opens every named
//!   component on the screen that uses it.
//!
//! `--self-test` runs the same checkers over planted fixtures and demands
//! exactly the planted (rule, line) pairs, so a checker that cannot fail is
//! caught (`cargo xtask verify` runs it as a positive control).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use proc_macro2::{Delimiter, Spacing, TokenStream, TokenTree};
use quote::ToTokens;

const DESIGN_PATH: &str =
    "_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md";
const EXPERIENCE_PATH: &str =
    "_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md";
/// The e2e helper module that maps each named component to its screen (N2).
const NAMED_SCREENS_PATH: &str = "e2e/support.ts";
const NAMED_SCREENS: &str = "NAMED_COMPONENT_SCREENS";
/// EXPERIENCE Component Patterns: "아래 19개가 유일한 명명 컴포넌트다".
const NAMED_COMPONENTS: usize = 19;
const CSS_PATH: &str = "style/tailwind.css";
const WEB_SRC: &str = "crates/web/src";
const SERVER_SRC: &str = "crates/server/src";

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Checks {
    /// T1–T4 and C1, C2.
    Both,
    /// T4 only (catalogs, machine text, and server-only items).
    SurfaceCodes,
}

impl Checks {
    fn text(self) -> bool {
        matches!(self, Checks::Both)
    }
    fn classes(self) -> bool {
        matches!(self, Checks::Both)
    }
}

struct LegacyEntry {
    path: &'static str,
    /// `None`: preserve this directory; `Some`: preserve only these items.
    items: Option<&'static [&'static str]>,
}

const WEB_ROOT: &str = "crates/web/src/lib.rs";
const PRESERVED_LEGACY: &[LegacyEntry] = &[
    LegacyEntry {
        path: "crates/web/src/components",
        items: None,
    },
    LegacyEntry {
        path: "crates/web/src/routes.rs",
        items: Some(&["ChromeModal"]),
    },
];
const CATALOG_FILES: &[&str] = &[
    "crates/web/src/i18n/en.rs",
    "crates/web/src/i18n/ko.rs",
    "crates/web/src/i18n/refusal_en.rs",
    "crates/web/src/i18n/refusal_ko.rs",
];
/// The one web module that builds and reads the refusal error (R1).
const REFUSAL_HELPER: &str = "crates/web/src/refusal.rs";
const MACHINE_TEXT: &str = "crates/web/src/machine_text.rs";
const SERVER_SENTENCE_ROOTS: &[&str] = &[
    "crates/application/src",
    "crates/domain/src",
    "crates/server/src",
    "crates/adapters/src",
    "crates/wire/src",
    "crates/kernel/src",
];

/// Locale vocabulary: only the locale files may name it (L1).
const LOCALE_TOKENS: &[&str] = &["UiLocale", "LOCALE_COOKIE", "LOCALE_PATH", "request_locale"];
const WEB_LOCALE_FILES: &[&str] = &[
    "i18n.rs",
    "i18n/en.rs",
    "i18n/ko.rs",
    "app.rs",
    "locale_switch.rs",
    "locale_ssr_tests.rs",
    "a11y_shell_keyflow_tests.rs",
    "test_support.rs",
    "ssr_pipeline_tests.rs",
    "topic_screen_tests.rs",
];
const SERVER_LOCALE_FILES: &[&str] = &["locale.rs", "auth.rs", "lib.rs"];

/// Attributes and props that carry user-visible text (T2): no letters allowed.
const TEXT_NAMES: &[&str] = &[
    "aria-label",
    "aria-description",
    "aria-roledescription",
    "aria-valuetext",
    "aria-placeholder",
    "title",
    "placeholder",
    "alt",
    "label",
    "text",
    "reason",
    "hint",
    "error",
    "heading",
    "description",
    "busy_label",
    "blocked_reason",
];
/// Attributes and props whose values are identifiers, URLs or booleans.
const PLAIN_NAMES: &[&str] = &[
    "class",
    "id",
    "key",
    "r#for",
    "r#type",
    "name",
    "autocomplete",
    "method",
    "action",
    "role",
    "href",
    "rel",
    "lang",
    "tabindex",
    "inputmode",
    "aria-labelledby",
    "aria-describedby",
    "aria-controls",
    "aria-current",
    "aria-live",
    "aria-hidden",
    "aria-expanded",
    "aria-invalid",
    "aria-busy",
    "aria-disabled",
    "aria-modal",
    "aria-atomic",
    "to",
];

#[derive(Debug, Clone, PartialEq, Eq)]
struct Hit {
    path: String,
    line: usize,
    rule: &'static str,
    text: String,
}

impl Hit {
    fn new(path: &str, line: usize, rule: &'static str, text: &str) -> Self {
        Self {
            path: path.to_owned(),
            line,
            rule,
            text: text.chars().take(60).collect(),
        }
    }
}

pub(crate) fn usage() -> &'static str {
    "experience-check [--self-test]"
}

/// `cargo xtask experience-check [--self-test]`.
pub(crate) fn cmd_experience_check(args: &[String]) -> i32 {
    match args {
        [] => match check_workspace() {
            Ok(report) => report.print_and_status(),
            Err(error) => {
                eprintln!("experience-check: {error}");
                1
            }
        },
        [flag] if flag == "--self-test" => match self_test() {
            Ok(summary) => {
                println!("experience-check self-test: {summary}");
                0
            }
            Err(error) => {
                eprintln!("experience-check self-test FAILED: {error}");
                1
            }
        },
        other => {
            eprintln!("experience-check: unknown arguments {other:?}");
            eprintln!("usage: cargo xtask {}", usage());
            1
        }
    }
}

/// `cargo xtask verify` entry: the real tree has no violation.
pub(crate) fn run_checks() -> Result<(), String> {
    let report = check_workspace()?;
    if report.hits.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} violations in {} scoped items (run `cargo xtask experience-check`)",
            report.hits.len(),
            report.scoped_items
        ))
    }
}

/// `cargo xtask verify` positive control: the checkers find planted violations.
pub(crate) fn pc_self_test() -> Result<(), String> {
    self_test().map(|_| ())
}

struct Report {
    hits: Vec<Hit>,
    scoped_items: usize,
}

impl Report {
    fn print_and_status(&self) -> i32 {
        for hit in &self.hits {
            println!("{}:{} {} {}", hit.path, hit.line, hit.rule, hit.text);
        }
        println!(
            "{} violations in {} scoped items",
            self.hits.len(),
            self.scoped_items
        );
        i32::from(!self.hits.is_empty())
    }
}

fn read(root: &Path, relative: &str) -> Result<String, String> {
    let path = root.join(relative);
    fs::read_to_string(&path).map_err(|error| format!("cannot read {}: {error}", path.display()))
}

/// Everything the checks read, relative to a workspace root. The real run and
/// the self-test's temporary workspace go through the same entry.
struct Config<'a> {
    design: &'a str,
    css: &'a str,
    web_root: &'a str,
    machine_text: &'a str,
    preserved: &'a [LegacyEntry],
    server_roots: &'a [&'a str],
    locale_roots: &'a [LocaleRoot],
    experience: &'a str,
    named_screens: &'a str,
    /// How many named components the experience contract lists.
    named_components: usize,
}

fn check_workspace() -> Result<Report, String> {
    check_workspace_at(
        Path::new("."),
        &Config {
            design: DESIGN_PATH,
            css: CSS_PATH,
            web_root: WEB_ROOT,
            machine_text: MACHINE_TEXT,
            preserved: PRESERVED_LEGACY,
            server_roots: SERVER_SENTENCE_ROOTS,
            locale_roots: LOCALE_ROOTS,
            experience: EXPERIENCE_PATH,
            named_screens: NAMED_SCREENS_PATH,
            named_components: NAMED_COMPONENTS,
        },
    )
}

fn check_workspace_at(root: &Path, config: &Config<'_>) -> Result<Report, String> {
    let design = read(root, config.design)?;
    let css = read(root, config.css)?;
    let experience = read(root, config.experience)?;
    let named = named_components(&experience, config.named_components)
        .map_err(|error| format!("{}: {error}", config.experience))?;
    let stylesheet = check_stylesheet(config.css, &css, config.design, &design)?;
    let mut hits = stylesheet.hits;
    let mut scoped_items = 0;
    let mut components = BTreeSet::new();
    for entry in config.preserved {
        let path = root.join(entry.path);
        if !path.exists() {
            hits.push(Hit::new(
                entry.path,
                1,
                "LEGACY",
                "preserved path not found",
            ));
        } else if let Some(names) = entry.items {
            let source = read(root, entry.path)?;
            let file = syn::parse_file(&source).map_err(|error| error.to_string())?;
            for name in names {
                if !file
                    .items
                    .iter()
                    .any(|item| item_name(item).as_deref() == Some(name))
                {
                    hits.push(Hit::new(entry.path, 1, "LEGACY", name));
                }
            }
        }
    }
    let canonical_root = fs::canonicalize(root).map_err(|error| error.to_string())?;
    ModuleWalk {
        root: &canonical_root,
        preserved: config.preserved,
        machine_text: config.machine_text,
        classes: &stylesheet.classes,
        components: &mut components,
        hits: &mut hits,
        count: &mut scoped_items,
        parsed: BTreeMap::new(),
        visited: BTreeSet::new(),
    }
    .file(
        ModuleContext::new(&canonical_root, Path::new(config.web_root), true)?,
        Checks::Both,
    )?;
    hits.extend(check_server_sentences(root, config.server_roots)?);
    hits.extend(check_component_use(config.experience, &named, &components));
    let support = read(root, config.named_screens)?;
    hits.extend(check_named_screens(config.named_screens, &support, &named)?);
    hits.extend(check_locale_isolation(root, config.locale_roots)?);
    hits.sort_by(|a, b| (&a.path, a.line, a.rule).cmp(&(&b.path, b.line, b.rule)));
    Ok(Report { hits, scoped_items })
}

/// Shared state while following Rust's out-of-line and inline module layout.
struct ModuleWalk<'a> {
    root: &'a Path,
    preserved: &'a [LegacyEntry],
    machine_text: &'a str,
    classes: &'a BTreeSet<String>,
    components: &'a mut BTreeSet<String>,
    hits: &'a mut Vec<Hit>,
    count: &'a mut usize,
    parsed: BTreeMap<PathBuf, syn::File>,
    visited: BTreeSet<(ModuleContext, Checks)>,
}

impl ModuleWalk<'_> {
    fn file(&mut self, context: ModuleContext, inherited: Checks) -> Result<(), String> {
        let key = (context, inherited);
        if self.visited.contains(&key) {
            return Ok(());
        }
        let context = &key.0;
        let relative = context
            .file
            .strip_prefix(self.root)
            .map_err(|error| format!("{}: {error}", context.file.display()))?;
        let path = relative
            .to_str()
            .ok_or_else(|| format!("{}: non-UTF-8 module path", relative.display()))?;
        if self
            .preserved
            .iter()
            .any(|entry| entry.items.is_none() && Path::new(path).starts_with(entry.path))
        {
            return Ok(());
        }
        if !self.parsed.contains_key(&context.file) {
            let source = read(self.root, path)?;
            let file = syn::parse_file(&source).map_err(|error| format!("{path}: {error}"))?;
            self.parsed.insert(context.file.clone(), file);
        }
        let file = &self.parsed[&context.file];
        if is_test_item(&file.attrs) {
            return Ok(());
        }
        let omitted = self
            .preserved
            .iter()
            .find(|entry| entry.path == path)
            .and_then(|entry| entry.items);
        let checks = if CATALOG_FILES.contains(&path)
            || path == self.machine_text
            || server_only(&file.attrs)
        {
            Checks::SurfaceCodes
        } else {
            inherited
        };
        let (found, checked) = check_source_items(
            path,
            &file.items,
            omitted,
            checks,
            self.classes,
            self.components,
        );
        self.hits.extend(found);
        *self.count += checked;
        let mut modules = Vec::new();
        Self::items(
            self.root,
            &file.items,
            &context.directory,
            &context.path_directory,
            checks,
            &mut modules,
        )?;
        self.visited.insert(key);
        for (context, checks) in modules {
            self.file(context, checks)?;
        }
        Ok(())
    }

    fn items(
        root: &Path,
        items: &[syn::Item],
        directory: &Path,
        path_directory: &Path,
        inherited: Checks,
        edges: &mut Vec<(ModuleContext, Checks)>,
    ) -> Result<(), String> {
        for item in items {
            let syn::Item::Mod(module) = item else {
                continue;
            };
            if is_test_item(&module.attrs) {
                continue;
            }
            let checks = if server_only(&module.attrs) {
                Checks::SurfaceCodes
            } else {
                inherited
            };
            let explicit = module_path(module);
            if let Some((_, inner)) = &module.content {
                let child = explicit.map_or_else(
                    || directory.join(module.ident.to_string()),
                    |path| path_directory.join(path),
                );
                Self::items(root, inner, &child, &child, checks, edges)?;
            } else {
                let context = module_file(root, directory, path_directory, module, explicit)?;
                edges.push((context, checks));
            }
        }
        Ok(())
    }
}

fn check_server_sentences(root: &Path, roots: &[&str]) -> Result<Vec<Hit>, String> {
    let canonical_root = fs::canonicalize(root).map_err(|error| error.to_string())?;
    let root = canonical_root.as_path();
    let mut paths = Vec::new();
    let mut pending = Vec::new();
    for directory in roots {
        let source_root = root.join(directory);
        let bin_root = source_root.join("bin");
        let first = paths.len();
        rust_files(&source_root, &mut paths)?;
        for path in &paths[first..] {
            let crate_root = path.parent() == Some(source_root.as_path())
                && path
                    .file_name()
                    .is_some_and(|name| name == "lib.rs" || name == "main.rs");
            let binary_root = path.parent() == Some(bin_root.as_path())
                || (path.file_name().is_some_and(|name| name == "main.rs")
                    && path.parent().and_then(Path::parent) == Some(bin_root.as_path()));
            if crate_root || binary_root {
                pending.push((ModuleContext::new(root, path, true)?, false));
            }
        }
    }
    let testkit = root.join("crates/application/src/testkit");
    let mut sources = BTreeMap::new();
    for path in paths {
        let path = fs::canonicalize(path).map_err(|error| error.to_string())?;
        if path.starts_with(&testkit) || sources.contains_key(&path) {
            continue;
        }
        let source = fs::read_to_string(&path).map_err(|error| error.to_string())?;
        let file =
            syn::parse_file(&source).map_err(|error| format!("{}: {error}", path.display()))?;
        sources.insert(path, file);
    }
    let mut visited = BTreeSet::new();
    let mut reached = BTreeMap::<PathBuf, u8>::new();
    while let Some((context, inherited_test)) = pending.pop() {
        if context.file.starts_with(&testkit) {
            continue;
        }
        if !sources.contains_key(&context.file) {
            let source = fs::read_to_string(&context.file).map_err(|error| error.to_string())?;
            let file = syn::parse_file(&source)
                .map_err(|error| format!("{}: {error}", context.file.display()))?;
            sources.insert(context.file.clone(), file);
        }
        let file = &sources[&context.file];
        let test_only = inherited_test || is_test_item(&file.attrs);
        let key = (context, test_only);
        if visited.contains(&key) {
            continue;
        }
        let context = &key.0;
        *reached.entry(context.file.clone()).or_default() |= if test_only { 2 } else { 1 };
        let mut modules = Vec::new();
        server_module_edges(
            root,
            &file.items,
            &context.directory,
            &context.path_directory,
            test_only,
            &mut modules,
        )?;
        visited.insert(key);
        pending.extend(modules);
    }
    // Unreferenced files retain their literal scan, without inventing a module
    // inclusion (and therefore directory ownership) they do not actually have.
    let mut hits = Vec::new();
    for (path, file) in sources {
        if reached.get(&path) == Some(&2) || is_test_item(&file.attrs) {
            continue;
        }
        let relative = path.strip_prefix(root).map_err(|error| error.to_string())?;
        let (found, _) = check_source_items(
            &relative.to_string_lossy(),
            &file.items,
            None,
            Checks::SurfaceCodes,
            &BTreeSet::new(),
            &mut BTreeSet::new(),
        );
        hits.extend(
            found
                .into_iter()
                .filter(|hit| hit.rule == "T4")
                .map(|mut hit| {
                    hit.rule = "T5";
                    hit
                }),
        );
    }
    Ok(hits)
}

fn server_module_edges(
    root: &Path,
    items: &[syn::Item],
    directory: &Path,
    path_directory: &Path,
    inherited_test: bool,
    edges: &mut Vec<(ModuleContext, bool)>,
) -> Result<(), String> {
    for item in items {
        let syn::Item::Mod(module) = item else {
            continue;
        };
        let test_only = inherited_test || is_test_item(&module.attrs);
        let explicit = module_path(module);
        if let Some((_, inner)) = &module.content {
            let child = explicit.map_or_else(
                || directory.join(module.ident.to_string()),
                |path| path_directory.join(path),
            );
            server_module_edges(root, inner, &child, &child, test_only, edges)?;
        } else {
            let path = module_file(root, directory, path_directory, module, explicit)?;
            edges.push((path, test_only));
        }
    }
    Ok(())
}

fn module_path(module: &syn::ItemMod) -> Option<String> {
    module.attrs.iter().find_map(|attr| {
        if !attr.path().is_ident("path") {
            return None;
        }
        let syn::Meta::NameValue(meta) = &attr.meta else {
            return None;
        };
        let syn::Expr::Lit(expr) = &meta.value else {
            return None;
        };
        let syn::Lit::Str(path) = &expr.lit else {
            return None;
        };
        Some(path.value())
    })
}

/// One inclusion of a source file. Canonical identity shares the AST, while
/// the inclusion's directories retain Rust's ordinary vs #[path] ownership.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct ModuleContext {
    file: PathBuf,
    directory: PathBuf,
    path_directory: PathBuf,
}

impl ModuleContext {
    fn new(root: &Path, path: &Path, owns_directory: bool) -> Result<Self, String> {
        let source = root.join(path);
        let file =
            fs::canonicalize(&source).map_err(|error| format!("{}: {error}", source.display()))?;
        let parent = source.parent().ok_or("module source has no parent")?;
        let path_directory = fs::canonicalize(parent).map_err(|error| error.to_string())?;
        let directory = if owns_directory || source.file_name().is_some_and(|name| name == "mod.rs")
        {
            path_directory.clone()
        } else {
            path_directory.join(source.file_stem().ok_or("module source has no file stem")?)
        };
        Ok(Self {
            file,
            directory,
            path_directory,
        })
    }
}

/// Explicit file paths own their source directory, just like mod.rs. Ordinary
/// flat files own a same-named child directory, including non-root lib/main.rs.
fn module_file(
    root: &Path,
    directory: &Path,
    path_directory: &Path,
    module: &syn::ItemMod,
    explicit: Option<String>,
) -> Result<ModuleContext, String> {
    let owns_directory = explicit.is_some();
    let path = if let Some(path) = explicit {
        path_directory.join(path)
    } else {
        let flat = directory.join(format!("{}.rs", module.ident));
        if root.join(&flat).exists() {
            flat
        } else {
            directory.join(module.ident.to_string()).join("mod.rs")
        }
    };
    ModuleContext::new(root, &path, owns_directory)
}

// ---------------------------------------------------------------------------
// Stylesheet and DESIGN.md (C3, C4, C5; the class set for C1)
// ---------------------------------------------------------------------------

struct Stylesheet {
    hits: Vec<Hit>,
    classes: BTreeSet<String>,
}

/// `--ds-*` name -> (value, line) from DESIGN.md frontmatter.
fn parse_design_tokens(markdown: &str) -> Result<BTreeMap<String, (String, usize)>, String> {
    let mut lines = markdown.lines().enumerate();
    match lines.next() {
        Some((_, first)) if first.trim_end() == "---" => {}
        _ => return Err("DESIGN.md has no frontmatter".into()),
    }
    let unquote = |text: &str| -> String {
        let text = text.trim();
        for quote in ['"', '\''] {
            if let Some(inner) = text
                .strip_prefix(quote)
                .and_then(|rest| rest.strip_suffix(quote))
            {
                return inner.to_owned();
            }
        }
        text.to_owned()
    };
    let mut tokens = BTreeMap::new();
    let mut section = String::new();
    let mut group = String::new();
    for (index, raw) in lines {
        if raw.trim_end() == "---" {
            return Ok(tokens);
        }
        let line = index + 1;
        let indent = raw.len() - raw.trim_start().len();
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        // `'1': 4px` keys are single-quoted; a value may hold further colons
        // only inside quotes, so the first separator after the key is the split.
        let (key, value) = match trimmed.strip_prefix('\'') {
            Some(rest) => match rest.split_once("':") {
                Some((inner, value)) => (inner.to_owned(), value.trim().to_owned()),
                None => continue,
            },
            None => match trimmed.split_once(':') {
                Some((key, value)) => (unquote(key), value.trim().to_owned()),
                None => continue,
            },
        };
        match indent {
            0 => {
                section = key;
                group.clear();
            }
            2 if section == "typography" && value.is_empty() => group = key,
            2 => {
                let name = match section.as_str() {
                    "colors" => format!("--ds-color-{key}"),
                    "spacing" => format!("--ds-space-{key}"),
                    "rounded" => format!("--ds-radius-{key}"),
                    _ => continue,
                };
                tokens.insert(name, (unquote(&value), line));
            }
            4 if section == "typography" => {
                let property = match key.as_str() {
                    "fontFamily" => "family",
                    "fontSize" => "size",
                    "fontWeight" => "weight",
                    "lineHeight" => "line-height",
                    _ => continue,
                };
                tokens.insert(
                    format!("--ds-type-{group}-{property}"),
                    (unquote(&value), line),
                );
            }
            _ => {}
        }
    }
    Err("DESIGN.md frontmatter is not closed".into())
}

/// The text between `/* @name begin */` and `/* @name end */`, with its first
/// line number and byte offset.
fn marked_block<'a>(css: &'a str, name: &str) -> Result<(&'a str, usize, usize), String> {
    let begin = format!("/* @{name} begin */");
    let end = format!("/* @{name} end */");
    let mut start = None;
    let mut stop = None;
    css_comments(css, |range| {
        if start.is_none() && css[range.clone()] == begin {
            start = Some(range.end);
        } else if start.is_some() && stop.is_none() && css[range.clone()] == end {
            stop = Some(range.start);
        }
    });
    let start = start.ok_or_else(|| format!("stylesheet lacks `{begin}`"))?;
    let stop = stop.ok_or_else(|| format!("stylesheet lacks `{end}`"))?;
    let first_line = css[..start].matches('\n').count() + 1;
    Ok((&css[start..stop], first_line, start))
}

/// Visit actual CSS comments, not lookalikes in strings or escaped delimiters.
fn css_comments(text: &str, mut visit: impl FnMut(std::ops::Range<usize>)) {
    let bytes = text.as_bytes();
    let mut index = 0;
    let mut quote = None;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'\\' {
            index += 2;
            continue;
        }
        if let Some(delimiter) = quote {
            if byte == delimiter {
                quote = None;
            }
        } else if matches!(byte, b'\'' | b'"') {
            quote = Some(byte);
        } else if bytes[index..].starts_with(b"/*") {
            let start = index;
            index += 2;
            while index < bytes.len() && !bytes[index..].starts_with(b"*/") {
                index += 1;
            }
            index = (index + 2).min(bytes.len());
            visit(start..index);
            continue;
        }
        index += 1;
    }
}

/// Preserve byte offsets and line breaks, including UTF-8 comments.
fn blank_css_comments(text: &str) -> String {
    let mut bytes = text.as_bytes().to_vec();
    css_comments(text, |range| {
        for byte in &mut bytes[range] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    });
    String::from_utf8(bytes).expect("blanking entire comments preserves UTF-8")
}

/// Visit every custom-property declaration, independent of line layout.
/// Quotes and parenthesized values may contain delimiters, not declarations.
fn css_declarations(
    text: &str,
    first_line: usize,
    mut visit: impl FnMut(&str, &str, usize, usize),
) {
    let bytes = text.as_bytes();
    let mut index = 0;
    let mut line = first_line;
    let mut quote = None;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'\n' {
            line += 1;
        }
        if byte == b'\\' {
            if bytes.get(index + 1) == Some(&b'\n') {
                line += 1;
            }
            index += 2;
            continue;
        }
        if let Some(delimiter) = quote {
            if byte == delimiter {
                quote = None;
            }
            index += 1;
            continue;
        }
        if matches!(byte, b'\'' | b'"') {
            quote = Some(byte);
            index += 1;
            continue;
        }
        let start = index == 0
            || bytes[index - 1].is_ascii_whitespace()
            || matches!(bytes[index - 1], b'{' | b';');
        if !start || !bytes[index..].starts_with(b"--") {
            index += 1;
            continue;
        }
        let mut name_end = index + 2;
        while bytes
            .get(name_end)
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        {
            name_end += 1;
        }
        let mut colon = name_end;
        while bytes.get(colon).is_some_and(u8::is_ascii_whitespace) {
            colon += 1;
        }
        if bytes.get(colon) != Some(&b':') {
            index = name_end;
            continue;
        }
        let mut end = colon + 1;
        let mut depth = 0usize;
        let mut value_quote = None;
        while let Some(&byte) = bytes.get(end) {
            if byte == b'\\' {
                end = (end + 2).min(bytes.len());
                continue;
            }
            if let Some(delimiter) = value_quote {
                if byte == delimiter {
                    value_quote = None;
                }
            } else {
                match byte {
                    b'\'' | b'"' => value_quote = Some(byte),
                    b'(' => depth += 1,
                    b')' => depth = depth.saturating_sub(1),
                    b';' | b'}' if depth == 0 => break,
                    _ => {}
                }
            }
            end += 1;
        }
        visit(
            &text[index..name_end],
            text[colon + 1..end].trim(),
            line,
            index,
        );
        line += bytes[index..end]
            .iter()
            .filter(|byte| **byte == b'\n')
            .count();
        index = end;
    }
}

fn check_stylesheet(
    css_path: &str,
    css: &str,
    design_path: &str,
    design_md: &str,
) -> Result<Stylesheet, String> {
    let design = parse_design_tokens(design_md)?;
    let (token_block, token_line, token_start) = marked_block(css, "design-tokens")?;
    let (component_block, component_line, component_start) =
        marked_block(css, "design-components")?;
    let mut hits = Vec::new();

    let mut declared = BTreeSet::new();
    css_declarations(
        &blank_css_comments(token_block),
        token_line,
        |name, value, line, _| {
            declared.insert(name.to_owned());
            match design.get(name) {
                Some((expected, _)) if expected.eq_ignore_ascii_case(value) => {}
                Some((expected, _)) => hits.push(Hit::new(
                    css_path,
                    line,
                    "C4",
                    &format!("{name}: {value} != DESIGN {expected}"),
                )),
                None => hits.push(Hit::new(
                    css_path,
                    line,
                    "C4",
                    &format!("{name} is not in DESIGN"),
                )),
            }
        },
    );
    for (name, (_, line)) in &design {
        if !declared.contains(name) {
            hits.push(Hit::new(
                design_path,
                *line,
                "C5",
                &format!("{name} is not declared"),
            ));
        }
    }

    let components = blank_css_comments(component_block);
    for (offset, raw) in components.lines().enumerate() {
        let mut rest = raw;
        while let Some(at) = rest.find("var(") {
            let after = &rest[at + 4..];
            let name: String = after
                .chars()
                .take_while(|c| *c != ',' && *c != ')')
                .collect();
            let name = name.trim();
            if !name.starts_with("--ds-") || !declared.contains(name) {
                hits.push(Hit::new(css_path, component_line + offset, "C3", name));
            }
            rest = after;
        }
    }
    let clean = blank_css_comments(css);
    let token_range = token_start..token_start + token_block.len();
    let component_range = component_start..component_start + component_block.len();
    css_declarations(&clean, 1, |name, _, line, offset| {
        if !token_range.contains(&offset) || !name.starts_with("--ds-") {
            hits.push(Hit::new(css_path, line, "C6", name));
        }
    });
    for (offset, raw) in clean.lines().enumerate() {
        let line = offset + 1;
        if raw.contains("@theme") {
            hits.push(Hit::new(css_path, line, "C6", raw));
        }
        let mut rest = raw;
        while let Some(at) = rest.find("var(") {
            let after = &rest[at + 4..];
            let end = after.find([',', ')']).unwrap_or(after.len());
            let name = after[..end].trim();
            if !name.starts_with("--ds-") || !declared.contains(name) {
                hits.push(Hit::new(css_path, line, "C6", name));
            }
            rest = after;
        }
    }
    css_selectors(&clean, 1, |selector, line, start, end| {
        if !component_range.contains(&start) || !component_range.contains(&end) {
            let mut has_class = false;
            css_classes(selector, |_| has_class = true);
            if has_class {
                hits.push(Hit::new(css_path, line, "C6", selector));
            }
        }
    });

    let mut classes = BTreeSet::new();
    css_selectors(&components, component_line, |selector, _, _, _| {
        css_classes(selector, |name| {
            classes.insert(name.to_owned());
        });
    });
    Ok(Stylesheet { hits, classes })
}

/// Structural selector bounds, ignoring delimiters in strings and escapes.
fn css_selectors(text: &str, first_line: usize, mut visit: impl FnMut(&str, usize, usize, usize)) {
    let bytes = text.as_bytes();
    let mut index = 0;
    let mut start = 0;
    let mut line = first_line;
    let mut quote = None;
    let mut depth = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'\n' {
            line += 1;
        }
        if byte == b'\\' {
            if bytes.get(index + 1) == Some(&b'\n') {
                line += 1;
            }
            index += 2;
            continue;
        }
        if let Some(delimiter) = quote {
            if byte == delimiter {
                quote = None;
            }
        } else {
            match byte {
                b'\'' | b'"' => quote = Some(byte),
                b'(' | b'[' => depth += 1,
                b')' | b']' => depth = depth.saturating_sub(1),
                b'{' if depth == 0 => {
                    let raw = &text[start..index];
                    let selector_start = start + raw.len() - raw.trim_start().len();
                    visit(raw.trim(), line, selector_start, index);
                    start = index + 1;
                }
                b'}' | b';' if depth == 0 => start = index + 1,
                _ => {}
            }
        }
        index += 1;
    }
}

fn css_classes(selector: &str, mut visit: impl FnMut(&str)) {
    if selector.trim_start().starts_with('@') {
        return;
    }
    let bytes = selector.as_bytes();
    let mut index = 0;
    let mut quote = None;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'\\' {
            index += 2;
            continue;
        }
        if let Some(delimiter) = quote {
            if byte == delimiter {
                quote = None;
            }
        } else if matches!(byte, b'\'' | b'"') {
            quote = Some(byte);
        } else if byte == b'.'
            && bytes.get(index + 1).is_some_and(|byte| {
                byte.is_ascii_alphabetic() || matches!(byte, b'-' | b'_' | b'\\') || *byte >= 0x80
            })
        {
            let start = index + 1;
            index = start;
            while let Some(&byte) = bytes.get(index) {
                if byte == b'\\' {
                    index = (index + 2).min(bytes.len());
                } else if byte.is_ascii_alphanumeric()
                    || matches!(byte, b'-' | b'_')
                    || byte >= 0x80
                {
                    index += 1;
                } else {
                    break;
                }
            }
            visit(&selector[start..index]);
            continue;
        }
        index += 1;
    }
}

// ---------------------------------------------------------------------------
// Rust sources (C1, C2, T1–T4)
// ---------------------------------------------------------------------------

/// A test occurrence in an OR does not make the item test-only.
fn is_test_item(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("cfg")
            && attr
                .parse_args::<syn::Meta>()
                .is_ok_and(|meta| !cfg_without_test_can_be(&meta, true))
    })
}

/// Whether a cfg can have `value` with test=false; other predicates remain
/// unknown, so uncertainty never excludes production code.
fn cfg_without_test_can_be(meta: &syn::Meta, value: bool) -> bool {
    match meta {
        syn::Meta::Path(path) if path.is_ident("test") => !value,
        syn::Meta::List(list) if list.path.is_ident("not") => list
            .parse_args::<syn::Meta>()
            .map_or(true, |inner| cfg_without_test_can_be(&inner, !value)),
        syn::Meta::List(list) if list.path.is_ident("all") || list.path.is_ident("any") => {
            let Ok(inner) = list.parse_args_with(
                syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated,
            ) else {
                return true;
            };
            if list.path.is_ident("all") == value {
                inner
                    .iter()
                    .all(|meta| cfg_without_test_can_be(meta, value))
            } else {
                inner
                    .iter()
                    .any(|meta| cfg_without_test_can_be(meta, value))
            }
        }
        _ => true,
    }
}

fn scan_idents(stream: TokenStream, visit: &mut dyn FnMut(&str)) {
    for tree in stream {
        match tree {
            TokenTree::Ident(ident) => visit(&ident.to_string()),
            TokenTree::Group(group) => scan_idents(group.stream(), visit),
            _ => {}
        }
    }
}

fn item_attrs(item: &syn::Item) -> &[syn::Attribute] {
    match item {
        syn::Item::Fn(item) => &item.attrs,
        syn::Item::Struct(item) => &item.attrs,
        syn::Item::Enum(item) => &item.attrs,
        syn::Item::Const(item) => &item.attrs,
        syn::Item::Static(item) => &item.attrs,
        syn::Item::Impl(item) => &item.attrs,
        syn::Item::Mod(item) => &item.attrs,
        syn::Item::Use(item) => &item.attrs,
        syn::Item::Type(item) => &item.attrs,
        syn::Item::Trait(item) => &item.attrs,
        syn::Item::Macro(item) => &item.attrs,
        _ => &[],
    }
}

fn item_name(item: &syn::Item) -> Option<String> {
    Some(match item {
        syn::Item::Fn(item) => item.sig.ident.to_string(),
        syn::Item::Struct(item) => item.ident.to_string(),
        syn::Item::Enum(item) => item.ident.to_string(),
        syn::Item::Const(item) => item.ident.to_string(),
        syn::Item::Static(item) => item.ident.to_string(),
        syn::Item::Type(item) => item.ident.to_string(),
        syn::Item::Trait(item) => item.ident.to_string(),
        syn::Item::Impl(item) => match item.self_ty.as_ref() {
            syn::Type::Path(path) => path.path.segments.last()?.ident.to_string(),
            _ => return None,
        },
        _ => return None,
    })
}

/// Non-test items of a file, descending into inline production modules (a
/// `mod` is never a way out of the scope). `use` and out-of-line `mod`
/// declarations carry no text.
fn production_items<'a>(items: &'a [syn::Item], out: &mut Vec<&'a syn::Item>) {
    for item in items {
        if is_test_item(item_attrs(item)) {
            continue;
        }
        match item {
            syn::Item::Mod(module) => {
                if let Some((_, inner)) = &module.content {
                    production_items(inner, out);
                }
            }
            syn::Item::Use(_) => {}
            other => out.push(other),
        }
    }
}

/// Check every production item except explicitly preserved legacy names.
fn check_source(
    path: &str,
    source: &str,
    preserved: Option<&[&str]>,
    checks: Checks,
    classes: &BTreeSet<String>,
    components: &mut BTreeSet<String>,
) -> Result<(Vec<Hit>, usize), String> {
    let file = syn::parse_file(source).map_err(|error| format!("{path}: {error}"))?;
    Ok(check_source_items(
        path,
        &file.items,
        preserved,
        checks,
        classes,
        components,
    ))
}

fn check_source_items(
    path: &str,
    items: &[syn::Item],
    preserved: Option<&[&str]>,
    checks: Checks,
    classes: &BTreeSet<String>,
    components: &mut BTreeSet<String>,
) -> (Vec<Hit>, usize) {
    let mut hits = Vec::new();
    let mut walker = Walker {
        path,
        checks,
        classes,
        hits: &mut hits,
        components,
        in_rsx: false,
        in_eval: false,
    };
    let count = walker.items(items, preserved);
    (hits, count)
}

struct Walker<'a> {
    path: &'a str,
    checks: Checks,
    classes: &'a BTreeSet<String>,
    hits: &'a mut Vec<Hit>,
    /// Named component markers seen (N1): `data-component` / `data_component`.
    components: &'a mut BTreeSet<String>,
    in_rsx: bool,
    in_eval: bool,
}

fn server_only(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path()
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "server")
            || server_cfg(&attr.meta)
    })
}

fn server_cfg(meta: &syn::Meta) -> bool {
    let syn::Meta::List(list) = meta else {
        return false;
    };
    if !list.path.is_ident("cfg") {
        return false;
    }
    let Ok(syn::Meta::NameValue(value)) = list.parse_args() else {
        return false;
    };
    value.path.is_ident("feature")
        && matches!(&value.value,
        syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(feature), .. })
            if feature.value() == "server")
}

/// A string literal's value (normal and raw strings); `None` for other literals.
fn string_value(literal: &proc_macro2::Literal) -> Option<String> {
    syn::parse_str::<syn::LitStr>(&literal.to_string())
        .ok()
        .map(|lit| lit.value())
}

/// `text` without its `{…}` interpolations.
fn without_braces(text: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    for ch in text.chars() {
        match ch {
            '{' => depth += 1,
            '}' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out
}

fn has_letters(text: &str) -> bool {
    without_braces(text).chars().any(char::is_alphabetic)
}

fn identifier_shaped(text: &str) -> bool {
    text.chars().all(|c| {
        c.is_ascii_lowercase()
            || c.is_ascii_digit()
            || matches!(
                c,
                '_' | '.' | '/' | ':' | '#' | '?' | '=' | '&' | '{' | '}' | '(' | ')' | '-'
            )
    })
}

fn surface_code(text: &str) -> bool {
    let bytes = text.as_bytes();
    (0..bytes.len().saturating_sub(3)).any(|start| {
        let digits = &bytes[start + 2..];
        let number = match (digits.first(), digits.get(1)) {
            (Some(a), Some(b)) if a.is_ascii_digit() && b.is_ascii_digit() => {
                u32::from(a - b'0') * 10 + u32::from(b - b'0')
            }
            _ => return false,
        };
        let word_before =
            start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_');
        let word_after = bytes
            .get(start + 4)
            .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_');
        bytes[start] == b'S'
            && bytes[start + 1] == b'-'
            && (1..=12).contains(&number)
            && !word_before
            && !word_after
    })
}

fn is_single_colon(trees: &[TokenTree], index: usize) -> bool {
    let Some(TokenTree::Punct(punct)) = trees.get(index) else {
        return false;
    };
    if punct.as_char() != ':' || punct.spacing() == Spacing::Joint {
        return false;
    }
    !matches!(
        index.checked_sub(1).and_then(|before| trees.get(before)),
        Some(TokenTree::Punct(previous)) if previous.as_char() == ':' && previous.spacing() == Spacing::Joint
    )
}

fn is_rsx_call(trees: &[TokenTree], index: usize) -> bool {
    matches!(&trees[index], TokenTree::Ident(ident) if ident == "rsx")
        && matches!(trees.get(index + 1), Some(TokenTree::Punct(bang)) if bang.as_char() == '!')
        && matches!(trees.get(index + 2), Some(TokenTree::Group(_)))
}

fn is_attribute(trees: &[TokenTree], index: usize) -> bool {
    matches!(&trees[index], TokenTree::Punct(hash) if hash.as_char() == '#')
        && matches!(
            trees.get(index + 1),
            Some(TokenTree::Group(group)) if group.delimiter() == Delimiter::Bracket
        )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Inside the braces of an `rsx!` element: literals are child text.
    Child,
    /// Any other expression position.
    Expr,
}

impl Walker<'_> {
    fn line_of(literal: &proc_macro2::Literal) -> usize {
        literal.span().start().line
    }

    fn items(&mut self, items: &[syn::Item], preserved: Option<&[&str]>) -> usize {
        let mut count = 0;
        for item in items {
            if is_test_item(item_attrs(item)) {
                continue;
            }
            if item_name(item)
                .as_deref()
                .is_some_and(|name| preserved.is_some_and(|names| names.contains(&name)))
            {
                continue;
            }
            let previous = self.checks;
            if server_only(item_attrs(item)) {
                self.checks = Checks::SurfaceCodes;
            }
            match item {
                syn::Item::Mod(module) => {
                    if let Some((_, inner)) = &module.content {
                        count += self.items(inner, preserved);
                    }
                }
                syn::Item::Use(item) => {
                    scan_idents(item.to_token_stream(), &mut |ident| {
                        if ident == "machine_text" && !self.path.ends_with("/machine_text.rs") {
                            self.hits.push(Hit::new(
                                self.path,
                                item.use_token.span.start().line,
                                "M2",
                                ident,
                            ));
                        }
                    });
                }
                _ => {
                    count += 1;
                    self.walk_expr(item.to_token_stream());
                }
            }
            self.checks = previous;
        }
        count
    }

    fn push(&mut self, literal: &proc_macro2::Literal, rule: &'static str, text: &str) {
        self.hits
            .push(Hit::new(self.path, Self::line_of(literal), rule, text));
    }

    fn walk_expr(&mut self, stream: TokenStream) {
        self.walk(stream, Mode::Expr);
    }

    fn walk_rsx(&mut self, stream: TokenStream) {
        if !self.in_rsx {
            self.machine_tokens(stream.clone());
        }
        let previous = self.in_rsx;
        let previous_eval = self.in_eval;
        self.in_eval = false;
        self.in_rsx = true;
        self.walk(stream, Mode::Child);
        self.in_rsx = previous;
        self.in_eval = previous_eval;
    }

    fn machine_tokens(&mut self, stream: TokenStream) {
        for tree in stream {
            match tree {
                TokenTree::Ident(ident) if ident == "machine_text" => {
                    self.hits.push(Hit::new(
                        self.path,
                        ident.span().start().line,
                        "M1",
                        "machine_text",
                    ));
                }
                TokenTree::Group(group) => self.machine_tokens(group.stream()),
                _ => {}
            }
        }
    }

    /// R1 at `index`: a server function error made from a sentence, or the
    /// `message` of a server error bound, matched or built.
    fn refusal_tokens(&mut self, trees: &[TokenTree], index: usize) {
        let TokenTree::Ident(ident) = &trees[index] else {
            return;
        };
        let line = ident.span().start().line;
        let colon = |at: usize| matches!(trees.get(at), Some(TokenTree::Punct(punct)) if punct.as_char() == ':');
        if ident == "ServerFnError"
            && colon(index + 1)
            && colon(index + 2)
            && matches!(trees.get(index + 3), Some(TokenTree::Ident(name)) if name == "new")
        {
            // Called, or handed over as a function value (`map_err(ServerFnError::new)`).
            self.hits
                .push(Hit::new(self.path, line, "R1", "ServerFnError::new"));
        }
        if ident == "ServerError" {
            if let Some(TokenTree::Group(group)) = trees.get(index + 1) {
                if group.delimiter() == Delimiter::Brace {
                    let mut lines = Vec::new();
                    ident_lines(group.stream(), "message", &mut lines);
                    for line in lines {
                        self.hits
                            .push(Hit::new(self.path, line, "R1", "ServerError message"));
                    }
                }
            }
        }
    }

    fn walk(&mut self, stream: TokenStream, mode: Mode) {
        let trees: Vec<TokenTree> = stream.into_iter().collect();
        let mut index = 0;
        while index < trees.len() {
            if self.path != REFUSAL_HELPER {
                self.refusal_tokens(&trees, index);
            }
            if let TokenTree::Ident(keyword) = &trees[index] {
                if keyword == "use" {
                    let end = trees[index..].iter().position(|tree|
                        matches!(tree, TokenTree::Punct(punct) if punct.as_char() == ';'))
                        .map_or(trees.len(), |offset| index + offset);
                    let mut machine_import = false;
                    scan_idents(trees[index..end].iter().cloned().collect(), &mut |ident| {
                        machine_import |= ident == "machine_text";
                    });
                    if machine_import {
                        self.hits.push(Hit::new(
                            self.path,
                            keyword.span().start().line,
                            "M2",
                            "machine_text",
                        ));
                    }
                }
            }
            if is_attribute(&trees, index) {
                if let TokenTree::Group(group) = &trees[index + 1] {
                    if syn::parse2::<syn::Meta>(group.stream()).is_ok_and(|meta| server_cfg(&meta))
                    {
                        let start = index + 2;
                        let end = trees[start..].iter().position(|tree|
                            matches!(tree, TokenTree::Punct(punct) if punct.as_char() == ';')
                            || matches!(tree, TokenTree::Group(group) if group.delimiter() == Delimiter::Brace))
                            .map_or(trees.len(), |offset| start + offset + 1);
                        let previous = self.checks;
                        self.checks = Checks::SurfaceCodes;
                        self.walk(trees[start..end].iter().cloned().collect(), mode);
                        self.checks = previous;
                        index = end;
                        continue;
                    }
                }
                index += 2;
                continue;
            }
            let document_eval = index >= 3
                && matches!(&trees[index - 3], TokenTree::Ident(ident) if ident == "document")
                && matches!(&trees[index - 2], TokenTree::Punct(punct) if punct.as_char() == ':')
                && matches!(&trees[index - 1], TokenTree::Punct(punct) if punct.as_char() == ':')
                && matches!(&trees[index], TokenTree::Ident(ident) if ident == "eval");
            if document_eval {
                if let Some(TokenTree::Group(group)) = trees.get(index + 1) {
                    let previous = self.in_eval;
                    self.in_eval = true;
                    self.walk_expr(group.stream());
                    self.in_eval = previous;
                    index += 2;
                    continue;
                }
            }
            if is_rsx_call(&trees, index) {
                if let TokenTree::Group(group) = &trees[index + 2] {
                    self.walk_rsx(group.stream());
                }
                index += 3;
                continue;
            }
            if mode == Mode::Child {
                if let Some((name, value_start)) = attribute_at(&trees, index) {
                    let end = attribute_end(&trees, value_start);
                    self.attribute_value(&name, &trees[value_start..end]);
                    index = end + 1;
                    continue;
                }
            }
            match &trees[index] {
                TokenTree::Literal(literal) => {
                    if let Some(text) = string_value(literal) {
                        self.surface_code_hit(literal, &text);
                        match mode {
                            Mode::Child if self.checks.text() && has_letters(&text) => {
                                self.push(literal, "T1", &text);
                            }
                            Mode::Expr
                                if self.checks.text()
                                    && !self.in_eval
                                    && has_letters(&text)
                                    && !identifier_shaped(&text) =>
                            {
                                self.push(literal, "T3", &text);
                            }
                            _ => {}
                        }
                    }
                }
                TokenTree::Group(group) => {
                    let inner = match (mode, group.delimiter()) {
                        (Mode::Child, Delimiter::Brace) => Mode::Child,
                        _ => Mode::Expr,
                    };
                    self.walk(group.stream(), inner);
                }
                _ => {}
            }
            index += 1;
        }
    }

    fn surface_code_hit(&mut self, literal: &proc_macro2::Literal, text: &str) {
        if surface_code(text) {
            self.push(literal, "T4", text);
        }
    }

    /// The literals of one `name: value` attribute or prop.
    fn attribute_value(&mut self, name: &str, value: &[TokenTree]) {
        let mut literals = Vec::new();
        collect_attribute_literals(value, &mut literals, self);
        for (literal, text) in literals {
            self.surface_code_hit(&literal, &text);
            if matches!(name, "data-component" | "data_component") && !text.contains('{') {
                self.components.insert(text.clone());
            }
            if name == "class" {
                if self.checks.classes() {
                    if text.contains('{') {
                        self.push(&literal, "C2", &text);
                    } else if text
                        .split_whitespace()
                        .any(|class| !self.classes.contains(class))
                    {
                        self.push(&literal, "C1", &text);
                    }
                }
                continue;
            }
            if !self.checks.text() {
                continue;
            }
            let violation = if TEXT_NAMES.contains(&name) {
                has_letters(&text)
            } else if PLAIN_NAMES.contains(&name) || name.starts_with("data-") {
                false
            } else {
                has_letters(&text) && !identifier_shaped(&text)
            };
            if violation {
                self.push(&literal, "T2", &text);
            }
        }
    }
}

/// The lines of every identifier `name` in `stream`, nested groups included.
fn ident_lines(stream: TokenStream, name: &str, lines: &mut Vec<usize>) {
    for tree in stream {
        match tree {
            TokenTree::Ident(ident) if ident == name => lines.push(ident.span().start().line),
            TokenTree::Group(group) => ident_lines(group.stream(), name, lines),
            _ => {}
        }
    }
}

/// `name: value…` at `index`: the attribute name and where its value starts.
fn attribute_at(trees: &[TokenTree], index: usize) -> Option<(String, usize)> {
    let name = match &trees[index] {
        TokenTree::Ident(ident) => ident.to_string(),
        TokenTree::Literal(literal) => string_value(literal)?,
        _ => return None,
    };
    is_single_colon(trees, index + 1).then_some((name, index + 2))
}

/// The index of the top-level `,` that ends the value starting at `start`
/// (or the end of the group).
fn attribute_end(trees: &[TokenTree], start: usize) -> usize {
    trees[start..]
        .iter()
        .position(|tree| matches!(tree, TokenTree::Punct(punct) if punct.as_char() == ','))
        .map_or(trees.len(), |offset| start + offset)
}

/// String literals of an attribute value, nested groups included; a nested
/// `rsx!` is walked as its own element tree.
fn collect_attribute_literals(
    trees: &[TokenTree],
    out: &mut Vec<(proc_macro2::Literal, String)>,
    walker: &mut Walker<'_>,
) {
    let mut index = 0;
    while index < trees.len() {
        if is_attribute(trees, index) {
            index += 2;
            continue;
        }
        if is_rsx_call(trees, index) {
            if let TokenTree::Group(group) = &trees[index + 2] {
                walker.walk_rsx(group.stream());
            }
            index += 3;
            continue;
        }
        match &trees[index] {
            TokenTree::Literal(literal) => {
                if let Some(text) = string_value(literal) {
                    out.push((literal.clone(), text));
                }
            }
            TokenTree::Group(group) => {
                let inner: Vec<TokenTree> = group.stream().into_iter().collect();
                collect_attribute_literals(&inner, out, walker);
            }
            _ => {}
        }
        index += 1;
    }
}

// ---------------------------------------------------------------------------
// Locale isolation (L1, L2)
// ---------------------------------------------------------------------------

fn rust_files(root: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries =
        fs::read_dir(root).map_err(|error| format!("cannot list {}: {error}", root.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out)?;
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
    Ok(())
}

/// One source tree the locale rules scan. `allowed` files (relative to `dir`)
/// may name the locale vocabulary; `widened` trees also reject locale/language
/// carried under other names (L3) unless the file is a code-language file.
struct LocaleRoot {
    dir: &'static str,
    allowed: &'static [&'static str],
    web: bool,
    widened: bool,
    code_language_files: &'static [&'static str],
}

const LOCALE_ROOTS: &[LocaleRoot] = &[
    LocaleRoot {
        dir: WEB_SRC,
        allowed: WEB_LOCALE_FILES,
        web: true,
        widened: false,
        code_language_files: &[],
    },
    LocaleRoot {
        dir: SERVER_SRC,
        allowed: SERVER_LOCALE_FILES,
        web: false,
        widened: true,
        code_language_files: &[],
    },
    LocaleRoot {
        dir: "crates/wire/src",
        allowed: &["locale.rs"],
        web: false,
        widened: true,
        code_language_files: &[],
    },
    LocaleRoot {
        dir: "crates/application/src",
        allowed: &[],
        web: false,
        widened: true,
        code_language_files: &["ports/render.rs"],
    },
    LocaleRoot {
        dir: "crates/domain/src",
        allowed: &[],
        web: false,
        widened: true,
        code_language_files: &[],
    },
    LocaleRoot {
        dir: "crates/kernel/src",
        allowed: &[],
        web: false,
        widened: true,
        code_language_files: &[],
    },
    LocaleRoot {
        dir: "crates/adapters/src",
        allowed: &[],
        web: false,
        widened: true,
        code_language_files: &["render.rs"],
    },
];

/// L3: identifiers that carry a display language to code that decides or builds
/// content (a locale parameter, field or variable under any spelling of it).
const LOCALE_NAMES: &[&str] = &[
    "locale",
    "ui_locale",
    "display_language",
    "accept_language",
    "language",
    "lang",
];

fn check_locale_isolation(root: &Path, roots: &[LocaleRoot]) -> Result<Vec<Hit>, String> {
    let mut hits = Vec::new();
    for tree in roots {
        let base = root.join(tree.dir);
        let mut files = Vec::new();
        rust_files(&base, &mut files)?;
        files.sort();
        for file in files {
            let relative = file
                .strip_prefix(&base)
                .map_err(|error| error.to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            let display = format!("{}/{relative}", tree.dir);
            let source = read(root, &display)?;
            hits.extend(locale_hits(
                &display,
                &source,
                tree.allowed.contains(&relative.as_str()),
                tree.web,
                tree.widened && !tree.code_language_files.contains(&relative.as_str()),
            )?);
        }
    }
    Ok(hits)
}

/// L1 (and L3 when `widened`) in a file that may not name the locale
/// vocabulary, L2 in a web locale file that declares a server function. Test
/// items are skipped; inline production modules are scanned.
fn locale_hits(
    path: &str,
    source: &str,
    locale_file: bool,
    web: bool,
    widened: bool,
) -> Result<Vec<Hit>, String> {
    let file = syn::parse_file(source).map_err(|error| format!("{path}: {error}"))?;
    let mut items = Vec::new();
    production_items(&file.items, &mut items);
    let mut hits = Vec::new();
    for item in items {
        if locale_file {
            if web && declares_server_function(item) {
                hits.push(Hit::new(
                    path,
                    first_line(item),
                    "L2",
                    "server function in a locale file",
                ));
            }
            continue;
        }
        let mut lines = Vec::new();
        locale_token_lines(item.to_token_stream(), widened, &mut lines);
        for (line, rule, token) in lines {
            hits.push(Hit::new(path, line, rule, &token));
        }
    }
    Ok(hits)
}

fn first_line(item: &syn::Item) -> usize {
    item.to_token_stream()
        .into_iter()
        .next()
        .map_or(1, |tree| tree.span().start().line)
}

fn declares_server_function(item: &syn::Item) -> bool {
    let attrs = item_attrs(item);
    attrs.iter().any(|attr| attr.path().is_ident("server"))
}

fn locale_token_lines(
    stream: TokenStream,
    widened: bool,
    out: &mut Vec<(usize, &'static str, String)>,
) {
    for tree in stream {
        match tree {
            TokenTree::Ident(ident) => {
                let name = ident.to_string();
                let line = ident.span().start().line;
                if LOCALE_TOKENS.contains(&name.as_str()) {
                    out.push((line, "L1", name));
                } else if widened && LOCALE_NAMES.contains(&name.as_str()) {
                    out.push((line, "L3", name));
                }
            }
            TokenTree::Literal(literal) => {
                if string_value(&literal).is_some_and(|text| text == "ip_locale") {
                    out.push((literal.span().start().line, "L1", "ip_locale".to_owned()));
                }
            }
            TokenTree::Group(group) => locale_token_lines(group.stream(), widened, out),
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Named components (N1, N2)
// ---------------------------------------------------------------------------

/// The named components of the experience contract with their lines: the
/// first column of the first table under `## Component Patterns`. A count
/// other than `expected` is an error, not a hit — the contract's list itself
/// changed and the e2e map and this rule must follow it.
fn named_components(markdown: &str, expected: usize) -> Result<Vec<(String, usize)>, String> {
    let mut in_section = false;
    let mut in_table = false;
    let mut names: Vec<(String, usize)> = Vec::new();
    for (index, raw) in markdown.lines().enumerate() {
        let line = raw.trim();
        if line.starts_with("## ") {
            if in_section {
                break;
            }
            in_section = line == "## Component Patterns";
            continue;
        }
        if !in_section {
            continue;
        }
        let Some(row) = line.strip_prefix('|') else {
            if in_table {
                break;
            }
            continue;
        };
        in_table = true;
        let cell = row
            .split('|')
            .next()
            .unwrap_or_default()
            .trim()
            .trim_matches('`');
        let separator = !cell.is_empty() && cell.chars().all(|c| matches!(c, '-' | ':' | ' '));
        if cell == "Component" || separator {
            continue;
        }
        if cell.is_empty() || !cell.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
            return Err(format!(
                "line {}: `{cell}` is not a component name",
                index + 1
            ));
        }
        if names.iter().any(|(name, _)| name == cell) {
            return Err(format!("line {}: `{cell}` is listed twice", index + 1));
        }
        names.push((cell.to_owned(), index + 1));
    }
    if !in_table {
        return Err("no `## Component Patterns` table".into());
    }
    if names.len() != expected {
        return Err(format!(
            "`## Component Patterns` lists {} components, expected {expected}",
            names.len()
        ));
    }
    Ok(names)
}

/// N1: a named component no scoped item marks with `data-component`.
fn check_component_use(path: &str, named: &[(String, usize)], used: &BTreeSet<String>) -> Vec<Hit> {
    named
        .iter()
        .filter(|(name, _)| !used.contains(name))
        .map(|(name, line)| Hit::new(path, *line, "N1", name))
        .collect()
}

/// N2: the keys of the e2e map differ from the named components. A missing
/// name is reported at the declaration, an unknown or repeated key at itself,
/// a missing declaration at line 1.
fn check_named_screens(
    path: &str,
    source: &str,
    named: &[(String, usize)],
) -> Result<Vec<Hit>, String> {
    let Some((line, keys)) =
        named_screen_keys(source).map_err(|error| format!("{path}: {error}"))?
    else {
        return Ok(vec![Hit::new(
            path,
            1,
            "N2",
            &format!("{NAMED_SCREENS} is not declared"),
        )]);
    };
    let mut hits = Vec::new();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for (key, key_line) in &keys {
        let known = named.iter().any(|(name, _)| name == key);
        if !seen.insert(key.as_str()) || !known {
            hits.push(Hit::new(path, *key_line, "N2", key));
        }
    }
    for (name, _) in named {
        if !seen.contains(name.as_str()) {
            hits.push(Hit::new(path, line, "N2", name));
        }
    }
    Ok(hits)
}

/// The declaration line of the e2e map and its keys, each with its line.
type ScreenKeys = (usize, Vec<(String, usize)>);

/// The declaration line and the keys (with their lines) of
/// `export const NAMED_COMPONENT_SCREENS = { … }`; `None` when not declared.
fn named_screen_keys(source: &str) -> Result<Option<ScreenKeys>, String> {
    let declaration = format!("export const {NAMED_SCREENS}");
    let Some(at) = source.find(&declaration) else {
        return Ok(None);
    };
    let line = source[..at].matches('\n').count() + 1;
    let rest = source[at + declaration.len()..]
        .trim_start()
        .strip_prefix('=')
        .map(str::trim_start)
        .filter(|rest| rest.starts_with('{'))
        .ok_or_else(|| {
            format!("line {line}: `{declaration}` is not `= {{ … }}` (an object literal)")
        })?;
    let open = source.len() - rest.len();
    let mut scanner = TsScanner {
        bytes: source.as_bytes(),
        pos: open + 1,
        line: source[..open].matches('\n').count() + 1,
    };
    let mut keys = Vec::new();
    loop {
        scanner.skip_trivia();
        let key_line = scanner.line;
        let key = match scanner.peek().ok_or_else(|| scanner.eof())? {
            b'}' => return Ok(Some((line, keys))),
            b'"' | b'\'' => String::from_utf8(scanner.string()?)
                .map_err(|error| format!("line {key_line}: {error}"))?,
            byte if byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'$') => {
                String::from_utf8_lossy(scanner.word()).into_owned()
            }
            other => {
                return Err(format!(
                    "line {key_line}: a {NAMED_SCREENS} key must be a literal name, found `{}`",
                    char::from(other)
                ))
            }
        };
        keys.push((key, key_line));
        scanner.skip_trivia();
        match scanner.peek() {
            Some(b':') => {
                scanner.bump();
            }
            // Method or shorthand property: the value starts here or is absent.
            Some(b'(' | b',' | b'}') => {}
            _ => return Err(format!("line {}: expected `:` after a key", scanner.line)),
        }
        match scanner.code(true)? {
            b',' => {
                scanner.bump();
            }
            b'}' => {}
            other => {
                return Err(format!(
                    "line {}: unbalanced `{}` in {NAMED_SCREENS}",
                    scanner.line,
                    char::from(other)
                ))
            }
        }
    }
}

/// Words after which a `/` starts a regular expression rather than dividing.
const REGEX_KEYWORDS: &[&[u8]] = &[
    b"return", b"typeof", b"case", b"in", b"of", b"new", b"delete", b"void", b"throw", b"await",
    b"yield",
];

/// Just enough of a TypeScript lexer to read the keys of one object literal:
/// strings, template literals, comments and regular expressions are skipped,
/// so a brace or comma inside them is not structure.
struct TsScanner<'a> {
    bytes: &'a [u8],
    pos: usize,
    line: usize,
}

impl<'a> TsScanner<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn peek_second(&self) -> Option<u8> {
        self.bytes.get(self.pos + 1).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.pos += 1;
        if byte == b'\n' {
            self.line += 1;
        }
        Some(byte)
    }

    fn eof(&self) -> String {
        format!(
            "{NAMED_SCREENS} ends before its object closes (line {})",
            self.line
        )
    }

    fn skip_trivia(&mut self) {
        loop {
            match (self.peek(), self.peek_second()) {
                (Some(byte), _) if byte.is_ascii_whitespace() => {
                    self.bump();
                }
                (Some(b'/'), Some(b'/')) => {
                    while self.peek().is_some_and(|byte| byte != b'\n') {
                        self.bump();
                    }
                }
                (Some(b'/'), Some(b'*')) => {
                    self.bump();
                    self.bump();
                    while !(self.peek() == Some(b'*') && self.peek_second() == Some(b'/')) {
                        if self.bump().is_none() {
                            return;
                        }
                    }
                    self.bump();
                    self.bump();
                }
                _ => return,
            }
        }
    }

    /// An identifier-like word (also a number) from the current byte.
    fn word(&mut self) -> &'a [u8] {
        let start = self.pos;
        while self.peek().is_some_and(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$') || byte >= 0x80
        }) {
            self.bump();
        }
        let bytes = self.bytes;
        &bytes[start..self.pos]
    }

    /// A quoted or template string from its opening quote; an escape keeps the
    /// escaped byte (enough for keys), a template's `${ … }` is skipped as code.
    fn string(&mut self) -> Result<Vec<u8>, String> {
        let quote = self.bump().ok_or_else(|| self.eof())?;
        let mut value = Vec::new();
        loop {
            let byte = self.bump().ok_or_else(|| self.eof())?;
            match byte {
                b'\\' => value.push(self.bump().ok_or_else(|| self.eof())?),
                b'$' if quote == b'`' && self.peek() == Some(b'{') => {
                    self.bump();
                    if self.code(false)? != b'}' {
                        return Err(format!(
                            "line {}: unbalanced template expression",
                            self.line
                        ));
                    }
                    self.bump();
                }
                b'\n' if quote != b'`' => {
                    return Err(format!("line {}: unterminated string", self.line - 1));
                }
                _ if byte == quote => return Ok(value),
                _ => value.push(byte),
            }
        }
    }

    /// A regular expression literal from its opening `/`, flags included.
    fn regex(&mut self) -> Result<(), String> {
        self.bump();
        let mut class = false;
        loop {
            match self.bump().ok_or_else(|| self.eof())? {
                b'\\' => {
                    self.bump();
                }
                b'[' => class = true,
                b']' => class = false,
                b'/' if !class => break,
                b'\n' => {
                    return Err(format!(
                        "line {}: unterminated regular expression",
                        self.line - 1
                    ))
                }
                _ => {}
            }
        }
        self.word();
        Ok(())
    }

    /// Skips code up to an unmatched closing bracket (or, with
    /// `stop_at_comma`, a top-level `,`) and returns it without consuming it.
    fn code(&mut self, stop_at_comma: bool) -> Result<u8, String> {
        let mut depth = 0usize;
        // The previous token ends an operand, so a `/` divides.
        let mut operand = false;
        loop {
            self.skip_trivia();
            let byte = self.peek().ok_or_else(|| self.eof())?;
            match byte {
                b'(' | b'[' | b'{' => {
                    depth += 1;
                    operand = false;
                    self.bump();
                }
                b')' | b']' | b'}' => {
                    if depth == 0 {
                        return Ok(byte);
                    }
                    depth -= 1;
                    operand = true;
                    self.bump();
                }
                b',' if depth == 0 && stop_at_comma => return Ok(byte),
                b'"' | b'\'' | b'`' => {
                    self.string()?;
                    operand = true;
                }
                b'/' if !operand => {
                    self.regex()?;
                    operand = true;
                }
                _ if byte.is_ascii_alphanumeric()
                    || matches!(byte, b'_' | b'$')
                    || byte >= 0x80 =>
                {
                    operand = !REGEX_KEYWORDS.contains(&self.word());
                }
                _ => {
                    operand = false;
                    self.bump();
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Self-test: planted violations and negative fixtures
// ---------------------------------------------------------------------------

/// A fixture line ending in `// expect:RULE` is planted; every other line is a
/// negative. Comments are not tokens, so the markers do not disturb the checkers.
const FIXTURE_UI: &str = r##"
use dioxus::prelude::*;

/// Documentation text is skipped.
#[component]
fn Planted() -> Element {
    let sentence = format!("Planted sentence {}", 1); // expect:T3
    let describe = format!("{id}-error");
    let shape = "plain-id";
    let _ = (sentence, describe, shape);
    // A comment with English words is skipped.
    rsx! {
        div { class: "stack action-control",
            "Visible English" // expect:T1
            "{t.get(Msg::Heading)}"
            "✓"
            p { class: "bg-accent-primary" } // expect:C1
            p { class: "stack {extra}" } // expect:C2
            p { "data-surface": "S-04" } // expect:T4
            p { "data-x": "Some Thing", "aria-label": "{t.get(Msg::Label)}" }
            input { placeholder: "Type here" } // expect:T2
            input { id: "name-field", r#type: "text", autocomplete: "username" }
            ActionControl { label: "Save", kind: ActionKind::Primary } // expect:T2
            ActionControl { label: t.get(Msg::Save).into_owned(), id: "save" }
            div { title: if open { "Open it" } else { "{closed}" } } // expect:T2
            div { custom: "Free text here" } // expect:T2
            div { custom: "free-text" }
            p { class: match tone { Tone::A => "stack", Tone::B => "action-control" } }
            p { onclick: move |_| rsx! { span { "Nested English" } } } // expect:T1
            p { "data-component": "action-control" }
            InputControl { data_component: "input-control", id: "field" }
            p { "data-component": "{kind}" }
        }
    }
}

fn Unscoped() -> Element {
    rsx! { p { "English outside the scoped items" } p { "data-component": "unused-panel" } }
}

#[cfg(test)]
mod tests {
    fn fixture() -> &'static str {
        "Test only English text"
    }
    fn rendered() -> Element {
        rsx! { p { "data-component": "unused-panel" } }
    }
}
"##;

const FIXTURE_UI_SCOPED_ITEMS: &[&str] = &["Unscoped"];
const FIXTURE_UI_CLASSES: &[&str] = &["stack", "action-control"];

/// The scoped `Planted` item marks `action-control` and `input-control`; only
/// the unscoped item and a test item mark `unused-panel` (N1 at its row).
const FIXTURE_EXPERIENCE: &str = r##"# Fixture experience

## Component Patterns

Three named components; the text before the table is no row.

| Component | Use | Behavioral rules |
|---|---|---|
| action-control | actions | rules |
| `input-control` | fields | rules |
| unused-panel | nowhere | rules |

| not-a-component | a later table | is not read |

## Next section

| Component | Use |
|---|---|
| also-not-read | here |
"##;

const FIXTURE_NAMED_COMPONENTS: usize = 3;

/// `input-control` is missing (N2 at the declaration), `planted-extra` is no
/// named component and `action-control` is repeated (N2 at each key). Braces,
/// commas and quotes inside strings, templates, regular expressions and
/// comments are not structure; keys of other objects are not read.
const FIXTURE_SCREENS: &str = r##"import { type Page } from "@playwright/test";

// "input-control": a comment is no key, nor is a key of another object.
const BEFORE = { "input-control": 1 };

export const NAMED_COMPONENT_SCREENS = { // expect:N2
  "action-control": async (page: Page) => {
    await page.getByRole("button", { name: /client's {Add}, "question"/i }).click();
    const label = `Topic ${{ a: "}" }.a}, ${'{'}`;
    return label.length / 2 > 1 ? [1, 2] : { done: true };
  },
  /* "input-control", is missing */
  'unused-panel': "settings",
  "planted-extra": (page: Page) => page.goto("/"), // expect:N2
  "action-control": "repeated", // expect:N2
} as const;

export const AFTER = { "input-control": 1 };
"##;

const FIXTURE_CATALOG: &str = r##"
pub(super) fn text() -> &'static str {
    let ok = "Plain catalog sentence";
    let bad = "Open S-12 first"; // expect:T4
    let near = "PS-12 and S-13 and S-1";
    (ok, bad, near).0
}
"##;

const FIXTURE_LOCALE_ISOLATION: &str = r##"
fn render() {
    let locale = UiLocale::En; // expect:L1
    let path = LOCALE_PATH; // expect:L1
    let _ = (locale, path);
}

#[cfg(test)]
mod tests {
    fn allowed_in_tests() -> UiLocale { UiLocale::En }
}
"##;

const FIXTURE_LOCALE_FILE: &str = r##"
use dioxus::prelude::*;

#[server] // expect:L2
pub async fn leak() -> Result<(), ServerFnError> { Ok(()) }

fn fine() -> UiLocale { UiLocale::En }

#[cfg(test)]
mod tests {
    #[server]
    pub async fn test_only() {}
}
"##;

const FIXTURE_DESIGN: &str = r##"---
name: Fixture
colors:
  primary: "#155E55"
  surface: "#F6F8F7"
  ink: "#172321"
typography:
  body:
    fontFamily: "system-ui, 'Segoe UI', sans-serif"
    fontSize: 16px
rounded:
  sm: 4px
spacing:
  '1': 4px
components:
  unused:
    backgroundColor: "{colors.primary}"
---

Body text is not parsed.
"##;

const FIXTURE_CSS: &str = r##"@layer base { /* UTF-8 주석 */
  /* @design-tokens begin */
  :root {
    --ds-color-primary: #155e55;
    --ds-color-surface: #000000;
    --ds-color-extra: #ffffff;
    --ds-type-body-family: system-ui, 'Segoe UI', sans-serif;
    --ds-type-body-size: 16px;
    --ds-space-1: 4px;
  }
  :root { --ds-unapproved: 1; --ds-color-primary: #ffffff; --ds-color-primary: #155e55; }
  :root[data-note=escaped\"] {}
  /* A comment with " must still be blanked. */
  :root {
    --ds-color-primary: #123456;
  }
  /* @design-tokens end */ :root { --ds-color-primary: #ffffff; }
}
:root[data-note="/*"] {}
:root[data-note='/*'] {}
:root {
  --ds-color-primary: #abcdef;
}
@layer components {
  .before-begin /* @design-components begin */ { color: red; }
  .screen {
    color: var(--ds-color-primary);
    padding: var(--ds-space-1);
    background: var(--ds-color-missing);
    border-color: var(--legacy-color);
  }
  .screen[data-note=".not-a-class"]::before { content: "/* @design-components end */"; }
  .stack .item:focus-visible { margin: 1.5px; }
  .action-control { margin: var(--ds-space-1); }
  /* @design-components end */ .dark { color: red; }
}
@theme {}
html { --color-x: #fff; }
html { color: var(--legacy); }
.dark {}
html { color: var(--ds-color-primary); }
"##;

const FIXTURE_NESTED: &str = r##"
mod inner {
    fn nested() { rsx! { p { "Nested English" } } } // expect:T1
    #[cfg(test)]
    mod tests { fn only_in_tests() { let _ = "Test only text"; } }
}
"##;

const FIXTURE_WIDENED: &str = r##"
fn build(locale: &str) -> String { // expect:L3
    let cookie = "ip_locale"; // expect:L1
    format!("{cookie}{}", locale.len()) // expect:L3
}

#[cfg(test)]
mod tests { fn tests_may_say(language: &str) -> &str { language } }
"##;

const FIXTURE_WIDENED_ALLOWED: &str = r##"
fn allowed_here(locale: &str, language: &str) -> usize { locale.len() + language.len() }
"##;

const SELF_TEST_PRESERVED: &[LegacyEntry] = &[
    LegacyEntry {
        path: "src/legacy",
        items: None,
    },
    LegacyEntry {
        path: "src/scoped.rs",
        items: Some(&["Unscoped", "Gone"]),
    },
];
const FIXTURE_MODULES: &str = r##"
mod scoped;
#[path = "legacy/../alias.rs"] mod relocation;
mod nested;
mod ownership;
mod contexts;
mod legacy;
mod machine_text;
#[cfg(test)] mod tested;
fn invisible() { let _ = crate::machine_text::NOT_FOUND; }
use crate::machine_text::NOT_FOUND; // expect:M2
fn misplaced() { rsx! { p { crate::machine_text::NOT_FOUND } } } // expect:M1
#[cfg(feature = "server")]
fn server_only() { let _ = "Server sentence"; }
#[server]
fn server_function() { let _ = "Server function sentence"; }
fn scripts() { document::eval("let x = 1;"); document::eval(&format!("let y = {};", 1)); }
fn server_block() { #[cfg(feature = "server")] { let _ = "Server block sentence"; } }
fn local_import() { use crate::machine_text::NOT_FOUND; } // expect:M2
#[cfg(any(feature = "web", test))]
fn conditional_web() { let _ = "Production English"; } // expect:T3
#[cfg(not(test))]
fn non_test() { let _ = "Production outside test"; } // expect:T3
#[cfg(all(test, feature = "server"))]
fn test_all() { let _ = "Test-only English"; }
#[cfg(all(test, not(feature = "web")))]
fn test_with_not() { let _ = "Test-only English"; }
#[cfg(any(test, all(test, feature = "web")))]
fn test_alternatives() { let _ = "Test-only English"; }
fn product_eval() {
    eval(rsx! {
        p { class: "old-class", // expect:C1
            "Hard-coded text" // expect:T1
        }
        input { placeholder: "Hard-coded placeholder" } // expect:T2
    });
}
fn document_eval_rsx() {
    document::eval(rsx! {
        p { class: "old-class", // expect:C1
            "Hard-coded text" // expect:T1
            { call("Nested expression phrase") } // expect:T3
        }
        input { placeholder: "Hard-coded placeholder" } // expect:T2
    });
}
fn ordinary_eval() { eval("Ordinary function sentence"); } // expect:T3
fn script_surface() { document::eval("Open S-04"); } // expect:T4
"##;
const FIXTURE_MACHINE: &str = r##"
const NOT_FOUND: &str = "not found";
const PLANTED: &str = "Open S-04"; // expect:T4
"##;
const FIXTURE_REFUSAL: &str = r##"
fn from_sentence(reason: String) -> ServerFnError { ServerFnError::new(reason) } // expect:R1
fn qualified(reason: String) -> ServerFnError { dioxus::prelude::ServerFnError::new(reason) } // expect:R1
fn matches_text(error: &ServerFnError) -> bool { matches!(error, ServerFnError::ServerError { message, .. } if message.is_empty()) } // expect:R1
fn binds_text(error: ServerFnError) { if let ServerFnError::ServerError { code: _, message: text, .. } = error { drop(text); } } // expect:R1
fn builds_text(reason: String) -> ServerFnError { ServerFnError::ServerError { message: reason, code: 500, details: None } } // expect:R1
fn reads_code(error: &ServerFnError) -> bool { matches!(error, ServerFnError::ServerError { code: 401, .. }) }
fn reads_details(error: &ServerFnError) { if let ServerFnError::ServerError { details: Some(details), .. } = error { drop(details); } }
fn as_function_value(result: Result<(), String>) -> Result<(), ServerFnError> { result.map_err(ServerFnError::new) } // expect:R1
fn names_the_type(error: ServerFnError) -> ServerFnError { error }
#[cfg(test)] mod tests { fn builds(reason: String) -> ServerFnError { ServerFnError::new(reason) } }
"##;
const FIXTURE_SERVER: &str = r##"
/// Open S-04 in documentation is not a sentence.
fn sentence() { let _ = "Open the draft (S-10)"; } // expect:T5
#[cfg(test)] mod tests { fn old() { let _ = "Open S-04"; } }
#[cfg(test)] mod tested;
#[cfg(test)] mod nested_tests { mod fixture; }
#[cfg(any(feature = "server", test))] mod production;
"##;

const SELF_TEST_ROOTS: &[LocaleRoot] = &[
    LocaleRoot {
        dir: "web",
        allowed: &["ok.rs"],
        web: true,
        widened: false,
        code_language_files: &[],
    },
    LocaleRoot {
        dir: "core",
        allowed: &["locale.rs"],
        web: false,
        widened: true,
        code_language_files: &["render.rs"],
    },
];

/// What the stylesheet and DESIGN fixtures must report, under the given paths.
fn planted_style(css_path: &str, design_path: &str) -> Vec<(String, usize, &'static str)> {
    let mut planted = vec![
        (
            css_path.to_owned(),
            line_of(FIXTURE_CSS, "--ds-unapproved:"),
            "C4",
        ),
        (
            css_path.to_owned(),
            line_of(FIXTURE_CSS, "--ds-color-primary: #ffffff"),
            "C4",
        ),
        (
            css_path.to_owned(),
            line_of(FIXTURE_CSS, "--ds-color-surface: #000000"),
            "C4",
        ),
        (
            css_path.to_owned(),
            line_of(FIXTURE_CSS, "--ds-color-primary: #123456"),
            "C4",
        ),
        (
            css_path.to_owned(),
            line_of(FIXTURE_CSS, "--ds-color-extra"),
            "C4",
        ),
        (
            css_path.to_owned(),
            line_of(FIXTURE_CSS, "var(--ds-color-missing)"),
            "C3",
        ),
        (
            css_path.to_owned(),
            line_of(FIXTURE_CSS, "var(--legacy-color)"),
            "C3",
        ),
        (
            design_path.to_owned(),
            line_of(FIXTURE_DESIGN, "ink: "),
            "C5",
        ),
        (
            design_path.to_owned(),
            line_of(FIXTURE_DESIGN, "sm: 4px"),
            "C5",
        ),
    ];
    for needle in [
        "var(--ds-color-missing)",
        "var(--legacy-color)",
        "@theme {}",
        "--color-x:",
        "var(--legacy)",
        ".dark {}",
        "/* @design-tokens end */ :root",
        "--ds-color-primary: #abcdef",
        ".before-begin /* @design-components begin */",
        "/* @design-components end */ .dark",
    ] {
        planted.push((css_path.to_owned(), line_of(FIXTURE_CSS, needle), "C6"));
    }
    planted.sort();
    planted
}

/// The real workspace entry over a temporary workspace with violations planted
/// inside and outside the allowlists, the scope and the stylesheet: every rule
/// is proved through the traversal and allowlists the real run uses.
fn workspace_self_test() -> Result<BTreeSet<&'static str>, String> {
    let root = std::env::temp_dir().join(format!("experience-check-{}", std::process::id()));
    let files = [
        ("DESIGN.md", FIXTURE_DESIGN),
        ("EXPERIENCE.md", FIXTURE_EXPERIENCE),
        ("e2e/support.ts", FIXTURE_SCREENS),
        ("style/tailwind.css", FIXTURE_CSS),
        ("server/contexts/same.rs", "#[cfg(test)] mod special;"),
        ("server/contexts/same/special.rs", "fn test_only() { let _ = \"Open S-04\"; }"),
        ("server/contexts/special.rs", "fn test_only() { let _ = \"Open S-04\"; }"),
        ("src/ownership.rs", "#[path = \"path_owned/renamed.rs\"] mod alias;"),
        ("src/path_owned/renamed.rs", "mod child;"),
        ("src/path_owned/child.rs", "#[path = \"nested/again.rs\"] mod more;"),
        ("src/path_owned/nested/again.rs", "mod leaf;"),
        ("src/path_owned/nested/leaf.rs", "fn chosen() { let _ = \"Path-owned child sentence\"; } // expect:T3"),
        ("src/path_owned/renamed/child.rs", "mod missing_wrong_child;"),
        ("src/path_owned/nested/again/leaf.rs", "mod missing_wrong_leaf;"),
        ("src/contexts.rs", "mod shared; #[path = \"contexts/shared.rs\"] mod alias; mod lib;"),
        ("src/contexts/shared.rs", "mod child;"),
        ("src/contexts/shared/child.rs", "fn chosen() { let _ = \"Ordinary context sentence\"; } // expect:T3"),
        ("src/contexts/child.rs", "fn chosen() { let _ = \"Path-owned context sentence\"; } // expect:T3"),
        ("src/contexts/lib.rs", "mod nested;"),
        ("src/contexts/lib/nested.rs", "fn chosen() { let _ = \"Ordinary lib module sentence\"; } // expect:T3"),
        ("src/contexts/nested.rs", "mod missing_wrong_lib_child;"),
        ("server/ownership.rs", "#[path = \"path_owned/renamed.rs\"] mod alias;"),
        ("server/path_owned/renamed.rs", "mod child;"),
        ("server/path_owned/child.rs", "#[path = \"nested/again.rs\"] mod more;"),
        ("server/path_owned/nested/again.rs", "mod leaf;"),
        ("server/path_owned/nested/leaf.rs", "fn chosen() { let _ = \"Open S-04\"; } // expect:T5"),
        ("server/path_owned/renamed/child.rs", "mod missing_wrong_child;"),
        ("server/path_owned/nested/again/leaf.rs", "mod missing_wrong_leaf;"),
        ("server/contexts.rs", "#[cfg(test)] mod shared; #[path = \"contexts/shared.rs\"] mod alias; #[cfg(test)] mod lib; mod same; #[path = \"contexts/same.rs\"] mod same_alias;"),
        ("server/contexts/shared.rs", "mod child;"),
        ("server/contexts/shared/child.rs", "fn test_only() { let _ = \"Open S-04\"; }"),
        ("server/contexts/child.rs", "fn chosen() { let _ = \"Open S-04\"; } // expect:T5"),
        ("server/contexts/lib.rs", "mod nested;"),
        ("server/contexts/lib/nested.rs", "fn test_only() { let _ = \"Open S-04\"; }"),
        ("server/contexts/nested.rs", "mod missing_wrong_lib_child;"),
        ("server/bin/tool.rs", "mod inline { #[cfg(test)] mod nested; }"),
        ("server/bin/inline/nested.rs", "fn test_only() { let _ = \"Open S-04\"; }"),
        ("server/bin/tool/inline/nested.rs", "mod missing_wrong_binary_child;"),
        ("server/bin/demo/main.rs", "mod inline { #[cfg(test)] mod nested; }"),
        ("server/bin/demo/inline/nested.rs", "fn test_only() { let _ = \"Open S-04\"; }"),
        ("server/bin/demo/main/inline/nested.rs", "mod missing_wrong_binary_child;"),
        ("server/orphan.rs", "fn unreferenced() { let _ = \"Open S-04\"; } // expect:T5"),
        ("src/lib.rs", FIXTURE_MODULES),
        (
            "src/legacy/mod.rs",
            "fn legacy() { rsx! { p { class: \"old-class\", \"Old English\" } } }",
        ),
        (
            "src/tested.rs",
            "fn tested() { let _ = \"Test only English\"; }",
        ),
        ("src/machine_text.rs", FIXTURE_MACHINE),
        (
            "src/alias.rs",
            "fn relocated() { let _ = \"Aliased web sentence\"; } // expect:T3",
        ),
        ("server/sentence.rs", FIXTURE_SERVER),
        (
            "server/lib.rs",
            r#"
mod sentence;
mod ownership;
mod contexts;
#[cfg(test)] mod shared;
#[cfg(test)] mod tests;
#[path = "tests.rs"] mod production;
#[cfg(test)] mod normalized_tests;
#[path = "sentence/../normalized_tests.rs"] mod normalized;
#[cfg(test)] mod crossed_tests;
"#,
        ),
        ("server/production.rs", "fn unused_name() {}"),
        ("server/normalized.rs", "fn unused_name() {}"),
        (
            "server/tests.rs",
            "fn production_helper() { let _ = \"Open S-04\"; } // expect:T5",
        ),
        (
            "server/normalized_tests.rs",
            "fn production_helper() { let _ = \"Open S-04\"; } // expect:T5",
        ),
        ("server/main.rs", "mod shared;"),
        (
            "other_server/lib.rs",
            "#[path = \"../server/crossed_tests.rs\"] mod crossed;",
        ),
        (
            "server/crossed_tests.rs",
            "fn production_helper() { let _ = \"Open S-04\"; } // expect:T5",
        ),
        (
            "server/shared.rs",
            "fn sentence() { let _ = \"Open S-04\"; } // expect:T5",
        ),
        (
            "server/sentence/tested.rs",
            "mod child; fn fixture() { let _ = \"Open S-04\"; }",
        ),
        (
            "server/sentence/tested/child.rs",
            "fn fixture() { let _ = \"Open S-04\"; }",
        ),
        (
            "server/sentence/nested_tests/fixture.rs",
            "fn fixture() { let _ = \"Open S-04\"; }",
        ),
        (
            "server/sentence/production.rs",
            "fn sentence() { let _ = \"Open S-04\"; } // expect:T5",
        ),
        ("src/scoped.rs", FIXTURE_UI),
        ("src/nested.rs", FIXTURE_NESTED),
        ("web/ok.rs", FIXTURE_LOCALE_FILE),
        ("web/bad.rs", FIXTURE_LOCALE_ISOLATION),
        ("core/leak.rs", FIXTURE_WIDENED),
        ("core/locale.rs", FIXTURE_WIDENED_ALLOWED),
        ("core/render.rs", FIXTURE_WIDENED_ALLOWED),
    ];
    let outcome = (|| -> Result<Report, String> {
        for (relative, content) in files {
            let path = root.join(relative);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            fs::write(&path, content).map_err(|error| error.to_string())?;
        }
        check_workspace_at(
            &root,
            &Config {
                design: "DESIGN.md",
                css: "style/tailwind.css",
                web_root: "src/lib.rs",
                machine_text: "src/machine_text.rs",
                preserved: SELF_TEST_PRESERVED,
                server_roots: &["server", "other_server"],
                locale_roots: SELF_TEST_ROOTS,
                experience: "EXPERIENCE.md",
                named_screens: "e2e/support.ts",
                named_components: FIXTURE_NAMED_COMPONENTS,
            },
        )
    })();
    let _ = fs::remove_dir_all(&root);
    let report = outcome?;
    let mut found: Vec<(String, usize, &'static str)> = report
        .hits
        .iter()
        .map(|hit| (hit.path.clone(), hit.line, hit.rule))
        .collect();
    found.sort();
    let mut expected = planted_style("style/tailwind.css", "DESIGN.md");
    expected.push((
        "EXPERIENCE.md".to_owned(),
        line_of(FIXTURE_EXPERIENCE, "| unused-panel |"),
        "N1",
    ));
    expected.push(("src/scoped.rs".to_owned(), 1, "LEGACY"));
    expected.push(("server/tests.rs".to_owned(), 1, "T5"));
    expected.push(("server/crossed_tests.rs".to_owned(), 1, "T5"));
    expected.extend([
        ("src/path_owned/nested/leaf.rs".to_owned(), 1, "T3"),
        ("src/contexts/shared/child.rs".to_owned(), 1, "T3"),
        ("src/contexts/child.rs".to_owned(), 1, "T3"),
        ("src/contexts/lib/nested.rs".to_owned(), 1, "T3"),
        ("server/path_owned/nested/leaf.rs".to_owned(), 1, "T5"),
        ("server/contexts/child.rs".to_owned(), 1, "T5"),
        ("server/orphan.rs".to_owned(), 1, "T5"),
    ]);
    expected.push(("server/normalized_tests.rs".to_owned(), 1, "T5"));
    for (path, source) in [
        ("src/lib.rs", FIXTURE_MODULES),
        ("src/machine_text.rs", FIXTURE_MACHINE),
        (
            "src/alias.rs",
            "fn relocated() { let _ = \"Aliased web sentence\"; } // expect:T3",
        ),
        ("server/sentence.rs", FIXTURE_SERVER),
        (
            "server/shared.rs",
            "fn sentence() { let _ = \"Open S-04\"; } // expect:T5",
        ),
        (
            "server/sentence/production.rs",
            "fn sentence() { let _ = \"Open S-04\"; } // expect:T5",
        ),
        ("src/scoped.rs", FIXTURE_UI),
        ("src/nested.rs", FIXTURE_NESTED),
        ("web/ok.rs", FIXTURE_LOCALE_FILE),
        ("web/bad.rs", FIXTURE_LOCALE_ISOLATION),
        ("core/leak.rs", FIXTURE_WIDENED),
        ("e2e/support.ts", FIXTURE_SCREENS),
    ] {
        expected.extend(
            planted(source)
                .into_iter()
                .map(|(line, rule)| (path.to_owned(), line, rule)),
        );
    }
    expected.sort();
    if found != expected {
        return Err(format!(
            "temporary workspace: found {found:?}, planted {expected:?}"
        ));
    }
    // Planted + nested + eighteen helpers + the two machine constants.
    if report.scoped_items != 22 {
        return Err(format!("{} scoped items, expected 22", report.scoped_items));
    }
    Ok(report.hits.iter().map(|hit| hit.rule).collect())
}

fn planted(source: &str) -> Vec<(usize, &'static str)> {
    const RULES: &[&str] = &[
        "C1", "C2", "C3", "C4", "C5", "C6", "T1", "T2", "T3", "T4", "T5", "M1", "M2", "R1", "L1",
        "L2", "L3", "N1", "N2", "LEGACY",
    ];
    let mut expected = Vec::new();
    for (index, line) in source.lines().enumerate() {
        if let Some((_, marker)) = line.split_once("// expect:") {
            let rule = marker.trim();
            if let Some(rule) = RULES.iter().find(|candidate| **candidate == rule) {
                expected.push((index + 1, *rule));
            }
        }
    }
    expected
}

fn compare(
    label: &str,
    mut found: Vec<(usize, &'static str)>,
    mut expected: Vec<(usize, &'static str)>,
) -> Result<(), String> {
    found.sort_unstable();
    expected.sort_unstable();
    if found == expected {
        Ok(())
    } else {
        Err(format!("{label}: found {found:?}, planted {expected:?}"))
    }
}

fn line_of(source: &str, needle: &str) -> usize {
    source
        .lines()
        .position(|line| line.contains(needle))
        .map_or(0, |index| index + 1)
}

fn self_test() -> Result<String, String> {
    let mut rules_proved: BTreeSet<&'static str> = BTreeSet::new();
    let classes: BTreeSet<String> = FIXTURE_UI_CLASSES
        .iter()
        .map(|class| (*class).to_owned())
        .collect();

    // C1, C2, T1, T2, T3, T4 over a scoped item list (items outside it and test
    // items are negatives); the scoped item's component markers feed N1 below.
    let mut used = BTreeSet::new();
    let (hits, scoped) = check_source(
        "fixture-ui.rs",
        FIXTURE_UI,
        Some(FIXTURE_UI_SCOPED_ITEMS),
        Checks::Both,
        &classes,
        &mut used,
    )?;
    if scoped != 1 {
        return Err(format!("fixture-ui: {scoped} scoped items, expected 1"));
    }
    let expected = planted(FIXTURE_UI);
    compare(
        "fixture-ui",
        hits.iter().map(|hit| (hit.line, hit.rule)).collect(),
        expected.clone(),
    )?;
    rules_proved.extend(expected.iter().map(|(_, rule)| *rule));

    // R1: a refusal is its code, never message text; the helper is exempt.
    let (hits, _) = check_source(
        "fixture-refusal.rs",
        FIXTURE_REFUSAL,
        None,
        Checks::SurfaceCodes,
        &classes,
        &mut BTreeSet::new(),
    )?;
    let expected = planted(FIXTURE_REFUSAL);
    compare(
        "fixture-refusal",
        hits.iter().map(|hit| (hit.line, hit.rule)).collect(),
        expected.clone(),
    )?;
    rules_proved.extend(expected.iter().map(|(_, rule)| *rule));
    let (hits, _) = check_source(
        REFUSAL_HELPER,
        FIXTURE_REFUSAL,
        None,
        Checks::SurfaceCodes,
        &classes,
        &mut BTreeSet::new(),
    )?;
    compare(
        "fixture-refusal-helper",
        hits.iter().map(|hit| (hit.line, hit.rule)).collect(),
        Vec::new(),
    )?;

    // T4 only (catalog files).
    let (hits, _) = check_source(
        "fixture-catalog.rs",
        FIXTURE_CATALOG,
        None,
        Checks::SurfaceCodes,
        &classes,
        &mut BTreeSet::new(),
    )?;
    let expected = planted(FIXTURE_CATALOG);
    compare(
        "fixture-catalog",
        hits.iter().map(|hit| (hit.line, hit.rule)).collect(),
        expected.clone(),
    )?;
    rules_proved.extend(expected.iter().map(|(_, rule)| *rule));

    // N1: only scoped items mark a named component (the unscoped and the test
    // item marking `unused-panel` do not count; an interpolated value is none).
    let named = named_components(FIXTURE_EXPERIENCE, FIXTURE_NAMED_COMPONENTS)?;
    let names: Vec<&str> = named.iter().map(|(name, _)| name.as_str()).collect();
    if names != ["action-control", "input-control", "unused-panel"] {
        return Err(format!("fixture-experience: read {names:?}"));
    }
    if named_components(FIXTURE_EXPERIENCE, NAMED_COMPONENTS).is_ok() {
        return Err("fixture-experience: a component count other than expected passed".into());
    }
    if used.contains("{kind}") {
        return Err("fixture-ui: an interpolated component marker was collected".into());
    }
    compare(
        "fixture-experience",
        check_component_use("fixture-experience.md", &named, &used)
            .iter()
            .map(|hit| (hit.line, hit.rule))
            .collect(),
        vec![(line_of(FIXTURE_EXPERIENCE, "| unused-panel |"), "N1")],
    )?;
    rules_proved.insert("N1");

    // N2: the e2e map's keys against the named components; no map at all is
    // one hit at line 1.
    let hits = check_named_screens("fixture-support.ts", FIXTURE_SCREENS, &named)?;
    let expected = planted(FIXTURE_SCREENS);
    compare(
        "fixture-screens",
        hits.iter().map(|hit| (hit.line, hit.rule)).collect(),
        expected.clone(),
    )?;
    rules_proved.extend(expected.iter().map(|(_, rule)| *rule));
    let hits = check_named_screens(
        "fixture-absent.ts",
        "export const OTHER = { \"action-control\": 1 };\n",
        &named,
    )?;
    compare(
        "fixture-absent",
        hits.iter().map(|hit| (hit.line, hit.rule)).collect(),
        vec![(1, "N2")],
    )?;

    // L1, L2.
    let hits = locale_hits(
        "fixture-isolation.rs",
        FIXTURE_LOCALE_ISOLATION,
        false,
        true,
        false,
    )?;
    let expected = planted(FIXTURE_LOCALE_ISOLATION);
    compare(
        "fixture-isolation",
        hits.iter().map(|hit| (hit.line, hit.rule)).collect(),
        expected.clone(),
    )?;
    rules_proved.extend(expected.iter().map(|(_, rule)| *rule));
    let hits = locale_hits(
        "fixture-locale-file.rs",
        FIXTURE_LOCALE_FILE,
        true,
        true,
        false,
    )?;
    let expected = planted(FIXTURE_LOCALE_FILE);
    compare(
        "fixture-locale-file",
        hits.iter().map(|hit| (hit.line, hit.rule)).collect(),
        expected.clone(),
    )?;
    rules_proved.extend(expected.iter().map(|(_, rule)| *rule));

    // Escaped quotes in unquoted values must not swallow the next declaration.
    let mut escaped_count = 0;
    let mut escaped_valid = true;
    css_declarations(
        r#"--first: escaped\"; --second: 1;"#,
        1,
        |name, value, _, _| {
            escaped_valid &= match escaped_count {
                0 => name == "--first" && value == r#"escaped\""#,
                1 => name == "--second" && value == "1",
                _ => false,
            };
            escaped_count += 1;
        },
    );
    if !escaped_valid || escaped_count != 2 {
        return Err("fixture-css-escapes: an unquoted escape hid a declaration".into());
    }

    // C3, C4, C5.
    let sheet = check_stylesheet(
        "fixture.css",
        FIXTURE_CSS,
        "fixture-design.md",
        FIXTURE_DESIGN,
    )?;
    let mut found: Vec<(String, usize, &'static str)> = sheet
        .hits
        .iter()
        .map(|hit| (hit.path.clone(), hit.line, hit.rule))
        .collect();
    found.sort();
    let planted_style = planted_style("fixture.css", "fixture-design.md");
    if found != planted_style {
        return Err(format!(
            "fixture-style: found {found:?}, planted {planted_style:?}"
        ));
    }
    for (_, _, rule) in &planted_style {
        rules_proved.insert(*rule);
    }
    for expected_class in ["screen", "stack", "item"] {
        if !sheet.classes.contains(expected_class) {
            return Err(format!(
                "fixture-style: class `{expected_class}` not collected"
            ));
        }
    }
    if sheet.classes.contains("5")
        || sheet.classes.contains("legacy-color")
        || sheet.classes.contains("not-a-class")
    {
        return Err("fixture-style: a value was collected as a class".into());
    }

    // The nested-module fixture and the widened rule through the file checkers.
    let (hits, _) = check_source(
        "fixture-nested.rs",
        FIXTURE_NESTED,
        None,
        Checks::Both,
        &classes,
        &mut BTreeSet::new(),
    )?;
    let expected = planted(FIXTURE_NESTED);
    compare(
        "fixture-nested",
        hits.iter().map(|hit| (hit.line, hit.rule)).collect(),
        expected.clone(),
    )?;
    let hits = locale_hits("fixture-widened.rs", FIXTURE_WIDENED, false, false, true)?;
    let expected = planted(FIXTURE_WIDENED);
    compare(
        "fixture-widened",
        hits.iter().map(|hit| (hit.line, hit.rule)).collect(),
        expected.clone(),
    )?;
    rules_proved.extend(expected.iter().map(|(_, rule)| *rule));
    rules_proved.extend(workspace_self_test()?);

    for rule in [
        "C1", "C2", "C3", "C4", "C5", "C6", "T1", "T2", "T3", "T4", "T5", "M1", "M2", "R1", "L1",
        "L2", "L3", "N1", "N2", "LEGACY",
    ] {
        if !rules_proved.contains(rule) {
            return Err(format!("no planted violation proves rule {rule}"));
        }
    }
    Ok(format!(
        "{} rules each found at their planted line, negative fixtures clean",
        rules_proved.len()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn experience_check_self_test_finds_every_planted_violation() {
        let summary = self_test().expect("self-test");
        assert!(summary.starts_with("20 rules"), "{summary}");
    }

    #[test]
    fn experience_contract_names_nineteen_components_from_its_table() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let markdown = read(&root, EXPERIENCE_PATH).expect("EXPERIENCE.md");
        let named = named_components(&markdown, NAMED_COMPONENTS).expect("19 components");
        let names: Vec<&str> = named.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names.first(), Some(&"workspace-nav"));
        assert_eq!(names.last(), Some(&"detail-disclosure"));
        assert!(names.contains(&"permission-panel"));
    }

    #[test]
    fn experience_named_screens_reads_only_the_declared_object_keys() {
        let source = "const A = { \"x\": 1 };\nexport const NAMED_COMPONENT_SCREENS = {\n  \"workspace-nav\": \"overview\",\n  shorthand,\n  method() { return /}/; },\n} as const;\n";
        let (line, keys) = named_screen_keys(source)
            .expect("parsed")
            .expect("declared");
        assert_eq!(line, 2);
        assert_eq!(
            keys,
            [
                ("workspace-nav".to_owned(), 3),
                ("shorthand".to_owned(), 4),
                ("method".to_owned(), 5),
            ]
        );
    }
}
