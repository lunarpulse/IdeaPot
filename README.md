# IdeaPot

A web workspace where an expert team builds shared context from incomplete requests and materials, develops understanding and agreement through two-way questions with an AI facilitator, and produces actionable artifacts. Built with **Dioxus 0.7** and **Axum**.

---

## 🚀 Quick Start

### 📋 Prerequisites

Before running the application in any mode, ensure you have the local database running:

```bash
# 1. Start the PostgreSQL 18 database in the background
docker-compose up -d

# 2. Create the public assets directory (required by the server)
mkdir -p target/debug/public
```

### ☸️ Alternative: PostgreSQL on the host k3d-dev cluster

The Compose + `.env` flow above stays the default and is unchanged. In the MagicPot
devcontainer you can instead use IdeaPot's own PostgreSQL 18.6 in the host's `k3d-dev`
cluster (namespace `ideapot`; MySide's PostgreSQL 17 is separate and never reused).
The devcontainer reaches it as `k3d-dev-server-0:31433`; the network setup lives in
MagicPot's `.devcontainer/README.md`. The devcontainer has no Docker daemon by default, so
run the Compose stack, its e2e profile and the Testcontainers tests on the host's Docker.

Roles: `ideapot_app` owns database `ideapot` and runs migrations (no `CREATEDB`, no
superuser). `ideapot_test` has `CREATEDB` for `cargo xtask conformance` and the PostgreSQL
tests (no superuser, no access to `ideapot`). The image's initialization superuser stays in
the cluster Secret and is not handed to the devcontainer. Network clients use scram-sha-256.

**On the host** (needs `kubectl` for `k3d-dev`; NodePort **31433** is registered for
`ideapot/ideapot-postgres` in `Projects/_shared/k8s/README.md`):

```bash
cd /path/to/MagicPot/IdeaPot
k8s/ideapot-postgres.sh secret                              # once; never overwrites an existing Secret
IDEAPOT_PG_NODEPORT=31433 k8s/ideapot-postgres.sh deploy
k8s/ideapot-postgres.sh env                                 # writes .env.k3d (mode 0600, git-ignored)
```

Re-running `secret` and `deploy` keeps the Secret and the data volume. Deleting the PVC
`data-ideapot-postgres-0` or the namespace destroys the database. `.env.k3d.example` lists
the keys; app secrets (`CURSOR_KEY`, `TRACER_*`) stay in `.env`.

**In the devcontainer**:

```bash
cd ~/dev_ws/IdeaPot
set -a; . ./.env; . ./.env.k3d; set +a      # .env.k3d overrides only DATABASE_URL and PG*
CHECK=~/dev_ws/.devcontainer/scripts/check_k3d_services.sh
bash "$CHECK" postgres --port "${DATABASE_URL##*:}" --expect-version-num 180006 --role app
cargo run -p ideapot-cli -- migrate

# Conformance and PostgreSQL tests use the test role.
( set -a; . ./.env; . ./.env.k3d; set +a
  export PGUSER="$IDEAPOT_TEST_PGUSER" PGPASSWORD="$IDEAPOT_TEST_PGPASSWORD" PGDATABASE=postgres
  bash "$CHECK" postgres --port "${DATABASE_URL##*:}" --expect-version-num 180006 --role test
  cargo xtask conformance )
```

The conformance harness still requires exactly PostgreSQL 18.6; nothing here relaxes it.
`check_k3d_services.sh` reports DNS, TCP, protocol, authentication, missing database,
version and privilege failures with distinct exit codes.

When recreating the devcontainer from the host, keep both Compose files
(`docker-compose.yml` and `docker-compose.k3d.yml`) and rebuild the image; see
MagicPot's README. Never remove the data PVC or the namespace for this operation.

### ☸️ Alternative: attachments in the shared RustFS on the host k3d-dev cluster

The host's `k3d-dev` cluster runs one shared RustFS 1.0.4 (the same tag and digest as the
compose `e2e` profile) for several projects: namespace `object-storage`, owned by the host's
`~/Projects/infrastructure/object-storage/rustfs` (README there). The devcontainer reaches its
S3 API as `http://k3d-dev-server-0:31920` (path-style, plain HTTP, region `us-east-1`; NodePort
registered in `Projects/_shared/k8s/README.md`). The compose `e2e` profiles keep their own
RustFS.

IdeaPot gets bucket `ideapot-attachments` and a key scoped to it: list the bucket, get/put/delete
its objects, read its versioning and object lock configuration, and create only this bucket name.
It cannot touch other buckets, change bucket configuration or reach the admin API. The RustFS
root key stays in the cluster.

**The bucket must never have versioning (`Enabled` or `Suspended`), object lock or a default
retention**: the server, daemon and CLI refuse to start against such a bucket, and IdeaPot's key
cannot set them.

**On the host** (once; idempotent, never prints keys):

```bash
cd ~/Projects/infrastructure
python3 object-storage/rustfs/rustfs.py project ideapot ideapot-attachments --profile app --app-creates-bucket
python3 object-storage/rustfs/rustfs.py env ideapot --out ~/Projects/Tools/MagicPot/IdeaPot/.env.k3d.rustfs \
  --prefix IDEAPOT_S3_ --extra IDEAPOT_BLOB_BACKEND=s3   # mode 0600, git-ignored; --replace regenerates
```

`.env.k3d.rustfs.example` lists the keys. **In the devcontainer**:

```bash
cd ~/dev_ws/IdeaPot
set -a; . ./.env; . ./.env.k3d; . ./.env.k3d.rustfs; set +a
CHECK=~/dev_ws/.devcontainer/scripts/check_k3d_services.sh
S3_ACCESS_KEY_ID="$IDEAPOT_S3_ACCESS_KEY_ID" S3_SECRET_ACCESS_KEY="$IDEAPOT_S3_SECRET_ACCESS_KEY" \
  bash "$CHECK" s3 --port "${IDEAPOT_S3_ENDPOINT##*:}" --bucket "$IDEAPOT_S3_BUCKET" \
  --deny-bucket rustfs-deny-check --allow-missing-bucket   # drop --allow-missing-bucket once created
cargo run -p ideapot-cli -- blob-bucket create   # first run creates the bucket
```

With a scoped key, RustFS 1.0.4 answers a create of an existing bucket with `409
BucketAlreadyExists` (only its root key counts as a bucket owner), so `blob-bucket create`
succeeds on the run that creates the bucket and fails on later runs. The server and daemon never
create buckets; their startup check reads versioning and object lock and is unaffected.

The RustFS volume is **not backed up**. Deleting its PVC or the `object-storage` namespace
detaches the data; deleting the retained volume, the k3d cluster or the node's Docker volume
destroys it.


---

## 🌐 Web Mode (Client + Server)

Web mode compiles the client-side UI to WebAssembly (WASM) and runs an Axum server that performs Server-Side Rendering (SSR) and hydrations.

### Option A: Fully Interactive Dev Server (Recommended)
This compiles both the WASM assets and the server, enabling hot-reloading and client-side reactivity:

```bash
# 1. Install the Dioxus CLI (if not already installed)
cargo binstall --no-confirm dioxus-cli

# 2. Start the interactive development server
dx serve --package ideapot-server
```
Once compilation is complete, open your browser and navigate to `http://localhost:8080`.

### Option B: Server-Side Rendering Only (SSR)
If you only need to run the backend and serve the static HTML without interactive client-side WASM hydration:

```bash
cargo run -p ideapot-server
```

## Demo deployment (private network, HTTP)

On the private-network Docker host, copy `.env.example` to the uncommitted `.env`.
Set `POSTGRES_PASSWORD`, a 32-byte hex `CURSOR_KEY` (`openssl rand -hex 32`),
and unique demo-only values for `DEMO_JIMIN_PASSWORD`, `DEMO_JUNHO_PASSWORD`,
and `DEMO_MINSEO_PASSWORD`. Leave `COOKIE_SECURE=false`. Set `OPENAI_API_KEY`
for the live AI presentation; the configured model is `gpt-6-luna`.

```bash
docker compose up -d --build app daemon
docker compose --profile demo run --rm demo-seed
```

Open `http://<host-LAN-IP>:8080` (for example, `http://192.168.1.20:8080`).
The production app is published on all interfaces at port 8080; PostgreSQL is
published only at `127.0.0.1:5432`. Sign in as `jimin`, `junho`, or `minseo`
with the corresponding `DEMO_*` password. The seed mounts `demo/` read-only;
the fixture and presentation documents are not bundled into the runtime image.
Uploaded PDF, DOCX and image originals are stored in the `blobs` named volume (`IDEAPOT_BLOB_DIR=/blobs`
in `app`, `daemon` and `demo-seed`); `docker compose down -v` deletes them with the database.
It creates **Pilot onboarding scope**, three related members with participation
reasons, and **Pilot onboarding plan** plus **Client interview notes**.
The `daemon` service shares `app`'s environment and blob volume and removes
uploads that were never registered (see
[Attachment upload lifecycle](#attachment-upload-lifecycle-ad-12)).

Each server, daemon and CLI process bounds its command-guard PostgreSQL sessions
to `IDEAPOT_PG_COMMAND_GUARD_CONNECTIONS`, counted on the server: a slot is
handed out again only after PostgreSQL confirms the previous guard backend has
exited (a cancelled lock wait's backend can outlive its client's close by up to
about a second). The dispatch gate, which orders a model call against a change
of its data processing approval, is a second pool with the same limit, so
`pg_stat_activity` never shows more than twice the limit in guard sessions from
one process. Unset or empty means four times that
process's main pool size (20 for the server, 8 for the daemon and the CLI); a
set value must be an integer from 1 to 1000, otherwise every PostgreSQL
entry point, including `ideapot-cli migrate`, refuses to
start. A command that finds all guard slots in use waits for one up to the
main pool's acquire timeout (30 seconds for the server) and then fails with the
existing storage error, writing nothing; retrying it with the same command id
is safe. The limit is per process, so the main pools plus twice the guard limit
of all running server, daemon and CLI processes must fit within PostgreSQL's
`max_connections`. Guard sessions are named `ideapot-command-guard` in
`pg_stat_activity`.

The shared development runtime on Turso serializes commands and orders model
dispatch with OS locks on lock files in `<database file>.locks`: 256 files per
family, `cmd-XX.lock` for the command guard and `dispatch-XX.lock` for the
dispatch gate. A wait for one of these files ends after 5 minutes with the
existing storage error and a warning in the log naming the family and the file;
the deadline is fixed, with no environment variable.

PostgreSQL projection reads hold the ledger barrier in shared mode when the
projection is caught up: readers can proceed together and do not update the
projection version. If the ledger is ahead, the read releases the shared
transaction and catches up under the exclusive barrier before reading.
Commits and ledger writes still take the exclusive barrier; the server's main
pool remains at five connections.

From a LAN machine with a checkout and Node.js, run the browser-only smoke
against the production server (no CLI or database access is needed):

```bash
cd e2e
npm ci
npx playwright install chromium
read -r -s -p 'jimin demo password: ' DEMO_JIMIN_PASSWORD; printf '\n'
export DEMO_JIMIN_PASSWORD
PLAYWRIGHT_BASE_URL=http://192.168.1.20:8080 \
  npx playwright test e2e/smoke.spec.ts --no-deps --reporter=list --output="$(mktemp -d)"
```

Replace the example IP with the host's non-loopback LAN address. This runs one
test: sign in, open the seeded topic, and check all seeded material titles.
The smoke reads `demo/fixture.json`; an unset `DEMO_JIMIN_PASSWORD` fails at
module load before any browser action. Only that password is needed for smoke,
not the tracer passwords. Keep `--no-deps`: without it Playwright also loads every
other spec, and those refuse to load without their own passwords and settings.
For the full presentation, follow [the KF-2 run order](docs/demo-presentation.md).

This is plain HTTP: passwords and session cookies cross the network in plaintext.
Use a trusted private network and demo-only passwords, never reused credentials.
D60 authorizes only the synthetic, public, non-PII content in the committed demo
fixture and this demo topic: OpenAI `gpt-6-luna`, purpose `demo`, approver `jimin`,
`store_responses: false`, and no hosted tools. It is not approval to send real
team content or personal data. Disabling response storage does not mean zero
provider retention; the demo does not use Zero Data Retention.

Seeding twice with the unchanged fixture replays receipts and returns identical
schema-4 JSON; it does not undo presentation actions or restore material v1.
To reset this disposable stack, **the following destroys all database data in
its Compose volume**, including any tracer or other topics:

```bash
docker compose --profile demo --profile e2e down -v
docker compose up -d --build app
docker compose --profile demo run --rm demo-seed
```

Sign in again in each browser profile after resetting.

For an internal-use session on a synthetic topic (isolated Compose project, team accounts, data processing approval), see [docs/internal-use.md](docs/internal-use.md).

---

## Observability (traces, logs, metrics)

The server always serves unauthenticated `GET /health`. `GET /metrics`
(Prometheus text) and OTLP export need the `otel` feature, which the Docker
images enable; a plain `cargo run -p ideapot-server` needs `--features otel`
for metrics/export. OTLP (HTTP/protobuf) export of traces, logs and metrics is
off unless `OTEL_EXPORTER_OTLP_ENDPOINT` is non-empty; a set endpoint the
exporters cannot use stops startup. Stdout logs follow `RUST_LOG` (default
`info`).

Every signal carries one resource identity: `service.name` (`OTEL_SERVICE_NAME`,
default `ideapot-server`), `service.namespace` (default `ideapot`) and a fresh
per-process `service.instance.id` (pin one with
`OTEL_RESOURCE_ATTRIBUTES=service.instance.id=<id>`). The server prints it once
at startup:

```text
INFO ideapot_server::otel: observability initialized service.name=ideapot-server service.namespace=ideapot service.instance.id=1a30820b-56e4-49ed-8260-7c658bc91cb1 otlp_export=true
```

SIGTERM/SIGINT flushes the pending spans, logs and a final metric export
before the process exits (status 143/130); a second signal exits at once.

Pick one of three modes:

| Mode | Server `OTEL_EXPORTER_OTLP_ENDPOINT` | `GRAFANA_URL` | `GRAFANA_TOKEN_FILE` |
|---|---|---|---|
| Shared LGTM, host | `http://127.0.0.1:4318` | `http://127.0.0.1:3000` | token file (required) |
| Shared LGTM, MagicPot devcontainer | `http://k3d-dev-server-0:31818` | `http://k3d-dev-server-0:31300` | token file (required) |
| Local fixture (`observability` profile) | `http://lgtm:4318` (compose app) or `http://localhost:4318` (native) | `http://localhost:3000` | unset (anonymous) |
| Disabled | unset or empty | — | — |

The shared LGTM's Grafana has no anonymous access: ask its operator for a
Viewer service-account token, store it outside git (for example
`./.grafana-token`, which is ignored, mode 0600) and export
`GRAFANA_TOKEN_FILE` with its path. The local fixture stays for runs that cannot
reach the shared stack, notably Compose nested inside the devcontainer's DinD,
which cannot resolve `k3d-dev-server-0`; its Grafana and OTLP ports bind to
127.0.0.1 only. On the host they are the same ports the shared-LGTM bridge
uses, so run the fixture there only while the bridge is down.

```bash
# Shared LGTM, native server on the host
OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:4318 cargo run -p ideapot-server --features otel
export GRAFANA_URL=http://127.0.0.1:3000 GRAFANA_TOKEN_FILE=$PWD/.grafana-token

# Local fixture with Compose: set OTEL_EXPORTER_OTLP_ENDPOINT=http://lgtm:4318 in .env, then
docker compose --profile observability up -d --build app lgtm
```

In Grafana Explore (Tempo, Loki, Prometheus) filter by `service.name` and
`service.instance.id`; Prometheus series carry `job="ideapot/ideapot-server"`,
`instance=<service.instance.id>`, `service_name`, `service_namespace` and
`service_instance_id`, Loki streams carry `service_name` and
`service_instance_id`.

### Querying from the terminal (agents)

`cargo xtask observe` wraps Grafana's read-only datasource proxy (Tempo, Loki,
Prometheus) so agents can check a journey without a browser. It targets
`GRAFANA_URL` (default `http://localhost:3000`) and prints span names, labels
and log lines only, one item per line. With `GRAFANA_TOKEN_FILE` set, every
request sends the file's trimmed contents as `Authorization: Bearer`; a
missing, unreadable or empty file is a one-line error before any request (no
anonymous fallback). Unset or empty = anonymous.

```bash
cargo xtask observe spans [--service ideapot-server]   # root + nested span names and counts (TraceQL)
cargo xtask observe logs --grep "backpressure"          # newest 50 matching lines (LogQL, last 1 hour)
cargo xtask observe metrics --query commands_total      # series labels + values (PromQL)
cargo xtask observe verify --instance <service.instance.id> [--with-provider] [--since-seconds 900]  # PASS/FAIL, exit 1 on FAIL
```

Agent workflow: start the `otel` server, copy `service.instance.id` from its
startup line, run one journey (for example one Playwright spec), then run
`cargo xtask observe verify --instance <id>`. `verify` has no unscoped mode:
without `--instance` it exits 1 with a hint. Every check is limited to that one
server process: the spans `http.request`, `command`, `sse.connection` and
`acquire_command_guard` (PostgreSQL backend) of that `service.name` +
`service.instance.id` within the last `--since-seconds` (default 900), one such
trace containing both `http.request` and `command` (order implied by span
parenting), and a `commands_total` series of that instance with a value above
0; `--with-provider` also requires `provider_requests_total` (only present when
the journey called a model), otherwise it is printed as SKIP. Checks not yet
visible are re-polled every 5 s for up to 75 s, because metrics are exported
every ~60 s and Tempo's TraceQL search trails ingestion, so `verify` may run
right after the journey. Exploratory `spans`, `logs` and `metrics` stay
unscoped by instance and exit 0 on empty results; `logs` uses Loki's default
1-hour lookback. Expected output (after any `waiting for N check(s)` lines):

```text
SKIP provider_requests_total (--with-provider)
PASS span name=http.request
PASS span name=command
PASS span name=sse.connection
PASS span name=acquire_command_guard
PASS chain http.request→command
PASS metric name=commands_total
verify PASS service=ideapot-server instance=<service.instance.id> since-seconds=900
```

If Grafana is unreachable, every subcommand prints one line naming
`GRAFANA_URL` and exits 1; a 401/403 prints one line naming
`GRAFANA_TOKEN_FILE` (never the token) and exits 1.

## 🖥️ Desktop Mode (Native WebView)

Desktop mode runs the Dioxus application inside a native OS window via a WebView.

### 🐧 Running on Manjaro/Arch Linux Host
If running directly on a Manjaro/Arch host, ensure your system has the required webview and GTK libraries installed:

```bash
# 1. Install native system dependencies
sudo pacman -S webkit2gtk-4.1 libsoup3 pango gdk-pixbuf2 glib2 pkg-config xdotool

# 2. Compile and launch in desktop mode
dx serve --platform desktop --package ideapot-server
```

### 🐳 Running Inside the Devcontainer (Docker Host)
If you are developing inside the Devcontainer, the environment is a headless Debian system. To compile and render the native window on your host display:

#### 1. Add GUI Libraries to Container (Run inside Container)
If the container was not built with these, install them manually in the container terminal:
```bash
sudo apt-get update && sudo apt-get install -y \
    libwebkit2gtk-4.1-dev \
    libsoup-3.0-dev \
    libgtk-3-dev \
    libjavascriptcoregtk-4.1-dev \
    libxdo-dev \
    pkg-config
```

#### 2. Allow X11 Connections (Run on host Manjaro PC)
Before launching the application, allow the Docker container to connect to your host's X11 server:
```bash
xhost +local:root
```

#### 3. Run the Desktop App (Run inside Container)
Launch the application targetting the desktop platform:
```bash
dx serve --platform desktop --package ideapot-server
```

---

## 🧪 Verification & Linting

Verify your workspace compilation, purity, and CI gates:

```bash
# Run all workspace test suites
cargo test --workspace

# Lint every native target, including PostgreSQL adapters and test harnesses
cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings

# Lint the browser-only web build separately
cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings

# Run all quality guards and positive controls
cargo xtask verify

# Compare the shared persistence contract on memory, Turso 0.8.3 and PostgreSQL 18.6
# Uses DATABASE_URL when set, otherwise Docker (postgres:18.6-alpine).
cargo xtask conformance

# Static experience checks of the migrated screens (catalog text, DESIGN classes,
# DESIGN tokens, locale isolation, named components); --self-test proves each rule fires on a planted violation
cargo xtask experience-check
cargo xtask experience-check --self-test
```

For a comprehensive list of system packages and Rust dependencies, refer to [System and Crate Dependencies](docs/dependencies.md).

`cargo xtask experience-check` follows the non-test module tree rooted at
`crates/web/src/lib.rs`. Every product module receives class and text checks;
there is no per-surface opt-in list. The closed `PRESERVED_LEGACY` list keeps
only `components/**` and `routes.rs::ChromeModal` (including its impl) outside
the checks. Missing preserved paths/items fail with `LEGACY`.
The catalog files and `machine_text.rs` receive T4 only. Server-only items
and statements (`#[server]`, positive `#[cfg(feature = "server")]`) also
receive T4 only; `document::eval` arguments skip T3 but not T4.

Rules C1–C6 require DESIGN classes and tokens. C6 forbids `@theme`, custom
property declarations outside `@design-tokens`, references to undeclared or
non-DESIGN variables anywhere, and class selectors outside `@design-components`.
`@import "tailwindcss"` and `@source` remain; generated CSS may contain
Tailwind variables, while the source stylesheet declares only `--ds-*`.
T1–T4 reject literal UI text and surface codes. M1 forbids `machine_text`
inside `rsx!`; M2 forbids importing it with `use`. Non-visible comparisons,
field names and protocol tokens use `crate::machine_text::X`.
T5 rejects surface codes in non-test string literals under
`crates/{application,domain,server,adapters,wire,kernel}/src`, excluding
`application/src/testkit/` and documentation comments. Server sentences stay
English, with only parenthesized surface codes removed.
L1–L3 isolate locale vocabulary; N1–N2 require all 19 EXPERIENCE named
components in checked modules and exactly the same names in
`NAMED_COMPONENT_SCREENS`. `cargo xtask verify` runs the checks and positive
controls; its accessibility gate preserves reduced motion, the DESIGN 3px
focus rules and `.skip-link`, and rejects OS colour-scheme media queries.

### Experience gate

The experience contract is one gate with five cooperating parts:

| Part | Blocking criterion | Where it runs |
|---|---|---|
| Static text/classes | Catalog-only product text, DESIGN classes and token values | `cargo xtask experience-check`, included in `cargo xtask verify` |
| Structural accessibility | Shell/home and all topic routes plus loaded, expanded topic content; names, labels, references, headings, focus rules | `cargo xtask verify`: **A11y shell and topic screens** |
| e2e conventions | Screen structure belongs in `e2e/support.ts`; every spec and helper type-checks | Compose runs `check:helpers`, `typecheck` and their self-tests before Playwright |
| Browser floor | Whole `body`, no exclusions: visible primary actions, contrast, 44px targets, focus and focused visibility | `experience-gate.spec.ts` and existing floor assertions |
| Default-view budget | Report only, never a failing threshold | Budget attachments collected by `experience-report.mjs` |

```bash
cargo xtask verify
cargo xtask experience-check --self-test
npm --prefix e2e run check:helpers
npm --prefix e2e run check:helpers:self-test
npm --prefix e2e run typecheck
npm --prefix e2e run typecheck:self-test
npm --prefix e2e run report:self-test
e2e/compose-e2e.sh --self-test
scripts/verify-browser.sh --self-test
scripts/verify-pilot.sh --self-test
scripts/verify-pilot-ops.sh --self-test
scripts/pilot-release.sh --self-test
scripts/pilot-backup.sh --self-test
scripts/pilot-secrets.sh --self-test
scripts/verify-pilot-backup.sh --self-test
scripts/pilot-run-env.sh --self-test
scripts/check-pilot-alerts.sh --self-test
scripts/check-pilot-alerts.sh
e2e/compose-e2e.sh --dry-run pg
e2e/compose-e2e.sh --dry-run turso
e2e/compose-e2e.sh --dry-run --smoke turso
e2e/compose-e2e.sh --dry-run --shard 2/4 turso
# Dedicated test deployment only: each command first destroys its profile's volumes.
e2e/compose-e2e.sh pg
e2e/compose-e2e.sh turso
e2e/compose-e2e.sh --smoke turso   # the Turso smoke set only
e2e/compose-e2e.sh --ci-env --shard 2/4 pg   # shard 2 of 4 of the full suite only
```

`--shard i/N` (1 ≤ i ≤ N, not combined with `--smoke`) runs one shard of the full
suite: `existing --shard=i/N`, and in shard N also `sharing-defaults --no-deps` after
it (only when `existing` passed in that shard). Hosted CI runs the `pg` suite in two
shards at the same time (`--shard 1/2` and `--shard 2/2`); see below.

The script owns the two local-gate Compose commands, repository-owned
`e2e/compose-gate-override.yml` / `e2e/Dockerfile.gate`, pinned Dioxus build
tools, environment and run logs; it needs no personal-home or `/tmp` build inputs.
CI calls the same script with `--ci-env`, without retries, in three jobs.
On every push and pull request, **e2e-compose** runs the full suite on `pg` as two
shards at the same time, `Compose e2e (pg, shard 1/2)` and `Compose e2e (pg, shard 2/2)`
(a matrix with `fail-fast: false`, so one failing shard never cancels the other; each
uploads `e2e-pg-results-0` or `e2e-pg-results-1`). Shard 2 also runs `sharing-defaults`
after `existing` passed in that shard. The `pg` gate is both shard jobs together: it
passes only when both are `success`, and the passed counts of the two are added.
**e2e-turso-smoke** runs the Turso smoke set (`--smoke turso`); the shards and this job
gate a story, and all of them start the launcher with `--prebuilt` (below). **e2e-turso-full** runs
the full Turso suite only on the daily schedule (18:00 UTC) and on manual dispatch,
and gates nothing: a failed scheduled Turso run becomes a bug ticket and blocks no
story. It builds its own images with the normal local build and has no image producer.

Hosted CI builds the two browser-test images once per push or pull request, not once
per job. The `Gate images` workflow (`.github/workflows/gate-images.yml`) checks out the
commit Actions selected (the merge commit on a pull request), runs
`e2e/hosted-gate-images.sh build` and uploads one archive of both final images, with a
manifest, as an artifact kept for one day. `ci.yml` calls that workflow through exactly
one of two jobs, `gate-images-main` or `gate-images-readonly`; the other is skipped.
**e2e-compose** and **e2e-turso-smoke** wait for it, download that artifact by its id
and run `e2e/hosted-gate-images.sh load`, which checks the manifest digest, the checkout
SHA, the archive digest and both image IDs before it loads anything. Only then do they
start `e2e/compose-e2e.sh --ci-env --prebuilt`, which builds and pulls nothing for the
gate images: `e2e/compose-gate-images.yml` maps every building service to the loaded
tag with `pull_policy: never`, so a missing or wrong image fails the job instead of
being replaced. The three browser jobs (two `pg` shards and the Turso smoke job) run in
parallel and report the same pair of image IDs.

A registry cache keeps unchanged layers between runs. It lives in the GHCR package
`ghcr.io/lunarpulse/ideapot-gate-cache` (refs `main-v1-kit` and `main-v1-browser`) and
holds BuildKit layers only: no job pulls a runnable image from it, and it never carries
a test result, so every run still tests its own checkout. Only a push to `main` in
`lunarpulse/IdeaPot` may write it: `gate-images-main` is the one job with
`packages: write`, and `gate-images.yml` rechecks repository, event and ref before it
logs in. Pull requests (forks included) and a fork's own `main` push use
`gate-images-readonly` with `contents: read`, read the cache without a login and never
export. A cache that is missing, unreadable or corrupt only costs time: the helper
repeats the build once without it. A compile error, a tool digest mismatch, a bad
handoff or a test failure is never repeated and fails the gate. `cargo xtask verify`
guards these workflow rules.

Local runs are unchanged. `e2e/compose-e2e.sh`, `scripts/verify-browser.sh` and the
pilot scripts build on your machine with the warm local build cache, need no registry
login and no artifact service, and accept `--prebuilt` only together with `--ci-env`.

The smoke set is `npm run test:smoke` in
`e2e/package.json` (six tests, one per path only Turso has: `ai-session.spec.ts:26`,
`deletion-audit-flow.spec.ts:109`, `attachments.spec.ts:66`,
`connector-credentials.spec.ts:100`, `live-updates.spec.ts:27`, and
`data-processing-approval.spec.ts:38` in the `sharing-defaults` project with
`--no-deps`); it is not a substitute for `cargo xtask conformance`. Each job creates random secrets only
when `.env` does not exist, runs each backend in a fresh, invocation-unique
Compose project (an inherited project name is ignored), always runs that
project's `down -v` afterwards (original failure kept; a cleanup failure alone
fails the job), always uploads results/logs and copies the Markdown report to
the job summary.

The override replaces only the repository bind mounts (`e2e`, `demo`, `config`)
with long-form binds whose source is `${IDEAPOT_E2E_BIND_ROOT}`, which the script
exports: the host checkout path when Gitea's job runs in a container (Compose
sibling containers resolve bind sources on the Docker daemon's host, not in the
job container), otherwise the current checkout. The binds set
`create_host_path: false`, so a missing checkout path fails the run instead of
Docker silently creating empty directories.

`e2e/test-results/experience-report.{json,md}` retains every measurement:
contract-condition rows (demo owner `jimin`, seeded demo topic, 1440×900,
Full work, assistance closed), separate spec-data rows with origin and visible
topic/attention counts, and same-named-action groups with their distinguishing
context. Tab stops are actual keyboard steps after the skip link enters main,
bounded at 60; an unreachable action is `not reached within 60`, not an exception.
`▲ over` means review the surface during internal use, not fail the build.
Task action counts (`task-…` attachments: a scripted path's actions against its
target) and layout measurements (`screen-measure-…` attachments: a height or a position
in px against its target, with the viewport and context) get their own sections,
**Task action counts** and **Layout measurements (report only)**; neither ever
changes a test's result.
Reports use fixed screen tokens, never topic titles or record identifiers.

The dependency-free helper checker normalizes comments, quoted strings,
multiline calls and literal concatenation. It intentionally does not resolve
constant indirection such as `const tag = "details"; page.locator(tag)`;
that limitation remains a review responsibility.


`cargo xtask conformance` runs the same atomicity, ordering, idempotency,
command-guard, and projection CAS scenarios on all three backends and requires
byte-identical normalized transcripts. A failure identifies its scenario.
Snapshot and cursor-monotonicity checks hold a multistream commit in flight
while another batch commits and a global read runs. Content reads distinguish
historical versions; idempotency and command guards isolate every identity field.
Projection checks cover requested keys, independent names, untouched incremental
state, and incremental updates after rebuild. Incremental and rebuild publication
races both verify that the complete snapshot belongs to the successful publisher.
The transcript also carries the AD-12 attachment lifecycle suite (with the memory
blob store): upload reservations, the commit transition, expired/claimed/foreign
reservations, the commit-versus-cleanup race, keyless retries, cleanup crash
recovery and every commit-stage fault. The same suite runs over local files with
`cargo test -p ideapot-adapters --features local_fs --test local_blob_store` and
over S3 on a version-pinned RustFS (see [S3 blob backend](#s3-blob-backend-rustfs)).
PostgreSQL-only permission faults verify `Denied` classification and rollback
without adding backend-specific lines to the shared transcript.
Incremental projection publication must strictly advance its checkpoint; use a
generation-incrementing rebuild to replace state without new ledger input.
The PostgreSQL harness requires exactly PostgreSQL 18.6 and a role with
`CREATEDB`; every scenario uses an isolated temporary database. For example:

```bash
DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo xtask conformance
```

Without `DATABASE_URL`, the conformance CI job starts the pinned container.
The PostgreSQL conformance test is ignored in `cargo test --workspace`, so
that command needs neither Docker nor a database; the memory suite is always on.
The Turso contract run (`turso_persistence_conformance`, about three minutes) is
ignored there too; `cargo xtask conformance` and the CI conformance job run it.
`IDEAPOT_CONFORMANCE_REPORT` optionally selects the transcript output file when
running a backend test directly (the xtask sets separate files automatically).

The conformance CI job also runs the ignored existing-database migration
regressions on the same PostgreSQL 18.6 service, because fresh-database
conformance cannot catch an upgrade regression: `pg_ledger` (legacy event
identity, source-stream evidence references, `TopicMember` receipt rewrite,
rollback and rerun no-op) and `pg_access_upgrade` (0010 access/command-version
backfill, 0015 checkpoint carryover and 0018 version-1 attachment rows), next to the `pg_workbench` rebuild
scenarios. All three need `DATABASE_URL`:

```bash
DATABASE_URL=postgres://postgres:postgres@localhost:5432/postgres \
  cargo test -p ideapot-adapters --features pg --test pg_workbench -- --ignored
DATABASE_URL=postgres://postgres:postgres@localhost:5432/postgres \
  cargo test -p ideapot-adapters --features pg --test pg_ledger \
  --test pg_access_upgrade -- --ignored
DATABASE_URL=postgres://postgres:postgres@localhost:5432/postgres \
  cargo test -p ideapot-adapters --features pg --test pg_command_guard -- --ignored
```

Files written by the first Turso adapter (numeric event ids) are upgraded in
place by the Turso `migrate` step in one `BEGIN IMMEDIATE` transaction; a
failed upgrade rolls back and leaves the event and receipt rows unchanged.

PostgreSQL tests that accept `DATABASE_URL` (a role with `CREATEDB`; each creates its own
throwaway databases): `pg_workbench`, `pg_tracer`, `pg_ai_session`, `pg_sharing`, `pg_command_guard`,
`pg_understanding`, `pg_ledger`, `pg_projection`, `pg_constitution_store`, `pg_presence`,
`changefeed`, `seed_rerun` and the conformance test. `pg_access_upgrade` creates a schema in the database
`DATABASE_URL` names (or the one `PGDATABASE` selects when the URL omits it), so point it at a database the role owns. Unset
`DATABASE_URL` to make `pg_ledger`, `pg_projection`, `pg_constitution_store`, `pg_presence`,
`changefeed` and the conformance test start a PostgreSQL 18 testcontainer instead, which
needs Docker (on the host when working in the devcontainer).

### UI text catalog and locale

Every sentence of a migrated screen is a `Msg` in `crates/web/src/i18n.rs` with an
English value (`i18n/en.rs`) and a Korean value (`i18n/ko.rs`); both are
wildcard-free `match`es, so a key without a Korean value does not compile. To
add a sentence: add the `Msg` variant, both values, the example in
`Msg::EXAMPLES` and its `example_index` arm, and render it with `use_text()`.
English is the default. The language is the `ip_locale` cookie (`en` or `ko`,
`HttpOnly; SameSite=Lax; Max-Age=31536000`), changed by a form post to
`POST /api/locale` (`locale`, `return_to`; same Origin check as every write,
303 back to a same-origin path); an unknown cookie value is English. The server
writes `<html lang>` from the cookie. `Accept-Language` is not read. Sentences
the server composes (attention items, rejection reasons) stay English and are
shown as catalog arguments. The locale only selects text: it never reaches a
server function, authorization, content or a context version. The e2e specs
fix English in `openLogin`. A refusal travels as a message code
(`MessageCodeWire`) in the error payload `data`; the screen picks its sentence
from the code, never from the message text.

### Work mode

Signed-in screens start in **Full work** — the default at every width and on
every device when no valid preference is remembered; the `ip_work_mode`
cookie starts them in the remembered mode instead.
The explicit switch chooses **Simple view · read-only**: reading, navigation,
content-view selection and permitted details remain, while write controls
disappear. The mode area stays outside `main`, at the end of a topic's context
header or standalone on home, unavailable and not-found screens. Sign-in and
signed-out frames have no mode.

The browser remembers the last explicit choice in `ip_work_mode=full|simple`
(`Path=/; Max-Age=31536000; SameSite=Lax`, plus `Secure` on HTTPS). Page script
writes it, so it is not `HttpOnly`; absent or unknown values mean full work.
This is a browser preference, not an account setting, and survives sign-out.
Other open tabs pick up a changed choice on their next reload, not immediately.

Switching does not navigate, reload or restart reads: the topic, versions,
content view, open private panel, drafts and retained requests stay. Forms and
write regions are hidden, not unmounted. If edited input or an unconfirmed
request would be hidden, the mode area first counts them and explains what is
kept and what a reload or another topic/home would lose. Choose **Switch and
keep the input** or **Stay in full work**. Return to full work to confirm or
resend an unknown request with its original command id. The mode is only a web
presentation state; server commands, reads and authorization never receive it.

## Attachment upload lifecycle (AD-12)

Every PDF, DOCX or image upload goes through one application path (`store_attachment`): the
server first records a **reservation** for a fresh blob key, bound to the
uploader and the topic and expiring after `reservation_ttl_seconds`, and only then
stores the bytes. Registering the material, or registering a new version of a
PDF, DOCX or image material, commits the reservation in the same
transaction as the material event. An expired, already-claimed, unknown or
someone else's reservation is refused with "The uploaded original expired; upload
the file again" before the commit (the form then uploads the file anew); the
commit's conditional transition still turns a cleanup race into a conflict.
A command retried with the same file under a new upload key replays the original
receipt and `BlobRef` — the idempotency digest uses the file digest and size, not
the blob key.

`ideapot-daemon` reclaims uploads that were never registered: each pass claims
expired reservations (`reserved → reclaiming`), deletes their blobs, then marks
them `reclaimed`. A claim and a registration commit are mutually exclusive, so a
registered original is never deleted; an interrupted pass resumes from the
`reclaiming` rows. Committed and reclaimed rows are kept. Uploads stored before
reservations existed have none and are left alone.

The values live in the versioned `config/attachment-lifecycle.json` (version 1:
`reservation_ttl_seconds`, `cleanup_interval_seconds`, `cleanup_batch_size`).
`IDEAPOT_ATTACHMENT_LIFECYCLE_PATH` names a replacement file of the same format for
the server and daemon (compose mounts `./config` at `/config`). The daemon
uses `IDEAPOT_BACKEND` like the server (PostgreSQL by default, or the Turso dev
database, which it never migrates) and the blob backend (`IDEAPOT_BLOB_BACKEND`,
see [S3 blob backend](#s3-blob-backend-rustfs)); `--once` runs one pass,
prints `attachment cleanup: reclaimed=N failed=M`, and exits non-zero if a
reservation stayed `reclaiming`.

Cleanup smoke on the PG compose profile with a short TTL:

```bash
printf '%s\n' '{"version":1,"reservation_ttl_seconds":60,"cleanup_interval_seconds":5,"cleanup_batch_size":100}' \
  > config/attachment-lifecycle.smoke.json
IDEAPOT_ATTACHMENT_LIFECYCLE_PATH=/config/attachment-lifecycle.smoke.json \
  docker compose up -d --build app
# Within the 60 s TTL: register one PDF in the workbench, and upload another
# without registering it, e.g. `curl -b "ip_session=<cookie>" -H "Origin: <app URL>"
# --data-binary @x.pdf "<app URL>/api/topics/<topic id>/attachments?filename=x.pdf"`.
sleep 61
IDEAPOT_ATTACHMENT_LIFECYCLE_PATH=/config/attachment-lifecycle.smoke.json \
  docker compose run --rm daemon /app/daemon --once
rm config/attachment-lifecycle.smoke.json
```

The unregistered upload's file disappears from the `blobs` volume and its
reservation becomes `reclaimed`; the registered PDF's 'Open original' still works.

## S3 blob backend (RustFS)

`IDEAPOT_BLOB_BACKEND` selects where the server, daemon and CLI keep PDF, DOCX and image originals:
`local` (default; files under `IDEAPOT_BLOB_DIR`) or `s3` (AD-12, `object_store`
0.14 against RustFS). The default `app` and `daemon` compose services stay on
local files; the `e2e` and `turso-e2e` profiles use RustFS.

| Variable | Meaning |
|----------|---------|
| `IDEAPOT_S3_ENDPOINT` | Endpoint URL, path-style (e.g. `http://rustfs:9000`) |
| `IDEAPOT_S3_BUCKET` | Bucket name |
| `IDEAPOT_S3_REGION` | Signing region, default `us-east-1` |
| `IDEAPOT_S3_ACCESS_KEY_ID`, `IDEAPOT_S3_SECRET_ACCESS_KEY` | Credentials; never logged or echoed in errors |
| `IDEAPOT_S3_ALLOW_HTTP` | `true` permits a plain-HTTP endpoint (default `false`) |

Writes are conditional creates (`If-None-Match: *`): the same bytes under an
existing key succeed, different bytes are an integrity error. Reads verify the
SHA-256 digest and size of the `BlobRef` (the ETag is not used). Requests use a
3 s connect timeout, a 30 s request timeout and at most two retries.

At startup the server, daemon and CLI read the bucket's versioning and object
lock configuration with signed requests and **refuse to start** when the bucket
is missing, versioning is `Enabled` or `Suspended`, object lock or a default
retention is configured, or the configuration cannot be read (wrong credentials,
unreachable endpoint). A versioned or locked bucket would keep the bytes of a
deleted attachment. The server and daemon never create buckets; for development
and e2e, create one without versioning or object lock with:

```bash
ideapot-cli blob-bucket create   # uses IDEAPOT_S3_*; an existing bucket succeeds
```

The compose `e2e` profile starts `rustfs` (`rustfs/rustfs:1.0.4`, pinned by
digest, volume `rustfs-e2e-data`, internal network only) and the one-shot
`rustfs-init`, which runs `blob-bucket create` for the `ideapot-e2e` bucket before
any e2e service stores a blob; `turso-e2e` has its own `rustfs-turso` and
`rustfs-turso-init` (volume `rustfs-turso-e2e-data`), so resetting one profile
never removes the other's originals. Set
`IDEAPOT_E2E_S3_SECRET_ACCESS_KEY` (at least 8 characters; access key id
`IDEAPOT_E2E_S3_ACCESS_KEY_ID`, default `ideapot-e2e-key`) in `.env`.

The e2e servers (`app-e2e`, `app-e2e-turso`) also keep a recovery record, because a
restricting request such as a material deletion is refused without a verified one:
the one-shot `rustfs-recovery-init` (`rustfs-turso-recovery-init` for `turso-e2e`)
creates the separate bucket `ideapot-e2e-recovery` on the profile's RustFS and runs
`recovery-init` (an existing record, exit 11, is kept), and the servers get
`IDEAPOT_RECOVERY_S3_ENDPOINT` (the profile's RustFS), `_BUCKET`
(`ideapot-e2e-recovery`), `_ALLOW_HTTP=true`, `_ACCESS_KEY_ID` and
`_SECRET_ACCESS_KEY` (RustFS has one root key, so both are the `IDEAPOT_E2E_S3_*`
values; no extra secret in `.env`).

The S3 `BlobStorePort` suite, the attachment lifecycle suite (transcript equal to
the memory blob store), a tamper check and the startup refusals (versioning
`Enabled`/`Suspended`, object lock, wrong credentials, missing bucket) run against
a live RustFS; each test creates and removes its own bucket:

```bash
docker run -d --name ideapot-rustfs -p 127.0.0.1:9000:9000 \
  -e RUSTFS_ACCESS_KEY=ideapot -e RUSTFS_SECRET_KEY=ideapot-secret \
  -e RUSTFS_VOLUMES=/data -e RUSTFS_CONSOLE_ENABLE=false \
  rustfs/rustfs:1.0.4@sha256:ed9210d6411d77ffceb70d94b964a3cb7d225983368bc25bebe01e995293dcc2
IDEAPOT_S3_TEST_ENDPOINT=http://127.0.0.1:9000 IDEAPOT_S3_TEST_ACCESS_KEY_ID=ideapot \
  IDEAPOT_S3_TEST_SECRET_ACCESS_KEY=ideapot-secret \
  cargo test -p ideapot-adapters --features s3 --test s3_blob_store -- --ignored
```

The conformance CI job runs the same command against a RustFS service container.

## Tracer Account Setup

The server applies PostgreSQL migrations at startup. For administrator-managed local
accounts, copy `.env.example` to `.env`, set a unique `POSTGRES_PASSWORD`,
`DEMO_ACCOUNT_PASSWORD`, and `CURSOR_KEY` (generate the latter with `openssl rand -hex 32`),
and set `IDEAPOT_BLOB_DIR` to a writable directory for uploaded material originals
(for example `./target/blobs`; it is created on first write). The server refuses to
start without it, and CLI `seed`/`admin workbench` commands must use the same directory.
Then start PostgreSQL and create an account:

The native server and CLI use SQLx's `PGUSER`, `PGPASSWORD`, and `PGDATABASE`
environment fields for database credentials. Keep `DATABASE_URL` credential-free
(`postgres://postgres:5432` in Compose, or `postgres://localhost:5432` for the
host); this preserves raw passwords containing URI-significant characters and
honors `POSTGRES_USER` without constructing URL userinfo. `.env.example` derives
the three SQLx fields from `POSTGRES_USER`, `POSTGRES_PASSWORD`, and `POSTGRES_DB`;
source it with `set -a` as shown below before native commands.

```bash
docker compose up -d postgres
set -a
. ./.env
set +a
cargo run -p ideapot-cli -- migrate
cargo run -p ideapot-cli -- admin account create \
  --handle demo --password-env DEMO_ACCOUNT_PASSWORD
dx serve --package ideapot-server
```

Open `http://localhost:8080/login` to sign in. Account creation leaves an existing
handle unchanged; use `admin account reset` with the same flags to rotate its
password. Session cookies are HTTP-only and SameSite=Strict; set `COOKIE_SECURE=true`
when serving over HTTPS. Never commit the local `.env` file.

### AI session configuration and e2e

Set `IDEAPOT_QUESTION_LIMIT` to the total questions allowed per session (deployment
default `10`) and `IDEAPOT_CONTEXT_INPUT_BUDGET` to a positive integer (deployment
default `12000`). The input budget counts Unicode scalar values in perspective
records and prior conversation, not the topic title, current purpose, or current
question. Perspective records are considered first; records that do not fit are
skipped while later records are still considered. Remaining space holds the most
recent consecutive conversation turns. Missing perspective records are persisted
with the applied budget and shown above the private answer with links to their
workbench records; inaccessible evidence remains a separate count.
Following a missing-record link refreshes the workbench, reveals Exploration view,
and scrolls to the record after it renders. Prior answers included in conversation
history retain their own omission kind/count qualifications; those qualifications
consume the same whole-turn input budget.

The private `wording-clarification` purpose uses the same session question limit:
each successful suggestion spends one question atomically, including an unchanged
suggestion. Its `wording-clarification-v1` context includes only saved decision
wording, conditions, uncertainty and its linked premises. The three wording fields
are fixed input outside the input budget; premise blocks consume Unicode scalar
values in saved order, stopping at the first block that does not fit. Omitted
premises are counted separately from inaccessible evidence. No private Q&A history,
topic title, statement reasons or cited material bodies enter this prompt.

Neither setting has a code-level default. Missing, zero, or invalid input budgets
deny session opening and questions without a model call or commit. Set
`OPENAI_API_KEY`, `OPENAI_MODEL` (default `gpt-6-luna`), and `OPENAI_BASE_URL` for the
production adapter. An approved data-processing decision is also required before
a question can be sent. It belongs to one key, `(topic, provider, purpose)`: approve
demo topics with `ideapot-cli admin data-processing approve`, withdraw a key with
`ideapot-cli admin data-processing revoke` (see below), and raise an exhausted
session's total limit with `ideapot-cli admin session-limit`.

In the private panel the question form sits right under the panel's head. A
member without a session types a question and presses **Ask privately**: that one
press opens the session and sends the question (opening is idempotent; if it fails
the form says the session is unavailable and nothing is asked). The sentence
right above **Ask privately** names what is sent and to whom ("Asking sends your
questions and the claims, conditions and objections you can see to OpenAI under
this topic's data-processing approval.") and describes the **Question** input;
the summary form carries its own provider sentence (generating a summary sends
the topic's title and purpose, the claims, conditions and objections you can see,
the selected questions and answers and the selected materials' contents). Below
**Ask privately** come the form's status line, then the closed **Advanced:
facilitation mode** disclosure, whose mode box starts at **General (no particular
mode)** and sends no mode unless one is chosen, then the session's **Remaining
questions** line; while the budget is spent or the session paused, that stop and
**Resume session** come right after **Ask privately**, inside the form. **More
private tools**, closed by default, holds **Open private session** (only while
there is none), the way to make a breadth and depth check (its results stand with
the panel's records, outside the disclosure), and the insight and summary forms. A
refused question says why and that no question was used: the AI not available for
the topic ("Not asked: AI is not available for this topic. No question was
used."), the topic changing while the answer was prepared, or the model returning
no usable answer; an exhausted budget keeps its own sentence and anything else the
general "could not be generated" one. Questions are still charged only after a
successful answer.

AI key-question and wording drafts show who generated them, what inputs were
used, and any visible perspectives left out of those inputs. Only the requester
sees a draft. Opening a review or filling the wording editor does not record
anything; the member must explicitly submit. Out-of-date drafts cannot be
adopted, and a withdrawn wording source removes the suggestion text from view.

While an AI job is under way, the member who started it sees what the server is
doing, as text next to the control that started it. There are four such jobs,
the four calls of the AI model: a private question (**Ask privately**, also the
question about a chosen objection), a summary to share (**Generate summary**), a
breadth and depth check with its proposed key questions (**Run check**) and an AI
wording suggestion (**Suggest clearer wording for decision wording v{n}**, or
**Request again to confirm** while an earlier request's outcome is unknown).
Each says **Gathering the topic context** (after the job was authorized, the
context the member can see is assembled), **Waiting for the AI model** (access,
context and approval are checked a last time, then the model answers), then its
own saving sentence: **Checking and saving the answer**, **Checking and saving
the summary**, **Checking and saving the check** or **Checking and saving the
suggestion** (Korean: 사안 맥락을 모으는 중, AI 모델의 답을 기다리는 중, 답을 /
요약을 / 점검 결과를 / 제안을 확인하고 저장하는 중), each only once the server
has really reached it. The question's line stands beside **Ask privately** in
its row; every other job's line stands on its own row right below its control's
row, as wide as the form (the wording suggestion's below the request, or below
**Request again to confirm** while that is shown). Idle, the line is an empty
status element with no height; under way it wraps to at most two lines, and the
content below it moves down by those lines only. Every one of these controls
reads **Working…** (처리 중…) while its job runs and keeps its place: the
summary, check and wording buttons keep one box for both labels (their idle and
busy labels share one grid cell, unseen and unnamed), so a long label that
wraps on a narrow screen does not shrink to **Working…**. The focus never moves
to the line. Only the stage is the polite status (`#ask-ai-progress`,
`#sharing-summary-progress`, `#breadth-depth-progress`,
`#wording-clarification-progress`, each `role="status"`); the seconds since the
server took the request (`N s`, Korean `N초`) count up once a second beside it,
outside the live region, so they are not read aloud on every tick. An unknown
stage reads **Working…**. When the result lands the line empties and the focus
goes where it went before (the new turn, the summary, the check's heading, the
new suggestion); a refusal empties it and shows that job's own sentence as
before (a model that fails or times out says the AI model did not return a
usable answer, and the input stays). While the session's budget stops a job its
control has no progress line. The wording suggestion's stage is kept by the
topic frame: leaving the decision screen and coming back shows the current
stage and seconds.

The four server functions — `ask_topic_ai`, `generate_sharing_summary`,
`check_topic_breadth_depth` and `suggest_wording_clarification`, with their
names and arguments unchanged — answer with one stream rather than a JSON body:
the four bytes `IPF1`, then frames of a big-endian `u32` length and JSON
(`crates/wire/src/progress.rs`): a `Progress` frame per stage carrying only
`schema_version`, `job` (`PrivateQuestion`, `ShareSummary`, `BreadthDepthCheck`,
`WordingClarification`), `stage` (`ContextAssembly`, `ModelWait`, `Recording`)
and `elapsed_s`, never the input, a sentence or an identifier, and exactly one
`Completed` last, the session holding the recorded result or a refusal code. A
refusal is that `Completed` frame of a 200 response, never an HTTP error, and a
missing or foreign session gets the same `Completed` with no `Progress` before
it; the refusals a screen tells apart by sentence have codes of their own
(`EvidenceChanged` for a summary of changed evidence, `NotRelated` and
`NoWording` for a wording suggestion), which the client turns back into the
sentence it used to receive, so every form classifies them as before. Access is
checked again before every frame. Progress goes to the requester's response
only: other members see nothing of it, and it reaches no ledger event, live
update or log. The job runs on the server apart from the response: if the member
leaves or reloads, it still finishes and is charged (a question, a summary, a
check and a suggestion are each charged only after they succeed), and
reopening shows its result; a stream that ends without its `Completed` shows
the outcome unknown and sending again reuses the same request. The stream, its
checks and its reader are shared by the four jobs (`crates/web/src/job_progress.rs`,
14.1's `ask_progress.rs` generalized); each server function keeps only its own
checks before the job.

Two test-kit markers hold a job's stages (`[ip-test:slow-stages]`, 1.2 s after
each stage) or fail its model call as unavailable after 3 s
(`[ip-test:model-timeout]`). The slow marker is read from the job's own input:
the question, the requested area names of a check, the questions of the Q&As a
summary uses, and, for a wording suggestion, which has no input, the topic's
title. The timeout marker is looked for only in the requester's own part of the
model request: the question, the requested area names, the chosen Q&As'
questions, and for a wording suggestion the decision wording itself (written by
the member who proposed it — fixtures only). They take effect only with the
test-kit fake model (a `--features test-kit` server with
`AI_TEST_SCENARIO=fixed-answer`, as in the e2e profiles). A production server
has no stage hook (`ai_stage_hook: None`), reads no topic title for it, and the
OpenAI adapter does not know the markers. `e2e/progress-all-jobs.spec.ts`
checks the three later jobs as `progress-tracer.spec.ts` checks the question;
its layout readings are attachments named `jobs-layout-…`.

Each processing-approval command records a new decision, even when its arguments
match an older decision. Repeating an identical seed fixture remains idempotent;
different fixture approvals have distinct command identities.

A processing approval belongs to one key, `(topic, provider, purpose)`, and every
model call (question, summary, breadth and depth check, wording suggestion, claim
draft, automatic questions) reads the approval of its own topic before sending and
again just before the call and before recording its result. Approving a key again
replaces that key's model, response-storage, hosted-tool and criteria settings as a
whole and raises its version by one; the earlier approval stays in the ledger. A
different topic, provider or purpose is never affected, so one `approve` or one seed
changes only the topics it names. `admin data-processing approve` takes one or more
`--topic-id` and records one keyed approval per topic; the optional
`--training-use-excluded`, `--abuse-log-retention-accepted`,
`--abuse-log-note <text>` and `--subprocessors-reviewed-on <YYYY-MM-DD>` record the
approval criteria (provider does not train on the data, the 30-day abuse-log
retention and its legal and harm-prevention exceptions are accepted, the
subprocessor list was reviewed). Without them the approval shows as "no criteria
recorded" and permits exactly the same. `admin data-processing revoke
--revoker-id <uuid> --provider <p> --purpose <p> --topic-id <uuid>…` withdraws the
named keys: nothing is sent for a withdrawn key until it is approved again, which
raises its version once more; a key with nothing in force is left as it is.

Databases that recorded the earlier list-shaped approval (one global list of topics,
only the latest list honoured) are cut over by the migration: the latest list's
topics become version 1 of their keys, and earlier lists stay in the ledger as
history and grant nothing.

Every topic member sees its approvals on the settings screen (`Model data
processing`): each key's state, provider, model, purpose, response storage, hosted
tools, approver, version, recorded criteria and latest change. Only a shared
administrator (designated with `admin sharing admin add`) who is a member of the
topic is offered the controls to approve, replace or withdraw a key; a topic owner
is not an administrator by that fact. A change is previewed first (the approval in
force and the one that would replace it, with the key's version) and confirmed
against that version: if the key moved on meanwhile nothing is recorded and the
screen reads again. The web form asks for the model and all three criteria; the
recorded approver is always the signed-in administrator.

The admin commands accept trusted account, topic, and session UUIDs; account
and topic UUIDs are available in the seed JSON. Manage topic membership and
participation explicitly (a related member must already be a member):

```bash
SEED="$(cargo run --quiet -p ideapot-cli -- seed --fixture e2e/fixtures/tracer.json --json)"
OWNER_ID="$(printf '%s' "$SEED" | jq -r '.people[] | select(.handle == "tracer_owner") | .account_id')"
TOPIC_ID="$(printf '%s' "$SEED" | jq -r '.topics[] | select(.key == "tracer-owner-topic-v1") | .topic_id')"
cargo run -p ideapot-cli -- admin topic-member admit \
  --topic "$TOPIC_ID" --member-handle tracer_observer --actor-id "$OWNER_ID"
cargo run -p ideapot-cli -- admin data-processing approve \
  --approver-id "$OWNER_ID" --provider openai --model gpt-6-luna \
  --purpose demo --topic-id "$TOPIC_ID"
SESSION_ID="<session-uuid>"
cargo run -p ideapot-cli -- admin session-limit \
  --session "$SESSION_ID" --limit 12 --actor-id "$OWNER_ID"
```

#### Expert clarification requests and the session question limit

A session owner can ask a related topic member (never themselves) for
clarification, citing one of the session's AI turns. The question and reason are
the owner's own confirmed text; no model is called. The request is recorded on the
originating private session and counts as one question of that session's limit,
exactly like a private question or a summary. It is sent and debited in one
atomic commit, so concurrent requests, questions and summaries can never spend
more than the limit; the loser fails with a conflict and retrying judges it
against the new state.

When the limit is used up, or the session is paused after exhaustion, the request
is still recorded but stays **unresolved**: nothing is debited and nothing is
sent. Raising the limit with `ideapot-cli admin session-limit` and resuming the
session in S-03 do not send it either; only the owner's explicit **Send now**
(a new command id) moves an unresolved request to pending, and only while the
session has questions left and the recipient is still a related topic member.
A pending request whose recipient later loses access keeps its debit: the
question it used is not returned.

In S-03 every AI turn of the owner has **Ask an expert about Q&A n**. The composer
lists the topic's current related members other than the owner, each with the
reason they were related. These suggestions are computed from topic facts and
nothing is preselected: the owner chooses one
recipient and confirms the question and reason, which are prefilled from the
turn's AI follow-up suggestion when there is one. **Preview request** shows
exactly what will be stored and delivered — topic, recipient, related reason,
question, reason, that only the owner and that recipient can see it, what is not
shared (the private session, its other questions and answers, and its evidence)
and whether sending uses one of the remaining questions or will be saved as
unresolved — before **Send request**. **Expert requests you sent** shows each
request's state: pending and visible to the recipient, pending but no longer
visible, or unresolved with its reason and, once nothing blocks it, **Send now**.

After writing the question the owner may press **Suggest an order with AI**. It is
never automatic: the model proposes an order and a short reason over only the
listed candidates (current related members, not the owner), from the question,
the topic title and purpose, and each candidate's handle and related reason —
no one's private session content. It goes through the model admission path:
it needs the topic's processing approval and debits one question of the private
session (a retry of the same ask is not sent or charged again), and with no
approval or no question left it makes no provider call. An id outside the
candidates is discarded; the order is shown to the owner only, is not stored,
and selects nobody. With no approval, no question left, a failure or an unusable
answer, the related members stay listed as before with a message that says so.

The request, the recipient's answer and **Cannot answer** are forms on the shared
conventions. **Preview request** and **Preview answer** show every problem of the
fields at once (**Not submitted: N fields need attention.**, with the focus on the
first) and the explicit send compares with a request whose outcome was lost: only
the same text confirms it, a changed one is not sent. What is written, the open
form and an unconfirmed request are the topic frame's and stay through a move to
another area or closing the panel; a confirmed request lands the focus on the
new sent request, a confirmed answer or **Cannot answer** on the request's state
line. **Cancel** drops a request that was not sent and is refused with a reason
while an earlier request waits to be confirmed. Records are named by anchors, never
by an identifier, and a link in the attention list opens the panel when it names
a request you sent.

The recipient sees pending requests addressed to them on that topic's page under
**Expert requests for you**: requester handle, question, reason, visibility, the
topic version recorded with the request and the send time. That read carries no
session, turn or command identifier and never opens the requester's session. A
request is visible only while the recipient is a current member and a current
related member and the requester is still a member; this is evaluated at every
read and notification. The recipient receives a content-free `expert_request`
notification; other members receive neither `expert_request` nor `ai_session`
for it and get the same empty list as a recipient with nothing addressed to
them. Unresolved requests are never shown or notified to the recipient.
Removing the recipient hides the request from their list, live notifications and
`Last-Event-ID` replay; admitting them again does not restore it, but relating
them again (`ideapot-cli admin topic-member relate`) does.

#### Expert responses and scoped reuse

On each pending request, the recipient chooses **Answer** or **Cannot answer**
once. **Preview answer** shows the recipient, question, answer and that only the
two of them can see it; nothing is stored until **Send answer**, which is the
explicit release to the requester. **Cannot answer** records an optional note.
A response is recorded on its own per-request exchange stream, never in the
requester's private session; it is the expert's own contribution and records no
understanding, stance or agreement for anyone, and it never enters AI context
assembly. Only the requester and the responder can read it, and the requester
only while the responder is a current topic member: removing the responder shows
**Answered — this answer is no longer available.** with no body. The responder
can **Withdraw answer**; afterwards the body is no longer served anywhere,
although a copy already read is not recalled. The requester can **Withdraw
request** only while it has no response; the question it used is not returned.
Answers, declines and withdrawals are final: there is no editing or re-answering.
**Expert requests you sent** updates live with each state, attributing an answer
as **Expert answer by {handle} · not your understanding check**. Both parties
receive the content-free `expert_request` notification; other members receive
nothing.

When the requester types the same question (normalized as in answer reuse) in
the S-03 question box, **Earlier expert answers you can see** lists answers the
requester and that expert can both still read, with author, source and visible
context changes since the answer; the expert sees their own answer the same way.
In the request composer the list (**Earlier expert answers you and {handle} can
see**) contains only answers between the requester and the chosen recipient.
**Use this answer** re-reads the answer before showing it; neither choice debits
a question or submits anything. Wider sharing of an expert answer is not
available yet (see deferred work).

The server functions are `request_expert_clarification`, `send_expert_request`,
`list_expert_candidates`, `suggest_expert_recipients`, `read_sent_expert_requests_reflected`,
`read_incoming_expert_requests_reflected`, `answer_expert_request`,
`decline_expert_request`, `withdraw_expert_answer`, `withdraw_expert_request`,
`find_expert_answer_candidates` and `read_expert_answer_candidate`.

#### Breadth and depth check

**Check breadth and depth** in the S-03 private AI panel asks the AI which areas
the records you can access cover, how deeply, and what is missing. You may name up
to five areas (80 characters each) and mark each **Normal** (the default) or
**High**; the AI never rates importance and may add areas it finds missing, always
shown as Normal by default. It is a private-session command, not a facilitation
mode: it follows the private-question path (owner check, question limit, the same
processing approval, one question debited) and records only existing events
(`QuestionAnswered`, `EvidenceUsed` with purpose `breadth-depth-check`, the budget
events). The prompt carries your areas, the participation reason of each current
related member (never their handle or id) and whether that member contributed to
records you can access, the titles (never the bodies) of materials you can access
and the same perspective records a private question uses.

The missing related-member perspectives are computed by the product, not the
AI: a related member counts as represented when they authored a claim,
invariant proposal, claim relation, current material or objection that you can
access (records you cannot access never count, so hidden activity changes
nothing). The check is refused with a conflict if the related members change
between the two snapshots. Each result lists the members still related who are
not represented with a link to their participation reason on S-02, the limit
warning **This check uses only records you can access. It is not a complete
analysis.**, and a records-used summary; later membership changes show **Related
members changed since this check** without hiding the stored result.

The result is private to you: it never appears in the Q&A list, S-04 sharing,
answer reuse, summaries, expert requests or later prompts, and it creates no
understanding check, stance or agreement. It is marked stale like other AI
output when the claim evidence it used changes. Sharing a check with other
members is not available yet (see deferred work). The server function is
`check_topic_breadth_depth`.

The areas form shows every problem of every area row at once (a name, a short
name, a different name), puts the focus on the first row with a problem and sends
nothing until the areas are valid. It keeps its areas, and a check whose outcome
could not be confirmed, through a move to another area or closing the panel;
only the same areas send the same command again to confirm it once, and a made
check takes the focus on its heading with **Breadth and depth check {n} is ready.
Only you can see it.** beside the button. Proposed questions are reviewed the
same way: **Include at least one question, or cancel.** and each included
question's problem at once, and the focus on **Added to your understanding check
for Topic v{v}.** once they are added.

Each check also proposes up to five key questions for you alone, each with up
to three possible misunderstandings that the records you can access contradict
or qualify (assembly `breadth-depth-v2`; the prompt adds your participation
reason and the topic's shared key questions, never a handle or id). They come
from the same model call and the check's one question; no other question is
spent. **Proposed key questions for you** lists them with
**Generated content (not verified)**. **Review proposed questions** lets you leave out or edit
questions (one to five, 300 characters each); possible misunderstandings follow
their question and cannot be edited or removed one by one. **Add to my
understanding check** adds the result to your own S-07 check (see [Private key
questions](#s-07-understanding-and-stance)), bound to the current topic version.
Adding is a human command (`adopt_key_questions`) on your private session stream:
it calls no model, spends no question, needs no processing approval and works when
the question limit is exhausted or the session is paused. Adding again from any
check replaces your earlier set; after a topic version change the same proposals
can be added again for free. Proposals whose evidence changed are shown as out of
date without the button; proposals whose source you can no longer access are no
longer shown. Another member using your session or check id gets the same
`not found` as an unknown session, and only you receive the `ai_session`
notification.

### Attention list and personal notifications

**Needs your attention** shows what you can act on now: on S-01 (Home) for every
topic you are a member of, each item labelled `Topic: {title}`, and for one topic
at the top of the overview (one ordered list of every item, the first marked
**Next step** with the sentence that this is guidance, not an order; there is
no separate next-step section) and on the impact area (S-09, the items that
reach it): one component, one item layout (reason, impact, needed action,
`Since {UTC}`, `Read` or `Unread`, the links, **Mark as read**) and one
destination per link on all three surfaces. One order holds everywhere: first
the items that ask you to redo a record of your own that no longer counts at
the current topic version (**Check your understanding again at Topic vN.**,
**State your position again at Topic vN.**), then **Important** before
**Normal**, then the newest, then the item key. The overview therefore shows
the home's items of that topic in the same order, and the impact area the ones
that reach it in that order; the order never changes which items exist or
their importance. A
topic's list is read once by the topic frame (when the overview or the impact
area first opens) and then lives with it: live updates, **Read again** and every
read mark refresh it whichever area is shown, and moving between areas never
announces an item again. Only you can see your list.
It is computed on every read from records you can already read (no stored list,
projection or model call) and is re-checked against your current membership, so
an item exists only while its next step is yours: it disappears when you answer,
the objection is settled, the conclusion is reviewed or you lose access. Each item
shows a reason, its impact, the needed action, `Since {UTC}`, `Read` or `Unread`, and
links to the S-02 area to act in. Items never contain a question, answer, claim
body, objection reason, material title or S-07 reason; only a changed conditional
premise shows that premise's state and condition, and changed decision conditions
show the current conditions.

There are three fixed categories:

- **Expert requests** (`Normal`): a request waiting for your answer, an answer or
  "cannot answer" to your request while you can still read it, and your request
  that was saved but not sent.
- **Changes that affect you** (`Normal`): your understanding check or decision
  statement is no longer current, evidence cited by your claim was revised,
  withdrawn or became unavailable, a concept meaning your claim is linked to was
  corrected, another member's objection to your claim is under review, a client
  statement changed the context for a related member, a response sets the
  current official version's client review for a related member, or another
  member recorded the client's answer to your question, the newest draft of an
  artifact kind needs review, an export you made has no recorded delivery, or a
  delivered export no longer matches the topic.
- **Dissent and conditional premises** (`Important`), for every current member:
  an unresolved objection, a dispute between claims, another member's dissent
  from the current decision wording, a changed conditional premise of a
  conclusion that has not been reviewed since, and changed decision conditions.

Importance is `Important` exactly for the third category. It only orders and
labels the list; it is never an input to understanding, stance, agreement,
access or AI context.

Client-relay items contain only numbers, versions and member handles, never the
client's words, conditions or recording reasons. Context-changing statements
and marked review responses end after your understanding check or decision
statement at that context version (or a later one); supersession, a new official
version and loss of related membership clear the applicable items too. An answer
to your question stays while the answer exists, like an expert answer; marking
it read does not remove it. Kept or unanswered questions, no-response records,
unanswered result relays, an official version not yet relayed, and elapsed time
never create attention items, reminders or daily-summary entries.

Artifact and handoff items (S-10) are derived on every read from the one
snapshot the list already takes; nothing is stored, no event is written, and no
clock, deadline or reminder is an input. They contain only numbers, versions,
dates, template section headings and the item labels of the handoff records,
plus the topic title every item names; never a draft body, a material title, a
target, a purpose, a reason, an excerpt, a concept's wording or an identifier.

- **Draft needs review** (`PRD draft v1 needs review. Recorded changes since it
  was generated reach: Premises and evidence.`; without a named part, `A source
  it was generated from changed since.`): for current related members, the
  newest draft of each kind (PRD, UX, Architecture, Epic, Story) that S-10 asks
  something of, because its standing is **Review needed** or a recorded change
  every member can see (an invariant revision, a client statement correction
  or supersession, a reconsideration, a concept meaning correction that
  reaches it) names a part of it or leaves its scope undetermined. A draft
  whose source is unavailable has no item (S-10 shows **Source unavailable**).
  It ends when a newer draft of the kind exists or the draft no longer needs
  review; marking a draft as an official artifact, closing a reconsideration
  and reading the item do not end it, and a new cause is a new unread item. It
  links to `Open the draft` (`/topics/{topic}/artifacts#artifact-draft-{n}`,
  `artifact-draft-{kind}-{n}` for other kinds) and, when the change has an S-09 row,
  `Review the impact`.
- **Delivery not recorded**: only for the member who exported it, `You exported
  Export 2, a re-delivery of Export 1, at Topic v7; its delivery is not
  recorded.` It ends when anyone records its delivery, or when another export
  that re-delivers the same earlier export is recorded as delivered. Nothing
  is sent or tracked; there is no deadline. It links to `Record the delivery
  ` (`/topics/{topic}/handoff#handoff-record-{n}`).
- **Delivered version changed** (`Export 1, delivered on 2025-01-31, no longer
  matches the topic: Concept 1 (1 meanings) changed since delivery.`): for each
  chain head (a delivered export no delivered re-delivery replaces) whose S-10
  comparison lists at least one change; for current related members and the
  member who exported or recorded the delivery. The comparison is the same
  member-independent one the handoff records show, so every recipient reads one
  identical item; a failed assessment fails the list read rather than reading
  as no item. The item is dated by the ledger event of the comparison's latest
  change (a recorded change, the event that withdrew or revoked a source, the
  opening of a reconsideration; else the export itself), so a change that reads
  like an earlier one (a reconsideration closed and opened again) is still a new
  unread item. A confirmed re-delivery replaces the item of the export it
  re-delivers. Like the records list, attention covers the newest 20 exports
  only. It links to `Open the delivery record`.

All three are **Changes that affect you**: your existing setting (Immediately or
Once a day) applies, there is no new setting, and a live update of
`artifact`, `concept` or `delivery` refreshes the list without a new
notification kind. The wire screens `artifacts` and `handoff` (links only) name
the S-10 pages an item opens; S-10 itself is unchanged.

Your notification settings choose, for the first two categories only, how a
new item is announced. **Immediately**: an open S-01 or S-02 announces it in one
polite live line, `New for you: {category} — {reason}` (the first load of a screen
announces nothing). **Once a day, as a one-line summary**: no live line; during
the next UTC day the list shows one line per category, `Daily summary for
{YYYY-MM-DD} UTC — {category}: {n} item(s) from that day still need your attention.`,
counting items from the previous UTC calendar day that are still listed. On the
same day there is no summary and the items are simply listed. Dissent and
conditional premises are always announced immediately and cannot be turned off
or batched. Settings never change which items are listed, what you can see, or
live-update notifications; there is no email, push or header badge.

**Mark as read** and **Mark all as read** record the item keys in your own
personal stream, so another browser or device shows them as `Read` on its next
read. Reading never removes an item, and neither a read mark nor importance
records or implies understanding, stance or agreement. A new fact about the same
record is a new, unread item. The request and its outcome line (**Marked as
read.** / **Could not mark as read. Try again.**, shown only in the part that
marked, and taking the focus when the answer arrives for the screen that asked)
belong to the topic frame on a topic's screens: leaving the overview before the
answer settles it all the same, and the same keys are sent again with the same
command id after a failure or a lost answer, which the next read confirms.

Settings live under **Settings**, in the navigation's workspace group while a
topic is open, in the panel **Your notifications**
(`/topics/<topic-uuid>/sharing-settings#notification-settings-heading`, linked as
**Notification settings** from the topic's list, a move inside the topic frame;
the hint says **Change them under Settings in any of your topics.**). They are
yours and apply to all your topics, whichever topic's Settings you save them
from.

Nothing here discloses records you cannot see. Item keys are SHA-256 digests,
and items carry no session, request, claim, event or person IDs beyond the S-02
anchors you can already open. A topic you are not a member of and an unknown
topic are the same `not found`; marking someone else's, an unknown or a
no-longer-listed key is the same `not found` and records nothing. If any topic
cannot be read consistently, the whole read fails instead of returning a partial
list. S-01 without a session shows no section; a topic's overview and impact
area without access show the frame's one refusal screen, with no attention
list. Read marks and settings are never shown to other members and create no
notifications.

The server functions are `read_attention_reflected`, `read_notification_settings`,
`set_notification_settings` and `mark_attention_read`.

### S-12 sharing defaults and CLI-designated administrators

Sharing defaults have one **deployment-wide workspace scope**, not multiple
workspace entities or tenant isolation. A topic override takes precedence over
the workspace default. Nonmembers cannot read that policy, and no administrator
roster is exposed.

**Settings** is the topic frame's tenth address,
`/topics/<topic-uuid>/sharing-settings` (page title **Settings · {topic} ·
IdeaPot**), reached from **Settings** in the navigation's workspace group —
shown, and marked **Current location** there, only while a topic is open, since
the policy is read through a topic (the home has no Settings link) — and from
the **Settings** link beside the related members and the attention list's
**Notification settings**, each a move inside the frame. The header keeps the
topic's purpose, versions, freshness line, **Read again** and **Private
questions**, with no content view to choose. The sharing policy read and your
notification settings read start on the first visit and then live with the
frame; neither has a live update, so another administrator's or another
device's change shows after **Read again**. A refused topic is the frame's one
refusal screen, the same on all ten addresses. Until the first read answers the
screen says **Loading settings…** (**Settings could not be loaded.** with
**Read again** when it fails); a later failed policy read keeps the last values
under **Settings could not be read again; the values shown are from the last
read.** and the header's **Not current** line.

The screen leads with two permission-panels. **Sharing defaults**
(`#settings-sharing`) says **Who can change them** (**You can edit sharing
defaults. Administrator designation is managed only through the CLI.** or **Only
designated sharing administrators can change defaults.**), the effective
**Default** with its source (**Topic members (Topic default)**, **Only me
(Workspace default)**; **No sharing default is set. Choose explicitly.** without
a policy), the **Workspace default** and **Topic default** values (**Not set**
when absent) and **Past content** (no retroactivity, below), with a note on the
workspace scope and precedence. Only a designated administrator gets **Change
the workspace default** and **Change the topic default**, on-demand forms
(**Workspace sharing default** and **Topic sharing default**, saved with **Save
workspace default** / **Save topic default**) that need an explicit audience:
submitting without one says **Choose Only me or Topic members.** on the choice
with the focus there and sends nothing. A member who cannot change defaults has
no change control at all; the panel's first row says why. A save closes the form
with **Sharing default saved.** and moves the focus to the sharing panel once the
read shows the saved value; a save by an administrator whose designation was
revoked says **Not saved: only designated sharing administrators can change
defaults.** and keeps the input. A lost answer keeps the form open with
**Outcome unknown** and its input, also after an area move and **Read again**,
and the same submit confirms it with the same command, even when the next read
no longer lets the member edit.

The trusted native CLI is the **only administrator-designation boundary**.
Both `--as` and `--account` resolve existing Human login-account handles; UUIDs,
missing accounts and AI actors cannot be used to manufacture a designation.
Topic ownership does not confer sharing-administrator permission. A CLI
operator can bootstrap or revoke an administrator without already being one;
ordinary default-setting commands still check persisted administrator status.
There is no web designation endpoint.

```bash
cargo run -p ideapot-cli -- admin sharing admin add \
  --as tracer_owner --account tracer_observer
cargo run -p ideapot-cli -- admin sharing default get --as tracer_observer
cargo run -p ideapot-cli -- admin sharing default set --as tracer_observer \
  --audience 'Only me'
cargo run -p ideapot-cli -- admin sharing default set --as tracer_observer \
  --topic "$TOPIC_ID" --audience 'Topic members'
cargo run -p ideapot-cli -- admin sharing default get --as tracer_observer \
  --topic "$TOPIC_ID"
cargo run -p ideapot-cli -- admin sharing admin remove \
  --as tracer_owner --account tracer_observer
```

Omit `--topic` for the workspace scope; include it for a topic override. Values
are exactly `Only me` or `Topic members`. `default get` prints the policy JSON
(`workspace_default`, `topic_default`, `effective_default`, `source`, `can_edit`).
Topic reads require membership; workspace-only reads require a designated
administrator. Topic writes additionally require access to that topic.
Designation and setting commands accept an optional `--command-id <uuid>` for
retrying the same command; absent it, each invocation gets a new identity.
Revocation prevents subsequent policy writes, even by a topic owner. CLI
failures return a nonzero exit status without disclosing protected state.
The CLI and server must share the backend database and `CURSOR_KEY`.

These are **editable initial selections, not permissions or a maximum sharing
ceiling**. With no policy, new material and stance forms retain `Choose
explicitly`. A policy preselects the audience and displays its source, but users
may choose either supported value, including a broader one. Submissions always
carry a concrete value that the server validates; a later policy change never
replaces an already selected submission. Existing sharing preview/commit input
and recipient access checks still apply.

There is **no retroactivity**: changing a default does not change existing
materials, stances, shares, AI conversations, summaries or session insights.
Private AI content starts private even when the default is `Topic members`,
and requires explicit S-04 sharing. No affected-item counts are displayed.

The second panel, **Your notifications** (`#notification-settings`), holds the
signed-in person's own settings for how new attention-list items are announced:
**Expert requests** and **Changes that affect you**, each **Immediately** or
**Once a day, as a one-line summary**, and **Dissent and conditional premises**,
**Always shown immediately; this cannot be turned off.** **Change your
notification settings** opens **Your notification settings**; **Save notification
settings** closes it with **Notification settings saved.**, updates the rows and
moves the focus to the panel. When this read fails the panel says
**Notification settings could not be read.**; the settings are the person's, not
the topic's, so a failure never refuses the topic. These personal settings apply
to all of that person's topics, are not sharing defaults and need no
administrator designation; they never widen what anyone can see (see
[Attention list and personal notifications](#attention-list-and-personal-notifications)).


Artifact links are explicit, version-specific facts, not inferred from imported
Markdown or metadata. Trusted CLI operators can import an artifact, link an
existing version to one or more invariants, and read subsequent revision impacts:

```bash
cargo run -p ideapot-cli -- admin artifact import --as tracer_owner --file ./handoff.md
cargo run -p ideapot-cli -- admin artifact link --as tracer_owner \
  --artifact "<artifact-uuid>" --version 1 --topic "$TOPIC_ID" \
  --invariant "<invariant-uuid>"
cargo run -p ideapot-cli -- admin artifact impacts --as tracer_owner \
  --topic "$TOPIC_ID" --invariant "<invariant-uuid>"
```

Repeat `--invariant` to link additional invariants from the same topic. The
operator's selected account must be a topic member; invalid versions, missing
invariants and empty lists are rejected; duplicate invariant IDs are collapsed.
Repeating an existing link is harmless. Links do not rewrite artifact content, and only later
revisions affect the linked current artifact version. Impact reads contain the
artifact version, invariant, revision cause and recording time, not imported
content. The admin CLI itself is the trusted administrative boundary; no web
linking or artifact update UI is introduced.

The e2e profile builds a separate server with the `test-kit` feature enabled;
it supplies a deterministic fake model and does not use the production OpenAI
key. `AI_TEST_SCENARIO` selects the fixture response scenario. The Playwright
image includes the native CLI, and the e2e server uses only its internal Compose
port, leaving the production app's host port free. The e2e profile passes the same
small budget to app-e2e and Playwright via
`IDEAPOT_E2E_CONTEXT_INPUT_BUDGET` (default `1500`), exposed to both processes as
`IDEAPOT_CONTEXT_INPUT_BUDGET`. The configured suite has 111 spec files and 371 tests per backend stack, including
the browser-only `smoke.spec.ts`, the continuous `kf2-demo.spec.ts` journey,
`experience-tracer.spec.ts` (the experience contract end to end on sign-in, the home and a refused topic: catalog English with the display language fixed to English, 44px targets, visible focus and measured contrast on every action and input, the on-demand topic form, an identical coded refusal for an inaccessible, a missing and a malformed topic, and a language switch that changes only `html lang`; it prints a `[budget]` line per screen and does not fail on the default view budget),
`experience-gate.spec.ts` (six whole-surface tests: all fourteen screens at desktop and phone widths, default and expanded content, private assistance and sharing preview, primary actions, keyboard-measured contract budgets, same-named-action reporting and planted floor/primary-action failures),
`app-shell.spec.ts` (the application shell: the signed-in navigation names the person and offers sign out with the skip link as the first tab stop and no command palette, theme toggle or dark preference; a topic's navigation, context header and page title name only a topic the viewer can open, with the same shell for an inaccessible, a missing and a malformed id; an unknown address and the retired `/session/:id` address answer 404 with the not-found screen, also without a session; the compact navigation opens and closes without trapping focus; it prints a `[budget] not-found` line),
`topic-screen.spec.ts` (the restructured topic screen: the overview leads with the one list of what needs attention, its first item marked **Next step**, then the current context and the state of each area, with no input in its core and a `[budget] topic-overview` line; the summary's **Next actions** holds only the conditional assumption to review, and its empty **Current judgments** and **Key evidence** say what they mean; the context summaries of the overview, the evidence-and-claims screen and the understanding-and-stance screen keep disagreements, conditions, uncertainty and access limits with a link to the claim, and a private material is never named; a claim is recorded from the on-demand form beside the claim list, which keeps its draft when closed and, once the server confirms a record, closes with **Claim recorded.** beside its button and moves the focus to the new claim, with a `[budget] topic-evidence` line; the header keeps the content view and the one freshness line across areas and survives a failed read; the understanding and decision screens open the evidence they rely on in place, the three area addresses refuse like the overview, with `[budget] topic-understanding` and `[budget] topic-decision` lines),
`form-conventions.spec.ts` (the record-claim form on the shared form conventions: every problem at once with the focus on the first, the confirmation condition only for a conditional assumption and kept while hidden, the form closing on the server's confirmation with the focus on the new claim (also when the official view was on while it arrived) and an empty form on reopening, a draft and a lost response that survive a move to another area and are confirmed by the same request, recording the claim once, and an empty evidence group that takes the focus; the open form's error state meets the experience floor),
`workbench-forms.spec.ts` (the other S-02 authoring forms on the same conventions, four tests: **Revise purpose**, **Propose invariant** and **Revise invariant** showing every problem at once with the focus on the first and nothing sent, then closing on the server's confirmation with the focus on the header's purpose line or the new or revised invariant and reopening from the current value; **Review claim** with its confirmation condition only for a conditional assumption, two problems whose count follows a change of state, and the focus on the reviewed claim after the commit; **Relate claims** with three problems, a claim related to itself refused on **To claim** without a request, and the focus on the new relation row; **Raise objection**, **Maintain objection** and **Resolve objection** with the acceptance fields only for **Accepted**, three acceptance problems, and a finished resolution that keeps **Resolution recorded.** but no longer offers its button; and a lost response on **Revise invariant**, **Relate claims**, **Raise objection**, **Maintain objection**, an unresolved **Resolve objection** and a final (**Accepted**) **Resolve objection** that keeps the open form, its inputs and its message and is confirmed by the very same request, recorded once (the final one even after the next read already shows the objection finished); a move to the overview and back is exercised on **Revise invariant** only (the form is still open, with its inputs and message, before anything reopens it), and a changed input refused with no problem shown on **Relate claims** only; a relation that already exists is refused by the server on **To claim** in `topic-workbench.spec.ts`; the open error state of **Revise purpose**, **Propose invariant**, **Revise invariant**, **Review claim**, **Relate claims**, **Raise objection**, **Resolve objection** and the open **Maintain objection** form meet the experience floor together with their opening buttons),
`materials-screen.spec.ts` (the S-05 materials screen, four tests with `tracer_owner` and `tracer_observer`: the source-records keep the original apart from its extraction or interpretation and name withdrawal and a lost original location as different states, each with its own line, a withdrawn material is not offered as evidence or AI context and a registrant-only material is never named to a member who cannot open it (only the count of cited items out of reach), with the claims citing a material listed as short claim-records and the permission-panel saying who can open it; the file and image registration showing every problem at once (title, file and audience; then an image's interpretation and position, drawn only for an image) with the focus on the first and nothing uploaded or sent, then uploading once and landing on the new material, and reopening empty with the file input still chosen; the offline record and the online preview on the same conventions; and a lost response on a registration, a new version, a withdrawal and a PDF registration that keeps each form's inputs across a move to another area, is confirmed by the very same request (a PDF without a second upload) and is recorded once, a withdrawal staying offered until it is confirmed although the next read already shows it; the closed materials section and every open error state meet the experience floor),
`material-deletion.spec.ts` (the S-05 deletion request, fifteen tests with `tracer_owner` and `tracer_observer` on topics of their own: only the registrant (and a topic administrator, below) is offered **Request deletion of the original text** on a material, and confirming says before it is sent that reading and reuse stop now and the deletion is not confirmed; the record then becomes the row **Material awaiting deletion confirmation** at the same `material-{id}` anchor with the focus on it, no title or text, the state **Removal confirmed, steps remain** once the server has read the removal (**Deletion not confirmed yet** until then; the server removes the stored text once when it accepts the request) and the one button **Check again**, and it stays across a reload; a member who is not the registrant sees no control before and no record, row or word of it after; when the answer to the request is lost the page sends no second command and still converges to the row without a reload, replaying the lost request byte for byte returns the first result and cursor, with the focus on the row, no second request and nothing held in the work mode, a reload shows exactly one row and a reader sees no trace; `tracer_scope_admin`, admitted to the topic as its administrator, requests deletion of another member's text and the registrant sees the row too; confirming by keyboard alone lands on the row with the focus on it, in English and Korean at 320, 390, 719 and 1280px; and checking again by keyboard announces the result as a status with the focus kept on **Check again**, lists the reason still open, never says **Deletion confirmed** and says the same after a reload, in English and Korean; a row that was drawn while the server was still removing the text, or before the recovery record held the request, reads its progress again after 0.5, 1, 2, 4 and 8 seconds, changing only the state line, the note and the reasons, with no focus move and no announcement, and stops when neither is left, on a press of **Check again** or when the row goes; if every answer says removing it reads six times in all and then not again, and **Check again** still works; a check pressed while a repeat waits keeps its own answer over the late one),
`deletion-dependents.spec.ts` (AI output made from a material whose deletion was requested, four tests: with a Q&A and a summary of the material to be deleted, a summary of an unrelated material that is shared with `tracer_observer`, the registrant's request leaves the owner's summary and the recipient's received share without any text; the owner (the registrant) reads the one reason **Made from an original whose deletion was requested** and its note, the summary's share held as historical and the material no longer offered to attach, while the recipient, who may not ask about the deletion, reads only **Source withdrawn** and its note and no sentence that names a deletion, and the unrelated Q&A and summary and their received share read byte for byte as before, all of it the same after a reload; the registrant's reason and note in Korean; and an administrator's request while another member keeps an Only-me summary made from the material, after which that member reads no text and only **Source withdrawn**, not that a deletion was requested, and the requester, the registrant and a third member (`tracer_consultant`, with the screen open during the request) see no new line, summary, count or attention item; and a summary shared with both `tracer_observer` and the seeded sharing administrator, after the registrant's request, where the administrator reads the deletion reason and its note and `tracer_observer` reads only **Source withdrawn**),
`deletion-audit-flow.spec.ts` (the 8.12 integration check with synthetic data only, two tests, in the PostgreSQL stack, the Turso stack and, over HTTPS, the pilot profile (`pilot-https` project): the first drives one deletion end to end: a material's deletion is requested through the operator CLI with a known command id and the recovery record configured (the test-only `IDEAPOT_E2E_RECOVERY_S3_*` variables of the Playwright containers, mapped to `IDEAPOT_RECOVERY_S3_*` for those child processes only), so the row **Removing, not confirmed yet** shows the stored-text reason before any removal ran, `deletion-status` exits 19 and `deletion-copy attest` is refused with 21 and changes nothing; **Check again** moves it to **Removal confirmed, steps remain** with only the inventory reason (never the recovery-record reason); a backup retained until 2099-12-31 is registered, an early `gone --evidence retention-elapsed` is refused with 20, both inventories are attested and the row lists the copy reason without the copy's label or date (also read fresh in Korean, meeting the experience floor at 1440×900 and 390×844); the operator's `gone --evidence operator-removed` makes `deletion-status` exit 0 while the row still reads the earlier stage, and the next **Check again** announces **Deletion confirmed** with the button gone and the focus on the result, kept after a reload; `recovery-check --with-db` and `recovery-apply --expected-head` run on the live stack, the row stays confirmed and the text never returns for the owner or the observer; and the signed checkpoint of the stack's own ledger verifies; the second makes a scratch ledger of the stack's backend (a scratch PostgreSQL database through `psql`, or a scratch Turso file), signs it with a key of random bytes and checks `verify-ledger`: the signed prefix, an append after the signed cutoff, an altered copy and a copy signed by an untrusted key (both `reason=signature`, the original still passing), one stored event changed in the scratch ledger (`reason=payload`, passing again once restored) and the same bytes from preparing an unchanged ledger twice, attaching a `tamper-record` of exit codes and masked output lines),
`material-names.spec.ts` (the per-material controls' accessible names with `tracer_owner` and `tracer_observer`, two tests: **Open material**, **Register a new version**, **Withdraw this material** and the **Reason for new version** field each name their material as the visible label, `: ` and the title, with ` (n of m)` only for a title the viewer sees more than once and never counting a material the viewer cannot see, a viewer without permission seeing no new-version or withdrawal control, and the Korean names `자료 열기: …` with ` (n/m)`),
`version-terms.spec.ts` (the version terms and the header boundary with accounts made for the test alone, in English and Korean, two tests: a topic whose purpose, topic, decision wording and material versions are four different numbers keeps each number and target (the header's `Purpose v… · Topic v…` unchanged) with the plain-language gloss once per screen per version kind (`data-gloss` `topic purpose` in the header, `topic` on the home, `wording` on the decision screen, `material` on the materials screen); the header's accessibility tree reads the area, then a visually hidden `Versions:` / `버전:`, then the versions only when the topic's facts are read, and has neither the lead-in, the versions nor the gloss when they are not),
`compact-nav-purpose.spec.ts` (the opened navigation below 720px and a long purpose with accounts made for the test alone, in English and Korean, with overlay scrollbars and with classic, space-taking ones (`ignoreDefaultArgs: ['--hide-scrollbars']`; the width a scrollbar takes is measured as `offsetWidth - clientWidth` of the scroll owner and attached as `compact-nav-scrollbar-…`, never assumed), four tests per mode over 320x568, 390x844, 719x900, 720x900 and 1280x900 with a one-sentence and a 600-character purpose: below 720px `.app-frame` is the one scroll owner, so the opened navigation, the toggle and the header move by the same amount when it scrolls, the navigation has no height cap and no scroll box, every navigation link and the screen's ends are reachable, Tab and the 3px focus rings are not clipped, Escape closes the navigation and focuses the toggle, and a chosen destination closes it, changes the route without a reload and focuses the main region; with the private panel open the stacked panel shares that scroller; the purpose is rendered in full (its text holds the seeded purpose, no line clamp, no ellipsis, both ends scroll into view) and nothing is clipped horizontally; from 720px up the layout is unchanged (the navigation column, or folded behind the toggle with its 60vh cap while the panel is open below 1392px), and 719px against 720px switches between the two; the header's height is only reported against 200px as `screen-measure-header-height`, never asserted),
`success-lifetime.spec.ts` (the lifetime of a member's own success sentence, result placement and the empty proposal box with accounts made for the test alone, three tests: a claim's `Claim recorded.` stands once, a follow-up whose answer is lost shows no success while its unknown outcome, draft and resend survive an area move, and leaving and returning ends the confirmed sentence while both records stay; a statement's `Statement recorded.` ends when another member's change raises the topic version, and a decision with an untouched proposal draws no empty bordered wrapper while the opener offered before any wording still draws its own; in a list of 12 or more attention items `Mark as read` draws exactly one result inside the marked item's list item (middle item, first item) and focuses it once with the item in view and the end of the list not scrolled to, a mark answered while the member is on another area draws nothing and moves no focus, and `Mark all as read` draws one result after the list outside every item),
`topic-workbench.spec.ts` (the workbench with an isolated pair of topics and separate owner and member browser contexts: all four verification states, directed relations, review history, response-loss retry, explicit audience and file validation, and private metadata kept out of the HTML, the accessibility snapshots and the page title; and the versioned topic profile: requirements, constraints, desired outputs and the product owner changed together with a reason, read by another member, with only the current product owner able to reassign ownership and only to a current topic member, changing no access),
`concept-relations.spec.ts` (three tests: conditional directed relations between two meanings with their reverse, correction and retraction, links to a claim, the decision wording, the official record and a client statement with a moved target shown at its recorded and current version; an Only-me source seen only by its owner; and the unchanged numbers of members who cannot see hidden activity),
`sm-c2-presence.spec.ts` (the SM-C2 presence matrix: owner, related observer, consultant and outsider each see exactly what their permissions allow of the open objection, the `Disputes` relation, conditions, uncertainty and access limit, hidden evidence only as a count, at five devices, and state and history after a material change),
`structural-evidence.spec.ts` (blocking structural checks of the experience gate's blind spots, each with a planted failure: Tab order against the visual order at 720 to 1391px with the private panel open, a focused control not covered while the screen scrolls, the heading tree in loaded and expanded states in English and Korean, the work-mode status and one more live region present and changing once, and Korean sentences present on the overview, decision and evidence surfaces of a topic whose six summary sections all have content, the six summary titles included with no English exception; real screen-reader speech, the meaning of Korean sentences and the SM-C2 confirmation by the affected people are attached as `human-pending` and reported under `Human confirmation pending (not passed)`, never as passed),
`seam-fixes.spec.ts` (regression for the seam fixes of the epic 12 retrospective with an owner made for each test, three tests: a check answered in an earlier visit of Understanding tells no `Understanding check recorded.` and takes no focus while the same-visit check does and the record shows either way; an explicit switch to simple view cancels the landing of a pending check, so the focus stays on the work-mode switch and the record is shown; closing the private panel ends the `Insight saved.` sentence while the insight stays),
`access-boundary.spec.ts` (topic membership grants topic access but never another person's private session),
`ai-session.spec.ts` (private AI answers exhaust the configured budget and stay hidden from another account),
`alignment-stance.spec.ts` (S-07 versioned private understanding and independently, explicitly disclosed stances),
`connector-failures.spec.ts` (every failed fetch is one fixed reason with a single hit and nothing recorded, an unconfirmed outage survives a lost response, and a second import while the first is fetching is refused),
`consensus.spec.ts` (S-08 explicit versioned agreement, competing drafts, pinned versions after an explicit reload and reused outcome-unknown requests),
`live-updates.spec.ts` (cross-process notifications refresh authorized views, replay and revoke without navigation),
`pilot-https.spec.ts` (runs only in the `pilot-https` project over HTTPS, `scripts/verify-pilot.sh`: the page is served from `pilot.test` in a secure context, the `ip_session` cookie has `Path=/`, `HttpOnly`, `SameSite=Strict`, `Secure` and a 12 hour lifetime, a topic opens without another login, logout removes the cookie and revokes the session, and a plain-HTTP login attempt gets no session cookie),
`partial-perspective.spec.ts` (S-03 omitted perspectives with their detail links and no inaccessible context, and a stale workbench refreshed before navigating),
`sharing.spec.ts` (selected sharing, derived-input boundaries, cancellation and withdrawal),
`stale.spec.ts` (open material bodies tracking returned versions, revisions invalidating only this topic's evidence, understanding and consensus preview, and new-version drafts keeping their inputs),
`tracer.spec.ts` (the older initial topic list cannot overwrite the post-submit refresh, topic submission retries keep the request, a topic is visible only to its owner, and anonymous OpenTopic cannot persist),
`alignment-consensus.spec.ts` (the member table of S-07 and S-08 with `tracer_owner` and `tracer_observer`, four tests: an understanding check, no stance and no statement as separate named states with symbols and equal colours, another member's alignment shown only as a limit of confirmation with a count line and nowhere in the page, the accessibility tree or the reads, a stance shared with the observer shown in its own cell while a private one never is; the five forms' batch validation with a summary, first-error focus and the focus landing on the new record (key question, understanding check, stance, decision wording, revision and statement), the blocked **Check your understanding** with its reason, the server's refusal of **Agree** without alignment, and the overview's own-state lines with no other handle; and a lost stance and a lost statement kept, with their inputs, across a move to another screen and a read again, then confirmed once by the same request),
`assistance-panel.spec.ts` (the private AI panel S-03 and the sharing preview S-04 with `tracer_owner` and `tracer_observer`, four tests: the panel opened from the header's **Private questions** beside the topic without covering it, a member without a session drafting and asking at once with the provider sentence above **Ask privately** and **Open private session** waiting in the closed **More private tools**, answering there with the focus landing on the new turn, the official view's answer landing at once, and a direct **Share Q&A 1** opening the preview right below that Q&A inside the panel (never at the head of the main column, the other Q&A only offered unchecked under **Also share**) and Cancel leaving the panel and the draft as they were; another member seeing nothing of the panel and receiving only what the preview shared, with the scope and permission rows and the recipient chosen by the owner; the panel stacking behind the area at 390px with the same actions and its preview inside the Q&A, and at 1280px folding the navigation behind its toggle to stand beside the area with **Ask privately** in view, the navigation coming back when it closes; and the insight and summary forms' batch validation, success sentences and focus landing, a direct share of an insight and a lost question confirmed once with the same command),
`expert-and-checks.spec.ts` (the expert requests, the breadth and depth check, the key question review and the AI wording suggestions on the shared form conventions with `tracer_owner` and `tracer_observer`, four tests: a request, an answer, an areas form and a review with two or more problems each showing every problem at once with the focus on the first and nothing sent, a request or an answer previewed and sent only from its preview, and the focus landing on the new sent request, the recipient's state line, the new check or the line that says the questions were added; a lost response kept through a move to another area with its input and its line, a changed input refused with the earlier request unconfirmed and the put-back input confirming it once with the same command; the recipient's answer draft kept through a move between areas, one form open at a time and the overview's expert attention link opening the closed panel on the request; a wording suggestion's unknown outcome kept through a move and confirmed once; every open state meeting the experience floor and no record identifier in the panel, the recipient's section or the attention list),
`attachments.spec.ts` (PDF/DOCX originals and extraction, image originals with interpretations),
`offline-records.spec.ts` (direct records, recorder explanations and missing records),
`online-material.spec.ts` (online documents from the allowed fake sources: preview and registration for the registrant only, policy refusals, unconfirmed fetch failures and lost-response recovery),
`connector-credentials.spec.ts` (authenticated online documents: a missing, installed, revoked, rotated and world-readable secret file, a rotation retry under two members, and providers that reflect the token),
`connector-scope.spec.ts` (connector scopes, three tests: a grant with a path prefix made by the seeded scope administrator shown to members on S-12 (live) and on the online form's **Allowed addresses start with: …** and to no nonmember, with an address inside it registered and one outside it refused with the policy sentence before any request; other paths, a sibling prefix, an encoded dot-dot, an unconfigured connection, another topic's grant and a redirect out of the grant all refused alike with no write; and a revoked scope marking its materials **Connector scope revoked** without taking back their versions or claim citations, closing new citations and **Import again**, a narrower re-grant leaving the mark and a re-grant of the same scope closing it),
`connector-sharing.spec.ts` (sharing the stored copy of online material, three tests with four accounts made for each test alone — the registrant, a member recipient, a member who is not chosen and a nonmember: the registrant's **Share** on a fetched, in-scope document (an unconfirmed import offers none) opening a preview that names the **Source boundary**, the no-access and no-onward-use sentences and the non-public warning, with **Share** disabled until a recipient is chosen and **I am giving the members I choose a copy of this material. They do not get access to its source.** is checked, that check ending with any change of the recipients, and the share leaving the recipient with the stored copy, the **Source boundary** row and the stored-copy note while the other member and the nonmember find nothing and the fake source receives no further request; the recipient's private question and summary withholding the claim that cites the shared document (one **View withheld record 1** and no other missing kind, none of the document or claim text in the answer) while the claim on a shared file material is not withheld; and a scope revoked after a preview refusing the held commit with nothing shared, an earlier share staying readable and stoppable, and **Share** no longer offered for the revoked materials),
`connector-refresh.spec.ts` (refreshing online material from its source, three tests: a refresh that finds a changed document recording one observation shown only to the registrant — both version markers, **Show the newer version** with the text as written and **Adopt this version** — while the topic version, other members' claims and every other member's screen and stream stay as they were, a repeated refresh recording nothing, and an **Adopt this version** whose response is lost keeping its request through a live update and a Reload until **Retry adopting the newer version** confirms the one revision and the registrant's own citing claim shows **Cited material revised: v1 → v2 (your Only-me material) — review needed**; a refused source recording one access loss with the fixed reason even when the refresh's response is lost, **The source still gives no access. Nothing was changed.** and **Could not refresh: … Nothing was changed.** writing nothing, and the answering source closing only that loss with **Access to the source was restored.** and returning the material as evidence; and a document removed at its source recorded as lost with **If the document was removed at its source, you can withdraw this material.** for its registrant alone, withdrawn only by the registrant's own **Withdraw**, after which no refresh is offered),
`connector-git.spec.ts` (Git documents, four tests against the fake Git host with one branch, one set of paths and three accounts (owner, observer, nonmember, with their own per-member connector budget) of each test's own: a preview and registration at a branch whose **Pinned commit** equals the commit the host reported and whose SHA-256 equals an independently computed digest of the normalized text, shown as **Channel: Git document** with its repository, path, **Reviewed commit**, tracked branch and **Only me** to the registrant alone, a tag registration that is **Not tracked: registered at a tag.**, and no trace for another member or a nonmember; one fixed refusal for paths outside the grant, encoded and malformed paths, repositories outside the configuration or the topic's grants and other connections, before any request to the host, and a nonmember's `not found`; closed reasons for a symbolic link, a submodule, a directory, an LFS pointer, an oversized file and a format that is not text, an unconfirmed registration of a repository that denies the connection that is kept out of evidence and AI context and becomes a confirmed Git document by **Import again**, and a branch that moved after the preview refused without a write; and a lost registration response recovered with **Retry registering the Git document** after a live update, a closed form and Reload, with the byte-identical request, one material and no second read),
`connector-git-versions.spec.ts` (versions of a tracked Git document, three tests against the fake Git host with a branch and paths of each test's own and two accounts (owner, observer) made for it: a commit that changed only another file asks the host and records nothing, a commit that changed the document is shown as **Latest at the source** beside the **Reviewed version** with the topic unmoved, **Compare with the newer version** draws the hand-worked rows as text (a line of markup stays text, each line isolated) from the stored copies without asking the host, a third version turns the open comparison into **A newer version was found since this comparison. Compare again.**, a document over `version_diff.max_lines` says so without rows, the adoption whose response was lost is confirmed by the byte-identical retry and moves the reviewed commit, and nothing reaches the observer's stream, responses or screen; a force push that keeps the text, one that changes it and a reviewed commit removed at the host say **Reviewed version unavailable at the source** and keep the stored copy, a document registered at a tag has no **Refresh from source** and its refresh is refused without asking the host, and closing the comparison returns the focus to its button; a document deleted, moved or renamed is an access loss whose response was lost and retried once, never names the new path and says **If the document was moved or renamed, register it again from its new path.**, a failing host changes nothing and the document's return is a restoration),
`connector-slack.spec.ts` (Slack conversations, four tests against the fake Slack workspace with channels, members, messages and three accounts (owner, observer, nonmember, with their own per-member connector budget) of each test's own: a private thread previewed and registered for the registrant alone, shown as **Channel: Slack conversation** with its **Conversation scope**, **4 messages from 3 speakers**, **Source boundary: Private channel**, the permalink as text and the fixed **Agreement in a message is not team agreement**, whose stored text equals a hand-rendered transcript and whose SHA-256 equals an independently computed digest, while a thread full of "I agree", "LGTM", "동의합니다" and reactions leaves the stream with one material notification, the decision panel unchanged and no member ID, e-mail address, reaction name or token on any screen, answer or event stream of the owner, the observer or a nonmember; one fixed refusal for a channel without a grant, another topic's grant, a direct-message ID, a connection that is not Slack and a value that is no channel, with no request to the workspace, a group direct message refused with **Could not fetch: The conversation is a direct message.** and no **Register as unconfirmed**, a channel the bot has not joined, a window longer than `conversation.max_window_days` and a form that judges an end before the start or a link to another channel without sending; a public channel's two-hour window registered with its reply-count and system-message lines and **Source boundary: Public channel**; a reply edited at the source shown as a newer version beside an unmoved topic and adopted as version 2, a channel that turned public reported as **The channel changed between public and private at the source. Nothing was changed. Register the conversation again to record the new boundary.** with nothing recorded, and a first message deleted at the source recorded once as an access loss; and a lost registration response kept by **Retry registering the conversation** through a live update, a closed form and Reload until the byte-identical retry returns the one material without reading the workspace again),
`connector-attention.spec.ts` (attention items for connector materials, three tests over the fake Web, Git and Slack hosts with three accounts (registrant, a member recipient, a member who is not chosen) made for each test alone and every list kept open on the home and the topic's overview: a changed document the registrant refreshed becoming the **A newer version of a material you imported was found at its source. The topic still uses version 1.** item for the registrant alone, on both lists without a reload, with the link **Open the material** to the material's record in the evidence area, a refresh of a source that cannot answer and a Slack channel that turned public leaving no item, the read mark kept through a repeated refresh and **Adopt this version** ending the item; a refused document becoming **The source of a material you imported no longer gives access to it.** for the registrant and **The source of a material shared with you no longer gives access to it.** for the member the copy is shared with (its impact saying the stored copy is unavailable as evidence) and nothing for the member who is not chosen, a recovery ending both, an administrator's scope revoke replacing them with the revoke sentences for the same two members, and stopping the share ending the recipient's; and a Git document whose reviewed commit left the branch (the same text, then other text merged into one newer-version item with the unavailable sentence), an unconfirmed import until **Import again** succeeds and a Slack thread edit, each for the registrant alone while the Git copy is shared with the recipient (stopped before adoption) and the member who is not chosen stays the control, the unconfirmed item coming back with its key and read mark when the revoked scope is allowed again, none carrying a title, location, provider, marker, reason or identifier beyond the link's anchor),
`connector-journey.spec.ts` (the connector inputs as multi-user journeys over the fake Web, Git and Slack hosts, three tests with accounts made for each test alone: the topic's owner, a registrant who is a member but not the owner, a bystander member, and a nonmember who owns a topic of their own whose event stream is watched from before the first registration with its own topic's frames as the positive control: a sharing administrator's grants of a Web prefix, a Git repository prefix and a Slack channel listed live on the owner's settings, a non-administrator's grant attempt, a revoked scope, an address outside the grant and two private addresses refused alike with no record (the fake host's counters show no request to its own refused paths; the private addresses are refused before any fetch by their refusal and by the absence of any record), a Web page previewed and registered with the **Fetching…** and **Submitting…** progress shown and its source, original address, provider, collection time, version and **Only me** on the record, a failing page registered as unconfirmed and never offered as evidence, a Git document registered at its pinned commit and branch, a commit to another file observing nothing, a refresh shown pending (**Checking the source…**) and then a changed page or a commit to the cited file shown as reviewed and latest versions, compared and adopted by revising only the claim that cites it while an unrelated claim, an unrelated material and the topic keep their versions, the copy shared with the owner under its origin boundary with the adopted text and not the superseded one, still outside the AI answer (the citing claim withheld) and the external handoff candidates (a control concept listed by number and title, the concept resting on the connector material not), a Slack message that says the team agrees leaving the alignment, stances and decision unchanged, a first message deleted at the source an access loss that rebuts nothing and marks the claim that cites the thread, scans of every other account's streams, answers, pages and titles for planted literals and account identifiers repeated at a fence after each state-changing step, each scan with a positive control, and the evidence screen with the Web, Git and Slack records opened passing the shared experience floor at both widths),
`withdrawal.spec.ts` (material withdrawal, original-location loss and independent-review limits),
`private-revision.spec.ts` (Only-me revision privacy and active-share boundaries),
`ai-stale.spec.ts` (AI derivative staleness, blocked reuse, regeneration and private-cause recipient isolation),
`objection.spec.ts` (objection lifecycle, accepted corrections and history, live member refresh, context invalidation, AI regeneration, hidden citations and private-evidence refusal),
`objection-ai.spec.ts` (explicit objection selection and submission, single-question debit, passive follow-up, prompt-derived recorded facts and hidden-citation privacy),
`facilitation-mode.spec.ts` (unselected questions, all five explicit facilitation modes and generated-content notices, persisted private modes, per-question reset, AI insights without automatic claims and direct contribution, recipient/nonowner privacy, and unchanged budget/processing-approval guards),
`answer-reuse.spec.ts` (normalized own-answer candidates and mode/topic boundaries, read-only Use and ordinary re-ask debit, shared attribution and visible-change reasons, third-member privacy, revocation before Use, and stale own/shared-answer exclusion),
`expert-request.spec.ts` (related-member candidates without preselection, an explicit AI-suggested order that selects nobody and is hidden when the question changes, browser-side validation, the full request preview and edit, recipient-only live delivery and content-free `expert_request` notification, no session/turn identifiers for the recipient, unrelated-member and other-topic isolation behind a public-material fence, recipient removal with `Last-Event-ID` replay, re-admission and re-relation, and limit-blocked unresolved requests sent only explicitly after a limit raise and resume),
`expert-response.spec.ts` (answer preview and edit with browser-side validation, requester-only live delivery with attribution and an unchanged question limit and understanding, other-member isolation behind a public-material fence, normalized S-03 and composer reuse limited to the two parties with a read-only Use and a visible context-change reason, request withdrawal, decline with a note, answer withdrawal with a fresh Use read, and responder removal hiding the answer; requires `IDEAPOT_QUESTION_LIMIT` ≥ 6),
`breadth-depth.spec.ts` (a private check with requested and AI-designated areas, the requester's High/Normal choices, the computed missing related-member perspective with its S-02 link, no leaks to other members, SSE or the Q&A list, no alignment records, live changed-members display and a fresh check, and the last question pausing the session; requires `IDEAPOT_QUESTION_LIMIT` ≥ 3),
`individualized-questions.spec.ts` (two members' different reviewed and edited private key-question sets added from their own checks without spending a question, no set, count, text or `ai_session` notification for the other member behind a public-material fence and the same `not found` for a foreign adoption, alignment held by a blank private answer or an unmarked point but not by a marked disagreement, an earlier Aligned check kept with a re-check prompt, supersession by a new topic version with a free re-adoption, and a withdrawn source removing every question text including earlier checks; requires `IDEAPOT_QUESTION_LIMIT` ≥ 3),
`understanding-journey.spec.ts` (the understanding check's journey for `tracer_owner`, six tests: with no key question the area leads with the member's summary and one link to add a key question, the check blocked as before and no pager; one question as a single page without pager chrome, a `?` answer counted as an answer and a blank or "I don't understand" answer held exactly as the server says, the summary and the newest record showing the same sentence; many questions shown one at a time with Previous and Next, hidden steps out of the accessibility tree and the Tab order, every typed answer, unclear mark and reason kept across Previous and Next and the request carrying every question in order; a question whose text is empty or only question marks labelled "Question without text" and still in the request; the same pager, fallback and summary in Korean; and **Re-check now** as a link to the understanding step while the check is due and as a button that opens the statement form in place once the check is aligned),
`attention-list.spec.ts` (the related expert's live S-02 and S-01 request item with a batched setting and no announcement, unrelated-member and S-01 isolation behind a public-material fence, the contributor's announced objection item, an unresolved objection and a changed conditional premise listed and announced to every member regardless of settings, read marks that persist without removing an item or changing another member's, unchanged S-07/S-08 sections, items that end when answered, reviewed or access is lost, S-12 personal settings that persist without changing the listed items and do not exist for a nonmember topic, and the home list's one read on the wire: a visit reads once under the live connection's first frame, another member's changes during a held read make exactly one read after it under the newest cursor, and moving to another page or signing out is not held up meanwhile; a visit whose live connection brings no frame still reads once, without a minimum, about three seconds after it starts, and the frame that comes later makes exactly one read after it; restores all three fixture accounts to `Immediately`; requires `IDEAPOT_QUESTION_LIMIT` ≥ 2),
`epic-facilitation-depth.spec.ts` (the epic's three-member integration: an explicit clarification question, an own re-ask and a shared answer offered to the related expert but not the bystander, a previewed expert request answered with attribution and answer reuse limited to the two parties, each member's own attention items with the unresolved dissent shown to all, a breadth and depth check whose adopted private questions hold only their owner's alignment until a marked disagreement aligns it, a cited-evidence revision and withdrawal making the answer, check and private questions stale and then revoked, an exhausted session that still adopts questions and receives an expert answer while a limit-blocked request stays unresolved until a limit raise, resume and explicit send debit the originating session, and the expert's removal hiding the request, answer and attention items live and in `Last-Event-ID` replay; nothing records anyone's understanding, stance or agreement; requires `IDEAPOT_QUESTION_LIMIT` ≥ 4),
`invariant-impact.spec.ts` (invariant change history, alignment and consensus re-review, AI staleness and regeneration, explicit CLI artifact links and impact facts, and unrelated-topic/artifact isolation),
`s07-reasons.spec.ts` (server-backed S-07 reason text after material revision, accepted public-evidence claim correction and invariant revision),
`officialization.spec.ts` (a related member who is not the topic owner officializing the agreed wording from the S-08 preview while an unrelated member can preview but not officialize, a content-free `agreement` notification and the same S-02 official content for every member with agreeing members, the not-verification line and links to unresolved objections, disputes and conditional claims, unchanged claim states, review history and objections; refusal on a hold, on a topic change after the preview, on statements from an earlier topic version and for an unrelated member, with no record or notification until both members align and agree again; idempotent retry; and a revised wording officialized as version 2 with version 1 kept as a past official version, a neutral wording-change line and a later recorded topic change opening reconsideration of official version 2 with both versions unchanged),
`premise-links.spec.ts` (a related member linking a conditional premise in S-08 shown alike to every member while an unrelated member gets no form, an unlinked claim's review leaving the topic, statements and consensus unchanged, a chain claim's review advancing the topic once with the premise status, chain line, **Not current** reason, attention item and a content-free `topic` notification and only topic and claim identifiers in the agreement read, cleared by both related members stating again; a cited **Topic members** material revision after officialization advancing the topic twice with both reasons, which open reconsideration of the official version as its two causes, while an unrelated material joins that reconsideration as a cause and adds no premise change; a revision replacing the premise set whose lost response keeps its checked premises across the live update and a reload and is confirmed by resubmitting the identical request without a second version, with the earlier version's premises kept, no advance from a former premise, a citation-only review or an **Only me** material revision, and a replayed revision with a foreign premise refused without a write),
`execution-records.spec.ts` (related members registering reversible, irreversible and unclassified executions linked to official version 1, read live by every member with content-free `execution` notifications while an unrelated member is offered no registration, assignee progress and completion, refusal of progress by a member who is neither related nor the assignee, handle-only reads that differ between members only in their own permissions, and no execution wording in S-08 or the official view, the executions shown on the impact area and on the overview in neither view; a judgment pending on one or different statements and holding only when both required judges state Stop, progress refused while stopped and after a single Resume, a joint Resume that allows progress again, and retries refused for an unrelated member, conflicting with a new command on an outdated execution and replaying only the same command; and required judges recomputed when a member is related or removed while recorded judgments stay, with a removed judge shown as a former member),
`wording-refinement.spec.ts` (a one-letter refinement from the S-08 preview blocking officialization of that preview and refused in the browser without a reason, submitted as decision wording v2 with the unchanged conditions and uncertainty, shown live to every member with the v1/v2 change, **Review needed** and the related members who have not stated, v1 and its statements kept as history, nothing official until both related members state on v2 and it is officialized as stored; official version 1 kept current with a neutral wording line while a conditions-only refinement is discussed, an officialize request carrying wording refused without a record, and v2 becoming official version 2 with version 1 as a past version; and a trailing space counted as a change, discard restoring officialization, an unchanged refinement never sent, an unrelated member offered no refinement, a draft kept through a topic change, a conflict and a rebasing header **Read again**, and a lost response whose retained request survives a reload and is confirmed once by **Recover wording refinement**), and
`wording-clarification.spec.ts` (requester-only S-08 AI wording suggestions, visible perspective omissions, a lost-response retry retaining the exact command through live updates and Reload with one debit, unchanged Q&A and consensus, nonowner/SSE isolation behind a public-material fence, filling and protecting the human refinement editor before a human-authored revision with retained premises and required restatement; cited evidence staleness, withdrawal redaction in an open editor, free conflict rejection, last-question exhaustion, processing approval and existence-hiding session ownership),
`claim-drafts.spec.ts` (requester-only private AI claim drafts from an explicitly chosen exact material version: the stored draft citing that material version and the exact UTF-8 byte range of one excerpt, visible provenance and perspective omissions, one session question debited, no claim for the owner or another member before the owner reviews the draft into the existing claim form with its contribution form and verification state left blank and submits their own choices, a single human claim with the owner as contributor and only the AI-proposed marker, an exact retry writing no second claim and using no more budget, no session, proposal or unadopted draft text for another member; a draft whose model input includes an owner-only material staying private and not adoptable, even by a forged adoption; and an unreadable, missing, unknown-version or empty selection refused before the model with one indistinguishable answer and no change to the session budget; and withdrawing the source of a draft loaded and edited in the claim editor leaving no draft text, edit, excerpt or proposal id in the page, until an explicit confirmed discard gives a blank editor that records only a human claim),
`automatic-questions.spec.ts` (the owner's explicit start of private automatic questions with no model call, run or spent unit before it; one private question with its reason, the recipient `You` and the scope `Only me`, drawing exactly one unit from the same balance manual questions use; an exact retry of the start or the answer recorded again with no second run, question or unit; a manual question beside an open run; an answered and an unanswered question shown apart; an answer carrying the fake model's open-scope marker running all three steps (answer review, context check, next question) for three units, with the answered question listing the steps it ran and no step output shown; an answer that runs out between its review and the next question leaving the run exhausted with its next check named, the recorded answer kept and no new question, a limit raise with a session resume alone running nothing, and a new explicit start continuing from that step with the continued line, for exactly one unit, and the stopped run unchanged; the last unit leaving the final question unresolved and answerable, an exhausted run that neither runs another call, nor restarts after a reload, nor accepts a new start; another member seeing no run, text, step line, balance or notification, with progress frames naming only a stage and the seconds, and no claim, understanding check, stance or decision written; a proposed question the fake model judges already answered by a readable material it names (a topic title with `[ip-test:covered-by-evidence]`) being recorded but not asked, the run completed, the material shown as the evidence, the answer form opening only on "Ask me this question anyway" and the answer then recorded with no further unit spent; requires `IDEAPOT_QUESTION_LIMIT` ≥ 4),
`automation-policy.spec.ts` (one test with `tracer_owner`, `tracer_observer` and `tracer_consultant` and the fake model: the deployment's question limit as the server applies it, read by one read-only policy and shown alike on S-12 (the `Automation limit` panel: what it applies to, the value, that an expert request is included, who resumes) and on S-03 (a limit line and the path to S-12's panel), for both members and for the value the session wire carries, never a literal; S-03's automatic progress told apart as before start, in progress (an open run) and exhausted (no question left); the path leading to the topic's S-12 panel; S-12 showing no one's balance, session or pause however the owner's stands; and the policy read refusing a person outside the topic and a missing topic alike; run once with the default deployment and once with `IDEAPOT_QUESTION_LIMIT=6`; requires `IDEAPOT_QUESTION_LIMIT` ≥ 3),
`epic-facilitation-initiative.spec.ts` (the epic's three-member integration with `tracer_owner`, `tracer_observer` and `tracer_consultant` and the fake model, three tests, no request leaving the app origin: the requester's private question and breadth and depth check showing their steps in order, a question sent directly carrying only codes and whole seconds in its progress frames, the proposed key questions recording nothing while reviewed and edited and exactly one private set once adopted; a claim draft from one chosen material version recording no claim until the owner chooses its form and state and submits it, and then one human claim marked as started from an AI draft; an explicit automatic start spending one unit for one private question that stays unresolved, the question limit shown alike on S-12 and S-03 without anyone's balance, manual questions stopping at the limit and a start refused beyond it, a limit raise and `Resume session` continuing nothing, and only the owner's own stop and explicit new start spending one more unit while the earlier question stays unanswered; the two other members seeing none of the steps, drafts, questions or identifiers behind a public-material fence; nothing records anyone's understanding, stance or agreement; requires `IDEAPOT_QUESTION_LIMIT` ≥ 4),
`impact-review.spec.ts` (S-09, the topic frame's impact area at `/topics/{topic}/impact`: a **Topic members** material revision after officialization arriving on an open S-09 as one row with its cause, reason and changer, the citing claim and its objection, the **Undetermined** decision with the past agreement, the official version current then, the linked irreversible execution halted pending judgment with its request line and the affected people, the same for every member except their own understanding-check line, a fixed key set with only claim and material identifiers, an attention item's appended **Review the impact** link scrolling to the row, the new agreement after both related members agree again while the row's past agreement stays, an Only-me revision making no row and an unchanged empty S-09 of another topic; an accepted objection's correction listing the corrected and dependent claims with the accepted and an Unresolved ruling, official version 1 becoming past after official version 2, and an invariant revision row with the linked artifact's impact fact and no artifact identifier or content; a premise chain review and an overlapping material revision as one **Determined** row spanning two topic versions with its premise sentences and chain, the reversible execution's judgment-needed line that the joining revision does not renew, the decision-premise attention link to the row, and the frame's one refusal screen with the same topic-read answer for a topic the member is not in and a random topic),
`reconsideration.spec.ts` (a **Topic members** material revision after officialization opening reconsideration 1 in the same commit, shown live in S-08 and the official view of every member with its cause, **(under reconsideration)**, the unchanged official content, content-free `topic` and `agreement` notifications and an attention item for the two related members only, a second revision joining it as **Added while open**, and both related members agreeing again and officializing version 2 as the new agreement with version 1 as the reconsidered past agreement and only topic and material identifiers in the reads; a key question without a recorded cause showing only the not-current line without reconsideration or attention item, then an access-loss report opening reconsideration, the owner's no-change confirmation with its exact request, refusal for the unrelated member in the browser and on the server, the observer's closing confirmation whose lost response keeps its open form, inputs and unknown line after the section closes, through live updates and **Read again**, and is confirmed by the same submission with the exact request, both confirmations and reasons shown alike, and a later confirmation refused with nothing open; and a second topic's official content, S-08 and S-09 unchanged by the first topic's revisions while a later revision makes the owner's confirmation not count and S-09 marks which change opened the reconsideration),
`execution-freeze.spec.ts` (a **Topic members** material revision opening reconsideration 1 and, in the same commit, halting the linked irreversible and unclassified executions with their request lines, **Stop** and **Resume** as the only judgments and no progress forms, while the reversible execution keeps its state and progress with a judgment-needed line, the completed execution, the read's key set and another topic's execution stay as they were; a retained progress request refused with the halted reason, request items for the two required judges only, content-free `execution`, `agreement` and `topic` notifications, the S-09 request lines and no execution wording in S-08 or the official view; an earlier **Maintain** that no longer counts and conflicts when retried, one **Resume** and different judgments leaving it halted, every related member's no-change confirmation closing the reconsideration while the execution stays halted with the closed request line, and a joint **Resume** whose lost response keeps its open form through **Read again** and is confirmed by the same submission with the exact request, allowing progress again and ending both items; an irreversible execution registered while reconsideration 1 is open starting halted, its exact replay returning the first receipt without a second execution or request, reofficialization keeping it halted, a new reconsideration of official version 2 requesting only the execution linked to it, and a joint **Stop** keeping the 5.3 stopped refusal),
`scope-objection.spec.ts` (S-09's participation scope section: the related members with their reasons, no objections and the objection form only for the member who is not related; that member's objection counting as their own Accept with the exact request and result keys, shown live to every member with its required parties and no topic-version change, a content-free `participation_scope` notification and judgment items for the owner and the observer that open the objection; one Accept leaving it unresolved with **2 of 3** stated, a Reject making the judgments differ with unresolved items for all three and S-02, the official view and the execution unchanged, and the last Accept accepting it in one commit that relates the objector with their participation reason, adds the caused S-09 row without a changer, opens reconsideration 1 of official version 1 with the participation-scope cause and halts the irreversible execution, tells the objector, and lets all three related members agree and officialize version 2 while the execution stays halted; a raise whose lost response keeps its open form through a live refresh and **Read again** and is confirmed by the same submission with the exact request, the objector's own Reject rejecting it with the topic and scope unchanged, the original request returning its first receipt, a new objection 2 listed first, and retries refused as already open, already related, already decided and stale, with the nonmember answer equal to an unknown topic's; a removed party's Reject no longer counting so the objection is unresolved because the parties changed, the S-02 link to the section, the owner's repeated Accept whose lost response is confirmed with the same request accepting it without official content, reconsideration or execution lines, and readmitting the observer leaving the decided record as it was),
`epic-officialization.spec.ts` (the epic's KF-3 integration across five accounts: officialization after explicit consensus on a wording with a linked premise, a related expert's new Topic members evidence and S-02 claim review reopening official version 1 and halting the irreversible execution in the same commit, the S-09 row with its cause, premise chain, past agreement, official version, execution requests and affected people, a linked artifact's impact fact from an invariant revision that joins the open reconsideration, a participation objection from S-09 accepted by every required party that also joins it and adds a third required judge, joint Stop, Maintain and Resume judgments that leave consensus untouched, a private AI wording suggestion and a preview refinement submitted as wording v2 that all three related members agree to and that is officialized as official version 2 with the past version kept, statement reasons and private content visible only to the right members, an unrelated member without action items, an outsider who cannot tell the topic from a random one and another topic left unchanged; and an unresolved objection, a hold and silent judges that settle nothing while officializing again leaves an unclassified execution halted; requires `DEMO_MINSEO_PASSWORD` and `DEMO_JIMIN_PASSWORD`),
`client-relay.spec.ts` (S-11 reached from the topic's navigation: a member who is not related keeping two client questions with the exact request and result keys, shown live to the owner newest first as **Team question (written by the team)** with **No client answer recorded** and the writer's handle; the owner recording the client's verbatim answer to question 1 with the exact request, shown live to both as **Client answer (client statement, verbatim)** with who said it, the channel, the date and the recorder while question 2 stays unanswered, the same handle-only read with a fixed key set and no identifiers for both members, content-free `client_relay` notifications only, and the S-02 topic version and S-08 panel unchanged; a blank question refused in the browser without a request, a control character, blank client's words, a line break in who said it, an unknown question and a date after today refused by the server with nothing recorded, an answer whose lost response keeps its form open and is confirmed by resending the exact request through a live refresh and **Read again**, the original request returning its first receipt, the nonmember answer equal to an unknown topic's for both commands and the screen, and a removed member's original question request answered `not found` while the record stays, written by **a former member**),
`client-relay-context.spec.ts` (a member who is not related recording a client answer on S-11 that marks one claim and the decision wording out of the exact candidates every member reads alike — the topic's claims in record order, its invariant and the current wording, with an Only-me material neither a candidate nor shown — with the exact request and result keys, the same commit advancing the topic once, opening reconsideration 1 of official version 1 and halting the irreversible execution, the statement's marked records and its S-09 link shown live on all three S-11, the S-09 row with the verbatim answer, who said it, the channel, the date, the recorder and the marked records linking back to S-11 and listing only the marked claim, the S-07 and S-08 reasons, the official view's opened reconsideration and the owner's understanding item naming the statement, content-free `client_relay`, `topic`, `agreement` and `execution` notifications, and the claim's own state unchanged; an unmarked answer leaving the topic version, S-09, official content and notifications (`client_relay` only) as they were, nine marks, a repeated mark, an unknown id, another topic's claim, an Only-me material, an invariant marked as a claim and version 0 refused with nothing written and the last four answered exactly like the unknown id, a mark of a reviewed claim's earlier version and a different mark under the same command conflicting, and a removed recorder's original marked request answered `not found`; and a marked answer without official content whose lost response is confirmed by resending the exact request after a live update and **Read again**, advancing the topic once with one S-09 row and no reconsideration),
`client-relay-interpretation.spec.ts` (a member who is not related recording a client answer and, without a question, a client opinion with the exact request and result keys, shown live on two S-11 apart from the answer as **Client opinion (client statement, verbatim)** with who said it, the channel, the date and the recorder and **No team interpretation recorded** under both statements; the owner's open S-02 offering both statements to cite by number, kind, date and recorder handle only, without reloading, with the exact candidate keys and no client words; two related members each recording a claim that interprets them, sent as ascending `{statement, version}` citations, shown live under each cited statement as **Team interpretation (written by the team, not a client statement)** with the claim text, its state, author and version and an **Open claim** link, the same for every member with only the two claim ids, and S-02 marking each claim as the team's interpretation with links to the cited statements; a review that keeps the citation (no `interprets` key) and one that removes a citation changing only the interpretation lines while every statement stays as recorded; a verified fact citing only a client statement refused with the existing evidence wording; content-free `claim` and `client_relay` notifications only and the topic version unchanged; another topic's statement number, an unknown number and version 0 refused with one identical answer, a later version and the same command with another citation conflicting, nine and repeated citations refused, all with nothing written; a nonmember's claim answered like an unknown topic and a removed member's original claim request answered `not found` while the interpretation stays, written by **a former member**; and a client opinion and a citing claim whose lost responses are confirmed by resending their exact requests after **Read again**, recording each once, then a marked client opinion advancing the topic once with the S-09 cause **Client statement 2 (a client opinion) changes the existing context.**),
`client-relay-correction.spec.ts` (the recorder correcting, with a reason, a client answer that two related members' claims interpret on a topic with official version 1 and an irreversible execution, with the exact request and result keys, after the owner was refused with **Only the member who recorded this client statement can correct it.** and nothing written; the same commit advancing the topic once, opening reconsideration 1 and halting the execution, every S-11 showing live wording v2 as current with **Corrected record**, the correction (earlier wording, reason, corrector, its topic version and S-09 link, under **Earlier wordings**) and each interpretation's cited wording, the same handle-only read for all three with only the two claim ids, content-free notifications without any wording or reason, the S-09 row with the current and earlier wording, the reason and both claims **Interprets the changed client statement. Review needed.**, the S-07 and S-08 cause **Client statement 1 corrected by … to wording v2 changed the existing context at Topic v…**, the S-02 **Not current** line with its S-11 link and an attention item for each claim's author only; the owner's claim review citing the current wording whose lost response is confirmed after a live update and **Read again** with the identical request, clearing only that claim's line, item and stale note; an unrelated correction with the receipt keys `cursor, statement, version`, no topic change, no new S-09 row and `client_relay` notifications only; a member who did not record it recording what the client said later than a marked answer, shown on every S-11 under the same question with **Superseded** and **Supersedes** markers linking both ways, the later-statement opener gone from the superseded statement, the topic advanced once with the S-09 row **Client statement 3 (an answer to question 1) supersedes client statement 1.** and the S-07 cause naming the later statement, and S-02 offering the superseded statement with `superseded_by`; a second later statement refused as already superseded, an earlier wording version conflicting, an unknown number, 0 and another topic's number refused with one identical answer, control characters refused, a nonmember answered like an unknown topic and a removed recorder's original correction answered `not found` while the correction stays; and a correction refused in the browser when nothing changed, then a correction and a later statement whose lost responses keep their forms open and are confirmed by the same **Correct record** and **Record later statement** after **Read again**, resending their exact requests — the unconfirmed later statement's form staying after its statement reads superseded, and the statement's other form held with **Confirm the earlier request on this record first.** meanwhile — recording each once with the topic unchanged),
`client-relay-record.spec.ts` (three S-11 scenarios: kept, relayed and explicitly recorded no-response questions remain **Unconfirmed by client**, including a relay dated 400 days ago with no time-driven notification, with the relay records under **Relay records**; team agreement and officialization leave their histories unchanged, while a later client answer changes only the question's answer status; invalid dates, raw control characters, duplicate or stale relay numbers, nonmembers and removed-member replays write nothing; lost relay and no-response responses keep their forms open, hold the question's other forms with **Confirm the earlier request on this record first.** and confirm byte-identical requests through live updates and **Read again**, even after the stage moved on),
`client-relay-result-review.spec.ts` (three S-11 scenarios: a member who is not related previewing only official version 1's wording, conditions, uncertainty, versions and standing with **Internal agreement and client acceptance are separate.** and recording its relay with the exact request and result keys, shown live on S-11 and the S-02 official view as relayed with **No client response recorded** while the topic version and the team agreement lines stay; a client answer marking the decision invalidating the open preview, marking the relay as recorded before reconsideration 1 and conflicting its stale request, a second relay recorded as under reconsideration, and after official version 2 both relays reading **Relayed official version v1; current is v2.**; a topic without official content offering no preview, browser and server refusals of channel, dates, stale or forged previews and changed retries writing nothing, the response's conditions and marks drawn only when they apply, nonmembers answered like an unknown topic and a removed member's replay `not found`; a lost relay response kept with its form and confirmed with its byte-identical request after a live update and **Read again**, also once the preview is no longer valid),
`client-relay-acceptance.spec.ts` (three S-11 scenarios: every related member agreeing, officialization and a relay of official version 1 leaving **No client response recorded** with no `latest_client_review` and no acceptance anywhere; a member who is not related recording the client's explicit acceptance with topic-members evidence and the exact request, read and result keys, shown live in `li#client-review-1` and as **Client review: the client accepted official version 1 …** on S-11 and the S-02 official view, a line apart from the official heading, the S-08 status line and the topic version, which stay, with the same read for every member, content-free `client_relay` notifications and no identifier but the evidence candidate's; a marked client answer's reconsideration that the acceptance does not close, official version 2 turning it into **Client accepted past official version 1 … — the current official version 2 has not been reviewed by the client.**, the client's later conditional response to the past relay replacing it and a relay of version 2 keeping that past sentence; an unmarked non-acceptance changing nothing, a change request marking the decision opening reconsideration in the same commit and linking its S-09 row both ways, someone else's correction refused and the recorder's correction keeping the earlier response as replaced; replacement, relay, mark, condition, date and control-character refusals (conditions and marks are drawn and sent only when they apply), an Only-me, another topic's and an unknown evidence material refused alike, a nonmember answered like an unknown topic and a removed member's original request answered `not found`, all writing nothing; and a lost response confirmed after **Read again** by sending the exact retained request again),
`client-relay-attention.spec.ts` (three scenarios: live related-member context-change items and the question author's answer item with read marks and recheck clearing; the current official version's client-review response and reofficialization clearing; silence without reminders, identical private-safe summary counts for all members, nonmember and removed-member access denial, and the client relay line in the overview's area status),
`epic-client-relay.spec.ts` (the KF-1 relay-stage integration across five accounts in two scenarios: a kept, relayed, answered, corrected and later replaced client question with its viewer-scoped attention, team interpretation, reopened decision, halted execution and an acceptance bound to official version 2 while version 3 stays unreviewed; and silence, a stale relay, a recorded no response, agreement, officialization and a result relay that never become an answer, acceptance or reminder),
`client-relay-settings.spec.ts` (the client relay and Settings as screens of the topic frame, five tests: the client relay reached from the navigation with its place marked, the summary first, relay records and earlier wordings on demand and the client's words apart from team interpretations under the Official view; the forms' problems at once, conditional fields, landings, a correction blocked for a member who did not record it and one request per record; lost answers kept through an area move and **Read again** and confirmed once, a superseded statement's unconfirmed later statement kept, a conflicted correction discarded by **Read again** and a refusal clearing every draft; Settings reached from the workspace navigation with the sharing and notification panels, no change control for a member who cannot change defaults and a notification save with its landing; and every named component of the experience contract visible on its screen),
`artifact-prd.spec.ts` (S-10 at `/topics/{topic}/artifacts`, the topic frame's artifacts area, three tests: two current members, one not related, reading the same **PRD draft** of an officialized topic's conditional premise chain, **If premise** claim, public versioned evidence and unresolved objection as **Draft — not official content** with identical lineage (opened on demand) live, PRD chosen explicitly, and the S-08 panel, official content and topic version unchanged; refusals without official content (the opener blocked with its reason and nothing sent), for unsupported and control-character kinds and for non-members, no Only-me or private-session input behind a public fence, and a withdrawn input leaving **Source unavailable; draft cannot be displayed.**; and a lost response keeping the **Generate an artifact draft** form open with **Outcome unknown** through live updates and the header's **Read again**, confirmed by submitting the byte-identical request again with one draft and the same receipt),
`artifact-impact.spec.ts` (artifact impact review on S-10 and S-09, three tests: a revised invariant a draft listed reaching only its **Premises and evidence** part live on both screens with the exact versions, apart from an imported artifact's recorded impact (**Recorded artifact impact**, **Affected part: undetermined**) and a later unrelated invariant that names no part; a corrected and twice superseded client statement a claim cited reaching only the part that cited it, each with its S-09 row, the follow-up causes of an already open reconsideration, and the halted irreversible and the reversible execution unchanged; and a draft from before any invariant showing **Affected part: undetermined** only, with private input, another topic, a withdrawn input, a removed member and a non-member never shown any impact),
`artifact-update.spec.ts` (updating and officially marking S-10 PRD drafts, four tests: a re-officialization, a new public objection and new evidence on the conditional premise each rendering again only the parts they reach as a new draft with **Based on draft …**, **Changed**/**Unchanged**, the exact **Before**/**After** text and causes while every other part keeps its bytes, lineage and basis, and a related member's **Mark as official artifact** of the newest version leaving S-08, the official content and the topic version unchanged; **Affected part: undetermined**, a withdrawn input, a member who is not related (the mark's opener blocked with its reason and a replayed request refused), an older version, a second mark, a later change keeping **Artifact status: Official-marked artifact** beside **Review needed** and **Artifact status: Superseded**, and another topic refused or protected; and a lost update response kept in its open form and confirmed by submitting the byte-identical request again after live updates replaced, or the reflected read cleared, the parts it reviewed, a lost mark response kept in its form even after the read shows the version marked and confirmed once, and a removed member's replay refused),
`artifact-templates.spec.ts` (the four new draft kinds on S-10, four tests, one kind each: **UX**, **Architecture**, **Epic** or **Story** generated only when explicitly selected beside the **PRD draft v1** of the same number (never another kind), read by two members with the official conditions and uncertainty, the public sources, the premise chain, the open points and the kind's own **Unconfirmed** purpose items, then **Update** of only that kind's part a new public objection reaches, every other byte, lineage and basis kept and the PRD of the same number still asking for review, and a related member's **Mark** of that kind alone leaving S-08, the official content and the topic version unchanged; a topic without official content, the Only-me input and a non-member's identical **not found**, a withdrawn source hiding every kind with no text, and a lost generation response kept in its open form and confirmed with the byte-identical request, each in one of the tests),
`concept-meanings.spec.ts` (S-06 at `/topics/{topic}/concepts`, reached from the navigation's **Concepts** marked as the current location, three tests: two members recording independent **Concept** and **Meaning** records of the same spelling with their sources, authors and versions, one correcting the other's meaning with a **Correction reason** and a new source while **Previous versions** (opened on demand) and the unrelated meaning stay; an Only-me material chosen as an explicit source shown only to its owner while current, no placeholder, count, title or version in any other member's or a non-member's response or DOM, nothing after withdrawal, and the shared meaning apart from the private original; lost creation, add-meaning and correction responses keeping their forms open with the inputs and confirmed by submitting the byte-identical request again through live updates, the header's **Read again**, a move to another area and back and a changed candidate set, and a removed member's replay refused), `concept-relations.spec.ts` (S-06 relations and links, three tests: a conditional directed **Depends on** relation between two independent meanings, its reverse as a separate relation, a correction and a retraction with their reasons, and links to a claim, the decision wording, the official record and a client statement whose target moves on while the recorded version, state and text stay; an Only-me source seen only by its owner, hidden activity that moves nobody else's numbers, a non-member's and a removed member's `not found`; and a lost response to each of the six commands keeping its form open with the inputs and confirmed by submitting the byte-identical request again),
`concept-correction.spec.ts` (S-06 correction impact, three tests: a meaning linked to the official premise, its premise-chain dependency and the official record corrected in one commit that advances the topic once, opens reconsideration 1 and halts the irreversible execution while the completed execution and another topic stay, shown as **Correction impact** on S-06 with each linked claim's **Claim state** and **Condition** at the linked version, the `concept_corrected` row with its **Concept correction** block on S-09, the S-08 cause, the S-02 claim lines and the contributor's attention items, both S-09 and S-02 opening the corrected meaning's `#meaning-{m}` on S-06, cleared by relinking and retracting (S-06 then drops **Review needed**) while the recorded change stays; links to a claim outside the premise chain and a client statement recording nothing beyond the concept stream (no topic advance, no S-09 row), with the claim's S-02 line and attention item, **Review needed** only on the S-10 part that names the claim, appearing live on an S-10 tab opened before the correction, a meaning without links reading **No recorded links reach claims or decisions; other dependence is not known.**, and a claim review clearing the need; and an Only-me link source seen only by its owner while every member reads the same identifier-free impact, a non-member's and a removed member's `not found`, and a lost reacting correction kept open in its form and confirmed by submitting the byte-identical request again with exactly one reaction),
`relation-list.spec.ts` (the S-06 concepts screen as the topic frame's fifth screen with `tracer_owner` and `tracer_observer`, four tests: **Concepts** in the navigation reached by a move inside the frame with its place marked, the page title, the header's **Read again**, the summary first with its exact lines, a relation's ends leading to their meanings on the same screen, a linked claim drawn as a claim-record without an identifier, **Open claims in the topic** leading to the evidence and claims screen and the summary's **Review the impact** to the recorded change on S-09; **Create a concept**, **Record a relation**, **Link a meaning**, **Correct this meaning** and **Retract this relation** reporting every problem at once with the focus on the first and nothing sent (a meaning related to itself refused on **To meaning**), then landing on the new or changed record; a lost creation, relation and link retraction keeping the form open with its inputs through a move to another area and **Read again**, a changed input not sent, the same request confirmed once (the open link retraction staying until confirmed even after the read shows it retracted) and a correction confirmed after leaving the screen landing nowhere; and a conflicted correction kept until **Read again**, another member reading the same summary and records, and a removed member's frame refusal clearing every draft with the same screen on all five addresses),
`impact-area.spec.ts` (the S-09 impact area as the topic frame's sixth screen with `tracer_owner`, `tracer_observer` and `tracer_consultant` after official version 1, a material revision and an execution, four tests: **Impact** in the navigation reached by a move inside the frame with its place marked, the page title, the header's **Read again** and no content view to choose, the summary first with **Needs your attention** (the consultant: **Nothing here needs your action.**) and the exact lines of what changed, the source an affected claim cites that the consultant cannot open counted in the summary and under the claim without its title and with no identifier but the topic's on the page (the claim and the public material are named by their pseudonyms), while the observer who can open it sees neither count beside the same row, the owner's server attention items that reach the area (the understanding check, the open reconsideration, the execution judgment) in the server's order with their exact needed-action lines, the execution on the same screen and the open reconsideration's link leading to the decision area itself (its entry point focused, no fragment), the floor and the `topic-impact` budget, and a claim's link under the Official view turning the exploration view on while a move through the impact area alone keeps the Official view; **Raise a participation objection**, **Judge this objection**, **Register an execution**, **State your judgment** and **Confirm that no change is needed** each reporting every problem at once with the focus on the first and nothing sent, the risk and conditions required for **Maintain** after their hint, every open form meeting the floor, and each confirmed form landing on its new or changed record, the registration under the Official view at once; a lost raise, execution judgment and closing no-change confirmation keeping their open forms, inputs and unknown lines through **Read again** and an area move even when the read already shows the objection open or the reconsideration closed, an edited input sending nothing and the same submission confirming the exact request once, and a progress note confirmed after leaving the area closing its form without pulling the focus; and a conflicted judgment draft kept until **Read again** on another area discards it, the same impact read and lines of what changed for all three members, and a removed member's open objection draft cleared behind the frame's one refusal screen on all six addresses, the topic read answering as for an unknown topic, and no draft left after admission),
`attention-surfaces.spec.ts` (the one attention-list on the home, the overview and the impact area, three tests with `tracer_owner`, `tracer_observer` and `tracer_consultant` on a topic with official version 1: the same change reading alike on all three surfaces with the same item keys, the same lines and the same absolute destinations while the impact area gets the new items live with their announcement, a dispute listed on Home and the overview but not the impact area, and no item for a member who cannot see the topic; read marks and importance reading as text only, a mark made on the impact area showing as `Read` everywhere with the S-07 and S-08 texts unchanged, a failed request resent with the same command and a lost answer cleared by the next read; and the frame keeping the read and a mark answered after the overview was left, with no announcement again between areas and the attention floor on all three surfaces at 1440 and 390 wide without an exception),
`handoff-preview.spec.ts` (S-10 external handoff at `/topics/{topic}/handoff`, the artifacts area's second address, three tests: **Choose the handoff** reporting the target, the purpose and the items at once without a request, choosing and confirming an official record, a PRD draft, two concepts and a relation with one item left unconfirmed, the included and excluded wording, the JSON states, the SHA-256 recomputed from the shown bytes, no UUID and no recorded change from previewing and a lost response recovered by previewing again; an Only-me meaning source kept out of every bundle while only its owner reads the reason, identical bytes for every other member, `not found` for a non-member, and a draft without its official record or with a withdrawn source left out; and only a stale banner after another member's meaning correction reopens the official record, the changed concept left out as stale with the reconsideration state kept, and a removed member's retained result dropped behind the frame's refusal screen),
`handoff-delivery.spec.ts` (S-10 handoff export and delivery, four tests: an exported official record, PRD draft, two concepts and relation whose downloaded file `ideapot-handoff-export-1.json`, copied text, shown bytes and SHA-256 are exactly the preview's, one export recorded without moving the topic and shown live to the other member as **Not recorded as delivered.**, and a lost export (the export area's **Outcome unknown** with **Export bundle**) and a lost delivery statement (its row's form reopened with the date and confirmation) each surviving an event-stream reconnect's access recheck and confirmed by the same action with the byte-identical request, one record and identical rows for both members; refusals without a record for an unconfirmed item, a meaning correction that changed the bundle after the preview and a withdrawn source, impossible delivery dates refused in the browser on the delivery form with every problem at once and without a request, and a source withdrawn after an export replacing the shown bytes with the record's number; a member removed while their export's outcome is unknown getting the frame's refusal screen from **Export bundle** with no second record, while a removed member and a never-member see no record, target or purpose and the remaining member still does; and a successful copy, no stale banner from the member's own `delivery` notification, a racing delivery statement refused on its row, both unknown requests kept through failed reads that drop the exported bytes, and a lost export the topic no longer builds confirmed by its number alone),
`handoff-redelivery.spec.ts` (S-10 changes since delivery and re-delivery, three tests: a delivered export showing a corrected meaning, a retracted relation, a newer PRD draft with its recorded cause and part and a reopened official record in the exact fixed rows for both members, with the copies notice and no new `delivery` notification, export, delivery or link; a re-delivery opened from the delivered head with its target locked and every confirmation cleared, previewed with **Compared with Export 1**, whose lost export response is confirmed by the export area's **Export bundle** with the byte-identical request carrying the earlier export number, then linked both ways (**Re-delivers Export 1.** / **Re-delivered as Export 2.**) while Export 1's own lines stay unchanged and only the latest delivered export offers **Prepare a re-delivery**; and a source withdrawn after delivery showing the withdrawn-sources count and the retention notice with no title, a re-delivery preview leaving the unavailable PRD draft out, and a removed member getting the frame's refusal screen),
`artifact-attention.spec.ts` (artifact and handoff attention, three tests: a revised invariant a draft listed making the PRD draft an item for the two related members live with the exact sentence, **Open the draft** and **Review the impact** links and no item for the member the topic does not relate, the batched setting leaving the item unannounced and a newer draft ending it live; an export pending for its exporter alone until a member who is not related records the delivery, a corrected meaning after delivery making one identical changed-delivery item for the related members, the exporter and the confirmer with its handoff-record link moving inside the topic frame and scrolled into view and no new notification kind, and a re-delivery pending with its own sentence until its confirmation ends both items; a withdrawn source leaving the draft without an item, the changed-delivery item naming only S-10's own item labels and no title, the S-01 link, and a removed member reading the same `not found` with no item),
`epic-artifacts-handoff.spec.ts` (the epic 7 integration across the three tracer accounts in three tests: the KF-1 8–10 and KF-3 journey from an officialized topic's selected PRD and UX drafts and a client's separate acceptance through an invariant revision, a re-agreement, a part-only update and an official mark, two authors' meanings of one term with a relation and links, a previewed, exported and delivered bundle, a later meaning correction shown as a change to the delivered version and a separate linked re-delivery; the KF-2 three meanings, conditional dispute, if premise and open objection kept apart in the Architecture draft and the bundle; and an Only-me material and private AI session absent for every other member, a withdrawn source stopping an export and a removed member's `not found`),
`artifact-area.spec.ts` (the S-10 artifacts area and its external handoff as the topic frame's two artifacts addresses with `tracer_owner`, `tracer_observer` and `tracer_consultant` on an officialized topic whose PRD draft v1 a later invariant revision asks to review, four tests: **Artifacts** in the navigation reached by a move inside the frame with its place marked, the page title, the header's **Read again** and no content view to choose, the summary first with the exact **What needs your review** line (**PRD draft v1 needs review: 1 affected part — Premises and evidence.**), status lines and handoff line, a review line opening its draft in view, the draft text and lineage shown on demand, no identifier but the topic's on the page, the Official view kept through the area, the floor and the `topic-artifacts` budget; **Generate a draft**, **Update the affected parts** and **Mark this version as an official artifact** reporting every problem at once with the focus on the first and nothing sent, then landing on the new or marked draft under the Official view without deferring the focus, and the mark's opener blocked for the member who is not related with **Only related members can mark an artifact version as official.** and nothing sent; **Prepare an external handoff** leading to the handoff with **Artifacts** still the current location, **Choose what to hand off** reporting the target, the purpose and the items at once, no **Export bundle** before a preview, a preview with an unconfirmed item blocking the export, the preview focused with its permission-panel naming the entered recipient and purpose and what the bundle allows, an edit removing the result and the export area, an export by **Export bundle** alone with its result focused, the delivery recorded in its row's form after every problem at once and counted by the summary's handoff line, and the `topic-handoff` budget; and lost generation, mark, export and delivery answers keeping their forms or the export area through an area move, **Read again** and a reconnect and confirmed once with the byte-identical request (an edited generation sending nothing, an unconfirmed mark kept after the read shows it marked), a conflicted generation draft kept until **Read again**, and a removed member's S-10 drafts and kept export cleared behind the frame's one refusal screen on all eight addresses, the topic read answering as for an unknown topic, and nothing left after admission),
`work-mode.spec.ts` (five tests: browser-cookie remembrance and SSR, device-independent explicit switching, read-only controls across S-01..S-12 with full-work positive controls, retained drafts and byte-identical unknown-request confirmation, unchanged place/content view and quiet mode placement after live revocation and recovery),
`correctness-fixes.spec.ts` (two tests with `tracer_owner` and `tracer_observer`: another member's overview and decision **Current context** listing the open objections under **Disagreements and limits** with their **View claim** links landing on the claim's record, an objection citing the owner's Only-me material only as **1 open objection(s) cite evidence you cannot access.** with no raiser, claim or claim anchor in that section and nothing of the material on the page, and the owner seeing it as an ordinary line; the home topic card naming the same **Topic v{n}** as the header after two purpose revisions),
`private-panel-usability.spec.ts` (five tests with the fake model and `tracer_owner`, `tracer_observer` and `tracer_consultant`, at 1280×900 unless said: a member without a session opening **Private questions** (the navigation folds behind its toggle and the panel stands beside the area inside the visible screen), typing a question described by the OpenAI provider sentence and asking it with one **Ask privately** that opens the session and sends the question, then sharing a saved insight with **Share insight 1**, one recipient and **Share** from the preview opened right there in the panel, with no selection boxes and no **Review sharing**, **Shared.** said in view right below that insight's share, the recipient receiving only that insight and the other member seeing none of the question, the answer, the unshared insight or the asker's Only-me material; another member's unrelated write keeping the open panel and the typed question, and an open preview reading again by itself, holding **Share** with **The topic changed; this preview is being updated before you can share.** while it does (a press meanwhile sends nothing), so that the first **Share** afterwards goes through with one request; at 1200×800 the navigation folded and the panel beside the area with **Ask privately** inside the panel's box and the window, at 1100×800 and 390×844 the panel stacked after the area with no scroll box of its own, and a share from it at 390×844 saying **Shared.** in view below its item; a share still on its way when the panel closes saying that it could not be confirmed at the head of the main column, then below its item once the panel opens again, and sharing again confirming it once; and, in Korean, **비공개로 질문하기** inside the opened panel and in view for a new member and after a question; it attaches `task-ask`, `task-share`, `task-controls-new` and `task-controls-returning` measurements that the experience report lists under **Task action counts (scripted minimum path, report only)** without changing the result),
`progress-tracer.spec.ts` (four tests with the fake model, `tracer_owner` and `tracer_observer`: a private question carrying the test-kit marker `[ip-test:slow-stages]` showing **Gathering the topic context**, **Waiting for the AI model** and **Checking and saving the answer** beside **Ask privately** at 1280×900 and again at 390×844, and the three Korean sentences at 1280×900, 390×844 and 320×568 after the navigation's `한국어로 보기`, with the button reading **Working…** (처리 중…) and keeping its top and bottom to 1px, the progress line beside it in the unwrapped row in at most two lines within the button's height, both inside the panel's box and the window, the seconds `N s` (`N초`) outside the status, the focus never in the line, and the line empty once the answer is shown, and at 320×568 in both languages a question carrying both markers whose model wait, with the page's clock (Playwright's, installed before the first load) run two minutes on, shows the seconds at three digits in that same row before the AI-unavailable alert, attaching the measured boxes; the requester's status saying the three stages once each in order and then nothing, while another member with the panel open sees none of the question, the stage sentences or the stage codes in the page source, the accessibility tree or the title, records no status change and sends no question, and a question sent directly with the requester's cookies reading back as exactly three `Progress` frames with only `schema_version`, `frame`, `job`, `stage` and `elapsed_s` (whole, non-decreasing seconds, no question or identifier) and one `Completed` last carrying the session; a question carrying `[ip-test:model-timeout]` showing **Waiting for the AI model**, then an empty line and the AI-unavailable alert in a 200 response, the question kept, **Ask privately** usable and no question used, the same question without the marker then answered from that form; and a reload while the model is awaited leaving the question to finish on the server, its one turn and one question used shown when the panel opens again, with no question sent again),
`overview-decision-usability.spec.ts` (seven tests with `tracer_owner`, `tracer_observer` and `tracer_consultant`, all three related to the decision, at 1280×900 unless said: the context header's controls in one tool bar, and after the owner's CLI revision of a cited material the decision area leading with **Changed at Topic v{n}: re-check before you state** and **Re-check now**, then the wording's heading and **Record your statement** above the unfolded current context, the header saying **Up to date** and the same **Topic v{n}** with no "Not current", the earlier **Statement recorded.** gone, **Every related member has stated on decision wording v2.** replaced by the review sentence while the tally counts **3 not stated**, and the summary's empty judgments, key evidence and next actions in their own sentences; the overview, the home and the impact area showing the same items in the same order for the same member, the member's own **Check your understanding again** and **State your position again** first (before an older Important dissent), the overview's first item marked **Next step** and in view with no action; **Agree** saying what it needs in the statement form before anything is sent, a press sending nothing, and **Check your understanding at Topic v{n}** opening the check form so that, once aligned, the same draft records **Agree** in ten actions; a typed reason kept through another member's live update, also while the statement's request is held, and recorded as typed; and at 390×844, 320×568 and in Korean the header bar and the decision area without sideways overflow and on the experience floor; keyboard focus-ring clipping across nested scrollports and compact work-mode status and document scroll behavior; it attaches `screen-measure-…` measurements (header height, at 390×844 and 320×568 as `header-height-narrow` against the same 200px target, wording and statement opener positions, banner offset, the next step's position) under **Layout measurements (report only)** and `task-find-next` (0 by construction: the next step being in view without an action is what the test asserts) and `task-agree` under **Task action counts** without changing the result),
`progress-all-jobs.spec.ts` (seven tests with the fake model, `tracer_owner` and `tracer_observer` (the decision-screen tests also with `tracer_consultant`); the first three with each job's probe carrying the test-kit marker `[ip-test:slow-stages]` — a check's area name, a summarized Q&A's question, the topic title for a wording suggestion: **Run check**, **Generate summary** and **Suggest clearer wording for decision wording v1** (and, after a request whose answer never arrived at 320×568, **Request again to confirm**) each show **Gathering the topic context**, **Waiting for the AI model** and the job's own **Checking and saving the check** / **the summary** / **the suggestion** in the line right below the control's row at 1280×900, 390×844 and 320×568 and again in Korean after the navigation's `한국어로 보기`, with the control (brought to the middle of the window) reading **Working…** (처리 중…) and keeping its top, bottom and width to 1px in a row no taller than it, the line starting at the row's bottom across the row's width in at most two lines without overflow, so the content below moves by at most two lines (37.7px, to 1px) and is back in place, the line again without height, once the job has landed, the control and line inside the window and, for the panel's check and summary forms, inside the panel's box, the status polite and holding only the stage sentence with the seconds outside it, no other id in the line and no focus moved; each job then lands as before with one question used and its line empty; the numbers are attached as `jobs-layout-{job}-{window}` and `jobs-layout-{job}-{window}-after`, which no report section reads; another related member with the same decision screen, private session and forms open seeing none of the requester's three jobs (no stage sentence, stage code, area name or question in the page source, the accessibility tree or the title, no status change, none of the three POSTs) while the requester's lines say each job's three stages once in order and then nothing, and each job's request sent directly as a new command reading back as exactly three `Progress` frames with only `schema_version`, `frame`, `job`, `stage` and `elapsed_s` (the job's kind, whole non-decreasing seconds, no text or identifier) and one `Completed` last carrying the session with one more question used, a summary with nothing chosen refused as `Denied` before any stage; a check whose area carries `[ip-test:model-timeout]` and a wording suggestion whose decision wording carries it showing **Waiting for the AI model**, then an empty line and the job's own alert (**The check could not be run. Your areas are kept; try again.**, **The suggestion could not be made. No question was used; try again.**) in a 200 response, the area kept and no question used, then the area without the marker checked and the wording revised to v2 suggested, each using one (a summary cannot carry the timeout marker: it is looked for in the chosen Q&A's question, and a question carrying it is never answered — the server tests cover it); a reload while a check's model is awaited leaving the check to finish on the server, its one check and one question used shown when the panel opens again with no check sent again; and a question about a selected objection showing the question's three stages beside **Ask privately** with **Selected objection: objection 1 on “…”** unchanged meanwhile and the objection in the answer),
`data-processing-approval.spec.ts` (two tests with `tracer_owner`, `tracer_observer` as the one designated shared administrator and `tracer_consultant`: S-12's `Model data processing` panel showing each approval key's state, model, response storage, hosted tools, approver, version, criteria (or **No criteria recorded** for a CLI or seed approval) and latest change; an administrator's replacement previewed with the approval in force and the one that would replace it and the key's version, an empty form telling every problem and sending nothing, a stale preview refused with nothing recorded and the panel reading again, a withdrawal and a re-approval raising the version each time, another topic's approval untouched and the owner's private question refused exactly while the key is withdrawn or was never approved; the topic owner (no administrator) shown the rows and no control, the owner's and a non-member's direct preview and write refused like an unknown topic, a request naming another approver recorded as the signed-in administrator, and a stale direct write refused; the first approval of an unapproved topic made from its panel. It runs in the `sharing-defaults` project because it designates administrators),
`sharing-defaults.spec.ts` (CLI designation/revocation, no-policy explicit choices, workspace/topic precedence, editable concrete submissions, member/admin/nonmember access to Settings with no change control for a nonadministrator, owner/nonadministrator denial and unchanged private material/stance/AI content, and an administrator changing a default from Settings with every problem at once, a landing on the sharing panel and a lost save confirmed with the same command). app-e2e, seed and
Playwright store originals in the RustFS `ideapot-e2e` bucket (`IDEAPOT_BLOB_BACKEND=s3`, see
[S3 blob backend](#s3-blob-backend-rustfs)), so CLI workbench commands and the
server read the same originals.
Set all three `TRACER_*_PASSWORD` and all three `DEMO_*_PASSWORD` values in `.env`;
both seed and Playwright need all three demo passwords. The e2e seed loads demo
before tracer; a processing approval covers only the topics its seed or command names.

`residual-cleanup.spec.ts` adds two tests: all topic areas, home, the private panel, sign-in and the missing route have no surface codes or foreign record identifiers; the served stylesheet has DESIGN tokens without legacy names, with DESIGN computed colors, font and a 3px focus ring. Its regex has positive and negative controls.
The strict home UUID scan provisions a fresh `residual_scan_<random>` owner through
`admin account create` for each run. It owns only the topic opened by that test;
the existing `onlyIds(..., "", [topic])` allowlist is unchanged. Its generated
password is passed as `IDEAPOT_RESIDUAL_SCAN_PASSWORD` only in that seed CLI
child's environment, so no new `.env`, Compose, CI or dummy-listing secret is
required. The stylesheet test still uses `tracer_owner`.

The `existing` Playwright project runs the 106 baseline specifications first (every spec of the global
`testMatch` except the three the project excludes);
the `sharing-defaults` project (`sharing-defaults.spec.ts` and
`data-processing-approval.spec.ts`) depends on it and changes deployment-global
policy and administrator designations only afterwards. Both projects are rerunnable against the same dedicated
test database, including with `--repeat-each`. Before asserting initial material
and stance selections, the suites read `admin sharing default get`: a genuinely
unset effective default must show **Choose explicitly**, while a persisted default
must match the exact CLI value and source. Required-field validation explicitly
returns the editable selection to **Choose explicitly**, rather than assuming
that no deployment policy exists.

The policy-writing specification reads the current workspace policy, temporarily
bootstrapping a trusted CLI designation if the admin-only read requires it.
It preserves and restores the three fixture accounts' original administrator
statuses, and each policy transition changes the current value rather than
passing through a no-op. Precedence, explicit concrete submissions and unchanged
private material/stance/AI content remain asserted. Defaults intentionally persist:
there is no policy-clear/reset API, and revoking an administrator does not erase
them. For a focused run, use `--project=sharing-defaults --no-deps`; full-suite
runs retain the project dependency and ordering.

Specs reach screen structure only through the helpers in `e2e/support.ts`:
moving between screens (`routes`, `openLogin`/`signIn`, `openHome`, `openTopic`),
opening and submitting forms (`form`, `commit`, `submitForm` with its named
presets), waiting for hydration and applied reads (`ready` and the other named
readiness combinations), disclosures and the screen locators. A spec never
writes a `data-component`/`data-hydrated` selector, a `<details>`/`<summary>`
locator, a literal `goto` path or its own copy of one of those helpers, so a
screen rework changes `e2e/support.ts` and nothing else. The static check
`npm --prefix e2e run check:helpers` fails on such a spec and runs before
Playwright in both Compose profiles; `npm --prefix e2e run check:helpers:self-test`
proves each rule fires, including multiline and concatenated spelling controls.
To check only some specs, pass them: `node e2e/check-helpers.mjs e2e/<name>.spec.ts ...`.

Rules for specs that wait for an app read (`e2e/support.ts` is the only place that
implements them):

- **Read a response body only inside the `waitForResponse` predicate.** Use
  `readyResponse` (a reflected read with `status: "ready"`) or `responseText`;
  both read the body once in the predicate and return that text for the response
  `waitForResponse` accepted. Playwright does not cache a body: every
  `response.text()`/`json()` asks the browser again, and a navigation (`goto`,
  `reload`, sign-in or sign-out, a language switch, a form POST) discards the
  bodies of the old document, so a late read fails with `No resource with given
  identifier found … navigated away from`. Register the wait before the action
  that causes the response, as before.
- **The home list's live read** (`use_home_attention`) puts at most one
  `read_attention_reflected` (scope `null`) request of a page on the wire. The
  first read of a visit waits for the live connection's first frame and uses its
  cursor as the minimum, or, if no frame comes within three seconds
  (`FIRST_FRAME_WAIT_MS`), reads once without a minimum; changes, mark
  confirmations, `Read again` and resets that arrive during a read fold into one
  trailing read after it, and an answer that arrives after a reset is not
  applied. A test that counts home reads must therefore count by minimum or by
  `status: "ready"` answers (a `pending` answer is sent again with the same
  minimum). `attention-list.spec.ts` guards this: one read per visit, changes
  during a held read, and the fallback without a frame.
- **A test that expects a `New for you` announcement** first waits until the
  frame has applied its first read (`attentionText`, `topicAttention`): the first
  applied list announces nothing, so an item created before it is never
  announced.

`npm --prefix e2e run typecheck` (`tsc --noEmit`, `e2e/tsconfig.json`) runs before
Playwright in both Compose profiles. Playwright only transpiles TypeScript, so a
spec that uses a name it never imported fails at run time with a `ReferenceError`
inside a browser run; the type check finds it in seconds, also outside the
container (`npm --prefix e2e ci` once, then `npm --prefix e2e run typecheck`).
`npm --prefix e2e run typecheck:self-test` plants such a name and proves `tsc`
rejects it. Run `check:helpers` and `typecheck` on every spec you changed before
the first browser run.

Rules for specs that create attention items:

- **A new spec that creates attention items (an ask, a share, a proposal, a
  request, anything the Needs attention list or an attention banner shows) uses
  its own accounts, never the shared `tracer_owner` and `tracer_observer`.**
  Seed them per test (a fixture with at least two accounts whose handles carry a
  unique suffix, `TRACER_OWNER_PASSWORD` and `TRACER_OBSERVER_PASSWORD` as the
  password variables, as `seam-fixes.spec.ts` does). Items left on the shared
  accounts show up in later specs' lists and announcements. `work-mode.spec.ts:94`
  waits for the home's attention list before recording its baseline, so it
  tolerates them; a new spec that counts controls must do the same or use its own
  accounts.
- Specs that must use the shared accounts (the ones that exist today) never leave
  an item unread or open at the end of a test.

Known non-deterministic results and how to handle them. None of these is a reason
to loosen an assertion; classify a failure by rerunning that spec alone
(`--project=existing --no-deps <spec>`) and record both runs.

| Result | Cause | Isolation | Owner |
|---|---|---|---|
| `work-mode.spec.ts:94` failed after other specs (seventeen `Mark as read` buttons) | items created for the shared accounts by an earlier spec; the baseline was recorded before the home's attention list was drawn | fixed in 17.7: the sweep waits for the applied home attention list first | e2e gate maintenance (17.7) |
| `work-mode.spec.ts:94` fails once in a full run with an empty live-region text (seen on Turso, 12.28) | not reproduced in 3 full Turso runs at `9553ac5` (12.37; see the shell row below for the same signature at `work-mode:231`); it passed alone in 12.28 | rerun alone; two failing runs are a real failure | e2e gate maintenance; hosted recurrences 13.8 |
| `attention-list.spec.ts:330` times out once in a full Turso run (15 s poll of `visit.live()` lists an extra open read; 3 observations, one signature; 1 in 20 alone) | harness attribution defect, not load: `followAttentionRequests` credited every request after `next()` to the new visit, including a read the old document sent 1 ms before the navigation, which the navigation aborts without an end; server answers were under 130 ms with no WARN/ERROR/busy lines. Fixed in 12.37: a visit follows requests from the commit of the document it loads (20 of 20 passed alone after the fix; 0 recurrences in the one full Turso run after it). Evidence: 12.37 plan, Implementation Notes | a recurrence is a real failure; rerun alone and record both runs | e2e gate maintenance (12.37) |
| `connector-sharing.spec.ts:196` fails in full Turso runs (2 of 8: once at the preview cursor wait, once at the `Share` click that sent no request) | harness readiness defect around live frames: on Turso a commit reaches the page's live connection only when the server's reconcile poll next runs (the poll interval is 250 ms, not a delivery deadline; the page was seen applying a commit 250-320 ms after the response; `crates/server/src/sse/mod.rs`; only two routes ring the doorbell), and the preview re-reads on that frame. Fixed in part in 12.37 (the applied read of the chosen set is awaited, 20 of 20 alone). Reproduced in 12.39 with the page's `change` listener held and released around the click (5 of 43 attempts sent no `share_selected_items`): the previous share's `share` frame (a `PREVIEW_WAKE_KINDS` kind) is handled after the second preview applied its read and the click is already under way, the preview reads again 1.6-2.0 ms later, and the click reaches `Share` with `aria-disabled="true"` 13-37 ms after the frame, where the handler returns. Changed in 12.39: `shareCopy` waits (`appliedShareFrame`) until the application's own listener handled a `share` frame of the topic that arrived after the share began, before the next share opens its preview. Evidence: 12.39 plan, Implementation Notes. Verified with the change: 20 of 20 alone, the order connector-refresh, connector-scope, `:125`, `:196` (8 passed), and all three tests of the file passed in one full Turso run. Not shown: that any run fails without the change; the full run did not discriminate the two versions and the paired controls lost no click in either arm (the lost click needs a window of about 10-30 ms; two paired sweeps without the wait, 0 of 29 and 0 of 61, found no loss), so the cause rests on the held-frame reproduction. Changed in 17.8: a press on `Share` while the open preview reads again is no longer dropped. It is kept with the preview it was made on and used when the read returns: the same preview (same content, candidates, blocks and versions) is shared once; a different one shares nothing and says (announced once, English and Korean) that the preview changed and `Share` must be pressed again; a failed read shares nothing and says the preview is unavailable; changing an item or a recipient, or closing the preview, drops the press. The server's version check is unchanged | rerun alone and record both runs | e2e gate maintenance (12.39), 17.8 |
| `private-panel-usability.spec.ts:423`, `work-mode.spec.ts:231` (and the empty live-region class of `work-mode:94`) fail once in a full Turso run | a control pressed ~100-300 ms after a topic document loads, before the shell has read the viewer's topic list: the language form returns to `/` (`return_to=/` observed in the trace) and the work-mode control is drawn again inside the context header, losing its announcement; reproduced deterministically with a held list read. Fixed in 12.37 by `shellNamesTopic`/`showKorean`; `private-panel-usability:423`, `work-mode:231` and `work-mode:94` passed in the 12.39 full Turso run (one run; that run had one other failure, see the `material-deletion` row) | rerun alone | e2e gate maintenance (12.37) |
| `material-deletion.spec.ts:92` and `:334`/`:338` fail in full Turso runs (3 of 7 completed full Turso runs in 12.37; 2 of the 4 valid full runs of 12.38, `:92` in e5 and e7; `:334` in 1 of the 3 instrumented full runs of 12.40; the same stall also failed `data-processing-approval.spec.ts:177` in the 12.39 full run: `apply_data_processing_change` answered 500 after 5.04 s on a 5001 ms record call, the spec's read wait then timed out) | **identified in 12.40, changed in part** (see the 12.40 plan, Implementation Notes): the app's Dioxus serve threads (unnamed, so they carry the process name `server`) run Turso queries synchronously inside server functions, and `read_attention_reflected` reads every topic the viewer may see, each port call running `ledger_head`, `SELECT COALESCE(MAX(sequence_number), 0) FROM events`. Turso plans that as a scan of the whole `events` table (7 ms at 20 000 rows, 66 ms at 200 000; `SELECT MAX(sequence_number)` seeks in 24 µs), so a few of those threads sit at 100 % CPU for 1-16 s: about 69 % of 209 000 burn stack samples of three instrumented full Turso runs were under `ledger_head`. The recovery record's pooled HTTP connections are driven by tasks on those same single-thread runtimes, so a store call waits until the busy thread finishes its synchronous work (shown by a probe with the real `S3RecoveryRecord`: 2.8 s for 3 s of work on the connection's thread, 0 ms when the client runs on a separate runtime, and by logs of which thread owns the store's connections; not traced for each stalled call); packet captures of 12.38 showed no request leaving the app during the stall and RustFS answering in about 5 ms. The 5 s is the record's per-call limit, so the command answers 500 and writes nothing (8.x). Changed in 12.40: one shared `ledger_head` that seeks (`SELECT MAX(sequence_number)`), with a plan test; not changed: the other 30 % of the burn (a fresh Turso connection per port call, the per-topic loop) and the shared executor, so a stall from other synchronous work is still possible. Changed in 12.41: the recovery-record client runs on its own runtime and every Turso port call of the server's composition (commit, topic store, ledger reader and writer) runs as one job on a bounded blocking pool instead of on the serve threads (a first design with one pool hop per statement tripled the median of `list_topics_reflected` and failed the next row's spec; it was replaced by the hop per port call); failing-first tests show a record call and an unrelated task no longer wait for a held serve thread or a heavy statement. Measured in full Turso runs (N = 1 baseline with record-call timing at `04267c1`, 3 candidate runs at `e3b0312`; see the 12.41 plan): individual record calls of 1 s or more 6 against 0, 0 and 0, deletion commands and deletion-progress reads of 1 s or more 6 in 4 baseline runs against 0 in 3, `list_topics_reflected` median 11-12 ms on both sides, all-request p99 55-92 ms against 36-37 ms; `read_attention_reflected` of 1 s or more not reduced (15-25 per run in every arm, longest 2.2-3.6 s: it runs on the pool now and its cost is the per-topic loop, a deferred item). Closing runs at `e3b0312`: three consecutive full Turso runs and a full PG run without a failure (see the 12.41 plan, Auto Run Result) | rerun the spec once; two failing runs are a real failure | e2e gate maintenance; the remaining synchronous work on the serve threads (the attachment store's S3 client, the connector and LLM clients, the accounts and sessions stores) is a deferred item of the 12.41 plan |
| `material-deletion.spec.ts:326`/`:330` fail when the three deletion specs run with `--repeat-each=6` (5 of the 12 executions of those two tests, 2 tests x 6 repeats, in each of two runs), and once in a full run (e8), 1 of the 11 full Turso runs of 12.37 and 12.38 | the outcome of a deletion request is appended by a task after the commit, so the first progress read after the answer can see the request without its `RequestAccepted`; the page lists "The recovery record does not yet durably hold this deletion" and does not read again until the person presses check; found in 12.38 (Implementation Notes, Finding B); 13.23 made the row read again while it says "Removing", and **13.26 fixed this race** by reading again while that reason is listed too (after 0.5, 1, 2, 4 and 8 seconds, then no more) | a failure at `:326`/`:330` is a real failure | 13.26 |
| `progress-all-jobs.spec.ts:405` failed in full Turso runs at `e1e915b` (2 of 2: the Korean 1280×900 window of the wording suggestion, "control top moved" by 418.86 px both times; 10 of 10 passed alone, and no baseline full run failed it); passed in 3 of 3 full Turso runs and 2 of 2 full PG runs at `e3b0312` | **fixed in 12.41 by the hop per port call**: the page's layout (the scroll container `.app-content` moved from `scrollTop` 848 to 580, and content grew above the control) was still changing after the spec's "before" reading, most likely because the page's topic reads were applied late (the trace shows a scroll change, not which element caused it) once every Turso statement hopped to the blocking pool (about 3x for `list_topics_reflected` under full-suite CPU load); the spec's readiness check covers the decision panel's first read, not the second round of reads, and the product has no signal for "every read applied"; the spec is unchanged | rerun the spec alone; two failing full runs at the same revision are a real failure | 12.41 plan (Continuation Notes) |
| `relation-list.spec.ts:318` fails once in a full PG run (p2 of 12.41 at `e3b0312`: the 15 s wait for a non-pending `read_concepts_reflected` response after a lost response; 1 of 3 full PG runs of 12.41; one earlier occurrence, `story-untitled-4-plan.md`) | **not analyzed**: the server answered all 600 `read_concepts_reflected` calls of that run within 0.24 s, and the PG-specific adapter code is untouched by 12.41 (the recovery-record composition is shared); the spec passed alone (4 passed) and in the next full PG run | rerun the spec alone and record both runs; two failing runs are a real failure | e2e gate maintenance (12.41) |
| A 15 s request or hydration wait times out once, mostly on Turso under load (`understanding-journey.spec.ts:268`, earlier `client-relay-settings:342`, `concept-relations:584`, `private-panel-usability:419`) | `understanding-journey:268` reproduced once in 12.37 (a click on the check form sent no request, in the same run as three other failures; **cause found, fixed in 17.9**: a focus move scheduled by paging took the focus while the reason was filled, the reason went into the answer field and the form refused an empty reason; shown by the trace of the hosted CI run 51565323488, `alignment-stance.spec.ts:31`; seen once more in run 51635891540, because `fill` can put its text into the answer when the page's focus move runs between its focus and its text: the paging helper waits for that move since 13.30) and once in the first instrumented full run of 12.40 (the app's serve threads were busy as described in the `material-deletion` row; the failure was not traced to it); the others were not reproduced in 3 full Turso runs at `9553ac5`; 17.9 held the focus move that paging schedules and showed that a late move cut the typed reason and sent the rest of the characters to another field (the move is now dropped when the person pressed, typed or clicked after it was scheduled); each passed alone on the same backend when it was seen (13.13 classified the list-spec timeouts it investigated; a host-load verdict there needed measurements) | rerun the spec alone and record both runs; two failing runs are a real failure | 13.13's classification rule, applied to hosted recurrences by 13.8 |
| `claim-drafts.spec.ts:235` fails once in a full Turso run (one of the 3 instrumented full runs of 12.40; "Remaining questions: 9", expected 10, after a reload) | **not analyzed**: its window was not examined; it did not recur in the other two instrumented runs | rerun the spec alone and record both runs; two failing runs are a real failure | e2e gate maintenance (12.40) |
| `sharing-defaults` tests report `did not run` | the project depends on `existing`; any failure there skips its four tests (hosted CI has the same shape) | after fixing or classifying the failure run `--project=sharing-defaults --no-deps` on that backend | e2e gate maintenance; hosted CI 13.8 |

### Local verification runner

`scripts/verify-browser.sh <worktree> <evidence-dir> <pg|turso|both> [--smoke | --shards N (1-99) | playwright args...]`
runs the Compose e2e stack of one worktree with the CI inputs (it sources the
checkout's own `e2e/compose-e2e.sh`). Without Playwright arguments it runs the
whole suite; with them it runs only those specs after `npm ci`, `check:helpers`
and `typecheck`. `--shards N`, which must be the only argument after the backend
(N a whole number from 1 to 99; anything else exits 2 with the usage before Compose
starts), splits the full suite into N shards that run at the same time. The images
are built once; each shard gets its own Compose project (own database, volumes and
RustFS), its own copy of `e2e/` (without `node_modules` and `test-results`), `demo/`
and `config/` under a fresh `<evidence-dir>/shards-<backend>-XXXXXX/shard-<i>/` per run and backend (without `.env`, `.npmrc` and `playwright-report` either), and tears down only its own project,
also on Ctrl-C. Every test runs in exactly one shard; the shard script is the same
text as in `e2e/compose-e2e.sh --shard` (`existing` sharded by file, then
`sharing-defaults` after `existing` in the last shard, in the same project). The
gate override drops the PostgreSQL host port so PostgreSQL shards do not collide. The
summary has one row `<backend>-shard-<i>of<N>` per shard (status, seconds, log, passed
tests) and a `<backend>-total` row (wall seconds, summed passed tests); a failed shard
fails the run while the others finish and keep their logs, and a shard that ran zero
tests or printed no result line fails the total. Memory: each shard runs a complete
stack (app, database, RustFS, Chromium); on the 48 GB workstation start with 4 shards
and watch the memory before raising N. The per-shard `e2e/node_modules` (root-owned,
written by the container) stays in the evidence directory. A failure is still classified
by rerunning that spec alone, serially. `--smoke`, which must be the only argument after the backend,
runs the Turso smoke set (the same shell script as `e2e/compose-e2e.sh --smoke`;
six tests, no retries; summary row `<backend>-smoke`; on Turso it should finish
in under 600 seconds including the build). The evidence directory must exist and contain a `.owned` file.
The Compose services mount the worktree's `e2e/` read-write: `npm ci` replaces
`e2e/node_modules` and Playwright clears its output directory, so copy the traces
you still need out of `e2e/test-results/` before the next run. A full run takes
about 35-45 minutes per backend; classify a failure by rerunning
that spec alone (see the known results table above). The runner always builds on this
machine: it uses neither the hosted image artifact nor a registry login.

Before it starts, the runner refuses to run when the file system of the worktree
is 90 percent used or more (`IDEAPOT_VERIFY_MAX_USED_PCT`) and prints the
reclaimable Docker build cache, with a warning from 60 GB
(`IDEAPOT_VERIFY_WARN_CACHE_GB`); `scripts/verify-browser.sh --preflight <worktree>`
prints only this check and `--self-test` proves its rules. The runner removes
nothing but its own Compose project. The disk and the Docker builder cache are
shared with other projects on the machine, so freeing them is never part of a
run: clean your own Cargo target only with the safe-clean helper named in
`AGENTS.md`, and prune the builder cache or touch another project's target or the
shared `sccache` only with the owner's approval, after reporting what it holds
and which projects' next builds it slows.

To diagnose a timeout in a full run, pass `--trace retain-on-failure` to
Playwright (outputs outside the repository): the trace keeps the network
of the failures only. Count the requests of the failing page that are still
open (the live event stream plus unanswered reads; Chromium's limit is six
HTTP/1.1 connections per host) and compare them with the app's
`request served … duration_s` log lines.

A **fresh, dedicated test database is still recommended** for a clean baseline
and to exercise the genuinely unset-policy case. `docker compose run --rm`
removes only the one-off container, not its database or volumes.

For a fresh PostgreSQL baseline, run the suite in a **dedicated test deployment**,
using a new Compose project name so its database and RustFS volumes start empty. The
PostgreSQL service publishes `127.0.0.1:5432`; use a test host where that port is
available. A separate project isolates volumes but does not remap published
ports—do not stop a production/shared deployment merely to free this port.

```bash
E2E_PROJECT="ideapot-e2e-pg-$(openssl rand -hex 6)"
docker compose --project-name "$E2E_PROJECT" --profile e2e run --rm --build playwright
# After collecting results, remove only this run's disposable test deployment.
docker compose --project-name "$E2E_PROJECT" --profile e2e down --volumes
```

Keep the generated project name for cleanup. Never substitute a production or
shared project name, and never run an unscoped `down --volumes` to reset tests.

The same registered suite also runs against the Turso dev backend (AD-12,
story 2.10). The `turso-e2e` profile starts one app container that migrates
and seeds a shared Turso file database before serving, and the Playwright
container mounts the same volume so the suite's CLI invocations commit to that
database while the server is running. Blob originals live in the profile's own
RustFS (`rustfs-turso`, volume `rustfs-turso-e2e-data`, bucket created by
`rustfs-turso-init`). Use a new dedicated project here too; its test volumes
are the database/bucket isolation boundary. Cleanup targets only that project:

```bash
E2E_PROJECT="ideapot-e2e-turso-$(openssl rand -hex 6)"
docker compose --project-name "$E2E_PROJECT" --profile turso-e2e run --rm --build playwright-turso
# After collecting results, remove only this run's disposable test deployment.
docker compose --project-name "$E2E_PROJECT" --profile turso-e2e down --volumes
```

For native browser checks, run a hydrated `test-kit` server with
`AI_TEST_SCENARIO=fixed-answer`, `OPENAI_MODEL=gpt-6-luna`,
`IDEAPOT_QUESTION_LIMIT=10`, and `IDEAPOT_CONTEXT_INPUT_BUDGET=1500` exported.
Export that same input budget for Playwright. The server and CLI must share the
database, `IDEAPOT_BLOB_DIR`, `CURSOR_KEY`, and account passwords. Before the full native suite,
export all three `DEMO_*_PASSWORD` and `TRACER_*_PASSWORD` values and seed the
committed demo fixture first, then tracer. Individual AI specifications create
uniquely named topics and processing approvals rather than reusing exhausted
sessions. Use a **fresh, dedicated test database** for an unset-policy baseline;
subsequent full-suite runs can reuse that dedicated database and assert its
persisted sharing defaults without clearing them.

```bash
cargo build -p ideapot-cli
cargo run --quiet -p ideapot-cli -- seed --fixture demo/fixture.json --json
cargo run --quiet -p ideapot-cli -- seed --fixture e2e/fixtures/tracer.json --json
PLAYWRIGHT_BASE_URL=http://127.0.0.1:8080 \
  IDEAPOT_CONTEXT_INPUT_BUDGET=1500 \
  IDEAPOT_CLI="$PWD/target/debug/ideapot-cli" \
  TRACER_OWNER_PASSWORD="$TRACER_OWNER_PASSWORD" \
  TRACER_OBSERVER_PASSWORD="$TRACER_OBSERVER_PASSWORD" \
  TRACER_CONSULTANT_PASSWORD="$TRACER_CONSULTANT_PASSWORD" \
  DEMO_JIMIN_PASSWORD="$DEMO_JIMIN_PASSWORD" \
  DEMO_JUNHO_PASSWORD="$DEMO_JUNHO_PASSWORD" \
  DEMO_MINSEO_PASSWORD="$DEMO_MINSEO_PASSWORD" \
  npx --prefix e2e playwright test --config=e2e/playwright.config.ts
```

### Pilot HTTPS profile

`docker-compose.pilot.yml` is an override that puts a Caddy reverse proxy in front of the
app: TLS from certificate files the operator provides, the `Secure` session cookie
always on, no published app port and nothing on port 80. It is for the pilot, never
for the demo above. It runs a pinned, locally built image (`IDEAPOT_PILOT_IMAGE`, never rebuilt by Compose) with S3
attachments and the versioned `config/pilot/` files. Launch with `scripts/pilot-release.sh promote <tag>`
([docs/pilot-operations.md](docs/pilot-operations.md)), after setting `IDEAPOT_PILOT_HOST`, `IDEAPOT_PILOT_BIND` (the private-network address to listen on; host port 443)
and `IDEAPOT_PILOT_CERT_DIR`. Certificates, device
trust and renewal are in [docs/pilot-https.md](docs/pilot-https.md).
`scripts/verify-pilot.sh <worktree> <evidence-dir> [playwright args...]` checks it with a
throwaway test CA made by `scripts/pilot-test-ca.sh <out-dir> [host]`: the effective
Compose configuration, the `pilot-https` Playwright project (browser trusts only the
test CA; `IDEAPOT_PILOT_E2E=1`) and host-side probes (`scripts/pilot-probe.mjs`). It
follows the rules of the runner above and removes only its own Compose project.

### Pilot operations

Deploy, rollback with a compatibility guard, the release record, configuration files, observability and the alert
criterion are in [docs/pilot-operations.md](docs/pilot-operations.md). Commands:
`scripts/pilot-release.sh promote|rollback <tag>`, `scripts/pilot-release.sh status`, `scripts/pilot-release.sh compose <args>`,
`scripts/check-pilot-alerts.sh` (pinned `promtool`), and the rehearsal
`scripts/verify-pilot-ops.sh <worktree> <evidence-dir>` (production runtime image, synthetic data, own Compose project).

Backups, restore into a fresh project, the recovery record and secret rotation (what is in a backup set and what is not,
the approved weekly schedule with 12 kept plus a pre-promotion backup with 5 kept, the **recovery record** of
restrictions kept outside the database with its write-ahead rule, `recovery-init` first step, exit-code table, retention,
restore with replay and the `--import-record` fallback, and its residual risk, the secret inventory) are in the Backups,
Restore, Recovery record and Secrets sections of [docs/pilot-operations.md](docs/pilot-operations.md).
The pilot profile requires `IDEAPOT_RECOVERY_S3_ENDPOINT`, `_BUCKET`, `_ACCESS_KEY_ID` and `_SECRET_ACCESS_KEY` (a bucket
and key separate from the attachments); initialise once with `scripts/pilot-release.sh recovery-init <tag>`.
Commands: `scripts/pilot-backup.sh backup|verify|prune|restore [--import-record]` (pinned `rclone` and postgres images; a
restore replays the record and starts no serving process), `scripts/pilot-backup.sh --self-test` (covers the refusal of a
backup with unproven deletion requests against a fake `docker`; `cargo xtask verify` runs it), `scripts/pilot-release.sh recovery-init <tag>`,
`scripts/pilot-secrets.sh rotate-db-password|revoke-sessions|verify-old-password|check-password`, and the rehearsal
`scripts/verify-pilot-backup.sh <worktree> <evidence-dir> [--pull]` (production runtime image, synthetic data, four own
Compose projects; includes the recovery drill). Both rehearsals run Compose against a run-owned 0600 copy of `.env` made by
`scripts/pilot-run-env.sh` (a missing demo password is generated per run, a missing `POSTGRES_PASSWORD`, `CURSOR_KEY` or
`IDEAPOT_E2E_S3_SECRET_ACCESS_KEY` stops the run by name; `.env` is never written), and `cargo xtask verify` checks that
every `${NAME:?` key of the compose files is supplied by that helper or by the rehearsal's own exports.

The operator's record of the backup, restore and rotation runs on the pilot host, with the canary procedure that proves a
restore keeps a withdrawn share and a removed member denied, is [docs/pilot-records.md](docs/pilot-records.md), checked by
`scripts/check-pilot-records.sh [--file <path>] [--template] [--self-test]`.

Signed stream checkpoints (a daily, content-free list of every stream's version and chain-end hash, signed with an
offline key and published to a separate private repository, kept 365 days) are in the Stream checkpoints section of
[docs/pilot-operations.md](docs/pilot-operations.md): `ideapot-cli checkpoint prepare|sign|public-key|verify|verify-ledger|publish|prune`
(exit codes 0 done, 1 invalid, 2 usage, 3 unverified, 4 conflict) and the operator's schedule
`scripts/pilot-checkpoint.sh prepare|publish|status|expire|--self-test`. `prepare` and `verify-ledger` read the
database (`verify-ledger` compares one read-only snapshot with an independently fetched signed file and reports the first
located mismatch and the unattested range); both take `IDEAPOT_BACKEND` as `postgres` or `turso` (any other value is
refused).

### Native Turso dev backend

The dev backend switch is `IDEAPOT_BACKEND=turso` with the database file in
`IDEAPOT_TURSO_DB_PATH` (unset/any other value keeps PostgreSQL). Build the
web bundle the way the image does, resolve the binaries from
`cargo metadata` (no assumed target directory), migrate and seed a fresh
temporary database **before** starting the `test-kit` server, and point the
registered suite at it. Dioxus serves the web bundle from the directory the
server executable lives in, so `public/` is copied next to the binary:

```bash
set -euo pipefail
dx bundle --release --platform web --package ideapot-server --out-dir /tmp/ideapot-dist
TARGET_DIR=$(cargo metadata --format-version 1 --no-deps \
  | grep -o '"target_directory":"[^"]*"' | cut -d'"' -f4)
cargo build --release -p ideapot-server --features test-kit
cargo build --release -p ideapot-cli
SERVER="$TARGET_DIR/release/ideapot-server"
CLI="$TARGET_DIR/release/ideapot-cli"
mkdir -p "$(dirname "$SERVER")/public"
cp -a /tmp/ideapot-dist/public/. "$(dirname "$SERVER")/public/"

RUN=$(mktemp -d /tmp/ideapot-turso-e2e.XXXXXX)   # recommended fresh, dedicated test database
DB="$RUN/ideapot.db"
export IDEAPOT_BACKEND=turso IDEAPOT_TURSO_DB_PATH="$DB" IDEAPOT_BLOB_DIR="$RUN/blobs" CURSOR_KEY="$CURSOR_KEY" \
  AI_TEST_SCENARIO=fixed-answer OPENAI_MODEL=gpt-6-luna \
  IDEAPOT_QUESTION_LIMIT=10 IDEAPOT_CONTEXT_INPUT_BUDGET=1500 \
  TRACER_OWNER_PASSWORD="$TRACER_OWNER_PASSWORD" \
  TRACER_OBSERVER_PASSWORD="$TRACER_OBSERVER_PASSWORD" \
  TRACER_CONSULTANT_PASSWORD="$TRACER_CONSULTANT_PASSWORD" \
  DEMO_JIMIN_PASSWORD="$DEMO_JIMIN_PASSWORD" \
  DEMO_JUNHO_PASSWORD="$DEMO_JUNHO_PASSWORD" \
  DEMO_MINSEO_PASSWORD="$DEMO_MINSEO_PASSWORD"
"$CLI" migrate
"$CLI" seed --fixture demo/fixture.json --json
"$CLI" seed --fixture e2e/fixtures/tracer.json --json

unset RUST_LOG
IP=127.0.0.1 PORT=8080 "$SERVER" >"$RUN/server.log" 2>&1 &
SERVER_PID=$!
trap 'kill "$SERVER_PID" 2>/dev/null || true; rm -rf "$RUN"' EXIT
for attempt in $(seq 1 30); do
  curl --fail --silent http://127.0.0.1:8080/health >/dev/null && break
  kill -0 "$SERVER_PID"
  sleep 1
done
curl --fail --silent http://127.0.0.1:8080/health >/dev/null

PLAYWRIGHT_BASE_URL=http://127.0.0.1:8080 IDEAPOT_CLI="$CLI" \
  npx --prefix e2e playwright test --config=e2e/playwright.config.ts
```


Every process that opens the dev database (server and CLI alike) must run with
the same `IDEAPOT_BACKEND=turso`/`IDEAPOT_TURSO_DB_PATH` pair: the dev runtime
opts into the engine's experimental multiprocess WAL coordination so the CLI's
commits are visible to the serving process, and mixing an open mode would read
stale state. They also share `IDEAPOT_BLOB_DIR`. The temporary directory holds the
test database and blob originals — delete `$RUN` when done.

Run the server with `RUST_LOG` unset (default `info`). A debug-level filter
turns on turso engine tracing that writes gigabytes and destabilizes the
timing-sensitive live-update assertions in the registered suite.

`kf2-demo.spec.ts` follows jimin, junho and minseo in separate browser contexts
from the S-01 topic link through materials and conditional claims, private AI with
a missing-perspectives notice, selected insight sharing, understanding and an
independent stance, explicit three-person decision consent and preview, then a
live evidence revision and **Not current**. It seeds only a unique topic's
identity, membership/relatedness and processing approval; all journey records
are created through the UI. Repeated runs use fresh topic keys, while private
questions, answers and understanding checks remain isolated from other accounts.
Append `e2e/kf2-demo.spec.ts --repeat-each=2` to the native command to exercise it
twice on the same database.

The fixture's seed result uses schema version 4 and includes account, topic,
member, related-member, material (`key`, `material_id`, `cursor`), session-test,
and processing-approval identifiers. Topics without materials return an empty
`materials` array.

### Selective sharing

Private Q&A, private insights, and AI summaries remain private until explicitly
shared. Open the private panel with **Private questions** in the topic header; it
opens beside the screen on any of the five topic screens and stays open through
moves between them. When the window is narrower than 1392px the navigation folds
behind its toggle first so the panel can stay beside the area; only below 1152px
does the panel stack after the screen, where the screen scrolls through it (no
scroll box of its own). Closing the panel brings the navigation
back. Write a private insight with **Write a private insight**, or create a
summary with **Generate a summary** (both in the panel's closed **More private
tools**): the summary uses only the checked Q&A and attached readable materials,
consumes one question, and retains missing-perspective qualifications.

Each item has one way to share it: **Share Q&A n**, **Share insight n** or
**Share summary n**. Its preview opens right below that item inside the panel,
with the item already selected; the member's other shareable items are offered,
unchecked, under **Also share** in the same preview, and the recipients are chosen
there too. The panel has no selection boxes and no separate review step. What
the share did (**Shared.**, or that it could not be confirmed) is said right below
that item's share while the panel is open. Closing the panel closes a preview
opened in it; a share still on its way, or a result the preview was showing, is
then said at the head of the main column, and below the item again once the panel
is reopened. **Share** beside one of your **Only me** materials opens its preview
at the head of the main column, above the screen's own content, and says its
result there.

The preview displays the exact selected content, excluded private-item counts,
current topic recipients (none preselected), **This topic**, and **Read**.
Material previews also show the original location, source revision, and authored
timestamp that recipients will be able to read.
Every recipient must be able to access every input of a derived summary.
Restricted inputs block sharing; remove that recipient or return to edit.
Cancel, **Back to edit** and Escape close only the preview and return the focus to
the share that opened it; drafts stay, and opening it again starts from that item
alone. Changing the items under **Also share**, the recipients, permissions, or
inputs requires a matching fresh preview; Share stays disabled while that preview
is pending. An open preview also reads again whenever anything in the topic
changes (another member's claim, for example); until that read is back, Share is
held with the reason "The topic changed; this preview is being updated before you
can share." If the server still finds the preview out of date, nothing is shared,
the preview says it changed and reads again, and you share again. Client requests
cannot reuse an earlier preview for different disclosure choices or override the
server's decision.

Recipients see authorized items in **Shared with you** on the evidence and claims
screen. **Your shares**, in the panel's sharing group, lists your active shares even
without a private session; **Stop sharing** requires confirmation. New reads apply
current permissions, including input-share withdrawal and membership removal.
Already-read content cannot be recalled. Successful sharing and withdrawal refresh
material audience labels. **Reload workbench** also refreshes **Shared with you** and
**Your shares**. A question, insight or summary that is still being saved cannot be
edited. An exhausted session remains paused after its allowance is raised;
explicitly **Resume session** before asking or generating another summary (it stays
blocked, with its reason, until a new limit is set).

The sharing browser specification seeds a third demo-only account,
`tracer_consultant`, using `TRACER_CONSULTANT_PASSWORD`. Set all three tracer
password variables for native Playwright or the Compose e2e profile. To repeat
the sharing scenarios, append `sharing.spec.ts --repeat-each=2` to the native
Playwright command above.

### S-02 topic workbench

Open a topic from the workspace to explore its current purpose and versions,
related members and participation reasons, proposed invariants, Markdown
materials, claims, review history, and directed dependency/dispute relations.
The header's read timestamp is UTC. The core summary is deterministic and
permission-filtered, not AI-generated; it preserves conditional premises,
unresolved disputes, uncertainty, and inaccessible cited-evidence counts.
The private AI panel opens from **Private questions** in the topic header, beside
the screen, and uses the current purpose after a revision.
The purpose and each revised invariant show the latest change reason, author,
and UTC timestamp; newly proposed invariants have no revision reason yet.
The navigation's **Other areas** link to **Impact** (S-09, the topic's sixth
screen), **Artifacts** (S-10, the topic's seventh screen, with the external
handoff as its second address), **Concepts** (S-06, the topic's fifth screen) and
**Client relay** (S-11, the frame's ninth address); **Settings** (S-12, the
tenth address) is the navigation's workspace-group item while a topic is open
and is also linked beside the related members.
The overview's area status ends with the client relay line: the kept questions,
questions unconfirmed by the client, explicit no-response records and current
client statements and, when official content exists, a separate client-review
line in the same wording as the official view (internal agreement and client
acceptance remain separate), with **Open Client relay**. Every current member
sees the same line, without client words or member identifiers. Its read is the
frame's and starts when the overview first opens; it takes one snapshot and one
access recheck, without fetching content, and content-free `client_relay` and
`agreement` updates refresh it after a 300 ms debounce.

The context header is compact: a meta line with the area's name and
**Purpose vN · Topic vM**, the topic's title, its purpose in full (wrapped,
never shortened), and one tool bar, wrapping as needed, with the freshness line
and **Read again**, the content views, **Private questions** and the work mode.
While the private panel folds the navigation (from 720px up to 1392px wide) the
navigation toggle stands in the header's first row. At 1280×900 with the panel
closed the target is a header at most 200px high; it is only reported
(`header-height` in the experience report), and a long purpose can exceed it.
From 720px wide the header stays above the scrolling screen; below 720px the
header and the navigation toggle row scroll with the page.
The overview opens with **Needs your attention** (above), followed by
**Current context** and **Areas**. The summary's **Next actions** is no fixed
list: it holds a conditional assumption to review when there is one and
otherwise says **What to do now is the list at the top of this page.** (on the
other screens it is the link **See what to do now on the overview**). An empty
**Current judgments** says **No claim is used as a judgment yet: a judgment is
a claim that depends on other claims, linked with Depends on.** and an empty
**Key evidence** says **No claim is marked as a verified fact yet.**; other empty
sections still say **None yet**. The six section titles (**Current purpose**,
**Current judgments**, **Key evidence**, **Conditions**, **Disagreements and
limits**, **Next actions**) are chosen by the web from a closed section code the
server sends, so they follow the display language (in Korean: 현재 목적, 현재 판단,
핵심 근거, 조건, 이견과 한계, 다음 행동); the items under them stay the
server's sentences.

Members can revise the purpose with a reason, propose/revise invariants,
register a non-empty UTF-8 `.md` file after inspecting its original preview
(or a `.pdf`, `.docx`, `.png`, `.jpg`/`.jpeg` or `.webp` original, below) through **Material file**,
or enter an offline record instead (below),
record/review claims, and connect distinct claims in the same topic. Material
Audience has no default: explicitly choose **Topic members** or **Only me**.
Optional original location, original version, and authored-on date display
**Unknown** when absent. The authored-on date is a UTC calendar date.
Verified facts require readable evidence and a review result; conditional
assumptions require a confirmation condition. If-premises are not adopted as
true and cannot be reviewed directly into verified facts. Contributions other
than private materials are visible to all topic members.
Validation errors appear inline and are linked to the offending controls' accessible descriptions; editing a field clears its error.

**S-02 authoring forms (form conventions).** **Record claim**, **Review claim**,
**Raise objection**, **Maintain objection**, **Resolve objection**, **Revise
purpose**, **Propose invariant**, **Revise invariant** and **Relate claims** all
start closed and open in place from their own button (**Record a claim**,
**Review this claim**, **Raise an objection**, **Maintain this objection**,
**Resolve this objection**, **Revise the purpose**, **Propose an invariant**,
**Revise this invariant**, **Relate two claims**) with the focus on the first
field. Each form is `novalidate`: submitting checks every rule it can know from
its own inputs (required text such as a claim body, review result, objection
reason, purpose, change reason or invariant statement, source and
applicability; a chosen contribution form, verification state, resolution,
relation kind and both claims; a claim that cannot relate to itself; the
confirmation condition of a conditional assumption when recording a claim;
readable evidence of a verified fact or an accepted objection; at most eight
cited client statements; the server still checks the whole request) in screen
order, shows all problems at once with one **Not submitted: N field(s) need
attention.** alert, sends nothing, and moves the focus to the first problem.
Rules that depend on stored records (whether every topic member can see a
material, an if-premise, a claim's earlier confirmation condition, a relation
that already exists, a position already maintained) stay with the server: such a
refusal, like any refusal the server still gives (for example evidence withdrawn
meanwhile), is tied to its field in the server's wording, with the inputs kept
and the focus on that field. The **Confirmation condition** field is drawn only
for a **Conditional assumption**, and the acceptance fields of **Resolve
objection** only for **Accepted**; while hidden they keep their text but are
neither checked nor sent. The **Verification state** hint says what each state
needs. While one of the eight forms other than **Record claim** is submitting,
its button reads **Submitting…**. When the server confirms the command the form
closes and clears, a sentence shows beside its button (**Claim recorded.**,
**Review recorded.**, **Objection raised.**, **Position recorded.**,
**Resolution recorded.**, **Purpose revised.**, **Invariant proposed.**,
**Invariant revised.**, **Relation recorded.**), and the focus goes to that button
and then to the new or changed item (the claim, the objection, the invariant, the
relation row, or the purpose line of the context header) as soon as the read that
holds it is on the screen; an accepted or rejected objection no longer offers its
**Resolve this objection** button but keeps the sentence. Opened again, a form
starts empty, and a revision form starts from the current value. The drafts and
retained requests belong to the topic, not to the screen: moving to another area
and back keeps them. A response that was lost keeps the form open with its
inputs; submitting the same input again sends the very same request, and a
changed input is not sent until the earlier one is confirmed. A draft refused
because someone changed its target first stays until the header's **Read
again** discards it. The help under the client statements reads: *Citing a
client statement records this claim as the team's interpretation of what the
client said. A citation is not evidence: a verified fact still needs readable
evidence. The client's words on the client relay do not change.*

**Team interpretations of client statements (S-02).** When the topic's client
relay (S-11) has client statements, **Record claim** and **Review claim** show
**Client statements this claim interprets (optional)** after **Readable
evidence**: one checkbox per statement in number order, named by number, kind,
the date it was said and the recorder's handle only (**Client statement 1 —
client answer to question 1 · said on … · recorded by …** or **Client statement
2 — client opinion · said on … · recorded by …**); the client's words are not
shown on S-02. Citing one to eight statements records the claim as the team's
interpretation of what the client said; the request carries ascending
`{statement, version}` numbers, never statement ids, and the server resolves them
against this topic's client relay in the same snapshot. A citation is not
evidence: a **Verified fact** still needs readable evidence, and citing a
statement never changes the statement. A review starts with the current
citations selected and sends `interprets` only when the selection changed (an
empty list removes every citation). Both forms show the same help under the
group, without a screen code (the citation help quoted above); **Review claim**
adds *Current citations start selected. Unchecking removes a citation; the
client statement itself does not change.* Another topic's number, an unknown number
and version 0 all get **Choose client statements recorded in this topic's
client relay.**; nine citations get **Cite at most 8 client
statements.** and a repeated number **Cite each client statement only once.**,
all after the membership check. A citing claim shows **Team interpretation
(written by the team, not a client statement) of:** with links to the cited
statements on S-11. Claims without citations keep their earlier request, event
bytes and screen, and the form shows no citation group while the topic has no
client statement. An open S-02 also refreshes on `client_relay` notifications
(batched for 300 ms) so new statements become citable without reloading; a lost
response is confirmed by submitting the retained form again, which reuses the
same request.

**Interpreted client statements that changed (S-02).** When a cited client
statement is corrected after the citation (its wording version moved on) or the
client later superseded it and the claim does not also cite the latest statement
of that chain, the claim shows, after any earlier review lines, **Not current: a
client statement this claim interprets was corrected, or the client later
superseded it. Review needed.** with one S-11 link per changed citation
(**Client statement 1 (now wording v2; cited v1)** or **Client statement 1
(superseded by statement 3)**). This is a read of the current citations, not a
claim event, and its author gets the `claim_review_needed` attention item **A
client statement your claim interprets was corrected or superseded.** with
**Open your claim** and, when the change advanced the topic, **Review the impact
**. The citation checkboxes name a corrected statement's wording
(**… · wording v2**) and a superseded one's successor (**… · superseded by
statement 3**). A review sends `interprets` whenever the selected statements or
their current wording versions differ from the claim's citations, so reviewing
with the corrected statement still selected re-cites it at the current wording
and clears the line; a lost review keeps that comparison with its draft, so
submitting again after live updates and Reload resends the same request. Recording
or reviewing a claim with citations declares the topic's client relay record, so it
conflicts (and can be retried) when a statement is recorded, corrected or
superseded at the same moment.

**Claims linked to a corrected concept meaning (S-02).** When an active S-06
link ties a claim to a meaning version that was corrected since, and the claim
was not reviewed after that correction, the claim shows **A concept meaning this
claim is linked to was corrected.** with one line per such meaning (**Concept 1,
meaning 2: linked v1 (now v2)**) and **Open concept**, a move inside the topic
frame to the first such meaning (`/topics/{topic}/concepts#meaning-{m}`, scrolled
to once it is drawn); the read's claim
carries the same public numbers as `meaning_corrections` (omitted when empty).
Its contributor gets the `claim_review_needed` attention item **A concept meaning
your claim is linked to was corrected.** with **Open your claim** and, when the
correction advanced the topic, **Review the impact**. Reviewing the claim,
correcting the link to the current meaning version or retracting the link clears
both; the correction's recorded facts stay.

**PDF and DOCX originals (S-05).** **Register material** also accepts a `.pdf`
file that starts with the `%PDF-` signature and a `.docx` file that starts with
the zip signature `PK\x03\x04`. On submit the browser posts the bytes to
`POST /api/topics/{topic}/attachments?filename=…` (same session, inside the auth
layer; the extension picks the channel); the server stores them through
`BlobStorePort` (`IDEAPOT_BLOB_BACKEND`: local files in `IDEAPOT_BLOB_DIR` or an
S3 bucket) and returns a `BlobRef` (UUIDv7 key, lowercase SHA-256 digest, size in
bytes) with the channel's media type. The registration command carries only that
reference; before commit the server checks that the bytes exist, match the
digest, fit the budget and carry the signature. A retry reuses the uploaded
reference and the same command ID.

The limits are the versioned input budget in `config/input-budget.json`
(`version` 5): `pdf.max_bytes` / `pdf.max_pages`,
`docx.max_bytes` / `docx.max_uncompressed_bytes` / `docx.max_entries`,
`extraction.timeout_ms` / `extraction.max_chars` / `extraction.max_concurrent`,
`image.max_bytes` / `image.max_interpretation_chars` / `image.max_position_chars`,
`offline.max_context_chars` / `offline.max_quote_chars` /
`offline.max_interpretation_chars` / `offline.max_reason_chars` (offline records, below), and
`web.max_bytes` / `web.max_chars` / `web.timeout_ms` / `web.max_redirects` (online material, below),
`version_diff.max_lines` / `version_diff.max_changed_lines` / `version_diff.context_lines` (the difference view of two
versions of an online document, below) and the
limits every connector shares: `connector.max_concurrent`,
`connector.max_concurrent_per_connection` and `connector.max_concurrent_per_member` (each at most
`connector.max_concurrent`), and `connector.member_fetches_per_window` per
`connector.member_window_ms`.
Larger uploads get **The PDF exceeds the input size limit**, **The DOCX exceeds
the input size limit** or **The image exceeds the input size limit** (413) on
**Material file**, a wrong signature **The file is not a PDF** / **The file is not
a DOCX** / **The file is not a PNG, JPEG or WebP image** (422), any other
extension **The file is not a PDF, DOCX, PNG, JPEG or WebP original** (422), and
nothing is committed. The form refuses other files (for example `.gif` or `.svg`)
and signature mismatches when the file is chosen.

During registration the server extracts the original's text with the
`ExtractionPort` (adapters feature `extract`: pure-Rust `pdf-extract` for PDF,
`zip` + `quick-xml` over `word/document.xml` for DOCX; no OCR, no AI), bounded by
the budget's page, uncompressed-size, entry, character, time and concurrency
limits. A clean extraction becomes the material body as position-marked blocks
(`[page N]` per PDF page, `[paragraph N]` per non-empty DOCX paragraph, separated
by a blank line) and the record shows **Extracted**. Any failure — unreadable or
encrypted file, a page without text, unreadable characters, no paragraph text,
an exceeded limit or a timeout — still registers the material with an empty body,
**Extraction unconfirmed** and an **Extraction reason**. The record shows
**Channel: PDF**/**DOCX**, the contributor, a 12-digit digest prefix (full digest
on hover) and **Size** of the current version, then the **Original and
extraction** group: **Open original** first, the extraction state beside it, and
the extracted text once the material is opened. **Open original** downloads the
stored bytes from `GET /api/topics/{topic}/materials/{material}/original`
(current version; `?version=N` for an older one) only after the material
visibility check (otherwise 404, without revealing whether it exists).
Extracted materials are offered as claim evidence and shared-summary inputs like
Markdown; unconfirmed ones are not, and are rejected if cited (claim evidence by
the cited version's state, AI inputs by the current version's).

**Image originals (S-05).** **Register material** also accepts PNG, JPEG and
WebP images: `.png`, `.jpg`/`.jpeg` or `.webp` (any case), whose extension must
name the format the file's signature shows (PNG `\x89PNG\r\n\x1a\n`, JPEG
`\xFF\xD8\xFF`, WebP `RIFF????WEBP`); the signature decides the media type
(`image/png`, `image/jpeg`, `image/webp`). SVG, GIF, HEIC and other formats are
refused. An image is uploaded like a PDF but never extracted — no OCR and no AI
vision: once an image is chosen the form asks for two required inputs,
**Interpretation** (how you read the image) and **Position in image** (free
text on one line, for example "top-right sign"); either missing gives **Enter
the interpretation and its position in the image**, and longer ones than
`image.max_interpretation_chars` / `image.max_position_chars` are refused. The
version body is `[region: <position>]`, a blank line, then the interpretation.
The interpretation is always recorded as **Extraction unconfirmed** with the
reason **Interpretation entered by a contributor; not verified**; nothing turns
it into an extracted or verified fact. The record shows **Channel: Image** and
the **Original and interpretation** group: **Open original** first, then the
state, reason, **Position** and interpretation once the material is opened.
There is no inline preview; **Open original** downloads the image as an
attachment named after the title with its real extension (`.png`, `.jpg`,
`.webp`) and media type. Like any unconfirmed material, an image is never
offered as claim evidence, AI context or a shared-summary input, and is
rejected if cited.

**Offline records (S-05).** A meeting or paper record you hold is registered
as text, without a file: in **Register material** choose **Material input** →
**Offline record** (the default is **File**), then **Offline record kind**:

- **Direct record** — **Direct quote** (required: the record's own words) and
  **Recorder interpretation** (optional, shown apart from the quote);
- **Recorder explanation** — **Recorder interpretation** only (required; there
  is no quote);
- **Missing record** — **Reason no record exists** (required; there is no quote
  or interpretation, and nothing is reconstructed).

Every kind also requires **Participation context** (who took part and in which
role, free text), plus the usual title, Audience, original location and version.
The recorder is the registering member and the known time is **Authored on**
(blank for **Unknown**). Blank required fields give **Choose the kind of offline
record**, **Enter who took part and in which role**, **Enter the direct quote of
the record**, **Enter the recorder's interpretation** or **Enter why no record
exists**; fields longer than `offline.max_context_chars` (1000),
`offline.max_quote_chars` (20000), `offline.max_interpretation_chars` (4000) or
`offline.max_reason_chars` (1000) are refused with **The … exceeds N
characters**, and the server refuses a quote on an explanation, a quote or
interpretation on a missing record, a reason on any other kind, a field
containing a marker line, and an offline record that carries a file when it is
registered (**An offline record takes no file; register the original
separately**; attach it when you correct the record); nothing is
committed. The server builds the version body from blocks joined by a blank line —
`[quote]`, `[interpretation]` and `[missing record]`, each a marker line followed
by its text, in that order and only those present. The record shows **Channel:
Offline record** and the **Offline record** group: the kind, **Recorder**,
**Known time**, **Participation context** and, once opened, the **Direct quote**,
**Recorder interpretation** and **Reason no record exists** blocks separately,
never the markers. Only a direct record is citable: it is offered as claim
evidence, AI material and a shared-summary input like Markdown. A recorder
explanation shows **Recorder explanation — not verified** and a missing record
**Missing record — not evidence**; both are unconfirmed, so they are never
offered as claim evidence, AI context or shared-summary inputs and are rejected
if cited (**Material with unconfirmed extraction cannot be cited as evidence**).
A direct record or a recorder explanation is corrected as a new version of the
same material (**Register a new version**, offered to its recorder only): enter
the corrected **Direct quote** (direct record) and **Recorder interpretation**
in full, optionally pick the original (a scan or photo: `.pdf`, `.docx`, `.png`,
`.jpg` or `.webp`) and give the reason. The participation context stays the
registration's. The corrected version keeps the record's channel, kind and ID,
**Open original** serves the scan of that version, and the earlier versions
stay readable with their own text and recorder. A scan is kept as the record's
original and never extracted; a corrected direct record stays citable evidence.
A deletion request covers every version, scans included. A missing record is
not revised (**A missing record cannot be revised; register a new record**):
register a new record instead, so a later direct record never overwrites what a
missing record said.
An "Only me" record shared directly with members keeps the same presentation
for its recipients: kind, status label, participation context and the quote,
interpretation or missing reason blocks without their markers (a shared image
likewise keeps "Extraction unconfirmed", its reason and its position).

**Online material (S-05).** A document from a web source the deployment allows
is registered from its address: in **Register material** choose **Material
input** → **Online material**. The form says **Online material is fetched from
an allowed source when you preview it and again when you register it. Only you
can see it until you share its stored copy with members you choose. It is never
sent to the AI.** and only then
reads the deployment's sources (no new loading text when the page opens).
**Online source** offers each configured web connection the topic has an active
scope for (below) as `{label} — {boundary}` (**Public web** or
**Connection-internal document**) with **Allowed addresses start with: …**; a
topic with no active scope shows **No online sources are allowed for this
topic. A sharing administrator can allow them.** **Address** must be a full
`http://` or `https://` address of at most 2048 characters whose origin (scheme,
host and port) is exactly one of the source's allowed origins and whose path is
inside one of the topic's scopes; the default port
is normalized and a fragment dropped, while raw control characters (checked
before trimming), a relative address, a user name or password and a query are
refused (**Remove control characters from the address.**, **Enter a full address
starting with https:// or http://.**, **Remove the user name or password from
the address.**, **Remove the query (the part after ?) from the address.**).
**Material title** takes 1–200 characters.

**Preview online material** (**Fetching…**) fetches the document once and
records nothing: **Source**, **Source boundary**, **Address**, **Fetched from**
(only after a redirect), **Collected at** (UTC), **Version: ETag "…"** or
**Version: content digest**, **SHA-256**, **Format: Markdown|Plain text · N
bytes · N characters**, **What will be stored: …** and the text that will be
stored. **Register online material** fetches it again and records it only when
the stored text still has the previewed SHA-256; otherwise **The document
changed since your preview. Preview it again.** (a failed second fetch: **The
document could not be fetched again: {reason}. Preview it again.**). Only
`text/markdown` and `text/plain` (no charset, `utf-8` or `us-ascii`) without a
content encoding are accepted; the stored text is the UTF-8 body without a BOM,
with CRLF/CR as LF, no control characters other than tab and newline, not empty
and at most `web.max_chars` characters. The response bytes are not kept. The
version is the document's ETag (printable ASCII, at most 256 characters) or,
without one, `sha256:<hex>` of the stored text; `Last-Modified` is not used.
On a connection that authenticates (`auth: bearer`) the provider's ETag is never
trusted as the marker: the version is always the content digest.

A fetch that fails shows **Could not fetch: {reason}.** with one of **The source
did not answer in time**, **The document exceeds the size limit**, **The
document is not plain text or Markdown**, **The source denied access**, **The
source has no document at this address**, **The source asked to slow down**,
**The source could not be reached or reported an error** or **The source sent a
response that could not be read**, and offers **Register as unconfirmed**. That
fetches again and records an unconfirmed material (no text, the reason of that
second fetch) only while it still fails; a document that answers now is refused
with **The document can be fetched now. Preview it again before registering.**
An address outside the source's origins, a host that resolves to any address
the connection's network policy blocks, and a redirect leaving the source's
origins all get **This address is not among the allowed online sources.**,
write nothing and cannot be registered as unconfirmed. Every resolved address
is checked and the connection uses only those addresses: loopback,
link-local (including `169.254.169.254`), carrier-grade NAT, multicast and other
special ranges are always blocked, and a `public` network also blocks RFC 1918,
ULA and documentation ranges (a `private` network allows those). Redirects are
followed by hand, each hop checked again, up to `web.max_redirects`; the fetch
uses no proxy, cookies, credentials or compression (`User-Agent:
IdeaPot-connector/1`), and the whole fetch including redirects and the body is
bounded by `web.timeout_ms` and the body by `web.max_bytes` (`Content-Length`
and the received bytes). Logs and spans carry no address, connection, response
status, header or body.

The record shows **Channel: Online material**, the address as **Original
location**, the ETag or digest as **Original version** and the **Online source**
group: **Source** (the connection's label at registration), **Source
boundary**, **Collected at**, **Version kind: ETag** or **Version kind: content
digest** and **Stored copy SHA-256: …** (full digest on hover); an unconfirmed
one shows **Unconfirmed: {reason}** and **Never offered as evidence or AI
context.** instead. **Open material** shows the **Stored copy** as plain text,
not rendered Markdown. Online material is always **Only me**: other members,
their notifications and nonmembers never see it until its registrant shares the
stored copy (below); it is never offered as AI context
(session materials or breadth-and-depth inputs) and has no **Register new
version**. Its registrant may cite a fetched one as claim evidence; an
unconfirmed one is never offered. When a registration's response is lost,
**Outcome unknown: the result could not be confirmed.** appears in the registration form
(the preview and the inputs stay) through live updates and **Reload workbench**; pressing
the same register button again resends the exact request (same command
ID), which returns the original receipt without fetching again.

**Sharing online material.** A fetched, in-scope online material shows **Share**
to its registrant only (an unconfirmed one and one whose connector scope was
revoked show none). The preview is **Review before sharing**
with the copy exactly as the recipient will read it and a **Source boundary**
section: **“{title}” comes from this source boundary: Public web.** or
**Connection-internal document.**, that the members you choose see the stored
copy and its source address but get no access to the original and no later
change at the source, and that sharing inside the topic never allows sending the
material, or anything that cites it, to an AI provider or handing it off outside
the topic. A boundary other than **Public web** adds a warning that IdeaPot
cannot check the recipients' access at the source. **Share** stays disabled
until a recipient is chosen and the **Confirm the copy** box is checked (**I am
giving the members I choose a copy of this material. They do not get access to
its source.**); any change of the items, the recipients or the read preview
unchecks it. The check is the registrant's own confirmation in the browser, not
a recorded fact or an authorization: the server's preview token still decides
whether the share is accepted. A recipient reads **Material shared by
{sharer}** with the stored copy, the source details, a **Source boundary** row
and **This is a stored copy of online material. It does not give you access to
the original, and it is never sent to an AI provider or handed off outside the
topic.** Reading never contacts the source, the material's audience stays
**Only me**, and neither the shared
copy nor a claim, relation, concept, official record or draft that cites it
reaches AI input or an external handoff; an answer or summary that leaves such a
claim out says **{n} record whose source is not sent to the AI** with a **View
withheld record {n}** link. A share that is active cannot be replaced by a newer
version: stop sharing first. An administrator revoking the scope does not stop
existing shares (recipients keep reading the stored copy and the registrant can
**Stop sharing**), but a share previewed before the revoke is refused when
confirmed and no new share is offered for that material.

**Failed fetches and Import again.** A fetch fails with exactly one closed
reason, the same for every connector: **The source did not answer in time**
(`TimedOut`), **The document exceeds the size limit** (`TooLarge`), **The
document is not plain text or Markdown** (`UnsupportedFormat`, including
control characters and hidden bidirectional, zero-width-space and
invisible-separator characters; the joiners real scripts need are kept),
**The source denied access** (401, 403), **The source has no document at this
address** (404, 410), **The source asked to slow down** (429), **The source
could not be reached or reported an error** (5xx, any other non-2xx
non-redirect status, DNS, refused or dropped connections, TLS failures) and
**The source sent a response that could not be read** (invalid UTF-8, empty or
truncated body, a 2xx that is no document, too many redirects);
**The connection is not configured** exists only as an answer (never stored).
The reason is a fixed sentence: provider bodies, headers, status text,
addresses and query strings are never stored, returned, logged or put in a
span. A refused address (outside the allowed origins, a private resolution or
redirect, a redirect carrying a query) is a policy refusal, not a reason, and
records nothing. A failed preview, a **Register online material** whose
re-fetch fails and a failed **Import again** write nothing; only **Register as
unconfirmed** records the reason the server just observed. Unconfirmed material
stays in S-05 (**Unconfirmed: {reason}**, **No stored copy: the import is
unconfirmed.** for its version) and out of evidence, AI context and every
shared derivative. Its registrant can press **Import again** while the current
version is unconfirmed: the stored address is fetched again and a success
records version 2 (**Imported again after an unconfirmed import.**); a failure
answers **Still unconfirmed: {reason}. Nothing was changed.**, and a connection
removed from the configuration answers **The connection is not configured**
without fetching. A lost success response keeps **Outcome unknown: the import
may have been recorded.** and **Retry importing the online material** outside
the rows; the retry replays version 2 without a second fetch. Every fetching
command is admitted by the shared `connector` budget before any network call
and refused at once, never queued: **You already have an import in progress.
Wait for it to finish, then try again.**, **You have started too many imports
recently. Try again shortly.** (starts count in the member's window whatever
their result) or **Too many imports are running right now. Try again
shortly.** These limits are per server process; several instances do not add
up. A replay is never refused by them.

**Refresh from source and Adopt this version.** The registrant of a confirmed
online material whose current version is not unconfirmed, which is not
withdrawn and whose connector scope is not revoked sees **Refresh from source**
(**Checking the source…**). It fetches the stored address once, under the same
source policy, scope, credentials and admission as an import, and compares the
SHA-256 of the normalized text with the one the topic uses. The version marker
(ETag or `sha256:…`) is shown but never compared, so a new ETag or a different
format over the same text is not a change. A refresh says one fixed sentence:
**The source has the version this topic uses. Nothing was changed.**, **A newer
version was found at the source. The topic still uses version {n} until you
adopt it.**, **The newer version found earlier is still the latest. Nothing was
changed.**, **The source no longer gives access to this document. Access loss
was recorded.**, **The source still gives no access. Nothing was changed.** or
**Access to the source was restored.** (followed by the newer-version sentence
when the same fetch found one).

*A newer version is an observation, not a change.* A fetch whose text differs
from the latest recorded state of the source is recorded once, for its
registrant only, and shown in **Newer version at the source**: when it was
found, **Version in use: {marker}**, **Latest at the source: {marker} ·
SHA-256 {prefix}…** and **Show the newer version** (the text as written, never
rendered as Markdown). It is not a change cause: the topic version, the
alignment, claim reviews, evidence candidates and AI context stay byte for byte
as they were, nothing reaches another member's screen, notification or read,
and the same observation found again records nothing. A source that goes back
to the version in use is recorded as well and ends the newer version.

*Adoption is the one step that changes the material.* **Adopt this version**
(**Adopting…**) makes the text the registrant reviewed the next version through
the ordinary revision path: reason **Adopted the newer version found at the
source.**, the observed version marker, nothing fetched again, **Adopted as
version {n}.** Online material is always **Only me**, so the topic context of
other members does not move; the registrant's claims that cite it show **Cited
material revised: v1 → v2 (your Only-me material) — review needed** and their
AI derivatives become stale. A text that is no longer the newest observation or
no observation at all is refused (**A newer version was found since you
reviewed it. Review it before adopting.**, **There is no newer version to
adopt.**), and a material that is shared keeps the revision rule **Stop sharing
this material before revising it**: refresh, loss and restoration stay allowed
while shared, adoption does not.

*Loss and restoration close one reporter's loss.* A refusal or a missing
document (401, 403, 404, 410, after the rotated-secret retry; the statuses are
not told apart) records an access loss reported by the registrant with the
fixed reason **The source denied access or no longer has this document.**; the
material is then unavailable as evidence and context but stays refreshable, and
a refresh that finds the loss already recorded writes nothing. The next
successful fetch records a restoration that closes only the registrant's own
open loss: losses other members reported stay open and the material stays
unavailable. Recipients of a shared copy and the registrant read **Original
location available again (confirmed by {handle} on {time}).**, handles only. A
restoration is not a cause: it undoes no review need the loss created.

*A document removed at its source is withdrawn only by its registrant.* After a
loss the registrant reads **If the document was removed at its source, you can
withdraw this material.** and withdraws it through the ordinary **Withdraw**
form (a reason is required); nothing withdraws it automatically, and afterwards
neither a refresh nor an adoption is offered.

*Results that change nothing.* A timeout, **The source asked to slow down**, a
provider error, an unreadable, oversized or unsupported response, a missing
secret, a connection removed from the configuration and every policy, scope or
admission refusal write no event, content or receipt: **Could not refresh:
{reason}. Nothing was changed.** or the refusal's own sentence. Only the
registrant refreshes or adopts (**Only the member who registered this material
can refresh it.**, **… can adopt a newer version.**); a material the member
cannot see answers the same not-available sentence as for every command. A lost
response keeps **Outcome unknown: the refresh may have been recorded.** with
**Retry refreshing the online material**, or **Outcome unknown: the newer
version may have been adopted.** with **Retry adopting the newer version**,
outside the rows; the adoption's retry sends the digest and version of the
click, whatever a live update or a Reload showed since. A retry of a result
that wrote something replays it without asking the source; one that wrote
nothing has no receipt, so its retry is a new attempt.

The operator configures the sources in a versioned JSON file named by
`IDEAPOT_CONNECTORS_CONFIG` (no secrets): `{"version": 4, "basis": …,
"connections": [{"id", "kind": "web", "label", "boundary": "public_web" |
"connection_internal", "network": "public" | "private", "origins": [...],
"auth": {"scheme": "none"} | {"scheme": "bearer", "secret_file": "<name>"}}]}`.
Unknown keys are refused; ids are unique slugs (`[a-z0-9-]`, at most 40
characters, no leading or trailing `-`), labels have 1–80 characters without
control characters, and each of the at most 32 connections has 1–32 origins
with an `http`/`https` scheme, a domain-name host (no IP literal), the path `/`
only and no user name, query or fragment. Unset or empty means no online
sources; a file that does not parse stops the server at startup without
printing its content. The production `app` service sets none; the e2e profiles
use `config/connectors-e2e.json`.

**Connector scopes (S-12, S-05).** What a topic may import is the connection
allow-list above **intersected with** the topic's own grants: a grant is one
connection, one of its allowed origins and a path prefix (`/` when omitted;
a prefix starts with `/` and has no `%`, `?`, `#`, `\`, whitespace, `.`/`..`
segment or `//`, at most 512 characters). An address is in scope only when its
normalized origin equals the grant's and its path equals the prefix or continues
it at a `/` boundary (`/docs/scoped/` does not allow `/docs/scopedX/`); the
match is case-sensitive, a prefix other than `/` refuses a path that hides a
separator or dot behind `%2F`, `%5C` or `%2E`, and every redirect hop is judged
the same way. A scope never widens what the connection itself allows. Grants
exist only through the trusted CLI, as one ledger stream per topic, never over
the web: `ideapot-cli admin connector-scope grant|revoke --as <handle> --topic
<uuid> --connection <id> --origin <origin> [--path-prefix </prefix/>]
[--command-id <uuid>]` and `admin connector-scope list --as <handle> --topic
<uuid>` (JSON). Only a **designated sharing administrator who is also a member
of the topic** may grant or revoke (`admin sharing admin add` designates one;
topic ownership does not); granting a scope that is active already prints
`connector scope already granted`, a scope the connection's configuration does
not allow is refused before the database is opened, and a topic holds at most 64
active grants. Members read the active scopes read-only in S-12 (**Connector
scopes**, one `{source} — {boundary}: {allowed}` line each, or **No connector
scopes are allowed for this topic.**) and, per source, on the online form;
both follow the topic's live updates. **Revoking** a grant stops new use only:
the materials it allowed keep their recorded versions and existing claim
citations and show **Connector scope revoked** with an explanation, but they
offer no **Import again**, are refused as new citations (**Material whose
connector scope was revoked cannot be cited as evidence**) and stay out of AI
context. A later grant of the same scope closes the mark; a narrower grant does
not (it is not re-bound automatically). A nonmember, and an unknown topic, get `not found` for every request (the
settings, the source list, a preview) and nothing else. Only a member sending
an address the policy does not allow gets **This address is not among the
allowed online sources.** and it does not say why: an address outside every
grant, an unconfigured connection, a connection with no grant and an
out-of-scope redirect are the same answer, with no request to the target and
nothing written. The e2e deployment
seeds `tracer_scope_admin` as such an administrator (its password variable is
`TRACER_SCOPE_ADMIN_PASSWORD`; only `material-deletion.spec.ts` signs in as it, as a topic administrator); the helpers `grantScope`
and `revokeScope` in `e2e/support.ts` admit it to a test's topic as the owner
and run the CLI as it, so no spec changes the shared administrator designations.

Authenticated connections (`auth: bearer`) read an operator-owned secret file
from `IDEAPOT_CONNECTOR_SECRETS_DIR` once per fetch; see
[`docs/connector-credentials.md`](docs/connector-credentials.md) for the
configuration, rotation, revocation and diagnosis (`ideapot-cli connectors check`).

`attachments.spec.ts` covers the corrupt (header-only) PDF as unconfirmed,
download, both channels' size and signature errors, the 404 for a member who
cannot see the material and the composer exclusion; the checked-in text
fixtures `e2e/fixtures/extraction-text.pdf`, `extraction-revised.pdf` and
`extraction-text.docx` as extracted, cited and attachable to an AI summary, plus
a PDF revision that is re-extracted while version 1's original still opens; and
a PNG registered with its interpretation and position (unconfirmed, downloaded
byte-for-byte as `.png`, absent from claim evidence and AI material), the
missing-interpretation, signature, size and `.gif`/`.svg` refusals, and a JPEG
revision while version 1's image still opens and a PDF is refused —
on both the PostgreSQL and Turso e2e profiles. It reads the size limits
from `../config/input-budget.json` relative to `e2e/`: compose mounts `./config`
read-only at `/config` in the Playwright services, and a native run from `e2e/`
resolves the repository's `config/` directly.

`offline-records.spec.ts` registers a direct record with a quote,
interpretation, participation context and known date (recorder, known time and
the separate quote and interpretation in S-05, offered and cited as claim
evidence), a recorder explanation and a missing record without a date
(**Unknown**, their status labels and text, absent from claim evidence and AI
material), and checks that a blank participation context is refused inline
without a commit.

`online-material.spec.ts` (4 tests) fetches only from the compose
`connector-fake` service (test-kit binary `ideapot-connector-fake` in the
`test-kit-runtime` image, internal network only, also reachable as
`public-web.connector-fake.test`): documents on port 8090 (the allowed origins
of `config/connectors-e2e.json`) and a control API on 8091 that only Playwright
uses (`CONNECTOR_FAKE_CONTROL_URL`, default `http://connector-fake:8091`) to
serve each test's documents under unique paths and count their requests. It
starts from `e2e/fixtures/connector-web.json`. The spec covers a preview and
registration whose SHA-256 matches an independently computed digest of the
normalized fixture text, shown to the registrant only with no notification,
response or DOM trace for the other member or a nonmember; refusals of origins
outside the source, a private resolution under the `public` network, redirects
outside the source or to the metadata address, query and user name addresses
and a nonmember's preview, with no request to the refused targets and no write;
403, oversized, slow and `text/html` failures, an unconfirmed registration kept
out of claim evidence and AI materials, and refusals after a change or a
recovery; and a lost registration response recovered with the byte-identical
request after live updates and Reload. It needs the compose profiles; a native
Playwright run outside compose has no fake source.

**Git documents (S-05).** **Register a material** also offers **Git document**:
a member previews and registers one Markdown (`.md`, `.markdown`) or text
(`.txt`) file of a repository the operator listed and a sharing administrator
allowed for the topic, as a **Connection-internal document** that only the
registrant can see until it is shared. The operator's connection file (version
4) gets a `git` connection beside the `web` ones: `id`, `kind`, `label`,
`network`, `api_base` (`http`/`https`, a domain name, no user name, query or
fragment, a path that is empty or like `/api/v3` without a trailing `/`),
`repositories` (1–64 `owner/name`) and `auth` (see
[`docs/connector-credentials.md`](docs/connector-credentials.md)); `boundary`
and `origins` are not accepted. A sharing administrator allows a repository,
and optionally a path prefix, with `ideapot-cli admin connector-scope grant
--as <handle> --topic <uuid> --connection <id> --repository owner/name
[--path-prefix /docs/]` (`revoke` takes the same arguments, `--origin` is for
web connections and excludes `--repository`).

The member chooses the source, the repository, the path and a reference: a
branch, a tag or a full commit SHA (40 or 64 hexadecimal characters). The
preview resolves the reference to a commit (`commits/heads/{branch}`,
`commits/tags/{tag}` or `commits/{sha}`) and reads the file at that commit
(`contents/{path}?ref={sha}`); that **Pinned commit** is the reviewed version,
kept as the material's original version, with the repository and path as its
original location. A branch is the **Tracking** reference; a tag or a commit is
**Not tracked**. Registering reads again and refuses with **The document
changed since your preview. Preview it again.** when the reference now names
another commit or the text differs. A path outside the topic's grants, an
encoded or malformed path, a repository that is not listed or not granted and a
connection that is not a Git one get one fixed sentence before any request.

A path whose answer reports a symbolic link, a submodule or a directory as its
type, a Git LFS pointer, a file larger than
`git.max_bytes`, a path whose extension is not text, a repository that denies
the connection and a host failure each show one reason; the member may keep
the path as an unconfirmed material, which is never offered as evidence or AI
context and can be imported again. Redirects are not followed and a renamed
repository is fixed in the configuration. The size, character and time limits
are the `git` section of `config/input-budget.json`.

**Versions of a Git document (S-05).** Only a document registered at a **branch**
is tracked; a tag or a commit names a fixed revision, shows no **Refresh from
source**, and a refresh sent anyway is refused (**This document is pinned to a
fixed revision and is not tracked.**) before any request. The registrant's
**Refresh from source** is one tracking read pinned to the branch head `H`: the
head (`commits/heads/{branch}`), the newest commit `L` reachable from `H` that
changed the path (`commits?sha=H&path=…&per_page=1`), whether the reviewed commit
is `H` or an ancestor (`compare/{reviewed}...{H}`, skipped when it is `H`) and the
document at `L` (`contents/{path}?ref=L`), at most four requests under the one
`git.timeout_ms`. **Latest at the source** is `L`, so a commit that changed only
other files makes nothing newer, and a commit that touched the path without
changing the normalized text (line endings only, a revert) is no change: sameness
is the SHA-256 of the stored text, never a commit or blob id. A newer `L` is
recorded once, for its registrant only, as an observation shown with **Reviewed
version: commit …** and **Latest at the source: commit …** and **Only commits that
changed this document count as newer.**; the topic does not move. The reviewed
commit moves only when the registrant adopts the latest version
(**Adopt this version**, from the stored text, nothing fetched again).

The reviewed commit leaving the branch (a force push, or a commit the host no
longer has) is shown to the registrant as **Reviewed version unavailable at the
source** with **The tracked branch still has the same text.** when nothing newer
exists. It is not an access loss: the stored copy, the version in use, its
citations and its use as evidence stay, and the latest version can still be
adopted, which is the way back. The state is recorded as a fact of its own
(`reviewed_unavailable`, `still_reviewed_unavailable`, `reviewed_available` are
the refresh outcomes), so repeating a refresh records nothing. Only a compare
answer of 404, 422, `behind` or `diverged` means "not on the branch"; any other
status, a 5xx, a timeout or an unreadable answer leaves the state as it was.
A deleted, moved or renamed document, a deleted branch and a denied repository
are the registrant's access loss with the fixed reason; renames are not followed
and the new path is never looked up or shown (**If the document was moved or
renamed, register it again from its new path.**), and the next success is a
restoration. The fake host's path history follows every parent of a merge, as
GitHub's does; the real host's behaviour is a deferred compatibility check.

**Difference view (S-05).** With a newer version waiting, the registrant of a web
or Git document can press **Compare with the newer version** (**Comparing…**). The
server reads the two stored texts (each verified against the SHA-256 the ledger
recorded; the source is not asked and nothing is written) and answers
`online_version_diff` with both versions' digests and line counts (a Git side
also its commit) and the rows of a line diff computed by a hand-written Myers
algorithm over `text.split('\n')`. Rows are **unchanged**, **changed** (a removed
line paired with the added one that replaces it), **removed** or **added**, with
each side's line numbers, and a stretch of unchanged lines longer than twice
`version_diff.context_lines` (once at either end) folds into **{n} unchanged
lines**. The panel (**Comparison with the newer version**, a table named
**Reviewed and latest versions side by side**) draws every line as a text node
in its own bidirectional isolate with the row's state as a word, not by colour
alone, and takes the focus when it opens; **Close the comparison** returns the
focus to its button. A text over `version_diff.max_lines` lines or a middle that
changes more than `version_diff.max_changed_lines` lines gets no rows, only
**These versions are too long to compare line by line ({max} lines each at
most). Use Show the newer version to read it in full.** or **These versions
differ in more than {max} lines, too many to compare line by line. Use Show the
newer version to read it in full.** (`config/input-budget.json` version 5,
`version_diff`: 5000, 1000 and 3 in the fixture). The panel is read on demand
only; when the newer version listed on the page changes it drops its rows for
**A newer version was found since this comparison. Compare again.** (or **There
is no newer version to compare.**), a failed read says **The comparison could
not be loaded. Try again.**, and nothing of it touches the retained request of an
adoption. Only the registrant can ask (**Only the member who registered this
material can compare its versions.**); anyone outside the topic gets `not found`.

The adapter rejects an answer whose `path` is not the requested one, whose type
is not a file, or whose shape is not the supported one (a missing size, an
encoding other than base64, a malformed object id); such an answer is never decoded, stored or shown. It
cannot detect a host that follows a symbolic link inside the repository and
answers the requested path with `type: file` and the target's bytes. Before
relying on a path-prefix grant, an operator must verify that the host reports
such a link with the type `symlink` (or with the target's path); against a host
that does not, a grant on `/docs/` does not keep a link in `/docs/` from reading
a file outside it.

Compatibility with a real GitHub or GitHub Enterprise Server host is not
verified: the unit, adapter and e2e tests run against the fake Git host that the
`connector-fake` service also serves (`git.connector-fake.test`, port 8092, from
`e2e/fixtures/connector-git.json`, with its control routes on 8091 under
`/__control/git/{owner}/{name}`). `e2e/global-setup.ts` installs a baseline
`fake-git-token` so `ideapot-cli connectors check` reports the Git connection
whichever spec runs first; `connector-git.spec.ts` replaces it with a random
token of its own and only adds tokens to the fake repositories.

**Slack conversations (S-05).** **Register a material** also offers **Slack
conversation**: a member previews and registers one thread or one time window
of a channel a sharing administrator allowed for the topic. The operator's
connection file (version 4) gets a `slack` connection beside the `web` and
`git` ones: `id`, `kind`, `label`, `network`, `api_origin` (an origin with a
domain name; the real service is `https://slack.com`), `workspace_url` (an
`https` origin used only to write permalinks as text, never fetched) and `auth`,
which must be `bearer` (see [`docs/connector-credentials.md`](docs/connector-credentials.md)
for the bot token, its scopes `channels:read`, `groups:read`,
`channels:history`, `groups:history` and `users:read`, and inviting the bot to
each channel). A sharing administrator allows a channel with `ideapot-cli admin
connector-scope grant --as <handle> --topic <uuid> --connection <id> --channel
C0123ABCD` (`revoke` takes the same arguments; `--channel` excludes `--origin`
and `--repository`, and a direct-message ID such as `D0123ABCD` is refused with
**Direct messages cannot be allowed.**).

The member chooses the source and the channel (`Channel {id}`) and then **One
thread** (the link to its first message, or its timestamp) or **A time window**
(**From** and **To** in UTC as `YYYY-MM-DD HH:MM`, at most
`conversation.max_window_days` days, not in the future). A thread is its first
message and every reply; a window is the channel's top-level messages only, and
a message that has replies says how many were left out. The preview reads the
channel once (`conversations.info`), then the thread or the history, then each
speaker's display name once, and shows the channel name, **Source boundary:
Public channel** or **Private channel** as the bot observed it when it read,
the scope, the counts, the SHA-256 and the text exactly as it will be stored.
The bot must be a member of the channel even when the channel is public, and a
direct message or group direct message is a closed refusal that cannot be kept
as unconfirmed. More messages, characters, requests or bytes than the
`conversation` budget allows are refused, never cut. Registering reads again and
refuses with **The conversation changed since your preview. Preview it
again.** when the text differs. A channel without a grant, another topic's
grant, a direct-message ID and a connection that is not Slack get one fixed
sentence before any request.

What is stored is the scope, the source, the collection time and the text copy
with each speaker's display name, the message's UTC minute, its permalink
(built from `workspace_url`, shown as text), the edited mark and the counts of
files, replies left out and system messages left out. Slack member IDs, bot
IDs, e-mail addresses, reactions, file contents and cursors are neither stored
nor shown. An unconfirmed registration (the workspace could not be read) is
recorded with the assumed boundary **Private channel (assumed: the source could
not be read)** and is never offered as evidence or AI context; the first
successful **Import again** records the observed boundary.

**Agreement in a message is not team agreement.** The preview and the material
always say so: messages that agree, and reactions, never become claims,
stances, decision agreement or alignment, no code reads them for agreement and
IdeaPot never asks the AI to look for it. A conversation commit can only hold
material events, and the text is never sent to the AI or shared externally.
Record your own position in the topic. The registrant can share the stored
copy as any online material (both the sender's preview and the recipient's
copy show the **Public channel** or **Private channel** label, what the copy
covers and the statement above, with the non-public warning for either kind of
channel).

**Refresh from source** reads the same scope again: an edited or new reply, a
deleted reply or a changed display or channel name is a newer version the
registrant may adopt (**Adopt this version**); a thread's first message that
was deleted with no replies left is an access loss recorded once (as is a bot
removed from the channel), while a first message deleted but still holding
replies stays as a tombstone, observed as a newer version; a
channel that moved between public and private records nothing and says **The
channel changed between public and private at the source. Nothing was changed.
Register the conversation again to record the new boundary.** The fetch
budgets are the `conversation` section of `config/input-budget.json` (version
5; 200 messages, 7 days, 200 000 characters, 1 MiB per answer, 5 000 ms and 24
requests in the fixture); the real values are chosen before a pilot.

Compatibility with the real Slack service is not verified: the unit, adapter and
e2e tests run against the fake Slack workspace that the `connector-fake`
service also serves (`slack.connector-fake.test`, port 8093, from
`e2e/fixtures/connector-slack.json`, with its control routes on 8091 under
`/__control/slack`). `e2e/global-setup.ts` installs a baseline `fake-slack-token`
so `ideapot-cli connectors check` reports the Slack connection whichever spec
runs first; `connector-slack.spec.ts` installs a random token of its own and
only adds tokens to the fake workspace. A smoke test against a real workspace
is a deferred check.

**Connector attention items.** A connector material (online document, Git
document or Slack conversation) can put one item on the attention lists of the
home and of the topic, in the category **Changes that affect you** (so a
viewer's delivery setting for that category applies). They are derived on
every read from the recorded facts, never stored, and one material has at most
one item, chosen by priority: the connector scope was revoked; the source
stopped giving access; the import is unconfirmed; a newer version was found at
the source; the reviewed Git commit is no longer on the tracked branch (when a
newer version is found as well, the newer-version item says so in a second
sentence). The registrant sees all five; a member the stored copy is currently
shared with sees only the access-loss and scope-revoke items, in sentences
written for them; an access-loss item tells them the stored copy is unavailable as
evidence until access is restored, without a version number; no other member sees anything, and the lists, counts and
streams of those members are the same with or without the material. An item
ends when the fact ends (adoption, a restored source, a successful **Import
again**, the scope allowed again, the material withdrawn or the share stopped).
It carries a fixed sentence and a version number only (never the title, the
location, the provider, a version marker, a failure reason or an identifier)
and one link, **Open the material**, to the material's record in the evidence
area. A refresh or import that failed, a source that could not answer and a
Slack channel that moved between public and private record nothing and so
create no item. The items follow the existing material and topic updates, and
nothing is sent outside the product.

**Material forms (S-05).** **Register a material** (beside the **Materials**
heading) and, in each source-record, **Register a new version**, **Withdraw
this material** and **Report the original location unavailable** open their
form in place, on the shared form conventions: every problem at once in field
order with the focus on the first, nothing uploaded or sent while there is one,
a chosen original uploaded once after the checks and before the request, and the
draft, the chosen file, the retained request and the tasks they wait for (reading
the file, fetching an online preview) kept by the topic frame through a
move to another area; a file the browser refuses is the file field's problem at
once. The permission panel explains the audience of a shared material without the
recipients' names (the meta line says it as the server did), and the one import-again confirmation
is drawn once for the page, whichever material it was for. A confirmed request closes the form, says **Material
registered.**, **New version registered.**, **Material withdrawn.**,
**Original location reported unavailable.** or **Online material registered.**
beside its button and moves the focus to the material; a withdrawal or report
whose answer was lost stays offered, with its form, until the same request
confirms it. Each source-record names its state (**Available**,
**Withdrawn**, **Original location unavailable** or **Unconfirmed**) apart from
the original and its extraction or interpretation, lists the claims that cite it
and shows who can open it and what it is used for.

Registrants can use **Register new version** on their **Topic members**
materials (never on offline records) with a non-empty UTF-8 `.md` file and **Reason for new version**; a
PDF, DOCX or image material takes a new original of the same channel only
(**Material file** accepts `.pdf`, `.docx` or `.png`/`.jpg`/`.jpeg`/`.webp`
accordingly), uploaded (and, for PDF and DOCX, extracted) as above; a new image version also takes a
new **Interpretation** and **Position in image**.
Titles and original source metadata remain unchanged. **Version history**
retains each version's contributor, time and reason (and, for originals, its
extraction state and **Open original version k**); **Open version k** reads
that authorized historical body. Open current bodies follow material updates.
Conflicts retain the file and reason; the form's **Read again** (or the header's)
keeps them and pins the draft to the current version for comparison
before resubmitting. Outcome-unknown retries reuse the original request.
Claims retain their cited versions and show **Not current** when readable
evidence changes. Reviewing a claim starts its readable citations at the current
material versions; its verification state is not automatically changed.
The default **Exploration view** shows the authorized records. **Official
view** reads the topic's official content from the server
(`read_official_content_reflected`): before any officialization it shows **No
official content yet**; afterwards it shows the current official version with
its decision wording and topic versions, wording, conditions, uncertainty,
agreeing members, who officialized it and when, the line **Officializing is not
verification.**, past official versions, and the topic's unresolved objections,
disputes and conditional claims with links back to the exploration view.
When the officialized wording has linked premises, the current official version
lists them (**Premises**, state and claim) and, after a premise change at a
later topic version, states **Premise changed — review needed. A premise of this
official content changed after it was officialized at Topic v…** with each
change; the official content itself is unchanged. Past official versions list
their premises in one line. Without premises nothing new is shown.
Under the link to S-08, **Client review: …** says whether the current official
version was relayed to the client as recorded on S-11 (see below): **has not
been relayed to the client** (naming the last relay of an earlier official
version), **relayed to the client on … (relay …)** (with **as under
reconsideration …** when relayed so), or **was relayed to the client on …
(relay …), before reconsideration … opened**, always ending **— no client
response recorded. Internal agreement and client acceptance are separate.** A
relay is never the client's acceptance, and the official view refreshes on
`client_relay` notifications (batched for 300 ms) while it is open.
When the client's explicit response to a result relay is recorded on S-11, the
same line says what the client said about the current official version: **Client
review: the client accepted official version … (response … to relay …, said on
… UTC).** (or **accepted … with conditions …** with **The conditions are in the
client relay.**, **did not accept …**, **requested changes to …**), with
**Official version … has been under reconsideration since Topic v… (reconsideration
…).** while it is, still ending with **Internal agreement and client acceptance
are separate.** (`data-client-review` is the outcome). The line is a paragraph of
its own: the official heading, the S-08 status line and the topic version stay
as they were, and a recorded acceptance neither closes a reconsideration nor
changes the team's agreement or the official content. After the decision is
officialized again, a response to a past official version never moves to the new
one: the line keeps the current version's relay sentence and adds **Client
accepted past official version … (response …, said on … UTC) — the current
official version … has not been reviewed by the client.**
(`data-past-client-review` is that response's outcome). The read
(`latest_client_review`: response, result relay, official version, outcome, day
and the relay's currency) is absent until a response is recorded; silence,
agreement, officialization and relays never produce one.
Agreeing members and the officializing member appear by handle, or as **a former
member** once removed. Every current topic member sees the same official
content; a nonmember gets the same `not found` as an unknown topic. Switching
views does not write or publish anything. Material bodies are
requested only when opened and are authorized again on the server. Other
people's private materials disclose neither metadata nor identifiers; only
visible claims citing those materials contribute an inaccessible-evidence
count. Failed submissions retain inputs, and retrying an unchanged action
reuses its command ID. Purpose revisions, invariant revisions, and claim reviews
send the version displayed to the editor. If another member replaced that value,
the command fails without writing; inputs remain available while you reload to
compare versions. Adding a relation does not advance a claim's review version.
Reviews can supply a new confirmation condition, with earlier conditions retained
in review history. Switching to the official view only hides exploration content,
so drafts, selected evidence, file previews, and retry command IDs survive.
Revision forms prefill current purpose/invariant values. Untouched forms follow
refreshed values and review citations; once edited, their drafts stay intact.
Successful material registration clears the selected file and Markdown preview.
Review forms preselect readable current citations and explain that unchecking
removes them; existing inaccessible citations are retained without disclosing
their identity. Summary judgments retain their own conditions and if-premise
qualifiers, and judgments, premises, key evidence, uncertainties, and both
endpoints of disputes retain valid scope.
An unavailable server or lost response reports **Outcome unknown**, retaining
the same request for retry rather than claiming the write was not committed.
Client-statement citation replacements and removals keep the draft's original
citation baseline alongside its version: live reflection and **Reload workbench**
cannot change an unknown review's retained request. Confirming it returns the
original receipt without adding another review.

The impact area (S-09) has an **Executions** section after the impact review
(`section#impact-executions`; never on the overview, in S-08 or the official
view): related members register work the team does on the current official
version (**Register an execution**, `register_execution`) with a name,
description, a related member as assignee and whether it can be reversed;
**Unclassified** executions are treated as irreversible. Related members and the
assignee record progress and completion (**Add a progress note**, **Record the
completion**, `record_execution_progress`). The topic owner and every current
related member are the required judges; each states **Maintain**, **Restrict**,
**Stop** or **Resume** with a reason, risk and conditions (required except for
Stop) and a review condition (**State your judgment**,
`state_execution_judgment`). The four forms follow the S-09 form conventions
below. A judgment holds only
when every required judge states the same judgment in the round; otherwise it is
pending with its reason, and silence or a member's removal never counts as a
judgment. A held Stop refuses progress and completion until every required judge
states Resume. Execution states are worded apart from agreement and official
content. Every current member reads the same executions, judges and reasons by
handle (`read_executions_reflected`), removed people appear as **a former
member**, and a nonmember gets the same `not found` as an unknown topic.

When a recorded change opens a reconsideration of an official version, the same
commit records a judgment request on every uncompleted execution linked to that
official version (executions of other official versions, completed executions
and other topics are untouched); an execution registered on that official
version while the reconsideration is open gets its request in its registration
commit. The request closes the execution's current judgment round, so earlier
statements no longer count. An irreversible or unclassified execution becomes
**Halted pending judgment**: progress and completion are refused, and only
**Stop** or **Resume** can be stated. A reversible execution keeps its state and
may continue, but **Judgment needed** asks every required judge for a judgment
with its risk and conditions. The request line (`#execution-<n>-request`) names
the topic version, official version and reconsideration, and says when the
reconsideration is closed. A request ends only when every required judge states
the same judgment in the new round (a joint Resume allows progress again; a
joint Stop keeps the execution stopped); closing the reconsideration by
officializing again or by every related member's no-change confirmation, a
member change, silence or time never lifts it, and a further cause while the
reconsideration is open adds no request. Every required judge who has not stated
in the new round gets an attention item (**Changes that affect you**) with
**Open execution** (to `/topics/<topic-uuid>/impact#execution-<n>`) and **Review
the impact **; it ends when they state.
The read carries `judgment_request` only while a request is open.

`topic-workbench.spec.ts` seeds an isolated pair of topics and uses separate
owner/member browser contexts to cover the workbench, all four verification
states, directed relations, review history, response-loss retry, explicit
audience/file validation, and private metadata exclusion from HTML,
accessibility snapshots, and the page title. It runs in the same Compose e2e
profile described above. To select it against a hydrated native test-kit server:

```bash
PLAYWRIGHT_BASE_URL=http://127.0.0.1:8080 \
  IDEAPOT_CLI="$PWD/target/debug/ideapot-cli" \
  TRACER_OWNER_PASSWORD="$TRACER_OWNER_PASSWORD" \
  TRACER_OBSERVER_PASSWORD="$TRACER_OBSERVER_PASSWORD" \
  npx --prefix e2e playwright test --config=e2e/playwright.config.ts e2e/topic-workbench.spec.ts
```

The server boundary regression is
`cargo test -p ideapot-server --features server --test topic_workbench_access`.
The full configured Playwright run also includes `tracer`, `ai-session`, and
`access-boundary`; keep these regressions in the final verification run.

`private-revision.spec.ts` covers unshared Only-me material revision, the
registrant-only claim review line and S-05 version history, unchanged member
workbench DTOs/cards/topic versions/live notifications, refusal while directly
shared, successful revision after stopping sharing, and isolation of another topic.

S-06 claim cards keep **Objections** separate from directed **Disputes** relations.
**Raise objection** identifies the claim version and optional current citation
target before submission, and explicitly states the **Topic members** audience:
the objection reason is visible to members even if its citation is private.
**Maintain objection** records only the member's explicit action and optional
known reason. **Resolve objection** records Accepted, Unresolved or Rejected;
an absent reason is displayed as **No reason recorded**, not an inferred motive.
Acceptance requires at least one currently citable evidence item visible to every
topic member and a review result. It corrects the claim's state/evidence/condition,
not its body, and links **Corrected after objection: previous state → state** to
the preserved review history. A correction advances the topic context and marks
AI derivatives using the old claim as **Claim corrected after an objection**;
regenerated derivatives using the current claim remain fresh. Rejection,
unresolved resolutions and position maintenance do not correct the claim or
advance the topic. A hidden citation exposes only an independent-review limit
count, never its ID or title. `objection.spec.ts` exercises these member-facing
flows and isolation of an unrelated topic.


### S-07 understanding and stance

The **Understanding and stance** section follows the topic workbench. Members
add key questions visible to every current topic member; every question is
required. Understanding checks record the displayed **Topic vN** with answers
and a required reason. The domain records **Aligned** only when every question
has a non-empty answer and no answer is marked **I don't understand this
question**. Otherwise the check is **Not aligned yet** at its version (**Not
aligned yet at Topic vN: K key question(s) unanswered or marked as not
understood.**), with unresolved questions shown.
No check can be recorded before a shared key question or a current private key
question exists.

The screen opens on a **Members' understanding, stance and statements** table (the alignment-record): one row for each related member of the decision (and your own row when you are not one) and three columns that are three records of their own: understanding alignment, personal stance and the statement on the decision. Each cell is a named state with a symbol (for example **Aligned at Topic v3**, **Not aligned yet at Topic v3**, **Not shared with you**, **No stance recorded**, **No stance shared with you**, **Not stated**); the symbol is drawn by the stylesheet and every state has the same colour, so colour carries nothing. Another member's alignment is never readable: their cell says so and the table counts those members once below it, as a limit of confirmation, not as missing understanding. The stance column shows your own latest stance (a private one included) and, for others, only the latest stance shared with you. **Who can see what** (a permission-panel) says who sees key questions, your checks and private questions, your stances and the statements on a decision. **Add a key question**, **Check your understanding** and **Record your stance** open from their buttons on the shared form conventions: every problem is shown at once, a confirmed record closes the form with its own sentence (**Key question added.**, **Understanding check recorded.**, **Stance recorded.**) beside the button and moves the focus to the new record, and **Check your understanding** says why it cannot be used (**Add a key question before checking understanding.**) while there is nothing to check against. The Visibility selection follows the sharing default until you choose, and the form's own permission-panel shows the default and what your choice lets others see. Drafts and the unconfirmed request of each form live in the topic frame, so they survive a move to another screen, a closed form and a failed read. The understanding and agreement reads are made once for all five screens: the header says **Updating…** or **Not current: updates could not be loaded. Your current view has been kept.**, and **Read again** reads the topic, the workbench, the understanding and the agreement again (and the concepts, once the concepts screen has been opened).

Checks, answers, reasons, identifiers, and even their existence are visible only
to their author while that author remains a topic member. An understanding
check is not agreement with any decision. **Support**, **Oppose**, and
**Undecided** stances are independent records: explicitly choose Position and
Visibility (**Only me** or **Topic members**) and supply a reason. There is no
default visibility. Current personal stance and collapsed history preserve old
records; other members see only shared stances, with author handle, UTC time,
reason, and topic version, never a claim that these are that author's current
stance.
Required-field errors are shown all at once with accessible descriptions on the offending controls (**Not submitted: N fields need attention.**), the first one takes the focus, and each clears as its field is edited.

Failed submissions preserve inputs. A changed topic version rejects a stale
check or stance without writing; the header **Read again** lets you compare
the new questions while retaining answers. A later transport failure does not
clear an unresolved version conflict. **Outcome unknown** retries reuse the same
command ID and request, subject to a fresh membership check before receipt
recovery. Transient understanding-read failures retain the last authorized view
and drafts. An old check says which topic version it recorded and which version
is now current. A material revision makes earlier-version checks non-current,
preserving their private answers and reasons. Checks recorded at the immediately
preceding topic version and visible in the revision's snapshot also receive an
explicit invalidation cause. A concurrent check committed after that snapshot
can be non-current without a cause event; it still cannot authorize current-version
agreement. Only the check's author sees the authorized material title, version
transition, revision reason and instruction to re-check at the current topic
version. Other topics and stances are unchanged.
Topic and permission-filtered understanding notifications refresh S-07 through
the reflected-read cursor contract, without exposing private record activity.

**Private key questions.** Questions you add from your own breadth and depth
check (see [Breadth and depth check](#breadth-and-depth-check)) appear as **Your
private key questions** right after the note that an understanding check is not
agreement. Only you can see them, your answers and marks, and that you have them:
other members' S-07 reads, pages, notifications and server-function answers are
the same as if you had none. The set is bound to the topic version it was added
for and shows each question (marked **Edited by you from an AI proposal** or
**Generated content (not verified)**) with the AI's possible misunderstandings. While it is
current, **Check understanding** adds a **Your private key questions (only you
can see these)** group: an answer for each question and, for each possible
misunderstanding, an explicit **I understand** or **I disagree or have an
objection** with no default choice. **Aligned** then also requires every private
question answered and every point marked. Disagreeing never holds alignment and
stays in your private check; it raises no objection and records no stance. The
AI never answers, marks or records anything here, and factual uncertainty is never
a point to mark. A check with only private questions is allowed. A new topic
version supersedes the set (add it again from the same check without spending a
question); a source check whose evidence changed makes it out of date; a source
you can no longer access (withdrawn, access lost, sharing stopped) removes the
question and point text everywhere, including earlier checks, which show
**Question no longer available** and keep your answers. None of these sets are
required. Adding a set never holds an existing **Aligned** check, which still
authorizes **Agree** at its version; S-07 asks you to check again. There is no
command to delete a set or to add your own questions yet (see deferred work).
Members without a set record exactly what they did before.

`alignment-stance.spec.ts` is a configured Playwright specification.
It uses isolated CLI-seeded topics and two browser contexts to cover held and
aligned checks, unclear meaning, independent shared/private stances, live
refresh, historical versions, and HTML/accessibility/title/DTO privacy. It also
covers response-loss retries across live question additions, draft retention
during failed understanding reads, and successful stale-draft recovery after a
conflict followed by a transport failure. `alignment-consensus.spec.ts` covers the
member table (understanding, stance and statement as separate named states, the
limit of confirmation for other members' alignment with a non-disclosure control,
state symbols without colour), the five forms' batch validation, first-error focus
and landing on the new record, a lost response kept across a move to another screen
and a read again with the same request confirmed once, and the overview's own-state
lines.
Run it with the same server, CLI, database, cursor key, and tracer passwords
as the existing browser specifications:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/alignment-stance.spec.ts --repeat-each=3
```

### S-08 decision and consensus

The decision screen (the consensus-panel) follows S-07. Current related members
can propose one decision per topic, revise its versioned wording with a required
revision reason, and explicitly state **Agree**, **Dissent**, or **Hold**.
Wording is required; conditions and known uncertainty are optional. Every
statement requires a reason and an explicit reason visibility choice:
**Only me** or **Related members of this decision**. No choice is preselected: choosing explicitly is required.
Only the author sees private reasons; shared reasons are readable only by
current related members. Other topic members still see statements and versions,
but see **Reason not shared.** instead of protected reasons. Understanding
checks remain private and are never inferred to mean agreement.
Incomplete wording and statements show every problem at once, in field order, with a summary (**Not submitted: N fields need attention.**), accessibly linked field errors that clear on editing, and the focus on the first one. The proposal, the revision and the statement open from **Propose a decision wording**, **Revise the wording** and **Record your statement** on the shared form conventions: a confirmed record closes the form with its own sentence (**Decision wording proposed.**, **New wording version recorded.**, **Statement recorded.**) beside the button and moves the focus to the new wording (`#decision-wording`) or to your own row of the table; such a sentence goes once the topic version passes the one of the read your record landed in (another member's change), and stays when your own record raised the version; drafts and the unconfirmed request of each form live in the topic frame and survive a move to another screen, a closed form and a failed read.

The decision area leads with the decision itself: a context change's banner
when there is one, an open reconsideration and the no-change confirmation, then
the wording with its conditions, uncertainty, premises, author and revision
reason, **Record your statement**, the member table with its tally,
**Officialization**, the wording's changes, earlier versions, AI wording
suggestions and **Revise the wording**, and the statement history. The area's
**Current context** follows on the same screen, never folded, and then
**Evidence on this topic** (the understanding area keeps its summary first).

**AI wording suggestions (private)** appears here only after a decision exists.
Only a current related member with their own already-open private AI session can
explicitly request one; it is never requested automatically. Each request uses one
question and approved processing of the saved wording, conditions, uncertainty and
linked premises. Suggestions are labelled **AI generated (not agreement)** and
visible only to the requester, never in the Q&A list, sharing, summaries, reuse,
official content or another member's notifications. Changed wording/topic versions
and existing evidence-stale reasons make a suggestion historical and remove its
use button. **Use suggestion … in the refinement editor** only fills the 5.5
editor, with confirmation before replacing unsaved changes; it does not save an
adoption record or create a version, statement or agreement. The person edits it,
enters their own reason and submits a human-authored new wording version, preserving
its premises and requiring every related member to state again. The request for a
suggestion has no input, so there is no batch validation to show: what it leaves
is the topic frame's, so a request whose outcome could not be confirmed
(**The outcome of your suggestion request is unknown…**, with **Request again to
confirm**, which sends the same request once) stays through a move to another
screen, and the new suggestion takes the focus on its heading when it is drawn.

Agree requires the author's latest understanding check to be **Aligned** at
the current topic version. Consensus requires at least two related members
and explicit Agree statements from every current related member on the current
wording and topic versions. Silence, ownership, and historical statements do not count.
The server supplies the tally and blocking reason; the browser does not decide
consensus. **Preview official content** exposes its blocking explanation
accessibly and opens a nonmodal preview only at consensus. The preview includes
wording, conditions, uncertainty, topic version, and agreeing members; it does
not formalize anything.

The statement form says this before anything is sent: while your understanding
check is not **Aligned** at the current topic version, **Statement on this
decision** is described by **Agree needs your aligned understanding check at
Topic vN. Dissent and Hold do not.** (with no key question to check against:
**Agree needs an aligned understanding check at Topic vN, and this topic has no
key question to check against yet.**), and one link under it, **Check your
understanding at Topic vN** (or **Add a key question**), opens that form in the
understanding area with the focus on its first field while the statement draft
stays open with its inputs. With **Agree** chosen the submit button stays
focusable, shows the same reason beside it and sends nothing; **Dissent** and
**Hold** are never held. The form only forecasts the server's rule: the server
remains the authority and still refuses an Agree without an aligned check.

Revision drafts start with the current wording, conditions, and uncertainty;
untouched drafts follow live updates, while active edits are retained. Clearing
an optional field explicitly removes it from the next version. Revisions preserve
earlier wording and statement history while starting the new wording's tally
with no statements. Stale topic or wording versions reject writes without
discarding drafts; the header **Read again** allows comparison, keeps the losing
draft and pins it to the current versions at the next edit, and turns a losing
first-proposal draft into a revision (when the read now holds a decision and the
revision form is untouched) without losing its inputs.
Outcome-unknown retries reuse the same request and command ID. Topic,
understanding, and agreement notifications refresh the authorized reflected
read without navigation. A material revision advances topic context, and the
decision area then leads with **Changed at Topic vN: re-check before you
state**, its authorized change reasons, the scope to re-check, **Re-check now**
and **Review the impact**. **Re-check now** opens the understanding check in the
understanding area (or **Add a key question** when there is nothing to check)
while your understanding is not aligned at that version, and otherwise opens
your statement form with the focus on its first field. The header keeps **Up to
date** with the same **Topic vN**; its **Not current** line only says that a
read failed.
Earlier statements remain in history but do not count until members align and
state again at the current topic version. An open preview becomes an immediate
invalid alert, remains invalid until explicitly closed, and never reopens itself.
Closing returns focus to **Preview official content**.

At consensus, the open preview lets any current related member press
**Officialize decision**, described by **Officializing is not verification.
Claims keep their own review states, and unresolved objections and disputes stay
open.** The preview is the confirmation step; the topic owner has no extra
right, and members who are not related see **Only related members can
officialize this decision.** instead. The server (`officialize_decision`)
re-checks that every related member explicitly agreed to the current wording at
the current topic version and records that wording, its conditions and
uncertainty, the topic version, the agreeing members and their statements as
the next official version in the topic's official record. The commit is atomic
and refused if anything in the topic changed since that check; it changes no
claim state, review, objection, understanding or topic version. A refusal
records nothing and says why (the topic, wording or statements changed;
agreement missing; already official; not related); an outcome-unknown retry
reuses the same request. **Officialize again to confirm** remains available
outside the preview until an unknown outcome is confirmed, even if live updates
already show that wording as official or invalidate the preview. This recovery
replays the retained request, not a new officialization. Every current member receives a content-free
`agreement` notification, and the section then states which official version
records which wording and topic version. A wording already official at the
current topic version cannot be officialized again. A later wording change
leaves the official version current and is stated neutrally in the official
view; a revised wording that every related member agrees to again becomes the
next official version, and earlier versions stay readable. Later topic changes
are handled by reconsideration (below). Conditional consensus, opening or
closing reconsideration by hand and withdrawing an officialization are not
available.

Once a decision is official, a topic change with a recorded cause — a **Topic
members** material revised, withdrawn or reported without its original
location, a claim corrected after an accepted objection, an invariant revision
or a decision premise change — opens reconsideration of the current official
version in the same commit: the official record gains the reconsideration with
its causes, and a cause recorded while it is open joins its causes (**Added
while open**) without opening another. S-08 then shows **Reconsideration … is
open for official version …**, its causes, how many related members confirmed
at the current topic version that no change is needed, and, for a related
member, **Confirm that no change is needed** right after that section, which
opens the form **Confirm no change needed** in place with a required reason
(1–1000 characters, visible to every topic member). The official view titles the version **(under
reconsideration)**, keeps its content as the past agreement and lists every
reconsideration with its causes and confirmations. Reconsideration closes only
when the decision is officialized again — the new version reads **New
agreement: …** and the earlier one **Reconsidered after a recorded change …** —
or when every related member (at least two) confirms at the same topic version
that no change is needed; the last confirmation closes it and the official
version is current again. A later topic change makes earlier confirmations not
count. Silence, one confirmation, a removed member and the topic owner alone
never close it, and no official version is deleted. A topic change without a
recorded cause (key questions, members, relatedness, purpose, new invariants)
opens nothing; S-08 and the official view then say the official version is no
longer the current agreement. Related members get the attention item
**Official version … is under reconsideration after a recorded change.** until
they confirm or state on the current wording again. Only people can confirm,
members who are not related are refused and a retried request returns its first
receipt. The form's draft, problems and retained request are the topic frame's,
so they survive area moves. An outcome-unknown confirmation keeps the form open
with its inputs and exact request, also after live updates close the section
and the header **Read again**, and the same submission confirms it; only then
does the opener go. A confirmed confirmation lands on the open reconsideration's
section (`section#decision-reconsideration`) or, when it closed the
reconsideration, on the official status line that says so
(`p#decision-reconsideration-closed`). Other topics' official content is
unaffected.

Related members can link the claims a wording depends on: the proposal and
revision forms list this topic's claims under **Premises (optional)** (a
revision pre-checks the current premises and records the full set; nothing is
inherited). At most 8 premises can be linked; checking more is refused in the
browser. Only people can link premises, and an id that is not one of this
topic's claims is refused with the same message whether it exists elsewhere or
not. The current wording lists its **Premises** (state, claim, condition and an
**Open premise** link) for every member, or **No premises linked.** Earlier
wording versions show their premises when they had any. A premise's chain is the
premise plus the claims it **Depends on** (up to 8 steps and 64 claims; the
section says so when the chain is cut). When a person's review changes the state
or condition of a chain claim, an objection corrects one, or a **Topic members**
material a chain claim cites is revised, withdrawn or reported unavailable, the
same commit advances the topic context with a `PremiseChanged` cause (a material
change or correction keeps its own cause too, so the topic advances twice).
The section then states **Premise changed — review needed. A premise of decision
wording v… changed at Topic v…** with each change and its **Chain**, and the
**Not current** reasons include the same sentence; once every related member
has stated again on that wording, it says the change was reviewed. Reviews of
unlinked claims, citation-only reviews, new relations and **Only me** materials
never advance the topic. Members who still need to review the change get an
attention item **A premise of the decision changed — review needed.**

A related member can also start from the open preview with **Refine wording**.
The **Refine official wording** editor opens after the preview, prefilled with
the previewed wording, conditions and uncertainty, and keeps its draft when live
updates invalidate or close the preview. Any difference from the previewed
wording version — a typo fix, a trailing space, a letter case or a Unicode
normal form — changes meaning or conditions: the editor compares the exact text
a revision would store (an optional field holding only spaces counts as empty)
and, while anything differs, the preview cannot be officialized. There is no
"wording only" mark or exemption. **Submit as new wording version** sends an
ordinary revision of the previewed version with a required reason and the
current premises; every related member must then state on the new version
before it can be officialized, and earlier versions, statements and official
versions stay. An unchanged refinement is not sent (officialize the preview
instead), and **Discard refinement** restores the preview's officialization. A
conflict keeps the draft; the header **Read again** then rebases it on the current
wording and topic version. An outcome-unknown submission keeps the draft and
its exact request across live updates and **Read again**, and **Recover
wording refinement** resends that request, which returns the first receipt
without a second version. Officializing never accepts text: an officialize
request with any field besides its command, topic and versions is refused.
Once a decision has an earlier wording version, every member sees **Changes
from decision wording v…** under the current wording, with each changed field's
before and after text (premises included), **Review needed** and the related
members who have not yet stated on the current version, or that every related
member has stated on it.

`withdrawal.spec.ts` covers registrant withdrawal and a member's original-location
access-loss report, including the S-05 reasons, citing claims' distinct review
markers, caused understanding/consensus changes and invalidation of an open
preview. Registrant-only withdrawal does not advance the topic or disclose the
material to other members. Unshared/stopped-share citations show only a count
and “a limit of independent review, not a rebuttal”, never denied titles or IDs.
Withdrawn and unavailable materials are excluded from new evidence and AI
selection; forged stale selections are refused by the server. Other topics keep
their understanding and version unchanged. Source events and topic/alignment
reactions share one atomic batch and an explicit source-event `ChangeCause`;
legacy cause-free revision bytes remain readable. Withdrawal and access-loss
reports cannot be undone, and one person cannot report access loss twice.

`stale.spec.ts` is a configured Playwright specification. It covers
v3→v4 material registration, live preview invalidation without navigation,
historical statements and bodies, stale claim citations, targeted private
understanding invalidation, partial re-agreement, and unaffected other topics.
Run `npx --prefix e2e playwright test --config=e2e/playwright.config.ts e2e/stale.spec.ts --repeat-each=3`
with the same server, database, CLI, cursor key and three tracer passwords.

`consensus.spec.ts` is a configured Playwright specification. It seeds
three related accounts with participation reasons and covers rejection of Agree
without alignment, live mixed statements, private-reason and alignment
non-disclosure in HTML/accessibility/title/DTO surfaces, blocked preview,
unanimous agreement, preview contents, and revision history. It also covers
revision-context preservation and explicit clearing, competing-proposal and
stale-revision recovery, and identical-request retries after lost proposal and
statement acknowledgements across live wording changes. Set
`TRACER_CONSULTANT_PASSWORD` as well as the owner and observer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/consensus.spec.ts --repeat-each=3
```

`officialization.spec.ts` is a configured Playwright specification. Each of its
three scenarios seeds its own topic with `tracer_owner` and `tracer_observer`
as related members and `tracer_consultant` as a member who is not related; the
topic-changing fence is a CLI revision of a **Topic members** material. Set
`TRACER_CONSULTANT_PASSWORD` as well as the owner and observer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/officialization.spec.ts --repeat-each=3
```

`execution-records.spec.ts` is a configured Playwright specification. Each of
its three scenarios seeds its own topic with `tracer_owner` (the topic owner)
and `tracer_observer` as related members and `tracer_consultant` as a member who
is not related, takes it to official version 1 through S-07 and S-08, and relates
and removes `tracer_consultant` through the CLI. Set all three tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/execution-records.spec.ts --repeat-each=3
```

`premise-links.spec.ts` is a configured Playwright specification. Each of its
three scenarios seeds its own topic with `tracer_owner` (the topic owner) and
`tracer_observer` as related members and `tracer_consultant` as a member who is
not related, and records through the CLI a **Topic members** material, three
conditional claims (one citing the material) and a **Depends on** relation
between two of them. Set all three tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/premise-links.spec.ts --repeat-each=3
```

`wording-refinement.spec.ts` is a configured Playwright specification. Each of
its three scenarios seeds its own topic with `tracer_owner` (the topic owner)
and `tracer_observer` as related members and `tracer_consultant` as a member who
is not related; the topic-changing fence is a CLI revision of a **Topic
members** material. Set all three tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/wording-refinement.spec.ts --repeat-each=3
```

`reconsideration.spec.ts` is a configured Playwright specification. Each of its
three scenarios seeds its own topics with `tracer_owner` (the topic owner) and
`tracer_observer` as related members and `tracer_consultant` as a member who is
not related, records a **Topic members** material through the CLI, takes the
topic to official version 1 through S-07 and S-08 and changes it through the
CLI and S-02. Set all three tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/reconsideration.spec.ts --repeat-each=3
```

`execution-freeze.spec.ts` is a configured Playwright specification. Each of its
three scenarios seeds its own topics with `tracer_owner` (the topic owner) and
`tracer_observer` as related members and `tracer_consultant` as a member who is
not related, takes each to official version 1 through S-07 and S-08, records a
**Topic members** material through the CLI, registers and judges executions in
S-02 and opens reconsiderations through CLI revisions and an access-loss report.
Set all three tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/execution-freeze.spec.ts --repeat-each=3
```

### S-09 impact review

**Impact** is the topic frame's sixth screen at `/topics/<topic-uuid>/impact`,
reached from the navigation's **Impact** (marked **Current location** there) and
from every **Review the impact** link by a move inside the frame. The header
keeps the topic's purpose, versions, freshness line, **Read again** and
**Private questions**, and offers no content view: the area looks the same in
the exploration and the Official view, and a confirmed form's focus is never
deferred. The impact and executions reads are the frame's: they start on the
area's first visit and then live with the frame, so drafts, unconfirmed
requests and confirmations survive moving between areas. A refused topic is the
frame's one refusal screen (**Topic unavailable**), the same on all six
addresses and naming the topic nowhere; until the first read answers the area
says **Loading impact review…** and **Loading executions…**, and a later failed
read is the header's **Not current** line over the last read.

The area is an impact-review that starts with a **summary**. **Needs your
attention** is your attention list (see Attention list and personal
notifications) restricted to the items that reach this area (one of their links
names an S-09 row, a participation objection or an execution): the same items,
the same lines and the same destinations as on Home and the overview, in the
server's words and order (checking your understanding again, an open
reconsideration, an execution you may judge, a participation objection you are
a required party of); an item of another area (an expert request, a dispute)
is not listed here, and with nothing reaching the area it says **Nothing here
needs your action.** The part has its own **Mark as read** buttons and live
announcements and no settings line, daily summaries or **Mark all as read**.
**What changed** then counts what the reads hold, each line a link to its part: the
recorded changes and the newest, changes with a cause you cannot verify (only
their topic version is shown), affected claims and how many need review, the
sources affected claims cite that you cannot open (**Affected claims cite …
source(s) you cannot open; … counted, not shown.** — counted from the frame's
workbench read, never named), the changes that reach or leave undetermined the
decision premise, each open reconsideration, executions halted or needing a
judgment, affected artifacts and draft parts, affected members and open
participation objections; a count of nothing is no line. The executions section
follows the review in the same area.

The review then lists, newest first, every topic change with a recorded cause: a **Topic members**
material revised, withdrawn or reported without its original location, a claim
corrected after an accepted objection, an invariant revision, a decision
premise change, a client answer marked on S-11 as changing the existing
context, a correction or later statement of a client statement that had
changed the context or that a claim interprets, a client review response
marked on S-11 as changing the existing context, and a concept meaning
correction whose recorded links reach the decision. One row is one source event, keyed by its first topic version
(`#impact-change-v…`); a source that records both its own cause and a premise
change advances the topic twice and is one row spanning both versions. Topic
changes without a recorded cause (purpose, key questions, members and
relatedness, invariant proposals) are not rows; a fixed note says they also make
earlier statements and understanding checks not current.

Each row follows the cause to what it affects: the cause sentences, the reason
on its own line and who changed it when (with a link to a source you can see);
the affected claims, each a claim-record row with **Open claim** (which turns
the exploration view on before moving, since the Official view hides the
claims) and, when it cites sources you cannot open, **… cited source(s) you
cannot open.**
(claims citing the source at that time, the corrected claim and the conclusions
that depend on it, or the premise and its chain) with their current state and
whether they were reviewed since; every objection on those claims with its
status, who raised it, its reason and the last ruling; your own understanding
check that the change made not current, and whether you checked again; the
decision; the official version that was current when the change happened and
whether it still is or which version replaced it; the executions linked to that
official version with their 5.3 states and judgments; linked artifacts marked
affected (by number and version only); and the affected people (current related
members, the executions' assignees and, when executions are affected, the topic
owner as their required judge). The decision and its official version read
**Determined** only when a linked premise (5.4) of that wording is reached by the
change; otherwise they read **Undetermined**: statements and understanding
checks from before the change no longer count because the topic context
changed, and nothing is inferred. **Past agreement** is recomputed for the
topic version just before the change from the related members, wording and
statements of that time; **Current decision state** above the rows shows the
new agreement at the current topic version and the current official version.

A marked client answer's row (`client_statement_recorded`) says **Client
statement … (an answer to question …) changes the existing context.** and
shows the client's words verbatim, who said it, the channel and the date, the
recorder with the topic version and time it was recorded at, the records marked
as changed and **Open the client statement**, a move inside the topic frame to
the statement on the client relay screen. No one is named as the
changer and no reason is shown; only the marked claims are listed (**Marked as
changed by the client statement.**, with their review state), and the decision
impact stays **Undetermined**.

A correction or a later statement of a client statement that had changed the
context or that a claim currently interprets has a row of the same kind. A
correction says **Client statement … (an answer to question …) was corrected to
wording v….** and shows the wording after that correction, **Corrected by … ·
… UTC. Reason: …** and the earlier wording with who said it, the channel and
the date; a later statement says **Client statement … (…) supersedes client
statement ….**, shows the new words and **Supersedes client statement ….
What the client said earlier:** with the earlier wording and **Open statement
…** (an opinion's parenthesis is **(a client opinion)**). Its marked
records are those of the corrected statement or of the later statement (none:
no **Marked as changed** list), and the claims listed are the ones currently
interpreting the corrected or superseded statement (**Interprets the changed
client statement.**, with **Review needed** or **Reviewed since this change**).

A marked client review response's row (`client_review_recorded`) says **Client
review response … (the client did not accept official version …, relay …)
changes the existing context.** or **… (the client requested changes to official
version …, relay …) …** and shows a **Client review response (the client's words,
verbatim)** block (`#impact-change-v…-client-review`): the outcome line (**Client
requested changes to official version …**), the client's words, who said it,
the channel and the date, the recorder with the topic version and time it was
recorded at, **Marked as changed** with the marked records, and **Open the client
response**, which opens `li#client-review-…` on the client relay screen (also a
move inside the frame); the response links
back to the row with **Review the impact**. Claims the response marked are
listed with **Marked as changed by the client's review response.**

A concept meaning correction (S-06) has a row (`concept_corrected`, cause kind
`ConceptCorrected`) only when an active link of the corrected meaning version
reaches the current decision wording, the current official record or a claim in
the premise chain of either. It says **Concept …, meaning … was corrected from
v… to v….** with the correction reason and the corrector, a **Concept
correction** block (`#impact-change-v…-concept-correction`: **Concept …, meaning
…: v… → v…**, the linked client statements and the meanings that depend on it,
and **Open concept**, which opens the corrected meaning
(`/topics/{topic}/concepts#meaning-{m}`)), and the linked claims (**Linked to the corrected
meaning.**, with their review state). The same commit advances the topic and,
when an official record exists and no reconsideration is open, opens one and
requests the execution judgments; an open reconsideration is joined instead. S-07
and S-08 give **Concept …, meaning … was corrected from v… to v…; recorded links
to it may depend on the earlier meaning.** as the reason. Links that reach only
other claims, client statements or replaced wording versions record no row and
leave the topic version unchanged. The row carries only the meaning's public
numbers; the meaning text stays on S-06.

Every member reads the same rows by handle (removed people are **a former
member**); the only difference is their own understanding-check line, and other
members' checks, invalidations, statement reasons, private materials and AI
content are never read. The read (`read_impact_review_reflected`) carries no
identifier but claim ids and the ids of source materials you can see, takes one
workbench snapshot and one access check, and a nonmember gets the same
`not found` as an unknown topic. The page names every claim, objection, invariant
and source by a pseudonym (its kind and the last 12 hex digits of its id), never by
its identifier: ids, links, form bases and choice values alike; the topic's id and
the original download's address (a server route) are the only identifiers a screen
carries. Once the frame started the read, topic, claim,
agreement, understanding and execution notifications refresh it (batched for
300 ms); an address with a row, objection or execution anchor scrolls to it once
drawn. Links carry no surface code: **Open decision and consensus** and **Open
understanding and stance** move inside the frame, **Open the execution** stays
on the screen. Apart from the participation scope, the executions and the
decision area's no-change confirmation below, the screen has no commands. The attention items for an understanding check, a claim review
need from a recorded change, a statement that is no longer current and a changed
decision premise end with **Review the impact**, which opens the row of
that change; S-07's change reasons, S-08's **Not current** section and premise
changes, the official view's line after a topic change, and S-02's invariant
history, material withdrawal and access-loss lines and claim **Not current**
lines link to the top of the screen. When a change reached official content,
its official version line says **This change opened reconsideration …** or
that the reconsideration was already open and the change joined its causes, and
a **Reconsideration** section after the rows lists the topic's reconsiderations
with **Open decision and consensus**. An execution with an open judgment request (5.9) shows
**Halted pending judgment since reconsideration …** or **Judgment needed since
reconsideration …; reversible, so it may continue.** under its state.

The **Participation scope** section (`#impact-scope`, before the rows; S-02
links to it as **Participation scope and objections (S-09)** after its related
members) lists the current related members with their participation reasons and
every participation objection of the topic, newest first. A current topic member
who is not a related member can object to being left out with how the decision
affects them and why they should take part (**Raise a participation
objection** opens the form **Object to the participation scope**); the objection, its reasons and their handle are visible to every topic
member and count as their own Accept. The required parties are the topic owner,
the objector and every current related member, recomputed on every read and
judgment; each states **Accept** or **Reject** with a reason (**Judge this
objection** opens **Judge objection …**) and may state again. Only when every required party's latest judgment is
the same is the objection decided: **Accepted** makes the objector a related
member in the same commit, with their participation reason, as a caused topic
change that S-09 lists as a row (no changer is named) and that opens
reconsideration of current official content (5.8), halting irreversible
executions (5.9); **Rejected** changes nothing. Otherwise it stays **Under
review** or **Unresolved** (missing or different judgments, a party removed, or
the owner or objector no longer a member) and the participation scope does not
change; silence never decides it. Raising and judging do not change the topic
version. One person has at most one open objection; after a decision they may
object again under a new number. Commands authorize before replaying, carry no
identifiers but the topic's and the command's, and a lost response keeps its
exact request in the open form (see the form conventions below). Parties without a
judgment get an attention item to judge it, parties whose judgments
differ an unresolved item, and the objector a result item until the topic
changes again; content-free `participation_scope` notifications refresh S-09
and attention.

The seven S-09 forms — the objection and its judgment, the execution
registration, progress, completion and judgment, and the decision area's
no-change confirmation — follow the shared form conventions. Each opens in place
from its own button (**Raise a participation objection**, **Judge this
objection**, **Register an execution**, **Add a progress note**, **Record the
completion**, **State your judgment**, **Confirm that no change is needed**) with
the focus on its first field (a judgment's first choice); the opener stays
while the read allows the form or while a request of it is unconfirmed. A
submission checks every field at once without sending anything (**Not
submitted: N field(s) need attention.**, each problem on its field, the focus on
the first); the server's field refusal is shown on the field
(**Not committed: … Your inputs are retained.**), any other refusal on the
form's status line. The first edit pins the draft to the version it was written
against (the objection's or execution's version, the allowed judgments, the
official version, the topic version); a later read never moves it, a stale
submission answers with the shared conflict sentence and keeps the inputs, and
only the header's **Read again** — from any area — discards a conflicted draft.
A confirmed command closes its form, says so beside its opener and moves the
focus to the new or changed record once the read holds it
(`li#impact-scope-objection-<n>`, `li#execution-<n>`,
`section#decision-reconsideration` or `p#decision-reconsideration-closed`);
confirmed after the member left the area, it lands nowhere. A lost response
keeps the form open with its inputs and **Outcome unknown**, through live
updates, **Read again** and area moves, even when the read already shows the
objection open, the judgment holding or the reconsideration closed; the same
submission resends the exact request once and a changed input sends nothing
until it is confirmed. Drafts, problems and retained requests are the topic
frame's and are cleared when the topic is refused.

`impact-review.spec.ts` is a configured Playwright specification. Each of its
three scenarios seeds its own topic with `tracer_owner` (the topic owner) and
`tracer_observer` as related members and `tracer_consultant` as a member who is
not related, takes it to official version 1 through S-07 and S-08, and changes
it through the CLI and S-02. Set all three tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/impact-review.spec.ts --repeat-each=3
```

`scope-objection.spec.ts` is a configured Playwright specification. Each of its
three scenarios seeds its own topic with `tracer_owner` (the topic owner) and
`tracer_observer` as related members and `tracer_consultant` as a member who is
not related (the objector); the first takes the topic to official version 1
through S-07 and S-08 with an irreversible execution, the second also seeds a
topic without the objector, and the third changes membership through the CLI.
Set all three tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/scope-objection.spec.ts --repeat-each=3
```

`impact-area.spec.ts` is a configured Playwright specification. Each of its four
tests seeds its own topic with `tracer_owner` (the topic owner) and
`tracer_observer` as related members and `tracer_consultant` as a member who is
not related, takes it to official version 1 through S-07 and S-08, records a
**Topic members** material, the observer's claim citing it (in the first test
also the observer's **Only me** memo) and an execution, and revises the
material through the CLI. Set all three tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/impact-area.spec.ts --repeat-each=3
```

`epic-officialization.spec.ts` is a configured Playwright specification. Each of
its two scenarios seeds its own topic with `tracer_owner` (the topic owner) and
`tracer_observer` as related members, `tracer_consultant` as a member who is not
related (the objector) and the demo account `minseo` admitted through the CLI as
a member who stays unrelated; the first also seeds another topic, an invariant
with a linked artifact, and signs the demo account `jimin` in as an outsider.
Set all three tracer passwords and the demo passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/epic-officialization.spec.ts --repeat-each=2
```

For the repeatable tracer fixture, set `TRACER_OWNER_PASSWORD` and
`TRACER_OBSERVER_PASSWORD` in `.env`, then seed through the command handler:

```bash
first_seed="$(cargo run --quiet -p ideapot-cli -- seed --fixture e2e/fixtures/tracer.json --json)"
second_seed="$(cargo run --quiet -p ideapot-cli -- seed --fixture e2e/fixtures/tracer.json --json)"
test "$first_seed" = "$second_seed"
printf '%s\n' "$second_seed"
```

For a native presentation without Compose, export the three `DEMO_*_PASSWORD`
values, the database environment and `CURSOR_KEY`, then run:

```bash
cargo run -p ideapot-cli -- migrate
cargo run --quiet -p ideapot-cli -- seed --fixture demo/fixture.json --json
dx serve --package ideapot-server
```

Use a dedicated disposable demo database, not the full e2e suite's database:
later seed/test approvals of the same topic replace its approval (other topics keep
theirs). Seeding the same demo fixture again replays its approval receipt rather
than replacing a later approval. Production AI also needs `OPENAI_API_KEY` and the AI session
settings described above.

To exercise the private-topic and membership boundary locally, keep the server
running and install Playwright 1.64.1 plus Chromium from the fixture package:

```bash
npm --prefix e2e ci
npx --prefix e2e playwright install chromium
PLAYWRIGHT_BASE_URL=http://127.0.0.1:8080 \
  IDEAPOT_CLI="$PWD/target/debug/ideapot-cli" \
  TRACER_OWNER_PASSWORD="$TRACER_OWNER_PASSWORD" \
  TRACER_OBSERVER_PASSWORD="$TRACER_OBSERVER_PASSWORD" \
  TRACER_CONSULTANT_PASSWORD="$TRACER_CONSULTANT_PASSWORD" \
  DEMO_JIMIN_PASSWORD="$DEMO_JIMIN_PASSWORD" \
  npx --prefix e2e playwright test --config=e2e/playwright.config.ts
```

The membership boundary spec checks an owner-specific synthetic answer marker
independently of the owner's question. These request-derived markers are emitted
only by the `test-kit` model's `fixed-answer` scenario.

Authorization reads catch up topic projections before selecting candidates, so
the first list or detail request after projection recovery needs no warm-up.
Targeted regressions also cover removal during an in-flight detail read,
upgrading populated pre-0010 topic/session data, and rerunning a schema-v4 seed
with members, relatedness and materials:

```bash
cargo test -p ideapot-server --test topic_detail_access
cargo test -p ideapot-adapters --features pg --test pg_tracer \
  --test pg_access_upgrade -- --ignored
cargo test -p ideapot-cli --test seed_rerun -- --ignored
```

The PostgreSQL checks use `DATABASE_URL` and the SQLx credential environment
fields described above. `pg_access_upgrade` creates an isolated schema; the
existing tracer and seed-rerun harnesses require a role with `CREATEDB`.

With Docker available, `docker compose --profile e2e run --rm --build playwright`
starts the app and seed dependencies, then returns Playwright's exit code. Stop
the stack and remove its database volume afterward with:

```bash
docker compose --profile e2e down -v
```
The tracer fixture creates `tracer_owner` and `tracer_observer`; the Compose seed
then creates `tracer_scope_admin` (`TRACER_SCOPE_ADMIN_PASSWORD`) and designates it
a sharing administrator for the connector-scope specs; the demo fixture
creates `jimin`, `junho` and `minseo`. Existing accounts are left unchanged.
The residual-cleanup home scan additionally creates its own isolated
`residual_scan_<random>` account; its fixture-scoped password is never a global
environment requirement.

### S-11 client relay

**Client relay** is the topic frame's ninth address,
`/topics/<topic-uuid>/client-relay` (page title **Client relay · {topic} ·
IdeaPot**), reached from **Client relay** among the navigation's other areas
(marked **Current location** there), from the overview's client relay line
(**Open Client relay**) and from the S-02, S-09 and attention links to a
statement or response, each a move inside the frame that scrolls to the record
once it is drawn. Any
current topic member, related or not, keeps a question the team wants to
confirm with the client (**Add a question** opens **Add a question for the
client**) and records what the client said in answer to any question (**Record
the client's answer** on a question opens **Record the client's answer to
question …**): the client's words verbatim, who said it on the client side
(display text: the client has no account, no login and no screen here), the
channel (**Meeting**, **Phone or video call**, **Email**, **Chat or message** or
**Other channel**, chosen explicitly) and the UTC date it was said, which cannot
be later than today. Nothing is sent to the client. Questions are numbered per
topic and listed newest first; a question's answers follow in the order they
were recorded. Each record has its own fixed label: **Team question (written by
the team)**, **Client answer (client statement, verbatim)** and, while no answer
is recorded, **No client answer recorded**; silence is never shown as an
answer, agreement or acceptance. Every line names its writer or recorder by
handle (removed people are **a former member**) and the topic version it was
recorded at.

The header keeps the topic's purpose, versions, freshness line, **Read again**
and **Private questions**, and offers no content view: the screen looks the same
in the exploration and the Official view, and a confirmed form's focus is never
deferred. The client relay read is the frame's: it starts on the first visit
and then lives with the frame, so drafts, unconfirmed requests and an open
result preview survive moving between areas, and the other screens make no
client relay read before that (the overview's line has its own summary read). A
refused topic is the frame's one refusal screen (**Topic unavailable**), the
same on all ten addresses and naming the topic nowhere; until the first read
answers the screen says **Loading client relay…** (**Client relay could not be
loaded.** with **Read again** when that read fails), and a later failed read is
the header's **Not current** line over the last read. Links carry no surface
code.

The screen starts with a **summary**, **Where the client relay stands**: the
counts line (**Client questions: … kept · … unconfirmed by client · … with no
response recorded (not an answer, agreement or acceptance). Client statements
recorded: ….**, or **No client questions or client statements are recorded
yet.**), **Waiting for the client** with one line per question without a client
answer and its stage (**Question 1: Relayed to the client; no client answer
recorded yet.**, a link to that question on the same screen; **No question is
waiting for the client.** otherwise), the source line (**… client statements in
the client's own words; … team interpretations recorded apart from them; …
statements have no team interpretation.**), the client review line of the
official result and the boundary sentence. Then come **Add a question** and
**Record an opinion**, the questions, the opinions and the client review of the
official result. The client's words and the team's interpretations stay in the
default view; a question's relay and no-response records are under **Relay
records (…)** and a statement's earlier wordings under **Earlier wordings (…)**,
both opened on demand.

Every form opens on demand in place and follows the shared form conventions:
submitting reports every problem at once (**Not submitted: … fields need
attention.**, each sentence on its field) with the focus on the first and nothing
sent, and the server's `Ok` closes the form with its result sentence beside its
button (**Question 3 saved. No client answer is recorded yet.**) and moves the
focus to the new or changed record once the read holds it (the question, the
statement, the relay, the no-response record, the result relay or the client
response); after leaving the screen only the sentence remains. A record takes
one request at a time: while a question's answer, relay or no-response request,
a statement's correction or later statement, or the result relay or a response
to it is in flight or unconfirmed, the record's other openers stay visible but
do not open, with **Confirm the earlier request on this record first.** beside
them; other records are not held. A lost answer keeps the form open with
**Outcome unknown** and its input through live updates, **Read again** and a move
to another area: the same submit resends the byte-identical request with the
same command id, while a changed input sends nothing and says the earlier
request is still unconfirmed. An unconfirmed form stays offered even when the
next read no longer offers its action (a later statement after the statement
reads superseded, a no-response record after the stage moved on, a result relay
after its preview became invalid). A conflict keeps the input with the shared
conflict sentence until **Read again** discards the draft.

**Record a relay** on a question opens **Record that question … was relayed to
the client**, which records a member's already-completed relay: the explicit
channel and **Relayed on (UTC date)**, with the recording member's handle as
the relayer. Nothing is sent from here. Each relay has its own immutable
topic-wide relay number, independent of question and statement numbers. While
an unanswered question's latest relay has no no-response record, **Record no
response** opens **Record that the client did not respond to question …**, which
records the required **Reason for recording no response** and **Checked on (UTC
date)** for the relay that was latest when the member first touched the form
(a later read does not move it). The check date cannot precede its relay date;
only one no-response record is allowed per relay. A newer relay makes an old
form conflict instead of silently attaching its no-response record to the
unseen relay. Relaying again is always allowed, including after an answer.

Unanswered questions show **Unconfirmed by client** and one of **Not relayed to
the client yet.**, **Relayed to the client; no client answer recorded yet.**, or
**No response recorded for the latest relay. A recorded no response is not an
answer, an agreement or an acceptance.** Relay and no-response records remain
under **Relay records (…)** after a later client answer; that answer removes the
unconfirmed and stage lines, without claiming client confirmation, agreement or
acceptance.
No deadline, elapsed time, read receipt, team agreement or officialization
changes this state. These records never advance the topic context, create an
attention item or reminder, or enter AI context.

What the client said on their own, not in answer to a kept question, is a
**client opinion**: **Record an opinion** at the head of the screen opens
**Record a client opinion**, which takes the same verbatim words, who said it, the
channel and the date. Opinions share the topic's statement numbers with answers,
are listed newest first labelled **Client opinion (client statement,
verbatim)** with the same source and recorder lines (**No client opinions in
this topic yet.** while there are none), and are recorded by any current member,
related or not.

Under every answer and opinion, **Team interpretations** lists the claims that
currently cite it on S-02 (see the topic workbench above), in claim record order,
each labelled **Team interpretation (written by the team, not a client
statement)** with the claim text, **{state} · Written by {handle} · claim v{n}**
and **Open claim**, a move inside the frame to the claim on the evidence and
claims screen (turning the exploration view on); a statement no claim cites says **No team
interpretation recorded**. An interpretation is the team's claim, not the
client's words or acceptance: recording, reviewing or removing a citation
changes only these lines, never the statement, and recording a statement
changes no claim.

Recording questions, answers and opinions writes only the topic's client relay record: it
does not change the topic version, alignment, agreement or official content,
and the records are not used as AI context. The one exception is an answer or
opinion the recorder marks as changing the existing context. Inside its form, **What
the client's words change (optional)** lists this topic's claims (in record
order, with their state), its invariants (with their version) and the current
decision wording, the same for every member; materials, key questions, the
purpose and AI content are not candidates, and nothing is suggested or inferred.
Marking one to eight of them records the statement together with a caused topic
context advance (+1) in the same commit: understanding checks and decision
statements stop being current, S-07, S-08, attention and the reconsideration
causes say **Client statement … recorded by … changed the existing context at
Topic v…**, S-09 lists the change, and current official content goes under
reconsideration (5.8), halting irreversible executions (5.9). Marking reviews
no claim and changes no invariant or wording. The marks carry the version shown
on screen: a record changed since then is a conflict, and a mark of anything that
is not this topic's claim, invariant or decision (another topic's claim, a
material, an unknown id or version 0) gets one answer, **Choose what the client's
words change from this topic's claims, invariants and decision.**, after the
membership check. Each statement says **Not marked as changing the existing
context.** or lists what it marked with **Review the impact**; S-09 names a
marked opinion **Client statement … (a client opinion) changes the existing
context.** An unmarked answer keeps the earlier request, receipt and event bytes,
and marks cannot be added after recording.

Nothing is deleted or overwritten. A transcription error is fixed with
**Correct a transcription error** on the statement, which opens **Correct this
record**: the form starts with the current words, who said it, the channel and
the date, and takes **Reason for the correction** (required, up to 1000
characters). Only the member who recorded the statement can correct it while
they are a topic member: for anyone else the opener is blocked with **Only the
member who recorded this client statement can correct it.** beside it and
opens nothing (when the page names no signed-in handle the server decides, with
the same sentence), and a removed recorder gets `not found`. A correction is a
new wording version of the same statement (**Statement … corrected to wording
v….**): the statement shows the current wording with **Corrected record: wording
v… is current. Earlier wording is kept below.** and, under **Earlier wordings
(…)** opened on demand, the **Corrections** list, oldest first, with **Wording
v… replaced v… · corrected by … · …**, the reason and the earlier wording. Its
kind, question and marks never change, and a correction that changes nothing is
refused in the browser (**Nothing to correct: change the client's words, who
said it, the channel or the date.**), compared with the wording the form started
from. The request carries that wording version, pinned at the first touch, so a
correction made meanwhile conflicts.
What the client said later that differs is not a correction but a new statement:
**Record a later statement** (any current member, on a statement not yet
superseded) opens **Record what the client said later**, which records it under the same question or among the opinions, with
optional marks as above (**The client's later statement is recorded as
statement …; it supersedes statement ….**). The earlier statement stays, marked
**Superseded: the client later said something different (statement …). This
record is kept as what the client said earlier.**, and both link to each other; a
superseded statement can still be corrected but not superseded again (**This
client statement was already superseded. Record what the client said later
against the latest statement.**). An unknown number, 0 and another topic's number
all get **There is no such client statement in this topic.** after the
membership check.

When the corrected or superseded statement had changed the existing context or
a claim currently interprets it, the same commit advances the topic context
once with the correction or later statement as its cause (S-07, S-08, attention
and reconsideration causes: **Client statement … corrected by … to wording v…
changed the existing context at Topic v….** or **Client statement … recorded by
…, which supersedes client statement …, changed the existing context at Topic
v….**), with the same S-09 row, reconsideration and execution halt as a marked
statement, and the statement links that row (**This correction advanced the
existing context at Topic v….** or **Recording it advanced the existing context
at Topic v….** with **Review the impact**). An interpretation citing an
earlier wording says **This interpretation cites wording v…; the statement is
now at wording v….**, and the claim's author is asked to review it on S-02.
Corrections and later statements review no claim and change no invariant or
wording; otherwise they write only the client relay record. Neither the words
nor the reason reach AI context, causes, attention sentences or notifications.

**Client review of the official result** (after the opinions) records that a
member relayed the current official result to the client; nothing is sent from
here. Without official content it says **There is no official content to relay
yet. A result can be relayed to the client only after the decision is
officialized.** and offers nothing. Otherwise it shows the same **Client review:
…** line as the S-02 official view and **Preview the result relay**: the preview
shows only the current official version's wording, conditions, uncertainty and
versions (**Official version … · Decision wording v… · Topic v… · officialized
…**), its standing (**This is the current official content.**, under
reconsideration or no longer the current agreement, with what to tell the
client) and **Internal agreement and client acceptance are separate.**; positions,
reasons, member handles, premises, private content and execution state are not
part of it. Any current member, related or not, records from the preview only
the explicit channel and **Relayed on (UTC date)**, from the day the version was
officialized to today, with their own handle as the relayer (**Relay … of
official version … recorded. No client response is recorded yet.**). The request
carries the official version and standing the preview showed when it was
opened: if either changed meanwhile, the open preview says it is no longer valid
(an unconfirmed relay keeps its status line and the same submit) and the server answers a
conflict, never recording a version or standing the member did not see. Result
relays have their own topic-wide numbers, are listed newest first as **Official
result relayed to the client (recorded by the team)** with the version, the
standing it was relayed as, the relayed wording, conditions and uncertainty, the
relayer, channel and date, and **No client response recorded**, and say whether
the relayed version is **still the current official content**, has been under
reconsideration since a later topic version, or was replaced (**Relayed official
version v…; current is v….**). The same version can be relayed again. A relay
changes no topic version, agreement, official content, reconsideration or
execution, is never a client response or acceptance, and has no deadline or
reminder.

Each result relay lists the client's recorded responses to it oldest first
(`ol#client-result-relay-{k}-reviews`, `li#client-review-{n}`) and its current one
in `#client-result-relay-{k}-response` (**Current client response: Client accepted
official version … (response …, said on … UTC).**). Any current member records
what the client explicitly said with **Record the client's response** on a
relay, which opens **Record the client's response to relay {k}**: the client's
response (**accepted**, **accepted with conditions**, **did not accept**,
**requested changes**; no default), the conditions the client stated (shown only
for an acceptance with conditions), the client's words verbatim, who said
it, the channel, the date (from the relay's day to today), an optional
**Topic members** material of this topic as evidence at its current version, and
for a non-acceptance or change request optional marks of what it changes (shown
only then; as for client answers: the same commit advances the topic, opens
reconsideration and adds the S-09 row). A field that does not apply keeps its
draft value but is neither checked nor sent. A relay that already has a response asks **How this
response relates to response {p}**: **The client responded again** (a later
response) or **Correct the record of response {p}** with **Why the record is
corrected** (shown only for a correction); only the member who recorded response {p} can correct it (anyone
else gets **Only the member who recorded a client response can correct it. If
the client said something new, record it as the client's later response.**). A
response is about the relay's official version only: it says **About official
version …, still the current official content.**, **… under reconsideration
since Topic v… (reconsideration …).** or **Past official version v…; current is
v…. This response does not review the current official version.**, an acceptance
adds **The client's acceptance is recorded only for official version …. It does
not change the team's agreement or the official content.**, and a replaced one
says **Replaced by response …: the client responded again.** or **Corrected in
response … by the member who recorded it.** while the new one says **The client's
later response; it replaces response ….** or **Corrects the record of response ….
Reason: …**. The read carries `reviews` per relay, `latest_client_review` and the
evidence candidates (`review_evidence_candidates`, the only material ids it
carries) only when they exist. An Only-me material, another topic's material and
an unknown id get the same **Choose evidence from this topic's materials that
every topic member can see.**; a stale replacement or evidence version is a
conflict.

Every current member reads the same records (`read_client_relay_reflected`: one
workbench snapshot and one access check, each interpreting claim's text read
once; the only identifiers are the candidate claims' and invariants' ids and the
interpreting claims' ids that S-02 and S-08 already show, and the page carries
no identifier but the topic's — the claim links and an evidence choice's value
are pseudonyms, not the claim and material ids); a nonmember, an
unknown topic and an unparsable id get the same `not found`. The commands
(`pose_client_question`, `record_client_answer`, `record_client_opinion`,
`correct_client_statement`, `supersede_client_statement`,
`record_client_question_relayed`, `record_client_no_response`,
`record_result_review_relay`, `record_client_review`) authorize before
replaying (a correction also checks the recorder first; wording-version and
already-superseded checks come after the replay, so a retry of a success gets its
receipt), carry no identifiers but the topic's, the command's and the marked
claims' and invariants', and a lost response keeps its exact request, marks
included, in its open form (above): the same submit resends it after live
updates and **Read again**, even once a later statement made its statement
superseded, the stage moved past a no-response form or the official version
changed under a result relay. Only the server's definite refusal releases a kept
request. Content-free `client_relay` notifications go to current
members only and, once the frame started the read, they and topic, claim,
material and agreement notifications refresh it (batched for 300 ms) while the
screen is open or away. S-02 reads client statements as numbered citation candidates (number,
current wording version, kind, question number, date, recorder and the statement
that superseded it), and the overview's area status reads the content-free
client-relay summary as its client relay line. Attention links
to the context-changing statement, the current official version's client review,
or the answer to your question here, never exposing their words.

`client-relay.spec.ts` is a configured Playwright specification. Each of its two
scenarios seeds its own topic with `tracer_owner` (the topic owner, related) and
`tracer_consultant` as a member who is not related (the question writer); the
second also seeds a topic without the consultant and removes the consultant
through the CLI. Set all three tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/client-relay.spec.ts --repeat-each=3
```

`client-relay-context.spec.ts` is a configured Playwright specification. Each of
its three scenarios seeds its own topic with `tracer_owner` (the topic owner) and
`tracer_observer` as related members and `tracer_consultant` as a member who is
not related (the recorder), with claims, an Only-me material and an invariant
recorded through the CLI; the first two take the topic to official version 1
through S-07 and S-08 (the first with an irreversible execution), the second
also seeds another topic of the consultant and removes the consultant through
the CLI, and the third loses a response without official content. Set all
three tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/client-relay-context.spec.ts --repeat-each=3
```

`client-relay-interpretation.spec.ts` is a configured Playwright specification.
Each of its three scenarios seeds its own topic with `tracer_owner` (the topic
owner) and `tracer_observer` as related members and `tracer_consultant` as a
member who is not related (the recorder); the second also seeds another topic of
the consultant and a topic of the owner alone and removes the consultant through
the CLI, and the third loses an opinion's, a citing claim's, and both a
citation-replacing and citation-clearing claim review's responses. Set all
three tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/client-relay-interpretation.spec.ts --repeat-each=3
```

`client-relay-correction.spec.ts` is a configured Playwright specification.
Each of its three scenarios seeds its own topic with `tracer_owner` (the topic
owner) and `tracer_observer` as related members and `tracer_consultant` as a
member who is not related (the recorder); the first takes the topic to official
version 1 with an irreversible execution, the second records a claim through the
CLI, seeds another topic of the consultant and a topic of the owner alone and
removes the consultant through the CLI, and the third loses a correction's and a
later statement's responses. Set all three tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/client-relay-correction.spec.ts --repeat-each=3
```

`client-relay-record.spec.ts` is a configured Playwright specification. Its
three scenarios use the same three tracer accounts to exercise relay and
no-response histories, unchanged consensus and officialization, rejection and
replay authorization, and both commands' lost-response recovery. The first
records a relay dated 400 days ago without browser clock manipulation. Set all
three tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/client-relay-record.spec.ts --repeat-each=3
```

`client-relay-result-review.spec.ts` is a configured Playwright specification.
Each of its three scenarios seeds its own topic with `tracer_owner` (the topic
owner) and `tracer_observer` as related members and `tracer_consultant` as a
member who is not related, and takes it to official version 1 through S-07 and
S-08; the first opens reconsideration with a client answer marking the decision
and officializes version 2, the second also seeds another topic of the owner
alone and a topic of the consultant without official content and removes the
consultant through the CLI, and the third loses a relay's response. Set all
three tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/client-relay-result-review.spec.ts --repeat-each=3
```

`client-relay-acceptance.spec.ts` is a configured Playwright specification.
Each of its three scenarios seeds its own topic with `tracer_owner` (the topic
owner) and `tracer_observer` as related members and `tracer_consultant` as a
member who is not related, takes it to official version 1 through S-07 and S-08
and records result relay 1. The first registers a **Topic members** material
through the CLI, checks that agreement, officialization and the relay are never
the client's acceptance, records an acceptance citing that material, opens
reconsideration with a client answer marking the decision, officializes version
2, records the client's later conditional response to the past relay and relays
version 2; the second also registers the observer's **Only me** material and
seeds a topic of the owner alone with its own material, records a non-acceptance,
a decision-marking change request and a correction, replays refused, foreign and
revoked requests and removes the consultant through the CLI; the third loses a
response's reply and confirms it with the retained request. Set all three tracer
passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/client-relay-acceptance.spec.ts --repeat-each=3
```

`epic-client-relay.spec.ts` is the KF-3-shaped integration suite of the KF-1
relay stage (two multi-user scenarios; no S-10 output, external recipient,
client login, sending, deadline, reminder or AI call). Each scenario seeds an
unrelated topic first and its own topic second, with `tracer_owner` (the owner,
related), `tracer_observer` (a related expert and the author of the team
interpretation), `tracer_consultant` (a member who is not related and records
the client's words) and the demo account `minseo` (a member who is not related
and writes the question), admitted through the CLI; the demo account `jimin`
stays an outsider. The first scenario keeps a question, relays it, records the
client's answer marking the decision (reconsideration, the halted irreversible
execution, viewer-scoped attention), an opinion and a claim interpreting the
answer, a correction and a later statement, and the client's explicit
acceptance of official version 2, which stays bound to that version when
official version 3 follows; the second proves that a 400-day-old relay, a
recorded no response, team agreement, officialization and a result relay never
become a client answer, an acceptance or a reminder. Set all three tracer
passwords and `DEMO_MINSEO_PASSWORD` and `DEMO_JIMIN_PASSWORD`:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/epic-client-relay.spec.ts --repeat-each=2
```

`client-relay-settings.spec.ts` is a configured Playwright specification (the
`existing` project) for the client relay and Settings as screens of the topic
frame, five tests with `tracer_owner`, `tracer_observer` and
`tracer_consultant`: the client relay reached from the navigation with its place
marked, the summary first (what waits for the client, the source counts and the
client review line), relay records and earlier wordings on demand and the
client's words apart from the team's interpretations, also under the Official
view with a landing that is not deferred; the forms reporting every problem at
once with the focus on the first and nothing sent, the response's conditional
fields, landings on the new record, a correction blocked for a member who did
not record the statement and a record's other forms held while one request is
unconfirmed; lost answers kept through an area move and **Read again** and
confirmed once by the same request, an unconfirmed later statement kept after
its statement reads superseded, a conflicted correction discarded by **Read
again** and a refusal clearing every draft; Settings reached from the
navigation's workspace group with the sharing panel, the effective default and
the person's notifications, no control to change defaults for a member who
cannot, and a notification save with its landing; and every one of the
experience contract's named components visible on the screen that uses it
(`NAMED_COMPONENT_SCREENS` in `e2e/support.ts`, whose keys `cargo xtask
experience-check` compares with the contract, rule N2). Every open state meets
the experience floor at the default width and at 390×844, and the run prints
`[budget] topic-client-relay` and `[budget] topic-settings`. Set all three
tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/client-relay-settings.spec.ts --repeat-each=2
```

### S-10 artifacts

**Artifacts** is the topic frame's seventh screen at
`/topics/<topic-uuid>/artifacts` (page title **Artifacts · {topic} · IdeaPot**),
reached from the navigation's **Artifacts** (marked **Current location** there,
also on the external handoff, the area's second address) and from the attention
and S-09 links to a draft by a move inside the frame. The header keeps the
topic's purpose, versions, freshness line, **Read again** and **Private
questions**, and offers no content view: the area looks the same in the
exploration and the Official view, and a confirmed form's focus is never
deferred. The artifacts and handoff reads are the frame's: both start on the
first visit of either address and then live with the frame, so drafts,
unconfirmed requests and confirmations survive moving between areas, and the
other screens make no S-10 read before that. A refused topic is the frame's one
refusal screen (**Topic unavailable**), the same on all ten addresses and
naming the topic nowhere; until the first read answers the area says **Loading
artifacts…** (**Artifacts could not be loaded.** with **Read again** when that
read fails), and a later failed read is the header's **Not current** line over
the last read.

The area is an artifact-panel that starts with a **summary**. **What needs your
review** lists, in kind order and for each kind's newest draft only, a draft
whose source is unavailable (**{Kind} draft v… cannot be displayed: a source is
unavailable.**), one a recorded change reaches without naming a part (**{Kind}
draft v…: a recorded change reaches it but names no part, so it cannot be
updated or marked yet.**) and one that needs review, with its affected parts
(**PRD draft v1 needs review: 1 affected part — Premises and evidence.**), each
a link to that draft on the same screen; otherwise **No draft needs your
review.** **Artifact status** gives the current official content (**Official
version … · Decision wording v… is the current official content.**) and each
kind's newest draft (**{Kind} draft v…: Draft.** or **{Kind} draft v…:
Official-marked artifact by … at Topic v….**). **External handoff** counts what
the handoff read holds (**… bundle(s) exported; … recorded as delivered.** or
**No bundle has been exported yet.**, then each export not recorded as delivered
and each delivered export that changed since, linked to its record, or **The
handoff records could not be read.**; **Loading handoff…** until that read
answers) and ends with **Prepare an external handoff**. Then come **Generate a
draft**, the official content with **Open the official content** (the
overview's official content) and **Drafts**, newest first.

A current topic member, related or not,
generates one draft from the topic's current official content by explicitly
choosing exactly one of **PRD**, **UX**, **Architecture**, **Epic** or **Story**
in the **Generate an artifact draft** form, opened in place by **Generate a
draft** (there is no default choice and
no other kind is generated); every member reads the same drafts, newest first,
and anyone can generate the next one. A draft is identified by its kind and its
number: the numbers count per kind, so **PRD draft v1** and **UX draft v1** are
two independent drafts (their history, impacts, comparison and official-artifact
mark never cross), and a new draft of one kind supersedes nothing of another.
The PRD keeps its earlier anchors (`#artifact-draft-1`); every other kind has its
own (`#artifact-draft-ux-1`, `-architecture-`, `-epic-`, `-story-`). All five
share one fixed template of five sections (**Official decision**, **Conditions
and uncertainty**, **Premises and evidence**, **Open dissent and unresolved
points** and **Unconfirmed**) and the same lineage; each has its own title
(`# UX draft`, …) and its own purpose items in **Unconfirmed**, which are always
**Unconfirmed** because no structured input proves them: PRD **Product
requirements**, **Scope**, **Success measures**; UX **Users and context of use**,
**Journeys and interactions**, **Accessibility**; Architecture **System
boundaries and components**, **Interfaces and data flows**, **Quality attributes
and constraints**; Epic **Goals and scope**, **Outcomes and success criteria**,
**Dependencies**; Story **Users and needs**, **Behavior and scope**, **Acceptance
criteria**. Official wording is never classified into one of them.
The draft is composed by a fixed template with no AI from the official wording,
conditions and uncertainty, the explicit premises of that wording and their
dependency chain with each claim's current state and condition and its cited
evidence versions, and the public unresolved objections and disputes of the
topic. A missing value is **Unconfirmed**, never invented, and a premise chain
cut by the existing limits is stated as **Partial perspectives omitted** with its
kind and count. Only inputs every current member may see are used: **Topic
members** materials and public topic claims. Only-me and private-session
material, material shared with some members only and withdrawn or inaccessible
material appear in neither the text, the lineage nor any count.

Every draft is labelled **Draft — not official content** with **Based on
official decision content** (official, wording and agreed topic versions and the
topic version it was judged on) and **Generation is not agreement or fact
verification.** The official wording, conditions and uncertainty are shown under
their own labels, apart from the draft text, with **Open the official content**
(the overview's official content). The draft is never the agreed decision and no
artifact is officialized here. Each draft is a record (`li#artifact-draft-…`)
whose badges, standing, pending parts and **Before**/**After** comparison are in
the default view, while its text (**Draft text (generated, not the official
wording)**) and its **Lineage** are folded detail-disclosures opened on demand.
**Lineage** lists, per template section, each input by kind, its status at
generation, its version and, for people, the handle (or **a former member**);
source, content, claim, material, member and statement ids stay on the server.
Without official content the area says **No official content yet** and **Generate
a draft** is blocked with **Official content is required before generating an
artifact draft.** (it does not open and nothing is sent; a direct request is
refused in the chosen kind's words, for example **Official content is required
before generating a UX draft.**); a topic with no draft says **No artifact
drafts yet**.
Reading re-judges every draft on the current facts: a changed source keeps the
earlier draft and adds **Review needed — sources changed since generation.**,
and a withdrawn input, lost access or an unreadable stored text hides the text
and lineage and shows only **Source unavailable; draft cannot be displayed.**
A removed member or a non-member gets the same `not found` as a missing topic,
also for an earlier request's receipt.

**Artifact impact review** shows, per draft, which recorded changes since its
generation reach which part. It is derived on every read from one topic
snapshot and writes nothing: no new event, no projection, and the draft text,
its lineage and the official, execution and reconsideration records are never
touched. At generation the draft keeps, apart from the text, the topic's
invariants (each with its version, listed under **Premises and evidence**) and,
per part, the client statements the claims of that part cite with the wording
version they cited; a statement's words are never copied and a citation is not
a verification. A part is **reached** only through such a recorded identifier:
a revised invariant the part listed (**Invariant n was revised: version a → b.**),
or a client statement a claim of the part cited that was corrected (**Client
statement n was corrected: wording version a → b.**) or replaced by a later
statement (**Client statement n was superseded by statement m.**, followed along
each later replacement). A recorded reconsideration of the draft's official
record whose cause names no part of the draft, and a change no identifier
reaches, is shown **Affected part: undetermined**, never guessed from similar
wording, the same topic or a version number. Changes from before the draft was
generated are not impacts; a closed reconsideration keeps its earlier causes and
is not a review. A draft recorded before this lineage existed shows only the
recorded reconsiderations, undetermined. Each impact reads **Review needed**
(a person has not reviewed it), **Affected part: …**, **Cause: …**, an optional
reconsideration number and status, **{kind} draft v… · based on official v… ·
generated at Topic v… · current Topic v…** and, when the change has an S-09 row,
**Open the recorded change**, a move to that row in the impact area; a draft without one says **No recorded impacts
for this draft.** On S-09 each row that is such a change lists **Generated
artifact drafts** with **{kind} draft v…** (PRD, UX, …), the same **Affected part**
and **Cause**, and **Open the artifact draft**, which opens that kind's draft; the earlier **Linked artifacts**
(an import's recorded impact) now read **Recorded artifact impact** with
**Affected part: undetermined** and keep their own number and version. A client statement's chain is followed through every later replacement,
including replacements recorded before the draft; a correction of any statement
in that chain after the draft is an impact. If the impacts of a draft cannot be
assessed, S-10 says **Impact assessment is unavailable for this draft.** (S-09:
**Impact assessment is unavailable for generated artifact drafts.**), never
**No recorded impacts for this draft.** Impacts
of a draft that is **Source unavailable** are hidden everywhere. The frame's
artifacts read (once started) and S-09 refresh live, also for client relay changes.

The request carries the topic, official stream and generated stream versions the
member read and a `kind` of exactly `prd`, `ux`, `architecture`, `epic` or
`story`; an empty, unsupported (**Choose PRD, UX, Architecture, Epic or Story.**)
or control-character kind is refused before anything is read or written, and a
request without official content writes nothing. The generated stream's version
is the count of its events, not a draft number, so another kind's write also
makes a stale view a conflict while each kind's newest-draft rules stay apart.
In the form, an empty kind is refused in the browser with **Choose the draft
kind.** on **Draft kind** and nothing is sent, and the server's kind sentences are
shown on that field. Success closes the form, says **{kind} draft v… generated.**
beside **Generate a draft** and moves the focus to the new draft
(`#artifact-draft-…`) once the read holds it. The form's draft, problems and
retained request are the topic frame's, so live updates, the header's **Read
again** and area moves never drop them: while a lost response leaves the outcome
unknown the form stays open with its kind and **Outcome unknown**, and the same
submission resends the byte-identical request (its kind included) and returns
the first receipt, with one draft, while a changed kind sends nothing until it is
confirmed; a conflict keeps the kind with the shared conflict sentence until
**Read again** discards it. Content-free `artifact` notifications (the existing four fields)
go to current members only, and with topic, agreement, claim, material, share,
client relay and concept notifications refresh the frame's artifacts read once
it started, also while the area is away; a coded refusal clears the drafts and
every S-10 form behind the frame's refusal screen.

**Update affected parts** and **Mark as official artifact** act on the newest
draft of one kind (each request names its `kind` and number; the digest of a PRD
request is unchanged and any other kind adds its own). Each kind's newest draft
offers its own **Update the affected parts** (while the current input reaches it)
and **Mark this version as an official artifact** (while it is a draft that can
be shown), each opening its form in place on that draft and submitted by kind
and number (**Update UX draft v2**, **Mark Story draft v1 as an official
artifact**); the update form shows the draft and parts it was reviewed against
(**Your request is for {kind} draft v… as you reviewed it.** with each part and
its cause), and the mark confirmation of one kind never confirms another's. When the current input reaches it, the newest draft lists **What
the current topic input asks of this draft**: each **Affected part: …** with its
**Cause: …**, judged on the server from the parts' recorded lineage and the
inputs each part of the template actually consumes (a new public objection, new
evidence or a re-officialization reaches only the parts that use it). Any
current member, related or not, may update: the request names the reviewed
draft and the topic, official stream and generated stream versions read, never
a part or a cause; the reached parts are rendered again and every other part is
copied byte for byte with its own lineage and basis into a new draft, which is
not official and not marked, while the earlier draft stays as it was. The
updated draft shows **Based on draft …** and, per part, **Changed** or
**Unchanged**, its causes and the exact **Before** and **After** text (or
**Comparison unavailable** when the base can no longer be shown), and every part
says **Rendered in draft …, judged at topic version …**. A current related
member may mark the newest version of a kind after ticking **I reviewed {kind}
draft v… as shown and mark this exact version** (**Confirm review**; a submission
without it reports **Confirm that you reviewed this exact version before marking
it.** on the box and sends nothing); the click confirms that member's review of
that version and does not prove an independent review. For a member the frame's
agreement read shows as not related, **Mark this version as an official
artifact** is blocked with **Only related members can mark an artifact version
as official.** and does not open (while that read is missing, the server
decides). Each draft carries
independent badges: **Artifact status: Draft** or **Artifact status:
Official-marked artifact**, **Artifact status: Superseded** once a newer draft
exists, **Review needed** and **Affected part: undetermined**, always beside
**Official-marked artifact is a member's artifact label, not an official
decision, agreement, or fact verification.** A mark records the member's handle
and topic version (**Marked as an official artifact by … at Topic v….**) and is
kept when the input changes again or a newer draft supersedes the version; the
generated text's own **Draft — not official content** stays as the fact of its
generation. The server refuses an update with nothing reached (**The {kind} draft
already reflects the current topic input; there is nothing to update.**), an
update or a mark with an undetermined scope, a mark of a changed version
(**Review needed: update the draft before marking it as an official
artifact.**), a member who is not related (**Only related members can mark an
artifact version as official.**), a second mark (**This artifact version is
already marked as an official artifact.**) and a source that can no longer be
shown, a stored text that no longer has the template's section boundaries
(**The stored {kind} draft text no longer has the template's section boundaries;
generate a new {kind} draft instead.**), an update whose copied and new parts
together would exceed the lineage limit (**The updated {kind} draft would exceed the
lineage limit; generate a new {kind} draft instead.**) and a draft recorded before
the impact lineage (its scope is always undetermined); a topic without a draft
says **There is no artifact draft yet.** for both commands; an older version or stale
versions conflict, and nothing is written. A version of another kind with the
same number is another draft: it is neither the newest, the marked nor the
affected one.
Marking never writes a decision, agreement, reconsideration, execution or fact
state. Both forms follow generation's: the first edit or submission pins the
draft version and the parts the member reviewed, so a later read never moves
them; success closes the form, says **{kind} draft v… created by the update.** or
**{kind} draft v… marked as an official artifact.** beside its opener and moves
the focus to the new or marked draft. Live updates, **Read again** and area
moves never change or drop the retained request: while an outcome is unknown
the form stays open with its opener, even when the read already shows the
version marked, superseded or without parts (when the kind has no newest draft
any more the form stays above the drafts), and the same submission resends the
byte-identical request (its kind included) (a removed member is refused); a
conflict keeps the form with the shared conflict sentence until **Read again**
discards it. Both use the existing content-free `artifact` notification.

`artifact-update.spec.ts` is a configured Playwright specification with four
tests: a re-officialization, a new objection and new evidence on the conditional
premise each reach only their parts while every other part keeps its bytes, and
a related member's mark leaves S-08 and the official content unchanged; an
undetermined scope, a withdrawn input, a member who is not related, an older
version, a second mark and another topic are refused or protected while a later
change keeps the mark beside **Review needed** and **Superseded** (the mark's
opener blocked for the member who is not related, whose replay of a related
member's request is refused too); and two lost update responses, one whose
reviewed parts live updates replace and one whose parts the reflected read
clears, kept in their open forms and confirmed with the byte-identical request
into one draft, with a lost mark kept in its form after the read shows the
version marked and confirmed once, and a removed member's replay refused. Set
all three tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/artifact-update.spec.ts
```

`artifact-templates.spec.ts` is a configured Playwright specification with four
tests, one for each kind besides the PRD (UX, Architecture, Epic and Story). Each
generates a PRD and then explicitly selects its kind, checks that only that kind
was added with its own number 1 beside the PRD's, that both members read the same
conditions, uncertainty, sources and **Unconfirmed** purpose items, that a new
public objection updates only that kind's open-points part while every other
part keeps its bytes, lineage and basis and the PRD of the same number stays
unchanged and still asks for review, and that a related member's mark of that
kind alone leaves the PRD, S-08, the official content and the topic version
unchanged and is refused for an unrelated member, a second time and for the
PRD that still needs review. The UX test also covers a topic without official
content, the Architecture test the Only-me input and a non-member's identical
`not found`, the Epic test a withdrawn source hiding every kind, and the Story
test a lost generation response kept in its open form with **Outcome unknown**
and confirmed by submitting the byte-identical request again. Set all three
tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/artifact-templates.spec.ts
```

`artifact-impact.spec.ts` is a configured Playwright specification with three
tests: a revised invariant a draft listed reaches only its part live on S-10
and S-09, apart from an imported artifact's recorded impact and a later
unrelated invariant; a corrected and a superseded client statement a claim cited
and an open reconsideration's follow-up cause reach only their parts while the
halted and the unrelated execution stay as recorded; and a draft from before any
invariant, private input, another topic, a withdrawn input, a removed member and
a non-member never show an impact. Set all three tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/artifact-impact.spec.ts
```

`artifact-prd.spec.ts` is a configured Playwright specification with three
tests. Each seeds its own topic with `tracer_owner` and `tracer_observer` as
related members and `tracer_consultant` as a member who is not related, a
conditional premise chain with public versioned evidence, an **If premise**
claim, an unresolved objection and Only-me material, and takes it to official
version 1 through S-07 and S-08. The first generates the PRD, read alike by an
unrelated member with the same lineage and labels live and with the S-08 panel,
the official content and the topic version unchanged; the second proves
refusals without official content, for unsupported and control-character kinds
and for non-members, no Only-me or private-session input behind a public
fence, and a withdrawn input hiding the text; the third confirms a lost response
kept in its open form with the byte-identical request through live updates and
the header's **Read again**. Set all three
tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/artifact-prd.spec.ts --repeat-each=2
```

`artifact-area.spec.ts` is a configured Playwright specification. Its four tests
cover the artifacts area and the external handoff as screens of the topic frame
(see the list above). Each seeds its own topic with `tracer_owner` and
`tracer_observer` as related members and `tracer_consultant` as a member who is
not related, takes it to official version 1 with a linked premise, generates
**PRD draft v1** and revises an invariant it lists so that it needs review. Set
all three tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/artifact-area.spec.ts --repeat-each=3
```

### S-10 external handoff preview

**External handoff** is the artifacts area's second address,
`/topics/<topic-uuid>/handoff`, reached by **Prepare an external handoff** at the
end of the artifacts summary (and by the attention links to a record) by a move
inside the frame; the navigation keeps **Artifacts** marked as the current
location and **Back to the artifact drafts** returns. It shows the same handoff
lines as the artifacts summary, then **Choose what to hand off**, which opens the
form **Choose the handoff** in place, the preview, the export area and the
records. A current topic member, related or not, chooses an **External target** (one line,
1–200 characters), a **Purpose** (1–2000 characters) and 1–32 items, confirms
for each item that it and the lineage listed with it may be shared outside, and
reads **Preview bundle**: which items the bundle would include, why every other
item is left out and the bundle itself. **A preview is a read: nothing is
exported, sent or recorded** — no ledger event, content, receipt, attention
item or notification, no credential and no external endpoint. A handoff grants
no permission to write to or execute anything in IdeaPot, and copies given
outside cannot be recalled. Only **Export bundle** under a shown preview
records anything (see [S-10 handoff export and delivery](#s-10-handoff-export-and-delivery));
there is never a send button.

The items are a closed set of four: the current **Official record v{n}**, the
newest **{PRD, UX, Architecture, Epic, Story} draft v{n}** of each kind, a
**Concept {n}** with all its current meanings, and an active **Relation {n}**.
Visibility inside the topic is only a necessary condition, never a sufficient
one: an item is included only when the member confirmed it in this request, it
is the current version the member chose (a concept's meanings and their
versions, a relation's version, the official version, the draft number), it is
neither withdrawn nor unreadable, its lineage is in the same bundle (a draft
needs the official record it is based on, a relation both related concepts) and
it, and every recorded input of its lineage, is visible to every topic member
and still at the version cited. Eligibility is provenance-closed: a concept or
relation citing any material that is not written for every member (Only-me,
Registrant's own, shared with some members only by S-04) is not a candidate for
anyone and a request that names it is the one `The selection changed…`
refusal, never a partial inclusion with the citation removed; the official
content (and the drafts built on it) is not offered when a premise or open
point claim it lists cites such a material. A cited source that was withdrawn
or can no longer be read leaves the item **Unavailable**; one revised since the
meaning cited it needs review. The candidate list and counts are the same for
every member. Private-session inputs and everything derived from them are never
inputs at all.
The reasons, in the order the judgement applies them, are fixed:
**Not included: {title} is private or Only me and is never shared externally.**,
**a source was withdrawn or can no longer be read.**, **review needed — its
sources changed since it was generated.** or **it changed after you chose it.
Check it and confirm again.**, **also select and confirm the official record it
is based on.** or **both related concepts.**, and **external sharing was not
confirmed for this item.** A non-member, a removed member and a missing topic
get the same `not found`. After any valid preview, only the member whose own
Only-me material keeps something out reads one **Not included: {title} is not
shared with every member so it is never shared externally.** row per source,
titled by the source; no other member sees a title, count or placeholder.

An official record that is under reconsideration or no longer current is not
left out: its state travels with it. Conditional assumptions, **If premise**
claims, uncertainty, conditions, the draft and **Official-marked artifact**
marking, the team's agreement (a count of agreeing members, never who) and the
client's review are separate fields and nothing is inferred from another.

The bundle is typed JSON, schema version 1 (`ideapot.handoff-bundle`), pretty
printed in field-declaration order with every optional field as `null`: the
`handoff` (target, purpose), the `topic` (title, current purpose, the context
version the preview was judged on), the `allowed_scope` (the included item
keys `official-record-v{n}`, `{kind}-draft-v{n}`, `concept-{n}`, `relation-{n}`,
`grants_write: false`, `grants_execution: false`, `recallable: false` and the
notice), the states notice, the `official_record` (wording, conditions,
uncertainty, agreement, client review, invariants, premises with their evidence
titles and versions, open points), the `artifacts` (stored body and recorded
lineage by section and source), the `concepts` (term, every current meaning
with its text and the sources every member can see) and `relations` (kind, both
ends with the recorded and the current meaning version, condition), and the
`omissions` the existing limits caused (kind and count). It holds no UUID, no
person handle and no time. The same snapshot and the same request give
byte-identical JSON and the same lower-case hex SHA-256 of those bytes for
every member and whatever the order the items were chosen in; a bundle over
2 MiB is refused. A source that is not common-visible is dropped from the
bundle for everyone; only the member whose own Only-me material a meaning cites
reads the one **Not included** row naming it, and no other member's response
or screen has its title, a placeholder or a count.

The preview takes one workbench snapshot and one light access recheck; the
recheck also compares the ledger position, so a concept correction, a relation
retraction or any other write landing meanwhile is **Not previewed**. Free text
members wrote (meanings, claims, bodies) is carried as written: only structural
identifiers are kept out of a bundle, not words. A submission of **Choose the
handoff** checks the target, the purpose and the items at once in the server's
words and sends nothing while one fails (**Not submitted: N field(s) need
attention.**, each problem on its field, the focus on the first); the server's
refusal of a field is shown on that field. The result arrives in
`section#handoff-result`, which takes the focus unless a field is being edited,
and names in a permission-panel (**Who receives this and what it allows**) the
**Recipient** and **Purpose** as entered, **What is included** (**Only the items
you selected and confirmed**), **What it allows** (**Reading only; it grants no
permission to write to or execute anything in IdeaPot**) and **Copies**
(**Copies given outside cannot be recalled**). After a
result, a relevant live change (topic, agreement, claim, material, share, client
relay, artifact or concept) only shows **The topic changed after this preview.
Preview again before relying on it.**; the frame's handoff read refreshes the
candidates (also while the area is away) while
the selection survives by item identity: an item whose official, draft or
relation version (or a concept's meanings) moved on stays chosen as it was
chosen but loses its confirmation, so the next preview shows the server's
**it changed after you chose it** row instead of the choice disappearing; an
item gone from the candidates is dropped. Only a relevant change of this topic
marks the result (a reconnect or access recheck does not), the confirm box is
disabled until the item is chosen, **Previewing the bundle…** shows while a
preview is in flight, and any edit removes the result and the export area it
no longer belongs to. A lost response is answered by pressing **Preview
bundle** again; a topic that advanced while preparing is **Not previewed: the
topic changed while preparing the preview. Preview again.** Losing access drops
the candidates, the selection and the result at once behind the frame's refusal
screen (**Topic unavailable**).

`handoff-preview.spec.ts` is a configured Playwright specification with three
tests. Each seeds its own topic with `tracer_owner` and `tracer_observer` as
related members and `tracer_consultant` as a member who is not related. The
first chooses and confirms an official record (conditions, uncertainty and an
**If premise** premise), a PRD draft, two concepts and a relation, leaves one
unconfirmed, and checks the included and excluded wording, the JSON fields and
states, the SHA-256 recomputed from the exact bytes shown, no UUID in the
screen, the responses or the JSON, the topic version and the change events
unchanged by previewing, and a lost response recovered by previewing again; the
second keeps an Only-me meaning source out of every bundle while only its owner
reads the reason and every other member gets the same bytes, a non-member gets
`not found`, and a draft without its official record or with a withdrawn source
is left out with its reason; the third shows only the stale banner after
another member's meaning correction reopens the official record, leaves the
changed concept out as stale on the next preview with the reconsideration state
kept, and drops a removed member's retained result behind the frame's refusal
screen. Set all three tracer
passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/handoff-preview.spec.ts
```

### S-10 handoff export and delivery

Under a shown preview, the export area (`section#handoff-export`, absent before
a preview and after an edit) reads **Exporting records the
target, purpose, items and SHA-256 of this bundle for every topic member to see.
IdeaPot never sends it anywhere; you give it to the recipient yourself.** and
offers **Export bundle**, the only way to export. It is blocked with **Confirm every chosen item and
preview again before exporting.** while the shown preview leaves a chosen item
out. Pressing it sends exactly the request the preview was made with plus the
bundle SHA-256 shown, under a fresh command id. **The server judges the choice
again at the time of export**, on its own snapshot and with the same judgement
as the preview, and records nothing unless every chosen item is still included
and the rebuilt bytes have exactly the previewed SHA-256: otherwise **Not
exported: some chosen items can no longer be included. Preview again to see
why.** (for example after a source was withdrawn), **Not exported: the bundle
changed since your preview. Preview again before exporting.** (for example after
another member corrected a meaning) or, when the topic moved while exporting,
**Not exported: the topic changed while exporting. Preview again.**, each on the
export area's status line.

An export records one `Delivery` ledger event on the topic's own delivery stream:
the export number, the topic version the bundle was judged on, the schema
version, the bundle SHA-256, the target, the purpose and the bundle text, the
carried items with their versions and the inputs they were built from. It does
not move the topic version, and every current member's stream gets one
content-free `delivery` notification. The answer (`section#handoff-export-result`,
focused unless a field is being edited) shows **Exported**, **Exported
as export {n}. Bundle SHA-256: {hex}**, the exported bytes and **Download JSON**
(the exact bytes as `ideapot-handoff-export-{n}.json`, no byte-order mark or
added line break) and **Copy JSON** (**Copied.**, or, without a usable
clipboard such as on a plain-HTTP origin, **Copy failed. The JSON is selected;
copy it with your keyboard.**, or **Copy failed. Select the JSON and copy it
with your keyboard.** when the browser could not select it either).
**Downloading and copying are not recorded**, and **Exported is not delivered.
After you give this file to the recipient, record the delivery below.** until a
delivery statement for that export is recorded. The bytes are shown only right
after the answer: a later change of the topic that can alter what was judged
(not a `delivery` notification), the header's **Read again** or a failed read replaces them with
**Recorded as export {n} earlier. The topic has changed since, so the bundle is
not shown again. Preview again to export the current version.**

**Exports and deliveries** lists the newest 20 exports first (**Showing the
latest {shown} of {total} exports.** when there are more; **The handoff records
could not be read.** instead of the empty state when the read could not read
them) and **the records are
visible to every current topic member**, read on the same snapshot as the
candidates and refreshed live on `delivery` notifications, which
never mark a preview stale. A row reads **Export {n} — Topic v{v} — {k} items —
exported by {handle} at {YYYY-MM-DD HH:MM} UTC**, **Target:**, **Purpose:**,
**Items:** (**Official record v{n}**, **{kind} draft v{n}**, **Concept {n} ({m}
meanings)**, **Relation {n} v{v}**), **SHA-256:** and **Not recorded as
delivered.** or **Delivered on {YYYY-MM-DD} (recorded by {handle} as delivery
{d}).** Above the rows: **A delivered bundle grants no permission to write to or
execute anything in this product, and delivered copies cannot be recalled.** —
**no permission and no recall**. A non-member, a removed member and a missing
topic get the same `not found` and see no record, target or purpose.

An undelivered export's row (`li#handoff-record-{n}`) offers **Record the
delivery**, which opens the form **Record the delivery of export {n}** in place
on that row: **Delivered on** (a date) and **I gave exactly this exported file (SHA-256
{first 12 hex}…) to the recipient named in its target.**, with **IdeaPot
records only what you state. It does not send, track or confirm delivery
itself.**, submitted by **Record delivery**. **The product neither sends the file nor confirms its delivery**: it
records only the member's statement, as a second `Delivery` event with the day
(UTC midnight) and who stated it, without judging the items again. The browser
refuses before sending, every problem at once on its field with the focus on
the first, in the server's words and comparing UTC days (today is
the UTC date of the browser's clock), **Enter the delivery date.**,
**The delivery date cannot be later than today.**, **The delivery date cannot be
earlier than the day of the export.** and **Confirm that you gave exactly this
file to the recipient.**; the server checks the same and decides (today with one
day of leeway), and its refusals are shown on the form. An export has at most one delivery statement: **This export is already
recorded as delivered.** **A recorded delivery cannot be corrected or
revoked.** A recorded statement closes the form, says **Delivery of export {n}
recorded.** and moves the focus to the row, whose opener is then gone.

Both commands keep their exact request until the server settles it. A lost
export leaves the export area with **Outcome unknown** on its status line and
**Export bundle**, even when no preview is shown any more; a lost delivery
statement keeps its row's form open with the date, the confirmation and
**Outcome unknown** (also when the row is no longer among the shown records or
already reads as delivered). The header's **Read again**, live updates, area
moves and the access-recheck frame an event-stream reconnect starts with do not
clear an unresolved request: both are kept in the application layout above the
route's access reset, and after a reconnect the row's form opens again with the
kept date and confirmation; a full page reload does clear them. The same
**Export bundle** or **Record delivery** sends the byte-identical request and
returns the original record, while an edited delivery form sends nothing until
the earlier statement is confirmed. A retried export whose bytes today's topic no
longer builds answers **Recorded as export {n} earlier. The topic has changed
since, so the bundle is not shown again. Preview again to export the current
version.** Losing access drops the retained requests, the exported bytes and the
records at once behind the frame's refusal screen (**Topic unavailable**).

`handoff-delivery.spec.ts` is a configured Playwright specification with four
tests. The first two seed an officialized topic with `tracer_owner` and
`tracer_observer` as related members and `tracer_consultant` as a member who is
not related; the last two seed a topic with `tracer_owner` and `tracer_observer`
where `tracer_consultant` is no member. The first exports a previewed official
record, PRD draft, two concepts and relation whose export response is lost,
survives an event-stream reconnect's access recheck and is confirmed by the
export area's **Export bundle**, and checks that the downloaded file and its name, the copied
text, the shown bytes and the SHA-256 (recomputed in the test) are the
preview's, that one export is recorded without moving the topic and appears
live on the other member's screen, and that a lost delivery statement, after
another reconnect, is confirmed by its row's reopened form with the
byte-identical request and gives both members the same row; the second refuses
an unconfirmed item, a bundle changed by another member's meaning correction and
an item left out by a withdrawn source without any record, refuses impossible
delivery dates in the browser with every problem at once and without a request, and replaces the shown bytes
with the record's number when a source is withdrawn after an export; the third
removes the exporting member while the export's outcome is unknown, so **Export
bundle** reaches the server and the frame's refusal screen follows with no second
record, and shows the removed member and a never-member no record, target or
purpose while the remaining member still reads them; the fourth copies through
a clipboard that accepts (**Copied.** with the exact JSON), shows that the
member's own `delivery` notification never marks the preview stale, refuses a
delivery statement that another member's statement already recorded on its row,
keeps both unknown requests through failed reads that drop the exported bytes,
and confirms a lost export the topic no longer builds by its number alone. Set
all three tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/handoff-delivery.spec.ts
```

### S-10 changes since delivery and re-delivery

A delivered export is never edited, retracted or hidden. Under each export that
has a recorded delivery, **Delivered version vs current** compares what the
export recorded (its items with their versions and the inputs the bundle was
built from, and where the export stands in the ledger) with the topic now. The
comparison is **derived on every read from the recorded facts and stored
nowhere**; the SHA-256 only names the exported bytes (it moves with every topic
version) and never decides whether something changed. An export without a
recorded delivery is not compared. The block reads **Only recorded changes to the
delivered items are compared.**, then **No recorded change to the delivered
items since export.** or **Changed since delivery. The recipient still has the
delivered version.** with one row per change, in a fixed order (the official
record, the drafts by kind, concepts, relations, then lost sources):
**Official record v{n} was replaced by official record v{m}.**, **... is under
reconsideration.** (only a reconsideration opened after the export counts),
**{Kind} draft v{n} was followed by draft v{m}.**, **... was marked as an
official-marked artifact after delivery.**, **{Kind} draft v{n} needs review:
{cause}** with **Affected part: {heading}** or **Affected part: undetermined**
(the cause is a fixed sentence of numbers only, as the artifact update records it, never a
title, a reason or an excerpt; only causes recorded after the export that every current
member can see count, so a cause only a registrant can see changes no row; the part rows
are kept next to **can no longer be read here.**),
**Official record v{n} is no longer current.** (the record is no longer the current
official record; a change of the topic that records no cause is none of the rows),
**{Kind} draft v{n} can no longer be read here.**, **Concept {c} meaning {m}
was corrected from v{p} to v{q}.**, **Concept {c} has a new meaning {m}.**,
**Relation {r} was corrected from v{p} to v{q}.**, **Relation {r} was
retracted.** and **Sources used by {item} were withdrawn or can no longer be
read here: {k}.** (how many distinct recorded sources of that item, never a
title or text). A change outside this list is not guessed. When the comparison
cannot be assessed it reads **The comparison with the current topic is
unavailable. Reload the handoff.** and never "no change". Every current member
reads the same rows; a removed member and a non-member get `not found`.

Every delivered record also says **IdeaPot did not notify anyone outside and
cannot recall, change or delete copies already given outside. A re-delivery adds
a new copy; it does not replace earlier ones.** and, when a recorded source was
withdrawn or can no longer be read, **Withdrawing or deleting something here does
not remove it from copies already given outside. How long records are kept and
how they are deleted is not decided yet.** (the retention rule is an open
question; nothing here deletes or expires a copy or a stored bundle). Nothing is
sent, exported, delivered or linked because of a change, and a change sends no
`delivery` notification.

**Prepare a re-delivery** appears on the latest delivered export of a chain. It
opens **Choose the handoff** as a re-delivery: the target is the earlier export's and
cannot be edited, the purpose is the earlier one and editable, and every earlier
item that is still offered is chosen at its **current** version with **every
confirmation cleared** (**Re-delivery of Export {n} to the same external
target. Choose and confirm every item again; nothing carries over from the
earlier confirmation.**; an earlier item that is no longer offered reads
**Delivered before but not available now: {item}**). **Cancel re-delivery**
leaves the mode. The preview adds **Compared with Export {n}** (**Delivered:
{old} → Now: {new}**, **Delivered: {item} → Not included**, **New: {item}**,
**Unchanged: {item}**, and **This bundle is identical to the one delivered as
Export {n}.** without blocking the export). The export is the ordinary export
(same judgement, same bytes, schema version 1, nothing about the earlier export
in the bundle) with the earlier export number in its request; it records
`HandoffExported` and, in the same atomic batch, one `HandoffRedeliveryLinked`.
The server checks, on the same snapshot, that the earlier export is delivered,
that no export linked to it is delivered yet and that the target text as typed
(not trimmed) is byte-identical to the earlier export's (**Export {n} can't be re-delivered because its delivery was
never recorded.**, **Export {n} was already re-delivered as Export {m}. Start
from the latest delivery.**, **A re-delivery goes to the same external target as
Export {n}. Start a new handoff for a different target.**). The chain is linear:
of the exports linked to one export only the first delivery statement is
recorded (**Export {n} was already re-delivered by another export. Reload the
handoff.**); the other undelivered exports linked to that earlier export read
**Its delivery cannot be recorded because Export {k} was recorded as delivered.**
and offer no delivery form. The link is shown as **Re-delivers Export {n}.**, **Re-delivered as
Export {m}.** and **A re-delivery was exported as Export {m}; its delivery is not
recorded yet.**, and the earlier export's own lines stay byte-identical. A lost
export response is confirmed by the export area's same **Export bundle** with the
byte-identical request (the earlier export number included) and records one link.

`handoff-redelivery.spec.ts` is a configured Playwright specification with three
tests (see the list above); set all three tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/handoff-redelivery.spec.ts
```

### S-10 attention links

The attention list (S-01 and S-02, see **Attention list and personal
notifications**) links into S-10 for three items: a draft that needs review
(`/topics/<topic-uuid>/artifacts#artifact-draft-{n}`, scrolled into view once the
frame's artifacts read first draws it), an export whose delivery is not recorded and a delivered
version that changed (`/topics/<topic-uuid>/handoff#handoff-record-{n}`, the record's
`li#handoff-record-{n}`, scrolled into view the same way; live re-reads never
scroll). The links are moves inside the application (`InAppLink`), so from a
topic screen they stay in the topic frame. The attention items add no read,
command, notification kind or persisted record to S-10, and S-10 itself shows
nothing new for them: its standing, recorded impacts, delivery records and
comparison are the facts the items are derived from.

`artifact-attention.spec.ts` is a configured Playwright specification with three
tests (see the list above); set all three tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/artifact-attention.spec.ts
```

### S-06 concepts and meanings

**Concepts** (S-06) is the topic frame's fifth screen, at
`/topics/<topic-uuid>/concepts`, listed in the navigation under **Other areas**
after **Artifacts** and marked there as the current location while it is open
(page title **Concepts · {topic} · IdeaPot**). Moving to it from another topic
screen, or back, is a move inside the frame: the context header with its one
**Read again**, the private panel and every draft stay. The concepts read is the
frame's: it starts the first time the screen is opened and then lives with the
frame, so the other screens make no concepts read before that (S-02 gets only the
navigation link: no extra read, no live subscription and no new always-rendered
section). The screen, headed **Concepts and relations**, is a relation-list that
leads with a **Summary** of what the read holds: **Concepts: {n} · meanings:
{m}**, each concept with several meanings (**“{term}” has {n} separate
meanings.**, linked to its record), the relations in force, with a condition and
retracted, the active links, and each meaning whose correction reached the
decision or left linked claims to review, with **Review the impact** to its
recorded change on S-09 when one was recorded (a topic without concepts shows **No concepts in this
topic yet.** instead). Then come **Conditions and if premises are not verified
facts.**, **Create a concept**, the concept records and **Relations and links**.

Any current topic member, related or not, records what a term means through
three forms, each opened on demand in place by its own button: **Create a
concept** opens **Create concept**, which makes a new concept and its first
meaning, **Add a meaning** (in a concept's record) opens **Add meaning**, which
adds a new independent meaning under that concept, and **Correct this meaning**
(in a meaning's record) opens **Correct meaning**, which records a new version of
that meaning with a **Correction reason** and starts from its current text and
still-selectable sources. The same spelling is never merged: a second concept
named like the first stays a second concept, and every meaning keeps its own
number. Concept numbers and meaning numbers are separate topic-wide handles
(**Concept 1**, **Meaning 2**), and a version is named by its concept, meaning and
version number. A meaning shows its current version and, inside the
**Previous versions** detail-disclosure (opened on demand, newest first), every
earlier one, each with **Recorded by** (a handle, or **a former member**), its
**Correction reason** from version 2 on and its **Sources**. A correction adds a
version: it never overwrites an earlier version or another meaning, and it keeps
the original recorder.

The nine S-06 forms (these three and the six below) are on the shared form
conventions: the opening button carries `aria-expanded`, a closed form is hidden,
never unmounted, and every problem the input alone decides is shown at once on
its control with the server's sentence and **Not submitted: N fields need
attention.**, the focus on the first and nothing sent. A confirmed record closes
the form with its own sentence beside the button (**Concept recorded.**,
**Meaning added.**, **Meaning corrected.**) and moves the focus to the new or
changed record (`#concept-{n}`, `#meaning-{m}`) as soon as the read holds it; a
confirmation that arrives after the screen was left closes the form without
moving the focus. The drafts, problems, status lines and unconfirmed requests
are the topic frame's: they survive a move to another screen, a closed form and a
failed read, and a coded refusal of the topic clears them all.

Recording a meaning is not agreement or verification, and the screen says so.
The **Term**, **Meaning** and **Correction reason** are content the member
writes and saves on purpose for every current topic member; each form shows
**This term, meaning and correction reason will be visible to all current topic
members.** immediately before its save action. Nothing from a private AI
session or an Only-me material is copied, suggested or generated into them. A
term is one line of 1–120 characters, a meaning 1–4000 and a reason 1–1000
characters (after trimming; raw control characters are refused before the text
is trimmed, a meaning and a reason may hold line breaks), checked in the browser
with the server's limits and wording before anything is sent. No relations,
claims, decisions, AI use, export, migration or deletion are part of S-06.

A meaning version may list up to ten **Sources** the recorder chose
explicitly: material candidates, shown by title and **Source version**, and
client statements by their S-11 number and **Source version**. A correction form
starts with the sources of the version it corrects that are still selectable
(a statement at its cited version, a material that has not moved on from the
cited version) and records the whole new list. A material is chosen by a number
that is valid only together with the candidate snapshot of the read it came
from: every command carries that snapshot, and a changed snapshot, a stale
meaning version or a source that is withdrawn or not the viewer's to use is a
definite conflict (the shared **Not committed: Context changed since you loaded
it; reload to compare. Your inputs are retained.**, with the draft kept until the
header's **Read again** starts the form again from the current read) or the
server's **The selected source is unavailable.** on **Sources**. A choice the
draft is pinned to that the read no longer offers stays chosen as **Chosen
earlier, no longer offered** and is sent as pinned, so the server refuses it as a
conflict. An Only-me
material another member chose is absent from every other viewer's sources and
candidates, without a placeholder, count, title, number or version, and after
its withdrawal or any access loss from its owner's view too; the **Sources**
block is rendered only for a version that lists a source the viewer may use,
and the shared meaning text stays as the member wrote it. No account, material,
event or content identifier is read or shown.

A response lost after a commit never loses the request: the form stays open with
its inputs and **Outcome unknown: the result could not be confirmed. Your inputs
are retained; submit again to confirm (the same request is reused).**, and the
frame keeps the exact request, including its sources and candidate snapshot and
the meaning version it was drafted against, through live updates, the header's
**Read again**, a move to another screen and a changed candidate set. Submitting
it unchanged resends the byte-identical request (a removed member's replay is
`not found`); a changed input is not sent (**The earlier submission is not
confirmed yet. Submit it unchanged to confirm it before changing anything.**),
and only a definite conflict starts a new command. While the frame lives, the
concepts read follows content-free `topic`, `concept`, `material`, `share`,
`client_relay`, `claim` and `agreement` notifications, also after the screen is
left. A failed refresh keeps the last read without material source titles or
candidates while the header says it is not current; a failed first read says
**This topic's content could not be loaded.** with **Read again**; and a coded
refusal is the frame's one refusal screen on all five addresses, dropping the
concepts and every draft at once.

`concept-meanings.spec.ts` is a configured Playwright specification with three
tests: two members record independent meanings of the same spelling and an
independent concept with their sources, authors and versions, and one corrects
the other's meaning with a reason and a new source while the earlier version and
the unrelated meanings stay; an Only-me material chosen as an explicit source is
shown only to its owner while it is current, never to another member or a
non-member in a response or the DOM, and nobody sees it after its withdrawal,
apart from the shared meaning text; and lost creation, add-meaning and
correction responses keep their forms open with the inputs and are confirmed by
submitting the byte-identical request again through live updates, the header's
**Read again**, a move to another screen and back and a changed candidate set
into one concept and one correction, with a removed member's replay refused as
`not found`. Set all three tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/concept-meanings.spec.ts
```

### S-06 relations and links

Below the concept list, **Relations and links** (`section#relations-links`) lets
any current topic member, related or not, record how two meanings relate and
tie a meaning to what the team already holds, through six forms opened on demand
like the meaning forms: **Record a relation** and **Link a meaning** below their
lists, and **Correct this relation**, **Retract this relation**, **Correct this
link** and **Retract this link** in each row that is not retracted. Their
choices start at **Choose explicitly**, and a correction starts from the row's
current ends, type, target, condition and sources. A **relation** is directed and
typed: **Depends on** (the first meaning depends on the second), **Disputes**
(the first disagrees with the second) or **Related to** (the first is recorded
as related to the second). Each end is a meaning **at the version the member
chose**; the screen writes the direction as a sentence whose ends link to the
meanings on the same screen (`Concept 1 “Account” · meaning 1 · version 1 depends
on Concept 2 “Order” · meaning 2 · version 1`).
Nothing is reversed, inferred or followed: A depends on B never creates B
depends on A, a same-spelling meaning is never merged in, and a cycle (A → B
and B → A) is allowed and shown as its two direct rows. A meaning is never
related to itself (any version), and an active relation with the same from
meaning, to meaning and type is refused as a duplicate whatever its versions,
condition or sources (**That relation is already recorded. Correct the existing
relation instead.**); a retracted relation frees its key and the same relation
may be recorded again as a new one with a new number.

A **link** ties a meaning (again at an exact version) to a **claim**, the
topic's **decision wording**, its **official record** or a **client statement**
at the version the member chose. A link is context a person recorded: it gives
the target no evidence, changes no claim state, agrees nothing and verifies
nothing, and it writes nothing to the claim, decision, official or client relay
streams. The four target kinds are separate identities: the same number or
version of a claim, a wording, an official version and a statement are never
confused, and one meaning links to one target once while it is active. A relation or a link may carry a
**Condition (optional)** (1–4000 characters; empty is no condition; raw control
characters are refused before trimming) and the same chosen **Sources** as a
meaning (at most ten, the viewer's current candidates). **Conditions and if
premises are not verified facts**, and the screen says so: a claim that is a
conditional assumption or an if premise is shown with its state and condition
exactly as the claim holds them, and the decision's conditions and uncertainty
as the wording holds them.

Every relation and link has its own versions. A correction replaces the whole
value with a required **Change reason** (1–1000 characters) at the version the
member read; a retraction closes it with a reason. Nothing is overwritten: the
first author, every version with its recorder and reason, each version's
sources and the retraction (**Retracted**, the closed version, who and why)
stay, **Previous versions** (a detail-disclosure opened on demand) lists the
earlier ones newest first, and a
retracted relation or link takes no further correction or retraction. Both ends
of a relation, and the meaning of a link, must be **the current version** of
their meaning when the command is judged; a meaning corrected in the meantime is
a definite conflict, never silently rebased, and the form's explicit choice of
the new version is what records. A recorded relation or link keeps the version
it chose.

A relation or link row shows its own **Version**; a link's target shows **Recorded version** (the target's version when linked), **Current
version**, **Changed** when the target has moved on and **Superseded** when a later
client statement superseded the linked one. The official record is offered as a
new target only while its standing is **Current**. The target's text,
claim state, condition, uncertainty and the official record's standing are
shown as the target's own history gives them for the recorded version (an
earlier client statement wording shows its own quote, never the current one); a
recorded version the history does not hold makes the read `Unavailable`. A claim is named by a number of the viewer's snapshot
(claims in internal order), the decision and the official record by their
version, a statement by its S-11 number; no claim, member, event, content or
link identifier is read or shown, and a link's number is valid only with the
`link_snapshot` of the read it came from. A linked claim is drawn as a
claim-record (`data-component="claim-record"`) from the S-06 read's own values:
its number, text, state, condition and versions, never an identifier. Each link
leads to the screen that holds its target: **Open claims in the topic** to
evidence and claims, **Open the decision in the topic** to the decision screen and
**Open the official record in the topic** to the overview (moves inside the
frame), **Open client statement {n} in client relay** to the client relay (a
document load). The S-06 read carries no claim or material identifier, so this
is area-level: it does not land on the single claim or statement.

Privacy follows the sources and the viewer: a relation is shared topic content;
only its sources depend on the viewer, so an Only-me material another member
chose is absent from every other viewer's relation, link and candidate lists
(no placeholder, count, title or number) and, after its withdrawal or any
access loss, from its owner's view too. A link the viewer may not see is absent
without an empty state, a count or a number: the link list renders nothing at
all when there is none. The shared rows are otherwise identical for every
member, and hidden activity never moves another viewer's candidate, link or
target snapshot. A non-member, an unknown topic and a removed member's replay
are the same `not found`.

Commands judge on one snapshot after the member check and replay an identical
retry (same key, same input) only for a current member, before any target or
source is resolved; another digest for the key is a `Conflict`. A command that
chooses a target or a source is pinned to the read it chose from
(`candidate_snapshot`, `target_snapshot`, `link_snapshot`, the row's version):
a candidate set, a target version or standing, a link set or a version that
moved is a definite conflict (the shared conflict status above) or the server's
own sentence on its field (**The selected target is unavailable.** on **Linked
target**, **The selected source is unavailable.** on **Sources**); every such
command declares the stream that owns the target
and the cited source streams and holds the topic-wide snapshot guard, while a
retraction and a relation without sources declare only the topic and concept
streams. A response lost after a commit never loses the request: the form stays
open with its inputs, a correction or retraction stays offered while its outcome
is unconfirmed (even once the read shows the row retracted), and submitting it
unchanged resends the byte-identical request through live updates, the header's
**Read again**, a move to another screen and a moved target set. A confirmed
record closes its form (**Relation recorded.**, **Relation corrected.**,
**Relation retracted.**, **Link recorded.**, **Link corrected.**, **Link
retracted.**) and moves the focus to its row; a retracted row offers neither
button again. The concepts read follows `claim` and `agreement` notifications
too, so a target that moved on shows
**Changed**. Recording, correcting or retracting a relation or link does not
agree, verify, sort, reopen a discussion, register an execution, raise
attention, feed an AI or leave the system; what a later meaning correction
reaches through the links is described under S-06 correction impact.

`concept-relations.spec.ts` is a configured Playwright specification with three
tests: two independent meanings get a conditional directed relation (its
reverse a separate relation, a correction and a retraction with their reasons
and a recreated key) and links to a claim, the decision wording, the official
record and a client statement, while a moved target shows the recorded version
and state beside its current version and nothing is inferred; an Only-me source
is seen only by its owner, hidden activity moves nobody else's numbers, a
non-member and a removed member are refused with the same `not found`, and
nothing shows after a withdrawal; and a lost response to each of the six
commands keeps its form open with the inputs and is confirmed by submitting the
byte-identical request again through live updates, the header's **Read again**,
a move to another screen and back and a moved candidate or target set. Set all
three tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/concept-relations.spec.ts
```

### S-06 correction impact

Correcting a meaning (**Correct meaning**) follows the links that were active on
that meaning at the corrected version, by identifier only: nothing is inferred,
followed transitively or compared by spelling, and a link, relation or
correction recorded later never changes what an earlier correction reached.
Every version from 2 on shows a **Correction impact** section
(`section#meaning-{m}-v{n}-impact`, also on earlier versions under **Previous
versions**; `correction_impact` in the read, omitted for version 1) with
`data-correction-decision` `reached`, `undetermined` or `not_reached`. With
links it lists **Recorded links at the earlier meaning**: each linked claim as a
claim-record by the read's claim number and the claim version the link recorded
(**Linked claim … v…**), an excerpt, the claim's state and condition at that linked version
(**Claim state: …**, **Condition: …**, so a conditional assumption or an if
premise never reads as an unqualified statement) and **Review needed** or
**Reviewed since**; a link since corrected to the corrected meaning or
retracted no longer asks for a review and shows neither
(`data-claim-review="not_applicable"`). Then come **Decision
wording v…**, **Official record v…** and **Client statement … v…**, the one-step
**Dependent meaning …** lines of active **Depends on** relations, and **Decision
impact: reached**, **Decision impact: undetermined** (a linked claim is outside
a premise chain that was cut short) or **Decision impact: not reached by
recorded links; other dependence is not known.** Without links it says **No
recorded links reach claims or decisions; other dependence is not known.**,
never "no impact". A correction that reached the decision also shows
**Opened reconsideration …** or **Joined open reconsideration …** and **Open
the recorded change** (S-09), and the form's confirmation sentence is **Meaning
corrected. Linked decision context changed.** once the read shows that change. A
correction recorded before story 7.7 shows the reach derived from its links
but no recorded change, no reconsideration and never **Meaning corrected.
Linked decision context changed.** Generated
artifact drafts whose part lineage names a linked claim are listed under
**Generated artifact drafts** with the same lines as S-09 and S-10 (**Affected
part: …**); **Generated artifact drafts could not be assessed.**
(`p#meaning-{m}-v{n}-impact-generated-drafts-unavailable`, `role="status"`)
replaces a list that could not be read, and after a failed refresh replaces
the list the earlier read showed (the viewer may have lost those drafts). An
open S-10 refreshes live on concept changes, so a part a correction reaches
shows **Review needed** without navigation.

The decision is reached when a link names the current decision wording, the
current official record or a claim in the premise chain of the current wording
or of the current official wording. Only then does the same atomic commit record
the `ConceptCorrected` topic context advance and, with an official record and no
open reconsideration, open a reconsideration with the execution judgment
requests (5.8, 5.9); an open reconsideration is joined. Every other correction
writes only the concept stream: the topic version, S-07, S-08 and S-09 stay, while
a linked claim still asks its author for a review on S-02 and in attention and
an S-10 draft part that names the claim shows **Review needed**. The impact is
the same for every member, carries no identifier (claims by number, meanings,
statements and versions by their public numbers), is derived again on every
read and never shows a source the viewer may not see.

`concept-correction.spec.ts` is a configured Playwright specification with three
tests: a meaning linked to the official premise, its premise-chain dependency
and the official record is corrected in one commit that advances the topic
once, opens reconsideration 1 and halts the irreversible execution (the
completed execution and another topic stay), shown on S-06, S-09, S-08, S-02 and
in the contributor's attention items, and relinking and retracting clear the
claim reviews (S-06 then shows no **Review needed** on them) while the recorded
change stays; links to a claim outside the premise chain and a client statement
record nothing beyond the concept stream, while the claim's S-02 line, attention
item and the one S-10 part that names it (live on an S-10 tab opened before the
correction) ask for a review until the claim is reviewed, and a meaning without links says
so; and an Only-me link source stays its owner's while every member reads the
same identifier-free impact, a non-member and a removed member get `not found`,
and a lost reacting correction is confirmed by the byte-identical retry with
exactly one reaction. Set all three tracer passwords:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/concept-correction.spec.ts
```

### Epic 7 integration (KF-1 artifacts and delivery, KF-2, KF-3)

`epic-artifacts-handoff.spec.ts` is the epic's three-member integration suite.
It uses only the existing screens (S-02, S-06, S-07, S-08, S-09, S-10 and S-11) and no
new product feature; the three tracer accounts play the owner and a related member
(O, R) and a member the topic does not relate (C, who relays to the client,
exports and records the delivery). Only the topic, the accounts, the premise
claims and one invariant (all tests), the If-premise claim with its
**Depends on** relation and the consultant's objection (KF-2), the Only-me and a
public material (privacy), and the removal of a member are seeded through the CLI;
every step of the journeys is an S-02, S-06, S-07, S-08, S-10 or S-11 form (S-09
is only read).

- **KF-1 8–10 and KF-3**: an officialized topic with a conditional premise and
  a multi-line uncertainty yields only the selected PRD and UX drafts; the client's
  explicit acceptance of the relayed result stays apart from the team's agreement;
  a revised invariant marks only the **Premises and evidence** part of both drafts
  and opens a reconsideration; both related members agree again and officialize
  version 2; an update renders again only the affected parts and a related member
  marks the reviewed version; two authors' meanings of one term, a conditional
  relation and links to the premise and the official record are bundled with the
  marked PRD, exported, stated delivered and read by every member; a later meaning
  correction shows as a change to the delivered version (exporting, delivering and
  notifying nothing) and is delivered again as a separate, linked Export 2 that
  includes the PRD v2 (its recorded impact is not a changed source) beside the
  corrected concept. The draft, delivery and changed-delivery attention items are
  asserted where a step already changes the state.
- **KF-2**: three members' three meanings of one term, a conditional dispute, an
  if premise and an open objection stay separate meanings, conditions and
  uncertainty in the bundle (the Architecture draft carries the conditions,
  uncertainty, premises and the objected claim and none of the meanings); only the
  two related members' agreement is counted.
- **Privacy and scope**: an Only-me material and a private AI exchange appear in
  no draft, concept, candidate, bundle, record, count or error of another member;
  a source withdrawn after a preview stops the export without a record; a removed
  member gets the one `not found` and no notification.

Set all three tracer passwords (the stack's `.env`) and run it on either backend:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/epic-artifacts-handoff.spec.ts --repeat-each=2
```

## Live updates

Authenticated screens share one `EventSource` at `/api/events` per browser tab.
The server emits only named `change` notifications with
`{ "schema_version": 1, "kind": "material", "topic_id": "<UUID>", "cursor": "<opaque token>" }`.
Kinds are `resync`, `access_recheck`, `topic`, `material`, `claim`, `share`,
`ai_session`, and `expert_request` (only to a request's current recipient, and
to its two parties when a response or withdrawal is recorded).
Notifications contain no record identifiers, content, actor,
timestamp, denial reason, or numeric ledger position. The SSE `id` is exactly
the notification's cursor: an authenticated, randomized ChaCha20Poly1305 token
using the same `CURSOR_KEY` as topic and command receipts.

A new connection starts at the ledger head with `resync`; it does not replay
history. A valid `Last-Event-ID` first receives `access_recheck`, then visible
commits after its cursor in ledger order. Invalid, damaged, wrong-key, and
future cursors receive the same recheck at the head, without historical replay.
Both starting signals, and all access rechecks, have `topic_id: null`.
Delivery applies current AD-8 membership, private-material, sharing, session
ownership and expert-request recipient and response policy. It reserves bounded queue capacity before rechecking each
candidate, then enqueues without another capacity wait. Revocation while the
queue is full cannot release a stale authorization grant. Removed members and
affected share recipients receive only an identifier-free access recheck;
legacy events and processing approvals emit no notification.

The decision reads one notification policy snapshot per topic (members and
related members, material registrations, shares and share stops) and never the
topic's history. Each candidate is judged again on a new snapshot read after its
queue slot is reserved.

Connections read bounded ledger pages (256 events), use a one-slot send queue,
and disconnect after a five-second blocked send.
Replay head metadata includes only streams changed in the page interval, so
idle polls return no historical stream heads; those heads are derived
independently of the returned event rows to retain omission detection.
Durable doorbells only reduce latency: a 250 ms reconciliation poll recovers
commits from other processes and missed notifications. An SSE keepalive is sent
every 15 seconds. Neither the old frame protocol nor `/api/presence` is served;
the presence library remains available pending a separate architecture decision.

S-01 through S-04, S-06, S-07, S-08, S-09, S-10 and S-11 requery authorized server reads without navigation. Reads
accept the triggering cursor as a minimum reflected position and return either
`{ "status": "ready", "value": ..., "cursor": "..." }` or content-free
`{ "status": "pending" }`. Pending reads retry while retaining the current view.
Ordinary updates preserve drafts, focus, and the version captured when a form
was first edited, so a stale submission still reports its existing conflict.
Repeated stale submissions remain conflicts until an explicit reload reconciles
the rejected draft. Ordinary refreshes do not repeat completed detail-navigation
scrolls. Membership changes refresh both outgoing recipients and incoming
shares. AI command completions trigger reflected reads rather than replacing
newer session state with an older response. A transient topic-refresh failure
keeps the authorized view and offers **Retry topic refresh**; confirmed denial
still removes protected state.
An access recheck or unknown notification clears protected bodies, session
state, drafts, selections, and sharing previews before rereading. Reflected
views expose `data-reflected-cursor`; refresh completion uses a polite
`role="status"` announcement. The legacy `/session/:id` screen is no longer
routed: its address shows the not-found screen (the command palette, theme toggle
and OS dark preference are not exposed either).

### Commit workbench changes from another process

The operator command uses the same application command and idempotent receipt
as the browser:

```bash
ideapot-cli admin workbench --as tracer_owner --command /tmp/workbench.json
```

The file is a `WorkbenchCommandWire` JSON value, for example:

```json
{
  "command_id": "11111111-1111-4111-8111-111111111111",
  "topic_id": "22222222-2222-4222-8222-222222222222",
  "action": {
    "RegisterMaterial": {
      "filename": "notes.md",
      "title": "Meeting notes",
      "body": "# Notes",
      "audience": "Topic members",
      "original_location": null,
      "source_revision": null,
      "authored_at_micros": null
    }
  }
}
```

Use real account/topic identifiers and a new command UUID for new intent;
repeat the identical command to retry its original receipt. Success writes
`WorkbenchResultWire` JSON (`target_id` and opaque `cursor`) to stdout. After a
`RequestMaterialDeletion` the CLI also runs the removal once and prints one
`deletion-removal: stage=... reasons=...` line on stderr; stdout stays that JSON
value (see `docs/pilot-operations.md`).
Unknown accounts, denied or absent topics, and invalid commands fail with a
nonzero exit status and a generic error. The CLI and server must share the
database and `CURSOR_KEY`.

`live-updates.spec.ts` is a configured Playwright specification. It
uses separate browser contexts and CLI commits to cover automatic refresh,
private and unrelated-topic suppression, preserved stale drafts, reconnect
replay, revocation without navigation, and forged opaque cursors:

```bash
npx --prefix e2e playwright test --config=e2e/playwright.config.ts \
  e2e/live-updates.spec.ts --repeat-each=3
```
