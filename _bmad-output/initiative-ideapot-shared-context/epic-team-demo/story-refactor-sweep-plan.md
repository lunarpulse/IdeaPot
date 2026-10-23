---
title: 'Refactor sweep'
type: 'refactor'
ticket: 13
created: '2026-10-23'
status: 'built'
baseline_revision: '309ba3bf4d63b6706638b0be2f09ee660019f78f'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: [quick]
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
warnings: [multiple-goals, oversized]
deferred: []
---

<intent-contract>

## Intent

**Problem:** The demo epic's plans and reviews deferred several cleanups to this sweep:
- lint debt the CI gate never sees (test targets, the `pg` feature, the wasm32 web build) and a test target that does not compile without `pg`;
- a Rust toolchain (1.96.0) behind the AD Stack pin (1.99.0);
- a debug WASM bundle shipped in the app image;
- S-02, S-07 and S-08 form validation errors that are not linked to the offending input;
- a `deferred-work.md` that mixes resolved items with feature work that still needs stories.

**Approach:**
- Fix the lint debt and widen the CI clippy gate so it stays fixed.
- Pin Rust 1.99.0 everywhere.
- Bundle release WASM in the image.
- Give the shared form controls per-field error linkage.
- Close resolved deferred entries and list pushed-out feature scope as new-story candidates.

User decisions (2026-10-23): `ProjectionStorePort` integration (Q1 = C) and the SQLx 0.9 migration (Q2 = C) become new-story candidates. They are not done here.

## Boundaries & Constraints

**Always:**
- **Behavior is preserved** except for the listed accessibility changes. No domain, application, wire, event, migration, or persisted-byte changes.
- **Lint fixes:** fix the code, or use the existing convention.
  - Test modules use `#![allow(clippy::expect_used)]` / `#![allow(clippy::panic)]`, as in `crates/domain/src/substrate/mod.rs:159-162`.
  - The workspace deny-set (`clippy.toml`, written for domain purity) rejects some test-harness file I/O and raw-JSON wire-shape inspection. Each such site gets an item-scoped `#[allow(...)]` with a one-line reason comment.
  - Do not change `clippy.toml`, crate-level lint attributes, or `domain` lint strength.
- **Rust pin:** exactly `1.99.0` wherever a toolchain is pinned:
  - `rust-toolchain.toml`;
  - every `toolchain:` in `.github/workflows/ci.yml` and `determinism.yml`, plus the comment at `determinism.yml:108`;
  - the `Dockerfile` builder `rust:1.99-bookworm` (tag confirmed on Docker Hub);
  - `docs/dependencies.md:78`.
  - Warnings or lints that 1.99 adds in the gated commands are fixed.
- **CI clippy:**
  - The `clippy` job runs `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings`.
  - `build-web-wasm` gets the `clippy` component and adds `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings`.
- **Form feedback paragraph is unchanged.** Each form's existing feedback paragraph keeps its id, role (`alert`/`status`) and text. The e2e suite relies on exact text and on a single `alert`/`status` per form.
- **Inline field errors:**
  - Each is a role-less `p` placed right after the control's `label`, outside it, so accessible names do not change.
  - The control references it through `aria-describedby` and gets `aria-invalid="true"`. No `aria-invalid` on fieldsets or groups.
  - Ids are `{feedback_id}-{field-slug}-error`, unique per form instance.
  - Without an error, the control renders neither attribute.
- **Field-error lifecycle:**
  - Errors are recomputed on every submit attempt.
  - Editing a field clears its error.
  - All field errors clear on a successful commit and on an explicit reload that clears a conflict.

