# IdeaPot

A collaborative document convergence platform with deterministic event sourcing.

## Quick Start

```bash
# Build individual binaries (never use --workspace for builds)
cargo build -p ideapot-server
cargo build -p ideapot-daemon
cargo build -p ideapot-cli

# Run tests
cargo test --workspace

# Run all guards + positive controls
cargo xtask verify

# Development server (requires cargo-leptos)
cargo leptos watch
```

## Project Structure

```
crates/
├ kernel/        # Primitives (Decimal, Uuid, sha2) — zero behavior, zero internal deps
├ wire/          # Contracts: DTOs, envelope, SSE tagged union (types only)
├ domain/        # Pure deterministic logic — deps: kernel only
├ application/   # Use-case services, port traits, process, projections
├ adapters/      # ONE feature-gated crate (llm, sandbox, pg, acquisition)
├ server/        # Composition root #1: Leptos SSR + Axum
├ web/           # Leptos WASM hydrate + shared components
├ daemon/        # Composition root #2: LLM + sandbox adapters
└ cli/           # Composition root #3: migrate, replay, verify-chain, export, doctor, setup
xtask/           # Build tooling: verify, check-license-headers
third-party/     # Vendored third-party code with license compliance
migrations/      # PostgreSQL DDL (sequential NNNN_name.sql)
```

## License

MIT
