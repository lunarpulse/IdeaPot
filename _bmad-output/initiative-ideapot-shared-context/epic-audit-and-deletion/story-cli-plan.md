---
title: '8.19 The operator CLI runs the removal once after it accepts a deletion request'
type: 'feature'
ticket: '19'
created: '2026-12-18'
status: 'done'
baseline_revision: 'ded2c51d392f5615eaa5de466691fec4b3c23dfc'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter','edge-case-hunter','verification-gap','intent-alignment']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/epic-audit-and-deletion.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-9-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** Since 8.9 the server runs the removal (stored texts, then file keys) once right after it accepts a `RequestMaterialDeletion`. The operator CLI (`ideapot-cli admin workbench --as <handle> --command <file>`) commits the same command and stops: a request made there leaves everything stored until somebody presses "Check again", and the operator's output says nothing about where the deletion stands.

**Approach:** After `admin workbench` has committed a `RequestMaterialDeletion` (and printed its unchanged JSON result), the CLI runs the same removal once as the same principal and prints the judged stage as one closed-code line on stderr. A removal that fails, times out or cannot be read never changes the request's success or the JSON result, never marks the request complete, and prints a closed `unreadable` code instead of a guessed stage.

## Boundaries & Constraints

**Always:**

- The removal scope is the server's: `ideapot_application::services::deletion_progress` (the gate is `material_read` answering `Pending`, so the requester or a persisted administrator; everyone else is `NotFound` and nothing is removed). The CLI calls `retry_removal` (remove, then read the judgment); it adds no authority rule, no retry loop, no periodic pass and no exception for a requester who left the topic.
- The pass is bounded by the same limit as the server's (20 seconds). The server's constant moves to the application crate (`REMOVAL_PASS_LIMIT`) so both callers read one value.
- Order and exit status: the commit, then the unchanged `println!` of the result JSON on stdout, then the removal, then one stderr line. The command exits 0 whenever the request was committed, whatever the removal did. A failed commit prints no stage line and runs no removal.
- The line is `deletion-removal: stage=<removing|remaining|confirmed|unreadable>` followed, for the three judged stages, by ` reasons=<codes>`: the closed reason codes of the judgment in the fixed order of `DeletionReasonWire` (`texts-not-removed`, `blobs-not-removed`, `trace-incomplete`, `record-not-durable`, `copy-retained`, `inventory-unattested`), comma-joined, or `none`. `unreadable` has no reasons and means the stage could not be read (any error or the time limit): no stage is guessed and the removal is not reported as done. The line carries closed codes only: never an id, a title, a label or a store message.
- Only `RequestMaterialDeletion` triggers the pass (a replayed command included: the removal is idempotent). Every other action's output is byte-for-byte as before.
- The blob store is opened once in its deleting role (`blob_eraser_from_env`) and also serves the command (`BlobStorePort` upcast): a store that cannot be opened still stops the command before it commits, as today.
- The recovery record handle for the judgment is `recovery_s3::record_from_env()`; unset means `record-not-durable`, as on the server.

**Never:** a flag, environment variable or other way to skip or schedule the removal; a daemon or scheduler; a change to `services/deletion_progress.rs` behaviour, the wire, ledger events, the server's removal beyond sharing the limit constant, or `deletion-*` commands; the stage line on stdout (stdout stays one JSON value for the `admin workbench` consumers in README and e2e); printing a guessed stage when the read failed.

## I/O & Edge-Case Matrix

| Scenario | State | Output / effect |
|---|---|---|
| Accepted request, removal and judgment succeed | text material, no operator statements | JSON on stdout, exit 0, stderr `deletion-removal: stage=remaining reasons=inventory-unattested` (recovery record configured), stored texts gone |
| Everything the judgment needs is in place | no copies, both inventories attested, trace complete, record durable | `stage=confirmed reasons=none` |
| File material whose key stays in the store the operator's blob settings point away from | key still present when the judgment reads | `stage=removing reasons=blobs-not-removed` (plus any other open reasons), exit 0, request stands, status incomplete |
| The removal or the judgment errs or exceeds the limit | any | `deletion-removal: stage=unreadable`, exit 0, JSON unchanged |
| Not the requester or a persisted administrator | gate says `NotFound` | commit would already have refused; no removal, no line |
| Any other workbench action | register, revise, ... | stdout and stderr exactly as before |
| Repeating the same command id | replayed result | same JSON; the removal runs again and is idempotent |