**Never:**
- No `ProjectionStorePort` integration, no SQLx upgrade, and no work on any new-story candidate.
- No changes to legacy presence or comment code beyond the two wasm lint lines.
- No ticket files written (`tickets.toml`, leaf files). New stories go into `deferred-work.md` for a `bmad-ticket` pass.
- No client-side validation rule the server does not already enforce. S-02's server-only field errors are linked by mapping the exact server message to its field. Unmapped messages stay form-level only.
- No new dependencies and no CI e2e job (recorded as a candidate instead).

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| S-07 stance incomplete | Position and Visibility unchosen, Reason blank, submit | Status text unchanged. Each field is `aria-invalid` and described by its own inline error: Position "Choose a position explicitly.", Visibility "Choose visibility explicitly.", Reason "Enter a reason." | No request sent |
| Partial correction | Then choose Position only | Position loses `aria-invalid` and its inline error. The others keep theirs until the next submit | — |
| S-07 other checks | Blank Key question, or blank check Reason | "Enter a key question." / "Enter a reason." on that field. "Add a key question before checking understanding" stays form-level | No request sent |
| S-08 checks | Missing Statement on this decision, Reason visibility, Reason, Decision wording, or Reason for revision | Inline errors: "Choose a statement explicitly.", "Choose reason visibility explicitly.", "Enter a reason.", "Enter decision wording.", "Enter a reason for revision." | No request sent |
| S-02 client checks | Blank Reason for new version; invalid Authored on; From/To claim unchosen; Markdown file error | Reason field: "Reason for new version is required.". Date input: the date message. Each unchosen claim select: "Choose a claim.". File input: the same text as the form message | No request sent |
| S-02 server field error | Server rejects with `Purpose is required` | Alert unchanged ("Not committed: Purpose is required. Your inputs are retained."). Purpose is `aria-invalid` with inline "Purpose is required" | Conflict, not found, outcome unknown and unmapped messages: form-level only |
| Success or explicit reload | Commit succeeds, or Reload clears a conflict | No `aria-invalid` and no inline errors remain | — |
| Two forms on a page | Two Review claim forms both show errors | Inline error ids differ per form instance | — |
| S-07 unclear checkboxes | Two key questions | Accessible names "Meaning still unclear: {question}". Visible text still starts with "Meaning still unclear" | — |

</intent-contract>

## Code Map

- `crates/domain/src/deliberation/round.rs:102-238` -- legacy test module. Clippy reports `expect_used`/`panic` at :157,172,198,209,217,229 under the crate-level denies (`crates/domain/src/lib.rs:6-11`).
- `crates/adapters/tests/pg_persistence_conformance.rs:673-675`, `crates/application/tests/persistence_conformance.rs:52-54` -- transcript report `std::fs::write`. `crates/server/tests/runtime_features.rs:27-29` -- `std::fs::create_dir_all`. All three trip `disallowed_methods` (`clippy.toml:5-23`).
- `crates/application/tests/agreement.rs:954-957,973-976` -- `reads.topics.lock()` held across `.await` (`await_holding_lock`). Bind the snapshot first, then lock and insert.
- `crates/application/tests/sharing.rs:574-589`, `crates/server/tests/topic_context_change_access.rs:123-125` -- `serde_json::Value` used deliberately to assert the raw wire shape (`disallowed_types`).
- `crates/web/src/components/comment_card.rs:81` (`let_unit_value`), `crates/web/src/components/document_view.rs:167` (`question_mark`; clippy suggests `anchor.closest("article").ok().flatten()?;`) -- wasm32-only lints.
- `crates/adapters/Cargo.toml:55-128` -- `[[test]]` entries with `required-features = ["pg"]`. `pg_projection` is missing, so `cargo test -p ideapot-adapters --no-run` fails with E0433 at `tests/pg_projection.rs:28,146`.
- `.github/workflows/ci.yml:21,32,43,55,66,78,89,100` (pins), `:36-46` (wasm job), `:59-69` (clippy job); `.github/workflows/determinism.yml:21,48,73,98,108,118,136`; `rust-toolchain.toml:2`; `Dockerfile:1` (builder) and `:9` (`dx bundle` without `--release`; dx 0.7.10 supports `-r/--release`). Runtime stages copy `/app/dist/public` (`:22,35`). `docs/dependencies.md:78`. Leave the historical `[VERIFY-1.96]` comment at `xtask/src/main.rs:601` alone.
- `crates/web/src/workbench.rs`:
  - shared types and controls: `Fields` :465; `TextField`/`Choice` :501-532 (`label` wraps the name text and the control);
  - `submission_failure` :566-584 (the server message reaches web as `ServerFnError::ServerError { message }`);
  - `WorkbenchForm` :615-840:
    - `feedback_id` :674-678;
    - client checks :688-708;
    - file input :754-776 and its errors :761-771;
    - Authored on date input :784-786;
    - evidence fieldset :798-824;
    - relation selects :826-829;
    - feedback paragraph :834-836.
