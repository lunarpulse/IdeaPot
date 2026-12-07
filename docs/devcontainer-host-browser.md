# Viewing the IdeaPot UI from the Devcontainer in a Host Browser

This runbook records how the IdeaPot web UI was made to work from the MagicPot
devcontainer (server and database client inside the container) to a browser on the
Linux host, including the problems met on the way. Every command and finding below
was exercised in that environment unless marked **[not verified]**.

Scope: manual UI testing with the `jimin`/`junho`/`minseo` demo accounts. It is not
a deployment guide (see the README "Demo deployment" section for that) and it does
not run the Playwright suite.

---

## 1. Environment this was verified in

| Item | Value |
|---|---|
| Server and toolchain | Inside the MagicPot devcontainer (`~/dev_ws/.devcontainer`) |
| Container networking | Docker bridge; `docker-compose.yml` declares **no** `ports:` and `devcontainer.json` has no `forwardPorts`, so nothing is published to the host |
| Container addresses seen | `172.18.0.8` (Compose default network, `eth0`), `172.29.0.2` (`k3d-dev` network, `eth1`). The host browser used `172.29.0.2`; `172.18.0.8` answered from inside the container. They can change when the container is recreated |
| Host | Linux (same kernel as the container); the host browser opened `http://172.29.0.2:8080/login` |
| Database | IdeaPot PostgreSQL 18.6 on the host `k3d-dev` cluster, reached as `k3d-dev-server-0:31433` |
| Build output | `$CARGO_TARGET_DIR` (`/mnt/build/cargo-magicpot` here); `dx` writes the bundle to `$CARGO_TARGET_DIR/dx/ideapot-server/debug/web/` |

---

## 2. One-time prerequisites

1. `.env` exists (copy `.env.example`) with `CURSOR_KEY` (64 hex characters),
   `OPENAI_API_KEY`, `OPENAI_MODEL`, `IDEAPOT_QUESTION_LIMIT`,
   `IDEAPOT_CONTEXT_INPUT_BUDGET` and the `DEMO_*_PASSWORD` values set.
2. `.env.k3d` exists (`k8s/ideapot-postgres.sh env` on the host). It overrides only
   `DATABASE_URL` and the `PG*` variables; see README "Alternative: PostgreSQL on the
   host k3d-dev cluster".
3. The database is migrated and the demo fixture is seeded
   (`ideapot-cli migrate`, `ideapot-cli seed --fixture demo/fixture.json`).
4. `dioxus-cli` (`dx`) is installed. Verified with `dx` 0.7.10 against `dioxus`
   0.7.9; `dx` prints "dx and dioxus versions are incompatible" and works anyway.

---

## 3. Run the UI and open it in the host browser

### 3.1 Export the environment (every new terminal)

The server does not read `.env` itself. Without the export it panics at
`crates/server/src/main.rs:182` with `DATABASE_URL must be set ... NotPresent`.

```bash
cd ~/dev_ws/IdeaPot
set -a; . ./.env; . ./.env.k3d; set +a      # .env.k3d must come second
mkdir -p .cache/blobs                        # .cache/ is git-ignored
export IDEAPOT_BLOB_DIR="$PWD/.cache/blobs"  # the server refuses to start without it
```

### 3.2 Build the web client and the server with `dx`

```bash
dx serve --web --package ideapot-server
```

`--web` is required. Without it `dx` infers the platform from the crate's
`default = ["server"]` feature, builds **only** the server (no
`wasm32-unknown-unknown` client, no `public/wasm/`), launches the server binary twice
and the second launch dies with `Address already in use`. The page then renders as
plain server HTML without hydration. With `--web` one server process starts, the
WASM client is built and `/wasm/ideapot-server.js` and `ideapot-server_bg.wasm` are
served.

Wait for `Build completed successfully`, then stop `dx` with `Ctrl+C`. The bundle
stays in `$CARGO_TARGET_DIR/dx/ideapot-server/debug/web/`.

### 3.3 Run the built server directly, bound to all interfaces

```bash
cd "$CARGO_TARGET_DIR/dx/ideapot-server/debug/web"
IP=0.0.0.0 PORT=8080 ./server
```

`IP` and `PORT` are the variables `dioxus-server` reads for its listen address
(default `127.0.0.1:8080`). The server serves `public/` (WASM, JS, CSS) next to the
binary, so run it from this directory.

### 3.4 Open it from the host

Use the container's address, not `localhost`:

```text
http://172.29.0.2:8080/login        # or http://172.18.0.8:8080/login
```

Find the current address inside the container:

```bash
awk '/32 host/ {print f} {f=$2}' /proc/net/fib_trie | sort -u
```

Or on the host, per network:

```bash
docker inspect magicpot-dev-cosmohub-dev-env-1 \
  -f '{{range $k,$v := .NetworkSettings.Networks}}{{$k}} {{$v.IPAddress}}{{"\n"}}{{end}}'
```

Rules:

