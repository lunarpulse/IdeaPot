---
title: '8.21 삭제 회귀 시험을 보강하고 남은 중복을 정리한다'
type: 'chore'
ticket: '21'
created: '2026-12-18'
status: 'done'
baseline_revision: '9d09c271818178c5333cfe1b3b85c51fa06cae82'
route: 'full'
route_source: 'auto'
risk: 'low'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter', 'edge-case-hunter', 'verification-gap', 'intent-alignment']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-5-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-refactor-sweep-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 8.5와 8.11이 남긴 삭제 회귀 시험의 빈틈이 있다. (1) 지운 자동 질문·단계 출력(`automatic-question`·`automatic-answer-review`·`automatic-context-check`)과 삭제된 공유 요약의 읽기에 삭제 뒤 fixture가 없다. (2) CLI `open_with_request`(요청·토픽 일치)와 웹 `material_target`(사용자·토픽·자료 ID 순서)는 시험 없이 옮겨졌다. 또 8.11이 고르지 않은 중복이 남았다: 같은 문장의 두 `Msg`, pg·turso 본문 조회와 commit 경계 판정, turso 즉시 트랜잭션 서문, 삭제 e2e의 공통 상수, 호출처 없는 `read_workbench_material_reflected`.

**Approach:** 새 시험은 보호를 빼면 실패하는 것만 더하고(각 변이 확인), 정리는 동작이 같고 conformance가 보장하는 것만 합친다. 합치지 않은 항목은 이유와 함께 기록한다. 제품 동작·wire·ledger·migration·transcript는 바뀌지 않는다.

## Boundaries & Constraints

**Always:**

- 정리는 동작 보존이다. 정리 전후 `cargo xtask conformance` transcript가 바이트 단위로 같다.
- 중복 합치기는 두 본문이 동작까지 같을 때만 한다. 다르거나 SQL·락·borrow 모양이 달라지면 합치지 않고 이유를 남긴다.
- `Msg` 두 변형은 한 변형으로 합치고 `example_index`는 빈틈 없이 다시 맞춘다. 두 locale의 문장은 바뀌지 않는다.
- 삭제된 자료 읽기의 권한·사유 정책(8.13), 요청 조건(8.1), 제거 대상(8.3·8.4)은 바꾸지 않는다.
- 새 시험은 결정적이고 격리되며 보호를 제거하면 실패한다.

**Never:** 새 ledger 이벤트·wire 필드·`Msg` 변형·migration·endpoint 추가, 호출되지 않는 `read_workbench_material_reflected` 밖의 `#[server]` 함수 제거, 동작이 다른 pg·turso 본문의 억지 공통화, `.env` 편집, 시험을 위한 구현 코드 우회.

## I/O & Edge-Case Matrix

| 시나리오 | 입력 / 상태 | 기대 동작 | 오류 처리 |
|---|---|---|---|
| 지운 자동 출력 | 자료 M으로 만든 자동 질문·답변 검토·맥락 점검 출력이 있는 세션에서 M 삭제 요청 후 `erase_requested` | 세션·실행 읽기는 계속 성공하고 지운 출력은 본문 없이(withheld/숨김) 읽히며 본문이 새지 않는다. 무관 출력은 그대로 | 본문 부재가 읽기 실패가 되지 않는다 |
| 지운 요약의 공유 읽기 | 공유된 요약의 원문 M을 지운 뒤 받은 사람·보낸 사람이 공유 읽기 | 요약 본문 없이 withheld, 사유는 읽는 사람별 정책(8.13) 그대로. 세션 읽기는 출력 ref만 가진다 | 읽기 전체가 `Unavailable`이 되지 않는다 |
| CLI 요청 확인 | `deletion-copy register/gone`에 다른 토픽의 id 또는 없는 요청 id | `no-such-request`(종료 11), 아무 사본도 등록되지 않는다 | 같은 토픽·요청이면 통과 |
| 자료 대상 순서 | 서로 다른 사용자·토픽·자료 ID 문자열 | 튜플이 (사용자, 토픽, 자료) 순서로 각자의 ID를 담고, 파싱되지 않는 ID는 "not found" | 어느 자리의 오류든 같은 메시지 |

</intent-contract>