- `crates/application/src/services/workbench.rs` (read-only) -- exact server validation strings for the map:
  - :975-976 purpose and change reason;
  - :1010-1012 and :1043-1046 invariant statement, source, applicability, reason;
  - :1075-1082 material title and audience;
  - :1133 reason for new version;
  - :810 and :819 verification state and contribution form;
  - :1230, :1239, :1248, :1284 claim body, confirmation condition, review result;
  - :1293 readable evidence;
  - :1332-1335 relation kind.
- `crates/web/src/understanding.rs:222-304` -- checks :259-267, unclear checkbox :288, status paragraph :301. `crates/web/src/agreement.rs:358-441` -- checks :404-411, status paragraph :438.
- `crates/web/src/a11y_shell_keyflow_tests.rs` -- existing SSR HTML assertion pattern, for control-rendering tests.
- e2e:
  - Exact-name "Meaning still unclear" selectors: `e2e/alignment-stance.spec.ts:64,110`.
  - Must stay green: `alignment-stance.spec.ts:41,45,79` (status text), `topic-workbench.spec.ts:46-146,231-333` (single `alert` per form), `stale.spec.ts:291,299` (exact alert text), and the "Committed." status checks.
- `README.md:206-220` (Verification & Linting), `:417` S-02, `:497` S-07 and `:550` S-08 sections.
- `_bmad-output/initiative-ideapot-shared-context/deferred-work.md`:
  - :7-10 tracer image/Compose evidence (closed: story 1.5 ran it on host Docker, `story-s-02-plan.md:273`);
  - :33-35 `ProjectionStorePort` → candidate;
  - :37-39 durable identity;
  - :55-61 form-error linkage (closed here).

## Tasks & Acceptance

**Execution:**
- [ ] `crates/domain/src/deliberation/round.rs` -- add test-module allows for `expect_used` and `panic` -- domain test convention
- [ ] `crates/adapters/tests/pg_persistence_conformance.rs`, `crates/application/tests/{persistence_conformance,agreement,sharing}.rs`, `crates/server/tests/{runtime_features,topic_context_change_access}.rs` -- fix the sites in Code Map: scoped allow with reason, or bind before lock -- test-target lint debt
- [ ] `crates/web/src/components/{comment_card,document_view}.rs` -- apply the two clippy rewrites -- wasm lint debt
- [ ] `crates/adapters/Cargo.toml` -- add a `pg_projection` `[[test]]` with `required-features = ["pg"]` -- no-`pg` test build
- [ ] `rust-toolchain.toml`, `.github/workflows/{ci,determinism}.yml`, `Dockerfile`, `docs/dependencies.md` -- pin 1.99.0. CI clippy flags and the wasm clippy step as in Boundaries. `dx bundle --release`. Fix any new 1.99 findings in the gated commands -- AD Stack and gate
- [ ] `crates/web/src/workbench.rs` -- shared controls take a field-error signal and the form scope, and render the attributes and inline `p`. `WorkbenchForm` owns field errors: client checks set them, a server-message → field map sets them on `Err`, and they follow the lifecycle. Inline errors also go on the file input, date input, evidence fieldset (`aria-describedby` only) and claim selects. Native unit tests cover the server map, the id slugs and the SSR attributes (present and absent) -- S-02 linkage
- [ ] `crates/web/src/understanding.rs`, `crates/web/src/agreement.rs` -- per-field errors as in the Matrix, the lifecycle, and checkbox names "Meaning still unclear: {question}". Unit-test the field-error computation -- S-07/S-08 linkage
- [ ] `e2e/alignment-stance.spec.ts`, `e2e/topic-workbench.spec.ts`, `e2e/consensus.spec.ts` -- update the two checkbox selectors and extend the existing validation steps. Assert `aria-invalid` and `toHaveAccessibleDescription` for the stance fields, for the S-02 Revise purpose server rejection at `topic-workbench.spec.ts:45-46` (the blank field it rejects, Change reason), and for one S-08 statement field. Assert that a successful commit clears them. Add an S-08 incomplete-statement step if `consensus.spec.ts` has none -- browser proof
- [ ] `README.md` -- document both clippy commands in Verification & Linting, and add one sentence each to S-02, S-07 and S-08 on inline, linked field errors -- docs
- [ ] `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- remove the two closed entries. Retarget the `ProjectionStorePort` entry. Append `## New story candidates (refactor sweep 1.13, 2026-10-23)` with one line per item and its source (see Design Notes) -- record

