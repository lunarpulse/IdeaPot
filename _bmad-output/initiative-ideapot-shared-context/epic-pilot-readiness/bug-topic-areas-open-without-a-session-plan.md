---
title: '13.29 Topic area addresses do not send a signed-out visitor to sign-in'
type: 'bugfix'
ticket: '29'
created: '2026-12-24'
status: 'built'
baseline_revision: '49ca382edeb67f07492ddcec7a996b672931223e'
route: 'one-shot'
route_source: 'auto'
risk: 'low'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
---

## Intent

**Problem:** `is_protected_path` in `crates/server/src/auth.rs` covers `/topic/…` but not `/topics/…`, where the evidence, understanding, decision, concepts, impact, artifacts, handoff, client relay and sharing areas live. A visitor without a session who opens such an address gets an empty signed-out frame with failed reads instead of the sign-in page. No content leaks: every read checks the session on the server.

**Approach:** Treat `/topics/…` like `/topic/…`. Found in the 12.5 review, whose plan did not allow a change there.

## Boundaries

No change to what a signed-in member sees, to the read checks or to the API answers. A visitor lands on `/login` as for `/topic/…`; coming back to the wanted address after sign-in is not part of this ticket, because `/topic/…` does not do it either.

## Tasks

- [x] Add `/topics/` to `is_protected_path` and rows to its unit test.
- [x] A browser test opens a topic area without a session and lands on the sign-in page.

## Review Triage Log

Pass 1 (quick, 2026-12-24): no findings. Checked: no asset, form post, locale or sign-out request lives under `/topics/`; no other test opens a topic area without a session.

## Auto Run Result

**Verification (2026-12-24).** The unit test covers a topic area and a near miss. `tracer.spec.ts` opens a topic, one of its areas and the home without a session and lands on the sign-in page each time. Full browser suites in 4 shards: 391 passed on PostgreSQL and on Turso. Clippy (workspace and wasm), server and web tests (1,693 passed), `cargo xtask verify`: exit 0.
