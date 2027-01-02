---
type: epic
title: "실제 사안 파일럿: 당사자 검토로 성공 신호 확인"
parent: initiative-ideapot-shared-context
covers: []
after: []
assignee: ""
risk: high
status: in-progress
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
- R4: 초안 제안과 자동 질문이 질문·알림 부담을 늘리지 않는지 합성 사안 내부 사용에서 당사자가 확인한다 — epic-facilitation-initiative E7(2026-12-23 이동); spec Success signal SM-C1; initiative Done when 5.
- R5: 파일럿 세션당 질문 한도의 실사용 값을 R4의 소진 기록을 보고 사용자가 정한다 — open-decisions OQ-4; epic-pilot-readiness P1(2026-12-23 이동).
- R6: 실제 모델 점검표의 한국어 뜻 항목과 SM-C2 당사자 항목을 그 사람이 직접 답한다 — epic-pilot-readiness P9의 사람 확인 부분; docs/pilot-evaluation.md.

## Done when

1. 파일럿 팀이 파일럿 배포 프로필에서 실제 사안으로 KF-1–KF-3을 수행했다.
2. epic-pilot-readiness의 평가 절차대로 SM-1–SM-3과 SM-C1–SM-C3을 당사자가 확인한 기록이 있다.
3. 발견 사항이 backlog나 다음 증분의 티켓으로 옮겨져 있다.
4. 합성 사안 내부 사용 2회차에서 참가자의 SM-C1 확인 결과가 기록돼 있다.
5. 실사용 질문 한도 값이 날짜 있는 결정이고 파일럿 프로필이 그 값을 쓴다.
6. 실제 모델 점검표의 두 사람 확인 항목에 그 사람의 답이 기록돼 있다.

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
- Waits on epic-facilitation-initiative because: 내부 사용 2회차가 확인할 초안 제안과 자동 질문이 그 epic의 산출물이다(14.8).
- Waits on epic-experience-conformance because: 내부 사용 2회차가 1회차의 준비(12.14)를 이어 쓴다.
- Decision: 엔트리 2·3·4를 더해 initiative의 파일럿 확인 단계를 이 epic에 모은다. 엔트리 2·3은 14.10·13.21을 옮긴 것이고 4는 13.20의 사람 확인 부분이다. 같은 참가자가 한 번 모여 엔트리 2와 4를 함께 할 수 있다 (사용자 결정, 2026-12-23).
- Decision: 이 epic은 코드를 만들지 않으므로 엔트리가 넷이어도 Refactor sweep을 두지 않는다 (2026-12-23).
- Decision: 별도의 닫는 epic으로 두는 것과 엔트리 1을 승인했다 (사용자 승인, 2026-11-12).
- 2026-12-25: the agent prepared one session for entries 2 and 4 (`../epic-facilitation-initiative/internal-use-2/facilitator-run-sheet.md`), after a dry run of the runbook with AI off. The user finds the participants and sets the date. No participant field is filled and no session stack runs.
- Decision: entry 1 (16.1) also waits on 13.33, so the real-case pilot does not start while a proxy outage raises no alert (user decision, 2027-01-01).
- 2027-01-02 pilot evaluation (synthetic), entry 4 (16.4), run by an agent with P1, signed by the user on 2027-01-02: model gpt-6-luna, locale ko, backend PostgreSQL, participants 1 (P1: Korean reader and author of the uncertainty, development role); SM-1, SM-2, SM-3, SM-C1, SM-C3: not asked; SM-C2 (checklist item only): kept 1; Korean sentence meaning: right 1; checklist: 10 passed; findings: none; L2 input: none. The SM-C1 and SM-C2 waiver is unchanged.
