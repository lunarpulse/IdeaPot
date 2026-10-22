---
title: '데모 배포와 데모 자료: compose HTTP 배포, 자료가 든 데모 fixture 시드, 브라우저 smoke, 발표 진행 순서'
type: 'feature'
ticket: '12'
created: '2026-10-22'
status: 'built'
baseline_revision: '2a5993ce42503fbb6c8c93b6395a2c4823d1d051'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: [quick]
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
warnings: [oversized]
deferred: []
---

<intent-contract>

## Intent

**Problem:** The demo host (private-network 192.168.x.x Docker, plain HTTP, D62) cannot be stood up and checked repeatably. Compose has a production `app` service, but nothing seeds the committed demo space into it: demo-only accounts, the KF-2 topic, MD materials and the D60 approval. Seed fixture schema v3 cannot carry materials. No browser-only smoke can run against a remote host, and no document gives the presentation run order.

**Approach:** Seed schema v4 adds optional per-topic `materials`, registered through the existing workbench command path. A committed `demo/` fixture with synthetic MD files is seeded by a `demo`-profile compose service. A CLI- and DB-free `e2e/smoke.spec.ts` reads that fixture. Add a README deployment section and `docs/demo-presentation.md`.

## Boundaries & Constraints

**Always:**
- Seeding writes only through the existing handlers: `handle_open_topic`, `handle_membership`, `handle_workbench` and `approve_data_processing` (AD-2). The material command ID is `stable_command_id("{topic_key}:material:{material_key}")`, so a rerun replays receipts and prints byte-identical JSON.
- Schema v4 is v3 plus optional `topics[].materials` (`#[serde(default)]`; keep `deny_unknown_fields`). Only `schema_version: 4` is accepted and the output carries `schema_version: 4`. Each topic result gains `materials: [{key, material_id, cursor}]`, which is empty when the topic has none. Clean cutover: `e2e/fixtures/{tracer,live-updates}.json` move to 4. No v3 acceptance.
- A material entry is `{key, registrant, title, audience, body_file}`. `body_file` resolves relative to the fixture file's directory, and the workbench `filename` is its file name. Before the first DB write, the seed reads every body file as UTF-8. It also checks that material keys are unique within their topic and that each registrant is the topic owner or a listed member.
- Demo data is synthetic and public, with no real team content or PII (D60). Accounts are `jimin` (owner, product owner), `junho` and `minseo`. Their passwords come only from `DEMO_JIMIN_PASSWORD`, `DEMO_JUNHO_PASSWORD` and `DEMO_MINSEO_PASSWORD` and are never committed. The approval is `openai`, `gpt-6-luna`, purpose `demo`, `store_responses: false`, `hosted_tools: []`, approver `jimin`, demo topic only.
- The smoke spec is browser-only: no CLI, DB or fixture writes. It takes the owner handle, password env name, topic title and material titles from `demo/fixture.json`. If that password env var is unset, it throws at module load and names the variable.
- `COOKIE_SECURE=false` stays the default. The app stays published on all interfaces on port 8080.

**Never:** HTTPS, TLS, a reverse proxy, restart, backup or ops policy (DF-2). New UI, or domain, wire or migration changes. Auth or CSRF changes. Seeding claims, key questions, alignments or statements (presenters do these live). Baking fixtures or docs into the image. Changes to existing spec logic.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Fresh seed | `seed --fixture demo/fixture.json --json`, 3 `DEMO_*` set, empty DB | 3 accounts; topic owned by jimin, members junho and minseo, all 3 related with reasons; 2 "Topic members" materials; approval for the topic. JSON lists `materials` | — |
| Rerun | same fixture and DB | byte-identical stdout; no second `MaterialRegistered` | — |
| Old schema | `schema_version: 3` | exit 1, `unsupported fixture schema_version 3 (expected 4)` | nothing written |
| Bad body file | missing, unreadable or non-UTF-8 `body_file` | exit 1; message names topic and material key | nothing written |
| Bad material | duplicate key in a topic; registrant unknown or not owner/member | exit 1; message names topic and material key | nothing written |
| Edited body | rerun after changing a seeded material's MD | exit 1 (command replay conflict); message names the key | no new material or version |
| Smoke, no password | `DEMO_JIMIN_PASSWORD` unset | load error names the variable | — |
| LAN HTTP | browser at `http://<non-loopback IP>:8080` | session cookie kept; writes pass the Origin == Host check; topic opens | — |

