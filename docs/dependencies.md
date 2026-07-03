# System and Crate Dependencies

This document provides a comprehensive inventory of the Rust crates, system packages, and toolchains required to compile, build, and run **IdeaPot** in both Web and Desktop modes.

---

## 🦀 Rust Crate Dependencies

The core workspace dependencies are pinned in `Cargo.toml` to ensure deterministic builds and compatibility across targets.

| Dependency | Version | Purpose | Crates Used In |
|------------|---------|---------|----------------|
| `dioxus` | `0.7` | UI library (Fullstack SSR + WASM routing / Desktop WebView) | `web`, `server` |
| `axum` | `0.8` | Backend server framework | `server` |
| `sqlx` | `0.8` | Async Postgres database driver with compile-time checks | `adapters`, `server` |
| `rust_decimal` | `1.x` | Fixed-point decimal representation for consensus math | `kernel`, `domain` |
| `uuid` | `1.x` | Monotonic identifiers for streams, commands, and comments | `kernel`, `domain`, `web` |
| `sha2` | `0.11` | SHA-256 implementation for the immutable ledger hash-chain | `kernel`, `domain` |
| `pulldown-cmark`| `0.13` | Markdown parser for the Shared Renderer | `adapters`, `web` |
| `tokio` | `1.x` | Async runtime | `server`, `daemon` |

---

## 🐧 Native System Dependencies

For **Desktop Mode**, Dioxus links to the native OS window manager and WebView rendering engine. The required packages vary depending on your host or container environment.

### 📦 Debian / Ubuntu (Inside the Devcontainer)
The devcontainer runs a headless Debian-based image. If rebuilding the container, these packages are automatically installed via the `Dockerfile`. To install them manually in a running container:

```bash
sudo apt-get update && sudo apt-get install -y \
    build-essential \
    pkg-config \
    libssl-dev \
    libwebkit2gtk-4.1-dev \
    libsoup-3.0-dev \
    libgtk-3-dev \
    libjavascriptcoregtk-4.1-dev \
    libxdo-dev
```

#### Package Breakdown:
- **`libwebkit2gtk-4.1-dev` & `libjavascriptcoregtk-4.1-dev`:** Renders the HTML/CSS/WASM interface of your Dioxus app in a native desktop window.
- **`libgtk-3-dev`:** The windowing system toolkit.
- **`libsoup-3.0-dev`:** Handles network and HTTP interactions inside the webview.
- **`libxdo-dev`:** Developer files for `xdotool` interface, required for global hotkey and input bindings.
- **`pkg-config`:** Helps the Rust compiler find correct linking paths for native libraries.

---

### 🔺 Manjaro / Arch Linux (Host PC)
If you are compiling and launching desktop mode directly on your Manjaro host PC, install these packages via `pacman`:

```bash
sudo pacman -S \
    webkit2gtk-4.1 \
    libsoup3 \
    pango \
    gdk-pixbuf2 \
    glib2 \
    pkg-config \
    xdotool
```

#### Package Breakdown:
- **`webkit2gtk-4.1`:** WebKit2 port for GTK.
- **`libsoup3`:** HTTP client library.
- **`xdotool`:** Installs `libxdo.so` for windowing actions and inputs.
- **`pango`, `gdk-pixbuf2`, `glib2`:** Core GTK system dependencies.

---

## 🛠️ Toolchains & CLI Utilities

To build and verify the project, the following tools must be installed in your active environment:

- **Rust Version:** `1.96.0` (compiled with the `wasm32-unknown-unknown` target for web hydration).
- **Dioxus CLI (`dx`):** Replaces `cargo-leptos` for building fullstack and desktop assets. Install via `cargo binstall dioxus-cli`.
- **Docker & Docker Compose:** Runs the local PostgreSQL 18 service for development and testing.
