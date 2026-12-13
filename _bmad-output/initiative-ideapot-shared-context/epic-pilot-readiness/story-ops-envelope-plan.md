---
title: '13.11 Operations envelope: configuration injection, deploy and rollback with a compatibility guard, span redaction, alert criterion'
type: 'feature'
ticket: '11'
created: '2026-12-12'
status: done
baseline_revision: '2ab96f4'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
followup_review_recommended: false
context: ['{project-root}/CONVENTIONS.md', '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-pilot-readiness/epic-pilot-readiness.md']
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** The pilot profile (13.2) still uses local blob files, compiled-in input limits and a build-on-demand app image, has no written promote/rollback/migration procedure, no refusal of an incompatible rollback, no rule that keeps `authorization`, `cookie`, `url.query` and `url.full` out of exported spans, and no written alert criterion (DF-2, 13.1, retrospective split of 2026-12-12). The operator's own drills are 13.16; this ticket builds and rehearses everything on synthetic data.

**Approach (awaiting the plan checkpoint):** see the decisions below.

## Decisions (plan checkpoint: the user approved D1-D4 as recommended on 2026-12-13)

- **D1 Configuration injection.** `IDEAPOT_INPUT_BUDGET_PATH` (new, optional; the same validator as the embedded v5 file; invalid or wrong version stops startup), following the existing `IDEAPOT_ATTACHMENT_LIFECYCLE_PATH` precedent, read by app, daemon and CLI. `docker-compose.pilot.yml` mounts committed versioned pilot files `config/pilot/input-budget.json` (v5, `basis: fixture`, the values 13.16 will replace) and `config/pilot/attachment-lifecycle.json` (v1), sets `IDEAPOT_BLOB_BACKEND=s3` with required `IDEAPOT_S3_ENDPOINT`, `IDEAPOT_S3_BUCKET`, `IDEAPOT_S3_ACCESS_KEY_ID`, `IDEAPOT_S3_SECRET_ACCESS_KEY` and an explicit `IDEAPOT_S3_ALLOW_HTTP` (DF-8's endpoint is plain HTTP on the host's k3d; the operator must say so), the same for app and daemon, and keeps `IDEAPOT_QUESTION_LIMIT=10` (OQ-4 demo value, final value decided from 14.10 evidence). OQ-5's real values stay a 13.16 decision.
- **D2 Release pinning, migration order and rollback guard.** The pilot override uses `image: ${IDEAPOT_PILOT_IMAGE:?}` for app and daemon (no `build`), so nothing is rebuilt silently. `scripts/pilot-release.sh` has `promote <tag>`, `rollback <tag>` and `status`; it keeps a host-side release record (`${IDEAPOT_PILOT_STATE_DIR}/releases.json`, not committed) with, per promoted tag, its image digest and what that image supports: highest PG migration and highest event schema version. Order on promote: stop daemon and app (closing writers and readers), `cli migrate` with the new image, start app, then daemon, then the proxy. Rollback: stop everything first (fail closed), compare the live database state, read by a new read-only `cli db-state` (applied migrations, highest `schema_version` per ledger), with the target tag's recorded support; any excess refuses and leaves the stack stopped with the reason; otherwise start the target tag. SQLx's own refusal of an unknown applied migration stays on as the second line.
- **D3 Span redaction.** A `SpanProcessor` that wraps the existing `BatchSpanProcessor` and deletes the four exact keys from the owned span data in `on_end`, registered instead of (not beside) the batch processor; unit test with the SDK in-memory exporter. Log records, span events and links are not touched (documented limit).
- **D4 Alert criterion.** A committed Prometheus rule file `config/pilot/alerts.rules.yml`: HTTP 5xx ratio from the existing request metrics over a 10 minute window with a minimum request count, plus an "instance not scraped" rule; checked and unit-tested with a pinned `promtool` (`promtool check rules`, `promtool test rules` with synthetic series that fire and that do not fire). The notification channel and the firing on the pilot host are 13.16.
- **D5 Operations document** `docs/pilot-operations.md`: environments (demo, pilot), promotion and rollback steps, migration order and the compatibility rule, config files and variables, observability and the alert criterion, what is the operator's drill.

## Boundaries & Constraints