</intent-contract>

## Code Map

- `crates/cli/src/main.rs` -- `SeedFixture`/`SeedTopic`/… input structs `:278-321`, output structs `:323-358`, `seed` `:360-602` (version check `:366-372`, accounts `:384-412`, topic open `:437-448`, admits `:449-478`, related `:483-527`, topic result `:528-537`, approval `:539-590`, output `schema_version: 3` `:595`), `stable_command_id` `:604-612`. Reuse the `handle_workbench` call shape from `admin_workbench` `:58-86` (`store.as_ref(), store.clone(), store.clone(), &ids, &clock, &admin_principal(id), WorkbenchCommandWire`); `admin_principal` `:235-242`.
- `crates/wire/src/workbench.rs:6-81` -- `WorkbenchCommandWire {command_id, topic_id, action}`, `WorkbenchActionWire::RegisterMaterial {filename, title, body, audience, original_location, source_revision, authored_at_micros}` (pass `None` for the optional fields), `WorkbenchResultWire {target_id, cursor}`. Read-only.
- `crates/application/src/services/workbench.rs:1062-1103` -- RegisterMaterial validation: `.md` filename, non-empty title/body, audience `"Topic members"` or `"Only me"`. Topic access is checked; a command ID replay returns the stored receipt. Read-only.
- `crates/cli/tests/seed_rerun.rs` -- ignored PG test. Local fixture and output mirror structs `:15,:56`, `schema_version == 3` assert `:142`, fixture setup `:121-165`, rerun and event-count assertions `:166-222`, workbench material pattern `:255-364`, cleanup `:365-400`.
- `e2e/fixtures/tracer.json`, `e2e/fixtures/live-updates.json` -- `"schema_version": 3` → 4. Specs build topics without `materials` (`access-boundary:43`, `alignment-stance:22-23`, `consensus:269`, `partial-perspective:38-39,197`, `sharing:39`, `stale:28,112,268`, `topic-workbench:26-27`), so the field must default to empty.
- `e2e/playwright.config.ts:3-14` -- explicit `testMatch` (10 files); add `smoke.spec.ts`. `baseURL` comes from `PLAYWRIGHT_BASE_URL`. Run from `e2e/`: a CLI filter `e2e/smoke.spec.ts` matches the absolute path and loads only that file.
- `e2e/tracer.spec.ts:107-115` -- `signIn` pattern. Go to `/login` (heading "Sign in to IdeaPot"), fill "Account handle" and "Password", click "Sign in", `waitForURL("**/")`, then `main[data-hydrated="true"]`. Home heading "Topics". The topic link's name is the exact title (`crates/web/src/routes.rs:1333-1337`); the route is `/topic/<id>`. Workbench readiness: `[data-component="topic-workbench"][data-hydrated="true"]`; the `h1` is the title. Materials region: `section[aria-label="Materials"]` (`crates/web/src/workbench.rs:284-285`).
- `docker-compose.yml` -- postgres `ports: "5432:5432"` `:9-10` (publishes to the LAN). `app` `:19-43`. e2e `seed` `:71-90` mounts `./e2e:/e2e:ro` and seeds tracer twice. `playwright` `:92-120`, `PLAYWRIGHT_BASE_URL=http://app-e2e:8080`. `Dockerfile:27-38` runtime target has `/app/cli` and no ENTRYPOINT.
- `crates/server/src/auth.rs:51-65,150-175` (cookie `ip_session` HttpOnly SameSite=Strict; Secure only when `COOKIE_SECURE=true`, `main.rs:145-151`; writes need Origin == Host) -- read-only. The LAN HTTP host works as is.
- `crates/domain/src/data_processing.rs:56-65`, `crates/adapters/src/pg/topic_store.rs:669-681` -- approval is a topic allowlist and the latest approval wins. In the e2e seed, seed demo **before** tracer so the tracer approval stays effective.
- `.env.example`, `.dockerignore` (no `demo` entry), `README.md` (Web Mode `:76-100`, Tracer Account Setup `:198-227`, e2e `:275-305,541-593`), `docs/` (only `dependencies.md`).