- Pick one address and keep using it. The session cookie is `SameSite=Strict` and
  the write-origin check compares `Origin` with `Host`; switching between
  `172.18.0.8` and `172.29.0.2` drops the session.
- Skip `172.17.0.1` (`docker0`, the nested Docker daemon) and `127.0.0.1`.
- **[not verified]** A host-side `localhost:8080` alias, e.g.
  `socat TCP-LISTEN:8080,bind=127.0.0.1,fork,reuseaddr TCP:<container-ip>:8080`.
- The server is plain HTTP and `COOKIE_SECURE=false`. Use demo-only passwords on a
  trusted network. Binding `0.0.0.0` exposes the port on every network the container
  joins, including `k3d-dev`.

### 3.5 Sign in

Handles come from `demo/fixture.json`; passwords are the `.env` variables named
there. The database stores only hashes, so passwords cannot be read from it.

| Handle | `.env` variable | Role |
|---|---|---|
| `jimin` | `DEMO_JIMIN_PASSWORD` | Owner of "Pilot onboarding scope" and approver |
| `junho` | `DEMO_JUNHO_PASSWORD` | Topic member |
| `minseo` | `DEMO_MINSEO_PASSWORD` | Topic member |

```bash
grep '^DEMO_JIMIN_PASSWORD=' .env
```

---

## 4. Why not just `dx serve` with `--addr 0.0.0.0`?

That works for viewing pages, and was used first:

```bash
dx serve --web --addr 0.0.0.0 --port 8080 --package ideapot-server
```

- Give `--port` as well. With `--addr` alone `dx` picked a random port (37271 in the
  test) and `:8080` refused connections.
- Signing in then fails with HTTP 403
  `{"code":"Denied","message":"write Origin does not match request Host"}`. Every
  write (POST/PUT/PATCH/DELETE) must have an `Origin` whose authority equals the
  `Host` header (`crates/server/src/auth.rs`, `origin_matches_host`). Through the
  `dx` proxy the server sees a different `Host`: a fake-credential POST was denied
  with both `Origin: http://172.18.0.8:8080` and `Origin: http://localhost:8080`.
  Hitting the built server directly returned `303` (invalid credentials) for the
  fake login and `303 -> /` plus an `ip_session` cookie for a real `jimin` login.
- Cause of the changed `Host` inside the proxy is **[not verified]** in `dx`
  source; the behaviour above is what was observed.

The check is a CSRF defence. It was left unchanged; running the server without the
proxy is the supported workaround.

---

## 5. AI features ("Ask privately") need a current data-processing approval

Symptom: the UI shows "The response could not be generated. Your question is still
available to retry." The network call is `POST /api/ask_topic_ai` returning 500
`request denied`, and the server log has no WARN or ERROR for it.

Cause: a question is sent only when the data-processing approval **of that topic** permits
the provider, model and purpose (`ai_session.rs`, `permits`). An approval belongs to one key,
`(topic, provider, purpose)`: approving a key again replaces that key alone, and withdrawing it
(`admin data-processing revoke`) stops every transmission for it. Other topics are not affected
by seeding the e2e fixtures. A demo topic that was never approved, was withdrawn, or was approved
for another model, provider or purpose is refused.

Check the key's approval (`version` rises with every approval or withdrawal; `revoked_by` is set
while the key is withdrawn):

```bash
psql "$DATABASE_URL" -Atc \
  "select topic_id, model_id, version, revoked_by from data_processing_key_approval order by topic_id"
```

Approve the demo topic again (note `--approver-id` takes the account **UUID**, not
the handle; `--approver-id jimin` fails with `invalid character: found j at 0`):

```bash
JIMIN_ID=$(psql "$DATABASE_URL" -Atc "select account_id from accounts where handle='jimin'")
cargo run -p ideapot-cli -- admin data-processing approve \
  --approver-id "$JIMIN_ID" --provider openai --model gpt-6-luna \
  --purpose demo --topic-id <demo-topic-uuid>
```

The demo topic UUID is the `<uuid>` in the topic page URL (`/topic/<uuid>`), or
`topics[].topic_id` in the `seed --json` output. Pass `--topic-id` several times to
approve several topics in one command; each topic's approval is its own key. No server
restart is needed. Each question spends
one of `IDEAPOT_QUESTION_LIMIT` and sends the topic's synthetic content to the
configured provider.

---

## 6. Troubleshooting