**Acceptance Criteria:**
- Given the repo, when `rustc --version` runs inside it, then it reports 1.99.0.
- Given the repo on 1.99.0, when these run, then each exits 0:
  - `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings`;
  - the wasm32 web clippy command;
  - `cargo test -p ideapot-adapters --no-run`.
- Given PostgreSQL 18.6 through `.env.k3d` with the test role, when the CI pipeline runs locally, then all of these pass:
  - `cargo test --workspace`;
  - `cargo xtask conformance` (identical transcripts);
  - `cargo fmt --check`;
  - `cargo xtask verify`;
  - `cargo xtask check-license-headers`.
- Given a hydrated native test-kit server on a fresh database, when the full Playwright suite runs, then every spec passes. The compose e2e profile is reported as not run (no Docker).
- Given that native server, when a member submits incomplete S-02 Revise purpose, S-07 Record stance and S-08 Your statement forms in the browser, then each offending field reports `aria-invalid="true"` and the Matrix's accessible description. The form's `alert`/`status` text is unchanged, and after a successful commit no field is invalid.
- Given `dx bundle --release --platform web --package ideapot-server --out-dir <tmp>`, when it finishes, then `<tmp>/public` exists with a release WASM well under the 81 MB debug size, which matches the path the `Dockerfile` copies.
- Given `deferred-work.md`, when read, then no entry describes work this sweep finished, and every pushed-out item below appears under New story candidates with its source.

## Implementation Notes

- **Implementation:** the implementing subagent made the planned changes without running builds or tests. The main session then ran `cargo fmt` (whitespace only, in `crates/web/src/{agreement,understanding,workbench}.rs`) and did all verification.
- **Rust 1.99 lint findings, fixed here:**
  - `clippy::double_must_use` fired on all 23 `#[async_trait]` trait methods in `ideapot-application`. The cause is the expansion from `async-trait` 0.1.89. Bumping only the lockfile to `async-trait` 0.1.92 removes it; that version newly pulls in `syn` 3.0.9 (MIT OR Apache-2.0). This deviates from the plan's "No new dependencies" line, since a new transitive crate now appears in `Cargo.lock`. No manifest changed, and the lint stays enabled for hand-written code. `NOTICE` lines for `async-trait` and `syn` were updated to match.
  - The new `chunks_exact`-with-constant lint required `as_chunks::<N>().0` at:
    - `crates/application/src/testkit/conformance/persistence.rs:907`;
    - `crates/domain/tests/round_opened_golden.rs:173`;
    - `crates/adapters/src/pg/ledger.rs:905` (production hex decoding; even length is already checked, so behavior is unchanged).
