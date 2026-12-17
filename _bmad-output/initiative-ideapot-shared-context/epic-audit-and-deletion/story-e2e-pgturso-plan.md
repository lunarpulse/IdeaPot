---
title: '8.12 통합 e2e: 파일럿 프로필과 PG·Turso에서 삭제·복구·감사 검증'
type: 'feature'
ticket: '12'
created: '2026-12-17'
status: 'done'
baseline_revision: 'bd87ed2f957762b6b64c3aa9b7cbb1ca10710161'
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
deferred:
  - summary: >-
      The AI "deletion requested" reason is shown to a share recipient who cannot see the material, so that recipient learns a deletion was requested.
    evidence: |-
      Epic-end seam review (8.3 x 8.1/8.9): `ai_impact.rs` `deletion_derived` is independent of the reader; `deletion-dependents.spec.ts` asserts the recipient sees it by 8.3's design, while 8.9 says the fact must not reach other members. Needs the owner's decision.
    location: >-
      crates/application/src/services/ai_impact.rs
    severity: medium
  - summary: >-
      An orphaned recovery-record effect (request whose commit never landed) is also produced by a version conflict or a cancelled server function and erases text on `recovery-apply`.
    evidence: |-
      Epic-end seam review (8.7 x 8.9): the record is written before the commit and a retry has a new command id, so the abandoned effect keeps its own cause.
    location: >-
      crates/application/src/recovery_commit.rs:62
    severity: medium
  - summary: >-
      A request made through the CLI gets no automatic removal and a requester who left the topic cannot run the pass.
    evidence: |-
      Seam review (8.9 x 8.5-8.7): the only callers of the removal are the gated progress functions and `recovery-apply`.
    location: >-
      crates/application/src/services/deletion_progress.rs
    severity: low
  - summary: >-
      A revision upload reserved before a deletion request leaves bytes outside the removal list until the reservation is reclaimed.
    evidence: |-
      Seam review (8.6 x attachments): blob keys are derived from ledger attachments only.
    location: >-
      crates/application/src/services/deletion_targets.rs
    severity: low
  - summary: >-
      The S-05 progress row remounts when the list catches up to the request, dropping an in-flight check's state and button focus briefly.
    evidence: |-
      Seam review (8.9): `SourceRecord` and `MaterialSlot` render the row at two tree positions; the answer converges by re-reading.
    location: >-
      crates/web/src/materials.rs:964
    severity: low
---

<intent-contract>

## Intent

**Problem:** Entries 8.1–8.11 each proved their part with unit, conformance and single-feature browser tests. Nothing yet drives one synthetic deletion end to end the way the pilot will meet it: request, a removal that is not yet confirmed, a retry, the operator's copy statements and their refusals, the recovery record, and only then "Deletion confirmed" on the requester's row; nor does anything run the operator's signed-checkpoint verification (`verify-ledger`) in the compose stacks, on both backends, with a tampered test copy failing and only it. 8.9 recorded that the browser reached only `Remaining` because `Confirmed` needs the operator's statements; 8.10 handed over the four verify-ledger cases (signed prefix, append, tamper, forged signature) to this entry.

**Approach:** One new e2e spec (`e2e/deletion-audit-flow.spec.ts`), registered for the normal compose profiles (PG `e2e`, Turso `turso-e2e`) and for the `pilot-https` project (pilot deployment profile over HTTPS, PG). Test 1 drives the whole deletion flow with synthetic text through the browser (requester row) and the real operator CLI (`deletion-status`, `deletion-copy`, `recovery-check`, `recovery-apply`), asserting at each step what the requester can and cannot see, with the experience floor at both contracted widths. Test 2 runs the checkpoint verification on a scratch synthetic ledger of the stack's own backend: signed prefix, append, forged and altered copies of the signed file, and a tampered ledger copy (fails only while tampered, passes again once restored), and records the exit codes and output lines.

## Boundaries & Constraints

**Always:**

