---
type: epic
title: "2주 팀 데모: 비공개 AI 세션에서 결정 표명까지"
parent: initiative-ideapot-shared-context
covers: [I7, I1, CAP-4, CAP-5, CAP-7, I3, CAP-10, CAP-11, CAP-12, CAP-13, CAP-14, CAP-15, CAP-16, CAP-17, I5, CAP-21]
after: []
assignee: ""
risk: high
status: done
---

# 2주 팀 데모: 비공개 AI 세션에서 결정 표명까지

## Description

팀이 한 사안에서 MD 자료와 주장을 보고, 각자 AI와 비공개로 묻고, 고른 통찰만 공유하고, 이해를 확인한 뒤 결정에 표명을 남기며, 근거가 바뀌면 "최신 아님"을 보는 흐름(KF-2 축약)을 사설망 Docker 호스트에서 시연한다. spec 첫 마일스톤(D52)을 구현하며 플랫폼 기반(compose, 인증, 영속화 port, e2e 틀)도 이 epic이 연다.

## Outcome

2주 차 발표에서 팀이 KF-2 축약 흐름을 직접 써 보고, spec success signal의 첫 마일스톤 항목이 확인된다.

## Requirements

- I7 (CAP-1): 사안의 목적·요구·제약·불변 조건·원하는 산출물·제품 오너·관련 구성원 확인과 갱신. (initiative Requirements)
- I1 (CAP-2): MD 파일 입력과 사안 안의 직접 기여의 원본·기여자·버전 연결. (initiative Requirements)
- CAP-4: 탐색·공식 두 뷰와 미해결 내용. (spec Capabilities)
- CAP-5: 사실의 검증 상태와 유효 범위. (spec Capabilities)
- CAP-7: 조건부 가정·if 전제·조건부 합의. (spec Capabilities)
- I3 (CAP-9): 개인 AI 세션의 맥락 질문과 "일부 관점이 빠짐". (initiative Requirements)
- CAP-10: 반복 한도와 멈춤. (spec Capabilities)
- CAP-11: 개인별 이해 정렬. (spec Capabilities)
- CAP-12: 독립적인 입장과 계보. (spec Capabilities)
- CAP-13: 변경에 따른 재정렬. (spec Capabilities)
- CAP-14: 전문가의 공유 선택. (spec Capabilities)
- CAP-15: 기본 공유·권한 설정과 파일럿 비공개 기본. (spec Capabilities)
- CAP-16: 파생 내용과 외부 전달의 같은 경계. (spec Capabilities)
- CAP-17: 핵심에서 상세로 내려가는 맥락. (spec Capabilities)
- I5 (CAP-20): 관련 구성원의 참여 범위·이유·영향 대상 확인. (initiative Requirements)
- CAP-21: 이해와 합의의 구분. (spec Capabilities)

## Done when

1. 사설망 Docker 호스트에 배포한 compose 환경에서 두 명 이상의 로컬 계정으로 KF-2 축약 흐름을 끝까지 시연한다.
2. 같은 흐름의 Playwright e2e가 compose e2e profile에서 통과하며 두 사용자 비공개 경계와 "일부 관점이 빠짐" 표시를 포함한다.
3. PostgreSQL adapter와 메모리 fake가 같은 영속화 conformance suite를 통과한다.
4. 모든 AI 출력에 근거 사용 기록이 남고, 한도가 없거나 소진되면 자동 질문이 멈춘다.
5. 외부 모델에 보낸 내용이 데모 데이터 처리 결정의 범위(데모 fixture 공간) 안이다.

## Boundaries

UI 경로는 S-01, S-02, S-03, S-04, 최소 S-07, S-08이다. 범위 밖: Turso adapter, RustFS adapter, MD 외 입력, 원문 삭제, CAP-22 이후 흐름, OIDC, 검색·embedding provider, 간단보기/전체작업 전환과 390px 간단보기 화면.

## References

