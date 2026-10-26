---
title: "topic-scoped commit guard (AD-2 추가)"
type: 'feature'
ticket: '4'
created: '2026-10-25'
status: in-progress
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
review_loop_iteration: 1
lenses_ran: ['quick']
followup_review_recommended: false
context:
  - /home/lunarpulse/dev_ws/IdeaPot/_bmad-output/initiative-ideapot-shared-context/epic-backend-parity/epic-backend-parity.md
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** AD-2의 expected-version 검증은 stream 단위라, 사안 T를 접는 여러 stream(사안 stream + 결정·성명·자료·입장 stream)에 걸친 동시 이력을 못 잡는다. 명령이 사안 T의 스냅샷(위치 P)으로 판단했는데 P 이후 T에 속한 이벤트가 이미 commit된 경우 덮어쓰기(lost update)가 통과한다.

**Approach:** `CommitBatch`에 `topic_guard: Option<TopicSnapshotGuard { topic_id, snapshot_position }>`를 넣고, commit이 guard를 만족시키지 못하면(사안 T에 속한 이벤트가 위치 P 초과에 존재) `PortError::Conflict`로 실패시킨다. 메모리 fake와 PG commit 절차(barrier tx 안, expected-version 검증 뒤)에 동일 순서로 넣고, conformance에 동시 이력 시나리오(두 backend가 같은 순서·충돌 결과)를 추가한다. AD-2에 부록 bullet로 계약을 기록한다.

## Topology finding (조사 결과)

- 사안 T의 이력은 단일 stream이 아니다: 사안 stream(`stream_id = topic_id`) + `agreement::decision_stream_id(T)` 결정 stream + 명령마다 새로 생기는 성명 stream들 + 자료(`MaterialRegistered`/`MaterialRevised`)·입장·정렬·공유·주장 stream들이 같은 사안에 기여한다(`workbench_snapshot`의 소속 규칙 참조).
- 소속 규칙: PG는 commit 안 `project_workbench_event`가 `topic_workbench_stream_projection(stream_id, topic_id)`에 stream→사안 매핑을 남긴다(사건 자체가 `topic_id`를 말하는 유형만; AiSession·Comment·헌법 등은 제외). 메모리 fake는 같은 규칙을 payload `topic_id`로 per-event 판정한다.
- guard 계약(양 backend 동일): 사건 e가 사안 T에 속한다 ⟺ `e.stream_id == T` 또는 e의 stream이 T에 attributed 되었다(`workbench_topic_of(e)`가 사안을 말하는 사건이 그 stream에 하나라도 commit됨). guard는 stream 단위 매핑을 쓰므로 두 backend가 정확히 일치한다.

## Boundaries & Constraints

**Always:** 검증 순서는 기존 그대로 + guard는 expected-version 검증 뒤, 쓰기 전(메모리·PG 동일); guard 위반은 `PortError::Conflict`, 부분 commit 없음; conformance transcript는 backend 무관 식별자만; `workbench_topic_of`는 PG `project_workbench_event`와 한 몸(공유 helper로 중복 제거).

**Never:** Turso에는 이번에 guard를 구현하지 않는다(entry 5 상속 — `topic_guard` 필드를 받고 무시하며 컴파일·tracer 7/7만 유지); 도메인 이벤트·스키마·migration 추가 금부; conformance 기존 시나리오 순서·문구 불변.

- 제약 발겨: PG `topic_access_version_projection` insert는 `stream_id`를 `topic_id`로 묶는다 — `Topic*`/`TopicContextAdvanced` 계열은 사안 stream에서만 발행된다(그 외 stream이면 FK 위반). 그래서 conformance의 교차 stream attributed 이벤트는 `MaterialRegistered`(access-version 투영 밖, workbench 소속만)로 만든다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|---|---|---|---|
| guard 없음 | `topic_guard: None` | 기존 동작 그대로 | 없음 |
| stale guard | T에 속한 이벤트가 P 이후 존재, expected-version은 모두 일치 | `Conflict`, 어느 행도 쓰지 않음 | Conflict |
| current guard | P = 현재 head, T에 신규 이벤트 없음 | commit 성공 | 없음 |
| 타 사안 무관 | guard {T2, P}, T에는 P 이후 이벤트 존재 | 성공(사안 범위) | 없음 |
| 동시 이력 | 8개 병렬 commit, 각자 새 stream(버전 충돌 없음), 같은 guard {T, head} | 정확히 1 성공 / 7 `Conflict`, ledger gap-free, 순서·결과 양 backend 동일 | Conflict |
| 서비스 배선 | `understanding`·`agreement` 명령이 스냅샷 `authorization_position`으로 guard 선언 | 스냅샷 이후 T에 커밋이 끼면 `Conflict` | WorkbenchError 매핑 그대로 |