## Code Map

- `crates/application/tests/automatic_questions.rs` -- 자동 질문 `World`(`present`, `run`, `view`), `a_question_resting_on_a_withdrawn_and_unshared_source_stays_hidden`가 패턴. 삭제 뒤 fixture 없음. 읽기는 `services/automatic_questions.rs`(`history_withheld`, `question_current`, `revoked_questions`, `step_output`의 `.ok()`).
- `crates/application/tests/deletion_dependents.rs` -- `Case`/`World`, `erased_outputs_of_every_purpose_still_read_as_withheld`(일반 턴·요약·세 목적만), `a_share_made_before_the_request_reads_back_without_text...`(요청 뒤 공유 읽기이나 `erase_requested` 이후는 없음).
- `crates/application/src/services/{sharing,ai_impact,content_erasure}.rs` -- 공유 읽기(`content()`)와 withheld 규칙. 구현 변경 불필요; 시험 변이는 가드를 끄는 임시 편집으로 확인 후 되돌린다.
- `crates/cli/src/deletion.rs::open_with_request`, `crates/cli/tests/workbench_deletion_removal.rs` -- 프로세스 시험 하네스(`seed`, `cli`, `Stub`). `deletion-copy register|gone|attest`(`--topic --request --kind --label`)는 `ensure_request` 뒤에만 쓴다.
- `crates/web/src/workbench.rs::material_target` -- 순수 파싱을 함수로 떼어 단위 시험. 호출처 `read_workbench_material_state(_reflected)`, `read_workbench_deletion_progress`, `retry_workbench_deletion`. `read_workbench_material_reflected`(호출처 없음)와 `TopicWorkbenchService::material_reflected`(`application/src/services/workbench.rs`, 다른 호출 확인 후)만 제거.
- `crates/web/src/i18n.rs`·`i18n/{en,ko}.rs`, `material_forms.rs:2190`, `materials.rs:1639` -- `DeletionRemoteOriginalBefore`/`Row`를 한 변형으로.
- `crates/adapters/src/{pg,turso}/{ledger,topic_store,commit}.rs`, `ledger_codec.rs` -- 같은 파일 안의 본문 조회 `SELECT body FROM topic_content` 반복, commit 경계(`own command_id` vs `next`) 판정이 체크포인트 읽기와 `verify_snapshot`에서 반복. turso의 `Immediate` 트랜잭션 서문.
- `e2e/{deletion-audit-flow,deletion-dependents,material-deletion}.spec.ts`, `e2e/support.ts` -- 중복 상수(`requestName`, `materialsName`/`materialsOf` 등 값이 같은 것).

## Tasks & Acceptance

**Execution:**
- [x] application 시험 -- 지운 자동 질문·단계 출력과 삭제된 공유 요약의 읽기 fixture 추가 (각 변이 확인)
- [x] `crates/cli/tests/workbench_deletion_removal.rs` -- 다른 토픽·없는 요청 id가 사본을 등록하지 못함을 고정
- [x] `crates/web/src/workbench.rs` -- `material_target` 파싱 분리와 순서 시험, 호출처 없는 서버 함수 제거
- [x] `crates/web/src/i18n*` 외 -- 같은 문장 `Msg` 합치기와 `example_index` 재번호
- [x] `crates/adapters` -- 동작이 같고 conformance가 보장하는 본문 조회·commit 경계·즉시 트랜잭션 서문만 합침; 그 밖은 사유 기록
- [x] `e2e/*` -- 같은 값의 상수 공유
- [x] `deferred-work.md` -- 8.5·8.11 남김 줄 해소 표시

**Acceptance Criteria:**
- Given M으로 만든 자동 질문·단계 출력이 있고 M을 지웠을 때, when 세션·자동 실행을 읽으면, then 읽기는 성공하고 본문이 보이지 않으며 가드를 빼면 새 시험이 실패한다.
- Given 지워진 공유 요약, when 받은 사람과 보낸 사람이 공유 목록을 읽으면, then 본문이 없고 사유는 8.13 정책 그대로이며 가드를 빼면 새 시험이 실패한다.
- Given 다른 토픽의 id나 뒤바뀐 자료 ID, when CLI 사본 명령이나 자료 대상 파싱을 하면, then 통과하지 않고 해당 검사를 빼면 새 시험이 실패한다.
- Given 정리 전후, when `cargo xtask conformance`를 돌리면, then 메모리·Turso·PostgreSQL transcript가 같다. `cargo xtask verify`, experience-check, PG·Turso 삭제 e2e가 통과한다.

