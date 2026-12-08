---
title: '12.29 Version terms, elapsed time and header boundary'
type: 'feature'
ticket: '29'
created: '2026-12-08'
status: 'built'
baseline_revision: 'c51f0318ff07dd9cdadd733065ffc02f3fa84ed0'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
followup_review_recommended: false
context: ['{project-root}/CONVENTIONS.md', '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/epic-experience-conformance.md']
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** The four version numbers (topic, purpose, decision wording, material) appear only as abbreviations (`Topic v3`, `Purpose v2`) with no plain-language meaning; the elapsed time of a running job reads `12 s`; and the header's area/version `·` separator is hidden from assistive technology, so area and versions run together.

**Approach:** Decision S4=A (user, 2026-12-08). Keep the abbreviations and add one plain-language gloss at the first appearance of each version kind on a screen; spell the elapsed unit out (`0 seconds`, `1 second`, `12 seconds`; KO keeps `초`) without re-announcing on each tick; add an audible boundary between area and versions only when versions exist.

## Boundaries & Constraints

**Always:** Version numbers, their targets and abbreviated labels (`Topic vN`, `Purpose vN`, `Decision wording vN`, material versions) stay byte-identical. Glosses are new `Msg` variants with EN and KO, `EXAMPLES` entries and `example_index` (next index 2338), rendered once per screen per version kind as `<p class="type-meta version-gloss" data-gloss="topic|purpose|wording|material">` (header: one `p` with `data-gloss="topic purpose"` hidden from nobody). The elapsed span stays outside the stage `role="status"` element. The audible boundary is a visually-hidden lead-in `span` placed before the versions span, rendered only when header facts exist; the CSS `·` stays on the versions span (decorative). The only existing English sentence that changes is `ProgressElapsed` (`{n} s` becomes `{n} seconds`, `1 second`); every other existing English sentence stays byte-identical.

**Never:** Change what a version number counts, wire, domain, server or permission logic. Conflate wording version with official version, or with invariant `ChangeVersion` / relation source versions (no gloss on those). Put a gloss inside an existing label node. Re-announce elapsed time (no live region on it). Delete previous-generation files (D32).

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Four versions on one topic | topic v, purpose v, wording v, material v all different numbers | each keeps its own number and target; each kind has its own gloss at first appearance | none |
| Elapsed 0 / 1 / many | seconds 0, 1, 12 | EN `0 seconds`, `1 second`, `12 seconds`; KO `0초`, `1초`, `12초` | none |
| Tick | clock advances while a stage is shown | elapsed text changes; the status element text does not change (no new announcement) | none |
| Header with facts | purpose and topic versions present | accessible text reads area, then a hidden lead-in, then versions; gloss line present | none |
| Header without facts | no facts for this topic | no versions span, no lead-in, no separator, no gloss | none |
| Gloss repeats | several wording headings on one screen | one wording gloss for the screen, not one per heading | none |

</intent-contract>

## Code Map

- `crates/web/src/i18n.rs`, `i18n/en.rs`, `i18n/ko.rs` -- new `Msg` variants `HeaderVersionsLead`, `HeaderVersionsGloss`, `TopicVersionGloss`, `WordingVersionGloss`, `MaterialVersionGloss`; `ProgressElapsed` singular/plural (EN); update the `assistance_english_equals_the_contract_sentences` literal `12 s` to `12 seconds`.
- `crates/web/src/context_header.rs` + `style/tailwind.css` -- lead-in span and gloss line (header facts only).
- `crates/web/src/home.rs` -- topic-list gloss; `agreement.rs` (decision, current wording) and `official.rs` -- wording gloss at first wording-version appearance; `materials.rs` -- material gloss at the first material card; evidence/claims and concept relation screens where `title vN` / `Decision wording vN` appear without the above -- one gloss per screen.
- `crates/web/src/job_progress.rs` -- elapsed formatting stays outside the status element; Rust tests at `job_progress.rs`, `assistant_forms.rs`, `breadth_depth.rs`, `wording_suggestions.rs`, `locale_ssr_tests.rs` migrate `N s` literals.
- e2e: `progress-tracer.spec.ts`, `progress-all-jobs.spec.ts` (elapsed regexes), `support.ts` helpers, new `e2e/version-terms.spec.ts` (registered in `playwright.config.ts` and root `README.md`).
- `xtask/src/experience.rs` -- static gate; new text goes through `Msg`.

## Tasks & Acceptance

**Execution:**
- [ ] i18n -- five new Msgs (EN/KO, examples, indices) and `ProgressElapsed` singular/plural
- [ ] header -- audible lead-in (facts only) and gloss line; gloss anchors on home, decision, official, materials, evidence and concept screens, once per screen per kind
- [ ] Rust tests -- elapsed 0/1/many EN and KO, header with and without facts, glosses once per screen, existing labels byte-identical
- [ ] e2e -- migrate elapsed regexes; new `version-terms.spec.ts` (four versions keep targets and numbers, EN and KO, glosses once, header accessibility tree with and without facts, elapsed changes without a new status announcement)

