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