## Implementation Notes

- Four edit-only `omp -p` children implemented disjoint slices (application tests; cli+web; adapters; e2e); the main session ran every formatter, compiler, test, mutation check and compose stack (logs under `/tmp/b821`, `RUST_LOG=warn`, inherited `CARGO_TARGET_DIR`, run-owned env file `COMPOSE_ENV_FILES=/tmp/b821/run.env`, evidence `/tmp/b821/evidence`).
- Automatic-output fixture: no real automatic call carries a material's text in its prompt (claims only), so the test appends a second `EvidenceUsed` fact that records the chosen outputs as made from the material body; the session read keeps the latest provenance. Deletion request, `RemovalTargets::trace`, `erase_requested`, `AiImpact` and the presenters are real.
- Merged: one `Msg::DeletionRemoteOriginal` (indexes dense, last is 2550); `ledger_codec::is_commit_boundary` (pg and turso checkpoint reads and `verify_snapshot`); pg `stored_body` (two sites) and turso `commit::stored_body` (four sites); turso `begin_immediate` (15 sites); e2e `requestName`, `materialsName`, `recordNotDurable`, `Locale` in `support.ts`; removed the `#[server]` `read_workbench_material_reflected`.
- Skipped merges: `TopicWorkbenchService::material_reflected` stays (`material` calls it); pg `topic_content` reads that use `fetch_one` inside a transaction and the pool-executor `get` (different executor and missing-row handling); turso `ledger_writer.rs` preamble (maps through `write_error`); the two `materialsOf` helpers (one defaults the locale) and the per-spec narrowed password reads.
- Turso `verify_snapshot` now decodes `own` before the predicate: the old code skipped decoding it at the head. Only a non-text `command_id` (column is `TEXT NOT NULL`, written only by the adapter) could tell the difference.

## Plan Change Log

## Review Triage Log

