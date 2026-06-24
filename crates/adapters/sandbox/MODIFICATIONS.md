# Sandbox adapter vendoring scaffold (AC4/AC5)

Vendored source: openai/codex (Apache-2.0), whose verbatim LICENSE + NOTICE live
in `third-party/codex/`. The codex sandbox Extract itself lands in Story 5.3b;
this directory scaffolds the per-vendored-crate MODIFICATIONS record only.

## Changes (planned, Story 5.3b)
- Network-proxy hook removed (D47/ADR-A; managed-proxy = no-op).
- Protocol slice vendored (~20 codex-protocol types + codex-utils-absolute-path).
- Dependencies trimmed: rama and egress-proxy removed.

## Files
No vendored source files yet.