**Always:** secrets are never committed or logged; the base compose file and the e2e profiles keep behaving as today; app and daemon get the same S3, lifecycle and budget settings; a refused rollback leaves proxy, app and daemon stopped.

**Never:** re-decide OQ-4/OQ-5 values, run a destructive migration, auto-restore access after a refusal, add domain telemetry.

## Code Map (planned)

`crates/application/src/input_budget.rs` (path override), `crates/server/src/main.rs` and the CLI (`db-state`, startup wiring), `crates/server/src/otel.rs` (processor), `crates/adapters/src/pg/` (db-state read), `docker-compose.pilot.yml`, `config/pilot/`, `scripts/pilot-release.sh`, a rehearsal script (`scripts/verify-pilot-ops.sh`) and a pilot e2e spec, `docs/pilot-operations.md`, README, tests.

## I/O & Edge-Case Matrix (planned)

| Case | Result |
|---|---|
| Pilot budget file with `version` other than 5 or an unknown field | startup refuses |
| Attachment over the pilot limit / within it | refused / stored at the configured S3 endpoint |
| Promote a tag with a new migration | stop, migrate, start in order, release recorded |
| Rollback, target supports the live state | stack runs the target tag |
| Rollback, live DB has a migration the target does not know | refused, stack stopped |
| Rollback, live ledger has an event schema version above the target's | refused, stack stopped |
| Span with the four attributes plus an allowed one | exported with only the allowed one |
| Synthetic 5xx series | alert fires; healthy series does not |

## Tasks & Acceptance

- [ ] config path override and pilot files; S3 and image pinning in the override
- [ ] `cli db-state`, release script, rehearsal (promote, compatible rollback, two incompatible refusals)
- [ ] span redaction processor and test
- [ ] alert rules with promtool tests; operations document

## Implementation Notes

- Contracts fixed for the two build streams: `cli db-state` prints one JSON line `{"backend":"pg","migrations_applied_max":<n>,"migrations_applied_count":<n>,"ledger_event_schema_max":<n>}` and exits non-zero on any failure; `cli db-state --embedded` needs no database and prints `{"migrations_embedded_max":<n>,"event_schema_supported_max":<n>}`. `IDEAPOT_INPUT_BUDGET_PATH` names a replacement file. `promtool` image: `prom/prometheus:v3.17.0@sha256:a6f2ddb4d32d78318cb4b13444db5bc15121785be19b74599ae1067a9a20761c` (digest resolved 2026-12-13 from Docker Hub).
- The request metrics the alert uses are `http.server.requests` (counter, method/status labels) and `http.server.request.duration`, exported by the Prometheus reader (`/metrics`).

## Plan Change Log

- D3 widened by the implementation: the redacting processor also removes the four keys from span events and span links, not only span attributes. It only removes more; log records and resource attributes stay untouched and documented as limits. Reported to the user.
- Config for app, daemon and CLI is installed by one adapter loader (`ideapot_adapters::input_budget_file::install_from_env`), because the application crate must not read files (clippy `disallowed_methods`); the application keeps `install_input_budget(text)`.
- `/metrics` has no login in the app: the Caddyfile now answers 404 for it (found while documenting the scrape path); pilot e2e covers it.
- The release record also pins a diagnostic image and a per-release snapshot of `config/` (review items 2 and 6), so rollback mounts the target release's configuration.

## Review Triage Log

- Compatibility decision bound to a mutable tag: **patch** (immutable image id recorded and started).
- `promote` on an existing database skipped the ledger check: **patch** (same guard on promote, rehearsal step `refuse-promote`).
- No lock across stop, inspect, migrate, start: **patch** (`flock -n`, self-test).
- Unverifiable rollback left the stack serving: **patch in part** (all input validation that needs no database happens before the stop and does not disturb a running stack; the compatibility decision happens after the stop and a refusal leaves everything stopped). The review asked to stop even for an unknown tag; rejected for typos, documented.
- Rolling back to a legacy image lost the diagnostic tool: **patch** (pinned diagnostic image in the record).
- Configuration did not roll back with the image: **patch** (per-release `config/` snapshot).
- Scrape target absent produced no alert: **patch** (`absent(up{job="ideapot"})` with a test).
- Destructive cleanup trap before the run directory existed; Docker-wide rehearsal tags; upload evidence too weak: **patch** (`mktemp -d`, run-scoped tags removed at exit, exact key and unchanged count after rejection).
- Events and links filtered beyond D3: **keep** (strictly more redaction, recorded above).
- Renewal command failed after promotion: **patch** (`pilot-release.sh compose`).