- Synthetic inputs only (invented titles and bodies); no real team material, no real keys: the signing key is 32 random bytes written by the spec into a per-test temp directory (mode 0600) and the trust directory holds its public key only. A synthetic run is not pilot evidence and is never described as one.
- The product is not changed. Only test infrastructure moves: the compose files, the e2e image tools, the e2e specs and helpers, docs and the deferred-work note. No new CLI command, wire type, ledger event, `Msg` or product route.
- The requester never sees "Deletion confirmed" (stage text or the checked-again sentence) while any step is open: not at `Removing`, not at `Remaining` with `inventory-unattested`, not at `Remaining` with `copy-retained`; it appears only after the operator's `gone` and both `attest` statements and a read of the stores and the recovery record. The row's reasons are read as sentences; nothing about the operator's copies (label, kind, date) is on the page.
- The CLI request path is used where the spec needs the request's event id: the cause id of a deletion request is `UUIDv5(CAUSE_NAMESPACE, "{principal}:{command_id}:{topic}:{material}")` (`crates/application/src/services/material_deletion.rs`), so the spec makes the command id itself and computes the id; it never reads the database for it. The CLI is run with the recovery record configured so the request is recorded (a restricting request is refused without a verified record).
- Verification of tampering uses scratch copies only (a scratch PG database or a scratch Turso file made by the spec); the stack's own database is never modified. A scratch PG database is created and dropped by the spec through `psql` and is dropped in `finally`.
- Every CLI the spec runs with the recovery record gets it through test-only variables `IDEAPOT_E2E_RECOVERY_S3_*` that the spec maps to `IDEAPOT_RECOVERY_S3_*` for those children only; other specs' CLI calls keep their current environment.
- A `finally` removes every temp directory and scratch database; the spec leaves no state another spec could trip on.

