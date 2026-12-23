---
title: '17.4 Reflected attention read does not grow with topic count on Turso'
type: 'bugfix'
ticket: '4'
created: '2026-12-23'
status: 'ready-for-dev'
baseline_revision: ''
route: 'full'
route_source: 'auto'
risk: 'medium'
review: ''
review_source: ''
lenses_ran: []
review_loop_iteration: 0
context: []
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Problem:** A full Turso browser run has 15 to 25 `read_attention_reflected` calls of one second or more, the longest 2.2 to 3.6 seconds. They cluster in a few windows, which fits a cost that grows with the topics in the shared database, but no call was measured alone, so the cause is a hypothesis.

**Approach:** Measure first, in an adapter test without a browser: time the home attention read for one viewer with a fixed membership while the database holds N and then 10N topics, and attribute the time to its port calls. If the time grows with topics the viewer cannot see, remove that cost in the Turso adapter and keep the test as a guard. If it does not, record what the measurement shows and cut a ticket for that cause (user's decision, 2026-12-23).

## Boundaries & Constraints

**Always:** The read returns the same items, in the same order, with the same authorization recheck, conflict retries and cursor minimum. `cargo xtask conformance` transcripts stay byte-identical. The measurement uses the production composition (file database, migrations, `Offloaded` wrappers).

**Never:** No change to the application's per-topic loop, to a port signature, or to the PostgreSQL adapter: a multi-topic snapshot is a larger change the epic excludes. No timing assertion on absolute milliseconds. No fix for a cause the measurement did not show.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Fixed membership, more topics | viewer in 20 topics; database holds 20, then 200 | median read time at 200 is at most 4 times the median at 20 | test fails with both medians and the ratio |
| More member topics | viewer in 20, then 200 topics | reported only: the returned work grows with membership | not asserted |
| Projection behind the head | read after commits that were not folded | reported separately as replay time | not asserted |
| Topic count is not the cause | ratio near 1 before any change | plan records the attribution; new ticket for the cause found | no adapter change |

</frozen-after-approval>

## Code Map

- `crates/web/src/attention.rs:83-99,119-151` -- server function, 20 s home deadline.
- `crates/application/src/services/attention/mod.rs:271-306,389-560` -- lists once, then processes each viewer-accessible topic in turn: workbench snapshot, conditional subreads, session facts, final access check. Do not change.
- `crates/adapters/src/turso/topic_store.rs:933-990` -- list of member candidates, then per candidate title, members, related members and stream version (`:861-913`): the first batching candidate. `:1069-1155` workbench snapshot (existence, head, three access queries, three event streams, account handles); `:1094-1105` artifact subquery over `events`, which may grow with the whole table; `:1408-1436` session facts; `:993-1021` final access.
- `crates/adapters/src/turso/topic_store.rs:55-82,87-175` -- every read checks checkpoint against head; when behind it replays all ledger rows after the checkpoint under the writer barrier. One read can catch up many topics.
- `crates/adapters/src/pg/topic_store.rs:2594-2635` -- PostgreSQL batches the list metadata in one query; its per-topic loop is the same. Reference only.
- `crates/adapters/tests/turso_tracer.rs:15-48,850-897` -- `FileDb`, migrations, `handle_open_topic`: fixtures to reuse. `crates/application/src/testkit/conformance/persistence/artifact_attention.rs:160-190` -- how `AttentionReadPorts` is composed.
- `crates/server/src/otel.rs:413-440` -- `request served` with `url.path` and `duration_s`: the browser-side evidence.

## Tasks & Acceptance

**Execution:**
- [ ] `crates/adapters/tests/turso_tracer.rs` -- add `reflected_attention_fixed_membership_topic_growth`: seed through the real handler, warm the read, take alternating repeated samples at 20 and 200 total topics with the viewer in 20, print both medians, the ratio and a per-port-call breakdown; add the member-growth and lagged-replay measurements as printed diagnostics.
- [ ] plan `## Implementation Notes` -- record the measured numbers before any adapter change, and the decision they lead to.
- [ ] `crates/adapters/src/turso/topic_store.rs` -- only if the fixed-membership ratio exceeds the bound: batch the list title and access queries, then, if the breakdown names it, the artifact lookup (query or index in `migrations-turso/`); re-measure and record.
- [ ] same test -- assert the ratio bound once the numbers hold; if topic count is not the cause, keep the test as a diagnostic without the assertion and name the new ticket in the notes.

**Acceptance Criteria:**
- Given the measurement, when it is recorded, then the plan shows medians, sample counts and ratio at both topic counts, before and after any change.
- Given a confirmed per-topic cost, when the fix is in, then the test asserts a ratio of at most 4 and passes three runs in a row.
- Given any adapter change, when `cargo xtask conformance` runs, then the transcripts are identical, and `attention-list.spec.ts` and `attention-surfaces.spec.ts` pass on Turso.

## Implementation Notes

## Plan Change Log

## Review Triage Log

## Design Notes

A bound of 4 for a tenfold increase separates near-linear growth from noise without asserting a constant. Alternating samples and medians reduce the effect of machine load; the test runs alone in its binary's default order and is not a micro-benchmark gate on absolute time.

## Verification

**Commands:**
- `cargo test -p ideapot-adapters --features turso --test turso_tracer reflected_attention_fixed_membership_topic_growth -- --nocapture` -- expected: pass; medians and ratio printed
- `cargo xtask conformance` -- expected: all 3 backends passed; transcripts identical
- `scripts/verify-browser.sh . <owned evidence dir> turso attention-list.spec.ts attention-surfaces.spec.ts` -- expected: pass (only after an adapter change)