</intent-contract>

## Code Map

- `crates/application/src/ports/persistence.rs` -- `CommitBatch`에 `topic_guard` 필드, `TopicSnapshotGuard`, 공유 소속 helper `workbench_topic_of`.
- `crates/application/src/testkit/commit_memory.rs` -- `State.topic_streams: HashMap<stream, topic>` 추가; commit 검증 순서에서 expected-version 뒤 guard 검사; commit 적용 시 attribution 기록.
- `crates/adapters/src/pg/topic_store.rs` -- barrier tx 안 expected-version 뒤 guard SELECT(`events` ⋈ `topic_workbench_stream_projection`); `project_workbench_event`를 공유 helper로 정리.
- `crates/application/src/testkit/conformance/persistence.rs` -- 신규 시나리오: `topic_guard_stale`/`topic_guard_current`/`topic_guard_other_topic`/`topic_guard_concurrent`(verify AC).
- `crates/application/src/services/understanding.rs`, `agreement.rs` -- 스냅샷 `authorization_position`으로 guard 선언.
- 나머지 `CommitBatch` 리터럴(ai_session·sharing·topic_*·workbench·테스트·turso tracer) -- `topic_guard: None`.
- `crates/application/tests/topic_guard.rs` -- 메모리 fake 단위 검증(신규).
- architecture doc AD-2 -- 부록 bullet.

## Turso inheritance note (entry 5)

이번 스토리에서 Turso `TursoCommit`은 `topic_guard`를 읽지 않는다(컴파일 유지 + tracer 7/7). guard 계약 구현은 epic entry 5(commit/ledger 통합)가 상속한다. 그 전까지 Turso backend로는 "P 이후 사안 이벤트 없음"이 보장되지 않는다.

## Notes

- 소속 helper는 `project_workbench_event`의 match(TopicPurposeRevised의 projection UPDATE는 유지)와 같은 유형 목록을 쓴다 — 두 backend·세 경로(읽기/투영/guard)가 한 규칙에서 나온다.
- conformance 신규 시나리오의 배치는 attributed 이벤트(`TopicContextAdvanced`)로 만든다 — CommentAdded는 어느 사안에도 속하지 않아 guard를 시험할 수 없다.

## Review Triage Log (patch pass, 2026-10-25)

Source: `tmp/review-2.4.md`. 2 retained findings, both accepted and patched before the story commit:

1. **High — memory attribution overwrite (accepted + patched).** `crates/application/src/testkit/commit_memory.rs` overwrote `topic_streams` while PG keeps the FIRST attribution (`pg/topic_store.rs` `ON CONFLICT ... DO UPDATE SET ledger_position` never touches `topic_id`), giving opposite guard outcomes for the same port-level history. Patched with `entry(...).or_insert(topic_id)` (now :261-269) and pinned by a shared conformance scenario `topic_guard_first_attribution: first_topic_wins` in `testkit/conformance/persistence.rs` (one stream attributed to topic A then B; guard on A → Conflict, guard on B → Ok, on both backends).
2. **Medium — missing held-commit fresh-stream race tests (accepted + patched).** Added `held_command_conflicts_when_a_fresh_stream_event_lands_on_the_topic` to `tests/understanding.rs` and `tests/agreement.rs`: the guarded command is held at `CommitStage::TransactionCommit`, a same-topic `TopicContextAdvanced` event commits on a fresh undeclared stream (no expected-version change), then the held command must return `Err(WorkbenchError::Conflict)` with unchanged event count and view. Mutation-checked: setting `topic_guard: None` in each service (`understanding.rs`, `agreement.rs`) makes each test fail; guards restored.

Gates after patch: application tests green, `cargo xtask conformance` identical transcripts, PG ignored suites green on throwaway postgres:18, clippy `-D warnings` clean (application / adapters pg+turso / server), fmt clean.
