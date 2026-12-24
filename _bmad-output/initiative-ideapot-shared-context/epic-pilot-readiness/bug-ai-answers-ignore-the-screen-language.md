---
id: 24
type: bug
title: "AI 출력이 화면 언어를 따르지 않는다"
parent: epic-pilot-readiness
covers: [P9]
after: []
refined: true
hitl: false
risk: medium
severity: P2
---

# AI 출력이 화면 언어를 따르지 않는다

## Description

영어 화면에서 한국어 자료가 담긴 사안의 AI를 쓰면 답변, 주장 초안, 자동 질문, 폭·깊이 점검이 모두 한국어로 나온다. 화면의 안내문은 영어라 영어로 쓰는 구성원은 AI가 만든 내용을 읽을 수 없다. AI에 화면 언어로 답하라는 지시를 더하는 것은 이미 정한 요구(D80)지만 만들지 않았다.

## Reproduction

1. 영어 화면에서 합성 사안(자료가 한국어)을 열고 비공개 질문을 영어로 보낸다. 실제 모델이 필요하다.
2. 실제: 2026-12-24 실행(13.20, `gpt-6-luna`)에서 AI 출력이 모두 한국어였다.
3. 기대: 출력은 영어이고, 인용한 자료 원문만 한국어로 남는다.

## Cause Hypothesis

모델 요청의 지시문에 언어 지시가 없다. 모델은 입력에 가장 많은 언어를 따른다. epic 15가 2026-11-22에 거절·오류의 코드 전달만 맡도록 줄면서 이 요구를 맡은 티켓이 없어졌다.

## Acceptance Criteria

1. **모든 AI 요청이 화면 언어를 지시한다**
   **Given** 영어 또는 한국어 화면이다.
   **When** 비공개 질문, 공유 요약, 주장 초안, 문구 제안, 폭·깊이 점검, 전문가 제안, 자동 질문의 각 단계를 요청한다.
   **Then** 모델에 보내는 지시문에 그 언어로 답하라는 문장이 정확히 하나 있고, 구성원이 다른 언어를 요청하면 따르고 인용한 원문은 번역하지 말라는 내용이 함께 있다.
2. **언어는 요청의 정체를 바꾸지 않는다**
   **Given** 이미 처리된 요청이 있다.
   **When** 화면 언어를 바꾼 뒤 같은 요청을 다시 보낸다.
   **Then** 원래 결과가 돌아오고 새 모델 호출과 한도 차감이 없다.
3. **맥락과 권한은 그대로다**
   **Given** 같은 요청을 두 언어로 조립한다.
   **When** 둘을 비교한다.
   **Then** 자료 부분, 사용한 기록, 제외 수, 맥락 버전이 같고 지시문의 언어 문장만 다르다.
4. **실제 모델로 한 번 확인한다**
   **Given** 승인된 모델과 합성 사안이 있다.
   **When** 영어 화면에서 비공개 질문 하나와 주장 초안 하나를 요청한다.
   **Then** 관찰한 언어를 기록한다. 모델이 지시를 어기면 그대로 적고 다시 시도하지 않는다.

## References

- 요구 — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md, UI 언어(D67, D71, D80)
- 구조 — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, UI 문구·로케일 행
- 멱등성 규칙 — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/reviews/review-adversarial-2026-11-12.md, ADV-07
- 발견한 실행 — 13.20의 점검표 `answer-locale` 항목 (2026-12-24)

## Notes

- 위험 중간: 모든 모델 호출의 지시문이 바뀐다. 자료와 권한 판정은 바뀌지 않는다.
