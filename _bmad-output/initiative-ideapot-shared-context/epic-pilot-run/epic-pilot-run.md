---
type: epic
title: "실제 사안 파일럿: 당사자 검토로 성공 신호 확인"
parent: initiative-ideapot-shared-context
covers: []
after: []
assignee: ""
risk: high
---

# 실제 사안 파일럿: 당사자 검토로 성공 신호 확인

## Description

파일럿 팀이 실제 사안과 실제 팀 자료로 제품을 쓰고, 당사자 검토로 spec의 success signal을 확인한다. 실자료 gate를 티켓 트리에서 강제하기 위한 닫는 epic이다. 실제 팀 자료는 epic-pilot-readiness, epic-connector-inputs, epic-audit-and-deletion이 끝난 뒤에만 넣는다. 코드를 만들지 않는다.

## Outcome

파일럿 팀과 제품 오너가 IdeaPot이 약속한 결과를 실제 사안에서 냈는지를 자기 검토로 안다. 신호는 SM-1–SM-3의 확인과 SM-C1–SM-C3의 역효과 없음이다.

## Requirements

- R1: 파일럿 팀이 실제 사안에서 KF-1–KF-3을 수행한 뒤 SM-1–SM-3을 확인하고, 같은 검토에서 당사자가 SM-C1–SM-C3을 확인한다 — spec Success signal; initiative Done when 2.
- R2: 평가는 같은 종류의 사안을 기존 방식과 수동으로 비교하며 숨은 행동 수집을 하지 않는다. 실제 측정 전에는 개선을 주장하지 않는다 — spec Assumptions A4·Constraints 증거 경계; PRD §8.
- R3: 실제 팀 자료는 실자료 gate가 닫힌 뒤에만 넣는다 — initiative Done when 4; change §5.4 6항.

## Done when

1. 파일럿 팀이 파일럿 배포 프로필에서 실제 사안으로 KF-1–KF-3을 수행했다.
2. epic-pilot-readiness의 평가 절차대로 SM-1–SM-3과 SM-C1–SM-C3을 당사자가 확인한 기록이 있다.
3. 발견 사항이 backlog나 다음 증분의 티켓으로 옮겨져 있다.

## Boundaries

파일럿의 수행과 검토 기록이다.

Not: 제품 코드의 변경(발견 사항은 새 티켓이다), 상용화 판단(spec Non-goals), 평가 절차의 작성(epic-pilot-readiness 엔트리 9).

## References

- spec — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md, Success signal·Assumptions A4·Constraints 증거 경계·Non-goals
- prd — _bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md, §8
- change — _bmad-output/initiative-ideapot-shared-context/change-ux-conformance-pilot-first/change-ux-conformance-pilot-first.md, §5.4·부록 C
- prior — _bmad-output/initiative-ideapot-shared-context/epic-pilot-readiness/epic-pilot-readiness.md, 엔트리 9의 평가 절차 문서

## Notes

- Waits on epic-pilot-readiness because: 실자료 전의 결정, 파일럿 배포 프로필, 백업·복구, 승인 화면, 평가 절차가 그 epic의 산출물이다.
- Decision: epic-locale-completion은 기다리지 않는다. 한국어 기본 전환은 이월했고(사용자 결정, 2026-11-22) 파일럿은 그 시점의 기본 로케일(영어)로 한다. 화면의 영어 서버 문장은 알려진 한계다(deferred-work 14 절 F4).
- Waits on epic-connector-inputs because: GitHub와 Slack 자료를 실제 사안에 넣으려면 연결 확인과 공유·파생 경계가 끝나 있어야 한다.
- Waits on epic-audit-and-deletion because: 실제 팀 자료를 넣기 전에 원문 삭제가 끝까지 확인되고 ledger 변조를 탐지할 수 있어야 한다.
- Decision: 실제 사안 파일럿을 티켓 트리에 닫는 hitl 항목으로 둔다. `tickets.py next`가 순서를 강제한다 (사용자 결정, 2026-11-12).
- Assumption: epic-pilot-readiness의 마지막 엔트리가 아니라 별도의 닫는 epic으로 뒀다. 그 epic 안에 두면 뒤 순서의 epic-connector-inputs와 epic-audit-and-deletion을 기다리게 되어 순서 충돌이 된다.
- Assumption: 엔트리가 하나라 Refactor sweep을 두지 않는다.
- Decision: 별도의 닫는 epic으로 두는 것과 엔트리 1을 승인했다 (사용자 승인, 2026-11-12).