- **Pre-existing license gate failure (not fixed):** `cargo about generate --workspace about.hbs` fails at baseline on `webpki-roots` 1.0.8 (`CDLA-Permissive-2.0` not accepted in `about.toml`). The committed `NOTICE` predates the Dioxus migration. Accepting a license is a policy decision, so it is recorded as a new-story candidate in `deferred-work.md`.
- **e2e locator fix:** `getByLabel(name, { exact: true })` does not resolve wrapped `select` controls; the stance and statement loops in `e2e/{alignment-stance,consensus}.spec.ts` now use `getByRole("combobox" | "textbox", { name, exact: true })`.
- **Verification (main session):** Rust 1.99.0 (`b940084d7`), with `CARGO_TARGET_DIR=/mnt/build/cargo` and k3d PostgreSQL 18.6 (test role).
  - `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings`: exit 0.
  - wasm32 web clippy: exit 0.
  - `cargo test -p ideapot-adapters --no-run`: exit 0.
  - `cargo fmt --check`: pass.
  - `cargo test --workspace --no-fail-fast`: 541 passed, 0 failed, 28 ignored. This includes the 7 new web unit tests.
  - `cargo xtask verify`: ALL GUARDS PASSED. `cargo xtask check-license-headers`: PASS.
  - `cargo xtask conformance`: both backends passed; normalized transcripts identical.
  - `cargo test -p ideapot-adapters --features pg -- --ignored`: 25 passed, 1 failed. The failure was `pg_access_upgrade` with SQLSTATE 42501 in the shared `postgres` database (environment). It passed when rerun in a role-owned scratch DB.
  - `cargo test -p ideapot-cli -- --ignored`: 2 passed.
  - `dx bundle --release --platform web --package ideapot-server --out-dir /tmp/ideapot-1.13-dist`: produced `server` and `public/`, with 2.2 MB WASM.
  - Native e2e used a release test-kit server next to that `public/`, on a fresh DB seeded with demo then tracer.
    - First full run: 14 passed and 5 failed, at host load average 57–120. Two failures were the select-locator bug above. Three were hydration and live-refresh timeouts in `partial-perspective` and `sharing`, which passed when rerun alone.
    - After the locator fix: full suite 19 passed in 11 specs; `alignment-stance`, `topic-workbench` and `consensus` with `--repeat-each=3`: 15 passed.
  - Docker is unavailable, so the image build, `rust:1.99-bookworm` and the compose e2e profile were not run.

## Plan Change Log

## Review Triage Log

### 2026-10-23 — Review pass
- verdicts: 1 findings — high 0, medium 1, low 0, false 0, maybe-false 0
- findings:
  - `[medium]` `[patch]` `crates/web/src/workbench.rs` `SERVER_FIELD_ERRORS` mapped only application strings. Two reachable S-02 field rejections come from domain `ClaimError` Display strings (`crates/domain/src/claim.rs:217,219`), which `domain_error` (`crates/application/src/services/workbench.rs:891-893`) passes through unchanged:
    - Record claim as Verified fact with a review result but no evidence. The application checks only the result first (`workbench.rs:1242-1251`), so the domain returns `verified facts require at least one readable evidence item`.
    - Review claim to Conditional assumption without a condition. The application never checks the condition on review (`workbench.rs:1284-1295`), so the domain returns `conditional assumptions require a confirmation condition`.
    - Neither linked a field. Fix applied by the implementer: both exact strings now map to "Readable evidence" and "Confirmation condition". `e2e/topic-workbench.spec.ts` now asserts Review result, the "Readable evidence" group and Confirmation condition linkage. All gated commands were re-run and the native suite passed 19 and 15.

## Design Notes

**Field errors.** Each form keeps `field_errors: Signal<Fields>` (field name → inline text) and passes it to every control together with its `feedback_id`:

```rust
TextField { name: "Reason", fields, errors: field_errors, scope: feedback_id.clone(), multiline: true }
// in the control
let error = errors.read().get(name).cloned();
let error_id = format!("{scope}-{}-error", slug(name)); // lowercase, non-alphanumerics → '-'
// control: aria-invalid="true" + aria-describedby=error_id only when error is Some
// after the label: if let Some(text) = error { p { id: "{error_id}", "{text}" } }
```

