# IdeaPot

A collaborative document convergence platform with deterministic event sourcing. Built with **Dioxus 0.7** and **Axum**.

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


---

## 🌐 Web Mode (Client + Server)

Web mode compiles the client-side UI to WebAssembly (WASM) and runs an Axum server that performs Server-Side Rendering (SSR) and hydrations.

### Option A: Fully Interactive Dev Server (Recommended)
This compiles both the WASM assets and the server, enabling hot-reloading and client-side reactivity (e.g., global hotkeys, command palette):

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

---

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

# Run all quality guards and positive controls
cargo xtask verify

# Compare the shared persistence contract on memory and PostgreSQL 18.6
# Uses DATABASE_URL when set, otherwise Docker (postgres:18.6-alpine).
cargo xtask conformance
```

For a comprehensive list of system packages and Rust dependencies, refer to [System and Crate Dependencies](docs/dependencies.md).

`cargo xtask conformance` runs the same atomicity, ordering, idempotency,
command-guard, and projection CAS scenarios on both backends and requires
byte-identical normalized transcripts. A failure identifies its scenario.
Snapshot and cursor-monotonicity checks hold a multistream commit in flight
while another batch commits and a global read runs. Content reads distinguish
historical versions; idempotency and command guards isolate every identity field.
Projection checks cover requested keys, independent names, untouched incremental
state, and incremental updates after rebuild. Incremental and rebuild publication
races both verify that the complete snapshot belongs to the successful publisher.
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
`IDEAPOT_CONFORMANCE_REPORT` optionally selects the transcript output file when
running a backend test directly (the xtask sets separate files automatically).

PostgreSQL tests that accept `DATABASE_URL` (a role with `CREATEDB`; each creates its own
throwaway databases): `pg_workbench`, `pg_tracer`, `pg_ai_session`, `pg_ledger`, `seed_rerun`
and the conformance test. `pg_access_upgrade` creates a schema in the database that
`PGDATABASE` selects, so point it at a database the role owns. `pg_projection`,
`pg_constitution_store`, `pg_presence` and `changefeed` always start a testcontainer and need
Docker (on the host when working in the devcontainer). Unset `DATABASE_URL` to make
`pg_ledger` and the conformance test use their testcontainer instead.

## Tracer Account Setup

The server applies PostgreSQL migrations at startup. For administrator-managed local
accounts, copy `.env.example` to `.env`, set a unique `POSTGRES_PASSWORD`,
`DEMO_ACCOUNT_PASSWORD`, and `CURSOR_KEY` (generate the latter with `openssl rand -hex 32`),
then start PostgreSQL and create an account:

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

Neither setting has a code-level default. Missing, zero, or invalid input budgets
deny session opening and questions without a model call or commit. Set
`OPENAI_API_KEY`, `OPENAI_MODEL` (default `gpt-6-luna`), and `OPENAI_BASE_URL` for the
production adapter. An approved data-processing decision is also required before
a question can be sent. Approve demo topics with
`ideapot-cli admin data-processing approve` and raise an exhausted session's
total limit with `ideapot-cli admin session-limit`.

Each processing-approval command records a new decision, even when its arguments
match an older decision. Repeating an identical seed fixture remains idempotent;
different fixture approvals have distinct command identities.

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

The e2e profile builds a separate server with the `test-kit` feature enabled;
it supplies a deterministic fake model and does not use the production OpenAI
key. `AI_TEST_SCENARIO` selects the fixture response scenario. The Playwright
image includes the native CLI, and the e2e server uses only its internal Compose
port, leaving the production app's host port free. The e2e profile passes the same
small budget to app-e2e and Playwright via
`IDEAPOT_E2E_CONTEXT_INPUT_BUDGET` (default `1500`), exposed to both processes as
`IDEAPOT_CONTEXT_INPUT_BUDGET`. Run all e2e specifications, including
`ai-session.spec.ts`, `partial-perspective.spec.ts`, and `sharing.spec.ts`, with:

```bash
docker compose --profile e2e run --rm --build playwright
```

For native browser checks, run a hydrated `test-kit` server with
`AI_TEST_SCENARIO=fixed-answer`, `OPENAI_MODEL=gpt-6-luna`,
`IDEAPOT_QUESTION_LIMIT=10`, and `IDEAPOT_CONTEXT_INPUT_BUDGET=1500` exported.
Export that same input budget for Playwright. The server and CLI must share the
database, `CURSOR_KEY`, and tracer account passwords. The AI specifications create
uniquely named topics and processing approvals through the CLI on each run; they
do not reuse an exhausted session or require a database reset.

```bash
cargo build -p ideapot-cli
PLAYWRIGHT_BASE_URL=http://127.0.0.1:8080 \
  IDEAPOT_CONTEXT_INPUT_BUDGET=1500 \
  IDEAPOT_CLI="$PWD/target/debug/ideapot-cli" \
  TRACER_OWNER_PASSWORD="$TRACER_OWNER_PASSWORD" \
  TRACER_OBSERVER_PASSWORD="$TRACER_OBSERVER_PASSWORD" \
  TRACER_CONSULTANT_PASSWORD="$TRACER_CONSULTANT_PASSWORD" \
  npx --prefix e2e playwright test --config=e2e/playwright.config.ts
