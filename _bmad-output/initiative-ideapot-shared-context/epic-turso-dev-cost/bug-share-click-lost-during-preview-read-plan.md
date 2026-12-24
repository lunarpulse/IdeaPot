---
title: '17.8 A Share press during a preview read has a result'
type: 'bugfix'
ticket: '8'
created: '2026-12-24'
status: 'built'
baseline_revision: '96c8ba1'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
context: []
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Problem:** When a live update makes the open sharing preview read again, a press on Share in that moment is dropped. Nothing is shared and the page says nothing.

**Approach:** Keep the press until that read returns. If the preview is the same as the one the person was looking at, share it once. If it differs in any way, or the read fails, share nothing and say that the preview changed and Share must be pressed again.

## Boundaries & Constraints

**Always:** Only content, recipients and versions the person was looking at when they pressed can be shared. A kept press is used at most once. Changing an item or a recipient, or closing the preview, drops it. The confirmation for an online copy must hold at the press and again when the press is used. The new sentence exists in English and Korean and is announced once.

**Never:** No change to the server's checks: it still refuses changed versions. No wait before a normal press. No loosened assertion in a spec.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Read returns the same preview | press while reading | shared once | as a normal share |
| Content, candidates, blocks or versions differ | press while reading | nothing shared; sentence shown; button usable | person presses again |
| Read fails | press while reading | nothing shared; the existing unavailable message | person reopens |
| Two presses while reading | same choice | one share | none |
| Recipient changed or preview closed while reading | kept press | press dropped, nothing shared | none |
| Press when ready | no read running | as today | none |

</frozen-after-approval>

## Code Map

- `crates/web/src/sharing_preview.rs:1166-1278` -- `PreviewBody`: the resource that reads the preview, `is_ready`; `:1286-1560` -- `PreviewReady`: `share_ready`, the acknowledgement key, and the `share-confirm` handler that returns silently; `:164` -- `share_ready`.
- `crates/web/src/i18n.rs`, `i18n/en.rs`, `i18n/ko.rs` -- the catalogue for the new sentence.
- `e2e/support.ts` -- `appliedShareFrame` (12.39) and the preview helpers; `e2e/sharing.spec.ts:182-220` -- existing stale-preview test, the home of the new one.
- `e2e/deletion-dependents.spec.ts:55-61` -- the helper that met the race. Unchanged: it is the check.

## Tasks & Acceptance

**Execution:**
- [x] `crates/web/src/sharing_preview.rs` -- keep a press with the preview value and choice it was made on; use or drop it when the read settles.
- [x] the catalogue -- one sentence in both languages.
- [x] `crates/web` tests -- the decision (same, different, failed, choice changed) as a pure function.
- [x] `e2e/sharing.spec.ts` -- hold the preview read, press Share, then release: once with the same answer (one share request), once with a changed one (no request, the sentence, a second press shares).
- [x] `README.md` -- the known-results row of the lost `Share` click.

**Acceptance Criteria:**
- Given a held read, when Share is pressed and the same preview returns, then exactly one share request is sent.
- Given a held read, when Share is pressed and a different preview returns, then no share request is sent and the sentence is announced once.
- Given both backends, when the sharing specs and `deletion-dependents.spec.ts` run, then they pass.

## Implementation Notes

## Plan Change Log

## Review Triage Log

Pass 1 (quick lens, 2026-12-24). All four findings were routed to `patch` and fixed.

| Verdict | Finding | Fix |
|---|---|---|
| high | a kept press could share from a preview that was closed and opened again | the press is bound to one opening |
| high | a recipient switched off and on again before the page noticed left the press alive | every edit of the choice drops it at once |
| medium | a press at the edge between ready and reading was still lost | both paths go through one decision on the preview shown and the live state |
| low | the "preview changed" sentence came back after an edit was undone | cleared on the first edit |

## Auto Run Result

**Summary.** A press on Share while the preview reads again is kept. It shares once if the preview is unchanged; otherwise nothing is shared and the page says that the preview changed.

**Verification (2026-12-24; exit status 0).** With the change switched off, the new tests in `sharing.spec.ts` and `private-panel-usability.spec.ts` failed. With it: `sharing.spec.ts`, `private-panel-usability.spec.ts`, `connector-sharing.spec.ts` and `deletion-dependents.spec.ts` on both backends; full suite on PostgreSQL (384 passed) and serial on Turso (384 passed); web tests, both clippy runs and `cargo xtask verify`.

**Residual.** Any write in the topic changes the versions, so when another member is active the person presses twice. That is the safe side.

## Design Notes

Keeping the press only when the preview is identical means the person's decision is about exactly what is sent. A simpler fix, only saying that the press was not taken, is safe too, but makes people press twice whenever someone else is active in the topic.

## Verification

**Commands:**
- `cargo test -p ideapot-web --features server` and both `ideapot-web` clippy runs of the README -- expected: no failures, no warnings
- `scripts/verify-browser.sh . <owned evidence dir> both --project=existing --no-deps sharing.spec.ts deletion-dependents.spec.ts connector-sharing.spec.ts` -- expected: all pass
- `cargo xtask verify` -- expected: `ALL GUARDS PASSED`
