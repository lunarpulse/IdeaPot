---
title: '8.41 모델 전송 직전에 입력 자료의 삭제·공유 중지를 다시 확인한다'
type: 'fix'
ticket: '41'
created: '2026-12-22'
status: done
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

- `crates/application/src/ports/persistence.rs` -- `CommitPort::verify_snapshot(topic_guard, expected_versions)`: reads, writes nothing, `Conflict` when a commit with them would conflict. There is no default: a wrapper forwards it. On success it returns a held guard (`Box<dyn CommandExecutionGuard>`) that excludes ledger commits until dropped (see Dispatch atomicity).
- `crates/application/src/services/model_admission.rs` -- `call_model` keeps a clone of the guard and the pins less the session stream, and calls `verify_snapshot` under the gate.
- `crates/application/src/testkit/commit_memory.rs` -- `check_snapshot` is the commit's version and guard check, now shared by `commit` and `verify_snapshot`.
- `crates/adapters/src/pg/topic_store.rs`, `crates/adapters/src/turso/commit.rs` -- `guard_tripped` extracted from `commit` and shared with `verify_snapshot`; the stream version comparison is the commit's.
- Conformance: `testkit/conformance/persistence.rs` (topic guard block) checks `verify_snapshot` on every backend; the PG and Turso harness wrappers forward it.

## Dispatch atomicity (ticket 8.41, atomic round)

**Invariant:** between the successful snapshot check and the first poll of the provider future, no ledger commit of the store lands. `verify_snapshot` returns the hold; `call_model` drops it right after the first poll (`poll_fn`) and before the response await, so the hold never spans the provider's response. An error, a panic or a cancelled call drops it with the locals; a failed check returns no hold.

**Per backend:**
- Memory (`commit_memory.rs`): `commit` takes `commit_barrier` (a tokio `RwLock`) exclusively after the injected-hold wait and before the state mutex; `verify_snapshot` takes it shared (`read_owned`, a `Send` guard) and keeps it in the hold. The state mutex (a non-`Send` parking_lot guard) is never held by the hold.
- PostgreSQL (`pg/topic_store.rs`): `verify_snapshot` opens a READ COMMITTED transaction, takes `pg_advisory_xact_lock_shared` on the ledger barrier (`PG_ADVISORY_LEDGER_NS`/`PG_ADVISORY_LEDGER_BARRIER`, which every writer takes exclusively), runs its reads in it and returns the open transaction as the hold; dropping it rolls back and releases the lock.
- Turso (`turso/commit.rs`): the hold is the owned single-writer `barrier` mutex that commit, ledger append, ledger writer and erasure all take. Owned, so releasing it from the `Offloaded` pool thread or another thread is fine; the `Offloaded` wrapper hops the call and returns the hold unchanged. Residual: the barrier is process-local, so a commit by another process on the same database file (shared dev runtime, CLI beside the server) is excluded only by the database's own write lock, not by this hold.

**Lock order** (outer to inner): command guard, dispatch gate, ledger barrier (hold). A commit takes only the barrier (memory `commit_barrier` then state mutex; PG advisory barrier then row work; Turso barrier then the immediate transaction) and no commit path takes the command guard or the dispatch gate, so there is no reverse order. The hold is acquired last, held only across a poll that does no database call (the provider future's first poll sends the request; no port of the store is called), and released before the gate. The same task takes no commit while holding it.

**Tests:** the topic-guard block of the persistence conformance (every backend: memory, PG, Turso) holds the `verify_snapshot` guard, attempts a commit, asserts it does not complete within a timeout, drops the guard and asserts the commit completes. The `dispatch_recheck_*` tests are unchanged.

## Tests

- `crates/application/tests/deletion_dependents.rs`, `Window::AfterAdmission` (a commit wrapper that lands the request right after the admission commit returned), the `dispatch_recheck_*` tests:
  - a deletion request after admission: question, summary, claim draft, breadth and depth, automatic question call the provider 0 times, `CallConflict`, one debit, nothing recorded;
  - a share stop after admission: question, summary, breadth and depth, automatic question likewise (with a no-stop control that answers once);
  - unrelated changes (an unrelated material deleted or revised, the root only revised, an unrelated share stopped) still call the provider once.

## Verification

Not run by the author of this record; the orchestrator's gates apply: `cargo test -p ideapot-application --test deletion_dependents --test ai_session`, the memory persistence conformance, and the PG and Turso conformance suites.

## Review Triage Log

### 2026-12-23 — Review pass
- verdicts: 2 findings — patch 2
- findings:
  - `[P1]` `[patch]` The trait default accepted everything and two production wrappers did not forward it; the method is required.
  - `[P1]` `[patch]` A deletion or share stop could commit between the recheck reads and the call; the recheck now holds the ledger barrier until the provider is entered.

## Auto Run Result

**Summary.** A deletion request or share stop committed before the provider is entered gives no provider call.

**Verification.** clippy, workspace tests (5,299), xtask verify, memory/Turso/PostgreSQL conformance, PostgreSQL adapter and ignored suites and the RustFS suite passed at bbeb1ad.
