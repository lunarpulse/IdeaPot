---
type: epic
title: "퍼실리테이션 방식, 전문가 명료화 요청, 알림과 재질문 억제"
parent: initiative-ideapot-shared-context
covers: [CAP-8, I4, CAP-18, CAP-19, CAP-11]
after: []
assignee: ""
risk: medium
status: done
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
- Waits on epic-inputs-and-change because: AI 파생물 stale 표시(3.10)·이의 AI 응답(3.12)·S-12 기본 공유값(3.15)을 이어 쓴다 (인셉션 검증 2026-10-31에서 발견해 이니셔티브 breakdown에 반영).
- Decision: 전문가 대상 질문은 원 비공개 세션의 질문 한도에 포함한다(OQ-4의 포함 범위, 사용자 결정 2026-10-31). 파일럿 한도 값은 별도 미결이다.
- Decision: 전문가 요청의 수신자는 AI가 제안한 후보 중 현재 권한이 있는 관련 구성원을 사람이 직접 고르고 보내기 전에 미리 본다 (2026-10-31).
- Decision: 같은 질문의 기존 답은 접근 범위 안에서 먼저 보여 주고 사람이 쓸지 다시 물을지 고른다. 자동 재사용은 없다 (2026-10-31).
- Decision: plan checkpoint는 프라이버시 위험이 큰 엔트리 3·5·6·7·9에만 둔다 (2026-10-31).
- Note: tracer는 엔트리 1(비공개 질문 경로의 방식 선택). 전문가 요청·attention 계층은 4–7에서 처음 만들어지므로 tracer가 지나지 않는다. 순서는 1→2→3→4→5→6→7과 5→8→9이며 8은 5와 같은 AI 세션·assembler 코드를 건드려 5 뒤에 둔다.
- Decision: 퍼실리테이션 방식은 미선택으로 시작하고 이전 답변은 방식 표시 없이 그대로 보인다 (사용자 결정 2026-10-31).
- Decision: 이 epic을 닫는다. 2026-12-23 종료 재검사 뒤 사용자 결정. 남는 waiver·deferral: 3자 미만 정규화 질문은 재사용 대상에서 제외(story-answer-reuse-plan).
