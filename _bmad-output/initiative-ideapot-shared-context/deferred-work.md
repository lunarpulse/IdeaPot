- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-tracer-plan.md`
  summary: Make ledger event identifiers durable across processes (UUIDv7) instead of the process-local `IdPort::next_event_id` counter.
  evidence: `UuidV7Id::next_event_id` starts at 0 per process, so the seed CLI and the server both persist `metadata.event_id = 0` for their first event and every restart repeats values; no DB constraint depends on it today (the baseline `FakeId::new(1,1)` behaved the same). Entry 1.4's persistence suite identifies events by stream/version and ledger position. Durable identity and the AD-7 causation/correlation envelope need a separate migration story; the previously intended "before entry 11" ticket was never created.

## Deferred from: code review of story-ai-thin-path-plan (2026-10-15)

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-ai-thin-path-plan.md`
  summary: Verify stale AI-session responses across A→B→A navigation before changing the topic-ID completion guard.
  verdict: maybe-false; medium if an earlier visit's response can overwrite newer session state or a draft.
  evidence: `crates/web/src/routes.rs:1173` compares only the loaded topic UUID; open and resume use the same pattern. A delayed response could pass after returning to the same topic if Dioxus preserves the relevant component/signals, but that component lifetime was not established. A browser reproduction with a delayed answer, A→B→A navigation, and a newer draft/snapshot must settle whether an old completion can mutate the revisited page.

## Deferred from: persistence port conformance (2026-10-16)

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-port-conformance-suite-plan.md`
  summary: Add AD-12 content deletion conformance scenarios in epic 8 (`epic-audit-and-deletion`).
  evidence: Deletion must implement AD-4 dependent-copy invalidation and completion semantics; the current suite deliberately covers versioned writes and reads only.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-port-conformance-suite-plan.md`
  summary: Add attachment upload reservations to ContentStorePort in epic 3 (`epic-inputs-and-change`).
  evidence: Attachment reservations and BlobStorePort are outside the atomic text-content contract fixed by entry 1.4.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-port-conformance-suite-plan.md`
  summary: Convert PostgreSQL UUID columns to canonical text representation in epic 2 (`epic-backend-parity`).
  evidence: Backend parity requires canonical lowercase hyphenated UUID text; existing PostgreSQL UUID storage is intentionally unchanged by entry 1.4.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-port-conformance-suite-plan.md`
  summary: Integrate existing topic/access/AI projections with ProjectionStorePort in a new story, not the refactor sweep.
  evidence: Entry 1.4 fixes the generic keyed-state generation/checkpoint CAS contract, consumed only by its suite. Projection integration remains separate by user decision Q1 = C (2026-10-23).

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-port-conformance-suite-plan.md`
  summary: Schedule durable event identity and the AD-7 causation/correlation envelope as a new story.
  evidence: UUIDv7 identity changes event hash inputs and goldens, so it must be a deliberate migration separate from the persistence conformance clean cutover.

## Deferred from: code review of story-untitled-6-plan (2026-10-19)

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-untitled-6-plan.md`
  summary: Separate application instructions from contributed data in model prompts (prompt-injection hardening).
  verdict: medium.
  evidence: `PerspectiveRecord::render` (`crates/application/src/services/context_assembler.rs:20-39`) inserts any member's claim, condition, scope and invariant text verbatim into the prompt, and `OpenAiModel::answer` (`crates/adapters/src/llm.rs:80`) sends it as one user message with no system/developer message. Record text can therefore steer another member's private answer. The app-owned notice, counts and lineage stay intact because the application overwrites them. Topic title, purpose and history follow the same pattern since `ai-thin-v1`.
  reason: Cross-cutting: needs ModelPort instruction/data split covering title, purpose, history.