### 2026-12-18 — Review pass
- verdicts: 18 rows (repeated findings of several lenses share a row) — high 0, medium 0, low 8, false 8, no-finding reports 2, maybe-false 0
- findings:
  - `[false]` `[reject]` blind: plan unfinished while `in-review`, no mutation record, no reasons for unmerged items — written in Implementation Notes and Auto Run Result at finalize; mutation checks were run (see Auto Run Result).
  - `[false]` `[reject]` blind: `deferred-work.md` not updated — updated in this change (8.5 and 8.11 lines marked resolved).
  - `[false]` `[reject]` blind: `TopicWorkbenchService::material_reflected` left unused — `TopicWorkbenchService::material` calls it (`services/workbench.rs:1508`), so it is used; the diff scope was the uncalled server function only.
  - `[low]` `[reject]` blind, edge (two rows), intent-alignment: turso `verify_snapshot` decodes `next` when the own row is missing and `own` when there is no next row, where the old code skipped both — only a non-text `command_id` can tell (column `TEXT NOT NULL`, written only by the adapter); a lazy match would put half of the predicate back at the call site. Kept; recorded as residual risk.
  - `[low]` `[patch]` blind: comment in turso `checkpoint_rows` says the successor is "read" only for an own row though the query has run — reworded to "decoded"; the repeated call-site comments stay (they name why `NotACommitBoundary`).
  - `[low]` `[patch]` blind, verification-gap, edge: CLI test's positive case only asserted the absence of `no-such-copy` — now asserts `gone` exits 0 with `deletion-copy: ok gone request=` after the correct-topic `register`; test re-run green.
  - `[low]` `[reject]` blind, edge: new tests index `shares[0..3]`, `steps[0..1]`, `before[1]` and `topics[1]` — the same positional reads the neighbouring tests use (`shares[0]`, `shares[2]` in `a_share_made_before_the_request_...`); a renumbered return would fail loudly, not pass.
  - `[low]` `[reject]` blind, verification-gap, intent-alignment: automatic-output test appends a hand-built `EvidenceUsed` fact — unavoidable until an automatic call carries a material's text; documented in the test, the plan and `deferred-work.md` 8.5 with the follow-up condition.
  - `[low]` `[reject]` blind: `request_and_erase` repeats the request/trace/erase wiring of `deletion_dependents.rs` — the two harnesses (`World` of `automatic_questions.rs`, `Case` of `deletion_dependents.rs`) share no helper module and each pipeline is a few calls.
  - `[false]` `[reject]` blind: shared-summary test covers only the recipient and the sharer — the administrator and other-reader reason policy is pinned by `the_deletion_reason_is_told_only_to_the_registrant_and_a_persisted_administrator` and `the_presenters_tell_the_deletion_only_to_a_session_owner_who_may_ask_about_it`; this test pins that the erased text is gone and the shared read still succeeds.
  - `[low]` `[reject]` blind: `materialsOf` still types its locale `"en" | "ko"` and `deletion-audit-flow.spec.ts` keeps `pendingHeading`/`sentences` — they differ per spec (default locale, per-spec catalog); a type-only change would need both compose stacks re-run for no behavior.
  - `[false]` `[reject]` blind: `example_index` renumber may leave keyed tables off by one — `examples_cover_every_variant_exactly_once` asserts a dense `0..N` permutation in index order and passed; grep finds no other table keyed by these indexes.
  - `[false]` `[reject]` edge: `is_commit_boundary` with an empty `command_id` — the old predicates compared strings the same way; the column is `NOT NULL` and written by the adapter from a UUID.
  - `[false]` `[reject]` edge: removed server function may still have callers — grep of `crates`, `e2e`, `xtask`, `docs` found none; `cargo clippy` for the server and wasm builds and the compose e2e passed.
  - `[false]` `[reject]` edge: unused imports after the refactor — clippy `-D warnings` for all targets passed.
  - `[low]` `[reject]` edge: fixture-ids (`0xdead`, `0xE000…+n`) are hard-coded — they only need to avoid `World`'s ids; the tests pass and a collision would fail the commit loudly.
  - `[none]` `[reject]` verification-gap: no gaps — it traced the boundary predicate (conformance `assert_every_cutoff`, `append_after_signature`), the `Msg` density test, `parse_material_target`, the CLI and application tests to their guards.
  - `[none]` `[reject]` intent-alignment: descriptive (readings: service-layer vs storage-layer vs user-visible surface; narrow vs broad cleanup) — the diff implements the service-layer tests plus the named cleanups; surfaces it names were run: `cargo xtask conformance` (identical transcripts), PG and Turso compose e2e, conformance covers the PG/Turso reads. The `material_target` callers' argument order is pinned only by the e2e material reads (not by a unit test) — recorded as residual risk.

## Auto Run Result

