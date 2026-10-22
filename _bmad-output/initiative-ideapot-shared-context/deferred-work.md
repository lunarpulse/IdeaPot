- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-tracer-plan.md`
  summary: Make ledger event identifiers durable across processes (UUIDv7) instead of the process-local `IdPort::next_event_id` counter.
  evidence: `UuidV7Id::next_event_id` starts at 0 per process, so the seed CLI and the server both persist `metadata.event_id = 0` for their first event and every restart repeats values; no DB constraint depends on it today (the baseline `FakeId::new(1,1)` behaved the same). Entry 1.4's persistence suite does not depend on event identity: it identifies events by stream/version and ledger position. Durable identity and the AD-7 causation/correlation envelope require a separate ticket before entry 11, without changing existing event bytes in entry 1.4.

## Deferred from: code review of story-tracer-plan (2026-10-15)

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-tracer-plan.md`
  summary: Establish exact image/Compose tracer acceptance evidence.
  verdict: maybe-false; medium if the packaged flow is broken.
  evidence: Native server/browser execution does not exercise the image and Compose acceptance boundary; Docker is unavailable in this container. A clean image build and `docker compose --profile e2e run --rm --build playwright` in a Docker-capable environment must establish migration, stable seed reruns, assets, app readiness, and the owner-only browser flow. This review does not claim the unexecuted packaged flow passes or fails.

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
  summary: Integrate existing topic/access/AI projections with ProjectionStorePort in entry 13.
  evidence: Entry 1.4 fixes the generic keyed-state generation/checkpoint CAS contract, consumed only by its suite. Projection integration remains separate. Entry 8's bounded replay work is closed by story-sse: PG, memory, and stub reads cap each page, page watermark and stream heads stop at its last event, and persistence conformance covers ordered gap-free replay across page boundaries.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-port-conformance-suite-plan.md`
  summary: Schedule durable event identity and the AD-7 causation/correlation envelope as a new ticket before entry 11.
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

## Deferred from: review of story-s-08-plan (2026-10-21)

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-s-08-plan.md`
  summary: Link form validation errors to the offending input's accessible description in the shared `TextField`/`Choice` controls (S-02, S-07, S-08).
  verdict: low.
  evidence: S-08 reports missing wording, revision reason, position, visibility and statement reason as one message after the fieldset. Only the form's `aria-describedby` references it, announced via `role="status"`. `TextField`/`Choice` (`crates/web/src/workbench.rs:432-460`) have no per-input error or invalid state, and the S-02 (`workbench.rs:563`) and S-07 (`understanding.rs:246`) forms share the pattern. EXPERIENCE input-control asks for errors connected to the input's accessible name or description.
  reason: Cross-cutting: one change to the shared controls fixes all three surfaces; candidate for entry 13 (refactor sweep).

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