The S-02 server map is a `const` table of `(exact server message, field name)` pairs taken from the application strings in Code Map. Examples: `("Purpose is required", "Purpose")`, `("A verified fact requires readable evidence", "Readable evidence")`. A message for a field the current mode does not render marks nothing.

**New story candidates** for `deferred-work.md`. Each line names its source:
1. `ProjectionStorePort` integration (Q1 = C; existing entry).
2. SQLx 0.9 migration (Q2 = C; tracer plan :157).
3. Durable event identity and the AD-7 envelope (existing entries; planned "before entry 11", never created).
4. Model-prompt instruction/data split (existing, story 1.6).
5. Stale marking of AI-derived content (existing, story 1.11).
6. Revision of Only me materials (existing, story 1.11).
7. Topic-scoped commit guard and the S-07 invalidation cause (existing, story 1.11).
8. S-02 draft retention on transient read failure (existing, story 1.11 review).
9. A→B→A stale AI-response reproduction (existing, story 1.2).
10. Presence-library retirement AD (existing, story SSE).
11. I7 updates to requirements, constraints, desired outputs and product owner (`story-tracer-plan.md:159`; no entry covers them).
12. CI compose e2e job (architecture Consistency Conventions "CI는 compose e2e profile로 돌린다" (CI runs the compose e2e profile); `ci.yml` has none).

## Verification

**Commands:** (after `. "$HOME/.cargo/env"`, with `CARGO_TARGET_DIR=/mnt/build/cargo`; for PostgreSQL use `set -a; . ./.env.k3d; set +a` with `PGUSER=$IDEAPOT_TEST_PGUSER PGPASSWORD=$IDEAPOT_TEST_PGPASSWORD`)
- `rustc --version` -- expected: `rustc 1.99.0`
- `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` -- expected: exit 0
- `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` -- expected: exit 0
- `cargo test -p ideapot-adapters --no-run` -- expected: exit 0
- `cargo test --workspace` -- expected: pass (PostgreSQL tests ignored)
- `cargo fmt --check`, `cargo xtask verify`, `cargo xtask check-license-headers` -- expected: pass
- `cargo xtask conformance` -- expected: both backends pass with identical transcripts
- `cargo test -p ideapot-adapters --features pg -- --ignored` and `cargo test -p ideapot-cli -- --ignored` against the test role -- expected: pass
- Native Playwright, full suite (README "AI session configuration and e2e"), then `alignment-stance`, `topic-workbench` and `consensus` with `--repeat-each=3` -- expected: all pass

**Manual checks (if no CLI):**
- Docker is unavailable, so the image build, `rust:1.99-bookworm` and the compose e2e profile cannot run here. Report them as not run.

## Auto Run Result

**Summary:** The refactor sweep closed the cleanup that the demo epic's plans and reviews had deferred.
- **Lint gate:**
  - Fixed 13 native lints in test targets (`--all-targets` with `pg`) and 2 wasm32 web lints. `pg_projection` now requires the `pg` feature.
  - The CI clippy job lints all targets with `pg`, and the wasm job runs web clippy.
- **Toolchain:**
  - Rust is pinned to 1.99.0 in `rust-toolchain.toml`, both workflows, the `Dockerfile` (`rust:1.99-bookworm`) and `docs/dependencies.md`.
  - New 1.99 lints were fixed: three `as_chunks` rewrites, and a lockfile-only `async-trait` 0.1.89 → 0.1.92 bump (adds `syn` 3.0.9) that ends the `double_must_use` false positive from its expansion.
- **Image:** `dx bundle --release`. A local release bundle produced `public/` with 2.2 MB WASM, against the 81 MB debug bundle.
- **Accessibility (S-02, S-07, S-08):**
  - `TextField` and `Choice` render a role-less inline error after the label and get `aria-invalid` plus `aria-describedby` only while invalid. The file input, date input, claim selects and the evidence fieldset do the same.
  - Client checks set per-field errors. On S-02, exact server and domain validation messages map to their field.
  - Editing a field clears its error; success and explicit reload clear all of them. Form-level feedback text and roles are unchanged.
  - S-07 "Meaning still unclear" checkboxes are named per question.
