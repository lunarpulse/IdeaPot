# Deferred Work

Tracking items deferred from reviews. Pre-existing, out-of-scope, or lower-priority work surfaced but not actioned in the originating story.

## Deferred from: code review of 1-1a-workspace-scaffold-determinism-lints-the-layering-tracer (2026-06-23)

- Pattern-0 deny-set omits `std::fs::read_dir` and `std::time::SystemTime::elapsed` [`clippy.toml:5-23`] — faithfully implements the spec's exact clippy.toml block, which itself omits them; real determinism holes but a spec/architecture-level gap, not a deviation from the story contract. Resolve by updating the Pattern-0 spec then the deny-set.
- Ping tracer domain logic lacks input/overflow guards (whitespace-only `tag` accepted; `pong_count += 1` can overflow/panic under debug) [`crates/domain/src/lib.rs:50,70`] — throwaway tracer code replaced by the real reference aggregate in Story 1.2; not production logic.
- `kernel` declares `sha2` as a dependency but does not re-export it [`crates/kernel/src/lib.rs`] — no consumer needs the hashing primitive in 1.1a; re-export (or remove the dep) when hashing lands in Story 1.2 / 1.3a.
- License-header walker is fragile: only scans `.rs`/`.toml` (vendored C/JS/Python would bypass), silently skips unreadable dirs/files, and has no symlink-cycle guard [`xtask/src/main.rs:292-316`] — no vendored source exists yet; harden when real vendoring lands (codex C in Story 5.3b).
- Not all domain types are re-exported via `application` [`crates/application/src/lib.rs:8`] — a future adapter needing a domain type not in the explicit re-export would be forced to add a direct `domain` dependency (the edge Guard A forbids). Revisit when real adapters land.
- `cli ping` exits 0 on "not yet wired" [`crates/cli/src/main.rs`] — inconsistent with other unknown subcommands (which exit 1); tracer stub behavior.