```

The fixture's seed result uses schema version 3 and includes account, topic,
member, related-member, session-test, and processing-approval identifiers.

### Selective sharing

Private Q&A, private insights, and AI summaries remain private until explicitly
selected. Save insights in **Private insights**; **Summaries for sharing** uses
only the checked Q&A and attached readable materials, consumes one question,
and retains missing-perspective qualifications. Select items and choose **Review
sharing**, or use **Share** beside one of your **Only me** materials.

The review displays the exact selected content, excluded private-item counts,
current topic recipients (none preselected), **This topic**, and **Read**.
Material previews also show the original location, source revision, and authored
timestamp that recipients will be able to read.
Every recipient must be able to access every input of a derived summary.
Restricted inputs block sharing; remove that recipient or return to edit.
Cancel and Escape preserve selections. Changing the selected items, recipients,
permissions, or inputs requires a matching fresh preview; Share stays disabled
while that preview is pending. Client requests cannot reuse an earlier preview
for different disclosure choices or override the server's decision.

Recipients see authorized items in **Shared with you**. **Your shares** lists
your active shares even without a private session; **Stop sharing** requires
confirmation. New reads apply current permissions, including input-share
withdrawal and membership removal. Already-read content cannot be recalled.
Successful sharing and withdrawal refresh material audience labels.
**Reload workbench** also refreshes **Shared with you** and **Your shares**.
Insight drafts cannot be edited while saving. An exhausted session remains paused
after its allowance is raised; explicitly **Resume session** before generating
another summary.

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
The existing private AI panel remains below the workbench and uses the current
purpose after a revision.
The purpose and each revised invariant show the latest change reason, author,
and UTC timestamp; newly proposed invariants have no revision reason yet.

Members can revise the purpose with a reason, propose/revise invariants,
register a non-empty UTF-8 `.md` file after inspecting its original preview,
record/review claims, and connect distinct claims in the same topic. Material
Audience has no default: explicitly choose **Topic members** or **Only me**.
Optional original location, original version, and authored-on date display
**Unknown** when absent. The authored-on date is a UTC calendar date.
Verified facts require readable evidence and a review result; conditional
assumptions require a confirmation condition. If-premises are not adopted as
true and cannot be reviewed directly into verified facts. Contributions other
than private materials are visible to all topic members.

The default **Exploration view** shows the authorized records. **Official
view** is explicitly empty until S-08 decision consent and officialization
exist; switching views does not write or publish anything. Material bodies are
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

For the repeatable tracer fixture, set `TRACER_OWNER_PASSWORD` and
`TRACER_OBSERVER_PASSWORD` in `.env`, then seed through the command handler:

```bash
first_seed="$(cargo run --quiet -p ideapot-cli -- seed --fixture e2e/fixtures/tracer.json --json)"
second_seed="$(cargo run --quiet -p ideapot-cli -- seed --fixture e2e/fixtures/tracer.json --json)"
test "$first_seed" = "$second_seed"
printf '%s\n' "$second_seed"
```

To exercise the private-topic and membership boundary locally, keep the server
running and install Playwright 1.64.1 plus Chromium from the fixture package:

```bash
npm --prefix e2e ci
npx --prefix e2e playwright install chromium
PLAYWRIGHT_BASE_URL=http://127.0.0.1:8080 \
  IDEAPOT_CLI="$PWD/target/debug/ideapot-cli" \
  TRACER_OWNER_PASSWORD="$TRACER_OWNER_PASSWORD" \
  TRACER_OBSERVER_PASSWORD="$TRACER_OBSERVER_PASSWORD" \
  npx --prefix e2e playwright test --config=e2e/playwright.config.ts
```

The membership boundary spec checks an owner-specific synthetic answer marker
independently of the owner's question. These request-derived markers are emitted
only by the `test-kit` model's `fixed-answer` scenario.

Authorization reads catch up topic projections before selecting candidates, so
the first list or detail request after projection recovery needs no warm-up.
Targeted regressions also cover removal during an in-flight detail read,
upgrading populated pre-0010 topic/session data, and rerunning a schema-v3 seed
with members and relatedness:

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
The demo fixture creates `tracer_owner` and `tracer_observer`; accounts that
already exist are left unchanged.

## Implementation Notes

The legacy SSE endpoint still uses its global numeric resume cursor, and the
legacy artifact/comment routes do not enforce the new owner-only topic scope.
Those paths remain out of scope for this tracer story; they must not be treated
as satisfying the topic cursor or ownership contract.
