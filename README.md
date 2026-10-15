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
```

For a comprehensive list of system packages and Rust dependencies, refer to [System and Crate Dependencies](docs/dependencies.md).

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

For the repeatable tracer fixture, set `TRACER_OWNER_PASSWORD` and
`TRACER_OBSERVER_PASSWORD` in `.env`, then seed through the command handler:

```bash
first_seed="$(cargo run --quiet -p ideapot-cli -- seed --fixture e2e/fixtures/tracer.json --json)"
second_seed="$(cargo run --quiet -p ideapot-cli -- seed --fixture e2e/fixtures/tracer.json --json)"
test "$first_seed" = "$second_seed"
printf '%s\n' "$second_seed"
```

To exercise the owner-only flow locally, keep the server running and install
Playwright 1.64.1 plus Chromium from the fixture package:

```bash
npm --prefix e2e ci
npx --prefix e2e playwright install chromium
PLAYWRIGHT_BASE_URL=http://127.0.0.1:8080 \
  TRACER_OWNER_PASSWORD="$TRACER_OWNER_PASSWORD" \
  TRACER_OBSERVER_PASSWORD="$TRACER_OBSERVER_PASSWORD" \
  npx --prefix e2e playwright test --config=e2e/playwright.config.ts e2e/tracer.spec.ts
```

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
