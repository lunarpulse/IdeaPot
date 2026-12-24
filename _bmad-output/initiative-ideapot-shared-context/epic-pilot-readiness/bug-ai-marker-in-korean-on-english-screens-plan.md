---
title: '13.25 The AI marker follows the screen language'
type: 'bugfix'
ticket: '25'
created: '2026-12-24'
status: 'built'
baseline_revision: '3405b8b6'
route: 'one-shot'
route_source: 'auto'
risk: 'low'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
context: []
---

## Intent

**Problem:** The marker on AI output, "생성된 내용(검증 아님)", is Korean on English screens too, so a member who reads only English cannot read that the content is not verified. A plan of epic 12 had fixed one wording for both languages.

**Approach (user's decision, 2026-12-24):** English screens show "Generated content (not verified)". Korean screens stay as they are. Stored content does not hold the marker, so nothing stored changes.

## Review Triage Log

Pass 1 (light review, 2026-12-24): no findings.

## Auto Run Result

**Verification (2026-12-24, together with 13.26; exit status 0).** Web tests: 1,596 passed; both web clippy runs; `cargo xtask verify`: `ALL GUARDS PASSED`; full browser suite in 4 shards: 389 passed on PostgreSQL and on Turso.

## Implementation Notes

One catalogue value; the marker leaves the list of values that are the same in both languages, so the catalogue test now requires two different texts. The tests and the two README lines that quoted the Korean marker on an English screen quote the English one. The Korean screen test keeps the Korean marker.