## Tasks & Acceptance

**Execution:**
- [x] `crates/cli/src/main.rs` -- v4 input (`SeedMaterial`, `materials` default), pre-write validation and body reads, registration via `handle_workbench` after the topic's admits and related, `materials` in the topic result, schema 4 in the check, error and output -- seed contract
- [x] `e2e/fixtures/{tracer,live-updates}.json` -- `schema_version: 4`
- [x] `demo/fixture.json`, `demo/materials/{pilot-onboarding-plan,client-interview-notes,client-interview-notes-v2}.md` -- demo topic "Pilot onboarding scope". Materials: plan registered by jimin, interview notes v1 by minseo; v2 is not in the fixture and is uploaded live as the change. Synthetic content only
- [x] `crates/cli/tests/seed_rerun.rs` -- schema 4. Add one material (temp MD) to the test fixture and assert an identical rerun, one `MaterialRegistered` and a stable `material_id`. Cover each seed matrix error row with its message and "nothing written" (no new account rows, no new events): a v3 fixture; a missing and a non-UTF-8 `body_file`; a duplicate material key; an unknown registrant and a registrant who is not owner/member. Also cover an edited body on rerun: exit non-zero, still one `MaterialRegistered` -- regression
- [x] `crates/cli/tests/seed_rerun.rs` -- one more ignored test seeds the committed `demo/fixture.json` (path via `CARGO_MANIFEST_DIR`) twice into its own scratch DB with the three `DEMO_*` vars set to test values. It asserts identical stdout, 3 people, 1 topic with 3 members, 3 related and 2 materials, and the approval covering only that topic ("Fresh seed", "Rerun"). `e2e/smoke.spec.ts` against a non-loopback address covers "LAN HTTP"; a verification run with `DEMO_JIMIN_PASSWORD` unset covers "Smoke, no password" -- matrix coverage
- [x] `e2e/smoke.spec.ts`, `e2e/playwright.config.ts` -- sign in as the owner, open the topic from the list, assert the `h1` title and every seeded material title in "Materials"; register in `testMatch`
- [x] `docker-compose.yml`, `.env.example`, `.dockerignore` -- Postgres → `127.0.0.1:5432:5432`. New `demo-seed` (profile `demo`, target `runtime`, `./demo:/demo:ro`, DB/`CURSOR_KEY`/3 `DEMO_*` env, `migrate` then `seed --fixture /demo/fixture.json --json`). The e2e `seed` also seeds `/demo/fixture.json` first (mount and env). `playwright` mounts `./demo:/demo:ro` with `DEMO_JIMIN_PASSWORD`. Add the `DEMO_*` placeholders and the `demo` ignore
- [x] `README.md`, `docs/demo-presentation.md` -- README section "Demo deployment (private network, HTTP)" after Web Mode: host `.env`, `docker compose up -d --build app`, `docker compose --profile demo run --rm demo-seed`, the URL, the smoke command from a LAN machine, HTTP plaintext and demo-only passwords, reset with `down -v` (destroys data), and the D60 scope. Update the e2e env lists, the native demo seed step and the spec count. The presentation doc gives the KF-2 run order, one row per step: acting account, screen, exact UI labels, what the audience should see. The order: S-02 review → junho records a claim citing the plan → minseo private AI question (S-03) and shared insight (S-04) → jimin poses a key question and all align (S-07) → jimin proposes wording, all Agree, preview (S-08) → minseo "Register new version" with the v2 file → "Not current" → re-check. Prerequisites: one browser profile and one tab per person, `OPENAI_API_KEY`. Include reset

