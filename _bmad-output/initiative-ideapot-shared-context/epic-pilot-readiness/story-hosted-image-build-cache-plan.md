---
title: '13.27 Hosted browser jobs reuse their image build'
type: 'chore'
ticket: '27'
created: '2026-12-24'
status: 'built'
baseline_revision: 'a8d1b07073851172d65eaad3bd8c44b8a40ce4cf'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['trust boundary', 'actions semantics', 'image parity', 'shell']
review_loop_iteration: 0
context: []
---

<frozen-after-approval reason="human-owned intent: do not modify unless human renegotiates">

## Intent

**Problem:** In the supplied hosted run 51588962934, Turso smoke took 56 minutes for one minute of tests. PostgreSQL took 105 minutes for 58 minutes of tests. Each runner paid to build the same commit.

**Approach:** Build two final images once per push or pull request. Give both browser jobs the exact images from that build as a short-lived Actions artifact. Use a separate GHCR cache for reusable BuildKit layers. Build only the programs the browser stack uses. Keep the local build path and the pilot runtime.

## Boundaries & Constraints

**Always:** Test the checkout selected by Actions, including the merge SHA on a PR. Transfer bytes, not a pointer to the last green build. Preserve both backend commands, test selection, fixture binds, readiness checks, random credentials, project isolation, first failure, cleanup and result uploads. Keep the full Turso schedule and dispatch independent. Build credentials never enter an image, context, log or artifact.

**Never:** No skipped browser job on a docs push. No writes from a PR to the upstream cache. No `pull_request_target`, shared mutable runtime tag, cache keyed only by branch for final images, new Actions cache entry, test retries or change to production build flags. No registry dependency for local builds. A cache failure is not a gate failure. A build, artifact integrity or test failure is.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Cold main push | No trusted cache | Build both images once, export the cache, both suites run | Missing cache is a miss |
| Docs or Playwright-only change | Warm cache, no compile input changed | Reuse compile layers; run tests from the new checkout | Require normal test results, not a cached verdict |
| Rust change | Changed compile input, unchanged toolchain | Reuse the tool layer, compile real sources, distribute new images | A compiler error fails both gates |
| Fork or same-repo PR | Read-only producer | Use only upstream cache for imports; upload only this run's artifact | Anonymous read denied: build cold, no login required |
| Cache unavailable or corrupt | Login, import, blob read or export fails | Produce the same targets without remote cache | No bypass of a bad tool digest or an actual build failure |
| Wrong or missing handoff | SHA, artifact, archive digest or either image ID differs | Never start Compose on those images | Fail with the expected and actual identifier; never pull a replacement |
| Local, pilot, scheduled full Turso | No handoff selected | Normal local build using warm mounts, with no registry login | Preserve current failure and cleanup rules |

</frozen-after-approval>

## Code Map

Anchors inspected at `a8d1b07073851172d65eaad3bd8c44b8a40ce4cf`. Timing and quota figures below are supplied run evidence, not fresh measurements.