- **Records:** `deferred-work.md` closes the tracer image/Compose evidence entry and the form-linkage entry, and retargets `ProjectionStorePort` and durable identity. It lists 13 new-story candidates: Q1 = C, Q2 = C, the pushed-out feature work, a CI compose e2e job, and the pre-existing license-gate failure.

**Files changed:**
- `rust-toolchain.toml`, `.github/workflows/ci.yml`, `.github/workflows/determinism.yml`, `Dockerfile`, `docs/dependencies.md` — Rust 1.99.0 pins, wider clippy gate, release bundle.
- `Cargo.lock`, `NOTICE` — `async-trait` 0.1.92 and `syn` 3.0.9 lines.
- `crates/adapters/Cargo.toml` — `pg_projection` requires `pg`.
- `crates/domain/src/deliberation/round.rs`, `crates/adapters/tests/pg_persistence_conformance.rs`, `crates/application/tests/{persistence_conformance,agreement,sharing}.rs`, `crates/server/tests/{runtime_features,topic_context_change_access}.rs` — test-target lint fixes using scoped allows with reasons, plus bind-before-lock in `agreement.rs`.
- `crates/adapters/src/pg/ledger.rs`, `crates/application/src/testkit/conformance/persistence.rs`, `crates/domain/tests/round_opened_golden.rs` — `as_chunks` for the 1.99 lint.
- `crates/web/src/components/{comment_card,document_view}.rs` — wasm lint fixes.
- `crates/web/src/workbench.rs` — shared control error linkage, `FieldError`, S-02 client and server field errors with unit and SSR tests.
- `crates/web/src/{understanding,agreement}.rs` — S-07 and S-08 field errors with unit tests, and per-question checkbox names.
- `e2e/{alignment-stance,topic-workbench,consensus}.spec.ts` — browser assertions for linkage and lifecycle, plus the new checkbox names.
- `README.md` — clippy commands and an inline-error note for S-02, S-07 and S-08.
- `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` — closures, retargets and new-story candidates.

**Review findings:** quick lens, 1 finding.
- Patches applied: 1 `medium` (unmapped domain validation strings).
- Deferred: none.
- Rejected: none.

**Follow-up review recommendation:** `false`. First pass; patched high 0, medium 1, low 0.

**Verification (final tree):**
- Environment: Rust 1.99.0, `CARGO_TARGET_DIR=/mnt/build/cargo`, k3d PostgreSQL 18.6 test role.
- `cargo fmt --check`: pass.
- Gated clippy (all targets with `pg`), wasm32 web clippy and `cargo test -p ideapot-adapters --no-run`: exit 0.
- `cargo test --workspace --no-fail-fast`: 541 passed, 0 failed, 28 ignored.
- `cargo xtask verify`: ALL GUARDS PASSED. License headers: PASS.
- `cargo xtask conformance`: identical transcripts.
- PostgreSQL ignored tests: 26 passed. `pg_access_upgrade` needs a role-owned database; it passed in a scratch DB.
- CLI ignored tests: 2 passed.
- Native release test-kit server, fresh DB with demo then tracer seed: full Playwright suite 19 passed in 11 specs; `alignment-stance`, `topic-workbench` and `consensus` with `--repeat-each=3`: 15 passed.

**Residual risks:**
- Docker is unavailable here. The image build on `rust:1.99-bookworm` (tag confirmed on Docker Hub) and the compose e2e profile were not run.
- The `dx bundle --release` layout was verified locally only.
- The license gate (`cargo about`) already fails at baseline on `webpki-roots` (`CDLA-Permissive-2.0`), and `NOTICE` is stale beyond the two lines updated here. This is recorded in `deferred-work.md`.
- S-02 server-message linkage depends on exact application and domain strings. If a string changes, the field link is lost silently; the form-level alert stays.
- Under host load average above 50, `partial-perspective` and `sharing` hit hydration and live-refresh timeouts once. They passed when rerun.