**Acceptance Criteria:**
- Given four different version numbers, then each keeps its target and number and has its gloss at first appearance.
- Given EN or KO, then elapsed reads 0, 1 and several seconds correctly and a tick changes only the elapsed text.
- Given header facts, the accessibility tree separates area from versions; given none, there is no separator or lead-in.
- Given both stacks, experience-check passes (0 violations) and the full e2e passes.

## Implementation Notes

## Plan Change Log

- `focus_element_in_view_when_settled` (new, `section_scroll.rs`) is used by the work mode switch only: after the taller header (the gloss line), the switch kept focus but ended 1px below the window at 320x568 because `focus()` does not scroll an element that already has focus. The new function focuses and scrolls to the nearest edge. All other focus requests are unchanged.

- The gloss paragraph is `<p class="type-meta" data-gloss=...>`, not `type-meta version-gloss`: the experience gate (C1) accepts DESIGN classes only and `version-gloss` is not one. The `data-gloss` attribute is the contract for tests.
- `progress-all-jobs.spec.ts`: the English 320px summary stage plus the spelled-out `12 seconds` takes a third line; the third line is allowed for that case only, the two-line limit stays elsewhere.

## Review Triage Log

- Official view repeats the wording gloss on the composed screen: **patch** (one gloss per screen; composed-screen test).
- Gloss says the topic version advances on every topic change: **patch** (reworded to the shared context).
- Wording gloss missing on Artifacts, Client Relay and Impact: **patch** (one per screen).
- `topic_screen_tests` claims-gloss test counted from an empty wire: **patch** (visible material, separate empty case).
- Gloss class `version-gloss` required by the plan: **reject** -- the C1 gate forbids non-DESIGN classes; the plan now says so (Plan Change Log).
- Progress-layout limit relaxed for every job: **patch** (third line for English 320px only).
- e2e gloss checks only `/\S/`: **patch** (exact sentence per locale and kind).
- Observer misses status-node replacement: **patch**.
- Material gloss placement (Decision change banner `title vN -> vM` without a cited claim; Evidence gloss under Claims with no claims): **reject** -- the gloss is once per screen where a material version first appears in a form or list; the banner is a transient summary line and a gloss there would repeat on every revision. Recorded as a residual risk.
- Concepts gloss above the whole list while the reference sits in a closed disclosure: **reject** -- hidden content cannot carry the first-appearance gloss; the gloss stays at screen scope, once.
- Two-stack gate not yet evidenced at review time: **no change** -- the full e2e on both stacks runs after the patches.

## Design Notes

## Verification

**Commands:**
- `cargo fmt --all --check`; workspace clippy `--features ideapot-adapters/pg -D warnings`; wasm clippy (`-p ideapot-web --features web --target wasm32-unknown-unknown`); `cargo test --locked -p ideapot-web --features server --lib`; `cargo xtask experience-check`; `cargo xtask verify` -- expected: pass
- Full e2e on PG and Turso via the verify-browser runner -- expected: all pass

## Auto Run Result

**Built.** Version abbreviations are unchanged; each version kind has a one-sentence plain-language gloss once per screen (`p[data-gloss]`: header topic+purpose, home topic list, decision/official/artifacts/client relay/impact/concepts wording, materials/evidence/relied-evidence material); the elapsed time reads `0 seconds`, `1 second`, `12 seconds` (KO `초` unchanged) outside the live status, which does not change on a tick; the header has a visually-hidden `Versions:` / `버전:` lead-in between area and versions only when facts exist.

**Verification (after the last edit):**
- `cargo fmt --all --check`, workspace clippy, wasm clippy (`--features web`), `cargo test -p ideapot-web --features server --lib` (1417 passed), `cargo xtask experience-check` (0 violations), `cargo xtask verify` (all guards passed; run before the last one-function change, which clippy, wasm clippy, unit tests and experience-check re-covered).
- Full e2e before the work-mode scroll fix: PG 299 passed, Turso 299 passed; on both the one failure was `overview-decision-usability.spec.ts:636` (320x568 EN, work mode switch 1px below the window), 4 `sharing-defaults` did not run.
- After the fix: `overview-decision-usability`, `progress-all-jobs` pass on PG and Turso; `work-mode` 5/5 on both; `sharing-defaults` 4/4 on both. (`work-mode.spec.ts:94` fails if run right after `overview-decision-usability` in one invocation because that spec's attention items on the shared tracer accounts remain; it passes alone and in the real order, as in both full runs.)

**Residual risks:** a decision-screen change banner (`title vN -> vM`) without a cited claim has no material gloss; the concept gloss stands at screen scope while its wording reference may be in a closed disclosure; the English 320px progress line may take a third line (allowed for that case only); the real screen-reader speech of the new lead-in and the Korean gloss meaning are not measured (12.32, 14.10/13.9). The Client Relay gloss can show while the preview is closed.