- `e2e/Dockerfile.gate:2-26,28-69`: locked dx install; broad source copy; bundle followed by production server, daemon and CLI; separate target directory for test-kit. The test-kit runtime uses its own server and connector fake, the CLI and public files. Both browser targets copy the CLI.
- `docker-compose.yml:166-175,184-224,237-277,279-305,308-316,338-350,359-365,387-410,429-438`: the two app services run the test-kit server. The fake runs its own bin. Seed and bucket helpers call the CLI; PG seed has **no explicit build target**. Both browser services target `playwright`. Neither dependency closure calls the daemon or a separate production server. `crates/server/Cargo.toml:10-18,48-69`: test-kit itself enables otel. Do not remove that feature.
- `e2e/compose-gate-override.yml:5-27,28-60` supplies tools and worktree binds. `e2e/compose-e2e.sh:36-47,81-109,112-162,180-185,248-266,342-354,460-496` owns smoke counts, secret generation, tool digests, Compose selection, build flags, CI teardown and tool preparation. `scripts/verify-browser.sh:85-110,249-257,278-303` shares the script and builds locally, including scoped shard builds.
- `scripts/verify-pilot-backup.sh:106-108,435-447` and `scripts/verify-pilot-ops.sh:211-216` explicitly build **runtime** using the gate Dockerfile; `e2e/compose-pilot-e2e.yml:64-73` selects `playwright-pilot`. These are not dead targets. Preserve the backup script's mount-isolation contract.
- `Cargo.toml:1-29,90-95`, `Dioxus.toml:1-11`, `style/tailwind.css:10-13`, `crates/adapters/src/pg/migrate.rs:20`, `crates/adapters/src/turso/mod.rs:35-65`, `crates/application/src/input_budget.rs:9`, `crates/application/src/attachment_lifecycle.rs:11`: workspace, wasm profile, bundled styles, embedded migrations and config are build inputs. `.dockerignore:1-19` protects secrets and excludes run output, not ordinary docs or browser specs.
- `.github/workflows/ci.yml:3-11,21-31,169-247`: trigger split, existing Rust cache, three browser jobs and their evidence. `xtask/src/main.rs:1180-1310,1311-1425`: active commands, exact event conditions, dxtools, pinned dx install, artifacts and mutation controls. `README.md:500-528,1719-1747` and `docs/hosted-ci-evidence.md:12-31,57-65,88-99,117-126` describe the build, hosted proof and local runs.

## Tasks & Acceptance

**Execution:**