## Design Notes

Scout1311 (2026-12-12): the mounted input-budget JSON is compiled in (`include_str!`); question and context limits are env vars that silently become unset when invalid; SQLx already refuses an older binary with an unknown applied migration but payload decode does not dispatch on schema version; SDK 0.33.1 processors get independent span copies, so a redactor must wrap the exporting processor; `/health` is liveness only; no alert rule or notifier exists.

## Verification

- fmt, clippy (workspace, wasm), unit tests, `cargo xtask verify`, the rehearsal script, `promtool` tests, `verify-pilot.sh`, narrow e2e.

## Auto Run Result

**Built.**
- `IDEAPOT_INPUT_BUDGET_PATH` replaces the compiled-in v5 input budget (same validator, refused at startup if wrong, read by server, daemon and CLI); committed pilot files `config/pilot/input-budget.json` (v5, fixture values) and `attachment-lifecycle.json` (v1).
- `docker-compose.pilot.yml` runs app and daemon from `${IDEAPOT_PILOT_IMAGE}` (no build, no pull) with S3 attachment storage on the same required variables, the pilot config snapshot mounted, and `IDEAPOT_QUESTION_LIMIT` 10 (OQ-4 demo value). OQ-5 values and the final question limit stay with 13.16.
- `cli db-state` (read-only live state; `--embedded` for what an image supports) and `scripts/pilot-release.sh` (`promote`, `rollback`, `register`, `status`, `compose`): stop-first, migration before start, image-id pinning, diagnostic image, config snapshot, lock, compatibility guard on both promote and rollback.
- Span redaction wrapper around the batch processor; Prometheus alert rules (5xx ratio with a minimum request count, target not scraped, target absent) tested with a pinned `promtool`; `docs/pilot-operations.md`; `/metrics` answered 404 by the proxy.

**Verification (after the last edit):**
- Rust: `cargo fmt --check`, workspace clippy `-D warnings`, wasm clippy, web lib tests (1463), application tests (input budget install in its own process), adapters `input_budget_file` test, CLI `db_state` test, server `otel` tests with the `otel` feature (redaction of attributes, events and links), the PG-backed `pg_db_state` tests (2), `cargo xtask verify` and `experience-check`.
- Scripts and config: `scripts/check-pilot-alerts.sh` (promtool `check rules` and 5 unit tests), `--self-test` of `pilot-release.sh`, `verify-pilot-ops.sh`, `verify-pilot.sh`, `verify-browser.sh`.
- `scripts/verify-pilot-ops.sh` full rehearsal on the production runtime image with the e2e RustFS as S3: promote A with HTTPS health; an over-limit PDF refused (413) and the bucket unchanged, an in-limit PDF stored with its exact key present; promote B then roll back to A (compatible, health OK) and an unrecorded tag refused with the stack untouched; rollback to an image built from the revision before migration 0019 refused (applied max 19 above the target's 18) with proxy, app and daemon stopped and the port refusing; rollback refused after raising an event's schema version above the supported maximum, and a following `promote` of the same image refused on the same ledger, everything stopped.
- `scripts/verify-pilot.sh`: 12 Playwright tests over HTTPS passed (including `/metrics` 404 through the proxy).
- Full e2e: PG 333 passed, Turso 333 passed.

**Not verified / residual risks:** a real alert firing and notification channel, a real deploy and rollback on the pilot host, OQ-5 sample measurement and the final OQ-4 value, the real RustFS endpoint (13.16). Rollback to an image that predates `db-state` is possible only after `register`ing its numbers by hand and relies on the operator's assertion. Payload compatibility is judged by the highest ledger event schema version only (the decoder does not dispatch on version). The proxy's Caddyfile is not part of the release snapshot. The Docker builder cache grows with each rehearsal (about 65 GB reclaimable now); this ticket never prunes it.