| Symptom | Cause | Fix |
|---|---|---|
| `DATABASE_URL must be set ... NotPresent` | Environment not exported | Section 3.1 |
| `database migrations must succeed before server startup: Execute(PoolTimedOut)` | The server migrates on start and cannot reach PostgreSQL. Seen when the host `k3d-dev` cluster was down: every port on `k3d-dev-server-0` (31433, 31818, 31300) timed out | Start the cluster on the host (`k8s/ideapot-postgres.sh`), or use a disposable local database, section 6.1 |
| `dx` shows `Platform: Server + fullstack`; `Failed to bind ... Address already in use` | `--web` missing; server launched twice, no WASM client | `dx serve --web ...` |
| Host cannot reach `:8080` | Server bound to `127.0.0.1`, or `--addr` given without `--port` | `IP=0.0.0.0 PORT=8080` (3.3) or `--addr 0.0.0.0 --port 8080` |
| 403 `write Origin does not match request Host` | `dx` proxy changes `Host` | Run the built `server` directly (3.3) |
| `Ask privately` returns `request denied` | Latest data-processing approval does not cover the topic | Section 5 |
| Console: `WebSocket ... /_dioxus?build_id=0 failed` (404) | Hot-reload socket of the `dx` dev server; absent when running `server` directly | Harmless for manual testing |
| `Ask privately` looked like plain text (earlier revision) | Components used Tailwind classes with no matching theme tokens (`bg-accent-primary`, `text-on-accent`, `border-border-default`), so no utilities were generated | **Gone at `99a6ecd`**: none of those classes remain in `crates/web/src` and the button has a border, padding and bold text (computed padding `12px 16px`, radius `4px`). It looks greyed out until a private session is open because it is disabled; the page then says "Open your private session to ask." |
| Page is blank or shows a "Dioxus Build" screen | `dx` still compiling the WASM client | Wait for `Build completed successfully` |

### 6.1 Disposable local PostgreSQL when `k3d-dev` is down

Verified on `99a6ecd` with PostgreSQL 18.6 started inside the devcontainer's own
Docker. It does not touch the k3d database or the other helper containers. Do **not**
source `.env.k3d` in this mode.

```bash
set -a; . ./.env; set +a
docker run -d --name ideapot-ui-pg \
  -e POSTGRES_USER=ideapot -e POSTGRES_PASSWORD="$POSTGRES_PASSWORD" -e POSTGRES_DB=ideapot \
  -p 127.0.0.1:55440:5432 postgres:18.6

export DATABASE_URL=postgres://127.0.0.1:55440 PGUSER=ideapot \
       PGPASSWORD="$POSTGRES_PASSWORD" PGDATABASE=ideapot
mkdir -p .cache/blobs; export IDEAPOT_BLOB_DIR="$PWD/.cache/blobs"
```

Then start the built `server` (3.3). It creates the schema itself. Seed the demo
fixture **only**:

```bash
cargo run --quiet -p ideapot-cli -- seed --fixture demo/fixture.json --json
```

The seed also records the data-processing approval for the demo topic (ledger
position 9 on the fresh database), so section 5 is not needed. Do not seed
`e2e/fixtures/tracer.json` afterwards: its approval would replace the demo one.

Remove it when done: `docker rm -f ideapot-ui-pg` (its data lives in the container).

### 6.2 Where the "Ask privately" form is

Open `/topic/<topic-uuid>` (singular `topic`; `/topics/<uuid>` alone is "Page not
found"), then press **Private questions** under "Private AI facilitation". The
submit button stays disabled until a private session is open.

---

## 7. Observability

The shared LGTM on `k3d-dev` is reachable from the container (OTLP
`k3d-dev-server-0:31818`, Grafana `k3d-dev-server-0:31300`), but none of the requests
above were traced:

- OTLP export is off unless `OTEL_EXPORTER_OTLP_ENDPOINT` is non-empty, and the
  `otel` feature is not part of the `dx`-built server (`default = ["server"]`).
- Grafana answers anonymous API calls with `401`; `cargo xtask observe` needs a
  Viewer service-account token in `GRAFANA_TOKEN_FILE` (README "Observability").

For debugging without it, the server's stdout honours `RUST_LOG`, and the browser's
Network tab shows the `/api/...` responses (the error text above came from there).

---

## 8. Cleanup

1. `Ctrl+C` the running `server`/`dx` process and confirm none remain:
   `ps -eo pid,etime,args | grep -E 'ideapot|dx serve' | grep -v grep`. If port 8080
   is still busy, `fuser -v 8080/tcp` names the owner; only stop IdeaPot or `dx`
   processes.
2. In the browser, clear site data for the address you used, or sign out.
3. Remove test accounts or topics only deliberately; the k3d database is shared by
   everything using that cluster. Do not run `docker compose down -v` unless you
   started that stack and accept losing its database and blobs.
4. Build artifacts live in `$CARGO_TARGET_DIR`. Follow `AGENTS.md`: never `cargo
   clean`, `cargo sweep` or `rm -rf /mnt/build/cargo*`. Stop cargo and
   rust-analyzer first, then run
   `/mnt/build/bin/cargo-clean-safe <exact physical target>`. Targets above 10 GiB
   (this one was about 82 GiB) also need the P4 start conditions from
   `~/Projects/DEVCONTAINERS.md`. The next build is then a full rebuild.
5. `crates/server/public/style/tailwind.css` is generated and git-ignored; it is
   regenerated on the next `dx` build.
