---
id: 23
type: bug
title: "삭제를 요청한 화면이 제거가 끝난 뒤에도 '확인되지 않음'에 머문다"
parent: epic-pilot-readiness
covers: []
after: []
refined: true
hitl: false
risk: medium
severity: P2
---

# 삭제를 요청한 화면이 제거가 끝난 뒤에도 '확인되지 않음'에 머문다

## Description

자료 삭제를 요청한 사람의 화면이 "제거 중, 아직 확인되지 않음"에 멈춘다. 실제 제거는 1초 안에 끝났지만, 화면은 확인 버튼을 누르거나 새로 읽을 때까지 그 사실을 보이지 않는다. 삭제가 됐는지 알려는 사람에게 틀린 상태를 보인다.

## Reproduction

1. 전체 브라우저 시험을 4개로 나눠 실행한다(`scripts/verify-browser.sh . <증거 디렉터리> turso --shards 4`).
2. 실제: `material-deletion.spec.ts`의 시험 하나 이상이 삭제 요청 뒤 15초 동안 "Removing, not confirmed yet"만 보고 실패한다. 매번 같은 시험은 아니다.
3. 기대: 확인 버튼 없이 "Removal confirmed, steps remain"으로 바뀐다.

`offline-records.spec.ts:254`의 단독 실패는 같은 화면 상태를 보이지만 원인이 다르다(Notes의 정정).

## Cause Hypothesis

2026-12-24 PG 실행의 서버 로그로 확인했다. 삭제 이벤트가 커밋되자 실시간 갱신이 화면에 먼저 닿아 진행 상태 읽기가 31.273초에 시작했고, 요청에 대한 답(제거 작업 포함)은 31.459초에 끝났다. 진행 행은 처음 나타날 때 한 번만 읽는다. 수락 기록이 커밋 뒤에 쓰이는 별도 경쟁(12.38 Finding B)도 같은 화면 상태를 만든다.

## Acceptance Criteria

1. **이른 읽기 뒤에 스스로 바로잡는다**
   **Given** 첫 진행 읽기가 "제거 중"으로 답한다.
   **When** 그 뒤 제거와 수락 기록이 끝난다.
   **Then** 버튼을 누르지 않아도 화면이 새 상태로 바뀌고, 포커스가 움직이지 않는다.
2. **다시 읽기는 한도가 있다**
   **Given** 제거가 계속 끝나지 않는다.
   **When** 화면을 그대로 둔다.
   **Then** 정한 횟수만 다시 읽고 멈추며, 확인 버튼은 계속 쓸 수 있다.
3. **확인 버튼이 우선한다**
   **Given** 다시 읽기를 기다리는 중이다.
   **When** 사람이 확인 버튼을 누른다.
   **Then** 버튼의 결과와 알림만 남고 이전 읽기의 답은 버려진다.
4. **시험이 결함과 수정을 덮는다**
   **Given** 브라우저 시험 묶음이 있다.
   **When** PG와 Turso에서 `offline-records`와 `material-deletion`을 실행한다.
   **Then** 단독 실행에서 모두 통과하고, 1과 2의 시험이 있다.

## References

- 이전 기록 — _bmad-output/initiative-ideapot-shared-context/deferred-work.md, "12.41 Turso serve-thread independence", 둘째 항목
- 발견한 실행 — _bmad-output/initiative-ideapot-shared-context/epic-turso-dev-cost/story-sharded-full-browser-suite-in-parallel-compose-projects-plan.md, Implementation Notes

## Notes

- 정정 (2026-12-24): 처음에는 `offline-records.spec.ts:254`의 단독 실패도 이 결함으로 보았으나 틀렸다. 그 시험은 원장이 파일 저장소에 묶이지 않은 환경에서 돌아 `BlobsNotRemoved`가 계속 남았고, 확인 버튼을 눌러도 바뀌지 않았다. 전체 실행에서는 앞선 `deletion-audit-flow.spec.ts`가 저장소를 묶어 주어 드러나지 않았다. 시험이 스스로 묶도록 고쳤으며, 이것은 제품 결함이 아니라 시험 준비의 빠진 단계다.
- 17.5(나눠 실행하는 브라우저 시험)가 이 수정을 기다린다.
- 삭제의 안전성은 영향받지 않는다. 읽기 차단은 요청이 커밋될 때 바로 적용되고, 틀린 것은 표시뿐이다.
