---
title: '17.4 Reflected attention read does not grow with topic count on Turso'
type: 'bugfix'
ticket: '4'
created: '2026-12-23'
status: 'built'
baseline_revision: '31976d3072ba95c77e3f7a2dbbbed46f8150c05a'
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
- [x] `crates/adapters/tests/turso_tracer.rs` -- add `reflected_attention_fixed_membership_topic_growth`: seed through the real handler, warm the read, take alternating repeated samples at 20 and 200 total topics with the viewer in 20, print both medians, the ratio and a per-port-call breakdown; add the member-growth and lagged-replay measurements as printed diagnostics.
- [x] plan `## Implementation Notes` -- record the measured numbers before any adapter change, and the decision they lead to.
- [x] `crates/adapters/src/turso/topic_store.rs` -- only if the fixed-membership ratio exceeds the bound: batch the list title and access queries, then, if the breakdown names it, the artifact lookup (query or index in `migrations-turso/`); re-measure and record.
- [x] same test -- assert the ratio bound once the numbers hold; if topic count is not the cause, keep the test as a diagnostic without the assertion and name the new ticket in the notes.

**Acceptance Criteria:**
- Given the measurement, when it is recorded, then the plan shows medians, sample counts and ratio at both topic counts, before and after any change.
- Given a confirmed per-topic cost, when the fix is in, then the test asserts a ratio of at most 4 and passes three runs in a row.
- Given any adapter change, when `cargo xtask conformance` runs, then the transcripts are identical, and `attention-list.spec.ts` and `attention-surfaces.spec.ts` pass on Turso.

## Implementation Notes

**Measurement (before any adapter change).** `reflected_attention_fixed_membership_topic_growth` in `crates/adapters/tests/turso_tracer.rs` uses the production composition (`open_dev_database`, migrations, `TursoCommit::new_dev`, `Offloaded` on commit, topic store and ledger reader; debug build). Two databases, the viewer in the same 20 topics in both, 15 alternating samples each after a warming read that folds the projection. Two runs:

| Run | 20 topics in the database (median) | 200 topics (median) | Ratio |
|-----|-----------------------------------|---------------------|-------|
| 1 | 0.1793 s | 0.2024 s | 1.13 |
| 2 | 0.1832 s | 0.2059 s | 1.12 |