**Acceptance Criteria:**
- Given a fresh PostgreSQL database and the three `DEMO_*` passwords, when `ideapot-cli seed --fixture demo/fixture.json --json` runs twice, then both runs print identical JSON (schema 4, 3 people, 1 topic with 2 materials). jimin's S-02 then shows the purpose, the related lines `jimin: …`, `junho: …` and `minseo: …`, and both material titles under "Materials".
- Given the production (non-test-kit) server serving the bundle on `0.0.0.0:8080` with `COOKIE_SECURE=false` and the demo fixture seeded, when `PLAYWRIGHT_BASE_URL=http://<non-loopback address>:8080 npx playwright test e2e/smoke.spec.ts` runs in `e2e/` with `DEMO_JIMIN_PASSWORD`, then 1 test passes. With that variable unset, the run fails before any browser action, naming `DEMO_JIMIN_PASSWORD`.
- Given a test-kit server with the demo fixture seeded, when the `docs/demo-presentation.md` steps are performed in a browser as the named accounts (throwaway script, not committed), then every labeled control exists, and the final change step shows jimin's S-08 "Not current — the topic context changed to Topic v{M}".
- Given the existing 10 specs plus smoke, the workspace tests, the gates and `seed_rerun`, when they run, then all pass.

## Implementation Notes

- Implementation shape: the seed is v4 only. `topics[].materials` is optional (`#[serde(default)]`). Before the DB pool opens, every material's key, registrant (known account, and topic owner or listed member) and UTF-8 `body_file` (resolved against the fixture's directory) is validated. Registration then goes through `handle_workbench` `RegisterMaterial` with `stable_command_id("{topic}:material:{key}")`, and errors carry `topic '…' material '…'`. The e2e `seed` service seeds demo before tracer, so the tracer approval stays the latest effective one.
- Verification-phase fix (orchestrator): `cargo fmt` reformatted three spots in `crates/cli/src/main.rs` and `crates/cli/tests/seed_rerun.rs`. No behavior change.
- Verification deviation: the host's load average reached 247 on 32 cores during the run. With the debug `dx bundle` (81 MB WASM) and debug servers, page hydration took 2–19 s. That made unrelated specs time out (partial-perspective, topic-workbench, consensus, ai-session and tracer varied between runs), and smoke failed at the 5 s hydration wait. The final runs therefore used `dx bundle --release` (2.3 MB WASM) and `cargo build --release` servers. Evidence that the timeouts were environmental: at low load, the baseline (`2a5993c`) suite ran 18/18 on the same release test-kit server, and this change ran 19/19.
- Verification (final tree; k3d PostgreSQL 18.6, test role, scratch DBs): `cargo test --workspace --no-fail-fast` 534 passed, 0 failed, 28 ignored. `cargo clippy --workspace -- -D warnings`, `cargo fmt --check`, the license headers and `cargo xtask verify` (`ALL GUARDS PASSED`) pass. `seed_rerun` with `--ignored`: 2/2. The CLI seeds the committed demo fixture twice with identical stdout (schema 4, jimin/junho/minseo, 3 members, 3 related, 2 materials). Native e2e (release test-kit server, demo then tracer seeded): 19 passed across 11 spec files. Production smoke: release non-test-kit server on `0.0.0.0:8081`, `COOKIE_SECURE=false`, no `OPENAI_API_KEY`. Running `PLAYWRIGHT_BASE_URL=http://172.18.0.6:8081 npx playwright test e2e/smoke.spec.ts` from `e2e/`, without CLI/DB/tracer env, passed 3/3 (`--repeat-each=3`). With `DEMO_JIMIN_PASSWORD` unset, the run fails at module load with `DEMO_JIMIN_PASSWORD must be set for the demo smoke test`. `docker-compose.yml` parses (PyYAML). Docker is unavailable, so the Compose, image and 192.168 demo-host paths were not run.
- Presentation walk-through (AC 3): a throwaway Playwright script, not committed, ran against a release test-kit server on a fresh demo-only DB via `http://172.18.0.6:8082`. It performed steps 1–11 for the named accounts and step 12 for junho. It passed, ending with jimin's S-08 "Not current — the topic context changed to Topic vM", the invalidated-preview alert, S-07 "No longer current" and the claim's cited-evidence warning.
- Risk observed: the `Dockerfile` builder runs `dx bundle` without `--release`. The `runtime` image therefore ships the debug WASM (81 MB, with devtools that keep retrying a `/_dioxus` websocket and logging 404 console errors). This is outside this plan's task list; it goes to review.

