---
title: '13.28 The deletion row loses the keyboard focus when it confirms by itself'
type: 'bugfix'
ticket: '28'
created: '2026-12-24'
status: 'built'
baseline_revision: '49ca382edeb67f07492ddcec7a996b672931223e'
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

**Problem:** The row of a material whose deletion is under way reads its progress again by itself (13.23, 13.26). When such an automatic read finds the deletion confirmed while the keyboard focus is on "Check again", the button goes away and the focus falls back to the document. A press on that button already does the right thing: it shows the confirmed notice and moves the focus to `delete-progress-{id}-notice`. This was left in deferred-work under 13.23 and 13.26.

**Approach:** When an automatic read (the first after a live update, or a repeated one) confirms the deletion and the focus is on `delete-progress-{id}-retry` at that moment, show the same confirmed notice and move the focus to it, as the press does. When the focus is anywhere else, nothing about focus changes and no notice is shown: an automatic read never takes the focus from what the person is doing. The focus is asked before the new state is drawn. The bounded number of reads, the generation checks and the server-side render stay as they are. On the server build the focus check compiles and answers "no".

## Code Map

- `crates/web/src/materials.rs`
  - `has_focus(id)`: asks `document.active_element()` on the web build; always false on the server build.
  - `tell_check(progress, read, notice, base)`: the answer branch that `onretry` had inline (set notice, set read, name the element that takes the focus). `onretry` and the automatic path both call it.
  - `show_automatic(progress, read, notice, material_id)`: used by the first read and by each repeated read of `PendingDeletionRecord`.
- `e2e/material-deletion.spec.ts`: `confirmByItself` and its two tests, next to the other automatic-read tests.

## Tasks

- [x] Add `has_focus`, `tell_check` and `show_automatic` in `materials.rs`; route `onretry`, the first read and the repeated reads through them.
- [x] Browser test: focus on "Check again" by keyboard focus (no press), the held automatic read is released saying "Confirmed", the notice is focused and says so.
- [x] Browser control: focus on the row, the same confirmation leaves the focus on the row and shows no notice.
- [x] Run `material-deletion.spec.ts`, web tests, clippy for both web builds (caller).

## Review Triage Log

Pass 1 (quick, 2026-12-24): no findings. Checked: the focus moves only from the check button, no stale or second notice, the press path is unchanged, no write after the row is gone.

## Auto Run Result

**Verification (2026-12-24).** `material-deletion.spec.ts` with `--repeat-each=3`: 45 passed on PostgreSQL and on Turso. With the fix taken out, the new test fails with the focus on `BODY` and the control still passes. Full browser suites in 4 shards: 391 passed on PostgreSQL and on Turso. Clippy (workspace and wasm), server and web tests (1,693 passed), `cargo xtask verify`: exit 0.
