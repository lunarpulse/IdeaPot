---
title: "CI 양 backend conformance와 pg_workbench 실행"
ticket: 9
status: built
---

## Findings

- `xtask conformance` (xtask/src/main.rs:63) runs three cargo test suites — memory
  (`ideapot-application` `persistence_conformance`), postgres
  (`ideapot-adapters --features pg --test pg_persistence_conformance -- --ignored`),
  turso (`--features turso --test turso_persistence_conformance`) — writes each
  transcript to `IDEAPOT_CONFORMANCE_REPORT` and byte-compares all against memory.
  The PG leg honors `DATABASE_URL`: crates/adapters/tests/support/mod.rs
  `start_pg_and_migrate` creates a throwaway DB per test when set (role needs
  CREATEDB) and otherwise falls back to testcontainers `postgres:18-alpine`.
- ci.yml already had a `conformance` job (story 1.4) but with NO PG service — it
  silently relied on the testcontainers Docker fallback, and its name claimed
  "PostgreSQL 18.6". determinism.yml has no overlapping conformance job (only
  guard/license/positive-controls/golden/mutation jobs). No integration conflict.
- The ignored rebuild scenarios live in `crates/adapters/tests/pg_workbench.rs`
  (two `#[ignore]` tests: `pg_workbench_rebuild_preserves_privacy_...` at :89,
  `pg_workbench_rebuild_rejects_tampered_ledger_rows` at :685); each creates its
  own throwaway DB from DATABASE_URL (CREATEDB role required).
- PG pin convention: docker-compose.yml pins `postgres:18`. Retro action 4
  (epic-team-demo-retrospective.md:113): "CI가 `pg_workbench` 재구성 시나리오를
  실행하도록(un-ignore + DATABASE_URL 또는 xtask 선택 확장)" — satisfied via the
  DATABASE_URL route (kept `#[ignore]`, executed explicitly with `--ignored`),
  no source changes needed.

## Change

`.github/workflows/ci.yml` `conformance` job only:
- Added pinned `postgres:18` service container (matches compose pin), default
  `postgres` superuser (CREATEDB-capable) via `POSTGRES_PASSWORD`, port 5432,
  `pg_isready` healthcheck (same cadence as compose: 3s/3s/20).
- Job-level `DATABASE_URL: postgres://postgres:postgres@localhost:5432/postgres`.
- Job name corrected to "Persistence conformance (memory + Turso + PostgreSQL 18)".
- Step 1 (named): `cargo xtask conformance` — all three backends compared.
- Step 2 (named, separate for CI log visibility): `cargo test -p ideapot-adapters
  --features pg --test pg_workbench -- --ignored --nocapture`.
- Action pins unchanged (actions/checkout@v4, dtolnay/rust-toolchain@stable 1.99.0,
  Swatinem/rust-cache@v2) — identical to sibling jobs/workflows.

## Verification (local dry-run, exact workflow commands)

- Throwaway `docker run postgres:18` on 127.0.0.1:55432, DATABASE_URL pointed at
  it (same shape as the service container: postgres superuser, CREATEDB).
- `cargo run --manifest-path xtask/Cargo.toml -- conformance` →
  "conformance: all 3 backends passed; normalized transcripts identical" (exit 0).
- `cargo test -p ideapot-adapters --features pg --test pg_workbench -- --ignored
  --nocapture` → 2 passed (both rebuild scenarios), exit 0.
- YAML validated with PyYAML `yaml.safe_load`; service options fold correctly.
- No Rust touched → no clippy/fmt delta beyond baseline.

## Limitation / deviations

- Live GitHub Actions cannot be run locally (user's push-gated acceptance); local
  dry-run replicates each step's exact command and env shape instead.
- Chose the DATABASE_URL route over un-ignoring the tests (both allowed by retro
  action 4) to keep the tests opt-in locally without a service.