</intent-contract>

## Code Map

Baseline `ded2c51`.

- `crates/application/src/services/deletion_progress.rs` -- `retry_removal(workbench: &TopicWorkbenchService, ports: DeletionProgressPorts, principal: Uuid, topic, material) -> Result<DeletionProgressWire, WorkbenchError>`; `remove_requested` is the server's remove-only call. Add `pub const REMOVAL_PASS_LIMIT: std::time::Duration = Duration::from_secs(20)` and re-export it from `lib.rs` beside `remove_requested`. Behaviour untouched.
- `crates/web/src/workbench.rs` -- `remove_after_request` and `REMOVAL_AFTER_REQUEST_LIMIT` (~l.294-330): use `ideapot_application::REMOVAL_PASS_LIMIT` and delete the local constant. Nothing else.
- `crates/cli/src/main.rs` -- `admin_workbench` (~l.1448): detect `WorkbenchActionWire::RequestMaterialDeletion { material_id }` before `request` moves; replace `blob_store_from_env` with `blob_eraser_from_env` (`let eraser = ...?; let blob_store: Arc<dyn BlobStorePort> = eraser.clone();`); after `println!` of the result call the removal below and `eprintln!` its line; `backend.finish()` stays last. `Backend` fields: `workbench`, `access`, `content`, `eraser`, `retention`, `ai_session`, `ledger_reader`, `data_processing`, `commit`.
- `crates/cli/src/deletion.rs` -- add `pub(crate) async fn removal_after_request(backend: &Backend, blobs: Option<&dyn BlobEraserPort>, principal: Uuid, topic_id: Uuid, material_id: Uuid) -> String`: build `TopicWorkbenchService::new(backend.workbench.clone(), backend.access.clone(), backend.content.clone(), Arc::new(SystemClock::default()))`, ports through `recovery::replay_ports`/`erasure_ports` plus `tracker: backend.retention.as_ref()` and `record` from `record_from_env()` (an `Err` there is `unreadable`), run `retry_removal` in `tokio::time::timeout(REMOVAL_PASS_LIMIT, ..)`, and format with a pure `fn removal_line(outcome: Option<&DeletionProgressWire>) -> String` (`None` = unreadable). Put the stage and reason code strings in two small `const fn`s over the wire enums. Unit tests in the module's `tests` for every stage, every reason code and order, `none`, and `unreadable`.
- `crates/cli/tests/workbench_deletion_removal.rs` (new) -- process test on a Turso dev ledger file like `recovery_unproven.rs` (loopback recovery-record stub is optional: without a record the line carries `record-not-durable`). Seed a topic with one text material through `ideapot-cli seed` (see `seed_rerun.rs` fixture types), run `admin workbench` with a `RequestMaterialDeletion`, and assert: exit 0, stdout is the JSON result, stderr has the `deletion-removal: stage=` line, the material's stored body is gone (`TursoCommit::get`), `deletion-status` shows `texts=removed`; a second run of another action prints no `deletion-removal` line; a request whose blob key sits outside the configured blob dir (a file material) yields `blobs-not-removed`/`removing` while the request stands. If seeding a file material through the CLI proves impossible, cover the `removing` stage with the `removal_line` unit test and the application tests that exist, and say so in Implementation Notes.
- `crates/application/tests/deletion_progress.rs` -- already holds the faulty-store and blob cases; add nothing unless a matrix row has no covering test (a failing text store: `Removing` + `texts-not-removed` and the request's own events unchanged).
- `e2e/deletion-audit-flow.spec.ts`, `e2e/support.ts` -- see the next section.
- Records: `docs/pilot-operations.md` (the 8.9 paragraph near "The automatic removal after a request", the 8.12 "Deletion flow" bullet, the operator CLI section), `README.md` (~l.5330, the `admin workbench` example: one sentence, the line is on stderr), `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` (8.9 risk (a) and the 8.12/8.9 hand-off lines that say the CLI run leaves removal to the row; add an 8.19 section; mark resolved lines in place).
- Do not touch: `domain`, wire, ledger codec, `recovery_*`, `deletion_completion.rs`, `content_erasure.rs`, `blob_erasure.rs`, the web screens and `i18n`.

### The e2e (`e2e/deletion-audit-flow.spec.ts`)

The spec used to request through the CLI and then observe "Removing" with nothing removed. After this change a CLI request is removed at once, so the flow changes and the operator's refusal cases need a real unremoved state:

1. Request A through `cliOutcome(["admin","workbench",...])` (new small helper that writes the command file like `support.workbench` but returns code, stdout and stderr; `support.workbench` itself stays). Assert exit 0, stdout parses as the result JSON, stderr contains `deletion-removal: stage=remaining reasons=inventory-unattested` and not `record-not-durable`. The owner's row is read after that: stage "Removal confirmed, steps remain", reason `unattested`, no `texts` reason, `deletion-status` exit 19 with `texts=removed`. The browser "Check again" step still runs once afterwards (a no-op repeat: same stage, status notice) so the row's retry and its announcements stay covered.
2. Real unremoved state for the refusals: register a small PDF material C (an uploaded original, `%PDF-` header bytes, as `attachments.spec.ts` does; upload with the owner page's `page.request.post(.../attachments?filename=)` and register through `admin workbench` with the returned reference as `attachment`), then request C's deletion through the CLI with `IDEAPOT_BLOB_BACKEND=local` and an empty `IDEAPOT_BLOB_DIR` temporary directory in that command's environment only. The CLI removes the texts and finds the key absent in the store it was pointed at, while the compose object store still holds it, so the judgment read by the operator's `deletion-status` (default environment) says `blobs=present`, `blobs-not-removed`, exit 19. `deletion-copy attest` on C's request is refused with exit 21 and changes nothing (status line byte-identical before and after). Then the owner's browser "Check again" on C's row removes the key through the server and the row leaves `Removing`.
3. The rest (copy registration, early `gone` refusal 20, attest of both kinds on A, Korean pass, `Confirmed`, recovery commands, checkpoint case) stays on A. The "attest before the removal is read, exit 21" assertion moves to C. Every locator for the old S1 "Removing" state on A is dropped; `deletionStage` and message constants in `support.ts` are reused, not duplicated.
4. If the object-store key cannot be made to diverge this way, report the exact reason in Implementation Notes and keep the application and process tests as the only coverage of that refusal; do not fake the state.

## Tasks & Acceptance

**The implementation agent only edits files (CONVENTIONS `Delegated edits`): no cargo, compiler, formatter, test or compose run. It names every changed e2e spec in its report.**

**Execution:**
- [ ] `crates/application/src/services/deletion_progress.rs`, `crates/application/src/lib.rs`, `crates/web/src/workbench.rs` -- shared `REMOVAL_PASS_LIMIT`.
- [ ] `crates/cli/src/deletion.rs`, `crates/cli/src/main.rs` -- the removal pass, the line, the unit tests.
- [ ] `crates/cli/tests/workbench_deletion_removal.rs` -- process test.
- [ ] `e2e/deletion-audit-flow.spec.ts`, `e2e/support.ts` -- the flow above.
- [ ] `docs/pilot-operations.md`, `README.md`, `deferred-work.md` -- records.

**Acceptance Criteria:**

- Given a topic with a text material, when the operator runs `admin workbench` with a `RequestMaterialDeletion` the requester may make, then the command exits 0, stdout is the unchanged result JSON, the stored text is gone, and stderr has one `deletion-removal: stage=... reasons=...` line naming the judged stage.
- Given a removal that fails, times out or cannot be judged, when the request was committed, then the command still exits 0 with the same JSON, the line says `stage=unreadable` (or `removing` with its reasons when the read succeeded), and `deletion-status` does not report complete.
- Given any other workbench action, when it runs, then nothing about its output changes and no removal runs.
- Given the compose stack on PostgreSQL and on Turso, when `deletion-audit-flow.spec.ts` runs, then it sees the new stage line after a CLI request, a real unremoved request refuses the operator's inventory statement with exit 21 and writes nothing, and the rest of the flow still ends at "Deletion confirmed".
- Given the server and the CLI, when either runs the removal after a request, then both read the same time limit.

## Implementation Notes

- The implementation ran as edit-only `omp -p` children (read, edit, write, grep, glob); the main session ran every compiler, formatter, test and compose stack (logs under `/tmp/b819`, `RUST_LOG=warn`, inherited `CARGO_TARGET_DIR`, a run-owned copy of `.env` with `TRACER_SCOPE_ADMIN_PASSWORD` through `COMPOSE_ENV_FILES`).
- The first process test failed: a deletion request is refused unless the recovery record is configured (`recording_commit`), so the test now starts the loopback S3 stub (moved unchanged into `crates/cli/tests/support/mod.rs`, shared with `recovery_unproven.rs`) and the expected line is `stage=remaining reasons=inventory-unattested`. `seed` needs two accounts, so the fixture keeps a second, non-member account.
- The e2e helper `workbenchOutcome` lives in the spec (not `support.ts`): it is used only there and `support.workbench` stays as it was. The e2e's file material C is registered through the CLI from an upload of the owner's session; its removal gap is made by running its request CLI with `IDEAPOT_BLOB_BACKEND=local` and an empty `IDEAPOT_BLOB_DIR` for that command only (the CLI finds the key absent there and reports `remaining`, while the stack's object store still holds it), which gives the operator's `deletion-status` `blobs=present` and the `attest` refusal (exit 21) a real unremoved request.
- `crates/cli/Cargo.toml` gained tokio's `time` feature (the CLI calls `tokio::time::timeout` itself).
- The Code Map said a record handle that fails to open is `unreadable`; review changed that: a record setting that cannot be opened is judged `record-not-durable` and the removal still runs (as on the server). The `stage=unreadable` mapping (`bounded_outcome`) is covered by a unit test; a process test of it is not possible because a removed member's replay is refused before it answers (`material_deletion.rs` `authorize`), so no deterministic gate failure exists after a committed request.
- Not driven through the process: the `removing` stage (the `ideapot-cli seed` fixture registers Markdown only). It is covered by the `removal_line` unit tests, the application `retry_removal` tests (a failing text store and the blob branch already stay `Removing`) and the e2e's file material C.

## Plan Change Log

## Review Triage Log

### 2026-12-18 — Review pass
- verdicts: 20 findings (blind 12, edge 5, gap 3) — high 0, medium 1, low 13, false 6, maybe-false 0 (intent-alignment lens: descriptive, not counted; its divergences are in the last row)
- findings:
  - `[low]` `[patch]` A malformed recovery-record setting skipped the removal (`record_from_env().ok()?`) (blind, edge) — the removal now runs regardless and the judgment says `record-not-durable`, as on the server (`unwrap_or(None)`).
  - `[low]` `[reject]` `stage=unreadable` is easy to misread and the exit stays 0 (blind) — by design: the contract is that a committed request exits 0; the docs say to read `deletion-status` for where it stands and the closed code never claims a stage.
  - `[medium]` `[patch]` The `unreadable` path (error, gate refusal, timeout) had no test (blind, edge claim, gap) — `bounded_outcome` is the one place the mapping lives and a unit test drives an error, a refusal, a pass over the limit and a kept judgment; a process test is impossible because a removed member's replay is refused before it answers (`material_deletion.rs` `authorize`, found by reading the code).
  - `[low]` `[reject]` The failing-commit, persisted-administrator and `removing` rows have no process test (blind) — a failing commit cannot print a line by construction (the `println!` and removal follow `?`); the `removing` stage is covered as written in Implementation Notes; the administrator case shares the gate the application tests already cover.
  - `[low]` `[patch]` `OBSERVER_HANDLE` was a dead fixture account (blind) — the account is required by `seed` (two accounts) and is now named for that reason; the unused observer constant and password were removed.
  - `[low]` `[patch]` `every_stage_has_its_closed_code_and_no_id` asserted what `removal_line` cannot violate (blind) — the vacuous assertion was dropped and the test renamed.
  - `[low]` `[patch]` The e2e's C line assertion accepted both `removing` and `remaining` (blind, gap other) — pinned to `stage=remaining reasons=inventory-unattested`, which both compose stacks passed.
  - `[false]` `[reject]` The e2e premise (the key diverging) is unproven and C's open request could break the later recovery assertions (blind, gap other) — both compose runs passed, including `deletion-status` `blobs=present` and the recovery commands.
  - `[low]` `[patch]` Records say nothing was compiled or run (blind, intent) — the 8.19 deferred section now records the verification; the plan record is this log and the result below.
  - `[low]` `[patch]` `REMOVAL_PASS_LIMIT` is documented as bounding one removal pass but the CLI also bounds the judgment (blind) — the doc says so.
  - `[false]` `[reject]` The stub move may leave unused imports or compile only through `dead_code` (blind) — `cargo clippy --all-targets -D warnings` and both test binaries ran clean.
  - `[false]` `[reject]` The `Arc<dyn BlobEraserPort>` to `Arc<dyn BlobStorePort>` upcast may not compile (blind) — it compiles on the repo's toolchain (the same upcast is already in `blob_backend`).
  - `[low]` `[reject]` README omits exit 0 for `unreadable` and replay (blind) — the README sentence points at `docs/pilot-operations.md`, which states both; a longer README note would restate it.
  - `[low]` `[reject]` `workbenchOutcome` duplicates `support.workbench` and the plan listed `support.ts` (blind) — one use in one spec; `support.workbench` returns only stdout and must not change for the other callers.
  - `[false]` `[reject]` The plan file name does not match the ticket (blind) — the name is the `plan` path `tickets.py find` returned.
  - `[low]` `[reject]` `eprintln!` panics on a closed stderr and `finish()` failure turns a committed request into a nonzero exit (edge) — every CLI command in this file prints the same way; guarding a closed stderr adds code for a state the operator's own shell creates.
  - `[low]` `[reject]` A timeout mid-pass prints a bare `unreadable` though texts may be gone (edge) — the closed code says only that the stage was not read; `deletion-status` shows texts and keys.
  - `[low]` `[reject]` A replay whose gate fails prints `unreadable` although the matrix says no line (edge claim) — the replay is refused before it answers (`authorize` precedes the idempotency lookup), so no such state exists; the matrix row describes a refused request.
  - `[false]` `[reject]` `REMOVAL_PASS_LIMIT` is not asserted at either caller (gap, noted by the lens itself as no finding) — both read the one constant; the compiler enforces it.
  - `[false]` `[reject]` The e2e relies on a key divergence nobody ran (gap other) — see the premise row; both compose runs passed.
- Intent-alignment lens: descriptive. It named five readings and found the diff implements the process-surface reading with "remove, then judge" (R1 with R4): the stage line is on stderr (stdout and the result wire untouched, as the consumers parse it), the logic lives in the CLI crate and the application only shares the limit constant, "same scope" is the same gate and removal function with the CLI's own blob settings, and the failure expectation is covered by a unit test of the mapping and by the existing application tests, not by a process test (it cannot be produced deterministically). The `removing` stage and the operator's refusal in an unremoved state are exercised by the compose e2e on file material C, whose gap is made through the CLI's blob settings.

## Auto Run Result

**Done.**
- **Scope:** `ideapot-cli admin workbench` now runs the removal once after it commits a `RequestMaterialDeletion`, as the same principal and through the server's gate and removal (`retry_removal`: remove, then read the judgment), bounded by the shared `REMOVAL_PASS_LIMIT` (20 s). The unchanged result JSON goes to stdout first; one stderr line, `deletion-removal: stage=<removing|remaining|confirmed|unreadable> reasons=<closed codes|none>`, names the judged stage. A failing, timed-out or unreadable pass prints `stage=unreadable` (no guessed stage), never changes the exit status (0 for a committed request) or the JSON, and never marks the request complete. Every other workbench action prints what it printed before. No flag, scheduler or authority change.
- **Files changed:** `crates/application/src/services/deletion_progress.rs`, `lib.rs` (`REMOVAL_PASS_LIMIT`); `crates/web/src/workbench.rs` (reads it); `crates/cli/src/deletion.rs` (`removal_after_request`, `bounded_outcome`, `removal_line`, unit tests), `main.rs` (`admin_workbench`), `Cargo.toml` (tokio `time`); tests `crates/cli/tests/workbench_deletion_removal.rs` (new), `tests/support/mod.rs` (new, the loopback S3 stub moved out of `recovery_unproven.rs`), `recovery_unproven.rs`; `e2e/deletion-audit-flow.spec.ts`; `README.md`; `docs/pilot-operations.md`; `deferred-work.md` (8.9 risk (a), 8.12 seam (c) resolved, new 8.19 section); this plan.
- **Review breakdown:** patches 7 rows (1 medium, 6 low; none high), deferred 0, rejected 13 rows (6 false, 7 low) with reasons in the log.
- **Follow-up review recommended:** false. One medium patch (the `unreadable` mapping test) and no high; every patched path was re-run after the patch round (clippy, CLI tests, both compose stacks).
- **Verification (after the last edit, `RUST_LOG=warn`, logs under `/tmp/b819`):** `cargo fmt --all --check` exit 0; `cargo clippy -p ideapot-application -p ideapot-adapters -p ideapot-domain -p ideapot-wire -p ideapot-web -p ideapot-server -p ideapot-cli --features ideapot-adapters/pg,ideapot-adapters/turso,ideapot-adapters/s3,ideapot-adapters/local_fs,ideapot-web/server,ideapot-server/server --all-targets -- -D warnings` exit 0; `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` exit 0; `cargo test -p ideapot-cli` exit 0 (52 unit, 30, 2, 2, 2 passed, 3 ignored as before); `cargo test -p ideapot-application --test deletion_progress --test deletion_completion` exit 0 (15 and 9 passed); `cargo test -p ideapot-web --features server` exit 0 (1571 passed); `deletion-audit-flow.spec.ts` in the compose PG stack (`scripts/verify-browser.sh ... pg --project=existing deletion-audit-flow.spec.ts`, run-owned env file through `COMPOSE_ENV_FILES`, `check:helpers` 0 violations and `typecheck` inside the run) exit 0, 2 passed, and the same on the Turso stack exit 0, 2 passed; stacks taken down. Mutation: disabling the removal call in `admin_workbench` made the process test fail (`stderr` had no `deletion-removal` line); restored. `cargo xtask verify` exit 0 with the plan `done` (`Plan record hygiene ... PASS`, `ALL GUARDS PASSED`); `tickets.py status epic-audit-and-deletion` reports no problems and ticket 8.19 `done`.
- **Residual risks:** the `removing` stage is not driven through the CLI process (seed registers Markdown only): it rests on the `removal_line` and `bounded_outcome` unit tests, the application tests and the e2e's file material C, whose key gap is made with the CLI's own blob settings; the `unreadable` path cannot be produced deterministically after a committed request (the replay of a removed member is refused first), so the unit test of the mapping is its only proof; a CLI pass that fails or times out leaves removal to the requester's "Check again" (no scheduler); a deployment whose CLI blob settings point at another store leaves file keys until the requester checks again; the CLI's stage line is stderr-only by design.

## Design Notes

The CLI uses `retry_removal` (remove, then judge) rather than the server's `remove_requested`: the server's answer is a JSON result and the row reads the judgment later; the CLI has no later screen, so its one-shot output is the only place the stage can be shown. Both go through the same gate and the same `remove` function, so the scope is one code path.

The stage line is on stderr because stdout of `admin workbench` is one JSON value that README and the e2e `workbench` helper parse; a second stdout line would break them.

## Verification

Logs under `/tmp/b819`, `RUST_LOG=warn`, inherited `CARGO_TARGET_DIR`, original exit codes kept.

**Commands:**
- `cargo fmt --all`; `cargo clippy` (`-D warnings`, `--all-targets`, application, adapters, wire, web, server, cli, all features as in the 8.9 plan) and the web wasm clippy.
- `cargo test -p ideapot-cli` (unit and the new process test), `cargo test -p ideapot-application --test deletion_progress --test deletion_completion`, web unit tests with `--features server`.
- `e2e`: `check:helpers` and `typecheck` for `deletion-audit-flow.spec.ts` and `support.ts`; `deletion-audit-flow.spec.ts` in the compose PG and Turso stacks (run-owned env file, one stack at a time, taken down afterwards).
- `cargo xtask verify`.
- Mutation: removing the call to `removal_after_request` in `admin_workbench` fails the process test and the e2e's stage assertion.