**Done.**
- **Summary:** regression tests for erased automatic question and step outputs, the shared summary read after erasure, the CLI request/topic check and the material-target id order; behavior-preserving cleanup of the duplicated `Msg`, the commit-boundary predicate, the `topic_content` body lookups, the turso immediate-transaction preamble, the deletion e2e constants and the uncalled `read_workbench_material_reflected` server function. No shipped behavior, wire field, migration or transcript changed.
- **Files changed:** `crates/application/tests/{automatic_questions,deletion_dependents}.rs` (three new tests); `crates/cli/tests/workbench_deletion_removal.rs` (second seeded topic, copy-command test); `crates/web/src/{workbench,i18n,materials,material_forms}.rs`, `i18n/{en,ko}.rs` (`parse_material_target` + test, merged `Msg`, endpoint removed); `crates/adapters/src/{ledger_codec,pg/ledger,pg/topic_store,turso/{commit,ledger,topic_store,accounts,mod,legacy_upgrade,projection_state}}.rs` (shared predicate and helpers, unit test); `e2e/{support,deletion-audit-flow,deletion-dependents,material-deletion}.spec.ts` (shared constants); `deferred-work.md` (8.5 and 8.11 lines resolved); this plan.
- **Review breakdown:** patches 2 (both low: comment wording, CLI positive-case assertion), deferred 0, rejected 16 rows with reasons in the log; high 0, medium 0.
- **Follow-up review recommended:** false.
- **Verification (after the last edit unless noted; `RUST_LOG=warn`, logs under `/tmp/b821`):** baseline conformance transcripts captured before any edit and compared after: the three suites run as `cargo xtask conformance` runs them, twelve transcript files (memory, PostgreSQL, Turso × main, model-admission, material-deletion, retention-tracking) are byte-identical before and after (`cmp` exit 0 each, sha256 equal across backends and runs); `cargo xtask conformance` exit 0 (all 3 backends passed; normalized transcripts identical); `cargo fmt --all -- --check` exit 0; `cargo clippy -p ideapot-application -p ideapot-adapters -p ideapot-domain -p ideapot-wire -p ideapot-web -p ideapot-server -p ideapot-cli --features ideapot-adapters/pg,ideapot-adapters/turso,ideapot-adapters/s3,ideapot-adapters/local_fs,ideapot-web/server,ideapot-server/server --all-targets -- -D warnings` exit 0; `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` exit 0; `cargo test -p ideapot-application -p ideapot-domain -p ideapot-wire --no-fail-fast` exit 0 (2891 passed), `-p ideapot-web --features server --lib` exit 0 (1574), `-p ideapot-server --features server` exit 0 (174), `-p ideapot-cli` exit 0 (89), `-p ideapot-adapters --features turso,s3,local_fs` exit 0 (147), CLI process test re-run after the review patch exit 0; `cargo xtask experience-check` exit 0; `scripts/verify-browser.sh . /tmp/b821/evidence both --project=existing --no-deps material-deletion.spec.ts deletion-audit-flow.spec.ts deletion-dependents.spec.ts experience-gate.spec.ts` exit 0 (PG 21 passed in 611s including the image build, Turso 21 passed in 147s; `check:helpers` and `typecheck` ran first in each, both stacks taken down by the script). Live RustFS `--ignored` tests were not run: no blob code was touched.
- **Mutation checks (each applied, the named tests failed, reverted):** `present_automatic_runs` `readable = true` failed `erased_automatic_outputs_read_without_text_...` (and the existing withdrawn-source test); dropping `automatic_step_outputs` from `outputs_of` failed the same test; `question_current` always true failed `an_exhausted_run_whose_outputs_were_erased_...` (and three existing connector tests); `sharing.rs` `withheld = false` failed `an_erased_shared_summary_and_answer_...`; skipping the `ensure_request` result in `open_with_request` failed the CLI copy-command test; swapping topic and material in `parse_material_target`'s result failed its unit test; inverting `is_commit_boundary` failed its unit test.
- **Residual risks:** the automatic-output fixture records the lineage by an appended `EvidenceUsed` fact because no automatic prompt carries a material's text yet (noted in `deferred-work.md` 8.5); the order in which each call site passes topic and material to `material_target` is covered by the e2e material reads, not by a unit test; turso `verify_snapshot` now decodes the head row's `command_id` text (only a non-text value could differ; the column is `TEXT NOT NULL`); other PG adapter tests that need `DATABASE_URL` or Docker through a different harness (`pg_ai_session`, `pg_ledger`, …) were not run (PG is covered by the PG conformance suite and the compose e2e); the compose image build logs the existing `wasm-opt` DWARF warning.
- **Skipped cleanups:** see Implementation Notes (the service `material_reflected`, `fetch_one` and pool-executor body reads in pg, turso `ledger_writer.rs`, the two `materialsOf`, the per-spec password reads), each kept because it differs in executor, error mapping or default.

## Verification

**Commands (A8; `RUST_LOG=warn`; logs under `/tmp/b821`):**
- `cargo fmt --all -- --check`, `cargo clippy ... -D warnings` -- exit 0
- `cargo test -p ideapot-application -p ideapot-domain -p ideapot-wire`, `-p ideapot-web --features server`, `-p ideapot-cli`, `-p ideapot-adapters --features turso,pg,s3,local_fs` -- exit 0
- `cargo xtask conformance` 전후 -- transcript 동일
- `cargo xtask verify`, `cargo xtask experience-check` -- exit 0
- `e2e/material-deletion`, `deletion-audit-flow`, `deletion-dependents` 스펙 PG·Turso compose (+ `check:helpers`, typecheck)