The read returns the same item count at both sizes. Per-port breakdown (one pass over the viewer's 20 topics, run 1): at 20 / 200 topics `list_topics` 0.024 / 0.029 s, `workbench_snapshot` x20 0.083 / 0.098 s, `session_facts_for_topic` x20 0.023 / 0.023 s, `topic_access_snapshot` x20 0.044 / 0.045 s. Every port is flat in the number of topics the viewer cannot see, including the `events` artifact subquery in `workbench_snapshot` (which scans `events`, but these fixtures hold only topic-open events, so its growth with a large events table is not exercised).

Diagnostics (not asserted): viewer in 20 of 20 topics 0.18 s; viewer in 200 of 200 topics, 5 samples, median 2.03 s and 1.97 s (about 10 ms per member topic, linear in membership: roughly 9 ms at 20, 10 ms at 200). A read 10 topic commits behind the head: first read 0.371 s and 0.355 s against 0.315 s and 0.323 s for the next, so replay of 10 commits costs about 0.04 to 0.06 s here.

**First measurement was not enough.** Its decision (below, superseded) held only for fixtures with one event per topic: the `events` scan in `workbench_snapshot` (`stream_id IN (SELECT stream_id FROM events WHERE event_type = 'ArtifactLinkedToTopic' AND json_extract(...) = ?)`, run once per member topic, no index on `event_type`) was not exercised. Browser evidence (last full Turso run: 1,904 `read_attention_reflected` calls, 31 of 1 s or more, none in the first third, maximum climbing from 0.1 s to 3.4 s) pointed to cost growing with the database.

**Second measurement (before the adapter change).** Same test, but each of the 180 topics the viewer cannot see also holds 60 events committed through the real commit port (200-topic database: 11,000 events; 20-topic database: 20 events); the viewer's 20 topics are identical in both; 15 alternating samples each. Median 0.1758 s at 20 topics, 0.6760 s at 200, ratio 3.85 (close to the bound, so the ratio alone is a weak guard). The breakdown names the cause: `workbench_snapshot` x20 grew from 0.080 s to 0.573 s (7x); `list_topics` 0.023 to 0.030 s, `session_facts_for_topic` 0.022 to 0.023 s, `topic_access_snapshot` 0.043 to 0.045 s stayed flat. `EXPLAIN QUERY PLAN` of the snapshot's events query: `SCAN events` for the `ArtifactLinkedToTopic` subquery. Hypothesis confirmed for realistic topics.

**Change.** `migrations-turso/0014_events_event_type_index.sql`: `CREATE INDEX IF NOT EXISTS idx_events_type_stream ON events(event_type, stream_id)`, registered in `turso::migrate` after 0012 (idempotent, so it upgrades existing files in place). No query, result row or order changed.

**Third measurement (after).** Plan: `SEARCH events USING INDEX idx_events_type_stream (event_type=?)`. Medians at 20 / 200 topics, 15 samples each, three runs in a row: 0.1777 / 0.1899 s (ratio 1.07), 0.1779 / 0.1890 s (1.06), 0.1701 / 0.1819 s (1.07); a first run after the change gave 0.1843 / 0.1973 s (1.07). `workbench_snapshot` x20 at 20 / 200 topics: 0.082 / 0.086, 0.088 / 0.089, 0.079 / 0.083 s: flat. Member growth (diagnostic, viewer in 200 of 200 topics): about 2 s, unchanged (linear in membership, about 10 ms per member topic; per-topic loop out of scope). Replay of 10 commits: about 0.02 to 0.07 s extra.

Test, after review: `workbench_snapshot_artifact_link_lookup_uses_the_event_type_index` runs by default (well under a second) and requires a successful, non-empty plan that names `idx_events_type_stream` and has no `SCAN events`. `reflected_attention_fixed_membership_topic_growth` (about 45 s, `#[ignore]`, run by a step of the `conformance` CI job with `-- --ignored`) asserts ratio <= 2.0, not 4, because the unfixed read measured 3.85 and the fixed one 1.06 to 1.07; its breakdown now also times the preference read through the ledger port (once per read). `cargo test -p ideapot-adapters --features turso` for `turso_tracer`, `turso_persistence_conformance`, `turso_recovery_replay`, `turso_recovery_handoff` all pass. `cargo xtask conformance` and the browser specs are left to the orchestrator.

**Remaining limit.** The index narrows by event type only: artifact links of topics the viewer cannot see are still examined once per member topic (`json_extract` on each `ArtifactLinkedToTopic` row), and the fixture holds no such events, so growth with the number of artifact links is not measured.

**Superseded first decision** (fixtures with one event per topic): topic count alone was not the cause (ratio about 1.1); the per-member-topic loop remains a separate cost, the candidate for a new ticket (multi-topic snapshot), baseline above.

## Plan Change Log

- 2026-12-23: the adapter task said to change the lookup only if the ratio exceeded 4. The realistic measurement gave 3.85 with the cause named by the breakdown and the query plan. The approved intent (remove the cost if the read grows with topics the viewer cannot see) decided it; the ratio bound became 2.0, stricter than the approved 4.

## Review Triage Log

Pass 0 (orchestrator, before the review): the first conclusion, "topic count is not the cause", was sent back because the fixture topics held one event each while the browser log showed the cost growing with the database.

Pass 1 (quick lens, 2026-12-23).

| Verdict | Route | Finding | Evidence |
|---|---|---|---|
| false | reject | the change shipped although the ratio had not crossed 4 | the frozen intent asks for the cost to go when the read grows with hidden topics; it grew 3.85 times (see the change log) |
| low | record | artifact links of hidden topics are still examined once per member topic | the index narrows by event type only; recorded under Remaining limit and in deferred-work |
| medium | patch | the plan assertion passed when the query failed, and the bound of 4 accepted the unfixed read | errors became strings; the bound is now 2.0 and the plan must name the index |
| low | patch | the breakdown omitted the preference read | the service always makes it; it takes about 0.5 ms |
| false | reject | conformance and browser specs were not run | they are the orchestrator's part and ran afterwards (below) |
| medium | patch | the measurement added about 45 s to the default test run (orchestrator) | split into a fast plan test and an ignored timing test that the CI conformance job runs |

## Auto Run Result

**Summary.** The home attention read on Turso no longer grows with topics the viewer cannot see. The cause was a full scan of `events` once per member topic; an index on event type and stream removes it. Ratio at ten times the topics: 3.85 before, 1.07 after.

**Verification (2026-12-23, after the review fixes; exit status 0 for each).** `cargo fmt --all -- --check` and `cargo clippy -p ideapot-adapters --all-targets --features turso -- -D warnings` (both failed once on the test file and passed after a formatting and a scoped clock-lint fix); `turso_tracer`, `turso_recovery_replay`, `turso_recovery_handoff`; the ignored growth test: ratio 1.07; `cargo xtask conformance`: all 3 backends passed, transcripts identical; `attention-list.spec.ts` and `attention-surfaces.spec.ts` on Turso: 9 passed; `cargo xtask verify`: `ALL GUARDS PASSED`.

**Residual.** The read still costs about 10 ms (debug build) for each topic the viewer belongs to. Whether the slow calls of a full browser run are gone is measured at the epic-close run (17.6).

## Design Notes

A bound of 4 for a tenfold increase separates near-linear growth from noise without asserting a constant. Alternating samples and medians reduce the effect of machine load; the test runs alone in its binary's default order and is not a micro-benchmark gate on absolute time.

## Verification

**Commands:**
- `cargo test -p ideapot-adapters --features turso --test turso_tracer reflected_attention_fixed_membership_topic_growth -- --nocapture` -- expected: pass; medians and ratio printed
- `cargo xtask conformance` -- expected: all 3 backends passed; transcripts identical
- `scripts/verify-browser.sh . <owned evidence dir> turso attention-list.spec.ts attention-surfaces.spec.ts` -- expected: pass (only after an adapter change)
