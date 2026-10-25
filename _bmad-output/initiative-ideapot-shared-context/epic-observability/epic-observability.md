---
type: epic
title: "OTel 관측 가능성: LGTM 스택과 계측"
parent: initiative-ideapot-shared-context
covers: []
after: []
assignee: ""
risk: medium
status: done
---

# OTel 관측 가능성: LGTM 스택과 계측

## Description

개발·데모 환경에 OpenTelemetry 기반 관측 파이프라인을 깐다. LGTM(수집·Grafana·Tempo·Loki) 스택을 띄우고, 서버의 임계 구간에 trace·메트릭·로그를 붙여, 사람은 호스트 브라우저에서, AI 에이전트는 조회 인터페이스로 이를 소비한다.

## Outcome

개발자와 AI 에이전트가 여정의 trace·로그·메트릭을 근거로 동작을 확인하고 디버깅한다. 오류의 원인(예: provider 크레딧 소진 vs 네트워크)이 등급으로 남는다.

## Requirements

- 관측 파이프라인: devcontainer compose(MagicPot)와 IdeaPot compose observability 프로필에 LGTM 스택, 서버의 OTLP 내보내기·`/health`·`/metrics`.
- 임계 구간 계측: workbench·understanding·agreement 명령 처리, SSE 전달 수명, provider 호출(오류 등급 포함), PG commit·가드·반영 읽기.
- AI 에이전트 소비: 문서화된 조회 경로와 여정 검증 헬퍼.

## Done when

1. 개발 환경(devcontainer)과 IdeaPot 데모 compose에 LGTM 스택이 뜨고 서버의 trace·로그·메트릭이 수집되며, 호스트 브라우저에서 Grafana로 열람된다.
2. 임계 구간(명령 처리·SSE 전달·provider 호출·PG commit/가드)에 span·메트릭·등급화된 오류 원인이 붙는다.
3. AI 에이전트가 문서화된 조회 경로로 여정의 trace·로그를 행동 검증에 쓸 수 있다.
4. 관측 추가 후 등록 suite 전체가 통과한다.

## Boundaries

계측과 오류 원인 보존만 하고 제품 동작을 바꾸지 않는다(provider 오류 등급은 어댑터 안에서 span·메트릭으로 기록하고 port 계약은 그대로). 새 의존성(opentelemetry 계열) 추가는 라이선스 게이트 이월 항목과 조정한다. devcontainer compose 변경은 MagicPot 작업공간 저장소에 반영한다.

## References

- constraint — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, AD-8(알림 판정)·Consistency Conventions
- deferred — _bmad-output/initiative-ideapot-shared-context/deferred-work.md, "CI compose e2e 잡"·라이선스 게이트 항목(의존성 추가 조정)
- findings — _bmad-output/initiative-ideapot-shared-context/epic-team-demo/epic-team-demo-retrospective.md, 관측 부재 회고(2026-10-24)

## Notes

- Waits on epic-team-demo because: 계측 대상 서버·compose·SSE 구현이 그 에픽의 산출물이다.
- Decision: 관측을 최우선으로 한다 — 9.1·2.2보다 먼저 착수하고 에픽 9·2는 이 에픽 완료 후 시작한다. trace·근거가 이후 개발을 가속한다는 사용자 판단 (사용자 결정, 2026-10-25).
- Decision: 사람은 호스트 브라우저(http://localhost:3000)에서, AI 에이전트는 조회 인터퍼레이스(xtask observe)로 소비한다 (사용자 결정, 2026-10-25).
- Decision: provider 오류 등급(429/quota vs 네트워크)은 어댑터 내 계측 시점에 기록한다 — ModelError 포트 계약은 바꾸지 않는다 (검증 권고 반영, 2026-10-25).
- Decision: 에픽을 닫는다. Done when 근거: DW1 — devcontainer LGTM에서 `observe verify` 전체 PASS(2026-10-25, 리빌드 후 재확인) + IdeaPot observability 프로필에서 compose 앱 trace가 Tempo에 도달 확인. DW2 — 네 임계 구간 span·메트릭·등급(Tempo `http.request→command→guard` chain, commands_total outcome 라벨). DW3 — `xtask observe` CLI·README·행동 검증. DW4 — 등록 compose e2e 20/20을 스토리별 3회 통과. 라이선스 게이트 이월 항목과 CI compose 잡은 기존 deferred-work 항목으로 추적 유지 (사용자 결정, 2026-10-25).
