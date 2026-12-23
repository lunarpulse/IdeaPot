---
title: '8.41 모델 전송 직전에 입력 자료의 삭제·공유 중지를 다시 확인한다'
type: 'fix'
ticket: '41'
created: '2026-12-22'
status: in-review
risk: 'high'
---

## Intent

**Problem:** `call_model` rechecks only the provider approval under the dispatch gate. A material deletion request or a share stop of a material in the built request that commits after the admission and before the provider future is entered still has the text sent; the call then ends at the result commit as a charged conflict (deferred-work entry of `story-answer-suppress-plan.md`, found in review of 4.14 and the 2026-12-22 closure re-check).

**Approach:** Under the dispatch gate, right after the approval recheck and before the provider future is created, `call_model` asks the commit port whether the slot's own guard and stream versions still hold (`CommitPort::verify_snapshot`). They are the ones the admission commit and the result commit are judged by, so no second dependency model exists: the frozen `TopicSnapshotGuard` (approval position, deletion roots, material grants) and the context stream pins (`expected_versions`) of the caller. The session stream is left out of the pins because the admission itself advanced it.

## Boundaries & Constraints

- A conflict is the existing refusal for a charged call: `CallConflict`, debit kept, no provider call, nothing recorded. Any other port error is `CallInterrupted`. The approval recheck keeps its `CallDenied`.
- Unrelated changes (a material, share or revision that is in no pin and no deletion root of the call) do not block: the check is the same predicate the result commit applies.
- Every caller of `call_model` passes its guard and pins already (`ai_session` question and summary, breadth and depth, claim draft, wording clarification, automatic question steps, expert suggestion); none changes.
- No schema, wire or event change.

## Code Map

- `crates/application/src/ports/persistence.rs` -- `CommitPort::verify_snapshot(topic_guard, expected_versions)`: reads, writes nothing, `Conflict` when a commit with them would conflict. The default accepts (a wrapper that does not forward it); memory, PG and Turso implement it.
- `crates/application/src/services/model_admission.rs` -- `call_model` keeps a clone of the guard and the pins less the session stream, and calls `verify_snapshot` under the gate.
- `crates/application/src/testkit/commit_memory.rs` -- `check_snapshot` is the commit's version and guard check, now shared by `commit` and `verify_snapshot`.
- `crates/adapters/src/pg/topic_store.rs`, `crates/adapters/src/turso/commit.rs` -- `guard_tripped` extracted from `commit` and shared with `verify_snapshot`; the stream version comparison is the commit's.
- Conformance: `testkit/conformance/persistence.rs` (topic guard block) checks `verify_snapshot` on every backend; the PG and Turso harness wrappers forward it.

## Tests

- `crates/application/tests/deletion_dependents.rs`, `Window::AfterAdmission` (a commit wrapper that lands the request right after the admission commit returned), the `dispatch_recheck_*` tests:
  - a deletion request after admission: question, summary, claim draft, breadth and depth, automatic question call the provider 0 times, `CallConflict`, one debit, nothing recorded;
  - a share stop after admission: question, summary, breadth and depth, automatic question likewise (with a no-stop control that answers once);
  - unrelated changes (an unrelated material deleted or revised, the root only revised, an unrelated share stopped) still call the provider once.

## Verification

Not run by the author of this record; the orchestrator's gates apply: `cargo test -p ideapot-application --test deletion_dependents --test ai_session`, the memory persistence conformance, and the PG and Turso conformance suites.
