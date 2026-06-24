# Rustain Modifications for IdeaPot

Vendored from: rustain (MIT)

## Changes

- **`StreamingProvider` slice vendored:** The streaming provider interface and
  supporting types (`StreamChunk`, `UsageInfo`) are vendored behind `ModelPort`.
- **Adapter-internal only:** Vendored rustain types stay adapter-internal and
  NEVER cross into `domain`/ledger. IdeaPot owns the D2 bundle canonical
  value-object in `domain`.
- **Dep-aligned:** Uses reqwest 0.12 (already in IdeaPot's dependency tree).

## Files

No vendored source files yet — the actual slice lands in Story 5.1a.
This directory scaffolds the license compliance structure.
