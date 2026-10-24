---
type: epic
title: "퍼실리테이션 방식, 전문가 명료화 요청, 알림과 재질문 억제"
parent: initiative-ideapot-shared-context
covers: [CAP-8, I4, CAP-18, CAP-19, CAP-11]
after: []
assignee: ""
risk: medium
---

# 퍼실리테이션 방식, 전문가 명료화 요청, 알림과 재질문 억제

## Description

AI 퍼실리테이터가 다섯 가지 방식을 사안 목적에 맞게 쓰고, 불확실한 부분은 관련 전문가에게 이유를 붙여 묻게 한다. 알림과 재검토 요청은 관련성·영향·필요한 행동 중심으로 보내고 이미 답한 질문은 다시 묻지 않는다.

## Outcome

구성원이 필요한 질문과 알림만 받으면서도 다른 관점을 이해하는 데 필요한 설명은 놓치지 않는다. SM-C1이 신호다.

## Done when

1. 명료화·상충 탐지·소수 관점 수집·통찰 생성·소크라테스식 질문을 고를 수 있고, AI의 통찰·가설이 자료의 주장·검증된 사실과 구분된다.
2. AI가 관련 전문가에게 보내는 명료화 요청에 사안·이유·대상·공개 범위가 보이고 질문 한도 규칙을 따른다.
3. 알림 범위·묶음 설정이 자료 접근 범위를 넓히지 않고, 긴급도·읽지 않음이 합의 찬반으로 쓰이지 않는다.
4. 같은 맥락의 같은 질문은 접근 범위 안의 기존 답을 먼저 쓰고, 다른 사람의 답으로 본인의 이해를 단정하지 않는다.

## Boundaries

S-03 확장, attention-list 알림, 전문가 대상 질문이다. 질문 한도의 데모 값과 세션 기본 동작은 epic-team-demo가 만든다.

## References

- spec — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md, CAP-8·9·18·19
- design — _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md, private-facilitator·attention-list·Interaction Primitives
- constraint — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, AD-9·AD-10·AD-15

## Notes

- Waits on epic-team-demo because: facilitation 모듈·`ContextAssembler`와 SSE 변경 알림을 이어 쓴다.
- Decision: CAP-11의 AI 폭·깊이 점검·개별화 질문 잔여를 이 에픽이 소유한다(첫 마일스톤은 사람 제출 질문 기반 정렬만 구현). 회고 액션 13, 사용자 지시로 2026-10-24 기록.