## Plan Change Log

## Review Triage Log

### 2026-10-22 — Review pass
- verdicts: 0 findings — high 0, medium 0, low 0, false 0, maybe-false 0
- findings: none. The Quick lens reported no actionable findings against the plan's acceptance criteria, the AGENTS.md rules and the diff.

## Design Notes

```json
{ "schema_version": 4,
  "accounts": [{ "handle": "jimin", "password_env": "DEMO_JIMIN_PASSWORD" }, …],
  "topics": [{ "key": "demo-pilot-onboarding-v1", "owner": "jimin", "title": "Pilot onboarding scope", "purpose": "…",
    "members": ["junho", "minseo"], "related": [{ "handle": "jimin", "reason": "…" }, …],
    "materials": [{ "key": "client-interview-notes", "registrant": "minseo", "title": "Client interview notes",
                    "audience": "Topic members", "body_file": "materials/client-interview-notes.md" }, …] }],
  "data_processing": { "provider": "openai", "model_id": "gpt-6-luna", "purpose": "demo", "store_responses": false,
                       "hosted_tools": [], "approver": "jimin", "approved_topics": ["demo-pilot-onboarding-v1"] } }
```

The rule that only the registrant may revise means the presenter who uploads v2 (minseo) must be the seeded registrant.

## Verification

**Commands:** (all after `. "$HOME/.cargo/env"` with `CARGO_TARGET_DIR=/mnt/build/cargo`. PG via the README local or k3d setup, `set -a; . ./.env; . ./.env.k3d; set +a`, test role `IDEAPOT_TEST_PGUSER`.)
- `cargo test --workspace && cargo clippy --workspace -- -D warnings && cargo fmt --check && cargo xtask check-license-headers && cargo xtask verify` -- expected: pass, `ALL GUARDS PASSED`
- `cargo test -p ideapot-cli --test seed_rerun -- --ignored` -- expected: pass (on a schema-permission error, rerun in a role-owned scratch DB, then drop it)
- Native e2e: `dx bundle --platform web --package ideapot-server --out-dir /tmp/ideapot-dist-1.12`, then `cargo build -p ideapot-server --features test-kit` and `cargo build -p ideapot-cli`. CLI `migrate` a fresh scratch DB and seed `demo/fixture.json` twice (diff the outputs). Run the test-kit server next to the bundle's `public/`, with the env from the 1.11 plan. Then run the full suite with `--config=e2e/playwright.config.ts` and the tracer and demo passwords -- expected: 11 specs pass
- Production smoke: `cargo build -p ideapot-server` (no test-kit) next to the same `public/`, a fresh DB, demo seed, `IP=0.0.0.0 COOKIE_SECURE=false`. From `e2e/`, run `PLAYWRIGHT_BASE_URL=http://$(non-loopback container IP):8080 npx playwright test e2e/smoke.spec.ts` -- expected: 1 passed; also rerun with the password unset (expected: load error). Afterwards stop the servers and remove the scratch DBs, bundle and Playwright output
- `python3 -c "import yaml,sys; yaml.safe_load(open('docker-compose.yml'))"` -- expected: parses (Docker is unavailable here)