**Never:** Any change to product code or migrations, a weaker assertion to make a run pass, `exclude` regions or floor exceptions, secrets or UUIDs printed in attachments, tampering with the stack's real database, a real restore of the stack's database (the restore replay is already proven by 13.18/8.7 tests and the pilot backup rehearsal; this e2e runs `recovery-check` and the idempotent `recovery-apply` on the live stack), cross-backend byte equality in one run (one stack has one backend; backend equality of the checkpoint is the persistence conformance suites' check and is run alongside).

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Request recorded, removal not run | Material deletion requested through the CLI (no server pass) | Row `Removing, not confirmed yet` with the stored-text reason; `deletion-status` exit 19 `texts-not-removed`; reader sees nothing | `attest` before the removal is read: exit 21, nothing written |
| Check again | Requester presses it | Status announced, stage `Removal confirmed, steps remain`, reason `inventory-unattested` only (no recovery-record reason) | none |
| Copy registered, not elapsed | `register --retain-until 2099-12-31`, both kinds attested | `copy-retained:backup:until` only; row lists the copy reason and still never says confirmed | `gone --evidence retention-elapsed`: exit 20, nothing changes |
| Operator confirms copy gone | `gone --evidence operator-removed` | `deletion-status` exit 0 `complete=true`; Check again announces "Deletion confirmed", button gone, focus on the result; reload the same | none |
| Recovery check and re-apply | `recovery-check --with-db`, `recovery-apply --expected-head` on the live stack | exit 0 lines with `deletions>=1`; material still blocked, row still confirmed, reader sees nothing | a non-zero exit fails the test |
| Signed prefix | prepare+sign at the latest cutoff; `verify-ledger` | exit 0 `ok signed_through=N observed_through=N unattested_after=N … previous=not_supplied` | none |
| Append after signing | one more event after the signed cutoff | exit 0, `observed_through>signed_through`, `unattested_after=signed_through` | none |
| Altered or forged signed file | a copy with one stream tail changed; a copy signed by an untrusted key | exit 1 `FAIL invalid: reason=signature`; the original file still passes | none |
| Tampered ledger copy | scratch ledger event payload changed | exit 1 `FAIL invalid: reason=payload stream=<id> version=1`; restored copy passes again | none |

</intent-contract>

## Code Map

Baseline is `bd87ed2`.

- `docker-compose.yml` -- `playwright` and `playwright-turso`: add test-only `IDEAPOT_E2E_RECOVERY_S3_{ENDPOINT,BUCKET,ALLOW_HTTP,ACCESS_KEY_ID,SECRET_ACCESS_KEY}` (same values as the profile's `x-e2e-recovery-env`; Turso profile uses `rustfs-turso`), through new anchors beside `x-e2e-recovery-env`. They must not be named `IDEAPOT_RECOVERY_S3_*` (that would make every CLI call in every spec record).
- `e2e/compose-pilot-e2e.yml` -- pilot test stack `app-e2e` has no recovery record (its `environment` is `!override`), so the request is refused and `Confirmed` can never appear; add the five `IDEAPOT_RECOVERY_S3_*` values (as in the base compose) and `rustfs-recovery-init: service_completed_successfully` to its `depends_on`. The pilot has no connectors: add nothing connector-related.
- `Dockerfile` -- `playwright` and `playwright-pilot` stages: install `postgresql-client` (`psql` creates, tampers and drops the scratch PG database). Turso tampering uses `node:sqlite` (the Turso file is read and written by SQLite; verified locally), no new tool.
- `e2e/deletion-audit-flow.spec.ts` (new) -- the two tests. Reuse from `e2e/support.ts`: `seedTopicAccounts`, `registerMaterial`/`workbench`, `run`, `signIn`, `openEvidence`, `materialState`, `recordAnchor`, `deletionStage`, `pendingDeletionHeading`, `expectExperienceFloor`, `compactViewport`, `formOutcome`. Pattern: `e2e/material-deletion.spec.ts` (seed, contexts, `finally` cleanup, ko cookie `ip_locale`).
- `e2e/support.ts` -- `workbench` gets an optional `{ env, commandId }`; `seedTopicAccounts` an optional `env` (default `process.env`); both stay backward compatible. A `uuidV5` helper and the constants for the CLI invocations may live in the spec unless another spec needs them.
- `e2e/playwright.config.ts` -- add the spec to the top-level `testMatch` list and to the `pilot-https` project's `testMatch`.
- `docs/pilot-operations.md` -- short "Integration check (8.12)" note under the deletion/checkpoint sections: what the e2e proves, that it is synthetic, how to run it per profile, what it does not prove (real restore, real copies, cross-backend bytes). `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- an "8.12" section. `README.md` -- the e2e spec list entry (as 8.9 did for `material-deletion.spec.ts`) and any spec count the README keeps.
- CLI reference (read, do not change): `crates/cli/src/deletion.rs` (status line, exit codes 19/20/21/11/15), `crates/cli/src/recovery.rs` (`recovery-check` / `recovery-apply` lines), `crates/cli/src/checkpoint.rs`, `crates/cli/tests/checkpoint.rs` (verify-ledger fixtures: `public-key`, `prepare --ledger-id --day --out`, `sign --input --key-file --out`, `verify-ledger --input --ledger-id --trust-dir`, trust dir holds `<key_id>.pub`).
- Do not touch: `crates/**`, `migrations*`, `xtask/**` (unless its spec registration gate needs a name), other specs.

## Tasks & Acceptance

**An implementation agent only edits files (CONVENTIONS `Delegated edits`): no cargo, compiler, formatter, docker or test runs; name every changed e2e spec in the report.**

**Execution:**
- [ ] `docker-compose.yml`, `e2e/compose-pilot-e2e.yml`, `Dockerfile` -- recovery CLI variables, pilot recovery record, `postgresql-client` -- the CLI needs the record to judge `Confirmed`, the pilot test stack must hold one, the scratch PG needs `psql`.
- [ ] `e2e/support.ts`, `e2e/playwright.config.ts` -- optional env/commandId, registration of the spec in both projects.
- [ ] `e2e/deletion-audit-flow.spec.ts` -- test 1 (flow, steps S1–S6 below) and test 2 (audit cases).
- [ ] `docs/pilot-operations.md`, `deferred-work.md`, `README.md` -- records as in the Code Map.

**Test 1 steps.** S0 seed topic with owner and observer, register A (to delete) and B (kept), request A's deletion through the CLI with the recovery env and a known command id; compute the cause id. S1 owner opens the evidence screen: row at `Removing`, stored-text reason listed, nothing says confirmed, floor passes at 1440×900 and 390×844; observer has no trace; `deletion-status` exit 19 with `texts-not-removed`; `attest` exit 21. S2 owner presses Check again: status announced, `Remaining`, only the inventory reason (the recovery-record reason is absent); `deletion-status` exit 19 with both `inventory-unattested` codes. S3 `register` a backup retained until 2099-12-31, `gone --evidence retention-elapsed` exit 20, `attest` both kinds exit 0; Check again lists the copy-retained sentence and never the confirmed text; the same row in Korean passes the floor; reload keeps it. S4 `gone --evidence operator-removed`; `deletion-status` exit 0 `complete=true`; the row, before the press, is still not confirmed; Check again announces confirmed, the button is gone, focus is on the result, floor passes, reload keeps it. S5 `recovery-check --with-db` and `recovery-apply --expected-head` exit 0; the row stays confirmed, B stays visible, A's title never appears for owner or observer. S6 prepare, sign and `verify-ledger` on the stack's own ledger exit 0 (the deletion events are in the signed prefix).

**Test 2 steps.** Scratch ledger (PG: create database `ideapot_ck_<hex>`; Turso: temp file) migrated and seeded through the CLI with the same synthetic fixture, one material registered; key and trust directory made by the spec; (a) signed prefix ok; (b) append, still ok with the unattested range reported; (c) altered copy (a stream tail changed) and untrusted-key copy fail with `reason=signature` while the original still passes; (d) payload of one stored event changed in the scratch copy (`psql UPDATE`/`node:sqlite`) fails with `reason=payload` exit 1, restored passes again; (e) repeated `prepare` of the unchanged ledger gives identical bytes. The spec attaches a `tamper-record` (JSON: case, exit code, output line with ids masked) so the run leaves a record of which copy failed.

**Acceptance Criteria:**

- Given a recorded deletion request with open operator steps, when the requester reads and re-checks the row at every stage, then no "Deletion confirmed" text appears until the operator's removal statements and both attestations exist, and the floor passes at both widths (and in Korean).
- Given the operator CLI refusals (attest before removal read, early retention-elapsed), then they exit 21 and 20 and change nothing the row or `deletion-status` shows.
- Given the signed checkpoint and a scratch ledger on the stack's backend, then the signed prefix and the append pass, an altered or forged copy of the file fails with `reason=signature`, and the tampered ledger copy fails with `reason=payload` only while tampered.
- Given the three environments, then the spec passes in the pilot profile (PG, HTTPS), the PG compose stack and the Turso compose stack, and `check:helpers` and `typecheck` pass.

## Implementation Notes

- The implementation ran as an `omp -p` child with read, edit, write, grep and glob tools only; the main session ran every compiler, formatter, compose stack and test (logs under `/tmp/b812`). It followed the plan.
- The plan named `Dockerfile`; the e2e gate builds the Playwright images from `e2e/Dockerfile.gate`, so the first PG run found `psql` missing (`spawnSync psql ENOENT`) and `postgresql-client` was added to the same two stages there (orchestrator edit).
- The CLI request path needed the recovery record for the request itself (`records_restrictions`), so the spec maps the test-only `IDEAPOT_E2E_RECOVERY_S3_*` variables to `IDEAPOT_RECOVERY_S3_*` for its operator commands only; the pilot test stack's `app-e2e` got a recovery record and the `rustfs-recovery-init` dependency.
- Review patch round (orchestrator, trivial edits): dropped a free-form stderr assertion, corrected the "Run it" commands, the Korean-floor claim and the stale "nothing was compiled" limit in the records, and noted the scratch-database cleanup.
- Epic-end seam review (below) found a product defect that was patched here although this entry's plan said the product is unchanged: context reasons named the title of a material whose deletion was requested, and after its erase they failed whole agreement, understanding and premise reads. `context_reason::material_source` and `premise.rs` now treat a deletion-requested material like one the viewer cannot see; `premise_links.rs` has the test (it fails with the guard removed, mutation checked).

## Plan Change Log

## Review Triage Log

### 2026-12-17 — Review pass
- verdicts: 23 findings (blind 11, edge 12, gap 0) — high 0, medium 0, low 14, false 9, maybe-false 0 (intent-alignment lens: descriptive, not counted; its divergences are in the last row)
- findings:
  - `[false]` `[reject]` Unrun work documented as done (blind) — the spec, `check:helpers`, `typecheck` and the three environments were run after the implementation; the one stale line ("nothing was compiled") was a different finding, patched below.
  - `[false]` `[reject]` The plan file ships unfinished (blind) — it is finalised in this run before the commit.
  - `[low]` `[reject]` `postgresql-client` duplicated in `Dockerfile` and `e2e/Dockerfile.gate` (blind) — the repository already keeps every stage twice (the gate builds from its own file); the first PG run proved the gate file is the one that matters. The client major (noble's 16) talks to the PG 18 server: `psql` ran in all three environments.
  - `[false]` `[reject]` The pilot Playwright service may lack the recovery variables (blind, edge) — its `environment` is not overridden, so the base service's variables merge; the pilot run read them (`recoveryEnv` throws otherwise) and passed.
  - `[low]` `[reject]` The cause namespace is hard-coded in TypeScript (blind) — a drift fails at the first `deletion-status` with the closed class `no-such-request`, which the assertion message prints; a Rust-side pin would be a new product test for a constant that has had no change.
  - `[low]` `[reject]` UI sentences are copied from the catalog and the negative "confirmed" needles list the current phrasings (blind) — every deletion spec does the same (`deletionStage` in `support.ts`); the stage text itself (`materialState`) and the button's absence are asserted too.
  - `[low]` `[patch]` A CLI assertion depends on free-form stderr text (blind) — the `not-removed` match was dropped; the exit code (21) and the unchanged `deletion-status` stdout are the contract.
  - `[low]` `[patch]` Cleanup of scratch resources left by a killed run is undocumented (blind) — added to `docs/pilot-operations.md` and the 8.12 deferred note.
  - `[low]` `[reject]` The run procedure lacks `.env` and recovery-init details (blind) — the pilot `app-e2e` already required `IDEAPOT_E2E_S3_SECRET_ACCESS_KEY`, and the recovery-init dependency is visible in `compose-pilot-e2e.yml`; the doc names the commands that run it.
  - `[low]` `[patch]` The 8.12 limits omit the `recovery-apply` write path and the `node:sqlite` requirement (blind) — both added to the deferred note (g)–(j); the stale "nothing was compiled" item was replaced in the same edit.
  - `[false]` `[reject]` The registration gate and README count are unverified (blind) — `cargo xtask verify` (E2E spec registration, README) runs below; 110 spec files and 368 tests agree with the config.
  - `[low]` `[reject]` `node:sqlite` or the Turso file format may differ (edge) — the Turso stack ran the tamper and restore steps and passed; a different Node or file format fails that step loudly, as the note says.
  - `[false]` `[reject]` The scratch `DATABASE_URL` drops credentials and parameters (edge) — the credentials come from `PGUSER`/`PGPASSWORD` in the container environment, as for every CLI call; the PG stacks passed.
  - `[low]` `[reject]` A failing `DROP DATABASE` in `finally` could mask the test failure (edge) — the drop is `IF EXISTS … WITH (FORCE)` on PG 18; a masked error would still fail the run.
  - `[low]` `[reject]` `tamper_backup` may already exist or the UPDATE match nothing (edge) — one tamper per fresh scratch database; a zero-row update leaves the verification passing and the `reason=payload` assertion fails.
  - `[false]` `[reject]` The stack-ledger check races other specs (edge) — workers is 1 and the assertion is `observed>=signed`, tolerant of appends.
  - `[false]` `[reject]` `deletion-status` output has a time-varying field (edge) — the line carries ids, counts and closed codes; the byte-equality checks passed on three environments.
  - `[low]` `[reject]` Other surfaces (notifications, SSE) are not asserted for the copy label (edge) — the operator's copy is never sent to any surface (8.9 triage); the spec asserts the owner's page in both locales.
  - `[false]` `[reject]` `psql` missing reads as a generic spawn error (edge) — the error names `psql` (`spawnSync psql ENOENT`), which is how the gate Dockerfile gap was found.
  - `[false]` `[reject]` The pilot recovery variables (edge) — same as the blind finding above.
  - `[low]` `[reject]` Test 1 leaves an open request on failure (edge) — the topic, accounts' handles and material are unique per run and no other spec reads them.
  - `[low]` `[patch]` "and in Korean" overstates the Korean floor (edge) — the doc says the Korean floor is at the copy-retained stage.
  - `[low]` `[reject]` `recovery-apply` idempotence is asserted only by exit code (edge) — the step then asserts `deletion-status` exit 0, the row still confirmed and the kept material visible; a before/after snapshot of the stack would be a new read path.
- Intent-alignment lens: descriptive. It named five readings and that the diff implements the new-spec reading, with the requester's view, the tamper-only failure and the three environments in the spec, and two expectations living elsewhere: the "same hash on both backends" check (the persistence conformance suites) and the named experience gate. Both were run beside the e2e: `pg_stream_checkpoint_conformance`, `pg_ledger_verification_conformance`, `turso_stream_checkpoint_conformance` and `turso_ledger_verification_conformance` pass, and `cargo xtask experience-check` reports 0 violations; the deletion row's own floor is measured inside the spec at both widths. It also noted the request goes through the CLI, so the server's automatic pass is covered only by the unchanged `material-deletion.spec.ts` (run in the same stacks).

### 2026-12-17 — Epic-end seam review (A26, read-only over 5eaf8cf^..HEAD, the production-source diff)
- verdicts: 7 findings — high 0, medium 3, low 4, false 0, maybe-false 0
- findings:
  - `[medium]` `[patch]` The agreement, understanding, premise-change and context-reason readers still named the title of a material whose deletion was requested, and failed the whole read once the title was erased (8.1/8.4 × 8.5) — verified in `agreement.rs`, `understanding.rs`, `premise.rs` and `context_reason.rs`; `material_source` (shared by `valid_cause`, `resolve` and impact) and `premise.rs` now skip a deletion-requested material; `a_cited_materials_deletion_request_drops_its_title_from_every_context_reason` (`premise_links.rs`) asserts no title in the agreement and understanding reads of every viewer and the premise change as a hidden source, fails with the guard removed, and the whole application suite passes.
  - `[medium]` `[defer]` The AI "deletion requested" reason is attached whatever the reader can see (8.3 × 8.1/8.9) — by 8.3's design the recipient of a received share is told (asserted by `deletion-dependents.spec.ts`), but a recipient who cannot see the material learns that a deletion was requested; it needs the owner's decision between the two plans; recorded in `deferred-work.md`.
  - `[medium]` `[defer]` The 8.7 orphaned-request erase is reachable by a version conflict or a cancelled server function, not only by a failed commit (8.7 × 8.9) — a behaviour change to the recovery record or the command's cause; documented limitation with the trigger now stated in `deferred-work.md`.
  - `[low]` `[defer]` CLI-made requests get no automatic removal, and a requester who left the topic (or an administrator who lost the grant) can no longer run the pass (8.9 × 8.5–8.7) — the gate is intended; recorded.
  - `[low]` `[defer]` A revision upload reserved before the request leaves bytes the removal list does not name until the reservation is reclaimed (8.6 × attachments) — recorded.
  - `[low]` `[defer]` The progress row remounts when the list catches up to the request, dropping an in-flight check's state and button focus for a few milliseconds (8.9, S-05) — the answer converges by re-reading; recorded.
  - `[low]` `[reject]` A replayed request has a different identity from the original (8.7 × 8.8) — already documented in `deferred-work.md` (8.7 risk (b), 8.11 (c)); `ensure_request` refuses the replay cause, so the operator is not misled.
- Categories with nothing real (reviewer's own list): focus and scroll of the keyed rows, late responses (every async path is generation-guarded), SSE and notifications beyond the above, the unwired passes (the only callers of `erase_requested`, `erase_blobs` and `assess` are behind `material_read` = `Pending` or in `recovery-apply`), and shared request-id state (cause id, `DeletionRefs`, retention keys, version fences).

## Auto Run Result

**Done.**
- **Scope:** one new e2e spec, `e2e/deletion-audit-flow.spec.ts`, runs in the PG compose stack, the Turso compose stack and the pilot profile (PG, HTTPS, `pilot-https` project). Test 1 drives one synthetic deletion with the real operator CLI and the requester's row: `Removing` (request recorded, removal not run) -> operator refusals (`attest` 21, early `retention-elapsed` 20, nothing changes) -> Check again -> `Remaining` with only the inventory reason (the recovery-record reason absent) -> backup registered, both inventories attested -> `Remaining` with the copy reason -> `gone` and `deletion-status` exit 0 -> Check again announces "Deletion confirmed", the button is gone and focus is on the notice; reload keeps it; `recovery-check --with-db` and `recovery-apply` on the live stack leave it confirmed; the experience floor passes at 1440x900 and 390x844 (Korean at the copy-retained stage); a signed checkpoint of the stack's own ledger verifies. Test 2 builds a scratch ledger of the stack's backend (PG database via `psql`, Turso file via `node:sqlite`) and shows the signed prefix and an append passing, an altered and an untrusted-key copy failing with `reason=signature` while the original passes, and a tampered ledger copy failing with `reason=payload` only while tampered, plus a `tamper-record` attachment.
- **Infrastructure:** test-only `IDEAPOT_E2E_RECOVERY_S3_*` on the Playwright services, a recovery record and `rustfs-recovery-init` dependency on the pilot test stack, `postgresql-client` in both Playwright image stages of `Dockerfile` and `e2e/Dockerfile.gate`.
- **Epic-end seam review (A26):** run once over the epic's production-source diff, triaged above. One product defect patched (deletion-requested materials were named in four context readers and failed them after the erase): `context_reason.rs`, `premise.rs`, test in `premise_links.rs`. Five items deferred to `deferred-work.md` and the frontmatter `deferred` list.
- **Files changed:** `e2e/deletion-audit-flow.spec.ts` (new), `e2e/support.ts` (`workbench` options, `seedTopicAccounts` env, `delete-progress` record kind), `e2e/playwright.config.ts`, `e2e/compose-pilot-e2e.yml`, `e2e/Dockerfile.gate`, `docker-compose.yml`, `Dockerfile`, `crates/application/src/services/context_reason.rs`, `crates/application/src/services/premise.rs`, `crates/application/tests/premise_links.rs`, `README.md`, `docs/pilot-operations.md`, `deferred-work.md`, this plan.
- **Review breakdown (first pass):** patches 4 (low), deferred 0, rejected 19 (9 false, 10 low), reasons in the log. Seam review: 1 patch (medium), 5 deferred, 1 rejected.
- **Follow-up review recommended:** false. One medium was patched in the seam pass and none high; the patched path was re-run (application suite, mutation of the guard, the PG and Turso stacks with the context-reason specs).
- **Verification (after the last edit, logs under `/tmp/b812`):** `npm run check:helpers` and `npm run typecheck` in `e2e/` exit 0 on the host and inside each compose run; PG compose `deletion-audit-flow`, `material-deletion`, `deletion-dependents`, `consensus`, `premise-links`, `s07-reasons`, `impact-review`, `impact-area`, `reconsideration`, `alignment-stance`, `stale`, `withdrawal` specs (`--project=existing`, 44 tests) exit 0; the same on the Turso compose stack exit 0 (44 passed); `scripts/verify-pilot.sh <worktree> <evidence> deletion-audit-flow.spec.ts` exit 0 (config assertions, 2 pilot tests, runtime ports, probe all 0); `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance -- turso_stream_checkpoint_conformance turso_ledger_verification_conformance` exit 0 and the PG pair (`--features pg ... --ignored`) exit 0; `cargo xtask experience-check` exit 0 (0 violations in 2779 scoped items); `cargo test -p ideapot-application` exit 0; `cargo fmt --all --check` exit 0; `cargo clippy` over application, adapters, domain, wire, web, server and cli with the 8.9 feature set `-D warnings` exit 0. `cargo xtask verify` exit 0 ("ALL GUARDS PASSED", including E2E spec registration and Plan record hygiene) after the last edit; `tickets.py status epic-audit-and-deletion` reports 12 of 12 done and no problems.
- **Residual risks:** a synthetic run is not pilot evidence; no real restore, real backup or provider copy, or real key was exercised; cross-backend byte equality of the checkpoint is the persistence conformance suites' check, not one e2e run's; the Turso tamper step depends on `node:sqlite` reading the Turso file; the deferred seam items above (notably the AI deletion-reason visibility and the orphaned-request trigger) are open decisions.

## Design Notes

**Why the request goes through the CLI:** the browser path would also work, but the spec needs the request's event id for the operator commands. The id is derived from principal, command id, topic and material, so the spec can compute it without reading any store; the browser path generates the command id inside the page. The browser path (automatic removal pass and the row) stays covered by `material-deletion.spec.ts`. A request made through the CLI also starts without the server's removal pass, which is what lets the browser see the `Removing` stage that a compose stack cannot otherwise produce.

**Why scratch ledgers for tampering:** changing events of the stack's own ledger would break every other spec and cannot be undone for the ledger of record. A scratch copy keeps the proof (the command fails on exactly the tampered copy) without touching the stack.

## Verification

Run with `RUST_LOG=warn`, logs under a run-owned directory.

- `cargo fmt --all --check`, `cargo xtask verify`, `cargo xtask experience-check`.
- e2e `npm run check:helpers`, `npm run typecheck` (inside each compose run).
- Compose runs on run-owned env file and project names: pilot profile with PG (`scripts/verify-pilot.sh <worktree> <evidence> deletion-audit-flow.spec.ts`), PG (`--profile e2e`) and Turso (`--profile turso-e2e`) with the spec plus `material-deletion.spec.ts` and `deletion-dependents.spec.ts`; all torn down afterwards.
- `cargo test -p ideapot-adapters` persistence conformance suites that carry the backend checkpoint equality (PG needs its database).
