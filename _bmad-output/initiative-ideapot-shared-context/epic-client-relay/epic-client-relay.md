---
type: epic
title: "고객 의도 확인과 결과 검토 중계"
parent: initiative-ideapot-shared-context
covers: [CAP-25]
after: []
assignee: ""
risk: medium
---

# 고객 의도 확인과 결과 검토 중계

## Description

컨설턴트가 고객에게 확인할 질문과 고객의 답·의견을 공유 맥락에 연결하고, 결과 검토를 중계하되 고객 진술·팀 해석·고객 수용을 섞지 않게 한다.

## Outcome

팀이 고객이 무엇을 요구했다고 이해했는지와 무엇이 아직 미확인인지 설명한다. SM-2가 신호다.

## Done when

1. S-11에서 질문·고객 답·고객 의견·팀 해석이 출처와 함께 구분된다.
2. 고객 답이 기존 맥락을 바꾸면 영향 재검토로 이어진다.
3. 고객 무응답이 합의나 수용으로 추정되지 않고, 팀 합의가 고객 수용으로 표시되지 않는다.
4. KF-1의 중계 단계 e2e가 통과한다.

## Boundaries

S-11 고객 중계다. 고객의 상시 참여나 고객용 화면은 만들지 않는다.

## References

- spec — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md, CAP-25
- design — _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md, S-11·KF-1
- constraint — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, AD-6·AD-7

## Notes

- Waits on epic-officialization-and-impact because: 고객 답의 영향은 같은 재검토 흐름을 쓴다.
- Open question: OQ-8 고객 중계의 표현·공개 범위와 최종 수용 방식. 고객 자료 반영 전.
