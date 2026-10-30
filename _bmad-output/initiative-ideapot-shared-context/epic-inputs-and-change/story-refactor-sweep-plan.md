---
title: 'Refactor sweep(에픽 3 정리)'
type: 'refactor'
ticket: '16'
created: '2026-10-31'
status: 'built'
baseline_revision: '4e20931b477d5cc7cd2b7abf651a8c7e32ee0217'
route: 'one-shot'
route_source: 'auto'
risk: 'low'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/epic-inputs-and-change.md'
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** 에픽 3 동안 미뤄진 정리 항목이 있다(3.2 이전부터 실패하던 wasm clippy, 거의 같은 e2e helper의 복사).

**Approach:** 시작 시점의 deferred-work·plan 검토 결과로 범위를 정하고 동작이 같은 정리만 한다.

## Boundaries & Constraints

**Always:** 동작·바이트·권한을 바꾸지 않는다. 같은 복사본임을 확인한 helper만 옮긴다. 정리 뒤 fmt·clippy·workspace test·conformance·라이선스 gate와 PG·Turso compose e2e가 통과한다.

**Never:** 새 기능, migration, 이벤트·wire 변경. 동작이 다른 helper를 억지로 합치지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected | Error |
|---|---|---|---|
| wasm clippy | `live_updates.rs` Copy 값 복제 | clippy 0, 동작 동일 | 없음 |
| e2e helper | 같은 복사본 | 한 곳으로 이동, 호출부 동일 | 없음 |
| 다른 helper | 대기·상태 확인이 다른 복사본 | 그대로 둔다 | 없음 |

</intent-contract>

## Code Map

- `crates/web/src/live_updates.rs` -- `clone_on_copy` 한 줄
- `e2e/support.ts`(새), 여덟 spec -- 같은 helper 복사본 추출
- `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- 해결 표시

## Tasks & Acceptance

- [x] wasm32 clippy `clone_on_copy` 해결(`LiveState`는 `Copy`, 한 줄)
- [x] disclosed-form helper(여섯 spec)와 `ready`·`form`·`commit`(두 spec)을 `e2e/support.ts`로 추출
- [x] 범위 밖으로 남긴 것을 deferred-work에 기록

## Implementation Notes

- 범위는 Scout316의 목록에서 순수 정리인 것만 골랐다. 제외: artifact-link 조회 색인(migration 필요), legacy writer 시각 단위(관측 동작 변경), 정렬·합의의 topic 전체 무효화(이벤트 데이터 필요), Only-me 개정 충돌 범위(동시성·프라이버시 의미 변경), `kf2-demo`·`consensus`·`stableText`·`submit` 등 서로 다른 helper(합치면 테스트 동작이 바뀜).
- 추출은 복사본의 selector·listener 등록 순서·응답 확인·완료 대기가 같음을 읽어 확인한 것만 했다. 호출부 이름은 `form`으로 맞췄다. 리뷰(gpt-6.1-terra high)는 동작 차이가 없다고 보고했고 미사용 `Locator` import 둘을 지적해 지웠다.

## Plan Change Log

## Review Triage Log

### 2026-10-31 - Review pass (gpt-6.1-terra high)
- verdicts: 1 finding - high 0, medium 0, low 1, false 0, maybe-false 0
  - `[low]` `[patch]` 추출 뒤 `attachments.spec.ts`·`offline-records.spec.ts`에 미사용 `Locator` type import가 남았다. patch: 지웠다(타입 전용이라 동작 영향 없음).

## Design Notes

- 서로 다른 `ready`·`commit`·`submit`·`stableText`는 합치지 않았다. 대기 조건이 다른 것을 하나로 만들면 테스트가 약해지거나 깨진다.

## Verification

- `cargo fmt --check`, workspace clippy(pg·s3·extract), `cargo test --workspace`, conformance, PG ignored suite, 라이선스, PG·Turso compose e2e

## Auto Run Result

- status: built (2026-10-31)
- gate(`/tmp/ideapot-316-gates-run1`): fmt·workspace clippy(pg)·clippy(s3)·clippy(extract) 0, `cargo test --workspace` 872 passed / 0 failed, extraction 0, local blob·RustFS s3 blob 0, PG 18.6 ignored suite 0, `cargo xtask conformance` 0, `cargo xtask verify` 0, wasm build 0, **wasm32 clippy 0(처음으로 통과)**, 라이선스 deny·NOTICE diff 0, PG compose e2e 41 passed, Turso compose e2e 41 passed. golden hex 무변경.
- 남은 위험: 없음(동작이 같은 정리만 했다). 범위 밖으로 둔 항목은 deferred-work에 있다.