- parent — _bmad-output/initiative-ideapot-shared-context/initiative-ideapot-shared-context.md, Requirements
- spec — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md, Capabilities·Constraints(첫 마일스톤, UI e2e, provider)
- constraint — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, AD-1–AD-15와 Consistency Conventions(UI e2e, 컨테이너, 인증)
- design — _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md, KF-2·Component Patterns·State Patterns; DESIGN.md
- design — _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/mockups/ s02, s03, s04, s08

## Notes

- Decision: 2주 데모, 첫 증분, 파일럿 범위 유지 (사용자 결정, 2026-10-14, D52).
- Decision: Dioxus 0.7.10, Playwright Test, PostgreSQL과 메모리 fake, 로컬 계정, SSE, 단일 서비스 (사용자 결정, 2026-10-14, D52–D58).
- Decision: 스토리 14개를 승인했다. 보통 범위(8–12)보다 많지만 한 사람·한 lane이라 epic 하나로 둔다 (사용자 결정, 2026-10-14, D59).
- Decision: 간단보기/전체작업 전환과 390px 간단보기 화면은 데모 뒤에 만든다 (사용자 결정, 2026-10-14, D59).
- Decision: 데모 모델은 OpenAI `gpt-6-luna`. 데이터 처리 결정은 승인자 사용자, 범위는 데모 fixture 공간, 응답 저장 끔, 호스팅 도구 미사용 (사용자 결정, 2026-10-14, D60). entry 2가 쓴다.
- Decision: 질문 한도는 개인 AI 세션당 10. AI 자동 질문·자기 질문·하위 호출이 차감하고, 재개는 관리자 CLI의 새 한도 뒤 세션 소유자의 명시 재개, 무응답은 미해결 (사용자 결정 10, 해석은 BMad 기본안, 2026-10-14, D61). entry 2가 쓴다.
- Decision: 데모 호스트는 사설망(192.168.x.x) Docker, 지금은 HTTP, HTTPS는 나중 (사용자 결정, 2026-10-14, D62). entry 12가 쓴다.
- Decision: tracer bullet은 entry 1이다. 가장 불확실한 AI 세션(entry 2)을 바로 뒤에 둔다. entry 4는 entry 2와, entry 8은 entry 5–7과 나란히 진행할 수 있다.
- Assumption: 발표는 사람마다 브라우저 탭 하나로 진행한다. HTTP(HTTP/1.1)에서 브라우저는 origin당 연결 수를 제한하고 탭마다 SSE 연결을 하나 쓴다.
- Assumption: HTTP 데모에서는 비밀번호와 세션이 사설망 안에서 평문으로 오간다. 데모 fixture와 데모 전용 비밀번호만 쓴다 (D62).
- Decision: 클로저 검사(2026-10-23)를 받아 에픽을 닫는다. Done when 1의 사설망 호스트 시연은 실제 팀 데모 발표로 진행하고, 네이티브 다중 계정 연출(story 12)과 Compose e2e KF-2 20/20 통과(story 14 재검증 포함)를 완료 증거로 받는다 (사용자 결정, 2026-10-23).
- Decision: I7(CAP-1)의 요구·제약·원하는 산출물·제품 오너 갱신 잔여 조각은 이후 입력·변경 계열 epic으로 넘긴다. `deferred-work.md`가 추적한다 (사용자 결정, 2026-10-23).
- Decision: CI Compose e2e 잡과 의존성 라이선스 게이트/NOTICE 정리는 이후 신규 스토리로 만들어 처리한다. `deferred-work.md`가 추적한다 (사용자 결정, 2026-10-23).
- Decision: 나머지 기록된 이월 항목(AI 파생 최신성 표시, 동시 무효화 사유 누락, AD-7 이벤트 식별, ProjectionStorePort 통합, SQLx 0.9 등)은 기존 사용자 결정대로 이월을 유지한다 (사용자 결정 확인, 2026-10-23).
