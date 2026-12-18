- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-tracer-plan.md`
  summary: Resolved in epic 2 entry 2 — durable UUID event identity and the AD-7 causation/correlation envelope.
  evidence: At the historical baseline, `UuidV7Id::next_event_id` restarted its process-local counter and reused values. `epic-backend-parity/story-durable-event-identity-ad-7-plan.md` records the UUIDv7 cutover, deterministic legacy-ID migration and changed hash/goldens; the shared conformance suite verifies durable identity.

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
  summary: Resolved in epic 3 entry 3 — attachment upload reservations on ContentStorePort with daemon cleanup (AD-12).
  evidence: `epic-inputs-and-change/story-ad-12-plan.md` adds `reserve_attachment`/`claim_expired_reservations`/`finish_reclaim`/`reservation`, the reservation tables (PG 0017, Turso 0006), the reserved→committed commit transition, the shared `store_attachment` upload path, `ideapot-daemon` cleanup, and the attachment lifecycle suite in the three-backend conformance transcript and over local blob files.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-port-conformance-suite-plan.md`
  summary: Resolved in epic 2 entry 3 — PostgreSQL identifiers use canonical lowercase hyphenated UUID text.
  evidence: `epic-backend-parity/story-pg-adapter-sqlx-0-9-uuid-text-plan.md` records SQLx 0.9, migration 0014 and strict canonical-text reads; ignored PostgreSQL suites and three-backend conformance pass.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-port-conformance-suite-plan.md`
  summary: Resolved in epic 2 — topic/access/AI projections use the integrated ProjectionStorePort generation/checkpoint contract.
  evidence: Entry 7 integrates PostgreSQL; entry 8 supplies the real Turso projection port; entry 10 integrates Turso runtime projection replay. The original Q1 = C decision (2026-10-23) required dedicated stories rather than the earlier refactor sweep.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-port-conformance-suite-plan.md`
  summary: Resolved in epic 2 entry 2 — durable event identity and the AD-7 causation/correlation envelope.
  evidence: The deliberate migration and recorded-event golden changes are in `epic-backend-parity/story-durable-event-identity-ad-7-plan.md`; source-time and the other AD-7 metadata axes were not part of that slice.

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
  evidence: Story 11 implements material, claim citation, private understanding and decision context currentness only; AI-derived content retains lineage but does not yet expose evidence-version stale status. **Planned (epic 3 entry 10, 2026-10-28).**

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-untitled-11-plan.md`
  summary: Support new versions of Only me materials.
  evidence: Story 11 permits revision only by the registrant of Topic members materials; private material revision and its private derivative impact require a separate access-safe workflow. **Planned (epic 3 entry 9, 2026-10-28).**

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-untitled-11-plan.md`
  summary: Expose the S-07 invalidation cause for superseded alignment records; the architectural topic-scoped commit-guard portion is implemented.
  verdict: Product cause-display follow-up remains deferred; architectural guard resolved in epic 2 entries 4–5.
  evidence: The historical snapshot-to-commit race could leave a non-current alignment without its material/reason invalidation event. TopicSnapshotGuard now covers cross-stream topic history atomically in memory, PostgreSQL and Turso, with shared conformance and application race regressions. Guard completion does not implement the S-07 cause display.
  reason: Remaining follow-up: derive the cause from TopicContextAdvanced events between the check's version and the current one. The AD-2 addendum and three-backend guard implementation are complete; do not schedule them again. **Planned (epic 3 entry 14, 2026-10-28).**

## Deferred from: code review of story-untitled-11-plan (2026-10-22)

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-untitled-11-plan.md`
  summary: Preserve S-02 workbench drafts across transient workbench-read failures, including material-revision drafts and outcome-unknown retry state.
  verdict: medium; pre-existing.
  evidence: The unchanged `Some(Err(_))` branch at `crates/web/src/workbench.rs:353-357` replaces the workbench subtree, destroying form-local signals. In this review's hydrated browser smoke, an unsubmitted revision reason disappeared after one aborted workbench refresh and a successful Retry workbench.
  reason: Existing workbench-wide failure handling, inherited by the new revision form. Retain the last authorized view and drafts on transient read failures, following S-07/S-08, while clearing protected state on confirmed denial or an access recheck.

## New story candidates (refactor sweep 1.13, 2026-10-23)

- **Resolved (epic 2 entries 7, 8, 10):** topic/access/AI projection integration with the shared generation/checkpoint contract (Q1 = C); see the resolved projection entry above.
- **Resolved (epic 2 entry 3):** SQLx 0.9 migration (Q2 = C), together with canonical UUID text storage.
- **Resolved (epic 2 entry 2):** durable event identity and the AD-7 causation/correlation envelope with deliberate byte/golden migration; see the resolved identity entries above.
- Split model-prompt application instructions from contributed data; source: story 1.6 review, `epic-team-demo/story-untitled-6-plan.md`.
- Mark AI-derived outputs, shared summaries and insights stale when evidence versions change; source: story 1.11, `epic-team-demo/story-untitled-11-plan.md`. **Planned (epic 3 entry 10, 2026-10-28).**
- Support new versions of Only me materials with access-safe derivative impact; source: story 1.11, `epic-team-demo/story-untitled-11-plan.md`. **Planned (epic 3 entry 9, 2026-10-28).**
- Expose the S-07 invalidation cause; the topic-scoped commit guard, AD-2 addendum and memory/PG/Turso conformance portion were implemented in epic 2 entries 4–5. **Planned (epic 3 entry 14, 2026-10-28).**
- Retain S-02 drafts and outcome-unknown retry state across transient read failures; source: story 1.11 review, `epic-team-demo/story-untitled-11-plan.md`.
- Reproduce delayed AI responses across A→B→A navigation before changing the completion guard; source: story 1.2 review, `epic-team-demo/story-ai-thin-path-plan.md`.
- Decide presence-library retirement in a separate AD; source: `epic-team-demo/story-sse-plan.md`.
- Implement I7 updates to requirements, constraints, desired outputs and product owner; source: `epic-team-demo/story-tracer-plan.md:159` (no existing entry covers these).
- Add a CI compose e2e job; sources: architecture Consistency Conventions, UI e2e ("CI runs the compose e2e profile"), and `.github/workflows/ci.yml` (no e2e job).
  - **Resolved (entry 12, 2026-11-20):** `e2e-compose` runs PG and Turso through the repository-owned `e2e/compose-e2e.sh`, with always-uploaded experience reports and logs.
- Repair the license gate: `cargo about generate --workspace about.hbs` fails on `webpki-roots` 1.0.8 (`CDLA-Permissive-2.0` is not in `about.toml` `accepted`), and `NOTICE` predates the Dioxus migration (it still lists Leptos and no Dioxus crates). Accepting a new license is a policy decision. Found by the refactor sweep (1.13) and present at its baseline `309ba3bf4d63b6706638b0be2f09ee660019f78f`; the sweep only updated the `async-trait` and `syn` lines for its lockfile bump. **Resolved (epic 3 entry 1, 2026-10-28, `df02a42`):** the user accepted `CDLA-Permissive-2.0`, `cfg_block` (turso_core) is clarified as Apache-2.0 in `about.toml` and `deny.toml`, and `NOTICE` is regenerated with the CI-pinned tools; see `epic-inputs-and-change/story-gate-plan.md`.

## Deferred from: epic-team-demo retrospective (2026-10-24)

- **Resolved (epic 2 entry 11):** `partial-perspective.spec.ts` now waits for the matching rendered detail-read cursor and completed navigation before manually scrolling away. A controlled held-read probe demonstrates the old completion-order race; both original off-screen assertions and timeouts remain. Baseline and fixed scoped repeats each passed 20/20; the natural flake was not observed during those baseline repeats. See `epic-backend-parity/story-refactor-sweep-plan.md`.
- Security story (retro actions 1–2): carry a revocable authentication context into SSE delivery and terminate expired/revoked sessions' connections (`crates/server/src/sse/mod.rs:147-208`); distinguish HTTP 401 from transient refresh failures so rendered private UI clears on auth failure (`crates/server/src/auth.rs`, `web/src/routes.rs`, `web/src/live_updates.rs`); re-adjudicate processing approval immediately before the provider call and recheck claim-stream versions before inference (`crates/application/src/services/ai_session.rs`).
  - **Resolved (epic-platform-hardening entry 1, 2026-10-25).**
- **Implemented (epic 2 entries 7, 9, 10); hosted-CI evidence pending:** PostgreSQL and Turso runtime rebuilds verify recorded payload hashes/links; CI conformance includes the ignored `pg_workbench` rebuild scenarios. Exact local CI-step dry-runs and final ignored PG suites passed; hosted conformance remains unverified. Sources: `epic-backend-parity/story-projectionstoreport-pg-plan.md`, `story-ci-backend-conformance-pg-workbench-plan.md`, `story-turso-e2e-plan.md`.
  - **In progress (epic-pilot-readiness entry 8, 2026-11-30):** D81 now specifies Gitea Actions. Revision `2b0bf213cf048e0a51125a22339d283d9768e3dc` triggered [CI #3](https://gitea.cosmohub.work/myoungki/IdeaPot/actions/runs/3) and [Determinism Guards #4](https://gitea.cosmohub.work/myoungki/IdeaPot/actions/runs/4). Both were waiting when first observed; neither is passing evidence.
  - **Blocked:** An `ubuntu-latest` runner picked up [Build server](https://gitea.cosmohub.work/myoungki/IdeaPot/actions/runs/3/jobs/0). `cargo build -p ideapot-server` failed with `No space left on device (os error 28)` under the job workspace's `target/debug/deps`. Verify the runner's workspace and Docker storage before retrying. The golden-replay matrix still requires `macos-latest`.
  - [Build daemon](https://gitea.cosmohub.work/myoungki/IdeaPot/actions/runs/3/jobs/1) also failed: the native linker received `SIGBUS` while linking `turso_sync_sdk_kit`. The log does not establish that it shares the server build's storage failure. [Build web (wasm32)](https://gitea.cosmohub.work/myoungki/IdeaPot/actions/runs/3/jobs/2) passed.
  - [Persistence conformance](https://gitea.cosmohub.work/myoungki/IdeaPot/actions/runs/3/jobs/6) passed its first test, then failed to compile with both `ENOSPC` and a linker `SIGBUS`. Runner finalization also failed to write under `/tmp`. No three-backend comparison or subsequent PostgreSQL/RustFS checks passed in this run.
  - **Hosted conformance verified (2026-12-01):** [CI #5 persistence conformance](https://gitea.cosmohub.work/myoungki/IdeaPot/actions/runs/5/jobs/6) passed in 26m12s at `3dbcfc47cc1ba0b27fca7337f4fa160711f86ad8`; both e2e log uploads succeeded. [PG e2e](https://gitea.cosmohub.work/myoungki/IdeaPot/actions/runs/5/jobs/7) failed at seed and [Turso e2e](https://gitea.cosmohub.work/myoungki/IdeaPot/actions/runs/5/jobs/8) failed before Playwright (`npm ci` could not see the tracked lockfile). [Format check](https://gitea.cosmohub.work/myoungki/IdeaPot/actions/runs/5/jobs/9) failed during Rust installation with `ENOSPC`, not a format difference. 13.8 remains open.
  - [Determinism #6 license](https://gitea.cosmohub.work/myoungki/IdeaPot/actions/runs/6/jobs/2) and [positive controls](https://gitea.cosmohub.work/myoungki/IdeaPot/actions/runs/6/jobs/3) also failed during Rust toolchain installation with `ENOSPC`; neither gate started.
- Error-contract and resource fixes (retro actions 5–6): replace string-equality error classification at the web boundary with typed translation (`web/src/workbench.rs:616-624`, `understanding.rs:117`, `agreement.rs:210`); keep advisory-lock guard connections under bounded pool ownership (`pg/topic_store.rs:824-846`).
  - **Planned (2026-11-12):** typed error translation (retro action 5) → epic-locale-completion; advisory-lock guard bounding (retro action 6) → epic-pilot-readiness entry 6.
  - **Resolved (epic-pilot-readiness entry 6, 2026-11-12):** retro action 6 — command-guard sessions come from a dedicated bounded pool (`IDEAPOT_PG_COMMAND_GUARD_CONNECTIONS`, default main pool × 4), close on drop, and a full pool refuses with the existing storage error after the main pool's acquire timeout. Source: `epic-pilot-readiness/story-advisory-lock-bounding-plan.md`.
- Notification-policy snapshot for SSE authorization instead of per-event full-history workbench reads (retro action 10, platform epic). Source: `services/access.rs` notifications.
  - **Planned (epic-pilot-readiness entry 12, 2026-11-12).**
  - **Resolved (epic-pilot-readiness entry 12, 2026-11-12):** `AccessService::notifications` judges on a `NotificationPolicySnapshot` read by `NotificationPolicyReadPort` (PG/Turso select only registrations and share events of the topic's candidate streams); `NotificationReadPort` no longer requires `WorkbenchReadPort`; the full-history decision remains only as the `sse/tests.rs` oracle.

## Deferred from: story 10.1 build (2026-10-25)

- ~~Fix the workspace clippy gate broken since story 2.1's commit `f003219`: `crates/adapters/src/ledger_codec.rs` uses `serde_json::Value` in 22 places that `clippy.toml`'s `disallowed_types` rejects, so `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` fails at baseline `d3423bb` (verified by stashing 10.1's changes). Replace with typed wire structs; owner: story 2.2 or the 2.1 walkthrough continuation.~~ **Resolved 2026-10-25** (2.1 clippy-debt fix): restored the pre-move `pg/ledger.rs` convention, a justified module-level `#![allow(clippy::disallowed_types)]` in `ledger_codec.rs`, rather than adding typed structs. The same change scoped allows on `turso/ledger.rs::decode` (`Value`) and on `turso_tracer.rs` `FileDb::drop` (`remove_file`). Evidence: `cargo clippy --manifest-path crates/adapters/Cargo.toml --all-targets -- -D warnings` is green for `--features pg`, `pg,turso` and `turso`; turso_tracer 5/5.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-backend-parity/story-retro-a1-a8-remediation-plan.md`
  summary: README says `pg_access_upgrade` creates its schema in the database `PGDATABASE` selects, but the test reads `DATABASE_URL`.
  evidence: `crates/adapters/tests/pg_access_upgrade.rs:134` reads `DATABASE_URL`, and `PGDATABASE` only matters when the URL omits a database. The sentence predates this change; found by the review's supplementary docs/CI lens.
  resolved: 2026-11-01 (story 4.10, `story-refactor-sweep-plan.md` item 1): the README sentence now says `pg_access_upgrade` creates its schema in the database `DATABASE_URL` names, or the one `PGDATABASE` selects when the URL omits it.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-backend-parity/story-retro-a1-a8-remediation-plan.md`
  summary: Run the epic 2 conformance CI job (memory + Turso + PostgreSQL 18.6, `pg_workbench`, `pg_ledger`, `pg_access_upgrade` ignored suites) on hosted CI and attach the run log to the epic 2 retrospective.
  evidence: Epic 2 Done when 2 requires a CI run with pinned backends. The checkout has no git remote (`git remote -v` is empty), so only local runs exist: `cargo xtask conformance` and the ignored PG suites pass on PostgreSQL 18.6 at `698f6f5`. On 2026-10-28 the user deferred this until a remote exists and accepted the epic with this open item.

## Deferred from: epic-inputs-and-change inception (2026-10-28)

- AI vision 이미지 해석: AD-11 처리 승인과 DF-3 gate가 필요하다. 에픽 3은 사람이 입력한 해석만 다룬다.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-pdf-tracer-blobstoreport-s-05-plan.md`
  resolved: 2026-10-31, story 3.16 replaced `live.clone()` with `live` (the type is `Copy`); wasm32 clippy now passes.
  summary: The CI `build-web-wasm` clippy step (`cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings`) fails on `clippy::clone_on_copy` at `crates/web/src/live_updates.rs:160` (`live.clone()` on the `Copy` type `LiveState`).
  evidence: Found by the 3.2 gate run on 2026-10-28; the file is unchanged since `c6fe6d0` (story 9.1), so the failure predates epic 3, and the wasm build itself succeeds. The fix is to drop the `.clone()` call.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-invariant-impact-plan.md`
  summary: The artifact-link metadata subquery (`event_type='ArtifactLinkedToTopic' AND metadata topic_id = $1`) runs on every PG/Turso topic read and every topic-guarded commit without an index or sequence bound, so its cost grows with the whole ledger (`pg/topic_store.rs`, `turso/commit.rs`, `turso/topic_store.rs`).
  evidence: Found by the 3.13 review on 2026-10-31. Story 3.13 forbids migrations; add an expression index or a rebuildable link projection in a later story.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-invariant-impact-plan.md`
  summary: The legacy ledger writers disagree on the unit of `recorded_at`: `PgLedgerWriter` treats it as milliseconds (`to_timestamp($15::numeric / 1000.0)`, no micros flag) while `TursoLedgerWriter` assumes microseconds; both server and CLI artifact import pass `now_millis()`, so Turso-imported artifacts get a millisecond value read as microseconds.
  evidence: Found by the 3.13 review on 2026-10-31 (`pg/ledger.rs` ~828-850, `turso/ledger_writer.rs` ~91, `web/src/routes.rs` ~819). Pre-existing; only artifact import timestamps (`ArtifactSummary.last_imported_at`) are affected.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-facilitation-mode-tracer-plan.md`
  summary: PG compose e2e intermittently fails one multi-user consensus step in a different spec each run (`invariant-impact` submit response not ok at `establishConsensus`, `withdrawal`/`consensus`/`alignment-stance` "Your statement" form or statement submit missing), then passes unchanged on rerun; the Turso profile has not shown it since story 3.10.
  evidence: Seen in the 3.7, 3.9, 3.13, 3.15 and 4.1 gate runs (4.1: three of five PG runs, passing runs 1-2, 6 and three manual full runs with a debug print). Not reproduced alone. Suspect a missed or late agreement/understanding live-update refresh or a conflict at the statement commit; investigate in the epic 4 refactor sweep or a dedicated spike before the epic integration suite.
  resolved: 2026-10-31, see the 4.3 entry below (`story-answer-reuse-plan.md`, "Root-cause hypotheses for the intermittent PG-only consensus-step e2e flake"): a test-only cause, fixed by `expectTopicVersionOf` in `e2e/support.ts`. The 4.10 sweep only moved shared helpers and left that fix as is.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-answer-reuse-plan.md`
  summary: CAP-19 also names existing materials and the asker's own current understanding check as possible "existing answers"; story 4.3 offers only AI turns (own and S-04-shared). A later story must decide how to offer materials and the own alignment (NFR-4: alignment is not reused across versions) and whether a "used earlier answer" audit event (NFR-5) is wanted.
  evidence: User approved the default scope at the 4.3 plan checkpoint on 2026-10-31.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-answer-reuse-plan.md`
  summary: Root-cause hypotheses for the intermittent PG-only consensus-step e2e flake (see the 4.1 entry): (H1) topic-wide `TopicSnapshotGuard::All` keyed on the global ledger head plus a `topic_version` check makes a statement/check commit conflict when another member commits in the window; (H2) `live.notification` is a single signal slot, so a later inapplicable notification can overwrite an applicable `Agreement` one before the minimum memo runs and the panel never re-reads; (H3) specs read the second user's panel without waiting for the SSE-driven refresh.
  evidence: **Resolved (flake root cause, 2026-10-31; test-only).** Reproduced on PG (invariant-impact 3/5, objection+withdrawal 3/32 under repeat-each). No product defect; H2 not observed. Cause: specs committed through the understanding panel then typed into the consensus panel's "Propose decision wording" before that panel (refreshed by its own SSE notification) showed the new topic version; the draft pins the stale `topic_version` and `ProposeDecision` correctly returns Conflict ("Context changed since you loaded it", HTTP 500) — silently, for specs that skip the status check on proposals, leaving no decision so "Your statement" never rendered. Separately, `objection.spec.ts` fired its next commit before the unawaited proposal landed, so the topic guard tripped on the owner's own proposal (and `withdrawal.spec.ts` navigated away from an in-flight proposal). Fixed with `expectTopicVersionOf` (`e2e/support.ts`) and waiting for the proposed wording. Verified 90/90 repeat-each=10 on the five suspect specs plus a full PG gate run.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-expert-request-delivery-plan.md`
  summary: `AccessService::notifications()` looks up the recipient of every `ExpertRequestDispatched` event by decoding the whole session stream (PG/Turso), even for viewers who can never be the recipient; cost grows with replay page size and session length.
  evidence: Found by the 4.5 review on 2026-10-31 (`services/access.rs` ~76-96). Fix: read once per session per page, or only when the viewer is a current topic member.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-expert-response-plan.md`
  summary: Wider sharing of an expert answer beyond the requester (decision 3 default). Story 4.6 has no path that widens an answer past the requester and the responder; the only future path is S-04, in a dedicated story.
  evidence: User approved the decision 3 default at the 4.6 plan checkpoint on 2026-10-31. Design constraints for the follow-up: only the responder may share, as the sharer; share the answer body only, never the requester's question or reason (D45: do not widen another owner's input); a new `SharedItem::ExpertAnswer { request_id, … }` needs its own canonical form and golden; `shared_visible` must consult the exchange state so a withdrawn answer (or a removed responder) hides the share; S-04 preview, rendering of a received shared answer and its place among reuse candidates must be designed; answers stay out of AI context, so no AI-derivative bypass exists today.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-attention-list-plan.md`
  summary: `dissent_items` maps an agreement member back to an id by comparing handles (`handle(read.s0, id) == member.handle`); handles are not guaranteed unique, and `handle` falls back to `id.to_string()`, so a collision could mis-key or skip an item.
  evidence: Found by the 4.7 review on 2026-11-01 (`services/attention.rs` ~746-751). No leak. Fix: carry the member id through the agreement wire or assert handle uniqueness.
  resolved: 2026-11-03, 5.2가 `AgreementRead.member_ids` 내부 carrier(`services/agreement.rs:36,502-506`)와 `attention/items.rs:646-656`의 zip으로 해결했다. handle 역매핑을 없앴으며 wire·DTO는 바꾸지 않았다.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-attention-list-plan.md`
  summary: Attention reads expert exchanges live (not pinned to the topic snapshot), so a request answered or withdrawn between the topic read and the exchange read can show its previous state for one refresh. E1/E2 visibility is re-judged against the final snapshot, so nothing leaks.
  evidence: Found by the 4.7 re-review on 2026-11-01 (`services/attention.rs` ~1788-1805). Fix if wanted: include the exchange stream versions in the attempt's consistency check.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-breadth-depth-plan.md`
  summary: Sharing a breadth and depth check with other members (decision 5 default). Story 4.8 keeps a check requester-only: it is split out of the Q&A turns on read, so S-04 sharing, answer reuse, summaries, expert-request sources and later prompt history never see it. A later story could add it to S-04, but each recipient's missing-member result would have to be recomputed against what that recipient can access (the stored result is the requester's), and a recipient must never learn which related members the requester could not see.
  evidence: User approved the decision 5 default at the 4.8 plan checkpoint on 2026-11-01. Design constraints for the follow-up: a new `SharedItem` form with its own canonical encoding and golden; areas and the AI answer may be shared as the requester's own output, but `considered_members`, `unrepresented_members` and `records_used` are viewer-scoped and must be recomputed or omitted per recipient.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-individualized-questions-plan.md`
  summary: A member cannot remove their private key-question set or add their own questions to it (decision 4 default). Story 4.9 only adopts questions the AI proposed in the member's own breadth and depth check (edit or leave out, one to five, 300 characters); a set ends only when another adoption replaces it or the topic version changes. A later story could add a "Remove my private questions" command and member-written questions.
  evidence: User approved the decision 4 default at the 4.9 plan checkpoint on 2026-11-01. Design constraints for the follow-up: both are human commands on the owner's private session stream with no topic guard and no notification to anyone else (removal must not reveal that a set existed); a removal must decide whether earlier checks keep their private question text; member-written questions have no AI misunderstanding points, so the AD-10 evidence record of the source check does not cover them.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-individualized-questions-plan.md`
  summary: The AI's possible misunderstandings cannot be edited or left out one by one (decision 4 default). In story 4.9 they follow their question: leaving the question out drops them, keeping it keeps every point, and each must be marked when checking understanding.
  evidence: User approved the decision 4 default at the 4.9 plan checkpoint on 2026-11-01. A per-point exclusion would need its own adoption field and must keep the rule that only the member, never the AI, decides a point is settled.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-individualized-questions-plan.md`
  summary: A private key-question set is not carried over to a new topic version (decision 5 default). Any topic version change makes it `Superseded` and not required; the member adds the same proposals again from the still-current source check (no question spent). Automatic carry-over while the source stays current was rejected because it would drop the member's renewed review of the new context.
  evidence: User approved the decision 5 default at the 4.9 plan checkpoint on 2026-11-01. Revisit only if pilot members find re-adding after every context change burdensome.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-individualized-questions-plan.md`
  summary: An `Aligned` check recorded before a member adopts private key questions keeps authorizing that member's Agree at the same topic version (decision 7 residual); S-07 only asks the member to check again. Making S-08 Agree require "the latest check includes the current set" would need the agreement command to read the member's own session stream and declare its version.
  evidence: User approved the decision 7 default at the 4.9 plan checkpoint on 2026-11-01 and the plan lists it under remaining risks.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-individualized-questions-plan.md`
  summary: Whether a real model writes possible misunderstandings as "what the records say" rather than as judgments about the person, and keeps factual uncertainty and open disagreement out of them, is not verified. Every automated test uses the fake model's fixed proposals (`crates/server/src/test_model.rs`); the `breadth-depth-v2` instructions are the only safeguard.
  evidence: Listed under remaining risks in the 4.9 plan. Check with the production model during the pilot, before relying on the proposals' wording.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-refactor-sweep-plan.md`
  summary: `#[allow(clippy::too_many_arguments)]` sits on 21 application service functions and methods (epic 4: `breadth_depth.rs`, `expert_exchange.rs` x4, `expert_request.rs` x2; the other 14 in the epic 1-3 `ai_session`, `agreement`, `artifact_handler`, `attachments`, `context_assembler`, `sharing`, `workbench`). Story 4.9 avoided it with port/request bundle structs (`AdoptKeyQuestionsPorts`/`Request`).
  evidence: Changing only some would create a third convention, so move every command to one convention in a separate cleanup; public function signatures and the web and test call sites all change.
  resolved: 2026-11-03, 5.2가 23곳 모두 port·request struct로 옮겼다. `crates`·`xtask`의 `too_many_arguments` 검색 결과는 0건이며 공개 명령별 port 묶음 규약을 유지한다.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-refactor-sweep-plan.md`
  summary: `services/expert_request.rs::expert_requests` (the 4.4 owner list) is used only by tests and conformance (`persistence.rs` ~5340) since 4.6 moved the web call site to `sent_reflected`.
  evidence: Removing it means changing the conformance read path, which changes what is verified; left in place by the 4.10 sweep.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-refactor-sweep-plan.md`
  summary: `attention` and `sharing_policy` keep parallel copies of `human_id`, `command_key` and `record` that differ only in the error type, scope marker and event type (4.7 followed the 3.15 pattern).
  evidence: Sharing them needs a new abstraction such as an error-conversion trait, so the 4.10 sweep left them; revisit together with the `too_many_arguments` convention cleanup.

## Deferred from: epic-officialization-and-impact inception (2026-11-01)

- 사안 안 여러 결정과 결정별 무효화 정밀도: 사용자 결정(2026-11-01)으로 사안당 결정 하나를 유지한다. 여러 결정은 decision stream 재설계와 1.10 데이터 이전이 필요하고, "정렬·합의의 topic 전체 무효화" 항목과 함께 다시 본다.
- AI가 추론한 결정→전제 의존: AD-5(파생물은 상태를 만들지 않음) 때문에 에픽 5는 사람이 연결한 전제만 따라간다(엔트리 5.4).
- 공식화 commit의 Only-me 숨은 개정 재시도 Conflict: 공식화도 사안 범위 snapshot guard 아래 commit하므로 다른 구성원의 Only-me 개정이 같은 창에 들면 재시도 가능한 Conflict가 난다. 남는 위험으로 기록하고, guard 범위를 좁히는 일은 별도 스토리다.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-execution-freeze-plan.md`
  summary: 실행 가역성 재분류와 분류 이견의 공동 판단(OQ-2 잔여).
  evidence: 2026-11-03 사용자가 5.9 계획의 결정 14 기본값을 승인했다. 5.9는 등록 시 고정된 분류로 판단 요청과 정지만 기록하며 재분류·분류 이견 명령은 별도 스토리에서 설계한다.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-refactor-sweep-plan.md`
  summary: 네 topic 명령 `*Ports` struct 통합.
  evidence: 공개 이름 변경이 20개 파일 115곳에 퍼지고 5.2의 명령별 port 묶음 규약을 바꾸므로 다음 규약 정리와 함께 다룬다.
  resolved: 2026-11-04 에픽 6 엔트리 2에서 `TopicCommandPorts`와 `topic_command_ports`로 다섯 묶음과 web builder를 통합했다. 옛 이름 소스 검색 0건.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-refactor-sweep-plan.md`
  summary: 서비스 `body`/`optional_body` wrapper 7벌과 에픽 5 이전 명령의 inline prelude·길이 접두 공통화.
  evidence: content 필드 타입과 접근 경로가 다르고 오래된 digest의 바이트를 건드릴 위험에 비해 이득이 작아 이번 동작 보존 정리에서 제외했다.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-refactor-sweep-plan.md`
  summary: 웹 5.1·5.5·5.6 retry 상태와 `NoChangeController`/`Controller<T>`를 `command.rs`의 `Retry<T>`로 통합하고 `TopicAgreement` 분할.
  evidence: focus·잠금·settle 반환 모양이 다르고 안정 컴포넌트 분할은 unmount·task 취소 위험이 있어 동작·focus 회귀 테스트와 함께 별도로 다룬다.

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-refactor-sweep-plan.md`
  summary: 테스트 `Recording` spy와 server `actor` 복사본의 testkit 이동.
  evidence: spy의 ports()가 명령별 port 타입에 묶이고 변형 본문이 다르며 server actor는 대부분 에픽 5 이전의 짧은 helper라 이번 동일 본문 이동에서 제외했다.

## Deferred from: epic-client-relay inception (2026-11-04, 기본안, 사용자 승인 대기)

- 고객 진술의 AI 맥락 조립 포함: 에픽 6 기본안(D2)은 고객 중계 기록을 `ContextAssembler` 입력에 넣지 않는다. 넣으려면 AD-9 조립 규칙에 고객 진술·팀 해석·미확인 의도의 구분 표지와 근거 사용 기록(AD-10)이 필요하다.
- S-04 외부 대상 공유 미리보기: KF-1 9단계의 "고객/외부 대상에 허용된 내용만 선택"은 `sharing`에 외부 수신자가 없어 에픽 6 기본안(D7)에서 공식 버전 중계 미리보기로만 다룬다. 외부 전달은 epic-artifacts-and-handoff의 `delivery`와 함께 다시 본다.
- 컨설턴트 역할·고객 연락처 관리: 에픽 6 기본안(D4)은 현재 사안 구성원 누구나 기록하고 고객 쪽 진술자는 계정이 아닌 표시 텍스트다. 지정 역할이나 고객 연락처 레코드는 S-12 권한 모델 변경이 필요하다.

## Deferred from: epic-client-relay 6.1 review (2026-11-04)

- 공유 텍스트 헬퍼가 제어문자 검사 전에 trim한다: `services/mod.rs`의 `one_line`/`text_block`과 web `command::check`를 쓰는 기존 명령(5.3 execution, 5.10 scope_objection 등)은 `"\tQuestion"`처럼 앞뒤 제어문자가 조용히 사라진 채 통과한다. client_relay(6.1)만 원문을 먼저 검사한다. 헬퍼를 원문 우선 검사로 바꾸면 기존 명령의 입력 거부 범위가 넓어지므로 별도 스토리나 6.10 sweep에서 기존 테스트와 함께 다룬다.

## Deferred from: epic-client-relay 6.5 review (2026-11-06)

- 진술 정정·대체와 새 인용 사이의 phantom 경합: 인용이 없던 무표시 진술의 정정이 snapshot을 잡은 뒤 같은 진술을 처음 인용하는 claim 기록·검토가 먼저 commit되면, 정정은 충돌 없이 commit되어 맥락 전진·재논의·실행 정지가 일어나지 않는다. 인용 주장은 읽기 계산 재검토 사유(`CitedClientStatementChanged`)로 여전히 표시된다. 해결에는 진술 범위 commit guard(새 guard 종류)와 승인된 `topic_guard: None` 계약 변경이 필요하다. 에픽 6 sweep(6.10)이나 별도 스토리에서 다룬다. source_plan: `epic-client-relay/story-statement-correction-plan.md`

## Deferred from: epic-client-relay 6.6/6.7 gates (2026-11-07)

- `topic-workbench.spec.ts`의 응답 유실 구간(`submit_workbench` abort 뒤 `role=alert` 표시: 약 :367, :387)이 전체 e2e 실행에서만 반복적으로 흔들린다(5.2 Turso, 6.6 PG·Turso 90초 타임아웃, 6.7 PG·Turso). 단독·`--repeat-each=6`에서는 통과하고 재실행에서도 통과한다. 알림 `<p role=alert>`는 존재하지만 비어 있다(폼 상태가 리셋된 것으로 보인다). 호스트 부하 외에 SSE live refresh와 폼 상태 리셋 사이의 경합이 있는지 6.10 sweep에서 원인을 조사한다. 같은 시기에 `partial-perspective`(Turso, "Committed." 상태)와 `facilitation-mode`·`objection`(Turso)이 각 1회 흔들렸다.

## Deferred from: epic-client-relay 6.10 refactor sweep (2026-11-06)

- 6.1 웹 부품 통합 후보는 **relay와 scope_objection에 동일하게 복제된 명령 장치(`Controller`/`use_controller`/`settle`/`Recovery`/`OutcomeLine`)만** `crate::command`로 해결했다. execution `OutcomeSlot`, reconsideration no-change settle/DOM은 변형이 달라 그대로 둔다(5.11 Design Notes 유지). source_plan: `epic-client-relay/story-refactor-sweep-plan.md`
- relay raw-input 제어문자 검사의 **복제**는 `ideapot_wire::client_text_has_controls`로 해결했다. 그러나 6.1에서 기록한 **공유 `one_line`/`text_block`/web `command::check`의 trim-first 결함은 해결되지 않았다**(기존 execution·scope objection 등이 앞뒤 제어문자를 조용히 trim한다). 이 결함은 열린 상태이며 별도 bugfix가 모든 caller·경계 표를 고정해야 한다.
- 6.5 진술 phantom-citation race는 6.10에서도 **미해결 보류**다(새 guard 종류 필요).
- 6.6/6.7 `topic-workbench` 응답 유실 flake는 **원인 미확정, 열린 결함**이다. 6.10 조사: PG compose에서 임시 trace spec(EventSource 래핑, 폼 DOM 교체·메시지 25 ms 폴링, 요청 타임스탬프, CDP `Emulation.setCPUThrottlingRate` rate 4·8)으로 두 응답 유실 구간을 관찰했고, abort를 live `read_topic_workbench` 응답 적용 뒤로 보류한 live-before-abort(rate 1·8)와 기본 abort-before-live 모두에서 폼이 교체되지 않고 draft·command id·“Outcome unknown” 알림이 보존되며 동일 본문이 재전송되어 이벤트가 1회였다(전부 통과). 즉 `workbench.rs`의 live refresh가 폼/메시지를 reset한다는 증거는 없다. 남은 가설: 부하 중 SSE stream 종료 뒤 재연결의 첫 `AccessRecheck`(`crates/server/src/sse/mod.rs`, `resume` 시 `first = AccessRecheck`)가 `live.epoch`를 올려 보호 route 전체를 설계대로 unmount하는 경우(빈 `<p role=alert>`와 일치). `setOffline` blip으로 재연결 강제는 stream이 끊기지 않아 검증하지 못했다. 전체-suite 원순서·기본/제한 CPU 실행과 기존 실패 trace는 orchestrator가 확보해야 한다. `partial-perspective`/`facilitation-mode`/`objection`의 단발 실패는 이번 조사 범위 밖이다. trace 스크립트는 남기지 않았다.

## Deferred from: epic-artifacts-and-handoff inception (2026-11-07, 사용자 승인 2026-11-08)

- AI 산출물 본문 생성: D2 기본안은 출처 있는 결정적 템플릿이다. AI 방식은 AD-9–11 처리 승인·`ContextAssembler`·비공개 세션·Only-me 및 stale/lineage 보호를 갖춘 별도 결정과 작업이 필요하다.
- 외부 시스템 직접 발송과 자동 갱신 통지: D6·D8 기본안은 명시적 내보내기와 사람이 확인한 전달 사실·제품 내 변경 안내만 다룬다. 외부 수신자 endpoint, 자동 발송 및 전달 사본 회수는 약속하지 않는다.
- OQ-7 실제 팀 자료의 보존·실삭제, 삭제 뒤 파생 본문·감사 참조 및 회수 불가 사본 처리 정책은 실제 자료 사용 전에 별도 결정한다. AD-4의 의존 사본 사용 중지와 삭제 미완료 경계는 유지한다.
- 기존 artifact import 이벤트의 `markdown_body` 정본 이전: AD-4와 충돌하지만 이전 ledger·golden 변경을 수반하므로 이 인셉션의 새 파생물 구현과 별도로 다룬다.

## Deferred from: epic-artifacts-and-handoff 7.1 review and gates (2026-11-08)

- 7.1 리뷰 5: `official_content_of`가 최신 공식 기록 외에 모든 이전 공식 기록·재논의 본문까지 읽어 생성 명령의 실패 표면이 넓다. 5.1과 공유하는 helper라 7.1에서는 그대로 두었다. 최신 기록만 읽는 `current_only` 변형이 생성 명령의 읽기와 실패 범위를 줄인다.
- `sharing.spec.ts:24`의 철회 뒤 마지막 `noLeaks(observer, …)`(약 :259)는 `Reload workbench` 클릭 직후 reload 완료를 기다리지 않고 `page.content()`를 검사한다. 7.1 PG 전체 게이트에서 포화된 호스트의 지연으로 1회 실패했고(공유받은 메모 article이 아직 표시됨) 단독 `--repeat-each=4`와 재실행에서는 통과했다. 코드 결함이 아니라 테스트의 대기 부재이며, 철회된 article이 사라졌다는 긍정 대기(`toHaveCount(0)`)를 `noLeaks` 앞에 두면 고정된다.

## Deferred from: epic-artifacts-and-handoff 7.2 review (2026-11-08)

- S-09 읽기는 `resolve`와 `artifact_generated::for_review`에서 같은 `causes_since`·원인 문장을 두 번 계산한다(성능). 이미 계산한 원인을 `for_review`에 넘기면 된다.
- `ArtifactImpactWire.current_topic_version`이 영향마다 복제되어 topic이 전진할 때마다 영향이 있는 행의 바이트가 바뀐다. S-10 읽기 수준으로 올리는 정리가 가능하다.
- 영향 경로의 실패(`fold_generated`, `current_official`, `collect`, 본문 읽기)는 이제 "unavailable" 표시로 드러나지만 로그·진단은 남지 않는다.
- S-09 live 대상의 `ChangeKind::Artifact`는 새 초안 생성이 영향을 만들 수 없으므로 불필요한 재읽기를 일으킨다(출력은 동일).
- 조건부 전제의 인용이 `condition_citations`와 전제 목록에 두 번 기록되어 `MAX_CITATIONS`(32)를 한 claim이 먼저 소진할 수 있다(인용 17개 이상인 claim 하나).
- `derive`의 relay 스캔이 인용마다 relay 전체를 훑는 O(drafts×32×relay)이다. 진술별 색인을 한 번 만들면 된다.
- 브라우저에는 pre-7.2(marker 없는) 초안의 legacy 경로 케이스와 S-09 live 행 갱신 단언이 없고(단위·conformance가 대신 다룸), 가져온 artifact의 `ArtifactImpactRecorded`가 생성 초안과 공존하는 장면은 공유 conformance 시나리오가 아니라 e2e가 다룬다. 스냅샷과 최종 recheck 사이의 접근 변경 경합 주입 테스트도 없다.
- 7.2 갱신 후에도 이전 7.1 초안(marker 없음)은 영향 부분이 항상 undetermined이고, S-10에는 "No recorded impacts for this draft."가 그대로 보인다(리뷰 7).

## Deferred from: epic-artifacts-and-handoff 7.3 review (2026-11-08)

- 7.3의 입력 집합 차이 원인(`InputsChanged`)은 특정 event/version 참조 없이 "무엇을 소비하는지가 기록과 다르다"는 고정 문장만 가진다. 추가·제거·재공식화를 구체 원인으로 남기려면 영향 파생에 원인 단위를 더해야 한다.
- `e2e/support.ts`의 `artifactBadgeTexts`가 web `badges()`의 순서·조건을 한 번 더 구현해, 둘이 함께 어긋나면 e2e가 통과한다. 시나리오별 리터럴 기대값이나 공유 fixture로 바꿀 수 있다.
- S-10 읽기가 base 본문 조회를 위해 모든 초안 본문을 복제한다(할당만 두 배). 빌려 쓰도록 바꿀 수 있다.
- `revise.rs::batch`가 `commands.rs`의 생성 expected-version 조립을 복제한다. 생성 선언에 source stream이 추가될 때 한쪽만 바뀔 위험이 있어 7.12 sweep에서 공통 helper로 합친다.
- 7.3은 갱신 전 After 텍스트 미리보기가 없다(계획의 읽기 2: 갱신된 버전에서 Before/After 비교). 사전 미리보기가 필요하면 별도 결정이다.
- 동일 응답 유실 + 철회를 한 장면으로 묶은 e2e와, 혼합 basis 초안에서 재논의 원인이 부분에 귀속되지 않는 end-to-end 시나리오, 구성원이 related 상태만 잃는 시나리오(멤버십에 Admit/Remove/Relate만 있어 구성 불가)는 단위·application 테스트로만 덮는다.

## Deferred from: epic-artifacts-and-handoff 7.4 review (2026-11-09)

- 7.4의 공유 conformance `artifact_templates`는 Architecture·Epic·Story에 대해 생성·영향·철회 거절까지만 확인하고, 부분 갱신과 공식 표시의 성공 경로는 UX·PRD로만 세 backend에서 확인한다. 갱신·표시 코드는 종류에 독립이고 application 통합 테스트가 종류별로 확인하지만, 세 종류의 성공 경로를 conformance에 더하면 종류별 키 누락 회귀를 backend 전체에서 잡는다.
- 갱신·표시 form은 종류별 버튼이 하나의 닫힌 form에 있어 Enter 암묵 제출이 없다(종류를 모호하게 제출하지 않기 위한 선택). 버튼 포커스 후 Enter·Space는 동작한다. 암묵 제출을 되살릴 필요가 생기면 종류 선택을 먼저 두어야 한다.
- 7.4 e2e의 타입 오류(`artifact-update.spec.ts` ~236 `official_version`)는 7.3에서 온 기존 오류로 실행에는 영향이 없다. 7.12 sweep에서 정리한다.

## Deferred from: epic-artifacts-and-handoff 7.5 review (2026-11-09)

- `services/concept.rs`의 `block`/`line` helper는 `client_relay.rs`와 줄 단위로 같고 `artifact_generated/commands.rs::checked_kind`에도 같은 "원문 제어문자 → trim" 순서가 인라인되어 있다. `services/topic_command.rs`의 `line_problem_error` 옆 공통 helper로 합쳐야 서비스별 드리프트가 없다(7.12 sweep).
- `ConceptSource`의 canonical 인코딩은 `kind` 문자열 필드를 가진 하나의 map이라 `MaterialCitation`·`ClientStatementCitation`처럼 필드명이 변형을 나르는 기존 선례와 다르다. 새 golden이 고정하므로 바꾸려면 golden 재생성이 필요하다.
- S-06 읽기는 모든 개념의 모든 의미의 모든 과거 버전 본문을 매번 반환한다(상한·페이지 없음). 정정이 수백 개 쌓이는 사안에서는 읽기 크기가 무한히 커진다. 상한 또는 접기 결정이 필요하다.
- e2e에는 같은 의미를 두 구성원이 정정하는 앱 내 Conflict 흐름(form 제출 → 고정 문장 → Reload)과 add/correct form의 클라이언트 검증 문구가 없다(단위 테스트만). 오래된 선택 snapshot의 Conflict도 단위와 서버 재생 테스트가 다룬다. — 해소(12.11): `relation-list.spec.ts`가 두 구성원의 정정 충돌(공용 충돌 문장, header `Read again`까지 초안 유지)과 개념·관계·연결 폼의 일괄 검증 문구를 단언한다.
- 정리 후보(7.12): `e2e/support.ts`의 `replay`/`replayText` 중복, 서버 SSE 테스트의 `set_artifact_membership`가 개념 테스트에도 쓰이는 이름, web 테스트의 `has_uuid`가 `testkit::inspection::contains_uuid`와 중복, `Concepts`와 `artifacts.rs`의 실패 문구 마크업 중복, e2e 1·3번이 쓰지 않는 세 번째 계정·사안 시드.
- 환경: `docker compose build`가 GitHub의 binaryen 에셋 504로 실패한다(`dx bundle`이 wasm-opt를 내려받음). 7.5 게이트는 `/tmp/e2e-gate-override.yml`(dx tools 사전 복사 이미지)로 실행했다. 영구 해결은 Dockerfile에서 dx tools 캐시를 고정하거나 wasm-opt를 건너뛰는 것이며 저장소 결정이 필요하다.

## Deferred from: epic-artifacts-and-handoff 7.6 review (2026-11-10)

- S-06의 연결 이동은 객체 단위가 아니라 사안 화면·고객 relay 화면 단위(section-level)다. 두 화면에 객체별 anchor가 없어 선택한 claim·진술로 도착하지 않는다. 대상 화면에 anchor·snapshot 해석을 더하는 별도 작업이 필요하다. — 12.11 뒤에도 열림: 연결의 `Open …`은 대상이 있는 영역(근거와 주장·결정·개요는 프레임 안 이동, 고객 중계는 문서 이동)으로 간다(12.11 절 (a)).
- 관계·연결의 정정/철회 controller는 행 단위라 접근 상실로 `data`가 사라지면 행과 함께 사라지고 생성 controller만 남는다(7.5와 같은 선택). 행 controller의 live 교체 중 unknown outcome 유지는 e2e만 확인하고 단위 회귀 테스트는 없다. — 해소(12.11): 아홉 폼의 상태는 프레임 `ConceptForms`(폼·기록 번호별 저장소)가 가져 행이 사라지거나 화면을 떠나도 남고, 결과 불명 유지는 `concept_forms` 단위 시험이 지킨다.
- 현재 연결 대상 4종(claim·결정 문구·공식 기록·진술)은 모두 사안 구성원 공유 내용이라 개별 대상의 접근 상실 시나리오는 없다. 비공개 대상이 생기면 `Targets`에 viewer 인자와 "숨김 시 개수 불변" 테스트가 필요하다.
- 중복 정리 후보(7.12): web `ChoiceSelect`와 공유 `Choice` select, `RelationList`/`LinkList`의 행별 `data` 깊은 복제, web `SERVER_UNAVAILABLE`가 application 고정 문장을 문자열로 재선언(wire로 올리기), SSE fixture가 쓰는 `set_artifact_membership` 이름, `optional_block`의 제어문자 이중 검사.
- 성능 후보: S-06 읽기가 같은 대상 본문을 후보와 연결 버전마다 다시 읽고(읽기당 메모화 없음), `Targets::of`가 결정 stream을 `Fold`와 별도로 다시 접으며, 철회가 판단에 쓰지 않는 전체 대상 fold를 만든다.
- `LinkReceipt`가 연결·대상 정보를 담지 않아 재시도 receipt만으로 의도한 연결이 기록되었는지 구별할 수 없고, 연결 id 충돌이 "개념을 기록할 수 없다" 문장으로 표시된다(id 충돌은 `next_uuid` 결함에서만 가능).

## Deferred from: epic-artifacts-and-handoff 7.7 review (2026-11-11)

- `Followup.declared`와 `reaction.expected`가 같은 선언을 이중으로 담아 `assemble`의 keep-first 규칙이 두 목록의 불일치를 가릴 수 있다(`caused_advance`가 이미 확장). 반응이 없는 경로에만 `declared`를 넘기도록 정리한다(7.12).
- `relay_woke`는 이제 `ClientRelay | Concept`를 다루므로 이름이 맞지 않는다(`burst_woke` 등으로 변경, 7.12).
- 개념 정정 원인 문장의 앞부분("Concept c, meaning m was corrected from vP to vN")이 `context_reason::resolve`와 `impact.rs::resolve`에서 따로 만들어져 S-07/S-08 이유와 S-09 행 문구가 어긋날 수 있다. 공통 helper로 합친다(7.12).
- attention의 `linked_meaning_change`가 "가장 최근 정정"을 `ConceptImpact`와 별도로 재계산한다(`ClaimMeaningCorrectionWire`가 event id를 싣지 못해서). `ConceptImpact`를 재사용하면 한 구현만 남는다.
- e2e `targetCandidate`(support.ts)와 `concept-relations.spec.ts`의 `candidateOf`/`keyOf`가 같은 일을 한다.
- S-02의 workbench 읽기는 이 스토리와 무관하게 이미 전체 snapshot 두 번을 잡아 "읽기당 전체 snapshot 1 + 가벼운 recheck 1" 예산을 넘는다. 새 테스트는 정정이 snapshot을 더하지 않음만 확인한다.
- S-06의 연결 claim에서 S-02로 가는 이동은 만들지 않았다: S-02 anchor가 `claim-{uuid}`라 UUID가 S-06 DTO로 나가면 안 된다. handle로 S-02 anchor를 해석하는 경로를 만들어야 한다. — 12.11 뒤에도 열림: 연결된 주장은 S-06 읽기 값으로 그린 claim-record 축약형(`LinkedClaim`)이고 이동은 근거와 주장 영역 단위다(12.11 절 (a)).

## Deferred from: epic-artifacts-and-handoff 7.8 review (2026-11-12)

- 외부 전달 적격성은 **출처 폐쇄형**이다(계획 기본안 3 + 동결 계약 "모든 lineage 입력"): 공식 기록·초안·개념·관계는 자신과 기록된 모든 출처가 공통 가시·읽기 가능·인용 버전이 현재일 때만 후보가 된다. 구성원이 자신의 Only-me/Registrant 자료를 premise claim이나 개념 의미에 인용하면 그 항목(공식 기록 전체 포함)은 모든 구성원에게 후보가 아니다. 팀이 자료를 공유하거나 인용을 제거해야 전달할 수 있다. 완화하려면(주장 본문은 팀 기록이므로 비공통 출처만 빼고 포함하고 개수를 `omissions`로 알리는 7.1 방식) 명시적 결정이 필요하다.
- 비소유자는 내부에서 보이는 개념이 후보에 없다는 사실로 제한된 출처가 있음을 추론할 수 있다(출처의 정체·개수는 알 수 없음). 모든 구성원에게 같은 후보 목록을 주기 위한 선택이다.
- 최종 recheck는 per-stream 버전이 아니라 전역 ledger head(`authorization_position`)를 비교한다. 포트가 concept stream 버전을 노출하지 않고 두 번째 snapshot은 "전체 snapshot 1 + 가벼운 recheck 1" 계약을 깨기 때문이다. 같은 짧은 구간의 무관한 쓰기도 `Conflict`로 보여 다시 미리보기를 요구할 수 있다. 정확한 per-stream 확인은 포트 변경이 필요하다.
- 요청마다 전체 fold를 두 번(`Context::of`와 `collect`) 수행하고, 허용될 수 없는 항목의 본문도 읽는다. `text()` helper가 둘이고 11개 거절 문장이 application과 web에 따로 있다(wire로 올리기), `citable_materials`가 `material_common_visible`의 조건을 중복한다, 테스트 전용 `read_handoff_candidates`가 production에 노출된다(7.12).
  - **Planned (epic-locale-completion, 2026-11-12):** 거절 문장은 서버가 코드로 보내고 `web`이 카탈로그에서 고른다(아키텍처 UI 문구·로케일 행).
- 이동한 공식·초안 버전의 e2e와 서버 함수 경유의 전체 요청 Conflict e2e가 없다(application·web 테스트가 다룸). 자유 텍스트(목적·대상·본문)는 구조적 식별자만 제거하며 UUID·handle·시각 문자열이 본문에 들어 있는지는 검사하지 않는다.
- `cargo test -p ideapot-server`의 SSE lib 테스트가 한 번 1500초 hang했고 같은 테스트가 곧 5초에 통과했다. 원인 미확인.

## Deferred from: epic-artifacts-and-handoff 7.9 review (2026-11-13)

- 리뷰가 "모든 SSE 재연결의 첫 `AccessRecheck`가 `ProtectedRoutes { key: epoch }` 하위 트리를 unmount한다"고 지적했으나, 구현자는 같은 분기(`classify_notification(None)` → reset → `epoch += 1`)를 실제 EventSource로 재현했을 때 `[data-component=handoff]` DOM 노드와 미해결 복구가 유지됨을 확인했다(5초 오프라인 재연결 포함). 7.9는 미해결 요청을 방어적으로 epoch 경계 위로 올렸지만, `routes.rs`의 기존 reset 보장(재인가 중 보호 상태 숨김)이 실제로 동작하는지는 별도로 조사해야 한다.
- `records()`가 content를 순차로 읽고(캐시·배치 없음) recheck보다 먼저 실행된다. `handoff_access.rs`는 HTTP 인증 경계가 아니라 서버 함수를 직접 호출한다. 일반 HTTP e2e origin에서는 Clipboard API가 없어 실제 복사 성공은 stub 테스트로만 확인한다.
- 기록 행의 개념 이름은 계획대로 `Concept {n} ({m} meanings)`이며 후보 목록처럼 용어를 쓰지 않는다.

## Deferred from: epic-artifacts-and-handoff 7.10 review (2026-11-14)

- 7.10 리뷰의 "공식 기록이 `NotCurrent`가 되면 `Official record v{n} is no longer current.` 행을 내야 한다"는 지적은 반증했다: 구성원 추가처럼 원인 없는 topic 변경도 standing을 `NotCurrent`로 만들지만 계획의 첫 edge case(전달 뒤 무관한 변경은 `No recorded change`)와 충돌한다. 계획의 "no longer current" 행은 기록이 더는 현재 공식 기록이 아닐 때다(이미 구현). `the_standing_of_the_official_record_follows_the_closed_list`가 무행 경우를 고정한다.
- 이미 재전달된 export의 두 번째 전달 확인 거절은 `Invalid`(계획 문장 포함)이고 실제 경합은 `Conflict`다. `WorkbenchError::Conflict`가 고정 `Display`라 계획의 문장을 실을 수 없었다. 계획이 둘을 같은 거절로 취급하므로 브라우저는 둘 다 확정 거절로 다룬다.
- 전달된 concept·relation의 출처 손실 개수는 application(memory) 테스트만 있고 Turso/PG conformance 시나리오가 없다. registrant 전용 자료가 행 집합을 달리하는 경우는 출처 폐쇄형 적격성 때문에 구성할 수 없어 교집합 규칙과 "비공통 자료 변경은 누구에게도 행을 만들지 않는다" 테스트가 대신한다.
- 표시 중인 기록 하나의 대상·목적 텍스트가 없으면 records 전체가 unavailable이 되어 모든 비교가 사라진다(비교는 텍스트와 무관하게 평가할 수 있음). 기록 행 단위로 분리할 수 있다.
- 7.10의 거절 문장(재전달 관련 4개)도 application·web·e2e에 따로 있다(7.12 sweep이 wire로 올린다).

## Deferred from: epic-artifacts-and-handoff 7.11 review (2026-11-15)

- attention은 S-10 기록 목록과 같은 최근 20개 export 창(`shown_exports`)만 다룬다. 그보다 오래된 export의 미해결 전달 확인·변경은 attention 항목도 S-10 링크 대상도 없다. 오래된 기록으로 이동하는 방법이 생기면 창을 넓힌다.
- `ShareStopped` 이벤트는 share id만 담아 자료로 매핑할 수 없다. 공유 중단으로 생긴 출처 손실은 날짜가 더 이른 이벤트로 대체된다.
- 핸드오프 화면의 `#handoff-record-{n}` 스크롤이 live 재읽기에서 되풀이되지 않음은 검증하지 않는다(다른 화면의 같은 once-guard 패턴도 검증 없음).
- 7.2 이전(표식 없는) 초안은 S-10 `pending`이 미확정으로 보고하므로 K-A 항목이 생긴다. S-10과 같은 판단을 쓴 결과다.

## Deferred from: epic-artifacts-and-handoff 7.12 refactor sweep (2026-11-16)

해결한 후보(동작 보존 이동·중복 제거·이름 변경): 원문 제어문자 → trim helper `raw_line`/`raw_block`(application 4개 서비스, `optional_block`의 이중 검사 제거), 생성 초안 commit 조립 `draft_batch`/`draft_event`, 개념 정정 `Followup` 이중 선언(`Declared`/`Advance` enum), 정정 원인 문장 접두 `ConceptCorrectionPrefix`, 본문 읽기 free helper `body`/`optional_body`/`body_if_present`(`services/mod.rs`), `citable_materials`의 `material_common_visible` 재사용, 거절 문장(미리보기·내보내기·전달 확인·재전달 4개·개념 출처/대상)의 wire 상수화, web 원문 pre-check 하나(`command::check_original`), `relay_woke` → `burst_woke`, `RelationList`/`LinkList`의 행별 깊은 복제 제거(`concepts`·`targets`는 `Rc<[…]>`, `Candidates`는 필드를 `Rc<[…]>`로), 읽기 실패 마크업 `LoadFailure`(S-06·S-10 artifacts 화면), web·wire 테스트 `has_uuid`, SSE fixture `set_two_topic_membership`, e2e `replay` → `replayText`, `candidateOf`/`keyOf` → `targetCandidate`, `artifact-update.spec.ts` `Draft` 타입 오류.

남겨 둔 것(이유):

- web `ChoiceSelect` → 공유 `Choice`: `selected` 속성·고정된 stale option·keyed option이 있어 합치면 workbench 모든 select의 DOM이 바뀐다.
- `read_handoff_candidates` 테스트 전용 `pub`: 숨기려면 web에 새 feature가 필요하다.
- 7.8 Change Log의 죽은 `ok_or`: 위치 기록이 없고 도달 불가 증명이 없다.
- e2e `artifactBadgeTexts`, concept e2e의 쓰지 않는 세 번째 계정·사안 시드: e2e 단정·fixture 데이터가 바뀐다.
- attention `linked_meaning_change` vs `ConceptImpact`: 의미 통합이다.
- `ConceptSource` canonical 모양(golden 재생성), `ArtifactImpactWire.current_topic_version` 상향, `LinkReceipt` 보강: wire·golden 변경이다.
- 성능 후보(records content 배치, S-06 무제한 이력, `Targets::of` 재접기, S-09 원인 이중 계산, `Artifact` wake, 인용 이중 계산, relay 이차 스캔, S-10 본문 복제, handoff 이중 fold): 지시에 따라 제외.
- method형 `body`·`sharing.rs::text`, `scope_objection`/`execution`의 `block`, trim-first 공유 검증: 필드·오류 타입 차이와 거부 범위 확대(5.11/6.10 결정).
- web `text`/`text_of`/`value` field helper 4벌, `handoff-delivery`/`handoff-redelivery` e2e spec의 지역 locator(`exportButton`·`exportRecovery`·`unavailable`·`deliveredLine`): 에픽 7 plan·리뷰에 기록되지 않은 후보.
- 데이터 읽기 실패 마크업 중 `artifacts/handoff.rs`(`id: "handoff-load-error"`)·execution·impact·agreement: 속성·문구가 달라 `LoadFailure`로 합치면 DOM이 바뀐다.
- `redelivery_notice`·`compared_heading`·`identical_line`: web 화면에만 있는 문구(application에 같은 문장 없음).
- wasm-opt Dockerfile, `ProtectedRoutes` epoch 조사: 저장소 결정·조사 항목.

## Deferred from: epic-artifacts-and-handoff 7.12 review (2026-11-17)

- `Candidates`의 `Rc<[…]>`는 빈 목록에서도 할당한다(미미). `RelationList`/`LinkList`가 같은 `ConceptsWire`에서 각각 `shared_concepts`·`Candidates::of`를 만들어 한 화면 렌더에 두 번 복제한다(한 번으로 올릴 수 있음).
- 7.12는 전후 memory conformance 보고서 byte 비교를 하지 못했다(기준 보고서 없음). 기존 conformance·golden·digest oracle이 그대로 통과한 것으로 갈음했다.
- wire 거절 문장이 자체 한도 상수(32, 200, 2000)를 인용하는지와 재전달 조각의 재조립이 과거 문장과 같은지를 wire에서 고정하는 테스트가 없다(web/e2e 문장 oracle이 다른 곳에서 고정).
- `has_uuid`가 web(바이트 창)과 wire 테스트(그룹 걷기)에 서로 다른 구현으로 남아 있고 web 쪽은 직접 테스트가 없다. `LoadFailure`는 handoff의 `id`를 지원하지 않아 네 번째 복제가 남았다. `e2e/support.ts`의 `replay`는 최상위 `undefined`를 받으면 본문 없이 보낸다(현재 호출은 모두 JSON).

## Deferred from: epic-artifacts-and-handoff 7.13 review (2026-11-18)

- SSE 프레임에는 본문 텍스트가 없어 프레임에 대한 비공개 문자열 검사는 구성상 실패할 수 없다(UUID 검사와 알림 종류 위치만 의미가 있다). 알림 payload가 내용 없음을 유지한다는 보장은 서버 SSE 테스트가 맡는다.
- T3 step 4에서 relation 후보 정렬을 제외한 consultant의 제외 목록 DOM 검사는 owner보다 얇다(HTTP 값으로만 확인).
- 에픽 통합 spec 외에 `handoff-delivery.spec.ts`의 `previewed`/`deliveries`/`changes`, `artifact-attention.spec.ts`의 `previewed`/`mine`에 남은 중복 helper는 별도 정리 대상이다.

## Deferred from: epic-connector-inputs inception (2026-11-11, 사용자 승인 2026-11-11)

- 실제 Git 호스트·Slack·Teams·외부 웹 연결 검증: D9 기본안은 실제 API 모양의 부분집합을 test-kit 가짜 서버로만 검증한다. 실제 서비스 smoke(hitl)는 DF-3 데이터 처리 승인·DF-2 HTTPS·운영 envelope과 실제 연결 secret 발급 뒤 파일럿 배포 작업에서 한다. 그 전에는 실제 서비스 호환을 주장하지 않는다.
- 구성원별 위임 자격 증명(OAuth·개인 토큰)과 원본 쪽 구성원별 권한 확인: D2·D4 기본안은 운영자 소유 연결 secret과 관리자의 사안 허용 범위다. 구성원 신원으로 원본 권한을 확인하려면 OIDC(DF-3)·구성원별 secret 저장·암호화 키 관리가 필요하다.
- 예약·백그라운드 동기화와 webhook 수신: D3 기본안은 구성원이 실행하는 미리보기·등록·새로고침뿐이다. daemon 주기 동기화나 provider webhook은 시스템 행위자(AD-8)와 알림 폭주 예산 결정이 필요하다.
- 구성원이 올린 내보내기 파일(Slack export JSON, git archive) 입력: 제품이 원본에 접근하지 않는 대안이며 변경 감지가 없다. 필요하면 에픽 3 파일 입력의 새 채널로 다룬다.
- connector 자료의 AI 맥락 사용: D4 기본안은 데이터 처리 결정이 connector 출처를 명시해 허용하기 전까지 AI 맥락에서 제외한다. 포함하려면 AD-11 데이터 처리 결정에 출처 종류 범위를 더하는 결정이 필요하다.
- connector 자료의 외부 전달: D4 기본안은 connector 출처를 가진 항목을 출처 폐쇄형 외부 전달 후보에서 뺀다. 허용하려면 연결·범위별 외부 전달 허용 정책이 필요하다.
- Slack DM·그룹 DM과 Teams 1:1·그룹 chat, 첨부 파일·reaction·이모지 가져오기, 제공자 사용자와 IdeaPot 계정 연결: D7 기본안 범위 밖이다.
- Git의 Markdown·텍스트 외 형식(PDF·DOCX·이미지)은 미확인으로 남는다. 에픽 3 추출 경로를 connector 원본에 재사용하려면 별도 엔트리가 필요하다. 원본 응답 바이트는 보존하지 않고 정규화 본문만 저장하므로 원문 삭제(에픽 8)는 `ContentStorePort` 본문과 의존 파생물을 추적한다.
- 웹 연결의 `text/html`(과 PDF 등 다른 형식): 11.1은 UTF-8 `text/markdown`·`text/plain`만 받고 나머지는 `UnsupportedFormat` 미확인이다. HTML은 본문 추출·스크립트·링크 정규화 규칙과 그 결과의 출처 표시 결정이 필요하다.
- S-05 온라인 행의 문서 일부 선택(가져올 부분 고르기): 11.1은 문서 전체의 정규화 본문을 저장한다. 일부 선택은 선택 범위의 버전 고정과 원본 변경 시 범위 재계산 규칙이 필요하다.
- query string이 있는 주소: 11.1은 토큰 저장을 막으려고 query·userinfo가 있는 주소를 거절한다(fragment는 제거). 허용하려면 query 키 허용 목록과 비밀 판별 규칙이 필요하다.
- IP literal origin 설정: 11.1의 연결 설정 origin은 도메인 이름만 받는다(해석 주소는 네트워크 정책 표로 검사). IP literal origin은 연결별 주소 정책과 운영자 안내가 필요하다.
- `Last-Modified` 버전 표지: 11.1은 유효한 ETag가 없으면 정규화 본문 SHA-256(`sha256:<hex>`)을 버전으로 쓴다. `Last-Modified`는 시계 정밀도·약한 비교 문제로 쓰지 않는다.
- 내부 CA·클라이언트 인증서: 11.1 adapter는 공개 신뢰 루트(rustls)만 쓴다. 사내 CA 번들이나 mTLS 클라이언트 인증서는 secret 파일 관리(11.3)와 연결별 TLS 설정 결정이 필요하다.

## Deferred from: epic-connector-inputs 11.1 review (2026-11-11)

- 웹 가져오기의 전역 동시성·구성원별 빈도 한도가 없다(구성원 N개 병렬 미리보기가 소켓·메모리를 소모하고 허용 origin으로 증폭 요청을 보낼 수 있다). 11.2의 `connector` 예산 절(`max_concurrent*`, `member_fetches_per_window`)이 소유한다. 11.1은 구성원 한 명의 호출 수를 제한하지 않는다.
- 정규화 본문과 주소·제목 검사는 `Cc` 제어 문자만 거절하고 bidi override·isolate·ZWSP 같은 `Cf` 형식 문자는 통과시킨다(등록자 화면의 표시 위조, 무결성·타 구성원·AI 영향 없음). 11.2의 정규화 결정에서 `Cf` 처리(거절 또는 제거 표시)를 정한다. 11.8의 diff 보기는 줄별 bidi 격리를 이미 계획한다.
- `connector-fake` feature가 feature unification으로 운영 빌드에 섞이면 loopback 허용 `WebFetcher` 생성자가 공개된다(`WebFetcher::new`는 엄격). `compile_error!` 또는 test-only crate 분리가 방어 심층화다.
- redirect 후 `Fetched from:` 줄의 end-to-end 렌더 테스트와 `NO_SOURCES`("No online sources are configured for this deployment.") 문장 테스트가 없다.

## Deferred from: epic-connector-inputs 11.2 review (2026-11-12)

- admission(구성원 시작 빈도 창)은 서버 프로세스 하나의 메모리 상태이고 e2e 스펙들은 같은 `tracer_owner`/`tracer_observer` 계정을 쓰므로 스펙 사이에 창이 누적된다(현재 밀도는 60회/60초보다 훨씬 낮다). 빠른 가져오기 반복을 추가하는 스펙이 생기면 스펙별 가져오기 횟수를 예산에 넣거나 별도 계정을 쓴다. 다중 인스턴스 합산은 하지 않는다(README에 적음).
- Import again의 브라우저 Reload·인가 상실(구성원 제거 뒤 재시도) 회귀 테스트는 application/server 테스트로만 덮여 있다.
- connector 등록·개정 event의 "legacy identity"(이전 바이트의 event id/해시가 그대로임) 전용 테스트는 기존 golden과 decode 테스트로 갈음했다.
- 정규화의 숨은 문자 거절 집합(11.2 결정: 061C, 200B, 200E/F, 202A–E, 2060–64, 2066–69, FEFF, E0000–E007F)에는 U+00AD, U+180E, 아랍어 Cf(0600–0605, 06DD, 070F, 08E2), variation selector(FE00–FE0F, E0100–E01EF; 숨은 prompt injection 수단)가 빠져 있다. 저장 의미가 바뀌는 결정이라 11.12 정규화 정리 또는 AI 맥락을 여는 결정(DF-3) 전에 정한다.
  - **파일럿에서는 필요 없음 (2026-11-12, D82):** connector 자료를 파일럿에서 AI 맥락에 넣지 않으므로 이 집합을 넓히지 않는다. AI 맥락 포함을 다시 검토하거나 11.12에서 정규화를 정리할 때 함께 정한다.
- admission은 fail-fast·무대기이므로 구성원 4명이 슬롯을 계속 점유하면 다른 구성원이 거절된다(문서화된 설계). DF-3 파일럿 값 결정 때 점유 계산(구성원 한도 × 구성원 수 vs 프로세스 한도)으로 크기를 정하거나 연결별 구성원 한도를 추가한다.

## Deferred from: epic-connector-inputs 11.3 (2026-11-11)

- `crates/server/src/otel.rs`의 전역 span 속성 거부 processor(`authorization`·`cookie`·`url.query`·`url.full` 키 제거)는 사용자 관측 작업(`otel.rs`) 커밋 뒤 별도 작업이다. 11.3은 `otel.rs`를 고치지 않고 connector 코드가 필드를 만들지 않음·`ConnectorSecret` 타입·민감 헤더·TRACE 캡처 테스트로 span·로그 비노출을 강제한다. **사용자 확인 필요 항목.**
  - **Planned (epic-pilot-readiness entry 11, 2026-11-12, D81).**
- 변형된 secret 반향 탐지: 11.3은 사용한 secret 바이트가 성공 응답의 본문·`ETag`·최종 주소에 그대로 있을 때만 거절한다. base64·percent·부분 반향 등은 탐지하지 않는다.
- 실제 제공자별 401/403 분류 검증(GitHub·Slack·Graph의 거부·권한 없음 응답): D9에 따라 hitl 파일럿 배포 작업이다. 11.3은 가짜 서버로만 검증한다.
  - **Planned (epic-connector-inputs entry 14, 2026-11-12):** 실제 GitHub·Slack 연결 확인. Graph(Teams)는 이월(D72).
- 비 Unix 플랫폼에서의 secret 파일 모드 검사: 11.3은 Linux 컨테이너만 지원하고 비 Unix에서는 자격 증명 연결을 시작 실패로 거부한다.

## Deferred from: epic-connector-inputs 11.3 review (2026-11-12)

- 본문 텍스트에 대한 변환(percent·base64·hex·부분) 에코 탐지는 승인된 이월이다. 11.3은 ETag·최종 주소·redirect hop URL에는 인코딩 형식 전수를 적용하고 본문은 verbatim만 검사한다. 본문 변환 탐지는 제공자가 본문에 비밀을 변형해 반사하는 시나리오가 실제로 확인되면 정규화 단계에서 추가한다.
- 서버 접근 테스트는 server function 직접 호출이다(저장소 관례). 실제 HTTP middleware·요청 span 경로에서의 secret 부재는 e2e와 TRACE 캡처로만 덮인다.

## Deferred from: change-ux-conformance-pilot-first (2026-11-12)

- Teams 대화 범위 connector(`epic-connector-inputs/story-connector-teams-plan.md`, 엔트리 10 dropped). 재진입 조건: 실제 사안 파일럿에서 필요가 확인되고, DF-3 결정이 있으며(2026-11-12 결정됨, D82), 실제 서비스 연결로 확인할 수 있을 때. 재진입은 새 엔트리로 인셉션한다 (D63, D72).
- OIDC와 검색 provider: 파일럿에 두지 않는다. 파일럿 뒤에 다시 본다 (D82).
- connector 자료의 AI 맥락 포함과 그 opt-in: 파일럿에서 하지 않는다. 다시 검토할 때 숨은 문자 거절 집합을 먼저 정한다 (D82).

## Deferred from: epic-connector-inputs 11.1–11.3 final review (2026-11-12)

- 전송 계층 진단(예: `RUST_LOG=hyper_util=trace`의 `Http::connect; scheme=…, host=…, port=…`)이 connector 대상 호스트·포트를 stdout 로그 층에 남긴다. adapter 모듈에는 로그가 없지만 하위 HTTP connector가 tracing으로 내보낸다. OTLP 로그 브리지의 전송 대상 제외는 stdout 층에 적용되지 않는다. 운영 envelope의 OTel span-attribute deny processor(13.11)가 소유한다; 그 전에는 운영 `RUST_LOG`에 `hyper_util`·`reqwest` trace를 켜지 않는다(runbook에 적는다).

## Deferred from: epic-experience-conformance 12.2 e2e helper consolidation (2026-11-12)

- 12.13 정리 후보(한 항목): (a) 비구조 중복은 12.2가 옮기지 않았다 — `ask` 11벌, `topicVersion` 6벌, CLI `seed`/`workbench`/`register`, 문장 상수, fixture `open(browser, label)` 3벌(client-relay, concept-meanings, scope-objection), `signInAll`. (b) 변형 프리셋 통합: 12.2는 사본마다 대기 강도를 그대로 보존하는 프리셋(`workbenchCommit`, `understandingCommit`, `decisionCommit`, `topicCommit`, `panelCommit`, `clickCommit`, `proposalClickCommit`, `attributeStatusCommit`, `endpointCommit`, `moduleCommit`, `resolutionCommit`)과 준비 조합(`ready*` V1–V7), `signIn` 옵션(`defaultTimeout`, `waitHydrated`)을 두었다. 어떤 변형이 더 약한 대기(예: 응답 대기 없는 클릭 commit, 홈 hydration 없는 signIn)인지는 통합 시 하나씩 근거로 판단한다. (c) `e2e/support.ts` 분리(구조 helper 절을 별도 모듈로). (d) `data-reflected-cursor` 내용 읽기(`[data-reflected-cursor] > p`), 요소 id 선택자, `toHaveURL` 단언 금지는 이번 검사(R1–R8)에 넣지 않았다. **해소(엔트리 13 R3, 2026-11-21):** (a) 바이트가 같은 사본(`ask` 감싸기 둘, `topicVersion` 다섯, CLI `workbench`/`command` 열하나, `register`의 CLI·action 조립, concept-meanings·scope-objection의 members fixture)은 `support.ts`로 합쳤고 문장 상수 16개를 옮겼다. 대기·fixture가 달라 남긴 사본은 13 절 목록에 있다. (b)·(c)·(d)는 그대로 남는다.

## Deferred from: epic-experience-conformance 12.2 review (2026-11-12)

- `e2e/check-helpers.mjs`는 계획대로 줄 단위 정규식이라 같은 결합이 다른 철자로 돌아오면 못 잡는다(작은따옴표·백틱 인자, `page.locator(`와 인자를 여러 줄로 나눔, `const tag = "details"; locator(tag)`, `"data-" + "component"` 연결). 12.12 경험 게이트가 이 검사를 흡수할 때 정적 분석(파싱된 호출과 상수 문자열 해석)으로 올릴지 정한다.
  - **12.12 result:** dependency-free normalized-text checking now handles quote variants, multiline arguments and literal concatenation, preserving original line numbers and non-vacuity controls. Constant indirection (`const tag = "details"; locator(tag)`) remains an explicitly tested limitation, not a parser dependency.

## Deferred from: epic-experience-conformance 12.3 experience tracer (2026-11-12)

- 12.3은 사안 읽기(`load_topic_ai_reflected`) 한 경로만 거절 코드로 옮겼다. 남은 `"not found"` 문자열 비교(각 표면 엔트리가 `MessageCodeWire`에 변형을 더해 `refused`로 바꾸거나 epic-locale-completion이 서버 문장 전체를 코드화한다): ~~`artifacts.rs:880`~~, ~~`client_relay.rs:1354`~~, `command.rs:46`, ~~`concept.rs:979`~~, ~~`execution.rs:768`~~, ~~`impact.rs:457`~~, `official.rs:211`, `sharing_policy.rs:14`(서버 함수 쪽 `policy_error`가 만드는 메시지 — 비교 아님), ~~`sharing_policy.rs:126,218`~~, `workbench.rs:478,1342`, 그리고 `attention.rs`의 `UNAUTHENTICATED_MESSAGE`·`NOT_FOUND_MESSAGE` 비교(AttentionList). 기준: `grep -n '"not found"' crates/web/src/*.rs`. — 12.7이 `agreement.rs`·`understanding.rs`·`wording_refinement.rs`의 비교를 없앴다(서버 함수는 `command::NOT_FOUND` 상수로, 폼 실패는 `command::failure`로). 이해·합의 읽기의 거절 판정 하나는 서버 함수가 `"not found"` 메시지로 거절하므로 `topic_frame::panel_read_refused`에 남는다(12.7 절 (a)). — 12.22가 `expert_request.rs`(받은 전문가 요청 읽기는 `panel_read_refused`로 판정)와 `wording_clarification.rs`(문구 제안 실패 매핑은 `command::NOT_FOUND` 상수로)의 비교를 없앴다; 남는 서버 문장 비교는 12.22 절 (b). — 해소(12.11): `concept.rs:979`(개념 화면 읽기의 비교)는 없어졌다. 개념 읽기는 프레임 읽기라 그 거절은 이해·합의 읽기와 같은 `topic_frame::panel_read_refused`가 판정하고, 개념 폼 실패는 `form::classify`(코드 먼저, 그다음 `command::failure`)다(12.11 절 (e)). — 해소(12.17): `artifacts.rs:880`(산출물 화면 읽기의 비교)과 같은 모양의 `artifacts/handoff.rs:539`(`read_denied`, 전달 읽기의 비교)은 없어졌다. 산출물·전달 읽기는 프레임 읽기라 그 거절은 `topic_frame::panel_read_refused`가 판정한다(두 서버 함수는 맨 `not found`로 거절한다). 전달 명령·미리보기 실패의 `"not found"` 판정(`attempt.rs`의 `command_failure`, 미리보기 실패 분류)은 같은 이유로 남는다(epic-locale-completion; 12.17 절). — 해소(12.18): `client_relay.rs:1354`(고객 중계 화면 읽기의 비교)와 `sharing_policy.rs`의 화면 비교 둘(설정 화면 읽기 거절의 `SharingUnavailable { gone }`, 공유 기본값 저장 실패의 `"denied"`·`"not found"` 비교)은 화면 컴포넌트와 함께 없어졌다. 고객 중계·고객 중계 요약·공유 정책 읽기는 프레임 읽기라 그 거절은 `topic_frame::panel_read_refused`가 판정하고(세 서버 함수는 맨 `not found`로 거절한다 — 서버 함수는 바꾸지 않았다), S-11·S-12 폼 실패는 `form::classify`(코드 먼저, 그다음 `command::failure`)다(12.18 절).
- `--ds-*` 토큰 이름은 엔트리 19가 이전 세대 `@theme`을 정리할 때 다시 본다. attention-list의 컨트롤·클래스는 이전 세대 그대로이고 경험 바닥에서 제외한다(엔트리 20). — 해소(12.19): `--ds-*` 이름을 유지하기로 확정했다(USER-DECISION 6); attention-list는 12.20에서 옮겼다.

## Deferred from: epic-experience-conformance 12.5 app shell (2026-11-12)

- `crates/server/src/auth.rs`의 `is_protected_path`는 `/topics/…` 영역 경로(`/topics/{id}/impact` 등)를 보호하지 않는다. 세션 없는 방문자가 그 주소를 열면 로그인으로 보내지 않고 로그아웃 프레임으로 화면과 401 읽기를 본다(`/topic/…`만 보호된다). 12.5는 이를 고치지 않았다(계획의 `is_protected_path` 변경 금지). 접근 판정은 서버 읽기가 하므로 내용은 새지 않는다. 고칠 곳: `is_protected_path`에 `path.starts_with("/topics/")`를 더하고 `protected_pages_and_server_functions_require_a_session` 단위 테스트에 양성·음성 행을 둔다(세션 없는 `/topics/x/impact` → `/login`).
- 주 흐름의 조각 링크 셋(`#evidence`·`#understanding`·`#decision`, `Evidence and claims`·`Understanding and stance`·`Decision`)은 개요 안 절로 가는 링크이고 현재 위치를 표시하지 않는다. 엔트리 6·7·15가 그 영역을 화면으로 만들 때 `workspace_nav`의 `SectionLink`를 라우트 `AreaLink`로 바꾼다.
- 표면 안의 링크(`← Topic`, `Impact review (S-09)`, `Artifacts (S-10)` 등)는 각 표면 엔트리가 다시 짠다. 로드된 영역 화면의 `h1`은 `h2`로 낮췄다(`impact`·`artifacts`·`handoff`·`concept`·`client_relay`·`sharing_policy`). context-header가 없을 때(거절·없음·잘못된 id, 목록 로딩·실패) 셸이 영역 이름만 담은 `h1`(`AreaHeading`)을 대신 그린다. 각 표면 엔트리가 자기 `h1`을 되돌리면 `AreaHeading`의 조건을 함께 고친다. — 해소(12.11, 개념 화면만): 개념 화면의 `← Topic`은 없어졌다(프레임 다섯째 화면, nav `Concepts`; 12.11 절 (e)). — 해소(12.17, 산출물 영역): `Artifacts (S-10)`·`External handoff (S-10)`·`Prepare an external handoff (S-10)`·`← Topic`·`← Artifacts`·`Open the official content (S-02)`·`Open recorded change (S-09)`는 없어졌다. 산출물·전달 화면은 프레임의 산출물 영역(두 주소, nav `Artifacts`)이고, 요약 끝의 `Prepare an external handoff`와 전달 화면의 `Back to the artifact drafts`는 `InAppLink`, 공식 내용·영향 행 링크(`Open the official content`·`Open the recorded change`)는 `TopicLink`다. 두 화면 제목은 `h2` 그대로이고 거절은 프레임 하나의 거절 화면이다. 서버 attention 링크 문장의 `(S-10)`은 서버 문장으로 남는다(12.17 절 (e)). — 해소(12.18): 고객 중계와 설정도 프레임 안 화면(nav 그 밖 `Client relay`, 공간 묶음 `Settings`)이 되어 프레임 밖 사안 화면이 없어졌다. 그래서 `app_shell::fallback_area`와 `context_header::AreaHeading`을 지웠다(사안 주소에서는 context-header가 `h1`이고, 거절·대체 화면은 `StandInHeading`). 두 화면의 `← Topic`·`Client relay (S-11)`·S-11 안의 `Open the claim (S-02)`·`Review the impact (S-09)`·`Reload`/`Retry` 줄은 없어졌고, 주장·영향 링크는 `Open claim`·`Review the impact`(`TopicLink`·`InAppLink`)다. 서버 attention 링크 문장의 `(S-11)`은 서버 문장으로 남는다. — 해소(12.19): 세 서버 링크 문장에서 괄호 코드만 지운다. 번역은 epic-locale-completion이다.
- context-header의 목적·버전/최신 여부·콘텐츠 뷰는 엔트리 6, 작업 모드는 엔트리 10이 더한다.
- 이전 세대 `.dark` 토큰 규칙·`ChromeModal`·`legacy_shell_tests`·`components/{app_header,command_palette,shell}.rs`·`load_artifact`는 보존했다(엔트리 19·13이 정리). 이전 세대 `*:focus-visible` 2px 규칙(`style/tailwind.css` base 레이어)도 엔트리 19가 지운다. — 해소(12.19): `.dark`·전역 2px 포커스는 삭제한다. D32의 `ChromeModal`·`components/*`·`legacy_shell_tests`·`load_artifact`는 계속 보존하며 정적 검사의 닫힌 `PRESERVED_LEGACY`가 제품 검사에서 제외한다.
- 12.3 항목의 "헤더 chrome(테마 전환·팔레트)은 경험 바닥 단언 밖이다(엔트리 5)"는 12.5로 해소됐다: 그 chrome은 제품에서 노출되지 않고 셸의 모든 행동·링크가 경험 바닥을 통과한다.
- 거절된 영역 화면의 본문은 읽기 거절을 확인하기 전에 경로의 사안 id로 링크를 만든다(`impact.rs:499`, ~~`artifacts.rs:925-926`~~, ~~`artifacts/handoff.rs:937`~~, ~~`concept.rs:996`~~, ~~`client_relay.rs:1398`~~). 접근할 수 없는·없는·형식이 틀린 id의 전체 HTML이 셸 밖에서 다르다(존재 여부 판별 수단은 아님). 12.5 이전부터 있던 것이고 각 표면 엔트리(15, 16, 17, 11, 18)가 그 화면을 옮길 때 인가된 읽기 뒤에만 링크를 그리고 거절 경우의 전체 HTML을 비교한다(12.5 리뷰). — 해소(12.11): `concept.rs:996`은 없어졌다. 개념 화면은 프레임의 다섯째 화면이라 거절은 프레임 하나의 거절 화면이고(다섯 주소 같은 화면) 본문 링크를 그리지 않는다(12.11 절 (e)). — 해소(12.17): `artifacts.rs:925-926`·`artifacts/handoff.rs:937`은 없어졌다. 산출물·전달 화면은 프레임의 산출물 영역이라 거절은 프레임 하나의 거절 화면이고(여덟 주소 같은 화면) 본문 링크를 그리지 않는다; `artifact-area.spec.ts`가 거절된 사안 읽기 응답이 없는 사안과 같음을 단언한다. — 해소(12.18): `client_relay.rs:1398`은 없어졌고 설정 화면의 `Sharing settings unavailable`도 없어졌다. 고객 중계·설정 화면은 프레임 안이라 거절은 프레임 하나의 거절 화면이고(열 주소 같은 화면) 본문 링크를 그리지 않는다. **해소 표시(엔트리 13, 2026-11-21):** `impact.rs:499`는 12.16이 영역 본문을 프레임으로 옮겨 이미 해소됐다(`impact.rs`는 124줄이고 `rsx!`가 없다); 위 취소선 줄들과 같은 상태다.
- 홈 기본 보기 예산 보고(12.3 `reportDefaultViewBudget`)는 주목 목록(`AttentionList`)이 도착했는지에 따라 값이 달라진다. 12.5 게이트에서 같은 순서(100번째 테스트)로 PG는 길이 900px·탭 정지 1, Turso는 앞선 spec이 쌓은 주목 항목 때문에 길이 15157px·탭 정지 147이었다(보고만, 판정 없음). 주목 목록이 주 행동 앞에 있어 항목 수만큼 탭 정지가 늘어난다. 측정이 목록 도착을 기다리게 하는 것과 홈의 주목 목록 배치는 홈 요약 엔트리(12.6 S1 보류분)와 엔트리 20이 다룬다(12.5 게이트).
  - **12.12 result:** contract rows use `jimin` and the seeded demo topic at 1440×900, Full work, assistance closed, after settled attention. Spec-data measurements intentionally remain data-dependent and now include visible topic/attention counts and origin. Real keyboard steps replace DOM-order estimates; an action not reached within 60 steps is report-only `over`.

## Deferred from: epic-pilot-readiness 13.12 review (2026-11-12)

- SSE 인가는 최종 정책 스냅샷을 읽은 뒤 프레임을 큐에 넣기 전 사이에 구성원 제거·공유 중지가 commit되면 이미 인가된 `(kind, topic_id, cursor)` 프레임이 제거 뒤에도 한 번 나갈 수 있다. 13.12 계획이 받아들인 유한한 지연이고 변경 전에도 같았다(프레임에는 종류·사안·cursor만 있다). 엄격한 "즉시 중단"이 필요하면 최종 인가와 enqueue를 철회 commit과 직렬화하거나 큐에 쌓인 프레임을 무효화하는 설계가 별도로 필요하다.

## Deferred from: epic-experience-conformance 12.6 topic screen (2026-11-13)

해소: 위 `epic-team-demo/story-untitled-11-plan.md` 항목(S-02 초안·outcome-unknown 재시도 상태를 일시 읽기 실패에서 유지)과 "Retain S-02 drafts…" 후보는 12.6으로 해소됐다 — 작업 공간 읽기가 `TopicFrame`의 `use_workbench_read` 하나가 되어 일시 실패는 마지막 읽기를 그대로 두고 header가 `Not current…`를 말하며, 확정된 거절(코드)만 보호 상태를 지운다. 12.3 항목의 `workbench.rs:477` 문자열 비교는 해소됐다(`workbench_read_failure`가 `WorkbenchError::NotFound`를 `topic_refused`로 보낸다). 12.5 항목의 조각 링크 셋과 `SectionLink`는 사라졌고(주 흐름 네 링크는 모두 경로 `AreaLink`) context-header의 목적·버전·최신 여부·콘텐츠 뷰는 12.6이 더했다(작업 모드는 엔트리 10).

- S-01 홈의 context-summary(사안마다 목적·내 상태·남은 것, 시안 s01 :132–137)는 12.6에서 하지 않았다. 사안 목록 읽기(`application/src/ports/topic.rs:20–25` `TopicListItem`, `TopicListItemWire`)에 목적과 구성원 상태가 없어 application·adapters(PG·Turso)·wire 변경이 필요하고 epic Boundaries 밖이다(사용자 결정 2026-11-13, 경계 예외 승인 뒤 다시 계획).
- 개요에 임시로 남은 것(고객 중계 요약 → 엔트리 18, 받은 전문가 요청 → 엔트리 9, 실행 → 엔트리 16)과 네 영역 모두의 비공개 AI 절·공유 작업 공간(엔트리 9). 이 임시 배치 때문에 `[budget] topic-overview`·`topic-evidence`·`topic-understanding`·`topic-decision`은 길이·입력·탭 정지 예산을 넘을 수 있다(보고만, 판정 없음). — 해소(12.9): 비공개 AI는 header의 `Private questions`로 여는 보조 패널(닫힌 채 시작, 닫힘 = `hidden` = 예산에 안 셈)이고 공유 미리보기는 열 때만 본문 열 맨 위에 열린다; 받은 전문가 요청은 STOP S1 (b)로 엔트리 22. — 12.22 결과(STOP S2 (a), 사용자 결정): 받은 전문가 요청은 "엔트리 9로 이동"이 아니라 개요의 지금 자리에 남고 폼 규약만 적용한다(이동 예정 아님); 개요 예산에는 계속 든다(12.22 절 (c)). — 해소(12.18): 고객 중계 요약 절은 개요 영역별 상태의 넷째 줄(`li#client-relay-summary`, 개수·고객 검토 줄과 `Open Client relay`)로 접혔다.
- 이해와 입장·결정 패널 내부(구조·문구·클래스·구성원별 상태 표)와 개요 영역별 상태 줄의 "내 상태", 판단별로 그 판단이 기대는 근거만 고르는 요약(지금 제자리 근거 공개는 보이는 주장 전부)은 엔트리 7이다. 패널 자체의 다시 읽기(`Reload understanding`·`Reload decision`)와 오류 표시를 header의 최신 상태 하나로 합치는 것도 엔트리 7이다. — 해소(12.7): 두 패널은 구성원별 상태 표(alignment-record·consensus-panel)로 다시 짰고, 이해·합의 읽기는 프레임이 한 번 읽어 header의 `Read again`·최신 상태 하나로 합쳤다. 판단별 근거 요약은 현재 문구의 전제까지만 옮겼다(12.7 절 (e)).
- 남은 `"not found"` 비교 중 `workbench.rs`의 `submission_failure`(폼 실패, 엔트리 8 또는 epic-locale-completion). — 해소(12.21): 코드 판정(`refusal::topic_read_refusal`)으로 바뀌었다. 자료 폼에 남은 다른 문장은 엔트리 15(아래 12.21 절 (a)).
- `REVIEW_IMPACT` 상수의 표면 코드(`Review the impact (S-09)`)는 다른 표면(agreement·official·understanding)이 계속 쓴다(엔트리 16). — 12.7이 S-07·S-08에서 `Msg::ReviewImpact`로 바꿨다; 상수는 impact·official에 남는다(엔트리 16). S-02에는 코드 없는 새 카탈로그 키 `ReviewImpact`를 쓴다. `SCOPE_LINK` 상수는 S-02가 더는 쓰지 않아 지웠다(`ScopeObjectionLink` 키가 대신한다).
- 자료 원문 detail-disclosure의 열 때 재확인은 엔트리 15가 같은 `DetailDisclosure`에 더한다. 자료 기록(`MaterialRecord`)·자료 폼은 이전 세대 그대로다. — 해소(12.15): 자료 본문은 열 때마다 다시 읽는 `Open material` 토글(USER-DECISION 10)이고 `Version history`만 `DetailDisclosure`다. 자료 기록은 source-record, 자료 폼은 폼 규약 위로 옮겨졌다.
- `TopicFrame`(`routes.rs`)의 `experience-check` 범위 편입은 엔트리 9가 비공개 AI 절을 뺀 뒤. 근거와 주장 요약의 영역 맞춤(절 구분 코드가 생긴 뒤)은 epic-locale-completion. — 편입 해소(12.9): `TopicFrame`·`TopicScope`·`FrameTopic`이 `SCOPE`에 `Both`로 들어갔다.
- 이해와 입장·결정의 "제자리 근거 공개"를 여는 JS(`section_scroll::reveal_fragment_in_relied_evidence`)는 문서 하나에 `hashchange` 처리기 하나를 한 번 묶는다. 영역 화면이 늘어 같은 일을 하게 되면 Rust 쪽 신호로 옮길 만하다.

## Deferred from: epic-experience-conformance 12.8 form conventions (2026-11-13)

- S-02의 나머지 작성 폼(`Review claim`·이의 세 가지·`Revise purpose`·`Propose invariant`·`Revise invariant`·`Relate claims`)은 엔트리 21이 `form.rs`·`SelectControl`·`ChoiceGroup` 위로 옮긴다. 그때 `submission_failure`(`workbench.rs`)의 `"not found"` 비교와 `CITATIONS_HELP`의 "(S-11)"(Review claim 폼에 남음)도 카탈로그로 옮기며 없앤다. — 해소(12.21): 여덟 폼이 폼 규약 위로 옮겨졌고(`review_form`·`objection_forms`·`topic_forms`·`relation_form`), `submission_failure`는 코드로 판정하며 `CITATIONS_HELP`(“(S-11)” 포함) 상수는 지워졌다(카탈로그 `ClaimCitationsHelp`).
- `command.rs`의 `failure`(`"not found"` 비교)는 그 함수를 쓰는 표면 엔트리(17·18)와 epic-locale-completion이 맡는다. 주장 작성 폼은 `form::classify`가 코드(`topic_read_refusal`)를 먼저 본다.
- `Controller`/`Recovery`(산출물·고객 중계)는 결과 불명에서 폼을 숨기고 별도 확인 버튼을 둔다. 주장 작성 폼은 폼을 열어 둔 채 같은 입력의 제출로 확인한다(`Retry::resubmit`). 엔트리 17·18이 `form.rs`로 옮길 때 하나로 맞춘다. — 해소(12.17, 산출물): 산출물 세 폼은 공용 폼 규약(`artifact_forms.rs`)으로 옮겨 결과 불명에서 폼을 연 채 같은 제출로 확인하고, 전달 내보내기·전달 기록의 `Recovery`도 없어졌다(실행 영역의 같은 `Export bundle`, 행 폼의 같은 `Record delivery`). 고객 중계(엔트리 18)만 남는다. — 해소(12.18, 고객 중계): S-11 폼 아홉과 S-12 폼 셋은 공용 폼 규약(`client_relay_forms.rs`·`settings_forms.rs`)으로 옮겨 결과 불명에서 폼을 연 채 같은 제출로 확인한다(`… again to confirm` 복구와 `hide_forms`는 없어졌고, 한 기록의 다른 폼은 인접 이유 `Confirm the earlier request on this record first.`와 함께 열리지 않는다). `command::Controller`는 자료의 가져오기 다시(`online_material.rs`)에만 남는다.
- 확인 조건만 조건부 필드로 둔 선택(검토 결과·근거는 모든 상태에서 보임)의 재검토는 엔트리 14 내부 사용 관찰에서 한다.
- `WorkbenchError::NotFound`는 `submit_workbench`에서 접근할 수 없는 사안과 접근할 수 없는 인용 자료·관계 대상을 모두 뜻한다(AD-8: 서로 구별되지 않음). `workbench_failure`의 코드 거절 매핑 때문에 주장 작성 폼은 인용한 자료나 관계 대상을 읽을 수 없게 된 경우에도 "Topic unavailable"이라고 말한다. 둘을 가르려면 application 계층의 오류 변경이 필요하다 — 담당: epic-locale-completion(거절 코드 전달; application `WorkbenchError` 변형과 `MessageCodeWire` 변형 하나). 12.21은 하지 않았다(USER-DECISION 17): 둘을 가르려면 application 오류 변형과 그것을 실어 나를 wire 거절 코드가 필요하고, 서버가 만드는 거절의 코드 전달은 epic Boundaries와 E6에 따라 epic-locale-completion의 일이다. 12.21의 여덟 폼은 이 경로(검토·해결 근거와 제기 대상 자료의 공유 종료, 관계 대상이 읽기에서 사라짐)를 `Topic unavailable`·입력 그대로·프레임 유지(사안 읽기는 정상이라 초안을 비우지 않음)로 다룬다. 배경: `story-form-conventions-plan.md` Review Triage Log G1, `story-s02-forms-plan.md` Matrix "인용 자료·관계 대상 접근 불가" 행.

## Deferred from: epic-experience-conformance 12.21 S-02 forms (2026-11-13)

- (a) 12.6 절·12.8 첫 줄의 `submission_failure` `"not found"` 비교는 해소됐다(코드 판정). 자료 폼(`Register material`·`Register new version`·`Withdraw material`·`Report original location unavailable`)의 다른 문장(“Outcome unknown: the workbench…”, `Committing…`, `Committed.`)과 자료 폼 상태의 프레임 소유는 엔트리 15. — 해소(12.15): 다섯 자료 폼(온라인 포함)이 폼 규약 위로 옮겨졌고 상태는 프레임 `MaterialForms`가 가진다.
- (b) 12.8 첫 줄의 `CITATIONS_HELP` "(S-11)"은 해소됐다(상수 삭제). 같은 줄의 "S-02의 나머지 작성 폼 → 엔트리 21"도 해소 표시했다.
- (c) 검토에서 확인 조건은 `Conditional assumption`일 때만 그려져, 조건부 가정이 아닌 상태로 검토하며 확인 조건을 붙이는 길이 없어졌다(USER-DECISION 5). 엔트리 14 내부 사용 관찰에서 재검토한다.
- (d) 같은 이름의 여는 버튼이 기록마다 있다(“Review this claim”, “Raise an objection”, “Maintain this objection”, “Resolve this objection”, “Revise this invariant”). 기록 안에서는 구분되나 보조기술의 전역 버튼 목록에서는 같은 이름이다. 엔트리 12 게이트의 보조기술 점검에서 재검토한다.
  - **12.12 result:** the gate inventories repeated action names and their nearest named-region/description context in `experience-report.{json,md}`. This remains report-only under default 6; whether a `none` context should block is a user decision after entry 14 observation. Browser-derived counts are not available from static-only implementation verification.
- (e) 저장된 기록에 기대는 규칙(자료 공개 범위, if 전제, 주장의 이전 확인 조건, 중복 관계, 이미 유지한 입장)은 클라이언트에서 미리 판정하지 않는다(USER-DECISION 4). 서버 거절이 `SERVER_FIELD_ERRORS` 한 표로 필드에 이어진다.
- (f) 프레임 저장소(`WorkbenchForms`)의 항목은 사라진 대상(삭제된 반론, 끝난 해결)의 것도 사안을 떠나거나 코드 거절될 때까지 남는다(작은 값, 그려지지 않음). 정리가 필요해지면 엔트리 19.
- (g) 12.8 절의 `WorkbenchError::NotFound` 줄(사안 접근 불가와 인용 자료·관계 대상 접근 불가가 같은 `Topic unavailable`)은 12.21이 하지 않았다. 담당을 "엔트리 21"에서 "epic-locale-completion(거절 코드 전달; application `WorkbenchError` 변형과 `MessageCodeWire` 변형 하나)"으로 바꾸고 이유와 12.21의 처리(입력 그대로·프레임 유지)를 그 줄에 적었다.

## Deferred from: epic-experience-conformance 12.15 S-05 materials screen (2026-11-13)

- (a) 12.6 절의 "자료 원문 detail-disclosure의 열 때 재확인"과 12.21 절 (a)의 자료 폼 줄은 해소됐다(위 줄에 표시).
- (b) permission-panel의 수신자별 표시(내가 공유한 사람 이름): `OwnShareWire`/`SharingContentWire`에 자료 id가 없어 자료에 이을 수 없고 wire·application 변경과 서버 접근 시험이 필요하다. 사용자 결정(2026-11-13 (b))으로 미뤘다 — 경계 예외 승인 뒤 다시 계획한다. 지금 패널은 열 수 있는 사람·근거와 AI 맥락의 효과·공유 경로(S-04 미리보기에서 받는 사람 확인)만 보인다.
- (c) 자료 기록 하나에 행동 버튼이 다섯까지(`Open material`·여는 버튼 셋·`Share`)라 `[budget] topic-evidence`의 행동 수가 늘 수 있다(보고만). 엔트리 14 관찰 뒤 행동 묶음을 다시 본다.
- (d) 온라인 자료의 "가져올 부분 선택"은 epic-connector-inputs(:392 그대로).
- (e) `command.rs`의 `Recovery`는 가져오기 다시에서 더는 쓰지 않으나 산출물·고객 중계가 쓴다(엔트리 17·18). 자료 쪽 `Retry importing the online material` 확인은 이제 공용 컨트롤(`ActionControl`·`FeedbackMessage`)이 그린다. — 12.17 뒤로 산출물은 쓰지 않는다(고객 중계만 남음). — 12.18 뒤로 고객 중계도 쓰지 않는다.
- (f) 파일 선택을 취소하면(빈 선택) 고른 파일만 비워진다(제출하면 파일 필요 오류가 난다). 브라우저가 거절한 선택(확장자·서명·UTF-8·빈 파일)은 그 자리에서 파일 필드의 오류로 보인다.
- (g) 필드 이름·서버 토큰 상수(`MATERIAL_TITLE`·`CHANNEL_PDF`·`OFFLINE_KIND_RECORD` …)와 서버 본문 표지 해석(`image_interpretation`·`offline_blocks`)은 `experience-check`의 T3 때문에 범위 밖 `workbench.rs`에 남고, 원본 업로드(`upload.rs`)는 전송만이라 범위 밖이다. 엔트리 19가 범위를 모든 제품 모듈로 바꿀 때 함께 옮긴다. — 해소(12.19): 비표시 상수·표지는 `machine_text.rs`로 옮기고 업로드를 포함한 제품 모듈 트리 전체를 검사한다.
- (h) 새 버전 폼의 파일 컨트롤 세대는 자료 버전에서 정한다(`VersionSpec::initial`): 확정된 개정을 담은 읽기가 적용되면 컨트롤이 비워지고, 그 사이 폼을 다시 열면 이전 파일 이름이 잠깐 보일 수 있다(초안은 비어 있음).
- (i) 가져오기 다시의 확인·결과 줄은 쪽에 하나(`ImportFeedback`)라 어느 자료의 것인지 이름으로 말하지 않는다(요청이 하나뿐이라 모호하지 않다). 자료마다 따로 보이려면 `Controller`를 자료별로 바꿔야 한다(엔트리 17·18 이후).

## Deferred from: epic-experience-conformance 12.7 alignment and consensus (2026-11-14)

- (a) 이해·합의 서버 함수(`read_topic_understanding_reflected`·`read_topic_agreement_reflected`)는 거절을 코드 없는 메시지 `"not found"`로 한다(STOP S2 (b), 서버 시험 `crates/server/tests/*_access.rs`가 그 메시지를 단언해 바꾸지 않았다). 프레임이 이 읽기의 거절을 알아보도록 `topic_frame::panel_read_refused`가 코드를 먼저 보고 그다음 그 메시지를 거절로 읽는다(이 크레이트에서 패널 읽기의 문자열 비교는 이 한 곳). 서버 함수가 코드 거절(`refusal::refused`)을 돌려주도록 바꾸면(서버 시험 기대값 포함) 비교가 사라진다 — epic-locale-completion 또는 엔트리 17·18. 폼 제출의 `"not found"`는 `command::failure` 한 곳에 있다. — 12.17·12.18 뒤에도 열린 채: 산출물·전달, 고객 중계·고객 중계 요약·공유 정책 읽기의 서버 함수도 맨 `not found`로 거절하고(서버 함수 변경 금지), 같은 `panel_read_refused` 한 곳이 판정한다 — epic-locale-completion.
- (b) `official.rs`의 `OfficialContent`(개요·근거와 주장·결정의 공식 보기, `section#decision` 밖)는 12.6·12.7 범위 밖으로 남았다 — 엔트리 12가 범위를 전체로 바꾸기 전에 소유 엔트리가 필요하다(제안: 17 또는 19). `official.rs`와 `impact.rs`는 각자 `premises_line`·`chain_line`을 가진다(12.7이 `agreement.rs`에서 옮겼다). — 해소(12.19, S1(a)): 공식 보기와 재논의 문장 함수를 카탈로그·DESIGN·공용 컨트롤로 옮긴다. 읽기 소유·live update·기존 id는 그대로다.
  - **12.12 confirmation:** the whole-surface gate includes OfficialContent without exclusions; 12.19 remains its migration owner and its full-product `experience-check` scope/rules are unchanged.
- (c) `ReconsiderationPanel`·`NoChangeOutcome`의 결과 불명 요청과 `WordingClarifications`의 요청 상태는 여전히 결정 패널 컴포넌트가 소유해 영역 이동에 사라진다 — 엔트리 16·9가 옮길 때 프레임으로(12.7은 두 컴포넌트의 마크업·상태 기계를 바꾸지 않았다).
- (d) 구성원 표의 입장 칸은 합의 읽기 행의 핸들과 이해 읽기 `StanceWire.member`의 핸들을 맞춰 채운다(STOP S1 (b): wire에 구성원 키가 없다). 핸들이 같은 두 구성원이 생기면(핸들은 작업 공간 안에서 고유하다고 가정한다) 구성원 키가 필요해지고, 그때는 wire 변경으로 다시 계획한다.
- (e) 결정 화면의 근거 공개는 현재 문구의 전제까지만 "판단이 기대는 근거"로 가른다(전제 먼저, 나머지는 `other-evidence` 하위 공개). 주장 하나가 기대는 근거별 요약은 epic-locale-completion 이후 요약 구조가 생기면. 전제가 없거나 결정이 없는 결정 화면의 요약은 `Evidence on this topic ({n})`이고 이해 화면은 `Evidence and claims this relies on ({n})` 그대로다.
- (f) `REVIEW_IMPACT` 상수(표면 코드 `Review the impact (S-09)`)는 impact·official에 남는다(엔트리 16); S-07·S-08은 `Msg::ReviewImpact`("Review the impact")를 쓴다. — 해소(12.19): 상수를 삭제하고 공식 보기에서 `Msg::ReviewImpact`를 쓴다.
- (g) S-08 표명 폼의 `Reason visibility`는 permission-panel 없이 선택만 있다(티켓은 S-07만; USER-DECISION 8). 문구의 `Conditions`·`Uncertainty`는 계획의 `dl` 대신 이전 세대 그대로 `h4`+`p`로 남겼다(e2e 구조 선택자 보존).

## Deferred from: epic-experience-conformance 12.9 assistance panel and sharing preview (2026-11-14)

- (a) 12.6 절의 "네 영역 모두의 비공개 AI 절·공유 작업 공간"은 해소됐다(패널은 닫힌 채 시작, 미리보기는 열 때만). "받은 전문가 요청 → 엔트리 9"는 STOP S1 (b)로 엔트리 22.
- (b) 12.6 절의 `TopicFrame` `experience-check` 범위 편입은 해소됐다(`routes.rs` items `TopicFrame`·`TopicScope`·`FrameTopic`).
- (c) 패널 안의 전문가 요청(작성기·보낸 목록)·답 재사용(전문가), 폭과 깊이 점검·핵심 질문 제안, 개요의 받은 전문가 요청, 결정 화면의 AI 문구 제안(`WordingClarifications`, 12.7 남김 (c)의 요청 상태 프레임 소유 포함)은 엔트리 22 — 그때까지 이전 세대 마크업이고, 패널의 22 자리는 경험 바닥 예외다(새 스펙은 열린 패널의 바닥에서 `[data-component="expert-request-composer"]`·`[data-component="sent-expert-requests"]`·`[data-component="breadth-depth-check"]`·`#breadth-depth-opener` 영역을 `exclude`). 22 파일 중 `wording_clarification.rs`의 `stale_lines` 한 호출(`Text::english().get(ai_output::stale_reason_label(..))`)과 그 시험의 `Legacy` 클래스만 이 엔트리가 바꿨다.
- (d) AI 작업 진행 단계 표시(EXPERIENCE :196)는 epic-facilitation-initiative(지금 `Working…`만).
- (e) 한도 안내의 "설정 경로"는 문장뿐이다(`BudgetNote`) — S-12에 질문 예산 정책 화면이 생기면(엔트리 18) 링크. — 12.18 뒤에도 열린 채: S-12에 질문 예산 정책 행은 없다(STOP S2 (b), `ai_question_limit` 읽기 없음; 12.18 절 (b)).
- (f) 패널 열림 상태는 페이지 로드마다 닫힌다 — 기억이 필요하면 작업 모드(엔트리 10)의 쿠키 방식과 함께 결정.
- (g) 선택된 이의 줄의 UUID는 해소됐다(STOP S2 (b)): `Selected objection: objection {n} on “{claim excerpt}”`, 읽기에 그 이의가 없으면 `Selected objection`만.
- (h) AD-8: 이 엔트리가 새로 그리는 S-03·S-04 기록 id는 모두 `record_anchor`(`qa-`·`insight-`·`summary-`·`own-share-` + 끝 12자리)이지만, 작업 공간 기록(주장·이의·불변식 `claim-{uuid}`·`objection-{uuid}`·`invariant-{uuid}`, 12.15 자료 `material-{uuid}`·`share-material-{uuid}`)과 그것을 가리키는 일부 관점이 빠짐 링크(`href="#claim-{uuid}"` 등 — 이 엔트리는 `ai_output`으로 옮기기만 함)는 전체 UUID를 DOM에 둔다(12.6·12.15 그대로, `onlyIds` 허용 목록이 그 사안 기록을 허용). 모든 기록을 앵커로 바꾸는 일은 엔트리 13(refactor sweep) 후보 — `Landing::marker`의 작업 공간 팔도 함께. **해소(엔트리 13 R4, 2026-11-21):** 작업 공간 기록(주장·이의·불변식·관계·자료)의 모든 DOM 이름·href·선택지 값이 `record_anchor`(접두사 + 끝 12자리)이고, `Landing::marker`는 `element_id`로 합쳐졌으며, e2e 허용 목록은 사안 id와 원본 내려받기 주소만 남는다.
- (i) `ReuseAnswers`·`ExpertAnswerReuse`는 키 달린 한 항목 목록(`for key in [..]`)에 그려 입력이 바뀌면 다시 마운트된다(12.7 N1과 같은 이유: 단일 노드의 `key`는 다시 마운트하지 않는다). 22의 `ExpertAnswerReuse`는 호출 자리만 바뀌었다.

## Deferred from: epic-experience-conformance 12.22 expert requests, checks and wording suggestions (2026-11-14)

- (a) 해소: 12.7 절 (c)의 `WordingClarifications` 요청 상태(프레임 `SuggestionState`로 옮겼다; `ReconsiderationPanel`·`NoChangeOutcome`은 엔트리 16), 12.9 절 (a)의 "받은 전문가 요청 → 엔트리 22"와 (c)(전문가 요청·답 재사용·폭과 깊이·핵심 질문 제안·개요의 받은 요청·문구 제안), 12.9의 패널 22 자리 경험 바닥 예외(`assistantLegacyParts`와 그 `exclude`는 지웠다).
- (a2) AI 작업 진행 단계 표시(EXPERIENCE :196 — 폭과 깊이 점검·문구 제안·전문가 요청 보내기)는 epic-facilitation-initiative다. 지금은 busy 문장(`Checking breadth and depth…`·`Requesting an AI suggestion…`·`Sending…`)뿐이다.
- (b) 서버 문장 비교는 범위 밖 파일의 상수로 남는다(T3): `expert_request.rs`의 `INELIGIBLE_RECIPIENT`·`NO_LONGER_OPEN`·`NO_ANSWER_TO_WITHDRAW`, `routes.rs`의 `PROPOSALS_OUT_OF_DATE`·`PROPOSALS_GONE`·`STATE_CONFLICT`, `wording_clarification.rs`의 `REQUEST_CONFLICT`·`BUDGET_EXHAUSTED`·`REQUEST_DENIED`·`AI_UNAVAILABLE`·`NOT_RELATED`·`NO_WORDING`; 뷰의 거절 문장 표(`request_refusal`·`answer_refusal`·`review_refusal`·`clarification_failure`)와 `ExpertRequestSpec::server_field`가 그 상수로 비교한다(12.21 `SERVER_FIELD_ERRORS`와 같은 등급) — epic-locale-completion이 서버 문장 전체를 코드화한다.
- (c) STOP S2 (a), 사용자 결정: 받은 전문가 요청은 개요의 지금 자리에 남고 폼 규약만 적용한다(이동 예정 아님). 그래서 `[budget] topic-overview`에 계속 들고 이번 변경으로 폼 둘(숨김 영역)이 요청마다 더 있다(보고만, 판정 없음).
- (d) STOP S1 (b), 사용자 결정: AI 문구 제안은 입력 필드가 없는 단일 행동이라 "두 필드가 틀린 제출" 일괄 검증은 적용되지 않는다 — 일괄 검증 증거는 전문가 요청·답·폭과 깊이·핵심 질문 검토 폼에서 오고, 문구 제안은 결과 불명 보존·같은 command 한 번 확정·영역 이동 유지·착지로 확인한다.
- (e) 작성기의 후보 목록은 열 때마다 읽는다(캐시하지 않음 — 지금 의미). 받는 사람이 자격을 잃으면(서버 거절) 그 사람을 지우고 후보를 다시 읽는다.
- (f) S-01 홈 attention의 `Open your request`는 사안을 열지만 패널은 마운트 규칙(12.9)대로 닫혀 있어 그 기록은 패널을 열어야 보인다 — 깊은 링크가 패널을 여는 규칙은 12.9 (f)(패널 열림 기억)과 함께 결정한다. 개요의 attention 링크는 패널을 열고 그 질문 줄에 포커스를 둔다.
- (g) STOP S3 (a), 사용자 결정: 이 엔트리가 엔트리 20(attention-list)의 표면 `attention.rs` `link_href` 한 함수를 건드려 서버 앵커 `incoming-expert-question-{uuid}`·`sent-expert-question-{uuid}`를 `topic_links::record_link_anchor`로 `record_anchor` 앵커(`incoming-request-…`·`sent-request-…`)로 바꿔 그린다. 엔트리 20은 이 바꾸기와 시험 `an_attention_link_reaches_the_expert_record_drawn_for_the_same_request`를 유지하고, 서버 앵커가 코드화되면(epic-locale-completion) 이 바꾸기를 지운다. 다른 기록 앵커(`claim-{uuid}` 등)는 12.9 (h) 그대로.
- (h) 확정된 답·"답할 수 없음"·지금 보내기·철회의 응답 항목은 목록에 바로 반영하지 않고(옛 `apply_update`) 읽기를 다시 시작해 반영한다(`ExpertState.revision`); 착지는 그 읽기가 응답을 담은 뒤에 간다. 같은 주제 버전에서 핵심 질문 검토를 다시 확정하면 `Landing::KeyQuestionsAdopted`는 화면에 이미 있는 줄에 곧바로 착지한다(`past`보다 새로운 버전을 기다리지 않음).
- (i) 핵심 질문 검토의 "하나도 안 넣음" 오류는 첫 제안의 그룹(`ChoiceGroup`)에 붙는다(제안마다 그룹이라 전체를 묶는 그룹이 없다): 첫 포함 상자가 포커스를 받고 그 그룹의 설명이 오류 문장이다.
- (j) 철회(보낸 요청·받은 답)의 포커스는 `Landing::{SentWithdrawn, IncomingWithdrawn}`로 그 철회를 보여 주는 읽기를 기다린다(프레임 소유 `ExpertState.sent_landing`·`incoming_landing`, 화면을 떠나면 끝남). 결과 불명인 "지금 보내기"는 요청이 읽기로 보류가 된 뒤에도 같은 command로 확인할 수 있고, 다른 행동은 보내지 않고 `FormUnconfirmedEdited`로 알린다. 보낸 뒤 결과 불명인 요청의 받는 사람은 후보에서 빠져도(`ExpertState.known`) 같은 요청 그대로 확인할 수 있다 — 후보 목록 자체는 지금 보낼 수 있는 사람만 내놓는 서버 읽기 그대로다.

## Deferred from: epic-experience-conformance 12.11 S-06 concepts and relations (2026-11-14)

- (a) STOP S1 결과: S-06 읽기(`LinkedTargetWire`·`CorrectionClaimWire`·`ConceptSourceWire`)에는 주장 id·자료 id가 없어 연결된 주장은 S-06 읽기 값으로 그린 claim-record 축약형(`LinkedClaim`)이고 연결된 주장·자료로의 이동·착지는 영역 단위(근거와 주장)다 — 사용자 결정 2026-11-14 (b), 객체 단위 이동이 필요해지면 경계 예외 승인 뒤 다시 계획. 위 7.6 리뷰 절의 연결 이동 줄과 7.7 리뷰 절의 S-02 이동 줄은 그대로 열려 있다.
- (b) 관계의 정정·철회는 S-09 행을 만들지 않는다(도메인) — 관계에서 "변경 영향"으로는 끝 의미의 정정 영향으로만 간다.
- (c) `[budget] topic-concepts`: 기록마다 여는 버튼이 하나에서 셋(정정·철회, 의미의 더하기·정정)으로 늘어 행동 수·탭 정지가 늘 수 있다(보고만). 엔트리 14 관찰 뒤 재검토한다.
- (d) 7.5 리뷰 절의 S-06 읽기 무제한(모든 과거 버전 본문, 상한·페이지 없음)은 그대로다 — 프레임 읽기를 개념 화면 첫 방문 뒤에만 시작해 다른 네 화면의 비용을 막는다(USER-DECISION 2).
- (e) 해소: 12.3 절의 `concept.rs:979`(`"not found"` 비교), 12.5 절의 `concept.rs:996`(거절 전 본문 링크)과 개념 화면 `← Topic`은 프레임 거절과 nav로 없어졌다(위 줄에 표시).
- (f) 연결 번호는 한 읽기의 번호라 숨은 연결이 보이게 되면 행 저장소(`ConceptForms`, 번호 키)의 번호가 다른 연결을 가리킬 수 있다 — 고정된 `link_snapshot`이 서버 충돌로 막는다(지금 의미).

## Deferred from: epic-experience-conformance 12.16 S-09 impact review (2026-11-15)

- (a) STOP S2 결과(사용자 결정 2026-11-14 (b)): 영향 읽기(`ImpactReviewWire`)에는 권한 밖 항목 수가 없다 — "모든 구성원이 같은 행"이고 보이지 않는 원인은 `Unverified`로만 온다. 요약·행의 권한 밖 개수는 프레임 작업 공간 읽기의 주장별 `ClaimWire.inaccessible_evidence_count`와 `Unverified` 원인 수에서 온다. `Unverified`를 만드는 e2e fixture가 없어 그 경로(요약 줄)는 SSR 시험으로만 지킨다; 서버가 숨은 영향 수를 주게 하려면 경계 예외 승인 뒤 다시 계획한다.
- (b) 해소(12.20): 영향 영역의 할 일은 이제 서버 attention 항목(프레임 attention 읽기 중 영향 영역에 닿는 것)이고 `impact_review::actions_of`는 없어졌다 — attention-list 공용 표현이 세 표면의 목록을 맞춘다(새 12.20 절 (a)).
- (c) `[budget] topic-impact`: 행이 많은 사안에서 기본 보기 길이가 예산을 넘을 수 있다(보고만). 행을 접는 것은 E2(상세 경로·존재)를 지키는 방식으로 엔트리 14 관찰 뒤 재검토한다(USER-DECISION 8은 행을 펼친 채 둔다).
- (d) `reconsideration.rs`의 `not_current_line`·`closed_line`·`no_change_line`과 `official.rs`(공식 뷰)의 `Open decision and consensus (S-08)`·`impact::REVIEW_IMPACT`는 범위 밖으로 남는다(12.7 절 (b)의 소유 지정과 함께). — 해소(12.19): 공식 보기·재논의 문장을 카탈로그로 옮기고 표면 코드 없는 링크를 쓴다.
- (e) 클라이언트 진술·응답 블록의 문장(`client_relay::{statement_label, channel_text, target_text, outcome_label}`)과 생성 초안 문장(`artifacts::{impact_part_text, impact_cause_text}`)은 엔트리 18·17이 카탈로그로 옮긴다. — 생성 초안 문장 해소(12.17): `GeneratedDraftList`의 영향 부분·원인 줄은 카탈로그 키 `Msg::AffectedPart`·`Msg::ImpactCause`(영어 그대로)이고 `Open the artifact draft`는 `InAppLink`(프레임 안 라우터 이동)다. 클라이언트 진술·응답 문장은 엔트리 18로 남는다. — 클라이언트 진술·응답 문장 해소(12.18): 네 함수는 `client_relay_area.rs`로 옮겨 `Msg`를 돌려주고(영어 그대로, 한국어 있음), S-09 블록의 링크(`Open statement {n}`·`Open the client statement`·`Open the client response`)는 `InAppLink`(프레임 안 라우터 이동)이며, S-02 공식 뷰의 고객 검토 줄(`client_review_status`) 문장도 카탈로그다(마크업·id 그대로).
- (f) 개요의 영역별 상태에 영향 줄이 없다(UX-3은 주 흐름 셋만 정함) — 필요하면 별도 결정.
- (g) `Unverified` 원인 문장 `The topic context changed at Topic v{n}.`은 서버 문장이다(epic-locale-completion).
- (h) 해소: 12.3 절의 `execution.rs:768`·`impact.rs:457`(`"not found"` 비교)은 프레임 거절(`panel_read_refused`)로 없어졌고(위 줄에 표시), 12.22 절 (a)의 "`ReconsiderationPanel`·`NoChangeOutcome`은 엔트리 16"은 재논의 확인이 프레임 `ImpactForms.no_change`(결정 영역의 `NoChangeDisclosure`)로 옮겨 해소됐다. S-09·실행·재논의 폼의 `Controller`/`Recovery`(위 6.10 sweep 절의 execution `OutcomeSlot`·reconsideration no-change settle)는 공용 폼 규약으로 옮겨 없어졌다.
- (i) AD-8 결정(리뷰 Q4, 2026-11-15): 영향 행의 영향받은 주장 `Open claim`(`…/evidence#claim-{uuid}`)과 원인 자료 링크(`…/evidence#material-{uuid}`, `Msg::OpenSourceInWorkbench`)의 href는 주장·자료의 전체 UUID를 담는다. 도착지 앵커(근거와 주장 영역의 `claim-{uuid}`·`material-{uuid}`)가 아직 전체 UUID이기 때문이다(12.9 절 (h)·12.15와 같은 상태; 번호·`record_anchor` 기반 앵커로 바꾸는 것은 엔트리 13 후보). 이 엔트리는 그 밖의 새 UUID를 DOM에 두지 않으며(새 착지 id는 번호 기반), e2e의 UUID 허용 목록은 그 두 종류의 href(해당 주장·해당 원인 자료)와 사안 id로만 한정한다. 앵커가 바뀌면 이 href와 허용 목록을 함께 바꾼다. — 12.18: 고객 중계 화면의 팀 해석 `Open claim` href도 같은 등급(`claim-{uuid}` 앵커)이다. 그 밖의 S-11 id는 번호 기반이고, 고객 응답 근거 자료 선택지 값은 자료 id 대신 `record_anchor` 가명(`…-v{n}`)이다. **해소(엔트리 13 R4, S1 (a), 2026-11-21):** 도착지 앵커가 `record_anchor`로 바뀌어 영향 행의 `Open claim`·원인 자료 href가 `…/evidence#claim-{12hex}`·`#material-{12hex}`이고 e2e 허용(`impact-area`·`attention-surfaces`)은 사라졌다.

## Deferred from: epic-experience-conformance 12.20 attention-list (2026-11-15)

- (a) STOP S1 (a) 사용자 결정의 결과: S-09 할 일은 프레임 attention 읽기 중 영향 영역에 닿는 서버 attention 항목(같은 `AttentionItem`)이라 그 문장은 서버 영어다(엔트리 19·epic-locale-completion). 재논의 항목의 링크는 12.16의 `#decision-reconsideration`이 아니라 결정 영역 경로(`/topics/{t}/decision`, 조각 없음)로 간다 — `impact-area.spec.ts`의 그 착지 단언은 결정 영역 진입(경로·빈 해시·진입점 포커스)으로 바뀌었다. 서버 앵커가 바뀌면 같은 `attention::link_href`가 따라간다. 12.16의 할 일 계산(`actions_of`)과 그 키 넷(`ImpactActionsHeading`·`ActionConfirmNoChange`·`ActionJudgeExecution`·`ActionJudgeObjection`)은 이 엔트리가 지웠다(12.16 절 (b) 해소; `ActionRecheck`·`ImpactNoActions`는 영향 행·빈 상태가 계속 쓴다). — 부분 해소(12.19): 서버 링크 문장의 괄호 표면 코드만 지운다. 서버 영어·앵커·순서·읽음 규칙은 그대로다.
- (b) 홈의 `unauthenticated` 숨김 문자열 비교(`attention::UNAUTHENTICATED_MESSAGE`)는 남는다(12.3 목록).
- (c) `ClientRelay`·`Artifacts`·`Handoff` 링크는 문서 경로 그대로다 — 엔트리 18·17이 그 화면을 영역으로 옮길 때 `attention::link_href`의 그 줄만 바꾼다. — `Artifacts`·`Handoff` 해소(12.17): `link_href` 값 그대로(`artifacts_href(t)#…`·`handoff_href(t)#…`), 화면이 프레임 안이라 `InAppLink`가 라우터 이동이다. `ClientRelay`는 엔트리 18로 남는다. — `ClientRelay` 해소(12.18): `link_href` 값 그대로, 화면이 프레임 안이라 항목 링크(`InAppLink`)가 라우터 이동이다; 알림 설정 링크(`/topics/{scope}/sharing-settings#notification-settings-heading`)도 값 그대로 `InAppLink`가 됐다.
- (d) 홈 attention은 프레임 밖 화면 소유(`attention::use_home_attention`·홈의 `AttentionMarks`)라 홈을 떠나면 읽음 표시 응답은 버려진다(다음 홈 읽기가 확인한다).
- (e) `[budget] topic-impact`: 영향 영역에 닿는 attention 항목이 많으면 버튼·길이가 늘 수 있다(보고만).
- (f) AD-8: attention 링크 중 근거 기록 앵커(`claim-{uuid}` 등 서버 앵커)는 전체 UUID를 href에 담는다 — 도착지 앵커가 아직 UUID라서이며(12.9 (h)·12.16 (i)과 같은 상태, 엔트리 13 후보), e2e UUID 검사는 그 정확한 주소만 면제한다(`onlyTopicAndLinks`는 support로 옮겨 두 스펙이 함께 쓴다). 전문가 요청 앵커는 12.22 (g)대로 `record_anchor`로 바꿔 그린다. **해소(엔트리 13 R4, S1 (a), 2026-11-21):** 서버 앵커 `claim-{uuid}`(wire 그대로)는 web의 `topic_links::record_link_anchor`가 `claim-{12hex}`로 바꿔 그린다. e2e는 면제 없이 가명 href와 심은 UUID 양성 대조로 확인한다.
- (g) 홈의 첫 읽기 전 줄(`Loading attention items…`)은 역할 없는 `p`로 남고(기존 단언), 사안 부분(개요 목록·영향 영역)은 `role=status`로 말한다.

## Deferred from: epic-experience-conformance 12.17 S-10 artifact panel and handoff (2026-11-15)

- (a) STOP S1 사용자 결정 (b)(2026-11-14)의 한계: S-10 초안·전달 묶음에 "일부 관점이 빠짐"(EXPERIENCE :195) 표시가 없다. `ArtifactsWire`·`ArtifactDraftWire`·`HandoffPreviewWire`에 그 정보(빠진 기록 종류·개수)가 없고, 초안은 "모든 구성원이 볼 수 있는 것만으로" 만든다는 범위 문장만 있다. 보이려면 wire·application 경계 예외 승인 뒤 다시 계획한다(그때 초안 기록 맨 위와 미리보기 첫머리에 12.9 `partial-perspective` 표현).
- (b) 표시 폼의 차단(`Only related members can mark an artifact version as official.`)은 프레임 합의 읽기의 `viewer_related`에 기댄다. 합의 읽기가 아직 없거나 실패한 동안은 차단 이유 없이 열리고 서버가 판정한다(USER-DECISION 9).
- (c) 전달 기록 창은 최근 20개(위 7.11 절의 `shown_exports`) 그대로다. 요약의 전달 줄(전달 미기록·전달 뒤 바뀜)도 그 창 안만 센다(`records_total`은 전체 수). 창 밖 행의 결과 불명 전달 기록은 기록 절 끝에 그 번호의 폼으로 남는다.
- (d) `[budget] topic-artifacts`: 초안이 많은 사안에서 기본 보기 길이가 예산을 넘을 수 있다(보고만). 대체된 초안을 접는 것은 E2를 지키는 방식으로 엔트리 14 관찰 뒤 재검토한다.
- (e) 서버 attention 링크 문장의 `(S-10)`(`Open the draft (S-10)`·`Record the delivery (S-10)`·`Open the delivery record (S-10)`)은 서버 문장이다(엔트리 19·epic-locale-completion).
- (f) 계보·원인·후보 제목·제외 이유·비교 문장은 서버 문장이다(영어 고정, epic-locale-completion).
- (g) 미리보기·내보내기 결과 도착 때 결과로 포커스를 옮기는 것은 이 엔트리가 새로 정한 규칙이다. EXPERIENCE 비동기 안내(:200 "포커스를 빼앗지 않음")와 맞추려 편집 중인 필드가 있으면 옮기지 않는다 — 엔트리 14 관찰 뒤 재검토한다.

## Deferred from: epic-experience-conformance 12.18 S-11 client relay and S-12 settings (2026-11-15)

- (a) STOP S1 사용자 결정 (b)(2026-11-15)의 한계: S-12는 사안 주소(`/topics/{id}/sharing-settings`)·프레임 안에 있고 nav 공간 묶음 `Settings`는 현재 사안이 열려 있을 때만 보인다. 구성원이 사안 없이 공유 기본값을 읽을 공간 수준 읽기가 없다(application `read_workspace_sharing_default`는 관리자 전용이고 web에 노출되지 않음). 홈에서 설정 진입은 attention 안내 문장(`Change them under Settings in any of your topics.`)뿐이다. 공간 수준 진입이 필요하면 경계 예외 승인 뒤 다시 계획한다.
- (b) STOP S2 사용자 결정 (b)(2026-11-15)의 한계: 질문 예산 정책 값(`ai_question_limit`, `app_state.rs`)은 S-12에 그리지 않는다(읽기 없음; EXPERIENCE permission-panel의 "S-12는 예산 정책 값/설정 상태를 보여주며"는 미충족). 12.9 절 (e)(`BudgetNote`의 설정 경로 링크)는 열린 채 남는다.
- (c) 전문가 초대·구성원/관련성·자동화 예산 설정(EXPERIENCE S-12의 나머지)은 web 명령이 없어 화면이 없다.
- (d) 정정 차단은 셸 신원 핸들(`SignedInWire.handle`)과 진술 기록자 핸들의 비교에 기대므로 셸 핸들이 없으면 차단하지 않고 서버가 판정한다(같은 문장).
- (e) 공유 정책·알림 설정은 live 알림 종류가 없어 다른 관리자·다른 기기의 변경은 `Read again`까지 보이지 않는다(이전과 같음).
- (f) 자료·입장 폼의 기본값 미리 고르기는 각자 정책을 읽는다(`material_forms.rs:1307`·`understanding_forms.rs:994`) — 설정 저장 뒤 이미 열린 폼의 미리 고름은 그 폼을 다시 열 때 바뀐다(이전 의미; 이미 고른 값은 바꾸지 않음).
- (g) `[budget] topic-client-relay`: 질문·진술이 많은 사안에서 기본 보기 길이가 예산을 넘을 수 있다(보고만). 기록을 더 접는 것은 E2(출처 구분·상세 경로)를 지키는 방식으로 엔트리 14 관찰 뒤 재검토한다.
- 해소 표시(위 줄에): 12.3 절(`client_relay.rs:1354`·`sharing_policy.rs`의 화면 비교), 12.5 절(`AreaHeading`·`fallback_area`, `client_relay.rs:1398`), 12.6 절(고객 중계 요약), 12.8·12.15 절(고객 중계의 `Controller`/`Recovery`), 12.16 절 (e)(고객 진술·응답 문장), 12.20 절 (c)(`ClientRelay` 링크). 12.7 절 (a)·12.9 절 (e)는 열린 채이고 12.18 메모를 달았다.


## Deferred from: epic-experience-conformance 12.19 residual cleanup (2026-11-19)

- 해소 범위: 12.3의 토큰 이름 재검토(`--ds-*` 유지), 12.5의 `.dark`·전역 2px 포커스, 12.7 (b)·12.16 (d)의 공식 보기/재논의 문장, 12.15 (g)의 비표시 상수와 검사 범위, 12.17 (e)·12.20 (a)·12.16/12.18 Never 경계가 남긴 서버 링크 표면 코드다. S2(a)의 domain 거절과 사본도 `Choose client statements recorded in this topic's client relay.`로 맞춘다. 제품 동작·wire·앵커·기존 UUID 허용 목록은 바꾸지 않는다.
- (a) 12.21 (f)의 `WorkbenchForms` 정리는 하지 않는다(관찰된 필요 없음; 엔트리 13 후보).
- (b) `machine_text.rs`의 서버 문장 비교 의미는 그대로다. 코드 전달 전환은 epic-locale-completion이다.
- (c) 서버 문장은 영어로 남고, 괄호 속 표면 코드만 지운다. 번역은 epic-locale-completion이다.
- (d) wire 시험 고정 값의 이전 라벨은 USER-DECISION 9대로 보존한다.
- (e) 내려받는 CSS에는 Tailwind 자체 변수(`--tw-*`, 프리플라이트의 `--font-sans` 등)가 있을 수 있다. DESIGN 토큰만 선언한다는 기준은 원본 스타일시트와 C6이다(`@import`·`@source` 유지).
- C5는 새 스펙 1개/시험 2개를 등록한다(예정 합계 80 files / 243 tests, `existing` 79). 실행 검증은 메인 검증자 소유이며 여기서는 통과를 주장하지 않는다.


## Deferred from: epic-experience-conformance 12.12 experience gate (2026-11-20)

- CI compose e2e is resolved by `e2e-compose` (`pg` and `turso`, no retries, fail-fast disabled), the same two backend commands as the local gate, repository-owned Docker/Compose inputs and reproducibly prepared Dioxus 0.7.10 tools. The script does not depend on the former `/tmp` inputs or a developer's home directory.
- The normalized helper checker closes multiline, quote and literal-concatenation bypasses. Constant indirection remains a known limitation, fixed as a negative self-test fixture; introducing an AST dependency is a separate decision.
- Candidate CI coverage outside this entry: `clippy_s3`, `clippy_extract`, `local_blob`, `extraction`, `pg_context_change` and `pg_sharing`. These are not silently added to this job.
- Default-view budgets and same-named actions remain report-only. The first orchestrated PG/Turso browser runs supply the over-budget screen list and the number/screens of groups with `none` context. This assignment forbids Docker/browser execution, so no browser-derived inventory or count is claimed here; artifacts preserve every row for entry 14's internal-use review.
- Contract rows settle attention and use the demo owner/topic, 1440×900, Full work and assistance closed. Spec rows retain their data-dependent context and origin rather than pretending to be contract-condition measurements.
- `official.rs` is confirmed as migrated by 12.19 and included in the whole-product static gate and whole-page browser floor. No static rule/scope exception is added by 12.12.
- CI intentionally has no image cache. First-PR job duration, disk use and artifact size are runner observations, not locally measured facts; STOP S2's default is buildx GHA caching if the runner exceeds 180 minutes or disk capacity, never dropping a backend silently.

## Deferred from: epic-experience-conformance 13 refactor sweep (2026-11-21)

- 해소: O2(12.18) 사안·작업 공간 읽기가 패널 읽기와 같은 복구 실행을 받는다(`topic_frame::use_topic_read_from`, `workbench::use_workbench_read_from`, `Recovery::minimum`). 재설정(12.11·12.17)은 재마운트가 아니라 모든 보호 읽기의 다시 읽기다(`live_updates::Minimum { cursor, reset }`): 파싱할 수 없는 프레임과 닫힌 연결이 아무 일도 하지 않던 구멍을 막았고, `ShellFrame`의 죽은 `key: "{epoch}"`를 지웠으며 "재마운트" 문서 여덟 곳을 실제 동작에 맞췄다. 12.9 (h)·12.16 (i)·12.20 (f)의 AD-8 id·href, 12.2 (a)의 바이트가 같은 사본은 위 줄에 해소 표시를 했다. 12.5 절의 `impact.rs:499`는 12.16이 프레임으로 옮겨 이미 해소됐다(`impact.rs`에 `rsx!`가 없다).
- 이름 있는 예외 둘(AD-8): 사안 id와 자료 원본 내려받기 주소(`materials::original_href`, 서버 라우트 `/api/topics/{t}/materials/{m}/original`). 가명으로 바꾸려면 서버 라우트가 가명을 풀어야 하고 server 변경은 이 엔트리의 Never였다(S2 (a)). 다시 열려면 `original_href`와 그 서버 라우트를 함께 바꾸는 별도 엔트리가 필요하다.
- 남김: 12.2 (b) 대기 프리셋 통합(합치면 대기 강도가 바뀐다), 12.2 (c) `support.ts` 분리(81 스펙의 import 변경), 12.2 (d) R-rule 추가(R4가 id 선택자를 늘려 이번에 금지 규칙 불가), 12.21 (f)·12.19 (a) `WorkbenchForms` 정리(관찰된 필요 없음), 12.12 절의 남김(상수 경유 우회, CI에 없는 여섯 단계, 예산·같은 이름 행동 보고; 소유: 사용자·엔트리 14). 대기·fixture가 달라 합치지 않은 e2e 사본: `ask` 열(국소 사본 아홉과 `askPrivately`)(`ai-stale`·`answer-reuse`·`breadth-depth`·`expert-request`·`facilitation-mode`·`invariant-impact`·`objection-ai`·`objection`·`partial-perspective`·`access-boundary`), 스펙별 `seed`, `client-relay`의 `open`/`seed`/`signInAll`, `client-relay-correction.spec.ts`의 `correctForm`(support와 같은 이름의 사본; 문장 상수 16개 범위 밖).
- 가명 충돌(끝 12자리 hex가 같은 같은 종류의 두 기록, 확률 약 2⁻⁴⁸)은 a11y A1 중복 id 검사가 시험에서 드러내며 제품 데이터에서는 관찰하지 않았다. 관찰되면 꼬리 길이는 12.9 이후 모든 가명에 영향하는 결정이다.

## Deferred from: epic-experience-conformance 14 internal use 1 (2026-11-21, dry-run 단계)

준비 단계(dry-run, `internal-use-1/dry-run-2026-11-21.md`)에서 찾은 것만 적었다. 사용자 승인 전의 분류이고(계획 P3), 세션 결과는 T9에서 이 절에 더한다.

- 미결(사용자 C1 질문 1): **열린 이의가 요약(개요·결정 영역 `Current context`)에 나오지 않는다**(F1, M·B 후보). `Raise objection`의 `Reviewing` 상태는 근거와 주장의 주장 카드에만 있고, 요약의 `Disagreements and limits`는 불확실성 주장·`Disputes` 관계·접근 한계 개수만 센다. E2("요약이 미해결 이견의 존재와 상세 경로를 지우지 않는다")가 이의를 포함하는지는 사용자 판단이다. 포함하면 이 epic의 새 엔트리(`after=[14]`), 아니면 이 줄이 L 처리 결과가 된다. 소유 코드: `crates/application/src/services/workbench.rs` `summarize`.
- 미결(사용자 C1 질문 2, L 관찰): **F2 — 이의·반박을 받은 쪽과 다른 구성원의 알림이 다르다.** `iu-research`가 `iu-dev`의 주장에 이의와 `Disputes` 관계를 낸 뒤, 제3자 `iu-support`는 `Next step`에 `Important · Dissent and conditional premises`(`A claim by iu-research disputes another claim … Needed action: Read both claims.`)를 받았고 주장 기록자 `iu-dev`는 같은 시점에 "No action is needed from you right now."였다(걷기 b6c·b15의 관찰값). 의도인지는 확인이 필요하다. 세션 참가자 체감(C1-4)으로 보고 정한다. 소유 코드: attention 항목 생성.
- L: README "Demo deployment"의 smoke 안내가 현재와 다르다(F3). Playwright가 `e2e/playwright.config.ts`의 `testMatch`에 있는 모든 스펙 모듈을 먼저 불러서 `IDEAPOT_CLI`·`TRACER_*`가 없으면 로드 오류로 실패한다("트레이서 비밀번호 불필요" 문장이 틀림). `docs/internal-use.md`가 우회(`.env` 로드 + `IDEAPOT_CLI=/bin/true`)를 적었다. README 문장과 smoke 전용 config는 epic-pilot-readiness 몫이다.
- L: 한국어 로케일에서 개요 `Current context`의 소제목·문장(`Current purpose`·`Current judgments`·`Key evidence`·`Conditions`·`Disagreements and limits`·`Next actions`, `Conditional assumption (unverified)`, `… disputes … — unresolved`, 접근 한계 문장, 알림 항목)이 영어다(F4). 알려진 한계이며 epic-locale-completion이 서버 문장의 코드 전달로 해소한다.
- 결정(사용자, 2026-11-22, 선택지 C): F4의 소유를 바꾼다. epic-locale-completion은 거절·오류의 코드 전달만 하고, 개요·알림·변경 원인·영향 행의 서버 영어 문장과 한국어 기본 전환은 **이월**했다(담당 epic 없음, 필요가 확인되면 사용자 승인으로 새 엔트리를 만든다). 기본 로케일은 영어이고 파일럿도 그 기본으로 한다. 앞선 절들의 "epic-locale-completion" 소유 표기 중 읽기 모델·attention·변경 원인·영향·비교 문장에 해당하는 것은 이 결정으로 이월 항목이 됐다.
- L (관찰, 결함 아님): 실제 모델의 합성 사안 답에 `Some perspectives are missing.`이 나오지 않았다(`IDEAPOT_CONTEXT_INPUT_BUDGET=12000`; F5). 기록 양식의 C2-4c(선택)는 "해당 없음/AI 미사용"으로 답할 수 있고, 접근 한계는 주장 카드·`Current context`·`Areas` 줄로 확인한다.
- L (운영, F6): ① Docker 컴파일 레이어는 `.dockerignore`가 제외하지 않는 파일(README·`docs/` 등 추적 파일)이 바뀌면 무효화된다. `demo/`와 `_bmad-output/`은 `.dockerignore`가 제외하므로(`demo`는 16줄) 컨텍스트 무효화의 원인이 아니고, dry-run에서 `demo-seed`가 다시 컴파일한 것은 그 사이 README·`docs/`를 고쳤기 때문이다(`demo-seed`는 `app`과 다른 이미지라 따로 빌드된다). 시드 뒤 `demo/`를 고치면 안 되는 것은 별개의 이유(안정 command id)로 경고를 유지한다. ② Compose e2e가 만든 `e2e/test-results/`는 root 소유다(호스트 Playwright가 `EACCES`). 둘 다 `docs/internal-use.md`에 우회를 적었다.
- 미결(사용자 답을 기록할 자리, USER-DECISION 11): 12.12 남김 — 상수 경유 우회의 AST 도입 여부, CI에 없는 여섯 단계(`clippy_s3`·`clippy_extract`·`local_blob`·`extraction`·`pg_context_change`·`pg_sharing`). 기본값은 **남김 유지**이고 사용자 답은 C1/T9에서 이 줄에 적는다. 예산·같은 이름 행동은 세션 결과로 정한다(dry-run 수치: 계약 행 `▲ over` 네 화면 — 시험이 심은 홈 spec 두 줄은 제외 —, 같은 이름 `none` 무리 1).
- 사전 관찰(세션 전, 사용자=진행자, 2026-11-22 KST; 분류 L, 세션에서 P1–P3가 같은 곳에서 막히면 M): 비공개 AI 질문을 처음 써 본 뒤 "화면은 나아졌지만 사용법을 따라가기 어렵고 아직 직관적이지 않다. 더 단순하고 단계가 적으며 쓰기 편한 흐름이 필요하다"고 평가했다. 가이드에서 센 단계: 질문 = `Private questions` → `Open private session` → `Question` → `Ask privately`; 공유 = `Write a private insight` → `Save insight` → `Select insight n for sharing` → `Review sharing` → `Recipients` → `Share`(여섯 단계). 코드 근거 없는 후보 [미검증]: 패널을 열 때 세션 자동 열기, 저장한 통찰을 공유용으로 기본 선택, 수신자 선택을 공유 미리보기 안으로, 패널에 다음 행동 한 줄. 세션에서 결함으로 고치지 않고 SM-C1 C1-4·C1-5와 기록 3절(막힌 곳, 같은 이름 행동)에 참가자 관찰을 더해 T9에서 새 엔트리 여부를 사용자 승인으로 정한다. 세션은 변경 없이(as-is) 진행한다(사용자 결정, 2026-11-22).
- 세션 결과(2026-11-22, 사용자 보고): 사람 세션은 열리지 않았다(참여 0). 사용자 단독 사용에서 "동작하지만 여전히 쓰기 어렵다"는 평가가 다시 나왔다(L, 위 사전 관찰과 같은 줄기). SM-C1·SM-C2 확인은 0건이고 티켓 14는 `review`다. 에이전트 사용성 패스(SM 증거 아님)를 하고 그 결과로 UX 단순화 엔트리의 범위를 사용자 승인으로 정한다.
- L (관찰, 2026-11-22, 사용자 보고): 라이브 스택 화면에서 한글이 모두 네모(tofu)로 보였다. 서버는 `charset=utf-8`로 응답했고(인코딩 아님) 앱 CSS의 글꼴은 시스템 글꼴 스택뿐이며(`ui-sans-serif, system-ui, sans-serif, …`) 한글 글꼴이나 웹 글꼴 번들이 없다. 로그인 화면의 `<html lang="en">`이고 한국어 로케일에서 `lang`이 `ko`로 바뀌는지는 확인하지 못했다. devcontainer에는 한글 글꼴이 없다. 보는 기기(호스트 PC 또는 컨테이너)에 한글 글꼴이 없을 때 생기는 것으로 보이며 기기 확인은 사용자 몫이다. 제품 쪽 후보는 글꼴 스택에 한글 글꼴 이름 추가·웹 글꼴 번들 여부·`lang` 속성의 로케일 연동이다(이월한 한국어 기본 전환 범위; 코드 변경은 사용자 승인 뒤).
- 결정과 후속(2026-11-22, 에이전트 사용성 패스·감사·파티 모드 권고 반영; 사용자가 이의를 제기하지 않으면 적용): (1) 티켓 14는 에이전트 감사 증거로 닫았고 SM-C1·SM-C2는 면제로 이월했다(epic Notes). (2) F1(열린 이의가 요약에 없음): E2에 포함되는 B로 분류하고 새 엔트리 **12.23**(`after=[14]`, 정확성 수정)에서 D3a(M: 결정 영역 '모두 표명했다' 문구, 틀린 문구를 단언하는 `wording_refinement.rs:960-978` 시험), D6a(v2 카드의 v1 시각·등록자), D6c(관계 기록자 자기 알림), D6d(홈 카드 'Version 1')와 함께 고친다. 등급은 12.23 계획 STOP에서 사용자가 B/M으로 확정한다(파티 이견: M). 12.23은 `application`·`adapters`·`web`의 읽기 모델 한 곳씩을 고쳐 epic Boundaries 밖에 걸친다(승인은 12.23 계획 STOP). (3) 후보 12.24 「비공개 AI 패널」(U1, 제공자 전송 문장, D5b·D5c·D7; 한 질문까지 ≤3 행동, 공유까지 ≤3 행동, 열 때 컨트롤 ≤6을 에이전트로 센다)와 12.25 「개요·결정 화면」(U2·U3·U4, D1·D2·D3b, D4 e2e)은 사용자 승인 뒤 만든다(순서 제안: 12.23 → 12.24 → 14.1 → 12.25 → 13.8, 이견: 14.1을 12.24보다 먼저). (4) D4(제출 때 Reason 유실)는 에이전트의 라벨 입력 충돌 가능성이 있다(`Reason for new version` 입력이 v2 폼에 셋). 12.25에서 회귀 e2e로 닫는다. D5a·D8·D6b는 기록만 한다(재시드). (5) AD-10 불일치: 코드는 실패한 호출을 차감하지 않는다(2026-10-15 결정)와 아키텍처 AD-10(호출 전 차감)이 다르다. 14.5의 계획 체크포인트에서 맞춘다. (6) 외부 제공자 안내: 실자료 전에 필요(패널 문장은 12.24, 구성원에게 보이는 범위 줄은 13.4, 기여자 안내는 초대문·가이드). P1 결정 행으로 파일럿에 올린다. (7) 예산은 보고만 유지하고 에이전트 행동 수를 보고 열로 더한다. 12.12 남김은 기본값(남김 유지)이고 `pg_sharing`·`pg_context_change`를 13.8의 호스트 CI에서 돌릴지는 13.8 계획에서 정한다(파티 권고). (8) 안전 감사의 보완 통제: 13.9와 파일럿에 역할별 비공개 점검표(페이지 소스·접근성 트리·제목·SSE·공유 철회·멤버 제거)와 제공자 전송 안내를 넣고, 파일럿 이미지에서 접근·공유·철회·라이브 업데이트 e2e를 돌려 기록한다(C3–C5). 사람 세션 전에는 스택을 재시드한다.
- 해소 표시(위 결정 줄 (2)에, 2026-11-22): F1·D3a·D6a·D6c·D6d는 12.23이 고쳤다(아래 12.23 절). F1 등급은 B(12.23 사용자 결정 S2)로 확정했다.

## Deferred from: epic-experience-conformance 23 correctness fixes (2026-11-22)

- 해소: F1(요약의 `Disagreements and limits`에 같은 읽기의 열린 이의 — `Reviewing`·`Unresolved` — 를 카탈로그 문장과 주장 링크로 그린다, `context_summary.rs`), D3a(`wording_refinement::pending_statements`가 현재 토픽 버전의 표명만 표명으로 센다 — 집계·구성원 표와 같은 기준), D6a(자료 카드 메타 줄이 보이는 버전의 기록 시각·기록자), D6c(관계 기록자는 자기 `Disputes` 관계의 attention 항목을 받지 않는다), D6d(홈 사안 카드가 헤더와 같은 `Topic v{n}`). 위 14 절 결정 줄 (2)에 해소 표시를 했다.
- 남김 (a): 요약은 접근할 수 없는 근거를 인용한 열린 이의를 개수 한 줄(`{count} open objection(s) cite evidence you cannot access.`/`접근할 수 없는 근거를 인용한 열린 이의가 {count}개 있습니다.` — 검토 중과 미해결을 함께 센다)로만 보인다(제기자·주장·사유·링크 없음, 사용자 결정 S3). 같은 이의를 주장 카드와 공식 보기의 열린 점 목록은 제기자·사유와 "접근할 수 없는 근거 1개" 줄과 함께 보이므로 요약이 카드보다 좁다. 의도된 차이이며(요약은 존재 표시, 상세는 카드), 공식 보기에 개수만 규칙을 넓히려면 별도 결정이다.
- 남김 (b): `MaterialWire.registered_at_micros`는 web에서 버전 목록이 비었을 때의 대체값으로만 쓰인다(제품 읽기는 모든 버전을 싣는다). 필드 제거는 wire 변경이라 하지 않았다.
- 남김 (c) "같은 기준 재고"(`rg -n 'statement\.(is_none|is_some)\(\)' crates/web/src crates/application/src`): `web/src/execution_records.rs:213`(실행 판단 라운드의 표명 수 — 결정 문구 표명이 아니며 토픽 버전 기준과 무관), `application/src/services/attention/items.rs:806`(`conditions_item`의 본인 표명 여부 — 결함 근거 없음). 둘 다 고치지 않고 기록만 한다.
- 남김 (d): `TopicListItemWire.version`은 모양이 그대로이고 뜻만 제목 내용 버전 → 토픽 버전으로 바뀌었다(사용자 결정 S6). 포트의 `TopicListItem.version`은 소비자가 없어져 지웠다(PG SQL은 제목 조인에 `title_version`을 계속 쓴다).
- ~~남김 (e)~~ 해소(2026-11-22, 12.23 리뷰 수정): `CONVENTIONS.md` "Topic screen"의 context-summary 규칙을 그 자리에서 고쳤다 — 요약은 서버 요약의 모든 절과 항목을 그 순서와 문장으로 보이고(거르지 않음), 불일치 절 아래에 web이 같은 읽기의 열린 이의를 더한다(볼 수 있는 이의는 카탈로그 문장과 'View claim' 링크, 접근할 수 없는 근거를 인용한 이의는 개수 줄만 — 제기자·주장·링크 없음).

## Deferred from: epic-experience-conformance 24 private panel usability (2026-11-22)

- 바뀐 것(U1·D5b·D5c·D7, `web`·스타일시트·e2e·문서만): 패널이 열려 있고 창이 1392px 미만이면 내비게이션이 먼저 `nav-toggle` 뒤로 접혀 패널이 본문 옆에 서고(1152px 미만에서만 본문 뒤로 쌓임), 옆에 설 때 패널 높이는 보이는 `.screen`을 넘지 않는다(쌓일 때는 상한 없이 화면이 패널까지 스크롤된다 — 리뷰 수정 R24). 질문 폼이 패널 머리 바로 아래이고 세션이 없으면 첫 `Ask privately`가 세션을 열고 같은 질문을 보낸다. `Ask privately` 바로 위에 늘 보이는 제공자 문장(`Question`의 `aria-describedby`), 아래로 상태 줄 → 닫힌 `Advanced: facilitation mode`(빈 값 `General (no particular mode)`) → 세션 예산 줄(질문이 막혀 있으면 막힘 문장과 `Resume session`이 `Ask privately` 바로 뒤, 폼 안). `Open private session`·폭과 깊이 점검을 여는 버튼과 폼·통찰·요약 폼은 닫힌 `More private tools` 안(점검 결과는 패널 기록과 함께 접기 밖). 거절 문장은 넷으로 나뉜다(`Not asked: AI is not available for this topic. No question was used.` 등, 모르는 문장은 기존 `AskNotAnswered`). 공유는 항목마다 `Share …` 하나이고 미리보기가 그 항목 바로 아래(패널 안)에 열려 `Also share`(`fieldset#sharing-also`)와 수신자를 한 화면에서 고른다; 공유 결과(`#sharing-outcome`)도 패널이 열려 있으면 그 항목의 `Share …` 바로 아래에 말한다(패널을 닫으면 본문 열 머리). 패널을 닫으면 패널 안 미리보기가 닫히고, 진행 중이던 공유의 결과나 미리보기가 말하던 실패·확인 불가는 결과 줄로 옮겨 간다. 패널의 선택 상자와 `Review sharing`은 없앴고 자료의 미리보기는 그대로 본문 열 머리다. 열린 미리보기는 사안의 모든 변경 알림에 다시 읽히고 그동안 `Share`가 이유(`PreviewUpdating`)와 함께 막힌다(서버 `expected_versions` 결합은 그대로).
- 14.5용 AD-10 조정 기록: AD-10(`architecture-…md:121`)은 "모든 실제 모델 호출은 시작 전 차감"이라 적지만 코드와 D78은 구성원 질문을 **성공 뒤** 차감한다(`ai_session.rs` 모델 호출 뒤 `decide_ask`·`QuestionAnswered`). 이 엔트리는 차감을 바꾸지 않았고 새 `AskFailConflict`·`AskFailDenied`·`AskFailUnavailable`과 엔트리 22의 `WordingFail*`가 "No question was used"라고 말하는 근거가 이 성공 뒤 차감이다. 14.5가 자동·자기·하위 호출의 선차감을 정하면서 구성원 질문도 선차감으로 바꾸면 이 문장들(영어·한국어)을 함께 고쳐야 한다 — 14.5 계획 체크포인트에서 확인할 것.
- 제공자 이름 리터럴(13.4·AD-11): `AskProviderNotice`·`SummaryProviderNotice`는 카탈로그 리터럴 `OpenAI`를 쓴다. application이 모든 승인 판정에서 `permits("openai", …)`를 고정하므로 지금은 참이다. 제공자가 설정 가능해지면 승인 기록의 `provider`가 wire로 와야 한다(`AiSessionWire`에 없음). `AskProviderNotice`는 Fix24Layout에서 줄였다(무엇을 보내나·OpenAI·이 사안의 데이터 처리 승인은 남기고, 사안 제목·목적과 "자료 본문은 보내지 않음/요약을 쓰라"는 안내는 빠짐). 구성원용 승인 범위 줄은 13.4 몫.
- 13.4가 다시 볼 것(리뷰 R24, Intent F7·Privacy F1–F4 받아들인 몫): (a) `SummaryProviderNotice`는 R24에서 사안 제목·목적과 볼 수 있는 주장·조건·이의도 보낸다고 말하도록 고쳤다(영어·한국어). (b) `AskProviderNotice`에 "the topic's title and purpose"(한국어 "사안 제목·목적")를 더하는 것(Privacy F2)은 **되돌렸다** — 1280×900 실측(실제 Chromium, PG 스택, 저장소 밖 진단 `/tmp/fix24r/diag/`, 로그 `/tmp/fix24r/logs/diag-notice*.log`)에서 영어 163–168자 문장 다섯 가지가 모두 네 줄로 감겨 제공자 문장 높이 57 → 75px, `Ask privately` 아래끝 878 > 패널의 보이는 아래끝 875(−3px)로 새 구성원·돌아온 구성원 둘 다 452px 상자를 넘었다(한국어 76자는 세 줄 그대로, 여유 16px). 영어·한국어 짝을 맞추려고 둘 다 지금 문장(136자)을 유지한다. 그래서 질문 문장은 사안 제목·목적을 말하지 않는다; 요약 문장은 말한다. (c) 줄인 문장은 질문 맥락의 일부(사안 제목·목적, 이 세션의 이전 질문은 "your questions"로만, 자료 본문을 보내지 않는다는 안내)를 빠뜨린다 — 13.4의 구성원용 승인 범위 줄에서 함께 다시 정할 것(머리글 높이를 줄이는 12.25 뒤라면 공간이 생길 수 있다). (d) Privacy F4: web에는 사안의 AI 설정·승인 여부 플래그가 없어(`AiSessionWire`·작업 공간 읽기에 없음) 제공자 문장은 AI가 꺼진 배포·승인 없는 사안에서도 보인다(그때 질문은 `AskFailDenied` "Not asked: AI is not available for this topic. No question was used."로 끝난다). 그 플래그를 wire로 받는 것은 13.4 몫. (e) Privacy F3: `AskFailDenied`는 서버의 `request denied` 하나로 "처리 승인 없음"과 "AI 설정 없음/포트 거부"를 함께 받으므로 원인을 말하지 않는 문장으로 바꿨다.
- D7 문장: 342 `PermissionEvidenceAndAi`는 이제 `Can be cited as evidence and selected as input when you generate a private AI summary.`이다 — 질문의 AI 맥락에는 자료 본문이 들어가지 않는다(문장만 고쳤고 질문에 자료를 넣는 기능은 하지 않음). 나중에 질문이 자료를 맥락으로 받게 되면 342와 `AskProviderNotice`를 함께 고친다.
- 보이는 컨트롤(보고만, `private-panel-usability.spec.ts`의 "Task action counts"): 새 구성원 5(목표 6 이하), 돌아온 구성원(세션 + Q&A 1 + 통찰 1) **8**(Q&A 1만이면 7) — 목표 6 초과. 승인된 컨트롤(`Share Q&A n`·`Ask an expert about Q&A n`·`Share insight n` 등 항목 행동)을 숨기지 않고는 6에 못 미쳐 숨기지 않았다. 줄이려면 항목 행동의 배치(예: 항목 행동 접기)를 정하는 새 결정이 필요하다. 질문 행동 3·공유 행동 3은 목표 안.
- ~~폭과 깊이 점검의 결과 기록도 `More private tools` 안에 있다~~ 해소(2026-11-22, 리뷰 수정 R24): `breadth_depth.rs`를 `BreadthDepthResults`(저장된 결과, 패널 기록과 함께 대화 뒤·`Insights and summaries` 앞, 접기 밖)와 `BreadthDepthChecks`(여는 버튼과 폼, `More private tools` 안)로 나눴다. 페이지를 다시 읽어도 결과는 접기 없이 보인다(`breadth-depth.spec.ts`의 새로고침 뒤 두 곳은 다시 `openPrivatePanel`). 폭·깊이 점검과 문구 제안(엔트리 22 파일)에는 제공자 문장이 없다 — 이 엔트리는 질문·요약 폼만.
- 1152px 미만 쌓임은 DOM 순서대로 패널이 본문 **뒤**다(읽기·Tab 순서와 같음). 390px에서는 패널까지 스크롤이 길다 — 그대로 둠. 쌓일 때 패널은 자기 스크롤 상자가 아니다(`max-height: none`, R24).
- 에이전트 재걷기(사용자 결정 S9): 역할 카드 에이전트가 같은 작업을 다시 걷는 것은 이 엔트리의 완료 조건이 아니고 14.10 준비 때의 선택 단계다.
- 내부 사용 문서: `internal-use-1/session-guide.md`의 라벨(`Select insight n for sharing`·`Review sharing`·`Open private session` 단계)은 오케스트레이터 지시로 새 경로(`Ask privately`가 세션을 엶, `More private tools` → `Write a private insight` → `Share insight n` → `Recipients` → `Share`)로 고쳤다(영어 라벨 + 한국어 짝 규칙 그대로). `docs/internal-use.md`에는 없어진 컨트롤 이름이 없어 바꾸지 않았다.
- 검증 메모: `cargo clippy -p ideapot-web --all-targets -- -D warnings`(`--features server` 없이)는 47 오류로 종료 101이다 — 모두 `server` feature에 묶인 시험 도우미(`crate::form::tests`, `test_support::provide_frame*`, `serde_json`)를 찾지 못한 것으로 이 엔트리가 건드리지 않은 시험 파일들(`impact_review/tests.rs`, `artifact_panel/tests.rs` 등)이다 [INFERENCE: 기준선부터 있던 상태 — 기준선에서 다시 돌려 보지는 않음]. 게이트와 이 엔트리의 확인은 `--features server`로 돌리며 경고 0이다. 시험 모듈의 `cfg`를 feature에 맞추는 정리는 별도 엔트리 몫.
- 12.25가 가져갈 것(U3·U5): 1280×900에서 컨텍스트 머리글이 326px(창 높이 900의 약 36%)를 차지해 패널의 보이는 높이가 452px뿐이다. 그래서 이 엔트리는 `Ask privately`를 창 안에 두려고 예산 줄과 고급 접기를 `Ask privately` 아래로 옮겼다(계획 S2 순서 이탈, Fix24Layout). 머리글 높이를 줄이는 것과 개요·결정 영역의 배치(결정 문구와 표명 폼이 긴 맥락 블록 아래 약 1,500px에 있음, U3)는 12.25가 다룬다.
- 낮은 창 한계(검증 메모, 2026-11-22): `private-panel-usability.spec.ts`의 1200폭 시험은 처음 1200×800에서 `Ask privately`가 창 안에 있다고 단언했으나 결정적으로 실패해 1200×900으로 맞췄다(수용 기준은 1280×900). 창 높이 800에서는 머리글 326px 때문에 패널의 보이는 높이가 더 줄어 `Ask privately`가 패널 안 스크롤 밖에 놓일 수 있다. 12.25의 머리글 높이 정리 뒤 800 높이 기준을 다시 잡는다.
- 플레이크 원인 규명(2026-11-22, 12.24 전체 게이트): Turso `live-updates.spec.ts:27`은 12.24와 무관한 기준선의 경쟁이었다(깨끗한 HEAD에서 14번 중 5번 실패). 테스트가 다음 `load_topic_ai_reflected`를 한 번 중단시켜 `RevisePurpose`의 읽기가 실패한다고 가정했으나, 앞서 자료 등록이 일으킨 `Material` 변경의 사안 읽기가 `topic_frame.rs:787`의 300ms 대기 중이라 CLI 변경이 늦게(약 260–280ms) 오면 그 이른 읽기가 중단되고 개정의 읽기는 성공해 머리글이 "Up to date"로 돌아간다. 중단을 거는 줄 앞에 머리글이 "Up to date"가 되길 기다리는 한 줄(`e2e/live-updates.spec.ts` 84–86행)을 더해 12.24 트리 10/10, HEAD 5/5에서 통과했고 메인 트리에서 PG·Turso 모두 통과했다. 같은 부류(고정 지연과 한 번만 거는 라우트의 경쟁)가 `invariant-impact:33`·`work-mode:41/94`·`expert-request:254`의 15초 타임아웃 플레이크에도 있는지는 확인하지 않았다 — 담당 엔트리가 없다(에픽 12 회고 RF).

## Deferred from: epic-facilitation-initiative 1 progress tracer (2026-11-23)

- 바뀐 것(14.1, `wire`·`application`·`web`·`server` test-kit·e2e·문서): 비공개 질문 `ask_topic_ai`의 응답이 JSON 본문 대신 스트림 하나다(magic `IPF1` + 프레임마다 `u32` big-endian 길이 + JSON, `crates/wire/src/progress.rs`). `Progress`(코드와 정수 초만: `schema_version`·`job`·`stage`·`elapsed_s`)가 실제로 지난 단계 `ContextAssembly`·`ModelWait`·`Recording`마다 하나, 그리고 정확히 한 번의 `Completed`(답한 세션 또는 거절 코드)가 마지막이다. 거절은 HTTP 오류가 아니라 상태 200 스트림의 `Completed`다. 요청자만 `Ask privately` 옆 같은 행에서 단계 문구(`role="status"`)와 그 밖의 1초 경과를 보고, 다른 구성원·ledger·SSE·로그에는 아무것도 가지 않는다.
- (a) 실패 코드의 문장 대응: 서버의 `served_failure`(`ServerFnError` 문장 → `JobFailureWire`)와 클라이언트의 `refusal_error`(`JobFailureWire` → 오늘의 `machine_text` 문장, 그다음 기존 `failure`·`ask_failure` 분류)는 문장을 사이에 둔 다리다(`crates/web/src/ask_progress.rs`). epic-locale-completion이 거절을 타입 분류(코드)로 옮길 때 이 대응을 함께 없앤다.
- (b) EXPERIENCE 「AI 작업 진행」 행(`ux-ideapot-shared-context/EXPERIENCE.md:196`)의 단계 예시(맥락 조립, 전송, 응답 수신, 누락 관점 확인)와 구현한 세 단계(사용자 결정 D2: 맥락 조립 `ContextAssembly`, 모델 대기 `ModelWait`, 확인과 저장 `Recording`)가 다르다. "전송"과 "응답 수신"은 한 번의 `ModelPort::answer` await 안이라 서버가 따로 알 수 없고, "누락 관점 확인"은 조립 안의 일이라 따로 보이지 않는다. 문서 정정은 오케스트레이터 몫이다.
- (c) 시간 초과는 따로 코드가 없다(D7): 모델 시간 초과는 실제 어댑터에서도 `ModelError::Unavailable`이고(`adapters/src/llm.rs`), 화면은 기존 `AskFailUnavailable`("The AI model did not return a usable answer. …")로 접힌다. EXPERIENCE의 "실패·시간 초과·한도 소진을 구분해 알림" 가운데 시간 초과와 실패의 구분은 없다 — 필요해지면 `ModelError`와 `JobFailureWire`에 변형을 더하는 별도 결정이다.
- (d) Dioxus 0.7.9 `JsonStream`을 쓰지 않았다(D1). 그 클라이언트 디코더는 받은 조각 하나 안에서만 프레임을 자르고 조각 사이 버퍼가 없어(`dioxus-fullstack-0.7.9` `stream.rs:491-535`, 부분 프레임은 `:626`에서 `Err(Decoding)`), 프레임이 네트워크 조각 경계에 걸리면 깨진다. 그래서 framing과 조각을 넘어 버퍼하는 디코더(`ProgressDecoder`)를 `wire`가 소유한다. epic Notes의 Requirement(spine review 2026-11-12) "Dioxus 0.7.9의 `JsonStream` 항목 framing을 쓴다"는 같은 Notes의 Decision(2026-11-23, D1)이 이 자체 디코더로 대체했다 — 또 하나의 이유: 스트림 반환 타입에서 클라이언트가 HTTP 상태를 보지 않으므로(`magic.rs:235-246`) 모든 거절이 스트림 안의 `Completed`여야 한다. upstream `JsonStream`이 조각 사이 버퍼를 갖게 되면 다시 볼 수 있다(그때도 거절의 `Completed` 규칙은 남는다).
- (e) 14.2: 나머지 세 모델 호출(요약, 폭과 깊이 점검, 문구 명료화)의 진행 표시는 이 엔트리 밖이다. 같은 `JobProgress` port·`FormRequest::send_reporting`·`FormShell`의 `beside_submit`·wire 프레임 union을 쓴다(새 작업 종류는 `JobKindWire`와 `stages_of`에, 문구는 `stage_text`의 완전한 `match`에 더한다).
- (f) 11.6: 계약은 작업 일반이다(`JobKindWire`, `ProgressStageWire`, `stages_of` registry, `JobProgress`, 폼 틀의 진행 slot). 이번에는 `JobKindWire::PrivateQuestion` 하나만 있다(D10, 쓰는 곳 없는 종류를 두지 않음). 11.6이 `ConnectorImport`와 그 단계를 registry 한 곳(`crates/wire/src/progress.rs`)에만 더하고 별도 숫자 의미나 시계를 만들지 않는다(모듈 문서와 `every_job_lists_its_stages_in_order`가 확장 규칙을 고정).
- 12.24의 예상과 다른 자리: 12.24 계획은 14.1의 진행 줄을 질문 폼의 상태 줄 자리(`Ask privately` 아래)에 두려 했으나(`story-private-panel-usability-plan.md` "확장 가능한 틀"·"패널 구성"), 1280×900에서 `Ask privately` 아래 패널의 보이는 끝까지 16px뿐이라(Fix24Layout, 버튼 아래끝 860·상자 아래끝 876) 상태 줄 자리에 한 줄을 넣으면 버튼이 상자 밖으로 밀린다. 그래서 진행 줄은 `Ask privately` 옆 같은 행(D3)이고, 폼의 상태 줄 `ask-ai-status`는 그대로 버튼 아래에 있다. 실측(K3b, PG·Turso 같음): 세 단계 동안 버튼 위·아래 변화 0px, 진행 줄은 최대 두 줄(37.69px)로 버튼 높이 45.59px 안.
- Playwright 사실 둘(e2e 제약): ① Chromium은 페이지가 스트림으로 읽는 fetch 응답의 본문을 DevTools에 남기지 않아 `response.body()`·`json()`·`text()`가 `Network.getResponseBody: No data found`로 실패한다. 그래서 e2e는 페이지의 fetch를 감싸지 않고, 질문 뒤 세션이 필요하면 `askSession`(화면의 답 landing 뒤 차감 없는 읽기 서버 함수 `load_topic_ai_reflected`로 읽음), 프레임 자체를 볼 때는 `askDirectly`(앱이 보낸 요청과 같은 모양을 페이지 쿠키로 직접 POST해 본문 전체를 디코드)를 쓴다(`e2e/support.ts`). ② 답이 화면에 다 나온 뒤에도 `response.finished()`가 끝나지 않고, 새로고침으로 끊긴 질문 요청에는 `requestfinished`·`requestfailed`가 오지 않는다. 클라이언트 `read_ask_stream`은 첫 `Completed`에서 읽기를 멈추고 EOF까지 읽거나 취소하지 않는다(`crates/web/src/ask_progress.rs` ~127-139, 계획 "첫 Completed 뒤는 읽지 않는다" 그대로) — 이것이 원인으로 보이나 [INFERENCE: Chromium 내부는 확인하지 않음], 사용자에게 보이는 결함은 관찰되지 않았다. e2e는 요청 이벤트 대신 화면(답 차례·`role=alert`·단계 문구)으로 끝을 판단한다. 소비자가 `Completed` 뒤 본문을 끝까지 읽거나 명시적으로 취소하도록 바꿀지는 결함이 관찰되면 정한다.
- 배치 명령의 빈칸(교훈): K2의 배치 받아들임 명령에 `cargo xtask experience-check`가 없어서, K2의 `ask_progress.rs`가 낸 위반 8건(`use … as text` 별칭 M2, 문장 리터럴 T3)을 K3의 experience-check가 뒤늦게 찾았다(K3에서 오케스트레이터 승인으로 고침, 동작 변경 없음). 앞으로 `web`을 건드리는 계획은 배치마다 받아들임 명령에 `experience-check`와 `--self-test`를 넣는다.
- 14.5용 AD-10 재확인: 이 엔트리는 차감 시점과 방식을 바꾸지 않았다 — 구성원 질문은 여전히 **성공 뒤** 차감이다(`decide_ask`·commit, 위 12.24 절 "14.5용 AD-10 조정 기록"). 진행 프레임은 차감에 대해 아무것도 말하지 않는다(`Recording` 단계도 "확인하고 저장하는 중"일 뿐 차감 완료가 아님). 14.5가 구성원 질문을 선차감으로 바꾸면 `AskFail*`의 "No question was used"와 함께 진행 중 끊김의 뜻(아래 줄)도 다시 볼 것.
- 클라이언트가 떠나도 작업은 끝까지 간다(아키텍처가 정한 동작, 사용자 결정 "서버 소유 작업"): 단계 중 새로고침·탭 닫기·연결 끊김이 있어도 서버 작업은 commit하고 차감한다 — 아무도 보지 않은 답에도 질문 하나가 쓰인다. 다시 열면 일반 읽기로 그 차례가 보인다(`progress-tracer.spec.ts` 시험 4, 서버 시험 `dropping_the_stream_does_not_cancel_the_commit`). `Completed` 없이 끝난 화면은 결과 불명이고 같은 command 재전송이 재생으로 결과를 돌려받는다. "떠나면 취소" 같은 다른 동작이 필요해지면 차감 규칙(14.5)과 함께 정할 결정이다.
- test-kit 표지 주의: `[ip-test:slow-stages]`·`[ip-test:model-timeout]`은 질문 문장 안의 표지이고 test-kit 가짜 모델(`--features test-kit` 서버 + `AI_TEST_SCENARIO=fixed-answer`)에서만 효과가 있다. 운영 조립은 `AppState.ai_stage_hook`이 `None`이고 OpenAI 어댑터는 표지를 모르므로 운영에서는 사용자가 이 문자열을 써도 그냥 질문 문장으로 모델에 간다. 표지 상수는 `crates/server/src/test_model.rs`에만 있다(`rg -n 'ip-test:' crates --glob '!crates/server/src/test_model.rs'` 0건) — 운영 빌드에 hook을 붙이는 변경은 이 전제를 깬다.
- test-kit 표지의 범위(R141, 리뷰 Security F7): `[ip-test:model-timeout]`은 이제 비공개 질문(`purpose = "private-question"`) prompt의 **요청자 질문 칸**(`사용자 질문: …`과 그 뒤 `관점 기록:` 머리 사이, 앞의 선택 이의 블록은 바이트 길이 framing으로 건너뜀)에서만 찾는다(`test_model.rs` `asked_question`). 다른 구성원의 자료·주장·관점·이전 차례·이의 사유에 표지가 있어도 남의 질문은 시간 초과되지 않는다. 남는 틈: 사안 제목·목적은 framing이 없어서, 제목·목적 자체에 `\n\n사용자 질문: `과 표지를 넣은 사안 소유자는 그 사안의 질문을 시간 초과시킬 수 있다(test-kit 전용, 운영 모델은 표지를 모름). `[ip-test:slow-stages]`는 처음부터 hook이 받는 질문 문장만 본다.
- 리버스 프록시·전송 사실(R141, 리뷰 Security F5) — 파일럿 준비 엔트리 2(HTTPS·Secure 쿠키 tracer)와 11(운영 envelope)이 TLS 프록시 뒤에서 확인할 것: `ask_topic_ai` 응답은 Dioxus `Streaming<Bytes>`의 `Content-Type: application/octet-stream`(`dioxus-fullstack-0.7.9` `payloads/stream.rs:211-217`)이고 `X-Accel-Buffering: no`·`Cache-Control: no-transform`을 붙이지 않는다. heartbeat 프레임이 없으므로 가장 긴 침묵은 `ModelWait` → `Recording` 사이, 곧 어댑터 시간 제한 60초(`adapters/src/llm.rs:34`)까지이고 이것은 nginx 기본 `proxy_read_timeout` 60초와 같다. 프록시가 응답을 버퍼하면 단계가 한꺼번에 끝에 오고(진행 표시가 사라짐), 그 전에 끊으면 화면은 결과 불명(`FormStatus::Unknown`)인데 서버 작업은 그대로 commit하고 차감한다(같은 command 재전송이 결과를 돌려받음). 엔트리 2·11은 프록시 설정(버퍼 끄기, 읽기 시간 제한 > 60초)이나 heartbeat 결정을 TLS 위에서 실제 질문으로 확인한다.
- 버전 어긋남(R141, 리뷰 Security F5): Dioxus 서버 함수 주소의 해시는 모듈 경로만 담고 반환 서명을 담지 않는다(`dioxus-fullstack-macro-0.7.9` `lib.rs:366-406`). 그래서 캐시된 14.1 이전 클라이언트가 새 서버에 물으면 JSON 대신 스트림을 받아 거절까지 매번 결과 불명이 되고, 14.1 클라이언트가 롤백된 서버에 물으면 답한 질문의 JSON 본문(magic 없음, `{message, code}`도 아님)을 읽지 못해 결과 불명이 된다. 어느 쪽이든 같은 command 재전송도 같은 결과 불명이고, 그 사이 서버는 질문을 commit하고 차감한다. 새로고침하면 맞는 클라이언트를 받아 풀린다. 파일럿 준비 엔트리 11의 배포·롤백 점검에 "배포·롤백 뒤 열린 탭은 새로고침" 안내와 한 번의 질문 확인을 넣는다.
- 받아들인 것(R141, 리뷰 Security F6): 질문 스트림은 프레임마다 사안 구성원 자격(`session_access`)을 다시 판정하지만 쿠키 세션이 아직 살아 있는지는 다시 보지 않는다. 대상은 요청자 자신의 질문 내용이고 길어야 모델 시간 제한(60초) 동안이라 받아들인다. 판정 자체가 저장소 오류로 실패하면 "권한 없음"이 아니라 결과 불명(`Completed` 없이 닫음)이다 — 질문은 기록·차감됐을 수 있으므로 "No question was used"로 말하지 않고 같은 command 재전송이 결과를 돌려받는다(R141 Intent F1·Security F1). 같은 이유로 성공한 질문의 세션을 다시 읽다 난 오류는 `NotFound`(요청자가 더는 볼 수 없음)만 거절이고 나머지는 결과 불명이다(R141 Security F3).
- 관측(R141, 리뷰 Security F8, epic-observability 몫): 질문은 이제 거절까지 모두 HTTP 200 스트림이라 상태 코드별 지표·로그로 거절을 셀 수 없다(거절 코드는 마지막 `Completed` 안에만 있음). spawn된 작업은 요청 span에 붙어 있지 않다(`tokio::spawn`, `ask_progress.rs` `ask_stream`). `.instrument(Span::current())`는 `web`에 `tracing` 직접 의존을 새로 더해야 해서(라이선스 게이트 대상) 이번에 하지 않았다 — epic-observability가 요청 span·거절 코드 지표와 함께 정한다. 비용 증폭은 기존 성질이다: command id가 다른 질문은 동시에 모델을 부르고(이전에도 같음), 이제는 요청을 끊어도(abort) 작업이 취소되지 않는다. 세션별 동시 질문 상한은 14.5(차감 규칙)가 함께 정한다.
- 이름 바뀜(14.2): 위 14.1 절 (a)·관측 줄·Playwright 줄의 `crates/web/src/ask_progress.rs`는 지금 `crates/web/src/job_progress.rs`(`ask_stream`은 `job_stream`), `askDirectly`는 `jobDirectly`다(14.2 K2·K4-e2e; 14.2 절 (e)).
- 접근성(R141, 리뷰 UX A3·A4): 1초마다 오르는 경과는 진행 자체를 알리는 필수 정보라 WCAG 2.2.2(Pause, Stop, Hide)의 "필수" 예외로 보며, 라이브 영역 밖이라 자동으로 읽히지 않는다. 영어 `{seconds} s`를 일부 화면 낭독기가 글자 "s"로 읽는다 — 단위를 풀어 쓰는 것(`12 seconds`)은 선택 사항으로 12.25 또는 14.2에서 카탈로그 문장 결정과 함께 본다(한국어 `N초`는 해당 없음).

## Deferred from: epic-experience-conformance 25 overview and decision usability (2026-11-23)

- 바뀐 것(사용자 결정 S1–S9 그대로; `web`·스타일시트·e2e·문서, 그리고 S2로 승인된 `application` 두 곳): (S5) 맥락 머리글 = 메타 한 줄(영역 이름 · `Purpose v{p} · Topic v{t}`), 제목, 목적(줄임 없이 줄바꿈), 줄바꿈되는 도구 막대 하나(최신 여부 + `Read again` → 콘텐츠 보기 → `Private questions` → 작업 모드), 머리글 padding·margin 한 단계 작게. 패널이 열려 내비가 접힌 720–1391.98px에서는 내비 토글이 머리글 첫 줄과 같은 행(CSS grid만, DOM·Tab 순서 그대로), 720px 미만에서는 `.app-content`가 스크롤 상자가 되어 토글 행과 머리글이 페이지와 함께 스크롤된다(K1-M B2 오케스트레이터 결정). 머리글 높이 목표(1280×900 패널 닫힘 200px 이하)는 보고만 한다. (S3) 개요는 맨 위 `Needs your attention` 한 목록이 첫 요소이고 그 첫 항목에 `Next step` 표지(h3)와 안내 문장이 있다 — 따로 된 다음 한 걸음 칸(`section[data-component="next-step"]`)·`No other actions.`·`No action is needed from you right now.`는 없어졌고, 그 아래 요약 → 영역 상태. (S2) attention 순서 = 보는 사람 자신의 재확인(이해 확인·표명) → 중요도 → 최신 → 키, 홈·개요·영향이 같은 규칙(개요 = 홈의 그 사안 항목 같은 순서, 영향 = `reaches_impact` 부분열). 요약 `Next actions`의 고정 세 줄(`Register evidence`·`Record a claim`·`Ask AI privately`) 삭제 — 조건부 가정 검토 항목만 남고, 비면 개요는 `What to do now is the list at the top of this page.`, 다른 화면은 `See what to do now on the overview` 링크. (D3b) 빈 `Current judgments`·`Key evidence`가 `None yet` 대신 그 절의 뜻을 말한다. (S4) 결정 영역 = 배너(있으면) → 재논의·무변경 확인 → 문구 절(머리·문구·조건·불확실성·전제·작성자·개정 이유) → `Record your statement` → 구성원 표·집계 → 공식화 → 문구 변경·이전 버전·AI 제안·`Revise the wording` → 표명 이력 → 접지 않은 맥락 요약 → `Evidence on this topic`(이해 영역은 그대로 요약 먼저). (S6) 배너 머리 `Changed at Topic v{n}: re-check before you state` + `Re-check now`(내 이해가 정렬이 아니면 이해 영역의 확인 폼 — 확인할 핵심 질문이 없으면 `Add a key question` — 을 열고 첫 입력에 포커스, 아니면 표명 폼을 열고 포커스) + 기존 `Review the impact`. "Not current"는 머리글의 읽기 실패 문장에만 남고 머리글은 `Up to date`와 같은 `Topic v{n}`을 말한다. 성공 문장(`#{base}-outcome`의 `Statement recorded.` 등, `#wording-refinement-status`)은 사안 버전이 그 기록이 착지한 버전을 넘으면 사라지고 자기 기록이 올린 버전에서는 남는다. (S7) 표명 폼이 열려 있고 내 이해가 현재 버전에서 `Aligned`가 아니면 `Statement on this decision`의 설명으로 `Agree needs your aligned understanding check at Topic v{n}. Dissent and Hold do not.`(핵심 질문이 없으면 `AgreeNeedsKeyQuestion`) + 링크 `Check your understanding at Topic v{n}`(또는 `Add a key question`; 이해 영역에서 폼을 열고 첫 입력 포커스, 표명 초안 유지); `Agree`를 고른 동안만 `FormShell.blocked_reason`(제출 버튼 포커스 가능·이유 인접·요청 0), `Dissent`·`Hold`는 막지 않고 서버가 권위다. (S8) 용어 다섯 문장 `Not aligned yet at Topic v{n}`(+`CheckHeld` 긴 문장), `Not shared with you`, `I don't understand this question`(+`…: {question}`), 배너 머리(S6). (S9) 새 스펙 `e2e/overview-decision-usability.spec.ts`(시험 다섯, `testMatch` 맨 앞, 85 files / 265 tests).
- 적용 경계 확장(사용자 결정 S2, epic Boundaries 밖): `crates/application`의 attention `Draft.redo` — 표시 순서 전용 내부 플래그(`understanding_item`의 `UNDERSTANDING_OUTDATED`·`statement_item`의 `STATEMENT_NOT_CURRENT`만 켬), `read_reflected` 정렬 키 맨 앞 `Reverse(redo)` — 와 `workbench::summarize`의 고정 세 줄 삭제. 와이어(`AttentionItemWire`)·이벤트·중요도(`High`/`Normal`)·항목 존재 규칙은 그대로다. epic Notes의 Decision 줄과 EXPERIENCE :93-94·:97 개정(계획 Design Notes "EXPERIENCE 개정 문안")은 오케스트레이터 몫.
- K2-M 발견(보고만, 오케스트레이터 판단): 맥락 변경 뒤 1280×900 패널 닫힘에서는 배너(약 222px)가 문구 위에 서서 `Record your statement` 아래끝이 첫 화면(900px) 밖이다 — 새 스펙 `statement-opener-bottom` 1043.34px(K2-M 진단 사안 1027.3px, 첫 화면 밖 127px; 패널 열림 102.6px, 한국어 77.8px). 그때 첫 화면 안의 행동은 배너의 `Re-check now`(K2-M: 466–512px)이고, 정렬된 구성원에게는 그것이 표명 폼을 열어 첫 필드를 창 안에 포커스한다. 변경 없는 상태의 opener 아래끝은 807.56px(새 스펙)·791.6px(K2-M)로 목표 안이다.
- 시연 사안(`Pilot onboarding scope`) 머리글 1280×900 패널 닫힘 **224.81px**(목적 두 줄) — 목표 200px 초과, 보고만(240px 이하라 B2 아님, 오케스트레이터 수용). 목적 한 줄 시드 사안·새 스펙 결정 영역은 200.02px(0.02 초과), 패널 열림 150.42px, 한국어 175.22px(K1-M·K1-M 재측정).
- 경험 보고서 `screen-measure-` 절: `experience-report.mjs`가 접두사 `screen-measure-` 첨부(`support.ts` `reportLayout`, 본문 `{ measure, px, target, viewport, context }`, UUID·제목 거부)를 마지막 절 "Layout measurements (report only)" 표와 JSON `layout`으로 모은다; `px > target`이면 `▲ over`이고 시험 결과는 바뀌지 않는다. 행동 수는 기존 `task-`(`task-find-next` 0, `task-agree` 10). 처음 쓴 접두사 `layout-`은 `progress-tracer.spec.ts`의 기존 첨부 `layout-{window}`·`layout-{window}-after`와 겹쳐 전체 실행의 보고서 `onEnd`를 깨뜨렸다(12.25 Gate fix) — 보고서 접두사는 다른 첨부 이름이 시작하지 않는 것만 쓰고, 알려진 접두사 아래 모양이 다른 본문은 첨부 이름과 기대 모양을 말하는 reporter 오류로 실행을 실패시킨다.
- 1200×800 복귀: `private-panel-usability.spec.ts`의 1200폭 시험을 1200×800으로 되돌렸다(위 12.24 절 "낮은 창 한계" 해소 — 머리글이 줄어 `Ask privately`가 창 안·패널 상자 안; PG·Turso 각 5 passed). 같은 절 "12.25가 가져갈 것"의 머리글 326px는 패널 열림 150.42px로 줄었다.
- 서버 거절 문장과 낱말 차이(F4 이월): 서버의 `Agree` 거절 문장 `Agreeing requires your aligned understanding check at Topic v…`(domain, 영어 고정)은 그대로이고, 화면의 이해 상태는 이제 `Not aligned yet`(S8)이라 같은 사실을 다른 낱말로 말한다. 서버 문장의 카탈로그화(epic-locale-completion)에서 함께 맞춘다.
- **12.26 후보 목록(아직 엔트리가 아님 — 엔트리 생성·범위는 오케스트레이터·사용자 몫):**
  - (a) 이해 확인 폼을 질문 하나씩(“이 질문을 모르겠다”가 답 칸을 끄는 구조), 비었거나 뜻 없는(`?`) 핵심 질문 처리(정렬 계산이 모든 핵심 질문을 세므로 화면에서 숨기지 않음 — S1).
  - (b) 같은 이름 버튼의 접근 가능한 이름: 반복 자료 컨트롤(`Open material`·`Register a new version`·`Withdraw this material`·`Reason for new version`)에 자료 제목을 담기(e2e 15파일·46곳이 지금 이름에 기댐).
  - (c) 버전 용어 풀이(`Topic v{n}`·`Purpose v{n}`·`Decision wording v{n}`·`Version {n}`)를 쉬운 말로.
  - (d) 다른 화면의 옛 성공 문장(폼 밖 `Shared.` 등) — 12.25의 "버전이 넘으면 사라짐" 규칙은 사안 프레임의 주문형 폼과 문구 편집기만.
  - (e) 이해와 입장 영역 배치(12.25는 결정 영역만 바꿈).
  - (f) 회고 액션 A7(SM-C2 존재 매트릭스 e2e)·A3(스펙 등록 정적 검사).
  - (g) K1-M 발견: 키보드 포커스 스크롤이 7px 포커스 링(외곽선 3px + offset 4px)을 모든 폭에서 2–7.5px 자른다 — `scroll-margin`/`scroll-padding` 없음(`style/tailwind.css` 링 규칙 ~1373-1390), 건너뛰기 링크(`.skip-link` `top: 0`, ~486-490)는 창 위로 7px 잘린다.
  - (h) K1-M 발견: 시드 사안 320×568 영어에서 `#work-mode-announce`(`crates/web/src/work_mode.rs` ~302, `.visually-hidden` `position: absolute`)의 조상에 위치 지정 요소가 없어(`.work-mode` ~2360에 `position` 없음) 문서가 세로로 14px 스크롤된다(머리글이 창보다 길 때만).
  - (g,h) 해소(12.26, 2026-11-27): 스크롤 영역과 독립 작업 모드 행에 포커스 여백을 두고 숨은 알림의 위치 기준을 행에 묶었다. 실제 키보드 경로는 PG·Turso 회귀 시험으로 고정하고 세 CSS 음성 대조는 PG에서 확인했다. 화면보다 큰 `.member-states__scroll`은 링 전체가 짧은 창에 동시에 들어가지 않는 별도 한계이며, 실제 보조기술 발화는 측정하지 않았다.
  - (i) K2-M 발견: 결정 문구가 있을 때 문구와 `Record your statement` 사이에 내용 없는 34px 테두리 상자 — `ProposeWordingForm`(`crates/web/src/agreement.rs` ~476)의 `FormDisclosureView`(`crates/web/src/form.rs` ~1594-1623)가 폼을 제공하지 않을 때도 `div.section.stack > div.action-row`를 그린다(기준선부터 있던 것, 12.25가 위치만 옮김).
  - (j) 720px 미만에서 연 작업 공간 내비(`.workspace-nav--open`, `max-height: 60vh`)는 스크롤하는 내용 열 위에 그대로 남는다(B2 결정 범위 밖).
  - (k) `attention-surfaces.spec.ts:228` Turso 플레이크(K4 검증 첫 실행 1 failed, 단독 재실행 3/3 통과, 기준선과 같은 줄) — [추정] `recordAnnouncements`가 이미 본 `#attention-announcement` 요소의 글 변화만 적어, 알림 글을 가진 채 새로 그려지면 기록이 빈다. 12.26이 아니라 **13.13**(e2e 플레이크 목록) 몫.
  - (l) 14.1 A4: 진행 경과 `"{seconds} s"`를 일부 화면 낭독기가 글자 "s"로 읽는다 — 단위 풀어 쓰기(`12 seconds`) 카탈로그 결정(위 14.1 절 마지막 줄).
  - (m) 12.25 머리글 목표 200px는 목적이 긴 사안(시연 사안 224.81px)에서 지키지 못한다; 고전 스크롤바가 자리를 차지하는 환경에서는 320·390 폭 머리글 줄바꿈이 더 는다(390×844 +53.59px, 320×568 +31.19px, K1-M 재측정).
  - (n) 리뷰 A4: 개요 첫 항목에서 `Mark as read`를 누르면 목록 뒤의 결과 줄 하나(`AttentionOutcome`, `#attention-mark-outcome`)가 포커스를 받아 목록 끝으로 스크롤된다 — 결과 줄을 표시한 항목 뒤에 그리는 방안을 검토.
  - (o) 리뷰 A5: 이해 단계로 가는 배너의 `Re-check now`(`#decision-recheck`)는 이동하는(`understanding_forms::go_to_step`) `<button>`이다 — 기존 `UnderstandingStepLink`(`crates/web/src/understanding_forms.rs` ~662)를 실제 링크로 그리는 방안을 검토(표명 폼을 여는 경우는 버튼 그대로).
  - (p) 리뷰 A7: `.context-header__meta`의 `·` 구분자(`crates/web/src/context_header.rs` ~130-141, `style/tailwind.css` ~627-636)는 CSS로만 그려져 보조 기술에는 영역 이름과 버전 사이에 말로 된 경계가 없다.
  - (q) UX 리뷰가 찾은 게이트 사각지대: 720–1391px 그리드에서 Tab 순서와 시각 순서의 대조, 720px 미만 `.app-content` 스크롤 중 포커스 가림 없음(focus-not-obscured), 제목 수준 순서, 라이브 영역 낭독, 한국어 문장의 뜻(문장 바이트만 대조)을 검사하는 시험이 없다.
- 알려진 경계(리뷰 F2/R3, 고치지 않음): 화면이 떠나 있는 동안 확인된 기록은 착지가 없어서(`OnDemand.focus_pending` 없음) `form::use_outcome_shown`이 다시 그릴 때의 머리글 버전을 착지 버전으로 삼는다 — 그 사이 다른 구성원이 사안 버전을 올렸으면 옛 성공 문장(`Statement recorded.` 등)이 남는다. 작은 올바른 고침이 없다: 대부분 폼의 영수증은 `Uuid`뿐이라 기록이 만든 버전을 모르고, `Landing`의 버전(표명의 `topic_version`)은 기록이 만들어진 버전이지 만든 버전이 아니며(버전을 올리는 자기 기록 — 핵심 질문·자료 새 버전 — 은 B5를 깨뜨림), 확인 순간의 머리글 버전은 자기 기록의 버전 이동보다 앞선다. "자기 이동"과 "남의 이동"을 가르려면 화면이 없는 동안 프레임이 기록을 읽기에서 관찰해야 한다(프레임 단위 변경).
- 알려진 제한(전체 게이트 결함 2, 13.13 입력): 홈 읽기 지연 — `overview-decision-usability.spec.ts:221`이 PG 전체 실행의 199번째 시험에서 `attentionRead`(`support.ts` ~2629) 60초 대기를 넘겼다(단독 5.2초, Turso 전체 11.3초 통과). 시험 쪽 경합이 아니다(`waitForResponse`를 `goto` 전에 건다). 원인은 제품 지연: `crates/application/src/services/attention/mod.rs:268-306`의 홈 읽기가 보는 사람이 볼 수 있는 사안을 하나씩(`:295`) 전체 스냅샷(`:414` → `crates/adapters/src/pg/topic_store.rs:1863-1879`, `events` 전체 스캔; EXPLAIN 기준 1.6천 건 0.67ms, 10만 건 추가 시 31ms)으로 읽고, 한 사용자의 사안 수가 늘면(예: tracer_consultant 20개 0.24초 → 55개 1.2초 → 100개 5.7초 → 150개 12.65초) 선형 이상으로 늘며, 홈 방문마다 읽기가 두 번 돈다(`crates/web/src/attention.rs:994-1011`, `live_updates.rs:52-74`의 첫 알림이 읽기를 다시 시작하고 서버는 버려진 첫 읽기도 끝낸다). 전체 e2e에서 같은 사용자가 많은 사안을 쌓는 시험 순서가 느린 홈 읽기를 만들고 15초 타임아웃 플레이크(`work-mode`·`invariant-impact` 등)의 후보 원인이다. 13.13이 이 가설을 먼저 검증하고 처리 방향(사안별 병렬·`events` 인덱스·사안별 쿼리·이중 첫 읽기 제거)을 정한다. 12.25는 이 코드를 바꾸지 않았다(application 변경은 메모리 안 정렬 한 단계).

## Deferred from: epic-pilot-readiness 13 e2e timeout flakes (2026-11-25)

- 발견한 것(PG 전체 실행 3회 `/tmp/ideapot-1313/a1-pg`·`a2-pg`·`a3-pg`, 수치는 본문에 둔다): 15초 시간 초과는 순서의 같은 자리에서 났다 — #177 `invariant-impact.spec.ts:34`(3/3), #199 `overview-decision-usability.spec.ts:221`(3/3, `attentionRead` 60초), #255 `work-mode.spec.ts:41`(2/3). 실행 자리는 `--list` 순서(파일 이름순)와 세 실행 모두 같았고 단독 재실행은 모두 통과했다. A1b의 트레이스는 실패한 페이지가 호스트에 live 요청 6개를 쥐고 있음을 보였다: 답이 오지 않은 `read_attention_reflected` POST 4–5개(홈 목록이 live 변경마다 300 ms 뒤 새로 보냄)와 `/api/events` 스트림. 다음 `page.goto`·로그아웃 폼 POST는 7번째라 나가지 못했고 서버 로그에 도착하지 않았다. Chromium의 HTTP/1.1 호스트당 6개 한도와 일관되지만 브라우저 소켓 풀을 직접 보지는 않았다 [INFERENCE]; 수정 뒤 같은 세 자리가 4번 넘는 깨끗한 실행에서 통과한 것이 간접 근거다. 원인 = 홈 목록이 live 갱신마다 읽기를 다시 보냈고, 버려진 읽기가 회선에 남았으며, 서버의 홈 읽기는 사안마다 차례로(사안당 전역 배타 `pg_advisory_xact_lock` 트랜잭션 셋 이상, 같은 5개 pool 연결) 돌아 사안이 수백 개면 최대 13초 걸린다(persona 사안 수 끝에 352/268/185). 그래서 실패는 사안이 쌓인 실행 뒤쪽에서만 났다. 같은 시험 쪽 경쟁 둘도 찾았다: `waitForResponse` 술어가 받아들인 응답의 본문을 문서 이동 뒤에 다시 읽는 꼴(`attentionRead` #60, `facilitation-mode.spec.ts:251`, Turso `experience-tracer.spec.ts:154`)과 알림 기록 순서(Turso `attention-surfaces.spec.ts` 알림 단언, 12.26 후보 (k)).
- 바뀐 것: (제품, `crates/web/src/attention.rs`만) `use_home_attention`을 single-flight + 뒤따르는 읽기 하나로 — 읽기가 걸려 있는 동안 온 live 변경·mark 확인·`Read again`·reset은 가장 새 최소 하나로 합쳐 그 읽기가 끝난 뒤 한 번 다시 읽는다(`HomeReads`). 첫 읽기는 라이브 연결의 첫 프레임을 기다렸다 그 cursor로 한 번 읽고, 프레임이 3초(`FIRST_FRAME_WAIT_MS`) 안에 없으면 최소 없이 한 번 읽는다(이중 첫 읽기 제거). reset 전에 보낸 읽기의 답은 적용하지 않는다. (시험) `e2e/support.ts` `readyResponse`/`responseText`가 본문을 술어 안에서 한 번만 읽는다 — `.text()`·`.json()` 202곳을 분류해(문서 이동을 사이에 둔 4곳만 위험) `facilitation-mode`·`breadth-depth`·`experience-tracer`·client-relay-attention 도우미를 고쳤고, `attention-list.spec.ts`의 `holdHomeRead`(붙잡는 route의 호출을 모두 `.catch`로 감쌈)와 `attention-surfaces` fixture(프레임이 첫 읽기를 적용한 뒤에 기록 시작 — `attentionText`)를 고쳤다. 새 시험 `attention-list.spec.ts` 둘(한 페이지 한 읽기와 붙잡은 동안의 변경, 프레임 없는 대체 읽기) → 267 tests / 85 files. 문서: README e2e 규칙, CONVENTIONS live 읽기·e2e 규칙.
- 결과: 전 — PG 전체 실행 260 passed/3 failed, 261/2, 259/4(`sharing-defaults` 둘은 미실행), Playwright 52–56분, PG 홈 읽기(`read_attention_reflected` 완료) 최대 13.1–13.8초·≥5초 12–16개. 후 — C-M 계측 PG 전체 실행(시험 쪽 결함 둘, 이후 고침)에서 #177·#199·#255 모두 통과, 41.4분, ≥5초 읽기 2개·≥1초 12개; 최종 전체 실행(같은 트리, 연속): PG 2회·Turso 2회 모두 `267 passed`(PG 30.3분·34.7분, Turso 24.8분·24.8분), 목록 시험의 시간 초과 0. PG 홈 읽기 최대는 최종 두 실행에서 9.5초·11.1초(≥5초 읽기 2개·5개; 수정 전 12–16개), C-M에서는 13.84초(`overview-decision-usability:221`의 홈 읽기 하나가 13.8초 걸려 시험은 통과) — 읽기 배수는 사라졌고 읽기 자체의 비용은 남았다. 요약 `/tmp/ideapot-1313/final2-summary.tsv`, `C-M-results.md`(저장소 밖이라 지워질 수 있음).
- **13.13이 남긴 후보(아직 엔트리가 아님 — 엔트리 생성·범위는 오케스트레이터·사용자 몫):**
  - (i) 서버 쪽 홈 읽기 비용(S5: 제품 성능 엔트리): 사안별 차례 스냅샷(`crates/application/src/services/attention/mod.rs:268-306`, `~414`), PG `workbench_snapshot`이 `events`를 훑음(`crates/adapters/src/pg/topic_store.rs:~1863-1879`), 스냅샷마다 전역 배타 advisory 잠금(`:~1624-1640`), 앱 pool 5개(`crates/server/src/main.rs:~185`). 수정 뒤에도 사안이 수백 개면 읽기가 약 11–14초 걸린다. 후보 해법: 여러 사안을 한 번에·사안별 범위로 읽는 스냅샷, 읽기용 공유 잠금(커밋·따라잡기만 배타 — 13.6 advisory 잠금 설계와 겹침), pool 크기 설정화(운영 envelope 엔트리 11과 함께), `events` 인덱스(마이그레이션 규칙 적용; 12.25 EXPLAIN에서 지금 크기의 질의는 0.67 ms라 주된 비용이 아닐 수 있음). 이것은 PG 직렬화(짧은 트랜잭션이 끝없이 줄 섬 — 1초 넘는 트랜잭션·잠금 대기 줄 0)라 SQL 한 문장으로 설명되지 않는다. 버려진 읽기를 서버가 계속 계산하는지는 보지 못했다(앱에 요청 시작 로그가 없다 — 완료 때만 기록, `server/src/otel.rs` `observe_request`).
  - (ii) 다른 live 읽기에도 같은 "끝나지 않은 요청을 남기고 다시 보냄" 꼴: `use_resource` 기반 hook — `crates/web/src/home.rs:~151-161`(홈 사안 목록), `expert_records.rs:~764,~1004`, 사안 프레임 읽기. 특히 사안 프레임의 attention 읽기(`topic_frame.rs:~634-669`, `attention.rs:~1283-1292` `read_topic_attention`)는 적용 가능한 live 변경마다 진행 중인 run을 버리고 다시 시작하며 최소가 있으면 첫 읽기도 300 ms 기다린다. 변경이 300 ms보다 촘촘히 이어지는 동안(Turso의 프로세스 밖 기록은 250 ms tick) 목록은 `Loading attention items…`에 머물고 그 사이 생긴 항목은 프레임의 첫 적용 읽기에 들어가 알려지지 않는다("첫 적용 읽기는 알리지 않는다" 규칙과 일관됨; Turso `attention-surfaces` 플레이크의 메커니즘). 이 hook들에 single-flight와 첫 프레임 대체를 넓히는 방안; 같은 꼴이 실제로 요청을 쌓는지는 측정하지 않았다 [INFERENCE: 코드 모양].
  - (iii) F3: `HomeReads`는 읽기를 포기하지 않는다 — 끝내 답하지 않는 요청 하나가 그 페이지의 뒤 홈 읽기를 그 요청이 끝날 때까지 막는다(D1의 값). 클라이언트 시간 제한이 해법이나 새 요청을 보내면 막힌 연결 위에 또 하나가 쌓이는 D1과 반대라 설계가 필요하다.
  - (iv) 첫 홈 표시가 이제 이벤트 스트림의 첫 프레임 또는 3초를 기다린다(브라우저에서 재지 않음 [INFERENCE]: 프레임이 늦거나 안 오면 목록은 3초까지 `Loading attention items…`).
  - (v) Turso `experience-tracer.spec.ts:154` 실패 실행의 브라우저 로그에 `Uncaught RuntimeError: unreachable` 한 줄(wasm, 실패한 시험의 teardown 중 `ownerContext.close()` 시각). 백트레이스·panic 문구 없음, 실패한 실행의 트레이스 없음, HEAD 시기 코드 — 원인은 가리지 못했고 제품 결함으로 단정하지 않는다. 재현되면 새 항목으로.
  - (vi) 디스크 압박: 이 엔트리 중 `/mnt/build`가 100 %가 됐다(내부 docker 빌드 캐시 약 89 GB, ideapot e2e 이미지 층). `docker builder prune -af`로 비웠다(이미지·볼륨·다른 target은 손대지 않음). e2e 이미지를 빌드할 때마다 층이 더해진다 — 영구 해법은 Dockerfile 소유자의 `RUN --mount=type=cache` 또는 e2e 실행 뒤 prune이다(`mnt-build-maintenance` 메모 참고).
  - (vii) 다른 프로젝트의 cargo target(rustain-*)이 크지만 우리 것이 아니라 건드리지 않았다.
  - (viii) 경험 보고서의 reporter 접두사 교훈은 위 12.25 절에 이미 있다(반복하지 않음).
  - (ix) 13.8 hosted CI: 이제 e2e 안정성에 기댈 수 있으나 Playwright job의 runner 시간 제한은 넉넉히(PG 전체 약 30–35분, 수정 전 52–56분) 두고 `trace: retain-on-failure`를 쓸 수 있게 열어 둔다.

## Deferred from: epic-facilitation-initiative 2 progress for all AI jobs (2026-11-25)

- 바뀐 것(14.2, `wire` 등록·`application`·`web`·`server` test-kit·e2e·문서): 모델을 부르는 네 지점 모두가 14.1의 진행 스트림이다 — 질문(이의를 고른 질문 포함) `ask_topic_ai`, 요약 `generate_sharing_summary`, 폭과 깊이 점검 `check_topic_breadth_depth`, 문구 명료화 `suggest_wording_clarification`(이름·인자 그대로, 응답만 `ByteStream`). framing·magic·디코더·golden 무변경, `JobKindWire`에 `ShareSummary`·`BreadthDepthCheck`·`WordingClarification`, `JobFailureWire`에 `EvidenceChanged`·`NotRelated`·`NoWording`, 단계는 셋 그대로(`ContextAssembly`·`ModelWait`·`Recording`). 14.1의 `ask_progress.rs`는 작업 일반 `crates/web/src/job_progress.rs`(`job_stream`·`JobWork`·`JobSink`·`read_job_stream`·`ProgressLine`)가 됐고 test-kit hook은 `StageHook::after_stage(job, stage, probe)`다. 화면: 조립·모델 대기 문장은 공유(`ProgressContext`·`ProgressModel`, 14.1 키 이름만 바꿈), 저장 단계는 작업별(`ProgressSummarySaving`·`ProgressCheckSaving`·`ProgressWordingSaving`), 네 컨트롤의 바쁨 라벨은 `Working…`(`처리 중…`; 옛 `CheckingBreadth`·`WordingRequesting`·`WordingRecovering`은 K3r에서 지우고 번호를 당김). 진행 줄은 질문만 `Ask privately` 옆이고, 요약·점검·문구는 컨트롤 행 바로 **아래** 제 행(사용자 S5 재결정 "아래" — 패널 폼 행이 320×568에서 131px라 옆에 둘 자리가 없었음, 계획 K3b Notes의 B3 측정). 14.1 절 (e)는 이것으로 끝났다.
- (a) 요약 폼의 문장 하나가 바뀜(K2, 오케스트레이터 B6 판정으로 수용): 사전 판정을 코드로 바꾸면서 코드가 없는 문장은 일반 거절 `Unavailable` → 클라이언트 `"session unavailable"`이 된다(`job_progress.rs` `served_failure`). 그래서 요약의 저장소 장애 사전 판정(`routes.rs` `owned_ai_session`의 `persistence_failure(_, "session access")` → `sharing.rs` `summary_job`)이 보이던 `Not committed: session access unavailable. …`가 `Not committed: session unavailable. …`로 바뀌었다. 분류(기록되지 않은 거절, 입력 유지, 다시 시도)는 같고 점검·문구·질문 화면은 바이트 그대로이며, 옛 문장을 고정한 시험·문서는 없었다. 서버 거절 문장을 타입 분류로 옮길 때(epic-locale-completion) 이 다리와 함께 본다 — 위 14.1 절 (a)의 `served_failure`/`refusal_error` 문장 다리는 이제 세 새 코드(`EvidenceChanged`·`NotRelated`·`NoWording`, `failure_code`가 `machine_text`의 같은 바이트 문장과 비교)까지 넓어졌다.
- (a') 받아들인 것(K1·K2): 요약에서 세션에 없는 차례 id(위조)는 요청자 **자기** 세션 view 안에서 찾으므로 세션 판정 뒤라 `Progress(ContextAssembly)` 한 프레임 뒤 `Refused(NotFound)`다. 없는 id와 다른 구성원의 실제 차례 id는 바이트 단위로 같은 응답이다(서버 시험 `a_summary_of_a_qa_outside_the_session_is_refused_the_same_way_after_context_assembly`) — AD-8(없는 것과 범위 밖이 같은 바이트)과 맞고, 14.1 질문의 "고른 이의 없음"과 같은 종류다.
- (b) test-kit 표지의 한계(S8): `[ip-test:model-timeout]`은 작업마다 요청자 쪽 칸에서만 찾는다(`test_model.rs` `requesters_text` — 질문 문장, 점검의 요청 영역 이름, 요약의 고른 Q&A 질문). 문구 명료화는 요청자 글이 없어 **결정 문구 칸**(`wording_clarification_fields`, 문구를 제안한 구성원의 글)에서 찾고, `[ip-test:slow-stages]`는 hook이 있을 때만(`ai_stage_hook.is_some()`) 읽은 **사안 제목**에서 찾는다 — 둘 다 고정물 전용이다. 사안 제목·목적은 prompt에서 틀이 없어서 그 안에 머리 문자열과 표지를 쓴 사안 주인은 그 사안의 점검·요약에도 표지를 만들 수 있다(14.1 질문과 같은 한계, test-kit 전용 — 운영은 hook `None`이고 OpenAI 어댑터는 표지를 모름; `rg -n 'ip-test:' crates --glob '!crates/server/src/test_model.rs'` 0건 전제는 그대로).
- (c) K3b 측정의 작은 이동: 문구 재확인 행(`#wording-clarification-recover`)만 진행 중 컨트롤이 0.17px(영어)·0.58px(한국어, 320×568) 올라가고 아래 내용 이동이 그만큼 작다(37.52/37.11px). ±1px 안이라 통과했고, 재확인 블록 위의 어느 요소가 누를 때 줄어드는지는 재지 않았다 [INFERENCE].
- (d) 좁은 폭 여유: 한국어 점검 저장 문장 `점검 결과를 확인하고 저장하는 중`은 320×568 패널 폼(줄 폭 131px)에서 두 줄(37.69px, PG·Turso 측정)로 들어가지만, 첫 줄 `점검 결과를 확인하고`의 여유는 약 7px뿐이라고 추정했다(글꼴 측정 아님). 한글 글꼴·크기·패널 안쪽 여백이 바뀌면 세 줄이 되어 S5의 "두 줄 이하"를 넘을 수 있다 — 그런 변경 뒤에는 `progress-all-jobs.spec.ts`의 배치 측정을 다시 본다.
- (e) 해소(K4-e2e): e2e helper 이름 정리를 마쳤다 — `decodeAskFrames`→`decodeJobFrames`, `AskFrame`→`JobFrame`, `askDirectly`→`jobDirectly`, `askLayout`→`progressLayout`(`experience-report.mjs:313` 주석 포함)이고 별칭은 없다. `askSession`·`askRefusal`은 질문 전용 단언(Q&A 착지·질문 문장·패널 알림 먼저)을 더하므로 `jobSession`·`jobRefusal` 위의 함수로 남겼다.
- (f) 해소(O1, 2026-11-26): EXPERIENCE 「AI 작업 진행」 행(`EXPERIENCE.md:196`)의 단계 예시를 구현한 세 단계(맥락 조립, 모델 대기, 확인과 저장)로 고쳤다(14.1 절 (b)).
- (g) 14.5용 AD-10: 이 엔트리도 차감 시점과 방식을 바꾸지 않았다 — 요약·점검·문구도 질문처럼 **성공 뒤** 차감(`decide_compose_summary`·`decide_breadth_depth_check`·`decide_wording_clarification`, commit 때)이고, 페이지를 떠나도 작업은 끝나 차감된다. 위 12.24 절 "14.5용 AD-10 조정 기록"과 14.1 절의 재확인 그대로이며, 14.5가 선차감으로 바꾸면 세 작업의 "No question was used"류 문장도 함께 본다.
- (h) 받아들인 배치(S5 재결정): 진행 줄이 도는 동안 그 아래 내용이 줄 높이만큼(한 줄 18.84px, 두 줄 37.69px) 내려간다 — 사용자가 약 38px까지 받아들였고, 쉬는 줄은 높이 0이다(빈 상태 요소는 늘 마운트). 요약·점검·문구 버튼은 평소·바쁨 라벨이 한 격자 칸을 나눠(`ActionControl`의 `steady`, `data-idle-label`·`data-busy-label`) 상자가 바뀌지 않는다. `Ask privately`에는 주지 않았다 — 그 라벨은 측정한 모든 폭에서 줄바꿈되지 않고 14.1 마크업이 바이트 고정이다; 질문 라벨이나 폭이 바뀌어 줄바꿈되면 같은 opt-in을 준다.
- (i) 교훈(K3·K3r 분리): 카탈로그 키의 쓰는 곳을 없애면 그 변형은 `cfg(test)`의 `EXAMPLES`에서만 만들어져 rustc `dead_code`가 두 clippy 관문을 깨뜨린다(`#[allow]` 금지). 그래서 "쓰는 곳 없앰"과 "삭제·번호 당김"을 다른 배치의 관문으로 나눌 수 없다 — 14.2는 오케스트레이터 결정으로 K3r를 K3 직후 같은 세션에서 돌려 관문을 함께 통과시켰다. 다음에 키를 지우는 계획은 두 단계를 한 관문 안에 둔다.
- (j) 리버스 프록시·버전 어긋남(위 14.1 절의 R141 F5 두 줄)은 이제 네 엔드포인트 모두의 사실이다: 각 응답은 버퍼·heartbeat 없는 `application/octet-stream`이고 가장 긴 침묵은 모델 시간 제한(60초)까지, 캐시된 옛 클라이언트·롤백된 서버는 결과 불명(서버는 그 사이 commit·차감). 파일럿 준비 엔트리 2·11의 TLS 프록시·배포·롤백 점검이 요약·점검·문구도 한 번씩 확인한다.
- (k) 연결 예산: 진행 스트림 POST는 작업 동안(길어야 약 60초) 연결 하나를 잡는다. 한 페이지에서 패널 작업 하나(`assistant.pending`이 패널 안을 하나로 묶음) + 문구 요청 하나 + SSE + live 읽기가 동시에 열릴 수 있어 13.13의 HTTP/1.1 호스트당 6연결 교훈에 다가간다 [INFERENCE: 측정하지 않음]. 새 동시 작업은 허용하지 않았다; 연결이 모자라는 증상이 보이면 이 줄에서 시작한다.
- (l) 관측(epic-observability 몫, 14.1 절의 F8 확장): 네 작업 모두 거절까지 HTTP 200 스트림이라 상태 코드로 거절을 셀 수 없고(코드는 마지막 `Completed` 안), spawn된 작업은 요청 span에 붙지 않는다(`job_progress.rs` `job_stream`의 `tokio::spawn`).
- (m) 14.1 A4(경과 `"{seconds} s"`의 단위 풀어 쓰기)는 S6대로 하지 않았다 — 위 14.1 절 마지막 줄과 12.25 절 후보 (l)이 그대로 남는다.
- (n) 받아들인 계획 이탈(K4-e2e, 오케스트레이터 판정): 시험 5(모델 시간 초과)는 e2e에서 점검과 문구만 다룬다. 요약의 표지는 고른 Q&A 질문에서 찾는데(`test_model.rs` `requesters_text` → `summary_questions`) 표지가 든 질문은 질문 작업(`asked_question`)에서 먼저 시간 초과가 나 Q&A가 기록되지 않아 고를 수 없다. 질문에 `\n\n관점 기록:\n`을 넣어 `asked_question`을 일찍 끊는 우회는 고정물 프레임의 문서 없는 약점에 기대므로 쓰지 않았다. 요약의 모델 실패·결과 불명은 서버 시험 `ai_jobs_progress_access`와 웹 단위 시험(K3)이 덮고, e2e의 요약은 시험 2·4와 이전된 스펙이 덮는다. 요약 e2e 시간 초과가 필요해지면 고정물이 요약용 별도 표지 칸을 갖게 하는 제품(test-kit) 변경이 먼저다.
- (o) 보안 리뷰 F2(R142, 수락): 14.1 F8의 비용 증폭·가드 점유는 이제 네 작업 모두의 사실이다. 각 작업은 모델 호출 동안(최대 어댑터 시간 제한 60초) `acquire_command_guard` 슬롯을 쥐고, PG는 가드 풀 기본이 주 풀 × 4 = 20(`adapters/src/pg/topic_store.rs:45-56`, `:336-370`)이라, 명령 id가 다른 작업 POST를 20개쯤 보내고 바로 끊는 스크립트 구성원은 spawn된 작업이 끝날 때까지(약 60초) 모든 사용자의 가드가 필요한 명령을 저장소 오류로 거절시킬 수 있다. 스트리밍이 더한 것은 클라이언트가 연결을 열어 두지 않아도 된다는 점이다. 구성원별·세션별 동시 작업 상한은 14.5(차감 규칙)·운영 envelope 엔트리가 정한다 — 14.2는 코드를 바꾸지 않았다.
- (p) 수락한 시험 공백(R142, UX NIT 1): 새 경과 초 틱(문구 프레임의 `use_resource` 틱, 두 새 폼의 `use_waited`)이 올라가는지(`N s` → `N+1 s`)는 e2e가 보지 않는다(형식 `^\d+ s$`만 단언; 느린 단계가 1.2초라 틱을 안정적으로 볼 수 없음 — 더 긴 표지가 필요). 틱 코드가 멈춰도 시험이 통과할 수 있다. 같은 이유로 `privateSession`(`support.ts`)은 `performance.getEntriesByType("resource")`에서 `load_topic_ai_reflected` 주소를 찾는다(Intent NIT 4 [INFERENCE]: Chromium은 앞쪽 250개를 남기므로 첫 읽기는 남는다 — 어긋나면 페이지당 첫 요청 주소를 한 번 저장하는 방식으로 바꾼다).
- (q) 검증하지 못한 환경(R142 UX): Playwright 프로젝트는 Chromium뿐이다. `steady` 버튼의 `content: attr(...) / ""` 대체 경로(Safari 17.4 미만·Firefox 128 미만은 첫 `content` 선언 + `visibility:hidden`)가 WebKit·VoiceOver에서 숨은 라벨을 접근성 이름에서 빼는지, 강제 색상·200/400% 확대는 시험하지 않았다(320×568 측정이 reflow를 덮음). 사람의 보조기술 확인(14.1의 Chrome 스크린 리더 확인 항목과 함께)이 남아 있다.

## Deferred from: epic-pilot-readiness 14 home read cost (2026-11-26)

- 변경: PG projection 읽기는 따라잡혔으면 `READ ONLY` 트랜잭션의 공유 ledger barrier 아래에서 버전 행을 쓰지 않는다. 뒤처졌으면 공유 트랜잭션을 닫고 배타 barrier에서 따라잡는다. commit·원장 쓰기·`load_events_after_global` replay는 배타 그대로다. 전체 홈 attention 읽기에 서버 20초 시한과 기존 `unavailable` 거절을 두었고, 홈 사안 목록·전문가 요청 두 목록·사안 프레임 패널 읽기는 `live_updates::ReadFlight` single-flight를 쓴다. 홈 attention의 `HomeReads`는 유지한다.
- 측정(350개 사안·동시 방문 3명, 초): M0 중앙값 조용함 18.04 / 쓰기 중 17.84, M1 0.78 / 0.81, 최종 0.673 / 0.686; 최종 짝 기준선 8.317 / 8.236이다. 중앙값과 최대 띠 모두 M0와 짝 기준선 각각의 50% 이하(S7). M0 전체 PG 홈 읽기 최대 12.45초, 5초 이상 5개; 최종 PG 두 실행의 최대 0.912 / 1.076초, 5초 이상 0 / 0개, 1초 이상 0 / 1개였다. 두 PG와 Turso 전체가 각각 275 passed. 원자료와 재실행 도구는 저장소 밖 `/tmp/ideapot-1314/`에 있어 삭제될 수 있다.
- S2: 주 pool은 5를 유지한다. M0·M1 표적 실행과 기준 전체 실행에서 pool timeout·slow acquire 신호는 관찰되지 않았다. 운영 envelope 엔트리 11이 실제 부하와 pool 설정을 다시 판단한다.
- S3: 인덱스와 마이그레이션은 추가하지 않았다. 12.25 EXPLAIN에서 현재 크기의 `events` 질의는 0.67 ms였고, M0에서 `synchronous_commit=off`는 350개 사안의 단독 읽기를 4.86초에서 1.31초로 줄였다. 쿼리 규모가 달라지면 색인 필요성을 다시 측정한다.
- K1b는 S1의 측정 기준에 따라 생략했다(M1 0.78 / 0.81초 < 2.5초). 사안별 스냅샷을 묶고 PG·Turso에서 여러 사안을 한 번에 읽는 설계는 계획 Design Notes 「K1b」에 남아 있다.
- S5 범위 밖: 내비게이션 사안 목록과 프레임의 사안·workbench 읽기는 새 공용 helper로 옮기지 않았다. 다른 읽기까지 같은 보장이 필요하면 각 hook의 재시작·복구 의미를 먼저 확인한다.
  - 리뷰 관찰 [INFERENCE]: 사안 읽기(`topic_frame.rs` `use_topic_read_from`)와 workbench 읽기(`workbench.rs` `use_resource`)가 알림마다 재시작되고, 거절 복구의 프레임 래치는 둘의 성공도 기다린다. 관련 알림이 각 응답보다 빠르게 계속 오면 패널 읽기는 복구돼도 프레임 전체가 알림이 멈출 때까지 가려질 수 있다. 13.14 S5에서 이 두 hook은 범위 밖으로 정했다. 수정할 때는 거절 이후의 올바른 복구 요청만 래치를 풀게 하면서 연속 알림 중 성공을 적용하는 회귀 시험이 필요하다.
- F3 제한: HTTP 시한이 되면 읽기 future는 버려지지만, 이미 실행 중인 PostgreSQL 문장은 끝난 뒤 rollback과 pool 반환이 진행된다. K2의 인메모리 permit 시험과 K1 PG 시험은 정리를 확인했지만 시한 뒤 1초 이내의 실제 DB 정리를 직접 증명하지는 않았다.
- 13.13 절 (i)·(ii)·(iii)의 후보는 각각 13.14의 PG 빠른 읽기, 지정된 hook의 single-flight, 서버 홈 읽기 시한으로 다뤘다. 기존 기록은 당시 관측값으로 유지한다.

## 12.25 이월 후보의 소유권 결정 (2026-11-27)

- 위 12.25 절의 발견과 측정값은 당시 기록이다. 사용자 S1=A: 12.26 **(g,h)**는 양방향 키보드 포커스 링과 320×568 루트 스크롤만 다룬다. 완료 후 13.8을 실행한다.
- 함께 구현하지 않는 이유와 목적지: 확인 흐름·요약 배치·재확인 이동 **(a,e,o) → 12.27/S2**; 권한 내 자료 제목과 반복 라벨 **(b) → 12.28/S3**; 버전·시간 단위·메타 낭독 경계 **(c,l,p) → 12.29/S4**; 모바일 내비와 머리글 공간 배분 **(j,m) → 12.30/S5**; 서로 다른 결과 수명·착지와 빈 상자 **(d,i,n) → 12.31/S6**; 별도 역할별 증거와 게이트 **(f,q) → 12.32/S7**. 각각 별도 설계·검증 범위이며 S2–S7은 답하지 않았다. **(k) → 13.13 완료**, 재개하지 않는다.

## 11.4 connector 범위 이월 (2026-12-14)

- 좁힌 재허용의 자동 재결합: 철회된 범위의 자료는 같은 범위를 다시 허용해야 표시가 닫힌다. 더 좁은 접두사를 새로 허용해도 그 범위 안의 자료를 자동으로 다시 묶지 않는다(자료의 `grant`는 등록 때의 허용 하나를 가리키고, 재결합은 별도 결정·이벤트가 필요하다). 필요가 확인되면 재결합 명령과 감사 기록을 새 범위로 인셉션한다.
- 구성원별 원본 권한: 허용 범위는 사안 단위이며 연결은 운영자 소유 자격 증명을 쓴다. 허용 범위 안의 문서를 구성원 본인이 원본에서 읽을 수 있는지 확인하려면 OIDC(DF-3)·구성원별 secret 저장이 먼저다. 그 전에는 사안 구성원이면 허용 범위의 모든 주소를 미리보기·등록할 수 있다.
- 범위 철회 attention: 범위가 철회돼 자료가 `Connector scope revoked`가 돼도 등록자와 인용한 구성원에게 attention 항목이나 알림은 가지 않고 S-05 표시와 인용 거절만 있다. 엔트리 11.11(connector attention)에서 철회를 항목으로 올릴지 정한다.

## 11.5 connector 공유·파생 경계 이월 (2026-12-14)

- 사본 확인은 UI 한정이다: S-04의 `I am giving the members I choose a copy of this material…` 체크는 브라우저에서 선택·받는 사람·미리보기가 바뀌면 풀리는 등록자 본인의 확인이며 와이어·이벤트에 남지 않아 영속 기록이나 감사 근거가 아니다(인가는 서버의 미리보기 토큰). 확인을 감사해야 하면 새 이벤트와 golden이 필요하므로 별도 엔트리로 인셉션한다.
- 전문가 교환의 근거 turn 계보: 사람 간 전문가 교환(expert exchange)이 기록한 근거 turn이 connector 자료에서 나온 AI 출력인 경우의 connector 계보는 분류하지 않는다. 지금은 기록된 계보(자료 인용·개념 출처·공식 기록·초안)만 닫힌 표지로 판정하고, 이 경로는 기존 동작 그대로다.
- 채널 경계 변형: 원본 경계는 구현된 두 값(`PublicWeb`, `ConnectionInternal`)의 닫힌 enum이다. Slack·Teams 같은 채널 경계(대화방·스레드 단위 비공개 등)의 변형과 그 미리보기 문구는 해당 connector 엔트리(11.9)와 함께 추가한다.
- Dispute lineage entries of a stored generated draft keep only the relation event id, so they are judged against the current claims, not the recorded claim versions. Resolving them as recorded needs a lineage format and digest change.

## 11.6 connector 새로고침 이월 (2026-12-15)

- 버전 간 diff: S-05는 두 버전 표지와 관찰된 새 본문 보기만 제공한다. 줄 단위 diff와 변경 요약은 Git 원본(11.8)과 함께 다룬다.
- 수동 상실 보고 닫기: 구성원이 `ReportMaterialAccessLost`로 직접 보고한 접근 상실을 닫는 경로가 없다. 새로고침의 `MaterialAccessRestored`는 새로고침한 등록자 본인의 보고만 닫는다. 수동 보고를 닫는 UI와 규칙(누가 닫는지, 다른 보고자의 열린 상실과의 관계)은 별도 엔트리로 인셉션한다.
- 회복의 맥락 의미: 모든 connector 자료가 `Registrant`인 지금은 회복이 원인이 아니며 사안 맥락·재검토·AI stale을 되돌리거나 만들지 않는다. TopicMembers 대상의 connector 자료가 생기면 접근 회복이 다른 구성원의 맥락에 미치는 영향을 그때 다시 정해야 한다.
- 새 버전·접근 상실·회복의 attention: 새 버전 관찰, 열린 상실, 회복은 S-05에만 보이고 attention 항목이나 알림 묶음은 없다(알림은 기존 `ChangeKind::Material`뿐이다). 이 fold 사실(`pending_upstream`, 열린 상실, 회복)을 입력으로 쓰는 attention은 엔트리 11.11이 만든다.
- 원본 삭제와 거절의 구별: 401·403·404·410은 구별하지 않고 하나의 고정 사유로 기록한다. S-05의 철회 안내는 그래서 삭제와 거절을 가리지 않고 등록자 자신의 상실이 열려 있으면 보인다. 구별이 필요하면 사유 변형과 golden이 필요한 별도 엔트리다.
- 예약·백그라운드 새로고침: 새로고침은 등록자가 누를 때만 한다(D3). 주기적 갱신은 시스템 행위자와 예산 모델이 필요하므로 이월한다.
- The `connector_refresh` conformance scenario appends one event at a time; a commit-fault injection that proves a combined restoration and observation batch rolls back whole on PG and Turso is not covered beyond the commit port's own atomicity scenarios.

## 11.7 connector Git 문서 이월 (2026-12-15)

- 실제 Git 호스트 hitl smoke: 어댑터와 e2e는 `connector-fake`의 가짜 Git 호스트만 읽는다(D9). GitHub·GitHub Enterprise Server 호환, 특히 `commits/heads/{branch}`·`commits/tags/{tag}` 형식이 commit 조회에서 실제로 받아들여지는지는 DF-3 뒤 smoke로 확인한다. Gitea 등 다른 호스트의 호환은 주장하지 않는다.
- 호스트가 저장소 안 symlink를 따라가면서 응답 `path`에 요청 경로를 그대로 적고 `type: file`과 대상 파일의 바이트를 돌려주는 경우: 어댑터는 `path` 불일치, 파일이 아닌 `type`, 지원하지 않는 응답 형태(size 없음, base64가 아닌 encoding, 잘못된 객체 id)를 거부하지만 이 경우는 응답만으로 구별할 수 없다. 제품이 주장하는 것은 검사에 걸린 응답은 디코드·저장·표시하지 않는다는 것까지다. 운영자는 경로 접두사 grant에 기대기 전에 호스트가 저장소 안 symlink를 `type: symlink`(또는 대상 경로)로 돌려주는지 확인해야 하며, 그렇지 않은 호스트에서는 `/docs/` grant가 `/docs/` 안 링크를 통한 범위 밖 파일 읽기를 막지 못한다. 실제 호스트 smoke는 계속 이월한다(위 항목).
- 1 MiB 초과 파일: contents 응답이 `encoding: none`이 되는 파일은 `TooLarge`다. raw media type으로 읽는 경로는 만들지 않았다.
- Git LFS 객체 가져오기: LFS 포인터는 `LfsPointer` 미확인 사유로만 닫는다.
- 저장소 안 symlink 허용: 접두사 안에서 접두사 안으로 가는 symlink도 `NotAFile`이다. 허용하려면 대상 경로의 범위 판정과 존재 oracle 검토가 먼저다.
- 저장소 visibility 기반 경계: Git 자료의 원본 경계는 항상 `Connection-internal document`이며 공개 저장소를 `Public web`으로 판정하지 않는다.
- 브랜치·tag 선택 목록: 구성원은 참조 이름을 직접 입력한다. 목록 API와 이름 자동 완성은 없다.
- 이름이 바뀐 저장소: 3xx는 따르지 않고 `InvalidResponse`다. 운영자가 설정을 고친다.
- 제공자 웹 링크: 저장소 URL·commit URL·blob URL은 표시하지도 저장하지도 않는다.
- 비 UTF-8 문서와 `.md`·`.markdown`·`.txt` 밖의 형식(`.rst` 등).
- Git 새로고침·채택은 11.8이다. 그 전까지 `Refreshing a Git document is not available yet.`로 거절하고 S-05는 새로고침 동작을 보이지 않는다.
- Git 등록의 성공은 폼 밖 결과 줄 `Git document registered.`가 말하고 포커스를 받는다. 온라인 자료처럼 새 기록으로 포커스를 옮기는 착지(Landing)는 하지 않는다. 두 입력의 착지를 하나로 맞추려면 등록 재시도 소유를 폼 저장소로 옮기거나 페이지 상태가 착지를 알려야 한다.

## 11.8 connector Git 문서 버전 이월 (2026-12-15)

- 줄 안·단어 단위 강조: 비교 화면은 줄 단위 행(`changed` 행은 삭제 줄과 추가 줄의 쌍)만 보이고 한 줄 안에서 바뀐 부분을 표시하지 않는다.
- 임의의 저장된 두 버전의 diff: 읽기는 사용 중인 버전과 대기 중인 최신 관찰 하나만 비교한다. 버전 이력의 임의 두 버전, 채택한 버전끼리의 비교는 없다.
- 큰 문서의 부분 diff: `version_diff.max_lines`·`max_changed_lines`를 넘으면 행 없이 이유만 보인다. 구간 단위 부분 diff나 접힌 구간을 펼치는 동작은 없다.
- tag 이동과 SHA 고정 자료의 원본 확인: tag·commit으로 고정한 자료는 추적하지 않으므로 tag가 다른 commit으로 옮겨졌거나 commit이 원본에서 사라졌는지 확인하지 않는다.
- 이름 변경·이동 추적: 경로 삭제·이름 변경·이동은 접근 상실이며 새 경로를 따라가거나 제안하지 않는다(범위 밖 이름 oracle 금지). 범위 안 새 경로를 제안하려면 접두사 판정과 존재 oracle 검토가 먼저다.
- `compare`의 404·422가 "검토 commit이 원본에 없음"이라는 가정과 실제 호스트 확인: 어댑터는 head 조회가 성공한 뒤의 compare 404·422와 `behind`·`diverged`를 검토 버전 소실로 기록한다. 접근을 404로 가리는 호스트에서는 이 가정이 맞지 않을 수 있고, 5xx·시간 초과·알 수 없는 상태는 상태 불변이다. GitHub·GitHub Enterprise Server에 대한 hitl smoke(D9)에서 compare·경로 이력의 실제 응답을 확인한다.
- 경로 이력의 부모 의미: 가짜 호스트의 `commits?sha=&path=`는 GitHub처럼 병합의 모든 부모를 따라간다(어느 부모와도 다를 때만 그 경로를 바꾼 commit). 첫 부모만 따라가는 호스트나 설정에서는 병합으로 들어온 변경이 '최신'에서 빠지거나 다른 commit이 최신이 될 수 있다. 실제 호스트 smoke에서 확인한다.
- 검토 버전 소실의 알림: 소실·복귀는 S-05 등록자 화면에만 보이며 attention 항목이나 알림 묶음이 없다(11.11).

## 11.9 connector Slack 대화 이월 (2026-12-15)

- 실제 Slack hitl smoke와 scope 확인(11.14): 어댑터와 e2e는 `connector-fake`의 가짜 Slack 워크스페이스만 읽는다(D9). `conversations.info`·`conversations.replies`·`conversations.history`·`users.info` 응답 모양, `ok:false` 오류 코드 대응, 429·`Retry-After`, 그리고 runbook의 bot scope(`channels:read`, `groups:read`, `channels:history`, `groups:history`, `users:read`)만으로 이 네 호출이 실제로 되는지는 실제 워크스페이스 smoke에서 확인한다. 그 전에는 실제 Slack 호환을 주장하지 않는다.
- Teams: 11.10은 이 연결 계획에서 뺐다. 대화 명령은 연결 kind에 중립이지만 Teams 연결·어댑터·범위 본문(`team id/channel id`)·경계 규칙은 만들지 않았다.
- grant의 채널 표시 이름: S-05 채널 선택지는 grant의 채널 id(`Channel {id}`)로만 보이고 이름은 미리보기에서 Slack 관찰로 처음 보인다. grant에 표시 이름을 두려면 grant 이벤트·golden 변경이 먼저다.
- Slack Connect 외부 공유 채널과 Enterprise Grid 조직 범위: 두 경우를 구별해 처리하지 않는다. 외부 공유 채널은 다른 조직 구성원의 메시지를 담을 수 있으므로 경계 표지와 경고를 따로 정해야 하고, Grid는 워크스페이스 간 채널 id와 권한 모델이 달라 연결 설정부터 다시 정해야 한다.
- 시간 창 안 답글 가져오기: 시간 창은 최상위 메시지만 가져오고 답글은 개수 줄로만 드러낸다(요청 수가 메시지 수에 비례하는 것을 피한다). 필요한 스레드는 따로 등록한다.
- blocks·파일 내용·canvas·huddle 렌더, 첨부 이름 표시: 파일은 개수 줄만 남기고 blocks는 읽지 않는다.
- 경계 전환의 자동 재기록: 새로고침에서 공개와 비공개 사이 전환을 관찰하면 이벤트 없이 `boundary_changed`로 알리고 등록자가 다시 등록해야 새 경계가 기록된다. 전환을 관찰 사실로 기록하는 11.6 확장은 만들지 않았다.
- 표시 이름이나 채널 이름 변경만으로 생기는 새 버전 관찰의 완화: 이름 변경도 본문이 바뀌므로 새 버전으로 관찰된다. 이름만 바뀐 경우를 걸러 내려면 본문 digest와 별개의 판정이 필요하다.
- 메시지 속 동의의 단어 단위 탐지: 하지 않는다(CAP-21). 키워드·휴리스틱·AI 어느 것도 동의 표현을 읽지 않으며 이 결정은 이월이 아니라 영구 제외다. 추가 요구가 생겨도 별도 결정 없이 만들지 않는다.

## 11.11 connector 변경 attention 이월 (2026-12-15)

- Slack 경계 전환의 attention: 공개와 비공개 사이 전환(`boundary_changed`)은 기록되는 사실이 없어 attention 항목이 없다. 항목으로 만들려면 11.6 관찰 사실을 경계 전환까지 확장해 기록한 뒤 항목화해야 한다.
- 새 공유 직후 받은 사람의 목록: 항목은 읽을 때 파생하고 attention 목록은 `Share`를 구독하지 않으므로, 새로 공유받은 구성원은 다음 `Material`·`Topic` 알림이나 다시 열 때 항목을 받는다(공유 중지는 기존 `access_recheck`가 즉시 지운다).
- 외부 통지(D6): 메일·push·webhook 없이 제품 안 attention만 있다.
- 항목 종류별 끄기: 다섯 connector 항목은 기존 "Changes that affect you" 한 묶음의 즉시·하루 요약 설정을 따르며 종류별로 끄는 설정은 없다.
- 해소 기록(11.11): 위 이월 항목 중 11.4 절의 "범위 철회 attention", 11.6 절의 "새 버전·접근 상실·회복의 attention", 11.8 절의 "검토 버전 소실의 알림"은 11.11이 전달했다. 등록자(와 철회·접근 상실은 공유받은 구성원)의 홈·사안 attention 목록에 항목 다섯 종류(새 버전, 검토 버전 소실, 접근 상실, 범위 철회, 미확인)로 올라오고, 알림은 기존 `ChangeKind::Material`·`Topic` 흐름을 쓴다. 해당 항목들은 11.11 이전 기록이며 더는 열린 이월이 아니다.
- 11.11 뒤 여전히 열린 세 경우(항목이 없다): (1) 일시 실패 — 5xx·시간 초과로 끝난 새로고침·가져오기는 기록되는 사실이 없어 항목이 없고, 시도 이력을 저장하는 결정이 먼저다. (2) 다른 구성원의 수동 상실 보고 — `ReportMaterialAccessLost`로 직접 보고한 상실은 connector 항목을 만들지도 닫지도 않는다(기존 인용 주장 항목만; 위 11.6 "수동 상실 보고 닫기"가 그대로 남는다). (3) 연결 설정 삭제 — 운영 설정에서 연결이 사라진 것을 감지해 항목으로 올리는 경로가 없다. 이 셋은 위 11.11 절의 Slack 경계 전환 항목(기록되는 사실이 없어 항목이 없음)과 원인이 달라 따로 둔다.


## 8.2 stream checkpoint 이월 (2026-12-16)

- 8.10 인계: 8.10은 이 파일 형식을 읽기만 한다. 재사용점은 `ideapot_application::checkpoint`(`SignedStreamCheckpoint::decode`, `signing_bytes`)와 `ideapot_adapters::signing_key::verify_stream_checkpoint`이다. 신뢰 디렉터리(`<key_id>.pub`, `<key_id>.window`) 적재와 활성 구간 판정은 지금 `crates/cli/src/checkpoint.rs`의 비공개 `Trust`에 있으므로, 8.10이 같은 판정을 쓰려면 먼저 공용 위치로 옮겨야 한다(규칙을 복제하지 않는다). `StreamCheckpointReadPort`는 cutoff 시점의 stream별 마지막 행만 돌려주므로, 서명 이후 추가분의 구간·처음 불일치한 stream·체인 재계산은 8.10이 새 읽기와 기존 `decode_rebuild_row` 검사를 붙여 만든다. 8.2는 DB 대조·변조 위치·서명 이후 구간 진단을 만들지 않았다.
- 전날 cutoff 대비 역행 확인: `verify`는 한 파일만 보므로 cutoff가 전날보다 낮아졌는지는 알지 못한다. 지금은 운영자가 서명 전에 확인하고(runbook), 자동 확인은 8.10의 몫이다.
- 키 구간과 보존: 키의 활성 구간은 trust 디렉터리의 선택 파일이고, 구 공개키를 마지막 파일의 만료 전에 지우지 않는 일은 `prune`이 출력하는 `keep-until`을 읽는 운영자의 절차다. 도구가 공개키를 지우거나 만료를 예약하지 않는다.
- 만료 실행: `checkpoint prune --apply`는 운영자가 매일 실행한다. 제품 안에 스케줄러나 daemon 작업을 두지 않았고(D58), 만료 전용 삭제 권한과 저장소 규칙(태그 변경·삭제 제한)은 호스팅 서비스에서 운영자가 설정한다.
- 정직한 한계: 태그를 지워도 호스팅 서비스의 도달 불가능 객체·캐시·fork·기존 clone의 물리 소거는 보증하지 않는다. 그래서 checkpoint는 본문이나 그 해시를 싣지 않는다. 보관소 관리자와 서명자가 함께 악의적이면 가용성·완전성을 보장하지 못한다.
- 실제 파일럿 발행, 오프라인 키 보관, 별도 private 저장소 권한·ruleset, 일일 운영 기록의 첫 실측은 운영자의 몫이며 구현 또는 실측 완료로 기록하지 않았다.
- 잔여 한계(검토 반영): 게시되는 체인 끝 해시는 canonical 이벤트 payload(일부 이벤트는 본문 텍스트나 내용 해시를 인코딩한다)에 대한 약속이므로, 다른 이벤트 필드와 직전 해시를 이미 아는 사람은 후보 본문을 tail과 대조해 볼 수 있다. checkpoint는 독립된 본문·본문 digest를 싣지 않을 뿐이며, 만료로 이미 게시된 tail의 이 성질을 되돌릴 수 없다.

## 8.10 verify-ledger 이월 (2026-12-16)

- 8.5 인계: `verify-ledger`는 저장소별 실삭제를 보증하지 않는다. 성공은 서명된 prefix가 서명 이후 변조되지 않았다는 뜻일 뿐이며, 삭제된 원문·의존 본문이 사라졌다는 증거가 아니다. 8.5는 삭제 증거를 이 명령의 출력(`signed_through`, `unattested_*`)에 얹지 않고 별도 확인으로 만든다.
- 8.6 인계: 첨부 blob 버전의 소실 확인은 이 명령 밖이다. 명령은 ledger 행의 payload·사슬만 읽으며 blob 저장소를 읽지 않는다.
- 8.7 인계: 복구 후 이 명령을 돌려도 복구가 삭제 효과를 내구 반영했다는 증거가 되지 않는다. 복구된 DB가 옛 checkpoint와 함께 통째로 되돌려졌는지는 `--previous`로 받은 더 최근 파일이 있을 때만 드러난다. 복구 게이트로 쓰지 않는다.
- 8.8 인계: 삭제 완료 판정은 `verify-ledger` 통과를 입력으로 삼지 않는다. 서명 이후 구간 `(C,H]`은 국소 무결성만 확인되고 서명 신용이 없다.
- 8.12 인계: 통합 e2e는 파일럿 프로필의 PG와 Turso 양쪽에서 같은 합성 원장으로 서명 prefix·append·변조·서명 위조 네 경우를 `verify-ledger` 출력 줄과 종료 코드까지 확인한다. 합성 실행은 파일럿 증거가 아니다.
- 잔여 한계: 통째로 다시 쓴 prefix는 서명된 tail 위치(`tail`)로만 국소화되며 어느 과거 이벤트가 바뀌었는지는 알 수 없다. 마지막 서명 이후에만 걸친 일관된 재작성·삭제는 탐지되지 않는다. 유효한 서명은 최신성을 증명하지 않고, `--previous`는 함께 준 두 파일 사이의 역행만 본다.
- 운영자 몫: 실제 외부 슬롯에서 받은 파일로 한 첫 실행, 전날 파일로 한 `--previous` 실행, 사본에서의 실패 경로 리허설은 구현 완료로 기록하지 않았다.
- 새 파일 형식 버전이나 온라인 checkpoint 탐색은 만들지 않았다. 최신 발행 여부를 알려면 별도 설계가 필요하다.

## 8.4 connector 삭제 추적 이월 (2026-12-17)

- 8.5 인계: connector 자료의 제거 대상은 `RemovalKind::OnlineNormalizedText`(모든 버전의 정규화 본문·출처 표지·대화 범위 라벨·등록 시 제목·위치)와 `ObservedUpstreamText`(채택 여부와 무관한 모든 관찰 본문과 그 표지)다. 관찰 본문은 채택하면 새 `ContentRef`로 다시 쓰이므로 채택된 관찰의 원래 본문도 저장소에 남는다. 8.5는 목록의 모든 대상을 지워야 한다. 인용 파생물(`RemovalTargets::derivatives_visible_to`)은 ID 목록일 뿐이며 지우는 대상이 아니다.
- 8.8 인계: 인용 파생물(주장·반론·논쟁·개념·관계·연결·결정 문구)은 구성원이 쓴 기록이라 막지도 제거하지도 않는다. 완료 판정은 이 목록을 "남은 사본"으로 세지 않는다. 요청은 원격 원본에 아무것도 하지 않으며(fetch 포트를 부르지 않음) 원격 삭제·접근 상실·복원·철회는 요청과 별개의 사실이다. 원격 원본이나 이미 읽혀 나간 바이트는 회수하지 않는다.
- 차단 경로: 요청 뒤 connector 새로고침·채택·다시 가져오기·버전 비교는 등록자 판정·철회 검사 뒤, fetch·본문 읽기·쓰기 전에 `ONLINE_MATERIAL_UNAVAILABLE`로 거절된다. 요청과 겹친 새로고침은 자료 stream 버전 확인에서 `Conflict`가 된다(테스트로 고정). 채택·다시 가져오기도 같은 stream 확인을 거치지만 겹침 테스트는 새로고침만 있다. 멱등 replay는 그 앞이다(저장된 영수증은 본문이 없다).
- 문구: `DeleteMaterialImpact`·`PendingDeletionNote`는 원격 원본을 건드리지 않는다는 말을 하지 않는다. 8.9의 삭제 화면이 connector 자료에 맞춘 문구를 정해야 한다.

## 8.5 실삭제 확인 이월 (2026-12-17)

- 해소 기록(AD-12 삭제 conformance): 위 "Add AD-12 content deletion conformance scenarios in epic 8" 이월 중 텍스트 본문 저장소(`ContentStorePort`)의 삭제는 8.5가 전달했다. `ContentEraserPort::erase`는 한 트랜잭션에서 `topic_content` 행을 지우고 `content_erasure`(참조·요청 원인 ID)를 남기며, 메모리·PG·Turso가 같은 transcript로 장애 후 재시도와 ID 전용 감사 이력 보존을 보인다(`material_deletion` conformance의 `material_erasure_*`). blob 바이트·첨부 메타데이터·백업은 해소되지 않았다.
- 8.6 인계: `erase_requested`는 파일 원본의 blob 바이트와 `material_attachment` 행(blob key·digest·크기)을 지우지 않는다. 보고의 `TargetErasure::blob`이 아직 남은 바이트다. 이 행의 key가 8.6이 바이트를 찾는 유일한 경로이므로 8.6이 바이트 부재를 확인하기 전에 지우지 않는다.
- 8.7 인계: 삭제는 `topic_content` 본문과 삭제 기록만 바꾼다. 복구용 기록 codec·재생 게이트(13.18)는 바꾸지 않았다. 백업으로 되돌린 DB에는 삭제 전 본문이 있으므로 복구본은 삭제 효과(요청 원인 ID 목록)를 다시 적용한 뒤에만 열어야 한다. `content_erasure`는 DB 안에 있어 복구로 함께 사라진다.
- 8.8 인계: `ErasureReport::texts_removed()`는 저장소 본문의 부재 확인일 뿐이다. 완료 판정은 `trace`(출처 불명 출력)·남은 blob·백업·provider 사본·외부 전달을 따로 더해야 한다. PG의 dead tuple·WAL, 호스팅 저장소의 스냅샷은 이 확인에 들어 있지 않다. 원장 이벤트가 담은 첨부 digest와 연결 자료 `body_sha256`은 해시 체인의 일부라 지우지 않았다.
- 8.9·8.12 인계: 제품 안에서 `erase_requested`를 부르는 곳이 아직 없다. 요청 직후 자동 실행할지(daemon 한 pass), 요청자의 재시도 조작으로 실행할지는 8.8·8.9가 정한다. 호출하는 쪽은 `RemovalTargets::trace`를 매번 새로 도출하고 `ErasureReport`의 `Unconfirmed` 사유(`EraseFailed`·`StillStored`·`Unreadable`·`NoErasureRecord`)만 화면에 낸다.
- 읽기 계약: 삭제 기록이 있는 turn의 답변은 세션 읽기에서 `ModelAnswer::withheld()` JSON, 질문은 빈 문자열이다. 삭제 기록 없이 본문이 없는 참조는 여전히 읽기 오류다. withheld 출력의 본문은 공유·세션 요약 읽기가 읽지 않는다. 삭제 대상에 새 종류의 본문이 더해지면 그 읽기 경로도 같은 규칙을 따라야 한다.
- 한계: `erase_requested`는 목록에 오른 참조(내용 ID와 버전)만 지운다. 같은 내용 ID의 목록에 없는 다른 버전이나, `RemovalTargets`가 아직 모르는 새 종류의 본문은 지우지 않는다. 새 종류의 본문 저장소가 생기면 `RemovalKind`에 더하고 이 삭제와 읽기 경로를 함께 고쳐야 한다. `ContentEraserPort::erase`는 원인 이벤트 ID가 실제 요청인지 확인하지 않는다(호출하는 서비스가 `RemovalTargets`에서 온 ID만 넘긴다). 삭제 기록은 그 참조를 처음 지운 요청의 ID를 가지며, 두 요청의 목록에 모두 오른 참조(두 원문에 의존한 출력)는 먼저 지운 요청의 ID로 남고 나중 요청의 pass도 `Removed`로 확인한다.
- 해소(8.21): 위 8.5 검토가 넘긴 "자동 질문·단계 출력의 삭제 fixture 없음". `automatic_questions.rs`의 `erased_automatic_outputs_read_without_text_and_an_unrelated_run_is_unchanged`·`an_exhausted_run_whose_outputs_were_erased_is_not_continued_and_nothing_of_it_is_sent`가 자동 질문·답변 검토·맥락 점검 출력을 삭제한 뒤에도 세션·자동 실행 읽기가 성공하고(질문은 빈 문자열, 답은 withheld, 표시된 질문·사유·답 없음), 지운 질문에는 답할 수 없고(`NotFound`, 호출·차감 없음), 끝난 실행이 이어지지 않으며, 다른 자료에 의존한 실행은 그대로임을 고정한다. 한계: 지금 어떤 자동 호출의 프롬프트도 자료 본문을 싣지 않으므로 출력이 자료 본문으로 만들어졌다는 사실은 시험이 `EvidenceUsed`를 덧기록해 만든다(읽기 쪽은 실제 `RemovalTargets`·`erase_requested`·`AiImpact`). 자동 호출이 자료 본문을 싣게 되면 이 덧기록을 실제 흐름으로 바꿔야 한다.
- 투영·인덱스·캐시: 본문을 담은 테이블은 `topic_content`뿐이다. 토픽·세션·접근·작업대 투영은 참조·ID·버전만 가지며(`ai_session_projection`, `topic_list_projection`, `topic_workbench_stream_projection`, 투영 상태 키는 비어 있다), 명령 영수증(`command_idempotency`)은 대상 ID와 cursor만 가진다. 요청 안의 `CachedContent`는 한 번의 읽기 동안만 산다. 이 조사는 PG·Turso 두 저장소의 모든 문자열·JSON·바이트 열에서 지운 본문의 문자열을 찾는 conformance 검사(`pg_no_residual_copies`, `turso_no_residual_copies`)로 고정했다. 새 투영·색인·캐시가 본문을 복사하면 이 검사가 실패한다.

## 8.6 blob 실삭제 확인 이월 (2026-12-17)

- 해소 기록(8.5 인계): 파일 원본의 blob 바이트는 `erase_blobs`(`BlobEraserPort`)가 지운다. `RemovalTargets`의 모든 `OriginalBlob` 대상(개정마다 하나, 각자의 `BlobRef`)을 key별로 `delete`한 뒤 `get`이 `Missing`이고 같은 pass 안에서 `confirm_unretained`가 성공했을 때만 `BlobState::Removed`로 보고한다. 실패는 닫힌 `BlobUnconfirmed`(`DeleteFailed`·`StillStored`·`Unreadable`·`RetentionUnverified`)이며 한 key의 실패가 다른 key를 막지 않는다. 재시도는 trace를 다시 도출해 같은 최종 상태에 이른다.
- 8.7 인계: 백업·스냅샷·복구본은 이 확인에 들어 있지 않다. 복구된 DB와 blob 저장소에는 삭제 전 바이트가 있을 수 있으므로 복구 뒤 `erase_blobs`를 다시 돌려야 한다. `erase_blobs`가 지우는 key는 `RemovalTargets`가 원장에 기록된 개정별 첨부(`BlobRef`)에서 도출한 것이므로, 복구된 원장이 그 이벤트를 되살리지 않으면 key를 찾을 수 없다.
- 8.8 인계: `BlobErasureReport::blobs_removed()`는 목록에 오른 key의 부재 확인일 뿐이다. 파일 대상이 없는 요청은 `blobs_removed() == true`이고 저장소에 아무것도 묻지 않는다. 완료 판정은 `ErasureReport::texts_removed()`, `trace`, 백업, provider 사본, 외부 전달과 따로 더해야 한다. S3의 `confirm_unretained`는 bucket의 버전 보관·잠금·기본 보존만 다시 읽는다. 객체 단위 보존이나 legal hold가 object lock 없이 걸리는 저장소, 호스팅 저장소의 도달 불가 사본은 확인하지 못한다. 보관 설정 확인은 한 pass의 모든 delete 뒤 한 번이며 key별이 아니다. 설정이 pass 사이에 바뀌면 지난 pass의 `Removed`는 다음 pass에서만 다시 판정된다. 객체 버전의 부재는 key별 버전 목록이 아니라 "bucket이 무버전·무잠금이고 `get`이 `Missing`"으로 판정한다(epic의 재사용 결정). — 해소(8.16): `confirm_key_unretained`가 key마다 객체 버전·delete marker 목록의 모든 페이지를 읽고, `erase_blobs`와 복구의 읽기 확인(`blobs_read_removed`)이 bucket 확인에 더해 그 증명을 요구한다. 객체 단위 보존·legal hold는 목록에 남은 버전으로 잡힌다. bucket 확인은 그대로 한 pass에 한 번이다.
- 8.9·8.12 인계: 제품 안에서 `erase_blobs`를 부르는 곳이 아직 없다. 호출 시기(daemon 한 pass 또는 요청자의 재시도 조작)는 8.8·8.9가 정한다. 호출하는 쪽은 `RemovalTargets::trace`를 매번 새로 도출하고 `BlobUnconfirmed` 사유만 화면에 낸다. 라이브 RustFS 검사는 `#[ignore]` 테스트이며 운영자 환경의 실행은 구현 완료로 기록하지 않았다.
- 남는 것: `material_attachment` 행(key·digest·크기)과 만료 예약 행은 지우지 않았다. 원장 이벤트가 담은 첨부 digest는 해시 체인의 일부라 그대로다. 만료 예약 회수 경로(`attachments.rs`)와 삭제 권한은 바꾸지 않았다.

## 8.7 복구본 재적용 이월 (2026-12-17)

- 해소 기록(8.1·8.5·8.6 인계): (1) 복구 재생이 `MaterialDeletionRequested` 효과를 적용한다. 자료가 복구본에 없으면 noop, 원장에 그 cause의 요청이 있거나 이전 재생이 남겼으면 skipped, 이미 다른 요청이 자료에 있으면 noop, 그 밖에는 효과의 `actor_id`를 요청자로 하는 새 요청 이벤트를 undecorated commit port로 쓴다(header actor는 시스템, causation·correlation은 cause). 8.1이 둔 "원장에 요청이 있을 때만 skipped, 아니면 `Unsupported`로 fail-closed"는 없어졌다. (2) `erase_restored`가 재생 뒤 원장에 있는 요청마다 8.5 `erase_requested`와 8.6 `erase_blobs`를 같은 `RemovalTargets`로 다시 돌려 `Removed`로 확인된 경우에만 `recovery-apply`가 성공한다. 확인 못 하면 17이고 marker는 남는다. (3) `recovery-check --with-db`의 `pending`은 재생 대기 + 읽기만으로 삭제가 확인되지 않은 요청 수(`count_unerased`)이고 `--require-applied`는 0이 아니면 16이다. 새 종료 코드·효과 tag·ledger 이벤트·golden은 없다.
- 내구 위치: `VerifiedRecord::deletion_positions()`는 삭제 효과마다 segment sequence·digest를, `deletion_head()`는 삭제 효과가 든 가장 새 segment의 `RecordHead`를 낸다(`recovery-check`·`recovery-apply` ok 줄의 `deletions=`, `deletion_head=`). `--expected-head`에 넣으면 그 효과까지 든 기록만 통과한다(삭제 segment가 빠진 내보내기·낡은 내보내기 14, 중간 누락 13, digest 손상 12). `confirm_deletions`는 원장 반영(`Original`·`Replayed`·`ByOtherRequest`·`TargetAbsent`·`Missing`)과 자료 stream version을 읽기만으로 낸다. 이 위치는 복구용 기록의 것이며 8.10의 외부 서명 checkpoint 검증이 아니다.
- 8.8·8.9 인계: `RestoredErasure::confirmed()`는 본문·blob의 부재 확인일 뿐이다. `trace`(출처 불명 출력)는 보고만 하고 성공 조건에 넣지 않았다. 완료·"삭제됨" 표시나 판정, 실패 사유·재시도 화면은 만들지 않았다. 삭제를 자동으로 돌리는 호출자(스케줄러·daemon)도 없고 `recovery-apply`만 부른다.
- 위험: (a) 고아 요청 — 기록은 commit 전에 쓰이므로 commit이 실패한 요청의 효과가 기록에만 남을 수 있고, 복구는 이를 적용하고 본문을 지운다(권한을 다시 판정하지 않음, 과잉 제한 방향; 요청자의 재시도는 같은 cause). (b) 재생된 요청의 header actor는 시스템이라 복구 뒤 사람이 같은 자료를 다시 요청하면 요청 서비스의 `first_receipt`가 영수증을 찾지 못해 재시도 가능한 `Unavailable`을 받는다(요청 서비스는 이 티켓이 건드리지 않았다) — 해소(8.18): 재생이 쓴 요청이면 서비스가 재생의 멱등 기록(`recovery-replay:<cause>`)에서 결과를 읽어 사람의 키를 묶고 기존 요청의 결과를 돌려준다(새 이벤트·효과 없음). (c) 자동 질문·단계 출력의 복구 재삭제 fixture가 없다: 복구 시나리오는 직접 입력 텍스트와 파일 두 개정의 blob만 고정하고, AI 출력의 대상 도출은 8.5의 `RemovalTargets`와 그 시험에 기댄다. (d) `confirm_unretained`는 8.6 그대로 bucket 수준(버전 보관·잠금·기본 보존)이며 객체 단위 보존은 확인하지 못한다. CLI가 blob 저장소를 열지 못하면(`IDEAPOT_BLOB_BACKEND`·bucket 점검 실패) 파일 원본은 확인되지 않은 것으로 센다. (e) 백업 뒤에 올라온 파일의 bucket 객체는 복구된 원장에 그 자료가 없어 key를 찾을 수 없고 `TargetAbsent`로 제외된다. (f) 삭제 효과는 복구용 기록이 가진 만큼만 안다: 기록에 쓰이지 못한 요청은 복구본에서 되살아나지 않는다.
- 검증 상태: 오케스트레이터가 이 절에 대해 application·Turso·PostgreSQL·CLI 테스트를 컴파일하고 실행했다(명령은 계획의 Auto Run Result 참고).

## 8.8 삭제 완료 판정 이월 (2026-12-17)

- 해소 기록(8.5·8.6·8.7 인계): `assess`(`services/deletion_completion.rs`)가 요청 하나의 완료 여부를 읽기만으로 도출한다. 본문(`get` 부재 + 삭제 기록)·blob(`Missing` + `confirm_unretained`)의 읽기 확인(`recovery_erasure`의 `texts_read_removed`·`blobs_read_removed`), 출처 추적(`TraceStatus::Complete`), 복구용 기록의 내구 반영(검증된 기록이 그 요청 자신의 삭제 효과와 `RequestAccepted`를 담고 `confirm_deletions`가 `Original`·`Replayed`로 읽음; 8.29가 정정: 처음에는 `ByOtherRequest`와 접수 없는 의도도 내구로 셌다), 요청별로 추적한 백업·provider 사본(소멸 확인 + 종류별 목록 점검 진술)을 합산하고, 하나라도 어긋나면 닫힌 `Blocker`(`TextsNotRemoved`·`BlobsNotRemoved`·`TraceIncomplete`·`RecordNotDurable`·`CopyRetained`·`InventoryUnattested`)로 낸다. 판정은 저장하지 않는다. 새 ledger 이벤트·필드·tag·golden은 없다.
- 저장하는 것은 운영자의 진술뿐이다(`RetentionTrackerPort`, PG `0021_deletion_retention.sql`·Turso `0010_deletion_retention.sql`, 메모리·PG·Turso가 같은 transcript: 첫 등록 우선·첫 소멸 우선·최대 진술·요청별 분리). 제품은 백업·provider 사본을 스스로 찾지 못하므로 사본이 0개여도 종류별 목록 점검 진술이 없으면 미완료다(fail-closed). 진술은 읽기로 본문·blob 제거가 확인된 호출에서만 받고, 그 종류의 모든 등록보다 늦어야 유효하다. `RemovedByOperator`는 운영자의 진술이며 제품이 확인하지 않는다. `RetentionElapsed`는 보존 종료 시각을 알고 지금이 그 이후일 때만 받는다.
- 외부 전달: 요청 자료의 이벤트가 기록된 입력(`ExportInput.event_id`)이거나 입력의 `ContentRef`가 제거 목록에 있거나 내보낸 concept·relation 항목이 자료를 출처로 든 내보내기는 `OutsideCopy { export, delivery }`로 표시만 한다. 전달 stream·알림에 쓰지 않고 완료를 막지 않으며 회수·갱신 통지를 약속하지 않는다(D82). 입력 기록에 오르지 않은 경로(구성원이 파일을 열어 손으로 옮긴 것)는 알 수 없다. 인용 파생물(8.4)은 사본으로 세지 않는다.
- CLI: `deletion-status`(완료 0, 미완료 19 + 닫힌 사유 코드, 요청 없음 11, 읽기 실패 15)와 `deletion-copy register|gone|attest`(`register`·`gone`·`attest` 모두 `--topic`을 받고 요청이 있는지 먼저 읽는다. 보존 종료 전·미상의 `retention-elapsed` 20, 읽기 확인 전의 `attest` 21). 출력에는 id·수·닫힌 코드만 싣고 label·본문·저장소 메시지는 싣지 않는다. 복구용 기록이 설정돼 있지 않으면 `record=unchecked`로 미완료다. 절차는 `docs/pilot-operations.md`의 "Deletion status (8.8)".
- 8.9·8.12 인계: 완료 화면·문구·wire는 만들지 않았다. 제품 안에서 `assess`·`deletion-copy`를 부르는 곳은 CLI뿐이고 스케줄러·daemon은 없다. 화면은 `Blocker`의 닫힌 사유(남은 기간 `Until`·`Elapsed`·`Unknown` 포함)만 문장으로 바꾸고 label은 구성원에게 보이지 않는다. 사본 label과 진술은 운영자의 것이므로 요청자에게 어디까지 보일지는 8.9가 정한다. 외부 전달 표시의 문구는 "회수했다"로 읽히지 않아야 한다.
- 한계: (a) 운영자의 진술(목록이 빠짐없다, 사본이 사라졌다)은 제품이 확인하지 않는다. (b) `retention-elapsed`는 운영자가 입력한 보존 종료 시각을 믿는다(`--retain-until`은 마지막 날의 UTC 하루 끝). (c) 내보낸 파일의 외부 사본·손으로 옮긴 사본은 추적하지 않고 표시만 한다. (d) 복구용 기록의 내구 반영은 기록이 가진 만큼만 안다. 외부 서명 checkpoint(`verify-ledger`)는 입력이 아니다(8.10). (e) `confirm_unretained`는 8.6 그대로 bucket 수준이다. — 해소(8.16): key별 버전 이력 증명이 더해져 `BlobsNotRemoved` 판정(`blobs_read_removed`)이 그것을 요구한다. (f) 사본 등록·소멸 확인은 `ensure_request`로 요청이 있는지 먼저 읽는다. 잘못 등록한 사본은 고칠 수 없다(처음 등록이 남는다): 올바른 사본을 새 label로 등록하고 잘못된 것은 `--evidence operator-removed`로 닫는다(제품이 확인하지 않는 진술).
- 미룬 것: 외부 사본 표시를 wire·화면에 내는 것과 그 가시성 규칙(8.9). 등록된 사본의 CLI 목록 보기는 없다(label은 운영자 자신의 입력이다).
- 검증 상태: the orchestrator compiled and ran the application, Turso, PostgreSQL and CLI tests after the implementation and the review patches.

## 8.9 요청자의 삭제 진행·미완료 사유 이월 (2026-12-17)

- 해소 기록(8.5–8.8 인계): 제품 안에서 `erase_requested`·`erase_blobs`·`assess`를 부르는 곳을 정했다. (1) 요청자의 "다시 확인"(`retry_workbench_deletion`)이 제거를 다시 돌린 뒤 같은 판정을 읽어 돌려주고, (2) `submit_workbench`가 `RequestMaterialDeletion`을 성공으로 끝낸 직후 같은 제거를 한 번 best-effort로 돌린다(응답·영수증·오류는 그대로, 실패는 삼키고 다음 읽기가 사유를 보인다). 스케줄러·daemon·주기 재시도는 없다. 운영자의 사본 등록·진술은 8.8의 CLI가 맡고 요청 뒤 파일럿 전체 흐름(PG·Turso compose)의 확인은 8.12다.
- 단계는 저장하지 않는 파생이다(`services/deletion_progress.rs`): `Confirmed` = `assess`의 사유 없음, `Removing` = `TextsNotRemoved`·`BlobsNotRemoved`가 있음, `Remaining` = 제거는 확인됐고 다른 사유만 남음. 사유는 닫힌 코드를 중복 없이 고정 순서로 낸다. 응답(`DeletionProgressWire`)은 id·단계·닫힌 사유·불리언 둘(`outside_copy`, `remote_original`)뿐이며 사본 label·종류·남은 기간·건수·본문·제목·digest·export/delivery 번호·저장소 메시지는 없다. 읽기와 재시도는 `material_read`가 `Pending`을 돌려줄 때만(등록자·지속된 관리자) 하고 나머지는 같은 `NotFound`다. `AppState`를 건드리지 않으려 판정에만 쓰는 포트를 별도 `DeletionRuntime` 슬롯(`app_state::init_deletion_runtime`)에 두며, 초기화되지 않은 프로세스는 두 읽기가 `unavailable`이고 자동 제거를 건너뛴다. 서버는 설정된 복구 기록(`recovery_s3::record_from_env`)을 매 판정마다 `gate`로 검증해 넘기고, 없거나 검증에 실패하면 원인을 싣지 않고 `RecordNotDurable`이다.
- 화면: S-05의 진행 행(`DeletionProgressView`)이 단계를 문장으로 말하고 사유를 목록으로 낸다. "다시 확인"은 busy 중 비활성이며 결과를 `status`/`alert`로 낭독하고, 확인된 삭제로 버튼이 사라질 때 focus는 결과 문장으로 간다. 읽기 실패는 단계를 비우고 `alert`와 같은 버튼을 둔다. "삭제됨/확인됨" 문구는 `Confirmed`에서만 나온다. 웹·Git·Slack 자료의 요청 전 안내와 행에는 "원격 원본은 그대로" 문장이 있다. `Msg` 2529–2550(8.21이 같은 문장의 두 `Msg`를 하나로 합쳐 한 칸 줄었다), 새 ledger 이벤트·필드·tag·golden·알림 범주·SSE 종류는 없다.
- 8.12 인계: (a) 요청 뒤 파일럿 전체 흐름(자동 제거 → 화면 → 운영자 진술 → `Confirmed`)의 compose 확인은 하지 않았다. e2e는 운영자 진술이 없는 `Remaining` 단계까지만 본다. (b) 복구 기록 gate는 진행 행 하나당 판정마다 S3 읽기 한 번이다(파일럿 규모 가정). 행이 많아지면 판정 캐시가 아니라 읽기 묶음을 먼저 본다(완료 상태를 저장하지 않는다는 규칙). (c) 응답에서 `outside_copy`는 요청자 행에만 있고 공유 전달 기록·목록·알림·SSE에는 아무것도 더하지 않았다.
- 위험: (a) 자동 제거는 요청을 받은 서버 프로세스 안에서 한 번뿐이라 그 사이 프로세스가 죽거나 저장소가 실패하면 요청자가 "다시 확인"을 눌러야 한다. 눌러 주는 사람이 없으면 제거가 돌지 않는다(스케줄러가 없다). — 해소(8.19, CLI 요청에 한함): `ideapot-cli admin workbench`도 요청을 commit한 직후 같은 제거를 한 번 돌리고 판정한 단계를 stderr에 낸다. 서버 쪽 자동 제거가 실패한 요청과 주기 재시도는 그대로 남는다. (b) 여러 행이 같은 판정을 읽을 때 같은 snapshot을 각자 읽는다. (c) `remote_original`은 등록 이벤트의 connector 출처 유무다. 요청 뒤 원격 원본의 상태는 읽지 않는다. (d) "다시 확인" 버튼의 접근 이름은 제목이 없는 행이라 행마다 같다(행의 제목은 의도적으로 없다). (e) 이 구현은 편집만 했고 컴파일러·포매터·테스트는 실행하지 않았다(계획의 Verification 명령은 오케스트레이터가 돌려야 한다).

## 8.12 통합 e2e 이월 (2026-12-17)

- 해소 기록: 8.9가 남긴 "요청 뒤 파일럿 전체 흐름의 compose 확인"과 8.10이 넘긴 verify-ledger 네 사례(서명된 prefix, 추가, 변조, 위조 서명)를 `e2e/deletion-audit-flow.spec.ts`가 PG compose(`e2e`)·Turso compose(`turso-e2e`)·파일럿 프로필(`pilot-https`, PG, HTTPS)에서 다룬다. 시험 1은 CLI로 요청한 합성 삭제를 `Removing` → `Remaining`(재고 진술 없음) → `Remaining`(사본 보존) → `Confirmed`까지 요청자 행으로 보고, 운영자의 거절(읽기 전 `attest` 21, 보존 종료 전 `retention-elapsed` 20)이 아무것도 바꾸지 않음과 복구 `recovery-check --with-db`·`recovery-apply`를 라이브 스택에서 확인한다. 시험 2는 스택 backend의 scratch ledger에서 서명 prefix·추가·변조 사본·위조 서명을 확인하고 `tamper-record`를 첨부한다. 제품·migration·CLI·xtask는 바꾸지 않았다. — 갱신(8.19): CLI 요청이 곧바로 제거를 돌리므로 시험 1은 `Removing` 단계를 거치지 않고 `Remaining`에서 시작하며, 읽기 전 `attest` 21 거절은 실제 미제거 상태인 파일 자료 C에서 확인한다.
- 인프라 변경: Playwright 컨테이너의 시험 전용 `IDEAPOT_E2E_RECOVERY_S3_*`(spec이 운영자 명령의 자식 프로세스에만 `IDEAPOT_RECOVERY_S3_*`로 옮긴다), 파일럿 시험 스택 `app-e2e`의 복구 기록(`rustfs-recovery-init` 의존), `playwright`·`playwright-pilot` 이미지의 `postgresql-client`(scratch PG).
- 한계: (a) 합성 실행이며 파일럿 증거가 아니다. (b) 스택 DB의 실제 복구(restore)는 하지 않는다: 13.18·8.7의 재생 시험과 백업 리허설이 맡는다. 라이브 스택에서는 `recovery-check`·멱등 `recovery-apply`만 돌린다. (c) 실제 백업·provider 사본은 없다: 사본은 운영자 진술(`deletion-copy`)로만 다룬다. (d) 두 backend의 checkpoint 바이트 동일성은 한 스택에서 비교하지 않는다(persistence conformance 스위트의 몫). (e) Turso scratch 변조는 `node:sqlite`가 Turso 파일을 직접 읽고 쓰는 것에 기댄다(로컬에서 확인했다고 계획이 적었다). 형식이 바뀌면 이 변조 단계가 먼저 깨진다. (f) 스택 ledger의 checkpoint는 `prepare`와 `verify-ledger` 사이에 다른 쓰기가 끼면 `observed_through`가 커질 수 있어 spec은 `signed_through>0`과 `observed>=signed`만 단언한다. (g) 스택에서 `recovery-apply`는 라이브 DB에 쓸 수 있는 경로다(멱등: 원인 이벤트가 이미 원장에 있으면 건너뛴다). spec은 종료 코드와 `deletions>=1`, 이후 `deletion-status`와 행의 상태만 단언하고 스택 상태를 전후 비교하지는 않는다. (h) Turso scratch 변조는 Playwright 이미지의 Node가 `node:sqlite`(22.13 이상)를 낼 때만 돈다; 없으면 그 단계가 크게 실패한다. (i) 죽은 실행은 `ideapot_ck_<hex>` scratch DB를 PG 서버에 남길 수 있다(`finally`가 지우는 것은 정상 종료·실패 종료뿐): `psql -c 'DROP DATABASE "ideapot_ck_…" WITH (FORCE)'`로 지운다. (j) 한국어 경험 바닥은 사본 보존 단계에서만 잰다.
- 에픽 종료 seam 검토(A26, 2026-12-17): 8.1–8.11 전체 diff를 한 번 읽기 전용으로 검토했다. 고친 것: 삭제가 요청된 자료의 제목을 읽던 맥락 변경 읽기 네 곳(합의·이해·전제 변경·맥락 사유)이 막히지 않아 요청 뒤 제목이 구성원에게 보였고, 제목 제거 뒤에는 그 읽기 전체가 `Unavailable`로 실패할 수 있었다(`context_reason::material_source`와 `premise.rs`가 이제 삭제 요청된 자료를 이름 없는 자료로 취급하고, `premise_links.rs`의 시험이 제거하면 실패함을 확인했다). 남긴 것: (a) AI 출력의 "삭제가 요청된 원문으로 만든 것" 사유(`ai_impact.rs` `deletion_derived`)는 읽는 사람과 무관하게 붙는다. 8.3은 받는 사람에게도 이유를 보이도록 정했고 `deletion-dependents.spec.ts`가 그것을 단언하지만, 그 자료를 볼 수 없는 받는 사람은 삭제가 요청됐음을 알게 된다(8.9의 "다른 구성원에게 새지 않는다"와 긴장). 주인의 결정이 필요하다. (b) 8.7의 고아 요청은 commit 실패만이 아니라 버전 충돌(`Conflict`)이나 서버 함수 취소에서도 생긴다: 기록은 commit 앞에 쓰이고, 재시도는 새 명령 id라 다른 cause가 되므로, 사용자가 포기하면 `recovery-apply`가 요청을 만들어 본문을 지운다. (c) CLI로 낸 요청(`admin workbench`)은 서버의 자동 제거를 받지 않는다. 요청자의 "다시 확인"이나 `recovery-apply`만 제거를 돌리고, 구성원에서 빠진 요청자나 권한을 잃은 관리자는 더는 돌릴 수 없다. — 해소(8.19): CLI가 요청을 commit한 직후 같은 제거를 한 번 돌린다(아래 `## 8.19`). 구성원에서 빠진 요청자와 권한을 잃은 관리자는 여전히 돌릴 수 없다(권한 예외를 만들지 않았다). (d) 요청 전에 예약된 개정 업로드의 blob은 제거 목록(원장에 기록된 첨부)에 없어 예약이 만료·회수될 때까지 `Confirmed`가 나올 수 있다. — 해소(8.17): 개정 업로드가 자기 자료를 예약에 연결하고, 요청의 commit이 그 예약을 `reclaiming`으로 옮기며 제거 목록이 그 key를 이름 붙인다(아래 `## 8.17`). (e) S-05 목록이 요청을 따라잡을 때 같은 진행 행이 `SourceRecord` 아래에서 `MaterialSlot` 바로 아래로 옮겨 다시 마운트되어 진행 중인 "다시 확인"의 상태와 버튼 focus가 사라질 수 있다(수 밀리초 구간, 응답은 다시 읽기로 수렴한다). — 해소(8.20, 아래 `## 8.20`).
- 해소 기록(8.13, 2026-12-17): 위 (a)의 결정 — AI 출력의 본문은 모든 읽는 사람에게 가려지고, 사유 `SourceDeletionRequested`는 그 삭제를 물을 수 있는 사람(보이는 원문의 등록자 또는 저장된 워크스페이스 관리자, 8.9의 `Pending` 규칙을 서버에 저장된 정책으로 판단)에게만 말한다. 그 밖의 읽는 사람(받은 공유의 받는 사람, Only-me 사본 보유자 등)은 본문 없이 원문이 사라진 출력과 같은 사유 `SourceWithdrawn` 하나만 본다(같은 wire 필드·문장·재생). 구현: `ai_impact.rs`의 `shown_stale`/`with_sharing_administrators`/`evaluate_for_reader`, `WorkbenchReadPort::sharing_policy_administrators`. 읽는 사람에게 보이는 곳(`AiAnswerWire.stale`, `AiSummaryWire.stale`, `SharingContentWire.stale`, 보기의 `stale` 목록, 재생된 답)만 이 판단을 거치며, `stale`·`withholds`·`is_stale`로 하는 선택·공유 거절·재사용 판단은 읽는 사람과 무관한 내부 판단 그대로다. 관리자 목록이 없는 평가(`evaluate`)나 정책을 담지 않는 저장소는 등록자에게만 말한다(fail closed). `deletion-dependents.spec.ts`는 받는 사람과 Only-me 보유자가 삭제 사유를 읽지 않는 것으로 바뀌었고, 등록자(주인)가 읽는 것은 그대로다. 관리자가 읽는 경우는 e2e 없이 `deletion_dependents.rs`가 고정하고, persistence conformance는 등록자와 그 밖의 구성원을 고정한다.

## 8.11 삭제·감사 refactor sweep 이월 (2026-12-17)

- 해소 기록: 8.7이 남긴 "`withhold_replay`의 withholding 분기가 시험되지 않음"은 `breadth_depth.rs`의 `a_replayed_receipt_that_carries_an_answer_is_withheld_after_a_deletion_request`가 고정한다(영수증이 답을 담는 낡은 형태를 래퍼 commit port로 만들고, 가드를 끄면 실패함을 확인했다). breadth/depth·wording·claim draft·automatic 영수증은 답을 담지 않는다. 질문·요약 영수증은 8.24 전까지 답을 담았으나 8.24가 출력 참조만 저장하도록 바꿨으므로(아래 8.24 절), `withhold_replay`의 withholding 분기는 이 영수증들의 이전 형태에서만 도달한다. 8.5가 남긴 "자동 질문·단계 출력의 삭제 fixture 없음"은 일반 턴 답변과 요약에 대해 `deletion_dependents.rs`의 `erased_outputs_of_every_purpose_still_read_as_withheld`가 고정한다.
- 남김(동작 변경이 필요해 이 티켓에서 고치지 않음): (a) 8.7의 고아 요청 — commit이 실패했지만 기록에는 남은 요청이 복구 때 적용되고 본문이 되돌릴 수 없게 지워진다. (b) `confirm_unretained`는 bucket 수준 설정만 읽는다(객체 단위 보존·legal hold 미탐지). — 해소(8.16): key별 버전 목록 증명(`confirm_key_unretained`)이 목록에 남은 객체 버전·delete marker·보존·legal hold를 잡는다. (c) 재생된 요청의 사람 재요청은 재시도 가능한 `Unavailable`을 받는다. — 해소(8.18): 기존 요청의 결과를 돌려준다. (d) 일반 턴의 질문 본문은 제거 대상이 아니다(`outputs_of`는 답변 ref만 낸다) — 질문은 구성원 자신의 기록으로 남는다. (e) 삭제된 요약의 읽기 본문은 공유 읽기 경로로만 보이며 세션 읽기(`SessionSummary`)는 출력 ref만 갖는다. 이 경로의 삭제 뒤 fixture는 없다. — 해소(8.21): `deletion_dependents.rs`의 `an_erased_shared_summary_and_answer_still_read_without_text_for_each_reader`가 삭제된 요약·답변의 공유 읽기(받은 사람 `SourceWithdrawn`, 등록한 보낸 사람 `SourceDeletionRequested`, 본문 없음, 무관한 공유는 바이트까지 같음)와 세션 읽기(요약은 출력 ref만, 답은 withheld)를 고정하고, 공유 읽기의 withheld 가드를 끄면 실패함을 확인했다.
- 시험 없이 옮긴 글루(`cli/src/deletion.rs`의 `open_with_request`, `web/src/workbench.rs`의 `material_target`와 그 호출처 `read_workbench_material_state_reflected`)는 이전에도 시험이 없었다. 동작은 그대로다. — 해소(8.21): `workbench_deletion_removal.rs`의 `a_copy_command_needs_the_topic_that_holds_the_request_and_registers_nothing_otherwise`가 다른 토픽의 id와 없는 요청 id를 `deletion-copy register|gone`이 종료 11 `no-such-request`로 거절하고 아무것도 등록하지 않음을 고정한다(`open_with_request`의 요청 확인을 빼면 실패). `material_target`은 순수 `parse_material_target`로 떼어 사용자·토픽·자료 순서와 어느 자리의 잘못된 ID든 "not found"임을 시험한다. 호출처가 그 함수에 토픽·자료를 넘기는 순서는 단위 시험이 닿지 않으며 e2e의 실제 자료 읽기가 고정한다.
- 남긴 중복(이 sweep이 고르지 않음): i18n의 같은 문장 두 `Msg`(`DeletionRemoteOriginalBefore`·`Row`, `example_index` 재번호 필요), pg·turso의 본문 조회와 commit 경계 판정 중복(감사 경로 SQL), turso 즉시 트랜잭션 서문, e2e의 삭제 스펙 중복 상수, `read_workbench_material_reflected` 서버 함수(호출처 없음; 제거는 엔드포인트 삭제). — 해소(8.21): 두 `Msg`는 `DeletionRemoteOriginal` 하나로 합치고 `example_index`를 다시 매겼다(마지막 `Msg`는 2550). commit 경계 판정은 `ledger_codec::is_commit_boundary` 하나(pg·turso 체크포인트 읽기와 `verify_snapshot` 네 곳, 단위 시험이 반전을 잡는다)이고, 본문 조회는 pg(`stored_body`, 연결 하나의 `fetch_optional` 두 곳)와 turso(`commit::stored_body` 네 곳)가 각자 하나로 합쳤으며, turso의 `Immediate` 트랜잭션 서문은 `begin_immediate`(같은 오류 변환이던 15곳)다. 서버 함수 `read_workbench_material_reflected`는 제거했다(서비스 `material_reflected`는 `material`이 쓰므로 남김). e2e는 `requestName`·`materialsName`·`recordNotDurable`·`Locale`을 `support.ts`가 갖는다. 합치지 않은 것: pg의 `topic_content`를 `fetch_one`으로 읽는 두 곳과 pool로 읽는 `get`(실행기·누락 처리가 다름), turso `ledger_writer.rs`의 서문(오류 변환이 `write_error`로 다름), 서로 다른 `materialsOf`와 스펙마다 좁혀 쓰는 비밀번호 읽기. conformance transcript(메모리·PG·Turso 12개 파일)는 정리 전후 바이트 단위로 같다.

## 8.14 접수되지 않은 삭제 요청의 복구 이월 (2026-12-17)

- 해소 기록: 에픽 종료 seam 검토(A26)의 (b)와 위 8.11 남김 (a) — 복구용 기록이 commit 앞에 쓴 삭제 효과가 commit 실패·버전 충돌(`Conflict`)·취소된 서버 함수 때문에 원장 이벤트 없이 남으면 `recovery-apply`가 그 요청을 만들어 본문과 파일을 되돌릴 수 없게 지우던 결함. 이제 기록은 삭제 요청마다 내용 없는 두 번째 사실을 갖는다: commit이 성공한 뒤 `RequestAccepted`, 명확히 거절된 뒤(`Conflict`·`NotFound`·`Denied`) `RequestRejected`(codec tag 11·12, cause id와 `recorded_at`만). 복구본의 원장에 없는 삭제 효과는 같은 cause의 `RequestAccepted`가 있을 때만 적용하고, `RequestRejected`만 있으면 noop, 둘 다 없으면 증명되지 않은 요청이다. 증명되지 않은 요청이 하나라도 있으면 `replay`는 쓰기 전에 종료 코드 17(`replay-failed`)로 멈추고 아무것도 지우지 않으며, `recovery-check --with-db`는 `pending`과 `unproven=<n>`에 세고 `--require-applied`는 16이다. 운영자는 `recovery-resolve [--writers-stopped]`로 살아 있는 DB에서 매듭짓는다: 원장에 cause 이벤트가 있으면 `RequestAccepted`, 없고 `--writers-stopped`이면 `RequestRejected`, 아니면 미해결(16). 원래 요청의 id만 증거다: 백업 원장에 이벤트가 없다는 사실도, 재생이 만든 이벤트도 증거가 아니다. 증명은 `Original`·`Replayed`·`ByOtherRequest`·`TargetAbsent` 건너뜀 규칙을 바꾸지 않는다. `deletion_head`는 삭제 효과나 그 결과를 담은 가장 새 segment라 기대 head가 접수까지 닿는 기록만 통과시킨다. 시험: 단위(`recovery_deletion.rs`, `recovery_commit.rs`, `recovery_golden.rs`), `recovery_unaccepted_scenario`(메모리·Turso·PostgreSQL), `material_deletion` conformance.
- 남은 창: (a) commit이 성공한 뒤 결과 기록이 실패하거나 프로세스가 그 사이에 죽으면 접수된 요청이 증명되지 않은 채 남는다(`recovery-resolve`나 그 요청을 담은 이후 백업이 매듭짓는다). 서버는 결과를 commit 직후 별도 task로 쓴다(`RecordingCommitPort::with_detached_outcomes`; commit 안에서 기록소 왕복을 기다리면 행이 본문 제거 전의 진행을 읽어 "Removing, not confirmed yet"에 멈추는 e2e 경합이 드러났다). CLI는 반환 전에 쓴다. commit과 그 task 사이에서 프로세스가 멈추는 경우도 같다. 행이 나타날 때와 확인 때만 진행을 읽는 UI는 commit과 제거 사이에 읽은 값을 스스로 고치지 않는다(8.9의 설계; 이번에 고치지 않았다). (b) `--writers-stopped`는 진행 중인 commit이 없다는 운영자의 단언이다. 틀려도 `recovery-resolve`를 다시 돌리면 원장이 가진 그 요청에 `RequestAccepted`가 더해져 고쳐진다(접수가 거절을 이긴다). 고치기 전의 복구는 그 요청을 적용하지 않는다(과잉 제한이 아니라 미적용 방향). commit 오류 뒤에는 hook이 먼저 원장의 idempotency 영수증을 읽어, 영수증이 있으면(결과만 잃은 commit, 늦게 반영된 첫 시도와 충돌한 재시도) 오류 종류와 무관하게 `RequestAccepted`를 쓰고, 영수증이 없고 오류가 아무것도 적용되지 않았다고 말할 때만(`Conflict`·`NotFound`·`Denied`) `RequestRejected`를 쓴다. (c) 이 변경 전에 쓰인 기록의 삭제 효과는 결과 없이 남아 증명되지 않은 요청으로 복구된다: 정식 설치의 기록이 아직 없어 codec을 제자리에서 확장했다(이전 빌드는 tag 10·11·12를 알 수 없는 kind로 거절한다). (d) 재생된 요청의 사람 재요청이 재시도 가능한 `Unavailable`을 받는 문제(8.11 (c))는 그대로다.
- 이월(8.14 검토에서 넘김, 8.15에서 해소): (1) `scripts/pilot-backup.sh backup`이 증명되지 않은 삭제 요청을 확인하지 않아 거부가 복구 때에야 보이던 문제 — 8.15가 백업 전에 `recovery-check --with-db`를 돌려 `unproven>0`이면 거부한다. (2) CLI 바이너리가 `unproven`이 0이 아닌 기록을 본 시험이 없고, `recording_commit`(결과를 inline으로 씀)과 `recording_commit_over`(별도 task)를 가르는 결정적 시험이 없던 문제 — 8.15가 `crates/cli/tests/recovery_unproven.rs`와 `crates/adapters/tests/recording_commit_factories.rs`로 고정한다.

## 8.15 증명되지 않은 삭제 요청이 있으면 백업을 거부한다 (2026-12-18)

- 해소 기록: 8.14 검토가 넘긴 두 항목. (1) `scripts/pilot-backup.sh backup`은 첫 `recovery-check`(DB 없음) 뒤, `recovery-export`·덤프·객체 복사 앞에 `recovery-check --with-db`를 같은 `--expected-head` 바닥으로 돌린다. 정상으로 읽은 `unproven>0`(종료 0, `recovery-check: ok` 줄, 첫 검사와 같은 유효한 head, 숫자 `unproven`)이면 종료 1로 `recovery-resolve`·개수·`--accept-unproven-deletions`를 이름 붙이고 아무것도 남기지 않는다. 명시적 일회성 옵션 `--accept-unproven-deletions`는 그 경우만 경고(개수와, 이 세트의 복구는 `recovery-resolve`가 매듭지을 때까지 거부된다는 것)와 함께 계속하게 한다. 실패한 검사(0이 아닌 모든 종료), 형식이 틀리거나 숫자가 아닌 `unproven`(`na` 포함), 다른 head, 손상된 기록은 옵션이 있어도 거부한다. `unproven=0`은 옵션과 무관하게 통과하고 옵션은 추가 출력이 없다. 시험: `scripts/pilot-backup.sh --self-test`(가짜 `docker`로 정상 0·미입증 거부 1·옵션이 푸는 것과 못 푸는 것). 운영 절차는 `docs/pilot-operations.md` Backups. (2) `crates/cli/tests/recovery_unproven.rs`는 Turso 파일 원장과 테스트가 띄우는 loopback S3 stub의 기록으로 CLI 바이너리를 돌려 `recovery-check --with-db`(0, `pending=1 unproven=1`), `--require-applied`(16), `recovery-apply`(17, 쓰기·삭제 없음), `recovery-resolve`(16 미해결, `--writers-stopped` 0 `accepted=0 rejected=1 unresolved=0`)와 해결 뒤 `unproven=0`·`recovery-apply` 0(거절된 요청은 noop)을 종료 코드와 출력 줄로 확인한다. `crates/adapters/tests/recording_commit_factories.rs`는 두 번째 append(결과)를 시험이 풀 때까지 붙잡는 기록소로 `recording_commit_inline_over`(새 공개 함수; `recording_commit`이 환경의 기록소를 열어 부른다)의 commit은 대기, `recording_commit_over`의 commit은 이미 반환임을 sleep·timeout·시계 없이 구별하고 둘 다 끝에 `RequestAccepted`를 남김을 확인한다.
- 남은 것: (a) 옵션은 운영자의 결정이다. 증명되지 않은 요청을 담은 백업은 그 자체로는 복구할 수 없고(복구가 17로 거부), `recovery-resolve`가 살아 있는 DB에서 매듭지어야 한다. (b) CLI 시험의 S3 stub은 실제 S3가 아니다: `object_store`가 `S3RecoveryRecord`로 하는 요청(조건부 PUT, GET, 구분자 목록)만 인증 없이 답한다. 실제 RustFS 기록소는 기존 e2e(`deletion-audit-flow.spec.ts`)가 본다. (c) `scripts/verify-pilot-backup.sh`는 새 검사 줄을 단언하지 않는다(라이브 스택 백업은 `unproven=0`).

## 8.16 첨부 key마다 객체 버전과 보존 여부를 확인한다 (2026-12-18)

- 해소 기록: 8.6 "S3의 `confirm_unretained`는 bucket의 버전 보관·잠금·기본 보존만 다시 읽는다…key별이 아니다", 8.8 한계 (e), 8.11 남김 (b). `BlobEraserPort`에 필수 메서드 `confirm_key_unretained(&BlobKey)`를 더했다(기본 본문 없음): `Ok` = key 밑에 아무것도 없음, `Integrity` = 버전·delete marker(보존·legal hold 아래 것 포함)가 남음, `Storage` = 이력을 끝까지 읽지 못함. S3 저장소는 `GET ?versions&prefix=<key>&max-keys=<n>`의 모든 페이지를 읽고(`inspect_key`, 페이지 크기를 고르는 `inspect_key_paged`), 같은 key의 `<Version>`·`<DeleteMarker>`가 있으면 거기서 끝내며 접두사만 같은 다른 key는 무시하되 페이지의 끝으로 치지 않는다. 읽기 실패·비성공 상태·버전 목록이 아닌 응답·`IsTruncated`를 말하지 않는 응답·다음 key marker가 없는 잘린 페이지·앞서 쓴 marker를 되풀이하는 페이지는 `Storage`다. 서명 요청은 `signed_request`로 합쳐 `bucket_request`가 얇은 껍데기가 되고 `object_request`가 key 수준 요청을 더한다. 메모리·로컬 저장소는 항상 `Ok`다.
- 판정: `confirm_removed`(`blob_erasure.rs`) = `read_missing` 다음 key 증명(`Integrity` → `StillStored`, 그 밖의 오류 → `RetentionUnverified`). `erase_blobs`의 key별 확인과 `recovery_erasure::blobs_read_removed`(그래서 `removed_by_reading`·`count_unerased`·`restore_apply`·`deletion_completion::assess`)가 이를 쓴다. bucket 단위 `confirm_unretained`는 그대로 한 pass에 한 번, 모든 key 증명 뒤에 돈다. 새 `BlobUnconfirmed` 변형·wire 필드·`Blocker` 코드·종료 코드는 없다. 한 key의 실패는 다른 key를 막지 않는다.
- 남는 것: (a) key 증명은 읽기 전용이고 읽은 순간의 상태만 보인다. 그 뒤에 만들어진 버전은 다음 pass가 본다. (b) 제품은 객체 버전·delete marker·보존·legal hold를 지우지 않는다: 남아 있으면 운영자가 저장소에서 풀고 지우거나 무버전 bucket을 써야 한다. (c) 서명 목록에서 버전을 숨기는 S3 서비스는 탐지하지 못한다. (d) 라이브 RustFS 시험(`crates/adapters/tests/s3_blob_store.rs`의 `s3_key_proof_*`·`erase_blobs_over_s3_*`)은 `#[ignore]`이며 운영자 환경의 실행은 구현 완료로 기록하지 않았다: 구현은 편집만 했고 컴파일러·테스트는 오케스트레이터가 돌렸다(아래 검증 상태). (e) 호스팅 저장소의 도달 불가 사본, 백업·스냅샷은 여전히 확인하지 못한다. (f) 버전 목록 권한(`s3:ListBucketVersions`)이 없거나 `ListObjectVersions`를 구현하지 않는 S3 호환 서비스에서는 모든 key가 `RetentionUnverified`로 남아 삭제가 끝나지 않는다(닫힌 방향). 요청마다 key당 목록 요청이 하나(순차)다. delete marker만 남은 key도 거절한다.
- 검증 상태: 오케스트레이터가 이 절에 대해 application 시험(`deletion_blobs`·`deletion_completion`·`deletion_progress`·`recovery_deletion`), adapters의 S3 단위 시험, 라이브 RustFS `--ignored` 시험(양성 대조군 포함), `cargo xtask conformance`를 컴파일하고 실행했다(명령은 계획의 Auto Run Result 참고).

## 8.17 삭제 요청과 겹친 개정 업로드와 connector 쓰기를 차단한다 (2026-12-18)

- 해소 기록: 8.12 에픽 종료 seam 검토의 (d) "요청 전에 예약된 개정 업로드의 blob이 제거 목록에 없다". 개정 업로드는 자기가 개정하는 자료를 이름 붙인다(`POST .../attachments?filename=..&material=<id>`, 잘못된 id는 422). 예약(`attachment_reservation.target_material_id`, PG 0022·Turso 0011)이 그 자료를 기록하고, 이름 없는 업로드·등록 업로드는 전과 같다(주체·토픽에서 대상을 추정하지 않는다). `MaterialDeletionRequested`를 담은 batch의 commit 트랜잭션이 대상이 그 자료인 `reserved` 행을 `reclaiming`으로 옮겨(세 backend, commit 전이·정리 claim과 조건부 갱신으로 상호 배타) 이후의 개정 commit은 `Conflict`다. 개정 commit이 예약의 대상과 다른 자료에 붙이면 `Conflict`다. 제거 목록(`RemovalTargets::with_reserved_uploads`, `trace` 입력은 그대로)은 대상 자료의 `Committed`가 아닌 예약 key(`ContentEraserPort::reserved_uploads`)를 더하고, `erase_blobs`·`recovery_erasure`·`deletion_completion`·`deletion_progress`가 그 key를 원장 key와 같은 순서(삭제 → `Missing` → key별 증명 → bucket 확인 한 번)로 다룬다. 예약이 만료되지 않은 key(`expires_at_micros > now`)는 읽으면 없어도 늦은 쓰기가 닿을 수 있어 `Removed`가 아니라 `Unconfirmed(RetentionUnverified)`이고, 읽기만 하는 판정(`blobs_read_removed`, 그래서 `restore_apply`·`count_unerased`·`assess`)도 같은 규칙이다. (이 절의 "만료되면 쓰기가 끝났다"는 판단은 틀렸다: 만료는 개정을 commit할 권리만 끝낸다. 8.27이 판단을 바꿨다.) 예약을 읽지 못하면 trace가 실패한다. 새 ledger 이벤트·wire 필드·`BlobUnconfirmed` 변형·종료 코드는 없다.
- connector: 채택(`adopt_online_material_version`)과 다시 가져오기(`import_online_material_again`)는 기존 stream 버전 울타리를 그대로 쓴다. 읽은 뒤 commit 전에 요청이 들어오면 `Conflict`이고 그 batch의 본문은 저장되지 않는다는 것을 `connector_refresh.rs`·`connector_failures.rs`의 시험이 고정한다(시험은 batch의 topic 스냅샷 가드를 떼어 자료 stream 울타리만 남긴다).
- 남는 것: (a) 요청이 commit되는 순간에 예약을 막 넣은 업로드(PG에서 "요청 없음"을 읽은 뒤)는 `reserved`로 남을 수 있다. 제거 목록은 대상의 모든 비commit 예약을 이름 붙이므로 key는 지워지고, 개정 handler가 그 자료를 거절한다. (b) 만료 판단은 예약 시각 기준이며 업로드가 `put` 전에 멈추거나 클라이언트 timeout이 TTL을 넘는 경우는 보지 않는다(설계: 한 번의 저장 요청은 TTL보다 훨씬 짧다). 이 가정은 8.27에서 닫혔다: 만료만으로는 쓰기가 끝났다고 보지 않는다. (c) 다른 사람·다른 자료·이름 없는 업로드는 건드리지 않는다. 제거 목록에는 자료 등록자의 예약만 오른다(등록자만 개정할 수 있어 다른 사람의 업로드는 그 자료의 개정이 될 수 없고, 다른 토픽 구성원이 자료 id를 이름 붙여 삭제 완료를 붙잡지 못한다). (d) 이름 없는 업로드(자료를 이름 붙이지 않는 API 클라이언트, 이전 브라우저 번들)는 자료에 묶이지 않아 전처럼 예약이 만료돼 회수될 때만 지워진다. (e) 요청 뒤에 만든 업로드는 목록에 오르고 다음 제거 pass가 지우며, 그 자료의 개정 handler는 이미 거절한다. (f) 라이브 RustFS 시험(`erase_blobs_over_s3_removes_an_uploaded_revision_only_after_its_reservation_expired`)은 `#[ignore]`이며 운영자 환경의 실행은 구현 완료로 기록하지 않았다.
- 검증 상태: 오케스트레이터가 이 절에 대해 application 전체 시험(`deletion_blobs`·`deletion_completion`·`deletion_progress`·`recovery_deletion`·connector 겹침 시험 포함), server·cli 시험, web 단위 시험, adapters의 S3 단위 시험, 라이브 RustFS `--ignored` 시험(17개), `cargo xtask conformance`(메모리·Turso·PostgreSQL 18.6, 전사 동일), PG·Turso compose e2e(`attachments.spec.ts`·`deletion-audit-flow.spec.ts`), `cargo xtask verify`를 컴파일하고 실행했다(명령은 계획의 Auto Run Result 참고). 변이 확인: 요청 flip 제거, 대상 일치 검사 제거, 만료 규칙 무시, `remove`의 예약 목록 제거는 각각 시험을 실패시켰다.

- 후속 검토(2026-12-18, `story-connector-plan.md`의 "Follow-up Review (2026-12-18)"): 읽기 전용 검토의 네 주장을 코드로 검증했다. F1·F2·F3·F4 모두 사실이라 고쳤다. 개정 업로드(`material=`)는 이제 `store_revision_attachment`를 지나 자료의 삭제 요청 guard 아래에서 판단·예약한다. 등록자가 아니거나, 자료가 없거나 보이지 않거나 다른 토픽이거나 삭제가 요청된 경우는 모두 같은 `404`이고 아무것도 예약·저장하지 않는다(요청 여부를 알리지 않는다). 그래서 위 "남는 것"의 (a)(요청 commit 순간에 예약을 막 넣은 업로드)는 닫혔다: 예약은 요청 commit 전에 들어가 그 commit이 `reclaiming`으로 옮기거나, commit 뒤에 판단돼 거절된다. 요청 commit의 `reserved→reclaiming` 전이와 제거 목록은 자료의 토픽으로 한정된다(제거 목록은 등록자·토픽 모두). 복구 재적용(`erase_restored`)은 텍스트를 먼저 지운 뒤 예약을 읽고, 읽기가 실패하면 그 pass를 실패시킨다. 남는 것: 저장소 수준의 flip은 등록자를 알 수 없어(자료 등록자는 원장 stream에만 있다) 토픽까지만 한정한다. 다른 사람의 대상 예약은 서버 경로에서 만들어지지 않는다는 것에 기대며, 어댑터를 직접 쓰는 호출자가 그런 예약을 만들면 flip과 `reserved_uploads`가 그것을 `reclaiming`으로 옮길 수 있다(제거 목록은 등록자만 거른다). 같은 `?material=` 없는 업로드와 8.17 이전 클라이언트는 전과 같다.
## 8.18 복구 뒤 재요청하면 이미 접수된 삭제 진행 상태를 돌려준다 (2026-12-18)

- 해소 기록: 8.7 위험 (b)와 8.11 남김 (c). 복구 재생이 쓴 삭제 요청의 header actor는 시스템이고 causation은 cause라서 요청 서비스의 `first_receipt`가 사람의 영수증을 찾지 못해, 권한 있는 사람의 재요청이 재시도 가능한 `Unavailable`만 받았다. 이제 원장이 접수한 요청(`DeletionRefs.replayed`, `recovery_replay::is_replay_actor`)이 재생이 쓴 것이면 `replayed_result`가 그 재생의 멱등 기록(`recovery-replay:<cause>`, 이벤트와 같은 batch로 커밋돼 cursor token을 가진다)을 `recovery_replay::deletion_replay_receipt`로 읽어 `WorkbenchResultWire`(대상 = 자료, cursor = 재생 이벤트의 token)를 만들고, 사람의 키를 기존 빈 `bind_key` batch로 묶어 돌려준다. 새 이벤트·복구 기록 효과·wire·화면은 없다. 등록자·관리자 판정(8.1)과 그 앞의 판정 순서는 그대로다.
- 남은 것: (a) 재생의 멱등 기록이 없거나 cursor token이 비면 전처럼 재시도 가능한 `Unavailable`이다(성공으로 바꾸지 않음, 시험이 고정). 재생 이벤트와 그 멱등 기록은 같은 커밋이므로 정상 재생 뒤에는 둘 다 있다. (b) 재생 이벤트의 header actor는 여전히 시스템이고 감사 표면은 바꾸지 않았다. (c) 사람의 키는 재생의 결과로 묶이므로 다른 자료에 같은 키를 쓰면 기존 규칙대로 `Conflict`다. (d) 재생이 아닌 시스템 actor가 쓴 요청은 지금 없고, 생기면 `replayed`가 거짓이라 이전처럼 `Unavailable`이다.
- 검증 상태: 오케스트레이터가 이 절에 대해 `recovery_rerequest_scenario`(복구→재요청: 새 이벤트·효과·복구 기록 segment 없음, cursor가 재생 이벤트의 것, 같은 키 재전송, 다른 자료 키 `Conflict`, 등록자·지정 관리자는 같은 결과와 같은 진행 행, 권한 없는 구성원·비구성원은 명령과 `read_progress` 모두 `NotFound`, 재생 기록 부재·cursor 부재는 `Unavailable`)를 메모리·Turso·PostgreSQL에서 컴파일하고 실행했다(명령은 계획의 Auto Run Result 참고). 변이 확인: 재생 분기를 끄면 시험이 실패했다.

## 8.19 운영자 CLI가 삭제 요청을 접수한 뒤 제거를 한 번 돌린다 (2026-12-18)

- 해소 기록: 8.9 위험 (a)의 CLI 부분과 8.12 에픽 종료 seam 검토 (c). `ideapot-cli admin workbench`가 `RequestMaterialDeletion`을 commit하고 결과 JSON을 stdout에 낸 뒤, 같은 주체로 `retry_removal`(제거 → 판정)을 한 번 돌리고 stderr에 `deletion-removal: stage=<removing|remaining|confirmed|unreadable> reasons=<코드|none>` 한 줄을 낸다(`cli/src/deletion.rs`의 `removal_after_request`·`removal_line`). 사유는 `DeletionReasonWire` 선언 순서의 닫힌 코드이고 id·제목·label·저장소 메시지는 싣지 않는다. 제거·판정이 실패하거나 시간 제한을 넘으면 `stage=unreadable`(추측한 단계 없음, 완료로 보고하지 않음)이며, 요청이 commit됐다면 종료 코드는 0이고 JSON은 그대로다. 다른 workbench 동작의 출력은 바뀌지 않고, commit이 실패하면 줄도 제거도 없다. 권한은 서버와 같은 문(`material_read`가 `Pending`)이고 CLI는 권한 규칙·재시도 반복·주기 pass·요청자가 토픽을 떠난 경우의 예외를 더하지 않았다. 제한 시간은 서버와 같은 `ideapot_application::REMOVAL_PASS_LIMIT`(20초) 하나다. blob 저장소는 `blob_eraser_from_env`로 한 번 열어 명령에도 쓴다(열 수 없으면 전처럼 commit 전에 멈춤).
- 남는 것: (a) CLI가 열린 blob 설정이 가리키지 않는 저장소의 파일 key는 지우지 못한다. 그 요청은 `removing`+`blobs-not-removed`로 남고 요청자의 "다시 확인"이 서버를 통해 지운다. (b) 복구 기록 환경(`IDEAPOT_RECOVERY_S3_*`)이 없거나 열 수 없으면 제거는 그대로 돌고 줄에 `record-not-durable`이 붙는다(서버와 같다). (c) 프로세스 시험(`crates/cli/tests/workbench_deletion_removal.rs`)의 8.19 사례는 Turso 파일 원장의 텍스트 자료만 다뤘고(`ideapot-cli seed`가 Markdown만 등록하고 파일 등록에는 서버가 만든 업로드 예약이 필요하다), `removing`·`unreadable` 단계는 단위 시험, application의 `retry_removal` 시험과 `deletion-audit-flow.spec.ts`의 파일 자료 C로만 봤다. — 해소(8.23): 같은 시험 파일의 프로세스 시험 둘이 파일 자료를 두 번째 loopback S3 stub(`IDEAPOT_BLOB_BACKEND=s3`)에 두고 `removing`(stub이 key 제거를 500으로 거절)과 `unreadable`(stub이 제거에 답하지 않아 실제 20초 제한을 넘김)을 프로세스로 가린다. 둘 다 종료 코드 0, stdout JSON 한 값, 요청이 원장에 남음, `deletion-status` 19·`texts=removed`·`blobs=present`를 단언하고, 통제 시험이 정상 응답하는 stub에서 `remaining`과 `blobs=removed`를 확인한다. (d) 서버의 자동 제거가 실패한 요청, 구성원에서 빠진 요청자와 권한을 잃은 관리자는 여전히 스스로 돌릴 수 없다.
- e2e: `deletion-audit-flow.spec.ts`는 CLI 요청 뒤 곧바로 `Remaining`(제거 확인)을 보며, "읽기 전 `attest` 21" 거절은 `IDEAPOT_BLOB_BACKEND=local`과 빈 `IDEAPOT_BLOB_DIR`을 그 명령에만 준 파일 자료 C(작은 PDF 원본)의 실제 미제거 상태에서 확인한다.
- 검증 상태: 오케스트레이터가 이 절에 대해 `cargo fmt`, clippy(`-D warnings`), `ideapot-cli` 단위·프로세스 시험(`workbench_deletion_removal`: 접수 → stderr 한 줄·본문 제거·`deletion-status` `texts=removed`·재생 같은 줄·다른 동작은 줄 없음), application `deletion_progress`·`deletion_completion`, web 단위 시험, `deletion-audit-flow.spec.ts`(PG·Turso compose)와 `cargo xtask verify`를 컴파일하고 실행했다(명령은 계획의 Auto Run Result 참고). 변이 확인: `admin_workbench`의 제거 호출을 끄면 프로세스 시험이 실패했다. 제거·판정이 실패하거나 시간 제한을 넘는 경로(`stage=unreadable`)는 `bounded_outcome` 단위 시험이 고정하고, 시간 제한을 넘는 경우는 8.23의 프로세스 시험이 실제 20초로 다시 본다. 게이트 실패는 만들 수 없다: 요청을 commit하지 못한 구성원의 재생은 요청 서비스가 먼저 거절하므로(`material_deletion.rs`의 `authorize`) 프로세스 시험으로 만들 수 없다.

## 8.20 S-05 자료 목록이 갱신돼도 다시 확인 중인 행과 초점을 유지한다 (2026-12-18)

- 해소 기록: 8.9 에픽 종료 seam 검토(8.12) 항목 (e), "S-05 목록이 요청을 따라잡을 때 같은 진행 행이 다시 마운트된다". `MaterialSlot`이 "이 칸의 본문 읽기가 삭제 확인 중을 알렸는가"를 신호(`deletion_seen`, 칸이 사는 동안 유지, 한 번 참이면 유지)로 갖고 `SourceRecord`에 넘긴다. 칸은 컴포넌트 `SlotRecord`의 한 갈래에서 자료가 목록에 없거나 신호가 참이면 `PendingDeletionRecord`를 그리므로 목록이 따라잡아도 같은 위치의 같은 컴포넌트가 이어지고, 확인 중이던 `busy`·`notice`·읽은 단계·응답과 버튼의 초점이 유지되며 진행 읽기는 다시 시작하지 않는다. `SourceRecord`는 본문 읽기 답이 `DeletionPending`일 때 같은 spawn에서 신호를 세우고 자기 렌더에서는 진행 행을 그리지 않는다. 서버·wire·`Msg`·카탈로그·권한은 바꾸지 않았다.
- 시험: web 단위 시험 둘(`SlotRecord` 하네스: 본문 읽기가 먼저 알린 행이 목록 갱신 뒤 mutation 없이 이어짐, `settle_body_read`: 현재 열기의 "삭제 확인 중" 답만 칸에 알림)과 `e2e/material-deletion.spec.ts`의 시험 둘(목록 읽기를 막은 채 CLI로 요청해 본문 읽기가 행을 먼저 만들게 하고, 키보드 "다시 확인"의 응답을 보류한 뒤, 목록이 먼저 따라잡는 순서와 답이 먼저 오는 순서 각각에서 같은 버튼 노드·요청 수 불변(재시도 1, 진행 읽기 추가 0)·답 뒤 버튼 초점·알림 요소 한 번·경험 floor 1440×900/390×844를 단언한다).
- 알아 둘 것: "다시 확인"이 busy인 동안 버튼은 `disabled`라 브라우저가 초점을 내려놓고(공용 `ActionControl`의 규칙, 바꾸지 않음), 답이 오면 기존 규칙이 버튼으로 돌려준다. 완료로 버튼이 사라질 때의 결과 문장 초점은 그대로다. `deletion_seen`은 칸이 사는 동안 유지되며, 요청된 삭제가 같은 화면 세션 안에서 다시 읽히게 되는 경로는 없다.
- 검증 상태: 오케스트레이터가 `cargo fmt`, `cargo test -p ideapot-web --features server --lib materials`(62개 통과), clippy(`-D warnings`: server 기능의 모든 대상과 wasm32), `cargo xtask experience-check`·`cargo xtask verify`를 컴파일하고 실행했다. PG·Turso compose에서 `material-deletion`·`deletion-audit-flow`·`deletion-dependents`·`experience-gate` 스펙이 각각 21개 통과했고 `check:helpers`와 `typecheck`가 같은 실행 앞에서 통과했다. 변이 확인: 슬롯 시험은 진행 행 호출을 `div`로 감싸면 실패했고, 이전 `materials.rs`로 돌린 PG e2e는 같은 버튼 노드 단언에서 실패했다.

## 8.22 백업 거부 규칙의 자체 시험을 기본 검증에 포함한다 (2026-12-18)

- 해소 기록: 8.15 검토가 넘긴 "`scripts/pilot-backup.sh --self-test`가 `cargo xtask verify`와 CI에서 돌지 않는다". `xtask/src/main.rs`의 `run_pilot_backup_self_test`가 `cargo xtask verify`의 "Pilot backup refusal self-test" 줄에서 그 시험을 돌린다. 시험은 가짜 docker 함수만 쓰므로 Docker·네트워크·실행 중인 스택이 필요 없다(`node`와 `flock`은 필요하다). 실패하면 시험의 표준 출력과 표준 오류를 보여 주고 검증이 실패로 끝난다. 양성 대조 "PC: backup self-test rejects a loosened unproven-deletion refusal"은 `scripts/`의 사본에서 거부 기준을 `unproven > 2`로 느슨하게 바꿔 자체 시험이 81단계에서 실패하는지 확인한다(실제 스크립트는 건드리지 않는다). `determinism.yml`의 `positive-controls`가 이미 `cargo xtask verify`를 돌리므로 워크플로는 바꾸지 않았다.
- 남는 것: 이 시험은 가짜 docker에 대한 셸 판정이다. 실제 CLI·스택 쪽은 `crates/cli/tests/recovery_unproven.rs`(8.15)와 `scripts/verify-pilot-backup.sh`가 본다.
- 후속 검토 (2026-12-18, 계획서 "Follow-up Review"): F1 호출자의 `FAKE_*` 환경이 첫 장면을 바꾼다 — 확인, 자체 시험이 `FAKE_*`를 먼저 지운다. F2 양성 대조의 `cp -r`이 심볼릭 링크 스크립트를 따라 실제 파일을 덮어쓸 수 있다 — 확인, 복사본의 링크를 지우고 새 일반 파일에 쓴다(시험 추가). F3 `flock` 없을 때 임시 디렉터리가 남는다 — 확인, `node`·`flock` 검사를 `mktemp` 앞으로 옮겼다. F4 "바뀐 거부 규칙은 통과할 수 없다"가 시험보다 넓다 — 확인, `unproven=1` 경계 장면(91단계)과 `> 1` 변이 대조를 더했고 문서 주장을 좁혔다. 남는 것: `> 3` 이상으로 느슨한 규칙은 시험하지 않는다.

## 8.23 운영자 CLI의 삭제 중과 단계 조회 불가를 프로세스 시험으로 구별한다 (2026-12-18)

- 해소 기록: 8.19 남는 것 (c). `crates/cli/tests/workbench_deletion_removal.rs`의 프로세스 시험이 파일 자료(두 번째 loopback S3 stub이 blob 저장소, `IDEAPOT_BLOB_BACKEND=s3`)로 `removing`(stub이 key 제거를 500으로 거절해 key가 남음: stderr 정확히 `deletion-removal: stage=removing reasons=blobs-not-removed,inventory-unattested`)과 `unreadable`(stub이 제거에 답하지 않아 실제 `REMOVAL_PASS_LIMIT` 20초가 끝냄: stderr 정확히 `deletion-removal: stage=unreadable`, 소요 시간이 20초 이상 28초 미만)을 가린다. 둘 다 종료 코드 0, stdout JSON 한 값, 원장에 남은 요청, `deletion-status` 19·`texts=removed`·`blobs=present`를 단언한다. 정상 응답하는 stub의 통제 시험은 같은 요청이 `stage=remaining`이고 `blobs=removed`임을 보여 `removing`이 stub이나 고정물의 산물이 아님을 확인한다. 제품 코드와 20초 제한은 그대로이고(시험 전용 시간 단축은 제품 플래그 없이는 불가능해 쓰지 않음), `unreadable` 시험은 실제 20초를 기다려 약 22초 걸린다.
- 알아 둘 것: `object_store`의 `delete`는 `DELETE /<key>`가 아니라 다중 객체 삭제(`POST /<bucket>?delete`)를 보내므로 stub은 그 요청에 답한다(단일 `DELETE`는 대체 경로). stub의 제거 응답 동작(`DeleteBehavior`: 정상·거절·무응답)은 `crates/cli/tests/support/mod.rs`에서 시험이 고른다.
- 검증 상태: 오케스트레이터가 `cargo fmt --all --check`, `cargo clippy -p ideapot-cli --all-targets -- -D warnings`, `cargo test -p ideapot-cli --test workbench_deletion_removal --test recovery_unproven`(6개와 2개 통과), `cargo xtask verify`를 실행했다. 변이 확인: `Removing`의 단계 코드를 `remaining`으로 바꾸면 `removing` 시험이, `unreadable` 줄을 추측한 단계로 바꾸면 `unreadable` 시험이, 제거 결과를 명령 실패로 전파하면 두 시험이 각각, 제한을 300초로 늘리면 `unreadable` 시험(소요 30초)이 실패했다.

## 8.24 AI 명령 영수증에 답변과 요약 본문을 남기지 않는다 (2026-12-18)

- 해소 기록: DEL-01/S1/A1 — 삭제 요청이 `confirmed`가 된 뒤에도 `command_idempotency.result_bytes`에 개인 질문(`AskQuestion`)과 공유 요약(`ComposeSummary`)의 답변 평문이 남던 문제. 새 영수증은 `AnswerReceipt`(`services/answer_receipt.rs`)로 출력 참조(`output`: content_id·version)만 담고 `answer` 키가 없다. 같은 명령을 다시 보내거나 커밋 직후 결과를 만들 때 `present_result`가 현재 독자의 `AiImpact`로 판단한다: 삭제가 요청된 출력은 본문을 읽지 않고 `ModelAnswer::withheld()`를, 그 밖의 출력은 `ContentStorePort`로 본문을 읽어 복원한다(본문이 없으면 `Storage`, 커밋 뒤에는 `CallInterrupted`). `AiSessionResult`의 모양, 이벤트, 본문 행은 바꾸지 않았다. 8.11 절의 "어떤 서비스도 영수증에 답을 쓰지 않는다"는 기록은 틀렸고 그 자리에서 고쳤다.
- 알아 둘 것: (a) 이전 형식(본문 포함) 영수증은 시작할 때 같은 형태로 바뀐다: PG `migrate`(durable-identity 뒤, 한 트랜잭션), Turso `migrate`(`legacy_upgrade::upgrade` 뒤, 한 immediate 트랜잭션), 메모리 하네스의 `convert_answer_receipts`. 출력 참조는 영수증이 커밋한 이벤트(`sequence_numbers`)에서 `QuestionAnswered.answer` 또는 `SummaryComposed.output` 정확히 하나로 정하고, 정해지지 않으면 추측하지 않고 전환·`erase`·확인이 실패한다. (b) `ContentEraserPort::erase`는 지우는 참조를 출력으로 하는 본문 포함 영수증을 같은 트랜잭션에서 참조만 있는 형태로 바꾸고(무관한 영수증은 바이트 그대로), 새 `answer_receipt_bodies`가 읽기 전용으로 남은 본문 포함 영수증을 알려 `read_back`이 `StillStored`(남음)·`Unreadable`(읽지 못하거나 출력을 정할 수 없음)로 판정한다. 그래서 삭제 뒤 되살아난 구형 영수증은 완료 평가에서 `texts-not-removed`이고, 같은 제거를 다시 돌리면 바뀐다. (c) 이 변경 전의 바이너리가 같은 DB에 다시 쓰면 본문 포함 영수증이 다시 생긴다. 그 영수증은 다음 시작 전환이나 `erase`가 바꾸므로, 구 바이너리로 되돌린 뒤에는 삭제 완료를 다시 평가해야 한다. (d) 본문 포함 영수증의 사전 걸러내기는 두 명령 종류의 영수증 중 바이트에 `"answer"`(따옴표 포함 키)가 있는 행으로 넓게 잡고, 본문 포함 여부는 파싱(`holds_answer_body`)이 정한다. 그래서 JSON 띄어쓰기가 달라도 놓치지 않는다. (e) 이전 형식을 읽는 `present_result`의 분기는 아직 전환되지 않은 DB를 위한 것이며 전환 뒤에는 도달하지 않는다. (f) 시작 전환과 `erase`의 영수증 전환은 저장된 행만 바꾼다. 그 전에 받은 백업이나 WAL, 데이터베이스가 아직 회수하지 않은 이전 행 버전에는 옛 답변 본문이 그대로 남으며, 삭제한 본문 행과 똑같다. 그런 백업은 이 티켓이 아니라 기존 백업·복원 제거 절차(8.7)가 다룬다.
- 검증 상태: 오케스트레이터가 실행한 명령과 결과는 계획의 Auto Run Result에 있다.

## 8.25 접수를 입증할 수 있는 이미지로만 격리 복구본을 이관하고 재생한다 (2026-12-18)

- 해소 기록: (R1) `scripts/pilot-backup.sh restore`가 선택한 이미지가 접수 증명(8.14)을 아는지 모른 채 `recovery-apply`를 돌려, 8.7–8.13 이미지가 요청 전 덤프에 태그 10만 있는 기록(중단된 첫 요청)을 접수된 것으로 적용하고 본문을 지우던 문제. (R2) 마이그레이션 0021 덤프가 호환 검사를 통과하지만 재생 전에 이관되지 않아, 덤프 뒤의 삭제 재생(그리고 이미 덤프에 있는 삭제의 예약 읽기)이 없는 `attachment_reservation.target_material_id`(0022)에서 실패하고 재시도해도 같던 문제. `restore_recovery_gate`는 이제 (선택적 import 뒤, 어떤 `recovery-apply`보다 먼저) 읽기 전용·데이터베이스 없는 `recovery-check --expected-head`를 선택한 이미지로 돌려 `ok` 줄에 `unproven=`(`na` 또는 숫자)가 없으면 마커를 둔 채 거절하고, 그다음 `restore_migrate`가 `app /app/cli migrate`로 격리된 복구 DB를 이관한 뒤 `db-state`의 `migrations_applied_max`가 이미지의 내장 최댓값과 같음을 확인한다. 실패는 모두 마커를 유지하고 `recovery-apply`·서비스 시작에 닿지 않는다. 새 CLI 부명령·플래그·출력 필드는 없다(신호는 8.14가 더한 `unproven=` 필드다).
- 알아 둘 것: 이관이 실패하면 복구 DB가 일부만 이관되었을 수 있으므로 DB를 지우고 복구를 다시 한다(마커 안내와 같다). 능력 확인은 `unproven=` 값이 있는지만 보며 값의 의미나 이미지의 다른 결함은 보지 않는다.
- 검증 상태: 자체 시험 101–123단계(접수 증명 없는 줄·종료 비0·쓰레기·빈 값·import 순서·이관 실패·이관 뒤 수준 불일치와 읽기 불가)와 PostgreSQL 시험 `restore_migration_replays_a_0021_dump_after_migrating_it_holds_on_postgres`(0021 모양으로 되돌린 DB에서 재생이 데이터베이스 오류로 실패하고 원장·본문은 그대로, `migrate` 뒤 `applied 1, skipped 1`, 두 본문 삭제 확인, 두 번째 재생은 아무것도 적용하지 않음)를 더했다. 자체 시험은 고치기 전 게이트에 대해 101단계에서 먼저 붉게 실패했고(자체 시험은 첫 실패 단계에서 멈추므로 R1·R2 거절 단계 106–123이 따로 붉었음은 관찰하지 못했다), PostgreSQL 시험의 "이관 전 재생 실패 → 이관 뒤 성공"은 어댑터 동작이라 변경 전 코드에서도 같다(찾은 결함은 스크립트가 이관·확인을 하지 않는 것이다). 시험 함수를 소유한 `Arc<Pg>`로 넘기는 것만으로는 `tokio::spawn`의 `Send` 추론이 컴파일되지 않아 `LocalSet`의 지역 작업으로 돌린다. 오케스트레이터가 `cargo fmt`, clippy(`-D warnings`), 두 시험, `cargo xtask verify`를 돌렸다(명령과 결과는 계획의 Auto Run Result). 컴포즈 e2e `scripts/verify-pilot-backup.sh`는 한 번 돌렸으나 이 체크아웃에서 이미 `p1-up`에서 실패한다: `docker-compose.yml`(8.3, 5eaf8cf)의 playwright 서비스가 `TRACER_SCOPE_ADMIN_PASSWORD`를 필수로 요구하는데 그 스크립트가 쓰는 `stack.env`에는 없다(복구와 무관, 이 변경 전부터의 문제). 따라서 실제 이미지·compose로 `restore`의 이관 단계를 지나는 시험, 그리고 0021 덤프를 실제 스크립트로 복구하는 시험은 아직 없다.

## 8.26 내부 내보내기 사본과 과거 생성 초안까지 삭제를 확인한다 (2026-12-18)

- 해소 기록: DEL-02/DEL-03 — 삭제 요청이 `confirmed`가 된 뒤에도 (1) 원본을 인용하는 내보내기(`HandoffExported.bundle`: 원본에서 온 개념·관계, 원본이 들어간 초안을 담은 번들)의 저장 본문과 (2) 계보(`lineage`)가 원본을 근거(`Evidence`)로 든 모든 생성 초안 버전(`DraftGenerated`·`DraftPartsRegenerated`, 과거 버전 포함)의 저장 본문에 원본 제목이 남던 문제. `RemovalTargets::trace`가 새 종류 `ExportBundleCopy`(번들 본문 하나)와 `GeneratedDraftBody`(초안 본문 하나)를 나열하고, 이미 일반적인 `erase_requested`·`read_back`·완료의 `texts_read_removed`·복구 재생이 다른 본문처럼 지우고 읽어 확인한다. 저장되는 것은 없고 매번 원장 스냅숏에서 다시 도출한다.
- 알아 둘 것: (a) 내보내기 판정은 하나의 함수 `exports_carrying`(`deletion_targets.rs`)이고 `trace`와 완료의 `outside_copies`가 같이 쓴다. 입력 이벤트가 원본의 등록·개정이거나, 입력 본문이 삭제 목록에 있거나, 개념 의미·관계 버전의 출처가 원본이거나, 영향받은 초안을 항목으로 담은 내보내기다(마지막이 이번에 더해졌다: 그런 내보내기는 이제 바깥 사본으로도 보고된다). (b) 초안 판정은 `drafts_naming`: 어느 계보 항목(재생성 초안은 복사된 부분 포함 모든 부분)이 원본을 `Evidence`로 들거나 이미 나열된 본문 참조를 담으면 영향받는다. (c) 내보내기 이벤트, 다이제스트, 항목, 입력, 전달 진술, 초안 이벤트와 바깥 사본 알림은 원장에 그대로이고, 내려받은 파일을 회수했다고 말하지 않는다. (d) 배달·개념 상태를 접을 수 없으면 `trace`가 오류이고(`PortError::Unavailable`) "내보내기 없음"으로 읽지 않는다. 배달 이벤트가 없는 토픽은 아무것도 접지 않고, 내보내기가 없으면 개념 상태를 접지 않는다. (e) 번들은 제품이 다시 읽지 않고(읽기는 현재 상태로 번들을 다시 계산해 다이제스트만 비교한다) 지워진 초안 본문은 이미 `SourceUnavailable`로 읽히므로 두 본문을 지워도 살아 있는 동작이 사라지지 않는다.
- 검증 상태: 고치기 전 코드에 대해 `deletion_dependents stored_derivative`(6개 중 5개 실패)와 공용 시나리오 `stored_derivative`(메모리·Turso·PostgreSQL 모두 1단계 "제거 목록"에서 실패)가 먼저 붉었다. 고친 뒤 `cargo test -p ideapot-application --test deletion_dependents stored_derivative`, `cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance stored_derivative -- --include-ignored`, `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance stored_derivative`, 메모리 `persistence_conformance stored_derivative`가 통과하고 `cargo fmt --all -- --check`, 변경한 두 크레이트의 `clippy -D warnings`, `cargo xtask verify`가 종료 코드 0이다. 시나리오는 실제 명령(초안 생성 두 번, 실제 이의 제기 뒤 `update_artifact` 재생성, 개념 내보내기, 공식 기록만 내보내기, 최신 초안 내보내기)으로 만든 사본을 지운 뒤 내용 저장소를 직접 읽고 `holders_of(제목)`로 모든 열을 검색한다. 남은 것: 복구(`erase_restored`) 경로에 내보내기·초안이 있는 시험은 없다(공용 `trace`·`erase_requested`·`read_back`을 쓰는 것만 확인됨, 낮음).

## 8.27 예약 업로드가 뒤늦게 첨부를 되살릴 수 없을 때만 삭제를 확인한다 (2026-12-18)

- 해소 기록: DEL-04/S3 — 개정 업로드는 삭제 guard 아래에서 key를 예약하고 guard를 푼 뒤에야 `put`하는데, 삭제 쪽은 `expires_at_micros <= now`를 "쓰기가 끝났다"(`ReservedUpload.write_ended`)로 읽었다. 만료는 개정을 commit할 권리만 끝내므로, 짧은 TTL에서 `put`이 멈춰 있는 동안 삭제가 key를 지우고 `Missing`을 읽고 만료 검사를 통과해 `confirmed`를 보고한 뒤 `put`이 바이트를 되살릴 수 있었다. 이제 개정 업로드(`store_revision_attachment`)는 key별 쓰기 guard(`upload_write_guard_key`: 영(nil) 주체, 명령 종류 `AttachmentUploadWrite`, key = blob key, 기존 `CommitPort::acquire_command_guard`)를 `put` 내내 쥐고, 예약이 아직 `Reserved`일 때만 `put`을 시작하며, `put` 뒤에 예약을 다시 읽어 `Reserved`가 아니면(삭제 요청의 commit이나 정리가 `Reclaiming`·`Reclaimed`로 옮겼다) 자기 바이트를 지우고 `NotRevisable`로 거절한다(지우기 실패는 `Store(Blob)`이고 다음 pass가 key를 찾아 지운다). `RemovalTargets::with_reserved_uploads(content, commit, now)`는 업로드를 만료됐고, `Reserved`가 아니고, 쓰기 guard를 최대 200 ms(`WRITE_GUARD_WAIT`) 안에 잡을 수 있을 때만 `write_ended`로 판정한다. guard가 잡혀 있거나 기다림이 시간 초과·오류로 끝나면 쓰기가 남은 것으로 보고 `RetentionUnverified`로 둔다. 세 호출자(`deletion_progress`, `deletion_completion`, `recovery_erasure`)는 `replay.commit`을 넘긴다. 스키마·마이그레이션·포트 메서드·wire·`reclaim_expired`·등록 업로드(`store_attachment`)는 바꾸지 않았다.
- 알아 둘 것: (a) guard는 프로세스(Turso 프로세스·파일 잠금, PG advisory lock, 메모리 mutex)가 죽으면 풀리므로 죽은 쓰기 때문에 삭제가 영원히 막히지 않고, 다시 뜬 프로세스는 이미 `Reclaiming`으로 막힌 예약에 게시할 수 없다. (b) 남는 위험: 죽은 쓰기가 이미 다 보낸 PUT을 저장소가 guard가 사라진 뒤에 적용할 수 있다. (c) guard 대기 시간 초과는 진행 중인 쓰기와 구별할 수 없어 `RetentionUnverified`이며 다음 pass가 다시 판단한다. (d) 다른 자료의 예약과 파일은 건드리지 않는다. (e) 쓰기 guard는 `put` 내내 PG guard 세션 하나(기본 한도는 주 pool의 4배) 또는 Turso 잠금 파일 하나(256개 중 하나를 다른 명령과 나눈다)를 쥔다: 개정 업로드는 사람의 속도라 감수했고, 한도를 따로 두려면 포트 변경이 필요해 이 티켓 밖이다. (f) Turso `ProcessLocal` 잠금(메모리·적합성 전용)은 다른 프로세스의 쓰기를 보지 못한다. 제품 런타임은 PG 또는 공유 파일 잠금(`new_dev`)이라 해당하지 않는다. (g) 쓰기 중 guard 대기가 시간 초과되면 진행 중인 쓰기로 읽어 `RetentionUnverified`로 남기며(안전한 쪽), PG와 Turso에서 취소된 대기가 잠금을 남기지 않음을 적합성 시나리오 `upload_write_guard`가 세 backend에서 고정한다.
- 검증 상태: 고치기 전 코드에서 `cargo test -p ideapot-application --test deletion_blobs outstanding_put`은 1개 통과(죽은 쓰기 guard 시험), 1개 실패(요청 commit과 TTL 경과 뒤 멈춘 `put`이 있는데 pass가 업로드를 `Removed`로 보고)했다. 고친 뒤(`RUST_LOG=warn`): `cargo test -p ideapot-application --test deletion_blobs outstanding_put`(4개: 멈춘 `put`, 죽은 쓰기, put 시작 전 거절, 만료됐지만 아직 `reserved`인 예약) 통과, `deletion_blobs`·`revision_upload`·`deletion_completion`·`deletion_progress`·`recovery_deletion`·`persistence_conformance` 통과, `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance`와 `--features pg --test pg_persistence_conformance -- --include-ignored`(적합성 시나리오 `upload_write_guard` 포함) 통과. 변이 확인: `put` 전 예약 검사 제거와 `state != Reserved` 조건 제거는 각각 새 시험을 실패시켰다. `cargo xtask verify`는 종료 코드 0(명령·종료 코드는 계획의 Auto Run Result 참고).

## 8.28 보이지 않는 원자료의 삭제도 AI 전송과 결과 저장을 막는다 (2026-12-18)

- 해소 기록: DEL-05/A3 — 세션 주인이 읽을 수 없는 자료(등록자만 보는 자료, 공유가 끝난 자료)에서 만들어진 과거 답변이 개인 질문의 프롬프트나 요약의 입력에 실려 있을 때, 그 자료의 삭제 요청이 `ModelWait` 중(질문), 마지막 스냅샷 뒤·결과 commit 앞(요약·질문), 또는 모델 호출 중(질문)에 들어와도 아무 것도 막지 못하던 문제. 호출은 보이는 스트림의 버전만 고정했고 숨은 자료의 스트림은 어느 비교에도 없어서, 질문은 그 답변을 공급자에게 보냈고 요약은 삭제 pass 뒤에 새 사본을 저장했다. 이제 두 호출은 실제로 쓴 답변(질문은 프롬프트에 남은 턴, 요약은 고른 턴)이 기록한 입력의 원자료를 보는 사람과 무관하게 추적하고(`AiImpact::provenance_roots`: 삭제 요청 여부와 상관없이 토픽의 모든 자료에 대해 `deletion_derived`와 같은 판정을 돌려 출력별 뿌리를 얻는다), 그 뿌리의 삭제 요청을 두 번 막는다. (1) 보내기 직전 새 스냅샷의 `AiImpact`가 보낸 턴을 가리면 `Conflict`(질문은 결과 기록 직전에도 `CallConflict`; 요약은 원래 있던 두 검사가 그대로다). (2) 원자적으로: `TopicSnapshotGuard`에 `deletion_position`·`deletion_roots`(`with_deletion_roots`, `matches_deletion_request`)가 생겨, 그 뒤에 같은 토픽에서 뿌리의 `MaterialDeletionRequested`가 커밋됐으면 메모리·Turso·PostgreSQL 커밋이 모두 `Conflict`로 거절한다(승인 가드 옆, 쓰기 전, 같은 순서 장벽 아래). 위치는 판정한 스냅샷의 `authorization_position`(같은 읽기에서 잡은 원장 머리)이라 명시 검사가 그 위치까지, 원자 가드가 그 뒤를 맡는다. 스키마·마이그레이션·wire·이벤트·다른 AI 명령은 그대로다.
- 알아 둘 것: (a) 가드는 삭제 요청만 본다: 뿌리의 개정, 다른 자료의 요청·개정, 다른 토픽의 요청은 호출·commit을 실패시키지 않고(스트림 고정이 아니라 이벤트 종류와 자료 id로 판정), 거절은 기존 `Conflict`/`CallConflict`뿐이라 식별자나 삭제 사실을 돌려주지 않는다. 뿌리 식별자는 포트 안의 가드에만 있고 어디에도 기록·응답되지 않는다. (b) 뿌리는 기록된 출처(`used_content`·`used_event_ids`, 요약은 인용 자료)가 있는 출력에서만 얻는다. 출처가 기록되지 않은 구형 출력(`untraced`)은 뿌리가 없어 이 가드가 막지 못한다. 그런 출력이 질문의 프롬프트에 실리는 것은 이 티켓 이전부터의 동작이며 바꾸지 않았다. (c) 다른 모델 호출 서비스(자동 질문, 폭·깊이, 문구 명료화, 주장 초안)는 아직 이 가드를 쓰지 않는다: 이 티켓은 개인 질문과 요약으로 한정했다. (d) PG·Turso 쿼리는 토픽으로 거른 `MaterialDeletionRequested` 행만 읽고 해독해 일치시킨다(`MaterialGrants`와 같은 방식, 해시로 묶인 페이로드와 대조).
- 검증 상태: 고치기 전 코드에서 `cargo test -p ideapot-application --test deletion_dependents hidden_root`는 9개 중 6개 실패했다(질문 `ModelWait`·보내기 직전 스냅샷 뒤·모델 호출 중·요약 최종 승인 읽기 뒤 모두 전송·저장됨). 고친 뒤(`RUST_LOG=warn`) 11개 통과, `persistence_conformance`·`turso_persistence_conformance`·`pg_persistence_conformance -- --include-ignored`(공용 시나리오 `deletion_root_fence`, `approval_only`와 `material_grants` 범위 모두) 통과, `cargo fmt --all -- --check`, 변경한 두 크레이트의 `clippy -D warnings`, `cargo xtask verify`가 종료 코드 0이다. 변이 확인: `with_deletion_roots`를 무력화하면 `hidden_root` 시험 5개가 실패한다. 명령·종료 코드는 계획의 Auto Run Result에 있다.

## 8.29 실제로 재생되는 접수 기록만 삭제의 내구 증거로 삼는다 (2026-12-18)

- 해소 기록: R3 — 완료 판정(`record_state`, 8.8)은 기록에 이 자료의 삭제 효과가 아무거나 있고 원장이 그것을 반영하면 내구로 읽었다. 다른 요청의 거절된 효과(`ByOtherRequest`)나 접수가 기록에 들어오지 않은 요청도 `Durable`이었는데, 오래된 백업의 복구(`replay`, 8.14)는 같은 요청의 `RequestAccepted`가 있어야만 요청을 적용한다. 두 판정이 다른 증거를 읽었다. 이제 `record_state`는 요청 자신의 효과(`Original`: 지금 원장의 요청 이벤트 id, `Replayed`: 재생된 요청의 causation이 가리키는 cause)를 찾아 그 cause의 `RequestAccepted`를 요구하고(`VerifiedRecord::accepted_sequence`), 증거 위치(`RecordState::Durable::sequence`)는 그 접수가 든 구간이다. 접수가 없으면 새 닫힌 값 `RecordState::NotAccepted`(CLI `record=not-accepted`), 다른 요청의 효과만 있으면 `NotInRecord`다. 어느 쪽이든 차단 사유는 `record-not-durable`이다.
- 해소 기록: R4 — 커밋은 됐으나 결과 task가 사라진 요청은 기록에 접수가 없는데, 그때 라이브 `unproven`은 0이라 runbook은 `recovery-resolve`를 건너뛰라고 했고, 더 오래 보관한 백업은 그 기록으로 복구가 거부됐다(`Unproven`). 이제 `scripts/pilot-backup.sh backup`은 첫 `recovery-check`(DB 없음, 바닥 포함) 뒤, `--with-db` 검사와 내보내기 앞에 `recovery-resolve`(`--writers-stopped` 없이, 접수만)를 돌린다. 종료 0과 16은 이어 가고(16은 원장에 없는 요청이 남았다는 뜻이며 기존 `unproven` 규칙과 `--accept-unproven-deletions`가 그대로 판정한다), 다른 종료는 아무것도 남기지 않고 중단한다. 백업은 `RequestRejected`를 쓰지 않는다. 새 카운터·wire·마이그레이션은 없다. runbook(`docs/pilot-operations.md` 백업 단계, `recovery-resolve`)을 고쳤다.
- 해소 기록: R5 — `RecoveryEffect::shape_ok`가 tag 11/12(`RequestAccepted`·`RequestRejected`)의 `cause_position`을 받아 주었다. 이제 두 종류는 cause id와 시각만 가지며, `cause_position`이 있으면 `Segment::decode`는 `BadShape`, `chain_from_files`는 `Invalid`(가져오기 거부, 기록은 늘지 않음)다. 다른 종류의 모양은 그대로다.
- 알아 둘 것: (a) 8.8 이전 형식처럼 접수 없는 의도만 담은 기록은 `recovery-resolve`가 접수를 덧붙일 때까지 내구가 아니다. (b) 요청이 원장에 없고 `--writers-stopped`도 없으면 백업은 그 요청을 접수도 거절도 쓰지 않으며 `unproven`으로 남는다. (c) 백업의 `recovery-resolve`는 쓰기 주체가 멈춘 상태에서만 의미가 있고(백업의 기존 전제), 백업은 첫 `recovery-check`(바닥 포함) 뒤에 이것을 돌리므로 낡거나 갈라진 기록에는 아무것도 덧붙이지 않는다. 정산 뒤 head가 달라질 수 있어 plain 검사를 다시 돌리고 그 head로 `--with-db` 검사·내보내기와 비교한다. (d) 중단 메시지의 "nothing was kept"는 백업 세트에 대한 말이다: `recovery-resolve`가 라이브 기록에 덧붙인 접수는 백업이 중단돼도 남는다(원장에 커밋이 있다는 사실의 기록이고 다시 덧붙여도 멱등이다). (e) `deletion-status`의 `record=durable:<n>`에서 `n`은 이전에는 삭제 의도가 든 구간이었고 이제는 그 요청의 `RequestAccepted`가 든 구간이다(대개 바로 다음 구간).
- 알아 둘 것 (이어서): (f) 서버 경로(`recording_commit_over`)는 결과를 분리 task로 쓰므로 요청 직후 짧은 순간 S-05는 `record-not-durable`(`record=not-accepted`)을 보일 수 있고 결과가 기록되면 사라진다. 짧게 사는 CLI 명령은 같은 commit 안에서 결과를 쓰므로 영향이 없다. (g) 실제 이미지·compose 스택으로는 확인하지 않았다(백업 스크립트는 가짜 `docker` 자체 시험, 접수·복구는 메모리 backend 시험): 실제 이미지 리허설은 8.35의 몫이고, 이 티켓의 e2e 명세(`deletion-audit-flow`, `material-deletion`)는 실행하지 않았다.
- 검증 상태: 고치기 전 코드에서 `cargo test --no-fail-fast -p ideapot-application --test deletion_completion --test recovery_deletion --test recovery_replay recovery_evidence`는 `deletion_completion` 3개 실패(다른 요청의 거절이 `Durable { sequence: 1 }`, 접수 없는 의도가 `Durable`, 증거 위치가 접수 segment 4가 아니라 의도 segment 1), `recovery_deletion` 3개 통과(재생·`resolve_unproven`은 이미 맞다: R4의 결함은 runbook과 백업 절차), `recovery_replay` 1개 실패(`cause_position`이 있는 결과가 가져오기를 통과)했고 `cargo test -p ideapot-domain recovery_outcome`은 1개 실패(tag 11·12의 `cause_position`이 decode됨), `scripts/pilot-backup.sh --self-test`는 step 130에서 실패(`recovery-resolve`를 부르지 않음)했다. 고친 뒤(`RUST_LOG=warn`) `recovery_evidence`(`deletion_completion` 4개, `recovery_deletion` 3개, `recovery_replay` 1개), `recovery_outcome` 2개, `scripts/pilot-backup.sh --self-test`, `cargo test -p ideapot-application --tests`, `cargo test -p ideapot-cli --test workbench_deletion_removal`(6개), `cargo clippy -D warnings`(application·domain·cli, all targets), `cargo check --workspace --all-targets`, `cargo xtask verify`가 종료 코드 0이다. 자세한 기록은 계획의 Implementation Notes와 Auto Run Result.