**Manual checks (if no CLI):**
- HITL (ticket `hitl: true`), on the 192.168.x.x Docker host: `docker compose up -d --build app`, then `docker compose --profile demo run --rm demo-seed`. Then, from a LAN machine, run `PLAYWRIGHT_BASE_URL=http://<host>:8080 npx playwright test e2e/smoke.spec.ts` in `e2e/` -- expected: 1 passed. Report that the Compose, image and demo-host paths were not run by the agent.

## Auto Run Result

**Summary:** The demo host can now be stood up and checked repeatably. The CLI seed (fixture schema v4) creates the committed demo space: accounts `jimin`, `junho` and `minseo`; topic "Pilot onboarding scope" with members and participation reasons; materials "Pilot onboarding plan" and "Client interview notes"; and the D60 OpenAI `gpt-6-luna` approval for that topic only. A `demo` Compose profile seeds it against the HTTP `app`. A browser-only smoke checks a remote host, and a KF-2 run order documents the presentation.

**Files changed:**
- `crates/cli/src/main.rs` -- seed schema v4 with optional `topics[].materials`, validated (keys, registrants, UTF-8 `body_file`) before any DB write and registered via `handle_workbench` with stable command IDs; `materials` in the JSON result.
- `crates/cli/tests/seed_rerun.rs` -- material rerun/idempotency, every error row with no writes, edited-body replay conflict, plus a committed-demo seed test.
- `e2e/fixtures/tracer.json`, `e2e/fixtures/live-updates.json` -- `schema_version: 4`.
- `demo/fixture.json`, `demo/materials/*.md` -- synthetic demo fixture; v2 interview notes for the live "Register new version" step.
- `e2e/smoke.spec.ts`, `e2e/playwright.config.ts` -- fixture-driven, CLI/DB-free sign-in and topic/material smoke, registered in `testMatch`.
- `docker-compose.yml` -- Postgres bound to `127.0.0.1`; new `demo-seed` (profile `demo`); the e2e `seed` and `playwright` services mount `demo/` and get the demo passwords.
- `.env.example`, `.dockerignore` -- `DEMO_*_PASSWORD` placeholders; `demo` excluded from the build context.
- `README.md`, `docs/demo-presentation.md` -- "Demo deployment (private network, HTTP)" with smoke and reset, updated e2e instructions, and the 12-step KF-2 presentation run order.

**Review findings:** 0 findings (Quick lens). 0 patches applied, 0 deferred, 0 rejected.

**Follow-up review recommendation:** `false`. This pass patched nothing (high 0, medium 0, low 0).

**Verification:** See Implementation Notes:
- `cargo test --workspace`: 534 passed, 0 failed, 28 ignored.
- clippy, fmt, license headers and `cargo xtask verify` pass.
- `seed_rerun` with `--ignored`: 2/2. The committed demo seed reruns byte-identically.
- Native e2e (release builds): 19 passed across 11 specs.
- Production smoke over plain HTTP at a non-loopback address: 3/3. An unset password fails at module load.
- A throwaway walk-through of the presentation run order passed through "Not current".

**Residual risks:**
- HITL is still to do. Compose, the image build and the 192.168.x.x demo host were not run, because Docker is unavailable here. The human run is: `docker compose up -d --build app`, then `docker compose --profile demo run --rm demo-seed`, then the smoke from a LAN machine.
- `Dockerfile` runs `dx bundle` without `--release`. Locally that produces a debug WASM: 81 MB, with dev-only websocket retries to `/_dioxus` that log 404s. [INFERENCE] The `runtime` image ships it, so first load and hydration on the demo host can be slow. Under host load, debug builds made hydration take up to 19 s; release builds load in about 1 s. This predates this change and was not a lens finding. Consider `dx bundle --release` before the presentation.
- The effective data-processing approval is the latest global one. Seeding any other fixture on the demo DB after the demo fixture removes AI access for the demo topic. The README and run order say to use a dedicated demo DB.
- Plain HTTP sends passwords and session cookies in cleartext on the private network (D62). Use demo-only passwords.