## Deferred from: story-sse

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-sse-plan.md`
  summary: Decide presence-library retirement in a new architecture decision.
  evidence: Story SSE removes the legacy presence route, application composition, heartbeat client, and frame protocol only. Presence domain/application ports/services, adapters, testkit, and PresenceChip remain intentionally unchanged; their deletion requires a separate AD.

## Deferred from: story-untitled-11-plan

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-untitled-11-plan.md`
  summary: Mark AI outputs, shared summaries and insights stale when their evidence material versions change (AD-5/AD-10).
  evidence: Story 11 implements material, claim citation, private understanding and decision context currentness only; AI-derived content retains lineage but does not yet expose evidence-version stale status.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-untitled-11-plan.md`
  summary: Support new versions of Only me materials.
  evidence: Story 11 permits revision only by the registrant of Topic members materials; private material revision and its private derivative impact require a separate access-safe workflow.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-untitled-11-plan.md`
  summary: Close the snapshot-to-commit write skew between material revisions and concurrent alignment records, so every superseded alignment carries its invalidation cause.
  verdict: residual risk accepted (user decision A, 2026-10-22).
  evidence: The revision reads its snapshot at Topic vN. A vN alignment that commits after that read but before the revision's commit is not invalidated. Alignment recording only guards the topic stream and writes a new UUID stream, so both commit. That alignment is non-current at vN+1 by the version rule and cannot back Agree. It has no `AlignmentInvalidated` event, so S-07 shows only "Recorded for Topic vN; the topic is now at vN+1." without the material and reason. The behavior is asserted by `racing_alignment_revision_preserves_topic_version_safety_in_both_orders` (`crates/application/tests/context_change.rs`).
  reason: Two follow-ups. (1) Small: S-07 derives the cause from `TopicContextAdvanced` events between the check's version and the current one, so the screen always names the change. (2) Architectural: a topic-scoped commit guard ("no event for topic T after snapshot position P") in `CommitBatch`, implemented by PG, memory and the future Turso adapter and covered by the conformance suite. It needs an AD-2 addendum. It would also close the story 1.10 Agree-vs-Held race and serve epic 5 officialization (AD-6: fail if any included item changed). Schedule (2) before epic 5.