- [x] **1. Build graph** (`e2e/Dockerfile.gate`, `e2e/compose-gate-override.yml`). Keep Bookworm, Rust, apt dependencies, wasm target and the locked source install of dx in a dependency-only stage **before** workspace sources. Copy the pinned `dxtools` context before app code. Make three distinct build steps: (a) existing `dx bundle` to `/app/dist`, (b) `cargo build --locked --release -p ideapot-cli`, copying only the CLI to `/out`, (c) existing release test-kit build with `--locked` and its own target dir, copying the two bins out. Retain the existing registry/git/target cache mount paths and sharing for local runs. Put production `--features otel` and daemon builds in a sibling stage reachable only from `runtime`; preserve its CLI, server, daemon and public assets. Keep both Playwright targets, their tools and `IDEAPOT_CLI`. No browser target may depend on the production stage. Explicitly set **only seed** to `test-kit-runtime` in the gate override, merging `*tools-build` rather than replacing its context. No base Compose or production Dockerfile edit.
- [x] **1 continued.** Replace `COPY . .` before compilation with path-preserving copies of `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `Dioxus.toml`, `.cargo/`, `.sqlx/`, `crates/`, `xtask/`, `config/`, `migrations/`, `migrations-turso/`, `resources/`, `public/` and `style/`. Preserve the relative paths under `/src`. Do not narrow the global `.dockerignore` or drop workspace members, nested source assets or SQL inputs. Browser specs, npm lockfile, docs and run logs are not copied; browser inputs come from the checkout binds. Include the asset byte comparison under Verification before accepting this boundary, in particular for Tailwind's source discovery. Any input it proves contributes to a shipped file must be included in that file's build key, not exempted to get a timing pass.
- [x] **2. Consumer** (`e2e/compose-e2e.sh`, new `e2e/compose-gate-images.yml`). Provide an explicit `--prebuilt` mode accepted only with `--ci-env` and validated handoff tags. Append the image overlay **after** the normal override in `configure_environment`. For app-e2e, app-e2e-turso, seed, connector-fake and all four rustfs init services set `build: !reset null`, `image` to the loaded kit tag and `pull_policy: never`; likewise for both Playwright services with the browser tag. Do not change postgres or RustFS pulls. Omit `--build` and skip `prepare_dxtools` only in that mode. Keep every other command and argument, including shutdown, unchanged. Expose `--prepare-dxtools` as a standalone mode for the producer. Update usage, dry-run and the existing shell self-test to cover both paths and bad flag combinations. Leave local scripts, their project-derived tags and their default compose-file list untouched.
- [x] **3. Producer and handoff** (new `e2e/hosted-gate-images.sh`, new `.github/workflows/gate-images.yml`). Use a `workflow_call` producer with a boolean `publish` input. Check out `github.sha` with `persist-credentials: false`; check `git rev-parse HEAD` against it. Prepare dxtools once, create a run-owned Buildx `docker-container` builder, use plain progress and `linux/amd64`. Build/load the two explicit targets from the same checkout and named context on this builder. Import only fixed refs `ghcr.io/lunarpulse/ideapot-gate-cache:main-v1-kit` and `:main-v1-browser`. Export the matching target to its own ref with `type=registry,mode=max,ignore-error=true`; never let two targets overwrite one cache index. Only a canonical main push may export. Do not count on cache mount contents after import. Scope Docker credentials to runner temp. On login failure disable registry access and continue. On a failed cached solve where the log identifies registry/cache transport, import, export or blob corruption, discard that builder and partial output and run the same solve once without any cache flags on a fresh builder. If classification is ambiguous, confirm by that cache-free solve; a clean failure fails the build. Never retry a known source, test or pinned-tool error. Report cache failures separately even if the build succeeds.
- [x] **3 continued.** Tag the results `ideapot-gate-kit:<40-hex-sha>` and `ideapot-gate-browser:<40-hex-sha>`. Save both final images in one `docker save | zstd -T0 -1` archive outside the checkout. No builder layers in this artifact. Record its SHA-256, both Docker config IDs, checkout SHA and run ID; return the manifest digest and immutable artifact ID as job outputs. Upload archive and manifest with the existing pinned upload action, compression level 0, retention one day, name unique to run and producer attempt. Consumers download by that exact successful producer artifact ID (including on a failed-job rerun), using `actions/download-artifact@d3f86a106a0bac45b974a628896c90dbdf5c8093` (v4.3.0). Before `docker load`, validate manifest digest against producer output, expected fields, checkout and archive digest; do not source the manifest. Inspect both tagged image IDs after load. Only then export the two tags and call the normal launcher with `--prebuilt`. Provide build and load subcommands in this one helper. Record transfer sizes and seconds, available disk before/after, cache status, image IDs and checked SHA; never include `.env`, Docker config, checkout credentials or the entire temp directory in an upload.
- [x] **4. Routing and trust** (`.github/workflows/ci.yml`). Use two mutually exclusive callers of the same producer, not two builds. Main caller: only `push` on `refs/heads/main` in `lunarpulse/IdeaPot`, `contents: read`, `packages: write`, `publish: true`; login using only its job token. PR caller: `pull_request` targeting main, `contents: read`, no write permissions, `publish: false`, no login or cache export; also handle a noncanonical repository's main push here as read-only. Recheck canonical repo, event and ref inside the reusable workflow before login/export. No secrets inheritance or pull-request-controlled ref names. Both required browser checks need both callers. Their event condition must run even with the inactive caller skipped (`!cancelled()` plus push/PR). First validate **exactly one success and one skipped**, failing visibly if the active producer failed; use the successful caller's outputs. Keep the existing job names, summaries, logs, retention and 300-minute timeouts. Scheduled/manual full Turso uses the existing build command, never depends on a skipped producer. Other jobs and caches are unchanged.
- [x] **5. Guards and guidance** (`xtask/src/main.rs`, `README.md`, `docs/hosted-ci-evidence.md`). Update `assert_ci_e2e_job`, its fixture and mutation controls together. Read the reusable workflow, handoff script and image overlay too. Guard active consumer commands and event/needs/result handling, main-only write scope, exact artifact identity, service coverage and `pull_policy: never`. Keep existing guards for scheduled full, tools, cleanup and uploads. Mutations must reject a PR writer, consumption without verified IDs, a missing seed mapping, a browser run rebuilding and an unconditional scheduled job. Update README's build section and hosted evidence sheet to distinguish producer, consumers, local builds and schedule. Add fields for producer and consumer durations, IDs and logs. Do not record a pass until observed. Units 1 and 2 own disjoint files; unit 3 uses their agreed targets/flags; unit 4 wires unit 3; unit 5 checks the finished contract.

**Acceptance Criteria:**

- Measure elapsed minutes from active producer start through completion of each browser job, including cache and artifact I/O, job setup, cleanup and reports. List inter-job queue delay separately; do not subtract transfer or hide producer time. On comparable hosted runners without an exceptional queue, meet **all** these ceilings:

  | Hosted input | Turso smoke, end to end | PostgreSQL full, end to end | Required build evidence |
  |---|---:|---:|---|
  | Cold main, empty cache namespace | 45 min | 102 min | One producer, no imported compile hit, no production build |
  | Warm, docs or browser-test-only | 10 min | 67 min | Bundle, CLI and test-kit all `CACHED`; updated checkout mounted |
  | Warm, Rust implementation change, same manifests/lock | 38 min | 95 min | dx/toolchain hit; affected compile runs and new bytes reach both jobs |

- Budget basis: 45/102 allocate 44 minutes beyond the supplied 1/58-minute test times. Allow 7 for locked dx, at most 15.5 for the remaining 28-minute builder after removing the 12.5-minute production server rebuild, 11.5 for test-kit, and 10 for transfer, export and setup (the prior PG export alone took about 7). No credit for deleting the full 5.4-minute daemon/CLI step: the CLI is still needed. A source edit saves the 7-minute dx install, leaving 37 minutes overhead; a full compile-layer hit allows 9 minutes overhead. These are targets, not forecasts or changes to job timeouts.
- PG full and Turso smoke run in parallel after one producer. Both report the same pair of verified image IDs and checkout SHA. PG passes its entire suite and experience gate. Turso prints five passes then one. No Cargo or dx build runs in either consumer. The separate scheduled/manual job still runs full Turso only.
- A real fork PR passes without package write access; no fork artifact, cache ref or token flows into a main build. A missing/unreadable or broken cache builds normally. A changed file in the handoff fails before Compose. Cache-free and cached builds of the same checkout and fixed external inputs yield identical shipped program and public asset bytes. Production and pilot targets still support their current commands.
- Local direct, serial and sharded warm builds need neither GHCR nor artifact service. A warm repeat has no Rust compile; the unchanged-source local smoke remains under the documented 600-second bound (`README.md:1740-1745`). No change to test scope or result semantics.

## Implementation Notes

## Plan Change Log

- 2026-12-24: the CLI and the daemon are built by one Cargo command again. Built alone, the CLI had fewer features of `ideapot-adapters` switched on and its bytes differed from the production recipe. The daemon therefore stays in the browser image build.
- 2026-12-24: `gate-images.yml` has no `permissions:` key. GitHub checks what a called workflow asks for against its caller before any `if` runs, so a `packages: write` request would stop the pull request caller. The two callers in `ci.yml` are the only place that grants scopes, and the guard checks that.
- 2026-12-24: the pull request path is proven by the guard, the self-tests and a local run without write access. A real pull request needs a person to open one: the agent's GitHub token is read-only.
- 2026-12-24 (user decision): the hosted PostgreSQL job runs the full suite in two shards at the same time. The image work met its budget, but the 58 minutes assumed for the tests did not hold: the same tests took 55 to 75 minutes on different runners, so the PostgreSQL limit was missed twice. The limits stay as they were. This ends the decision of 2026-12-23 to wait with sharding until the image build time is known.

## Review Triage Log

Pass 1 (reviewer, 2026-12-24), plus the byte comparison.

| Verdict | Route | Finding | Fix or reason |
|---|---|---|---|
| high | patch | the CLI built alone was not the CLI that ships | built together with the daemon; all 29 files of both images now have the same digests as with the old recipe |
| high | patch | when the producer failed, the log upload of both browser jobs pointed at `/` | the upload needs `LOG_DIR` to be set |
| high | patch | `--prepare-dxtools <dir>` deleted an existing directory | an existing destination is refused, with a self-test control |
| medium | patch | free disk space could be printed in scientific notation and the report lost | read in MiB |
| low | reject | two Markdown files under `crates/` invalidate the compile steps | they change rarely; excluding them needs a second copy of the secret exclusions |
| low | reject | after a failed login the first build still tries to read the cache | an unreadable cache is a warning in BuildKit and the build goes on (seen in the local run) |

## Auto Run Result

**Local verification (2026-12-24).** Image files old recipe against new: identical (29 of 29 in `test-kit-runtime` and in `runtime`). Hosted path run on this machine with an unreadable cache: producer 832 s from nothing, archive 1.10 GB, load 10 s, an altered archive refused, Turso smoke 5 and 1 passed in 63 s with no compile. Self-tests of the producer, launcher, browser runner, backup and ops scripts, clippy, 5,324 workspace tests, conformance, `cargo xtask verify`: exit 0. Full browser suites: 389 passed on PostgreSQL and on Turso.

**Hosted verification, one PostgreSQL job (2026-12-24).** Minutes from the start of the image job to the end of the browser job:

| Commit | Input | Image job | Turso smoke (limit) | PostgreSQL full (limit) |
|---|---|---:|---:|---:|
| `49ca382e`, CI 51628287385 | empty cache | 41.0 | 44.3 (45) | 98.7 (102) |
| `18b8a885`, CI 51635891540 | documents only | 1.6 | 4.1 (10) | failed: one test, fixed in 13.30 |
| `d4d7a923`, CI 51641745156 | Rust change | 28.6 | 31.2 (38) | 106.8 (95), over |
| `aadc1462`, CI 51650910988 | browser tests only | 1.3 | 4.1 (10) | 71.8 (67), over |

**Hosted verification, PostgreSQL in two shards.** The time runs to the end of the slower shard:

| Commit | Input | Image job | Turso smoke (limit) | PostgreSQL full (limit) |
|---|---|---:|---:|---:|
| `161dfebb`, CI 51678887240 | Rust change | 29.7 | 32.0 (38) | 66.4 (95) |
| `453cff8c`, CI 51687841320 | documents only | 1.8 | 4.0 (10) | 41.1 (67) |

An empty cache was measured with one PostgreSQL job only and met its limit there. A real pull request, from a fork or not, has not been run.

The shards passed 196 and 195 tests, together the 391 of the unsharded run.

In every run both browser jobs loaded and verified the images of their own commit in 21 to 57 seconds and compiled nothing. On the documents-only run all 23 and 18 build steps came from the cache and both image IDs equalled those of the run before. The first run had no cache to read and built normally.

## Design Notes

The upstream [v0.7.10 release](https://github.com/DioxusLabs/dioxus/releases/tag/v0.7.10) **does** ship [dx-x86_64-unknown-linux-gnu.tar.gz](https://github.com/DioxusLabs/dioxus/releases/download/v0.7.10/dx-x86_64-unknown-linux-gnu.tar.gz). Downloaded to `/tmp`: archive SHA-256 `4363e4ed2a3f1eb7f4d38d2d59aed59ce43271c44c16b425e92c89a64761fbe7`; its single member `dx` hashes to `c38a790070a7081007565d45cc6382a7701956422d25514a9e0d45cfe8235ef2`. ELF symbol inspection found `GLIBC_2.39`. [Bookworm libc6](https://packages.debian.org/bookworm/libc6) is 2.36. A matching digest does not make it runnable in `rust:1.99-bookworm` (`e2e/Dockerfile.gate:2`). Reject prebuilt dx, a foreign libc overlay and a distro migration. Cache the compatible install as an ordinary layer. Its seven minutes are a cold cost, not a cost per backend or per source edit.

Use the tool dependency layer, not a synthetic application workspace. A `cargo fetch` layer downloads crates but compiles nothing. A compiled cargo-chef layer would need the bundle's native and wasm profiles, real features and test-kit target plus careful removal of dummy workspace outputs. Persisting the whole Cargo target tree would add registry transfer and disk cost. Neither is needed for the stated source-change budget. Keep real local cache mounts for warm developer edits; never promise they travel in a registry export. The reusable remote objects are BuildKit instruction results, including the files copied **out** of those mounts. Do not copy target trees into a final image.

Two independent registry-backed builds still duplicate cold work. A published final tag per commit needs a writer on fork PRs or a second transport. A same-run artifact gives every event the same identity check. GHCR stores cache only. Under the supplied quota reading, 21 existing Rust caches use 10.33 GB against a 10 GB Actions cache limit. Do not use `type=gha` or `actions/cache` for images. A public repository does not automatically make a new GHCR package public: upstream publication should link the cache package to the canonical repository and make it publicly readable using authorized package settings. Test anonymous reads. Until readable, PRs build cold without failing. Overlapping trusted cache writes may lose hits, never change the selected commit or substitute a runtime tag.

High risk comes from the writer trust boundary and the possibility of testing old binaries, not from a change to product behavior. Large browser base layers can make artifact upload or runner disk the limiting step. Bound artifact retention, avoid a second uncompressed tar, and measure actual bytes. Do not relax the clocks, share a credential, prune a developer cache or skip a backend to meet a target.

## Verification

**Commands:**
- Local structure: `bash -n e2e/hosted-gate-images.sh`; `bash -n e2e/compose-e2e.sh`; `e2e/compose-e2e.sh --self-test`; `scripts/verify-browser.sh --self-test`; `scripts/verify-pilot-backup.sh --self-test`; `cargo xtask verify`. Expected: positive controls reject the planted miswirings and all guards pass. Compare default `--dry-run pg`, `--dry-run --smoke turso` and `--dry-run --shard 2/4 pg` with the prebuilt dry-runs. Only the latter omit `--build`.
- With gate-only `.env` and both loaded tags, inspect `docker compose -f docker-compose.yml -f e2e/compose-gate-override.yml -f e2e/compose-gate-images.yml --profile e2e --profile turso-e2e config --format json` through `jq`, emitting **only** service names, image, build presence and pull policy. Verify every mapped service and both external pulls. Do not print or upload the expanded environment. Test a damaged archive and a valid archive from another SHA: loader exits nonzero before starting a container.
- On a disposable builder, build both final targets with and without imported cache from the same checkout. Hold base image digests, tool bytes and apt inputs constant. From stopped containers compare SHA-256 and sorted relative path lists of `/app/server`, `/app/connector-fake`, each `/app/cli`, and **every** `/app/public` file. Compare old versus split recipe at unchanged application source too, including bundled CSS and wasm. Do not compare tar timestamps or claim that separate pulls of mutable base tags are identical. Build `runtime` and `playwright-pilot` explicitly with the named dxtools context; check production server/daemon/CLI, public files and pilot `certutil`, `psql` and CLI. No production-only compile in either browser target's BuildKit log.
- In owned local evidence dirs run `scripts/verify-browser.sh . "$evidence" turso --smoke` twice, a targeted serial spec on PG, `e2e/compose-e2e.sh --ci-env --smoke turso`, and `scripts/verify-browser.sh . "$shard_evidence" pg --shards 2`. Record warm build time and no registry login. Compare warm build-only elapsed with the unchanged recipe on the same machine and checkout; do not accept a slower warm path. Use each invocation's own logs and project teardown.
- Hosted proof under the repository push authorization in `docs/hosted-ci-evidence.md:12-17`: (1) push the implementation to main with a fresh `main-v1-*` cache namespace, (2) push a docs-only change after the cache export, (3) push a browser-spec-only change that has an observable assertion in the executed set, (4) push a real Rust implementation change that affects a shipped binary, with lockfile unchanged. Capture the previous/new program digests in step 4. No test result is reusable. Open an actual fork PR targeting main. Confirm token permissions in job setup, upstream cache ref unchanged by the PR, merge SHA in manifest and completed suites. Exercise refused registry access and a bad/missing cache ref in a disposable read-only producer rehearsal; require a green clean build and explicit miss/fallback logs. Dispatch full Turso once to prove neither push/PR producer nor required PG/smoke jobs run there.
- For each push, use `gh run view <run-id> --json headSha,event,jobs,url` and `gh run view <run-id> --job <job-id> --log`. Record run/attempt, producer start/end, compile step hits, cache import/export result, archive bytes, transfer/load seconds, both image IDs, job starts/ends, queue gap, test-only duration and the two end-to-end times. Download the normal result artifacts. Read stage exit codes, Playwright counts, full experience report and teardown. Record failures as failures and compare each row to the ceilings above, not to job time after `needs`. Do not sign the pilot evidence sheet for the user.