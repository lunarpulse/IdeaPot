---
type: epic
title: "플랫폼 보안 경화: 세션 수명과 권한 재판정"
parent: initiative-ideapot-shared-context
covers: []
after: []
assignee: ""
risk: high
status: done
---

# 플랫폼 보안 경화: 세션 수명과 권한 재판정

## Description

epic-team-demo 회고(2026-10-23)의 심(seam) 리뷰가 발견한 세션 수명·권한 재판정 허점을 막는다. 배포된 데모 플랫폼의 코드만 고치고 새 기능을 만들지 않는다.

## Outcome

만료·철회된 세션이 모든 경로(새 요청·열린 SSE·이미 렌더된 UI)에서 즉시 차단되고, 처리 승인 철회가 외부 전송 전에 강제된다.

## Requirements

- 회고 발견 1·2(보안): SSE 전달 태스크의 인증 수명, 401과 일시 오류의 구분 — `epic-team-demo/epic-team-demo-retrospective.md` 심 리뷰 1–2번.
- 회고 발견 3·4(프라이버시·정확성): provider 호출 직전 처리 승인 재판정, 추론 전 claim-스트림 재확인 — 같은 문서 심 리뷰 3–4번.

## Done when

1. 만료·철회된 세션의 SSE 연결이 종료되고 더 이상 사안 식별자·알림을 수신하지 않는다.
2. 인증 실패(401) 후 이미 렌더된 비공개 UI가 정리되고 일시적 새로고침 실패와 구분된다.
3. 처리 승인 철회 후 외부 모델 전송이 차단되고, 맥락 조립 후 검토된 주장이 추론 전에 재확인된다.
4. Compose e2e profile의 등록 suite 전체가 통과한다.

## Boundaries

회고 액션 1–2 범위의 수정만 한다. 프롬프트 인젝션 분리, 오류 계약 typed 번환(액션 5), advisory-lock 연결 bounding(액션 6, epic 2 레인), 통지 정책 스냅샷(액션 10)은 이 에픽이 만지지 않는다.

## References

- findings — _bmad-output/initiative-ideapot-shared-context/epic-team-demo/epic-team-demo-retrospective.md, 심(seam) 리뷰 1–4번
- constraint — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, AD-8(알림 판정)·Consistency Conventions
- deferred — _bmad-output/initiative-ideapot-shared-context/deferred-work.md, "Deferred from: epic-team-demo retrospective (2026-10-24)" 중 Security story 항목

## Notes

- Waits on epic-team-demo because: SSE·권한·AI 세션 구현이 그 에픽의 산출물이다.
- Decision: 회고 액션 1–2를 이 에픽 하나·스토리 하나로 편성했다. 액션 3–4는 epic-backend-parity가, 액션 5–6·10은 deferred-work가 유지한다 (사용자 결정, 2026-10-24).
- Decision: 이 epic을 닫는다. 2026-12-23 종료 재검사 뒤 사용자 결정. 남는 waiver·deferral: 이미 공급자에 전송된 호출은 취소하지 않음, SSE 재검사의 session 저장소 오류 전용 시험 없음.
