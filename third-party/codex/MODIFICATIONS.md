# Codex Modifications for IdeaPot

Vendored from: [openai/codex](https://github.com/openai/codex) (Apache-2.0)

## Changes

- **Network-proxy hook removed:** `codex_network_proxy` hook is cut per D47/ADR-A
  (managed-proxy = no-op). IdeaPot uses app-level typed-capability gating instead.
- **Protocol slice vendored:** ~20 `codex-protocol` types + `codex-utils-absolute-path`
  vendored for the `CapabilitySandboxPort` adapter.
- **Dependencies trimmed:** rama and egress-proxy dependencies removed; only
  `codex-linux-sandbox`, `codex-sandboxing`, `codex-process-hardening` retained.
- **Renames:** Adapted to IdeaPot module/crate naming conventions.

## Files

No vendored source files yet — the actual Extract lands in Story 5.3b.
This directory scaffolds the license compliance structure.
