---
title: '15.1 Korean titles for the six server summary sections'
type: 'feature'
ticket: '1'
created: '2026-12-12'
status: done
baseline_revision: '773bd46'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
followup_review_recommended: false
context: ['{project-root}/CONVENTIONS.md', '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-locale-completion/epic-locale-completion.md']
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** The server's `summarize` sends six fixed English headings as `SummarySectionWire.heading: String`, so the Korean screen shows English titles (retrospective A33, owner decided 2026-12-12). The web also tells the disagreements section apart by comparing the English heading.

**Approach (user decision, 2026-12-12: design A, old tabs fail closed):** replace `heading` by a closed code `SummarySectionCode`; `web` picks the title from the catalog (English, Korean) by an exhaustive match; the English titles stay byte-identical. Same pattern as the 12.3 refusal codes: an unknown code or a version-1 body does not decode and the existing read-failure state shows; there is no original-string fallback.

## Boundaries & Constraints

**Always:** `SummarySectionCode` variants `Purpose, Judgments, Evidence, Conditions, Disagreements, NextActions`, serde `snake_case`, in `ideapot-wire::workbench`; `SummarySectionWire { section: SummarySectionCode, items }`; `TopicWorkbenchWire.schema_version` becomes 2 everywhere it is built. Section order and items unchanged. English titles: `Current purpose`, `Current judgments`, `Key evidence`, `Conditions`, `Disagreements and limits`, `Next actions` (byte-identical). Six new `Msg` variants, indices 2343-2348, English and Korean; Korean wording is draft, meaning stays human-pending. The context assembler's prompt label `Current purpose:` and the artifact (PRD/handoff) headings are other contracts and stay untouched. No new user text beyond the six titles.

**Never:** Add a fallback from an unknown code or old body to text. Change items, ordering, access rules or the English e2e locators. Keep `heading` anywhere.

## Code Map

- `crates/wire/src/workbench.rs` (code enum, field, tests incl. a non-empty summary round trip and rejection of the old shape and of an unknown code), `crates/application/src/services/workbench.rs` (`summarize`, `schema_version: 2`) and `crates/application/tests/workbench.rs`, `crates/web/src/context_summary.rs`, `overview.rs`, `workbench.rs`, `topic_screen_tests.rs`, `machine_text.rs` (`SUMMARY_DISAGREEMENTS` goes), `i18n.rs` and its two catalog siblings, `e2e/structural-evidence.spec.ts`, `e2e/sm-c2-presence.spec.ts` (stale comments), `README.md` ~1909-1919, `CONVENTIONS.md` ~525-539.

## I/O & Edge-Case Matrix

| Situation | Behaviour |
|---|---|
| English screen | Six titles as before, same order |
| Korean screen, populated topic | Six Korean titles (all six present in the fixture) |
| Response with `heading` instead of `section` (old server) | does not decode; existing read-failure state |
| Unknown `section` code (newer server) | does not decode; same state |
| Disagreements section | found by code; open objections still join it |

## Tasks & Acceptance

- [ ] wire + application + their tests
- [ ] web: catalog, rendering by code, fixtures, tests
- [ ] e2e Korean all-six, allowlist removed; README and CONVENTIONS

**Acceptance Criteria:**
- Given a Korean screen with a populated topic, all six titles are Korean; English screens are unchanged.
- Given an old-shape or unknown-code body, the summary does not decode and no raw string is shown.
- `structural-evidence.spec.ts` passes without the English-heading exception.

## Implementation Notes

- Two web tests (`topic_screen_tests`) looked for the English heading in a Korean render: they now find the section by the title of the render's own locale.
- `SummarySectionCode::ALL` is the order `summarize` fills by position; `title_msg` is an exhaustive match.
- README states 333 tests per backend (the earlier 328 was stale since 12.33; the PG run counted 333).

## Plan Change Log

## Review Triage Log

- A version-1 workbench with an empty summary still decoded (no section to reject): **patch** (`schema_version` decodes only as the current version; whole-response test for versions 1 and 3).
- The populated Korean fixture no longer exercised the Korean empty-state sentence and the evidence/decision overview link: **patch** (a fresh-topic Korean case restores them, with the two always-present titles).

## Design Notes

Scout151's evidence (2026-12-12): summary is computed per read, never stored; artifacts and the assembler prompt use other strings; `TopicWorkbenchWire.schema_version` exists but the web never checks it, so the decode failure is the guard.

## Verification

- fmt, clippy (workspace, wasm), web and application and wire tests, `cargo xtask experience-check` and `verify`, `check:helpers` and `typecheck`, narrow PG e2e of the touched specs, then the full PG and Turso suites.


## Auto Run Result

**Built.** `SummarySectionWire.heading` is replaced by the closed code `SummarySectionCode` (`purpose, judgments, evidence, conditions, disagreements, next_actions`); `TopicWorkbenchWire.schema_version` is 2 and decodes only as 2. The web picks each title from the catalog (six new `Msg`, indices 2343-2348, English byte-identical, Korean draft: 현재 목적, 현재 판단, 핵심 근거, 조건, 이견과 한계, 다음 행동) by an exhaustive match, finds the disagreements section by code, and `SUMMARY_DISAGREEMENTS` is gone. An old-shape body, an unknown code or another schema version does not decode, so the existing read-failure state shows and no raw string is displayed. The Korean exception for the six English headings is removed from `structural-evidence.spec.ts`; the Korean test sees all six titles on a populated per-test topic, and a fresh-topic case keeps the empty-state texts.

**Verification (after the last edit):** `cargo fmt --all --check`; workspace clippy and wasm clippy with `-D warnings`; wire tests; `cargo test -p ideapot-application --test workbench` (66); `cargo test -p ideapot-web --features server --lib` (1463); `cargo xtask experience-check` (0 violations) and `cargo xtask verify` (all guards); `check:helpers` (0 violations) and `typecheck`; full e2e PG 333 passed; Turso 328 passed + 1 failed (`understanding-journey.spec.ts:268`, a known 15 s load flake; it passed alone, 6/6) + 4 `sharing-defaults` not run (passed separately, 4/4).

**Residual risks:** the Korean titles are drafts and their meaning is human-pending (14.10/13.9). An old browser tab after a deploy meets the read-failure state until it reloads (user decision, fail closed). The other server-made sentences (attention items, change causes, impact rows) are still English (epic 15 L2 remainder). The summary item texts (claims, relations, objection lines) were not changed here.

