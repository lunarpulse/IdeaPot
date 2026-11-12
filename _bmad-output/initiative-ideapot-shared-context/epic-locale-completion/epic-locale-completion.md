---
type: epic
title: "한국어 기본 로케일 완성: 서버 문장의 코드 전달"
parent: initiative-ideapot-shared-context
covers: []
after: []
assignee: ""
risk: high
---

# 한국어 기본 로케일 완성: 서버 문장의 코드 전달

## Description

서버가 만드는 사용자 문장(거절·오류, attention 항목, 변경 원인, 영향·비교 행, 요약 항목)을 코드와 인자로 전달하고 문장은 `web`의 문구 카탈로그가 고르게 한 뒤, 기본 로케일을 한국어로 바꾼다. epic-experience-conformance가 `web`의 문구를 카탈로그(영어, 한국어)로 옮기고 코드 전달 계약을 한 경로로 증명한 뒤에 한다. 판정과 이벤트는 바꾸지 않는다. 이 epic은 아직 인셉션하지 않았다.

## Outcome

구성원이 한국어 기본 화면에서 영어가 섞이지 않은 문구로 사안을 다룬다. 영어는 두 번째 로케일로 남고 e2e는 영어로 고정한다.

## Requirements

- L1: 서버의 거절·오류는 닫힌 코드와 인자로 전달하고 문장은 `web`이 카탈로그에서 고른다. HTTP 오류 envelope는 하나다. `web` 경계의 문자열 비교 오류 분류를 타입 변환으로 바꾼다 — change §4.2 A-2; architecture Consistency Conventions 오류 행; deferred-work "epic-team-demo retrospective (2026-10-24)" retro action 5.
- L2: 서버가 읽기 모델에 넣는 사용자 문장(attention 항목, 변경 원인, 영향·비교 행, 요약 항목)도 코드와 인자로 전달한다 — change §4.1 S-3.
- L3: 한국어가 기본 로케일이고 영어가 두 번째다. 로케일은 권한·내용·맥락 버전을 바꾸지 않는다. UI e2e는 영어 로케일로 고정한다 — change §4.1 S-3, §4.2 A-1.
- L4: 카탈로그 밖 문구 검사가 `web`, `wire`, `application`이 만드는 사용자 문장 전체를 덮고 경험 게이트에 들어간다 — change §4.1 S-4.

## Done when

1. 한국어 기본 로케일에서 KF-1–KF-3의 화면, 거절, 알림, 변경 원인이 한국어로 보이고 영어 문장이 섞이지 않는다.
2. 응답과 읽기 모델에 서버가 만든 사용자 문장이 없고 코드와 인자만 있으며, 범위 밖 요청과 없는 대상 요청이 여전히 같은 거절이다(AD-8).
3. 영어 고정 PG·Turso compose 배포 프로필 e2e 전체가 통과한다.
4. 카탈로그 밖 문구 검사가 `web`·`wire`·`application` 범위에서 0건이고 경험 게이트에 들어 있다.

## Boundaries

사용자 문장의 전달 방식과 번역이다.

Not: 판정·이벤트·ledger의 변경, 화면 구조(epic-experience-conformance), AI가 만든 답변 본문의 언어(모델 출력은 내용이다), 구성원이 쓴 내용의 번역.

## References

- change — _bmad-output/initiative-ideapot-shared-context/change-ux-conformance-pilot-first/change-ux-conformance-pilot-first.md, §4.1 S-3·S-4, §4.2 A-1·A-2, 부록 C
- constraint — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, AD-8과 Consistency Conventions 오류·UI e2e
- deferred — _bmad-output/initiative-ideapot-shared-context/deferred-work.md, "Deferred from: epic-team-demo retrospective (2026-10-24)" retro action 5
- prior — _bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/epic-experience-conformance.md, 엔트리 3(tracer)의 코드 전달 경로와 엔트리 12의 게이트

## Notes

- Waits on epic-experience-conformance because: 문구 카탈로그와 로케일, 거절 코드를 기존 오류 envelope로 전달하는 경로(12.3), 경험 게이트(12.12)를 이어 쓴다.
- Waits on epic-facilitation-initiative because: 그 epic이 더하는 진행 단계 이름과 새 문장은 처음부터 코드로 전달된다. 이 epic은 그 전에 있던 문장을 옮긴다.
- Decision: 구조를 먼저 발표하고 서버 문장의 코드 전달과 한국어 기본 전환은 이 epic으로 나눈다. 그 전까지 기본 로케일은 영어다 (사용자 결정, 2026-11-12).
- Assumption: 규모는 검증의 정규식 근사치다. application 서비스의 문장 약 465개(attention 항목 91개 포함), 거절 약 190곳, `web`의 문자열 비교 분류 61곳, 거절 문장을 그대로 단언하는 e2e 스펙이 있다. 인셉션에서 다시 센다.
- Assumption: 인셉션의 나눔 후보는 모듈 lane이다: (1) 계약 확정과 사안·자료·주장·공유, (2) 이해·입장·합의·공식화·재논의·실행·영향·참여 범위 이의, (3) 개념·산출물·전달, (4) 고객 중계·AI 세션·전문가 요청·connector·설정, (5) 읽기 모델 문장(attention, 변경 원인, 영향·비교 행), (6) 한국어 기본 전환과 게이트 확장.
- Assumption: 제안서 초안 13.6의 retro action 5(오류 계약의 타입 변환)를 이 epic이 맡는다.
- Note: 서버가 만든 문장에 있던 표면 코드(S-01..S-12)는 epic-experience-conformance 엔트리 19가 먼저 지운다. 이 epic은 그 문장을 코드 전달로 바꾼다.
- Decision: 한국어 로케일에서 AI 답변은 화면 로케일의 언어로 답하도록 모델에 지시한다. 구성원이 질문에서 다른 언어를 요청하면 따르고, 인용한 자료 원문은 번역하지 않는다. 로케일은 맥락 조립의 내용·권한·버전을 바꾸지 않고 응답 언어 지시만 바꾼다. 지시를 더하는 곳은 이 epic의 인셉션에서 정한다 (사용자 결정, 2026-11-12, D80; 아키텍처 Consistency Conventions UI 문구·로케일 행).
- Decision: 이 envelope을 승인했다. 인셉션은 뒤에 한다 (사용자 승인, 2026-11-12).
