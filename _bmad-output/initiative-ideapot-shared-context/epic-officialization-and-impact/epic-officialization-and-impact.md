---
type: epic
title: "공식화, 영향 공유·재논의와 부분 실행"
parent: initiative-ideapot-shared-context
covers: [CAP-22, CAP-23, CAP-24, I6, CAP-7]
after: []
assignee: ""
risk: high
---

# 공식화, 영향 공유·재논의와 부분 실행

## Description

관련 구성원이 동의한 결정을 공식 내용으로 만들고, 변경과 이의가 영향받은 사람에게만 재논의로 이어지며, 재논의 중 실행의 유지·제한·중단 판단이 기록되게 한다.

## Outcome

가정이 틀렸을 때 팀이 필요한 부분만 재합의하고, 어느 실행이 어떤 조건으로 유지·정지되는지 설명한다. SM-3이 신호다.

## Done when

1. 공식 내용 미리보기에서 문장 다듬기가 의미나 조건을 바꾸면 재검토 대상이 된다.
2. S-09에서 영향받은 판단·정렬·합의·사람과 이의의 상태·주체·이유가 보이고, 과거 합의와 새 합의가 구분된다.
3. 영향받은 실행의 유지·제한·중단이 판단 이유·주체·재검토 조건과 함께 기록되고, 되돌릴 수 없는 실행은 판단 전까지 정지한다.
4. 제외된 당사자의 이의로 참여 범위와 근거가 재검토된다.
5. KF-3 흐름의 e2e가 통과한다.

## Boundaries

S-08 공식화, S-09 영향·재논의, 부분 실행 기록이다. 고객 중계와 산출물 갱신은 각각 epic-client-relay와 epic-artifacts-and-handoff다. 근거 이의(CAP-6)는 epic-inputs-and-change다. 이 에픽의 이의는 참여 범위 이의(I6, OQ-11)다.

## References

- spec — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md, CAP-20·22·23·24
- design — _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md, consensus-panel·impact-review·KF-3
- constraint — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, AD-3·AD-6

## Notes

- Waits on epic-team-demo because: alignment·agreement 모듈과 S-08을 이어 쓴다.
- Waits on epic-inputs-and-change because: 입력 변경 원인 기록과 AI 파생물 stale 표시가 재논의의 원인이다.
- Waits on epic-backend-parity because: topic-scoped commit guard(AD-2 추가)를 쓴다.
- Open question: OQ-2 사안별 실행 유지·중단·재개 조건, OQ-11 참여 범위 이의의 해결 절차. 첫 해당 판단 전.
- Decision: CAP-7의 "전제가 바뀌면 의존하는 합의를 찾기" 잔여를 이 에픽이 소유한다. 회고 액션 13, 사용자 지시로 2026-10-24 기록.