## Deferred from: code review of story-untitled-11-plan (2026-10-22)

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-untitled-11-plan.md`
  summary: Preserve S-02 workbench drafts across transient workbench-read failures, including material-revision drafts and outcome-unknown retry state.
  verdict: medium; pre-existing.
  evidence: The unchanged `Some(Err(_))` branch at `crates/web/src/workbench.rs:353-357` replaces the workbench subtree, destroying form-local signals. In this review's hydrated browser smoke, an unsubmitted revision reason disappeared after one aborted workbench refresh and a successful Retry workbench.
  reason: Existing workbench-wide failure handling, inherited by the new revision form. Retain the last authorized view and drafts on transient read failures, following S-07/S-08, while clearing protected state on confirmed denial or an access recheck.

## New story candidates (refactor sweep 1.13, 2026-10-23)

- Integrate topic/access/AI projections with `ProjectionStorePort` (Q1 = C); source: `epic-team-demo/story-port-conformance-suite-plan.md`, existing projection integration entry above.
- Migrate SQLx to 0.9 (Q2 = C); source: `epic-team-demo/story-tracer-plan.md:157`.
- Introduce durable event identity and the AD-7 causation/correlation envelope with deliberate byte/golden migration; sources: existing entries above from `epic-team-demo/story-tracer-plan.md` and `epic-team-demo/story-port-conformance-suite-plan.md` (the planned "before entry 11" ticket was never created).
- Split model-prompt application instructions from contributed data; source: story 1.6 review, `epic-team-demo/story-untitled-6-plan.md`.
- Mark AI-derived outputs, shared summaries and insights stale when evidence versions change; source: story 1.11, `epic-team-demo/story-untitled-11-plan.md`.
- Support new versions of Only me materials with access-safe derivative impact; source: story 1.11, `epic-team-demo/story-untitled-11-plan.md`.
- Add a topic-scoped commit guard and expose the S-07 invalidation cause, with an AD-2 addendum and conformance coverage before epic 5; source: story 1.11, `epic-team-demo/story-untitled-11-plan.md`.
- Retain S-02 drafts and outcome-unknown retry state across transient read failures; source: story 1.11 review, `epic-team-demo/story-untitled-11-plan.md`.
- Reproduce delayed AI responses across A→B→A navigation before changing the completion guard; source: story 1.2 review, `epic-team-demo/story-ai-thin-path-plan.md`.
- Decide presence-library retirement in a separate AD; source: `epic-team-demo/story-sse-plan.md`.
- Implement I7 updates to requirements, constraints, desired outputs and product owner; source: `epic-team-demo/story-tracer-plan.md:159` (no existing entry covers these).
- Add a CI compose e2e job; sources: architecture Consistency Conventions, UI e2e ("CI runs the compose e2e profile"), and `.github/workflows/ci.yml` (no e2e job).
- Repair the license gate: `cargo about generate --workspace about.hbs` fails on `webpki-roots` 1.0.8 (`CDLA-Permissive-2.0` is not in `about.toml` `accepted`), and `NOTICE` predates the Dioxus migration (it still lists Leptos and no Dioxus crates). Accepting a new license is a policy decision. Found by the refactor sweep (1.13) and present at its baseline `309ba3bf4d63b6706638b0be2f09ee660019f78f`; the sweep only updated the `async-trait` and `syn` lines for its lockfile bump.

## Deferred from: epic-team-demo retrospective (2026-10-24)

- Stabilize the `partial-perspective.spec.ts:167` `not.toBeInViewport` scroll assertion (one-time flake in the 2026-10-23 compose run, not reproduced on rerun); owner: next sweep/platform story. Source: `epic-team-demo/epic-team-demo-retrospective.md` action 11.
- Security story (retro actions 1–2): carry a revocable authentication context into SSE delivery and terminate expired/revoked sessions' connections (`crates/server/src/sse/mod.rs:147-208`); distinguish HTTP 401 from transient refresh failures so rendered private UI clears on auth failure (`crates/server/src/auth.rs`, `web/src/routes.rs`, `web/src/live_updates.rs`); re-adjudicate processing approval immediately before the provider call and recheck claim-stream versions before inference (`crates/application/src/services/ai_session.rs`).
- Integrity/CI story (retro actions 3–4): rebuild authorization projections from hash-verified recorded rows instead of unverified metadata (`crates/adapters/src/pg/topic_store.rs:790-999`, `pg/ledger.rs:514-523`); make CI execute the ignored `pg_workbench` rebuild scenario (`pg_workbench.rs:85-86`, `xtask/src/main.rs:90`, `.github/workflows/ci.yml:82-93`).
- Error-contract and resource fixes (retro actions 5–6): replace string-equality error classification at the web boundary with typed translation (`web/src/workbench.rs:616-624`, `understanding.rs:117`, `agreement.rs:210`); keep advisory-lock guard connections under bounded pool ownership (`pg/topic_store.rs:824-846`).
- Notification-policy snapshot for SSE authorization instead of per-event full-history workbench reads (retro action 10, platform epic). Source: `services/access.rs` notifications.

## Deferred from: story 10.1 build (2026-10-25)

- ~~Fix the workspace clippy gate broken since story 2.1's commit `f003219`: `crates/adapters/src/ledger_codec.rs` uses `serde_json::Value` in 22 places that `clippy.toml`'s `disallowed_types` rejects, so `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` fails at baseline `d3423bb` (verified by stashing 10.1's changes). Replace with typed wire structs; owner: story 2.2 or the 2.1 walkthrough continuation.~~ **Resolved 2026-10-25** (2.1 clippy-debt fix): restored the pre-move `pg/ledger.rs` convention, a justified module-level `#![allow(clippy::disallowed_types)]` in `ledger_codec.rs`, rather than adding typed structs. The same change scoped allows on `turso/ledger.rs::decode` (`Value`) and on `turso_tracer.rs` `FileDb::drop` (`remove_file`). Evidence: `cargo clippy --manifest-path crates/adapters/Cargo.toml --all-targets -- -D warnings` is green for `--features pg`, `pg,turso` and `turso`; turso_tracer 5/5.
